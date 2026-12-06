//! Os dados dos ETFs para as respostas automáticas (docs/dados-etf.md).
//!
//! Uma tarefa em segundo plano, com advisory lock (uma réplica por vez) e a
//! reserva de cada arquivo no banco. Cada fonte falha sozinha: o erro fica
//! gravado em `etf_sources.last_error` (ou `sec_nport.last_error`), o dado
//! anterior continua valendo e as outras fontes seguem.
//!
//! - **CVM** (`dados.cvm.gov.br`, `Crawl-Delay: 10`, uma pausa entre os
//!   pedidos): o registro de fundos, a carteira (CDA) do mês mais novo e os
//!   balancetes dos últimos 24 meses, todos com GET condicional (o `.zip` vai
//!   para um arquivo temporário e é lido pelo diretório central).
//!   São arquivos de todos os fundos: a mediana precisa do universo.
//! - **B3**: a lista de ETFs (renda variável, renda fixa e cripto) uma vez por
//!   dia; o detalhe (CNPJ e código de negociação) dos ETFs que alguém tem,
//!   segue ou abriu e, uma vez por mês, dos demais (a mediana da diferença
//!   para o índice).
//! - **Diferença para o índice**: Yahoo e B3, todo dia para os ETFs que
//!   alguém tem, segue ou abriu; uma vez por semana para os demais com índice
//!   de série aberta (a mediana).
//! - **SEC** (só com `SEC_USER_AGENT`): a lista de fundos, o N-CEN e o
//!   Risk/Return dos últimos 4 trimestres e o N-PORT das séries que alguém
//!   tem, segue ou abriu. Sem a variável, grava o motivo e não pede nada.

pub mod b3;
pub mod cvm;
pub mod sec;
pub mod tracking;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use time::{Date, OffsetDateTime};
use tokio::sync::Mutex;

use crate::config::Secret;
use crate::domain::etf_metrics::universe_medians;
use crate::fundamentals::download::{self, FetchError, Opened, Validators};
use crate::history::Series;
use crate::sec::client::{Bases, Fetched, SecClient};
use crate::sec::{FUNDAMENTALS_OFF, NO_USER_AGENT};
use crate::store::etf_data::{EtfSourceState, WantedEtf, SEC_KEY};
use crate::store::{Store, StoreError};
use b3::{EtfDirectory, EtfKind, ListedEtf};
use tracking::PriceSources;

/// O advisory lock da tarefa.
pub const LOCK_KEY: i64 = 0x50_52_55_4d_4f_53;
/// De quanto em quanto tempo a tarefa olha o que venceu.
pub const CHECK_EVERY: Duration = Duration::from_secs(15 * 60);
/// Releitura de arquivo que muda todo dia (registro, lista, mês corrente).
pub const REVALIDATE_AFTER: time::Duration = time::Duration::hours(20);
/// Releitura de arquivo antigo (balancete velho, trimestre fechado da SEC).
pub const REVALIDATE_OLD_AFTER: time::Duration = time::Duration::days(7);
/// Espera depois de uma falha (404 de mês ainda não publicado incluído).
pub const RETRY_AFTER: time::Duration = time::Duration::hours(20);
/// Reserva de um arquivo entre as réplicas.
pub const CLAIM_FOR: time::Duration = time::Duration::minutes(30);
/// Detalhe da B3 dos ETFs que ninguém tem: uma vez por mês.
pub const DETAIL_TTL: time::Duration = time::Duration::days(30);
/// Diferença para o índice dos ETFs que ninguém tem: uma vez por semana.
pub const UNIVERSE_TRACKING_TTL: time::Duration = time::Duration::days(7);
/// A pausa entre dois pedidos à CVM (`Crawl-Delay: 10` do robots.txt).
pub const CVM_PAUSE: Duration = Duration::from_secs(10);
/// No máximo tantos pedidos à CVM por volta (com a pausa, ~1,5 minuto).
pub const CVM_PER_ROUND: usize = 8;
/// Tentativas de cada tipo da lista da B3 (que às vezes responde vazio).
pub const LIST_ATTEMPTS: u32 = 4;
/// A primeira espera entre as tentativas (depois dobra).
pub const LIST_RETRY_PAUSE: Duration = Duration::from_secs(2);
/// No máximo tantos detalhes da B3 por volta.
pub const DETAILS_PER_ROUND: usize = 40;
/// Tentativas do detalhe de um ETF (a B3 às vezes responde 200 sem corpo).
pub const DETAIL_ATTEMPTS: u32 = 4;
/// A pausa entre dois detalhes da B3 (para não martelar a página pública).
pub const DETAIL_PAUSE: Duration = Duration::from_secs(1);
/// No máximo tantas contas de diferença para o índice por volta.
pub const TRACKING_PER_ROUND: usize = 30;
/// No máximo tantos N-PORT por volta.
pub const NPORT_PER_ROUND: usize = 20;
/// Quantos meses de balancete se leem (o último exercício completo cabe).
pub const LEDGER_MONTHS: u8 = 24;
/// Quantos meses de carteira (CDA) se leem.
pub const PORTFOLIO_LOOKBACK: u8 = 4;
/// Quantos trimestres da SEC se leem.
pub const SEC_QUARTERS: u8 = 4;

const CVM_BASE: &str = "https://dados.cvm.gov.br";

/// As chaves de `etf_sources`.
pub const CVM_REGISTRY_KEY: &str = "cvm:registry";
pub const B3_LIST_KEY: &str = "b3:list";
pub const SEC_MF_KEY: &str = "sec:mf";

fn month_key(prefix: &str, year: i32, month: u8) -> String {
    format!("{prefix}:{year}{month:02}")
}

fn quarter_key(prefix: &str, year: i32, quarter: u8) -> String {
    format!("{prefix}:{year}q{quarter}")
}

/// Os meses antes de `today`, do mais novo ao mais velho (`back` meses).
pub fn months_before(today: Date, back: u8) -> Vec<(i32, u8)> {
    let (mut year, mut month) = (today.year(), u8::from(today.month()));
    (0..back)
        .map(|_| {
            if month == 1 {
                year -= 1;
                month = 12;
            } else {
                month -= 1;
            }
            (year, month)
        })
        .collect()
}

/// Os trimestres fechados antes de `today`, do mais novo ao mais velho.
pub fn quarters_before(today: Date, back: u8) -> Vec<(i32, u8)> {
    let (mut year, mut quarter) = (today.year(), (u8::from(today.month()) - 1) / 3 + 1);
    (0..back)
        .map(|_| {
            if quarter == 1 {
                year -= 1;
                quarter = 4;
            } else {
                quarter -= 1;
            }
            (year, quarter)
        })
        .collect()
}

/// Se o arquivo precisa ser lido agora.
pub fn due(state: &EtfSourceState, now: OffsetDateTime, revalidate: time::Duration) -> bool {
    let failed_recently =
        state.last_error.is_some() && state.attempted_at.is_some_and(|at| now - at < RETRY_AFTER);
    !failed_recently && state.checked_at.is_none_or(|at| now - at >= revalidate)
}

/// Se o detalhe da B3 de um ETF precisa ser lido agora: sem o CNPJ, uma vez
/// por dia; o de alguém, uma vez por semana; os demais, a cada
/// [`DETAIL_TTL`]. A última falha (mais nova que a última leitura) espera
/// [`RETRY_AFTER`].
pub fn detail_due(
    cnpj_known: bool,
    detail_at: Option<OffsetDateTime>,
    failed_at: Option<OffsetDateTime>,
    mine: bool,
    now: OffsetDateTime,
) -> bool {
    let failed = failed_at.is_some_and(|at| now - at < RETRY_AFTER)
        && detail_at.is_none_or(|d| failed_at.is_some_and(|f| f > d));
    let ttl = if mine {
        REVALIDATE_AFTER * 7
    } else {
        DETAIL_TTL
    };
    !failed
        && (!cnpj_known && detail_at.is_none_or(|at| now - at >= REVALIDATE_AFTER)
            || detail_at.is_none_or(|at| now - at >= ttl))
}

/// Se o N-PORT de uma série precisa ser lido agora: a última falha (mais nova
/// que a última leitura) espera [`RETRY_AFTER`]; a leitura vale
/// [`REVALIDATE_OLD_AFTER`].
pub fn nport_due(
    checked_at: Option<OffsetDateTime>,
    attempted_at: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> bool {
    let failed = attempted_at.is_some_and(|at| now - at < RETRY_AFTER)
        && checked_at.is_none_or(|c| attempted_at.is_some_and(|a| a > c));
    !failed && checked_at.is_none_or(|at| now - at >= REVALIDATE_OLD_AFTER)
}

/// O que uma volta fez (para o log e os testes).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoundReport {
    pub sources_read: usize,
    pub details: usize,
    pub tracking: usize,
    pub nport: usize,
    pub failures: usize,
    pub medians: bool,
}

/// O passo da volta que falhou no banco vai para o log e conta em
/// `failures`; a volta segue.
fn alone(report: &mut RoundReport, step: &'static str, result: Result<(), StoreError>) {
    if let Err(error) = result {
        report.failures += 1;
        tracing::error!(error = %error, step, "ETF: passo da volta falhou; os outros seguem");
    }
}

/// Os endereços das fontes (trocados nos testes por um servidor falso).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EtfBases {
    pub cvm: String,
    pub sec: Bases,
}

impl Default for EtfBases {
    fn default() -> Self {
        Self {
            cvm: CVM_BASE.to_owned(),
            sec: Bases::default(),
        }
    }
}

/// A tarefa dos dados de ETF.
pub struct EtfDataService {
    store: Store,
    http: reqwest::Client,
    cvm_base: String,
    directory: Arc<dyn EtfDirectory>,
    prices: Arc<dyn PriceSources>,
    sec: Option<SecClient>,
    sec_disabled: Option<&'static str>,
    /// `FUNDAMENTALS_ENABLED=false`: nenhuma fonte é lida, só o motivo da SEC.
    enabled: bool,
    pause: Duration,
}

/// O resultado de abrir um arquivo da CVM ou da SEC.
enum Read<T> {
    Unchanged,
    Body(T, Validators),
}

impl EtfDataService {
    /// `user_agent` é o `SEC_USER_AGENT`; sem ele a parte da SEC só grava o
    /// motivo. `enabled` é o `FUNDAMENTALS_ENABLED`: desligado, nada é lido.
    pub fn new(
        store: Store,
        http: reqwest::Client,
        directory: Arc<dyn EtfDirectory>,
        prices: Arc<dyn PriceSources>,
        user_agent: Option<Secret>,
        enabled: bool,
        bases: EtfBases,
    ) -> Self {
        let sec_disabled = match (&user_agent, enabled) {
            (_, false) => Some(FUNDAMENTALS_OFF),
            (None, true) => Some(NO_USER_AGENT),
            (Some(_), true) => None,
        };
        Self {
            sec: user_agent
                .filter(|_| sec_disabled.is_none())
                .map(|ua| SecClient::new(http.clone(), ua, bases.sec)),
            store,
            http,
            cvm_base: bases.cvm.trim_end_matches('/').to_owned(),
            directory,
            prices,
            sec_disabled,
            enabled,
            pause: CVM_PAUSE,
        }
    }

    /// Troca a pausa entre os pedidos à CVM (o teste não espera).
    pub fn with_pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }

    /// Uma volta inteira, se nenhuma outra réplica estiver rodando.
    pub async fn round(&self, now: OffsetDateTime) -> Result<RoundReport, StoreError> {
        let Some(lock) = self.store.try_job_lock(LOCK_KEY).await? else {
            return Ok(RoundReport::default());
        };
        let result = self.round_locked(now).await;
        lock.release().await;
        result
    }

    /// Os passos da volta, cada um falhando sozinho: um erro do banco num
    /// passo vai para o log e conta em `failures`, e os outros seguem (a
    /// lista da B3 não espera o registro da CVM).
    async fn round_locked(&self, now: OffsetDateTime) -> Result<RoundReport, StoreError> {
        let mut report = RoundReport::default();
        if !self.enabled {
            let sec = self.sec_round(now, &mut report).await;
            alone(&mut report, "sec", sec);
            return Ok(report);
        }
        let mut cvm_budget = CVM_PER_ROUND;
        let step = self.cvm_registry(now, &mut report, &mut cvm_budget).await;
        alone(&mut report, "cvm_registry", step);
        let step = self.cvm_portfolio(now, &mut report, &mut cvm_budget).await;
        alone(&mut report, "cvm_portfolio", step);
        let step = self.cvm_ledger(now, &mut report, &mut cvm_budget).await;
        alone(&mut report, "cvm_ledger", step);
        let step = self.b3_list(now, &mut report).await;
        alone(&mut report, "b3_list", step);
        let step = self.b3_details(now, &mut report).await;
        alone(&mut report, "b3_details", step);
        let step = self.price_tracking(now, &mut report).await;
        alone(&mut report, "price_tracking", step);
        let step = self.sec_round(now, &mut report).await;
        alone(&mut report, "sec", step);
        let step = self.medians(now, &mut report).await;
        alone(&mut report, "medians", step);
        Ok(report)
    }

    /// As medianas do universo, quando chegou dado novo ou ainda não há.
    async fn medians(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        if report.sources_read > 0
            || report.tracking > 0
            || self.store.etf_medians().await?.is_empty()
        {
            let medians = universe_medians(&self.store.etf_universe().await?, now.date());
            if !medians.is_empty() {
                self.store.replace_etf_medians(&medians, now).await?;
                report.medians = true;
            }
        }
        Ok(())
    }

    /// A volta periódica, até o processo encerrar (a primeira na hora).
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.round(OffsetDateTime::now_utc()).await {
                    Ok(r) if r != RoundReport::default() => tracing::info!(
                        sources = r.sources_read,
                        details = r.details,
                        tracking = r.tracking,
                        nport = r.nport,
                        failures = r.failures,
                        "ETF: dados conferidos"
                    ),
                    Ok(_) => {}
                    Err(error) => tracing::error!(error = %error, "ETF: volta falhou"),
                }
            }
        })
    }

    // -- leitura condicional de um arquivo ------------------------------------

    /// Lê `key` se venceu e se a reserva vier: `None` quando não leu.
    async fn read_file<T, F>(
        &self,
        key: &str,
        url: &str,
        now: OffsetDateTime,
        revalidate: time::Duration,
        sec: bool,
        parse: F,
    ) -> Result<Option<Result<Read<T>, FetchError>>, StoreError>
    where
        T: Send + 'static,
        F: FnOnce(download::Body) -> Result<T, FetchError> + Send + 'static,
    {
        let Some(state) = self.claim_source(key, now, revalidate).await? else {
            return Ok(None);
        };
        let known = state.checked_at.is_some().then_some(&state.validators);
        let opened = match (&self.sec, sec) {
            (Some(client), true) => client.open(url, known).await,
            _ => download::open(&self.http, url, known).await,
        };
        let result = match opened {
            Ok(Opened::NotModified) => Ok(Read::Unchanged),
            Ok(Opened::Body(body)) => {
                let validators = body.validators.clone();
                body.parse(parse)
                    .await
                    .map(|value| Read::Body(value, validators))
            }
            Err(error) => Err(error),
        };
        Ok(Some(result))
    }

    /// Reserva `key` se venceu e confere de novo com o estado lido ao
    /// reservar: o lido antes pode estar velho (outra réplica pode ter acabado
    /// de ler o arquivo e soltado a reserva). `None`: não lê (e a reserva, se
    /// veio, foi solta).
    async fn claim_source(
        &self,
        key: &str,
        now: OffsetDateTime,
        revalidate: time::Duration,
    ) -> Result<Option<EtfSourceState>, StoreError> {
        if !due(&self.store.etf_source(key).await?, now, revalidate) {
            return Ok(None);
        }
        let Some(fresh) = self.store.claim_etf_source(key, now, CLAIM_FOR).await? else {
            return Ok(None);
        };
        if due(&fresh, now, revalidate) {
            return Ok(Some(fresh));
        }
        self.store.release_etf_source(key).await?;
        Ok(None)
    }

    async fn record<T>(
        &self,
        key: &str,
        result: &Result<Read<T>, FetchError>,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        match result {
            Ok(Read::Unchanged) => self.store.record_etf_source_read(key, None, now).await,
            Ok(Read::Body(_, validators)) => {
                report.sources_read += 1;
                self.store
                    .record_etf_source_read(key, Some(validators), now)
                    .await
            }
            Err(error) => {
                report.failures += 1;
                if !matches!(error, FetchError::NotFound) {
                    tracing::warn!(key, error = %error, "ETF: arquivo nao lido");
                }
                self.store
                    .record_etf_source_failure(key, now, &error.to_string())
                    .await
            }
        }
    }

    async fn cvm_pause(&self, budget: &mut usize) -> bool {
        if *budget == 0 {
            return false;
        }
        if *budget < CVM_PER_ROUND && !self.pause.is_zero() {
            tokio::time::sleep(self.pause).await;
        }
        *budget -= 1;
        true
    }

    // -- CVM ------------------------------------------------------------------

    async fn cvm_registry(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
        budget: &mut usize,
    ) -> Result<(), StoreError> {
        let state = self.store.etf_source(CVM_REGISTRY_KEY).await?;
        if !due(&state, now, REVALIDATE_AFTER) || !self.cvm_pause(budget).await {
            return Ok(());
        }
        let url = format!("{}{}", self.cvm_base, cvm::REGISTRY_PATH);
        let Some(result) = self
            .read_file(
                CVM_REGISTRY_KEY,
                &url,
                now,
                REVALIDATE_AFTER,
                false,
                cvm::parse_registry,
            )
            .await?
        else {
            return Ok(());
        };
        if let Ok(Read::Body(funds, _)) = &result {
            self.store.replace_etf_cvm_funds(funds).await?;
        }
        self.record(CVM_REGISTRY_KEY, &result, now, report).await
    }

    /// As carteiras dos últimos [`PORTFOLIO_LOOKBACK`] meses: a CVM publica
    /// o mês aos poucos (em 03/12/2026 a de novembro tinha 35 dos ~250 ETFs),
    /// então cada fundo fica com a mais nova que tem. Os 2 meses mais novos 1×
    /// por dia, os outros 1× por semana; mês ainda não publicado é 404.
    async fn cvm_portfolio(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
        budget: &mut usize,
    ) -> Result<(), StoreError> {
        for (n, (year, month)) in months_before(now.date(), PORTFOLIO_LOOKBACK)
            .into_iter()
            .enumerate()
        {
            let key = month_key("cvm:cda", year, month);
            let revalidate = if n < 2 {
                REVALIDATE_AFTER
            } else {
                REVALIDATE_OLD_AFTER
            };
            let state = self.store.etf_source(&key).await?;
            if !due(&state, now, revalidate) {
                continue;
            }
            if !self.cvm_pause(budget).await {
                return Ok(());
            }
            let url = format!("{}{}", self.cvm_base, cvm::portfolio_path(year, month));
            let Some(result) = self
                .read_file(&key, &url, now, revalidate, false, cvm::parse_portfolios)
                .await?
            else {
                continue;
            };
            if let Ok(Read::Body(funds, _)) = &result {
                self.store.save_etf_portfolios(funds).await?;
            }
            self.record(&key, &result, now, report).await?;
        }
        Ok(())
    }

    /// Os balancetes dos últimos [`LEDGER_MONTHS`] meses: os 3 mais novos
    /// todo dia, os outros uma vez por semana.
    async fn cvm_ledger(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
        budget: &mut usize,
    ) -> Result<(), StoreError> {
        for (n, (year, month)) in months_before(now.date(), LEDGER_MONTHS)
            .into_iter()
            .enumerate()
        {
            let key = month_key("cvm:ledger", year, month);
            let revalidate = if n < 3 {
                REVALIDATE_AFTER
            } else {
                REVALIDATE_OLD_AFTER
            };
            let state = self.store.etf_source(&key).await?;
            if !due(&state, now, revalidate) {
                continue;
            }
            if !self.cvm_pause(budget).await {
                return Ok(());
            }
            let url = format!("{}{}", self.cvm_base, cvm::ledger_path(year, month));
            let Some(result) = self
                .read_file(&key, &url, now, revalidate, false, cvm::parse_ledger)
                .await?
            else {
                continue;
            };
            if let Ok(Read::Body(rows, _)) = &result {
                self.store.save_etf_ledger(rows, now.date()).await?;
            }
            self.record(&key, &result, now, report).await?;
        }
        Ok(())
    }

    // -- B3 -------------------------------------------------------------------

    async fn b3_list(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        if self
            .claim_source(B3_LIST_KEY, now, REVALIDATE_AFTER)
            .await?
            .is_none()
        {
            return Ok(());
        }
        match self.full_list().await {
            Ok(etfs) => {
                self.store.replace_etf_b3_listing(&etfs, now).await?;
                report.sources_read += 1;
                self.store
                    .record_etf_source_read(B3_LIST_KEY, None, now)
                    .await
            }
            Err(error) => {
                report.failures += 1;
                tracing::warn!(error = %error, "ETF: lista da B3 nao lida");
                self.store
                    .record_etf_source_failure(B3_LIST_KEY, now, &error)
                    .await
            }
        }
    }

    /// A lista inteira das 3 categorias; qualquer página que falhe derruba a
    /// leitura (lista pela metade apagaria ETFs que continuam listados).
    async fn full_list(&self) -> Result<Vec<ListedEtf>, String> {
        let mut out = Vec::new();
        for kind in EtfKind::ALL {
            let pause = if self.pause.is_zero() {
                Duration::ZERO
            } else {
                LIST_RETRY_PAUSE
            };
            out.extend(list_kind(self.directory.as_ref(), kind, pause).await?);
        }
        if out.is_empty() {
            return Err("lista de ETFs da B3 vazia".to_owned());
        }
        out.sort_by(|a, b| a.acronym.cmp(&b.acronym));
        out.dedup_by(|a, b| a.acronym == b.acronym);
        Ok(out)
    }

    async fn b3_details(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        let wanted: Vec<String> = self
            .store
            .etf_wanted_b3(now)
            .await?
            .into_iter()
            .map(|e| e.acronym)
            .collect();
        let mut due: Vec<WantedEtf> = self
            .store
            .etf_listing()
            .await?
            .into_iter()
            .filter(|e| {
                detail_due(
                    e.cnpj.is_some(),
                    e.detail_at,
                    e.detail_attempted_at,
                    wanted.contains(&e.acronym),
                    now,
                )
            })
            .collect();
        // Os de alguém primeiro, depois os nunca lidos.
        due.sort_by_key(|e| (!wanted.contains(&e.acronym), e.detail_at));
        let (pause, retry_pause) = if self.pause.is_zero() {
            (Duration::ZERO, Duration::ZERO)
        } else {
            (DETAIL_PAUSE, LIST_RETRY_PAUSE)
        };
        let mut asked = false;
        for etf in due.into_iter().take(DETAILS_PER_ROUND) {
            let Some(fresh) = self
                .store
                .claim_etf_detail(&etf.acronym, now, CLAIM_FOR)
                .await?
            else {
                continue;
            };
            // A lista lida no começo pode estar velha: outra réplica pode ter
            // lido este detalhe e soltado a reserva nesse meio-tempo.
            let mine = wanted.contains(&etf.acronym);
            let due_now = detail_due(
                fresh.cnpj.is_some(),
                fresh.detail_at,
                fresh.detail_attempted_at,
                mine,
                now,
            );
            if !due_now {
                self.store.release_etf_detail(&etf.acronym).await?;
                continue;
            }
            if asked && !pause.is_zero() {
                tokio::time::sleep(pause).await;
            }
            asked = true;
            match detail_with_retries(self.directory.as_ref(), &etf, retry_pause).await {
                Ok(detail) => {
                    self.store
                        .save_etf_detail(&etf.acronym, &detail, now)
                        .await?;
                    report.details += 1;
                }
                Err(error) => {
                    report.failures += 1;
                    // O aviso sai na primeira falha; a repetição (uma vez a
                    // cada 20 h) fica no banco e no log de depuração.
                    if fresh.detail_error.is_none() {
                        tracing::warn!(acronym = %etf.acronym, error = %error, "ETF: detalhe da B3 nao lido");
                    } else {
                        tracing::debug!(acronym = %etf.acronym, error = %error, "ETF: detalhe da B3 ainda nao lido");
                    }
                    self.store
                        .record_etf_detail_failure(&etf.acronym, now, &error)
                        .await?;
                }
            }
        }
        Ok(())
    }

    // -- diferença para o índice ---------------------------------------------

    async fn price_tracking(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        let wanted: Vec<String> = self
            .store
            .etf_wanted_b3(now)
            .await?
            .into_iter()
            .map(|e| e.acronym)
            .collect();
        let times = self.store.etf_tracking_times().await?;
        let mut due: Vec<(bool, Option<OffsetDateTime>, WantedEtf, String)> = self
            .store
            .etf_listing()
            .await?
            .into_iter()
            .filter(|e| e.kind == EtfKind::Equity || e.kind == EtfKind::FixedIncome)
            .filter_map(|e| {
                let code = e.trading_code.clone()?;
                let mine = wanted.contains(&e.acronym);
                let last = times.get(&code).copied();
                let ttl = if mine {
                    REVALIDATE_AFTER
                } else {
                    UNIVERSE_TRACKING_TTL
                };
                last.is_none_or(|at| now - at >= ttl)
                    .then_some((!mine, last, e, code))
            })
            .collect();
        if due.is_empty() {
            return Ok(());
        }
        due.sort_by_key(|(other, last, _, _)| (*other, *last));
        let today = now.date();
        let ptax = self
            .store
            .tax_ptax(
                today - time::Duration::days(tracking::WINDOW_DAYS + 10),
                today,
            )
            .await?;
        let cached = CachedIndexes::new(Arc::clone(&self.prices));
        for (_, _, etf, code) in due.into_iter().take(TRACKING_PER_ROUND) {
            match tracking::compute(&cached, &ptax, &code, &etf.name, today).await {
                Ok(row) => {
                    self.store.save_etf_tracking(&code, &row, now).await?;
                    report.tracking += 1;
                }
                Err(error) => {
                    report.failures += 1;
                    tracing::warn!(symbol = %code, error = %error, "ETF: diferenca para o indice nao calculada");
                }
            }
        }
        Ok(())
    }

    // -- SEC ------------------------------------------------------------------

    async fn sec_round(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        self.store
            .set_etf_source_disabled(SEC_KEY, self.sec_disabled)
            .await?;
        let Some(client) = &self.sec else {
            return Ok(());
        };
        let wanted = self.store.sec_wanted_symbols(now).await?;
        if wanted.is_empty() {
            return Ok(());
        }
        // A lista de fundos.
        if let Some(state) = self.claim_source(SEC_MF_KEY, now, REVALIDATE_AFTER).await? {
            let known = state.checked_at.is_some().then_some(&state.validators);
            let url = format!("{}{}", client.bases.www, sec::MF_TICKERS_PATH);
            let result = match client.get(&url, known).await {
                Ok(Fetched::NotModified) => Ok(Read::Unchanged),
                Ok(Fetched::Body { body, validators }) => sec::parse_mf_tickers(&body)
                    .map(|list| Read::Body(list, validators))
                    .map_err(FetchError::Format),
                Ok(Fetched::NotFound) => Err(FetchError::NotFound),
                Err(error) => Err(FetchError::Unavailable(error)),
            };
            if let Ok(Read::Body(list, _)) = &result {
                self.store.replace_sec_fund_classes(list).await?;
            }
            self.record(SEC_MF_KEY, &result, now, report).await?;
        }
        // N-CEN e Risk/Return dos últimos trimestres (o mais novo todo dia).
        for (n, (year, quarter)) in quarters_before(now.date(), SEC_QUARTERS)
            .into_iter()
            .enumerate()
        {
            let revalidate = if n == 0 {
                REVALIDATE_AFTER
            } else {
                REVALIDATE_OLD_AFTER
            };
            let key = quarter_key("sec:ncen", year, quarter);
            let url = format!("{}{}", client.bases.www, sec::ncen_path(year, quarter));
            if let Some(result) = self
                .read_file(&key, &url, now, revalidate, true, sec::parse_ncen)
                .await?
            {
                if let Ok(Read::Body(funds, _)) = &result {
                    self.store.save_sec_ncen(funds).await?;
                }
                self.record(&key, &result, now, report).await?;
            }
            let key = quarter_key("sec:rr", year, quarter);
            let url = format!("{}{}", client.bases.www, sec::rr_path(year, quarter));
            if let Some(result) = self
                .read_file(&key, &url, now, revalidate, true, sec::parse_rr)
                .await?
            {
                if let Ok(Read::Body(facts, _)) = &result {
                    self.store.save_sec_rr(facts).await?;
                }
                self.record(&key, &result, now, report).await?;
            }
        }
        // O N-PORT das séries de alguém.
        let mut series: Vec<_> = self
            .store
            .sec_wanted_series(now)
            .await?
            .into_iter()
            .filter(|s| nport_due(s.checked_at, s.attempted_at, now))
            .collect();
        series.sort_by_key(|s| s.checked_at);
        for s in series.into_iter().take(NPORT_PER_ROUND) {
            let Some(fresh) = self
                .store
                .claim_sec_nport(&s.series_id, now, CLAIM_FOR)
                .await?
            else {
                continue;
            };
            // A decisão que vale é a tomada com o estado lido ao reservar.
            if !nport_due(fresh.checked_at, fresh.attempted_at, now) {
                self.store.release_sec_nport(&s.series_id).await?;
                continue;
            }
            match self
                .read_nport(client, s.cik, &s.series_id, fresh.accession.as_deref())
                .await
            {
                Ok(Some((accession, nport))) => {
                    self.store
                        .save_sec_nport(&s.series_id, Some((&accession, &nport)), now)
                        .await?;
                    report.nport += 1;
                }
                Ok(None) => self.store.save_sec_nport(&s.series_id, None, now).await?,
                Err(error) => {
                    report.failures += 1;
                    tracing::warn!(series = %s.series_id, error = %error, "ETF: N-PORT nao lido");
                    self.store
                        .record_sec_nport_failure(&s.series_id, now, &error)
                        .await?;
                }
            }
        }
        Ok(())
    }

    /// O N-PORT mais novo da série; `None` quando é o já lido.
    async fn read_nport(
        &self,
        client: &SecClient,
        cik: i32,
        series_id: &str,
        known: Option<&str>,
    ) -> Result<Option<(String, sec::NportReport)>, String> {
        let feed_url = format!("{}{}", client.bases.www, sec::nport_feed_path(series_id));
        let feed = match client.get(&feed_url, None).await? {
            Fetched::Body { body, .. } => String::from_utf8_lossy(&body).into_owned(),
            Fetched::NotFound => return Err("feed do N-PORT: 404".to_owned()),
            Fetched::NotModified => return Ok(None),
        };
        let Some(newest) = sec::parse_filings_feed(&feed)?.into_iter().next() else {
            return Err("serie sem N-PORT".to_owned());
        };
        if known == Some(newest.accession.as_str()) {
            return Ok(None);
        }
        let doc_url = format!(
            "{}{}",
            client.bases.www,
            sec::nport_doc_path(cik, &newest.accession)
        );
        let body = match client.get(&doc_url, None).await? {
            Fetched::Body { body, .. } if body.len() <= sec::MAX_NPORT_XML => body,
            Fetched::Body { .. } => return Err("N-PORT grande demais".to_owned()),
            _ => return Err("N-PORT sem primary_doc.xml".to_owned()),
        };
        let report = sec::parse_nport(&String::from_utf8_lossy(&body))?;
        if report.series_id.as_deref().is_some_and(|s| s != series_id) {
            return Err("N-PORT de outra serie".to_owned());
        }
        Ok(Some((newest.accession, report)))
    }
}

/// A lista de um tipo de ETF, todas as páginas, em até [`LIST_ATTEMPTS`]
/// tentativas com `pause` crescente entre elas. A B3 às vezes responde a
/// página vazia (`totalRecords: 0`) ou pela metade: lista vazia ou com menos
/// ETFs do que a B3 diz que o tipo tem é erro, porque a lista incompleta
/// apagaria ETFs que continuam listados.
pub async fn list_kind(
    directory: &dyn EtfDirectory,
    kind: EtfKind,
    pause: Duration,
) -> Result<Vec<ListedEtf>, String> {
    with_attempts(LIST_ATTEMPTS, pause, || list_kind_once(directory, kind)).await
}

/// O detalhe de um ETF em até [`DETAIL_ATTEMPTS`] tentativas, com `pause`
/// crescente entre elas: a B3 às vezes responde 200 sem corpo
/// ([`b3::EMPTY_DETAIL`]) e o mesmo pedido, repetido, vem com o detalhe.
pub async fn detail_with_retries(
    directory: &dyn EtfDirectory,
    etf: &WantedEtf,
    pause: Duration,
) -> Result<b3::EtfDetail, String> {
    with_attempts(DETAIL_ATTEMPTS, pause, || {
        directory.detail(etf.kind, etf.b3_id, &etf.acronym)
    })
    .await
}

/// `once` em até `attempts` tentativas; a espera começa em `pause` e dobra.
/// Devolve o último erro.
async fn with_attempts<T, F, Fut>(attempts: u32, pause: Duration, mut once: F) -> Result<T, String>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, String>>,
{
    let mut last = String::new();
    for attempt in 0..attempts {
        if attempt > 0 && !pause.is_zero() {
            tokio::time::sleep(pause * 2u32.pow(attempt - 1)).await;
        }
        match once().await {
            Ok(value) => return Ok(value),
            Err(error) => last = error,
        }
    }
    Err(last)
}

async fn list_kind_once(
    directory: &dyn EtfDirectory,
    kind: EtfKind,
) -> Result<Vec<ListedEtf>, String> {
    let mut out = Vec::new();
    let mut expected = None;
    let mut page = 1;
    loop {
        let got = directory.list(kind, page).await?;
        expected = expected.or(got.total_records);
        out.extend(got.items);
        if page >= got.total_pages || page >= 20 {
            break;
        }
        page += 1;
    }
    if out.is_empty() {
        return Err(format!("lista de {} da B3 vazia", kind.type_fund()));
    }
    match expected {
        Some(n) if usize::try_from(n).unwrap_or(usize::MAX) > out.len() => Err(format!(
            "lista de {} da B3 incompleta: {} de {n}",
            kind.type_fund(),
            out.len()
        )),
        _ => Ok(out),
    }
}

/// As séries de índice pedidas uma vez por volta (vários ETFs seguem o mesmo).
struct CachedIndexes {
    inner: Arc<dyn PriceSources>,
    cache: Mutex<HashMap<String, Series>>,
}

impl CachedIndexes {
    fn new(inner: Arc<dyn PriceSources>) -> Self {
        Self {
            inner,
            cache: Mutex::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl PriceSources for CachedIndexes {
    async fn adjusted(&self, symbol: &str, from: Date, to: Date) -> Result<Series, String> {
        if symbol != tracking::SP500_TR {
            return self.inner.adjusted(symbol, from, to).await;
        }
        if let Some(hit) = self.cache.lock().await.get(symbol) {
            return Ok(hit.clone());
        }
        let series = self.inner.adjusted(symbol, from, to).await?;
        self.cache
            .lock()
            .await
            .insert(symbol.to_owned(), series.clone());
        Ok(series)
    }

    async fn b3_index(&self, code: &'static str, from: Date, to: Date) -> Result<Series, String> {
        if let Some(hit) = self.cache.lock().await.get(code) {
            return Ok(hit.clone());
        }
        let series = self.inner.b3_index(code, from, to).await?;
        self.cache
            .lock()
            .await
            .insert(code.to_owned(), series.clone());
        Ok(series)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::{date, datetime};

    #[test]
    fn a_step_that_fails_in_the_database_counts_and_the_round_goes_on() {
        let mut report = RoundReport::default();
        alone(&mut report, "b3_list", Ok(()));
        assert_eq!(report, RoundReport::default());
        alone(&mut report, "cvm_registry", Err(StoreError::NotFound));
        alone(&mut report, "b3_list", Ok(()));
        assert_eq!(report.failures, 1);
    }

    #[test]
    fn months_and_quarters_go_back_from_today() {
        assert_eq!(
            months_before(date!(2026 - 02 - 15), 3),
            vec![(2026, 1), (2025, 12), (2025, 11)]
        );
        assert_eq!(
            quarters_before(date!(2026 - 05 - 01), 3),
            vec![(2026, 1), (2025, 4), (2025, 3)]
        );
        assert_eq!(month_key("cvm:cda", 2026, 9), "cvm:cda:202609");
        assert_eq!(quarter_key("sec:rr", 2026, 3), "sec:rr:2026q3");
    }

    struct Pages(Vec<usize>, u32);

    #[async_trait]
    impl EtfDirectory for Pages {
        async fn list(&self, kind: EtfKind, page: u32) -> Result<b3::ListPage, String> {
            let n = self.0.get(page as usize - 1).copied().unwrap_or(0);
            Ok(b3::ListPage {
                items: (0..n)
                    .map(|i| ListedEtf {
                        b3_id: i64::from(page) * 1000 + i as i64,
                        acronym: format!("T{page}{i:02}"),
                        kind,
                        name: "FUNDO".into(),
                    })
                    .collect(),
                total_pages: u32::try_from(self.0.len()).unwrap(),
                total_records: Some(self.1),
            })
        }
        async fn detail(&self, _: EtfKind, _: i64, _: &str) -> Result<b3::EtfDetail, String> {
            Err("sem detalhe".into())
        }
    }

    #[tokio::test]
    async fn a_list_shorter_than_the_b3_total_is_an_error() {
        let whole = list_kind(&Pages(vec![3, 2], 5), EtfKind::Equity, Duration::ZERO)
            .await
            .unwrap();
        assert_eq!(whole.len(), 5);
        let half = list_kind(&Pages(vec![3, 0], 5), EtfKind::Equity, Duration::ZERO).await;
        assert!(half.as_ref().unwrap_err().contains("incompleta: 3 de 5"));
        let empty = list_kind(&Pages(vec![0], 0), EtfKind::Equity, Duration::ZERO).await;
        assert!(empty.unwrap_err().contains("vazia"));
    }

    #[test]
    fn a_file_is_due_when_never_read_or_stale_and_not_failing() {
        let now = datetime!(2026-12-03 12:00 UTC);
        assert!(due(&EtfSourceState::default(), now, REVALIDATE_AFTER));
        let fresh = EtfSourceState {
            checked_at: Some(now - time::Duration::hours(1)),
            ..EtfSourceState::default()
        };
        assert!(!due(&fresh, now, REVALIDATE_AFTER));
        let stale = EtfSourceState {
            checked_at: Some(now - time::Duration::days(2)),
            ..EtfSourceState::default()
        };
        assert!(due(&stale, now, REVALIDATE_AFTER));
        assert!(!due(&stale, now, REVALIDATE_OLD_AFTER));
        let failing = EtfSourceState {
            attempted_at: Some(now - time::Duration::hours(2)),
            last_error: Some("arquivo ainda nao publicado".into()),
            ..EtfSourceState::default()
        };
        assert!(!due(&failing, now, REVALIDATE_AFTER));
        let failed_long_ago = EtfSourceState {
            attempted_at: Some(now - time::Duration::days(2)),
            ..failing
        };
        assert!(due(&failed_long_ago, now, REVALIDATE_AFTER));
    }

    #[test]
    fn a_detail_that_failed_waits_and_a_newer_read_clears_the_wait() {
        let now = datetime!(2026-12-03 12:00 UTC);
        let h = time::Duration::hours;
        // Nunca lido: vai.
        assert!(detail_due(false, None, None, true, now));
        // Falhou há 1 h sem leitura antes: espera; há 21 h: vai.
        assert!(!detail_due(false, None, Some(now - h(1)), true, now));
        assert!(detail_due(false, None, Some(now - h(21)), true, now));
        // Sem CNPJ, lido há 2 dias e falhou há 1 h: espera a falha.
        assert!(!detail_due(
            false,
            Some(now - h(48)),
            Some(now - h(1)),
            false,
            now
        ));
        // A falha mais velha que a última leitura não conta.
        assert!(detail_due(
            false,
            Some(now - h(21)),
            Some(now - h(30)),
            false,
            now
        ));
        // Com CNPJ: o de alguém a cada semana, os demais a cada 30 dias.
        assert!(!detail_due(true, Some(now - h(48)), None, true, now));
        assert!(detail_due(true, Some(now - h(24 * 8)), None, true, now));
        assert!(!detail_due(true, Some(now - h(24 * 8)), None, false, now));
    }

    /// Responde vazio as `empty` primeiras vezes, depois o detalhe.
    struct Flaky {
        empty: usize,
        calls: std::sync::Mutex<usize>,
    }

    #[async_trait]
    impl EtfDirectory for Flaky {
        async fn list(&self, _: EtfKind, _: u32) -> Result<b3::ListPage, String> {
            Err("sem lista".into())
        }
        async fn detail(&self, _: EtfKind, _: i64, _: &str) -> Result<b3::EtfDetail, String> {
            let mut calls = self.calls.lock().unwrap();
            *calls += 1;
            if *calls <= self.empty {
                return b3::parse_detail("");
            }
            b3::parse_detail(r#"{"tradingCode":"QBTC11","cnpj":"33333333000191"}"#)
        }
    }

    #[tokio::test]
    async fn an_empty_detail_is_asked_again_up_to_the_attempts() {
        let etf = WantedEtf {
            acronym: "QBTC".into(),
            b3_id: 5904,
            kind: EtfKind::Crypto,
            name: "FUNDO TESTE".into(),
            trading_code: None,
            cnpj: None,
            detail_at: None,
            detail_attempted_at: None,
            detail_error: None,
        };
        let flaky = Flaky {
            empty: 3,
            calls: std::sync::Mutex::new(0),
        };
        let detail = detail_with_retries(&flaky, &etf, Duration::ZERO)
            .await
            .unwrap();
        assert_eq!(detail.cnpj.as_deref(), Some("33333333000191"));
        assert_eq!(*flaky.calls.lock().unwrap(), 4);
        let always = Flaky {
            empty: usize::MAX,
            calls: std::sync::Mutex::new(0),
        };
        assert_eq!(
            detail_with_retries(&always, &etf, Duration::ZERO)
                .await
                .unwrap_err(),
            b3::EMPTY_DETAIL
        );
        assert_eq!(*always.calls.lock().unwrap(), DETAIL_ATTEMPTS as usize);
    }
}
