//! O que o IR lê e grava no Postgres, por titular (o CPF; migração 0045): o
//! livro de todas as carteiras do titular com o instrumento fiscal de cada
//! ativo, os proventos recebidos, o saldo de prejuízo de antes do Prumo, os
//! DARFs pagos e o IR retido informado.
//!
//! O livro é o das carteiras com `portfolios.taxpayer_id` do titular
//! (arquivadas inclusive: a venda aconteceu). Uma transferência entre duas
//! carteiras dele não é evento para o IR e sai do livro; para (ou de) outro
//! titular, ou uma carteira fora do IR, vira [`PendingTransfer`].

use std::collections::{BTreeMap, HashMap, HashSet};

use rust_decimal::Decimal;
use sqlx::{FromRow, PgConnection};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::assistant_changes::rows::{record_rows, rows_before, Effect, Kept, RowKey, RowsBefore};
use super::assistant_changes::NewChange;
use super::{decode_error, Store, StoreError};
use crate::domain::asset_class::AssetClass;
use crate::domain::income::IncomeKind;
use crate::domain::ledger::{Entry, Kind};
use crate::domain::tax::irpf::{format_cnpj, Payer, PayerSource};
use crate::domain::tax::YearMonth;
use crate::domain::tax_book::{
    Counterpart, ForeignTransfer, LedgerLine, TaxInstrument, TransferDirection,
};

/// O saldo que a pessoa traz de antes do primeiro ano apurado, como estava em
/// 1º de janeiro de `year`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredCarryforward {
    pub year: i32,
    pub common_loss: Decimal,
    pub day_trade_loss: Decimal,
    pub real_estate_fund_loss: Decimal,
    pub agribusiness_fund_loss: Decimal,
    pub pending_exchange_darf: Decimal,
    pub pending_capital_gain_darf: Decimal,
    /// O prejuízo das aplicações no exterior (Lei 14.754/2023), migração 0049.
    pub abroad_loss: Decimal,
}

/// Um DARF marcado como pago.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DarfPayment {
    pub year: i32,
    pub month: u8,
    pub code: String,
    /// O valor que a tela mostrava quando a pessoa marcou.
    pub amount: Decimal,
    pub paid_at: OffsetDateTime,
}

/// Uma transferência entre carteiras de titulares diferentes, com os nomes
/// para a tela ("pendente").
#[derive(Debug, Clone, PartialEq)]
pub struct PendingTransfer {
    pub transfer: ForeignTransfer,
    /// A carteira do titular apurado.
    pub portfolio: String,
    /// A carteira do outro lado (`None`: a outra perna não existe).
    pub counterpart_portfolio: Option<String>,
    /// O titular do outro lado (`None`: carteira fora do IR).
    pub counterpart_taxpayer: Option<String>,
}

/// O livro de um titular, pronto para `tax_book::book_for_taxpayer`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TaxLedger {
    pub lines: Vec<LedgerLine>,
    pub pending: Vec<PendingTransfer>,
}

impl TaxLedger {
    /// As pernas pendentes, do jeito que o domínio recebe.
    pub fn foreign_transfers(&self) -> Vec<ForeignTransfer> {
        self.pending.iter().map(|p| p.transfer.clone()).collect()
    }
}

/// Um provento recebido (sem estimativa, pago até hoje), com o que o IR usa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxIncome {
    pub asset_id: Option<Uuid>,
    pub symbol: Option<String>,
    pub display_name: String,
    pub kind: IncomeKind,
    pub pay_date: Date,
    pub gross: Decimal,
    pub withholding: Decimal,
}

impl TaxIncome {
    /// O ticker ou, sem ele, o nome.
    pub fn payer_label(&self) -> String {
        self.symbol
            .clone()
            .unwrap_or_else(|| self.display_name.clone())
    }
}

#[derive(FromRow)]
struct LedgerRow {
    seq: i64,
    kind: String,
    trade_date: Date,
    quantity: Decimal,
    unit_price: Option<Decimal>,
    fees: Decimal,
    fx_rate: Option<Decimal>,
    symbol: Option<String>,
    display_name: String,
    asset_class: String,
    tax_instrument: Option<String>,
    portfolio_name: String,
    counterpart_portfolio_id: Option<Uuid>,
    counterpart_portfolio: Option<String>,
    counterpart_taxpayer: Option<String>,
    counterpart_taxed: Option<bool>,
}

#[derive(FromRow)]
struct IncomeRow {
    asset_id: Option<Uuid>,
    symbol: Option<String>,
    display_name: String,
    kind: String,
    pay_date: Date,
    gross: Decimal,
    withholding: Decimal,
}

#[derive(FromRow)]
struct CarryforwardRow {
    year: i32,
    common_loss: Decimal,
    day_trade_loss: Decimal,
    real_estate_fund_loss: Decimal,
    agribusiness_fund_loss: Decimal,
    pending_exchange_darf: Decimal,
    pending_capital_gain_darf: Decimal,
    abroad_loss: Decimal,
}

#[derive(FromRow)]
struct PaymentRow {
    year: i32,
    month: i16,
    code: String,
    amount: Decimal,
    paid_at: OffsetDateTime,
}

impl Store {
    /// O livro inteiro do titular (das carteiras `portfolios`, sem o teto da
    /// listagem), cada lançamento com o instrumento fiscal do ativo.
    /// Lançamento de ativo já removido usa o padrão da foto que ele guardou
    /// (classe, símbolo e nome); fora da B3 só as classes da B3.
    ///
    /// Transferência: as duas pernas entre carteiras do titular saem (não é
    /// evento); a perna de uma transferência com outro titular (ou com
    /// carteira fora do IR) vira [`PendingTransfer`].
    pub async fn tax_ledger(&self, portfolios: &[Uuid]) -> Result<TaxLedger, StoreError> {
        let rows: Vec<LedgerRow> = sqlx::query_as(
            "select t.seq, t.kind, t.trade_date, t.quantity, t.unit_price, t.fees, t.fx_rate,
                    coalesce(a.symbol, t.symbol) as symbol,
                    coalesce(a.display_name, t.display_name) as display_name,
                    coalesce(a.asset_class, t.asset_class) as asset_class,
                    a.tax_instrument,
                    p.name as portfolio_name,
                    o.portfolio_id as counterpart_portfolio_id,
                    op.name as counterpart_portfolio,
                    ot.name as counterpart_taxpayer,
                    op.taxpayer_id is not null as counterpart_taxed
               from transactions t
               join portfolios p on p.id = t.portfolio_id
               left join assets a on a.id = t.asset_id and a.portfolio_id = t.portfolio_id
               left join transactions o on o.transfer_id = t.transfer_id and o.id <> t.id
               left join portfolios op on op.id = o.portfolio_id
               left join taxpayers ot on ot.id = op.taxpayer_id
              where t.portfolio_id = any($1)
              order by t.trade_date, t.seq",
        )
        .bind(portfolios)
        .fetch_all(&self.pool)
        .await?;
        let own: HashSet<Uuid> = portfolios.iter().copied().collect();
        // O ticker que ainda está na carteira dá o instrumento também aos
        // lançamentos antigos dele (de um cadastro removido e refeito).
        let mut live: HashMap<String, TaxInstrument> = HashMap::new();
        for row in &rows {
            if let (Some(text), Some(symbol)) = (&row.tax_instrument, &row.symbol) {
                let instrument = TaxInstrument::parse(text).ok_or_else(|| decode_error(text))?;
                live.entry(symbol.clone()).or_insert(instrument);
            }
        }
        let mut ledger = TaxLedger::default();
        for row in rows {
            let key = row
                .symbol
                .clone()
                .unwrap_or_else(|| row.display_name.clone());
            let kind = Kind::parse(&row.kind).ok_or_else(|| decode_error(&row.kind))?;
            let direction = match kind {
                Kind::TransferOut => Some(TransferDirection::Out),
                Kind::TransferIn => Some(TransferDirection::In),
                _ => None,
            };
            if let Some(direction) = direction {
                if row
                    .counterpart_portfolio_id
                    .is_some_and(|id| own.contains(&id))
                {
                    // Entre carteiras do mesmo CPF: a posição e o custo seguem.
                    continue;
                }
                ledger.pending.push(PendingTransfer {
                    transfer: ForeignTransfer {
                        key,
                        date: row.trade_date,
                        quantity: row.quantity.normalize(),
                        unit_cost: row.unit_price.map(|p| p.normalize()),
                        direction,
                        counterpart: if row.counterpart_taxed == Some(true) {
                            Counterpart::OtherTaxpayer
                        } else {
                            Counterpart::NotTaxed
                        },
                    },
                    portfolio: row.portfolio_name,
                    counterpart_portfolio: row.counterpart_portfolio,
                    counterpart_taxpayer: row.counterpart_taxpayer,
                });
                continue;
            }
            let class = AssetClass::parse(&row.asset_class)
                .ok_or_else(|| decode_error(&row.asset_class))?;
            let instrument = match &row.tax_instrument {
                Some(text) => TaxInstrument::parse(text).ok_or_else(|| decode_error(text))?,
                None => match live.get(&key) {
                    Some(instrument) => *instrument,
                    None => TaxInstrument::default_for(
                        class,
                        !class.accepts_b3_listing(),
                        row.symbol.as_deref(),
                        &row.display_name,
                    ),
                },
            };
            ledger.lines.push(LedgerLine {
                key,
                instrument,
                entry: Entry {
                    kind,
                    trade_date: row.trade_date,
                    seq: row.seq,
                    quantity: row.quantity.normalize(),
                    unit_price: row.unit_price.map(|p| p.normalize()),
                    fees: row.fees,
                    fx_rate: row.fx_rate.unwrap_or(Decimal::ONE),
                },
            });
        }
        Ok(ledger)
    }

    /// O instrumento fiscal de cada ativo das carteiras do titular.
    pub async fn tax_instruments(
        &self,
        portfolios: &[Uuid],
    ) -> Result<HashMap<Uuid, TaxInstrument>, StoreError> {
        let rows: Vec<(Uuid, String)> =
            sqlx::query_as("select id, tax_instrument from assets where portfolio_id = any($1)")
                .bind(portfolios)
                .fetch_all(&self.pool)
                .await?;
        rows.into_iter()
            .map(|(id, text)| {
                TaxInstrument::parse(&text)
                    .map(|instrument| (id, instrument))
                    .ok_or_else(|| StoreError::from(decode_error(&text)))
            })
            .collect()
    }

    /// Os proventos que o titular recebeu até `today` nas carteiras dele: a
    /// estimativa não é fato, e o provisionado (pagamento no futuro) ainda
    /// não aconteceu.
    pub async fn tax_incomes(
        &self,
        portfolios: &[Uuid],
        today: Date,
    ) -> Result<Vec<TaxIncome>, StoreError> {
        let rows: Vec<IncomeRow> = sqlx::query_as(
            "select asset_id, symbol, display_name, kind, pay_date, gross, withholding
               from income_events
              where portfolio_id = any($1) and source <> 'estimate' and pay_date <= $2
              order by pay_date, created_at, id",
        )
        .bind(portfolios)
        .bind(today)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(TaxIncome {
                    kind: IncomeKind::parse(&row.kind).ok_or_else(|| decode_error(&row.kind))?,
                    asset_id: row.asset_id,
                    symbol: row.symbol,
                    display_name: row.display_name,
                    pay_date: row.pay_date,
                    gross: row.gross,
                    withholding: row.withholding,
                })
            })
            .collect()
    }

    /// O saldo de antes do Prumo do titular.
    pub async fn tax_carryforward(
        &self,
        taxpayer: Uuid,
    ) -> Result<Option<StoredCarryforward>, StoreError> {
        let row: Option<CarryforwardRow> = sqlx::query_as(
            "select year, common_loss, day_trade_loss, real_estate_fund_loss, agribusiness_fund_loss,
                    pending_exchange_darf, pending_capital_gain_darf, abroad_loss
               from tax_carryforward where taxpayer_id = $1",
        )
        .bind(taxpayer)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| StoredCarryforward {
            year: r.year,
            common_loss: r.common_loss,
            day_trade_loss: r.day_trade_loss,
            real_estate_fund_loss: r.real_estate_fund_loss,
            agribusiness_fund_loss: r.agribusiness_fund_loss,
            pending_exchange_darf: r.pending_exchange_darf,
            pending_capital_gain_darf: r.pending_capital_gain_darf,
            abroad_loss: r.abroad_loss,
        }))
    }

    /// Troca o saldo de antes do Prumo do titular. Com `change` (o
    /// assistente), a troca que mudou algum número entra no histórico na mesma
    /// transação, pelo motor de linhas.
    pub async fn set_tax_carryforward(
        &self,
        user: Uuid,
        taxpayer: Uuid,
        value: &StoredCarryforward,
        change: Option<&NewChange<'_>>,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        let key = RowKey::Taxpayer(taxpayer);
        let before = kept_before(&mut tx, change, Kept::Carryforward, &key, Effect::Writes).await?;
        sqlx::query(
            "insert into tax_carryforward
                (user_id, taxpayer_id, year, common_loss, day_trade_loss, real_estate_fund_loss,
                 agribusiness_fund_loss, pending_exchange_darf, pending_capital_gain_darf,
                 abroad_loss, updated_at)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, now())
             on conflict (taxpayer_id) do update set
                year = excluded.year,
                common_loss = excluded.common_loss,
                day_trade_loss = excluded.day_trade_loss,
                real_estate_fund_loss = excluded.real_estate_fund_loss,
                agribusiness_fund_loss = excluded.agribusiness_fund_loss,
                pending_exchange_darf = excluded.pending_exchange_darf,
                pending_capital_gain_darf = excluded.pending_capital_gain_darf,
                abroad_loss = excluded.abroad_loss,
                updated_at = now()",
        )
        .bind(user)
        .bind(taxpayer)
        .bind(value.year)
        .bind(value.common_loss)
        .bind(value.day_trade_loss)
        .bind(value.real_estate_fund_loss)
        .bind(value.agribusiness_fund_loss)
        .bind(value.pending_exchange_darf)
        .bind(value.pending_capital_gain_darf)
        .bind(value.abroad_loss)
        .execute(&mut *tx)
        .await?;
        record_kept(&mut tx, change, before).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Os DARFs do titular marcados como pagos num ano.
    pub async fn darf_payments(
        &self,
        taxpayer: Uuid,
        year: i32,
    ) -> Result<Vec<DarfPayment>, StoreError> {
        let rows: Vec<PaymentRow> = sqlx::query_as(
            "select year, month, code, amount, paid_at from tax_darf_payments
              where taxpayer_id = $1 and year = $2 order by month, code",
        )
        .bind(taxpayer)
        .bind(year)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| DarfPayment {
                year: r.year,
                month: u8::try_from(r.month).unwrap_or_default(),
                code: r.code,
                amount: r.amount,
                paid_at: r.paid_at,
            })
            .collect())
    }

    /// Marca (ou marca de novo, com o valor de agora) um DARF como pago. Com
    /// `change` (o assistente), a marca que mudou o valor entra no histórico
    /// na mesma transação.
    pub async fn mark_darf_paid(
        &self,
        user: Uuid,
        taxpayer: Uuid,
        period: YearMonth,
        code: &str,
        amount: Decimal,
        change: Option<&NewChange<'_>>,
    ) -> Result<DarfPayment, StoreError> {
        let mut tx = self.pool.begin().await?;
        let key = darf_key(taxpayer, period, code);
        let before = kept_before(&mut tx, change, Kept::DarfPayment, &key, Effect::Writes).await?;
        let row: PaymentRow = sqlx::query_as(
            "insert into tax_darf_payments (user_id, taxpayer_id, year, month, code, amount)
             values ($1, $2, $3, $4, $5, $6)
             on conflict (taxpayer_id, year, month, code) do update set
                amount = excluded.amount, paid_at = now()
             returning year, month, code, amount, paid_at",
        )
        .bind(user)
        .bind(taxpayer)
        .bind(period.year)
        .bind(i16::from(period.month))
        .bind(code)
        .bind(amount)
        .fetch_one(&mut *tx)
        .await?;
        record_kept(&mut tx, change, before).await?;
        tx.commit().await?;
        Ok(DarfPayment {
            year: row.year,
            month: period.month,
            code: row.code,
            amount: row.amount,
            paid_at: row.paid_at,
        })
    }

    /// O IR retido que a pessoa informou para o titular, por mês (todos os
    /// anos).
    pub async fn informed_withholding(
        &self,
        taxpayer: Uuid,
    ) -> Result<BTreeMap<YearMonth, Decimal>, StoreError> {
        let rows: Vec<(i32, i16, Decimal)> = sqlx::query_as(
            "select year, month, amount from tax_withholding_informed where taxpayer_id = $1",
        )
        .bind(taxpayer)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(year, month, amount)| {
                let month = u8::try_from(month).map_err(|_| decode_error(&month.to_string()))?;
                Ok((YearMonth { year, month }, amount))
            })
            .collect()
    }

    /// Grava (ou troca) o IR retido do mês que a pessoa leu na nota. Com
    /// `change` (o assistente), a troca que mudou o valor entra no histórico
    /// na mesma transação.
    pub async fn set_informed_withholding(
        &self,
        user: Uuid,
        taxpayer: Uuid,
        period: YearMonth,
        amount: Decimal,
        change: Option<&NewChange<'_>>,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        let key = withholding_key(taxpayer, period);
        let before = kept_before(&mut tx, change, Kept::Withholding, &key, Effect::Writes).await?;
        sqlx::query(
            "insert into tax_withholding_informed (user_id, taxpayer_id, year, month, amount)
             values ($1, $2, $3, $4, $5)
             on conflict (taxpayer_id, year, month) do update set
                amount = excluded.amount, updated_at = now()",
        )
        .bind(user)
        .bind(taxpayer)
        .bind(period.year)
        .bind(i16::from(period.month))
        .bind(amount)
        .execute(&mut *tx)
        .await?;
        record_kept(&mut tx, change, before).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Volta o mês para a retenção pela regra. `false` se não havia valor.
    /// Com `change` (o assistente), a volta entra no histórico na mesma
    /// transação, com a linha inteira para o desfazer.
    pub async fn clear_informed_withholding(
        &self,
        taxpayer: Uuid,
        period: YearMonth,
        change: Option<&NewChange<'_>>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        let key = withholding_key(taxpayer, period);
        let before = kept_before(&mut tx, change, Kept::Withholding, &key, Effect::Removes).await?;
        let done = sqlx::query(
            "delete from tax_withholding_informed where taxpayer_id = $1 and year = $2 and month = $3",
        )
        .bind(taxpayer)
        .bind(period.year)
        .bind(i16::from(period.month))
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() != 1 {
            return Ok(false);
        }
        record_kept(&mut tx, change, before).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// A Selic de cada mês fechado já guardado (% no mês).
    pub async fn tax_selic(&self) -> Result<BTreeMap<YearMonth, Decimal>, StoreError> {
        let rows: Vec<(Date, Decimal)> =
            sqlx::query_as("select month, rate from tax_selic_monthly order by month")
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .map(|(month, rate)| (YearMonth::of(month), rate.normalize()))
            .collect())
    }

    /// O último mês guardado.
    pub async fn tax_selic_last_month(&self) -> Result<Option<Date>, StoreError> {
        let (last,): (Option<Date>,) = sqlx::query_as("select max(month) from tax_selic_monthly")
            .fetch_one(&self.pool)
            .await?;
        Ok(last)
    }

    /// Grava (ou corrige) a Selic dos meses dados, datados no dia 1º, numa
    /// transação sob o advisory lock da tabela (duas réplicas gravam uma de
    /// cada vez; o resultado é o mesmo).
    pub async fn upsert_tax_selic(&self, values: &[(Date, Decimal)]) -> Result<(), StoreError> {
        if values.is_empty() {
            return Ok(());
        }
        let months: Vec<Date> = values.iter().map(|(month, _)| *month).collect();
        let rates: Vec<Decimal> = values.iter().map(|(_, rate)| *rate).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind("tax_selic_monthly")
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "insert into tax_selic_monthly (month, rate, fetched_at)
             select m, r, now() from unnest($1::date[], $2::numeric[]) as t (m, r)
             on conflict (month) do update set rate = excluded.rate, fetched_at = excluded.fetched_at",
        )
        .bind(&months)
        .bind(&rates)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// CNPJ e razão social das fontes pagadoras, pelo emissor do ticker (as
    /// quatro letras): companhias pelo código CVM que a B3 informa
    /// (`b3_issuer_cvm` → `cvm_companies`), fundos pelo caminho único de
    /// ticker de FII → fundo (`Store::fund_cnpjs`: o CNPJ que a B3 lista, ou o
    /// desempate entre os que declaram o ISIN), com o nome do informe mensal
    /// (ou, sem ele, o da B3). Emissor sem cadastro não volta.
    pub async fn tax_payers(
        &self,
        companies: &[String],
        funds: &[String],
    ) -> Result<(HashMap<String, Payer>, HashMap<String, Payer>), StoreError> {
        let mut by_company = HashMap::new();
        if !companies.is_empty() {
            let rows: Vec<(String, String, String)> = sqlx::query_as(
                "select i.issuer, c.cnpj, c.name
                   from b3_issuer_cvm i
                   join cvm_companies c on c.cvm_code = i.cvm_code
                  where i.issuer = any($1)",
            )
            .bind(companies)
            .fetch_all(&self.pool)
            .await?;
            for (issuer, cnpj, name) in rows {
                by_company.insert(issuer, payer(&cnpj, name, PayerSource::CvmCompany));
            }
        }
        let mut by_fund = HashMap::new();
        if !funds.is_empty() {
            let chosen = self.fund_cnpjs(funds).await?;
            let cnpjs: Vec<&str> = chosen.values().map(|c| c.cnpj.as_str()).collect();
            let names: HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
                "select cnpj, name from cvm_funds where cnpj = any($1)",
            )
            .bind(&cnpjs)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .collect();
            let b3 = self.b3_funds(funds).await?;
            for (issuer, choice) in chosen {
                let entry = match names.get(&choice.cnpj) {
                    Some(name) => payer(&choice.cnpj, name.clone(), PayerSource::CvmFund),
                    None => {
                        let name = b3
                            .get(&issuer)
                            .and_then(|f| f.name.clone())
                            .unwrap_or_default();
                        payer(&choice.cnpj, name, PayerSource::B3Fund)
                    }
                };
                by_fund.insert(issuer, entry);
            }
        }
        Ok((by_company, by_fund))
    }

    /// Tira a marca de pago. `false` se não havia. Com `change` (o
    /// assistente), a ação entra no histórico na mesma transação, com a linha
    /// inteira para o desfazer.
    pub async fn unmark_darf_paid(
        &self,
        taxpayer: Uuid,
        period: YearMonth,
        code: &str,
        change: Option<&NewChange<'_>>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        let key = darf_key(taxpayer, period, code);
        let before = kept_before(&mut tx, change, Kept::DarfPayment, &key, Effect::Removes).await?;
        let done = sqlx::query(
            "delete from tax_darf_payments where taxpayer_id = $1 and year = $2 and month = $3 and code = $4",
        )
        .bind(taxpayer)
        .bind(period.year)
        .bind(i16::from(period.month))
        .bind(code)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() != 1 {
            return Ok(false);
        }
        record_kept(&mut tx, change, before).await?;
        tx.commit().await?;
        Ok(true)
    }
}

/// A chave de um DARF do titular no motor de linhas.
fn darf_key(taxpayer: Uuid, period: YearMonth, code: &str) -> RowKey {
    RowKey::TaxMonth {
        taxpayer,
        year: period.year,
        month: period.month,
        code: Some(code.to_owned()),
    }
}

/// A chave do IR retido informado de um mês do titular.
fn withholding_key(taxpayer: Uuid, period: YearMonth) -> RowKey {
    RowKey::TaxMonth {
        taxpayer,
        year: period.year,
        month: period.month,
        code: None,
    }
}

/// As linhas da chave antes da escrita, só quando o assistente grava
/// (`change`): o motor de linhas do desfazer (`assistant_changes::rows`). O
/// mesmo para o provento e o titular.
pub(super) async fn kept_before(
    conn: &mut PgConnection,
    change: Option<&NewChange<'_>>,
    kept: Kept,
    key: &RowKey,
    effect: Effect,
) -> Result<Option<RowsBefore>, StoreError> {
    match change {
        Some(change) => Ok(Some(
            rows_before(conn, change.user, kept, key, effect).await?,
        )),
        None => Ok(None),
    }
}

/// Depois da escrita, na mesma transação: a ação do assistente no histórico
/// (nada, se as colunas da pessoa ficaram como estavam: `changed: false`).
pub(super) async fn record_kept(
    conn: &mut PgConnection,
    change: Option<&NewChange<'_>>,
    before: Option<RowsBefore>,
) -> Result<(), StoreError> {
    if let (Some(change), Some(before)) = (change, before) {
        record_rows(conn, change, &before).await?;
    }
    Ok(())
}

fn payer(cnpj: &str, name: String, source: PayerSource) -> Payer {
    Payer {
        cnpj: format_cnpj(cnpj),
        name: name.trim().to_owned(),
        source,
    }
}
