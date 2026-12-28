//! Notícias dos ativos: a tarefa que busca as manchetes de cada
//! papel da B3 e guarda só **título, veículo, data e link**. A regra de ligar
//! a manchete ao ativo está em `domain::news`; o porquê de cada escolha, em
//! `docs/agenda.md` ("Notícias"). Os portais lidos direto, de onde vêm o mercado em
//! geral, o link direto e as capas, são de [`portals`].
//!
//! **Fonte.** O feed RSS de busca do Google Notícias, ver [`google`]. O único
//! dado que sai do app é o ticker de cada ativo (os de todas as carteiras e, depois
//! deles, os que alguém segue), sem dizer de quem é nem quanto, pelo
//! `http_client()` de identificação genérica.
//!
//! **Respeitosa.** Cada ticker é buscado no máximo a cada 6 horas, com 2 s
//! entre buscas e no máximo [`MAX_PER_ROUND`] por rodada; a reserva por
//! réplica (`news_fetches`) impede a mesma busca em duas réplicas. A fonte
//! pedir espera (`429`/`503`) pára a rodada e a tarefa só volta depois de
//! [`BACKOFF`]. Falha deixa o gravado como está e nada mais depende dela.
//!
//! **Sob demanda.** A página de um papel que ninguém tem (e a dos mais negociados
//! do setor dele) pede as manchetes à tarefa ([`NewsService::ask`]); o pedido passa
//! na frente da rodada e segue as mesmas regras.

pub mod google;
pub mod portals;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use time::OffsetDateTime;
use tokio::sync::Notify;

use crate::domain::last_fetch::Pace;
use crate::domain::news::{clean_symbol, mentions, searchable_name, Headline, KEEP_DAYS};
use crate::domain::news_portals::{Portal, PORTALS};
use crate::store::news::WantedPaper;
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
/// Quantos papéis pedidos pela página esperam a vez, por réplica. Passou disso o
/// pedido se perde, e a página pede de novo.
const MAX_ASKED: usize = 40;
/// O ritmo da busca de um ticker, para dizer em que pé ela está.
pub const PACE: Pace = Pace {
    ttl: TICKER_TTL,
    retry: TICKER_RETRY,
};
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
    /// Os portais cujas matérias dão o link direto à manchete.
    portals: &'static [Portal],
    /// Até quando a tarefa fica quieta depois de um pedido de espera da fonte.
    quiet_until: Mutex<Option<OffsetDateTime>>,
    /// Os papéis que a página pediu, com o nome de cada um, à espera da tarefa.
    asked: Mutex<BTreeMap<String, Vec<String>>>,
    wake: Notify,
}

impl NewsService {
    pub fn new(store: Store, feed: Arc<dyn NewsFeed>) -> Self {
        Self {
            store,
            feed: Some(feed),
            pause: PAUSE,
            portals: &PORTALS,
            quiet_until: Mutex::new(None),
            asked: Mutex::new(BTreeMap::new()),
            wake: Notify::new(),
        }
    }

    /// Sem fonte: nada é buscado.
    pub fn disabled(store: Store) -> Self {
        Self {
            store,
            feed: None,
            pause: PAUSE,
            portals: &PORTALS,
            quiet_until: Mutex::new(None),
            asked: Mutex::new(BTreeMap::new()),
            wake: Notify::new(),
        }
    }

    /// Pausa entre buscas (os testes usam zero).
    pub fn with_pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }

    /// Outra lista de portais (os testes usam portais de mentira).
    pub fn with_portals(mut self, portals: &'static [Portal]) -> Self {
        self.portals = portals;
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

    /// Se dá para buscar agora: há fonte, e ela não pediu espera.
    pub fn can_search(&self, now: OffsetDateTime) -> bool {
        self.feed.is_some() && !self.quiet(now)
    }

    /// Alguém abriu a página do papel `symbol` (de nome `name`), da carteira ou
    /// não: as manchetes dele serão buscadas pela tarefa, na regra de todo papel (o
    /// mesmo intervalo entre buscas, a mesma pausa, uma réplica só). Volta na hora
    /// e não toca o banco: a página mostra o que está gravado.
    pub fn ask(&self, symbol: &str, name: &str) {
        let Some(symbol) = clean_symbol(symbol).filter(|_| self.feed.is_some()) else {
            return;
        };
        let Ok(mut asked) = self.asked.lock() else {
            return;
        };
        if asked.len() < MAX_ASKED && !asked.contains_key(&symbol) {
            let names = searchable_name(name, &symbol).into_iter().collect();
            asked.insert(symbol, names);
            self.wake.notify_one();
        }
    }

    fn next_asked(&self) -> Option<WantedPaper> {
        let (symbol, names) = self.asked.lock().ok()?.pop_first()?;
        Some(WantedPaper { symbol, names })
    }

    /// Uma rodada: os tickers vencidos, no máximo [`MAX_PER_ROUND`], com os
    /// pedidos pela página na frente e os das carteiras antes dos seguidos.
    pub async fn round(&self, now: OffsetDateTime) -> RoundReport {
        if !self.can_search(now) {
            return RoundReport::default();
        }
        let report = match self.store.news_wanted().await {
            Ok(wanted) => self.fetch_all(wanted, now).await,
            Err(error) => {
                tracing::error!(error = %error, "carteiras ilegiveis para as noticias");
                return RoundReport::default();
            }
        };
        let before = now - time::Duration::days(KEEP_DAYS);
        if let Err(error) = self.store.prune_news(before).await {
            tracing::error!(error = %error, "noticias velhas nao apagadas");
        }
        report
    }

    /// Busca só os papéis que a página pediu desde a última vez.
    pub async fn asked_round(&self, now: OffsetDateTime) -> RoundReport {
        self.fetch_all(Vec::new(), now).await
    }

    /// Os pedidos pela página, que podem chegar no meio, e os de `wanted`, um de
    /// cada vez, com a pausa entre um e outro.
    async fn fetch_all(&self, wanted: Vec<WantedPaper>, now: OffsetDateTime) -> RoundReport {
        let mut report = RoundReport::default();
        let Some(feed) = self.feed.as_ref().filter(|_| !self.quiet(now)) else {
            return report;
        };
        let mut wanted = wanted.into_iter();
        let mut tried = 0;
        loop {
            let paper = match self.next_asked() {
                Some(asked) => asked,
                None if tried < MAX_PER_ROUND => match wanted.next() {
                    Some(next) => next,
                    None => break,
                },
                None => break,
            };
            if !self.claim(&paper.symbol, now).await {
                continue;
            }
            tried += 1;
            self.fetch(feed.as_ref(), &paper, now, &mut report).await;
            if report.limited {
                self.be_quiet(now);
                break;
            }
            // Depois de cada busca, também da última: a próxima pode ser de um
            // papel que a página pediu logo em seguida.
            tokio::time::sleep(self.pause).await;
        }
        report
    }

    async fn claim(&self, symbol: &str, now: OffsetDateTime) -> bool {
        self.store
            .claim_news_fetch(symbol, now, TICKER_TTL, TICKER_RETRY, CLAIM_FOR)
            .await
            .unwrap_or_else(|error| {
                tracing::error!(error = %error, "reserva das noticias falhou");
                false
            })
    }

    /// As manchetes de um ticker já reservado, da fonte para o banco.
    async fn fetch(
        &self,
        feed: &dyn NewsFeed,
        paper: &WantedPaper,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) {
        let WantedPaper { symbol, names } = paper;
        let found = match feed.headlines(symbol).await {
            Ok(found) => found,
            Err(error) => {
                report.failed += 1;
                report.limited = matches!(error, FeedError::Limited(_));
                tracing::warn!(reason = %error, "noticias indisponiveis");
                self.fail(symbol, now, &error.to_string()).await;
                return;
            }
        };
        // Só a manchete que cita o ticker ou o nome: na dúvida, não liga.
        let linked: Vec<Headline> = found
            .into_iter()
            .filter(|h| mentions(&h.title, symbol, names))
            .collect();
        match self.store.save_news(symbol, &linked, now).await {
            Ok(saved) => {
                report.fetched += 1;
                report.saved += saved;
                self.link(symbol).await;
            }
            Err(error) => {
                report.failed += 1;
                tracing::error!(error = %error, "noticias nao gravadas");
                self.fail(symbol, now, &error.to_string()).await;
            }
        }
    }

    /// A manchete que um portal também publicou vira a matéria dele, com o link direto
    /// e a capa, antes que a lista mostre as duas.
    async fn link(&self, symbol: &str) {
        if let Err(error) = self.store.link_news(self.portals, Some(symbol)).await {
            tracing::error!(error = %error, "manchetes nao ligadas aos portais");
        }
    }

    async fn fail(&self, symbol: &str, now: OffsetDateTime, reason: &str) {
        if let Err(error) = self.store.record_news_failure(symbol, now, reason).await {
            tracing::error!(error = %error, "falha das noticias nao registrada");
        }
    }

    /// A rodada periódica, até o processo encerrar: a primeira na hora. Entre
    /// uma e outra, os papéis que a página pediu; tudo numa tarefa só, então os
    /// pedidos de uma réplica à fonte nunca se sobrepõem.
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                let report = tokio::select! {
                    _ = ticker.tick() => self.round(OffsetDateTime::now_utc()).await,
                    () = self.wake.notified() => {
                        self.asked_round(OffsetDateTime::now_utc()).await
                    }
                };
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
