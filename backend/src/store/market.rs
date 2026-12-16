//! Mercado no Postgres (migração 0041): os pregões da COTAHIST, os emissores
//! do universo na B3, a tabela pronta do rastreador, os seguidos e os filtros
//! guardados. Regra pura em `domain::market`; tarefa em `crate::market`.
//!
//! Toda escrita da tarefa é uma transação curta com `pg_advisory_xact_lock`, e
//! a vez de cada réplica é uma reserva (`claimed_until`), como nos fundamentos.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rust_decimal::Decimal;
use sqlx::{FromRow, PgConnection, Postgres, QueryBuilder};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::assistant_changes::rows::{record_rows, rows_before, Effect, Kept, RowKey};
use super::assistant_changes::{record_change, NewChange};
use super::market_returns::gaps_of;
use super::{decode_error, lock_user, ListAdd, Store, StoreError};
use crate::domain::income::today_in_brazil;
use crate::domain::income_auto::{CashAnnouncement, StockAnnouncement};
use crate::domain::market::{
    CashDividend, Criteria, Direction, Indicator, Kind, ScreenRow, SessionQuote, SortField,
    SortKey, Universe, UNIVERSE_VERSION,
};
use crate::domain::returns::{
    b3_coverage, extend_b3_coverage, AssetReturn, ReturnPeriod, SessionStatus, Sessions, Window,
};

fn pg_interval(duration: time::Duration) -> String {
    format!("{} seconds", duration.whole_seconds())
}

pub(super) async fn lock(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    key: &str,
) -> Result<(), StoreError> {
    sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(format!("market:{key}"))
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// A cobertura dos proventos da B3 guardada para o emissor e o dia da última
/// leitura (`None`: nunca lido). Sem a cobertura guardada (gravada por uma
/// versão anterior), a conta de uma leitura só (`b3_coverage`).
async fn previous_b3_coverage(
    conn: &mut PgConnection,
    issuer: &str,
) -> Result<Option<(Date, Date)>, StoreError> {
    let row: Option<(Option<Date>, Option<Date>, OffsetDateTime)> = sqlx::query_as(
        "select i.dividends_since,
                (select min(d.record_date) from market_dividends d where d.issuer = i.issuer),
                i.fetched_at
           from market_issuers i
          where i.issuer = $1 and i.fetched_at is not null",
    )
    .bind(issuer)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|(since, oldest, fetched_at)| {
        let last_read = today_in_brazil(fetched_at);
        (
            since.unwrap_or_else(|| b3_coverage(oldest, last_read)),
            last_read,
        )
    }))
}

/// O que se sabe de um pregão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionState {
    pub status: String,
    pub attempted_at: Option<OffsetDateTime>,
    /// O pregão tem os ETFs guardados ([`ETF_STORED`]); `false` num pregão
    /// lido por uma versão anterior, que deixava o ETF de fora, ou cujo
    /// volume de ETF uma versão anterior apagou.
    pub etf_read: bool,
    /// Quantas vezes a B3 respondeu que não há arquivo do dia
    /// (`domain::returns::ABSENT_TRIES`).
    pub absent_tries: i32,
    /// A versão do universo com que o pregão foi lido
    /// (`domain::market::UNIVERSE_VERSION`; 1 no lido antes da coluna).
    pub universe_version: i16,
}

/// Se o pregão `s` (de `market_sessions`) tem os ETFs guardados: lido para
/// eles e, quando gravou algum, com as linhas ainda em `etf_sessions` (uma
/// réplica da versão anterior apagava o que passava de 120 dias).
pub(super) const ETF_STORED: &str = "(s.etf_read and not (coalesce(s.etf_rows, 0) > 0
     and not exists (select 1 from etf_sessions e where e.trade_date = s.trade_date)))";

/// A versão do universo com que o pregão `s` foi lido (nulo, lido antes da
/// coluna da migração 0079: a 1).
const UNIVERSE_OF: &str = "coalesce(s.universe_version, 1)::smallint";

/// Um pregão lido de `market_sessions`: data, estado, quando, os ETFs
/// guardados, as respostas sem arquivo e a versão do universo.
type SessionRow = (Date, String, Option<OffsetDateTime>, bool, i32, i16);

type IssuerStateRow = (
    String,
    Option<OffsetDateTime>,
    Option<OffsetDateTime>,
    Option<String>,
);

/// O que se sabe de um emissor do universo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuerState {
    pub fetched_at: Option<OffsetDateTime>,
    pub attempted_at: Option<OffsetDateTime>,
    pub failed: bool,
}

fn issuer_state(
    (issuer, fetched_at, attempted_at, error): IssuerStateRow,
) -> (String, IssuerState) {
    (
        issuer,
        IssuerState {
            fetched_at,
            attempted_at,
            failed: error.is_some(),
        },
    )
}

/// O que a página do emissor na B3 diz, pronto para gravar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuerFacts {
    pub venue: &'static str,
    pub trading_name: Option<String>,
    pub total_shares: Option<Decimal>,
    /// Só companhia: o código CVM, que vai para `b3_issuer_cvm`.
    pub cvm_code: Option<i32>,
    pub cash: Vec<CashAnnouncement>,
    /// Bonificação, desdobramento e grupamento: o DY do rastreador divide
    /// cada provento por eles (docs/mercado.md).
    pub stock: Vec<StockAnnouncement>,
}

/// Um papel nos últimos pregões: o último fechamento, o anterior e o volume.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct UniverseQuote {
    pub symbol: String,
    pub isin: String,
    pub kind: String,
    pub short_name: String,
    pub traded: Decimal,
    pub close: Option<Decimal>,
    pub close_date: Option<Date>,
    pub previous_close: Option<Decimal>,
}

/// O emissor lido na B3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuerRecord {
    pub trading_name: Option<String>,
    pub total_shares: Option<Decimal>,
}

/// Quando a tabela do rastreador foi refeita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRun {
    pub computed_at: Option<OffsetDateTime>,
    pub session: Option<Date>,
}

/// As opções de setor e segmento de uma tabela, com quantos papéis cada uma
/// tem (para a pessoa escolher, nunca para ordenar por "melhor").
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facets {
    pub sectors: Vec<(String, i64)>,
    pub segments: Vec<(String, i64)>,
    pub total: i64,
    /// Papéis da tabela (antes dos critérios) com a valorização no período
    /// ainda à espera do histórico (`history_pending`, ou sem cálculo).
    pub returns_pending: i64,
}

/// Quantos filtros guardados a pessoa pode ter.
pub const MAX_SAVED_SCREENS: i64 = 50;

/// Um filtro guardado.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedScreen {
    pub id: Uuid,
    pub name: String,
    pub criteria: serde_json::Value,
    pub created_at: OffsetDateTime,
}

/// Uma linha do Rastreador com o retorno no período do pedido.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenLine {
    /// A linha, com os três do retorno no período em `values` e `gaps`
    /// ([`ScreenRow::set_returns`]).
    pub row: ScreenRow,
    /// O retorno guardado do papel no período (`None`: ainda não calculado).
    pub returns: Option<AssetReturn>,
}

/// As colunas de indicador de `market_screen`, na ordem de [`Indicator::ALL`].
const SCREEN_COLUMNS: &str =
    "symbol, kind, issuer, isin, name, price, price_date, previous_close, \
     liquidity, sessions, sector, subsector, segment, price_to_earnings, price_to_book, \
     dividend_yield, roe, net_margin, ebitda_margin, net_debt_to_ebitda, net_debt_to_equity, \
     revenue_cagr, earnings_cagr, market_cap, vacancy, net_assets, earnings_per_share, \
     book_value_per_share, dividends_12m, judicial_recovery, gaps";

#[derive(FromRow)]
struct ScreenDbRow {
    symbol: String,
    kind: String,
    issuer: String,
    isin: String,
    name: String,
    price: Decimal,
    price_date: Date,
    previous_close: Option<Decimal>,
    liquidity: Option<Decimal>,
    sessions: i32,
    sector: Option<String>,
    subsector: Option<String>,
    segment: Option<String>,
    price_to_earnings: Option<Decimal>,
    price_to_book: Option<Decimal>,
    dividend_yield: Option<Decimal>,
    roe: Option<Decimal>,
    net_margin: Option<Decimal>,
    ebitda_margin: Option<Decimal>,
    net_debt_to_ebitda: Option<Decimal>,
    net_debt_to_equity: Option<Decimal>,
    revenue_cagr: Option<Decimal>,
    earnings_cagr: Option<Decimal>,
    market_cap: Option<Decimal>,
    vacancy: Option<Decimal>,
    net_assets: Option<Decimal>,
    earnings_per_share: Option<Decimal>,
    book_value_per_share: Option<Decimal>,
    dividends_12m: Option<Decimal>,
    judicial_recovery: Option<bool>,
    gaps: sqlx::types::Json<BTreeMap<String, String>>,
}

impl ScreenDbRow {
    fn into_row(self) -> Result<ScreenRow, StoreError> {
        let kind = Kind::parse(&self.kind).ok_or_else(|| decode_error(&self.kind))?;
        let mut values = BTreeMap::new();
        let columns = [
            (Indicator::Price, Some(self.price)),
            (Indicator::Liquidity, self.liquidity),
            (Indicator::PriceToEarnings, self.price_to_earnings),
            (Indicator::PriceToBook, self.price_to_book),
            (Indicator::DividendYield, self.dividend_yield),
            (Indicator::Roe, self.roe),
            (Indicator::NetMargin, self.net_margin),
            (Indicator::EbitdaMargin, self.ebitda_margin),
            (Indicator::NetDebtToEbitda, self.net_debt_to_ebitda),
            (Indicator::NetDebtToEquity, self.net_debt_to_equity),
            (Indicator::RevenueCagr, self.revenue_cagr),
            (Indicator::EarningsCagr, self.earnings_cagr),
            (Indicator::MarketCap, self.market_cap),
            (Indicator::Vacancy, self.vacancy),
            (Indicator::NetAssets, self.net_assets),
        ];
        for (indicator, value) in columns {
            if let Some(value) = value {
                values.insert(indicator, value.normalize());
            }
        }
        let gaps = self
            .gaps
            .0
            .into_iter()
            .filter_map(|(key, gap)| Indicator::parse(&key).map(|i| (i, gap)))
            .collect();
        Ok(ScreenRow {
            symbol: self.symbol,
            kind,
            issuer: self.issuer,
            isin: self.isin,
            name: self.name,
            price: self.price.normalize(),
            price_date: self.price_date,
            previous_close: self.previous_close.map(|d| d.normalize()),
            liquidity: self.liquidity.map(|d| d.normalize()),
            sessions: self.sessions,
            sector: self.sector,
            subsector: self.subsector,
            segment: self.segment,
            values,
            gaps,
            earnings_per_share: self.earnings_per_share.map(|d| d.normalize()),
            book_value_per_share: self.book_value_per_share.map(|d| d.normalize()),
            dividends_12m: self.dividends_12m.map(|d| d.normalize()),
            total_shares: None,
            judicial_recovery: self.judicial_recovery,
        })
    }
}

/// As colunas do retorno no período que a consulta do Rastreador lê da
/// origem de [`push_screen_source`].
const RETURN_COLUMNS: &str = "price_return, total_return, r_base_date, r_end_date, \
     r_base_price_date, r_base_close, r_price_date, r_close, r_split_factor, r_dividends, r_gaps";

/// A linha do Rastreador com as colunas do retorno no período.
#[derive(FromRow)]
struct ScreenLineDbRow {
    #[sqlx(flatten)]
    screen: ScreenDbRow,
    price_return: Option<Decimal>,
    total_return: Option<Decimal>,
    r_base_date: Option<Date>,
    r_end_date: Option<Date>,
    r_base_price_date: Option<Date>,
    r_base_close: Option<Decimal>,
    r_price_date: Option<Date>,
    r_close: Option<Decimal>,
    r_split_factor: Option<Decimal>,
    r_dividends: Option<Decimal>,
    r_gaps: Option<sqlx::types::Json<serde_json::Value>>,
}

impl ScreenLineDbRow {
    fn into_line(
        self,
        period: ReturnPeriod,
        excess_over: Option<Decimal>,
    ) -> Result<ScreenLine, StoreError> {
        let mut row = self.screen.into_row()?;
        let returns = match (self.r_base_date, self.r_end_date) {
            (Some(base_date), Some(end_date)) => Some(AssetReturn {
                window: Window {
                    period,
                    base_date,
                    end_date,
                },
                base_price_date: self.r_base_price_date,
                base_close: self.r_base_close.map(|d| d.normalize()),
                price_date: self.r_price_date,
                close: self.r_close.map(|d| d.normalize()),
                split_factor: self.r_split_factor.map(|d| d.normalize()),
                dividends: self.r_dividends.map(|d| d.normalize()),
                // A tabela não mostra a lista: só o perfil do ativo a lê.
                dividend_items: None,
                price_return: self.price_return.map(|d| d.normalize()),
                total_return: self.total_return.map(|d| d.normalize()),
                gaps: self.r_gaps.map(|g| gaps_of(&g.0)).unwrap_or_default(),
            }),
            _ => None,
        };
        row.set_returns(returns.as_ref(), excess_over);
        Ok(ScreenLine { row, returns })
    }
}

/// A origem da consulta do Rastreador: `market_screen` com o retorno do
/// período pedido (`market_returns`, pela chave) e o `excess_return` feito
/// aqui, o retorno total menos `excess_over` (nulo sem ele). Os critérios e a
/// ordem leem os três do retorno como qualquer indicador.
fn push_screen_source(
    builder: &mut QueryBuilder<Postgres>,
    period: ReturnPeriod,
    window: Option<Window>,
    excess_over: Option<Decimal>,
) {
    builder.push(" from (select s.*, r.price_return, r.total_return, r.total_return - ");
    builder.push_bind(excess_over);
    builder.push(
        "::numeric as excess_return, r.base_date as r_base_date, r.end_date as r_end_date, \
         r.base_price_date as r_base_price_date, r.base_close as r_base_close, \
         r.price_date as r_price_date, r.close as r_close, r.split_factor as r_split_factor, \
         r.dividends as r_dividends, r.gaps as r_gaps \
         from market_screen s left join market_returns r \
         on r.symbol = s.symbol and r.period = ",
    );
    builder.push_bind(period.as_str());
    // Só o retorno da janela da rodada: uma réplica da versão anterior refaz
    // a tabela sem refazer os retornos (sem janela, nenhum).
    builder.push(" and r.base_date = ");
    builder.push_bind(window.map(|w| w.base_date));
    builder.push(" and r.end_date = ");
    builder.push_bind(window.map(|w| w.end_date));
    builder.push(") m");
}

/// O `where` dos critérios, só com nomes de coluna da lista fixa
/// ([`Indicator::column`]) e valores como parâmetro. `hidden`: os papéis que
/// saem do resultado (os benchmarks do pedido com faixa no `excess_return`),
/// na contagem e na página.
fn push_criteria(builder: &mut QueryBuilder<Postgres>, criteria: &Criteria, hidden: &[String]) {
    builder.push(" where kind = any(");
    builder.push_bind(
        criteria
            .universe
            .kinds()
            .iter()
            .map(|k| (*k).to_owned())
            .collect::<Vec<String>>(),
    );
    builder.push(")");
    for (indicator, range) in &criteria.ranges {
        if range.min.is_none() && range.max.is_none() {
            continue;
        }
        let column = indicator.column();
        builder.push(" and (");
        if criteria.include_missing.contains(indicator) {
            builder.push(column).push(" is null or (");
        } else {
            builder.push("(");
        }
        builder.push(column).push(" is not null");
        if let Some(min) = range.min {
            builder
                .push(" and ")
                .push(column)
                .push(" >= ")
                .push_bind(min);
        }
        if let Some(max) = range.max {
            builder
                .push(" and ")
                .push(column)
                .push(" <= ")
                .push_bind(max);
        }
        builder.push("))");
    }
    if !criteria.sectors.is_empty() {
        builder
            .push(" and sector = any(")
            .push_bind(&criteria.sectors)
            .push(")");
    }
    if !criteria.segments.is_empty() {
        builder
            .push(" and segment = any(")
            .push_bind(criteria.segments.clone())
            .push(")");
    }
    if criteria.exclude_judicial_recovery {
        builder.push(" and judicial_recovery is not true");
    }
    if !hidden.is_empty() {
        builder
            .push(" and symbol <> all(")
            .push_bind(hidden.to_vec())
            .push(")");
    }
}

impl Store {
    // ------------------------------------------------------------ pregões --

    /// Os pregões de `[from, to]` na regra do retorno no período: lido, sem
    /// pregão na B3 (`absent`) ou ainda por ler (quem não tem linha também).
    /// `etfs`: para a série dos ETFs, lido só com os ETFs guardados
    /// ([`ETF_STORED`]). `universe`: a versão do universo que o papel pede
    /// (`domain::market::universe_version_of`); o pregão lido com uma anterior
    /// não tem o papel e conta como ainda não lido.
    pub async fn market_session_statuses(
        &self,
        from: Date,
        to: Date,
        etfs: bool,
        universe: i16,
    ) -> Result<Sessions, StoreError> {
        session_statuses(&mut *self.pool.acquire().await?, from, to, etfs, universe).await
    }

    /// O estado dos pregões a partir de `from`.
    pub async fn market_sessions(
        &self,
        from: Date,
    ) -> Result<HashMap<Date, SessionState>, StoreError> {
        let rows: Vec<SessionRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "select trade_date, status, attempted_at, {ETF_STORED}, absent_tries, {UNIVERSE_OF}
               from market_sessions s where trade_date >= $1"
        )))
        .bind(from)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(date, status, attempted_at, etf_read, absent_tries, universe_version)| {
                    (
                        date,
                        SessionState {
                            status,
                            attempted_at,
                            etf_read,
                            absent_tries,
                            universe_version,
                        },
                    )
                },
            )
            .collect())
    }

    /// Reserva a leitura de um pregão e devolve o estado dele lido na mesma
    /// consulta que reservou. `None`: outra réplica está lendo, ou o pregão
    /// já foi lido.
    ///
    /// A lista que a rodada leu no começo pode estar velha (outra réplica pode
    /// ter acabado de conferir este pregão — ausente, com falha — e soltado a
    /// reserva): quem reserva decide de novo com este estado e solta a reserva
    /// ([`Store::release_market_session`]) se não precisa mais.
    pub async fn claim_market_session(
        &self,
        date: Date,
        now: OffsetDateTime,
        lease: time::Duration,
    ) -> Result<Option<SessionState>, StoreError> {
        let claimed: Option<(String, Option<OffsetDateTime>, bool, i32, i16)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "insert into market_sessions as s (trade_date, status, claimed_until)
                 values ($1, 'pending', $2::timestamptz + $3::interval)
                 on conflict (trade_date) do update set claimed_until = excluded.claimed_until
                  where s.status <> 'read'
                    and (s.claimed_until is null or s.claimed_until <= $2::timestamptz)
                 returning status, attempted_at, etf_read, absent_tries, {UNIVERSE_OF}"
            )))
            .bind(date)
            .bind(now)
            .bind(pg_interval(lease))
            .fetch_optional(&self.pool)
            .await?;
        Ok(claimed.map(
            |(status, attempted_at, etf_read, absent_tries, universe_version)| SessionState {
                status,
                attempted_at,
                etf_read,
                absent_tries,
                universe_version,
            },
        ))
    }

    /// Reserva a releitura de um pregão já lido com uma versão do universo
    /// anterior a `version` (`domain::market::UNIVERSE_VERSION`), para o papel
    /// que a regra nova aceita ganhar o histórico. `false`: outra réplica está
    /// lendo, ou já foi. A reserva é a espera da nova tentativa quando a
    /// releitura falha.
    pub async fn claim_universe_session(
        &self,
        date: Date,
        version: i16,
        now: OffsetDateTime,
        lease: time::Duration,
    ) -> Result<bool, StoreError> {
        let claimed: Option<(Date,)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "update market_sessions s set claimed_until = $3
              where trade_date = $1 and status = 'read' and {UNIVERSE_OF} < $4
                and (claimed_until is null or claimed_until <= $2)
             returning trade_date"
        )))
        .bind(date)
        .bind(now)
        .bind(now + lease)
        .bind(version)
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed.is_some())
    }

    /// Solta a reserva de um pregão que, relido o estado, não precisava mais
    /// ser lido.
    pub async fn release_market_session(&self, date: Date) -> Result<(), StoreError> {
        sqlx::query("update market_sessions set claimed_until = null where trade_date = $1")
            .bind(date)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Grava os papéis de um pregão (troca o que havia dele) e o marca lido
    /// com a versão do universo de agora (`UNIVERSE_VERSION`: quem pôs os
    /// papéis em `quotes` foi a regra dela).
    pub async fn save_market_session(
        &self,
        date: Date,
        quotes: &[SessionQuote],
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let symbols: Vec<&str> = quotes.iter().map(|q| q.symbol.as_str()).collect();
        let isins: Vec<&str> = quotes.iter().map(|q| q.isin.as_str()).collect();
        let kinds: Vec<&str> = quotes.iter().map(|q| q.kind.as_str()).collect();
        let names: Vec<&str> = quotes.iter().map(|q| q.short_name.as_str()).collect();
        let closes: Vec<Option<Decimal>> = quotes.iter().map(|q| q.close).collect();
        let traded: Vec<Decimal> = quotes.iter().map(|q| q.traded_value).collect();
        let trades: Vec<i32> = quotes.iter().map(|q| q.trades).collect();
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, "sessions").await?;
        sqlx::query("delete from market_quotes where trade_date = $1")
            .bind(date)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "insert into market_quotes
                (symbol, trade_date, isin, kind, short_name, close, traded_value, trades)
             select symbol, $1, isin, kind, short_name, close, traded_value, trades
               from unnest($2::text[], $3::text[], $4::text[], $5::text[], $6::numeric[],
                           $7::numeric[], $8::int[])
                    as q (symbol, isin, kind, short_name, close, traded_value, trades)",
        )
        .bind(date)
        .bind(&symbols)
        .bind(&isins)
        .bind(&kinds)
        .bind(&names)
        .bind(&closes)
        .bind(&traded)
        .bind(&trades)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "insert into market_sessions
                (trade_date, status, rows, attempted_at, claimed_until, last_error, universe_version)
             values ($1, 'read', $2, $3, null, null, $4)
             on conflict (trade_date) do update set
                status = 'read', rows = excluded.rows, attempted_at = excluded.attempted_at,
                claimed_until = null, last_error = null,
                universe_version = excluded.universe_version",
        )
        .bind(date)
        .bind(i32::try_from(quotes.len()).unwrap_or(i32::MAX))
        .bind(now)
        .bind(UNIVERSE_VERSION)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// O pregão não veio: `absent` (404) ou `failed`, com o motivo.
    pub async fn record_market_session(
        &self,
        date: Date,
        status: &str,
        error: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        // Cada 404 conta uma tentativa (`absent_tries`).
        sqlx::query(
            "insert into market_sessions (trade_date, status, attempted_at, last_error, absent_tries)
             values ($1, $2, $3, $4, case when $2 = 'absent' then 1 else 0 end)
             on conflict (trade_date) do update set
                status = excluded.status, attempted_at = excluded.attempted_at,
                last_error = excluded.last_error, claimed_until = null,
                absent_tries = market_sessions.absent_tries + excluded.absent_tries
              where market_sessions.status <> 'read'",
        )
        .bind(date)
        .bind(status)
        .bind(now)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Apaga o que ficou para trás da janela guardada: a série do universo, os
    /// pregões e o volume dos ETFs (o mesmo tempo).
    pub async fn prune_market(&self, before: Date) -> Result<(), StoreError> {
        sqlx::query("delete from market_quotes where trade_date < $1")
            .bind(before)
            .execute(&self.pool)
            .await?;
        sqlx::query("delete from etf_sessions where trade_date < $1")
            .bind(before)
            .execute(&self.pool)
            .await?;
        sqlx::query("delete from market_sessions where trade_date < $1")
            .bind(before)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Os últimos `count` pregões lidos, do mais novo para o mais velho.
    pub async fn market_read_sessions(&self, count: i64) -> Result<Vec<Date>, StoreError> {
        let rows: Vec<(Date,)> = sqlx::query_as(
            "select trade_date from market_sessions where status = 'read'
              order by trade_date desc limit $1",
        )
        .bind(count)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(d,)| d).collect())
    }

    /// Cada papel dos pregões dados: o último fechamento e a data, o anterior,
    /// o volume somado e o ISIN, o tipo e o nome do pregão mais novo.
    pub async fn market_universe_quotes(
        &self,
        sessions: &[Date],
    ) -> Result<Vec<UniverseQuote>, StoreError> {
        if sessions.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_as(
            "select symbol,
                    (array_agg(isin order by trade_date desc))[1] as isin,
                    (array_agg(kind order by trade_date desc))[1] as kind,
                    (array_agg(short_name order by trade_date desc))[1] as short_name,
                    sum(traded_value) as traded,
                    (array_agg(close order by trade_date desc) filter (where close is not null))[1] as close,
                    (array_agg(trade_date order by trade_date desc) filter (where close is not null))[1] as close_date,
                    (array_agg(close order by trade_date desc) filter (where close is not null))[2] as previous_close
               from market_quotes
              where trade_date = any($1)
              group by symbol
              order by symbol",
        )
        .bind(sessions)
        .fetch_all(&self.pool)
        .await?)
    }

    /// O último fechamento da COTAHIST antes de `date`, por símbolo (a base da
    /// variação do dia com o preço ao vivo).
    pub async fn market_close_before(
        &self,
        symbols: &[String],
        date: Date,
    ) -> Result<HashMap<String, (Date, Decimal)>, StoreError> {
        let rows: Vec<(String, Date, Decimal)> = sqlx::query_as(
            "select distinct on (symbol) symbol, trade_date, close
               from market_quotes
              where symbol = any($1) and trade_date < $2 and close is not null
              order by symbol, trade_date desc",
        )
        .bind(symbols)
        .bind(date)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(s, d, c)| (s, (d, c.normalize())))
            .collect())
    }

    // ----------------------------------------------------------- emissores --

    /// Os emissores dos papéis negociados desde `since`, com o tipo.
    pub async fn market_universe_issuers(
        &self,
        since: Date,
    ) -> Result<Vec<(String, &'static str)>, StoreError> {
        let rows: Vec<(String, bool)> = sqlx::query_as(
            "select substr(symbol, 1, 4) as issuer, bool_or(kind = 'fund') as fund
               from market_quotes where trade_date >= $1
              group by 1 order by 1",
        )
        .bind(since)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(issuer, fund)| (issuer, if fund { "fund" } else { "company" }))
            .collect())
    }

    pub async fn market_issuer_states(&self) -> Result<HashMap<String, IssuerState>, StoreError> {
        let rows: Vec<IssuerStateRow> = sqlx::query_as(
            "select issuer, fetched_at, attempted_at, last_error from market_issuers",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(issuer_state).collect())
    }

    /// Reserva a leitura de um emissor e devolve o estado dele lido na mesma
    /// consulta que reservou (quem reserva decide de novo com ele: a lista
    /// lida antes pode estar velha). `None`: outra réplica está lendo.
    pub async fn claim_market_issuer(
        &self,
        issuer: &str,
        venue: &str,
        now: OffsetDateTime,
        lease: time::Duration,
    ) -> Result<Option<IssuerState>, StoreError> {
        let claimed: Option<IssuerStateRow> = sqlx::query_as(
            "insert into market_issuers as i (issuer, venue, claimed_until)
             values ($1, $2, $3::timestamptz + $4::interval)
             on conflict (issuer) do update set claimed_until = excluded.claimed_until,
                venue = excluded.venue
              where i.claimed_until is null or i.claimed_until <= $3::timestamptz
             returning issuer, fetched_at, attempted_at, last_error",
        )
        .bind(issuer)
        .bind(venue)
        .bind(now)
        .bind(pg_interval(lease))
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed.map(|row| issuer_state(row).1))
    }

    /// Solta a reserva de um emissor que, relido o estado, não precisava mais
    /// ser lido.
    pub async fn release_market_issuer(&self, issuer: &str) -> Result<(), StoreError> {
        sqlx::query("update market_issuers set claimed_until = null where issuer = $1")
            .bind(issuer)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Grava o que a B3 disse do emissor: as ações (ou cotas), o nome de
    /// pregão, os proventos, os eventos em ações e, na companhia, o código CVM
    /// e as ações no mesmo lugar dos fundamentos (`b3_issuer_cvm`).
    ///
    /// Proventos e eventos em ações **acumulam**, como os da carteira
    /// (`save_b3_announcements`): o que a B3 deixou de listar dentro do
    /// período que a resposta cobre (data com a partir da mais velha dela) sai
    /// (foi corrigido ou cancelado); o mais velho fica, e o retorno de 12
    /// meses do Rastreador tem a janela inteira quando a página da B3 anda.
    /// Resposta sem nenhum não apaga nada.
    pub async fn save_market_issuer(
        &self,
        issuer: &str,
        facts: &IssuerFacts,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, issuer).await?;
        let previous = previous_b3_coverage(&mut tx, issuer).await?;
        let since = extend_b3_coverage(
            previous,
            today_in_brazil(now),
            facts.cash.iter().map(|c| c.record_date).min(),
        );
        sqlx::query(
            "insert into market_issuers
                (issuer, venue, trading_name, total_shares, fetched_at, attempted_at, claimed_until,
                 last_error, dividends_since)
             values ($1, $2, $3, $4, $5, $5, null, null, $6)
             on conflict (issuer) do update set
                venue = excluded.venue, trading_name = excluded.trading_name,
                total_shares = excluded.total_shares, fetched_at = excluded.fetched_at,
                attempted_at = excluded.attempted_at, claimed_until = null, last_error = null,
                dividends_since = excluded.dividends_since",
        )
        .bind(issuer)
        .bind(facts.venue)
        .bind(facts.trading_name.as_deref())
        .bind(facts.total_shares)
        .bind(now)
        .bind(since)
        .execute(&mut *tx)
        .await?;
        if let Some(oldest) = facts.cash.iter().map(|c| c.record_date).min() {
            sqlx::query("delete from market_dividends where issuer = $1 and record_date >= $2")
                .bind(issuer)
                .bind(oldest)
                .execute(&mut *tx)
                .await?;
        }
        let isins: Vec<&str> = facts.cash.iter().map(|c| c.isin.as_str()).collect();
        let records: Vec<Date> = facts.cash.iter().map(|c| c.record_date).collect();
        let labels: Vec<&str> = facts.cash.iter().map(|c| c.label.as_str()).collect();
        let rates: Vec<Decimal> = facts.cash.iter().map(|c| c.rate).collect();
        let pays: Vec<Option<Date>> = facts.cash.iter().map(|c| c.pay_date).collect();
        sqlx::query(
            "insert into market_dividends (issuer, isin, record_date, label, rate, pay_date)
             select $1, isin, record_date, label, rate, pay_date
               from unnest($2::text[], $3::date[], $4::text[], $5::numeric[], $6::date[])
                    as d (isin, record_date, label, rate, pay_date)",
        )
        .bind(issuer)
        .bind(&isins)
        .bind(&records)
        .bind(&labels)
        .bind(&rates)
        .bind(&pays)
        .execute(&mut *tx)
        .await?;
        if let Some(oldest) = facts.stock.iter().map(|s| s.record_date).min() {
            sqlx::query("delete from market_stock_events where issuer = $1 and record_date >= $2")
                .bind(issuer)
                .bind(oldest)
                .execute(&mut *tx)
                .await?;
        }
        let isins: Vec<&str> = facts.stock.iter().map(|s| s.isin.as_str()).collect();
        let records: Vec<Date> = facts.stock.iter().map(|s| s.record_date).collect();
        let labels: Vec<&str> = facts.stock.iter().map(|s| s.label.as_str()).collect();
        let factors: Vec<Decimal> = facts.stock.iter().map(|s| s.factor).collect();
        let approved: Vec<Option<Date>> = facts.stock.iter().map(|s| s.approved_on).collect();
        sqlx::query(
            "insert into market_stock_events (issuer, isin, record_date, label, factor, approved_on)
             select $1, isin, record_date, label, factor, approved_on
               from unnest($2::text[], $3::date[], $4::text[], $5::numeric[], $6::date[])
                    as s (isin, record_date, label, factor, approved_on)",
        )
        .bind(issuer)
        .bind(&isins)
        .bind(&records)
        .bind(&labels)
        .bind(&factors)
        .bind(&approved)
        .execute(&mut *tx)
        .await?;
        if facts.venue == "company" {
            sqlx::query(
                "insert into b3_issuer_cvm (issuer, cvm_code, total_shares, fetched_at)
                 values ($1, $2, $3, $4)
                 on conflict (issuer) do update set
                    cvm_code = excluded.cvm_code, total_shares = excluded.total_shares,
                    fetched_at = excluded.fetched_at",
            )
            .bind(issuer)
            .bind(facts.cvm_code)
            .bind(facts.total_shares)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// A leitura do emissor falhou: o gravado continua valendo.
    pub async fn record_market_issuer_failure(
        &self,
        issuer: &str,
        error: &str,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "update market_issuers set attempted_at = $2, last_error = $3, claimed_until = null
              where issuer = $1",
        )
        .bind(issuer)
        .bind(now)
        .bind(error.chars().take(300).collect::<String>())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Os códigos CVM das companhias do universo (para os fundamentos lerem os
    /// balanços delas também).
    pub async fn market_company_codes(&self) -> Result<BTreeSet<i32>, StoreError> {
        let rows: Vec<(i32,)> = sqlx::query_as(
            "select distinct b.cvm_code from b3_issuer_cvm b
               join market_issuers m on m.issuer = b.issuer
              where m.venue = 'company' and b.cvm_code is not null",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(c,)| c).collect())
    }

    /// Os emissores já lidos na B3 (nome e ações).
    pub async fn market_issuer_records(
        &self,
        issuers: &[String],
    ) -> Result<HashMap<String, IssuerRecord>, StoreError> {
        let rows: Vec<(String, Option<String>, Option<Decimal>)> = sqlx::query_as(
            "select issuer, trading_name, total_shares from market_issuers
              where issuer = any($1) and fetched_at is not null",
        )
        .bind(issuers)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(issuer, trading_name, total_shares)| {
                (
                    issuer,
                    IssuerRecord {
                        trading_name,
                        total_shares: total_shares.map(|d| d.normalize()),
                    },
                )
            })
            .collect())
    }

    /// Os proventos de cada ISIN, uma linha por parcela, como a B3 publica
    /// (data com, tipo, valor por cota da época, pagamento), em ordem de data
    /// com e de pagamento.
    pub async fn market_dividends(
        &self,
        isins: &[String],
    ) -> Result<HashMap<String, Vec<CashDividend>>, StoreError> {
        let rows: Vec<(String, Date, String, Decimal, Option<Date>)> = sqlx::query_as(
            "select isin, record_date, label, rate, pay_date from market_dividends
              where isin = any($1)
              order by isin, record_date, pay_date nulls last, label, rate",
        )
        .bind(isins)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, Vec<CashDividend>> = HashMap::new();
        for (isin, record_date, label, rate, pay_date) in rows {
            out.entry(isin).or_default().push(CashDividend {
                record_date,
                label,
                rate: rate.normalize(),
                pay_date,
            });
        }
        Ok(out)
    }

    /// Os eventos em ações de cada ISIN (bonificação, desdobramento,
    /// grupamento), pela data com.
    pub async fn market_stock_events(
        &self,
        isins: &[String],
    ) -> Result<HashMap<String, Vec<StockAnnouncement>>, StoreError> {
        type Row = (String, String, Date, String, Decimal, Option<Date>);
        let rows: Vec<Row> = sqlx::query_as(
            "select issuer, isin, record_date, label, factor, approved_on
               from market_stock_events where isin = any($1)
              order by isin, record_date",
        )
        .bind(isins)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, Vec<StockAnnouncement>> = HashMap::new();
        for (issuer, isin, record_date, label, factor, approved_on) in rows {
            out.entry(isin.clone())
                .or_default()
                .push(StockAnnouncement {
                    issuer,
                    isin,
                    label,
                    record_date,
                    factor: factor.normalize(),
                    approved_on,
                });
        }
        Ok(out)
    }

    // ----------------------------------------------------------- tabela --

    pub async fn market_screen_run(&self) -> Result<ScreenRun, StoreError> {
        screen_run(&mut *self.pool.acquire().await?).await
    }

    /// Reserva o refazer da tabela e devolve a última vez que ela foi feita,
    /// lida na mesma consulta que reservou (quem reserva decide de novo com
    /// isto: a lida antes pode estar velha). `None`: outra réplica está
    /// refazendo.
    pub async fn claim_market_screen(
        &self,
        now: OffsetDateTime,
        lease: time::Duration,
    ) -> Result<Option<ScreenRun>, StoreError> {
        let claimed: Option<(Option<OffsetDateTime>, Option<Date>)> = sqlx::query_as(
            "insert into market_screen_runs as r (id, claimed_until)
             values (true, $1::timestamptz + $2::interval)
             on conflict (id) do update set claimed_until = excluded.claimed_until
              where r.claimed_until is null or r.claimed_until <= $1::timestamptz
             returning computed_at, session",
        )
        .bind(now)
        .bind(pg_interval(lease))
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed.map(|(computed_at, session)| ScreenRun {
            computed_at,
            session,
        }))
    }

    pub async fn release_market_screen(&self) -> Result<(), StoreError> {
        sqlx::query("update market_screen_runs set claimed_until = null")
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Troca a tabela inteira, numa transação: quem lê no meio vê a velha. A
    /// tarefa troca junto os retornos no período
    /// (`replace_market_screen_and_returns`, `store::market_returns`).
    pub async fn replace_market_screen(
        &self,
        rows: &[ScreenRow],
        session: Option<Date>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, "screen").await?;
        write_market_screen(&mut tx, rows, session, now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// As linhas prontas dos símbolos dados.
    pub async fn market_screen_rows(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<String, ScreenRow>, StoreError> {
        screen_rows(&mut *self.pool.acquire().await?, symbols).await
    }

    /// O tipo (ação, unit, FII) de cada símbolo dado que está na tabela do
    /// rastreador; símbolo fora dela não volta. É de onde a página do ativo e
    /// as referências de preço da carteira tiram que o papel é uma unit.
    pub async fn market_kinds(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<String, Kind>, StoreError> {
        let rows: Vec<(String, String)> =
            sqlx::query_as("select symbol, kind from market_screen where symbol = any($1)")
                .bind(symbols)
                .fetch_all(&self.pool)
                .await?;
        rows.into_iter()
            .map(|(symbol, kind)| {
                let parsed = Kind::parse(&kind).ok_or_else(|| decode_error(&kind))?;
                Ok((symbol, parsed))
            })
            .collect()
    }

    /// A tabela inteira de um universo, pelo ticker (a cesta e o filtro de
    /// "Seus critérios" medem todas as linhas).
    pub async fn market_screen_universe(
        &self,
        universe: Universe,
    ) -> Result<Vec<ScreenRow>, StoreError> {
        let kinds: Vec<String> = universe.kinds().iter().map(|k| (*k).to_owned()).collect();
        let rows: Vec<ScreenDbRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "select {SCREEN_COLUMNS} from market_screen where kind = any($1) order by symbol"
        )))
        .bind(&kinds)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(ScreenDbRow::into_row).collect()
    }

    // ----------------------------------------------------------- seguidos --

    pub async fn market_follows(
        &self,
        user: Uuid,
    ) -> Result<Vec<(String, OffsetDateTime)>, StoreError> {
        Ok(sqlx::query_as(
            "select symbol, created_at from market_follows where user_id = $1
              order by symbol",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Segue um símbolo, até `limit` seguidos. O limite é conferido numa
    /// transação que trava a pessoa: dois pedidos ao mesmo tempo não passam
    /// dele. Com `change` (o assistente), a ação entra no histórico na mesma
    /// transação, só quando passa a seguir.
    pub async fn follow_symbol(
        &self,
        user: Uuid,
        symbol: &str,
        now: OffsetDateTime,
        limit: usize,
        change: Option<&NewChange<'_>>,
    ) -> Result<ListAdd, StoreError> {
        let mut tx = self.pool.begin().await?;
        lock_user(&mut tx, user).await?;
        let followed = followed_since(&mut tx, user).await?;
        // Quem já segue não esbarra no limite: seguir de novo não muda nada.
        if followed.contains_key(symbol) {
            return Ok(ListAdd::Kept);
        }
        if followed.len() >= limit {
            return Ok(ListAdd::Full);
        }
        insert_follow(&mut tx, user, symbol, now).await?;
        if let Some(change) = change {
            record_change(&mut tx, change).await?;
        }
        tx.commit().await?;
        Ok(ListAdd::Added)
    }

    /// Deixa de seguir; com `change` (o assistente), a ação entra no
    /// histórico na mesma transação. `NotFound`: não seguia.
    pub async fn unfollow_symbol(
        &self,
        user: Uuid,
        symbol: &str,
        change: Option<&NewChange<'_>>,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        if !delete_follow(&mut tx, user, symbol).await? {
            return Err(StoreError::NotFound);
        }
        if let Some(change) = change {
            record_change(&mut tx, change).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Os símbolos que alguém segue (para a cotação e o preço ao vivo).
    pub async fn followed_symbols(&self) -> Result<Vec<String>, StoreError> {
        let rows: Vec<(String,)> =
            sqlx::query_as("select distinct symbol from market_follows order by symbol")
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(|(s,)| s).collect())
    }

    // ---------------------------------------------------- filtros guardados --

    pub async fn saved_screens(&self, user: Uuid) -> Result<Vec<SavedScreen>, StoreError> {
        let rows: Vec<(
            Uuid,
            String,
            sqlx::types::Json<serde_json::Value>,
            OffsetDateTime,
        )> = sqlx::query_as(
            "select id, name, criteria, created_at from market_saved_screens
                  where user_id = $1 order by name",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, name, criteria, created_at)| SavedScreen {
                id,
                name,
                criteria: criteria.0,
                created_at,
            })
            .collect())
    }

    /// Guarda os critérios com um nome, com a pessoa travada: o limite
    /// ([`MAX_SAVED_SCREENS`]) e o nome único valem também com dois pedidos
    /// ao mesmo tempo. Com `change` (o assistente), a ação entra no histórico
    /// na mesma transação, pelo motor de linhas.
    pub async fn save_screen(
        &self,
        user: Uuid,
        name: &str,
        criteria: &serde_json::Value,
        now: OffsetDateTime,
        change: Option<&NewChange<'_>>,
    ) -> Result<SavedScreen, StoreError> {
        let mut tx = self.pool.begin().await?;
        lock_user(&mut tx, user).await?;
        let (count,): (i64,) =
            sqlx::query_as("select count(*) from market_saved_screens where user_id = $1")
                .bind(user)
                .fetch_one(&mut *tx)
                .await?;
        if count >= MAX_SAVED_SCREENS {
            return Err(StoreError::Invalid(format!(
                "Limite de {MAX_SAVED_SCREENS} filtros guardados."
            )));
        }
        let id = Uuid::new_v4();
        let before = match change {
            Some(_) => Some(
                rows_before(
                    &mut tx,
                    user,
                    Kept::SavedScreen,
                    &RowKey::Id(id),
                    Effect::Writes,
                )
                .await?,
            ),
            None => None,
        };
        let result = sqlx::query(
            "insert into market_saved_screens (id, user_id, name, criteria, created_at)
             values ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(user)
        .bind(name)
        .bind(sqlx::types::Json(criteria))
        .bind(now)
        .execute(&mut *tx)
        .await;
        match result {
            Ok(_) => {}
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                return Err(StoreError::Duplicate)
            }
            Err(e) => return Err(e.into()),
        }
        if let (Some(change), Some(before)) = (change, &before) {
            record_rows(&mut tx, change, before).await?;
        }
        tx.commit().await?;
        Ok(SavedScreen {
            id,
            name: name.to_owned(),
            criteria: criteria.clone(),
            created_at: now,
        })
    }

    /// Apaga um filtro guardado. Com `change` (o assistente), a ação entra no
    /// histórico na mesma transação, com a linha inteira para o desfazer.
    pub async fn delete_screen(
        &self,
        user: Uuid,
        id: Uuid,
        change: Option<&NewChange<'_>>,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        lock_user(&mut tx, user).await?;
        let before = match change {
            Some(_) => Some(
                rows_before(
                    &mut tx,
                    user,
                    Kept::SavedScreen,
                    &RowKey::Id(id),
                    Effect::Removes,
                )
                .await?,
            ),
            None => None,
        };
        let deleted =
            sqlx::query("delete from market_saved_screens where user_id = $1 and id = $2")
                .bind(user)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        if deleted.rows_affected() == 0 {
            return Err(StoreError::NotFound);
        }
        if let (Some(change), Some(before)) = (change, &before) {
            record_rows(&mut tx, change, before).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

/// Os seguidos da pessoa, com desde quando.
pub(super) async fn followed_since(
    conn: &mut PgConnection,
    user: Uuid,
) -> Result<HashMap<String, OffsetDateTime>, StoreError> {
    let rows: Vec<(String, OffsetDateTime)> =
        sqlx::query_as("select symbol, created_at from market_follows where user_id = $1")
            .bind(user)
            .fetch_all(conn)
            .await?;
    Ok(rows.into_iter().collect())
}

/// Grava o seguido, desde `now`. `false`: já seguia.
pub(super) async fn insert_follow(
    conn: &mut PgConnection,
    user: Uuid,
    symbol: &str,
    now: OffsetDateTime,
) -> Result<bool, StoreError> {
    let inserted = sqlx::query(
        "insert into market_follows (user_id, symbol, created_at) values ($1, $2, $3)
         on conflict do nothing",
    )
    .bind(user)
    .bind(symbol)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(inserted.rows_affected() > 0)
}

/// Apaga o seguido. `false`: não seguia.
pub(super) async fn delete_follow(
    conn: &mut PgConnection,
    user: Uuid,
    symbol: &str,
) -> Result<bool, StoreError> {
    let deleted = sqlx::query("delete from market_follows where user_id = $1 and symbol = $2")
        .bind(user)
        .bind(symbol)
        .execute(conn)
        .await?;
    Ok(deleted.rows_affected() > 0)
}

/// Os papéis do universo do rastreador entre `symbols`.
pub(super) async fn in_universe(
    conn: &mut PgConnection,
    symbols: &[String],
) -> Result<HashSet<String>, StoreError> {
    if symbols.is_empty() {
        return Ok(HashSet::new());
    }
    let rows: Vec<(String,)> =
        sqlx::query_as("select symbol from market_screen where symbol = any($1)")
            .bind(symbols)
            .fetch_all(conn)
            .await?;
    Ok(rows.into_iter().map(|(symbol,)| symbol).collect())
}

/// Apaga e grava a tabela do Rastreador e a marca da rodada, dentro da
/// transação de quem chama (que já segura a trava `screen`).
pub(super) async fn write_market_screen(
    conn: &mut PgConnection,
    rows: &[ScreenRow],
    session: Option<Date>,
    now: OffsetDateTime,
) -> Result<(), StoreError> {
    sqlx::query("delete from market_screen")
        .execute(&mut *conn)
        .await?;
    for chunk in rows.chunks(200) {
        let mut builder: QueryBuilder<Postgres> = QueryBuilder::new(format!(
            "insert into market_screen ({SCREEN_COLUMNS}, computed_at) "
        ));
        builder.push_values(chunk, |mut b, row| {
            let value = |i: Indicator| row.value(i);
            let gaps: BTreeMap<&str, &str> = row
                .gaps
                .iter()
                .map(|(i, g)| (i.column(), g.as_str()))
                .collect();
            b.push_bind(row.symbol.clone())
                .push_bind(row.kind.as_str())
                .push_bind(row.issuer.clone())
                .push_bind(row.isin.clone())
                .push_bind(row.name.clone())
                .push_bind(row.price)
                .push_bind(row.price_date)
                .push_bind(row.previous_close)
                .push_bind(row.liquidity)
                .push_bind(row.sessions)
                .push_bind(row.sector.clone())
                .push_bind(row.subsector.clone())
                .push_bind(row.segment.clone())
                .push_bind(value(Indicator::PriceToEarnings))
                .push_bind(value(Indicator::PriceToBook))
                .push_bind(value(Indicator::DividendYield))
                .push_bind(value(Indicator::Roe))
                .push_bind(value(Indicator::NetMargin))
                .push_bind(value(Indicator::EbitdaMargin))
                .push_bind(value(Indicator::NetDebtToEbitda))
                .push_bind(value(Indicator::NetDebtToEquity))
                .push_bind(value(Indicator::RevenueCagr))
                .push_bind(value(Indicator::EarningsCagr))
                .push_bind(value(Indicator::MarketCap))
                .push_bind(value(Indicator::Vacancy))
                .push_bind(value(Indicator::NetAssets))
                .push_bind(row.earnings_per_share)
                .push_bind(row.book_value_per_share)
                .push_bind(row.dividends_12m)
                .push_bind(row.judicial_recovery)
                .push_bind(sqlx::types::Json(
                    serde_json::to_value(&gaps).unwrap_or_default(),
                ))
                .push_bind(now);
        });
        builder.build().execute(&mut *conn).await?;
    }
    sqlx::query(
        "insert into market_screen_runs (id, computed_at, session, claimed_until)
         values (true, $1, $2, null)
         on conflict (id) do update set computed_at = excluded.computed_at,
            session = excluded.session, claimed_until = null",
    )
    .bind(now)
    .bind(session)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

// ------------------------------------------------- leituras por conexão --
//
// As leituras do Rastreador numa conexão dada: a do pool (os métodos do
// `Store`) ou a da leitura de uma vez só (`store::market_snapshot`).

/// A última montagem da tabela.
pub(super) async fn screen_run(conn: &mut PgConnection) -> Result<ScreenRun, StoreError> {
    let row: Option<(Option<OffsetDateTime>, Option<Date>)> =
        sqlx::query_as("select computed_at, session from market_screen_runs")
            .fetch_optional(conn)
            .await?;
    let (computed_at, session) = row.unwrap_or((None, None));
    Ok(ScreenRun {
        computed_at,
        session,
    })
}

/// O estado dos pregões de `[from, to]` para a conta do retorno no período
/// (`SessionStatus::of_stored`); `etfs`: a conta dos ETFs, que precisa deles
/// guardados; `universe`: a versão do universo que o papel pede (o pregão lido
/// com uma anterior não tem o papel: ainda não lido para ele).
pub(super) async fn session_statuses(
    conn: &mut PgConnection,
    from: Date,
    to: Date,
    etfs: bool,
    universe: i16,
) -> Result<Sessions, StoreError> {
    // O Ibovespa fechou no dia: o 404 é de um pregão que houve.
    let rows: Vec<(Date, String, bool, i32, i16, bool)> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "select trade_date, status, {ETF_STORED}, absent_tries, {UNIVERSE_OF},
                    exists (select 1 from index_history h
                             where h.code = 'ibov' and h.date = s.trade_date)
               from market_sessions s
              where trade_date >= $1 and trade_date <= $2"
        )))
        .bind(from)
        .bind(to)
        .fetch_all(conn)
        .await?;
    Ok(Sessions::new(rows.into_iter().map(
        |(date, status, etf_stored, absent_tries, version, index_closed)| {
            let read_whole = (etf_stored || !etfs) && version >= universe;
            let status = SessionStatus::of_stored(&status, read_whole, absent_tries, index_closed);
            (date, status)
        },
    )))
}

/// As linhas prontas dos símbolos dados.
pub(super) async fn screen_rows(
    conn: &mut PgConnection,
    symbols: &[String],
) -> Result<HashMap<String, ScreenRow>, StoreError> {
    let rows: Vec<ScreenDbRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "select {SCREEN_COLUMNS} from market_screen where symbol = any($1)"
    )))
    .bind(symbols)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|r| r.into_row().map(|row| (row.symbol.clone(), row)))
        .collect()
}

/// Uma página do rastreador: as linhas que passam nos critérios, na ordem
/// pedida (sem número vai para o fim), e o total. O retorno no período é o do
/// período dos critérios, só na janela `window` (a da rodada; `None`, sem
/// rodada: nenhum); `excess_over` é o retorno total do benchmark que o
/// `excess_return` desconta (com vários, o maior; `None`: sem número, e o
/// `excess_return` fica sem número também).
pub(super) async fn screen_page(
    conn: &mut PgConnection,
    criteria: &Criteria,
    window: Option<Window>,
    excess_over: Option<Decimal>,
    hidden: &[String],
    limit: i64,
    offset: i64,
) -> Result<(i64, Vec<ScreenLine>), StoreError> {
    let period = criteria.return_period();
    let mut count: QueryBuilder<Postgres> = QueryBuilder::new("select count(*)");
    push_screen_source(&mut count, period, window, excess_over);
    push_criteria(&mut count, criteria, hidden);
    let (total,): (i64,) = count.build_query_as().fetch_one(&mut *conn).await?;

    let mut select: QueryBuilder<Postgres> =
        QueryBuilder::new(format!("select {SCREEN_COLUMNS}, {RETURN_COLUMNS}"));
    push_screen_source(&mut select, period, window, excess_over);
    push_criteria(&mut select, criteria, hidden);
    let sort = criteria.sort.unwrap_or(SortKey::Field(SortField::Symbol));
    let direction = match criteria.direction {
        Direction::Asc => " asc",
        Direction::Desc => " desc",
    };
    select
        .push(" order by ")
        .push(sort.column())
        .push(direction)
        .push(" nulls last, symbol asc limit ")
        .push_bind(limit)
        .push(" offset ")
        .push_bind(offset);
    let rows: Vec<ScreenLineDbRow> = select.build_query_as().fetch_all(conn).await?;
    rows.into_iter()
        .map(|r| r.into_line(period, excess_over))
        .collect::<Result<Vec<_>, _>>()
        .map(|lines| (total, lines))
}

/// Os valores de `column` (`sector` ou `segment`, um de dois nomes fixos,
/// nunca texto de fora) nas linhas dos tipos `kinds`, com a contagem.
async fn facet_counts(
    conn: &mut PgConnection,
    column: &'static str,
    kinds: &[String],
) -> Result<Vec<(String, i64)>, StoreError> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "select {column}, count(*) from market_screen
          where kind = any($1) and {column} is not null
          group by {column} order by {column}"
    )))
    .bind(kinds)
    .fetch_all(conn)
    .await?)
}

/// Os setores e segmentos de uma tabela, com a contagem, e quantos papéis
/// dela ainda esperam o histórico para a valorização no `period` (sem o
/// retorno da janela `window`, a da rodada, conta como esperando).
pub(super) async fn screen_facets(
    conn: &mut PgConnection,
    universe: Universe,
    period: ReturnPeriod,
    window: Option<Window>,
) -> Result<Facets, StoreError> {
    let kinds: Vec<String> = universe.kinds().iter().map(|k| (*k).to_owned()).collect();
    let sectors = facet_counts(&mut *conn, "sector", &kinds).await?;
    let segments = facet_counts(&mut *conn, "segment", &kinds).await?;
    let (total, returns_pending): (i64, i64) = sqlx::query_as(
        "select count(*),
                count(*) filter (
                  where r.price_return is null
                    and coalesce(r.gaps ->> 'price_return', 'history_pending') = 'history_pending')
           from market_screen s
           left join market_returns r
             on r.symbol = s.symbol and r.period = $2 and r.base_date = $3 and r.end_date = $4
          where s.kind = any($1)",
    )
    .bind(&kinds)
    .bind(period.as_str())
    .bind(window.map(|w| w.base_date))
    .bind(window.map(|w| w.end_date))
    .fetch_one(conn)
    .await?;
    Ok(Facets {
        sectors,
        segments,
        total,
        returns_pending,
    })
}
