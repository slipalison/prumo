//! Respostas automáticas do checklist (`docs/respostas-automaticas.md`):
//!
//! - `GET /api/v1/auto-rules`: as regras de cada checklist, em linguagem comum
//!   (a lista de Ajustes › Critérios);
//! - `POST /api/v1/auto-answers/adopt`: "usar o dado" em lote — com
//!   `apply: false` só mostra o que muda (respostas e notas); com
//!   `apply: true` apaga as respostas da pessoa nas perguntas que o dado
//!   responde, e a automática passa a valer (e a acompanhar o dado).
//!
//! As respostas automáticas de cada ativo vêm em `GET /portfolio`
//! (`assets[].auto_answers` e `assets[].auto_changes`, ver [`AutoAnswerDto`]).

use std::collections::{BTreeMap, HashMap};

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::portfolios::WritablePortfolio;
use super::{ApiJson, AppState, CurrentUser};
use crate::auto_answers::{adoption, AdoptionPreview, AutoAnswerView, AutoChangeView};
use crate::domain::asset_class::Checklist;
use crate::domain::auto_answers::AutoRule;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::scoring::ScoreSource;
use crate::error::{ApiError, ApiResult};
use crate::service;
use crate::store::answers::EventMeta;
use crate::store::Store;

#[derive(Debug, Serialize)]
pub struct RuleDto {
    pub code: &'static str,
    pub label: &'static str,
}

/// As regras de cada checklist, pelo código (os de `ChecklistsDto`).
#[derive(Debug, Serialize)]
#[serde(transparent)]
pub struct RulesDto(pub BTreeMap<&'static str, Vec<RuleDto>>);

fn rules_of(checklist: Checklist) -> Vec<RuleDto> {
    AutoRule::of(checklist)
        .map(|rule| RuleDto {
            code: rule.code(),
            label: rule.label(),
        })
        .collect()
}

pub async fn rules(_user: CurrentUser) -> Json<RulesDto> {
    Json(RulesDto(
        Checklist::ALL
            .into_iter()
            .map(|c| (c.as_str(), rules_of(c)))
            .collect(),
    ))
}

/// A resposta automática de uma pergunta para um ativo.
#[derive(Debug, Serialize)]
pub struct AutoAnswerDto {
    pub rule: &'static str,
    /// `null` = sem resposta (o motivo em `evidence.reason`).
    pub answer: Option<bool>,
    /// `{source, period, facts, reason}` (docs/api.md § Respostas automáticas).
    pub evidence: serde_json::Value,
    #[serde(with = "time::serde::rfc3339::option")]
    pub computed_at: Option<OffsetDateTime>,
}

impl From<&AutoAnswerView> for AutoAnswerDto {
    fn from(v: &AutoAnswerView) -> Self {
        Self {
            rule: v.rule.code(),
            answer: v.answer,
            evidence: v.evidence.clone(),
            computed_at: v.computed_at,
        }
    }
}

/// Uma mudança da automática numa pergunta que conta na nota.
#[derive(Debug, Serialize)]
pub struct AutoChangeDto {
    pub question_id: Uuid,
    pub rule: &'static str,
    pub previous: Option<bool>,
    pub answer: Option<bool>,
    pub previous_evidence: serde_json::Value,
    pub evidence: serde_json::Value,
    #[serde(with = "time::serde::rfc3339")]
    pub changed_at: OffsetDateTime,
}

impl From<&AutoChangeView> for AutoChangeDto {
    fn from(c: &AutoChangeView) -> Self {
        Self {
            question_id: c.question_id,
            rule: c.rule.code(),
            previous: c.previous,
            answer: c.answer,
            previous_evidence: c.previous_evidence.clone(),
            evidence: c.evidence.clone(),
            changed_at: c.changed_at,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdoptRequest {
    /// Só estes ativos da carteira; ausente = a carteira inteira.
    #[serde(default)]
    pub asset_ids: Option<Vec<Uuid>>,
    /// `false`: só a prévia. `true`: aplica (a prévia é a de agora).
    pub apply: bool,
}

#[derive(Debug, Serialize)]
pub struct HandoverDto {
    pub question_id: Uuid,
    pub prompt: String,
    pub from: bool,
    pub to: bool,
}

#[derive(Debug, Serialize)]
pub struct AdoptAssetDto {
    pub asset_id: Uuid,
    pub label: String,
    pub score_before: i16,
    pub score_source_before: ScoreSource,
    pub score_after: i16,
    pub score_source_after: ScoreSource,
    /// Respostas que mudam de valor.
    pub changed: usize,
    pub handovers: Vec<HandoverDto>,
}

impl From<&AdoptionPreview> for AdoptAssetDto {
    fn from(p: &AdoptionPreview) -> Self {
        Self {
            asset_id: p.asset_id,
            label: p.label.clone(),
            score_before: p.score_before,
            score_source_before: p.source_before,
            score_after: p.score_after,
            score_source_after: p.source_after,
            changed: p.changed(),
            handovers: p
                .handovers
                .iter()
                .map(|h| HandoverDto {
                    question_id: h.question_id,
                    prompt: h.prompt.clone(),
                    from: h.from,
                    to: h.to,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AdoptDto {
    /// Aplicado (`apply: true`) ou só a prévia.
    pub applied: bool,
    /// Respostas entregues ao dado (as que mudam e as que já batiam).
    pub handed_over: usize,
    /// Respostas que mudam de valor.
    pub changed: usize,
    /// Ativos cuja nota muda.
    pub scores_changed: usize,
    pub assets: Vec<AdoptAssetDto>,
}

pub async fn adopt(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiJson(body): ApiJson<AdoptRequest>,
) -> ApiResult<Json<AdoptDto>> {
    let adopted = adopt_in(
        &state.store,
        user.id,
        portfolio,
        body.asset_ids.as_deref(),
        body.apply,
        &EventMeta::app(OffsetDateTime::now_utc()),
        Uuid::new_v4(),
    )
    .await?;
    Ok(Json(adopted))
}

/// "Usar o dado" em lote, a mesma regra da tela e do assistente
/// (`adopt_auto_answers`): a prévia de agora (`apply: false`) ou, aplicada,
/// as respostas da pessoa nas perguntas que o dado responde saem num lote do
/// histórico das respostas (`batch`, com quem fez em `meta`), e a automática
/// passa a valer. `asset_ids`: só estes ativos da carteira (algum de fora:
/// 404); `None`, a carteira inteira.
pub(crate) async fn adopt_in(
    store: &Store,
    user: Uuid,
    portfolio: PortfolioId,
    asset_ids: Option<&[Uuid]>,
    apply: bool,
    meta: &EventMeta,
    batch: Uuid,
) -> ApiResult<AdoptDto> {
    let view = service::portfolio(store, user, &Scope::One(portfolio)).await?;
    if let Some(ids) = asset_ids {
        if ids.is_empty() || ids.iter().any(|id| view.asset(*id).is_none()) {
            return Err(ApiError::not_found());
        }
    }
    let previews = adoption(&view, asset_ids);
    if apply {
        let pairs: Vec<(Uuid, Uuid)> = previews
            .iter()
            .flat_map(|p| p.handovers.iter().map(|h| (p.asset_id, h.question_id)))
            .collect();
        store
            .clear_portfolio_answers(user, &pairs, meta, batch)
            .await?;
    }
    let assets: Vec<AdoptAssetDto> = previews.iter().map(AdoptAssetDto::from).collect();
    Ok(AdoptDto {
        applied: apply,
        handed_over: assets.iter().map(|a| a.handovers.len()).sum(),
        changed: assets.iter().map(|a| a.changed).sum(),
        scores_changed: previews
            .iter()
            .filter(|p| (p.score_before, p.source_before) != (p.score_after, p.source_after))
            .count(),
        assets,
    })
}

/// As respostas automáticas de um ativo, por id da pergunta.
pub fn answers_dto(
    auto: &HashMap<Uuid, AutoAnswerView>,
) -> std::collections::BTreeMap<Uuid, AutoAnswerDto> {
    auto.iter()
        .map(|(q, v)| (*q, AutoAnswerDto::from(v)))
        .collect()
}
