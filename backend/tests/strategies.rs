//! Estratégias de aporte (`docs/estrategias.md`): os caminhos de um objetivo,
//! a estratégia escolhida, o plano e o registro do aporte com ela, e a
//! migração `0057` sob a versão anterior. Carteira e proventos fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::*;
use prumo::dividends::{DividendEvent, DividendHistory};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// `per_window` pagamentos de `amount` em cada uma de 6 janelas de 365 dias
/// (a mais velha incompleta: a média usa as 5 inteiras).
async fn paid(db: &Database, symbol: &str, amount: Decimal, per_window: i64) {
    let today = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());
    let step = 360 / per_window;
    let events = (0..6)
        .flat_map(|k| {
            (0..per_window).map(move |j| DividendEvent {
                ex_date: today - Duration::days(365 * k + 10 + step * j),
                amount,
            })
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

async fn create(app: &TestApp, body: Value) -> Value {
    let reply = post(&app.router, "/api/v1/assets", body).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    reply.body
}

/// FIIs 14.200 (meta 40%), ações 10.000 (30%), renda fixa 10.000 (30%).
async fn portfolio(db: &Database, dir: &tempfile_dir::Dir, email: &str) -> (TestApp, String) {
    let app = app(&db.store, email, FakeQuotes::with_market(), &dir.path());
    let goals = put(
        &app.router,
        "/api/v1/goals",
        json!({ "targets": { "br_reits": 40, "br_stocks": 30, "fixed_income": 30 } }),
    )
    .await;
    assert_eq!(goals.status, StatusCode::OK, "{}", goals.text);
    create(
        &app,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 100, "score_override": 8 }),
    )
    .await;
    create(
        &app,
        json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 200, "score_override": 8 }),
    )
    .await;
    create(
        &app,
        json!({ "asset_class": "fixed_income", "display_name": "Tesouro Selic", "amount": 10000, "score_override": 5 }),
    )
    .await;
    let objective = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "monthly_income", "target": 500, "monthly_contribution": 1500 }),
    )
    .await;
    assert_eq!(objective.status, StatusCode::CREATED, "{}", objective.text);
    let id = objective.body["id"].as_str().unwrap().to_owned();
    (app, id)
}

/// "Informa, não recomenda": nenhuma resposta das estratégias usa as palavras
/// que empurram uma escolha.
fn informs_only(text: &str) {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .collect();
    for banned in [
        "compre",
        "venda",
        "recomendado",
        "melhores",
        "oportunidade",
        "deveria",
        "garantido",
        "barato",
        "caro",
    ] {
        assert!(!words.contains(&banned), "{banned} em {text}");
    }
    for banned in [
        "melhor ativo",
        "vale a pena",
        "carteira ideal",
        "preco justo",
        "preço justo",
    ] {
        assert!(!lower.contains(banned), "{banned} em {text}");
    }
}

fn entry<'a>(body: &'a Value, kind: &str, class: Option<&str>) -> &'a Value {
    body["strategies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| {
            s["kind"] == kind
                && class.is_none_or(|c| s["classes"][0]["asset_class"] == c)
                && !s["custom"].as_bool().unwrap()
        })
        .unwrap_or_else(|| panic!("sem {kind} {class:?}: {body}"))
}

#[tokio::test]
async fn strategies_plans_and_contributions() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    // KNRI11: R$ 0,10 por mês (R$ 1,20 por janela); WEGE3: R$ 0,25 por
    // trimestre (R$ 1,00 por janela, sem rótulo: 17,5% de JCP sobre tudo).
    paid(&db, "KNRI11.SA", dec!(0.10), 12).await;
    paid(&db, "WEGE3.SA", dec!(0.25), 4).await;

    the_paths_side_by_side(&db, &dir).await;
    the_chosen_strategy(&db, &dir).await;
    plans_by_strategy(&db, &dir).await;
    contributions_record_the_strategy(&db, &dir).await;
    the_previous_version_runs_on_the_new_database(&db, &dir).await;
}

async fn the_paths_side_by_side(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = portfolio(db, dir, "estrategias@prumo.test").await;
    let reply = get(
        &app.router,
        &format!("/api/v1/objectives/{id}/strategies?deadline=2099-12"),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    informs_only(&reply.text);
    let body = &reply.body;
    // I0 = (100 × 1,20 + 200 × 1,00 × 0,825) ÷ 12 = 23,75.
    assert_eq!(body["capacity"]["monthly"], 23.75);
    assert_eq!(body["capacity"]["monthly_12m"], 23.75);
    assert_eq!(body["capacity"]["missing"], 476.25);
    assert_eq!(body["capacity"]["bases_diverge"], false);
    assert_eq!(body["amount"], 1500.0);
    assert_eq!(body["deadline"], "2099-12");
    assert_eq!(body["assumptions"]["starting_income"], 23.75);
    assert_eq!(body["assumptions"]["income_yield_source"], "scenario");
    // Um balanceado e um direcionado por classe com meta, na ordem da carteira.
    let kinds: Vec<(String, Value)> = body["strategies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["kind"].as_str().unwrap().to_owned(), s["classes"].clone()))
        .collect();
    assert_eq!(kinds.len(), 4, "{kinds:?}");
    assert_eq!(kinds[0].0, "balanced");
    assert_eq!(kinds[1].1[0]["asset_class"], "br_stocks");
    assert_eq!(kinds[2].1[0]["asset_class"], "br_reits");
    assert_eq!(kinds[3].1[0]["asset_class"], "fixed_income");
    // Direcionado a FIIs: 12 × 476,25 ÷ (1,20 ÷ 142) = 676.275,00.
    let reits = entry(body, "directed", Some("br_reits"));
    assert_eq!(reits["capital"]["capital"], 676275.0, "{reits}");
    assert_eq!(reits["net_yield_percent"], 0.85);
    assert_eq!(reits["bases_diverge"], false);
    assert_eq!(reits["goal_effect_once"]["moves_away_from_start"], true);
    assert!(reits["eta"]["base"]["today"]["state"].is_string());
    assert!(reits["required_contribution"]["today"]["amount"].is_number());
    assert!(
        reits["capital_other_mode"]["capital"].is_number(),
        "{reits}"
    );
    // Renda fixa não compra renda: sem capital, com o motivo.
    let fixed = entry(body, "directed", Some("fixed_income"));
    assert_eq!(fixed["capital"]["capital"], Value::Null);
    assert_eq!(fixed["capital"]["reason"], "no_yield");
    let balanced = entry(body, "balanced", None);
    assert!(balanced["capital"]["capital"].as_f64().unwrap() > 676275.0);
    assert_eq!(balanced["goal_effect_path"]["distance_after"], 0.0);
    // De onde vem o rendimento: as cinco janelas e as marcas.
    let knri = find(&body["assets"], "symbol", "KNRI11");
    assert_eq!(knri["windows"], json!([1.2, 1.2, 1.2, 1.2, 1.2]));
    assert_eq!(knri["years"], 5);
    assert_eq!(knri["yield_percent"], 0.85);
    assert_eq!(knri["marks"], json!([]));
    let wege = find(&body["assets"], "symbol", "WEGE3");
    assert_eq!(wege["net_factor"], 0.825);
    assert_eq!(wege["marks"][0]["code"], "tax_composition_unknown");
    assert!(body["distance_now"].is_number());

    // O sob medida e um direcionado só; o prazo no passado é recusado.
    let mixed = get(
        &app.router,
        &format!("/api/v1/objectives/{id}/strategies?directed=br_reits&mix=br_reits%3A60%2Cbr_stocks%3A40"),
    )
    .await;
    assert_eq!(mixed.status, StatusCode::OK, "{}", mixed.text);
    assert_eq!(mixed.body["strategies"].as_array().unwrap().len(), 3);
    assert_eq!(mixed.body["strategies"][2]["custom"], true);
    assert_eq!(mixed.body["strategies"][2]["classes"][1]["share"], 40.0);
    let past = get(
        &app.router,
        &format!("/api/v1/objectives/{id}/strategies?deadline=2020-01"),
    )
    .await;
    assert_eq!(past.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(past.body["code"], "deadline_in_the_past");
    informs_only(&past.text);
    let bad = get(
        &app.router,
        &format!("/api/v1/objectives/{id}/strategies?mix=br_reits:60"),
    )
    .await;
    assert_eq!(bad.body["code"], "shares_must_sum_100");
    // "Todas" não tem meta por classe para dividir.
    let all = get(
        &app.router,
        &format!("/api/v1/portfolios/all/objectives/{id}/strategies"),
    )
    .await;
    assert_eq!(all.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(all.body["code"], "portfolio_required");
    let missing = get(
        &app.router,
        &format!("/api/v1/objectives/{}/strategies", Uuid::new_v4()),
    )
    .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);

    // A meta de renda em Objetivos parte da mesma capacidade.
    let list = get(&app.router, "/api/v1/objectives").await;
    let found = find(&list.body["objectives"], "id", &id);
    assert_eq!(found["income_capacity"]["monthly"], 23.75);
    assert!(found["income_capacity"]["floor_month"].as_u64().unwrap() >= 1);
    assert_eq!(found["assumptions"]["starting_income_12m"], 23.75);
    assert_eq!(found["strategy"], Value::Null);
}

async fn the_chosen_strategy(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = portfolio(db, dir, "escolhida@prumo.test").await;
    let path = format!("/api/v1/objectives/{id}/strategy");
    let chosen = put(
        &app.router,
        &path,
        json!({ "kind": "directed", "classes": [{ "asset_class": "br_reits", "share": 100 }] }),
    )
    .await;
    assert_eq!(chosen.status, StatusCode::OK, "{}", chosen.text);
    assert_eq!(chosen.body["kind"], "directed");
    assert_eq!(chosen.body["objective_id"], id.as_str());
    let list = get(&app.router, "/api/v1/objectives").await;
    let found = find(&list.body["objectives"], "id", &id);
    assert_eq!(found["strategy"]["classes"][0]["asset_class"], "br_reits");
    let paths = get(&app.router, &format!("/api/v1/objectives/{id}/strategies")).await;
    assert_eq!(
        entry(&paths.body, "directed", Some("br_reits"))["chosen"],
        true
    );
    assert_eq!(entry(&paths.body, "balanced", None)["chosen"], false);
    assert_eq!(paths.body["chosen"]["kind"], "directed");

    for (body, code) in [
        (
            json!({ "kind": "directed", "classes": [{ "asset_class": "br_reits", "share": 90 }] }),
            "shares_must_sum_100",
        ),
        (json!({ "kind": "directed" }), "strategy_class_required"),
        (json!({ "kind": "basket" }), "strategy_unavailable"),
    ] {
        let reply = put(&app.router, &path, body).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        informs_only(&reply.text);
        assert_eq!(reply.body["code"], code, "{}", reply.text);
    }
    let other = put(
        &app.router,
        &format!("/api/v1/objectives/{}/strategy", Uuid::new_v4()),
        json!({ "kind": "balanced" }),
    )
    .await;
    assert_eq!(other.status, StatusCode::NOT_FOUND);

    let cleared = delete(&app.router, &path).await;
    assert_eq!(cleared.status, StatusCode::NO_CONTENT);
    let list = get(&app.router, "/api/v1/objectives").await;
    assert_eq!(
        find(&list.body["objectives"], "id", &id)["strategy"],
        Value::Null
    );
}

async fn plans_by_strategy(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = portfolio(db, dir, "plano-estrategia@prumo.test").await;
    // Sem estratégia, o plano de sempre; "balanced" explícito sai igual.
    let plain = post(&app.router, "/api/v1/plans", json!({ "amount": 1000 })).await;
    assert_eq!(plain.status, StatusCode::OK, "{}", plain.text);
    let balanced = post(
        &app.router,
        "/api/v1/plans",
        json!({ "amount": 1000, "strategy": { "kind": "balanced" } }),
    )
    .await;
    assert_eq!(plain.body, balanced.body);
    for field in [
        "amount",
        "invested",
        "change",
        "unallocated",
        "total_before",
        "total_after",
        "items",
        "classes",
        "notices",
        "income",
    ] {
        assert!(plain.body.get(field).is_some(), "{field}");
    }
    // Campo a campo com o plano do motor (o `service::plan` de sempre).
    let user = db
        .store
        .ensure_user("plano-estrategia@prumo.test")
        .await
        .unwrap();
    let (engine, _) = prumo::service::plan(
        &db.store,
        user,
        prumo::domain::portfolio::PortfolioId::first_of(user),
        dec!(1000),
    )
    .await
    .unwrap();
    let money = |v: Decimal| json!(rust_decimal::prelude::ToPrimitive::to_f64(&v).unwrap());
    assert_eq!(plain.body["invested"], money(engine.invested));
    assert_eq!(plain.body["change"], money(engine.change));
    assert_eq!(plain.body["unallocated"], money(engine.unallocated));
    assert_eq!(plain.body["total_after"], money(engine.total_after));
    let items = plain.body["items"].as_array().unwrap();
    assert_eq!(items.len(), engine.items.len());
    for (json_item, item) in items.iter().zip(&engine.items) {
        assert_eq!(json_item["asset_id"], item.asset_id.to_string());
        assert_eq!(json_item["quantity"], money(item.quantity));
        assert_eq!(json_item["value"], money(item.value));
    }
    for (json_class, class) in plain.body["classes"]
        .as_array()
        .unwrap()
        .iter()
        .zip(&engine.classes)
    {
        assert_eq!(json_class["percent_after"], money(class.percent_after));
        assert_eq!(json_class["status"], class.status.as_str());
    }
    assert_eq!(
        plain.body["notices"].as_array().unwrap().len(),
        engine.notices.len()
    );
    assert_eq!(plain.body["strategy"]["kind"], "balanced");
    assert_eq!(plain.body["study"], json!([]));
    assert!(plain.body["goal_effect"]["distance_before"].is_number());
    let effect = find(&plain.body["objective_effects"], "objective_id", &id);
    assert_eq!(effect["before"], 23.75);
    assert_eq!(effect["scope"], "portfolio");

    // Direcionado a FIIs: só FIIs, mesmo acima da meta, com a distância escrita.
    let directed = post(
        &app.router,
        "/api/v1/plans",
        json!({ "amount": 1000, "strategy": { "kind": "directed", "objective_id": id,
                "classes": [{ "asset_class": "br_reits", "share": "100" }] } }),
    )
    .await;
    assert_eq!(directed.status, StatusCode::OK, "{}", directed.text);
    informs_only(&directed.text);
    let items = directed.body["items"].as_array().unwrap();
    assert!(!items.is_empty());
    assert!(items.iter().all(|i| i["asset_class"] == "br_reits"));
    let goal = &directed.body["goal_effect"];
    assert_eq!(goal["verdict"], "farther");
    assert_eq!(goal["moves_away_from_start"], true);
    assert_eq!(goal["turning_point"], Value::Null);
    let reits = find(&directed.body["classes"], "asset_class", "br_reits");
    assert_eq!(reits["target_percent"], 40.0);
    let effect = find(&directed.body["objective_effects"], "objective_id", &id);
    assert!(effect["after"].as_f64().unwrap() > 23.75);
    assert_eq!(directed.body["strategy"]["objective_id"], id.as_str());

    for (body, code) in [
        (
            json!({ "amount": 1000, "strategy": { "kind": "directed", "classes": [
                { "asset_class": "br_reits", "share": 50 }, { "asset_class": "br_stocks", "share": 40 }] } }),
            "shares_must_sum_100",
        ),
        (
            json!({ "amount": 1000, "strategy": { "kind": "basket" } }),
            "strategy_unavailable",
        ),
    ] {
        let reply = post(&app.router, "/api/v1/plans", body).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["code"], code);
    }
    let stranger = post(
        &app.router,
        "/api/v1/plans",
        json!({ "amount": 1000, "strategy": { "kind": "balanced", "objective_id": Uuid::new_v4() } }),
    )
    .await;
    assert_eq!(stranger.status, StatusCode::NOT_FOUND);
}

async fn contributions_record_the_strategy(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = portfolio(db, dir, "aporte-estrategia@prumo.test").await;
    let portfolio = get(&app.router, "/api/v1/portfolio").await;
    let knri = find(&portfolio.body["assets"], "symbol", "KNRI11")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let recorded = post(
        &app.router,
        "/api/v1/contributions",
        json!({ "amount": 710, "items": [{ "asset_id": knri, "quantity": 5, "unit_price": 142 }],
                "strategy": { "kind": "directed", "objective_id": id,
                              "classes": [{ "asset_class": "br_reits", "share": 100 }] } }),
    )
    .await;
    assert_eq!(recorded.status, StatusCode::CREATED, "{}", recorded.text);
    let strategy = &recorded.body["strategy"];
    assert_eq!(strategy["kind"], "directed");
    assert_eq!(strategy["objective_id"], id.as_str());
    // Renda: 23,75 → 23,75 + 5 × 1,20 ÷ 12 = 24,25.
    assert_eq!(strategy["objective_before"], 23.75);
    assert_eq!(strategy["objective_after"], 24.25);
    let before = strategy["goal_distance_before"].as_f64().unwrap();
    let after = strategy["goal_distance_after"].as_f64().unwrap();
    assert!(after > before, "{before} -> {after}");

    let plain = post(
        &app.router,
        "/api/v1/contributions",
        json!({ "amount": 142, "items": [{ "asset_id": knri, "quantity": 1, "unit_price": 142 }] }),
    )
    .await;
    assert_eq!(plain.status, StatusCode::CREATED, "{}", plain.text);
    assert_eq!(plain.body["strategy"], Value::Null);

    let history = get(&app.router, "/api/v1/contributions").await;
    let list = history.body.as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["strategy"], Value::Null);
    assert_eq!(list[1]["strategy"]["classes"][0]["asset_class"], "br_reits");
    assert_eq!(list[1]["strategy"]["goal_distance_after"], after);
}

/// A versão anterior não conhece as colunas novas nem a tabela nova: as
/// consultas dela (copiadas daqui, como estavam) continuam valendo sobre o
/// banco da `0057`, e apagar um objetivo com estratégia e aporte ligado a ele
/// segue funcionando.
async fn the_previous_version_runs_on_the_new_database(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = portfolio(db, dir, "versao-anterior@prumo.test").await;
    let portfolio = get(&app.router, "/api/v1/portfolio").await;
    let knri = find(&portfolio.body["assets"], "symbol", "KNRI11")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    put(
        &app.router,
        &format!("/api/v1/objectives/{id}/strategy"),
        json!({ "kind": "balanced" }),
    )
    .await;
    let recorded = post(
        &app.router,
        "/api/v1/contributions",
        json!({ "amount": 142, "items": [{ "asset_id": knri, "quantity": 1, "unit_price": 142 }],
                "strategy": { "kind": "balanced", "objective_id": id } }),
    )
    .await;
    assert_eq!(recorded.status, StatusCode::CREATED, "{}", recorded.text);
    let contribution = recorded.body["id"].as_str().unwrap().to_owned();
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();

    // O que a versão anterior lê e grava em `contributions`.
    let rows: Vec<(Uuid, Uuid, OffsetDateTime, Decimal, Decimal)> = sqlx::query_as(
        "select id, portfolio_id, created_at, amount, cash_used from contributions
          where portfolio_id = any($1)
          order by created_at desc, id limit 200",
    )
    .bind(vec![Uuid::parse_str(
        recorded.body["portfolio_id"].as_str().unwrap(),
    )
    .unwrap()])
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1);
    let (user,): (Uuid,) = sqlx::query_as("select user_id from contributions where id = $1")
        .bind(Uuid::parse_str(&contribution).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into contributions (id, user_id, portfolio_id, amount, cash_used) values ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(rows[0].1)
    .bind(dec!(100))
    .bind(dec!(0))
    .execute(&pool)
    .await
    .unwrap();

    // Apagar o objetivo (a rota de sempre): a escolha vai junto, o aporte fica.
    let deleted = delete(&app.router, &format!("/api/v1/objectives/{id}")).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.text);
    let history = get(&app.router, "/api/v1/contributions").await;
    let list = history.body.as_array().unwrap();
    assert_eq!(list.len(), 2, "{}", history.text);
    let kept = find(&history.body, "id", &contribution);
    assert_eq!(kept["strategy"]["kind"], "balanced");
    assert_eq!(kept["strategy"]["objective_id"], Value::Null);
    // Só a escolha deste objetivo saiu (as dos outros testes continuam).
    let (mine,): (i64,) =
        sqlx::query_as("select count(*) from objective_strategies where objective_id = $1")
            .bind(Uuid::parse_str(&id).unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(mine, 0);
}
