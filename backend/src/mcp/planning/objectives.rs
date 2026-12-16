//! `get_objectives`: a página Planejar › Objetivos. A lista e o "quanto
//! aportar para chegar no prazo" saem de `http::objectives::ObjectivesReading`
//! (a mesma leitura de `GET /objectives` e `GET /objectives/{id}/need`, uma
//! por alcance) e os de ganhar de um índice de
//! `http::benchmark_objectives::listing` (a de `GET /benchmark-objectives`).
//! A ordem, os degraus e as conquistas seguem `steps.ts` e `benchmarkStory.ts`
//! da interface.

use std::cmp::Ordering;

use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use time::{OffsetDateTime, UtcOffset};

use super::super::contribute::{objective_name, path_name};
use super::super::inputs::{self, dto_json, scope_json};
use super::super::tools::{args, Ctx, Outcome, Refusal};
use super::reach::{self, deadline_arg, objective_arg, Place, Reach};
use super::{capacity, items, pick, step_label};
use crate::domain::income::today_in_brazil;
use crate::domain::portfolio::Scope;
use crate::http::benchmark_objectives;
use crate::http::objectives::ObjectivesReading;
use crate::store::Objective;

pub(super) const LIMIT_MAX: usize = 50;
const LIMIT_DEFAULT: usize = 20;

const NOTE: &str = "Os números da página Objetivos. Projeção e cenário (scenarios, forecast, \
    received_eta, need) são estimativa com as premissas de assumptions, não promessa; o passado \
    não garante o futuro. Na renda mensal, current, percent e missing contam o recebido (basis \
    received); só quando nada foi recebido ainda entra a estimativa (basis estimate), que é \
    previsão. need.required_contribution é o aporte por mês para chegar no prazo em cada \
    cenário, em reais de hoje (today) e da época (nominal). Cada grupo (groups) é um alcance, \
    \"Todas\" ou uma carteira, medido nele. Como abrir a página, a leitura grava a data de \
    conquista do objetivo que chegou à meta pela primeira vez. O Prumo informa, não recomenda.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    portfolio: Option<String>,
    objective: Option<String>,
    deadline: Option<String>,
    limit: Option<usize>,
}

/// Um objetivo: o guardado (o tipo, a meta, as datas) e o avaliado (o JSON
/// da rota, com os números da tela).
struct Row<'a> {
    stored: &'a Objective,
    json: &'a Value,
}

impl Row<'_> {
    fn active(&self) -> bool {
        self.json["status"] == "active"
    }

    fn same_kind(&self, other: &Row<'_>) -> bool {
        self.stored.kind == other.stored.kind && self.stored.asset_class == other.stored.asset_class
    }

    fn id(&self) -> String {
        self.stored.id.to_string()
    }
}

/// Junta o avaliado ao guardado pelo id, na ordem da rota.
fn joined<'a>(stored: &'a [Objective], list: &'a [Value]) -> Vec<Row<'a>> {
    list.iter()
        .filter_map(|json| {
            let id = json["id"].as_str()?;
            let stored = stored.iter().find(|o| o.id.to_string() == id)?;
            Some(Row { stored, json })
        })
        .collect()
}

fn by_target(a: &Row<'_>, b: &Row<'_>) -> Ordering {
    a.stored.target.cmp(&b.stored.target)
}

/// Os do mesmo tipo (este incluído), do menor valor para o maior (`sameKind`).
fn same_kind<'r, 'a>(row: &Row<'_>, all: &'r [Row<'a>]) -> Vec<&'r Row<'a>> {
    let mut steps: Vec<&Row<'a>> = all.iter().filter(|o| o.same_kind(row)).collect();
    steps.sort_by(|a, b| by_target(a, b).then(a.stored.created_at.cmp(&b.stored.created_at)));
    steps
}

/// "Degrau 2 de 3" entre os do mesmo tipo (`stepLabel`).
fn step_of(row: &Row<'_>, all: &[Row<'_>]) -> Option<String> {
    let ids: Vec<String> = same_kind(row, all).iter().map(|o| o.id()).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    step_label(&ids, &row.id())
}

/// Os em andamento na ordem da tela: os do mesmo tipo juntos, do menor para o
/// maior; os tipos na ordem em que aparecem (`orderedActive`).
fn ordered_active<'r, 'a>(all: &'r [Row<'a>]) -> Vec<&'r Row<'a>> {
    let active: Vec<&Row<'a>> = all.iter().filter(|o| o.active()).collect();
    let mut out: Vec<&Row<'a>> = Vec::with_capacity(active.len());
    for row in &active {
        if out.iter().any(|o| o.same_kind(row)) {
            continue;
        }
        let mut kind: Vec<&Row<'a>> = active
            .iter()
            .copied()
            .filter(|o| o.same_kind(row))
            .collect();
        kind.sort_by(|a, b| by_target(a, b));
        out.extend(kind);
    }
    out
}

/// As conquistas, da mais recente para a mais antiga (`orderedConquests`).
fn ordered_conquests<'r, 'a>(all: &'r [Row<'a>]) -> Vec<&'r Row<'a>> {
    let mut out: Vec<&Row<'a>> = all.iter().filter(|o| !o.active()).collect();
    out.sort_by_key(|o| std::cmp::Reverse(o.stored.achieved_at));
    out
}

/// Os meses inteiros entre a criação e a conquista (`monthsBetween`).
fn months_between(from: OffsetDateTime, to: OffsetDateTime) -> i32 {
    let (a, b) = (from.to_offset(UtcOffset::UTC), to.to_offset(UtcOffset::UTC));
    let months = (b.year() - a.year()) * 12 + i32::from(u8::from(b.month()))
        - i32::from(u8::from(a.month()));
    if b.day() < a.day() {
        months - 1
    } else {
        months
    }
}

/// O objetivo pelo nome, com o resto dos campos.
fn named(row: &Row<'_>, keys: &[&str]) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("id".into(), row.json["id"].clone());
    out.insert("name".into(), json!(objective_name(row.stored)));
    if let Value::Object(rest) = pick(row.json, keys) {
        out.extend(rest);
    }
    out
}

/// O "quanto aportar para chegar no prazo" (`ObjectiveNeed`); `detail` traz o
/// "e se" (a taxa) e o prazo com outros aportes.
fn need_json(need: &Value, detail: bool) -> Value {
    let mut keys = vec![
        "deadline",
        "deadline_source",
        "deadline_passed",
        "months",
        "missing",
        "required_contribution",
        "times_average",
    ];
    if detail {
        keys.extend([
            "measure",
            "saved_deadline",
            "target_nominal_today",
            "missing_nominal",
            "sensitivity",
            "months_by_contribution",
        ]);
    }
    pick(need, &keys)
}

/// Um objetivo em andamento, como o cartão da tela.
fn active_json(row: &Row<'_>, all: &[Row<'_>], need: &Value, detail: bool) -> Value {
    let mut out = named(
        row,
        &[
            "kind",
            "asset_class",
            "income_mode",
            "target",
            "target_date",
            "current",
            "percent",
            "basis",
            "missing",
            "income_received_closed",
            "received_eta",
            "created_at",
        ],
    );
    out.insert("step".into(), json!(step_of(row, all)));
    let scenarios = &row.json["scenarios"];
    let (key, value) = if scenarios.is_null() {
        ("projection", row.json["projection"].clone())
    } else {
        ("scenarios", scenarios.clone())
    };
    out.insert(key.into(), value);
    out.insert("forecast".into(), capacity(&row.json["income_capacity"]));
    out.insert("assumptions".into(), row.json["assumptions"].clone());
    out.insert("need".into(), need_json(need, detail));
    let strategy = &row.json["strategy"];
    let chosen = (!strategy.is_null()).then(|| path_name(strategy));
    out.insert("chosen_strategy".into(), json!(chosen));
    if detail {
        out.insert("saved_premises".into(), row.json["premises"].clone());
    }
    Value::Object(out)
}

/// Uma conquista: quando, quanto levou e o próximo degrau (`conquestRows`).
fn conquest_json(row: &Row<'_>, all: &[Row<'_>]) -> Value {
    let mut out = named(
        row,
        &[
            "kind",
            "asset_class",
            "income_mode",
            "target",
            "received_at_achievement",
        ],
    );
    out.insert("step".into(), json!(step_of(row, all)));
    let achieved = row.stored.achieved_at;
    out.insert(
        "achieved_on".into(),
        json!(achieved.map(|at| today_in_brazil(at).to_string())),
    );
    let took = achieved.map(|at| months_between(row.stored.created_at, at).max(0));
    out.insert("took_months".into(), json!(took));
    let next = same_kind(row, all)
        .into_iter()
        .find(|o| o.active() && o.stored.target > row.stored.target);
    let next = next.map(|o| Value::Object(named(o, &["target", "missing"])));
    out.insert("next_step".into(), next.unwrap_or(Value::Null));
    Value::Object(out)
}

// ------------------------------------------------- ganhar de um índice --

const INDEX_ORDER: [&str; 5] = ["cdi", "ipca", "ibov", "ifix", "sp500_brl"];

/// Um número do objetivo sem zeros à toa: `110`, `2,5` (`amount`).
fn amount(value: f64) -> String {
    if value.fract() == 0.0 {
        return format!("{value:.0}");
    }
    let text = format!("{value:.2}").replace('.', ",");
    text.strip_suffix('0').unwrap_or(&text).to_owned()
}

/// "Ganhar de 110% do CDI", "Ganhar do IPCA + 6% ao ano", "Ganhar do
/// Ibovespa" (`benchmarkName`).
pub(in super::super) fn benchmark_name(label: &str, rule: &str, value: f64) -> String {
    if rule == "percent_of" {
        return format!("Ganhar de {}% do {label}", amount(value));
    }
    if value == 0.0 {
        return format!("Ganhar do {label}");
    }
    let sign = if value > 0.0 { "+" } else { "−" };
    format!("Ganhar do {label} {sign} {}% ao ano", amount(value.abs()))
}

fn index_rank(b: &Value) -> usize {
    let code = b["index_code"].as_str().unwrap_or("");
    INDEX_ORDER
        .iter()
        .position(|c| *c == code)
        .unwrap_or(INDEX_ORDER.len())
}

/// Na ordem da tela: o índice, a regra, o valor (`orderedBenchmarks`).
fn ordered_benchmarks(list: &[Value]) -> Vec<&Value> {
    let mut out: Vec<&Value> = list.iter().collect();
    out.sort_by(|a, b| {
        index_rank(a)
            .cmp(&index_rank(b))
            .then_with(|| a["rule"].as_str().cmp(&b["rule"].as_str()))
            .then_with(|| {
                let (x, y) = (a["value"].as_f64(), b["value"].as_f64());
                x.partial_cmp(&y).unwrap_or(Ordering::Equal)
            })
    });
    out
}

fn same_benchmark(a: &Value, b: &Value) -> bool {
    a["index_code"] == b["index_code"] && a["rule"] == b["rule"]
}

fn benchmark_json(b: &Value, ordered: &[&Value]) -> Value {
    let label = b["index_label"].as_str().unwrap_or("");
    let rule = b["rule"].as_str().unwrap_or("");
    let value = b["value"].as_f64().unwrap_or(0.0);
    let ids: Vec<&str> = ordered
        .iter()
        .filter(|o| same_benchmark(o, b))
        .filter_map(|o| o["id"].as_str())
        .collect();
    let windows: Vec<Value> = items(&b["windows"])
        .iter()
        .map(|w| {
            pick(
                w,
                &[
                    "window",
                    "state",
                    "from",
                    "to",
                    "portfolio_return_percent",
                    "index_return_percent",
                    "target_return_percent",
                    "excess_percent",
                    "excess_annual_percent",
                    "percent_of_index",
                    "verdict",
                    "catch_up_12m_percent",
                ],
            )
        })
        .collect();
    let mut out = pick(b, &["id"]);
    out["name"] = json!(benchmark_name(label, rule, value));
    out["step"] = json!(step_label(&ids, b["id"].as_str().unwrap_or("")));
    if let Value::Object(rest) = pick(
        b,
        &[
            "index_code",
            "rule",
            "value",
            "main_window",
            "status",
            "achieved_at",
            "achievement",
            "series_start",
            "break_even",
        ],
    ) {
        if let Value::Object(map) = &mut out {
            map.extend(rest);
        }
    }
    out["windows"] = json!(windows);
    out
}

/// Os objetivos de ganhar de um índice, na ordem da tela, até `take`; e
/// quantos são.
fn benchmark_items(list: &Value, take: usize) -> (Vec<Value>, usize) {
    let all = items(&list["objectives"]);
    let ordered = ordered_benchmarks(all);
    let shown = ordered
        .iter()
        .take(take)
        .map(|b| benchmark_json(b, &ordered))
        .collect();
    (shown, all.len())
}

// ------------------------------------------------------------ a tool --

pub(in super::super) async fn get(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: Args = args(arguments)?;
    let limit = inputs::bounded("limit", a.limit, LIMIT_DEFAULT, LIMIT_MAX)?;
    let objective = objective_arg(a.objective.as_deref());
    let deadline = deadline_arg(a.deadline.as_deref(), ctx.now)?;
    if deadline.is_some() && objective.is_none() {
        return Err(Refusal::invalid(
            "deadline vai junto com objective: o prazo \"só para ver\" é de um objetivo.",
        ));
    }
    let active = inputs::active_portfolios(ctx).await?;
    let reach = Reach::of(&active, a.portfolio.as_deref())?;
    let (mut value, shown) = match objective {
        Some(raw) => (one(ctx, &reach, raw, deadline.as_deref()).await?, 1),
        None => every_group(ctx, &reach, limit).await?,
    };
    value["note"] = json!(NOTE);
    let mut outcome = Outcome::ok(value);
    outcome.count = u32::try_from(shown).ok();
    Ok(outcome)
}

/// Um objetivo só, procurado nos alcances, com o "e se" e o prazo pedido "só
/// para ver"; a conquista, com quando e quanto levou.
async fn one(
    ctx: &Ctx<'_>,
    reach: &Reach,
    raw: &str,
    deadline: Option<&str>,
) -> Result<Value, Refusal> {
    let mut places = reach::places(ctx, reach.searched()).await?;
    let found = reach::find(&places, raw, reach.place_text())?;
    let Place {
        scope,
        portfolio,
        stored,
    } = places.swap_remove(found.at);
    let income = &ctx.services.income;
    let mut reading = ObjectivesReading::with(ctx.store, income, ctx.user, &scope, stored).await?;
    let listing = dto_json(&reading.listing().await?)?;
    let stored = reading.stored().to_vec();
    let rows = joined(&stored, items(&listing["objectives"]));
    let row = rows
        .iter()
        .find(|r| r.stored.id == found.id)
        .ok_or_else(|| Refusal::new("refused_not_found", "Objetivo não encontrado."))?;
    let objective = if row.active() {
        let need = dto_json(&reading.need(found.id, deadline).await?)?;
        active_json(row, &rows, &need, true)
    } else if deadline.is_some() {
        return Err(Refusal::invalid(
            "Esse objetivo já foi conquistado: não há prazo a simular.",
        ));
    } else {
        conquest_json(row, &rows)
    };
    Ok(json!({
        "scope": scope_json(portfolio.as_ref()),
        "premises": listing["defaults"],
        "objective": objective,
    }))
}

/// Quanto ainda cabe em cada lista, somando os grupos.
struct Budget {
    objectives: usize,
    conquests: usize,
    benchmarks: usize,
}

/// Quantos há em cada lista, somando os grupos, e quantos saíram.
#[derive(Default)]
struct Totals {
    objectives: usize,
    conquests: usize,
    benchmarks: usize,
    shown: usize,
}

/// Cada alcance da lista num grupo, com o teto contando o total.
async fn every_group(
    ctx: &Ctx<'_>,
    reach: &Reach,
    limit: usize,
) -> Result<(Value, usize), Refusal> {
    let places = reach::places(ctx, reach.listed()).await?;
    let mut budget = Budget {
        objectives: limit,
        conquests: limit,
        benchmarks: limit,
    };
    let mut totals = Totals::default();
    let mut groups = Vec::with_capacity(places.len());
    for place in places {
        groups.push(group(ctx, place, &mut budget, &mut totals).await?);
    }
    let value = json!({
        "groups": groups,
        "objectives_total": totals.objectives,
        "objectives_more": totals.objectives > limit,
        "conquests_total": totals.conquests,
        "conquests_more": totals.conquests > limit,
        "benchmarks_total": totals.benchmarks,
        "benchmarks_more": totals.benchmarks > limit,
    });
    Ok((value, totals.shown))
}

/// Um alcance: os objetivos (medidos nele) e os de ganhar de um índice.
async fn group(
    ctx: &Ctx<'_>,
    place: Place,
    budget: &mut Budget,
    totals: &mut Totals,
) -> Result<Value, Refusal> {
    let Place {
        scope,
        portfolio,
        stored,
    } = place;
    let mut out = objectives_of(ctx, &scope, stored, budget, totals).await?;
    let list = benchmark_objectives::listing(ctx.store, ctx.user, &scope, None).await?;
    let list = dto_json(&list)?;
    let (shown, total) = benchmark_items(&list, budget.benchmarks);
    budget.benchmarks -= shown.len();
    totals.benchmarks += total;
    totals.shown += shown.len();
    out["scope"] = scope_json(portfolio.as_ref());
    out["benchmarks"] = json!(shown);
    out["benchmark_forward"] = list["forward"].clone();
    out["fixed_share_percent"] = list["fixed_share_percent"].clone();
    Ok(out)
}

/// Os em andamento (com o aporte para o prazo) e as conquistas de um alcance,
/// numa leitura só, até o que cabe.
async fn objectives_of(
    ctx: &Ctx<'_>,
    scope: &Scope,
    stored: Vec<Objective>,
    budget: &mut Budget,
    totals: &mut Totals,
) -> Result<Value, Refusal> {
    let income = &ctx.services.income;
    let mut reading = ObjectivesReading::with(ctx.store, income, ctx.user, scope, stored).await?;
    let listing = dto_json(&reading.listing().await?)?;
    let stored = reading.stored().to_vec();
    let rows = joined(&stored, items(&listing["objectives"]));
    let active = ordered_active(&rows);
    let mut shown = Vec::new();
    for row in active.iter().take(budget.objectives) {
        let need = dto_json(&reading.need(row.stored.id, None).await?)?;
        shown.push(active_json(row, &rows, &need, false));
    }
    let conquests = ordered_conquests(&rows);
    let conquests_shown: Vec<Value> = conquests
        .iter()
        .take(budget.conquests)
        .map(|row| conquest_json(row, &rows))
        .collect();
    budget.objectives -= shown.len();
    budget.conquests -= conquests_shown.len();
    totals.objectives += active.len();
    totals.conquests += conquests.len();
    totals.shown += shown.len() + conquests_shown.len();
    Ok(json!({
        "premises": listing["defaults"],
        "objectives": shown,
        "conquests": conquests_shown,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::asset_class::AssetClass;
    use crate::domain::income::ObjectiveKind;
    use rust_decimal::Decimal;
    use time::macros::datetime;
    use uuid::Uuid;

    fn objective(kind: ObjectiveKind, target: i64, created: OffsetDateTime) -> Objective {
        Objective {
            id: Uuid::new_v4(),
            kind,
            asset_class: (kind == ObjectiveKind::ClassValue).then_some(AssetClass::BrReits),
            target: Decimal::from(target),
            premises: Default::default(),
            income_mode: None,
            target_date: None,
            achieved_at: None,
            created_at: created,
        }
    }

    fn evaluated(o: &Objective, status: &str) -> Value {
        json!({ "id": o.id.to_string(), "status": status, "target": target_f64(o),
                "missing": 10, "strategy": null, "scenarios": null,
                "projection": { "state": "reached" } })
    }

    fn target_f64(o: &Objective) -> f64 {
        o.target.to_string().parse().unwrap_or(0.0)
    }

    #[test]
    fn active_ones_are_grouped_by_kind_and_ordered_by_target() {
        let at = datetime!(2026-01-10 12:00 UTC);
        let stored = vec![
            objective(ObjectiveKind::NetWorth, 500_000, at),
            objective(ObjectiveKind::MonthlyIncome, 3000, at),
            objective(ObjectiveKind::NetWorth, 100_000, at),
            objective(ObjectiveKind::NetWorth, 50_000, at),
        ];
        let list: Vec<Value> = stored
            .iter()
            .enumerate()
            .map(|(i, o)| evaluated(o, if i == 3 { "achieved" } else { "active" }))
            .collect();
        let rows = joined(&stored, &list);
        let ordered: Vec<i64> = ordered_active(&rows)
            .iter()
            .map(|r| target_f64(r.stored) as i64)
            .collect();
        assert_eq!(ordered, [100_000, 500_000, 3000]);
        // O degrau conta o conquistado também, como a tela.
        assert_eq!(step_of(&rows[0], &rows).as_deref(), Some("Degrau 3 de 3"));
        assert_eq!(step_of(&rows[1], &rows), None);
        let conquest = conquest_json(&rows[3], &rows);
        assert_eq!(conquest["step"], "Degrau 1 de 3");
        assert_eq!(conquest["next_step"]["id"], rows[2].json["id"]);
        assert_eq!(conquest["name"], "Patrimônio total");
        assert_eq!(conquest["achieved_on"], Value::Null);
    }

    #[test]
    fn conquests_come_newest_first_with_the_time_it_took() {
        let mut old = objective(ObjectiveKind::NetWorth, 1, datetime!(2025-01-31 12:00 UTC));
        // 1h de 16/03 em UTC ainda é 15/03 em Brasília: a data do app.
        old.achieved_at = Some(datetime!(2026-03-16 01:00 UTC));
        let mut new = objective(ObjectiveKind::NetWorth, 2, datetime!(2026-01-01 00:00 UTC));
        new.achieved_at = Some(datetime!(2026-06-01 00:00 UTC));
        let stored = vec![old, new];
        let list: Vec<Value> = stored.iter().map(|o| evaluated(o, "achieved")).collect();
        let rows = joined(&stored, &list);
        let ordered = ordered_conquests(&rows);
        assert_eq!(ordered[0].stored.id, stored[1].id);
        let first = conquest_json(ordered[1], &rows);
        assert_eq!(first["took_months"], 13);
        assert_eq!(first["achieved_on"], "2026-03-15");
        assert_eq!(first["next_step"], Value::Null);
    }

    #[test]
    fn months_between_counts_whole_months() {
        let at = |s: OffsetDateTime| s;
        assert_eq!(
            months_between(
                at(datetime!(2026-01-15 0:00 UTC)),
                at(datetime!(2026-02-14 0:00 UTC))
            ),
            0
        );
        assert_eq!(
            months_between(
                at(datetime!(2026-01-15 0:00 UTC)),
                at(datetime!(2027-01-15 0:00 UTC))
            ),
            12
        );
    }

    #[test]
    fn benchmark_names_are_the_screen_ones() {
        assert_eq!(
            benchmark_name("CDI", "percent_of", 110.0),
            "Ganhar de 110% do CDI"
        );
        assert_eq!(
            benchmark_name("IPCA", "spread", 6.0),
            "Ganhar do IPCA + 6% ao ano"
        );
        assert_eq!(
            benchmark_name("Ibovespa", "spread", 0.0),
            "Ganhar do Ibovespa"
        );
        assert_eq!(
            benchmark_name("CDI", "spread", -1.5),
            "Ganhar do CDI − 1,5% ao ano"
        );
        assert_eq!(
            benchmark_name("CDI", "percent_of", 102.25),
            "Ganhar de 102,25% do CDI"
        );
    }

    #[test]
    fn benchmarks_are_ordered_and_cut() {
        let list = json!({
            "forward": { "ipca_12m_percent": 4.0 }, "fixed_share_percent": 10.0,
            "objectives": [
                { "id": "c", "index_code": "ibov", "index_label": "Ibovespa", "rule": "spread", "value": 0.0, "windows": [] },
                { "id": "b", "index_code": "cdi", "index_label": "CDI", "rule": "percent_of", "value": 120.0, "windows": [] },
                { "id": "a", "index_code": "cdi", "index_label": "CDI", "rule": "percent_of", "value": 100.0,
                  "windows": [{ "window": "12m", "state": "scored", "verdict": "above", "shadow": { "value": 1 } }] }
            ]
        });
        let (shown, total) = benchmark_items(&list, 2);
        assert_eq!(total, 3);
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0]["id"], "a");
        assert_eq!(shown[0]["step"], "Degrau 1 de 2");
        assert_eq!(shown[1]["name"], "Ganhar de 120% do CDI");
        assert_eq!(shown[0]["windows"][0]["verdict"], "above");
        assert!(shown[0]["windows"][0].get("shadow").is_none());
    }

    #[test]
    fn the_need_summary_and_its_detail() {
        let need = json!({ "deadline": "2030-01", "months": 40, "missing": 10,
                           "sensitivity": { "rows": [] }, "assumptions": {} });
        let summary = need_json(&need, false);
        assert!(summary.get("sensitivity").is_none());
        assert!(summary.get("assumptions").is_none());
        assert_eq!(summary["deadline"], "2030-01");
        assert!(need_json(&need, true).get("sensitivity").is_some());
    }
}
