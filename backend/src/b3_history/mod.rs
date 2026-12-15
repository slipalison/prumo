//! Histórico diário da B3 desde 1995 (docs/mercado.md § Histórico desde
//! 1995): o preço de todo papel à vista do lote padrão, inclusive os que
//! saíram da bolsa, e os eventos que ajustam a série. A leitura é
//! [`read::price_history`].
//!
//! Uma rodada a cada [`CHECK_EVERY`], com a vez em `job_leases` (duas
//! réplicas), quatro passos, cada um falhando sozinho:
//!
//! 1. **Anos.** O arquivo anual da COTAHIST de cada ano que falta, do mais
//!    novo ao mais velho, até [`YEARS_PER_ROUND`] por rodada, com pausa entre
//!    eles, lido em fluxo ([`annual`]): nunca inteiro na memória. O ano em
//!    curso é lido uma vez; depois, cada pregão novo chega pelo arquivo do
//!    dia que a tarefa do mercado já baixa ([`save_session`]). O ano lido
//!    antes de acabar é conferido de novo uma vez por dia (GET condicional)
//!    até a B3 fechar o arquivo ([`year_complete`]).
//! 2. **Pregões que faltam.** O pregão que o mercado leu e o histórico não
//!    tem (a réplica caiu na hora de gravar), pelo arquivo do dia, até
//!    [`SESSIONS_PER_ROUND`] por rodada.
//! 3. **Eventos.** A página de cada emissor de companhia e o histórico de
//!    proventos dele ([`events`]): o nunca lido primeiro; o que negocia, a
//!    cada 7 dias; o que saiu da bolsa, a cada 180.
//! 4. **Desdobramentos do Yahoo.** A lista de cada papel listado
//!    ([`splits`]), que completa a da B3 onde o preço confirma.

pub mod annual;
pub mod events;
pub mod read;
pub mod splits;

use std::sync::Arc;
use std::time::Duration;

use time::{Date, OffsetDateTime};

use self::annual::{stage_annual, AnnualSource, BATCH_ROWS};
use self::events::{history_names, CashRecord, EventSource, MAX_CASH_PAGES};
use self::splits::SplitSource;
use crate::domain::b3_history::{parse_history_text, year_complete, FIRST_YEAR};
use crate::domain::income::today_in_brazil;
use crate::fundamentals::download::{FetchError, Opened, Validators};
use crate::market::b3::SessionSource;
use crate::store::b3_history::{HistoryYear, IssuerWindows, LoadedYear};
use crate::store::{Store, StoreError};

pub const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);
/// A vez da tarefa entre as réplicas.
pub const LOCK_KEY: i64 = 0x50_52_55_4d_4f_b3;
/// Arquivos anuais por rodada (o de 2026 tem ~115 MB).
pub const YEARS_PER_ROUND: usize = 2;
/// Pregões que faltam lidos por rodada.
pub const SESSIONS_PER_ROUND: i64 = 40;
/// Emissores lidos por rodada.
pub const ISSUERS_PER_ROUND: i64 = 40;
/// A pausa entre dois arquivos anuais.
const YEAR_PAUSE: Duration = Duration::from_secs(30);
/// A pausa entre dois pedidos à B3 (pregão, página do emissor, página de
/// proventos), como nas outras buscas na B3.
const REQUEST_PAUSE: Duration = Duration::from_millis(1_000);
/// Depois de quanto tempo o ano que falhou é tentado de novo.
const FAILED_RETRY: time::Duration = time::Duration::hours(1);
/// O ano que a B3 ainda não publicou (404).
const ABSENT_RETRY: time::Duration = time::Duration::hours(12);
/// O ano lido antes de a B3 fechar o arquivo: conferido uma vez por dia.
const RECHECK_EVERY: time::Duration = time::Duration::hours(24);
/// As janelas da leitura dos emissores.
pub const ISSUER_WINDOWS: IssuerWindows = IssuerWindows {
    active_days: 45,
    active_every_days: 7,
    inactive_every_days: 180,
    retry_hours: 6,
    retry_max_hours: 30 * 24,
};

/// O que fazer com um ano.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YearDue {
    pub year: i32,
    /// A versão lida (o pedido é condicional).
    pub known: Option<Validators>,
}

/// Os anos a ler agora, do mais novo ao mais velho: o nunca tentado; o que
/// falhou, depois de [`FAILED_RETRY`]; o ausente (404), depois de
/// [`ABSENT_RETRY`]; o lido antes de a B3 fechar o arquivo, num ano que já
/// acabou, uma vez por dia (condicional). O ano em curso, lido, fica com os
/// arquivos de cada pregão.
pub fn years_due(states: &[HistoryYear], now: OffsetDateTime) -> Vec<YearDue> {
    let today = today_in_brazil(now);
    (FIRST_YEAR..=today.year())
        .rev()
        .filter_map(|year| {
            let Some(state) = states.iter().find(|s| s.year == year) else {
                return Some(YearDue { year, known: None });
            };
            let since = now - state.attempted_at;
            let due = match state.status.as_str() {
                "failed" => since >= FAILED_RETRY,
                "absent" => since >= ABSENT_RETRY,
                _ => !state.complete && year < today.year() && since >= RECHECK_EVERY,
            };
            let known = (state.status == "loaded").then(|| state.validators.clone());
            due.then_some(YearDue { year, known })
        })
        .collect()
}

/// O histórico de proventos que veio sem linha nenhuma. A B3 às vezes o
/// devolve assim para quem paga (14 e 15/12/2026, até para a PETROBRAS):
/// vale só quando nada o desmente, nem a página do emissor listando proventos
/// recentes, nem o histórico guardado de antes (que a leitura trocaria por
/// nada).
pub fn empty_history(recent_cash: usize, stored_rows: i32) -> Result<(), String> {
    if recent_cash > 0 {
        return Err(format!(
            "historico de proventos vazio, e a pagina do emissor lista {recent_cash}"
        ));
    }
    if stored_rows > 0 {
        return Err(format!(
            "historico de proventos vazio, e havia {stored_rows} guardados"
        ));
    }
    Ok(())
}

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoundReport {
    pub years_loaded: u32,
    pub years_unchanged: u32,
    pub years_failed: u32,
    pub sessions_loaded: u32,
    pub sessions_failed: u32,
    pub issuers_read: u32,
    pub issuers_failed: u32,
    pub yahoo_read: u32,
    pub yahoo_failed: u32,
    /// Outra réplica estava com a vez.
    pub skipped: bool,
}

pub struct HistoryService {
    store: Store,
    annuals: Arc<dyn AnnualSource>,
    sessions: Arc<dyn SessionSource>,
    events: Arc<dyn EventSource>,
    yahoo: Option<Arc<dyn SplitSource>>,
    year_pause: Duration,
    request_pause: Duration,
}

impl HistoryService {
    pub fn new(
        store: Store,
        annuals: Arc<dyn AnnualSource>,
        sessions: Arc<dyn SessionSource>,
        events: Arc<dyn EventSource>,
    ) -> Self {
        Self {
            store,
            annuals,
            sessions,
            events,
            yahoo: None,
            year_pause: YEAR_PAUSE,
            request_pause: REQUEST_PAUSE,
        }
    }

    /// Com a lista de desdobramentos do Yahoo dos papéis listados (o quarto
    /// passo da rodada, [`splits`]).
    pub fn with_yahoo(mut self, yahoo: Arc<dyn SplitSource>) -> Self {
        self.yahoo = Some(yahoo);
        self
    }

    /// Sem pausas (testes).
    pub fn without_pauses(mut self) -> Self {
        self.year_pause = Duration::ZERO;
        self.request_pause = Duration::ZERO;
        self
    }

    pub async fn round(&self, now: OffsetDateTime) -> RoundReport {
        let mut report = RoundReport::default();
        let lock = match self.store.try_job_lock(LOCK_KEY).await {
            Ok(Some(lock)) => lock,
            Ok(None) => {
                report.skipped = true;
                return report;
            }
            Err(error) => {
                tracing::warn!(error = %error, "historico da b3: vez da tarefa nao pega");
                report.skipped = true;
                return report;
            }
        };
        if let Err(error) = self.load_years(now, &mut report).await {
            tracing::error!(error = %error, "historico da b3: anos nao conferidos");
        }
        if let Err(error) = self.fill_sessions(now, &mut report).await {
            tracing::error!(error = %error, "historico da b3: pregoes nao conferidos");
        }
        if let Err(error) = self.read_issuers(now, &mut report).await {
            tracing::error!(error = %error, "historico da b3: emissores nao conferidos");
        }
        if let Err(error) = self.read_yahoo_splits(now, &mut report).await {
            tracing::error!(error = %error, "historico da b3: desdobramentos do yahoo nao conferidos");
        }
        lock.release().await;
        report
    }

    async fn load_years(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        let states = self.store.b3_history_years().await?;
        let due = years_due(&states, now);
        for (i, year) in due.iter().take(YEARS_PER_ROUND).enumerate() {
            if i > 0 {
                tokio::time::sleep(self.year_pause).await;
            }
            self.load_year(year, now, report).await?;
        }
        Ok(())
    }

    /// Lê o arquivo de um ano inteiro. Só o banco fora do ar interrompe a
    /// rodada; a falha do arquivo fica anotada no ano.
    async fn load_year(
        &self,
        due: &YearDue,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        let year = due.year;
        let batch = format!("A{year}");
        let today = today_in_brazil(now);
        let download = match self.annuals.open(year, due.known.as_ref()).await {
            Ok(Opened::Body(download)) => download,
            Ok(Opened::NotModified) => {
                report.years_unchanged += 1;
                if year_complete(year, today) {
                    return self.store.complete_b3_history_year(year, now).await;
                }
                return self
                    .store
                    .record_b3_history_year(year, "loaded", None, now)
                    .await;
            }
            Err(FetchError::NotFound) => {
                return self
                    .store
                    .record_b3_history_year(year, "absent", None, now)
                    .await;
            }
            Err(error) => {
                report.years_failed += 1;
                tracing::warn!(year, error = %error, "ano da cotahist nao baixado");
                let reason = error.to_string();
                return self
                    .store
                    .record_b3_history_year(year, "failed", Some(&reason), now)
                    .await;
            }
        };
        let validators = download.validators.clone();
        self.store.clear_b3_history_batch(&batch).await?;
        let summary = match stage_annual(&self.store, download.into_response(), year, &batch).await
        {
            Ok(summary) => summary,
            Err(reason) => {
                report.years_failed += 1;
                tracing::warn!(year, reason = %reason, "ano da cotahist nao lido");
                self.store.clear_b3_history_batch(&batch).await?;
                return self
                    .store
                    .record_b3_history_year(year, "failed", Some(&reason), now)
                    .await;
            }
        };
        let merged = self.store.merge_b3_history(&batch, "annual", now).await?;
        self.store.shrink_b3_history_staging().await?;
        self.store
            .save_b3_history_year(
                &LoadedYear {
                    year,
                    rows: summary.kept,
                    sessions: u32::try_from(summary.sessions.len()).unwrap_or(u32::MAX),
                    first_session: summary.sessions.keys().next().copied(),
                    last_session: summary.sessions.keys().next_back().copied(),
                    complete: year_complete(year, today),
                    validators,
                    downloaded_bytes: summary.downloaded,
                },
                now,
            )
            .await?;
        report.years_loaded += 1;
        tracing::info!(
            year,
            rows = summary.kept,
            changed = merged.rows,
            sessions = summary.sessions.len(),
            linked = merged.linked,
            bytes = summary.downloaded,
            "ano da cotahist gravado no historico"
        );
        Ok(())
    }

    async fn fill_sessions(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        let missing = self
            .store
            .b3_history_missing_sessions(SESSIONS_PER_ROUND)
            .await?;
        for (i, date) in missing.into_iter().enumerate() {
            if i > 0 {
                tokio::time::sleep(self.request_pause).await;
            }
            match self.sessions.session(date).await {
                Ok(Some(text)) => match save_session(&self.store, date, &text, now).await {
                    Ok(_) => report.sessions_loaded += 1,
                    Err(reason) => {
                        report.sessions_failed += 1;
                        tracing::warn!(date = %date, reason = %reason, "pregao nao gravado no historico");
                    }
                },
                Ok(None) => tracing::warn!(date = %date, "pregao lido pelo mercado sumiu da b3"),
                Err(reason) => {
                    report.sessions_failed += 1;
                    tracing::warn!(date = %date, reason = %reason, "pregao do historico nao baixado");
                }
            }
        }
        Ok(())
    }

    async fn read_issuers(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        let due = self
            .store
            .b3_history_issuers_due(now, ISSUER_WINDOWS, ISSUERS_PER_ROUND)
            .await?;
        for (i, issuer) in due.iter().enumerate() {
            if i > 0 {
                tokio::time::sleep(self.request_pause).await;
            }
            match self.read_issuer(&issuer.issuer, now).await {
                Ok(true) => report.issuers_read += 1,
                Ok(false) => {}
                Err(reason) => {
                    report.issuers_failed += 1;
                    tracing::warn!(issuer = %issuer.issuer, reason = %reason, "eventos do emissor nao lidos");
                    self.store
                        .record_b3_history_issuer(&issuer.issuer, "failed", Some(&reason), now)
                        .await?;
                }
            }
        }
        Ok(())
    }

    /// A página do emissor e todas as páginas de proventos; grava tudo ou
    /// nada. `Ok(false)`: a B3 não conhece o emissor.
    pub async fn read_issuer(&self, issuer: &str, now: OffsetDateTime) -> Result<bool, String> {
        let Some(page) = self.events.company(issuer).await? else {
            self.store
                .record_b3_history_issuer(issuer, "absent", None, now)
                .await
                .map_err(|e| e.to_string())?;
            return Ok(false);
        };
        let mut cash = Vec::new();
        if let Some(name) = &page.trading_name {
            for spelling in history_names(name) {
                cash = self.read_cash(&spelling).await?;
                if !cash.is_empty() {
                    break;
                }
            }
            if cash.is_empty() {
                let stored = self
                    .store
                    .b3_history_issuer(issuer)
                    .await
                    .map_err(|e| e.to_string())?
                    .and_then(|i| i.cash_rows)
                    .unwrap_or(0);
                empty_history(page.recent_cash, stored)?;
            }
        }
        self.store
            .save_b3_history_issuer(
                issuer,
                page.trading_name.as_deref(),
                &cash,
                &page.stock,
                now,
            )
            .await
            .map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// Todas as páginas do histórico de proventos de uma grafia do nome.
    async fn read_cash(&self, name: &str) -> Result<Vec<CashRecord>, String> {
        let mut cash = Vec::new();
        let mut number = 1;
        loop {
            tokio::time::sleep(self.request_pause).await;
            let listed = self.events.cash_page(name, number).await?;
            cash.extend(listed.rows);
            if number >= listed.total_pages {
                return Ok(cash);
            }
            if number >= MAX_CASH_PAGES {
                return Err(format!("{} paginas de proventos", listed.total_pages));
            }
            number += 1;
        }
    }

    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let report = self.round(OffsetDateTime::now_utc()).await;
                if report.skipped {
                    continue;
                }
                tracing::info!(
                    years_loaded = report.years_loaded,
                    years_unchanged = report.years_unchanged,
                    years_failed = report.years_failed,
                    sessions_loaded = report.sessions_loaded,
                    sessions_failed = report.sessions_failed,
                    issuers_read = report.issuers_read,
                    issuers_failed = report.issuers_failed,
                    "historico da b3 conferido"
                );
            }
        })
    }
}

/// Grava no histórico o arquivo de um pregão (o mesmo que a tarefa do
/// mercado baixou). Devolve as linhas gravadas ou trocadas.
pub async fn save_session(
    store: &Store,
    date: Date,
    text: &[u8],
    now: OffsetDateTime,
) -> Result<u64, String> {
    let rows = parse_history_text(text, date)?;
    if rows.is_empty() {
        return Err("arquivo sem papeis do historico".to_owned());
    }
    let batch = format!("D{}", date.to_string().replace('-', ""));
    let saved = async {
        store.clear_b3_history_batch(&batch).await?;
        for chunk in rows.chunks(BATCH_ROWS) {
            store.stage_b3_history(&batch, chunk).await?;
        }
        store.merge_b3_history(&batch, "daily", now).await
    };
    let outcome: Result<_, StoreError> = saved.await;
    match outcome {
        Ok(merged) => Ok(merged.rows),
        Err(error) => {
            let _ = store.clear_b3_history_batch(&batch).await;
            Err(error.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn an_empty_dividend_history_stands_only_when_nothing_contradicts_it() {
        assert_eq!(empty_history(0, 0), Ok(()));
        assert!(empty_history(22, 0).unwrap_err().contains("lista 22"));
        assert!(empty_history(0, 343).unwrap_err().contains("343 guardados"));
    }

    fn state(year: i32, status: &str, complete: bool, attempted_at: OffsetDateTime) -> HistoryYear {
        HistoryYear {
            year,
            status: status.into(),
            rows: None,
            sessions: None,
            first_session: None,
            last_session: None,
            complete,
            validators: Validators {
                etag: Some(format!("\"{year}\"")),
                last_modified: None,
            },
            downloaded_bytes: None,
            loaded_at: None,
            attempted_at,
            error: None,
        }
    }

    #[test]
    fn the_years_go_newest_first_and_wait_their_turn() {
        let now = datetime!(2026-12-14 12:00 UTC);
        let all = years_due(&[], now);
        assert_eq!(all.len(), 32);
        assert_eq!((all[0].year, all[31].year), (2026, 1995));
        let recent = now - time::Duration::minutes(30);
        let old = now - time::Duration::days(2);
        let states = vec![
            state(2026, "loaded", false, old),
            state(2025, "loaded", false, old),
            state(2024, "loaded", true, old),
            state(2023, "failed", false, recent),
            state(2022, "failed", false, old),
            state(2021, "absent", false, recent),
            state(2020, "loaded", false, recent),
        ];
        let due: Vec<(i32, bool)> = years_due(&states, now)
            .into_iter()
            .filter(|d| d.year >= 2020)
            .map(|d| (d.year, d.known.is_some()))
            .collect();
        // 2026 (ano em curso, lido) e 2024 (completo) ficam; 2025 é conferido
        // com a versão lida; 2023 e 2021 esperam; 2022 volta; 2020 foi
        // conferido há pouco.
        assert_eq!(due, vec![(2025, true), (2022, false)]);
    }
}
