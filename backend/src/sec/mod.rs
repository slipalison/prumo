//! Fundamentos dos EUA: a tarefa que mantém em dia o que a SEC (EDGAR) tem
//! das empresas e dos REITs americanos que alguém tem na carteira, segue ou
//! abriu na página do ativo. A conta está em `domain::fundamentals::us`; o
//! método, as fórmulas e os limites, em `docs/fundamentos.md` (seção EUA).
//!
//! **Fontes** (todas públicas, sem chave):
//! - `www.sec.gov/files/company_tickers.json`: ticker → CIK, uma vez por dia;
//! - `data.sec.gov/submissions/CIK##########.json`: nome, SIC, fim do
//!   exercício, tickers e formulário anual de cada empresa;
//! - `data.sec.gov/api/xbrl/companyfacts/CIK##########.json`: os fatos XBRL
//!   (us-gaap, ifrs-full, dei), uma vez por dia com GET condicional.
//!
//! **Identificação.** A SEC exige `User-Agent` com nome e contato (política de
//! acesso justo). Vem da variável `SEC_USER_AGENT`; sem ela, a tarefa não pede
//! nada e grava o motivo (a tela mostra). Nunca há nome ou e-mail no código.
//!
//! **Nada vai à rede na hora da tela:** a leitura é do banco. Fonte fora do ar
//! não quebra nada: a falha fica gravada, o dado de ontem continua valendo e a
//! próxima tentativa vem em [`RETRY_AFTER`].

pub mod answers;
pub mod client;
pub mod parse;
pub mod profile;
pub mod views;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use time::OffsetDateTime;

use self::client::{Bases, Fetched, SecClient};
use crate::config::Secret;
use crate::domain::fundamentals::us::latest_facts;
use crate::store::us_fundamentals::{SecCompanyState, SecSourceState, TICKERS_KEY};
use crate::store::{Store, StoreError};

/// De quanto em quanto tempo a tarefa confere o que venceu (um papel aberto na
/// página do ativo espera no máximo isso).
pub const CHECK_EVERY: Duration = Duration::from_secs(60);
/// Cada empresa e a lista de tickers são conferidas uma vez por dia.
pub const REVALIDATE_AFTER: time::Duration = time::Duration::hours(20);
/// Depois de uma falha, espera isto antes de tentar de novo.
pub const RETRY_AFTER: time::Duration = time::Duration::hours(6);
/// A vez de uma réplica numa empresa; passou disso, a reserva é de um
/// processo que caiu.
pub const CLAIM_FOR: time::Duration = time::Duration::minutes(15);
/// Quantas empresas uma volta lê no máximo (cada uma são dois pedidos).
pub const COMPANIES_PER_ROUND: usize = 40;

/// Por que a leitura da SEC está desligada.
pub const NO_USER_AGENT: &str = "sem SEC_USER_AGENT";
pub const FUNDAMENTALS_OFF: &str = "FUNDAMENTALS_ENABLED=false";

/// O que uma volta fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoundReport {
    pub tickers: bool,
    pub companies: usize,
    pub failures: usize,
}

/// A tarefa da SEC.
pub struct SecService {
    store: Store,
    client: Option<SecClient>,
    disabled: Option<&'static str>,
}

impl SecService {
    /// `user_agent` é o `SEC_USER_AGENT` (nome e contato); sem ele, ou com
    /// `enabled = false`, a tarefa só grava o motivo.
    pub fn new(
        store: Store,
        http: reqwest::Client,
        user_agent: Option<Secret>,
        enabled: bool,
        bases: Bases,
    ) -> Self {
        let disabled = match (&user_agent, enabled) {
            (_, false) => Some(FUNDAMENTALS_OFF),
            (None, true) => Some(NO_USER_AGENT),
            (Some(_), true) => None,
        };
        Self {
            store,
            client: user_agent
                .filter(|_| disabled.is_none())
                .map(|ua| SecClient::new(http, ua, bases)),
            disabled,
        }
    }

    pub fn enabled(&self) -> bool {
        self.client.is_some()
    }

    /// Uma volta: a lista de tickers se venceu, depois as empresas que
    /// venceram (as nunca lidas primeiro).
    pub async fn round(&self, now: OffsetDateTime) -> Result<RoundReport, StoreError> {
        self.store.set_sec_disabled(self.disabled).await?;
        let Some(client) = &self.client else {
            return Ok(RoundReport::default());
        };
        let mut report = RoundReport::default();
        let wanted = self.store.sec_wanted_symbols(now).await?;
        if let Some(source) = self.claim_tickers(wanted.is_empty(), now).await? {
            let known = (source.checked_at.is_some()).then_some(&source.validators);
            match client.get(&client.bases.tickers(), known).await {
                Ok(Fetched::NotModified) => {
                    self.store
                        .record_sec_source_unchanged(TICKERS_KEY, now)
                        .await?;
                }
                Ok(Fetched::Body { body, validators }) => match parse::tickers(&body) {
                    Ok(entries) => {
                        self.store
                            .save_sec_tickers(&entries, &validators, now)
                            .await?;
                        report.tickers = true;
                    }
                    Err(error) => {
                        self.store
                            .record_sec_source_failure(TICKERS_KEY, now, &error)
                            .await?;
                        report.failures += 1;
                    }
                },
                Ok(Fetched::NotFound) => {
                    self.store
                        .record_sec_source_failure(TICKERS_KEY, now, "lista de tickers: 404")
                        .await?;
                    report.failures += 1;
                }
                Err(error) => {
                    self.store
                        .record_sec_source_failure(TICKERS_KEY, now, &error)
                        .await?;
                    report.failures += 1;
                }
            }
        }
        if wanted.is_empty() {
            return Ok(report);
        }
        let ciks: BTreeSet<i32> = self.store.sec_ciks(&wanted).await?.into_values().collect();
        let ciks: Vec<i32> = ciks.into_iter().collect();
        let states = self.store.sec_company_states(&ciks).await?;
        // A empresa lida antes do cadastro da página do ativo existir entra de
        // novo uma vez, para gravá-lo.
        let keys: Vec<String> = ciks.iter().map(|c| profile::key(*c)).collect();
        let profiled: BTreeSet<String> = self
            .store
            .profile_fetches("sec", &keys)
            .await?
            .into_keys()
            .collect();
        let without_profile = |cik: &i32| !profiled.contains(&profile::key(*cik));
        let mut due: Vec<(i32, Option<OffsetDateTime>)> = ciks
            .iter()
            .filter(|cik| due_with_profile(states.get(cik), without_profile(cik), now))
            .map(|cik| (*cik, states.get(cik).and_then(|s| s.checked_at)))
            .collect();
        // As nunca lidas primeiro, depois a leitura mais velha.
        due.sort_by_key(|(_, checked)| *checked);
        for (cik, _) in due.into_iter().take(COMPANIES_PER_ROUND) {
            let Some(state) = self.store.claim_sec_company(cik, now, CLAIM_FOR).await? else {
                continue;
            };
            if !due_with_profile(Some(&state), without_profile(&cik), now) {
                // Outra réplica acabou de ler: só solta a reserva.
                self.store.release_sec_company(cik).await?;
                continue;
            }
            match self.read_company(client, &state, now).await {
                Ok(()) => report.companies += 1,
                Err(error) => {
                    tracing::warn!(cik, error = %error, "SEC: empresa nao lida");
                    self.store
                        .record_sec_company_failure(cik, now, &error)
                        .await?;
                    report.failures += 1;
                }
            }
        }
        Ok(report)
    }

    /// Reserva a lista de tickers se venceu, e confere de novo com o estado
    /// lido ao reservar (o lido antes pode estar velho: outra réplica pode ter
    /// acabado de lê-la e soltado a reserva). `None`: não lê.
    async fn claim_tickers(
        &self,
        nothing_wanted: bool,
        now: OffsetDateTime,
    ) -> Result<Option<SecSourceState>, StoreError> {
        let source = self.store.sec_source(TICKERS_KEY).await?;
        if !tickers_due(&source, nothing_wanted, now) {
            return Ok(None);
        }
        let Some(fresh) = self
            .store
            .claim_sec_source(TICKERS_KEY, now, CLAIM_FOR)
            .await?
        else {
            return Ok(None);
        };
        if tickers_due(&fresh, nothing_wanted, now) {
            return Ok(Some(fresh));
        }
        self.store.release_sec_source(TICKERS_KEY).await?;
        Ok(None)
    }

    async fn read_company(
        &self,
        client: &SecClient,
        state: &SecCompanyState,
        now: OffsetDateTime,
    ) -> Result<(), String> {
        let cik = state.cik;
        let (filer, registry) = match client.get(&client.bases.submissions(cik), None).await? {
            Fetched::Body { body, .. } => (
                parse::submissions(cik, &body)?,
                profile::parse_profile(cik, &body),
            ),
            Fetched::NotFound => return Err("submissions: 404".to_owned()),
            Fetched::NotModified => {
                return Err("submissions: 304 sem pedido condicional".to_owned())
            }
        };
        let known = (state.checked_at.is_some() && !state.no_facts).then_some(&state.validators);
        let result = match client.get(&client.bases.company_facts(cik), known).await? {
            Fetched::NotModified => self.store.save_sec_company(&filer, None, false, now).await,
            Fetched::NotFound => self.store.save_sec_company(&filer, None, true, now).await,
            Fetched::Body { body, validators } => {
                let facts = latest_facts(parse::company_facts(&body)?);
                drop(body);
                self.store
                    .save_sec_company(&filer, Some((&facts, &validators)), false, now)
                    .await
            }
        };
        result.map_err(|e| format!("banco: {e}"))?;
        // O cadastro da página do ativo: falha dele não desfaz os fundamentos.
        match registry.map(|r| serde_json::to_value(r).map_err(|e| e.to_string())) {
            Ok(Ok(value)) => self
                .store
                .save_profile("sec", &profile::key(cik), Some(&value), now)
                .await
                .map_err(|e| format!("banco: {e}")),
            // Gravado como "sem cadastro": a empresa não volta a cada rodada.
            Ok(Err(error)) | Err(error) => {
                tracing::warn!(cik, error = %error, "SEC: cadastro nao lido");
                self.store
                    .save_profile("sec", &profile::key(cik), None, now)
                    .await
                    .map_err(|e| format!("banco: {e}"))
            }
        }
    }

    /// A volta periódica, até o processo encerrar (a primeira na hora).
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.round(OffsetDateTime::now_utc()).await {
                    Ok(report) if report.tickers || report.companies > 0 || report.failures > 0 => {
                        tracing::info!(
                            tickers = report.tickers,
                            companies = report.companies,
                            failures = report.failures,
                            "SEC: fundamentos dos EUA conferidos"
                        );
                    }
                    Ok(_) => {}
                    Err(error) => tracing::error!(error = %error, "SEC: volta falhou"),
                }
            }
        })
    }
}

/// Se a lista de tickers precisa ser lida agora: nunca lida (mesmo sem papel
/// dos EUA em carteira), ou lida há mais de [`REVALIDATE_AFTER`] com alguém
/// querendo, e sem falha nas últimas [`RETRY_AFTER`].
pub fn tickers_due(source: &SecSourceState, nothing_wanted: bool, now: OffsetDateTime) -> bool {
    let failed_recently =
        source.last_error.is_some() && source.attempted_at.is_some_and(|at| now - at < RETRY_AFTER);
    let stale = source
        .checked_at
        .is_none_or(|at| now - at >= REVALIDATE_AFTER);
    stale && !failed_recently && (!nothing_wanted || source.checked_at.is_none())
}

fn failed_recently(state: &SecCompanyState, now: OffsetDateTime) -> bool {
    state.last_error.as_deref().is_some_and(|e| !e.is_empty())
        && state.attempted_at.is_some_and(|at| now - at < RETRY_AFTER)
}

/// [`due_company`], ou lida mas sem o cadastro da página do ativo (e sem falha
/// recente).
pub fn due_with_profile(
    state: Option<&SecCompanyState>,
    without_profile: bool,
    now: OffsetDateTime,
) -> bool {
    due_company(state, now) || (without_profile && state.is_none_or(|s| !failed_recently(s, now)))
}

/// Se a empresa precisa ser lida agora: nunca lida, ou lida há mais de
/// [`REVALIDATE_AFTER`], e sem falha nas últimas [`RETRY_AFTER`].
pub fn due_company(state: Option<&SecCompanyState>, now: OffsetDateTime) -> bool {
    let Some(state) = state else {
        return true;
    };
    if failed_recently(state, now) {
        return false;
    }
    state
        .checked_at
        .is_none_or(|at| now - at >= REVALIDATE_AFTER)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn a_company_is_read_once_a_day_and_waits_after_a_failure() {
        let now = datetime!(2026-12-02 12:00 UTC);
        assert!(due_company(None, now));
        let fresh = SecCompanyState {
            cik: 1,
            checked_at: Some(now - time::Duration::hours(2)),
            ..SecCompanyState::default()
        };
        assert!(!due_company(Some(&fresh), now));
        let old = SecCompanyState {
            checked_at: Some(now - time::Duration::hours(21)),
            ..fresh.clone()
        };
        assert!(due_company(Some(&old), now));
        let failed = SecCompanyState {
            last_error: Some("SEC respondeu 503".into()),
            attempted_at: Some(now - time::Duration::hours(1)),
            ..old.clone()
        };
        assert!(!due_company(Some(&failed), now));
        let retry = SecCompanyState {
            attempted_at: Some(now - time::Duration::hours(7)),
            ..failed
        };
        assert!(due_company(Some(&retry), now));
    }

    #[tokio::test]
    async fn without_the_user_agent_the_service_does_not_ask_anything() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://ninguem@127.0.0.1:1/nada")
            .expect("url valida");
        let store = Store::from_pool(pool);
        let http = reqwest::Client::new();
        let off = SecService::new(store.clone(), http.clone(), None, true, Bases::default());
        assert!(!off.enabled());
        assert_eq!(off.disabled, Some(NO_USER_AGENT));
        let fundamentals_off = SecService::new(
            store.clone(),
            http.clone(),
            Some(Secret::new("Fulano de Tal contato@exemplo.com")),
            false,
            Bases::default(),
        );
        assert_eq!(fundamentals_off.disabled, Some(FUNDAMENTALS_OFF));
        let on = SecService::new(
            store,
            http,
            Some(Secret::new("Fulano de Tal contato@exemplo.com")),
            true,
            Bases::default(),
        );
        assert!(on.enabled());
    }
}
