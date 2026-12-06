//! Os fundamentos dos EUA no Postgres (migração 0048): a lista de tickers da
//! SEC, o cadastro e os fatos XBRL de cada empresa lida, o estado de cada
//! leitura e os papéis abertos na página do ativo.
//!
//! Como nos fundamentos da CVM: toda escrita é uma transação curta, a vez de
//! cada réplica é uma reserva no banco (`claimed_until`) e a conta é feita na
//! leitura (`domain::fundamentals::us`), então mudar a regra não pede baixar de
//! novo.

use std::collections::{BTreeSet, HashMap};

use rust_decimal::Decimal;
use sqlx::FromRow;
use time::{Date, OffsetDateTime};

use super::{Store, StoreError};
use crate::domain::fundamentals::us::{sec_ticker, UsFact, UsFiler};
use crate::fundamentals::download::Validators;
use crate::sec::parse::TickerEntry;

/// A chave da lista de tickers em `sec_sources`.
pub const TICKERS_KEY: &str = "company_tickers";

/// O estado de um arquivo da SEC (a lista de tickers).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SecSourceState {
    pub validators: Validators,
    pub checked_at: Option<OffsetDateTime>,
    pub attempted_at: Option<OffsetDateTime>,
    pub last_error: Option<String>,
    pub disabled_reason: Option<String>,
}

/// O estado de uma empresa na SEC.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SecCompanyState {
    pub cik: i32,
    pub validators: Validators,
    pub checked_at: Option<OffsetDateTime>,
    pub attempted_at: Option<OffsetDateTime>,
    pub last_error: Option<String>,
    pub no_facts: bool,
}

/// O que a leitura de um papel dos EUA encontra no banco.
#[derive(Debug, Clone, PartialEq)]
pub enum UsStored {
    /// A leitura da SEC está desligada e nada foi lido antes.
    Disabled(String),
    /// A lista de tickers da SEC (já lida) não tem o papel.
    NotInSec,
    /// A primeira leitura ainda não terminou.
    Pending,
    /// A SEC não tem balanço em XBRL da empresa.
    NoFacts,
    Ready(Box<UsRecord>),
}

/// O cadastro e os fatos de uma empresa, como foram gravados.
#[derive(Debug, Clone, PartialEq)]
pub struct UsRecord {
    pub filer: UsFiler,
    pub facts: Vec<UsFact>,
    pub checked_at: Option<OffsetDateTime>,
    pub last_error: Option<String>,
    /// A leitura da SEC está desligada agora (o dado é o da última leitura).
    pub disabled_reason: Option<String>,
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

#[derive(FromRow)]
struct CompanyRow {
    cik: i32,
    name: String,
    sic: Option<String>,
    sic_description: Option<String>,
    fiscal_year_end: Option<String>,
    tickers: Vec<String>,
    annual_form: Option<String>,
    facts_etag: Option<String>,
    facts_last_modified: Option<String>,
    no_facts: bool,
    checked_at: Option<OffsetDateTime>,
    attempted_at: Option<OffsetDateTime>,
    last_error: Option<String>,
}

impl From<SourceRow> for SecSourceState {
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

impl CompanyRow {
    fn filer(&self) -> UsFiler {
        UsFiler {
            cik: self.cik,
            name: self.name.clone(),
            sic: self.sic.clone(),
            sic_description: self.sic_description.clone(),
            fiscal_year_end: self.fiscal_year_end.clone(),
            tickers: self.tickers.clone(),
            annual_form: self.annual_form.clone(),
        }
    }

    fn state(&self) -> SecCompanyState {
        SecCompanyState {
            cik: self.cik,
            validators: Validators {
                etag: self.facts_etag.clone(),
                last_modified: self.facts_last_modified.clone(),
            },
            checked_at: self.checked_at,
            attempted_at: self.attempted_at,
            last_error: self.last_error.clone(),
            no_facts: self.no_facts,
        }
    }
}

#[derive(FromRow)]
struct FactRow {
    cik: i32,
    concept: String,
    unit: String,
    start_date: Option<Date>,
    end_date: Date,
    value: Decimal,
    form: String,
    filed: Date,
    accession: String,
}

macro_rules! company_columns {
    () => {
        "cik, name, sic, sic_description, fiscal_year_end, tickers, annual_form, facts_etag,
         facts_last_modified, no_facts, checked_at, attempted_at, last_error"
    };
}

fn interval(duration: time::Duration) -> String {
    format!("{} seconds", duration.whole_seconds())
}

impl Store {
    /// O estado da lista de tickers.
    pub async fn sec_source(&self, key: &str) -> Result<SecSourceState, StoreError> {
        let row: Option<SourceRow> = sqlx::query_as(
            "select etag, last_modified, checked_at, attempted_at, last_error, disabled_reason
               from sec_sources where key = $1",
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map_or_else(SecSourceState::default, SecSourceState::from))
    }

    /// Grava por que a leitura da SEC está desligada (`None`: ligada).
    pub async fn set_sec_disabled(&self, reason: Option<&str>) -> Result<(), StoreError> {
        sqlx::query(
            "insert into sec_sources (key, disabled_reason) values ($1, $2)
             on conflict (key) do update set disabled_reason = excluded.disabled_reason",
        )
        .bind(TICKERS_KEY)
        .bind(reason)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Reserva a leitura de um arquivo da SEC e devolve o estado dele lido na
    /// mesma consulta que reservou. `None`: outra réplica está lendo.
    ///
    /// O estado lido antes pode estar velho (outra réplica pode ter acabado de
    /// ler o arquivo e soltado a reserva): quem reserva decide de novo com
    /// este e solta a reserva ([`Store::release_sec_source`]) se não precisa
    /// mais. A reserva não grava `attempted_at`: ele marca a última falha.
    pub async fn claim_sec_source(
        &self,
        key: &str,
        now: OffsetDateTime,
        lease: time::Duration,
    ) -> Result<Option<SecSourceState>, StoreError> {
        let claimed: Option<SourceRow> = sqlx::query_as(
            "insert into sec_sources as s (key, claimed_until)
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
        Ok(claimed.map(SecSourceState::from))
    }

    /// Solta a reserva de um arquivo que, relido o estado, não precisava mais
    /// ser lido.
    pub async fn release_sec_source(&self, key: &str) -> Result<(), StoreError> {
        sqlx::query("update sec_sources set claimed_until = null where key = $1")
            .bind(key)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Troca a lista de tickers inteira (uma transação).
    pub async fn save_sec_tickers(
        &self,
        entries: &[TickerEntry],
        validators: &Validators,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("select pg_advisory_xact_lock(hashtextextended('sec:tickers', 0))")
            .execute(&mut *tx)
            .await?;
        sqlx::query("delete from sec_tickers")
            .execute(&mut *tx)
            .await?;
        for chunk in entries.chunks(2000) {
            let tickers: Vec<&str> = chunk.iter().map(|e| e.ticker.as_str()).collect();
            let ciks: Vec<i32> = chunk.iter().map(|e| e.cik).collect();
            let titles: Vec<&str> = chunk.iter().map(|e| e.title.as_str()).collect();
            sqlx::query(
                "insert into sec_tickers (ticker, cik, title)
                 select * from unnest($1::text[], $2::int[], $3::text[])
                 on conflict (ticker) do nothing",
            )
            .bind(&tickers)
            .bind(&ciks)
            .bind(&titles)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "update sec_sources set etag = $2, last_modified = $3, checked_at = $4,
                last_error = null, claimed_until = null
              where key = $1",
        )
        .bind(TICKERS_KEY)
        .bind(&validators.etag)
        .bind(&validators.last_modified)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// A lista não mudou (304): só a conferência.
    pub async fn record_sec_source_unchanged(
        &self,
        key: &str,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "update sec_sources set checked_at = $2, last_error = null, claimed_until = null
              where key = $1",
        )
        .bind(key)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Uma leitura que falhou: `attempted_at` marca a falha (a espera de
    /// `sec::RETRY_AFTER`).
    pub async fn record_sec_source_failure(
        &self,
        key: &str,
        now: OffsetDateTime,
        error: &str,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "update sec_sources set attempted_at = $2, last_error = $3, claimed_until = null
              where key = $1",
        )
        .bind(key)
        .bind(now)
        .bind(error.chars().take(500).collect::<String>())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Os papéis dos EUA que a tarefa lê: os de alguma carteira (Ações
    /// Internacionais e REITs fora da B3), os seguidos, os abertos na página
    /// do ativo nos últimos 30 dias e os da lista de estudo (`study_list`).
    pub async fn sec_wanted_symbols(&self, now: OffsetDateTime) -> Result<Vec<String>, StoreError> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "select symbol from assets
              where symbol is not null and not listed_on_b3 and not treasury
                and asset_class in ('intl_stocks', 'us_reits')
             union
             select symbol from sec_requests where requested_at > $1::timestamptz - interval '30 days'
             union
             select symbol from market_follows
             union
             select symbol from study_list",
        )
        .bind(now)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(s,)| sec_ticker(&s))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect())
    }

    /// Pede a leitura de um papel aberto na página do ativo.
    pub async fn request_sec_symbol(
        &self,
        symbol: &str,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into sec_requests (symbol, requested_at) values ($1, $2)
             on conflict (symbol) do update set requested_at = excluded.requested_at",
        )
        .bind(sec_ticker(symbol))
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// O CIK de cada ticker que a lista da SEC tem.
    pub async fn sec_ciks(&self, symbols: &[String]) -> Result<HashMap<String, i32>, StoreError> {
        let wanted: Vec<String> = symbols.iter().map(|s| sec_ticker(s)).collect();
        let rows: Vec<(String, i32)> =
            sqlx::query_as("select ticker, cik from sec_tickers where ticker = any($1)")
                .bind(&wanted)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().collect())
    }

    /// O estado de cada empresa (as nunca lidas não aparecem).
    pub async fn sec_company_states(
        &self,
        ciks: &[i32],
    ) -> Result<HashMap<i32, SecCompanyState>, StoreError> {
        let rows: Vec<CompanyRow> = sqlx::query_as(concat!(
            "select ",
            company_columns!(),
            " from sec_companies where cik = any($1)"
        ))
        .bind(ciks)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.cik, r.state())).collect())
    }

    /// Reserva a leitura de uma empresa. `None`: outra réplica está lendo.
    /// Devolve o estado daquele instante (a lista lida antes pode estar velha).
    /// A reserva não grava `attempted_at`: ele marca a última falha, e a
    /// espera depois dela é decidida com este estado (gravado aqui, a empresa
    /// que falhou uma vez nunca mais seria lida).
    pub async fn claim_sec_company(
        &self,
        cik: i32,
        now: OffsetDateTime,
        lease: time::Duration,
    ) -> Result<Option<SecCompanyState>, StoreError> {
        let row: Option<CompanyRow> = sqlx::query_as(concat!(
            "insert into sec_companies as c (cik, claimed_until)
             values ($1, $2::timestamptz + $3::interval)
             on conflict (cik) do update set claimed_until = excluded.claimed_until
              where c.claimed_until is null or c.claimed_until <= $2::timestamptz
             returning ",
            company_columns!()
        ))
        .bind(cik)
        .bind(now)
        .bind(interval(lease))
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| r.state()))
    }

    /// Grava o cadastro e troca os fatos da empresa (uma transação). `facts`
    /// `None`: a companyfacts não mudou (304), os fatos ficam.
    pub async fn save_sec_company(
        &self,
        filer: &UsFiler,
        facts: Option<(&[UsFact], &Validators)>,
        no_facts: bool,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(format!("sec:{}", filer.cik))
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "update sec_companies set name = $2, sic = $3, sic_description = $4,
                fiscal_year_end = $5, tickers = $6, annual_form = $7, no_facts = $8,
                checked_at = $9, last_error = null, claimed_until = null
              where cik = $1",
        )
        .bind(filer.cik)
        .bind(&filer.name)
        .bind(&filer.sic)
        .bind(&filer.sic_description)
        .bind(&filer.fiscal_year_end)
        .bind(&filer.tickers)
        .bind(&filer.annual_form)
        .bind(no_facts)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if no_facts {
            sqlx::query("delete from sec_facts where cik = $1")
                .bind(filer.cik)
                .execute(&mut *tx)
                .await?;
        }
        if let Some((facts, validators)) = facts {
            sqlx::query("delete from sec_facts where cik = $1")
                .bind(filer.cik)
                .execute(&mut *tx)
                .await?;
            for chunk in facts.chunks(2000) {
                let concepts: Vec<&str> = chunk.iter().map(|f| f.concept.as_str()).collect();
                let units: Vec<&str> = chunk.iter().map(|f| f.unit.as_str()).collect();
                let starts: Vec<Option<Date>> = chunk.iter().map(|f| f.start).collect();
                let ends: Vec<Date> = chunk.iter().map(|f| f.end).collect();
                let values: Vec<Decimal> = chunk.iter().map(|f| f.value).collect();
                let forms: Vec<&str> = chunk.iter().map(|f| f.form.as_str()).collect();
                let filed: Vec<Date> = chunk.iter().map(|f| f.filed).collect();
                let accessions: Vec<&str> = chunk.iter().map(|f| f.accession.as_str()).collect();
                sqlx::query(
                    "insert into sec_facts
                        (cik, concept, unit, start_date, end_date, value, form, filed, accession)
                     select $1, * from unnest($2::text[], $3::text[], $4::date[], $5::date[],
                        $6::numeric[], $7::text[], $8::date[], $9::text[])",
                )
                .bind(filer.cik)
                .bind(&concepts)
                .bind(&units)
                .bind(&starts)
                .bind(&ends)
                .bind(&values)
                .bind(&forms)
                .bind(&filed)
                .bind(&accessions)
                .execute(&mut *tx)
                .await?;
            }
            sqlx::query(
                "update sec_companies set facts_etag = $2, facts_last_modified = $3 where cik = $1",
            )
            .bind(filer.cik)
            .bind(&validators.etag)
            .bind(&validators.last_modified)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Uma leitura que falhou: `attempted_at` marca a falha (a espera de
    /// `sec::RETRY_AFTER`).
    pub async fn record_sec_company_failure(
        &self,
        cik: i32,
        now: OffsetDateTime,
        error: &str,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "update sec_companies set attempted_at = $2, last_error = $3, claimed_until = null
              where cik = $1",
        )
        .bind(cik)
        .bind(now)
        .bind(error.chars().take(500).collect::<String>())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Solta a reserva de uma empresa que, relido o estado, não precisava mais
    /// ser lida.
    pub async fn release_sec_company(&self, cik: i32) -> Result<(), StoreError> {
        sqlx::query("update sec_companies set claimed_until = null where cik = $1")
            .bind(cik)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// O que está gravado de cada papel dos EUA, pelo símbolo.
    pub async fn us_stored(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<String, UsStored>, StoreError> {
        self.us_stored_with(symbols, true).await
    }

    /// O estado da leitura e o cadastro (CIK, SIC) de cada papel dos EUA, sem
    /// os fatos: o que a cesta e a régua precisam para dizer de onde vem a
    /// régua e o emissor, sem carregar os balanços.
    pub async fn us_readings(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<String, UsStored>, StoreError> {
        self.us_stored_with(symbols, false).await
    }

    async fn us_stored_with(
        &self,
        symbols: &[String],
        with_facts: bool,
    ) -> Result<HashMap<String, UsStored>, StoreError> {
        let source = self.sec_source(TICKERS_KEY).await?;
        let ciks = self.sec_ciks(symbols).await?;
        let wanted: Vec<i32> = ciks
            .values()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let companies: Vec<CompanyRow> = sqlx::query_as(concat!(
            "select ",
            company_columns!(),
            " from sec_companies where cik = any($1)"
        ))
        .bind(&wanted)
        .fetch_all(&self.pool)
        .await?;
        let facts: Vec<FactRow> = if with_facts {
            sqlx::query_as(
                "select cik, concept, unit, start_date, end_date, value, form, filed, accession
                   from sec_facts where cik = any($1)",
            )
            .bind(&wanted)
            .fetch_all(&self.pool)
            .await?
        } else {
            Vec::new()
        };
        let mut by_cik: HashMap<i32, Vec<UsFact>> = HashMap::new();
        for row in facts {
            by_cik.entry(row.cik).or_default().push(UsFact {
                concept: row.concept,
                unit: row.unit,
                start: row.start_date,
                end: row.end_date,
                value: row.value.normalize(),
                form: row.form,
                filed: row.filed,
                accession: row.accession,
            });
        }
        let companies: HashMap<i32, CompanyRow> =
            companies.into_iter().map(|c| (c.cik, c)).collect();
        let mut out = HashMap::new();
        for symbol in symbols {
            let stored = match ciks.get(&sec_ticker(symbol)) {
                None => match (&source.disabled_reason, source.checked_at) {
                    (Some(reason), None) => UsStored::Disabled(reason.clone()),
                    (_, Some(_)) => UsStored::NotInSec,
                    (None, None) => UsStored::Pending,
                },
                Some(cik) => match companies.get(cik) {
                    Some(row) if row.no_facts => UsStored::NoFacts,
                    Some(row) if row.checked_at.is_some() => UsStored::Ready(Box::new(UsRecord {
                        filer: row.filer(),
                        facts: by_cik.remove(cik).unwrap_or_default(),
                        checked_at: row.checked_at,
                        last_error: row.last_error.clone(),
                        disabled_reason: source.disabled_reason.clone(),
                    })),
                    _ => match &source.disabled_reason {
                        Some(reason) => UsStored::Disabled(reason.clone()),
                        None => UsStored::Pending,
                    },
                },
            };
            out.insert(symbol.clone(), stored);
        }
        Ok(out)
    }

    /// Os papéis dos EUA de alguma carteira e das listas de estudo, para as
    /// respostas automáticas.
    pub async fn us_auto_answer_subjects(
        &self,
    ) -> Result<Vec<(String, crate::domain::asset_class::AssetClass)>, StoreError> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "select symbol, asset_class from assets
              where asset_class in ('intl_stocks', 'us_reits')
                and not listed_on_b3 and not treasury
                and symbol ~ '^[A-Z0-9.-]{1,16}$'
             union
             select symbol, asset_class from study_list
              order by symbol, asset_class",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(symbol, class)| {
                crate::domain::asset_class::AssetClass::parse(&class).map(|c| (symbol, c))
            })
            .collect())
    }

    /// Para a impressão das respostas automáticas: a última leitura de cada
    /// empresa dos símbolos (muda quando a SEC trouxe balanço novo).
    pub async fn sec_fingerprint(&self, symbols: &[String]) -> Result<String, StoreError> {
        let ciks: Vec<i32> = self.sec_ciks(symbols).await?.into_values().collect();
        let row: (Option<i64>, Option<OffsetDateTime>) = sqlx::query_as(
            "select count(*), max(f.filed)::timestamptz
               from sec_facts f where f.cik = any($1)",
        )
        .bind(&ciks)
        .fetch_one(&self.pool)
        .await?;
        Ok(format!("{:?}|{:?}", row.0, row.1))
    }
}
