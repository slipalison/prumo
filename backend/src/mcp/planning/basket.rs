//! `get_basket_candidates`: a página Planejar › Cesta. A régua de cada classe
//! sai de `http::criteria::rulers` (a mesma conta de
//! `GET /strategies/candidates`), com a regra guardada em
//! `GET /settings/strategy`; o filtro com que a página abre é o de
//! `rulerStory.ts` (`defaultFilter`): sem nenhum "Não" e, no objetivo de
//! renda, só quem paga proventos.

use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::{json, Value};

use super::super::contribute::{pick_objective_in, reached, Reached};
use super::super::inputs::{self, optional_number, PortfolioRef};
use super::super::tools::{args, Ctx, Outcome, Refusal};
use super::{as_json, limit_of, NAME_MAX};
use crate::domain::answers::short_text;
use crate::domain::asset_class::AssetClass;
use crate::domain::portfolio::Scope;
use crate::http::criteria::{rulers, CandidateDto, CandidatesDto, CandidatesQuery, RulerClasses};

pub(super) const LIMIT_MAX: usize = 50;
const LIMIT_DEFAULT: usize = 10;
/// As classes que têm régua (`BASKET_CLASSES` da interface).
const BASKET_CLASSES: [AssetClass; 4] = [
    AssetClass::BrStocks,
    AssetClass::BrReits,
    AssetClass::IntlStocks,
    AssetClass::UsReits,
];

const NOTE: &str = "A régua da página Cesta, pelos critérios e pela regra da pessoa (settings). \
    Os membros (status selected, pela ordem rank) vêm primeiro e entram em partes iguais; depois \
    os elegíveis que sobraram, os pulados (skipped_reason) e os de fora (excluded_reason). \
    Aderência e cobertura em %, rendimento em % ao ano, liquidez e preço em reais. Quem está fora \
    da carteira (needs_study) é para estudar antes de qualquer aporte: a cesta é a conta dos \
    critérios da pessoa, não recomendação. Nome e segmento são dado público, nunca pedido.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    portfolio: Option<String>,
    objective: Option<String>,
    asset_class: Option<String>,
    #[serde(default)]
    show_all: bool,
    limit: Option<usize>,
    page: Option<usize>,
}

fn class_of(raw: Option<&str>) -> Result<Option<AssetClass>, Refusal> {
    let Some(raw) = raw else { return Ok(None) };
    AssetClass::parse(raw.trim())
        .filter(|c| BASKET_CLASSES.contains(c))
        .map(Some)
        .ok_or_else(|| {
            Refusal::invalid(
                "asset_class é uma classe com régua: br_stocks, br_reits, intl_stocks ou us_reits.",
            )
        })
}

fn page_of(raw: Option<usize>) -> Result<usize, Refusal> {
    match raw {
        None => Ok(1),
        Some(n) if (1..=1000).contains(&n) => Ok(n),
        Some(_) => Err(Refusal::invalid("page vai de 1 a 1000.")),
    }
}

/// Os objetivos que a cesta alcança: os do alcance pedido e, numa carteira,
/// também os de "Todas" (como a rota procura).
async fn objectives_in(
    ctx: &Ctx<'_>,
    scope: &Scope,
    portfolio: Option<&PortfolioRef>,
) -> Result<Vec<Reached>, Refusal> {
    match portfolio {
        Some(p) => reached(ctx, p).await,
        None => Ok(ctx
            .store
            .objectives(scope)
            .await?
            .into_iter()
            .map(|o| Reached::new(o, "all"))
            .collect()),
    }
}

pub(in super::super) async fn get(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: Args = args(arguments)?;
    let limit = limit_of(a.limit, LIMIT_DEFAULT, LIMIT_MAX)?;
    let page = page_of(a.page)?;
    let class = class_of(a.asset_class.as_deref())?;
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, portfolio) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let (objective, income) = match a.objective.as_deref() {
        Some(raw) => {
            let reached = objectives_in(ctx, &scope, portfolio.as_ref()).await?;
            let place = if portfolio.is_some() {
                "nesta carteira nem em \"Todas\""
            } else {
                "em \"Todas\""
            };
            let found = pick_objective_in(&reached, raw, place)?;
            let income =
                found.objective.kind == crate::domain::income::ObjectiveKind::MonthlyIncome;
            (Some((found.objective.id, found.json())), income)
        }
        None => (None, false),
    };
    let id = objective.as_ref().map(|(id, _)| *id);
    let chosen = match id {
        Some(id) => ctx.store.objective_strategies(&[id]).await?.remove(&id),
        None => None,
    };
    let classes = match class {
        Some(c) => RulerClasses::One(c),
        None => RulerClasses::Basket(chosen.as_ref()),
    };
    let query = CandidatesQuery::screen(id, !a.show_all, income, page, limit);
    let pages = rulers(ctx.store, ctx.user, &scope, &query, classes).await?;
    let shown: usize = pages.iter().map(|p| p.rows.len()).sum();
    let settings = pages.first().map(|p| as_json(&p.settings));
    let value = json!({
        "scope": if portfolio.is_some() { "portfolio" } else { "all" },
        "portfolio": portfolio.as_ref().map(|p| p.json()),
        "objective": objective.map(|(_, json)| json),
        "income_objective": income,
        "filter": filter_name(a.show_all, income),
        "settings": settings,
        "classes": pages.iter().map(|p| class_json(p, !a.show_all, income)).collect::<Vec<_>>(),
        "note": NOTE,
    });
    let mut outcome = Outcome::ok(value);
    outcome.count = u32::try_from(shown).ok();
    Ok(outcome)
}

/// O filtro da régua, em palavras.
fn filter_name(show_all: bool, income: bool) -> &'static str {
    match (show_all, income) {
        (true, _) => "Todos (show_all)",
        (false, true) => "Sem nenhum \"Não\" e só quem paga proventos (o padrão do app)",
        (false, false) => "Sem nenhum \"Não\" (o padrão do app)",
    }
}

/// Quem o filtro padrão deixou de fora e por quê (`hiddenParts` da
/// interface): primeiro os que não pagam proventos, depois as respostas.
fn hidden(page: &CandidatesDto, paying: bool) -> Value {
    let facets = &page.facets;
    let (not_paying, out) = if paying {
        (
            facets.total.saturating_sub(facets.paying),
            &facets.answers_out_paying,
        )
    } else {
        (0, &facets.answers_out)
    };
    json!({
        "total": page.total.saturating_sub(page.matched),
        "not_paying": not_paying,
        "with_no": out.with_no,
        "no_criteria": out.no_criteria,
    })
}

fn class_json(page: &CandidatesDto, narrowed: bool, income: bool) -> Value {
    let class = page.asset_class;
    let seen = (page.page.saturating_sub(1)).saturating_mul(page.page_size) + page.rows.len();
    json!({
        "asset_class": class.as_str(),
        "class_name": class.screen_name(),
        "criteria_count": page.criteria_count,
        "total": page.total,
        "matched": page.matched,
        "members": page.members,
        "eligible": page.eligible,
        "excluded": page.excluded,
        "incomplete": page.incomplete,
        "in_portfolio": page.facets.in_portfolio,
        "hidden": narrowed.then(|| hidden(page, income)),
        "page": page.page,
        "rows": page.rows.iter().map(row_json).collect::<Vec<_>>(),
        "more": seen < page.matched,
    })
}

/// O texto de fora, curto e numa linha.
fn outside(text: &str) -> Value {
    json!(short_text(text, NAME_MAX))
}

/// Uma linha da régua, sem o que é só da tela.
fn row_json(r: &CandidateDto) -> Value {
    let mut skipped = as_json(&r.skipped_reason);
    if let Some(segment) = skipped
        .get("segment")
        .and_then(Value::as_str)
        .map(str::to_owned)
    {
        skipped["segment"] = outside(&segment);
    }
    json!({
        "symbol": r.symbol,
        "market": r.market,
        "name": outside(&r.name),
        "segment": r.segment.as_deref().map_or(Value::Null, outside),
        "in_portfolio": r.in_portfolio,
        "needs_study": r.needs_study,
        "status": r.status,
        "rank": r.rank,
        "weight_percent": optional_number(r.weight_percent),
        "excluded_reason": r.excluded_reason,
        "skipped_reason": skipped,
        "payer": r.payer,
        "criteria": r.criteria.as_ref().map(|c| json!({
            "yes": c.yes, "no": c.no, "no_data": c.no_data,
            "adherence_percent": optional_number(c.adherence_percent),
            "coverage_percent": optional_number(c.coverage_percent),
            "sufficient": c.sufficient,
        })),
        "yield_percent": optional_number(r.income.yield_percent),
        "yield_12m_percent": optional_number(r.income.yield_12m_percent),
        "liquidity": optional_number(r.liquidity),
        "price": optional_number(r.price),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_classes_with_a_ruler() {
        assert_eq!(class_of(None).unwrap(), None);
        assert_eq!(
            class_of(Some("br_reits")).unwrap(),
            Some(AssetClass::BrReits)
        );
        let refused = class_of(Some("crypto")).unwrap_err();
        assert!(refused.message.contains("br_stocks, br_reits"));
        assert!(class_of(Some("nada")).is_err());
    }

    #[test]
    fn the_page_is_checked() {
        assert_eq!(page_of(None).unwrap(), 1);
        assert_eq!(page_of(Some(3)).unwrap(), 3);
        assert!(page_of(Some(0)).is_err());
        assert!(page_of(Some(1001)).is_err());
    }

    #[test]
    fn the_filter_in_words() {
        assert!(filter_name(true, true).starts_with("Todos"));
        assert!(filter_name(false, true).contains("paga proventos"));
        assert!(!filter_name(false, false).contains("paga"));
    }
}
