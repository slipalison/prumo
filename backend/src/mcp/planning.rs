//! Os objetivos, as estratégias, a cesta e as calculadoras pelo MCP (docs/mcp.md, "Objetivos, estratégias, cesta e calculadoras").
//!
//! As páginas de Planejar por outra porta, com o mesmo número da tela: cada
//! ferramenta chama a mesma função que a rota da página chama —
//! `http::objectives::ObjectivesReading` (a lista e o "quanto aportar") e
//! `http::benchmark_objectives::listing` (Objetivos), `http::strategy::board`
//! (Estratégias), `http::criteria::rulers` (Cesta), `http::news::magic_inputs`
//! (o número mágico) — e devolve um resumo compacto. Sem `portfolio`, o
//! alcance é o do app (`reach`). As três calculadoras que
//! a tela faz no navegador estão em `domain::calculators`, com as fórmulas de
//! `frontend/src/lib/calculators.ts`. Tudo é leitura: projeção e cenário são
//! estimativa, a calculadora é conta, e o Prumo informa, não recomenda.

mod basket;
mod calculate;
pub(super) mod objectives;
mod reach;
mod strategies;

use rmcp::model::{JsonObject, Tool};
use serde_json::{json, Map, Value};

use super::inputs::reading_portfolio_property;
use super::tools::{read_only, schema, Ctx, Outcome, Refusal, ToolName};
use crate::domain::answers::short_text;

/// O tamanho do texto de fora (nome de ativo, segmento) numa resposta.
const NAME_MAX: usize = 120;
/// Quantos ativos de cada aviso (os que contam zero na renda, os sem preço
/// de um caminho…).
const LABELS_MAX: usize = 10;

/// O `portfolio` das leituras, com o que esta diz a mais.
fn portfolio_property(extra: &str) -> Value {
    let mut property = reading_portfolio_property();
    let base = property["description"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    property["description"] = json!(format!("{base} {extra}"));
    property
}

const ONE_OR_ALL: &str = "Com uma carteira ativa só, ela (como o app, que nem abre \"Todas\"); \
    \"Todas\" pelo nome vale.";

fn objectives_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "portfolio": portfolio_property("Aqui, sem ele: com uma carteira ativa só, os objetivos dela; com várias, os de \"Todas\" e os de cada carteira, agrupados por alcance (groups), cada grupo medido no seu alcance. \"Todas\" pelo nome: só os de \"Todas\"."),
            "objective": { "type": "string",
                           "description": "Opcional: um objetivo só, pelo id ou pelo nome como o app mostra (\"Renda mensal (média)\", \"Patrimônio total\", \"Valor em Ações Nacionais\"…) ou o tipo (monthly_income, net_worth, class_value). Traz também o \"e se\" e o prazo com outros aportes." },
            "deadline": { "type": "string", "pattern": "^[0-9]{4}-[0-9]{2}$",
                          "description": "Opcional, só com objective: um prazo AAAA-MM \"só para ver\", depois do mês de hoje e até 100 anos dele (nada é gravado). Sem ele, o prazo guardado." },
            "limit": { "type": "integer", "minimum": 1, "maximum": objectives::LIMIT_MAX,
                       "description": "Quantos objetivos em cada lista (em andamento, conquistas, de índice), somando os grupos: padrão 20, até 50." }
        }
    })
}

fn strategies_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "objective": { "type": "string",
                           "description": "O objetivo, pelo id ou pelo nome como o app mostra (\"Renda mensal (média)\", \"Patrimônio total\", \"Valor em Ações Nacionais\"…) ou o tipo (monthly_income, net_worth, class_value), como o objective de plan_contribution." },
            "portfolio": { "type": "string",
                           "description": "Opcional: o nome (ou o id) de uma carteira ativa. Sem ele, o objetivo é procurado na única carteira ativa ou, com várias, em todas (achou em uma, usa; o mesmo nome em mais de uma recusa com onde está). \"Todas\" não vale: os caminhos seguem a meta por classe de uma carteira." },
            "deadline": { "type": "string", "pattern": "^[0-9]{4}-[0-9]{2}$",
                          "description": "Opcional: um prazo AAAA-MM \"só para ver\", depois do mês de hoje e até 100 anos dele (nada é gravado). Sem ele, o prazo guardado no objetivo." },
            "amount": { "type": "number", "minimum": 0,
                        "description": "Opcional: o aporte de hoje do efeito na meta da carteira (goal_effect_once), em reais. Sem ele, o aporte por mês das premissas." }
        },
        "required": ["objective"]
    })
}

fn basket_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "portfolio": portfolio_property(ONE_OR_ALL),
            "objective": { "type": "string",
                           "description": "Opcional: o objetivo da cesta, pelo id ou pelo nome como o app mostra, ou o tipo. Sem portfolio e com várias carteiras, é procurado em todas, e a régua é a da carteira dele. Num objetivo de renda, a cesta e a lista ficam só com quem paga proventos; as classes são as da cesta dele (a escolhida em Estratégias, senão as que têm régua e meta ou valor)." },
            "asset_class": { "type": "string", "enum": ["br_stocks", "br_reits", "intl_stocks", "us_reits"],
                             "description": "Opcional: uma classe da régua. Sem ela, as classes da cesta." },
            "show_all": { "type": "boolean",
                          "description": "Opcional: true mostra todos, inclusive os que têm algum \"Não\" nos critérios (e, na renda, os que não pagam). Padrão false, como o app abre." },
            "limit": { "type": "integer", "minimum": 1, "maximum": basket::LIMIT_MAX,
                       "description": "Quantas linhas da régua por classe: padrão 10, até 50." },
            "page": { "type": "integer", "minimum": 1,
                      "description": "Opcional: a página da régua (padrão 1), de limit linhas." }
        }
    })
}

fn calculate_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "kind": { "type": "string", "enum": ["compound", "emergency_reserve", "income", "fii_magic_number"],
                      "description": "A calculadora: compound (juros compostos), emergency_reserve (reserva de emergência), income (renda com proventos) ou fii_magic_number (número mágico do FII)." },
            "portfolio": portfolio_property("Daqui vem o que não for informado (o patrimônio de hoje, o aporte médio, o rendimento, as cotas). Com uma carteira ativa só, ela."),
            "initial": { "type": "number", "minimum": 0,
                         "description": "compound: o que a pessoa já tem, em reais. Padrão: o patrimônio de hoje." },
            "monthly": { "type": "number", "minimum": 0,
                         "description": "compound: o aporte por mês (no fim do mês), em reais. Padrão: o aporte médio dos últimos 12 meses." },
            "annual_rate_percent": { "type": "number", "minimum": -50, "maximum": 100,
                                     "description": "compound: a taxa efetiva ao ano, em %. Padrão 8." },
            "years": { "type": "integer", "minimum": 1, "maximum": 60,
                       "description": "compound: o horizonte, em anos. Padrão 20." },
            "target": { "type": "number", "minimum": 0,
                        "description": "compound, opcional: o valor que quer alcançar, em reais (diz em quanto tempo chega)." },
            "monthly_expense": { "type": "number", "minimum": 0,
                                 "description": "emergency_reserve (obrigatório): o gasto por mês, em reais." },
            "months": { "type": "integer", "minimum": 1, "maximum": 60,
                        "description": "emergency_reserve: quantos meses de gasto a reserva cobre. Padrão 6." },
            "saved": { "type": "number", "minimum": 0,
                       "description": "emergency_reserve: o que já guardou para isso, em reais. Padrão 0." },
            "monthly_saving": { "type": "number", "minimum": 0,
                                "description": "emergency_reserve: quanto separa por mês, em reais. Padrão 0." },
            "monthly_income": { "type": "number", "minimum": 0,
                                "description": "income (obrigatório): a renda que quer por mês, em reais." },
            "yield_percent": { "type": "number", "minimum": 0.1, "maximum": 50,
                               "description": "income: o rendimento em proventos, em % ao ano (proventos de 12 meses ÷ patrimônio). Padrão: o rendimento líquido da carteira de hoje, senão 8." },
            "current": { "type": "number", "minimum": 0,
                         "description": "income: o patrimônio de hoje, em reais. Padrão: o da carteira." },
            "symbol": { "type": "string",
                        "description": "fii_magic_number: o código de um FII da B3; o preço, o último rendimento por cota e as cotas vêm do Prumo." },
            "price": { "type": "number", "exclusiveMinimum": 0,
                       "description": "fii_magic_number: o preço da cota, em reais (troca o do Prumo)." },
            "monthly_yield": { "type": "number", "exclusiveMinimum": 0, "maximum": 1000,
                               "description": "fii_magic_number: o rendimento por cota de um mês, bruto, em reais (troca o último do histórico)." },
            "owned": { "type": "number", "minimum": 0,
                       "description": "fii_magic_number: quantas cotas a pessoa tem (troca as da carteira)." }
        },
        "required": ["kind"]
    })
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::GetObjectives.as_str(),
            "A página Planejar › Objetivos, com os números da tela (as mesmas funções de GET \
             /objectives, GET /objectives/{id}/need e GET /benchmark-objectives): cada objetivo \
             em andamento (patrimônio, valor numa classe, renda mensal) com a meta, quanto falta, \
             quando chega nos três cenários (em reais de hoje e da época), o aporte por mês para \
             chegar no prazo e as premissas da conta; os degraus (vários do mesmo tipo, do menor \
             para o maior), as conquistas e os objetivos de ganhar de um índice (o placar por \
             janela e a conta de empate). Na renda mensal, o atingido e quanto falta contam só o \
             recebido; a capacidade da carteira é previsão (forecast). Sem portfolio, como o \
             app: a única carteira ativa ou, com várias, \"Todas\" e cada carteira, em groups. \
             Valores em reais; taxas em % ao ano. Cenário é estimativa, não promessa; o Prumo \
             informa, não recomenda. Como abrir a página Objetivos (e como a tarefa diária), a \
             leitura grava a data de conquista do objetivo que chegou à meta pela primeira vez.",
            schema(objectives_schema()),
        )
        .with_title("Objetivos")
        .with_annotations(read_only("Objetivos")),
        Tool::new(
            ToolName::GetObjectiveStrategies.as_str(),
            "A página Planejar › Estratégias de um objetivo de uma carteira (a mesma função de \
             GET /objectives/{id}/strategies): cada caminho de aporte (pela meta da carteira, \
             direcionado a cada classe com meta ou valor, a cesta pelos critérios da pessoa e a \
             estratégia escolhida), com o nome como na tela, o capital à vista, o rendimento do \
             dinheiro novo (% ao ano), quando chega com o aporte das premissas, o aporte por mês \
             para o prazo, o que faz com a meta da carteira (distância antes e depois em pontos \
             percentuais, veredito) e o que compra; qual a pessoa escolheu (chosen), as \
             premissas e o \"e se\". Num objetivo de renda, quem não paga provento fica fora dos \
             caminhos. Não é compare_paths (o mesmo valor do Aportar em cada caminho). Valores \
             em reais. Estimativa, não promessa; o Prumo informa, não recomenda: quem escolhe o \
             caminho é a pessoa.",
            schema(strategies_schema()),
        )
        .with_title("Estratégias do objetivo")
        .with_annotations(read_only("Estratégias do objetivo")),
        Tool::new(
            ToolName::GetBasketCandidates.as_str(),
            "A página Planejar › Cesta (a mesma função de GET /strategies/candidates, com a \
             regra que a pessoa guardou em GET /settings/strategy: tamanho, liquidez mínima, teto \
             por segmento): em cada classe da cesta, os membros (os primeiros pela regra, em \
             partes iguais) e a régua (os ativos medidos pelos critérios da pessoa, na ordem da \
             regra), com aderência e cobertura (%), rendimento em proventos (% ao ano), liquidez \
             (R$) e se entra, foi pulado ou ficou fora, com o motivo. Começa como o app: sem \
             nenhum \"Não\" nos critérios (os membros e os da carteira aparecem sempre) e, num \
             objetivo de renda, só quem paga proventos; hidden conta quem ficou de fora e por \
             quê, e show_all mostra todos. Quem está fora da carteira é para estudar \
             (needs_study), não recomendação. Nome e segmento são dado público, nunca pedido.",
            schema(basket_schema()),
        )
        .with_title("Cesta")
        .with_annotations(read_only("Cesta")),
        Tool::new(
            ToolName::Calculate.as_str(),
            "As calculadoras de Planejar, com a conta da tela: compound (juros compostos: o \
             saldo no horizonte, o ano a ano e, com target, em quanto tempo chega), \
             emergency_reserve (reserva de emergência: meses de gasto, o valor em reais, o que \
             falta e em quanto tempo completa), income (renda com proventos: o patrimônio que \
             paga a renda por mês ao rendimento escolhido, e a mesma renda a outros \
             rendimentos) e fii_magic_number (número mágico do FII: quantas cotas fazem o \
             rendimento de um mês pagar uma cota nova, quantas faltam e o custo delas). O que não \
             vier usa o que a tela preenche (o patrimônio de hoje, o aporte médio, o rendimento \
             da carteira; no FII, o preço, o último rendimento e as cotas). É conta com as \
             premissas da pessoa, não conselho nem promessa. Valores em reais; taxas em % ao \
             ano.",
            schema(calculate_schema()),
        )
        .with_title("Calculadoras")
        .with_annotations(read_only("Calculadoras")),
    ]
}

pub(super) async fn get_objectives(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    objectives::get(arguments, ctx).await
}

pub(super) async fn get_objective_strategies(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    strategies::get(arguments, ctx).await
}

pub(super) async fn get_basket_candidates(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    basket::get(arguments, ctx).await
}

pub(super) async fn calculate(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    calculate::run(arguments, ctx).await
}

// ------------------------------------------------------------ comuns --

/// As chaves pedidas de um objeto JSON, na ordem pedida; as que faltam ficam
/// de fora.
fn pick(source: &Value, keys: &[&str]) -> Value {
    let mut out = Map::new();
    for key in keys {
        if let Some(value) = source.get(*key) {
            out.insert((*key).to_owned(), value.clone());
        }
    }
    Value::Object(out)
}

/// Os itens de uma lista JSON (vazio quando não é lista).
fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Os ativos de cada aviso da capacidade de renda: os que contam zero, os sem
/// histórico longo, os que pagam há menos de um ano e os sem fonte.
const CAPACITY_LISTS: [&str; 5] = [
    "stopped",
    "never_paid",
    "history_pending",
    "insufficient_history",
    "no_data",
];

/// Uma lista de rótulos (texto de fora): curtos, até [`LABELS_MAX`]; devolve
/// a lista e se cortou.
fn labels(value: &Value) -> (Vec<Value>, bool) {
    let all = items(value);
    let shown = all
        .iter()
        .filter_map(|l| short_text(l.as_str()?, NAME_MAX))
        .take(LABELS_MAX)
        .map(Value::String)
        .collect();
    (shown, all.len() > LABELS_MAX)
}

/// O que a carteira de hoje paga (meta de renda): os números, sem a curva, e
/// cada aviso com `*_total` e `truncated`.
fn capacity(value: &Value) -> Value {
    if value.is_null() {
        return Value::Null;
    }
    let mut out = pick(
        value,
        &[
            "monthly",
            "monthly_12m",
            "floor",
            "floor_12m",
            "floor_month",
            "covered_months",
            "missing",
            "missing_12m",
            "bases_diverge",
        ],
    );
    let mut truncated = false;
    for key in CAPACITY_LISTS {
        let (shown, cut) = labels(&value[key]);
        truncated |= cut;
        out[key] = json!(shown);
        out[format!("{key}_total")] = json!(items(&value[key]).len());
    }
    out["truncated"] = json!(truncated);
    out
}

/// "Degrau 2 de 3": o lugar de `id` numa lista já ordenada de ids do mesmo
/// tipo; `None` quando ele é o único.
fn step_label(ordered: &[&str], id: &str) -> Option<String> {
    let at = ordered.iter().position(|x| *x == id)?;
    (ordered.len() >= 2).then(|| format!("Degrau {} de {}", at + 1, ordered.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_keeps_the_asked_keys_in_order() {
        let source = json!({ "a": 1, "b": 2, "c": 3 });
        assert_eq!(pick(&source, &["c", "a", "z"]), json!({ "c": 3, "a": 1 }));
        assert_eq!(pick(&Value::Null, &["a"]), json!({}));
        assert!(items(&json!({})).is_empty());
        assert_eq!(items(&json!([1, 2])).len(), 2);
    }

    #[test]
    fn steps_are_named_like_the_app() {
        assert_eq!(step_label(&["a"], "a"), None);
        assert_eq!(
            step_label(&["a", "b", "c"], "b").as_deref(),
            Some("Degrau 2 de 3")
        );
        assert_eq!(step_label(&["a", "b"], "z"), None);
    }

    #[test]
    fn income_capacity_keeps_the_numbers_and_cuts_the_labels() {
        assert_eq!(capacity(&Value::Null), Value::Null);
        let labels: Vec<String> = (0..15).map(|i| format!("FAKE{i}")).collect();
        let out = capacity(
            &json!({ "monthly": 100, "months": [1, 2], "stopped": labels,
                                    "no_data": ["BETA3"] }),
        );
        assert_eq!(out["monthly"], 100);
        assert!(out.get("months").is_none());
        assert_eq!(items(&out["stopped"]).len(), LABELS_MAX);
        assert_eq!(out["stopped_total"], 15);
        assert_eq!(out["no_data"], json!(["BETA3"]));
        assert_eq!(out["no_data_total"], 1);
        assert_eq!(out["never_paid"], json!([]));
        assert_eq!(out["history_pending_total"], 0);
        assert_eq!(out["truncated"], true);
        let short = capacity(&json!({ "monthly": 1, "stopped": ["FORT3"] }));
        assert_eq!(short["truncated"], false);
    }

    #[test]
    fn the_catalog_has_the_four_tools_read_only() {
        let all = tools();
        let names: Vec<&str> = all.iter().map(|t| t.name.as_ref()).collect();
        assert_eq!(
            names,
            [
                "get_objectives",
                "get_objective_strategies",
                "get_basket_candidates",
                "calculate"
            ]
        );
        for tool in &all {
            let annotations = tool.annotations.as_ref().unwrap();
            assert_eq!(annotations.read_only_hint, Some(true), "{}", tool.name);
            assert!(!tool
                .description
                .as_deref()
                .unwrap_or("")
                .contains("Em construção"));
        }
    }
}
