//! O histórico diário da B3 desde 1995 (docs/mercado.md § Histórico desde
//! 1995): a carga (área de passagem, um mês por transação), o andamento de
//! cada ano e de cada emissor, e a leitura da série e dos eventos.

use std::collections::{BTreeMap, HashMap};

use rust_decimal::Decimal;
use sqlx::Postgres;
use time::{Date, Duration, OffsetDateTime};

use super::{Store, StoreError};
use crate::b3_history::events::CashRecord;
use crate::domain::b3_history::{Bar, HistoryKind, HistoryRow};
use crate::domain::income_auto::StockAnnouncement;
use crate::fundamentals::download::Validators;

/// O andamento de um ano.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryYear {
    pub year: i32,
    /// `loaded`, `absent` (404) ou `failed`.
    pub status: String,
    pub rows: Option<i32>,
    pub sessions: Option<i32>,
    pub first_session: Option<Date>,
    pub last_session: Option<Date>,
    pub complete: bool,
    pub validators: Validators,
    pub downloaded_bytes: Option<i64>,
    pub loaded_at: Option<OffsetDateTime>,
    pub attempted_at: OffsetDateTime,
    pub error: Option<String>,
}

/// O ano lido inteiro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedYear {
    pub year: i32,
    pub rows: u64,
    pub sessions: u32,
    pub first_session: Option<Date>,
    pub last_session: Option<Date>,
    pub complete: bool,
    pub validators: Validators,
    pub downloaded_bytes: u64,
}

/// O que a passagem gravou no histórico.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MergeOutcome {
    /// Linhas gravadas ou trocadas (as iguais ao que estava não contam).
    pub rows: u64,
    pub sessions: u64,
    /// Códigos antigos de 1995 ligados a um ISIN.
    pub linked: u64,
}

/// Um papel do histórico.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryAsset {
    pub isin: String,
    pub issuer: String,
    pub kind: HistoryKind,
    /// O último ticker.
    pub symbol: String,
    pub short_name: String,
    pub specification: String,
    pub first_date: Date,
    pub last_date: Date,
}

/// O tempo em que um ISIN negociou com um ticker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolUse {
    pub isin: String,
    pub first_date: Date,
    pub last_date: Date,
}

/// O emissor com a leitura dos eventos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryIssuer {
    pub issuer: String,
    pub status: String,
    pub trading_name: Option<String>,
    pub cash_rows: Option<i32>,
    pub cash_since: Option<Date>,
    pub fetched_at: Option<OffsetDateTime>,
}

/// Como está a carga.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryStatus {
    pub years: Vec<HistoryYear>,
    pub first_session: Option<Date>,
    pub last_session: Option<Date>,
    pub sessions: i64,
    pub assets: i64,
    pub issuers_read: i64,
    /// Papéis com a lista de desdobramentos do Yahoo lida.
    pub yahoo_read: i64,
}

/// O emissor de companhia que a leitura de eventos visita, e quando.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuerDue {
    pub issuer: String,
    /// O último pregão de um papel dele.
    pub last_traded: Date,
}

type YearRow = (
    i32,
    String,
    Option<i32>,
    Option<i32>,
    Option<Date>,
    Option<Date>,
    bool,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<OffsetDateTime>,
    OffsetDateTime,
    Option<String>,
);

type AssetRow = (String, String, String, String, String, String, Date, Date);

type IssuerRow = (
    String,
    String,
    Option<String>,
    Option<i32>,
    Option<Date>,
    Option<OffsetDateTime>,
);

fn year_of(row: YearRow) -> HistoryYear {
    let (
        year,
        status,
        rows,
        sessions,
        first_session,
        last_session,
        complete,
        etag,
        last_modified,
        downloaded_bytes,
        loaded_at,
        attempted_at,
        error,
    ) = row;
    HistoryYear {
        year,
        status,
        rows,
        sessions,
        first_session,
        last_session,
        complete,
        validators: Validators {
            etag,
            last_modified,
        },
        downloaded_bytes,
        loaded_at,
        attempted_at,
        error,
    }
}

/// A trava das gravações no histórico (a carga anual e o pregão do dia
/// podem chegar juntos, de réplicas diferentes).
async fn merge_lock(tx: &mut sqlx::Transaction<'_, Postgres>) -> Result<(), StoreError> {
    sqlx::query("select pg_advisory_xact_lock(hashtextextended('b3_history:merge', 0))")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// O primeiro dia do mês seguinte ao de `day`.
fn next_month(day: Date) -> Date {
    let (year, month) = match day.month() {
        time::Month::December => (day.year() + 1, time::Month::January),
        month => (day.year(), month.next()),
    };
    Date::from_calendar_date(year, month, 1).unwrap_or(day + Duration::days(31))
}

fn count(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

impl Store {
    // -------------------------------------------------------- a carga --

    /// Grava um lote de linhas na área de passagem do arquivo `batch`.
    pub async fn stage_b3_history(
        &self,
        batch: &str,
        rows: &[HistoryRow],
    ) -> Result<(), StoreError> {
        if rows.is_empty() {
            return Ok(());
        }
        let isins: Vec<&str> = rows.iter().map(|r| r.isin.as_str()).collect();
        let issuers: Vec<&str> = rows.iter().map(|r| r.issuer.as_str()).collect();
        let kinds: Vec<&str> = rows.iter().map(|r| r.kind.as_str()).collect();
        let dates: Vec<Date> = rows.iter().map(|r| r.date).collect();
        let symbols: Vec<&str> = rows.iter().map(|r| r.symbol.as_str()).collect();
        let bdis: Vec<i16> = rows.iter().map(|r| r.bdi).collect();
        let names: Vec<&str> = rows.iter().map(|r| r.short_name.as_str()).collect();
        let specs: Vec<&str> = rows.iter().map(|r| r.specification.as_str()).collect();
        let factors: Vec<i32> = rows.iter().map(|r| r.quote_factor).collect();
        let opens: Vec<Decimal> = rows.iter().map(|r| r.open).collect();
        let highs: Vec<Decimal> = rows.iter().map(|r| r.high).collect();
        let lows: Vec<Decimal> = rows.iter().map(|r| r.low).collect();
        let averages: Vec<Decimal> = rows.iter().map(|r| r.average).collect();
        let closes: Vec<Decimal> = rows.iter().map(|r| r.close).collect();
        let trades: Vec<i32> = rows.iter().map(|r| r.trades).collect();
        let quantities: Vec<i64> = rows.iter().map(|r| r.quantity).collect();
        let traded: Vec<i64> = rows.iter().map(|r| r.traded_cents).collect();
        sqlx::query(
            "insert into b3_history_staging
                (batch, isin, issuer, kind, trade_date, symbol, bdi, short_name, specification,
                 quote_factor, open_price, high_price, low_price, avg_price, close_price,
                 trades, quantity, traded_cents)
             select $1, * from unnest($2::text[], $3::text[], $4::text[], $5::date[], $6::text[],
                    $7::smallint[], $8::text[], $9::text[], $10::int[], $11::numeric[],
                    $12::numeric[], $13::numeric[], $14::numeric[], $15::numeric[], $16::int[],
                    $17::bigint[], $18::bigint[])",
        )
        .bind(batch)
        .bind(&isins)
        .bind(&issuers)
        .bind(&kinds)
        .bind(&dates)
        .bind(&symbols)
        .bind(&bdis)
        .bind(&names)
        .bind(&specs)
        .bind(&factors)
        .bind(&opens)
        .bind(&highs)
        .bind(&lows)
        .bind(&averages)
        .bind(&closes)
        .bind(&trades)
        .bind(&quantities)
        .bind(&traded)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Apaga o que sobrou de uma carga do arquivo `batch` (a que caiu no
    /// meio).
    pub async fn clear_b3_history_batch(&self, batch: &str) -> Result<(), StoreError> {
        sqlx::query("delete from b3_history_staging where batch = $1")
            .bind(batch)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Devolve ao disco o espaço da área de passagem quando ela está vazia
    /// (depois de um ano inteiro, ~300 MB que o `delete` deixa marcados). A
    /// trava da tabela segura a gravação de um pregão que chegue no meio, que
    /// espera milissegundos. `true`: esvaziou.
    pub async fn shrink_b3_history_staging(&self) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("lock table b3_history_staging in access exclusive mode")
            .execute(&mut *tx)
            .await?;
        let rows: Option<(i32,)> = sqlx::query_as("select 1 from b3_history_staging limit 1")
            .fetch_optional(&mut *tx)
            .await?;
        if rows.is_some() {
            return Ok(false);
        }
        sqlx::query("truncate b3_history_staging")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Passa o arquivo `batch` da área de passagem para o histórico: primeiro
    /// liga os códigos antigos de 1995 ao ISIN que o mesmo ticker passou a
    /// usar (do primeiro pregão com ISIN até 31 dias depois do último com o
    /// código antigo); depois, um mês por transação, as linhas (a mais
    /// negociada, se o mesmo ISIN vier duas vezes no dia), os pregões, os
    /// papéis e os tickers. Repetir é seguro: o que já estava igual fica.
    pub async fn merge_b3_history(
        &self,
        batch: &str,
        source: &str,
        now: OffsetDateTime,
    ) -> Result<MergeOutcome, StoreError> {
        let mut outcome = MergeOutcome {
            linked: self.link_b3_history_codes(batch).await?,
            ..MergeOutcome::default()
        };
        let months: Vec<(Date,)> = sqlx::query_as(
            "select distinct date_trunc('month', trade_date)::date
               from b3_history_staging where batch = $1 order by 1",
        )
        .bind(batch)
        .fetch_all(&self.pool)
        .await?;
        for (month,) in months {
            let next = next_month(month);
            let (rows, sessions) = self
                .merge_b3_history_month(batch, source, month, next, now)
                .await?;
            outcome.rows += rows;
            outcome.sessions += sessions;
        }
        Ok(outcome)
    }

    async fn link_b3_history_codes(&self, batch: &str) -> Result<u64, StoreError> {
        let mut tx = self.pool.begin().await?;
        merge_lock(&mut tx).await?;
        let linked = sqlx::query(
            "with old as (
                select isin as code, symbol, max(trade_date) as last_date
                  from b3_history_staging
                 where batch = $1 and isin !~ '^BR[A-Z0-9]{10}$'
                 group by isin, symbol
             ), candidates as (
                select o.code, o.symbol, o.last_date, n.isin, min(n.trade_date) as first_date
                  from old o
                  join b3_history_staging n
                    on n.batch = $1 and n.symbol = o.symbol and n.isin ~ '^BR[A-Z0-9]{10}$'
                 group by o.code, o.symbol, o.last_date, n.isin
             )
             insert into b3_history_links (code, isin, symbol, last_date)
             select distinct on (code) code, isin, symbol, last_date
               from candidates
              where first_date > last_date and first_date <= last_date + 31
              order by code, last_date desc, first_date, isin
             on conflict (code) do nothing",
        )
        .bind(batch)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        sqlx::query(
            "update b3_history_staging s set isin = l.isin
               from b3_history_links l
              where s.batch = $1 and s.isin = l.code",
        )
        .bind(batch)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(linked)
    }

    async fn merge_b3_history_month(
        &self,
        batch: &str,
        source: &str,
        from: Date,
        to: Date,
        now: OffsetDateTime,
    ) -> Result<(u64, u64), StoreError> {
        let mut tx = self.pool.begin().await?;
        merge_lock(&mut tx).await?;
        let rows = sqlx::query(
            "insert into b3_history_quotes
                (isin, trade_date, symbol, bdi, quote_factor, open_price, high_price, low_price,
                 avg_price, close_price, trades, quantity, traded_cents)
             select distinct on (isin, trade_date)
                    isin, trade_date, symbol, bdi, quote_factor, open_price, high_price, low_price,
                    avg_price, close_price, trades, quantity, traded_cents
               from b3_history_staging
              where batch = $1 and trade_date >= $2 and trade_date < $3
              order by isin, trade_date, traded_cents desc, symbol
             on conflict (isin, trade_date) do update set
                symbol = excluded.symbol, bdi = excluded.bdi, quote_factor = excluded.quote_factor,
                open_price = excluded.open_price, high_price = excluded.high_price,
                low_price = excluded.low_price, avg_price = excluded.avg_price,
                close_price = excluded.close_price, trades = excluded.trades,
                quantity = excluded.quantity, traded_cents = excluded.traded_cents
              where (b3_history_quotes.symbol, b3_history_quotes.bdi, b3_history_quotes.quote_factor,
                     b3_history_quotes.open_price, b3_history_quotes.high_price,
                     b3_history_quotes.low_price, b3_history_quotes.avg_price,
                     b3_history_quotes.close_price, b3_history_quotes.trades,
                     b3_history_quotes.quantity, b3_history_quotes.traded_cents)
                    is distinct from
                    (excluded.symbol, excluded.bdi, excluded.quote_factor, excluded.open_price,
                     excluded.high_price, excluded.low_price, excluded.avg_price,
                     excluded.close_price, excluded.trades, excluded.quantity,
                     excluded.traded_cents)",
        )
        .bind(batch)
        .bind(from)
        .bind(to)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let sessions = sqlx::query(
            "insert into b3_history_sessions (trade_date, source, rows, loaded_at)
             select trade_date, $4, count(distinct isin), $5
               from b3_history_staging
              where batch = $1 and trade_date >= $2 and trade_date < $3
              group by trade_date
             on conflict (trade_date) do update set
                source = excluded.source, rows = excluded.rows, loaded_at = excluded.loaded_at",
        )
        .bind(batch)
        .bind(from)
        .bind(to)
        .bind(source)
        .bind(now)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        // O papel: o que ele é, o ticker e o nome do pregão mais novo.
        sqlx::query(
            "with latest as (
                select distinct on (isin) isin, issuer, kind, symbol, short_name, specification, bdi
                  from b3_history_staging
                 where batch = $1 and trade_date >= $2 and trade_date < $3
                 order by isin, trade_date desc, traded_cents desc, symbol
             ), span as (
                select isin, min(trade_date) as first_date, max(trade_date) as last_date
                  from b3_history_staging
                 where batch = $1 and trade_date >= $2 and trade_date < $3
                 group by isin
             )
             insert into b3_history_assets as a
                (isin, issuer, kind, symbol, short_name, specification, bdi, first_date, last_date)
             select l.isin, l.issuer, l.kind, l.symbol, l.short_name, l.specification, l.bdi,
                    s.first_date, s.last_date
               from latest l join span s using (isin)
             on conflict (isin) do update set
                issuer = case when excluded.last_date >= a.last_date then excluded.issuer else a.issuer end,
                kind = case when excluded.last_date >= a.last_date then excluded.kind else a.kind end,
                symbol = case when excluded.last_date >= a.last_date then excluded.symbol else a.symbol end,
                short_name = case when excluded.last_date >= a.last_date
                                  then excluded.short_name else a.short_name end,
                specification = case when excluded.last_date >= a.last_date
                                     then excluded.specification else a.specification end,
                bdi = case when excluded.last_date >= a.last_date then excluded.bdi else a.bdi end,
                first_date = least(a.first_date, excluded.first_date),
                last_date = greatest(a.last_date, excluded.last_date)",
        )
        .bind(batch)
        .bind(from)
        .bind(to)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "insert into b3_history_symbols as s (symbol, isin, first_date, last_date)
             select symbol, isin, min(trade_date), max(trade_date)
               from b3_history_staging
              where batch = $1 and trade_date >= $2 and trade_date < $3
              group by symbol, isin
             on conflict (symbol, isin) do update set
                first_date = least(s.first_date, excluded.first_date),
                last_date = greatest(s.last_date, excluded.last_date)",
        )
        .bind(batch)
        .bind(from)
        .bind(to)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "delete from b3_history_staging
              where batch = $1 and trade_date >= $2 and trade_date < $3",
        )
        .bind(batch)
        .bind(from)
        .bind(to)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok((rows, sessions))
    }

    // ------------------------------------------------------ os anos --

    pub async fn b3_history_years(&self) -> Result<Vec<HistoryYear>, StoreError> {
        let rows: Vec<YearRow> = sqlx::query_as(
            "select year, status, rows, sessions, first_session, last_session, complete, etag,
                    last_modified, downloaded_bytes, loaded_at, attempted_at, error
               from b3_history_years order by year",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(year_of).collect())
    }

    /// O ano lido inteiro (depois da passagem).
    pub async fn save_b3_history_year(
        &self,
        loaded: &LoadedYear,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into b3_history_years
                (year, status, rows, sessions, first_session, last_session, complete, etag,
                 last_modified, downloaded_bytes, loaded_at, attempted_at, error)
             values ($1, 'loaded', $2, $3, $4, $5, $6, $7, $8, $9, $10, $10, null)
             on conflict (year) do update set
                status = 'loaded', rows = excluded.rows, sessions = excluded.sessions,
                first_session = excluded.first_session, last_session = excluded.last_session,
                complete = excluded.complete, etag = excluded.etag,
                last_modified = excluded.last_modified,
                downloaded_bytes = excluded.downloaded_bytes, loaded_at = excluded.loaded_at,
                attempted_at = excluded.attempted_at, error = null",
        )
        .bind(loaded.year)
        .bind(i32::try_from(loaded.rows).unwrap_or(i32::MAX))
        .bind(i32::try_from(loaded.sessions).unwrap_or(i32::MAX))
        .bind(loaded.first_session)
        .bind(loaded.last_session)
        .bind(loaded.complete)
        .bind(&loaded.validators.etag)
        .bind(&loaded.validators.last_modified)
        .bind(i64::try_from(loaded.downloaded_bytes).unwrap_or(i64::MAX))
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// O ano não veio: `absent` (404) ou `failed`. O ano já lido continua
    /// lido (a conferência que falhou só anota a tentativa e o motivo).
    pub async fn record_b3_history_year(
        &self,
        year: i32,
        status: &str,
        error: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into b3_history_years as y (year, status, attempted_at, error)
             values ($1, $2, $3, $4)
             on conflict (year) do update set
                status = case when y.status = 'loaded' then 'loaded' else excluded.status end,
                attempted_at = excluded.attempted_at, error = excluded.error",
        )
        .bind(year)
        .bind(status)
        .bind(now)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// O arquivo do ano não mudou desde a leitura (304): o ano está
    /// completo.
    pub async fn complete_b3_history_year(
        &self,
        year: i32,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "update b3_history_years set complete = true, attempted_at = $2, error = null
              where year = $1 and status = 'loaded'",
        )
        .bind(year)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Os pregões que o mercado leu (`market_sessions`) e o histórico não
    /// tem, num ano já carregado (o do ano em curso, depois da carga anual),
    /// do mais novo ao mais velho, até `limit`.
    pub async fn b3_history_missing_sessions(&self, limit: i64) -> Result<Vec<Date>, StoreError> {
        let rows: Vec<(Date,)> = sqlx::query_as(
            "select m.trade_date
               from market_sessions m
               join b3_history_years y
                 on y.year = extract(year from m.trade_date)::int and y.status = 'loaded'
               left join b3_history_sessions h on h.trade_date = m.trade_date
              where m.status = 'read' and h.trade_date is null
              order by m.trade_date desc
              limit $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(d,)| d).collect())
    }

    // ------------------------------------------------ os emissores --

    /// Os emissores de companhia (ação ou unit) a ler: nunca lidos primeiro;
    /// depois os que negociaram nos últimos `active_days` dias, a cada
    /// `active_every` dias; os outros a cada `inactive_every`; com falha,
    /// depois de `retry_hours`, o dobro a cada falha seguida, até
    /// `retry_max_hours` (o emissor que a B3 nunca responde não a ocupa a
    /// cada rodada). Do que negociou por último ao mais velho.
    pub async fn b3_history_issuers_due(
        &self,
        now: OffsetDateTime,
        windows: IssuerWindows,
        limit: i64,
    ) -> Result<Vec<IssuerDue>, StoreError> {
        let rows: Vec<(String, Date)> = sqlx::query_as(
            "with companies as (
                select issuer, max(last_date) as last_traded
                  from b3_history_assets
                 where kind in ('stock', 'unit') and issuer ~ '^[A-Z0-9]{4}$'
                 group by issuer
             )
             select c.issuer, c.last_traded
               from companies c
               left join b3_history_issuers i on i.issuer = c.issuer
              where i.issuer is null
                 or (i.status = 'failed' and i.attempted_at <= $1 - make_interval(
                        hours => least($2 * (1 << least(greatest(i.failures, 1) - 1, 16)), $7)))
                 or (i.status <> 'failed' and c.last_traded >= $1::date - $3
                     and i.attempted_at <= $1 - make_interval(days => $4))
                 or (i.status <> 'failed' and c.last_traded < $1::date - $3
                     and i.attempted_at <= $1 - make_interval(days => $5))
              order by (i.issuer is null) desc, c.last_traded desc, c.issuer
              limit $6",
        )
        .bind(now)
        .bind(windows.retry_hours)
        .bind(windows.active_days)
        .bind(windows.active_every_days)
        .bind(windows.inactive_every_days)
        .bind(limit)
        .bind(windows.retry_max_hours)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(issuer, last_traded)| IssuerDue {
                issuer,
                last_traded,
            })
            .collect())
    }

    /// A leitura completa de um emissor: troca os eventos guardados numa
    /// transação (nunca metade).
    pub async fn save_b3_history_issuer(
        &self,
        issuer: &str,
        trading_name: Option<&str>,
        cash: &[CashRecord],
        stock: &[StockAnnouncement],
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("delete from b3_history_cash where issuer = $1")
            .bind(issuer)
            .execute(&mut *tx)
            .await?;
        sqlx::query("delete from b3_history_stock_events where issuer = $1")
            .bind(issuer)
            .execute(&mut *tx)
            .await?;
        // `seq` separa as linhas idênticas (cada parcela é um pagamento).
        let mut seen: BTreeMap<(&str, Date, &str, Decimal), i16> = BTreeMap::new();
        let mut seqs = Vec::with_capacity(cash.len());
        for c in cash {
            let n = seen
                .entry((
                    c.type_stock.as_str(),
                    c.record_date,
                    c.label.as_str(),
                    c.rate,
                ))
                .or_insert(0);
            seqs.push(*n);
            *n += 1;
        }
        sqlx::query(
            "insert into b3_history_cash (issuer, type_stock, record_date, label, rate, seq, approved_on)
             select $1, * from unnest($2::text[], $3::date[], $4::text[], $5::numeric[],
                                      $6::smallint[], $7::date[])",
        )
        .bind(issuer)
        .bind(cash.iter().map(|c| c.type_stock.as_str()).collect::<Vec<_>>())
        .bind(cash.iter().map(|c| c.record_date).collect::<Vec<_>>())
        .bind(cash.iter().map(|c| c.label.as_str()).collect::<Vec<_>>())
        .bind(cash.iter().map(|c| c.rate).collect::<Vec<_>>())
        .bind(&seqs)
        .bind(cash.iter().map(|c| c.approved_on).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "insert into b3_history_stock_events (issuer, isin, record_date, label, factor, seq, approved_on)
             select $1, isin, record_date, label, factor,
                    (row_number() over (partition by isin, record_date, label, factor) - 1)::smallint,
                    approved_on
               from unnest($2::text[], $3::date[], $4::text[], $5::numeric[], $6::date[])
                    as e (isin, record_date, label, factor, approved_on)",
        )
        .bind(issuer)
        .bind(stock.iter().map(|s| s.isin.as_str()).collect::<Vec<_>>())
        .bind(stock.iter().map(|s| s.record_date).collect::<Vec<_>>())
        .bind(stock.iter().map(|s| s.label.as_str()).collect::<Vec<_>>())
        .bind(stock.iter().map(|s| s.factor).collect::<Vec<_>>())
        .bind(stock.iter().map(|s| s.approved_on).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "insert into b3_history_issuers
                (issuer, status, trading_name, cash_rows, stock_rows, cash_since, fetched_at,
                 attempted_at, error)
             values ($1, 'read', $2, $3, $4, $5, $6, $6, null)
             on conflict (issuer) do update set
                status = 'read', trading_name = excluded.trading_name,
                cash_rows = excluded.cash_rows, stock_rows = excluded.stock_rows,
                cash_since = excluded.cash_since, fetched_at = excluded.fetched_at,
                attempted_at = excluded.attempted_at, error = null, failures = 0",
        )
        .bind(issuer)
        .bind(trading_name)
        .bind(count(cash.len()))
        .bind(count(stock.len()))
        .bind(cash.iter().map(|c| c.record_date).min())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// O emissor não foi lido: `absent` (a B3 não o conhece) ou `failed`. O
    /// lido antes continua valendo (os eventos e a data da leitura ficam).
    /// `failures` conta as falhas seguidas (a espera da próxima tentativa).
    pub async fn record_b3_history_issuer(
        &self,
        issuer: &str,
        status: &str,
        error: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into b3_history_issuers as i (issuer, status, attempted_at, error, failures)
             values ($1, $2, $3, $4, case when $2 = 'failed' then 1 else 0 end)
             on conflict (issuer) do update set
                status = case when i.fetched_at is not null and excluded.status = 'failed'
                              then i.status else excluded.status end,
                attempted_at = excluded.attempted_at, error = excluded.error,
                failures = case when excluded.status = 'failed' then i.failures + 1 else 0 end",
        )
        .bind(issuer)
        .bind(status)
        .bind(now)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ------------------------------------------------------ a leitura --

    pub async fn b3_history_asset(&self, isin: &str) -> Result<Option<HistoryAsset>, StoreError> {
        let row: Option<AssetRow> = sqlx::query_as(
            "select isin, issuer, kind, symbol, short_name, specification, first_date, last_date
               from b3_history_assets where isin = $1",
        )
        .bind(isin)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.and_then(
            |(isin, issuer, kind, symbol, short_name, specification, first_date, last_date)| {
                Some(HistoryAsset {
                    isin,
                    issuer,
                    kind: HistoryKind::parse(&kind)?,
                    symbol,
                    short_name,
                    specification,
                    first_date,
                    last_date,
                })
            },
        ))
    }

    /// Os ISINs que negociaram com o ticker, do uso mais novo ao mais velho.
    pub async fn b3_history_symbol_uses(&self, symbol: &str) -> Result<Vec<SymbolUse>, StoreError> {
        let rows: Vec<(String, Date, Date)> = sqlx::query_as(
            "select isin, first_date, last_date from b3_history_symbols
              where symbol = $1 order by last_date desc, first_date desc, isin",
        )
        .bind(symbol)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(isin, first_date, last_date)| SymbolUse {
                isin,
                first_date,
                last_date,
            })
            .collect())
    }

    /// Os pregões do papel de `from` a `to` (inclusive), crus, em ordem.
    pub async fn b3_history_bars(
        &self,
        isin: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<Bar>, StoreError> {
        type Row = (
            Date,
            String,
            Decimal,
            Decimal,
            Decimal,
            Decimal,
            Decimal,
            i32,
            i64,
            i64,
            i32,
        );
        let rows: Vec<Row> = sqlx::query_as(
            "select trade_date, symbol, open_price, high_price, low_price, avg_price, close_price,
                    trades, quantity, traded_cents, quote_factor
               from b3_history_quotes
              where isin = $1 and trade_date between $2 and $3
              order by trade_date",
        )
        .bind(isin)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    date,
                    symbol,
                    open,
                    high,
                    low,
                    average,
                    close,
                    trades,
                    quantity,
                    cents,
                    quote_factor,
                )| Bar {
                    date,
                    symbol,
                    open: open.normalize(),
                    high: high.normalize(),
                    low: low.normalize(),
                    average: average.normalize(),
                    close: close.normalize(),
                    raw_close: close.normalize(),
                    factor: Decimal::ONE,
                    trades,
                    quantity,
                    traded_value: Decimal::new(cents, 2),
                    quote_factor,
                },
            )
            .collect())
    }

    pub async fn b3_history_issuer(
        &self,
        issuer: &str,
    ) -> Result<Option<HistoryIssuer>, StoreError> {
        let issuer = issuer.to_owned();
        Ok(self
            .b3_history_issuers(std::slice::from_ref(&issuer))
            .await?
            .remove(&issuer))
    }

    /// A leitura dos eventos de cada emissor pedido (o nunca visto fica de
    /// fora).
    pub async fn b3_history_issuers(
        &self,
        issuers: &[String],
    ) -> Result<HashMap<String, HistoryIssuer>, StoreError> {
        let rows: Vec<IssuerRow> = sqlx::query_as(
            "select issuer, status, trading_name, cash_rows, cash_since, fetched_at
                   from b3_history_issuers where issuer = any($1)",
        )
        .bind(issuers)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(issuer, status, trading_name, cash_rows, cash_since, fetched_at)| {
                    (
                        issuer.clone(),
                        HistoryIssuer {
                            issuer,
                            status,
                            trading_name,
                            cash_rows,
                            cash_since,
                            fetched_at,
                        },
                    )
                },
            )
            .collect())
    }

    /// Os proventos em dinheiro de cada emissor pedido, de todas as espécies,
    /// pela data com.
    pub async fn b3_history_cash(
        &self,
        issuers: &[String],
    ) -> Result<HashMap<String, Vec<CashRecord>>, StoreError> {
        type Row = (String, String, Date, String, Decimal, Option<Date>);
        let rows: Vec<Row> = sqlx::query_as(
            "select issuer, type_stock, record_date, label, rate, approved_on
               from b3_history_cash where issuer = any($1)
              order by issuer, record_date, label, rate, seq",
        )
        .bind(issuers)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, Vec<CashRecord>> = HashMap::new();
        for (issuer, type_stock, record_date, label, rate, approved_on) in rows {
            out.entry(issuer).or_default().push(CashRecord {
                type_stock,
                label,
                record_date,
                rate: rate.normalize(),
                approved_on,
            });
        }
        Ok(out)
    }

    /// Os eventos em ações de cada ISIN pedido, da página do emissor, pela
    /// data com.
    pub async fn b3_history_stock_events(
        &self,
        isins: &[String],
    ) -> Result<HashMap<String, Vec<StockAnnouncement>>, StoreError> {
        type Row = (String, String, Date, String, Decimal, Option<Date>);
        let rows: Vec<Row> = sqlx::query_as(
            "select issuer, isin, record_date, label, factor, approved_on
               from b3_history_stock_events where isin = any($1)
              order by isin, record_date, label, factor, seq",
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

    /// Como está a carga: os anos, os pregões, os papéis e os emissores
    /// lidos.
    pub async fn b3_history_status(&self) -> Result<HistoryStatus, StoreError> {
        let years = self.b3_history_years().await?;
        let (first_session, last_session, sessions): (Option<Date>, Option<Date>, i64) =
            sqlx::query_as(
                "select min(trade_date), max(trade_date), count(*) from b3_history_sessions",
            )
            .fetch_one(&self.pool)
            .await?;
        let (assets,): (i64,) = sqlx::query_as("select count(*) from b3_history_assets")
            .fetch_one(&self.pool)
            .await?;
        let (issuers_read,): (i64,) =
            sqlx::query_as("select count(*) from b3_history_issuers where fetched_at is not null")
                .fetch_one(&self.pool)
                .await?;
        let (yahoo_read,): (i64,) =
            sqlx::query_as("select count(*) from b3_history_yahoo where checked_at is not null")
                .fetch_one(&self.pool)
                .await?;
        Ok(HistoryStatus {
            years,
            first_session,
            last_session,
            sessions,
            assets,
            issuers_read,
            yahoo_read,
        })
    }
}

/// As janelas da leitura de eventos dos emissores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IssuerWindows {
    /// Quantos dias sem negociar o emissor ainda conta como ativo.
    pub active_days: i32,
    /// De quantos em quantos dias o emissor ativo é lido de novo.
    pub active_every_days: i32,
    /// De quantos em quantos dias o que saiu da bolsa é lido de novo.
    pub inactive_every_days: i32,
    /// Depois de quantas horas a leitura que falhou é tentada de novo (a
    /// primeira vez; dobra a cada falha seguida).
    pub retry_hours: i32,
    /// O teto da espera depois de falhas seguidas.
    pub retry_max_hours: i32,
}
