//! Os dados de ETF no Postgres (migrações 0053 e 0054, docs/dados-etf.md): o estado de
//! cada arquivo lido, o que os leitores da CVM, da B3 e da SEC trazem, a
//! diferença para o índice e a mediana dos ETFs da B3.
//!
//! As contas (taxa estimada, respostas) são feitas na leitura
//! (`domain::etf_metrics`): mudar a regra não pede baixar de novo.

use std::collections::HashMap;

use rust_decimal::Decimal;
use sqlx::FromRow;
use time::{Date, OffsetDateTime};

use super::{Store, StoreError};
use crate::domain::auto_answers::Reason;
use crate::domain::etf_metrics::{
    aggregate_nport, estimate_fee, lending, EtfData, Fee, LedgerMonth, Lending, Measure, Median,
    NetAssets, PortfolioStats, PriceTracking, Tracking, Turnover, UniverseEtf, Venue, FEEDER_SHARE,
};
use crate::domain::fundamentals::us::sec_ticker;
use crate::etf_data::b3::{EtfDetail, EtfKind, ListedEtf};
use crate::etf_data::cvm::{operating, CdaFund, CvmFund, LedgerRow};
use crate::etf_data::sec::{FundClass, NcenFund, NportReport, RrFact};
use crate::etf_data::tracking::{
    index_label, TrackingRow, PROBLEM_INDEX_NOT_OPEN, PROBLEM_PRICE_JUMP, PROBLEM_UNKNOWN_INDEX,
};
use crate::fundamentals::download::Validators;

/// A chave em `etf_sources` que diz se a SEC está ligada.
pub const SEC_KEY: &str = "sec";
/// Quantos meses de balancete se guardam por fundo (dois exercícios e folga).
pub const LEDGER_MONTHS: i64 = 26;

/// O estado de um arquivo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EtfSourceState {
    pub validators: Validators,
    pub checked_at: Option<OffsetDateTime>,
    pub attempted_at: Option<OffsetDateTime>,
    pub last_error: Option<String>,
    pub disabled_reason: Option<String>,
}

/// Um ETF da B3 que a tarefa lê (alguém tem, segue ou abriu).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedEtf {
    pub acronym: String,
    pub b3_id: i64,
    pub kind: EtfKind,
    pub name: String,
    pub trading_code: Option<String>,
    pub cnpj: Option<String>,
    pub detail_at: Option<OffsetDateTime>,
    /// A última leitura do detalhe que falhou depois das tentativas.
    pub detail_attempted_at: Option<OffsetDateTime>,
    /// Por que falhou (vazio quando a última leitura deu certo).
    pub detail_error: Option<String>,
}

/// Um ETF da lista da B3 com o que a régua de quem está fora lê dele
/// (proposta de Metas § 4.3.6): o código, o nome, a lista, o CNPJ e o que o
/// registro e a carteira da CVM dizem (gestora, alimentador).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct B3EtfPaper {
    /// O código de negociação (`BOVA11`): a chave do cache `auto_answers` e
    /// de `market_income`. Sem o detalhe da B3, a sigla com 11.
    pub symbol: String,
    pub acronym: String,
    pub kind: EtfKind,
    /// O nome do fundo na lista da B3.
    pub name: String,
    /// `None`: o detalhe da B3 ainda não foi lido (`etf_data_pending`).
    pub cnpj: Option<String>,
    /// A gestora no registro da CVM.
    pub manager: Option<String>,
    /// Mais da metade da carteira em cotas de outro fundo (o ETF da B3 de
    /// índice de fora que compra o ETF de lá).
    pub feeder: bool,
}

/// Uma série dos EUA que a tarefa lê, com o estado do N-PORT.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct WantedSeries {
    pub series_id: String,
    pub cik: i32,
    pub accession: Option<String>,
    pub checked_at: Option<OffsetDateTime>,
    pub attempted_at: Option<OffsetDateTime>,
}

/// O que está gravado do detalhe de um ETF da B3, lido ao reservar.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct EtfDetailState {
    pub cnpj: Option<String>,
    pub detail_at: Option<OffsetDateTime>,
    pub detail_attempted_at: Option<OffsetDateTime>,
    pub detail_error: Option<String>,
}

/// O estado do N-PORT de uma série, lido ao reservar.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct NportState {
    pub accession: Option<String>,
    pub checked_at: Option<OffsetDateTime>,
    /// A última leitura que falhou (a reserva não conta como tentativa).
    pub attempted_at: Option<OffsetDateTime>,
}

#[derive(FromRow)]
struct SourceRow {
    etag: Option<String>,
    last_modified: Option<String>,
    checked_at: Option<OffsetDateTime>,
    attempted_at: Option<OffsetDateTime>,
    last_error: Option<String>,
    disabled_reason: Option<String>,
}

impl From<SourceRow> for EtfSourceState {
    fn from(r: SourceRow) -> Self {
        Self {
            validators: Validators {
                etag: r.etag,
                last_modified: r.last_modified,
            },
            checked_at: r.checked_at,
            attempted_at: r.attempted_at,
            last_error: r.last_error,
            disabled_reason: r.disabled_reason,
        }
    }
}

#[derive(FromRow)]
struct ListingRow {
    acronym: String,
    b3_id: i64,
    kind: String,
    name: String,
    trading_code: Option<String>,
    cnpj: Option<String>,
    detail_at: Option<OffsetDateTime>,
    detail_attempted_at: Option<OffsetDateTime>,
    detail_error: Option<String>,
}

impl ListingRow {
    fn wanted(self) -> Option<WantedEtf> {
        Some(WantedEtf {
            kind: EtfKind::parse(&self.kind)?,
            acronym: self.acronym,
            b3_id: self.b3_id,
            name: self.name,
            trading_code: self.trading_code,
            cnpj: self.cnpj,
            detail_at: self.detail_at,
            detail_attempted_at: self.detail_attempted_at,
            detail_error: self.detail_error,
        })
    }
}

#[derive(FromRow)]
struct FundRow {
    cnpj: String,
    status: String,
    constituted_on: Option<Date>,
    fiscal_year_end_month: Option<i16>,
    net_assets: Option<Decimal>,
    net_assets_on: Option<Date>,
}

#[derive(FromRow)]
struct PortfolioRow {
    cnpj: String,
    reference: Date,
    net_assets: Decimal,
    holdings: i32,
    top_weight: Option<Decimal>,
    top10_weight: Option<Decimal>,
    lent_share: Decimal,
    government_share: Decimal,
    private_share: Decimal,
    fund_share: Decimal,
    confidential: bool,
}

impl PortfolioRow {
    fn stats(self) -> PortfolioStats {
        PortfolioStats {
            reference: self.reference,
            net_assets: self.net_assets,
            holdings: u32::try_from(self.holdings).unwrap_or_default(),
            top_weight: self.top_weight,
            top10_weight: self.top10_weight,
            lent_share: self.lent_share,
            government_share: self.government_share,
            private_share: self.private_share,
            fund_share: self.fund_share,
            confidential: self.confidential,
        }
    }
}

#[derive(FromRow)]
struct TrackingDbRow {
    index_code: Option<String>,
    from_date: Option<Date>,
    to_date: Option<Date>,
    etf_return: Option<Decimal>,
    index_return: Option<Decimal>,
    problem: Option<String>,
}

#[derive(FromRow)]
struct TrackedRow {
    cnpj: String,
    #[sqlx(flatten)]
    row: TrackingDbRow,
}

impl TrackingDbRow {
    fn tracking(self) -> Tracking {
        let label = self.index_code.as_deref().map(index_label);
        if let (Some(from), Some(to), Some(etf_return), Some(index_return), Some(label)) = (
            self.from_date,
            self.to_date,
            self.etf_return,
            self.index_return,
            label.clone(),
        ) {
            return Tracking::Price(PriceTracking {
                index_label: label,
                from,
                to,
                etf_return,
                index_return,
            });
        }
        let reason = match self.problem.as_deref() {
            Some(PROBLEM_INDEX_NOT_OPEN | PROBLEM_UNKNOWN_INDEX) => Reason::IndexNotOpen,
            Some(PROBLEM_PRICE_JUMP) => Reason::UnadjustedPrice,
            _ => Reason::InsufficientHistory,
        };
        Tracking::Unavailable {
            reason,
            index_label: label,
        }
    }

    fn price(self) -> Option<PriceTracking> {
        match self.tracking() {
            Tracking::Price(p) => Some(p),
            _ => None,
        }
    }
}

#[derive(FromRow)]
struct NcenRow {
    report_date: Date,
    is_etf: Option<bool>,
    is_index: Option<bool>,
    tracking_difference: Option<Decimal>,
    tracking_error: Option<Decimal>,
}

#[derive(FromRow)]
struct RrRow {
    class_id: String,
    tag: String,
    value: Decimal,
    period_end: Option<Date>,
    filed: Date,
}

#[derive(FromRow)]
struct NportRow {
    report_date: Option<Date>,
    net_assets: Option<Decimal>,
    holdings: Option<i32>,
    top_weight: Option<Decimal>,
    top10_weight: Option<Decimal>,
}

fn interval(duration: time::Duration) -> String {
    format!("{} seconds", duration.whole_seconds())
}

fn first_of_month(day: Date) -> Date {
    day.replace_day(1).unwrap_or(day)
}

/// A sigla da B3 de um código de negociação (`BOVA11` → `BOVA`).
pub fn acronym(symbol: &str) -> Option<String> {
    let upper = symbol.trim().trim_end_matches(".SA").to_ascii_uppercase();
    let head: String = upper.chars().take(4).collect();
    (head.len() == 4 && head.chars().all(|c| c.is_ascii_alphanumeric())).then_some(head)
}

impl Store {
    // -- estado dos arquivos ------------------------------------------------

    pub async fn etf_source(&self, key: &str) -> Result<EtfSourceState, StoreError> {
        let row: Option<SourceRow> = sqlx::query_as(
            "select etag, last_modified, checked_at, attempted_at, last_error, disabled_reason
               from etf_sources where key = $1",
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map_or_else(EtfSourceState::default, EtfSourceState::from))
    }

    /// Reserva a leitura de um arquivo e devolve o estado dele lido na mesma
    /// consulta que reservou. `None`: outra réplica está lendo.
    ///
    /// O estado que a volta leu antes pode estar velho (outra réplica pode ter
    /// acabado de ler o arquivo e soltado a reserva): quem reserva decide de
    /// novo com este e solta a reserva ([`Store::release_etf_source`]) se não
    /// precisa mais. A reserva não grava `attempted_at`: ele marca a última
    /// falha ([`Store::record_etf_source_failure`]), e a espera depois dela é
    /// decidida com este mesmo estado.
    pub async fn claim_etf_source(
        &self,
        key: &str,
        now: OffsetDateTime,
        lease: time::Duration,
    ) -> Result<Option<EtfSourceState>, StoreError> {
        let claimed: Option<SourceRow> = sqlx::query_as(
            "insert into etf_sources as s (key, claimed_until)
             values ($1, $2::timestamptz + $3::interval)
             on conflict (key) do update set claimed_until = excluded.claimed_until
              where s.claimed_until is null or s.claimed_until <= $2::timestamptz
             returning etag, last_modified, checked_at, attempted_at, last_error,
                       disabled_reason",
        )
        .bind(key)
        .bind(now)
        .bind(interval(lease))
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed.map(EtfSourceState::from))
    }

    /// Solta a reserva de um arquivo que, relido o estado, não precisava mais
    /// ser lido.
    pub async fn release_etf_source(&self, key: &str) -> Result<(), StoreError> {
        sqlx::query("update etf_sources set claimed_until = null where key = $1")
            .bind(key)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Leu (ou o servidor disse que não mudou): grava a versão, quando há, e a
    /// conferência.
    pub async fn record_etf_source_read(
        &self,
        key: &str,
        validators: Option<&Validators>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into etf_sources as s (key, etag, last_modified, checked_at)
             values ($1, $2, $3, $4)
             on conflict (key) do update set
                etag = case when $5 then excluded.etag else s.etag end,
                last_modified = case when $5 then excluded.last_modified else s.last_modified end,
                checked_at = excluded.checked_at, last_error = null, claimed_until = null",
        )
        .bind(key)
        .bind(validators.and_then(|v| v.etag.clone()))
        .bind(validators.and_then(|v| v.last_modified.clone()))
        .bind(now)
        .bind(validators.is_some())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Uma leitura que falhou: a versão e a conferência ficam como estavam, e
    /// `attempted_at` marca a falha (a espera de `etf_data::RETRY_AFTER`).
    pub async fn record_etf_source_failure(
        &self,
        key: &str,
        now: OffsetDateTime,
        error: &str,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into etf_sources as s (key, attempted_at, last_error) values ($1, $2, $3)
             on conflict (key) do update set attempted_at = excluded.attempted_at,
                last_error = excluded.last_error, claimed_until = null",
        )
        .bind(key)
        .bind(now)
        .bind(error.chars().take(500).collect::<String>())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Grava por que a leitura está desligada (`None`: ligada).
    pub async fn set_etf_source_disabled(
        &self,
        key: &str,
        reason: Option<&str>,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into etf_sources (key, disabled_reason) values ($1, $2)
             on conflict (key) do update set disabled_reason = excluded.disabled_reason",
        )
        .bind(key)
        .bind(reason)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // -- CVM ------------------------------------------------------------------

    /// Troca o registro dos fundos de índice inteiro (uma transação).
    pub async fn replace_etf_cvm_funds(&self, funds: &[CvmFund]) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("select pg_advisory_xact_lock(hashtextextended('etf:cvm_funds', 0))")
            .execute(&mut *tx)
            .await?;
        sqlx::query("delete from etf_cvm_funds")
            .execute(&mut *tx)
            .await?;
        for chunk in funds.chunks(1000) {
            let cnpj: Vec<&str> = chunk.iter().map(|f| f.cnpj.as_str()).collect();
            let name: Vec<String> = chunk
                .iter()
                .map(|f| f.name.chars().take(300).collect())
                .collect();
            let status: Vec<String> = chunk
                .iter()
                .map(|f| f.status.chars().take(60).collect())
                .collect();
            let constituted: Vec<Option<Date>> = chunk.iter().map(|f| f.constituted_on).collect();
            let fiscal: Vec<Option<i16>> = chunk
                .iter()
                .map(|f| f.fiscal_year_end_month.map(i16::from))
                .collect();
            let assets: Vec<Option<Decimal>> = chunk.iter().map(|f| f.net_assets).collect();
            let assets_on: Vec<Option<Date>> = chunk.iter().map(|f| f.net_assets_on).collect();
            let manager: Vec<Option<String>> = chunk
                .iter()
                .map(|f| f.manager.as_ref().map(|m| m.chars().take(300).collect()))
                .collect();
            sqlx::query(
                "insert into etf_cvm_funds (cnpj, name, status, constituted_on,
                    fiscal_year_end_month, net_assets, net_assets_on, manager)
                 select * from unnest($1::text[], $2::text[], $3::text[], $4::date[],
                    $5::smallint[], $6::numeric[], $7::date[], $8::text[])
                 on conflict (cnpj) do nothing",
            )
            .bind(&cnpj)
            .bind(&name)
            .bind(&status)
            .bind(&constituted)
            .bind(&fiscal)
            .bind(&assets)
            .bind(&assets_on)
            .bind(&manager)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Grava a carteira de cada fundo (só se for do mesmo mês ou mais nova
    /// que a gravada).
    pub async fn save_etf_portfolios(&self, funds: &[CdaFund]) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        for f in funds {
            let s = &f.stats;
            sqlx::query(
                "insert into etf_portfolios as p (cnpj, reference, net_assets, holdings, top_weight,
                    top10_weight, lent_share, government_share, private_share, fund_share, confidential)
                 values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
                 on conflict (cnpj) do update set reference = excluded.reference,
                    net_assets = excluded.net_assets, holdings = excluded.holdings,
                    top_weight = excluded.top_weight, top10_weight = excluded.top10_weight,
                    lent_share = excluded.lent_share, government_share = excluded.government_share,
                    private_share = excluded.private_share, fund_share = excluded.fund_share,
                    confidential = excluded.confidential
                  where p.reference <= excluded.reference",
            )
            .bind(&f.cnpj)
            .bind(s.reference)
            .bind(s.net_assets)
            .bind(i32::try_from(s.holdings).unwrap_or(i32::MAX))
            .bind(s.top_weight)
            .bind(s.top10_weight)
            .bind(s.lent_share)
            .bind(s.government_share)
            .bind(s.private_share)
            .bind(s.fund_share)
            .bind(s.confidential)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Grava os meses do balancete e apaga os de mais de [`LEDGER_MONTHS`]
    /// meses antes de `today`.
    pub async fn save_etf_ledger(&self, rows: &[LedgerRow], today: Date) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        for chunk in rows.chunks(2000) {
            let cnpj: Vec<&str> = chunk.iter().map(|r| r.cnpj.as_str()).collect();
            let month: Vec<Date> = chunk.iter().map(|r| first_of_month(r.month)).collect();
            let fee: Vec<Decimal> = chunk.iter().map(|r| r.fee_accumulated).collect();
            let assets: Vec<Decimal> = chunk.iter().map(|r| r.net_assets).collect();
            sqlx::query(
                "insert into etf_ledger (cnpj, month, fee_accumulated, net_assets)
                 select * from unnest($1::text[], $2::date[], $3::numeric[], $4::numeric[])
                 on conflict (cnpj, month) do update set fee_accumulated = excluded.fee_accumulated,
                    net_assets = excluded.net_assets",
            )
            .bind(&cnpj)
            .bind(&month)
            .bind(&fee)
            .bind(&assets)
            .execute(&mut *tx)
            .await?;
        }
        let oldest = first_of_month(today - time::Duration::days(LEDGER_MONTHS * 31));
        sqlx::query("delete from etf_ledger where month < $1")
            .bind(oldest)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    // -- B3 -------------------------------------------------------------------

    /// Troca a lista de ETFs da B3 (o detalhe já lido de quem continua
    /// listado fica).
    pub async fn replace_etf_b3_listing(
        &self,
        etfs: &[ListedEtf],
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        let acronyms: Vec<&str> = etfs.iter().map(|e| e.acronym.as_str()).collect();
        let ids: Vec<i64> = etfs.iter().map(|e| e.b3_id).collect();
        let kinds: Vec<&str> = etfs.iter().map(|e| e.kind.code()).collect();
        let names: Vec<&str> = etfs.iter().map(|e| e.name.as_str()).collect();
        sqlx::query("delete from etf_b3_listing where not (acronym = any($1::text[]))")
            .bind(&acronyms)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "insert into etf_b3_listing (acronym, b3_id, kind, name, listed_at)
             select a, i, k, n, $5 from unnest($1::text[], $2::bigint[], $3::text[], $4::text[])
                as t(a, i, k, n)
             on conflict (acronym) do update set b3_id = excluded.b3_id, kind = excluded.kind,
                name = excluded.name, listed_at = excluded.listed_at",
        )
        .bind(&acronyms)
        .bind(&ids)
        .bind(&kinds)
        .bind(&names)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Os ETFs da B3 que alguém tem, segue ou abriu nos últimos 30 dias.
    pub async fn etf_wanted_b3(&self, now: OffsetDateTime) -> Result<Vec<WantedEtf>, StoreError> {
        let rows: Vec<ListingRow> = sqlx::query_as(
            "select acronym, b3_id, kind, name, trading_code, cnpj, detail_at,
                    detail_attempted_at, detail_error
               from etf_b3_listing
              where acronym in (
                    select upper(left(symbol, 4)) from assets
                     where symbol is not null and listed_on_b3
                    union
                    select upper(left(symbol, 4)) from etf_requests
                     where requested_at > $1::timestamptz - interval '30 days'
                    union
                    select upper(left(symbol, 4)) from market_follows)
              order by acronym",
        )
        .bind(now)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().filter_map(ListingRow::wanted).collect())
    }

    /// Todos os ETFs da lista da B3.
    pub async fn etf_listing(&self) -> Result<Vec<WantedEtf>, StoreError> {
        let rows: Vec<ListingRow> = sqlx::query_as(
            "select acronym, b3_id, kind, name, trading_code, cnpj, detail_at,
                    detail_attempted_at, detail_error
               from etf_b3_listing order by acronym",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().filter_map(ListingRow::wanted).collect())
    }

    /// Todos os ETFs da lista da B3, com a gestora e se é alimentador (uma
    /// consulta). É o universo de ETF da régua de quem está fora e da renda
    /// por cota (`crate::universe_answers::b3_etfs`).
    pub async fn b3_etf_papers(&self) -> Result<Vec<B3EtfPaper>, StoreError> {
        type Row = (
            String,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            bool,
        );
        let rows: Vec<Row> = sqlx::query_as(
            "select l.acronym, l.kind, l.name, l.trading_code, l.cnpj, f.manager,
                    coalesce(p.fund_share > $1, false)
               from etf_b3_listing l
               left join etf_cvm_funds f on f.cnpj = l.cnpj
               left join etf_portfolios p on p.cnpj = l.cnpj
              order by l.acronym",
        )
        .bind(FEEDER_SHARE)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(acronym, kind, name, code, cnpj, manager, feeder)| {
                Some(B3EtfPaper {
                    symbol: code.unwrap_or_else(|| format!("{acronym}11")),
                    kind: EtfKind::parse(&kind)?,
                    acronym,
                    name,
                    cnpj,
                    manager,
                    feeder,
                })
            })
            .collect())
    }

    /// Os ETFs da lista da B3 no Yahoo (`BOVA11.SA`) e quando o histórico de
    /// proventos de cada um foi lido (`None`: nunca), no formato dos
    /// candidatos da rodada semanal do universo (`crate::income`): é dele que
    /// sai a renda por cota dos ETFs (quem acumula volta sem provento e fica
    /// `never_paid`).
    pub async fn etf_dividend_fetches(
        &self,
    ) -> Result<Vec<(String, Option<OffsetDateTime>)>, StoreError> {
        Ok(sqlx::query_as(
            "select y.symbol, f.fetched_at
               from (select coalesce(trading_code, acronym || '11') || '.SA' as symbol
                       from etf_b3_listing) y
               left join dividend_fetches f on f.symbol = y.symbol
              order by 1",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Reserva a leitura do detalhe de um ETF e devolve o detalhe gravado,
    /// lido na mesma consulta que reservou (quem reserva decide de novo com
    /// ele: a lista lida antes pode estar velha). `None`: outra réplica está
    /// lendo (ou a sigla saiu da lista).
    pub async fn claim_etf_detail(
        &self,
        acronym: &str,
        now: OffsetDateTime,
        lease: time::Duration,
    ) -> Result<Option<EtfDetailState>, StoreError> {
        Ok(sqlx::query_as(
            "update etf_b3_listing set detail_claimed_until = $2::timestamptz + $3::interval
              where acronym = $1
                and (detail_claimed_until is null or detail_claimed_until <= $2::timestamptz)
             returning cnpj, detail_at, detail_attempted_at, detail_error",
        )
        .bind(acronym)
        .bind(now)
        .bind(interval(lease))
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Grava o detalhe (o que veio vazio não apaga o gravado) e apaga o motivo
    /// da falha anterior.
    pub async fn save_etf_detail(
        &self,
        acronym: &str,
        detail: &EtfDetail,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "update etf_b3_listing set trading_code = coalesce($2, trading_code),
                cnpj = coalesce($3, cnpj), detail_at = $4, detail_error = null,
                detail_claimed_until = null
              where acronym = $1",
        )
        .bind(acronym)
        .bind(&detail.trading_code)
        .bind(&detail.cnpj)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// O detalhe falhou depois das tentativas: quando e por quê (o gravado
    /// continua valendo) e solta a reserva.
    pub async fn record_etf_detail_failure(
        &self,
        acronym: &str,
        now: OffsetDateTime,
        error: &str,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "update etf_b3_listing set detail_attempted_at = $2, detail_error = $3,
                detail_claimed_until = null
              where acronym = $1",
        )
        .bind(acronym)
        .bind(now)
        .bind(error.chars().take(500).collect::<String>())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn release_etf_detail(&self, acronym: &str) -> Result<(), StoreError> {
        sqlx::query("update etf_b3_listing set detail_claimed_until = null where acronym = $1")
            .bind(acronym)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Pede a leitura de um ETF da B3 aberto na página do ativo.
    pub async fn request_etf_symbol(
        &self,
        symbol: &str,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let Some(acronym) = acronym(symbol) else {
            return Ok(());
        };
        sqlx::query(
            "insert into etf_requests (symbol, requested_at) values ($1, $2)
             on conflict (symbol) do update set requested_at = excluded.requested_at",
        )
        .bind(acronym)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // -- diferença para o índice ---------------------------------------------

    /// Quando foi feita a conta de cada código de negociação.
    pub async fn etf_tracking_times(&self) -> Result<HashMap<String, OffsetDateTime>, StoreError> {
        let rows: Vec<(String, OffsetDateTime)> =
            sqlx::query_as("select symbol, computed_at from etf_tracking")
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().collect())
    }

    pub async fn save_etf_tracking(
        &self,
        symbol: &str,
        row: &TrackingRow,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let t = row.tracking.as_ref();
        sqlx::query(
            "insert into etf_tracking (symbol, index_code, from_date, to_date, etf_return,
                index_return, problem, computed_at)
             values ($1, $2, $3, $4, $5, $6, $7, $8)
             on conflict (symbol) do update set index_code = excluded.index_code,
                from_date = excluded.from_date, to_date = excluded.to_date,
                etf_return = excluded.etf_return, index_return = excluded.index_return,
                problem = excluded.problem, computed_at = excluded.computed_at",
        )
        .bind(symbol)
        .bind(&row.index_code)
        .bind(t.map(|t| t.from))
        .bind(t.map(|t| t.to))
        .bind(t.map(|t| t.etf_return))
        .bind(t.map(|t| t.index_return))
        .bind(row.problem)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // -- universo e mediana ----------------------------------------------------

    /// Os fundos de índice em funcionamento com patrimônio, com o que se sabe
    /// de cada um (a base da mediana).
    pub async fn etf_universe(&self) -> Result<Vec<UniverseEtf>, StoreError> {
        let funds: Vec<FundRow> = sqlx::query_as(
            "select cnpj, status, constituted_on, fiscal_year_end_month, net_assets, net_assets_on
               from etf_cvm_funds where net_assets > 0",
        )
        .fetch_all(&self.pool)
        .await?;
        let portfolios: HashMap<String, PortfolioStats> = self
            .etf_portfolio_rows(None)
            .await?
            .into_iter()
            .map(|r| (r.cnpj.clone(), r.stats()))
            .collect();
        let mut ledger: HashMap<String, Vec<LedgerMonth>> = HashMap::new();
        let rows: Vec<(String, Date, Decimal, Decimal)> = sqlx::query_as(
            "select cnpj, month, fee_accumulated, net_assets from etf_ledger order by cnpj, month",
        )
        .fetch_all(&self.pool)
        .await?;
        for (cnpj, month, fee_accumulated, net_assets) in rows {
            ledger.entry(cnpj).or_default().push(LedgerMonth {
                month,
                fee_accumulated,
                net_assets,
            });
        }
        let tracked: Vec<TrackedRow> = sqlx::query_as(
            "select l.cnpj, t.index_code, t.from_date, t.to_date, t.etf_return, t.index_return,
                    t.problem
               from etf_b3_listing l join etf_tracking t on t.symbol = l.trading_code
              where l.cnpj is not null",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut by_cnpj: HashMap<String, PriceTracking> = HashMap::new();
        for row in tracked {
            if let Some(p) = row.row.price() {
                by_cnpj.insert(row.cnpj, p);
            }
        }
        Ok(funds
            .into_iter()
            .filter(|f| operating(&f.status))
            .map(|f| {
                let months = ledger.remove(&f.cnpj).unwrap_or_default();
                let fiscal = f.fiscal_year_end_month.and_then(|m| u8::try_from(m).ok());
                UniverseEtf {
                    constituted_on: f.constituted_on,
                    net_assets: f
                        .net_assets
                        .zip(f.net_assets_on)
                        .map(|(value, on)| NetAssets { value, on }),
                    portfolio: portfolios.get(&f.cnpj).cloned(),
                    fee: estimate_fee(&months, fiscal),
                    tracking: by_cnpj.remove(&f.cnpj),
                }
            })
            .collect())
    }

    /// Troca as medianas.
    pub async fn replace_etf_medians(
        &self,
        medians: &[(Measure, Median)],
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("delete from etf_medians")
            .execute(&mut *tx)
            .await?;
        for (measure, m) in medians {
            sqlx::query(
                "insert into etf_medians (measure, median, sample, reference, computed_at)
                 values ($1, $2, $3, $4, $5)",
            )
            .bind(measure.code())
            .bind(m.value)
            .bind(i32::try_from(m.sample).unwrap_or(i32::MAX))
            .bind(m.reference)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn etf_medians(&self) -> Result<HashMap<Measure, Median>, StoreError> {
        let rows: Vec<(String, Decimal, i32, Option<Date>)> =
            sqlx::query_as("select measure, median, sample, reference from etf_medians")
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(code, value, sample, reference)| {
                Some((
                    Measure::parse(&code)?,
                    Median {
                        value,
                        sample: u32::try_from(sample).ok()?,
                        reference,
                    },
                ))
            })
            .collect())
    }

    // -- SEC ------------------------------------------------------------------

    /// Troca a lista de classes de fundo da SEC inteira.
    pub async fn replace_sec_fund_classes(&self, classes: &[FundClass]) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("select pg_advisory_xact_lock(hashtextextended('etf:sec_fund_classes', 0))")
            .execute(&mut *tx)
            .await?;
        sqlx::query("delete from sec_fund_classes")
            .execute(&mut *tx)
            .await?;
        for chunk in classes.chunks(2000) {
            let symbol: Vec<&str> = chunk.iter().map(|c| c.symbol.as_str()).collect();
            let cik: Vec<i32> = chunk.iter().map(|c| c.cik).collect();
            let series: Vec<&str> = chunk.iter().map(|c| c.series_id.as_str()).collect();
            let class: Vec<&str> = chunk.iter().map(|c| c.class_id.as_str()).collect();
            sqlx::query(
                "insert into sec_fund_classes (symbol, cik, series_id, class_id)
                 select * from unnest($1::text[], $2::int[], $3::text[], $4::text[])
                 on conflict (symbol) do nothing",
            )
            .bind(&symbol)
            .bind(&cik)
            .bind(&series)
            .bind(&class)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Grava o N-CEN de cada série (só se for o mesmo relatório ou mais novo).
    pub async fn save_sec_ncen(&self, funds: &[NcenFund]) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        for chunk in funds.chunks(1000) {
            let series: Vec<&str> = chunk.iter().map(|f| f.series_id.as_str()).collect();
            let report: Vec<Date> = chunk.iter().map(|f| f.report_date).collect();
            let accession: Vec<&str> = chunk.iter().map(|f| f.accession.as_str()).collect();
            let etf: Vec<Option<bool>> = chunk.iter().map(|f| f.is_etf).collect();
            let index: Vec<Option<bool>> = chunk.iter().map(|f| f.is_index).collect();
            let inverse: Vec<Option<bool>> = chunk.iter().map(|f| f.is_multi_inverse).collect();
            let lend: Vec<Option<bool>> = chunk.iter().map(|f| f.did_lend).collect();
            let diff: Vec<Option<Decimal>> = chunk.iter().map(|f| f.tracking_difference).collect();
            let error: Vec<Option<Decimal>> = chunk.iter().map(|f| f.tracking_error).collect();
            let assets: Vec<Option<Decimal>> =
                chunk.iter().map(|f| f.monthly_avg_net_assets).collect();
            sqlx::query(
                "insert into sec_ncen_funds as n (series_id, report_date, accession, is_etf, is_index,
                    is_multi_inverse, did_lend, tracking_difference, tracking_error,
                    monthly_avg_net_assets)
                 select * from unnest($1::text[], $2::date[], $3::text[], $4::bool[], $5::bool[],
                    $6::bool[], $7::bool[], $8::numeric[], $9::numeric[], $10::numeric[])
                 on conflict (series_id) do update set report_date = excluded.report_date,
                    accession = excluded.accession, is_etf = excluded.is_etf,
                    is_index = excluded.is_index, is_multi_inverse = excluded.is_multi_inverse,
                    did_lend = excluded.did_lend, tracking_difference = excluded.tracking_difference,
                    tracking_error = excluded.tracking_error,
                    monthly_avg_net_assets = excluded.monthly_avg_net_assets
                  where n.report_date <= excluded.report_date",
            )
            .bind(&series)
            .bind(&report)
            .bind(&accession)
            .bind(&etf)
            .bind(&index)
            .bind(&inverse)
            .bind(&lend)
            .bind(&diff)
            .bind(&error)
            .bind(&assets)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Grava os números do Risk/Return (só se for a mesma entrega ou mais nova).
    pub async fn save_sec_rr(&self, facts: &[RrFact]) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        for chunk in facts.chunks(2000) {
            let series: Vec<&str> = chunk.iter().map(|f| f.series_id.as_str()).collect();
            let class: Vec<&str> = chunk.iter().map(|f| f.class_id.as_str()).collect();
            let tag: Vec<&str> = chunk.iter().map(|f| f.tag.as_str()).collect();
            let value: Vec<Decimal> = chunk.iter().map(|f| f.value).collect();
            let period: Vec<Option<Date>> = chunk.iter().map(|f| f.period_end).collect();
            let filed: Vec<Date> = chunk.iter().map(|f| f.filed).collect();
            let accession: Vec<&str> = chunk.iter().map(|f| f.accession.as_str()).collect();
            sqlx::query(
                "insert into sec_rr_facts as r (series_id, class_id, tag, value, period_end, filed,
                    accession)
                 select * from unnest($1::text[], $2::text[], $3::text[], $4::numeric[], $5::date[],
                    $6::date[], $7::text[])
                 on conflict (series_id, class_id, tag) do update set value = excluded.value,
                    period_end = excluded.period_end, filed = excluded.filed,
                    accession = excluded.accession
                  where r.filed <= excluded.filed",
            )
            .bind(&series)
            .bind(&class)
            .bind(&tag)
            .bind(&value)
            .bind(&period)
            .bind(&filed)
            .bind(&accession)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// As séries dos EUA que alguém tem, segue ou abriu (os papéis de
    /// [`Store::sec_wanted_symbols`] que a lista de fundos da SEC tem).
    pub async fn sec_wanted_series(
        &self,
        now: OffsetDateTime,
    ) -> Result<Vec<WantedSeries>, StoreError> {
        let symbols = self.sec_wanted_symbols(now).await?;
        Ok(sqlx::query_as(
            "select distinct on (c.series_id) c.series_id, c.cik, n.accession, n.checked_at,
                    n.attempted_at
               from sec_fund_classes c left join sec_nport n on n.series_id = c.series_id
              where c.symbol = any($1::text[])
              order by c.series_id, c.cik",
        )
        .bind(&symbols)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Reserva a leitura do N-PORT de uma série e devolve o estado dele lido
    /// na mesma consulta que reservou (quem reserva decide de novo com ele: a
    /// lista lida antes pode estar velha). `None`: outra réplica está lendo.
    /// A reserva não grava `attempted_at` (ele marca a última falha).
    pub async fn claim_sec_nport(
        &self,
        series_id: &str,
        now: OffsetDateTime,
        lease: time::Duration,
    ) -> Result<Option<NportState>, StoreError> {
        Ok(sqlx::query_as(
            "insert into sec_nport as n (series_id, claimed_until)
             values ($1, $2::timestamptz + $3::interval)
             on conflict (series_id) do update set claimed_until = excluded.claimed_until
              where n.claimed_until is null or n.claimed_until <= $2::timestamptz
             returning accession, checked_at, attempted_at",
        )
        .bind(series_id)
        .bind(now)
        .bind(interval(lease))
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Solta a reserva de um N-PORT que, relido o estado, não precisava mais
    /// ser lido.
    pub async fn release_sec_nport(&self, series_id: &str) -> Result<(), StoreError> {
        sqlx::query("update sec_nport set claimed_until = null where series_id = $1")
            .bind(series_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Grava a carteira do N-PORT (ou só a conferência, com `report` vazio:
    /// o envio mais novo é o já lido).
    pub async fn save_sec_nport(
        &self,
        series_id: &str,
        report: Option<(&str, &NportReport)>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let Some((accession, report)) = report else {
            sqlx::query(
                "update sec_nport set checked_at = $2, last_error = null, claimed_until = null
                  where series_id = $1",
            )
            .bind(series_id)
            .bind(now)
            .execute(&self.pool)
            .await?;
            return Ok(());
        };
        let stats = aggregate_nport(report.report_date, report.net_assets, &report.positions);
        sqlx::query(
            "update sec_nport set report_date = $2, accession = $3, net_assets = $4, holdings = $5,
                top_weight = $6, top10_weight = $7, checked_at = $8, last_error = null,
                claimed_until = null
              where series_id = $1",
        )
        .bind(series_id)
        .bind(report.report_date)
        .bind(accession)
        .bind(report.net_assets)
        .bind(
            stats
                .as_ref()
                .map(|s| i32::try_from(s.holdings).unwrap_or(i32::MAX)),
        )
        .bind(stats.as_ref().and_then(|s| s.top_weight))
        .bind(stats.as_ref().and_then(|s| s.top10_weight))
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Uma leitura do N-PORT que falhou: `attempted_at` marca a falha (a
    /// espera de `etf_data::RETRY_AFTER`).
    pub async fn record_sec_nport_failure(
        &self,
        series_id: &str,
        now: OffsetDateTime,
        error: &str,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "update sec_nport set attempted_at = $2, last_error = $3, claimed_until = null
              where series_id = $1",
        )
        .bind(series_id)
        .bind(now)
        .bind(error.chars().take(500).collect::<String>())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // -- leitura para as respostas --------------------------------------------

    /// Muda quando algum dado de ETF muda (para o cache das respostas
    /// automáticas refazer as regras de ETF).
    pub async fn etf_data_fingerprint(&self) -> Result<String, StoreError> {
        // O detalhe da B3 (o CNPJ que liga a sigla ao fundo) chega sem leitura
        // de fonte nova: entra também.
        let (print,): (Option<String>,) = sqlx::query_as(
            "select concat_ws('|',
                coalesce((select max(checked_at)::text from etf_sources), '-'),
                coalesce((select max(computed_at)::text from etf_tracking), '-'),
                coalesce((select max(computed_at)::text from etf_medians), '-'),
                coalesce((select max(checked_at)::text from sec_nport), '-'),
                coalesce((select max(detail_at)::text from etf_b3_listing), '-'))",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(print.unwrap_or_default())
    }

    /// Uma impressão **do conteúdo** do dado de ETF que as respostas do
    /// universo leem (`Store::universe_answer_fingerprint`): a lista da B3 e
    /// os CNPJs, o registro, a carteira e o balancete da CVM, a distância para
    /// o índice, as medianas e o pregão. Ao contrário de
    /// [`Store::etf_data_fingerprint`], não muda com uma conferência que não
    /// trouxe nada novo (as fontes são conferidas várias vezes por dia), então
    /// só dado novo dispara a rodada dos ~244 ETFs.
    pub async fn etf_universe_fingerprint(&self) -> Result<String, StoreError> {
        let (print,): (Option<String>,) = sqlx::query_as(
            "select concat_ws('|',
                (select md5(coalesce(string_agg(
                    concat_ws(':', acronym, kind, trading_code, cnpj), ',' order by acronym), ''))
                   from etf_b3_listing),
                (select md5(coalesce(string_agg(
                    concat_ws(':', cnpj, status, manager, constituted_on, net_assets_on),
                    ',' order by cnpj), ''))
                   from etf_cvm_funds),
                (select md5(coalesce(string_agg(
                    concat_ws(':', cnpj, reference, holdings, confidential), ',' order by cnpj), ''))
                   from etf_portfolios),
                (select concat(count(*), ':', max(month)) from etf_ledger),
                (select md5(coalesce(string_agg(
                    concat_ws(':', symbol, index_code, from_date, to_date, problem),
                    ',' order by symbol), ''))
                   from etf_tracking),
                (select md5(coalesce(string_agg(
                    concat_ws(':', measure, median, sample, reference), ',' order by measure), ''))
                   from etf_medians),
                (select max(trade_date)::text from etf_sessions))",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(print.unwrap_or_default())
    }

    async fn etf_portfolio_rows(
        &self,
        cnpj: Option<&str>,
    ) -> Result<Vec<PortfolioRow>, StoreError> {
        Ok(sqlx::query_as(
            "select cnpj, reference, net_assets, holdings, top_weight, top10_weight, lent_share,
                    government_share, private_share, fund_share, confidential
               from etf_portfolios where $1::text is null or cnpj = $1",
        )
        .bind(cnpj)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Quanto da carteira está emprestado, por símbolo da B3: a carteira
    /// mensal da CVM do fundo ligado à sigla. Símbolo sem carteira que sirva
    /// (confidencial, velha ou ainda não lida) fica de fora.
    pub async fn etf_lending(
        &self,
        symbols: &[String],
        today: Date,
    ) -> Result<HashMap<String, Lending>, StoreError> {
        let mut by_acronym: HashMap<String, Vec<&String>> = HashMap::new();
        for symbol in symbols {
            if let Some(a) = acronym(symbol) {
                by_acronym.entry(a).or_default().push(symbol);
            }
        }
        if by_acronym.is_empty() {
            return Ok(HashMap::new());
        }
        let acronyms: Vec<&str> = by_acronym.keys().map(String::as_str).collect();
        let rows: Vec<(String, Date, Decimal, bool)> = sqlx::query_as(
            "select l.acronym, p.reference, p.lent_share, p.confidential
               from etf_b3_listing l join etf_portfolios p on p.cnpj = l.cnpj
              where l.acronym = any($1)",
        )
        .bind(&acronyms)
        .fetch_all(&self.pool)
        .await?;
        let mut out = HashMap::new();
        for (acronym, reference, lent_share, confidential) in rows {
            let lending = lending(reference, lent_share, confidential, today);
            for symbol in by_acronym.get(&acronym).into_iter().flatten() {
                if let Some(l) = lending {
                    out.insert((*symbol).clone(), l);
                }
            }
        }
        Ok(out)
    }

    /// O que se sabe de um ETF para as respostas automáticas.
    pub async fn etf_data_for(&self, symbol: &str, venue: Venue) -> Result<EtfData, StoreError> {
        match venue {
            Venue::B3 => self.etf_data_b3(symbol).await,
            Venue::Us => self.etf_data_us(symbol).await,
        }
    }

    async fn etf_data_b3(&self, symbol: &str) -> Result<EtfData, StoreError> {
        let mut data = EtfData::empty(Venue::B3);
        data.medians = self.etf_medians().await?;
        let listing_read = self
            .etf_source(crate::etf_data::B3_LIST_KEY)
            .await?
            .checked_at
            .is_some();
        let Some(acronym) = acronym(symbol) else {
            return Ok(data);
        };
        let row: Option<(Option<String>, Option<String>)> =
            sqlx::query_as("select cnpj, trading_code from etf_b3_listing where acronym = $1")
                .bind(&acronym)
                .fetch_optional(&self.pool)
                .await?;
        // Antes da primeira leitura da lista, "não é ETF" seria chute.
        data.identified = row.is_some() || !listing_read;
        let Some((cnpj, trading_code)) = row else {
            return Ok(data);
        };
        let code = trading_code.unwrap_or_else(|| format!("{acronym}11"));
        data.tracking = self.etf_tracking_of(&code).await?;
        // Na lista, sem o CNPJ do detalhe ainda: o que vem da CVM espera.
        let Some(cnpj) = cnpj else {
            data.cnpj_pending = true;
            return Ok(data);
        };
        let fund: Option<FundRow> = sqlx::query_as(
            "select cnpj, status, constituted_on, fiscal_year_end_month, net_assets, net_assets_on
               from etf_cvm_funds where cnpj = $1",
        )
        .bind(&cnpj)
        .fetch_optional(&self.pool)
        .await?;
        let mut fiscal = None;
        if let Some(f) = fund {
            data.constituted_on = f.constituted_on;
            data.net_assets = f
                .net_assets
                .zip(f.net_assets_on)
                .map(|(value, on)| NetAssets { value, on });
            fiscal = f.fiscal_year_end_month.and_then(|m| u8::try_from(m).ok());
        }
        data.portfolio = self
            .etf_portfolio_rows(Some(&cnpj))
            .await?
            .into_iter()
            .next()
            .map(PortfolioRow::stats);
        let months: Vec<LedgerMonth> = sqlx::query_as::<_, (Date, Decimal, Decimal)>(
            "select month, fee_accumulated, net_assets from etf_ledger where cnpj = $1 order by month",
        )
        .bind(&cnpj)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|(month, fee_accumulated, net_assets)| LedgerMonth {
            month,
            fee_accumulated,
            net_assets,
        })
        .collect();
        data.fee = estimate_fee(&months, fiscal).map(Fee::Estimate);
        Ok(data)
    }

    /// A diferença para o índice guardada de um código de negociação.
    async fn etf_tracking_of(&self, code: &str) -> Result<Option<Tracking>, StoreError> {
        let tracking: Option<TrackingDbRow> = sqlx::query_as(
            "select index_code, from_date, to_date, etf_return, index_return, problem
               from etf_tracking where symbol = $1",
        )
        .bind(code)
        .fetch_optional(&self.pool)
        .await?;
        Ok(tracking.map(TrackingDbRow::tracking))
    }

    async fn etf_data_us(&self, symbol: &str) -> Result<EtfData, StoreError> {
        let mut data = EtfData::empty(Venue::Us);
        if self.etf_source(SEC_KEY).await?.disabled_reason.is_some() {
            data.sec_disabled = true;
            return Ok(data);
        }
        let class: Option<(String, String)> =
            sqlx::query_as("select series_id, class_id from sec_fund_classes where symbol = $1")
                .bind(sec_ticker(symbol))
                .fetch_optional(&self.pool)
                .await?;
        let Some((series_id, class_id)) = class else {
            return Ok(data);
        };
        let ncen: Option<NcenRow> = sqlx::query_as(
            "select report_date, is_etf, is_index, tracking_difference, tracking_error
               from sec_ncen_funds where series_id = $1",
        )
        .bind(&series_id)
        .fetch_optional(&self.pool)
        .await?;
        data.identified = ncen.as_ref().and_then(|n| n.is_etf) != Some(false);
        if let Some(n) = ncen {
            data.tracking = match (n.tracking_difference, n.is_index) {
                (Some(difference), _) => Some(Tracking::Reported {
                    difference,
                    error: n.tracking_error,
                    report_date: n.report_date,
                    is_index: n.is_index,
                }),
                (None, Some(false)) => Some(Tracking::Unavailable {
                    reason: Reason::NotAnIndexFund,
                    index_label: None,
                }),
                (None, _) => None,
            };
        }
        let facts: Vec<RrRow> = sqlx::query_as(
            "select class_id, tag, value, period_end, filed from sec_rr_facts
              where series_id = $1 and class_id in ($2, '')",
        )
        .bind(&series_id)
        .bind(&class_id)
        .fetch_all(&self.pool)
        .await?;
        // A da classe vence a da série; a líquida vence a bruta.
        let pick = |tag: &str| {
            facts
                .iter()
                .filter(|f| f.tag == tag)
                .max_by_key(|f| (!f.class_id.is_empty(), f.filed))
        };
        data.fee = pick("NetExpensesOverAssets")
            .map(|f| (f, true))
            .or_else(|| pick("ExpensesOverAssets").map(|f| (f, false)))
            .map(|(f, net)| Fee::Declared {
                rate: f.value,
                net,
                period_end: f.period_end,
                filed: f.filed,
            });
        data.turnover = pick("PortfolioTurnoverRate").map(|f| Turnover {
            rate: f.value,
            period_end: f.period_end,
            filed: f.filed,
        });
        let nport: Option<NportRow> = sqlx::query_as(
            "select report_date, net_assets, holdings, top_weight, top10_weight
               from sec_nport where series_id = $1",
        )
        .bind(&series_id)
        .fetch_optional(&self.pool)
        .await?;
        if let Some(n) = nport {
            if let (Some(on), Some(value)) = (n.report_date, n.net_assets) {
                data.net_assets = Some(NetAssets { value, on });
                data.portfolio = n.holdings.map(|h| PortfolioStats {
                    reference: on,
                    net_assets: value,
                    holdings: u32::try_from(h).unwrap_or_default(),
                    top_weight: n.top_weight,
                    top10_weight: n.top10_weight,
                    lent_share: Decimal::ZERO,
                    government_share: Decimal::ZERO,
                    private_share: Decimal::ZERO,
                    fund_share: Decimal::ZERO,
                    confidential: false,
                });
            }
        }
        Ok(data)
    }
}
