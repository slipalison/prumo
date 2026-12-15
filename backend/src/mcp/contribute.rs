//! O cálculo do Aportar pelo MCP (docs/mcp.md, "Ferramentas"): o plano do
//! aporte (`plan_contribution`, o "Calcular" da tela) e o mesmo valor em cada
//! caminho (`compare_paths`, o painel "O mesmo valor em cada caminho"). São
//! leituras: as mesmas funções de `POST /plans` e `POST /plans/paths`
//! (`http::strategy::plan` e `http::strategy::same_amount`), com o mesmo
//! número da tela, e nada é gravado. O plano é a conta da meta que a pessoa
//! definiu (ou do caminho que ela pediu), nunca conselho; o que ela de fato
//! comprou se registra com `register_contribution`.

use std::collections::HashMap;

use rmcp::model::{JsonObject, Tool};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::inputs::{self, number, optional_number, PortfolioRef};
use super::portfolio::ceiling_json;
use super::tools::{args, read_only, schema, Ctx, Outcome, Refusal, ToolName};
use crate::domain::answers::short_text;
use crate::domain::asset_class::AssetClass;
use crate::domain::ceiling::Ceiling;
use crate::domain::income::ObjectiveKind;
use crate::domain::projection::goal::IncomeMode;
use crate::http::dto::{decimal, PlanItemDto};
use crate::http::references::CeilingDto;
use crate::http::strategy::{
    self, PathsRequest, PlanAsk, PlanSources, Planned, ShareRequest, StrategyRequest,
};
use crate::store::answers::market_text;
use crate::store::{Objective, StrategyKind};

/// O tamanho do texto de fora (nome de ativo) numa resposta.
const NAME_MAX: usize = 120;
/// O nome da cesta, igual em toda tela (`BASKET_NAME` da interface).
const BASKET_NAME: &str = "Cesta pelos seus critérios";
/// O nome do caminho pela meta (`pathName` da interface).
const BALANCED_NAME: &str = "Pela meta da carteira";

/// Por que o plano pede uma carteira só: a mesma regra da rota
/// (`WritablePortfolio`), com o motivo para o assistente repassar.
const ONE_PORTFOLIO: &str = "O cálculo do aporte vale para uma carteira só, como no Aportar: ele \
    segue a meta por classe e o limite por ativo daquela carteira, e \"Todas\" não tem meta \
    própria.";

/// O que o assistente precisa saber para ler o plano sem tomá-lo por conselho.
const PLAN_NOTE: &str = "Só cálculo: nada foi gravado. O plano é a conta da meta por classe que \
    a pessoa definiu (ou do caminho que ela pediu), não conselho: o Prumo informa, não \
    recomenda. amount = invested + change (o troco do arredondamento para cotas inteiras) + \
    unallocated (sem destino; o motivo está em notices). Valores em reais; percentuais em %; a \
    distância da meta (goal_effect) em pontos percentuais. Para registrar o que a pessoa de fato \
    comprou: register_contribution (escrita, com a confirmação dela), com a quantidade e o \
    preço pago de cada item.";

const PATHS_NOTE: &str = "Só cálculo: nada foi gravado. Cada caminho é o plano do Prumo para o \
    mesmo valor, na ordem fixa do quadro de Estratégias; o Prumo informa, não recomenda: quem \
    escolhe o caminho é a pessoa. goal_effect: investido, sem destino, a distância da meta da \
    carteira antes e depois (pontos percentuais), o veredito e a renda que entra. O plano de um \
    caminho, item a item, é plan_contribution; o registro do que foi comprado, \
    register_contribution.";

fn share_item() -> Value {
    json!({
        "type": "object",
        "properties": {
            "asset_class": { "type": "string",
                             "enum": ["br_stocks", "br_reits", "intl_stocks", "us_reits", "crypto", "fixed_income", "intl_fixed_income"] },
            "share": { "type": "number", "exclusiveMinimum": 0, "maximum": 100,
                       "description": "A parte da classe, em %, com até duas casas." }
        },
        "required": ["asset_class", "share"]
    })
}

fn common_properties() -> serde_json::Map<String, Value> {
    let value = json!({
        "amount": { "type": "number", "minimum": 0,
                    "description": "O valor do aporte, em reais." },
        "portfolio": { "type": "string",
                       "description": "O nome (ou o id) de uma carteira ativa. Obrigatório quando a pessoa tem mais de uma. \"Todas\" não vale: o cálculo segue a meta por classe e o limite por ativo de uma carteira." },
        "objective": { "type": "string",
                       "description": "Opcional: o objetivo do aporte, pelo id ou pelo nome como o app mostra (\"Renda mensal (média)\", \"Renda mensal (todo mês)\", \"Patrimônio total\", \"Valor em Ações Nacionais\"…), ou o tipo (monthly_income, net_worth, class_value). Num objetivo de renda, quem não paga provento fica fora." }
    });
    match value {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    }
}

fn plan_schema() -> Value {
    let mut properties = common_properties();
    properties.insert(
        "strategy".to_owned(),
        json!({ "type": "string", "enum": ["balanced", "directed", "basket"],
                "description": "O caminho: balanced (padrão, pela meta da carteira), directed (direcionado às classes de classes) ou basket (a cesta pelos critérios da pessoa; sem classes, as que servem à cesta e têm meta ou valor, com as partes pela meta)." }),
    );
    properties.insert(
        "classes".to_owned(),
        json!({ "type": "array", "items": share_item(), "minItems": 1, "maxItems": 7,
                "description": "No direcionado (obrigatório) e na cesta (opcional): as classes e a parte de cada uma, somando 100." }),
    );
    json!({ "type": "object", "properties": properties, "required": ["amount"] })
}

fn paths_schema() -> Value {
    let mut properties = common_properties();
    properties.insert(
        "mix".to_owned(),
        json!({ "type": "array", "items": share_item(), "minItems": 1, "maxItems": 7,
                "description": "Opcional: o direcionado sob medida (classes e partes, somando 100), que entra por último." }),
    );
    properties.insert(
        "basket".to_owned(),
        json!({ "type": "array", "items": share_item(), "minItems": 1, "maxItems": 7,
                "description": "Opcional: as classes da cesta e as partes; sem elas, as que servem à cesta e têm meta ou valor, pela meta." }),
    );
    json!({ "type": "object", "properties": properties, "required": ["amount"] })
}

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::PlanContribution.as_str(),
            "O cálculo do Aportar, o mesmo da tela (a mesma função de POST /plans): para um \
             valor numa carteira, quanto vai para cada ativo pela meta por classe que a pessoa \
             definiu (ou direcionado às classes que ela pedir, ou pela cesta dos critérios \
             dela), com o efeito na meta da carteira (distância antes e depois), nos objetivos \
             e nos objetivos de ganhar de um índice, a renda estimada, o troco, o que ficou sem \
             destino e o motivo (notices) e, na cesta, os membros de fora da carteira para \
             estudar (study, sem valor). Cada item traz símbolo, nome, classe, quantidade, \
             preço, valor e o teto da pessoa (ou, sem teto, as referências de preço). Só \
             cálculo: nada é gravado. O Prumo informa, não recomenda: o plano é a conta da meta \
             da pessoa, não conselho. Para registrar o que ela de fato comprou, \
             register_contribution (escrita, com a confirmação dela).",
            schema(plan_schema()),
        )
        .with_title("Calcular o aporte")
        .with_annotations(read_only("Calcular o aporte")),
        Tool::new(
            ToolName::ComparePaths.as_str(),
            "O mesmo valor em cada caminho, como o painel do Aportar (a mesma função de POST \
             /plans/paths): pela meta da carteira, direcionado a cada classe com meta ou \
             valor, a cesta pelos critérios da pessoa e, com mix, o sob medida, nessa ordem \
             fixa, cada um com o nome e o efeito na meta da carteira (investido, sem destino, \
             distância antes e depois, veredito, renda que entra). Só cálculo: nada é gravado. \
             O Prumo informa, não recomenda: quem escolhe o caminho é a pessoa. O plano de um \
             caminho, item a item, é plan_contribution; o registro do que foi comprado, \
             register_contribution (escrita, com a confirmação dela).",
            schema(paths_schema()),
        )
        .with_title("Comparar caminhos do aporte")
        .with_annotations(read_only("Comparar caminhos do aporte")),
    ]
}

// ------------------------------------------------------------ carteira --

/// O pedido quer dizer "Todas" (quando nenhuma carteira se chama assim).
pub(super) fn means_all(raw: &str) -> bool {
    matches!(
        raw.trim().to_lowercase().as_str(),
        "todas" | "all" | "todas as carteiras"
    )
}

/// A carteira do cálculo: a pedida; sem pedido, a única ativa. "Todas", ou
/// nenhuma com mais de uma ativa, recusa com o motivo e os nomes.
fn plan_portfolio(active: &[PortfolioRef], raw: Option<&str>) -> Result<PortfolioRef, Refusal> {
    one_portfolio(active, raw, ONE_PORTFOLIO)
}

/// Uma carteira só, pelo motivo `why` (o Aportar, as Estratégias): a
/// pedida; sem pedido, a única ativa. "Todas", ou nenhuma com mais de uma
/// ativa, recusa com o motivo e os nomes.
pub(super) fn one_portfolio(
    active: &[PortfolioRef],
    raw: Option<&str>,
    why: &str,
) -> Result<PortfolioRef, Refusal> {
    let all = raw.is_some_and(means_all);
    match inputs::pick_portfolio(active, raw) {
        Ok(Some(chosen)) => return Ok(chosen),
        Ok(None) => {}
        Err(_) if all => {}
        Err(refusal) => return Err(refusal),
    }
    if let (false, [only]) = (all, active) {
        return Ok(only.clone());
    }
    let outcome = if all {
        "refused_invalid"
    } else {
        "refused_ambiguous"
    };
    Err(Refusal::new(
        outcome,
        format!(
            "{why} Pergunte qual e mande portfolio com o nome: {}.",
            inputs::names(active)
        ),
    ))
}

// ------------------------------------------------------------ objetivo --

/// O nome do objetivo como o app mostra (`objectiveName` da interface).
pub(super) fn objective_name(objective: &Objective) -> String {
    match (objective.kind, objective.asset_class) {
        (ObjectiveKind::ClassValue, Some(class)) => format!("Valor em {}", class.screen_name()),
        (ObjectiveKind::MonthlyIncome, _) => match objective.income_mode.unwrap_or_default() {
            IncomeMode::Floor => "Renda mensal (todo mês)".to_owned(),
            IncomeMode::Average => "Renda mensal (média)".to_owned(),
        },
        _ => "Patrimônio total".to_owned(),
    }
}

/// Um objetivo que o aporte alcança: o da carteira ou o de "Todas".
#[derive(Debug)]
pub(super) struct Reached {
    pub(super) objective: Objective,
    pub(super) scope: &'static str,
    pub(super) name: String,
    /// A carteira do objetivo, quando a busca passou por mais de uma (as
    /// leituras de Planejar sem `portfolio`).
    pub(super) portfolio: Option<PortfolioRef>,
}

impl Reached {
    /// O objetivo, com o nome do app e o alcance (`portfolio` ou `all`).
    pub(super) fn new(objective: Objective, scope: &'static str) -> Self {
        Self {
            name: objective_name(&objective),
            objective,
            scope,
            portfolio: None,
        }
    }

    /// O objetivo de uma carteira dita pelo nome.
    pub(super) fn of_portfolio(objective: Objective, portfolio: &PortfolioRef) -> Self {
        Self {
            portfolio: Some(portfolio.clone()),
            ..Self::new(objective, "portfolio")
        }
    }

    fn active(&self) -> bool {
        self.objective.achieved_at.is_none()
    }

    pub(super) fn json(&self) -> Value {
        let mut out = json!({
            "id": self.objective.id,
            "name": self.name,
            "kind": self.objective.kind.as_str(),
            "target": number(self.objective.target),
            "scope": self.scope,
        });
        if let Some(portfolio) = &self.portfolio {
            out["portfolio"] = portfolio.json();
        }
        out
    }

    /// "Renda mensal (média), meta 500, da carteira, id …".
    fn line(&self) -> String {
        let place = match (self.scope, &self.portfolio) {
            ("all", _) => "de \"Todas\"".to_owned(),
            (_, Some(portfolio)) => format!("da carteira {}", portfolio.name),
            _ => "da carteira".to_owned(),
        };
        format!(
            "{}, meta {}, {place}, id {}",
            self.name,
            self.objective.target.normalize(),
            self.objective.id
        )
    }
}

/// Os objetivos que um aporte na carteira alcança: os dela e os de "Todas".
pub(super) async fn reached(
    ctx: &Ctx<'_>,
    portfolio: &PortfolioRef,
) -> Result<Vec<Reached>, Refusal> {
    Ok(
        strategy::objectives_in_reach(ctx.store, ctx.user, portfolio.id)
            .await?
            .into_iter()
            .map(|(objective, scope)| Reached::new(objective, scope))
            .collect(),
    )
}

fn lines(list: &[&Reached]) -> String {
    list.iter().map(|r| r.line()).collect::<Vec<_>>().join("; ")
}

/// O objetivo pedido: pelo id (conquistado inclusive, como na rota), ou pelo
/// nome ou tipo entre os em andamento. Nenhum ou mais de um recusa com a lista.
fn pick_objective<'a>(reached: &'a [Reached], raw: &str) -> Result<&'a Reached, Refusal> {
    pick_objective_in(reached, raw, "nesta carteira nem em \"Todas\"")
}

/// O mesmo, com o lugar da busca na frase de quem não foi encontrado
/// (`place`: "nesta carteira nem em \"Todas\"", "em \"Todas\"").
pub(super) fn pick_objective_in<'a>(
    reached: &'a [Reached],
    raw: &str,
    place: &str,
) -> Result<&'a Reached, Refusal> {
    let found: Vec<&Reached> = match raw.parse::<Uuid>() {
        Ok(id) => reached.iter().filter(|r| r.objective.id == id).collect(),
        Err(_) => {
            let lower = raw.to_lowercase();
            reached
                .iter()
                .filter(|r| r.active())
                .filter(|r| r.name.to_lowercase() == lower || r.objective.kind.as_str() == lower)
                .collect()
        }
    };
    match found.as_slice() {
        [only] => Ok(only),
        [] => {
            let active: Vec<&Reached> = reached.iter().filter(|r| r.active()).collect();
            let known = if active.is_empty() {
                format!("A pessoa não tem objetivo em andamento {place}.")
            } else {
                format!("Os objetivos em andamento: {}.", lines(&active))
            };
            Err(Refusal::new(
                "refused_not_found",
                format!("Objetivo \"{raw}\" não encontrado {place}. {known}"),
            ))
        }
        several => Err(Refusal::new(
            "refused_ambiguous",
            format!(
                "Mais de um objetivo atende \"{raw}\": {}. Pergunte qual e mande objective com o id.",
                lines(several)
            ),
        )),
    }
}

/// O objetivo do pedido, se veio.
fn chosen_objective<'a>(
    reached: &'a [Reached],
    raw: Option<&str>,
) -> Result<Option<&'a Reached>, Refusal> {
    raw.map(str::trim)
        .filter(|r| !r.is_empty())
        .map(|r| pick_objective(reached, r))
        .transpose()
}

// ------------------------------------------------------------- caminho --

/// A classe no nome do caminho: "FIIs" (como a pessoa fala), o resto pelo
/// nome da Carteira (`pathClassName` da interface).
fn path_class_name(class: AssetClass) -> &'static str {
    if class == AssetClass::BrReits {
        "FIIs"
    } else {
        class.screen_name()
    }
}

/// `60%`, `33,33%`: a parte de uma classe, sem casas à toa.
fn share_text(share: f64) -> String {
    if share.fract().abs() < f64::EPSILON {
        format!("{share:.0}%")
    } else {
        format!("{share:.2}%").replace('.', ",")
    }
}

/// O nome do caminho de uma estratégia como a API a devolve, igual na tela
/// (`pathName` da interface).
pub(super) fn path_name(strategy: &Value) -> String {
    match strategy["kind"].as_str() {
        Some("basket") => BASKET_NAME.to_owned(),
        Some("directed") => {
            let shares: Vec<(AssetClass, f64)> = strategy["classes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| {
                    Some((
                        AssetClass::parse(c["asset_class"].as_str()?)?,
                        c["share"].as_f64()?,
                    ))
                })
                .collect();
            match shares.as_slice() {
                [(class, _)] => format!("Direcionado a {}", path_class_name(*class)),
                _ => format!(
                    "Direcionado: {}",
                    shares
                        .iter()
                        .map(|(c, s)| format!("{} {}", path_class_name(*c), share_text(*s)))
                        .collect::<Vec<_>>()
                        .join(" · ")
                ),
            }
        }
        _ => BALANCED_NAME.to_owned(),
    }
}

// --------------------------------------------------------------- plano --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanArgs {
    #[serde(deserialize_with = "decimal")]
    amount: Decimal,
    portfolio: Option<String>,
    strategy: Option<StrategyKind>,
    classes: Option<Vec<ShareRequest>>,
    objective: Option<String>,
}

/// Um item do plano: o ativo, a compra e o teto da pessoa (o mesmo que o
/// motor usou) ou, sem teto, as referências de preço.
fn item_json(item: &PlanItemDto, ceiling: Option<Ceiling>) -> Value {
    let market = item.asset_class.market_of(item.listed_on_b3, item.treasury);
    json!({
        "symbol": item.symbol,
        "market": market_text(market),
        "name": short_text(&item.display_name, NAME_MAX),
        "asset_class": item.asset_class.as_str(),
        "quantity": number(item.quantity),
        "unit_price": number(item.unit_price),
        "value": number(item.value),
        "divisible": item.divisible,
        "class_percent_after": number(item.class_percent_after),
        "estimated_monthly_income": optional_number(item.estimated_monthly_income),
        "ceiling": ceiling.and_then(CeilingDto::of).as_ref().map(ceiling_json),
        "price_references": item.price_references,
    })
}

/// O nome de texto de fora (o membro da cesta) curto e numa linha.
fn shorten_names(list: &mut Value) {
    for entry in list.as_array_mut().into_iter().flatten() {
        let name = entry["name"].as_str().and_then(|n| short_text(n, NAME_MAX));
        entry["name"] = json!(name);
    }
}

/// O plano como o assistente lê: o de `POST /plans` (o mesmo número), com os
/// itens pelo símbolo e o teto, o nome do caminho e o de cada objetivo.
fn plan_json(portfolio: &PortfolioRef, planned: &Planned, reached: &[Reached]) -> Value {
    let names: HashMap<String, &str> = reached
        .iter()
        .map(|r| (r.objective.id.to_string(), r.name.as_str()))
        .collect();
    let name_of = |id: &Value| id.as_str().and_then(|id| names.get(id).copied());
    let mut out = json!(planned.dto);
    out["items"] = planned
        .dto
        .plan
        .items
        .iter()
        .map(|item| item_json(item, planned.ceilings.get(&item.asset_id).copied()))
        .collect();
    let path = path_name(&out["strategy"]);
    let objective = name_of(&out["strategy"]["objective_id"]);
    out["strategy"]["name"] = json!(path);
    out["strategy"]["objective"] = json!(objective);
    for effect in out["objective_effects"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        let name = name_of(&effect["objective_id"]);
        effect["name"] = json!(name);
    }
    shorten_names(&mut out["study"]);
    out["calculation_only"] = json!(true);
    out["portfolio"] = portfolio.json();
    out["note"] = json!(PLAN_NOTE);
    out
}

pub(super) async fn plan_contribution(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: PlanArgs = args(arguments)?;
    let active = inputs::active_portfolios(ctx).await?;
    let portfolio = plan_portfolio(&active, a.portfolio.as_deref())?;
    let reached = reached(ctx, &portfolio).await?;
    let objective_id = chosen_objective(&reached, a.objective.as_deref())?.map(|r| r.objective.id);
    let ask = match (a.strategy.unwrap_or(StrategyKind::Balanced), a.classes) {
        (StrategyKind::Basket, None) => PlanAsk::DefaultBasket { objective_id },
        (kind, classes) => PlanAsk::Request(Some(StrategyRequest {
            kind,
            classes,
            objective_id,
        })),
    };
    let sources = PlanSources {
        store: ctx.store,
        income: &ctx.services.income,
    };
    let planned = strategy::plan(sources, ctx.user, portfolio.id, a.amount, ask).await?;
    let mut outcome = Outcome::ok(plan_json(&portfolio, &planned, &reached));
    outcome.count = Some(u32::try_from(planned.dto.plan.items.len()).unwrap_or(u32::MAX));
    Ok(outcome)
}

// ------------------------------------------------------------ caminhos --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PathsArgs {
    #[serde(deserialize_with = "decimal")]
    amount: Decimal,
    portfolio: Option<String>,
    objective: Option<String>,
    mix: Option<Vec<ShareRequest>>,
    basket: Option<Vec<ShareRequest>>,
}

pub(super) async fn compare_paths(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: PathsArgs = args(arguments)?;
    let active = inputs::active_portfolios(ctx).await?;
    let portfolio = plan_portfolio(&active, a.portfolio.as_deref())?;
    let reached = reached(ctx, &portfolio).await?;
    let objective = chosen_objective(&reached, a.objective.as_deref())?;
    let body = PathsRequest {
        amount: a.amount,
        mix: a.mix,
        basket: a.basket,
        objective_id: objective.map(|r| r.objective.id),
    };
    let dto = strategy::same_amount(ctx.store, ctx.user, portfolio.id, body).await?;
    let mut out = json!(dto);
    let mut count = 0u32;
    for path in out["paths"].as_array_mut().into_iter().flatten() {
        let name = path_name(&path["strategy"]);
        path["name"] = json!(name);
        count += 1;
    }
    out["calculation_only"] = json!(true);
    out["portfolio"] = portfolio.json();
    out["objective"] = objective.map_or(Value::Null, Reached::json);
    out["note"] = json!(PATHS_NOTE);
    let mut outcome = Outcome::ok(out);
    outcome.count = Some(count);
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::portfolio::PortfolioId;
    use crate::store::ObjectivePremises;
    use rust_decimal_macros::dec;
    use time::OffsetDateTime;

    fn portfolio(n: u128, name: &str) -> PortfolioRef {
        PortfolioRef {
            id: PortfolioId(Uuid::from_u128(n)),
            name: name.to_owned(),
        }
    }

    fn objective(
        n: u128,
        kind: ObjectiveKind,
        class: Option<AssetClass>,
        mode: Option<IncomeMode>,
    ) -> Objective {
        Objective {
            id: Uuid::from_u128(n),
            kind,
            asset_class: class,
            target: dec!(500),
            premises: ObjectivePremises::default(),
            income_mode: mode,
            target_date: None,
            achieved_at: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    fn reached_of(list: Vec<Objective>) -> Vec<Reached> {
        list.into_iter()
            .map(|objective| Reached::new(objective, "portfolio"))
            .collect()
    }

    #[test]
    fn the_plan_needs_one_portfolio_and_says_why() {
        let one = [portfolio(1, "Única")];
        assert_eq!(plan_portfolio(&one, None).unwrap(), one[0]);
        let all = plan_portfolio(&one, Some("Todas")).unwrap_err();
        assert_eq!(all.outcome, "refused_invalid");
        assert!(all.message.contains("uma carteira só"), "{}", all.message);
        let two = [portfolio(1, "Longo prazo"), portfolio(2, "Renda")];
        let missing = plan_portfolio(&two, None).unwrap_err();
        assert_eq!(missing.outcome, "refused_ambiguous");
        assert!(missing.message.contains("Longo prazo, Renda"));
        assert_eq!(plan_portfolio(&two, Some("renda")).unwrap(), two[1]);
        assert_eq!(
            plan_portfolio(&two, Some("Outra")).unwrap_err().outcome,
            "refused_not_found"
        );
        // Uma carteira chamada "Todas" é ela mesma.
        let named = [portfolio(1, "Todas"), portfolio(2, "Renda")];
        assert_eq!(plan_portfolio(&named, Some("todas")).unwrap(), named[0]);
    }

    #[test]
    fn objectives_are_named_like_the_app() {
        let names: Vec<String> = [
            objective(1, ObjectiveKind::MonthlyIncome, None, None),
            objective(
                2,
                ObjectiveKind::MonthlyIncome,
                None,
                Some(IncomeMode::Floor),
            ),
            objective(3, ObjectiveKind::NetWorth, None, None),
            objective(
                4,
                ObjectiveKind::ClassValue,
                Some(AssetClass::BrStocks),
                None,
            ),
        ]
        .iter()
        .map(objective_name)
        .collect();
        assert_eq!(
            names,
            [
                "Renda mensal (média)",
                "Renda mensal (todo mês)",
                "Patrimônio total",
                "Valor em Ações Nacionais"
            ]
        );
    }

    #[test]
    fn an_objective_is_picked_by_id_name_or_kind() {
        let mut done = objective(3, ObjectiveKind::NetWorth, None, None);
        done.achieved_at = Some(OffsetDateTime::UNIX_EPOCH);
        let reached = reached_of(vec![
            objective(1, ObjectiveKind::MonthlyIncome, None, None),
            objective(
                2,
                ObjectiveKind::MonthlyIncome,
                None,
                Some(IncomeMode::Floor),
            ),
            done,
        ]);
        let id = |r: &Reached| r.objective.id;
        assert_eq!(
            id(pick_objective(&reached, "renda mensal (MÉDIA)").unwrap()),
            Uuid::from_u128(1)
        );
        // Pelo id vale o conquistado, como na rota; pelo nome, não.
        assert_eq!(
            id(pick_objective(&reached, &Uuid::from_u128(3).to_string()).unwrap()),
            Uuid::from_u128(3)
        );
        let gone = pick_objective(&reached, "Patrimônio total").unwrap_err();
        assert_eq!(gone.outcome, "refused_not_found");
        assert!(gone
            .message
            .contains("Renda mensal (todo mês), meta 500, da carteira"));
        let two = pick_objective(&reached, "monthly_income").unwrap_err();
        assert_eq!(two.outcome, "refused_ambiguous");
        assert!(two.message.contains(&Uuid::from_u128(2).to_string()));
        assert!(chosen_objective(&reached, Some("  ")).unwrap().is_none());
        let none = pick_objective(&[], "renda").unwrap_err();
        assert!(none.message.contains("não tem objetivo em andamento"));
    }

    #[test]
    fn paths_are_named_like_the_app() {
        assert_eq!(path_name(&json!({ "kind": "balanced" })), BALANCED_NAME);
        assert_eq!(path_name(&json!({ "kind": "basket" })), BASKET_NAME);
        assert_eq!(
            path_name(&json!({ "kind": "directed",
                               "classes": [{ "asset_class": "br_reits", "share": 100.0 }] })),
            "Direcionado a FIIs"
        );
        assert_eq!(
            path_name(&json!({ "kind": "directed", "classes": [
                { "asset_class": "br_stocks", "share": 66.67 },
                { "asset_class": "fixed_income", "share": 33.33 }] })),
            "Direcionado: Ações Nacionais 66,67% · Renda Fixa 33,33%"
        );
        assert_eq!(share_text(60.0), "60%");
        assert_eq!(share_text(12.5), "12,50%");
    }
}
