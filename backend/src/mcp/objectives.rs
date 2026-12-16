//! Os objetivos que gravam pelo MCP (docs/mcp.md, "Objetivos"; frente A do
//! PR 2): criar, mudar e apagar objetivos — de patrimônio, de classe, de renda
//! (a meta de renda, decisão 3: sem ferramenta própria) e de índice — e
//! escolher ou tirar a estratégia de cada um. A mesma regra da tela
//! (`http::objectives`, `http::benchmark_objectives`, `http::strategy`: as
//! `*_in` das rotas, e os campos de cada pedido lidos pelos tipos da rota),
//! com histórico e Desfazer pelo motor de linhas
//! (`store::assistant_changes::rows`).
//!
//! Apagar leva a estratégia escolhida e deixa os aportes ligados sem
//! objetivo, como a tela; o Desfazer devolve os três (decisões 1 e 2). O
//! pedido igual ao de hoje responde `changed: false`, sem linha no histórico.

use rmcp::model::{JsonObject, Tool};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use super::changes::action_change;
use super::contribute::{means_all, objective_name, path_name, pick_objective_in, Reached};
use super::inputs::{self, dto_json, scope_json, PortfolioRef};
use super::planning::objectives::benchmark_name;
use super::tools::{args, schema, Ctx, Outcome, Refusal, ToolName};
use super::wallets::{recorded, write_hints, UNDO_HINT};
use crate::domain::assistant_changes::{decimal_text, ChangeAction};
use crate::domain::income::{today_in_brazil, YearMonth};
use crate::domain::portfolio::Scope;
use crate::http::benchmark_objectives::{
    self as benchmarks, CreateBenchmarkRequest, UpdateBenchmarkRequest,
};
use crate::http::objectives::{self as goals, CreateObjectiveRequest, UpdateObjectiveRequest};
use crate::http::strategy::{self as strategies, StrategyDto, StrategyRequest};
use crate::store::assistant_changes::NewChange;
use crate::store::{
    BenchmarkFields, BenchmarkObjective, Objective, ObjectiveChanges, StoredStrategy,
};

/// O `kind` do objetivo de índice (tabela à parte na tela e no banco).
const BENCHMARK: &str = "benchmark";

/// Os campos do objetivo na resposta, como `GET /objectives` os dá.
const SHOWN: [&str; 12] = [
    "id",
    "kind",
    "asset_class",
    "income_mode",
    "target",
    "target_date",
    "status",
    "current",
    "percent",
    "basis",
    "missing",
    "achieved_at",
];

fn manage_schema() -> Value {
    let number = |description: &str| json!({ "type": ["number", "string", "null"], "description": description });
    json!({
        "type": "object",
        "properties": {
            "action": { "type": "string", "enum": ["create", "update", "delete"] },
            "kind": { "type": "string",
                      "enum": ["net_worth", "class_value", "monthly_income", "benchmark"],
                      "description": "O tipo (só no create): patrimônio, valor numa classe, renda por mês (a meta de renda) ou ganhar de um índice." },
            "objective": { "type": "string",
                           "description": "O objetivo (no update e no delete): o id, de get_objectives, ou o nome como o app mostra." },
            "portfolio": { "type": "string",
                           "description": "A carteira: o nome, o id ou Todas. No create, obrigatório com mais de uma carteira ativa; no update e no delete, só restringe a busca." },
            "asset_class": { "type": "string",
                             "description": "A classe (só em class_value): br_stocks, br_reits, intl_stocks, us_reits, crypto, fixed_income ou intl_fixed_income." },
            "target": number("A meta em reais (em monthly_income, reais por mês)."),
            "income_mode": { "type": ["string", "null"], "enum": ["average", "floor", null],
                             "description": "Só em monthly_income: average (a média por mês) ou floor (o menor mês de 12)." },
            "target_date": { "type": ["string", "null"],
                             "description": "O prazo, AAAA-MM, depois do mês de hoje; null no update tira o prazo." },
            "monthly_contribution": number("Premissa: o aporte por mês, em reais de hoje. null volta ao padrão."),
            "real_return": number("Premissa: a rentabilidade real, em % ao ano (-50 a 50). null volta ao padrão."),
            "inflation": number("Premissa: a inflação, em % ao ano (-10 a 50). null volta ao padrão."),
            "reinvest_income": { "type": ["boolean", "null"],
                                 "description": "Premissa: reinvestir os proventos. null volta ao padrão." },
            "income_growth": number("Premissa: o crescimento real dos proventos, em % ao ano (-50 a 50). null volta ao padrão."),
            "income_yield": number("Premissa: o rendimento líquido do dinheiro novo, em % ao ano (0 a 50). null volta ao padrão."),
            "scenario_spread": number("Premissa: a amplitude dos cenários, em pontos ao ano (0 a 20). null volta ao padrão."),
            "index_code": { "type": "string", "enum": ["cdi", "ipca", "ibov", "ifix", "sp500_brl"],
                            "description": "Só em benchmark: o índice." },
            "rule": { "type": "string", "enum": ["percent_of", "spread"],
                      "description": "Só em benchmark: percent_of (só com o CDI) ou spread (o índice mais pontos ao ano)." },
            "value": number("Só em benchmark: % do CDI em percent_of (0 a 500); pontos ao ano em spread (-50 a 50)."),
            "main_window": { "type": "string",
                             "enum": ["12m", "24m", "36m", "60m", "since_start", "since_created"],
                             "description": "Só em benchmark: a janela principal do placar." }
        },
        "required": ["action"]
    })
}

fn strategy_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "objective": { "type": "string",
                           "description": "O objetivo: o id, de get_objectives, ou o nome como o app mostra." },
            "portfolio": { "type": "string",
                           "description": "A carteira do objetivo (uma só: Todas não tem estratégia). Sem ele, a busca passa por todas as carteiras ativas." },
            "strategy": {
                "description": "\"none\" tira a estratégia; ou {kind, classes}: balanced (pela meta da carteira, sem classes), directed ou basket (classes: [{asset_class, share}], de 1 a 7, as partes em % somando 100).",
                "oneOf": [
                    { "type": "string", "enum": ["none"] },
                    { "type": "object",
                      "properties": {
                          "kind": { "type": "string", "enum": ["balanced", "directed", "basket"] },
                          "classes": { "type": "array", "items": {
                              "type": "object",
                              "properties": {
                                  "asset_class": { "type": "string" },
                                  "share": { "type": ["number", "string"] }
                              },
                              "required": ["asset_class", "share"]
                          } }
                      },
                      "required": ["kind"] }
                ]
            }
        },
        "required": ["objective", "strategy"]
    })
}

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::ManageObjective.as_str(),
            "Cria, muda ou apaga um objetivo da pessoa: de patrimônio (net_worth), de classe \
             (class_value), de renda por mês (monthly_income, a meta de renda; vários são \
             degraus) ou de índice (benchmark, ganhar do CDI ou de um índice). No update, só os \
             campos mandados mudam; o tipo e a classe não mudam (apague e crie outro). Apagar \
             leva a estratégia escolhida e deixa os aportes ligados sem objetivo, como no app. \
             Meta, prazo e premissas são escolha da pessoa: não proponha números. Confirme com a \
             pessoa antes. Fica no histórico e se desfaz (undo_last_batch ou o Desfazer no app).",
            schema(manage_schema()),
        )
        .with_title("Gerir objetivo")
        .with_annotations(write_hints("Gerir objetivo", true, false)),
        Tool::new(
            ToolName::SetObjectiveStrategy.as_str(),
            "Escolhe a estratégia de aporte de um objetivo de uma carteira (balanced, directed ou \
             basket, com as classes) ou a tira (none), como a página Estratégias. A escolha é da \
             pessoa. Confirme com a pessoa antes. Fica no histórico e se desfaz.",
            schema(strategy_schema()),
        )
        .with_title("Estratégia do objetivo")
        .with_annotations(write_hints("Estratégia do objetivo", true, true)),
    ]
}

// ------------------------------------------------------------ argumentos --

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Create,
    Update,
    Delete,
}

/// O que diz o que fazer e onde; o resto dos argumentos é o pedido da rota.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Control {
    action: Action,
    objective: Option<String>,
    portfolio: Option<String>,
}

/// Separa o que fazer (e onde) dos campos do pedido, que vão para o tipo da
/// rota (que recusa campo desconhecido: `cpf`, `document`…).
fn split(arguments: &JsonObject) -> Result<(Control, JsonObject), Refusal> {
    let mut fields = arguments.clone();
    let mut control = JsonObject::new();
    for key in ["action", "objective", "portfolio"] {
        if let Some(value) = fields.remove(key) {
            control.insert(key.to_owned(), value);
        }
    }
    Ok((args(&control)?, fields))
}

/// O texto pedido, sem espaço nas pontas; vazio vale como não pedido.
fn trimmed(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|r| !r.is_empty())
}

// ---------------------------------------------------------------- lugares --

/// Um alcance onde há objetivos: uma carteira, ou "Todas" (`portfolio`
/// `None`), com os objetivos dele.
struct Place {
    portfolio: Option<PortfolioRef>,
    scope: Scope,
    objectives: Vec<Objective>,
    benchmarks: Vec<BenchmarkObjective>,
}

impl Place {
    /// "na carteira X" ou "em \"Todas\"".
    fn text(&self) -> String {
        place_text(self.portfolio.as_ref())
    }
}

fn place_text(portfolio: Option<&PortfolioRef>) -> String {
    portfolio.map_or_else(
        || "em \"Todas\"".to_owned(),
        |p| format!("na carteira {}", p.name),
    )
}

/// O alcance de uma carteira, ou de "Todas".
async fn scope_of(ctx: &Ctx<'_>, portfolio: Option<&PortfolioRef>) -> Result<Scope, Refusal> {
    match portfolio {
        Some(p) => Ok(Scope::One(p.id)),
        None => Ok(ctx.store.person_scope(ctx.user).await?),
    }
}

/// Onde o objetivo novo fica: a carteira pedida, "Todas" pedida pelo nome
/// ou, sem pedido, a única carteira ativa (`None`: "Todas").
fn new_place(active: &[PortfolioRef], raw: Option<&str>) -> Result<Option<PortfolioRef>, Refusal> {
    let raw = trimmed(raw);
    match inputs::pick_portfolio(active, raw) {
        Ok(Some(chosen)) => return Ok(Some(chosen)),
        Ok(None) => {}
        Err(_) if raw.is_some_and(means_all) => return Ok(None),
        Err(refusal) => return Err(refusal),
    }
    match active {
        [only] => Ok(Some(only.clone())),
        _ => Err(Refusal::new(
            "refused_ambiguous",
            format!(
                "A pessoa tem mais de uma carteira. Pergunte onde fica o objetivo e mande \
                 portfolio com o nome ou Todas: {}.",
                inputs::names(active)
            ),
        )),
    }
}

/// Onde um objetivo pedido é procurado: a carteira pedida, "Todas" pedida
/// pelo nome ou, sem pedido, "Todas" e cada carteira ativa.
fn searched(
    active: &[PortfolioRef],
    raw: Option<&str>,
) -> Result<Vec<Option<PortfolioRef>>, Refusal> {
    let raw = trimmed(raw);
    match inputs::pick_portfolio(active, raw) {
        Ok(Some(chosen)) => Ok(vec![Some(chosen)]),
        Ok(None) => Ok(std::iter::once(None)
            .chain(active.iter().cloned().map(Some))
            .collect()),
        Err(_) if raw.is_some_and(means_all) => Ok(vec![None]),
        Err(refusal) => Err(refusal),
    }
}

/// Os lugares, com os objetivos de cada um.
async fn places(ctx: &Ctx<'_>, raw: Option<&str>) -> Result<Vec<Place>, Refusal> {
    let active = inputs::active_portfolios(ctx).await?;
    let mut out = Vec::new();
    for portfolio in searched(&active, raw)? {
        let scope = scope_of(ctx, portfolio.as_ref()).await?;
        out.push(Place {
            objectives: ctx.store.objectives(&scope).await?,
            benchmarks: ctx.store.benchmark_objectives(&scope).await?,
            portfolio,
            scope,
        });
    }
    Ok(out)
}

/// Onde a busca passou, na frase de quem não foi achado.
fn searched_text(places: &[Place]) -> String {
    match places {
        [only] => only.text(),
        _ => "em \"Todas\" nem nas carteiras ativas".to_owned(),
    }
}

// ----------------------------------------------------------------- busca --

/// O objetivo achado: o lugar e o guardado.
enum Found<'a> {
    Objective(&'a Place, &'a Objective),
    Benchmark(&'a Place, &'a BenchmarkObjective),
}

/// O nome de um objetivo de índice como o app mostra ("Ganhar de 110% do
/// CDI").
fn index_name(objective: &BenchmarkObjective) -> String {
    benchmark_name(
        objective.index.label(),
        objective.rule.as_str(),
        objective.value.to_f64().unwrap_or(0.0),
    )
}

fn index_name_of(fields: &BenchmarkFields) -> String {
    benchmark_name(
        fields.index.label(),
        fields.rule.as_str(),
        fields.value.to_f64().unwrap_or(0.0),
    )
}

/// "Ganhar de 110% do CDI, na carteira X, id …".
fn index_line(place: &Place, objective: &BenchmarkObjective) -> String {
    format!(
        "{}, {}, id {}",
        index_name(objective),
        place.text(),
        objective.id
    )
}

/// Os de índice pedidos: pelo id (conquistado inclusive) ou, entre os em
/// andamento, pelo nome do app ou pelo tipo (`benchmark`).
fn index_matches<'a>(places: &'a [Place], raw: &str) -> Vec<(&'a Place, &'a BenchmarkObjective)> {
    let id = raw.parse::<Uuid>().ok();
    let lower = raw.to_lowercase();
    places
        .iter()
        .flat_map(|place| place.benchmarks.iter().map(move |b| (place, b)))
        .filter(|(_, b)| match id {
            Some(id) => b.id == id,
            None => {
                b.achievement.is_none()
                    && (lower == BENCHMARK || index_name(b).to_lowercase() == lower)
            }
        })
        .collect()
}

/// Os de índice em andamento, para a frase de quem não foi achado.
fn open_indexes(places: &[Place]) -> String {
    let lines: Vec<String> = places
        .iter()
        .flat_map(|place| {
            place
                .benchmarks
                .iter()
                .filter(|b| b.achievement.is_none())
                .map(move |b| index_line(place, b))
        })
        .collect();
    match lines.as_slice() {
        [] => String::new(),
        _ => format!(" Os de índice em andamento: {}.", lines.join("; ")),
    }
}

/// O objetivo pedido entre os lugares: o de índice pelo id, pelo nome ou
/// por `benchmark`; os outros pelo resolvedor do Aportar (o id, o nome do
/// app ou o tipo). Nenhum ou mais de um recusa com a lista.
fn find<'a>(places: &'a [Place], raw: &str) -> Result<Found<'a>, Refusal> {
    match index_matches(places, raw).as_slice() {
        [(place, objective)] => return Ok(Found::Benchmark(place, objective)),
        [] => {}
        several => {
            let lines: Vec<String> = several.iter().map(|(p, b)| index_line(p, b)).collect();
            return Err(Refusal::new(
                "refused_ambiguous",
                format!(
                    "Mais de um objetivo atende \"{raw}\": {}. Pergunte qual e mande objective \
                     com o id.",
                    lines.join("; ")
                ),
            ));
        }
    }
    let pool: Vec<Reached> = places
        .iter()
        .flat_map(|place| {
            place.objectives.iter().map(|o| match &place.portfolio {
                Some(p) => Reached::of_portfolio(o.clone(), p),
                None => Reached::new(o.clone(), "all"),
            })
        })
        .collect();
    let picked = pick_objective_in(&pool, raw, &searched_text(places)).map_err(|mut refusal| {
        if refusal.outcome == "refused_not_found" {
            refusal.message.push_str(&open_indexes(places));
        }
        refusal
    })?;
    let id = picked.objective.id;
    places
        .iter()
        .find_map(|place| {
            let objective = place.objectives.iter().find(|o| o.id == id)?;
            Some(Found::Objective(place, objective))
        })
        .ok_or_else(|| Refusal::new("refused_not_found", "Objetivo não encontrado."))
}

/// O `objective` pedido, obrigatório no update, no delete e na estratégia.
fn wanted(raw: Option<&str>) -> Result<&str, Refusal> {
    trimmed(raw).ok_or_else(|| {
        Refusal::invalid("Diga o objetivo (objective: o id, de get_objectives, ou o nome).")
    })
}

// --------------------------------------------------------- antes e depois --

/// Um decimal como texto exato (o histórico não passa número por ponto
/// flutuante).
fn text(value: Decimal) -> Value {
    json!(decimal_text(value))
}

fn optional_text(value: Option<Decimal>) -> Value {
    value.map_or(Value::Null, text)
}

/// A carteira do objetivo, como o histórico mostra: o nome, ou "Todas".
fn portfolio_text(portfolio: Option<&PortfolioRef>) -> Value {
    json!(portfolio.map_or("Todas", |p| p.name.as_str()))
}

/// Os campos da pessoa num objetivo, com nulo no que ela não escolheu.
fn objective_fields(o: &Objective) -> Map<String, Value> {
    let p = &o.premises;
    let fields = [
        ("kind", json!(o.kind.as_str())),
        ("asset_class", json!(o.asset_class.map(|c| c.as_str()))),
        ("target", text(o.target)),
        ("income_mode", json!(o.income_mode.map(|m| m.as_str()))),
        (
            "target_date",
            json!(o.target_date.map(|d| YearMonth::of(d).label())),
        ),
        (
            "monthly_contribution",
            optional_text(p.monthly_contribution),
        ),
        ("real_return", optional_text(p.real_return)),
        ("inflation", optional_text(p.inflation)),
        ("reinvest_income", json!(p.reinvest_income)),
        ("income_growth", optional_text(p.income_growth)),
        ("income_yield", optional_text(p.income_yield)),
        ("scenario_spread", optional_text(p.scenario_spread)),
    ];
    fields
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

/// Os campos de um objetivo de índice.
fn index_fields(fields: &BenchmarkFields) -> Map<String, Value> {
    [
        ("kind", json!(BENCHMARK)),
        ("index_code", json!(fields.index.as_str())),
        ("rule", json!(fields.rule.as_str())),
        ("value", text(fields.value)),
        ("main_window", json!(fields.main_window.as_str())),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value))
    .collect()
}

fn stored_fields(objective: &BenchmarkObjective) -> BenchmarkFields {
    BenchmarkFields {
        index: objective.index,
        rule: objective.rule,
        value: objective.value,
        main_window: objective.main_window,
    }
}

/// O resumo de quem nasce ou sai: o nome, a carteira e os campos escolhidos
/// (sem os nulos).
fn summary(name: &str, portfolio: Option<&PortfolioRef>, fields: Map<String, Value>) -> Value {
    let mut out = Map::new();
    out.insert("name".to_owned(), json!(name));
    out.insert("portfolio".to_owned(), portfolio_text(portfolio));
    out.extend(fields.into_iter().filter(|(_, value)| !value.is_null()));
    Value::Object(out)
}

/// O antes e o depois de uma mudança: só os campos que mudam, com o nome
/// sempre.
fn difference(
    names: (&str, &str),
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> (Value, Value) {
    let mut old = Map::new();
    let mut new = Map::new();
    old.insert("name".to_owned(), json!(names.0));
    new.insert("name".to_owned(), json!(names.1));
    for (key, value) in after {
        let was = before.get(key).cloned().unwrap_or(Value::Null);
        if was != *value {
            old.insert(key.clone(), was);
            new.insert(key.clone(), value.clone());
        }
    }
    (Value::Object(old), Value::Object(new))
}

/// Troca o que veio, como o `PATCH` grava.
fn set<T: Copy>(slot: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *slot = value;
    }
}

/// O objetivo como fica com as mudanças (para o antes e o depois do
/// histórico; quem grava é a rota).
fn patched(stored: &Objective, c: &ObjectiveChanges) -> Objective {
    let mut o = stored.clone();
    let p = &mut o.premises;
    set(&mut o.target, c.target);
    set(&mut p.monthly_contribution, c.monthly_contribution);
    set(&mut p.real_return, c.real_return);
    set(&mut p.inflation, c.inflation);
    set(&mut p.reinvest_income, c.reinvest_income);
    set(&mut p.income_growth, c.income_growth);
    set(&mut p.income_yield, c.income_yield);
    set(&mut p.scenario_spread, c.scenario_spread);
    set(&mut o.income_mode, c.income_mode);
    set(&mut o.target_date, c.target_date);
    o
}

// --------------------------------------------------------------- respostas --

/// O objetivo avaliado na resposta, pequeno: os números da tela, o nome e
/// onde fica.
fn objective_json(dto: &Value, name: &str, portfolio: Option<&PortfolioRef>) -> Value {
    let mut out = Map::new();
    for key in SHOWN {
        out.insert(key.to_owned(), dto[key].clone());
    }
    out.insert("name".to_owned(), json!(name));
    out.insert("scope".to_owned(), scope_json(portfolio));
    Value::Object(out)
}

/// O objetivo de índice na resposta.
fn index_json(objective: &BenchmarkObjective, portfolio: Option<&PortfolioRef>) -> Value {
    let status = if objective.achievement.is_some() {
        "achieved"
    } else {
        "active"
    };
    json!({
        "id": objective.id,
        "name": index_name(objective),
        "kind": BENCHMARK,
        "scope": scope_json(portfolio),
        "index_code": objective.index.as_str(),
        "rule": objective.rule.as_str(),
        "value": objective.value.to_f64(),
        "main_window": objective.main_window.as_str(),
        "status": status,
    })
}

/// A resposta de uma escrita: o objeto, o antes e o depois, se mudou e a
/// frase.
fn written(
    object: (&str, Value),
    change: &NewChange<'_>,
    changed: bool,
    message: String,
) -> Outcome {
    let (key, value) = object;
    let mut out = json!({
        "changed": changed,
        "change_id": changed.then_some(change.id),
        "message": message,
    });
    out[key] = value;
    if changed {
        out["before"] = change.before.clone().unwrap_or(Value::Null);
        out["after"] = change.after.clone().unwrap_or(Value::Null);
    }
    let mut outcome = Outcome::ok(out);
    outcome.count = Some(u32::from(changed));
    outcome
}

// ------------------------------------------------------------ manage_objective --

pub(super) async fn manage(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let (control, fields) = split(arguments)?;
    match control.action {
        Action::Create => create(control, fields, ctx).await,
        Action::Update => update(control, fields, ctx).await,
        Action::Delete => delete(control, fields, ctx).await,
    }
}

async fn create(
    control: Control,
    mut fields: JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    if control.objective.is_some() {
        return Err(Refusal::invalid(
            "objective é para update e delete; para criar, mande kind e os campos.",
        ));
    }
    let active = inputs::active_portfolios(ctx).await?;
    let portfolio = new_place(&active, control.portfolio.as_deref())?;
    let scope = scope_of(ctx, portfolio.as_ref()).await?;
    if fields.get("kind") == Some(&json!(BENCHMARK)) {
        fields.remove("kind");
        return create_index(&fields, portfolio, &scope, ctx).await;
    }
    let body: CreateObjectiveRequest = args(&fields)?;
    let new = goals::new_objective(&body, today_in_brazil(ctx.now))?;
    let stored = Objective {
        id: Uuid::nil(),
        kind: new.kind,
        asset_class: new.asset_class,
        target: new.target,
        premises: new.premises,
        income_mode: new.income_mode,
        target_date: new.target_date,
        achieved_at: None,
        created_at: OffsetDateTime::UNIX_EPOCH,
    };
    let name = objective_name(&stored);
    let change = NewChange {
        portfolio: portfolio.as_ref().map(|p| p.id),
        after: Some(summary(
            &name,
            portfolio.as_ref(),
            objective_fields(&stored),
        )),
        ..action_change(ctx, ChangeAction::CreateObjective)
    };
    let dto = goals::create_in(
        ctx.store,
        &ctx.services.income,
        ctx.user,
        &scope,
        &body,
        Some(&change),
    )
    .await?;
    let message = format!(
        "Objetivo {name} criado {}. {UNDO_HINT}",
        place_text(portfolio.as_ref())
    );
    let object = objective_json(&dto_json(&dto)?, &name, portfolio.as_ref());
    Ok(written(("objective", object), &change, true, message))
}

async fn create_index(
    fields: &JsonObject,
    portfolio: Option<PortfolioRef>,
    scope: &Scope,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let body: CreateBenchmarkRequest = args(fields)?;
    let goal = benchmarks::new_fields(&body)?;
    let name = index_name_of(&goal);
    let change = NewChange {
        portfolio: portfolio.as_ref().map(|p| p.id),
        after: Some(summary(&name, portfolio.as_ref(), index_fields(&goal))),
        ..action_change(ctx, ChangeAction::CreateObjective)
    };
    let created = benchmarks::create_in(ctx.store, ctx.user, scope, &body, Some(&change)).await?;
    let message = format!(
        "Objetivo {name} criado {}. {UNDO_HINT}",
        place_text(portfolio.as_ref())
    );
    let object = index_json(&created, portfolio.as_ref());
    Ok(written(("objective", object), &change, true, message))
}

async fn update(control: Control, fields: JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let raw = wanted(control.objective.as_deref())?;
    if fields.is_empty() {
        return Err(Refusal::invalid(
            "Nada a mudar: mande os campos novos (target, target_date, income_mode, as \
             premissas; no de índice, index_code, rule, value ou main_window).",
        ));
    }
    let places = places(ctx, control.portfolio.as_deref()).await?;
    match find(&places, raw)? {
        Found::Objective(place, stored) => update_objective(place, stored, &fields, ctx).await,
        Found::Benchmark(place, stored) => update_index(place, stored, &fields, ctx).await,
    }
}

async fn update_objective(
    place: &Place,
    stored: &Objective,
    fields: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let body: UpdateObjectiveRequest = args(fields)?;
    let changes = goals::objective_changes(&body, today_in_brazil(ctx.now))?;
    let after = patched(stored, &changes);
    let names = (objective_name(stored), objective_name(&after));
    let (old, new) = difference(
        (&names.0, &names.1),
        &objective_fields(stored),
        &objective_fields(&after),
    );
    let change = NewChange {
        portfolio: place.portfolio.as_ref().map(|p| p.id),
        before: Some(old),
        after: Some(new),
        ..action_change(ctx, ChangeAction::UpdateObjective)
    };
    let dto = goals::update_in(
        ctx.store,
        &ctx.services.income,
        ctx.user,
        &place.scope,
        stored.id,
        &body,
        Some(&change),
    )
    .await?;
    let changed = recorded(ctx, change.id).await?;
    let message = changed_message(&names.1, changed);
    let object = objective_json(&dto_json(&dto)?, &names.1, place.portfolio.as_ref());
    Ok(written(("objective", object), &change, changed, message))
}

async fn update_index(
    place: &Place,
    stored: &BenchmarkObjective,
    fields: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let body: UpdateBenchmarkRequest = args(fields)?;
    let goal = benchmarks::updated_fields(stored, &body)?;
    let names = (index_name(stored), index_name_of(&goal));
    let (old, new) = difference(
        (&names.0, &names.1),
        &index_fields(&stored_fields(stored)),
        &index_fields(&goal),
    );
    let change = NewChange {
        portfolio: place.portfolio.as_ref().map(|p| p.id),
        before: Some(old),
        after: Some(new),
        ..action_change(ctx, ChangeAction::UpdateObjective)
    };
    let updated =
        benchmarks::update_in(ctx.store, &place.scope, stored.id, &body, Some(&change)).await?;
    let changed = recorded(ctx, change.id).await?;
    let message = changed_message(&names.1, changed);
    let object = index_json(&updated, place.portfolio.as_ref());
    Ok(written(("objective", object), &change, changed, message))
}

fn changed_message(name: &str, changed: bool) -> String {
    if changed {
        format!("O objetivo {name} mudou. {UNDO_HINT}")
    } else {
        format!("Nada mudou: o objetivo {name} já estava assim.")
    }
}

async fn delete(control: Control, fields: JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let raw = wanted(control.objective.as_deref())?;
    if !fields.is_empty() {
        return Err(Refusal::invalid(
            "Para apagar, mande só objective (e, se quiser, portfolio).",
        ));
    }
    let places = places(ctx, control.portfolio.as_deref()).await?;
    match find(&places, raw)? {
        Found::Objective(place, stored) => delete_objective(place, stored, ctx).await,
        Found::Benchmark(place, stored) => delete_index(place, stored, ctx).await,
    }
}

/// O que sai junto com o objetivo apagado, na frase.
fn taken_along(strategy: bool, contributions: i64) -> String {
    let mut parts = Vec::new();
    if strategy {
        parts.push("a estratégia escolhida saiu junto".to_owned());
    }
    match contributions {
        0 => {}
        1 => parts.push("1 aporte ficou sem objetivo".to_owned()),
        n => parts.push(format!("{n} aportes ficaram sem objetivo")),
    }
    match parts.as_slice() {
        [] => String::new(),
        _ => format!(" ({}; o Desfazer devolve tudo)", parts.join("; ")),
    }
}

async fn delete_objective(
    place: &Place,
    stored: &Objective,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let name = objective_name(stored);
    let portfolio = place.portfolio.as_ref();
    let strategy = !ctx
        .store
        .objective_strategies(&[stored.id])
        .await?
        .is_empty();
    let contributions = ctx.store.linked_contributions(ctx.user, stored.id).await?;
    let change = NewChange {
        portfolio: portfolio.map(|p| p.id),
        before: Some(summary(&name, portfolio, objective_fields(stored))),
        ..action_change(ctx, ChangeAction::DeleteObjective)
    };
    goals::delete_in(ctx.store, &place.scope, stored.id, Some(&change)).await?;
    let message = format!(
        "Objetivo {name} apagado {}{}. {UNDO_HINT}",
        place.text(),
        taken_along(strategy, contributions)
    );
    let object = json!({
        "id": stored.id,
        "name": name,
        "kind": stored.kind.as_str(),
        "scope": scope_json(portfolio),
    });
    Ok(written(("objective", object), &change, true, message))
}

async fn delete_index(
    place: &Place,
    stored: &BenchmarkObjective,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let name = index_name(stored);
    let portfolio = place.portfolio.as_ref();
    let change = NewChange {
        portfolio: portfolio.map(|p| p.id),
        before: Some(summary(
            &name,
            portfolio,
            index_fields(&stored_fields(stored)),
        )),
        ..action_change(ctx, ChangeAction::DeleteObjective)
    };
    benchmarks::delete_in(ctx.store, &place.scope, stored.id, Some(&change)).await?;
    let message = format!("Objetivo {name} apagado {}. {UNDO_HINT}", place.text());
    let object = index_json(stored, portfolio);
    Ok(written(("objective", object), &change, true, message))
}

// ------------------------------------------------------ set_objective_strategy --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StrategyArgs {
    objective: String,
    portfolio: Option<String>,
    strategy: Value,
}

/// A estratégia pedida: `None` tira (`"none"`); senão a do pedido, com a
/// regra da rota.
fn asked_strategy(id: Uuid, raw: Value) -> Result<Option<StoredStrategy>, Refusal> {
    match raw {
        Value::String(text) if text.trim().eq_ignore_ascii_case("none") => Ok(None),
        Value::Object(map) => {
            let body: StrategyRequest = args(&map)?;
            Ok(Some(strategies::objective_strategy(id, body)?))
        }
        _ => Err(Refusal::invalid(
            "strategy é \"none\" (tira a estratégia) ou {kind, classes}.",
        )),
    }
}

/// A estratégia como o histórico mostra: o objetivo, o tipo e as classes.
fn strategy_shown(objective: &str, strategy: &StoredStrategy) -> Value {
    json!({
        "objective": objective,
        "kind": strategy.kind.as_str(),
        "params": strategy.params(),
    })
}

/// A estratégia na resposta: o tipo, as classes e o nome do caminho no app.
fn strategy_json(id: Uuid, strategy: Option<&StoredStrategy>) -> Result<Value, Refusal> {
    let Some(strategy) = strategy else {
        return Ok(Value::Null);
    };
    let mut out = dto_json(&StrategyDto::stored(strategy, id))?;
    out["name"] = json!(path_name(&out));
    Ok(out)
}

/// O objetivo da estratégia: um de carteira (o de índice e o de "Todas" não
/// têm).
fn strategy_target<'a>(found: Found<'a>) -> Result<(&'a PortfolioRef, &'a Objective), Refusal> {
    match found {
        Found::Benchmark(_, objective) => Err(Refusal::invalid(format!(
            "{} é um objetivo de índice: não tem estratégia de aporte.",
            index_name(objective)
        ))),
        Found::Objective(place, objective) => match &place.portfolio {
            Some(portfolio) => Ok((portfolio, objective)),
            None => Err(Refusal::invalid(format!(
                "{} é um objetivo de \"Todas\": a estratégia é de um objetivo de uma carteira, \
                 que segue a meta por classe dela.",
                objective_name(objective)
            ))),
        },
    }
}

pub(super) async fn set_strategy(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: StrategyArgs = args(arguments)?;
    let raw = wanted(Some(&a.objective))?;
    let places = places(ctx, a.portfolio.as_deref()).await?;
    let (portfolio, objective) = strategy_target(find(&places, raw)?)?;
    let id = objective.id;
    let asked = asked_strategy(id, a.strategy)?;
    let name = objective_name(objective);
    let current = ctx.store.objective_strategies(&[id]).await?.remove(&id);
    let change = NewChange {
        portfolio: Some(portfolio.id),
        before: current.as_ref().map(|s| strategy_shown(&name, s)),
        after: asked.as_ref().map(|s| strategy_shown(&name, s)),
        ..action_change(ctx, ChangeAction::SetObjectiveStrategy)
    };
    match &asked {
        Some(strategy) => {
            strategies::put_in(ctx.store, portfolio.id, id, strategy, Some(&change)).await?
        }
        None => strategies::delete_in(ctx.store, portfolio.id, id, Some(&change)).await?,
    }
    let changed = recorded(ctx, change.id).await?;
    let message = match (changed, &asked) {
        (false, _) => format!("Nada mudou: a estratégia de {name} já era essa."),
        (true, Some(_)) => format!("A estratégia de {name} foi escolhida. {UNDO_HINT}"),
        (true, None) => format!("A estratégia de {name} saiu. {UNDO_HINT}"),
    };
    let mut outcome = written(
        (
            "objective",
            json!({ "id": id, "name": name, "scope": portfolio.json() }),
        ),
        &change,
        changed,
        message,
    );
    if let Ok(out) = &mut outcome.result {
        out["strategy"] = strategy_json(id, asked.as_ref())?;
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::income::ObjectiveKind;
    use crate::domain::portfolio::PortfolioId;
    use crate::store::ObjectivePremises;
    use rust_decimal_macros::dec;

    fn portfolio(name: &str) -> PortfolioRef {
        PortfolioRef {
            id: PortfolioId(Uuid::from_u128(5)),
            name: name.to_owned(),
        }
    }

    fn objective() -> Objective {
        Objective {
            id: Uuid::from_u128(1),
            kind: ObjectiveKind::NetWorth,
            asset_class: None,
            target: dec!(500000),
            premises: ObjectivePremises::default(),
            income_mode: None,
            target_date: None,
            achieved_at: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn the_new_objective_goes_where_asked_or_to_the_only_portfolio() {
        let one = portfolio("Minha carteira");
        let other = PortfolioRef {
            id: PortfolioId(Uuid::from_u128(6)),
            name: "Renda".to_owned(),
        };
        let only = std::slice::from_ref(&one);
        assert_eq!(new_place(only, None).unwrap(), Some(one.clone()));
        assert_eq!(new_place(only, Some("Todas")).unwrap(), None);
        let both = [one.clone(), other.clone()];
        assert_eq!(new_place(&both, Some("renda")).unwrap(), Some(other));
        let refused = new_place(&both, None).unwrap_err();
        assert_eq!(refused.outcome, "refused_ambiguous");
        assert!(refused.message.contains("Todas"), "{}", refused.message);
        assert!(new_place(&both, Some("Outra")).is_err());
        assert_eq!(searched(&both, None).unwrap().len(), 3);
        assert_eq!(searched(&both, Some("todas")).unwrap(), vec![None]);
        assert_eq!(searched(&both, Some("Minha carteira")).unwrap().len(), 1);
    }

    #[test]
    fn the_history_shows_only_what_changes_with_the_name() {
        let stored = objective();
        let changes = ObjectiveChanges {
            target: Some(dec!(600000)),
            inflation: Some(Some(dec!(4.5))),
            target_date: Some(None),
            ..ObjectiveChanges::default()
        };
        let after = patched(&stored, &changes);
        let (old, new) = difference(
            ("Patrimônio total", "Patrimônio total"),
            &objective_fields(&stored),
            &objective_fields(&after),
        );
        assert_eq!(
            old,
            json!({ "name": "Patrimônio total", "target": "500000", "inflation": null })
        );
        assert_eq!(
            new,
            json!({ "name": "Patrimônio total", "target": "600000", "inflation": "4.5" })
        );
        let created = summary("Patrimônio total", None, objective_fields(&stored));
        assert_eq!(
            created,
            json!({ "name": "Patrimônio total", "portfolio": "Todas",
                    "kind": "net_worth", "target": "500000" })
        );
    }

    #[test]
    fn what_goes_along_with_a_deleted_objective_is_said() {
        assert_eq!(taken_along(false, 0), "");
        assert!(taken_along(true, 0).contains("estratégia"));
        assert!(taken_along(false, 1).contains("1 aporte ficou"));
        assert!(taken_along(true, 3).contains("3 aportes ficaram"));
        assert!(taken_along(true, 3).contains("Desfazer"));
    }

    #[test]
    fn the_strategy_is_none_or_the_route_request() {
        let id = Uuid::from_u128(1);
        assert_eq!(asked_strategy(id, json!("none")).unwrap(), None);
        assert_eq!(asked_strategy(id, json!(" NONE ")).unwrap(), None);
        let balanced = asked_strategy(id, json!({ "kind": "balanced" })).unwrap();
        assert_eq!(balanced.map(|s| s.kind.as_str()), Some("balanced"));
        for wrong in [
            json!(1),
            json!("todas"),
            json!({ "kind": "directed" }),
            json!({ "kind": "balanced", "cpf": "1" }),
            json!({ "kind": "balanced", "objective_id": Uuid::from_u128(2) }),
        ] {
            assert!(asked_strategy(id, wrong.clone()).is_err(), "{wrong}");
        }
    }
}
