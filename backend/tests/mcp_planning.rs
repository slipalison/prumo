//! Planejar pelo MCP (docs/mcp.md, "Objetivos, estratégias, cesta e
//! calculadoras"): `get_objectives`, `get_objective_strategies`,
//! `get_basket_candidates` e `calculate` dão o mesmo número que as rotas das
//! páginas Objetivos, Estratégias, Cesta e Calculadoras para a mesma entrada,
//! recortam as listas e recusam o que não dá, com o motivo. Carteira, fundos,
//! respostas e proventos inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::mcp::*;
use common::*;
use prumo::dividends::{DividendEvent, DividendHistory};
use prumo::domain::auto_answers::{AutoRule, Outcome, Reason};
use prumo::domain::income::{today_in_brazil, IncomeKind};
use prumo::domain::market::{Kind, ScreenRow};
use prumo::domain::questionnaire::Questionnaire;
use prumo::domain::strategy::yields::{self, Payout, RecentSource, Sources, TaxOrigin};
use prumo::store::market_income::{IncomeMarket, MarketIncome, PaperKind};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

/// "Informa, não recomenda": nenhuma resposta usa as palavras que empurram
/// uma escolha.
fn informs_only(value: &Value) {
    let text = value.to_string().to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .collect();
    for banned in [
        "compre",
        "venda",
        "deveria",
        "recomendamos",
        "melhor",
        "garantido",
        "barato",
    ] {
        assert!(!words.contains(&banned), "{banned} em {text}");
    }
    assert!(!text.contains("melhor opção"), "{text}");
}

fn today() -> Date {
    today_in_brazil(OffsetDateTime::now_utc())
}

/// `amount` por cota em cada um dos últimos 24 meses.
async fn paid_monthly(db: &Database, symbol: &str, amount: Decimal) {
    let day = today();
    let events = (1..=24)
        .map(|k| DividendEvent {
            ex_date: day - Duration::days(30 * k),
            amount,
        })
        .collect();
    db.store
        .save_dividends(
            symbol,
            &DividendHistory {
                currency: "BRL".into(),
                events,
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
}

/// FIIs (HASH11, 100 cotas a R$ 60, meta 60%) e renda fixa (R$ 10.000, meta
/// 40%), com o HASH11 pagando R$ 0,50 por mês.
async fn holdings(f: &Fixture, db: &Database) {
    paid_monthly(db, "HASH11.SA", dec!(0.50)).await;
    let goals = site(
        f,
        "PUT",
        "/api/v1/goals",
        Some(json!({ "targets": { "br_reits": 60, "fixed_income": 40 } })),
    )
    .await;
    assert_eq!(goals.status, StatusCode::OK, "{}", goals.text);
    add_by_app(
        f,
        json!({ "asset_class": "br_reits", "symbol": "HASH11", "quantity": 100, "score_override": 8 }),
    )
    .await;
    add_by_app(
        f,
        json!({ "asset_class": "fixed_income", "display_name": "Tesouro Selic", "amount": 10000, "score_override": 5 }),
    )
    .await;
}

async fn created(f: &Fixture, uri: &str, body: Value) -> String {
    let reply = site(f, "POST", uri, Some(body)).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    reply.body["id"].as_str().unwrap().to_owned()
}

async fn screen(f: &Fixture, uri: &str) -> Value {
    let reply = site(f, "GET", uri, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{uri}: {}", reply.text);
    reply.body
}

fn list(value: &Value) -> &Vec<Value> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("não é lista: {value}"))
}

/// Os números de um objetivo do assistente são os da tela.
fn same_objective(mcp: &Value, screen: &Value) {
    for key in [
        "target",
        "target_date",
        "current",
        "percent",
        "basis",
        "missing",
        "scenarios",
        "assumptions",
        "received_eta",
        "income_received_closed",
    ] {
        assert_eq!(mcp[key], screen[key], "{key}: {mcp} x {screen}");
    }
}

/// O grupo de um alcance na lista de `get_objectives`: `"all"` ou o nome da
/// carteira.
fn group<'a>(value: &'a Value, scope: &str) -> &'a Value {
    list(&value["groups"])
        .iter()
        .find(|g| g["scope"] == scope || g["scope"]["name"] == scope)
        .unwrap_or_else(|| panic!("sem o grupo {scope}: {value}"))
}

/// O "quanto aportar" do assistente é o de `GET /objectives/{id}/need`.
fn same_need(mcp: &Value, screen: &Value) {
    for key in [
        "deadline",
        "deadline_source",
        "deadline_passed",
        "months",
        "missing",
        "required_contribution",
        "times_average",
    ] {
        assert_eq!(mcp[key], screen[key], "{key}: {mcp} x {screen}");
    }
}

#[tokio::test]
async fn objectives_and_strategies_are_the_screen_numbers() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;

    // Sem objetivo nenhum: listas vazias, com os totais. Com uma carteira
    // só, o alcance é ela, como o app (que nem abre "Todas").
    let empty = ok(&f, "get_objectives", json!({})).await;
    assert_eq!(list(&empty["groups"]).len(), 1);
    let only = group(&empty, "Minha carteira");
    assert!(only["premises"].is_object(), "{only}");
    assert_eq!(only["objectives"], json!([]));
    assert_eq!(only["conquests"], json!([]));
    assert_eq!(only["benchmarks"], json!([]));
    assert_eq!(empty["objectives_total"], 0);
    assert_eq!(empty["benchmarks_more"], false);

    holdings(&f, &db).await;
    let small = created(
        &f,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 30000, "monthly_contribution": 1000 }),
    )
    .await;
    let large = created(
        &f,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 90000, "monthly_contribution": 1000,
                "target_date": format!("{}-01", today().year() + 5) }),
    )
    .await;
    let income = created(
        &f,
        "/api/v1/objectives",
        json!({ "kind": "monthly_income", "target": 500, "monthly_contribution": 1500 }),
    )
    .await;
    let everything = created(
        &f,
        "/api/v1/portfolios/all/objectives",
        json!({ "kind": "net_worth", "target": 1000000,
                "target_date": format!("{}-01", today().year() + 10) }),
    )
    .await;
    created(
        &f,
        "/api/v1/benchmark-objectives",
        json!({ "index_code": "cdi", "rule": "percent_of", "value": 110, "main_window": "12m" }),
    )
    .await;

    // A carteira: os em andamento na ordem da tela, com os números da rota.
    // Sem portfolio, a única carteira ativa, como o app.
    let whole = ok(&f, "get_objectives", json!({})).await;
    informs_only(&whole);
    assert_eq!(list(&whole["groups"]).len(), 1);
    let mcp = group(&whole, "Minha carteira").clone();
    let named = ok(
        &f,
        "get_objectives",
        json!({ "portfolio": " minha carteira " }),
    )
    .await;
    assert_eq!(named["groups"], whole["groups"]);
    let page = screen(&f, "/api/v1/objectives").await;
    assert_eq!(mcp["premises"], page["defaults"]);
    let ids: Vec<&str> = list(&mcp["objectives"])
        .iter()
        .map(|o| o["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [small.as_str(), large.as_str(), income.as_str()]);
    for objective in list(&mcp["objectives"]) {
        let id = objective["id"].as_str().unwrap();
        same_objective(objective, find(&page["objectives"], "id", id));
        let need = screen(&f, &format!("/api/v1/objectives/{id}/need")).await;
        same_need(&objective["need"], &need);
        assert!(objective["need"].get("sensitivity").is_none());
    }
    let first = &mcp["objectives"][0];
    assert_eq!(first["name"], "Patrimônio total");
    assert_eq!(first["step"], "Degrau 1 de 2");
    assert_eq!(mcp["objectives"][1]["step"], "Degrau 2 de 2");
    assert_eq!(mcp["objectives"][2]["name"], "Renda mensal (média)");
    assert!(mcp["objectives"][2]["forecast"]["monthly"].is_number());
    let capacity = &mcp["objectives"][2]["forecast"];
    assert!(capacity["no_data_total"].is_number(), "{capacity}");
    assert_eq!(capacity["truncated"], false);
    assert!(whole["note"].as_str().unwrap().contains("não promessa"));
    assert!(whole["note"]
        .as_str()
        .unwrap()
        .contains("grava a data de conquista"));

    // Ganhar de um índice: o nome da tela e as janelas da rota.
    let benchmarks = screen(&f, "/api/v1/benchmark-objectives").await;
    let index = &mcp["benchmarks"][0];
    assert_eq!(index["name"], "Ganhar de 110% do CDI");
    let route = &benchmarks["objectives"][0];
    assert_eq!(index["break_even"], route["break_even"]);
    assert_eq!(list(&index["windows"]).len(), list(&route["windows"]).len());
    assert_eq!(
        index["windows"][0]["verdict"],
        route["windows"][0]["verdict"]
    );

    // O limite recorta e avisa.
    let cut = ok(
        &f,
        "get_objectives",
        json!({ "portfolio": "Minha carteira", "limit": 1 }),
    )
    .await;
    assert_eq!(list(&group(&cut, "Minha carteira")["objectives"]).len(), 1);
    assert_eq!(cut["objectives_total"], 3);
    assert_eq!(cut["objectives_more"], true);

    // Um só, pelo nome, com o prazo "só para ver": o "e se" e o prazo com
    // outros aportes, iguais aos da rota.
    let deadline = format!("{}-06", today().year() + 3);
    let one = ok(
        &f,
        "get_objectives",
        json!({ "portfolio": "Minha carteira", "objective": "Renda mensal (média)",
                "deadline": deadline }),
    )
    .await;
    let focus = &one["objective"];
    assert_eq!(focus["id"], income.as_str());
    assert_eq!(one["scope"]["name"], "Minha carteira");
    let need = screen(
        &f,
        &format!("/api/v1/objectives/{income}/need?deadline={deadline}"),
    )
    .await;
    same_need(&focus["need"], &need);
    assert_eq!(focus["need"]["deadline_source"], "query");
    assert_eq!(focus["need"]["sensitivity"], need["sensitivity"]);
    assert_eq!(
        focus["need"]["months_by_contribution"],
        need["months_by_contribution"]
    );

    // "Todas" pelo nome: os objetivos de "Todas", medidos na soma das
    // carteiras.
    let all = ok(&f, "get_objectives", json!({ "portfolio": "Todas" })).await;
    let page_all = screen(&f, "/api/v1/portfolios/all/objectives").await;
    assert_eq!(list(&all["groups"]).len(), 1);
    let all = group(&all, "all");
    assert_eq!(list(&all["objectives"]).len(), 1);
    assert_eq!(all["objectives"][0]["id"], everything.as_str());
    same_objective(
        &all["objectives"][0],
        find(&page_all["objectives"], "id", &everything),
    );
    assert!(all["objectives"][0]["need"]["required_contribution"].is_object());
    // E pelo nome, o objetivo de "Todas" também se acha sem portfolio.
    let found = ok(&f, "get_objectives", json!({ "objective": everything })).await;
    assert_eq!(found["scope"], "all");
    // O objective vazio vale como não pedido.
    let blank = ok(&f, "get_objectives", json!({ "objective": "  " })).await;
    assert_eq!(blank["groups"], whole["groups"]);

    // As estratégias do objetivo de renda: os caminhos da tela, com os nomes.
    let chosen = site(
        &f,
        "PUT",
        &format!("/api/v1/objectives/{income}/strategy"),
        Some(
            json!({ "kind": "directed", "classes": [{ "asset_class": "br_reits", "share": 100 }] }),
        ),
    )
    .await;
    assert_eq!(chosen.status, StatusCode::OK, "{}", chosen.text);
    let board = screen(&f, &format!("/api/v1/objectives/{income}/strategies")).await;
    for objective in ["Renda mensal (média)", "monthly_income", income.as_str()] {
        let mcp = ok(
            &f,
            "get_objective_strategies",
            json!({ "objective": format!(" {objective} ") }),
        )
        .await;
        informs_only(&mcp);
        assert_eq!(mcp["objective"]["id"], income.as_str());
        assert_eq!(mcp["assumptions"], board["assumptions"]);
        assert_eq!(mcp["distance_now"], board["distance_now"]);
        let paths = list(&mcp["paths"]);
        let screen_paths = list(&board["strategies"]);
        assert_eq!(paths.len(), screen_paths.len(), "{mcp}");
        for (m, s) in paths.iter().zip(screen_paths) {
            for key in [
                "headline",
                "capital",
                "required_contribution",
                "net_yield_percent",
                "chosen",
            ] {
                assert_eq!(m[key], s[key], "{key}: {m} x {s}");
            }
            assert_eq!(
                m["goal_effect_once"]["distance_after"],
                s["goal_effect_once"]["distance_after"]
            );
        }
        assert_eq!(paths[0]["name"], "Pela meta da carteira");
        assert_eq!(mcp["chosen"], "Direcionado a FIIs");
        let chosen: Vec<&Value> = paths.iter().filter(|p| p["chosen"] == true).collect();
        assert_eq!(chosen.len(), 1);
        assert_eq!(chosen[0]["name"], "Direcionado a FIIs");
        assert!(paths.iter().all(|p| p.get("notices").is_none()));
        assert!(mcp["notices"].is_array());
        assert!(mcp["notices_total"].is_number());
    }
    let amount = ok(
        &f,
        "get_objective_strategies",
        json!({ "objective": large, "amount": 2500, "deadline": deadline }),
    )
    .await;
    let board = screen(
        &f,
        &format!("/api/v1/objectives/{large}/strategies?amount=2500&deadline={deadline}"),
    )
    .await;
    assert_eq!(amount["amount"], 2500.0);
    assert_eq!(amount["deadline_source"], "query");
    let mine = amount["paths"][0]["goal_effect_once"].as_object().unwrap();
    assert!(!mine.is_empty());
    for (key, value) in mine {
        assert_eq!(
            value, &board["strategies"][0]["goal_effect_once"][key],
            "{key}"
        );
    }

    // O que não dá, recusa com o motivo.
    let unknown = refused(&f, "get_objectives", json!({ "portfolio": "Outra" })).await;
    assert!(unknown.contains("Minha carteira"), "{unknown}");
    let loose = refused(&f, "get_objectives", json!({ "deadline": "2030-01" })).await;
    assert!(loose.contains("objective"), "{loose}");
    let zero = refused(&f, "get_objectives", json!({ "limit": 0 })).await;
    assert!(zero.contains("limit vai de 1 a 50"), "{zero}");
    let stranger = refused(
        &f,
        "get_objectives",
        json!({ "objective": Uuid::new_v4().to_string() }),
    )
    .await;
    assert!(stranger.contains("não encontrado"), "{stranger}");
    let extra = refused(&f, "get_objectives", json!({ "objetivo": "x" })).await;
    assert!(extra.contains("Argumentos inválidos"), "{extra}");
    let past = refused(
        &f,
        "get_objectives",
        json!({ "portfolio": "Minha carteira", "objective": income, "deadline": "2000-01" }),
    )
    .await;
    assert!(past.contains("recusou"), "{past}");
    let of_all = refused(
        &f,
        "get_objective_strategies",
        json!({ "objective": everything }),
    )
    .await;
    assert!(of_all.contains("de \"Todas\""), "{of_all}");
    let todas = refused(
        &f,
        "get_objective_strategies",
        json!({ "objective": income, "portfolio": "Todas" }),
    )
    .await;
    assert!(todas.contains("\"Todas\" não tem meta"), "{todas}");
    let negative = refused(
        &f,
        "get_objective_strategies",
        json!({ "objective": income, "amount": -1 }),
    )
    .await;
    assert!(negative.contains("amount"), "{negative}");
    let missing = refused(&f, "get_objective_strategies", json!({})).await;
    assert!(missing.contains("Argumentos inválidos"), "{missing}");
    let blank = refused(&f, "get_objective_strategies", json!({ "objective": " " })).await;
    assert!(blank.contains("objective vai com"), "{blank}");

    // O prazo "só para ver" tem o horizonte da projeção: 100 anos.
    for tool in ["get_objectives", "get_objective_strategies"] {
        let far = refused(
            &f,
            tool,
            json!({ "objective": income, "deadline": "9999-12" }),
        )
        .await;
        assert!(far.contains("deadline vai até"), "{tool}: {far}");
    }
}

/// A data de conquista guardada de um objetivo.
async fn achieved_at(pool: &sqlx::PgPool, id: &str) -> Option<OffsetDateTime> {
    sqlx::query_scalar("select achieved_at from objectives where id = $1")
        .bind(Uuid::parse_str(id).unwrap())
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Os ids dos objetivos de uma lista.
fn ids(value: &Value) -> Vec<&str> {
    list(value)
        .iter()
        .map(|o| o["id"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn with_several_portfolios_each_scope_is_its_own_group() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    holdings(&f, &db).await;

    // A carteira 1 (R$ 16.000): dois patrimônios por vir e a renda.
    let small = created(
        &f,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 100000, "monthly_contribution": 1000 }),
    )
    .await;
    let won = created(
        &f,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 20000, "monthly_contribution": 1000 }),
    )
    .await;
    let income = created(
        &f,
        "/api/v1/objectives",
        json!({ "kind": "monthly_income", "target": 500, "monthly_contribution": 1500 }),
    )
    .await;

    // Com mais R$ 10.000, o de R$ 20.000 chega; a leitura do assistente
    // grava a conquista, como abrir a página.
    add_by_app(
        &f,
        json!({ "asset_class": "fixed_income", "display_name": "CDB Extra", "amount": 10000,
                "score_override": 5 }),
    )
    .await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    assert!(achieved_at(&pool, &won).await.is_none());
    let one = ok(&f, "get_objectives", json!({})).await;
    assert_eq!(
        group(&one, "Minha carteira")["conquests"][0]["id"],
        won.as_str()
    );
    assert!(achieved_at(&pool, &won).await.is_some());

    // A segunda carteira (só renda fixa) e "Todas".
    let second = site(
        &f,
        "POST",
        "/api/v1/portfolios",
        Some(json!({ "name": "Renda fictícia" })),
    )
    .await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.text);
    let other = second.body["id"].as_str().unwrap().to_owned();
    let prefix = format!("/api/v1/portfolios/{other}");
    let goals = site(
        &f,
        "PUT",
        &format!("{prefix}/goals"),
        Some(json!({ "targets": { "fixed_income": 100 } })),
    )
    .await;
    assert_eq!(goals.status, StatusCode::OK, "{}", goals.text);
    let fixed = site(
        &f,
        "POST",
        &format!("{prefix}/assets"),
        Some(
            json!({ "asset_class": "fixed_income", "display_name": "CDB Fictício",
                     "amount": 5000, "score_override": 5 }),
        ),
    )
    .await;
    assert_eq!(fixed.status, StatusCode::CREATED, "{}", fixed.text);
    let wealth = created(
        &f,
        &format!("{prefix}/objectives"),
        json!({ "kind": "net_worth", "target": 50000, "monthly_contribution": 500 }),
    )
    .await;
    let class = created(
        &f,
        &format!("{prefix}/objectives"),
        json!({ "kind": "class_value", "asset_class": "fixed_income", "target": 20000,
                "monthly_contribution": 500 }),
    )
    .await;
    let everything = created(
        &f,
        "/api/v1/portfolios/all/objectives",
        json!({ "kind": "net_worth", "target": 1000000,
                "target_date": format!("{}-01", today().year() + 10) }),
    )
    .await;

    // Sem portfolio: "Todas" e cada carteira, cada grupo medido no seu
    // alcance, com os números da tela dele.
    let mcp = ok(&f, "get_objectives", json!({})).await;
    informs_only(&mcp);
    let scopes: Vec<&Value> = list(&mcp["groups"]).iter().map(|g| &g["scope"]).collect();
    assert_eq!(scopes.len(), 3, "{mcp}");
    assert_eq!(scopes[0], "all");
    for (name, uri, expected) in [
        (
            "all",
            "/api/v1/portfolios/all".to_owned(),
            vec![everything.as_str()],
        ),
        (
            "Minha carteira",
            "/api/v1".to_owned(),
            vec![small.as_str(), income.as_str()],
        ),
        (
            "Renda fictícia",
            prefix.clone(),
            vec![wealth.as_str(), class.as_str()],
        ),
    ] {
        let mine = group(&mcp, name);
        let mut shown = ids(&mine["objectives"]);
        shown.sort_unstable();
        let mut wanted = expected.clone();
        wanted.sort_unstable();
        assert_eq!(shown, wanted, "{name}");
        let page = screen(&f, &format!("{uri}/objectives")).await;
        assert_eq!(mine["premises"], page["defaults"], "{name}");
        for objective in list(&mine["objectives"]) {
            let id = objective["id"].as_str().unwrap();
            same_objective(objective, find(&page["objectives"], "id", id));
            let need = screen(&f, &format!("{uri}/objectives/{id}/need")).await;
            same_need(&objective["need"], &need);
        }
    }
    assert_eq!(mcp["objectives_total"], 5);
    assert_eq!(mcp["conquests_total"], 1);

    // O teto conta o total, somando os grupos.
    let cut = ok(&f, "get_objectives", json!({ "limit": 2 })).await;
    let shown: usize = list(&cut["groups"])
        .iter()
        .map(|g| list(&g["objectives"]).len())
        .sum();
    assert_eq!(shown, 2);
    assert_eq!(cut["objectives_total"], 5);
    assert_eq!(cut["objectives_more"], true);
    assert_eq!(group(&cut, "Renda fictícia")["objectives"], json!([]));

    // A conquista: a data de Brasília, quanto levou e o próximo degrau; o
    // prazo "só para ver" não cabe nela.
    let conquest = ok(&f, "get_objectives", json!({ "objective": won })).await;
    assert_eq!(conquest["scope"]["name"], "Minha carteira");
    let conquest = &conquest["objective"];
    assert_eq!(conquest["achieved_on"], today().to_string());
    assert_eq!(conquest["took_months"], 0);
    assert_eq!(conquest["step"], "Degrau 1 de 2");
    assert_eq!(conquest["next_step"]["id"], small.as_str());
    let deadline = format!("{}-06", today().year() + 3);
    let done = refused(
        &f,
        "get_objectives",
        json!({ "objective": won, "deadline": deadline }),
    )
    .await;
    assert!(done.contains("já foi conquistado"), "{done}");

    // O mesmo nome em vários alcances: recusa, com onde cada um está.
    for tool in [
        "get_objectives",
        "get_objective_strategies",
        "get_basket_candidates",
    ] {
        let twice = refused(&f, tool, json!({ "objective": "Patrimônio total" })).await;
        assert!(twice.contains("Mais de um objetivo"), "{tool}: {twice}");
        assert!(
            twice.contains("da carteira Minha carteira"),
            "{tool}: {twice}"
        );
        assert!(
            twice.contains("da carteira Renda fictícia"),
            "{tool}: {twice}"
        );
        assert!(twice.contains("de \"Todas\""), "{tool}: {twice}");
    }

    // Achou em um alcance só: usa. As estratégias são as da carteira dele.
    let board = ok(
        &f,
        "get_objective_strategies",
        json!({ "objective": "class_value" }),
    )
    .await;
    assert_eq!(board["portfolio"]["name"], "Renda fictícia");
    assert_eq!(board["objective"]["id"], class.as_str());
    let route = screen(&f, &format!("{prefix}/objectives/{class}/strategies")).await;
    assert_eq!(board["assumptions"], route["assumptions"]);
    assert_eq!(
        list(&board["paths"]).len(),
        list(&route["strategies"]).len()
    );

    // A cesta: a régua do alcance do objetivo; sem objetivo, "Todas"; numa
    // carteira sem classe com régua, a cesta vazia diz por quê.
    let paying = ok(
        &f,
        "get_basket_candidates",
        json!({ "objective": "Renda mensal (média)" }),
    )
    .await;
    assert_eq!(paying["scope"]["name"], "Minha carteira");
    assert_eq!(paying["income_objective"], true);
    let all = ok(&f, "get_basket_candidates", json!({})).await;
    assert_eq!(all["scope"], "all");
    let empty = ok(
        &f,
        "get_basket_candidates",
        json!({ "portfolio": "Renda fictícia" }),
    )
    .await;
    assert_eq!(empty["classes"], json!([]));
    assert!(empty["settings"].is_object(), "{empty}");
    let why = empty["empty_reason"].as_str().unwrap();
    assert!(why.contains("na carteira Renda fictícia"), "{why}");

    // As calculadoras, com várias carteiras e sem portfolio: "Todas".
    let filled = ok(&f, "calculate", json!({ "kind": "compound" })).await;
    assert_eq!(filled["portfolio"], Value::Null);
    let page_all = screen(&f, "/api/v1/portfolios/all/objectives").await;
    assert_eq!(
        filled["inputs"]["monthly"],
        page_all["defaults"]["monthly_contribution"]
    );
}

// --------------------------------------------------------------- cesta --

/// Como cada fundo de mentira responde às regras de imóveis da pessoa.
#[derive(Clone, Copy)]
enum Answers {
    AllYes,
    OneNo,
    Nothing,
}

/// HASH11 está na carteira; AAAA11 e BBBB11 pagam; FFFF11 nunca pagou;
/// GGGG11 não tem resposta nem dado de provento.
const FUNDS: [(&str, Answers); 5] = [
    ("HASH11", Answers::AllYes),
    ("AAAA11", Answers::AllYes),
    ("BBBB11", Answers::OneNo),
    ("FFFF11", Answers::AllYes),
    ("GGGG11", Answers::Nothing),
];

fn screen_row(symbol: &str, today: Date) -> ScreenRow {
    ScreenRow {
        symbol: symbol.to_owned(),
        kind: Kind::Fund,
        issuer: symbol[..4].to_owned(),
        isin: format!("BR{}CTF000", &symbol[..4]),
        name: format!("FII {} FICTICIO", &symbol[..4]),
        price: dec!(100),
        price_date: today,
        previous_close: Some(dec!(99)),
        liquidity: Some(dec!(3000000)),
        sessions: 30,
        sector: Some("Tijolo".to_owned()),
        subsector: None,
        segment: Some(format!("Segmento {}", &symbol[..1])),
        values: Default::default(),
        gaps: Default::default(),
        earnings_per_share: None,
        book_value_per_share: None,
        dividends_12m: None,
        total_shares: None,
        judicial_recovery: Some(false),
    }
}

async fn answer(pool: &sqlx::PgPool, symbol: &str, rule: AutoRule, value: bool) {
    let mut evidence =
        serde_json::to_value(Outcome::without_data(Reason::Pending).evidence).unwrap();
    evidence["reason"] = Value::Null;
    let now = OffsetDateTime::now_utc();
    sqlx::query(
        "insert into auto_answers (rule, symbol, answer, evidence, computed_at, answer_since)
         values ($1, $2, $3, $4, $5, $5)",
    )
    .bind(rule.code())
    .bind(symbol)
    .bind(value)
    .bind(evidence)
    .bind(now)
    .execute(pool)
    .await
    .unwrap();
}

fn fund_income(symbol: &str, points: &[Payout], today: Date) -> MarketIncome {
    let income = yields::scenario(
        Sources {
            labeled: None,
            history: Some(points),
            history_as_of: None,
        },
        TaxOrigin::BrazilReit,
        today,
    )
    .unwrap();
    MarketIncome {
        market: IncomeMarket::B3,
        symbol: symbol.to_owned(),
        kind: PaperKind::Fund,
        income,
        recent_source: RecentSource::Yahoo,
        history_fetched_at: Some(OffsetDateTime::now_utc()),
        computed_at: OffsetDateTime::now_utc(),
    }
}

/// O mercado de mentira: a tela dos fundos, as respostas às regras de imóveis
/// que a pessoa já tem ligadas e a renda por cota de quem está fora.
async fn market(db: &Database) {
    let today = today();
    let rows: Vec<ScreenRow> = FUNDS.iter().map(|(s, _)| screen_row(s, today)).collect();
    db.store
        .replace_market_screen(&rows, Some(today), OffsetDateTime::now_utc())
        .await
        .unwrap();
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    let rules: Vec<AutoRule> = db
        .store
        .questions(user)
        .await
        .unwrap()
        .into_iter()
        .filter(|q| Questionnaire::RealEstate.contains(q.checklist))
        .filter_map(|q| q.auto_rule)
        .collect();
    assert!(!rules.is_empty(), "a régua de imóveis padrão tem regra");
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    for (symbol, answers) in FUNDS {
        for (i, rule) in rules.iter().enumerate() {
            let value = match answers {
                Answers::AllYes => Some(true),
                Answers::OneNo => Some(i + 1 < rules.len()),
                Answers::Nothing => None,
            };
            if let Some(v) = value {
                answer(&pool, symbol, *rule, v).await;
            }
        }
    }
    let points: Vec<Payout> = (0..6)
        .map(|k| Payout {
            ex_date: today - Duration::days(365 * k + 100),
            pay_date: None,
            gross: dec!(1.00),
            kind: IncomeKind::Dividend,
        })
        .collect();
    let incomes = vec![
        fund_income("AAAA11", &points, today),
        fund_income("BBBB11", &points, today),
        fund_income("FFFF11", &[], today),
    ];
    db.store
        .replace_market_income(
            IncomeMarket::B3,
            &[PaperKind::Stock, PaperKind::Unit, PaperKind::Fund],
            &incomes,
        )
        .await
        .unwrap();
}

fn symbols(class: &Value) -> Vec<String> {
    list(&class["rows"])
        .iter()
        .map(|r| r["symbol"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn the_basket_starts_like_the_app() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    holdings(&f, &db).await;
    market(&db).await;
    let income = created(
        &f,
        "/api/v1/objectives",
        json!({ "kind": "monthly_income", "target": 500 }),
    )
    .await;

    // A régua dos FIIs como a página abre: sem nenhum "Não".
    let mcp = ok(
        &f,
        "get_basket_candidates",
        json!({ "portfolio": "Minha carteira", "asset_class": "br_reits" }),
    )
    .await;
    informs_only(&mcp);
    let route = screen(
        &f,
        "/api/v1/strategies/candidates?class=br_reits&answers=without_no&page_size=10",
    )
    .await;
    let class = &mcp["classes"][0];
    assert_eq!(class["asset_class"], "br_reits");
    assert_eq!(class["class_name"], "Fundos Imobiliários");
    for key in [
        "total",
        "matched",
        "members",
        "eligible",
        "excluded",
        "criteria_count",
    ] {
        assert_eq!(class[key], route[key], "{key}");
    }
    let expected: Vec<String> = list(&route["rows"])
        .iter()
        .map(|r| r["symbol"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(symbols(class), expected);
    assert!(!symbols(class).contains(&"BBBB11".to_owned()), "{class}");
    assert_eq!(class["hidden"]["with_no"], 1);
    assert_eq!(class["hidden"]["not_paying"], 0);
    let held = find(&class["rows"], "symbol", "HASH11");
    assert_eq!(held["in_portfolio"], true);
    let outside = find(&class["rows"], "symbol", "AAAA11");
    assert_eq!(outside["needs_study"], true);
    assert_eq!(outside["name"], "FII AAAA FICTICIO");
    assert!(outside.get("issuer").is_none());
    assert_eq!(mcp["settings"], route["settings"]);

    // Ver todos: o "Não" volta.
    let all = ok(
        &f,
        "get_basket_candidates",
        json!({ "asset_class": "br_reits", "show_all": true, "portfolio": "Minha carteira" }),
    )
    .await;
    assert!(symbols(&all["classes"][0]).contains(&"BBBB11".to_owned()));
    assert_eq!(all["classes"][0]["hidden"], Value::Null);

    // No objetivo de renda, só quem paga: FFFF11 (nunca pagou) e GGGG11 (sem
    // dado) ficam de fora, contados.
    let paying = ok(
        &f,
        "get_basket_candidates",
        json!({ "objective": "Renda mensal (média)", "portfolio": "Minha carteira" }),
    )
    .await;
    assert_eq!(paying["income_objective"], true);
    assert_eq!(paying["objective"]["id"], income.as_str());
    let route = screen(
        &f,
        &format!(
            "/api/v1/strategies/candidates?class=br_reits&objective_id={income}\
             &answers=without_no&payer=paying&page_size=10"
        ),
    )
    .await;
    let reits = find(&paying["classes"], "asset_class", "br_reits");
    let expected: Vec<String> = list(&route["rows"])
        .iter()
        .map(|r| r["symbol"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(symbols(reits), expected);
    assert!(!symbols(reits).contains(&"FFFF11".to_owned()));
    assert!(
        reits["hidden"]["not_paying"].as_u64().unwrap() >= 2,
        "{reits}"
    );

    // O limite recorta e avisa; a página seguinte continua.
    let cut = ok(
        &f,
        "get_basket_candidates",
        json!({ "asset_class": "br_reits", "show_all": true, "limit": 2 }),
    )
    .await;
    let first = &cut["classes"][0];
    assert_eq!(list(&first["rows"]).len(), 2);
    assert_eq!(first["more"], true);
    assert_eq!(cut["scope"]["name"], "Minha carteira");
    let next = ok(
        &f,
        "get_basket_candidates",
        json!({ "asset_class": "br_reits", "show_all": true, "limit": 2, "page": 2 }),
    )
    .await;
    assert_ne!(symbols(first), symbols(&next["classes"][0]));

    // O que não dá, recusa com o motivo.
    let class = refused(
        &f,
        "get_basket_candidates",
        json!({ "asset_class": "crypto" }),
    )
    .await;
    assert!(class.contains("br_stocks"), "{class}");
    let many = refused(&f, "get_basket_candidates", json!({ "limit": 51 })).await;
    assert!(many.contains("limit vai de 1 a 50"), "{many}");
    let nobody = refused(
        &f,
        "get_basket_candidates",
        json!({ "portfolio": "Nenhuma" }),
    )
    .await;
    assert!(nobody.contains("Minha carteira"), "{nobody}");
    let stranger = refused(
        &f,
        "get_basket_candidates",
        json!({ "objective": "Valor em REITs" }),
    )
    .await;
    assert!(stranger.contains("não encontrado"), "{stranger}");
}

// --------------------------------------------------------- calculadoras --

#[tokio::test]
async fn the_calculators_are_the_screen_account() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    holdings(&f, &db).await;

    // Juros compostos: o que a pessoa já tem é o patrimônio de hoje; a conta
    // é a da tela (R$ 10.000 a 12% ao ano por 2 anos dão R$ 12.544).
    let filled = ok(&f, "calculate", json!({ "kind": "compound" })).await;
    informs_only(&filled);
    let page = screen(&f, "/api/v1/objectives").await;
    assert_eq!(
        filled["inputs"]["monthly"],
        page["defaults"]["monthly_contribution"]
    );
    let total = screen(&f, "/api/v1/portfolio").await["total_value"].clone();
    assert_eq!(filled["inputs"]["initial"], total);
    assert_eq!(filled["prefilled"], json!(["initial", "monthly"]));
    assert_eq!(filled["calculation_only"], true);
    assert!(filled["note"].as_str().unwrap().contains("não é conselho"));
    let fixed = ok(
        &f,
        "calculate",
        json!({ "kind": "compound", "initial": 10000, "monthly": 0,
                "annual_rate_percent": 12, "years": 2, "target": 12000 }),
    )
    .await;
    assert_eq!(fixed["result"]["balance"], 12544.0);
    assert_eq!(fixed["result"]["months_to_target"], 20);
    assert_eq!(fixed["prefilled"], json!([]));

    // Reserva e renda com proventos: os exemplos da tela.
    let reserve = ok(
        &f,
        "calculate",
        json!({ "kind": "emergency_reserve", "monthly_expense": 4000, "saved": 9000,
                "monthly_saving": 1000 }),
    )
    .await;
    assert_eq!(reserve["result"]["target"], 24000.0);
    assert_eq!(reserve["result"]["months_to_complete"], 15);
    let income = ok(
        &f,
        "calculate",
        json!({ "kind": "income", "monthly_income": 5000, "yield_percent": 8,
                "current": 300000, "portfolio": "Minha carteira" }),
    )
    .await;
    assert_eq!(income["result"]["required"], 750000.0);
    assert_eq!(income["result"]["missing"], 450000.0);
    assert_eq!(income["portfolio"]["name"], "Minha carteira");

    // Número mágico: o preço, o último rendimento e as cotas da rota da tela.
    let magic = ok(
        &f,
        "calculate",
        json!({ "kind": "fii_magic_number", "symbol": "hash11" }),
    )
    .await;
    let route = screen(&f, "/api/v1/fii/magic-number?symbol=HASH11").await;
    assert_eq!(magic["inputs"]["price"], route["price"]);
    assert_eq!(magic["inputs"]["monthly_yield"], route["last_yield"]);
    assert_eq!(magic["inputs"]["owned"], route["owned"]);
    assert_eq!(magic["result"]["needed"], 120.0);
    assert_eq!(magic["result"]["missing"], 20.0);
    assert_eq!(magic["result"]["cost"], 1200.0);
    let asked = ok(
        &f,
        "calculate",
        json!({ "kind": "fii_magic_number", "price": 142, "monthly_yield": 0.95, "owned": 10 }),
    )
    .await;
    assert_eq!(
        asked["result"],
        json!({ "needed": 150.0, "owned": 10.0, "missing": 140.0, "cost": 19880.0 })
    );

    // O que não dá, recusa com o motivo.
    let expense = refused(&f, "calculate", json!({ "kind": "emergency_reserve" })).await;
    assert!(expense.contains("monthly_expense"), "{expense}");
    let foreign = refused(
        &f,
        "calculate",
        json!({ "kind": "income", "monthly_income": 1, "years": 3 }),
    )
    .await;
    assert!(
        foreign.contains("years não é da calculadora income"),
        "{foreign}"
    );
    let price = refused(&f, "calculate", json!({ "kind": "fii_magic_number" })).await;
    assert!(price.contains("price"), "{price}");
    let unknown = refused(
        &f,
        "calculate",
        json!({ "kind": "fii_magic_number", "symbol": "ZZZZ11" }),
    )
    .await;
    assert!(unknown.contains("ZZZZ11"), "{unknown}");
    let kind = refused(&f, "calculate", json!({ "kind": "lottery" })).await;
    assert!(kind.contains("Argumentos inválidos"), "{kind}");
    let nobody = refused(
        &f,
        "calculate",
        json!({ "kind": "compound", "portfolio": "Nenhuma" }),
    )
    .await;
    assert!(nobody.contains("Minha carteira"), "{nobody}");
}
