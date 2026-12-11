//! O caixa no Postgres: lê os movimentos (proventos recebidos, vendas do livro
//! e o caixa que cada aporte consumiu) e deixa o domínio refazer o saldo. Não
//! há tabela de saldo — ver `migrations/0012_cash.sql`.
//!
//! O caixa é **por carteira** (`portfolios.cash_since`): cada uma junta os
//! próprios proventos e vendas e paga os próprios aportes. "Todas" é a soma,
//! só para ler (cada saldo cortado em zero na própria carteira).
//!
//! O registro do aporte que usa o caixa confere o saldo **dentro da mesma
//! transação** que o grava, sob um lock por carteira (`cash:{carteira}`; a
//! carteira 1 tem a chave de antes, a da pessoa): dois aportes ao mesmo tempo
//! não gastam o mesmo dinheiro duas vezes.

use std::collections::HashMap;

use rust_decimal::Decimal;
use sqlx::{FromRow, PgConnection};
use time::Date;
use uuid::Uuid;

use super::{decode_error, Store, StoreError};
use crate::domain::cash::{
    check_use, replay, sale_proceeds, CashState, CashUseError, Movement, MovementKind,
};
use crate::domain::ledger::{Entry, Kind};
use crate::domain::portfolio::{PortfolioId, Scope};

/// Quantos movimentos o detalhe do caixa mostra (os mais novos, ou os
/// primeiros na ordem pedida).
pub const RECENT_SHOWN: usize = 30;

/// O caixa do alcance: o saldo, de onde ele veio e os movimentos mais novos.
#[derive(Debug, Clone, PartialEq)]
pub struct CashReport {
    /// O dia (Brasília) a partir do qual o caixa conta (em "Todas", o mais
    /// antigo das carteiras).
    pub since: Date,
    pub state: CashState,
    /// Todos os movimentos desde `since`, do mais novo para o mais velho
    /// (no mesmo dia, o que entra antes do que sai), cada um com a carteira
    /// dele. Quem mostra corta em [`RECENT_SHOWN`], depois de ordenar.
    pub recent: Vec<(PortfolioId, Movement)>,
}

#[derive(FromRow)]
struct SaleRow {
    seq: i64,
    kind: String,
    trade_date: Date,
    quantity: Decimal,
    unit_price: Option<Decimal>,
    fees: Decimal,
    fx_rate: Option<Decimal>,
    label: String,
}

#[derive(FromRow)]
struct BookRow {
    asset_id: Uuid,
    seq: i64,
    kind: String,
    trade_date: Date,
    quantity: Decimal,
    unit_price: Option<Decimal>,
    fees: Decimal,
    fx_rate: Option<Decimal>,
}

/// O livro de cada ativo do alcance, na ordem do livro, numa conexão (ou
/// transação) que quem chama já tem.
pub(super) async fn entries_by_asset_in(
    conn: &mut PgConnection,
    scope: &Scope,
) -> Result<HashMap<Uuid, Vec<Entry>>, StoreError> {
    let rows: Vec<BookRow> = sqlx::query_as(
        "select asset_id, seq, kind, trade_date, quantity, unit_price, fees, fx_rate
           from transactions where portfolio_id = any($1) and asset_id is not null
          order by trade_date, seq",
    )
    .bind(scope.ids())
    .fetch_all(&mut *conn)
    .await?;
    let mut by_asset: HashMap<Uuid, Vec<Entry>> = HashMap::new();
    for row in rows {
        by_asset.entry(row.asset_id).or_default().push(Entry {
            kind: Kind::parse(&row.kind).ok_or_else(|| decode_error(&row.kind))?,
            trade_date: row.trade_date,
            seq: row.seq,
            quantity: row.quantity,
            unit_price: row.unit_price,
            fees: row.fees,
            fx_rate: row.fx_rate.unwrap_or(Decimal::ONE),
        });
    }
    Ok(by_asset)
}

/// O dia (Brasília) em que o caixa da carteira começa a contar.
async fn cash_since(conn: &mut PgConnection, portfolio: PortfolioId) -> Result<Date, StoreError> {
    let (since,): (Date,) = sqlx::query_as("select cash_since from portfolios where id = $1")
        .bind(portfolio.as_uuid())
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(StoreError::NotFound)?;
    Ok(since)
}

/// Todo movimento de caixa da carteira de `since` até `today`, sem ordem.
async fn load_movements(
    conn: &mut PgConnection,
    portfolio: PortfolioId,
    since: Date,
    today: Date,
) -> Result<Vec<Movement>, StoreError> {
    let portfolio = portfolio.as_uuid();
    let mut movements = Vec::new();

    let income: Vec<(Date, Decimal, String)> = sqlx::query_as(
        "select pay_date, net, coalesce(symbol, display_name) from income_events
          where portfolio_id = $1 and pay_date >= $2 and pay_date <= $3 and net > 0",
    )
    .bind(portfolio)
    .bind(since)
    .bind(today)
    .fetch_all(&mut *conn)
    .await?;
    movements.extend(income.into_iter().map(|(date, net, label)| Movement {
        date,
        kind: MovementKind::Income,
        amount: net,
        label,
    }));

    let sales: Vec<SaleRow> = sqlx::query_as(
        "select seq, kind, trade_date, quantity, unit_price, fees, fx_rate,
                coalesce(symbol, display_name) as label
           from transactions
          where portfolio_id = $1 and kind in ('sell', 'redemption')
            and trade_date >= $2 and trade_date <= $3",
    )
    .bind(portfolio)
    .bind(since)
    .bind(today)
    .fetch_all(&mut *conn)
    .await?;
    for row in sales {
        let entry = Entry {
            kind: Kind::parse(&row.kind).ok_or_else(|| decode_error(&row.kind))?,
            trade_date: row.trade_date,
            seq: row.seq,
            quantity: row.quantity,
            unit_price: row.unit_price,
            fees: row.fees,
            fx_rate: row.fx_rate.unwrap_or(Decimal::ONE),
        };
        if let Some(amount) = sale_proceeds(&entry).filter(|a| *a > Decimal::ZERO) {
            movements.push(Movement {
                date: row.trade_date,
                kind: MovementKind::Sale,
                amount,
                label: row.label,
            });
        }
    }

    let contributions: Vec<(Date, Decimal)> = sqlx::query_as(
        "select (created_at at time zone 'America/Sao_Paulo')::date, cash_used
           from contributions
          where portfolio_id = $1 and cash_used > 0
            and (created_at at time zone 'America/Sao_Paulo')::date >= $2",
    )
    .bind(portfolio)
    .bind(since)
    .fetch_all(&mut *conn)
    .await?;
    movements.extend(contributions.into_iter().map(|(date, used)| Movement {
        date,
        kind: MovementKind::Contribution,
        amount: used,
        label: "Aporte".to_owned(),
    }));
    Ok(movements)
}

/// O caixa da carteira agora (`today` é o dia de Brasília).
async fn report(
    conn: &mut PgConnection,
    portfolio: PortfolioId,
    today: Date,
) -> Result<CashReport, StoreError> {
    let since = cash_since(conn, portfolio).await?;
    let movements = load_movements(conn, portfolio, since, today).await?;
    let state = replay(&movements, since);
    let mut report = CashReport {
        since,
        state,
        recent: movements.into_iter().map(|m| (portfolio, m)).collect(),
    };
    newest_first(&mut report.recent);
    Ok(report)
}

/// Mais novos primeiro; no mesmo dia, o que entra antes do que sai.
fn newest_first(recent: &mut [(PortfolioId, Movement)]) {
    recent.sort_by_key(|(_, m)| (std::cmp::Reverse(m.date), u8::from(!m.kind.is_inflow())));
}

/// "Todas": a soma dos caixas. Cada carteira refaz o próprio (o saldo de uma
/// nunca paga o aporte de outra), e os totais somam.
fn sum(reports: Vec<CashReport>) -> Option<CashReport> {
    let mut reports = reports.into_iter();
    let mut total = reports.next()?;
    for report in reports {
        total.since = total.since.min(report.since);
        let (a, b) = (&mut total.state, report.state);
        a.balance += b.balance;
        a.income_in += b.income_in;
        a.income_count += b.income_count;
        a.sales_in += b.sales_in;
        a.sales_count += b.sales_count;
        a.contributions_out += b.contributions_out;
        a.adjustment += b.adjustment;
        total.recent.extend(report.recent);
    }
    newest_first(&mut total.recent);
    Some(total)
}

/// O texto de um valor em reais para mensagem de erro (sem acento, vírgula).
fn reais(value: Decimal) -> String {
    format!("R$ {:.2}", value.round_dp(2)).replace('.', ",")
}

/// Confere, dentro da transação do aporte, que o caixa da carteira cobre
/// `cash_used`. Trava a carteira: o saldo lido aqui é o saldo do commit.
pub(crate) async fn reserve(
    conn: &mut PgConnection,
    portfolio: PortfolioId,
    amount: Decimal,
    cash_used: Decimal,
    today: Date,
) -> Result<(), StoreError> {
    sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(format!("cash:{}", portfolio.as_uuid()))
        .execute(&mut *conn)
        .await?;
    let balance = report(conn, portfolio, today).await?.state.balance;
    check_use(amount, cash_used, balance).map_err(|error| {
        StoreError::Invalid(match error {
            CashUseError::AboveAmount => {
                "O caixa usado nao pode passar do valor do aporte.".to_owned()
            }
            CashUseError::AboveBalance => format!(
                "O caixa tem {}; nao da para usar {} dele.",
                reais(balance),
                reais(cash_used)
            ),
        })
    })
}

impl Store {
    /// O caixa do alcance: saldo, de onde veio e os movimentos mais novos. Em
    /// "Todas", a soma dos caixas das carteiras.
    pub async fn cash(&self, scope: &Scope, today: Date) -> Result<CashReport, StoreError> {
        let mut conn = self.pool.acquire().await?;
        let mut reports = Vec::new();
        for id in scope.ids() {
            reports.push(report(&mut conn, PortfolioId(id), today).await?);
        }
        sum(reports).ok_or(StoreError::NotFound)
    }

    /// Quanto de provento líquido o alcance já recebeu (pagamento até `today`)
    /// e se há venda de ativo já removido — o lucro total precisa dos dois.
    pub async fn profit_inputs(
        &self,
        scope: &Scope,
        today: Date,
    ) -> Result<(Decimal, bool), StoreError> {
        let (income, removed): (Decimal, bool) = sqlx::query_as(
            "select coalesce(sum(net), 0),
                    exists (select 1 from transactions
                             where portfolio_id = any($1) and asset_id is null
                               and kind in ('sell', 'redemption', 'amortization'))
               from income_events where portfolio_id = any($1) and pay_date <= $2",
        )
        .bind(scope.ids())
        .bind(today)
        .fetch_one(&self.pool)
        .await?;
        Ok((income, removed))
    }

    /// O livro de cada ativo da pessoa, na ordem do livro: o que a quantidade
    /// na data com e a estimativa de renda precisam.
    pub async fn entries_by_asset(
        &self,
        scope: &Scope,
    ) -> Result<HashMap<Uuid, Vec<Entry>>, StoreError> {
        let mut conn = self.pool.acquire().await?;
        entries_by_asset_in(&mut conn, scope).await
    }

    /// O livro de um ativo do alcance (vazio se o ativo não existe ou não tem lançamento).
    pub async fn asset_entries(
        &self,
        scope: &Scope,
        asset: Uuid,
    ) -> Result<Vec<Entry>, StoreError> {
        let mut all = self.entries_by_asset(scope).await?;
        Ok(all.remove(&asset).unwrap_or_default())
    }
}
