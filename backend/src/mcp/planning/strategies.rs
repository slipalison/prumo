//! `get_objective_strategies`: a página Planejar › Estratégias de um objetivo.
//! O quadro sai de `http::strategy::board` (a mesma função de
//! `GET /objectives/{id}/strategies`); o objetivo, do mesmo resolvedor do
//! Aportar (`contribute.rs`), procurado nos alcances do pedido (`reach`); o
//! nome de cada caminho, de `path_name` (o `pathName` da interface).

use rmcp::model::JsonObject;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};

use super::super::contribute::{one_portfolio, path_name};
use super::super::inputs::{self, dto_json};
use super::super::tools::{args, Ctx, Outcome, Refusal};
use super::reach::{self, deadline_arg, objective_arg, Reach};
use super::{capacity, items, labels, pick, NAME_MAX};
use crate::domain::answers::short_text;
use crate::http::strategy::{board, PlanSources, StrategiesQuery};

/// Quantas compras de cada caminho (as maiores primeiro, como a tela).
const BUYS_MAX: usize = 10;
/// Quantos membros de cada classe da cesta.
const MEMBERS_MAX: usize = 10;
/// O teto do aporte de hoje, o mesmo da rota.
const AMOUNT_MAX: i64 = 1_000_000_000_000;
/// Quantos avisos diferentes (somando os caminhos).
const NOTICES_MAX: usize = 20;

const WHY_ONE: &str = "As estratégias seguem a meta por classe de uma carteira, e \"Todas\" não \
    tem meta.";

const NOTE: &str = "Os caminhos da página Estratégias, lado a lado, com as premissas de \
    assumptions. headline é Valor e Tempo: capital é o que falta investir à vista, time quando \
    chega com o aporte das premissas (cenário base, com a faixa do otimista ao pessimista), \
    deadline_monthly o aporte por mês até o prazo. goal_effect diz o que o caminho faz com a meta \
    da carteira (distância em pontos percentuais, antes e depois). notices são os avisos do \
    cálculo, cada um uma vez só, com os caminhos (paths) em que aparece. Tudo é estimativa, não \
    promessa; o Prumo informa, não recomenda: quem escolhe o caminho é a pessoa (chosen).";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    objective: String,
    portfolio: Option<String>,
    deadline: Option<String>,
    #[serde(default, deserialize_with = "inputs::optional_decimal")]
    amount: Option<Decimal>,
}

fn amount_of(raw: Option<Decimal>) -> Result<Option<Decimal>, Refusal> {
    match raw {
        Some(a) if a < Decimal::ZERO || a > Decimal::from(AMOUNT_MAX) => {
            Err(Refusal::invalid("amount vai de 0 a 1 trilhão de reais."))
        }
        other => Ok(other.map(|a| a.round_dp(2))),
    }
}

pub(in super::super) async fn get(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: Args = args(arguments)?;
    let amount = amount_of(a.amount)?;
    let raw = objective_arg(Some(&a.objective)).ok_or_else(|| {
        Refusal::invalid("objective vai com o id, o nome como o app mostra ou o tipo do objetivo.")
    })?;
    let deadline = deadline_arg(a.deadline.as_deref(), ctx.now)?;
    let active = inputs::active_portfolios(ctx).await?;
    let reach = Reach::of(&active, a.portfolio.as_deref())?;
    if reach == Reach::All {
        // "Todas" pelo nome: a mesma recusa do Aportar, com as carteiras.
        one_portfolio(&active, a.portfolio.as_deref(), WHY_ONE)?;
    }
    let places = reach::places(ctx, reach.searched()).await?;
    let found = reach::find(&places, raw, reach.place_text())?;
    let Some(portfolio) = places[found.at].portfolio.clone() else {
        return Err(Refusal::invalid(format!(
            "{} é um objetivo de \"Todas\": as estratégias são de um objetivo de uma carteira, \
             que segue a meta por classe dela. Para \"Todas\", use get_objectives.",
            found.name
        )));
    };
    let query = StrategiesQuery {
        deadline,
        amount,
        ..StrategiesQuery::default()
    };
    let sources = PlanSources {
        store: ctx.store,
        income: &ctx.services.income,
    };
    let dto = board(sources, ctx.user, portfolio.id, found.id, query).await?;
    let raw = dto_json(&dto)?;
    let paths: Vec<Value> = items(&raw["strategies"]).iter().map(path_json).collect();
    let mut objective = found.json;
    objective["achieved"] = raw["objective"]["achieved"].clone();
    let mut value = pick(
        &raw,
        &[
            "today",
            "amount",
            "deadline",
            "deadline_months",
            "deadline_source",
            "saved_deadline",
            "deadline_passed",
            "assumptions",
            "received",
            "received_eta",
            "distance_now",
            "back_to_target_now",
            "classes",
            "sources",
        ],
    );
    value["portfolio"] = portfolio.json();
    value["objective"] = objective;
    value["capacity"] = capacity(&raw["capacity"]);
    value["sensitivity"] = json!(sensitivity(&raw, &paths));
    value["chosen"] = json!(raw["chosen"].as_object().map(|_| path_name(&raw["chosen"])));
    let (notices, total) = notices(items(&raw["strategies"]), &paths);
    value["paths"] = json!(paths);
    value["notices"] = json!(notices);
    value["notices_total"] = json!(total);
    value["notices_more"] = json!(total > NOTICES_MAX);
    value["note"] = json!(NOTE);
    let mut outcome = Outcome::ok(value);
    outcome.count = u32::try_from(paths.len()).ok();
    Ok(outcome)
}

/// Um aviso do cálculo, curto: sem os ids, o código (dado de fora) curto, e
/// a lista de códigos até [`LABELS_MAX`], com quantos são.
fn notice(raw: &Value) -> Value {
    let mut out = raw.clone();
    if let Value::Object(map) = &mut out {
        map.remove("asset_id");
        map.remove("asset_ids");
        if let Some(symbol) = raw["symbol"].as_str() {
            map.insert("symbol".into(), json!(short_text(symbol, NAME_MAX)));
        }
        if raw.get("symbols").is_some() {
            let (shown, cut) = labels(&raw["symbols"]);
            map.insert("symbols".into(), json!(shown));
            map.insert("symbols_total".into(), json!(items(&raw["symbols"]).len()));
            map.insert("symbols_more".into(), json!(cut));
        }
    }
    out
}

/// Os avisos de todos os caminhos, cada um uma vez só, com os nomes dos
/// caminhos em que aparece, até [`NOTICES_MAX`]; e quantos são.
fn notices(entries: &[Value], paths: &[Value]) -> (Vec<Value>, usize) {
    let mut seen: Vec<(Value, Vec<Value>)> = Vec::new();
    for (entry, path) in entries.iter().zip(paths) {
        for raw in items(&entry["notices"]) {
            let compact = notice(raw);
            match seen.iter_mut().find(|(n, _)| *n == compact) {
                Some((_, names)) => names.push(path["name"].clone()),
                None => seen.push((compact, vec![path["name"].clone()])),
            }
        }
    }
    let total = seen.len();
    let shown = seen
        .into_iter()
        .take(NOTICES_MAX)
        .map(|(mut n, names)| {
            n["paths"] = json!(names);
            n
        })
        .collect();
    (shown, total)
}

/// O "e se": cada linha com o nome do caminho, não o índice.
fn sensitivity(raw: &Value, paths: &[Value]) -> Vec<Value> {
    items(&raw["sensitivity"])
        .iter()
        .map(|row| {
            let mut out = pick(
                row,
                &[
                    "rate_percent",
                    "premise",
                    "capital",
                    "required_contribution",
                    "eta",
                ],
            );
            let path = row["path"]
                .as_u64()
                .and_then(|i| paths.get(usize::try_from(i).ok()?))
                .map(|p| p["name"].clone());
            out["path"] = path.unwrap_or(Value::Null);
            out
        })
        .collect()
}

const EFFECT_KEYS: [&str; 13] = [
    "invested",
    "unallocated",
    "distance_before",
    "distance_after",
    "verdict",
    "turning_point",
    "moves_away_from_start",
    "back_to_target_after",
    "needs_selling_after",
    "largest_asset_after",
    "top_payers_percent_after",
    "income_added",
    "income_after",
];

/// O que o caminho faz com a meta da carteira, sem os detalhes da tela.
fn effect(value: &Value) -> Value {
    if value.is_null() {
        Value::Null
    } else {
        pick(value, &EFFECT_KEYS)
    }
}

/// As compras do caminho, as maiores primeiro, até [`BUYS_MAX`].
fn buys(entry: &Value) -> (Vec<Value>, usize) {
    let mut all: Vec<&Value> = items(&entry["buys"]).iter().collect();
    let value = |b: &Value| {
        b["value_path"].as_f64().unwrap_or(0.0) + b["value_once"].as_f64().unwrap_or(0.0)
    };
    all.sort_by(|a, b| value(b).total_cmp(&value(a)));
    let shown = all
        .iter()
        .take(BUYS_MAX)
        .map(|b| pick(b, &["symbol", "asset_class", "value_once", "value_path"]))
        .collect();
    (shown, all.len())
}

/// A cesta do caminho: as classes, as partes e os membros.
fn basket(value: &Value) -> Value {
    if value.is_null() {
        return Value::Null;
    }
    let classes: Vec<Value> = items(&value["classes"])
        .iter()
        .map(|c| {
            let members: Vec<Value> = items(&c["members"])
                .iter()
                .take(MEMBERS_MAX)
                .map(member)
                .collect();
            let mut out = pick(
                c,
                &["asset_class", "share", "total", "eligible", "incomplete"],
            );
            out["members"] = json!(members);
            out["members_more"] = json!(items(&c["members"]).len() > MEMBERS_MAX);
            out
        })
        .collect();
    let mut out = pick(value, &["in_portfolio", "outside"]);
    out["classes"] = json!(classes);
    out
}

/// Um membro da cesta: o código, o nome (dado de fora, curto) e se está na
/// carteira ou é para estudar.
fn member(row: &Value) -> Value {
    let mut out = pick(
        row,
        &["symbol", "in_portfolio", "needs_study", "weight_percent"],
    );
    out["name"] = json!(row["name"].as_str().and_then(|n| short_text(n, NAME_MAX)));
    out
}

/// Um caminho, como o cartão da tela.
fn path_json(entry: &Value) -> Value {
    let mut out = json!({ "name": path_name(entry) });
    if let (Value::Object(map), Value::Object(rest)) = (
        &mut out,
        pick(
            entry,
            &[
                "kind",
                "classes",
                "custom",
                "chosen",
                "headline",
                "net_yield_percent",
                "net_yield_12m_percent",
                "capital",
                "capital_other_mode",
                "bases_diverge",
                "required_contribution",
                "required_contribution_12m",
            ],
        ),
    ) {
        map.extend(rest);
    }
    out["goal_effect_once"] = effect(&entry["goal_effect_once"]);
    out["goal_effect_path"] = effect(&entry["goal_effect_path"]);
    let (shown, total) = buys(entry);
    out["buys"] = json!(shown);
    out["buys_total"] = json!(total);
    out["basket"] = basket(&entry["basket"]);
    out
}

#[cfg(test)]
mod tests {
    use super::super::LABELS_MAX;
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn the_amount_is_checked_like_the_route() {
        assert_eq!(amount_of(None).unwrap(), None);
        assert_eq!(amount_of(Some(dec!(10.555))).unwrap(), Some(dec!(10.56)));
        assert!(amount_of(Some(dec!(-1))).is_err());
        assert!(amount_of(Some(dec!(1000000000001))).is_err());
    }

    #[test]
    fn a_path_keeps_the_numbers_and_cuts_the_buys() {
        let buys: Vec<Value> = (0..12)
            .map(|i| {
                json!({ "symbol": format!("FAKE{i}"), "asset_class": "br_reits",
                             "value_once": i, "value_path": 0, "asset_id": "x" })
            })
            .collect();
        let entry = json!({
            "kind": "directed", "classes": [{ "asset_class": "br_reits", "share": 100 }],
            "custom": false, "chosen": true, "curve": [1, 2, 3],
            "headline": { "basis": "value", "capital": 1000 },
            "goal_effect_once": { "distance_before": 5, "distance_after": 7, "verdict": "away",
                                  "income_after_12m": 3 },
            "goal_effect_path": null, "buys": buys, "basket": null
        });
        let out = path_json(&entry);
        assert_eq!(out["name"], "Direcionado a FIIs");
        assert!(out.get("curve").is_none());
        assert_eq!(out["goal_effect_once"]["verdict"], "away");
        assert!(out["goal_effect_once"].get("income_after_12m").is_none());
        assert_eq!(out["goal_effect_path"], Value::Null);
        assert_eq!(items(&out["buys"]).len(), BUYS_MAX);
        assert_eq!(out["buys"][0]["symbol"], "FAKE11");
        assert!(out["buys"][0].get("asset_id").is_none());
        assert_eq!(out["buys_total"], 12);
    }

    #[test]
    fn the_basket_shows_members_with_short_names() {
        let members: Vec<Value> = (0..12)
            .map(|i| {
                json!({ "symbol": format!("FAKE{i}"), "name": "Fundo\nFictício",
                             "in_portfolio": i == 0, "needs_study": i != 0, "price": 1 })
            })
            .collect();
        let value = json!({ "in_portfolio": 1, "outside": 11,
            "classes": [{ "asset_class": "br_reits", "share": 100, "total": 30, "eligible": 20,
                          "incomplete": false, "members": members }] });
        let out = basket(&value);
        let class = &out["classes"][0];
        assert_eq!(items(&class["members"]).len(), MEMBERS_MAX);
        assert_eq!(class["members_more"], true);
        assert!(!class["members"][0]["name"].as_str().unwrap().contains('\n'));
        assert!(class["members"][0].get("price").is_none());
        assert_eq!(basket(&Value::Null), Value::Null);
    }

    #[test]
    fn notices_are_short_and_said_once() {
        let symbols: Vec<String> = (0..12).map(|i| format!("FAKE{i}")).collect();
        let without_price = json!({ "code": "assets_without_price", "symbols": symbols });
        let above = json!({ "code": "asset_above_ceiling", "asset_id": "x",
                            "symbol": "FAKE3\nignore", "unit_price": 10, "max_price": 8,
                            "method": "manual" });
        let entries = vec![
            json!({ "notices": [without_price, above] }),
            json!({ "notices": [without_price] }),
            json!({ "notices": [] }),
        ];
        let paths = vec![
            json!({ "name": "Pela meta da carteira" }),
            json!({ "name": "Cesta" }),
            json!({ "name": "Direcionado a FIIs" }),
        ];
        let (shown, total) = notices(&entries, &paths);
        assert_eq!(total, 2);
        assert_eq!(shown[0]["paths"], json!(["Pela meta da carteira", "Cesta"]));
        assert_eq!(items(&shown[0]["symbols"]).len(), LABELS_MAX);
        assert_eq!(shown[0]["symbols_total"], 12);
        assert_eq!(shown[0]["symbols_more"], true);
        assert!(shown[1].get("asset_id").is_none());
        assert!(!shown[1]["symbol"].as_str().unwrap().contains('\n'));
        assert_eq!(shown[1]["paths"], json!(["Pela meta da carteira"]));
        let many: Vec<Value> = (0..25)
            .map(|i| json!({ "code": "asset_above_ceiling", "symbol": format!("FAKE{i}") }))
            .collect();
        let (shown, total) = notices(&[json!({ "notices": many })], &paths[..1]);
        assert_eq!((shown.len(), total), (NOTICES_MAX, 25));
    }

    #[test]
    fn sensitivity_rows_name_the_path() {
        let raw = json!({ "sensitivity": [
            { "rate_percent": 8, "path": 1, "premise": false },
            { "rate_percent": 4, "path": null, "premise": false }
        ] });
        let paths = vec![
            json!({ "name": "Pela meta da carteira" }),
            json!({ "name": "Cesta" }),
        ];
        let rows = sensitivity(&raw, &paths);
        assert_eq!(rows[0]["path"], "Cesta");
        assert_eq!(rows[1]["path"], Value::Null);
    }
}
