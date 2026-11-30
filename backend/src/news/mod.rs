//! Notícias dos ativos da carteira: a tarefa que busca as manchetes de cada
//! ticker da B3 e guarda só **título, veículo, data e link**. A regra de ligar
//! a manchete ao ativo está em `domain::news`; o porquê de cada escolha, em
//! `docs/agenda.md` ("Notícias").
//!
//! **Fonte.** O feed RSS de busca do Google Notícias, ver [`google`]. O único
//! dado que sai do app é o ticker de cada ativo (de todas as carteiras, sem
//! dizer de quem é, nem quanto), pelo `http_client()` de identificação genérica.
//!
//! **Respeitosa.** Cada ticker é buscado no máximo a cada 6 horas, com 2 s
//! entre buscas e no máximo [`MAX_PER_ROUND`] por rodada; a reserva por
//! réplica (`news_fetches`) impede a mesma busca em duas réplicas. A fonte
//! pedir espera (`429`/`503`) pára a rodada e a tarefa só volta depois de
//! [`BACKOFF`]. Falha deixa o gravado como está e nada mais depende dela.

pub mod google;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use time::OffsetDateTime;

use crate::domain::news::{mentions, Headline, KEEP_DAYS};
use crate::store::Store;

/// De quanto em quanto tempo a tarefa confere o que venceu.
pub const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);
/// Cada ticker é buscado no máximo uma vez neste intervalo.
pub const TICKER_TTL: time::Duration = time::Duration::hours(6);
/// Depois de uma falha, o mesmo ticker espera isto.
pub const TICKER_RETRY: time::Duration = time::Duration::hours(3);
/// Depois de a fonte pedir espera, a tarefa fica quieta por isto.
pub const BACKOFF: time::Duration = time::Duration::hours(3);
/// Pausa entre duas buscas.
pub const PAUSE: Duration = Duration::from_secs(2);
/// O mais que uma rodada busca (o resto fica para a próxima).
pub const MAX_PER_ROUND: usize = 30;
/// Quanto tempo uma réplica segura a vez de um ticker enquanto busca.
const CLAIM_FOR: time::Duration = time::Duration::minutes(5);

/// Por que a fonte não respondeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedError {
    /// A fonte pediu para esperar (`429`, `503`): a rodada pára.
    Limited(String),
    Failed(String),
}

impl std::fmt::Display for FeedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FeedError::Limited(reason) | FeedError::Failed(reason) => f.write_str(reason),
        }
    }
}

/// Quem lista as manchetes de um ticker (o feed do Google, ou um falso nos testes).
#[async_trait]
pub trait NewsFeed: Send + Sync {
    async fn headlines(&self, symbol: &str) -> Result<Vec<Headline>, FeedError>;
}

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoundReport {
    pub fetched: usize,
    pub failed: usize,
    /// Manchetes ligadas a um ativo e gravadas.
    pub saved: usize,
    /// A fonte pediu espera e a rodada parou.
    pub limited: bool,
}

pub struct NewsService {
    store: Store,
    /// `None`: fontes externas desligadas; a tela mostra o que já está gravado.
    feed: Option<Arc<dyn NewsFeed>>,
    pause: Duration,
    /// Até quando a tarefa fica quieta depois de um pedido de espera da fonte.
    quiet_until: Mutex<Option<OffsetDateTime>>,
}

impl NewsService {
    pub fn new(store: Store, feed: Arc<dyn NewsFeed>) -> Self {
        Self {
            store,
            feed: Some(feed),
            pause: PAUSE,
            quiet_until: Mutex::new(None),
        }
    }

    /// Sem fonte: nada é buscado.
    pub fn disabled(store: Store) -> Self {
        Self {
            store,
            feed: None,
            pause: PAUSE,
            quiet_until: Mutex::new(None),
        }
    }

    /// Pausa entre buscas (os testes usam zero).
    pub fn with_pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }

    pub fn enabled(&self) -> bool {
        self.feed.is_some()
    }

    fn quiet(&self, now: OffsetDateTime) -> bool {
        self.quiet_until
            .lock()
            .map(|until| until.is_some_and(|until| now < until))
            .unwrap_or(false)
    }

    fn be_quiet(&self, now: OffsetDateTime) {
        if let Ok(mut until) = self.quiet_until.lock() {
            *until = Some(now + BACKOFF);
        }
    }

    /// Uma rodada: os tickers vencidos, no máximo [`MAX_PER_ROUND`].
    pub async fn round(&self, now: OffsetDateTime) -> RoundReport {
        let mut report = RoundReport::default();
        let Some(feed) = &self.feed else {
            return report;
        };
        if self.quiet(now) {
            return report;
        }
        let wanted = match self.store.news_wanted().await {
            Ok(wanted) => wanted,
            Err(error) => {
                tracing::error!(error = %error, "carteiras ilegiveis para as noticias");
                return report;
            }
        };
        let mut first = true;
        let mut tried = 0;
        for (symbol, names) in wanted {
            if tried >= MAX_PER_ROUND {
                break;
            }
            match self
                .store
                .claim_news_fetch(&symbol, now, TICKER_TTL, TICKER_RETRY, CLAIM_FOR)
                .await
            {
                Ok(true) => {}
                Ok(false) => continue,
                Err(error) => {
                    tracing::error!(error = %error, "reserva das noticias falhou");
                    continue;
                }
            }
            tried += 1;
            if !first {
                tokio::time::sleep(self.pause).await;
            }
            first = false;
            match feed.headlines(&symbol).await {
                Ok(found) => {
                    // Só a manchete que cita o ticker ou o nome: na dúvida, não liga.
                    let linked: Vec<Headline> = found
                        .into_iter()
                        .filter(|h| mentions(&h.title, &symbol, &names))
                        .collect();
                    match self.store.save_news(&symbol, &linked, now).await {
                        Ok(saved) => {
                            report.fetched += 1;
                            report.saved += saved;
                        }
                        Err(error) => {
                            report.failed += 1;
                            tracing::error!(error = %error, "noticias nao gravadas");
                            self.fail(&symbol, now, &error.to_string()).await;
                        }
                    }
                }
                Err(error) => {
                    report.failed += 1;
                    tracing::warn!(reason = %error, "noticias indisponiveis");
                    self.fail(&symbol, now, &error.to_string()).await;
                    if matches!(error, FeedError::Limited(_)) {
                        report.limited = true;
                        self.be_quiet(now);
                        break;
                    }
                }
            }
        }
        let before = now - time::Duration::days(KEEP_DAYS);
        if let Err(error) = self.store.prune_news(before).await {
            tracing::error!(error = %error, "noticias velhas nao apagadas");
        }
        report
    }

    async fn fail(&self, symbol: &str, now: OffsetDateTime, reason: &str) {
        if let Err(error) = self.store.record_news_failure(symbol, now, reason).await {
            tracing::error!(error = %error, "falha das noticias nao registrada");
        }
    }

    /// A rodada periódica, até o processo encerrar: a primeira na hora.
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let report = self.round(OffsetDateTime::now_utc()).await;
                tracing::info!(
                    fetched = report.fetched,
                    failed = report.failed,
                    saved = report.saved,
                    limited = report.limited,
                    "noticias conferidas"
                );
            }
        })
    }
}
