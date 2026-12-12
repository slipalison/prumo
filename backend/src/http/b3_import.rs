//! `POST /api/v1/imports/b3/preview` e `POST /api/v1/imports/b3/commit`: lê as
//! planilhas da Área do Investidor da B3, confronta com a carteira e mostra o
//! plano (prévia) ou grava o plano (commit).
//!
//! **Sem estado entre as duas chamadas.** A prévia não guarda nada: nem os
//! arquivos, nem o plano. Para gravar, a tela reenvia os mesmos arquivos, as
//! decisões da pessoa e o `digest` do plano que ela conferiu; o servidor relê
//! tudo, refaz o plano dentro da transação e só grava se o `digest` for o
//! mesmo (senão, `409 preview_stale`). Assim nenhum arquivo nem plano fica em
//! disco, em banco ou em memória entre um pedido e outro.
//!
//! **Várias carteiras.** O extrato é do CPF inteiro; cada corretora (coluna
//! "Instituição") vai para uma carteira (`domain::b3_institutions`): uma
//! carteira só leva tudo; senão vale a escolha da tela, depois a ligação
//! gravada, e a corretora sem nenhuma das duas fica por escolher (trava a
//! gravação). Cada carteira tem o próprio plano; o `digest` do envio junta os
//! planos e os destinos (com só a carteira da rota, é o `digest` do plano
//! dela, como sempre foi). A rota é de uma carteira (`all` é 422): é ela que
//! a tela sugere para a corretora nova e o `plan` da resposta é o dela.
//!
//! **Da tela ou do assistente.** A prévia e a gravação são as mesmas para a
//! tela (multipart, `.xlsx`) e para o assistente pelo MCP
//! (`preview_b3_import` e `commit_b3_import`, em `mcp::imports`): o assistente
//! manda os `.xlsx` em base64 ou as linhas transcritas da planilha (os mesmos
//! cabeçalhos), e as duas formas viram as mesmas abas ([`Source`]) antes da
//! leitura, da detecção do tipo e do plano. Pelo assistente, a gravação entra
//! no histórico e se desfaz (`store::assistant_changes::imports`).
//!
//! Os arquivos são sensíveis. Eles ficam na memória do pedido, nunca vão para
//! disco, e nada do conteúdo (nem nome de ativo, nem quantidade) vai para o log
//! nem para mensagem de erro. O log desta rota diz no máximo "falhou".

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::multipart::{Multipart, MultipartError, MultipartRejection};
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::dto::{decimal, optional_decimal};
use super::portfolios::WritablePortfolio;
use super::{ApiJson, AppState, CurrentUser};
use crate::b3_xlsx;
use crate::domain::asset_class::AssetClass;
use crate::domain::b3_import::{
    build_preview, read_file, FileOutcome, FileStatus, Preview, PreviewSummary, RawSheet,
};
use crate::domain::b3_institutions::{
    self, combined_digest, institution_key, Institution, Route, RouteSource,
};
use crate::domain::b3_plan::{
    self, AssetAction, AssetDecision, Book, Decisions, LineState, OpeningChoice, Plan, PlanSummary,
};
use crate::domain::portfolio::PortfolioId;
use crate::error::{ApiError, ApiResult};
use crate::fundamentals::FundamentalsService;
use crate::icons::IconService;
use crate::income::IncomeService;
use crate::service::QuoteService;
use crate::store::assistant_changes::NewChange;
use crate::store::{Applied, InstitutionLink, Store};

/// Teto do corpo destas rotas (todos os arquivos juntos). O resto da API fica
/// no teto de 64 KiB de `http/mod.rs`.
pub const MAX_BODY: usize = 10 * 1024 * 1024;
/// Arquivos por envio: os três extratos e os proventos, com folga.
pub const MAX_FILES: usize = 10;
const MAX_NAME_CHARS: usize = 120;
/// Teto da parte `decisions` (JSON) do envio.
pub const MAX_DECISIONS_BYTES: usize = 256 * 1024;

/// Teto de quantidade e preço numa decisão (10^15), como no resto da API.
fn max_number() -> Decimal {
    Decimal::new(1_000_000_000_000_000, 0)
}

/// As rotas, já com o teto de corpo próprio. Quem monta o roteador as junta
/// **depois** do teto geral, para o de 64 KiB não valer aqui.
pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/imports/b3/preview", post(preview))
        .route("/imports/b3/commit", post(commit))
        .layer(DefaultBodyLimit::max(MAX_BODY))
}

fn too_large() -> ApiError {
    ApiError {
        status: StatusCode::PAYLOAD_TOO_LARGE,
        code: "payload_too_large",
        title: "Envio grande demais",
        detail: format!(
            "Os arquivos juntos passam de {} MiB. Envie menos arquivos ou um periodo menor.",
            MAX_BODY / (1024 * 1024)
        ),
        extensions: Vec::new(),
    }
}

/// 409: o plano refeito agora não é o que a pessoa conferiu.
fn preview_stale() -> ApiError {
    ApiError {
        status: StatusCode::CONFLICT,
        code: "preview_stale",
        title: "A previa mudou",
        detail: "A carteira ou as planilhas mudaram desde a previa. Confira a previa de novo antes de importar.".to_owned(),
        extensions: Vec::new(),
    }
}

/// 422: ainda há conflito, classe ou carteira por escolher. Só contagens, sem
/// conteúdo.
fn import_blocked(summary: &PlanSummary, needs_portfolio: usize) -> ApiError {
    ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        code: "import_blocked",
        title: "Importacao travada",
        detail: format!(
            "Resolva antes de importar: {} ativo(s) com conflito, {} com a classe por confirmar e {} corretora(s) sem carteira.",
            summary.conflicts, summary.needs_confirmation, needs_portfolio
        ),
        extensions: Vec::new(),
    }
}

/// O erro do multipart vira 413 (corpo acima do teto) ou 422. O texto do erro
/// original não é repassado.
fn multipart_error(error: &MultipartError) -> ApiError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        too_large()
    } else {
        ApiError::validation("O envio nao esta no formato multipart esperado.")
    }
}

/// Só o último trecho do caminho, cortado: o navegador às vezes manda o
/// caminho inteiro.
pub(crate) fn display_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    let name: String = last.chars().take(MAX_NAME_CHARS).collect();
    if name.is_empty() {
        "planilha.xlsx".to_owned()
    } else {
        name
    }
}

// ------------------------------------------------------------- decisões --

/// A parte `decisions` do envio (JSON).
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionsRequest {
    /// O `plan.digest` da prévia conferida. Obrigatório no commit.
    #[serde(default)]
    pub digest: Option<String>,
    /// As decisões por ativo, para todas as carteiras.
    #[serde(default)]
    pub assets: BTreeMap<String, AssetDecisionRequest>,
    /// As decisões de uma carteira (por id), por cima das de `assets`: o
    /// saldo inicial do mesmo papel em duas carteiras é de cada uma.
    #[serde(default)]
    pub portfolios: BTreeMap<Uuid, PortfolioDecisionsRequest>,
    /// A carteira de cada corretora, pela chave da prévia
    /// (`institutions[].key`).
    #[serde(default)]
    pub institutions: BTreeMap<String, InstitutionChoiceRequest>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortfolioDecisionsRequest {
    #[serde(default)]
    pub assets: BTreeMap<String, AssetDecisionRequest>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstitutionChoiceRequest {
    pub portfolio_id: Uuid,
    /// Gravar a escolha como ligação (na gravação, junto com a importação).
    #[serde(default)]
    pub remember: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetDecisionRequest {
    #[serde(default)]
    pub asset_class: Option<AssetClass>,
    #[serde(default)]
    pub skip: bool,
    #[serde(default)]
    pub opening: Option<OpeningRequest>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningRequest {
    #[serde(deserialize_with = "decimal")]
    pub quantity: Decimal,
    #[serde(default, deserialize_with = "optional_decimal")]
    pub unit_price: Option<Decimal>,
}

/// As decisões que valem numa carteira: as gerais e, por cima, as dela.
fn decisions_for(request: &DecisionsRequest, portfolio: PortfolioId) -> ApiResult<Decisions> {
    let mut decisions = asset_decisions(&request.assets)?;
    if let Some(own) = request.portfolios.get(&portfolio.as_uuid()) {
        decisions
            .assets
            .extend(asset_decisions(&own.assets)?.assets);
    }
    Ok(decisions)
}

fn asset_decisions(requests: &BTreeMap<String, AssetDecisionRequest>) -> ApiResult<Decisions> {
    let mut assets = BTreeMap::new();
    for (key, decision) in requests {
        let opening = match &decision.opening {
            Some(opening) => {
                let price_ok = opening
                    .unit_price
                    .is_none_or(|p| p >= Decimal::ZERO && p <= max_number());
                if opening.quantity < Decimal::ZERO || opening.quantity > max_number() || !price_ok
                {
                    return Err(ApiError::validation(
                        "O saldo inicial vai de 0 a 10^15, e o preco medio tambem.",
                    ));
                }
                Some(OpeningChoice {
                    quantity: opening.quantity,
                    unit_price: opening.unit_price,
                })
            }
            None => None,
        };
        assets.insert(
            key.clone(),
            AssetDecision {
                asset_class: decision.asset_class,
                skip: decision.skip,
                opening,
            },
        );
    }
    Ok(Decisions { assets })
}

// --------------------------------------------------------------- envio --

/// Uma planilha do envio, na memória: o `.xlsx` como veio, ou as abas já em
/// células (as linhas que o assistente transcreveu). As duas passam pela
/// mesma leitura ([`read_file`]): a detecção do tipo pelos cabeçalhos, as
/// regras de cada linha e o plano.
pub(crate) enum Source {
    Xlsx(Vec<u8>),
    Sheets(Vec<RawSheet>),
}

/// O pedido de importação, da tela ou do assistente: as planilhas (nome e
/// conteúdo, na memória) e as decisões. `strict` (o assistente): planilha que
/// não foi lida — não abriu, tipo não reconhecido — recusa o envio inteiro,
/// com o motivo, em vez de só aparecer na prévia.
pub(crate) struct ImportRequest {
    pub files: Vec<(String, Source)>,
    pub decisions: DecisionsRequest,
    pub strict: bool,
}

async fn read_upload(multipart: Result<Multipart, MultipartRejection>) -> ApiResult<ImportRequest> {
    let mut multipart = multipart
        .map_err(|_| ApiError::validation("Envie as planilhas como multipart/form-data."))?;
    let mut files: Vec<(String, Source)> = Vec::new();
    let mut decisions = DecisionsRequest::default();
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|error| multipart_error(&error))?
    {
        let Some(name) = field.file_name().map(display_name) else {
            // A única parte sem arquivo que conta: as decisões da tela.
            if field.name() == Some("decisions") {
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|error| multipart_error(&error))?;
                if bytes.len() > MAX_DECISIONS_BYTES {
                    return Err(ApiError::validation(
                        "As decisoes passam do tamanho aceito.",
                    ));
                }
                decisions = serde_json::from_slice(&bytes).map_err(|error| {
                    ApiError::validation(format!("Decisoes invalidas: {error}"))
                })?;
            }
            continue;
        };
        if files.len() >= MAX_FILES {
            return Err(ApiError::validation(format!(
                "Envie no maximo {MAX_FILES} planilhas por vez."
            )));
        }
        let bytes = field
            .bytes()
            .await
            .map_err(|error| multipart_error(&error))?;
        files.push((name, Source::Xlsx(bytes.to_vec())));
    }
    if files.is_empty() {
        return Err(ApiError::validation("Envie ao menos uma planilha .xlsx."));
    }
    Ok(ImportRequest {
        files,
        decisions,
        strict: false,
    })
}

async fn read_preview(files: Vec<(String, Source)>, strict: bool) -> ApiResult<Preview> {
    // Abrir xlsx é CPU: fora do executor async.
    let preview = tokio::task::spawn_blocking(move || read_all(files, outcome_of))
        .await
        .map_err(|_| {
            tracing::error!("a leitura das planilhas da B3 foi interrompida");
            ApiError::internal()
        })?
        .map_err(|unreadable| unreadable_file(&unreadable.name))?;
    if strict {
        if let Some(error) = unread_files(&preview) {
            return Err(error);
        }
    }
    Ok(preview)
}

/// 422: alguma planilha do envio não foi lida (não abriu, ou o tipo não foi
/// reconhecido pelos cabeçalhos). Cita o nome e o motivo de cada uma, nunca o
/// conteúdo.
fn unread_files(preview: &Preview) -> Option<ApiError> {
    let unread: Vec<String> = preview
        .files
        .iter()
        .filter(|f| f.status != FileStatus::Read)
        .map(|f| {
            let reason = f.message.as_deref().unwrap_or("formato desconhecido");
            let code = f.problem.unwrap_or("unknown_format");
            format!("{} ({code}: {})", f.name, reason.trim_end_matches('.'))
        })
        .collect();
    if unread.is_empty() {
        return None;
    }
    Some(ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        code: "unread_sheets",
        title: "Planilha nao lida",
        detail: format!(
            "Nada foi gravado: nem toda planilha foi lida. {}",
            unread.join("; ")
        ),
        extensions: Vec::new(),
    })
}

// --------------------------------------------------------------- rotas --

/// Uma corretora do envio e para onde ela vai.
#[derive(Debug, Serialize)]
pub struct InstitutionDto {
    /// A chave para as decisões (`decisions.institutions`); vazia para as
    /// linhas sem corretora.
    pub key: String,
    /// Como a planilha escreve; `null` sem corretora.
    pub name: Option<String>,
    pub lines: usize,
    /// A carteira que recebe as linhas; `null` = por escolher (trava a gravação).
    pub portfolio_id: Option<PortfolioId>,
    pub source: Option<RouteSource>,
}

/// O plano de uma carteira que recebe linhas.
#[derive(Debug, Serialize)]
pub struct PortfolioPlanDto {
    pub portfolio_id: PortfolioId,
    pub name: String,
    pub plan: Plan,
}

/// A prévia com os planos: o que é novo, o que já existe e o que conflita.
#[derive(Debug, Serialize)]
pub struct PreviewResponse {
    #[serde(flatten)]
    pub preview: Preview,
    /// O plano da carteira da rota (com uma carteira só, o plano inteiro).
    pub plan: Plan,
    /// O plano de cada carteira que recebe linhas, a da rota primeiro.
    pub plans: Vec<PortfolioPlanDto>,
    pub institutions: Vec<InstitutionDto>,
    /// Corretoras sem carteira.
    pub needs_portfolio: usize,
    /// O que a gravação confere (`decisions.digest`).
    pub digest: String,
    /// Todos os planos prontos e nenhuma corretora por escolher.
    pub ready: bool,
}

/// O que a divisão pela corretora precisa saber da pessoa.
struct Routing {
    home: PortfolioId,
    names: BTreeMap<PortfolioId, String>,
    found: Vec<Institution>,
    routes: BTreeMap<String, Route>,
    /// A prévia de cada carteira; a da rota sempre (vazia, se nada vai para ela).
    parts: BTreeMap<PortfolioId, Preview>,
}

impl Routing {
    fn needs_portfolio(&self) -> usize {
        self.routes
            .values()
            .filter(|r| r.portfolio.is_none())
            .count()
    }

    /// A rota primeiro, depois as outras na ordem do id.
    fn order(&self) -> Vec<PortfolioId> {
        let mut order = vec![self.home];
        order.extend(self.parts.keys().filter(|p| **p != self.home));
        order
    }
}

fn empty_preview(preview: &Preview) -> Preview {
    Preview {
        files: preview.files.clone(),
        assets: Vec::new(),
        unrecognized: Vec::new(),
        ignored: Vec::new(),
        summary: PreviewSummary::default(),
    }
}

/// Para onde vai cada corretora e a prévia de cada carteira.
async fn routing(
    store: &Store,
    user: uuid::Uuid,
    home: PortfolioId,
    preview: &Preview,
    request: &DecisionsRequest,
) -> ApiResult<Routing> {
    let portfolios = store.portfolios(user).await?;
    let active: Vec<PortfolioId> = portfolios
        .iter()
        .filter(|p| p.archived_at.is_none())
        .map(|p| p.id)
        .collect();
    let names = portfolios.into_iter().map(|p| (p.id, p.name)).collect();
    let links: BTreeMap<String, PortfolioId> = store
        .b3_institutions(user)
        .await?
        .into_iter()
        .map(|link| (link.institution, link.portfolio_id))
        .collect();
    let mut choices = BTreeMap::new();
    for (key, choice) in &request.institutions {
        let portfolio = PortfolioId(choice.portfolio_id);
        if !active.contains(&portfolio) {
            return Err(ApiError::validation(
                "A carteira escolhida para a corretora nao existe ou esta arquivada.",
            ));
        }
        choices.insert(institution_key(Some(key)), portfolio);
    }
    let found = b3_institutions::institutions(preview);
    let routes = b3_institutions::route(&found, &active, &links, &choices);
    let mut parts = b3_institutions::split(preview, &routes);
    parts.entry(home).or_insert_with(|| empty_preview(preview));
    Ok(Routing {
        home,
        names,
        found,
        routes,
        parts,
    })
}

/// Os planos de cada carteira, na ordem de [`Routing::order`].
fn plans_of(
    routing: &Routing,
    books: &BTreeMap<PortfolioId, Book>,
    request: &DecisionsRequest,
) -> ApiResult<Vec<(PortfolioId, Plan)>> {
    routing
        .order()
        .into_iter()
        .map(|portfolio| {
            let part = &routing.parts[&portfolio];
            let book = books.get(&portfolio).ok_or_else(ApiError::internal)?;
            let decisions = decisions_for(request, portfolio)?;
            Ok((portfolio, b3_plan::plan(part, book, &decisions)))
        })
        .collect()
}

fn digest_of(routing: &Routing, plans: &[(PortfolioId, Plan)]) -> String {
    let digests: Vec<(PortfolioId, &str)> = plans
        .iter()
        .map(|(p, plan)| (*p, plan.digest.as_str()))
        .collect();
    combined_digest(routing.home, &digests, &routing.routes)
}

pub async fn preview(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(home): WritablePortfolio,
    multipart: Result<Multipart, MultipartRejection>,
) -> ApiResult<Json<PreviewResponse>> {
    let request = read_upload(multipart).await?;
    Ok(Json(
        preview_import(&state.store, user.id, home, request).await?,
    ))
}

/// A prévia da importação na carteira da rota `home`, da tela ou do
/// assistente. Só lê.
pub(crate) async fn preview_import(
    store: &Store,
    user: Uuid,
    home: PortfolioId,
    request: ImportRequest,
) -> ApiResult<PreviewResponse> {
    let ImportRequest {
        files,
        decisions,
        strict,
    } = request;
    // Confere as decisões antes de ler as planilhas.
    decisions_for(&decisions, home)?;
    let preview = read_preview(files, strict).await?;
    let routing = routing(store, user, home, &preview, &decisions).await?;
    let mut books = BTreeMap::new();
    for portfolio in routing.parts.keys() {
        books.insert(*portfolio, store.b3_book(user, *portfolio).await?);
    }
    let plans = plans_of(&routing, &books, &decisions)?;
    let needs_portfolio = routing.needs_portfolio();
    let digest = digest_of(&routing, &plans);
    let ready = needs_portfolio == 0 && plans.iter().all(|(_, plan)| plan.ready);
    let institutions = routing
        .found
        .iter()
        .map(|institution| {
            let route = routing.routes.get(&institution.key);
            InstitutionDto {
                key: institution.key.clone(),
                name: institution.name.clone(),
                lines: institution.lines,
                portfolio_id: route.and_then(|r| r.portfolio),
                source: route.and_then(|r| r.source),
            }
        })
        .collect();
    let plans: Vec<PortfolioPlanDto> = plans
        .into_iter()
        .map(|(portfolio_id, plan)| PortfolioPlanDto {
            portfolio_id,
            name: routing
                .names
                .get(&portfolio_id)
                .cloned()
                .unwrap_or_default(),
            plan,
        })
        .collect();
    let plan = plans
        .first()
        .map(|p| p.plan.clone())
        .ok_or_else(ApiError::internal)?;
    Ok(PreviewResponse {
        preview,
        plan,
        plans,
        institutions,
        needs_portfolio,
        digest,
        ready,
    })
}

/// Uma linha que ficou de fora do que foi gravado.
#[derive(Debug, Serialize)]
pub struct NotImportedDto {
    pub portfolio_id: PortfolioId,
    pub key: String,
    pub external_ref: String,
    pub reason_code: &'static str,
}

/// O que a gravação fez numa carteira.
#[derive(Debug, Serialize)]
pub struct PortfolioCommitDto {
    pub portfolio_id: PortfolioId,
    pub summary: PlanSummary,
}

/// O que a gravação fez.
#[derive(Debug, Serialize)]
pub struct CommitResponse {
    /// A soma das carteiras.
    pub summary: PlanSummary,
    pub portfolios: Vec<PortfolioCommitDto>,
    /// Linhas lidas que não entraram, com o motivo.
    pub not_imported: Vec<NotImportedDto>,
    /// Ativos que a pessoa deixou de fora.
    pub skipped_assets: Vec<String>,
    /// Linhas que a leitura não entendeu.
    pub unrecognized: usize,
    /// Linhas deixadas de fora de propósito na leitura (liquidação, repetida...).
    pub ignored: usize,
    /// Corretoras que viraram ligação nesta gravação.
    pub linked_institutions: usize,
}

enum Refusal {
    Stale,
    Blocked(PlanSummary),
    Invalid(ApiError),
}

/// A soma dos resumos das carteiras.
pub(crate) fn summary_sum<'a>(summaries: impl IntoIterator<Item = &'a PlanSummary>) -> PlanSummary {
    let mut total = PlanSummary::default();
    for s in summaries {
        total.assets_created += s.assets_created;
        total.assets_updated += s.assets_updated;
        total.assets_skipped += s.assets_skipped;
        total.transactions_new += s.transactions_new;
        total.transactions_existing += s.transactions_existing;
        total.income_new += s.income_new;
        total.income_replaced += s.income_replaced;
        total.income_existing += s.income_existing;
        total.openings += s.openings;
        total.not_imported += s.not_imported;
        total.conflicts += s.conflicts;
        total.needs_confirmation += s.needs_confirmation;
    }
    total
}

/// As corretoras que a pessoa pediu para lembrar. A linha sem corretora não
/// vira ligação.
fn links_to_remember(request: &DecisionsRequest) -> ApiResult<Vec<InstitutionLink>> {
    let mut links = Vec::new();
    for (key, choice) in &request.institutions {
        if !choice.remember {
            continue;
        }
        let institution = institution_key(Some(key));
        if institution.is_empty() {
            return Err(ApiError::validation(
                "Linha sem corretora nao vira ligacao: escolha a carteira a cada envio.",
            ));
        }
        links.push(InstitutionLink {
            institution,
            portfolio_id: PortfolioId(choice.portfolio_id),
        });
    }
    Ok(links)
}

pub async fn commit(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(home): WritablePortfolio,
    multipart: Result<Multipart, MultipartRejection>,
) -> ApiResult<Json<CommitResponse>> {
    let request = read_upload(multipart).await?;
    let committed = commit_import(&state.store, user.id, home, request, None).await?;
    after_commit(&ImportFeeds::of(&state), &committed.applied);
    Ok(Json(committed.response))
}

/// O que a gravação fez: a resposta e os planos gravados (para as buscas
/// dos ativos novos, [`after_commit`]).
pub(crate) struct Committed {
    pub response: CommitResponse,
    pub applied: Applied,
}

/// Grava a importação na carteira da rota `home`, da tela ou do assistente:
/// tudo ou nada, com as mesmas travas (prévia vencida, conflito, classe ou
/// carteira por escolher). Com `history` (o assistente), a gravação entra no
/// histórico, na mesma transação, e se desfaz. As buscas dos ativos novos
/// ficam com quem chama ([`after_commit`]).
pub(crate) async fn commit_import(
    store: &Store,
    user: Uuid,
    home: PortfolioId,
    request: ImportRequest,
    history: Option<&NewChange<'_>>,
) -> ApiResult<Committed> {
    let ImportRequest {
        files,
        decisions,
        strict,
    } = request;
    decisions_for(&decisions, home)?;
    let remember = links_to_remember(&decisions)?;
    let digest = decisions
        .digest
        .clone()
        .filter(|d| !d.trim().is_empty())
        .ok_or_else(|| {
            ApiError::validation("Envie o resumo (digest) da previa que voce conferiu.")
        })?;
    let preview = read_preview(files, strict).await?;
    let routing = routing(store, user, home, &preview, &decisions).await?;
    let needs_portfolio = routing.needs_portfolio();
    let targets: Vec<PortfolioId> = routing.parts.keys().copied().collect();
    let outcome = store
        .commit_b3_import(user, &targets, &remember, history, |books| {
            let plans = plans_of(&routing, books, &decisions).map_err(Refusal::Invalid)?;
            let ready = plans.iter().all(|(_, plan)| plan.ready);
            if digest_of(&routing, &plans) != digest {
                Err(Refusal::Stale)
            } else if !ready || needs_portfolio > 0 {
                Err(Refusal::Blocked(summary_sum(
                    plans.iter().map(|(_, p)| &p.summary),
                )))
            } else {
                Ok(plans)
            }
        })
        .await?;
    let applied = match outcome {
        Ok(applied) => applied,
        Err(Refusal::Stale) => return Err(preview_stale()),
        Err(Refusal::Blocked(summary)) => return Err(import_blocked(&summary, needs_portfolio)),
        Err(Refusal::Invalid(error)) => return Err(error),
    };
    let response = response_of(&preview, &routing, &applied, remember.len());
    Ok(Committed { response, applied })
}

/// O que a importação usa além do banco depois de gravar: a cotação e as
/// buscas em segundo plano dos ativos novos.
pub(crate) struct ImportFeeds<'a> {
    pub quotes: &'a Arc<QuoteService>,
    pub income: &'a Arc<IncomeService>,
    pub icons: &'a Arc<IconService>,
    pub fundamentals: &'a FundamentalsService,
}

impl<'a> ImportFeeds<'a> {
    fn of(state: &'a AppState) -> Self {
        Self {
            quotes: &state.quotes,
            income: &state.income,
            icons: &state.icons,
            fundamentals: &state.fundamentals,
        }
    }
}

/// Depois de gravar, os ativos novos buscam cotação e histórico de dividendos
/// em segundo plano. A série de desempenho não precisa de nada daqui: os
/// gatilhos da 0013 já a marcaram como suja desde o lançamento ou provento
/// mais antigo que a gravação escreveu, e a tarefa de reconstrução a refaz
/// inteira dali para a frente (uma foto de hoje refeita aqui seria
/// sobrescrita por ela, com o histórico antigo errado até lá).
pub(crate) fn after_commit(feeds: &ImportFeeds<'_>, applied: &Applied) {
    let targets: Vec<_> = applied
        .created
        .iter()
        .filter_map(|a| a.symbol.clone().map(|s| (a.market, s)))
        .collect();
    for (market, symbol) in &targets {
        feeds.income.prefetch(*market, Some(symbol));
        feeds.icons.prefetch(*market, Some(symbol));
        feeds.fundamentals.prefetch(*market, Some(symbol));
    }
    if !targets.is_empty() {
        let quotes = feeds.quotes.clone();
        tokio::spawn(async move {
            quotes.refresh(&targets).await;
        });
    }
}

fn response_of(
    preview: &Preview,
    routing: &Routing,
    applied: &Applied,
    linked_institutions: usize,
) -> CommitResponse {
    let mut not_imported = Vec::new();
    for (portfolio, plan) in &applied.plans {
        let Some(part) = routing.parts.get(portfolio) else {
            continue;
        };
        for asset in &part.assets {
            let refs = asset
                .trades
                .iter()
                .map(|t| &t.external_ref)
                .chain(asset.events.iter().map(|e| &e.external_ref))
                .chain(asset.income.iter().map(|i| &i.external_ref));
            for external_ref in refs {
                if let Some(line) = plan.lines.get(external_ref) {
                    if line.status == LineState::NotImported {
                        not_imported.push(NotImportedDto {
                            portfolio_id: *portfolio,
                            key: asset.key.clone(),
                            external_ref: external_ref.clone(),
                            reason_code: line.reason_code.unwrap_or("not_imported"),
                        });
                    }
                }
            }
        }
    }
    CommitResponse {
        summary: summary_sum(applied.plans.iter().map(|(_, p)| &p.summary)),
        portfolios: applied
            .plans
            .iter()
            .map(|(portfolio_id, plan)| PortfolioCommitDto {
                portfolio_id: *portfolio_id,
                summary: plan.summary.clone(),
            })
            .collect(),
        not_imported,
        skipped_assets: applied
            .plans
            .iter()
            .flat_map(|(_, plan)| plan.assets.iter())
            .filter(|a| a.action == AssetAction::Skip)
            .map(|a| a.key.clone())
            .collect(),
        unrecognized: preview.unrecognized.len(),
        ignored: preview.ignored.iter().map(|i| i.count).sum(),
        linked_institutions,
    }
}

// ------------------------------------------------- ligações de corretora --

/// Uma corretora ligada a uma carteira.
#[derive(Debug, Serialize)]
pub struct InstitutionLinkDto {
    /// A chave da corretora (o texto da planilha sem acento nem caixa).
    pub institution: String,
    pub portfolio_id: PortfolioId,
}

#[derive(Debug, Serialize)]
pub struct InstitutionLinksResponse {
    pub institutions: Vec<InstitutionLinkDto>,
}

/// `PUT /imports/b3/institutions`: liga a corretora a uma carteira, ou
/// desliga com `portfolio_id: null`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstitutionLinkRequest {
    /// Como a planilha escreve (ou a chave da prévia): vira a chave.
    pub institution: String,
    pub portfolio_id: Option<Uuid>,
}

async fn links_response(state: &AppState, user: Uuid) -> ApiResult<InstitutionLinksResponse> {
    let institutions = state
        .store
        .b3_institutions(user)
        .await?
        .into_iter()
        .map(|link| InstitutionLinkDto {
            institution: link.institution,
            portfolio_id: link.portfolio_id,
        })
        .collect();
    Ok(InstitutionLinksResponse { institutions })
}

/// `GET /imports/b3/institutions`: as ligações da pessoa (rota da pessoa).
pub async fn institutions(
    State(state): State<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<InstitutionLinksResponse>> {
    Ok(Json(links_response(&state, user.id).await?))
}

pub async fn save_institution(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<InstitutionLinkRequest>,
) -> ApiResult<Json<InstitutionLinksResponse>> {
    let institution = institution_key(Some(&body.institution));
    if institution.is_empty() {
        return Err(ApiError::validation("Informe a corretora."));
    }
    if let Some(id) = body.portfolio_id {
        let portfolio = state
            .store
            .portfolio(user.id, PortfolioId(id))
            .await?
            .ok_or_else(|| ApiError::validation("A carteira da ligacao nao existe."))?;
        if portfolio.archived_at.is_some() {
            return Err(ApiError::validation(
                "A carteira da ligacao esta arquivada.",
            ));
        }
    }
    state
        .store
        .set_b3_institution(user.id, &institution, body.portfolio_id.map(PortfolioId))
        .await?;
    Ok(Json(links_response(&state, user.id).await?))
}

/// Um arquivo cuja leitura entrou em pânico. Guarda só o nome que a pessoa
/// deu ao arquivo, nunca conteúdo.
#[derive(Debug, PartialEq, Eq)]
struct PanickedFile {
    name: String,
}

/// 422: o arquivo é entrada não confiável e quebrou o leitor. A mensagem não
/// cita nada de dentro dele.
fn unreadable_file(name: &str) -> ApiError {
    ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        code: "unreadable_file",
        title: "Arquivo ilegivel",
        detail: format!("Nao consegui ler este arquivo ({name}). Baixe de novo na Area do Investidor ou tire-o do envio."),
        extensions: Vec::new(),
    }
}

/// Lê todos os arquivos, cada um **isolado**: um pânico do leitor (da
/// dependência que abre o `.xlsx` ou das regras) não passa daqui. `reader`
/// abre o `.xlsx` e é injetado para o teste poder entrar em pânico de
/// propósito; as abas que já vêm em células vão direto às regras.
fn read_all<R>(files: Vec<(String, Source)>, reader: R) -> Result<Preview, PanickedFile>
where
    R: Fn(&[u8]) -> FileOutcome,
{
    let mut names = Vec::with_capacity(files.len());
    let mut outcomes = Vec::with_capacity(files.len());
    for (name, source) in files {
        let read = match &source {
            Source::Xlsx(bytes) => b3_xlsx::isolate(|| reader(bytes)),
            Source::Sheets(sheets) => b3_xlsx::isolate(|| sheets_outcome(sheets)),
        };
        match read {
            Ok(outcome) => outcomes.push(outcome),
            Err(b3_xlsx::ReaderPanic) => return Err(PanickedFile { name }),
        }
        names.push(name);
    }
    Ok(build_preview(names, outcomes))
}

fn outcome_of(bytes: &[u8]) -> FileOutcome {
    match b3_xlsx::read_workbook(bytes) {
        Err(error) => FileOutcome::Unreadable(error.code(), error.message().to_owned()),
        Ok(sheets) => sheets_outcome(&sheets),
    }
}

/// As regras da leitura nas abas de um arquivo: o tipo pelos cabeçalhos e as
/// linhas.
fn sheets_outcome(sheets: &[RawSheet]) -> FileOutcome {
    match read_file(sheets) {
        Ok(reading) => FileOutcome::Read(reading),
        Err(problem) => FileOutcome::UnknownFormat(problem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decisions_of_a_portfolio_override_the_general_ones() {
        let portfolio = PortfolioId(Uuid::new_v4());
        let request: DecisionsRequest = serde_json::from_value(serde_json::json!({
            "assets": { "WEGE3": { "skip": true }, "KNRI11": { "asset_class": "br_reits" } },
            "portfolios": { portfolio.as_uuid().to_string(): { "assets": { "WEGE3": { "opening": { "quantity": 5 } } } } },
            "institutions": { "Corretora Ficticia": { "portfolio_id": portfolio.as_uuid(), "remember": true }, "": { "portfolio_id": portfolio.as_uuid() } }
        }))
        .unwrap();
        let own = decisions_for(&request, portfolio).unwrap();
        assert!(!own.assets["WEGE3"].skip);
        assert_eq!(
            own.assets["WEGE3"].opening.unwrap().quantity,
            Decimal::from(5)
        );
        assert_eq!(own.assets["KNRI11"].asset_class, Some(AssetClass::BrReits));
        let other = decisions_for(&request, PortfolioId(Uuid::new_v4())).unwrap();
        assert!(other.assets["WEGE3"].skip);
        let links = links_to_remember(&request).unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].institution, "corretora ficticia");
        // Pedir para lembrar a linha sem corretora é recusado.
        let bad: DecisionsRequest = serde_json::from_value(serde_json::json!({
            "institutions": { " ": { "portfolio_id": portfolio.as_uuid(), "remember": true } }
        }))
        .unwrap();
        assert!(links_to_remember(&bad).is_err());
    }

    #[test]
    fn summaries_add_up() {
        let one = PlanSummary {
            assets_created: 1,
            transactions_new: 3,
            conflicts: 1,
            ..PlanSummary::default()
        };
        let total = summary_sum([&one, &one]);
        assert_eq!(
            (
                total.assets_created,
                total.transactions_new,
                total.conflicts
            ),
            (2, 6, 2)
        );
        let blocked = import_blocked(&total, 3);
        assert!(blocked.detail.contains("3 corretora(s)"));
    }

    #[test]
    fn display_name_keeps_only_the_file_name() {
        assert_eq!(
            display_name("C:\\Users\\x\\negociacao.xlsx"),
            "negociacao.xlsx"
        );
        assert_eq!(display_name("/tmp/a/b.xlsx"), "b.xlsx");
        assert_eq!(display_name("  "), "planilha.xlsx");
        assert_eq!(display_name("a/"), "planilha.xlsx");
        assert_eq!(
            display_name(&"x".repeat(300)).chars().count(),
            MAX_NAME_CHARS
        );
    }

    fn file(name: &str, bytes: &[u8]) -> (String, Source) {
        (name.to_owned(), Source::Xlsx(bytes.to_vec()))
    }

    #[test]
    fn a_reader_that_panics_is_contained_and_names_only_the_file() {
        // Um leitor que panica com o "conteúdo" do arquivo na mensagem.
        let reader = |bytes: &[u8]| -> FileOutcome {
            if bytes.starts_with(b"BOOM") {
                panic!("conteudo secreto {}", String::from_utf8_lossy(bytes));
            }
            FileOutcome::Unreadable("not_xlsx", "nao e xlsx".to_owned())
        };
        let ok = read_all(vec![file("a.xlsx", b"ok")], reader).unwrap();
        assert_eq!(ok.files.len(), 1);

        // O pânico do segundo arquivo não passa; o erro cita só o nome.
        let panicked = read_all(
            vec![file("a.xlsx", b"ok"), file("b.xlsx", b"BOOM 3000 PETR4")],
            reader,
        )
        .unwrap_err();
        assert_eq!(
            panicked,
            PanickedFile {
                name: "b.xlsx".to_owned()
            }
        );

        let error = unreadable_file(&panicked.name);
        assert_eq!(error.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error.code, "unreadable_file");
        assert!(error.detail.contains("b.xlsx"));
        assert!(!error.detail.contains("secreto") && !error.detail.contains("PETR4"));

        // E o processo segue vivo: a próxima leitura funciona normalmente.
        assert!(read_all(vec![file("c.xlsx", b"ok")], reader).is_ok());
    }

    #[test]
    fn the_real_reader_survives_garbage_of_every_shape() {
        for bytes in [
            &b""[..],
            b"PK\x03\x04",
            b"PK\x03\x04\x14\x00\x00\x00\x08\x00garbage-garbage-garbage",
            &[0xFF; 4096],
        ] {
            let preview = read_all(vec![file("x.xlsx", bytes)], outcome_of).unwrap();
            assert_eq!(
                preview.files[0].status,
                crate::domain::b3_import::FileStatus::Unreadable
            );
        }
    }

    #[test]
    fn too_large_is_a_problem_json_413() {
        let error = too_large();
        assert_eq!(error.status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(error.code, "payload_too_large");
        assert!(error.detail.contains("10 MiB"));
    }
}
