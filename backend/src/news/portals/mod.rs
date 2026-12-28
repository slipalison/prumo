//! Os portais lidos direto: a tarefa que guarda **título, veículo, data e link** das
//! matérias e faz a miniatura da capa. A lista dos portais está em
//! `domain::news_portals`, a regra do mercado em `domain::news_market`, e o porquê
//! de cada escolha em `docs/agenda.md` ("Portais" e "Capas").
//!
//! **O que se guarda.** A matéria do mercado em geral e a que cita um papel que
//! alguém tem ou segue; o resto (política, esporte, loteria) é descartado na leitura.
//!
//! **Respeitosa.** Cada feed é lido no máximo a cada [`FEED_EVERY`], com o pedido
//! condicional (`304` quando nada mudou), e uma réplica por vez; o `robots.txt`, a
//! espera entre pedidos e os endereços permitidos são de [`web`].
//!
//! **Capas.** Uma réplica por vez e uma imagem por vez, até [`MAX_COVERS`] por rodada
//! ou [`COVER_TIME`]: só de matéria que alguma lista mostra, e antes a dos papéis que
//! alguém tem ou segue. A foto sai do
//! feed ou do começo da página da matéria, e é reduzida por `domain::news_cover`.

pub mod feed;
pub mod page;
pub mod web;

use std::sync::Arc;
use std::time::Duration;

use time::OffsetDateTime;
use tokio::time::Instant;

use self::feed::{parse_items, PortalItem};
use self::web::{FeedAnswer, PortalWeb, WebError};
use crate::domain::news::{fold, mentions, KEEP_DAYS};
use crate::domain::news_cover::{cover_of, Cover, CoverError};
use crate::domain::news_market::{is_market, tickers, Story};
use crate::domain::news_portals::{CoverSource, Portal};
use crate::fundamentals::download::Validators;
use crate::store::news::WantedPaper;
use crate::store::news_portals::{NewArticle, WaitingCover};
use crate::store::{Store, StoreError};

/// De quanto em quanto tempo a tarefa roda.
pub const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);
/// Cada feed é lido no máximo uma vez neste intervalo.
pub const FEED_EVERY: time::Duration = time::Duration::minutes(30);
/// O mais que uma rodada busca de capas, em número e em tempo.
pub const MAX_COVERS: i64 = 40;
pub const COVER_TIME: Duration = Duration::from_secs(5 * 60);
/// Só a matéria do mercado publicada há menos que isto ganha capa: a lista dele é do
/// dia. A que cita um papel vale enquanto a capa dela ficaria guardada
/// ([`PAPER_COVER_KEEP_DAYS`]), porque o papel parado mostra matéria antiga.
const COVER_FRESH: time::Duration = time::Duration::days(3);
/// Quantos dias a capa fica guardada (a conta está em docs/agenda.md, "Capas"): a da
/// matéria que cita um papel da pessoa, até ela sair da janela das telas, porque o
/// papel parado mostra matéria antiga; a do mercado em geral, que é quase tudo o que
/// se guarda e só aparece no dia, poucos dias.
pub const PAPER_COVER_KEEP_DAYS: i64 = 30;
pub const MARKET_COVER_KEEP_DAYS: i64 = 5;
/// Quantas vezes se tenta a capa de uma matéria, e a espera entre as tentativas.
const COVER_TRIES: i16 = 3;
const COVER_RETRY: time::Duration = time::Duration::hours(2);
/// Quanto tempo uma réplica segura a vez de um feed e a das capas.
const FEED_LEASE: time::Duration = time::Duration::minutes(5);
const COVER_LEASE: time::Duration = time::Duration::minutes(15);
/// A linha de `news_sources` da rodada de capas.
const COVERS: &str = "covers";

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PortalsReport {
    /// Feeds lidos, contando os que não mudaram.
    pub feeds: usize,
    pub failed: usize,
    /// Matérias novas.
    pub articles: usize,
    pub covers: usize,
    /// Matérias cuja capa não veio nesta rodada.
    pub uncovered: usize,
}

/// Por que uma matéria ficou sem capa.
#[derive(Debug, thiserror::Error)]
enum CoverMiss {
    #[error("sem imagem")]
    None,
    #[error("{0}")]
    Web(#[from] WebError),
    #[error("{0}")]
    Image(#[from] CoverError),
    #[error("reducao interrompida")]
    Interrupted,
    #[error("{0}")]
    Store(#[from] StoreError),
}

impl CoverMiss {
    /// Não adianta tentar de novo.
    fn is_final(&self) -> bool {
        matches!(
            self,
            Self::None | Self::Image(_) | Self::Web(WebError::Refused(_))
        )
    }
}

pub struct PortalsService {
    store: Store,
    web: Arc<dyn PortalWeb>,
    portals: &'static [Portal],
}

impl PortalsService {
    pub fn new(store: Store, web: Arc<dyn PortalWeb>, portals: &'static [Portal]) -> Self {
        Self {
            store,
            web,
            portals,
        }
    }

    /// Uma rodada: os feeds vencidos, a ligação com as manchetes do agregador, as
    /// capas que faltam e a limpeza do que envelheceu.
    pub async fn round(&self, now: OffsetDateTime) -> PortalsReport {
        let mut report = PortalsReport::default();
        let wanted = match self.store.news_wanted().await {
            Ok(wanted) => wanted,
            Err(error) => {
                tracing::error!(error = %error, "papeis ilegiveis para os portais");
                return report;
            }
        };
        for portal in self.portals {
            for feed in portal.feeds {
                self.read_feed(portal, feed, &wanted, now, &mut report)
                    .await;
            }
        }
        if let Err(error) = self.store.link_news(self.portals, None).await {
            tracing::error!(error = %error, "manchetes nao ligadas aos portais");
        }
        let symbols: Vec<String> = wanted.into_iter().map(|paper| paper.symbol).collect();
        self.make_covers(&symbols, now, &mut report).await;
        let kept = |days| now - time::Duration::days(days);
        let pruned = self.store.prune_portals(
            &symbols,
            kept(KEEP_DAYS),
            kept(PAPER_COVER_KEEP_DAYS),
            kept(MARKET_COVER_KEEP_DAYS),
        );
        if let Err(error) = pruned.await {
            tracing::error!(error = %error, "materias velhas nao apagadas");
        }
        report
    }

    async fn claim(
        &self,
        source: &str,
        now: OffsetDateTime,
        every: time::Duration,
        lease: time::Duration,
    ) -> Option<Validators> {
        let claimed = self.store.claim_news_source(source, now, every, lease);
        claimed.await.unwrap_or_else(|error| {
            tracing::error!(error = %error, "reserva dos portais falhou");
            None
        })
    }

    async fn read_feed(
        &self,
        portal: &Portal,
        feed: &str,
        wanted: &[WantedPaper],
        now: OffsetDateTime,
        report: &mut PortalsReport,
    ) {
        let Some(known) = self.claim(feed, now, FEED_EVERY, FEED_LEASE).await else {
            return;
        };
        let done = match self.ingest(portal, feed, &known, wanted, now).await {
            Ok((articles, version)) => {
                report.feeds += 1;
                report.articles += articles;
                let version = version.as_ref();
                self.store.news_source_read(feed, now, version).await
            }
            Err(reason) => {
                report.failed += 1;
                tracing::warn!(portal = portal.id, reason, "portal indisponivel");
                self.store.news_source_failed(feed, now, &reason).await
            }
        };
        if let Err(error) = done {
            tracing::error!(error = %error, "leitura do portal nao registrada");
        }
    }

    /// Do feed para o banco: quantas matérias novas, e a versão do feed quando mudou.
    async fn ingest(
        &self,
        portal: &Portal,
        feed: &str,
        known: &Validators,
        wanted: &[WantedPaper],
        now: OffsetDateTime,
    ) -> Result<(usize, Option<Validators>), String> {
        let answer = self.web.feed(feed, known).await;
        let (text, version) = match answer.map_err(|error| error.to_string())? {
            FeedAnswer::NotModified => return Ok((0, None)),
            FeedAnswer::Body(text, version) => (text, version),
        };
        let items = parse_items(&text, Portal::ZONE)?;
        let cited: Vec<String> = items
            .iter()
            .flat_map(|item| tickers(&item.title))
            .map(str::to_owned)
            .collect();
        let saved = async {
            let papers = self.store.screened_symbols(&cited).await?;
            let articles: Vec<NewArticle> = items
                .into_iter()
                .filter_map(|item| article(portal, item, wanted, |s| papers.contains(s), now))
                .collect();
            self.store.save_articles(portal, &articles, now).await
        };
        let saved = saved.await.map_err(|error| error.to_string())?;
        Ok((saved, Some(version)))
    }

    async fn make_covers(
        &self,
        symbols: &[String],
        now: OffsetDateTime,
        report: &mut PortalsReport,
    ) {
        let turn = self.claim(COVERS, now, time::Duration::ZERO, COVER_LEASE);
        if turn.await.is_none() {
            return;
        }
        let papers = now - time::Duration::days(PAPER_COVER_KEEP_DAYS);
        let since = (papers, now - COVER_FRESH);
        let waiting = self
            .store
            .waiting_covers(symbols, since, now, COVER_RETRY, MAX_COVERS)
            .await
            .unwrap_or_else(|error| {
                tracing::error!(error = %error, "materias sem capa ilegiveis");
                Vec::new()
            });
        let deadline = Instant::now() + COVER_TIME;
        for article in &waiting {
            if Instant::now() >= deadline {
                break;
            }
            match self.make_cover(article, now).await {
                Ok(()) => report.covers += 1,
                Err(miss) => {
                    report.uncovered += 1;
                    self.record_miss(article, &miss, now).await;
                }
            }
        }
        if let Err(error) = self.store.news_source_released(COVERS).await {
            tracing::error!(error = %error, "vez das capas nao devolvida");
        }
    }

    async fn record_miss(&self, article: &WaitingCover, miss: &CoverMiss, now: OffsetDateTime) {
        tracing::debug!(portal = %article.portal, reason = %miss, "materia sem capa");
        let last = miss.is_final();
        let recorded = self
            .store
            .cover_failed(article.id, now, last, COVER_TRIES)
            .await;
        if let Err(error) = recorded {
            tracing::error!(error = %error, "falha da capa nao registrada");
        }
    }

    /// A capa de uma matéria: a imagem que o feed declarou e, sem ela ou se ela não
    /// serve, a que a página declara.
    async fn make_cover(
        &self,
        article: &WaitingCover,
        now: OffsetDateTime,
    ) -> Result<(), CoverMiss> {
        let portal = self.portals.iter().find(|p| p.id == article.portal);
        let portal = portal.ok_or(CoverMiss::None)?;
        let from_feed = article
            .image_url
            .as_deref()
            .filter(|_| portal.cover != CoverSource::Page);
        let miss = match from_feed {
            Some(image) => match self.use_image(portal, article, image, now).await {
                Err(miss) if miss.is_final() => miss,
                done => return done,
            },
            None => CoverMiss::None,
        };
        if portal.cover == CoverSource::FeedOnly {
            return Err(miss);
        }
        let image = self.web.page_image(&article.url, portal.domain).await?;
        let image = image.ok_or(CoverMiss::None)?;
        self.use_image(portal, article, &image, now).await
    }

    /// Reduz a imagem e a liga à matéria; a foto que outra matéria já usa não é
    /// buscada de novo.
    async fn use_image(
        &self,
        portal: &Portal,
        article: &WaitingCover,
        image: &str,
        now: OffsetDateTime,
    ) -> Result<(), CoverMiss> {
        if portal.placeholders.iter().any(|part| image.contains(part)) {
            return Err(CoverMiss::None);
        }
        if self.store.reuse_cover(article.id, image, now).await? {
            return Ok(());
        }
        let bytes = self.web.image(&portal.smaller_image(image)).await?;
        let cover = reduce(bytes).await?;
        self.store
            .save_cover(article.id, image, &cover, now)
            .await?;
        Ok(())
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
                    feeds = report.feeds,
                    failed = report.failed,
                    articles = report.articles,
                    covers = report.covers,
                    uncovered = report.uncovered,
                    "portais conferidos"
                );
            }
        })
    }
}

/// Decodificar e reduzir ocupa o processador: sai das tarefas de rede.
async fn reduce(bytes: Vec<u8>) -> Result<Cover, CoverMiss> {
    let cover = tokio::task::spawn_blocking(move || cover_of(bytes)).await;
    Ok(cover.map_err(|_| CoverMiss::Interrupted)??)
}

/// A matéria como se guarda, ou `None` se nenhuma lista a mostraria. `has_page`: o
/// código tem página do ativo.
fn article(
    portal: &Portal,
    item: PortalItem,
    wanted: &[WantedPaper],
    has_page: impl Fn(&str) -> bool,
    now: OffsetDateTime,
) -> Option<NewArticle> {
    let market = is_market(&Story {
        url: &item.url,
        title: &item.title,
        categories: &item.categories,
        beat: portal.beat,
    });
    let mut symbols: Vec<String> = tickers(&item.title)
        .filter(|symbol| has_page(symbol))
        .map(str::to_owned)
        .collect();
    symbols.extend(
        wanted
            .iter()
            .filter(|paper| mentions(&item.title, &paper.symbol, &paper.names))
            .map(|paper| paper.symbol.clone()),
    );
    symbols.sort();
    symbols.dedup();
    let kept = now - time::Duration::days(KEEP_DAYS);
    if (!market && symbols.is_empty()) || item.published_at < kept {
        return None;
    }
    Some(NewArticle {
        title_key: fold(&item.title),
        url: item.url,
        title: item.title,
        // O relógio do portal adiantado não põe a matéria no futuro.
        published_at: item.published_at.min(now),
        market,
        image_url: item.image,
        symbols,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::news_portals::PORTALS;
    use time::macros::datetime;

    #[test]
    fn only_what_some_list_shows_is_kept() {
        let now = datetime!(2026-12-28 12:00 UTC);
        let general = PORTALS
            .iter()
            .find(|p| p.beat == crate::domain::news_portals::Beat::General)
            .unwrap();
        let wanted = [WantedPaper {
            symbol: "FORT3".to_owned(),
            names: vec!["fabrica forte".to_owned()],
        }];
        let read = |title: &str, published_at| {
            let item = PortalItem {
                url: "https://portal.example/noticias/a".to_owned(),
                title: title.to_owned(),
                published_at,
                categories: Vec::new(),
                image: None,
            };
            article(general, item, &wanted, |s| s == "BETA3", now)
        };
        let symbols = |title: &str| read(title, now).map(|a| (a.market, a.symbols));
        let papers = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(symbols("Presidente viaja"), None);
        assert_eq!(symbols("Dólar sobe"), Some((true, papers(&[]))));
        // O nome de quem alguém tem basta, mesmo fora do mercado.
        assert_eq!(
            symbols("Fábrica Forte patrocina time"),
            Some((false, papers(&["FORT3"])))
        );
        // GAMA11 não tem página nem é de alguém; FORT3 aparece uma vez só.
        assert_eq!(
            symbols("Fábrica Forte (FORT3), BETA3 e GAMA11 sobem"),
            Some((true, papers(&["BETA3", "FORT3"])))
        );
        let ahead = read("Dólar sobe", now + time::Duration::hours(3)).unwrap();
        assert_eq!(ahead.published_at, now);
        assert_eq!(read("Dólar sobe", now - time::Duration::days(46)), None);
    }
}
