//! Objetivos (patrimônio, valor numa classe e a meta de renda mensal), as
//! premissas da projeção de cada um e o que a projeção lê do livro: as
//! compras, as retiradas e os proventos dos últimos 12 meses (o dinheiro
//! novo). A meta de renda é uma por alcance e também
//! tem as rotas de `/income/goal` (`store/income.rs`).
//!
//! Objetivo é de uma carteira ou de "Todas" (resposta 5 do dono):
//! `portfolio_id` nulo é o objetivo do conjunto, medido sobre a soma das
//! carteiras. A carteira lê os dela; "Todas" lê os nulos da pessoa.

use rust_decimal::Decimal;
use sqlx::{FromRow, PgConnection};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::assistant_changes::rows::{record_rows, rows_before, Effect, Kept, RowKey, RowsBefore};
use super::assistant_changes::NewChange;
use super::{decode_error, lock_user, Store, StoreError};
use crate::domain::asset_class::AssetClass;
use crate::domain::income::ObjectiveKind;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::projection::goal::IncomeMode;

/// As premissas que a pessoa informou; `None` = o padrão da projeção
/// (`docs/projecao.md`). Taxas em % ao ano.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ObjectivePremises {
    /// Reais de hoje por mês.
    pub monthly_contribution: Option<Decimal>,
    /// Rentabilidade real total.
    pub real_return: Option<Decimal>,
    pub inflation: Option<Decimal>,
    pub reinvest_income: Option<bool>,
    /// Crescimento real dos proventos.
    pub income_growth: Option<Decimal>,
    /// Rendimento líquido do dinheiro novo.
    pub income_yield: Option<Decimal>,
    /// Amplitude dos cenários.
    pub scenario_spread: Option<Decimal>,
}

/// O que o livro diz do dinheiro que entrou e saiu numa janela (o aporte
/// médio é feito disto), em reais, datado.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ContributionFlows {
    pub buys: Vec<(Date, Decimal)>,
    pub withdrawals: Vec<(Date, Decimal)>,
    pub income: Vec<(Date, Decimal)>,
    /// A primeira compra de todas (não só da janela).
    pub first_buy: Option<Date>,
}

/// Um objetivo da pessoa.
#[derive(Debug, Clone, PartialEq)]
pub struct Objective {
    pub id: Uuid,
    pub kind: ObjectiveKind,
    pub asset_class: Option<AssetClass>,
    pub target: Decimal,
    pub premises: ObjectivePremises,
    /// Só na meta de renda; `None` = média.
    pub income_mode: Option<IncomeMode>,
    /// O prazo desejado: o dia 1 do mês em que a pessoa quer chegar à meta.
    pub target_date: Option<Date>,
    pub achieved_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

#[derive(FromRow)]
pub(super) struct ObjectiveRow {
    id: Uuid,
    kind: String,
    asset_class: Option<String>,
    target: Decimal,
    monthly_contribution: Option<Decimal>,
    real_return: Option<Decimal>,
    inflation: Option<Decimal>,
    reinvest_income: Option<bool>,
    income_growth: Option<Decimal>,
    income_yield: Option<Decimal>,
    scenario_spread: Option<Decimal>,
    income_mode: Option<String>,
    target_date: Option<Date>,
    achieved_at: Option<OffsetDateTime>,
    created_at: OffsetDateTime,
}

macro_rules! objective_columns {
    () => {
        "id, kind, asset_class, target, monthly_contribution, real_return, inflation, reinvest_income, income_growth, income_yield, scenario_spread, income_mode, target_date, achieved_at, created_at"
    };
}
pub(super) use objective_columns;

impl TryFrom<ObjectiveRow> for Objective {
    type Error = sqlx::Error;

    fn try_from(row: ObjectiveRow) -> Result<Self, Self::Error> {
        let normalize = |value: Option<Decimal>| value.map(|v| v.normalize());
        Ok(Objective {
            id: row.id,
            kind: ObjectiveKind::parse(&row.kind).ok_or_else(|| decode_error(&row.kind))?,
            asset_class: row
                .asset_class
                .map(|c| AssetClass::parse(&c).ok_or_else(|| decode_error(&c)))
                .transpose()?,
            target: row.target.normalize(),
            premises: ObjectivePremises {
                monthly_contribution: normalize(row.monthly_contribution),
                real_return: normalize(row.real_return),
                inflation: normalize(row.inflation),
                reinvest_income: row.reinvest_income,
                income_growth: normalize(row.income_growth),
                income_yield: normalize(row.income_yield),
                scenario_spread: normalize(row.scenario_spread),
            },
            income_mode: row
                .income_mode
                .map(|m| IncomeMode::parse(&m).ok_or_else(|| decode_error(&m)))
                .transpose()?,
            target_date: row.target_date,
            achieved_at: row.achieved_at,
            created_at: row.created_at,
        })
    }
}

/// Um objetivo novo.
#[derive(Debug, Clone, PartialEq)]
pub struct NewObjective {
    pub kind: ObjectiveKind,
    pub asset_class: Option<AssetClass>,
    pub target: Decimal,
    pub premises: ObjectivePremises,
    pub income_mode: Option<IncomeMode>,
    /// O dia 1 do mês do prazo desejado.
    pub target_date: Option<Date>,
}

/// O que o `PATCH` troca; o campo ausente fica como está e `Some(None)` volta
/// ao padrão.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ObjectiveChanges {
    pub target: Option<Decimal>,
    pub monthly_contribution: Option<Option<Decimal>>,
    pub real_return: Option<Option<Decimal>>,
    pub inflation: Option<Option<Decimal>>,
    pub reinvest_income: Option<Option<bool>>,
    pub income_growth: Option<Option<Decimal>>,
    pub income_yield: Option<Option<Decimal>>,
    pub scenario_spread: Option<Option<Decimal>>,
    pub income_mode: Option<Option<IncomeMode>>,
    pub target_date: Option<Option<Date>>,
}

/// De quem são os objetivos de um alcance, para o filtro
/// [`owner_filter!`]: a carteira (`$1`), ou, em "Todas", os sem carteira da
/// pessoa (`$1` nulo, `$2` a pessoa).
pub(super) fn owner_binds(scope: &Scope) -> (Option<Uuid>, Option<Uuid>) {
    match scope {
        Scope::One(portfolio) => (Some(portfolio.as_uuid()), None),
        Scope::All { user, .. } => (None, Some(*user)),
    }
}

/// O filtro SQL dos objetivos de um alcance, com [`owner_binds`] em `$1` e `$2`.
macro_rules! owner_filter {
    () => {
        "(portfolio_id = $1 or ($1::uuid is null and portfolio_id is null and user_id = $2))"
    };
}
pub(super) use owner_filter;

/// A ordem dos degraus de renda em que o primeiro é o próximo: as metas ainda
/// não conquistadas, da menor para a maior; depois as conquistadas, da maior
/// para a menor.
macro_rules! next_step_order {
    () => {
        "order by (achieved_at is not null),          case when achieved_at is null then target end asc,          target desc, created_at, id"
    };
}
pub(super) use next_step_order;

/// A chave do lock da meta de renda de um alcance. A carteira 1 tem a chave
/// de antes (o id da pessoa).
pub(super) fn income_goal_lock(user: Uuid, portfolio: Option<PortfolioId>) -> String {
    match portfolio {
        Some(portfolio) => format!("income_goal:{}", portfolio.as_uuid()),
        None => format!("income_goal:all:{user}"),
    }
}

/// O alcance em que um objetivo é medido: a carteira, ou "Todas" da pessoa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectiveOwner {
    pub user: Uuid,
    /// `None` = objetivo de "Todas".
    pub portfolio: Option<PortfolioId>,
}

/// Com `change` (o assistente), na transação da escrita: a pessoa travada
/// (a mesma ordem do desfazer, que trava a pessoa e depois a linha), a linha
/// do objetivo travada e lida como está (e, quando a escrita apaga, a
/// estratégia e os aportes ligados). Sem `change` (a tela), nada.
async fn objective_before(
    conn: &mut PgConnection,
    change: Option<&NewChange<'_>>,
    id: Uuid,
    effect: Effect,
) -> Result<Option<RowsBefore>, StoreError> {
    let Some(change) = change else {
        return Ok(None);
    };
    lock_user(conn, change.user).await?;
    sqlx::query("select 1 from objectives where id = $1 and user_id = $2 for update")
        .bind(id)
        .bind(change.user)
        .execute(&mut *conn)
        .await?;
    let key = RowKey::Id(id);
    Ok(Some(
        rows_before(conn, change.user, Kept::Objective, &key, effect).await?,
    ))
}

/// Grava a ação do assistente, se houver, com as linhas de antes.
pub(super) async fn record(
    conn: &mut PgConnection,
    change: Option<&NewChange<'_>>,
    before: Option<&RowsBefore>,
) -> Result<(), StoreError> {
    if let (Some(change), Some(before)) = (change, before) {
        record_rows(conn, change, before).await?;
    }
    Ok(())
}

impl Store {
    /// Os objetivos do alcance, do mais antigo para o mais novo, a meta de
    /// renda mensal inclusive. "Todas" lê só os objetivos de "Todas".
    pub async fn objectives(&self, scope: &Scope) -> Result<Vec<Objective>, StoreError> {
        let (portfolio, user) = owner_binds(scope);
        let rows: Vec<ObjectiveRow> = sqlx::query_as(concat!(
            "select ",
            objective_columns!(),
            " from objectives where ",
            owner_filter!(),
            " order by created_at, id"
        ))
        .bind(portfolio)
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(Objective::try_from)
            .collect::<Result<_, _>>()?)
    }

    /// Grava um objetivo da carteira (ou de "Todas", `portfolio` `None`).
    /// Pode haver vários do mesmo tipo, também de renda mensal: são degraus
    /// (R$ 500, depois R$ 1.000), cada um com a sua conquista (decisão do dono,
    /// 2026-12-04).
    pub async fn insert_objective(
        &self,
        owner: ObjectiveOwner,
        new: &NewObjective,
    ) -> Result<Objective, StoreError> {
        self.insert_objective_with(owner, new, None).await
    }

    /// O mesmo, e com `change` (o assistente) a ação entra no histórico na
    /// mesma transação, pelo motor de linhas.
    pub async fn insert_objective_with(
        &self,
        owner: ObjectiveOwner,
        new: &NewObjective,
        change: Option<&NewChange<'_>>,
    ) -> Result<Objective, StoreError> {
        let ObjectiveOwner { user, portfolio } = owner;
        let portfolio = portfolio.map(PortfolioId::as_uuid);
        let id = Uuid::new_v4();
        let mut tx = self.pool.begin().await?;
        let before = objective_before(&mut tx, change, id, Effect::Writes).await?;
        let p = &new.premises;
        let row: ObjectiveRow = sqlx::query_as(concat!(
            "insert into objectives
                 (id, user_id, kind, asset_class, target, monthly_contribution, real_return,
                  inflation, reinvest_income, income_growth, income_yield, scenario_spread,
                  income_mode, portfolio_id, target_date)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
             returning ",
            objective_columns!()
        ))
        .bind(id)
        .bind(user)
        .bind(new.kind.as_str())
        .bind(new.asset_class.map(AssetClass::as_str))
        .bind(new.target)
        .bind(p.monthly_contribution)
        .bind(p.real_return)
        .bind(p.inflation)
        .bind(p.reinvest_income)
        .bind(p.income_growth)
        .bind(p.income_yield)
        .bind(p.scenario_spread)
        .bind(new.income_mode.map(IncomeMode::as_str))
        .bind(portfolio)
        .bind(new.target_date)
        .fetch_one(&mut *tx)
        .await?;
        record(&mut tx, change, before.as_ref()).await?;
        tx.commit().await?;
        Ok(Objective::try_from(row)?)
    }

    /// Troca os campos dados. Meta nova é conquista nova: mudar o valor da
    /// meta, ou o que a meta de renda mede, apaga o `achieved_at`. `None` se o
    /// objetivo não existe ou é de outro alcance (outra carteira, ou "Todas").
    /// Com `change` (o assistente), a ação entra no histórico na mesma
    /// transação, pelo motor de linhas (nada muda, nada se grava).
    pub async fn update_objective(
        &self,
        scope: &Scope,
        id: Uuid,
        changes: &ObjectiveChanges,
        change: Option<&NewChange<'_>>,
    ) -> Result<Option<Objective>, StoreError> {
        let mode = changes.income_mode.map(|m| m.map(IncomeMode::as_str));
        let (portfolio, user) = owner_binds(scope);
        let mut tx = self.pool.begin().await?;
        let before = objective_before(&mut tx, change, id, Effect::Writes).await?;
        let row: Option<ObjectiveRow> = sqlx::query_as(concat!(
            "update objectives set
                 achieved_at = case
                     when $4::numeric is not null and $4 <> target then null
                     when $19 and coalesce($20::text, 'average') <> coalesce(income_mode, 'average') then null
                     else achieved_at end,
                 target = coalesce($4, target),
                 monthly_contribution = case when $5 then $6 else monthly_contribution end,
                 real_return = case when $7 then $8 else real_return end,
                 inflation = case when $9 then $10 else inflation end,
                 reinvest_income = case when $11 then $12 else reinvest_income end,
                 income_growth = case when $13 then $14 else income_growth end,
                 income_yield = case when $15 then $16 else income_yield end,
                 scenario_spread = case when $17 then $18 else scenario_spread end,
                 income_mode = case when $19 then $20 else income_mode end,
                 target_date = case when $21 then $22 else target_date end
              where ",
            owner_filter!(),
            " and id = $3
              returning ",
            objective_columns!()
        ))
        .bind(portfolio)
        .bind(user)
        .bind(id)
        .bind(changes.target)
        .bind(changes.monthly_contribution.is_some())
        .bind(changes.monthly_contribution.flatten())
        .bind(changes.real_return.is_some())
        .bind(changes.real_return.flatten())
        .bind(changes.inflation.is_some())
        .bind(changes.inflation.flatten())
        .bind(changes.reinvest_income.is_some())
        .bind(changes.reinvest_income.flatten())
        .bind(changes.income_growth.is_some())
        .bind(changes.income_growth.flatten())
        .bind(changes.income_yield.is_some())
        .bind(changes.income_yield.flatten())
        .bind(changes.scenario_spread.is_some())
        .bind(changes.scenario_spread.flatten())
        .bind(mode.is_some())
        .bind(mode.flatten())
        .bind(changes.target_date.is_some())
        .bind(changes.target_date.flatten())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        record(&mut tx, change, before.as_ref()).await?;
        tx.commit().await?;
        Ok(Some(Objective::try_from(row)?))
    }

    /// Apaga o objetivo do alcance (`false`: não existe nele). A estratégia
    /// escolhida sai junto (cascata) e os aportes ligados ficam sem objetivo
    /// (`on delete set null`). Com `change` (o assistente), a ação entra no
    /// histórico na mesma transação, com a linha inteira, a estratégia e os
    /// aportes ligados, para o desfazer devolver os três.
    pub async fn delete_objective(
        &self,
        scope: &Scope,
        id: Uuid,
        change: Option<&NewChange<'_>>,
    ) -> Result<bool, StoreError> {
        let (portfolio, user) = owner_binds(scope);
        let mut tx = self.pool.begin().await?;
        let before = objective_before(&mut tx, change, id, Effect::Removes).await?;
        let done = sqlx::query(concat!(
            "delete from objectives where ",
            owner_filter!(),
            " and id = $3"
        ))
        .bind(portfolio)
        .bind(user)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            return Ok(false);
        }
        record(&mut tx, change, before.as_ref()).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Quantos aportes da pessoa estão ligados ao objetivo `id` (os que
    /// ficam sem objetivo se ele for apagado).
    pub async fn linked_contributions(&self, user: Uuid, id: Uuid) -> Result<i64, StoreError> {
        let (count,): (i64,) = sqlx::query_as(
            "select count(*) from contributions where user_id = $1 and objective_id = $2",
        )
        .bind(user)
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        Ok(count)
    }

    /// O que entra no aporte médio (o dinheiro novo,
    /// `domain::objectives::average_new_money`) desde `since`, em reais, uma
    /// linha por lançamento ou provento, e a data da primeira compra de
    /// todas. `asset_class` filtra pela classe; sem ela entra tudo. Em
    /// "Todas", todas as carteiras.
    ///
    /// - **Compras**: o lançamento `buy`, valor mais taxas no câmbio do
    ///   lançamento. Saldo inicial, bonificação e ajuste não são dinheiro que
    ///   a pessoa pôs; a transferência entre carteiras não é dinheiro novo.
    /// - **Retiradas**: venda e resgate (valor menos taxas, nunca negativo) e
    ///   amortização (valor), os mesmos fluxos do Desempenho; e o provento do
    ///   tipo amortização, que também devolve capital (o que tem a
    ///   amortização do livro no mesmo ativo e na mesma data fica de fora,
    ///   para o mesmo dinheiro não sair duas vezes).
    /// - **Proventos**: os líquidos recebidos (pela data de pagamento), sem a
    ///   estimativa e sem a amortização, de ativo que ainda existe.
    pub async fn contribution_flows(
        &self,
        scope: &Scope,
        asset_class: Option<AssetClass>,
        since: Date,
    ) -> Result<ContributionFlows, StoreError> {
        let class = asset_class.map(AssetClass::as_str);
        let buys: Vec<(Date, Decimal)> = sqlx::query_as(
            "select trade_date,
                    (quantity * unit_price + fees) * coalesce(fx_rate, 1)
               from transactions
              where portfolio_id = any($1) and kind = 'buy' and trade_date >= $2
                and ($3::text is null or asset_class = $3)
              order by trade_date, seq",
        )
        .bind(scope.ids())
        .bind(since)
        .bind(class)
        .fetch_all(&self.pool)
        .await?;
        let mut withdrawals: Vec<(Date, Decimal)> = sqlx::query_as(
            "select trade_date,
                    case when kind = 'amortization' then quantity * unit_price
                         else greatest(quantity * unit_price - fees, 0) end
                    * coalesce(fx_rate, 1)
               from transactions
              where portfolio_id = any($1)
                and kind in ('sell', 'redemption', 'amortization')
                and trade_date >= $2
                and ($3::text is null or asset_class = $3)
              order by trade_date, seq",
        )
        .bind(scope.ids())
        .bind(since)
        .bind(class)
        .fetch_all(&self.pool)
        .await?;
        let received: Vec<(Date, bool, Decimal)> = sqlx::query_as(
            "select e.pay_date, e.kind = 'amortization', e.net
               from income_events e
               join assets a on a.id = e.asset_id and a.portfolio_id = e.portfolio_id
              where e.portfolio_id = any($1)
                and e.source <> 'estimate'
                and e.pay_date >= $2
                and ($3::text is null or a.asset_class = $3)
                and not (e.kind = 'amortization' and exists (
                    select 1 from transactions t
                     where t.asset_id = e.asset_id and t.kind = 'amortization'
                       and t.trade_date = e.pay_date))
              order by e.pay_date",
        )
        .bind(scope.ids())
        .bind(since)
        .bind(class)
        .fetch_all(&self.pool)
        .await?;
        let mut income = Vec::with_capacity(received.len());
        for (date, amortization, net) in received {
            if amortization {
                withdrawals.push((date, net));
            } else {
                income.push((date, net));
            }
        }
        let (first_buy,): (Option<Date>,) = sqlx::query_as(
            "select min(trade_date) from transactions
              where portfolio_id = any($1) and kind = 'buy' and ($2::text is null or asset_class = $2)",
        )
        .bind(scope.ids())
        .bind(class)
        .fetch_one(&self.pool)
        .await?;
        Ok(ContributionFlows {
            buys,
            withdrawals,
            income,
            first_buy,
        })
    }

    /// Os objetivos do alcance que ainda não foram atingidos, de todos os
    /// tipos (a meta de renda mensal inclusive).
    pub async fn open_objectives(&self, scope: &Scope) -> Result<Vec<Objective>, StoreError> {
        let (portfolio, user) = owner_binds(scope);
        let rows: Vec<ObjectiveRow> = sqlx::query_as(concat!(
            "select ",
            objective_columns!(),
            " from objectives
              where ",
            owner_filter!(),
            " and achieved_at is null
              order by created_at, id"
        ))
        .bind(portfolio)
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(Objective::try_from)
            .collect::<Result<_, _>>()?)
    }

    /// Cada alcance (carteira, ou "Todas" de uma pessoa) com algum objetivo
    /// ainda aberto.
    pub async fn owners_with_open_objectives(&self) -> Result<Vec<ObjectiveOwner>, StoreError> {
        let rows: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "select distinct user_id, portfolio_id from objectives
              where achieved_at is null
              order by user_id, portfolio_id nulls first",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(user, portfolio)| ObjectiveOwner {
                user,
                portfolio: portfolio.map(PortfolioId),
            })
            .collect())
    }

    /// Grava a data de conquista, só se ainda não houver uma. `true` se esta
    /// chamada foi a que gravou: duas réplicas na mesma hora gravam uma vez só.
    pub async fn achieve_objective(
        &self,
        user: Uuid,
        id: Uuid,
        at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        let done = sqlx::query(
            "update objectives set achieved_at = $3
              where user_id = $1 and id = $2 and achieved_at is null",
        )
        .bind(user)
        .bind(id)
        .bind(at)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() > 0)
    }
}
