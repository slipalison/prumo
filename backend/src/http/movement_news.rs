//! `GET /api/v1/market/assets/{symbol}/movement/news`: o que saiu perto de um
//! pregão, do papel ou do setor dele, em duas listas que não se misturam: as
//! manchetes (`crate::news`) e os comunicados (CVM ou Fundos.NET, `crate::agenda`).
//! Só a data liga as duas ao dia: nada aqui diz por que o preço se mexeu.
//!
//! A rota só lê o banco. O que falta é pedido às tarefas, e a resposta diz que a
//! busca está em andamento (`searching`): a tela pede de novo. O contrato está em
//! `docs/api.md`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use time::macros::offset;
use time::{Date, Duration, OffsetDateTime};

use super::market::valid_symbol;
use super::news::{merged, NewsItemDto};
use super::{ApiPath, ApiQuery, AppState, CurrentUser};
use crate::agenda::cvm::CompanyDocument;
use crate::agenda::{AgendaService, FUND_PACE};
use crate::domain::agenda::disclosure::{disclosure, Disclosure};
use crate::domain::agenda::{Document, DocumentCategory};
use crate::domain::around_session::{last_month, near, sessions_from, Days};
use crate::domain::income::today_in_brazil;
use crate::domain::income_auto::trading_session;
use crate::domain::last_fetch::{standing, LastFetch, Standing};
use crate::domain::market::{ScreenRow, Universe};
use crate::domain::news::KEEP_DAYS;
use crate::domain::returns::session_on_or_before;
use crate::error::{ApiError, ApiResult};
use crate::news::{NewsService, PACE};
use crate::store::agenda::DocumentOwner;
use crate::store::news::SectorPaper;
use crate::store::{Store, StoreError};

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// Os papéis do setor consultados nas manchetes (e nos documentos de fundos), os
/// mais negociados: cada um é um pedido à fonte.
const PEERS: usize = 5;
/// O mais que cada lista devolve, das mais novas: umas quatro vezes o maior caso
/// medido.
const MAX_ITEMS: u32 = 300;
/// As categorias de um setor inteiro: só o que costuma mexer com o preço.
const SECTOR_CATEGORIES: [DocumentCategory; 2] =
    [DocumentCategory::MaterialFact, DocumentCategory::Results];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewsScope {
    #[default]
    Asset,
    Sector,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum NewsWindow {
    /// Da véspera a três pregões depois.
    #[default]
    #[serde(rename = "near")]
    Near,
    /// Os últimos 30 dias, até hoje.
    #[serde(rename = "30d")]
    Month,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovementNewsQuery {
    /// O pregão da leitura; sem ele, o último da tabela do mercado.
    #[serde(default, with = "iso_date::option")]
    pub session: Option<Date>,
    #[serde(default)]
    pub scope: NewsScope,
    #[serde(default)]
    pub window: NewsWindow,
}

/// Em que pé está uma lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ListStatus {
    Ready,
    /// A busca foi pedida: a lista traz o que já há, e vale pedir de novo.
    Searching,
    Failed,
    /// A companhia não está no cadastro da CVM, ou o fundo sem CNPJ conhecido.
    NotLinked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DocumentsSource {
    #[serde(rename = "cvm")]
    Cvm,
    #[serde(rename = "fundosnet")]
    FundosNet,
}

#[derive(Debug, Serialize)]
pub struct HeadlineDto {
    #[serde(flatten)]
    pub item: NewsItemDto,
    /// A quantos pregões do dia saiu: −1 na véspera, 0 no dia.
    pub sessions_from: i32,
}

#[derive(Debug, Serialize)]
pub struct HeadlinesDto {
    pub status: ListStatus,
    /// O Prumo guarda manchetes por 45 dias: antes deste dia não há mais.
    #[serde(with = "iso_date")]
    pub kept_since: Date,
    /// A busca mais velha entre os papéis; `null` se nenhum foi buscado ainda.
    #[serde(with = "time::serde::rfc3339::option")]
    pub checked_at: Option<OffsetDateTime>,
    /// Os papéis do setor consultados, do mais negociado para o menos; vazio nas
    /// do próprio papel.
    pub peers: Vec<String>,
    pub items: Vec<HeadlineDto>,
}

#[derive(Debug, Serialize)]
pub struct DocumentItemDto {
    #[serde(with = "iso_date")]
    pub date: Date,
    pub sessions_from: i32,
    #[serde(rename = "type")]
    pub kind: DocumentCategory,
    /// O tipo que a fonte escreve; `null` quando a categoria não tem.
    pub title: Option<String>,
    pub subject: Option<String>,
    pub symbol: String,
    pub issuer: String,
    pub url: Option<String>,
    /// A resposta a um pedido de esclarecimento da B3 ou da CVM: consequência do
    /// movimento, não o que veio antes dele.
    pub is_clarification: bool,
}

#[derive(Debug, Serialize)]
pub struct DocumentsDto {
    pub status: ListStatus,
    pub source: DocumentsSource,
    /// Até que dia, inteiro, a fonte foi lida: depois dele não se sabe.
    #[serde(with = "iso_date::option")]
    pub published_through: Option<Date>,
    pub items: Vec<DocumentItemDto>,
}

#[derive(Debug, Serialize)]
pub struct MovementNewsDto {
    #[serde(with = "iso_date")]
    pub from: Date,
    #[serde(with = "iso_date")]
    pub to: Date,
    pub headlines: HeadlinesDto,
    pub documents: DocumentsDto,
}

/// De onde a resposta lê e a quem pede o que falta.
pub(crate) struct Sources<'a> {
    pub store: &'a Store,
    pub news: &'a NewsService,
    pub agenda: &'a AgendaService,
}

/// O pedido, já conferido.
struct Request {
    session: Date,
    days: Days,
    scope: NewsScope,
    window: NewsWindow,
    now: OffsetDateTime,
}

impl Request {
    /// A chave da ordem: perto do dia, do mais perto para o mais longe; nos 30
    /// dias, do mais novo para o mais velho. No mesmo dia decide `rest`.
    fn order<T: Ord>(&self, date: Date, rest: T) -> (u32, Reverse<Date>, T) {
        let distance = match self.window {
            NewsWindow::Near => sessions_from(self.session, date).unsigned_abs(),
            NewsWindow::Month => 0,
        };
        (distance, Reverse(date), rest)
    }
}

/// Os papéis de quem as listas falam, do mais negociado para o menos.
struct Papers {
    universe: Universe,
    list: Vec<SectorPaper>,
}

impl Papers {
    /// Os que custam um pedido à fonte cada um.
    fn asked(&self) -> &[SectorPaper] {
        &self.list[..self.list.len().min(PEERS)]
    }
}

pub async fn show(
    State(state): State<AppState>,
    _user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
    ApiQuery(query): ApiQuery<MovementNewsQuery>,
) -> ApiResult<Json<MovementNewsDto>> {
    let sources = Sources {
        store: &state.store,
        news: &state.news,
        agenda: &state.agenda,
    };
    movement_news_dto(&sources, &symbol, &query, OffsetDateTime::now_utc())
        .await
        .map(Json)
}

/// As notícias e os comunicados perto de um pregão, para a tela e para o
/// assistente. `404` para papel fora da tabela do mercado (ação, unit e FII).
pub(crate) async fn movement_news_dto(
    sources: &Sources<'_>,
    symbol: &str,
    query: &MovementNewsQuery,
    now: OffsetDateTime,
) -> ApiResult<MovementNewsDto> {
    let symbol = valid_symbol(symbol)?;
    let row = sources
        .store
        .market_screen_rows(std::slice::from_ref(&symbol))
        .await?
        .remove(&symbol)
        .ok_or_else(ApiError::not_found)?;
    let today = today_in_brazil(now);
    let session = requested_session(sources.store, query.session, today).await?;
    let request = Request {
        session,
        days: match query.window {
            NewsWindow::Near => near(session),
            NewsWindow::Month => last_month(today),
        },
        scope: query.scope,
        window: query.window,
        now,
    };
    let papers = papers(sources.store, &row, query.scope).await?;
    Ok(MovementNewsDto {
        from: request.days.from,
        to: request.days.to,
        headlines: headlines(sources, &papers, &request).await?,
        documents: documents(sources, &papers, &request).await?,
    })
}

/// O pregão pedido, ou o último da tabela do mercado. Antes do ano passado nada
/// está guardado.
async fn requested_session(store: &Store, session: Option<Date>, today: Date) -> ApiResult<Date> {
    let Some(session) = session else {
        let run = store.market_screen_run().await?;
        return Ok(run.session.unwrap_or_else(|| session_on_or_before(today)));
    };
    let kept = (today.year() - 1..=today.year()).contains(&session.year());
    if !kept || session > today || !trading_session(session) {
        return Err(ApiError::validation(
            "session precisa ser um pregão da B3, do ano passado até hoje.",
        ));
    }
    Ok(session)
}

async fn papers(store: &Store, row: &ScreenRow, scope: NewsScope) -> Result<Papers, StoreError> {
    let universe = row.kind.universe();
    let list = match (scope, &row.sector) {
        (NewsScope::Asset, _) => vec![SectorPaper {
            symbol: row.symbol.clone(),
            issuer: row.issuer.clone(),
            name: row.name.clone(),
        }],
        (NewsScope::Sector, Some(sector)) => {
            store.sector_papers(sector, universe, &row.issuer).await?
        }
        (NewsScope::Sector, None) => Vec::new(),
    };
    Ok(Papers { universe, list })
}

/// A meia-noite de Brasília em que `date` começa.
fn start_of(date: Date) -> OffsetDateTime {
    date.midnight().assume_offset(offset!(-3))
}

async fn headlines(
    sources: &Sources<'_>,
    papers: &Papers,
    request: &Request,
) -> Result<HeadlinesDto, StoreError> {
    let kept_since = today_in_brazil(request.now).saturating_sub(Duration::days(KEEP_DAYS));
    let papers = papers.asked();
    let symbols: Vec<String> = papers.iter().map(|p| p.symbol.clone()).collect();
    let fetches = sources.store.news_fetches(&symbols).await?;
    // Do que já saiu do prazo de guarda a fonte não traz mais nada.
    let expired = request.days.to < kept_since;
    let can_search = sources.news.can_search(request.now);
    let mut marks = Vec::with_capacity(papers.len());
    for paper in papers {
        let mark = match standing(fetches.get(&paper.symbol), PACE, request.now) {
            _ if expired => ListStatus::Ready,
            Standing::Fresh => ListStatus::Ready,
            Standing::Due if can_search => {
                sources.news.ask(&paper.symbol, &paper.name);
                ListStatus::Searching
            }
            Standing::Due | Standing::Waiting => ListStatus::Failed,
        };
        marks.push(mark);
    }
    let status = overall(&marks);
    // Buscado pela metade: a tela diz de quais papéis é a lista.
    let read: Vec<String> = symbols
        .iter()
        .zip(&marks)
        .filter(|(_, mark)| status != ListStatus::Ready || **mark == ListStatus::Ready)
        .map(|(symbol, _)| symbol.clone())
        .collect();
    let rows = sources
        .store
        .newest_headlines(
            &symbols,
            start_of(request.days.first),
            Some(start_of(request.days.to.saturating_add(Duration::DAY))),
            i64::from(MAX_ITEMS),
        )
        .await?;
    let mut items: Vec<HeadlineDto> = merged(&rows)
        .into_iter()
        .map(|item| HeadlineDto {
            sessions_from: sessions_from(request.session, today_in_brazil(item.published_at)),
            item,
        })
        .collect();
    items.sort_by_key(|h| {
        let published = h.item.published_at;
        request.order(today_in_brazil(published), Reverse(published))
    });
    Ok(HeadlinesDto {
        status,
        kept_since,
        checked_at: read
            .iter()
            .filter_map(|symbol| fetches.get(symbol)?.fetched_at)
            .min(),
        peers: match request.scope {
            NewsScope::Asset => Vec::new(),
            NewsScope::Sector => read,
        },
        items,
    })
}

/// O estado de uma lista que junta várias buscas: enquanto uma está em andamento,
/// a lista está; falha é nenhuma ter dado certo.
fn overall(marks: &[ListStatus]) -> ListStatus {
    if marks.contains(&ListStatus::Searching) {
        ListStatus::Searching
    } else if marks.is_empty() || marks.contains(&ListStatus::Ready) {
        ListStatus::Ready
    } else {
        ListStatus::Failed
    }
}

/// Os comunicados lidos da fonte, antes de virar a lista: cada um com o lugar do
/// papel dele em [`Papers::list`].
struct Found {
    status: ListStatus,
    source: DocumentsSource,
    published_through: Option<Date>,
    documents: Vec<(usize, Document)>,
}

impl Found {
    fn nothing(status: ListStatus, source: DocumentsSource) -> Self {
        Self {
            status,
            source,
            published_through: None,
            documents: Vec::new(),
        }
    }
}

async fn documents(
    sources: &Sources<'_>,
    papers: &Papers,
    request: &Request,
) -> Result<DocumentsDto, StoreError> {
    let found = match papers.universe {
        Universe::Stocks => company_documents(sources.store, papers, request).await?,
        Universe::Funds => fund_documents(sources, papers, request).await?,
    };
    let mut listed: Vec<(usize, Document)> = found
        .documents
        .into_iter()
        .filter(|(_, document)| listed(document, request.scope))
        .collect();
    listed.sort_by_key(|(rank, d)| request.order(d.delivered_on, *rank));
    let items = listed
        .into_iter()
        .filter_map(|(rank, document)| {
            let paper = papers.list.get(rank)?;
            Some(DocumentItemDto {
                date: document.delivered_on,
                sessions_from: sessions_from(request.session, document.delivered_on),
                kind: document.category,
                is_clarification: disclosure(&document) == Disclosure::Clarification,
                title: document.title,
                subject: document.subject,
                symbol: paper.symbol.clone(),
                issuer: paper.name.clone(),
                url: document.url,
            })
        })
        .collect();
    Ok(DocumentsDto {
        status: found.status,
        source: found.source,
        published_through: found.published_through,
        items,
    })
}

/// Se o documento entra na lista. Do resultado, só a entrega: a reapresentação e
/// a versão em inglês repetem o que já saiu. O relatório gerencial do fundo não é
/// comunicado. No setor, só fato relevante e resultado.
fn listed(document: &Document, scope: NewsScope) -> bool {
    match document.category {
        DocumentCategory::Results => disclosure(document) == Disclosure::Results,
        DocumentCategory::MaterialFact => true,
        DocumentCategory::MarketNotice
        | DocumentCategory::ShareholderNotice
        | DocumentCategory::Meeting => scope == NewsScope::Asset,
        DocumentCategory::ManagementReport => false,
    }
}

/// Os documentos das companhias, da CVM: já estão no banco para toda a bolsa.
async fn company_documents(
    store: &Store,
    papers: &Papers,
    request: &Request,
) -> Result<Found, StoreError> {
    let issuers: Vec<String> = papers.list.iter().map(|p| p.issuer.clone()).collect();
    let known = store.issuer_codes(&issuers).await?;
    let ranks: BTreeMap<i32, usize> = issuers
        .iter()
        .enumerate()
        .filter_map(|(rank, issuer)| Some((known.get(issuer)?.cvm_code?, rank)))
        .collect();
    let codes: Vec<i32> = ranks.keys().copied().collect();
    if codes.is_empty() {
        return Ok(Found::nothing(ListStatus::NotLinked, DocumentsSource::Cvm));
    }
    let published_through = store.companies_documents_until(&codes).await?;
    let (first, to) = (request.days.first, request.days.to);
    let documents: Vec<CompanyDocument> = match request.scope {
        NewsScope::Asset => store.company_documents(codes[0], first, to).await?,
        NewsScope::Sector => {
            store
                .sector_documents(&codes, &SECTOR_CATEGORIES, first, to, MAX_ITEMS)
                .await?
        }
    };
    Ok(Found {
        // Sem a data, o arquivo da CVM ainda não foi lido para ela: uma lista vazia
        // diria que nada saiu.
        status: match published_through {
            Some(_) => ListStatus::Ready,
            None => ListStatus::Failed,
        },
        source: DocumentsSource::Cvm,
        published_through,
        documents: documents
            .into_iter()
            .filter_map(|d| Some((*ranks.get(&d.cvm_code)?, d.document)))
            .collect(),
    })
}

/// Os documentos dos fundos, do Fundos.NET: os que faltam são pedidos à tarefa, no
/// máximo uma vez por dia por fundo. No setor, os dos mais negociados.
async fn fund_documents(
    sources: &Sources<'_>,
    papers: &Papers,
    request: &Request,
) -> Result<Found, StoreError> {
    let issuers: Vec<String> = papers.asked().iter().map(|p| p.issuer.clone()).collect();
    let cnpjs = sources.store.agenda_fund_cnpjs(&issuers).await?;
    let funds: Vec<(usize, &String, &String)> = issuers
        .iter()
        .enumerate()
        .filter_map(|(rank, issuer)| Some((rank, issuer, cnpjs.get(issuer)?)))
        .collect();
    let source = DocumentsSource::FundosNet;
    if funds.is_empty() {
        return Ok(Found::nothing(ListStatus::NotLinked, source));
    }
    let wanted: Vec<String> = funds.iter().map(|(_, _, cnpj)| (*cnpj).clone()).collect();
    let fetches = sources.store.fund_document_fetches(&wanted).await?;
    let marks: Vec<ListStatus> = funds
        .iter()
        .map(|(_, issuer, cnpj)| fund_mark(sources.agenda, issuer, fetches.get(*cnpj), request.now))
        .collect();
    let documents = sources
        .store
        .agenda_documents(&[], &wanted, request.days.first, request.days.to)
        .await?;
    let ranks: HashMap<&String, usize> =
        funds.iter().map(|(rank, _, cnpj)| (*cnpj, *rank)).collect();
    Ok(Found {
        status: overall(&marks),
        source,
        // O dia da busca ainda não tinha acabado: o último inteiro é o anterior.
        published_through: fetches
            .values()
            .filter_map(|f| today_in_brazil(f.fetched_at?).previous_day())
            .min(),
        documents: documents
            .into_iter()
            .filter_map(|(owner, document)| match owner {
                DocumentOwner::Fund(cnpj) => Some((*ranks.get(&cnpj)?, document)),
                DocumentOwner::Company(_) => None,
            })
            .collect(),
    })
}

/// Pede à tarefa os documentos do fundo, se é hora, e diz em que pé ele está. O já
/// lido uma vez serve enquanto a busca do dia não chega: a data diz até onde vai.
fn fund_mark(
    agenda: &AgendaService,
    issuer: &str,
    fetch: Option<&LastFetch>,
    now: OffsetDateTime,
) -> ListStatus {
    let due = standing(fetch, FUND_PACE, now) == Standing::Due && agenda.searches_funds();
    if due {
        agenda.ask_fund(issuer);
    }
    if fetch.is_some_and(|f| f.fetched_at.is_some()) {
        ListStatus::Ready
    } else if due {
        ListStatus::Searching
    } else {
        ListStatus::Failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::agenda::DocumentSource;
    use time::macros::date;

    fn document(category: DocumentCategory, subject: &str, version: i32) -> Document {
        Document {
            source: DocumentSource::CvmIpe,
            category,
            title: None,
            subject: Some(subject.to_owned()),
            reference_date: None,
            delivered_on: date!(2026 - 12 - 22),
            version,
            url: None,
            filing: None,
        }
    }

    #[test]
    fn a_list_of_several_searches_has_one_status() {
        use ListStatus::{Failed, Ready, Searching};
        for (marks, expected) in [
            (vec![], Ready),
            (vec![Ready, Ready], Ready),
            (vec![Ready, Failed], Ready),
            (vec![Ready, Searching, Failed], Searching),
            (vec![Failed, Failed], Failed),
        ] {
            assert_eq!(overall(&marks), expected, "{marks:?}");
        }
    }

    #[test]
    fn the_sector_lists_only_facts_and_results() {
        use DocumentCategory::{
            ManagementReport, MarketNotice, MaterialFact, Meeting, Results, ShareholderNotice,
        };
        for (category, asset, sector) in [
            (MaterialFact, true, true),
            (Results, true, true),
            (MarketNotice, true, false),
            (ShareholderNotice, true, false),
            (Meeting, true, false),
            (ManagementReport, false, false),
        ] {
            let document = document(category, "Assunto", 1);
            assert_eq!(listed(&document, NewsScope::Asset), asset, "{category:?}");
            assert_eq!(listed(&document, NewsScope::Sector), sector, "{category:?}");
        }
        // O resultado repetido (em inglês ou reapresentado) não é outra entrega.
        assert!(!listed(
            &document(Results, "Release em inglês", 1),
            NewsScope::Asset
        ));
        assert!(!listed(&document(Results, "Release", 2), NewsScope::Asset));
    }

    #[test]
    fn near_the_day_the_closest_comes_first_and_in_the_month_the_newest() {
        let dates = [
            date!(2026 - 12 - 21),
            date!(2026 - 12 - 22),
            date!(2026 - 12 - 23),
            date!(2026 - 12 - 28),
        ];
        let sorted = |window: NewsWindow| {
            let request = Request {
                session: date!(2026 - 12 - 22),
                days: near(date!(2026 - 12 - 22)),
                scope: NewsScope::Asset,
                window,
                now: OffsetDateTime::UNIX_EPOCH,
            };
            let mut list = dates.to_vec();
            list.sort_by_key(|d| request.order(*d, 0));
            list.iter().map(|d| d.day()).collect::<Vec<_>>()
        };
        assert_eq!(sorted(NewsWindow::Near), [22, 23, 21, 28]);
        assert_eq!(sorted(NewsWindow::Month), [28, 23, 22, 21]);
    }
}
