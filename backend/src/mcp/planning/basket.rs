//! `get_basket_candidates`: a página Planejar › Cesta. A régua de cada classe
//! sai de `http::criteria::rulers` (a mesma conta de
//! `GET /strategies/candidates`), com a regra guardada em
//! `GET /settings/strategy`; o filtro com que a página abre é o de
//! `rulerStory.ts` (`defaultFilter`): sem nenhum "Não" e, no objetivo de
//! renda, só quem paga proventos. Sem `portfolio`, o alcance é o do app
//! (`reach`); com um objetivo, a régua é a do alcance dele.

use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::{json, Value};

use super::super::inputs::{self, dto_json, optional_number, scope_json, PortfolioRef};
use super::super::tools::{args, Ctx, Outcome, Refusal};
use super::reach::{self, objective_arg, Found, Reach};
use super::NAME_MAX;
use crate::domain::answers::short_text;
use crate::domain::asset_class::AssetClass;
use crate::domain::income::ObjectiveKind;
use crate::http::criteria::{rulers, CandidateDto, CandidatesDto, CandidatesQuery, RulerClasses};

pub(super) const LIMIT_MAX: usize = 50;
const LIMIT_DEFAULT: usize = 10;
const PAGE_MAX: usize = 1000;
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

/// O objetivo pedido, procurado nos alcances, e a carteira da régua: a
/// pedida (ou a única) ou, com várias, a do objetivo; sem objetivo, "Todas".
async fn objective_in(
    ctx: &Ctx<'_>,
    reach: &Reach,
    raw: Option<&str>,
) -> Result<(Option<Found>, Option<PortfolioRef>), Refusal> {
    let Some(raw) = raw else {
        return Ok((None, reach.single().cloned()));
    };
    let mut places = reach::places(ctx, reach.searched()).await?;
    let found = reach::find(&places, raw, reach.place_text())?;
    let portfolio = match reach {
        Reach::One(p) => Some(p.clone()),
        _ => places.swap_remove(found.at).portfolio,
    };
    Ok((Some(found), portfolio))
}

/// Por que a régua não tem classe nenhuma.
fn empty_reason(portfolio: Option<&PortfolioRef>, income: bool) -> String {
    let place = portfolio.map_or_else(
        || "em \"Todas\"".to_owned(),
        |p| format!("na carteira {}", p.name),
    );
    let payers = if income {
        ", contando só quem paga proventos (o objetivo é de renda)"
    } else {
        ""
    };
    format!(
        "Nenhuma classe com régua (Ações Nacionais, FIIs, Ações Internacionais, REITs) tem meta \
         ou valor {place}{payers}, e a estratégia escolhida não é uma cesta: a cesta fica vazia, \
         como no app. Mande asset_class para ver a régua de uma classe."
    )
}

pub(in super::super) async fn get(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: Args = args(arguments)?;
    let limit = inputs::bounded("limit", a.limit, LIMIT_DEFAULT, LIMIT_MAX)?;
    let page = inputs::bounded("page", a.page, 1, PAGE_MAX)?;
    let class = class_of(a.asset_class.as_deref())?;
    let active = inputs::active_portfolios(ctx).await?;
    let reach = Reach::of(&active, a.portfolio.as_deref())?;
    let (found, portfolio) =
        objective_in(ctx, &reach, objective_arg(a.objective.as_deref())).await?;
    let scope = reach::scope_of(ctx, portfolio.as_ref()).await?;
    let income = found
        .as_ref()
        .is_some_and(|f| f.kind == ObjectiveKind::MonthlyIncome);
    let id = found.as_ref().map(|f| f.id);
    let chosen = match id {
        Some(id) => ctx.store.objective_strategies(&[id]).await?.remove(&id),
        None => None,
    };
    let classes = match class {
        Some(c) => RulerClasses::One(c),
        None => RulerClasses::Basket(chosen.as_ref()),
    };
    let query = CandidatesQuery::screen(id, !a.show_all, income, page, limit);
    let rulers = rulers(ctx.store, ctx.user, &scope, &query, classes).await?;
    let shown: usize = rulers.pages.iter().map(|p| p.rows.len()).sum();
    let mut value = json!({
        "scope": scope_json(portfolio.as_ref()),
        "objective": found.map(|f| f.json),
        "income_objective": income,
        "filter": filter_name(a.show_all, income),
        "settings": dto_json(&rulers.settings)?,
        "classes": rulers
            .pages
            .iter()
            .map(|p| class_json(p, !a.show_all, income))
            .collect::<Result<Vec<_>, _>>()?,
        "note": NOTE,
    });
    if rulers.pages.is_empty() {
        value["empty_reason"] = json!(empty_reason(portfolio.as_ref(), income));
    }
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

fn class_json(page: &CandidatesDto, narrowed: bool, income: bool) -> Result<Value, Refusal> {
    let class = page.asset_class;
    let seen = (page.page.saturating_sub(1)).saturating_mul(page.page_size) + page.rows.len();
    let rows = page
        .rows
        .iter()
        .map(row_json)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({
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
        "rows": rows,
        "more": seen < page.matched,
    }))
}

/// O texto de fora, curto e numa linha.
fn outside(text: &str) -> Value {
    json!(short_text(text, NAME_MAX))
}

/// Uma linha da régua, sem o que é só da tela.
fn row_json(r: &CandidateDto) -> Result<Value, Refusal> {
    let mut skipped = dto_json(&r.skipped_reason)?;
    if let Some(segment) = skipped
        .get("segment")
        .and_then(Value::as_str)
        .map(str::to_owned)
    {
        skipped["segment"] = outside(&segment);
    }
    Ok(json!({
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
    }))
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
    fn an_empty_basket_says_why() {
        let portfolio = PortfolioRef {
            id: crate::domain::portfolio::PortfolioId(uuid::Uuid::nil()),
            name: "Minha carteira".to_owned(),
        };
        let mine = empty_reason(Some(&portfolio), true);
        assert!(mine.contains("na carteira Minha carteira"));
        assert!(mine.contains("só quem paga proventos"));
        assert!(mine.contains("asset_class"));
        let all = empty_reason(None, false);
        assert!(all.contains("em \"Todas\""));
        assert!(!all.contains("proventos"));
    }

    #[test]
    fn the_filter_in_words() {
        assert!(filter_name(true, true).starts_with("Todos"));
        assert!(filter_name(false, true).contains("paga proventos"));
        assert!(!filter_name(false, false).contains("paga"));
    }
}
