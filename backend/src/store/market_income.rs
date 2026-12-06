//! A renda por cota de quem está fora da carteira (`market_income`, migração
//! 0058): o rendimento do cenário de cada papel, calculado pela mesma função
//! da carteira (`domain::strategy::yields`) e guardado para a régua e a cesta
//! lerem sem refazer a conta. Dado de mercado, igual para todo mundo.
//!
//! Quem grava troca só as linhas do seu (mercado, tipo), numa transação: a
//! frente D as ações, units e FIIs da B3; a F os ETFs da B3 (`PaperKind::Etf`);
//! a G os papéis dos EUA (`IncomeMarket::Us`). O contrato está em
//! `metas-pesquisa/contrato-f2.md` (seção "Frente D").

use std::collections::HashMap;
use std::str::FromStr;

use rust_decimal::Decimal;
use serde_json::{json, Value};
use time::{Date, OffsetDateTime};

use super::{Store, StoreError};
use crate::domain::income_auto::CashAnnouncement;
use crate::domain::strategy::yields::{Mark, RecentSource, ScenarioIncome, MAX_WINDOWS};

/// O mercado do papel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IncomeMarket {
    B3,
    Us,
}

impl IncomeMarket {
    pub fn as_str(self) -> &'static str {
        match self {
            IncomeMarket::B3 => "b3",
            IncomeMarket::Us => "us",
        }
    }

    /// A moeda dos valores por cota guardados. A dos EUA fica em dólar: o
    /// leitor converte pelo câmbio do preço que mostra, e o rendimento não
    /// mistura o dólar da rodada com o do pedido (conferência C-9).
    pub fn currency(self) -> &'static str {
        match self {
            IncomeMarket::B3 => "BRL",
            IncomeMarket::Us => "USD",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "b3" => Some(IncomeMarket::B3),
            "us" => Some(IncomeMarket::Us),
            _ => None,
        }
    }
}

/// O tipo do papel, que diz quem grava a linha (e o `kind` das linhas da
/// cesta: `stock`, `unit`, `fund`, `etf`, `reit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperKind {
    /// Ação (B3: frente D; EUA: frente G).
    Stock,
    /// Unit da B3 (frente D).
    Unit,
    /// FII da B3 (frente D).
    Fund,
    /// ETF (B3: frente F; EUA: frente G).
    Etf,
    /// REIT dos EUA (frente G).
    Reit,
}

impl PaperKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PaperKind::Stock => "stock",
            PaperKind::Unit => "unit",
            PaperKind::Fund => "fund",
            PaperKind::Etf => "etf",
            PaperKind::Reit => "reit",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            PaperKind::Stock,
            PaperKind::Unit,
            PaperKind::Fund,
            PaperKind::Etf,
            PaperKind::Reit,
        ]
        .into_iter()
        .find(|k| k.as_str() == value)
    }
}

/// A renda por cota de um papel, como `market_income` guarda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketIncome {
    pub market: IncomeMarket,
    /// O código sem sufixo do provedor (`KNRI11`, `AAPL`).
    pub symbol: String,
    pub kind: PaperKind,
    /// O resultado de `yields::scenario` (ou `scenario_of`), inteiro.
    pub income: ScenarioIncome,
    pub recent_source: RecentSource,
    /// Quando o histórico longo (Yahoo) foi lido; `None`: ainda não
    /// (`history_pending`).
    pub history_fetched_at: Option<OffsetDateTime>,
    pub computed_at: OffsetDateTime,
}

/// Um papel do universo da B3 na tabela do rastreador: código, tipo
/// (`stock`, `unit`, `fund`) e ISIN.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UniversePaper {
    pub symbol: String,
    pub kind: String,
    pub isin: String,
}

fn decimal_json(value: Decimal) -> Value {
    Value::String(value.normalize().to_string())
}

fn json_decimal(value: &Value) -> Option<Decimal> {
    match value {
        Value::String(text) => Decimal::from_str(text).ok(),
        Value::Number(number) => Decimal::from_str(&number.to_string()).ok(),
        _ => None,
    }
}

/// Uma marca como o banco guarda: o código e o número dela.
pub fn mark_json(mark: &Mark) -> Value {
    let code = mark.code();
    match mark {
        Mark::ShortHistory { years } => json!({ "code": code, "years": years }),
        Mark::Cut { percent } | Mark::Grew { percent } => {
            json!({ "code": code, "percent": decimal_json(*percent) })
        }
        Mark::OutlierYear { window } => json!({ "code": code, "window": window }),
        Mark::SourcesDisagree { yahoo, b3 } => {
            json!({ "code": code, "yahoo": decimal_json(*yahoo), "b3": decimal_json(*b3) })
        }
        Mark::AmortizationExcluded { amount } => {
            json!({ "code": code, "amount": decimal_json(*amount) })
        }
        Mark::HistoryPending
        | Mark::NoSourceHistory
        | Mark::InsufficientHistory
        | Mark::NeverPaid
        | Mark::Stopped
        | Mark::Falling
        | Mark::Rising
        | Mark::TaxCompositionUnknown
        | Mark::TaxNotDeducted
        | Mark::EtfTaxByDuration => json!({ "code": code }),
    }
}

/// A marca lida de volta. Código que este binário não conhece (de uma versão
/// mais nova) fica de fora.
pub fn json_mark(value: &Value) -> Option<Mark> {
    let number = |key: &str| value.get(key).and_then(json_decimal);
    let small = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u8::try_from(n).ok())
    };
    Some(match value.get("code")?.as_str()? {
        "short_history" => Mark::ShortHistory {
            years: small("years")?,
        },
        "history_pending" => Mark::HistoryPending,
        "no_source_history" => Mark::NoSourceHistory,
        "insufficient_history" => Mark::InsufficientHistory,
        "never_paid" => Mark::NeverPaid,
        "stopped" => Mark::Stopped,
        "cut" => Mark::Cut {
            percent: number("percent")?,
        },
        "grew" => Mark::Grew {
            percent: number("percent")?,
        },
        "falling" => Mark::Falling,
        "rising" => Mark::Rising,
        "outlier_year" => Mark::OutlierYear {
            window: small("window")?,
        },
        "sources_disagree" => Mark::SourcesDisagree {
            yahoo: number("yahoo")?,
            b3: number("b3")?,
        },
        "amortization_excluded" => Mark::AmortizationExcluded {
            amount: number("amount")?,
        },
        "tax_composition_unknown" => Mark::TaxCompositionUnknown,
        "tax_not_deducted" => Mark::TaxNotDeducted,
        "etf_tax_by_duration" => Mark::EtfTaxByDuration,
        _ => return None,
    })
}

fn months_json(months: &[Decimal; 12]) -> Value {
    Value::Array(months.iter().map(|m| decimal_json(*m)).collect())
}

fn json_months(value: &Value) -> [Decimal; 12] {
    let mut out = [Decimal::ZERO; 12];
    if let Some(items) = value.as_array() {
        for (slot, item) in out.iter_mut().zip(items) {
            *slot = json_decimal(item).unwrap_or_default();
        }
    }
    out
}

fn years_json(windows: &[Option<Decimal>; MAX_WINDOWS]) -> Value {
    Value::Array(
        windows
            .iter()
            .map(|w| w.map_or(Value::Null, decimal_json))
            .collect(),
    )
}

fn json_years(value: &Value) -> [Option<Decimal>; MAX_WINDOWS] {
    let mut out = [None; MAX_WINDOWS];
    if let Some(items) = value.as_array() {
        for (slot, item) in out.iter_mut().zip(items) {
            *slot = json_decimal(item);
        }
    }
    out
}

/// A amortização que saiu da janela 0 (está nas marcas).
fn amortization(income: &ScenarioIncome) -> Decimal {
    income
        .marks
        .iter()
        .find_map(|m| match m {
            Mark::AmortizationExcluded { amount } => Some(*amount),
            _ => None,
        })
        .unwrap_or_default()
}

#[derive(sqlx::FromRow)]
struct IncomeRow {
    market: String,
    symbol: String,
    kind: String,
    windows: i16,
    years: sqlx::types::Json<Value>,
    average_gross: Decimal,
    recent_gross: Decimal,
    net_factor: Decimal,
    unit_net: Decimal,
    recent_net: Decimal,
    months: sqlx::types::Json<Value>,
    months_12m: sqlx::types::Json<Value>,
    jcp_share: Decimal,
    first_payment: Option<Date>,
    marks: sqlx::types::Json<Value>,
    recent_source: String,
    history_fetched_at: Option<OffsetDateTime>,
    computed_at: OffsetDateTime,
}

const INCOME_COLUMNS: &str = "market, symbol, kind, windows, years, average_gross, recent_gross,
    net_factor, unit_net, recent_net, months, months_12m, jcp_share, first_payment, marks,
    recent_source, history_fetched_at, computed_at";

fn read_row(row: IncomeRow) -> Option<MarketIncome> {
    let IncomeRow {
        market,
        symbol,
        kind,
        windows,
        years,
        average_gross,
        recent_gross,
        net_factor,
        unit_net,
        recent_net,
        months,
        months_12m,
        jcp_share,
        first_payment,
        marks,
        recent_source,
        history_fetched_at,
        computed_at,
    } = row;
    let marks: Vec<Mark> = marks
        .0
        .as_array()
        .map(|items| items.iter().filter_map(json_mark).collect())
        .unwrap_or_default();
    // Sem histórico na fonte única: a coluna guarda zero, o rendimento não
    // tem número.
    let without_history = windows == 0 && marks.contains(&Mark::NoSourceHistory);
    Some(MarketIncome {
        market: IncomeMarket::parse(&market)?,
        symbol,
        kind: PaperKind::parse(&kind)?,
        income: ScenarioIncome {
            windows: json_years(&years.0),
            count: u8::try_from(windows).ok()?,
            average_gross: average_gross.normalize(),
            recent_gross: recent_gross.normalize(),
            net_factor: net_factor.normalize(),
            unit: (!without_history).then(|| unit_net.normalize()),
            unit_12m: recent_net.normalize(),
            months: json_months(&months.0),
            months_12m: json_months(&months_12m.0),
            jcp_share: jcp_share.normalize(),
            first_payment,
            marks,
        },
        recent_source: RecentSource::parse(&recent_source)?,
        history_fetched_at,
        computed_at,
    })
}

/// O que cabe numa coluna `numeric(24, 12)` (a conta pode ter mais casas).
fn fit(value: Decimal) -> Decimal {
    value.round_dp(12)
}

/// O que cabe numa coluna `numeric(7, 6)`.
fn fit_ratio(value: Decimal) -> Decimal {
    value.clamp(Decimal::ZERO, Decimal::ONE).round_dp(6)
}

/// A última rodada da renda por cota do universo (`market_income_runs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomeRun {
    /// A impressão do dado com que ela rodou.
    pub fingerprint: String,
    pub computed_at: OffsetDateTime,
    /// Quantas linhas gravou (ações, units, FIIs e ETFs da B3).
    pub rows: i32,
}

impl Store {
    /// A última rodada da renda por cota do universo; `None` se nunca rodou
    /// (o banco logo depois do deploy que criou `market_income_runs`).
    pub async fn market_income_run(&self) -> Result<Option<IncomeRun>, StoreError> {
        let row: Option<(String, OffsetDateTime, i32)> = sqlx::query_as(
            "select fingerprint, computed_at, row_count from market_income_runs where id",
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(fingerprint, computed_at, rows)| IncomeRun {
            fingerprint,
            computed_at,
            rows,
        }))
    }

    /// Grava a rodada que terminou.
    pub async fn finish_market_income_run(&self, run: &IncomeRun) -> Result<(), StoreError> {
        sqlx::query(
            "insert into market_income_runs (id, fingerprint, computed_at, row_count)
             values (true, $1, $2, $3)
             on conflict (id) do update
                set fingerprint = excluded.fingerprint, computed_at = excluded.computed_at,
                    row_count = excluded.row_count",
        )
        .bind(&run.fingerprint)
        .bind(run.computed_at)
        .bind(run.rows)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Quantas linhas da B3 (ações, units, FIIs e ETFs) `market_income` tem.
    pub async fn b3_market_income_rows(&self) -> Result<i64, StoreError> {
        let (count,): (i64,) =
            sqlx::query_as("select count(*) from market_income where market = 'b3'")
                .fetch_one(&self.pool)
                .await?;
        Ok(count)
    }

    /// Uma impressão **do conteúdo** do que a renda por cota do universo lê:
    /// os papéis da tabela do rastreador, os anúncios da B3 (em dinheiro e em
    /// ações), quantos emissores a B3 já leu, o histórico do Yahoo (a soma, a
    /// contagem e a data mais nova dos proventos, os papéis lidos e os que o
    /// provedor não tem) e o dado dos ETFs da B3
    /// (`Store::etf_universe_fingerprint`). Uma releitura que não trouxe nada
    /// novo não muda a impressão; o dia entra pela tarefa (as janelas andam com
    /// ele).
    pub async fn market_income_fingerprint(&self) -> Result<String, StoreError> {
        let etf = self.etf_universe_fingerprint().await?;
        let (print,): (Option<String>,) = sqlx::query_as(
            "select concat_ws('|',
                (select md5(coalesce(string_agg(
                    concat_ws(':', symbol, kind, isin), ',' order by symbol), ''))
                   from market_screen),
                (select md5(coalesce(string_agg(
                    concat_ws(':', isin, record_date, label, rate, pay_date),
                    ',' order by isin, record_date, label, rate, pay_date), ''))
                   from market_dividends),
                (select md5(coalesce(string_agg(
                    concat_ws(':', isin, record_date, label, factor, approved_on),
                    ',' order by isin, record_date, label, factor, approved_on), ''))
                   from market_stock_events),
                (select count(*)::text from market_issuers where fetched_at is not null),
                (select concat_ws(':', count(*), sum(amount), max(ex_date)) from dividend_history),
                (select count(*)::text from dividend_fetches),
                (select md5(coalesce(string_agg(symbol, ',' order by symbol), ''))
                   from dividend_misses))",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(format!("{}|{etf}", print.unwrap_or_default()))
    }
    /// Troca, numa transação, as linhas de `market_income` do `market` com
    /// tipo em `kinds` pelas de `rows`: o papel que saiu do universo sai daqui
    /// junto, e quem lê no meio vê a troca inteira ou nada. Linhas de outro
    /// tipo (as de outra frente) ficam intocadas. Linha de `rows` com mercado
    /// ou tipo fora do pedido é recusada. Devolve quantas gravou.
    pub async fn replace_market_income(
        &self,
        market: IncomeMarket,
        kinds: &[PaperKind],
        rows: &[MarketIncome],
    ) -> Result<usize, StoreError> {
        if let Some(stray) = rows
            .iter()
            .find(|r| r.market != market || !kinds.contains(&r.kind))
        {
            return Err(StoreError::Invalid(format!(
                "renda por cota de {} fora de {}/{:?}",
                stray.symbol,
                market.as_str(),
                kinds
            )));
        }
        let kinds: Vec<&str> = kinds.iter().map(|k| k.as_str()).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(format!("market_income:{}", market.as_str()))
            .execute(&mut *tx)
            .await?;
        sqlx::query("delete from market_income where market = $1 and kind = any($2)")
            .bind(market.as_str())
            .bind(&kinds)
            .execute(&mut *tx)
            .await?;
        for chunk in rows.chunks(200) {
            let mut builder: sqlx::QueryBuilder<sqlx::Postgres> = sqlx::QueryBuilder::new(format!(
                "insert into market_income ({INCOME_COLUMNS}, amortization) "
            ));
            builder.push_values(chunk, |mut b, row| {
                let income = &row.income;
                b.push_bind(row.market.as_str())
                    .push_bind(row.symbol.clone())
                    .push_bind(row.kind.as_str())
                    .push_bind(i16::from(income.count.min(5)))
                    .push_bind(sqlx::types::Json(years_json(&income.windows)))
                    .push_bind(fit(income.average_gross))
                    .push_bind(fit(income.recent_gross))
                    .push_bind(fit_ratio(income.net_factor))
                    .push_bind(fit(income.unit.unwrap_or_default()))
                    .push_bind(fit(income.unit_12m))
                    .push_bind(sqlx::types::Json(months_json(&income.months)))
                    .push_bind(sqlx::types::Json(months_json(&income.months_12m)))
                    .push_bind(fit_ratio(income.jcp_share))
                    .push_bind(income.first_payment)
                    .push_bind(sqlx::types::Json(Value::Array(
                        income.marks.iter().map(mark_json).collect(),
                    )))
                    .push_bind(row.recent_source.as_str())
                    .push_bind(row.history_fetched_at)
                    .push_bind(row.computed_at)
                    .push_bind(fit(amortization(income)));
            });
            builder.build().execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(rows.len())
    }

    /// A renda por cota dos símbolos de um mercado, por símbolo. Linha com
    /// tipo ou fonte que este binário não conhece fica de fora.
    pub async fn market_income(
        &self,
        market: IncomeMarket,
        symbols: &[String],
    ) -> Result<HashMap<String, MarketIncome>, StoreError> {
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<IncomeRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "select {INCOME_COLUMNS} from market_income where market = $1 and symbol = any($2)"
        )))
        .bind(market.as_str())
        .bind(symbols)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(read_row)
            .map(|r| (r.symbol.clone(), r))
            .collect())
    }

    /// Todas as linhas de um mercado com tipo em `kinds`, pelo símbolo.
    pub async fn market_income_of_kind(
        &self,
        market: IncomeMarket,
        kinds: &[PaperKind],
    ) -> Result<Vec<MarketIncome>, StoreError> {
        let kinds: Vec<&str> = kinds.iter().map(|k| k.as_str()).collect();
        let rows: Vec<IncomeRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "select {INCOME_COLUMNS} from market_income
              where market = $1 and kind = any($2) order by symbol"
        )))
        .bind(market.as_str())
        .bind(&kinds)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().filter_map(read_row).collect())
    }

    /// Os papéis da tabela do rastreador (ações, units e FIIs da B3), pelo
    /// código: o universo da renda por cota e das respostas automáticas.
    pub async fn universe_papers(&self) -> Result<Vec<UniversePaper>, StoreError> {
        let rows: Vec<(String, String, String)> =
            sqlx::query_as("select symbol, kind, isin from market_screen order by symbol")
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .map(|(symbol, kind, isin)| UniversePaper { symbol, kind, isin })
            .collect())
    }

    /// Os anúncios em dinheiro do universo (`market_dividends`, com o rótulo
    /// e o pagamento) de cada ISIN, com data com a partir de `since`.
    pub async fn market_cash_announcements(
        &self,
        isins: &[String],
        since: Date,
    ) -> Result<HashMap<String, Vec<CashAnnouncement>>, StoreError> {
        if isins.is_empty() {
            return Ok(HashMap::new());
        }
        type Row = (String, String, String, Date, Decimal, Option<Date>);
        let rows: Vec<Row> = sqlx::query_as(
            "select issuer, isin, label, record_date, rate, pay_date
               from market_dividends where isin = any($1) and record_date >= $2
              order by isin, record_date, label, rate, pay_date",
        )
        .bind(isins)
        .bind(since)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, Vec<CashAnnouncement>> = HashMap::new();
        for (issuer, isin, label, record_date, rate, pay_date) in rows {
            out.entry(isin.clone()).or_default().push(CashAnnouncement {
                issuer,
                isin,
                label,
                record_date,
                rate: rate.normalize(),
                pay_date,
                approved_on: None,
                related_to: None,
            });
        }
        Ok(out)
    }

    /// Os papéis do universo da B3 no Yahoo (`KNRI11.SA`) e quando o
    /// histórico de proventos de cada um foi lido (`None`: nunca), para a
    /// rodada semanal do universo em `crate::income`.
    pub async fn universe_dividend_fetches(
        &self,
    ) -> Result<Vec<(String, Option<OffsetDateTime>)>, StoreError> {
        Ok(sqlx::query_as(
            "select s.symbol || '.SA', f.fetched_at
               from market_screen s
               left join dividend_fetches f on f.symbol = s.symbol || '.SA'
              order by 1",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Quando cada emissor do universo foi lido com sucesso na B3.
    pub async fn market_issuer_fetches(
        &self,
        issuers: &[String],
    ) -> Result<HashMap<String, OffsetDateTime>, StoreError> {
        if issuers.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(String, OffsetDateTime)> = sqlx::query_as(
            "select issuer, fetched_at from market_issuers
              where issuer = any($1) and fetched_at is not null",
        )
        .bind(issuers)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn every_mark_round_trips_and_an_unknown_one_is_dropped() {
        let marks = [
            Mark::ShortHistory { years: 3 },
            Mark::HistoryPending,
            Mark::InsufficientHistory,
            Mark::NeverPaid,
            Mark::Stopped,
            Mark::Cut {
                percent: dec!(-47.06),
            },
            Mark::Grew {
                percent: dec!(83.33),
            },
            Mark::Falling,
            Mark::Rising,
            Mark::OutlierYear { window: 2 },
            Mark::SourcesDisagree {
                yahoo: dec!(12.000000000001),
                b3: dec!(1.2),
            },
            Mark::AmortizationExcluded { amount: dec!(0.35) },
            Mark::TaxCompositionUnknown,
            Mark::TaxNotDeducted,
        ];
        for mark in marks {
            assert_eq!(json_mark(&mark_json(&mark)), Some(mark), "{mark:?}");
        }
        assert_eq!(json_mark(&json!({ "code": "nova_marca" })), None);
        assert_eq!(json_mark(&json!({ "code": "cut" })), None);
    }

    #[test]
    fn windows_and_months_keep_every_digit_and_the_gaps() {
        let windows = [Some(dec!(1.123456789012)), Some(dec!(0)), None, None, None];
        assert_eq!(json_years(&years_json(&windows)), windows);
        let mut months = [Decimal::ZERO; 12];
        months[4] = dec!(0.55);
        months[10] = dec!(0.000000000001);
        assert_eq!(json_months(&months_json(&months)), months);
        // Número em vez de texto (gravado à mão) também é lido.
        assert_eq!(json_decimal(&json!(1.5)), Some(dec!(1.5)));
        assert_eq!(json_months(&Value::Null), [Decimal::ZERO; 12]);
    }

    #[test]
    fn kinds_and_markets_parse_back() {
        for kind in [
            PaperKind::Stock,
            PaperKind::Unit,
            PaperKind::Fund,
            PaperKind::Etf,
            PaperKind::Reit,
        ] {
            assert_eq!(PaperKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(PaperKind::parse("bdr"), None);
        assert_eq!(IncomeMarket::parse("us"), Some(IncomeMarket::Us));
        assert_eq!(IncomeMarket::parse("eu"), None);
        assert_eq!(fit_ratio(dec!(1.2)), Decimal::ONE);
        assert_eq!(fit(dec!(0.1234567890123456)), dec!(0.123456789012));
    }
}
