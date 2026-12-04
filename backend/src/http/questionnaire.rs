//! O questionário de cada ativo (`docs/questionario-etf.md`):
//!
//! - `assets[].questionnaire` em `GET /portfolio`: qual questionário, as
//!   partes, por quê e o que dá para escolher ([`QuestionnaireDto`]);
//! - `GET /api/v1/assets/{id}/questionnaire-preview?kind=`: "Ver como fica" —
//!   a nota e o peso hoje e no questionário escolhido, sem gravar nada;
//! - a troca é `PATCH /assets/{id}` com `questionnaire` (`null` volta ao
//!   padrão do Prumo).

use std::collections::HashMap;

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{ApiPath, ApiQuery, AppState, CurrentUser};
use crate::auto_answers::{score_in, AutoData};
use crate::domain::asset_class::AssetClass;
use crate::domain::portfolio::Scope;
use crate::domain::questionnaire::{
    checklist_for, choice_allowed, class_questionnaire, class_share, Choice, EtfEvidence, EtfType,
    EtfVenue, Questionnaire, Resolution, Why,
};
use crate::domain::scoring::{self, ScoreSource};
use crate::error::{ApiError, ApiResult};
use crate::service::{self, AssetView, PortfolioView};
use crate::store::Question;

/// O ETF como o Prumo o reconhece.
#[derive(Debug, Serialize)]
pub struct EtfDto {
    pub venue: EtfVenue,
    pub evidence: EtfEvidence,
    pub fund_name: Option<String>,
    /// O tipo que o Prumo sugere (`etf_broad`…).
    pub suggested: Option<&'static str>,
}

/// O questionário de um ativo.
#[derive(Debug, Serialize)]
pub struct QuestionnaireDto {
    /// `stocks`, `real_estate`, `etf_broad`, `etf_sector`, `etf_fixed_income`,
    /// `etf_crypto`; `null`: sem questionário (só a nota manual).
    pub kind: Option<&'static str>,
    /// As partes na ordem da tela (`etf_core`, `etf_broad`, `etf_foreign`…).
    pub checklists: Vec<&'static str>,
    pub why: Why,
    /// O que a pessoa escolheu (`null`: o padrão do Prumo).
    pub chosen: Option<&'static str>,
    /// `null`: o Prumo não reconhece o ativo como ETF.
    pub etf: Option<EtfDto>,
    /// O mercado do ETF se a pessoa escolher o de ETF.
    pub venue: EtfVenue,
    /// O que "Trocar tipo" oferece.
    pub options: Vec<&'static str>,
    /// ETF ainda no questionário da classe sem a pessoa ter escolhido: a
    /// tela avisa e oferece a troca com prévia.
    pub offer: bool,
    /// Quanto da carteira do ETF da B3 está emprestado (CDA da CVM); `null`:
    /// fora da B3 ou sem a carteira do fundo no Prumo.
    pub lending: Option<LendingDto>,
}

/// O emprestado da carteira, com o mês da carteira.
#[derive(Debug, Serialize)]
pub struct LendingDto {
    /// Fração do patrimônio (0,05 = 5%).
    #[serde(with = "super::dto::decimal_out")]
    pub share: Decimal,
    /// O mês da carteira (`AAAA-MM-DD`).
    #[serde(with = "crate::domain::b3_import::iso_date")]
    pub reference: Date,
}

/// As escolhas possíveis para a classe: a da classe (se tem) e os quatro de
/// ETF.
pub fn options(class: AssetClass) -> Vec<&'static str> {
    class_questionnaire(class)
        .map(Questionnaire::code)
        .into_iter()
        .chain(EtfType::ALL.into_iter().map(EtfType::code))
        .collect()
}

impl QuestionnaireDto {
    pub fn of(view: &AssetView) -> Self {
        let asset = &view.asset;
        let r = &view.resolution;
        let venue = match r.questionnaire {
            Some(Questionnaire::Etf { venue, .. }) => venue,
            _ => etf_venue(view),
        };
        Self {
            kind: r.questionnaire.map(Questionnaire::code),
            checklists: r.checklists().into_iter().map(|c| c.as_str()).collect(),
            why: r.why,
            chosen: asset.checklist_choice.map(|c| c.code(asset.asset_class)),
            etf: r.identity.as_ref().map(|id| EtfDto {
                venue: id.venue,
                evidence: id.evidence,
                fund_name: id.fund_name.clone(),
                suggested: r.suggested.map(EtfType::code),
            }),
            venue,
            options: options(asset.asset_class),
            offer: r.offers_etf(),
            lending: view.lending.map(|l| LendingDto {
                share: l.share,
                reference: l.reference,
            }),
        }
    }
}

/// O mercado do ETF para o ativo (o reconhecido, ou o declarado).
fn etf_venue(view: &AssetView) -> EtfVenue {
    match checklist_for(
        view.asset.asset_class,
        view.asset.market(),
        view.asset.tax_instrument,
        view.resolution.identity.clone(),
        Some(Choice::Etf(EtfType::Broad)),
        false,
    )
    .questionnaire
    {
        Some(Questionnaire::Etf { venue, .. }) => venue,
        _ => EtfVenue::B3,
    }
}

/// Lê a escolha de questionário do pedido. `Ok(None)`: volta ao padrão.
pub fn parse_choice(class: AssetClass, code: Option<&str>) -> ApiResult<Option<Choice>> {
    let Some(code) = code else {
        return Ok(None);
    };
    let choice = Choice::parse(code)
        .filter(|choice| choice_allowed(class, *choice))
        .filter(|choice| {
            *choice != Choice::Class
                || class_questionnaire(class).map(Questionnaire::code) == Some(code)
        })
        .ok_or_else(|| ApiError::validation("Questionario desconhecido para essa classe."))?;
    Ok(Some(choice))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewQuery {
    /// O questionário a ver (`stocks`, `etf_broad`…).
    pub kind: String,
}

/// A nota de um lado da prévia.
#[derive(Debug, Serialize, PartialEq)]
pub struct SideDto {
    pub kind: Option<&'static str>,
    pub checklists: Vec<&'static str>,
    pub score: i16,
    pub score_source: ScoreSource,
    /// Quanto a nota pesa no aporte (nota + 1; negativa ou sem nota, 0).
    pub weight: u32,
    /// A fatia do peso dentro da classe (fração), com os outros ativos como
    /// estão.
    pub class_share: Option<rust_decimal::Decimal>,
    /// Perguntas do questionário e quantas têm resposta (sua ou do dado).
    pub questions: usize,
    pub answered: usize,
}

#[derive(Debug, Serialize)]
pub struct PreviewDto {
    pub asset_id: Uuid,
    pub from: SideDto,
    pub to: SideDto,
    /// A nota manual vence o questionário: a troca não muda a nota.
    pub manual: bool,
}

fn side(
    view: &AssetView,
    resolution: &Resolution,
    questions: &[Question],
    auto: &HashMap<Uuid, crate::auto_answers::AutoAnswerView>,
    others: u32,
) -> SideDto {
    let (score, score_source) = score_in(&view.asset, resolution, questions, &view.answers, auto);
    let weight = scoring::weight((score_source != ScoreSource::None).then_some(score));
    let parts = resolution.checklists();
    let in_questionnaire: Vec<&Question> = questions
        .iter()
        .filter(|q| parts.contains(&q.checklist))
        .collect();
    let answered = in_questionnaire
        .iter()
        .filter(|q| {
            view.answers.contains_key(&q.id) || auto.get(&q.id).is_some_and(|a| a.answer.is_some())
        })
        .count();
    SideDto {
        kind: resolution.questionnaire.map(Questionnaire::code),
        checklists: parts.iter().map(|c| c.as_str()).collect(),
        score,
        score_source,
        weight,
        class_share: class_share(weight, others).map(|s| s.round_dp(4)),
        questions: in_questionnaire.len(),
        answered,
    }
}

/// O peso dos outros ativos da classe, como estão.
fn others_weight(view: &PortfolioView, asset: &AssetView) -> u32 {
    view.assets
        .iter()
        .filter(|a| a.asset.id != asset.asset.id && a.asset.asset_class == asset.asset.asset_class)
        .map(|a| scoring::weight((a.score_source != ScoreSource::None).then_some(a.score)))
        .sum()
}

pub async fn preview(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<PreviewQuery>,
) -> ApiResult<Json<PreviewDto>> {
    let view = service::portfolio(&state.store, user.id, &scope).await?;
    let asset = view.asset(id).ok_or_else(ApiError::not_found)?;
    let choice = parse_choice(asset.asset.asset_class, Some(&query.kind))?;
    let target = checklist_for(
        asset.asset.asset_class,
        asset.asset.market(),
        asset.asset.tax_instrument,
        asset.resolution.identity.clone(),
        choice,
        false,
    );
    let auto = AutoData::load(
        &state.store,
        &[(&asset.asset, &target)],
        OffsetDateTime::now_utc(),
    )
    .await?;
    let target_auto = auto.for_asset(&asset.asset, &target, &view.questions);
    let others = others_weight(&view, asset);
    Ok(Json(PreviewDto {
        asset_id: id,
        from: side(
            asset,
            &asset.resolution,
            &view.questions,
            &asset.auto_answers,
            others,
        ),
        to: side(asset, &target, &view.questions, &target_auto, others),
        manual: asset.asset.score_override.is_some(),
    }))
}
