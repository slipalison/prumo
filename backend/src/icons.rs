//! Logos dos ativos: busca na brapi (B3) e na Financial Modeling Prep (EUA),
//! saneamento, cache no banco e a tarefa em segundo plano que mantém tudo em
//! dia. O que as telas veem sai de `http/icons.rs`; o método, os limites e o
//! porquê de cada escolha estão em `docs/icones.md`.
//!
//! **Nenhuma requisição espera pela rede.** A rota só lê o cache. Quem o enche é
//! a rodada periódica ([`IconService::spawn_refresher`]) e a busca disparada
//! quando um ativo nasce ([`IconService::prefetch`]).
//!
//! Cada símbolo é buscado **uma vez** e revalidado só depois de 30 dias, porque
//! o plano gratuito da brapi tem 15 mil pedidos por mês, um ticker por pedido e
//! um pedido por vez. Por isso:
//!
//! - as buscas de uma réplica passam por uma fila de um ([`IconService::gate`]);
//! - duas réplicas não buscam o mesmo símbolo: [`Store::claim_icons`] reserva os
//!   símbolos numa transação curta sob um advisory lock, e a reserva fica no
//!   banco. **Nenhuma conexão fica presa durante a ida à rede**: o pool tem 4;
//! - resposta 429, token recusado ou plano sem o recurso paralisam a tarefa por
//!   um tempo, em vez de insistir; falha de rede só vale para o símbolo, e três
//!   seguidas encerram a rodada.
//!
//! **Quais símbolos**: os da carteira de todo mundo, os seguidos e a lista de
//! estudo primeiro, depois o universo do mercado (as ações, units e FIIs do
//! rastreador, dos mais negociados aos menos), até [`PER_ROUND`] por fonte em
//! cada rodada: o universo inteiro (umas 650 linhas) entra aos poucos e nunca
//! é buscado de novo antes dos 30 dias.
//!
//! Cada fonte (brapi e FMP) tem a própria fila e a própria pausa: o limite de
//! uma não para a outra.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use time::OffsetDateTime;

use crate::brapi::{LogoError, LogoSource};
use crate::domain::asset_class::Market;
use crate::domain::icon::{b3_icon_symbol, icon_symbol, sanitize_svg};
use crate::domain::icon_fit::svg_framing;
use crate::domain::icon_png::sanitize_png;
use crate::store::icons::{IconFile, IconOutcome, IconState, UnframedIcon};
use crate::store::Store;

/// Número do advisory lock da reserva ("PRUMO" + migração 0019).
pub const LOCK_KEY: i64 = 0x50_52_55_4d_4f_19;
/// De quanto em quanto tempo a tarefa confere o que está vencido. A conferência
/// é uma leitura; só o vencido vai à brapi.
pub const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);
/// Logo achado, ou "sem logo" confirmado, vale por isto antes de ser conferido
/// de novo: marca de empresa muda de ano em ano, e a cota do plano é curta.
pub const REVALIDATE_AFTER: time::Duration = time::Duration::days(30);
/// Depois de uma falha, o símbolo descansa isto.
pub const RETRY_FAILED_AFTER: time::Duration = time::Duration::hours(6);
/// Uma reserva que não terminou em tanto tempo é de um processo que caiu.
pub const CLAIM_TTL: time::Duration = time::Duration::minutes(15);
/// Pausa depois de o token ser recusado ou o plano não ter o recurso: tentar de
/// novo antes não adianta.
const LONG_PAUSE: time::Duration = time::Duration::hours(6);
/// Falhas de rede seguidas que encerram a rodada (a fonte está fora do ar).
const MAX_CONSECUTIVE_FAILURES: usize = 3;
/// Quantos símbolos cada fonte busca, no máximo, numa rodada periódica (uma por
/// hora): o primeiro enchimento do universo leva umas 16 horas e gasta umas 650
/// das 15 mil chamadas do mês da brapi.
pub const PER_ROUND: usize = 40;
/// Quantos logos sem encaixe decidido cada rodada decide (só leitura e conta).
const FRAMINGS_PER_ROUND: i64 = 200;

/// De que fonte é o logo: decide a busca, a conferência e o tipo guardado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogoKind {
    /// SVG da brapi, saneado (`domain::icon`).
    BrapiSvg,
    /// PNG da Financial Modeling Prep, reescrito (`domain::icon_png`).
    FmpPng,
}

impl LogoKind {
    fn source(self) -> &'static str {
        match self {
            LogoKind::BrapiSvg => "brapi",
            LogoKind::FmpPng => "fmp",
        }
    }

    fn content_type(self) -> &'static str {
        match self {
            LogoKind::BrapiSvg => "image/svg+xml",
            LogoKind::FmpPng => "image/png",
        }
    }
}

/// Uma fonte com a fila de um pedido por vez e a pausa dela.
struct Lane {
    kind: LogoKind,
    source: Arc<dyn LogoSource>,
    gate: tokio::sync::Mutex<()>,
    paused_until: Mutex<Option<OffsetDateTime>>,
}

impl Lane {
    fn new(kind: LogoKind, source: Arc<dyn LogoSource>) -> Self {
        Self {
            kind,
            source,
            gate: tokio::sync::Mutex::new(()),
            paused_until: Mutex::new(None),
        }
    }

    fn paused(&self, now: OffsetDateTime) -> bool {
        self.paused_until
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some_and(|until| now < until)
    }

    fn pause_for(&self, now: OffsetDateTime, wait: time::Duration) {
        *self
            .paused_until
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(now + wait);
    }
}

/// Se o símbolo deve ser buscado agora, dado o que a última tentativa deixou.
pub fn is_due(state: Option<&IconState>, now: OffsetDateTime) -> bool {
    let Some(state) = state else {
        return true;
    };
    if state.claimed_at.is_some_and(|at| now - at < CLAIM_TTL) {
        return false;
    }
    let waited = |wait: time::Duration| state.attempted_at.is_none_or(|at| now - at >= wait);
    match state.outcome {
        // Reservado e nunca terminado: a reserva venceu, busca.
        IconOutcome::Pending => true,
        IconOutcome::Found | IconOutcome::Missing => waited(REVALIDATE_AFTER),
        IconOutcome::Failed => waited(RETRY_FAILED_AFTER),
    }
}

/// O que uma rodada fez.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoundReport {
    /// Símbolos que esta réplica reservou e foi buscar.
    pub claimed: usize,
    pub found: usize,
    pub missing: usize,
    pub failed: usize,
    /// Por que a rodada parou antes do fim, se parou.
    pub stopped: Option<String>,
}

pub struct IconService {
    store: Store,
    /// A brapi (B3). Um pedido por vez: é o limite do plano gratuito dela.
    b3: Option<Lane>,
    /// A Financial Modeling Prep (EUA).
    us: Option<Lane>,
    /// Uma reserva por vez neste processo. O lock do Postgres que arbitra a
    /// reserva é "tenta e desiste" (entre réplicas, quem perde espera a próxima
    /// rodada); sem esta fila, as buscas de ativos recém-criados, que correm
    /// juntas, disputariam entre si e as perdedoras voltariam sem logo.
    claiming: tokio::sync::Mutex<()>,
    /// As buscas disparadas por [`IconService::prefetch`] que ainda podem estar
    /// rodando: [`IconService::settle`] espera por elas.
    inflight: Mutex<Vec<tokio::task::JoinHandle<()>>>,
}

impl IconService {
    /// `source` é a brapi (os logos da B3); sem ela (sem `BRAPI_TOKEN`), a B3
    /// só serve o que já está no cache.
    pub fn new(store: Store, source: Option<Arc<dyn LogoSource>>) -> Self {
        Self {
            store,
            b3: source.map(|s| Lane::new(LogoKind::BrapiSvg, s)),
            us: None,
            claiming: tokio::sync::Mutex::new(()),
            inflight: Mutex::new(Vec::new()),
        }
    }

    /// Com a fonte dos logos dos EUA.
    pub fn with_us_source(mut self, source: Arc<dyn LogoSource>) -> Self {
        self.us = Some(Lane::new(LogoKind::FmpPng, source));
        self
    }

    /// Sem fonte: só serve o que já está no cache.
    pub fn disabled(store: Store) -> Self {
        Self::new(store, None)
    }

    pub fn enabled(&self) -> bool {
        self.b3.is_some() || self.us.is_some()
    }

    /// Busca os logos da B3 dos símbolos que estão vencidos (ou nunca foram
    /// buscados).
    pub async fn fill(&self, symbols: &[String], now: OffsetDateTime) -> RoundReport {
        self.fill_lane(self.b3.as_ref(), symbols, usize::MAX, now)
            .await
    }

    /// Como [`IconService::fill`], com os logos dos EUA.
    pub async fn fill_us(&self, symbols: &[String], now: OffsetDateTime) -> RoundReport {
        self.fill_lane(self.us.as_ref(), symbols, usize::MAX, now)
            .await
    }

    async fn fill_lane(
        &self,
        lane: Option<&Lane>,
        symbols: &[String],
        limit: usize,
        now: OffsetDateTime,
    ) -> RoundReport {
        let mut report = RoundReport::default();
        let Some(lane) = lane else {
            return report;
        };
        if symbols.is_empty() || lane.paused(now) {
            return report;
        }
        let claim = {
            let _line = self.claiming.lock().await;
            self.store
                .claim_icons_up_to(symbols, LOCK_KEY, now, limit, |state| is_due(state, now))
                .await
        };
        let claimed = match claim {
            Ok(claimed) => claimed,
            Err(error) => {
                tracing::error!(error = %error, "nao foi possivel reservar os logos");
                return report;
            }
        };
        report.claimed = claimed.len();
        let mut consecutive_failures = 0;
        for (done, symbol) in claimed.iter().enumerate() {
            let step = {
                let _turn = lane.gate.lock().await;
                self.fetch_one(lane, symbol, now).await
            };
            match step {
                Step::Found => {
                    report.found += 1;
                    consecutive_failures = 0;
                }
                Step::Missing => {
                    report.missing += 1;
                    consecutive_failures = 0;
                }
                Step::Failed => {
                    report.failed += 1;
                    consecutive_failures += 1;
                    if consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                        report.stopped = Some(format!("{} nao respondeu", lane.kind.source()));
                    }
                }
                Step::Stop(reason) => {
                    report.failed += 1;
                    report.stopped = Some(reason);
                }
            }
            if report.stopped.is_some() {
                // O que sobrou volta a ficar livre para a próxima rodada.
                let rest = &claimed[done + 1..];
                if !rest.is_empty() {
                    if let Err(error) = self.store.release_icon_claims(rest).await {
                        tracing::error!(error = %error, "reserva de logo nao devolvida");
                    }
                }
                break;
            }
        }
        report
    }

    /// Confere e guarda o que a fonte mandou: o SVG saneado ou o PNG reescrito,
    /// com o encaixe.
    async fn keep(
        &self,
        kind: LogoKind,
        symbol: &str,
        bytes: &[u8],
        url: &str,
        now: OffsetDateTime,
    ) -> Result<Step, crate::store::StoreError> {
        let checked = match kind {
            LogoKind::BrapiSvg => sanitize_svg(bytes)
                .map(|svg| {
                    let framing = svg_framing(&svg);
                    (svg, framing)
                })
                .map_err(|reason| format!("svg recusado: {reason}")),
            LogoKind::FmpPng => sanitize_png(bytes)
                .map(|png| (png.bytes, png.framing))
                .map_err(|reason| format!("png recusado: {reason}")),
        };
        match checked {
            Ok((clean, framing)) => {
                let file = IconFile {
                    content_type: kind.content_type(),
                    bytes: &clean,
                    source: kind.source(),
                    url,
                    framing,
                };
                self.store.save_icon_file(symbol, &file, now).await?;
                Ok(Step::Found)
            }
            Err(reason) => {
                tracing::warn!(symbol = %symbol, reason = %reason, "logo recusado");
                self.store.save_icon_missing(symbol, &reason, now).await?;
                Ok(Step::Missing)
            }
        }
    }

    async fn fetch_one(&self, lane: &Lane, symbol: &str, now: OffsetDateTime) -> Step {
        let result = match lane.source.fetch(symbol).await {
            Ok(logo) => {
                self.keep(lane.kind, symbol, &logo.bytes, &logo.url, now)
                    .await
            }
            Err(LogoError::NotFound) => self
                .store
                .save_icon_missing(symbol, &format!("{} nao tem logo", lane.kind.source()), now)
                .await
                .map(|()| Step::Missing),
            Err(LogoError::Rejected(reason)) => {
                tracing::warn!(symbol = %symbol, reason = %reason, "logo recusado");
                self.store
                    .save_icon_missing(symbol, &reason, now)
                    .await
                    .map(|()| Step::Missing)
            }
            Err(LogoError::Unavailable(reason)) => {
                tracing::warn!(symbol = %symbol, reason = %reason, "logo nao buscado");
                self.store
                    .save_icon_failure(symbol, &reason, now)
                    .await
                    .map(|()| Step::Failed)
            }
            Err(error @ LogoError::RateLimited(wait)) => {
                tracing::warn!(
                    source = lane.kind.source(),
                    wait_secs = wait.as_secs(),
                    "fonte de logos pediu para esperar"
                );
                let wait = time::Duration::try_from(wait)
                    .unwrap_or(LONG_PAUSE)
                    .min(LONG_PAUSE);
                lane.pause_for(now, wait);
                self.store
                    .save_icon_failure(symbol, &error.to_string(), now)
                    .await
                    .map(|()| Step::Stop(error.to_string()))
            }
            Err(error @ (LogoError::Unauthorized | LogoError::Forbidden)) => {
                tracing::error!(
                    source = lane.kind.source(),
                    reason = %error,
                    "logos parados: confira a credencial e o plano da fonte"
                );
                lane.pause_for(now, LONG_PAUSE);
                self.store
                    .save_icon_failure(symbol, &error.to_string(), now)
                    .await
                    .map(|()| Step::Stop(error.to_string()))
            }
        };
        result.unwrap_or_else(|error| {
            tracing::error!(symbol = %symbol, error = %error, "logo nao gravado");
            Step::Failed
        })
    }

    /// Os símbolos de cada fonte, na ordem de prioridade: carteiras, seguidos
    /// e lista de estudo primeiro; depois o universo do mercado.
    async fn wanted(&self) -> Result<(Vec<String>, Vec<String>), crate::store::StoreError> {
        let mut b3 = Vec::new();
        let mut us = Vec::new();
        let mut seen = BTreeSet::new();
        let mut push = |market: Market, symbol: &str| {
            let Some((lane, symbol)) = icon_target(market, Some(symbol)) else {
                return;
            };
            if seen.insert(symbol.clone()) {
                match lane {
                    LogoKind::BrapiSvg => b3.push(symbol),
                    LogoKind::FmpPng => us.push(symbol),
                }
            }
        };
        for (market, symbol) in self.store.tracked_symbols().await? {
            push(market, &symbol);
        }
        for symbol in self.store.followed_symbols().await? {
            push(Market::B3, &symbol);
        }
        for (market, symbol) in crate::study_list::tracked(&self.store).await? {
            push(market, &symbol);
        }
        for symbol in self.store.icon_universe().await? {
            push(Market::B3, &symbol);
        }
        Ok((b3, us))
    }

    /// A rodada periódica: decide o encaixe do que ficou sem, e busca o que
    /// venceu de cada fonte (até [`PER_ROUND`] por fonte).
    pub async fn refresh_all(&self, now: OffsetDateTime) -> RoundReport {
        self.frame_unframed().await;
        let (b3, us) = match self.wanted().await {
            Ok(wanted) => wanted,
            Err(error) => {
                tracing::error!(error = %error, "nao foi possivel listar os simbolos");
                return RoundReport::default();
            }
        };
        let mut report = self.fill_lane(self.b3.as_ref(), &b3, PER_ROUND, now).await;
        let other = self.fill_lane(self.us.as_ref(), &us, PER_ROUND, now).await;
        report.claimed += other.claimed;
        report.found += other.found;
        report.missing += other.missing;
        report.failed += other.failed;
        report.stopped = report.stopped.or(other.stopped);
        report
    }

    /// Decide o encaixe dos logos guardados antes de ele existir (ou regravados
    /// por uma réplica antiga). Devolve quantos decidiu.
    pub async fn frame_unframed(&self) -> usize {
        let pending = match self.store.unframed_icons(FRAMINGS_PER_ROUND).await {
            Ok(pending) => pending,
            Err(error) => {
                tracing::error!(error = %error, "logos sem encaixe ilegiveis");
                return 0;
            }
        };
        let mut done = 0;
        for UnframedIcon {
            symbol,
            content_type,
            bytes,
            etag,
        } in pending
        {
            let framing = if content_type == "image/png" {
                sanitize_png(&bytes).map(|png| png.framing).ok()
            } else {
                Some(svg_framing(&bytes))
            };
            let Some(framing) = framing else {
                continue;
            };
            match self.store.save_icon_framing(&symbol, &etag, framing).await {
                Ok(()) => done += 1,
                Err(error) => {
                    tracing::error!(symbol = %symbol, error = %error, "encaixe do logo nao gravado");
                }
            }
        }
        done
    }

    /// Busca em segundo plano o logo de um ativo recém-criado.
    pub fn prefetch(self: &Arc<Self>, market: Market, symbol: Option<&str>) {
        let Some((kind, symbol)) = icon_target(market, symbol) else {
            return;
        };
        let has_lane = match kind {
            LogoKind::BrapiSvg => self.b3.is_some(),
            LogoKind::FmpPng => self.us.is_some(),
        };
        if !has_lane {
            return;
        }
        let service = Arc::clone(self);
        let handle = tokio::spawn(async move {
            let symbols = [symbol];
            let now = OffsetDateTime::now_utc();
            match kind {
                LogoKind::BrapiSvg => service.fill(&symbols, now).await,
                LogoKind::FmpPng => service.fill_us(&symbols, now).await,
            };
        });
        if let Ok(mut inflight) = self.inflight.lock() {
            inflight.retain(|task| !task.is_finished());
            inflight.push(handle);
        }
    }

    /// Espera as buscas disparadas por [`IconService::prefetch`] terminarem,
    /// inclusive as que forem disparadas enquanto espera. Para quem precisa do
    /// resultado sem adivinhar quanto a busca demora (teste, encerramento).
    pub async fn settle(&self) {
        loop {
            let pending = match self.inflight.lock() {
                Ok(mut inflight) => std::mem::take(&mut *inflight),
                Err(_) => return,
            };
            if pending.is_empty() {
                return;
            }
            for task in pending {
                // Uma busca que entrou em pânico não segura quem espera.
                let _ = task.await;
            }
        }
    }

    /// Rodada periódica, até o processo encerrar: a primeira na hora.
    pub fn spawn_refresher(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let report = self.refresh_all(OffsetDateTime::now_utc()).await;
                if report.claimed > 0 {
                    tracing::info!(
                        claimed = report.claimed,
                        found = report.found,
                        missing = report.missing,
                        failed = report.failed,
                        stopped = report.stopped.as_deref().unwrap_or(""),
                        "logos conferidos"
                    );
                }
            }
        })
    }
}

enum Step {
    Found,
    Missing,
    Failed,
    /// A rodada para: limite, token recusado ou plano sem o recurso.
    Stop(String),
}

/// De que fonte e com que símbolo se busca o logo: ativo da B3 na brapi, ação e
/// REIT dos EUA na FMP. Cripto de verdade, título do Tesouro e renda fixa por
/// valor ficam de fora.
fn icon_target(market: Market, symbol: Option<&str>) -> Option<(LogoKind, String)> {
    match market {
        Market::B3 => b3_icon_symbol(symbol?).map(|s| (LogoKind::BrapiSvg, s)),
        Market::Us => icon_symbol(symbol?).map(|s| (LogoKind::FmpPng, s)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    const NOW: OffsetDateTime = datetime!(2026-11-26 12:00 UTC);

    fn state(
        outcome: IconOutcome,
        attempted_ago: Option<time::Duration>,
        claimed_ago: Option<time::Duration>,
    ) -> IconState {
        IconState {
            outcome,
            attempted_at: attempted_ago.map(|ago| NOW - ago),
            claimed_at: claimed_ago.map(|ago| NOW - ago),
        }
    }

    #[test]
    fn a_new_symbol_is_due() {
        assert!(is_due(None, NOW));
    }

    #[test]
    fn found_and_missing_wait_the_month() {
        for outcome in [IconOutcome::Found, IconOutcome::Missing] {
            let fresh = state(outcome, Some(time::Duration::days(29)), None);
            assert!(!is_due(Some(&fresh), NOW), "{outcome:?}");
            let old = state(outcome, Some(time::Duration::days(30)), None);
            assert!(is_due(Some(&old), NOW), "{outcome:?}");
        }
    }

    #[test]
    fn a_failure_rests_a_few_hours() {
        let fresh = state(IconOutcome::Failed, Some(time::Duration::hours(5)), None);
        assert!(!is_due(Some(&fresh), NOW));
        let old = state(IconOutcome::Failed, Some(time::Duration::hours(6)), None);
        assert!(is_due(Some(&old), NOW));
    }

    #[test]
    fn a_recent_claim_blocks_and_an_old_one_does_not() {
        let busy = state(
            IconOutcome::Pending,
            None,
            Some(time::Duration::minutes(14)),
        );
        assert!(!is_due(Some(&busy), NOW));
        let crashed = state(
            IconOutcome::Pending,
            None,
            Some(time::Duration::minutes(16)),
        );
        assert!(is_due(Some(&crashed), NOW));
        // Reserva recente vence até um logo velho: outra réplica já o busca.
        let revalidating = state(
            IconOutcome::Found,
            Some(time::Duration::days(60)),
            Some(time::Duration::minutes(1)),
        );
        assert!(!is_due(Some(&revalidating), NOW));
    }

    #[test]
    fn b3_and_us_symbols_get_a_logo_lookup_from_their_own_source() {
        assert_eq!(
            icon_target(Market::B3, Some("itsa4")),
            Some((LogoKind::BrapiSvg, "ITSA4".to_owned()))
        );
        assert_eq!(icon_target(Market::B3, Some("BRK.B")), None);
        assert_eq!(icon_target(Market::B3, None), None);
        assert_eq!(
            icon_target(Market::Us, Some("brk-b")),
            Some((LogoKind::FmpPng, "BRK-B".to_owned()))
        );
        for market in [Market::Crypto, Market::Treasury, Market::Manual] {
            assert_eq!(icon_target(market, Some("AAPL")), None);
        }
    }
}
