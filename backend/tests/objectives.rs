//! Objetivos (patrimônio, valor numa classe e a meta de renda mensal), rota
//! por rota, contra um Postgres de verdade: CRUD, dono, `achieved_at`, a média
//! de aporte do livro, as premissas da projeção, os cenários e o efeito de um
//! aporte.
//!
//! Um contêiner para o arquivo inteiro; cada cenário tem a própria pessoa, e
//! como tudo é filtrado pelo dono, um cenário não enxerga o dado do outro.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::domain::asset_class::AssetClass;
use prumo::domain::income::YearMonth;
use prumo::domain::income::{today_in_brazil, ObjectiveKind};
use prumo::domain::performance::Quota;
use prumo::domain::portfolio::{PortfolioId, Scope};
use prumo::domain::projection::goal::{Measure, Premises, Start, TargetBasis};
use prumo::domain::projection::need::required_contribution;
use prumo::domain::projection::rates::{Expectation, Indicator, Period};
use prumo::domain::projection::Scenario;
use prumo::history::IndexCode;
use prumo::history::{HistoryError, HistoryProvider, Series};
use prumo::objectives::{record_achieved, record_achieved_for};
use prumo::performance::Performance;
use prumo::store::Snapshot;
use prumo::store::{NewObjective, ObjectiveOwner, ObjectivePremises};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::macros::format_description;
use time::{Date, Duration, OffsetDateTime};

fn today() -> Date {
    today_in_brazil(OffsetDateTime::now_utc())
}

fn iso(date: Date) -> String {
    date.format(format_description!("[year]-[month]-[day]"))
        .unwrap()
}

fn days_ago(days: i64) -> String {
    iso(today() - Duration::days(days))
}

struct Person {
    router: axum::Router,
    email: String,
}

fn person(db: &Database, email: &str, dir: &tempfile_dir::Dir) -> Person {
    Person {
        router: app(&db.store, email, FakeQuotes::with_market(), &dir.path()).router,
        email: email.to_owned(),
    }
}

async fn add_asset(p: &Person, body: Value) -> String {
    let reply = post(&p.router, "/api/v1/assets", body).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    reply.body["id"].as_str().unwrap().to_owned()
}

async fn buy(p: &Person, asset: &str, days: i64, quantity: u32, price: u32) {
    let reply = post(
        &p.router,
        "/api/v1/transactions",
        json!({
            "asset_id": asset, "kind": "buy", "trade_date": days_ago(days),
            "quantity": quantity, "unit_price": price,
        }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
}

async fn net_worth(p: &Person) -> f64 {
    get(&p.router, "/api/v1/portfolio").await.body["total_value"]
        .as_f64()
        .unwrap()
}

fn objective<'a>(list: &'a Value, id: &str) -> &'a Value {
    find(&list["objectives"], "id", id)
}

/// O dono de um objetivo da carteira 1 da pessoa.
fn mine(user: uuid::Uuid) -> ObjectiveOwner {
    ObjectiveOwner {
        user,
        portfolio: Some(PortfolioId(user)),
    }
}

#[tokio::test]
async fn objectives_contract() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();

    crud_validation_and_owner(&db, &dir).await;
    income_goal_is_an_objective_too(&db, &dir).await;
    scenarios_and_curve(&db, &dir).await;
    achieved_is_recorded_once_and_kept(&db, &dir).await;
    contribution_comes_from_the_ledger(&db, &dir).await;
    return_premise_comes_from_the_best_source(&db, &dir).await;
    impact_of_a_contribution(&db, &dir).await;
    background_job_records_every_kind(&db, &dir).await;
    deadline_and_the_contribution_it_asks(&db, &dir).await;
    income_need_and_missing(&db, &dir).await;
    the_need_of_an_objective_of_all_opens_in_all(&db, &dir).await;
    an_older_version_works_on_the_new_column(&db).await;
}

/// O objetivo de "Todas" (sem carteira) mostra o "quanto aportar" em "Todas":
/// a faixa do objetivo pede a necessidade com o mesmo prefixo da lista.
async fn the_need_of_an_objective_of_all_opens_in_all(db: &Database, dir: &tempfile_dir::Dir) {
    let me = person(db, "obj-todas@prumo.test", dir);
    let created = post(
        &me.router,
        "/api/v1/portfolios/all/objectives",
        json!({ "kind": "net_worth", "target": 1000000, "monthly_contribution": 2500,
                "target_date": month_ahead(120) }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let id = created.body["id"].as_str().unwrap();
    let need = get(
        &me.router,
        &format!("/api/v1/portfolios/all/objectives/{id}/need"),
    )
    .await;
    assert_eq!(need.status, StatusCode::OK, "{}", need.text);
    assert_eq!(need.body["measure"], "value");
    assert_eq!(need.body["deadline_source"], "saved");
}

async fn crud_validation_and_owner(db: &Database, dir: &tempfile_dir::Dir) {
    let me = person(db, "obj-crud@prumo.test", dir);
    let other = person(db, "obj-outra@prumo.test", dir);

    let created = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 1000000, "monthly_contribution": 2500, "real_return": 4.5,
                "inflation": 3.5, "reinvest_income": false, "income_growth": 1, "income_yield": 8, "scenario_spread": 3 }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let id = created.body["id"].as_str().unwrap().to_owned();
    assert_eq!(created.body["kind"], "net_worth");
    assert_eq!(created.body["asset_class"], Value::Null);
    assert_eq!(created.body["target"], 1000000.0);
    assert_eq!(created.body["premises"]["monthly_contribution"], 2500.0);
    assert_eq!(created.body["premises"]["real_return"], 4.5);
    assert_eq!(created.body["premises"]["reinvest_income"], false);
    assert_eq!(created.body["income_mode"], Value::Null);
    assert_eq!(created.body["basis"], Value::Null);
    assert_eq!(created.body["status"], "active");
    assert_eq!(created.body["achieved_at"], Value::Null);
    let assumptions = &created.body["assumptions"];
    assert_eq!(assumptions["contribution_source"], "informed");
    assert_eq!(assumptions["contribution_months"], Value::Null);
    assert_eq!(assumptions["return_source"], "informed");
    assert_eq!(assumptions["real_return_percent"], 4.5);
    assert_eq!(assumptions["inflation_percent"], 3.5);
    assert_eq!(assumptions["inflation_source"], "informed");
    assert_eq!(assumptions["reinvest_income"], false);
    assert_eq!(assumptions["reinvest_source"], "informed");
    assert_eq!(assumptions["income_growth_percent"], 1.0);
    assert_eq!(assumptions["income_yield_percent"], 8.0);
    assert_eq!(assumptions["income_yield_source"], "informed");
    assert_eq!(assumptions["scenario_spread_percent"], 3.0);
    assert_eq!(assumptions["spread_source"], "informed");

    let by_class = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "class_value", "asset_class": "br_reits", "target": 100000 }),
    )
    .await;
    assert_eq!(by_class.status, StatusCode::CREATED, "{}", by_class.text);
    let class_id = by_class.body["id"].as_str().unwrap().to_owned();
    assert_eq!(by_class.body["asset_class"], "br_reits");
    assert_eq!(
        by_class.body["premises"]["monthly_contribution"],
        Value::Null
    );
    let defaults = &by_class.body["assumptions"];
    assert_eq!(defaults["contribution_source"], "ledger");
    // Sem compra nenhuma no livro, a média sai de zero meses.
    assert_eq!(defaults["contribution_months"], 0);
    // Sem nada no banco: a inflação é a meta (3%), a rentabilidade o padrão do
    // Prumo (4% real), reinveste, sem crescimento, amplitude de 2 pontos.
    assert_eq!(defaults["inflation_source"], "target");
    assert_eq!(defaults["inflation_percent"], 3.0);
    assert_eq!(defaults["return_source"], "fallback");
    assert_eq!(defaults["real_return_percent"], 4.0);
    assert_eq!(defaults["reinvest_income"], true);
    assert_eq!(defaults["reinvest_source"], "default");
    assert_eq!(defaults["income_growth_percent"], 0.0);
    assert_eq!(defaults["scenario_spread_percent"], 2.0);
    assert_eq!(defaults["income_yield_source"], "measured");

    // Validação.
    for (name, body) in [
        (
            "classe sem asset_class",
            json!({ "kind": "class_value", "target": 10 }),
        ),
        (
            "patrimonio com classe",
            json!({ "kind": "net_worth", "asset_class": "crypto", "target": 10 }),
        ),
        (
            "meta de renda com classe",
            json!({ "kind": "monthly_income", "asset_class": "br_reits", "target": 10 }),
        ),
        (
            "modo de renda fora da meta de renda",
            json!({ "kind": "net_worth", "target": 10, "income_mode": "floor" }),
        ),
        (
            "modo desconhecido",
            json!({ "kind": "monthly_income", "target": 10, "income_mode": "max" }),
        ),
        (
            "inflacao alta demais",
            json!({ "kind": "net_worth", "target": 10, "inflation": 51 }),
        ),
        (
            "rendimento negativo",
            json!({ "kind": "net_worth", "target": 10, "income_yield": -1 }),
        ),
        (
            "amplitude alta demais",
            json!({ "kind": "net_worth", "target": 10, "scenario_spread": 21 }),
        ),
        (
            "reinvestir sem ser booleano",
            json!({ "kind": "net_worth", "target": 10, "reinvest_income": "sim" }),
        ),
        ("meta zero", json!({ "kind": "net_worth", "target": 0 })),
        (
            "meta negativa",
            json!({ "kind": "net_worth", "target": -5 }),
        ),
        (
            "aporte negativo",
            json!({ "kind": "net_worth", "target": 10, "monthly_contribution": -1 }),
        ),
        (
            "rentabilidade alta demais",
            json!({ "kind": "net_worth", "target": 10, "real_return": 51 }),
        ),
        (
            "rentabilidade baixa demais",
            json!({ "kind": "net_worth", "target": 10, "real_return": -51 }),
        ),
        (
            "a premissa nominal antiga",
            json!({ "kind": "net_worth", "target": 10, "expected_return": 5 }),
        ),
        (
            "tipo desconhecido",
            json!({ "kind": "goals", "target": 10 }),
        ),
        (
            "campo desconhecido",
            json!({ "kind": "net_worth", "target": 10, "name": "x" }),
        ),
    ] {
        let reply = post(&me.router, "/api/v1/objectives", body).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{name}");
    }

    // Lista, na ordem de criação, com o padrão de rentabilidade.
    let list = get(&me.router, "/api/v1/objectives").await;
    assert_eq!(list.status, StatusCode::OK);
    let ids: Vec<&str> = list.body["objectives"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [id.as_str(), class_id.as_str()]);
    let defaults = &list.body["defaults"];
    assert_eq!(defaults["real_return_percent"], 4.0);
    assert_eq!(defaults["inflation_source"], "target");
    assert_eq!(defaults["reinvest_income"], true);
    assert_eq!(defaults["scenario_spread_percent"], 2.0);
    assert_eq!(defaults["focus"], Value::Null);

    // Troca parcial: a meta, o aporte (e limpa a rentabilidade com null).
    let patched = patch(
        &me.router,
        &format!("/api/v1/objectives/{id}"),
        json!({ "target": 2000000, "monthly_contribution": 3000, "real_return": null, "reinvest_income": null }),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    assert_eq!(patched.body["target"], 2000000.0);
    assert_eq!(patched.body["premises"]["monthly_contribution"], 3000.0);
    assert_eq!(patched.body["premises"]["real_return"], Value::Null);
    assert_eq!(patched.body["premises"]["reinvest_income"], Value::Null);
    // O que não veio no corpo fica.
    assert_eq!(patched.body["premises"]["inflation"], 3.5);
    assert_ne!(patched.body["assumptions"]["return_source"], "informed");
    assert_eq!(patched.body["assumptions"]["reinvest_income"], true);

    // Só o aporte: a rentabilidade e a meta ficam.
    let again = patch(
        &me.router,
        &format!("/api/v1/objectives/{id}"),
        json!({ "monthly_contribution": null }),
    )
    .await;
    assert_eq!(again.body["target"], 2000000.0);
    assert_eq!(again.body["premises"]["monthly_contribution"], Value::Null);
    assert_eq!(again.body["assumptions"]["contribution_source"], "ledger");

    // O tipo e a classe não mudam.
    for body in [
        json!({ "kind": "class_value" }),
        json!({ "asset_class": "crypto" }),
        json!({ "target": 0 }),
        json!({ "real_return": 500 }),
        json!({ "income_mode": "floor" }),
        json!({ "expected_return": 5 }),
    ] {
        let reply = patch(&me.router, &format!("/api/v1/objectives/{id}"), body).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    // A outra pessoa não vê, não troca e não apaga.
    let theirs = get(&other.router, "/api/v1/objectives").await;
    assert_eq!(theirs.body["objectives"], json!([]));
    let uri = format!("/api/v1/objectives/{id}");
    assert_eq!(
        patch(&other.router, &uri, json!({ "target": 1 }))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        delete(&other.router, &uri).await.status,
        StatusCode::NOT_FOUND
    );
    let still = get(&me.router, "/api/v1/objectives").await;
    assert_eq!(still.body["objectives"].as_array().unwrap().len(), 2);

    // Apagar.
    assert_eq!(
        delete(&me.router, &uri).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(delete(&me.router, &uri).await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        patch(&me.router, &uri, json!({ "target": 1 })).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get(&me.router, "/api/v1/objectives").await.body["objectives"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // Um id que nem é um UUID também é 404.
    assert_eq!(
        delete(&me.router, "/api/v1/objectives/nao-e-id")
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

async fn income_goal_is_an_objective_too(db: &Database, dir: &tempfile_dir::Dir) {
    let me = person(db, "obj-renda@prumo.test", dir);
    let goal = put(&me.router, "/api/v1/income/goal", json!({ "target": 3000 })).await;
    assert_eq!(goal.status, StatusCode::OK, "{}", goal.text);
    assert_eq!(goal.body["mode"], "average");
    let goal_id = goal.body["id"].as_str().unwrap().to_owned();

    // A meta de renda aparece com as outras, com o modo e a base do número.
    let list = get(&me.router, "/api/v1/objectives").await;
    let found = objective(&list.body, &goal_id);
    assert_eq!(found["kind"], "monthly_income");
    assert_eq!(found["income_mode"], "average");
    assert_eq!(found["basis"], "estimate");
    assert_eq!(found["status"], "active");
    assert_eq!(found["curve"]["measure"], "income_average");

    // Várias metas de renda são degraus; a Renda mostra o próximo (a menor
    // ainda não conquistada), e editar pela Renda mexe só nele.
    let second = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "monthly_income", "target": 6000 }),
    )
    .await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.text);
    let renda = get(&me.router, "/api/v1/income/goal").await;
    assert_eq!(renda.body["id"], goal_id.as_str());
    let second_uri = format!("/api/v1/objectives/{}", second.body["id"].as_str().unwrap());
    assert_eq!(
        delete(&me.router, &second_uri).await.status,
        StatusCode::NO_CONTENT
    );

    // O piso troca pelo objetivo e a Renda vê o mesmo.
    let uri = format!("/api/v1/objectives/{goal_id}");
    let floor = patch(
        &me.router,
        &uri,
        json!({ "income_mode": "floor", "income_growth": 2 }),
    )
    .await;
    assert_eq!(floor.status, StatusCode::OK, "{}", floor.text);
    assert_eq!(floor.body["income_mode"], "floor");
    assert_eq!(floor.body["curve"]["measure"], "income_floor");
    assert_eq!(floor.body["assumptions"]["income_growth_percent"], 2.0);
    let renda = get(&me.router, "/api/v1/income/goal").await;
    assert_eq!(renda.body["mode"], "floor");
    assert_eq!(renda.body["target"], 3000.0);
    // `null` volta à média.
    let back = patch(&me.router, &uri, json!({ "income_mode": null })).await;
    assert_eq!(back.body["income_mode"], "average");

    // Apagar por aqui apaga a da Renda.
    assert_eq!(
        delete(&me.router, &uri).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        get(&me.router, "/api/v1/income/goal").await.body,
        Value::Null
    );

    // Criada por aqui, aparece na Renda.
    let created = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "monthly_income", "target": 500, "income_mode": "floor" }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let renda = get(&me.router, "/api/v1/income/goal").await;
    assert_eq!(renda.body["id"], created.body["id"]);
    assert_eq!(renda.body["mode"], "floor");
    // Trocar a meta pela Renda mantém o modo.
    let same = put(&me.router, "/api/v1/income/goal", json!({ "target": 600 })).await;
    assert_eq!(same.body["mode"], "floor");
}

/// Uma carteira com valor, aporte e premissas fechadas: as datas dos três
/// cenários, a meta em reais de hoje e a curva.
async fn scenarios_and_curve(db: &Database, dir: &tempfile_dir::Dir) {
    let me = person(db, "obj-cenarios@prumo.test", dir);
    add_asset(
        &me,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10 }),
    )
    .await;
    let worth = net_worth(&me).await;
    let created = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": worth + 120000.0, "monthly_contribution": 1000,
                "real_return": 5, "inflation": 4, "scenario_spread": 2 }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let scenarios = &created.body["scenarios"];
    let months = |scenario: &str, basis: &str| {
        scenarios[scenario][basis]["months"]
            .as_u64()
            .unwrap_or_else(|| panic!("{scenario} {basis}: {scenarios}"))
    };
    // O otimista chega antes do base, que chega antes do pessimista.
    assert!(months("optimistic", "nominal") <= months("base", "nominal"));
    assert!(months("base", "nominal") <= months("pessimistic", "nominal"));
    // Em reais de hoje a meta fica mais longe.
    assert!(months("base", "today") > months("base", "nominal"));
    // A data principal é a do base, em reais da época.
    assert_eq!(created.body["projection"], scenarios["base"]["nominal"]);
    // Sem rendimento nem crescimento: a conta fechada do base em reais de hoje.
    let real_monthly = 1.05f64.powf(1.0 / 12.0) - 1.0;
    let mut value = worth;
    let mut expected = 0;
    while value < worth + 120000.0 {
        value = value * (1.0 + real_monthly) + 1000.0;
        expected += 1;
    }
    assert_eq!(months("base", "today"), expected);

    let curve = &created.body["curve"];
    assert_eq!(curve["measure"], "value");
    let points = curve["points"].as_array().unwrap();
    assert_eq!(points[0]["months"], 0);
    assert_eq!(points[0]["base"].as_f64().unwrap(), worth);
    let last = points.last().unwrap();
    assert!(last["months"].as_u64().unwrap() >= months("pessimistic", "nominal"));
    for point in points {
        let n = |k: &str| point[k].as_f64().unwrap();
        assert!(n("low") <= n("base") && n("base") <= n("high"));
        assert!(n("low_today") <= n("base_today") && n("base_today") <= n("high_today"));
        assert!(n("base_today") <= n("base") + 0.01);
    }
}

async fn achieved_is_recorded_once_and_kept(db: &Database, dir: &tempfile_dir::Dir) {
    let me = person(db, "obj-atingida@prumo.test", dir);
    let knri = add_asset(
        &me,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10 }),
    )
    .await;
    let worth = net_worth(&me).await;
    assert!(worth > 0.0, "a carteira precisa ter valor");

    // Já nasce atingida: a data fica gravada na criação.
    let done = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 100 }),
    )
    .await;
    assert_eq!(done.status, StatusCode::CREATED, "{}", done.text);
    assert_eq!(done.body["status"], "achieved");
    assert_eq!(done.body["percent"], 100.0);
    assert_eq!(done.body["projection"]["state"], "reached");
    assert_eq!(done.body["assumptions"], Value::Null);
    let achieved_at = done.body["achieved_at"].as_str().unwrap().to_owned();
    let done_id = done.body["id"].as_str().unwrap().to_owned();

    // Um objetivo de classe que a carteira ainda não cobre.
    let open = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "class_value", "asset_class": "crypto", "target": 5000 }),
    )
    .await;
    assert_eq!(open.body["status"], "active");
    assert_eq!(open.body["current"], 0.0);
    assert_eq!(open.body["percent"], 0.0);
    assert_eq!(open.body["achieved_at"], Value::Null);

    // A carteira encolhe abaixo da meta: a conquista fica, com a mesma data.
    assert_eq!(
        delete(&me.router, &format!("/api/v1/assets/{knri}"))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    let list = get(&me.router, "/api/v1/objectives").await;
    let kept = objective(&list.body, &done_id);
    assert_eq!(kept["status"], "achieved");
    assert_eq!(kept["achieved_at"], achieved_at);
    assert_eq!(kept["current"], 0.0);

    // Meta nova, conquista nova: subir a meta apaga a data.
    let raised = patch(
        &me.router,
        &format!("/api/v1/objectives/{done_id}"),
        json!({ "target": 500000 }),
    )
    .await;
    assert_eq!(raised.body["status"], "active");
    assert_eq!(raised.body["achieved_at"], Value::Null);

    // Trocar só o aporte de uma meta atingida não apaga a data.
    let cheap = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 0.01 }),
    )
    .await;
    // Com a carteira vazia o valor é zero: ainda ativa.
    assert_eq!(cheap.body["status"], "active");
    let knri = add_asset(
        &me,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10 }),
    )
    .await;
    assert!(!knri.is_empty());
    let cheap_id = cheap.body["id"].as_str().unwrap();
    let list = get(&me.router, "/api/v1/objectives").await;
    let reached = objective(&list.body, cheap_id);
    assert_eq!(reached["status"], "achieved");
    let first_date = reached["achieved_at"].as_str().unwrap().to_owned();
    let touched = patch(
        &me.router,
        &format!("/api/v1/objectives/{cheap_id}"),
        json!({ "monthly_contribution": 100 }),
    )
    .await;
    assert_eq!(touched.body["status"], "achieved");
    assert_eq!(touched.body["achieved_at"], first_date);
}

async fn contribution_comes_from_the_ledger(db: &Database, dir: &tempfile_dir::Dir) {
    let me = person(db, "obj-livro@prumo.test", dir);
    let knri = add_asset(
        &me,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10 }),
    )
    .await;
    // A primeira compra faz 40 dias (2 meses de 30 dias): (1.000 + 500) / 2.
    buy(&me, &knri, 40, 10, 100).await;
    buy(&me, &knri, 10, 5, 100).await;

    let worth = net_worth(&me).await;
    let reits = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "class_value", "asset_class": "br_reits", "target": worth + 2250.0, "real_return": 0, "inflation": 0 }),
    )
    .await;
    assert_eq!(reits.status, StatusCode::CREATED, "{}", reits.text);
    assert_eq!(reits.body["assumptions"]["contribution_source"], "ledger");
    assert_eq!(reits.body["assumptions"]["monthly_contribution"], 750.0);
    // A média sai de 2 meses do livro: a tela avisa que muda rápido.
    assert_eq!(reits.body["assumptions"]["contribution_months"], 2);
    // Faltam 2.250 a 750 por mês, sem rendimento: 3 meses.
    assert_eq!(reits.body["projection"]["state"], "eta");
    assert_eq!(reits.body["projection"]["months"], 3);
    let expected = {
        let (year, month) = prumo::domain::objectives::month_after(today(), 3);
        format!("{year:04}-{:02}", u8::from(month))
    };
    assert_eq!(reits.body["projection"]["month"], expected);

    // O mesmo valor no patrimônio: a média é de todas as classes (igual aqui).
    let total = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": worth + 7500.0, "real_return": 0, "inflation": 0 }),
    )
    .await;
    assert_eq!(total.body["assumptions"]["monthly_contribution"], 750.0);
    assert_eq!(total.body["projection"]["months"], 10);

    // Uma classe sem nenhuma compra não tem aporte nem rendimento: não chega.
    let crypto = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "class_value", "asset_class": "crypto", "target": 5000, "real_return": 0, "inflation": 0 }),
    )
    .await;
    assert_eq!(crypto.body["assumptions"]["monthly_contribution"], 0.0);
    assert_eq!(crypto.body["projection"]["state"], "unreachable");
    assert_eq!(crypto.body["projection"]["months"], Value::Null);
    assert_eq!(crypto.body["projection"]["month"], Value::Null);
    // Nada cresce: a conta estaciona no valor de hoje, zero.
    assert_eq!(crypto.body["projection"]["ceiling"], 0.0);

    // Rentabilidade real negativa com aporte: o valor sobe e converge para
    // 2.400 ÷ (1 − 0,92^(1/12)) = 346.601,30 sem nunca chegar a R$ 1 milhão.
    // Antes saía `beyond` ("leva mais de 100 anos").
    let stalled = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 1000000, "monthly_contribution": 2400,
                "real_return": -8, "inflation": 0, "scenario_spread": 0 }),
    )
    .await;
    assert_eq!(stalled.status, StatusCode::CREATED, "{}", stalled.text);
    assert_eq!(stalled.body["projection"]["state"], "unreachable");
    assert_eq!(stalled.body["projection"]["ceiling"], 346601.3);
    assert_eq!(
        stalled.body["scenarios"]["base"]["today"]["ceiling"],
        346601.3
    );
    assert_eq!(
        delete(
            &me.router,
            &format!(
                "/api/v1/objectives/{}",
                stalled.body["id"].as_str().unwrap()
            )
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );

    // O aporte informado vale no lugar da média.
    let informed = patch(
        &me.router,
        &format!("/api/v1/objectives/{}", reits.body["id"].as_str().unwrap()),
        json!({ "monthly_contribution": 1125 }),
    )
    .await;
    assert_eq!(
        informed.body["assumptions"]["contribution_source"],
        "informed"
    );
    assert_eq!(informed.body["projection"]["months"], 2);

    // Com rentabilidade positiva a data não atrasa.
    let faster = patch(
        &me.router,
        &format!("/api/v1/objectives/{}", reits.body["id"].as_str().unwrap()),
        json!({ "monthly_contribution": null, "real_return": 12 }),
    )
    .await;
    assert!(faster.body["projection"]["months"].as_u64().unwrap() <= 3);

    // O aporte médio é o dinheiro novo: a venda abate a compra e, com os
    // proventos reinvestidos (o padrão), o provento recebido também, porque a
    // rentabilidade já o conta. (1.500 − 500 − 300) / 2 = 350.
    let sold = post(
        &me.router,
        "/api/v1/transactions",
        json!({
            "asset_id": knri, "kind": "sell", "trade_date": days_ago(5),
            "quantity": 5, "unit_price": 100,
        }),
    )
    .await;
    assert_eq!(sold.status, StatusCode::CREATED, "{}", sold.text);
    let paid = post(
        &me.router,
        "/api/v1/income",
        json!({ "asset_id": knri, "kind": "reit_income", "pay_date": days_ago(3),
                "amount_per_unit": 30, "quantity": 10 }),
    )
    .await;
    assert_eq!(paid.status, StatusCode::CREATED, "{}", paid.text);
    let id = reits.body["id"].as_str().unwrap();
    let list = get(&me.router, "/api/v1/objectives").await;
    assert_eq!(
        objective(&list.body, id)["assumptions"]["monthly_contribution"],
        350.0
    );
    // O padrão da carteira (o que as calculadoras pré-preenchem) é o mesmo
    // número: uma definição só de aporte médio.
    assert_eq!(list.body["defaults"]["monthly_contribution"], 350.0);
    // Sem reinvestir, o provento não sai da conta: (1.500 − 500) / 2 = 500.
    let withdrawn = patch(
        &me.router,
        &format!("/api/v1/objectives/{id}"),
        json!({ "reinvest_income": false }),
    )
    .await;
    assert_eq!(withdrawn.body["assumptions"]["monthly_contribution"], 500.0);
}

async fn return_premise_comes_from_the_best_source(db: &Database, dir: &tempfile_dir::Dir) {
    // Sem série da carteira nem CDI no banco: o padrão fixo, escrito na resposta.
    let me = person(db, "obj-premissa@prumo.test", dir);
    let first = get(&me.router, "/api/v1/objectives").await;
    assert_eq!(first.body["defaults"]["return_source"], "fallback");
    assert_eq!(first.body["defaults"]["real_return_percent"], 4.0);
    // Sem Focus nem IPCA, a inflação padrão é a meta de 3%.
    let inflation = 1.03f64;

    // Com o CDI de hoje: o CDI líquido do IR (15%), descontada a inflação.
    let day = today() - Duration::days(2);
    db.store
        .upsert_index(IndexCode::Cdi, &vec![(day, dec!(0.0551))])
        .await
        .unwrap();
    let cdi = get(&me.router, "/api/v1/objectives").await;
    assert_eq!(cdi.body["defaults"]["return_source"], "cdi_net");
    let percent = cdi.body["defaults"]["real_return_percent"]
        .as_f64()
        .unwrap();
    let gross = (1.0f64 + 0.0551 / 100.0).powf(252.0) - 1.0;
    let expected = ((1.0 + gross * 0.85) / inflation - 1.0) * 100.0;
    assert!(
        (percent - expected).abs() < 0.02,
        "{percent} contra {expected}"
    );
    assert_eq!(cdi.body["defaults"]["cdi_year"], Value::Null);

    // Com o Focus no banco, o CDI não é o de hoje parado por décadas: é o que
    // o mercado espera no fim do último ano publicado (meta Selic − 0,10).
    // Selic de 10% em três anos: CDI de 9,9%, líquido de 15%, menos a inflação.
    let year = today().year() + 3;
    let focus: Vec<Expectation> = [(today().year() + 1, dec!(12.0)), (year, dec!(10.0))]
        .into_iter()
        .map(|(y, median)| Expectation {
            indicator: Indicator::Selic,
            period: Period::Annual,
            reference: Date::from_calendar_date(y, time::Month::January, 1).unwrap(),
            median,
            survey_date: today() - Duration::days(3),
        })
        .collect();
    db.store
        .save_focus(&focus, OffsetDateTime::now_utc())
        .await
        .unwrap();
    let long_run = get(&me.router, "/api/v1/objectives").await;
    assert_eq!(long_run.body["defaults"]["return_source"], "cdi_focus");
    assert_eq!(long_run.body["defaults"]["cdi_year"], year);
    let percent = long_run.body["defaults"]["real_return_percent"]
        .as_f64()
        .unwrap();
    let expected = ((1.0 + 0.099 * 0.85) / inflation - 1.0) * 100.0;
    assert!(
        (percent - expected).abs() < 0.01,
        "{percent} contra {expected}"
    );

    // Com seis meses de série da carteira: a rentabilidade dela, anualizada e
    // descontada a inflação (sem IPCA no banco, a padrão).
    let id = db.store.ensure_user(&me.email).await.unwrap();
    let start = today() - Duration::days(400);
    let end = today() - Duration::days(1);
    let days: Vec<Snapshot> = [(start, dec!(100)), (end, dec!(112))]
        .into_iter()
        .map(|(date, value)| Snapshot {
            date,
            market_value: dec!(1000),
            net_flow: dec!(0),
            income: dec!(0),
            purchase_cost: dec!(0),
            quota: Quota {
                quotas: dec!(10),
                value,
            },
            positions: Vec::new(),
            taken_at: OffsetDateTime::now_utc(),
        })
        .collect();
    db.store
        .replace_snapshots(PortfolioId(id), None, start, &days)
        .await
        .unwrap();
    let measured = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 100000, "monthly_contribution": 100 }),
    )
    .await;
    assert_eq!(measured.body["assumptions"]["return_source"], "performance");
    let percent = measured.body["assumptions"]["real_return_percent"]
        .as_f64()
        .unwrap();
    let nominal = 1.12f64.powf(365.0 / 399.0) - 1.0;
    let expected = ((1.0 + nominal) / inflation - 1.0) * 100.0;
    assert!(
        (percent - expected).abs() < 0.02,
        "{percent} contra {expected}"
    );

    // A que a pessoa informa vale mais que as duas.
    let informed = patch(
        &me.router,
        &format!(
            "/api/v1/objectives/{}",
            measured.body["id"].as_str().unwrap()
        ),
        json!({ "real_return": 6.25 }),
    )
    .await;
    assert_eq!(informed.body["assumptions"]["return_source"], "informed");
    assert_eq!(informed.body["assumptions"]["real_return_percent"], 6.25);
}

async fn impact_of_a_contribution(db: &Database, dir: &tempfile_dir::Dir) {
    let me = person(db, "obj-impacto@prumo.test", dir);
    let other = person(db, "obj-impacto-outra@prumo.test", dir);
    add_asset(
        &me,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10 }),
    )
    .await;
    let worth = net_worth(&me).await;

    let total = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": worth + 4000.0, "monthly_contribution": 1000, "real_return": 0, "inflation": 0 }),
    )
    .await;
    let reits = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "class_value", "asset_class": "br_reits", "target": worth + 3000.0, "monthly_contribution": 1000, "real_return": 0, "inflation": 0 }),
    )
    .await;
    let stocks = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "class_value", "asset_class": "br_stocks", "target": 10000, "monthly_contribution": 1000, "real_return": 0, "inflation": 0 }),
    )
    .await;
    let done = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 1 }),
    )
    .await;
    assert_eq!(done.body["status"], "achieved");

    let reply = post(
        &me.router,
        "/api/v1/objectives/impact",
        json!({ "items": [
            { "asset_class": "br_reits", "value": 1000 },
            { "asset_class": "br_reits", "value": 500 },
            { "asset_class": "br_stocks", "value": 500 },
        ] }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    let entries = &reply.body["objectives"];
    // A concluída não entra.
    assert_eq!(entries.as_array().unwrap().len(), 3);

    let by_id = |created: &Reply| find(entries, "id", created.body["id"].as_str().unwrap()).clone();
    let total_entry = by_id(&total);
    assert_eq!(total_entry["current"].as_f64().unwrap(), worth);
    assert_eq!(total_entry["after"].as_f64().unwrap(), worth + 2000.0);
    // Faltam 2.000 depois do aporte, a 1.000 por mês: 2 meses.
    assert_eq!(total_entry["projection"]["state"], "eta");
    assert_eq!(total_entry["projection"]["months"], 2);
    assert!(
        total_entry["percent_after"].as_f64().unwrap()
            > total_entry["percent_before"].as_f64().unwrap()
    );
    assert_eq!(total_entry["assumptions"]["monthly_contribution"], 1000.0);

    // Só o que foi para FIIs conta na meta de FIIs.
    let reits_entry = by_id(&reits);
    assert_eq!(reits_entry["after"].as_f64().unwrap(), worth + 1500.0);
    assert_eq!(reits_entry["projection"]["months"], 2);

    let stocks_entry = by_id(&stocks);
    assert_eq!(stocks_entry["current"], 0.0);
    assert_eq!(stocks_entry["after"], 500.0);
    assert_eq!(stocks_entry["percent_after"], 5.0);
    assert_eq!(stocks_entry["projection"]["months"], 10);

    // Um aporte que fecha a meta: a conta diz que chega.
    let big = post(
        &me.router,
        "/api/v1/objectives/impact",
        json!({ "items": [{ "asset_class": "br_reits", "value": 5000 }] }),
    )
    .await;
    let closed = find(
        &big.body["objectives"],
        "id",
        total.body["id"].as_str().unwrap(),
    );
    assert_eq!(closed["projection"]["state"], "reached");
    assert_eq!(closed["percent_after"], 100.0);

    // Sem itens, o valor fica como está.
    let none = post(
        &me.router,
        "/api/v1/objectives/impact",
        json!({ "items": [] }),
    )
    .await;
    assert_eq!(none.status, StatusCode::OK);
    let same = find(
        &none.body["objectives"],
        "id",
        total.body["id"].as_str().unwrap(),
    );
    assert_eq!(same["after"], same["current"]);

    // Validação e dono.
    for body in [
        json!({ "items": [{ "asset_class": "br_reits", "value": -1 }] }),
        json!({ "items": [{ "asset_class": "goals", "value": 1 }] }),
        json!({ "items": [{ "asset_class": "br_reits" }] }),
        json!({}),
    ] {
        assert_eq!(
            post(&me.router, "/api/v1/objectives/impact", body)
                .await
                .status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let theirs = post(
        &other.router,
        "/api/v1/objectives/impact",
        json!({ "items": [{ "asset_class": "br_reits", "value": 100 }] }),
    )
    .await;
    assert_eq!(theirs.body["objectives"], json!([]));
}

/// Sem dado de fora: o teste mexe só no que a tarefa faz com os objetivos.
struct NoHistory;

#[async_trait]
impl HistoryProvider for NoHistory {
    async fn index(
        &self,
        _code: IndexCode,
        _from: Date,
        _to: Date,
    ) -> Result<Series, HistoryError> {
        Ok(Vec::new())
    }

    async fn closes(&self, _symbol: &str, _from: Date, _to: Date) -> Result<Series, HistoryError> {
        Ok(Vec::new())
    }
}

fn new_objective(
    kind: ObjectiveKind,
    asset_class: Option<AssetClass>,
    target: u32,
) -> NewObjective {
    NewObjective {
        kind,
        asset_class,
        target: target.into(),
        premises: ObjectivePremises::default(),
        income_mode: None,
        target_date: None,
    }
}

async fn background_job_records_every_kind(db: &Database, dir: &tempfile_dir::Dir) {
    let me = person(db, "obj-tarefa@prumo.test", dir);
    let other = person(db, "obj-tarefa-outra@prumo.test", dir);
    let knri = add_asset(
        &me,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10 }),
    )
    .await;
    let user = db.store.ensure_user(&me.email).await.unwrap();

    // A meta de renda existe antes de haver provento: ainda aberta.
    let goal = put(&me.router, "/api/v1/income/goal", json!({ "target": 50 })).await;
    assert_eq!(goal.status, StatusCode::OK, "{}", goal.text);
    assert_eq!(goal.body["achieved_at"], Value::Null);
    let income = post(
        &me.router,
        "/api/v1/income",
        // 35 dias atrás: sempre num mês fechado, o que a meta de renda lê.
        json!({ "asset_id": knri, "kind": "reit_income", "pay_date": days_ago(35), "amount_per_unit": 120, "quantity": 10 }),
    )
    .await;
    assert_eq!(income.status, StatusCode::CREATED, "{}", income.text);

    // Criados direto no banco: nenhuma rota os avalia.
    let reached_total = db
        .store
        .insert_objective(
            mine(user),
            &new_objective(ObjectiveKind::NetWorth, None, 100),
        )
        .await
        .unwrap();
    let reached_class = db
        .store
        .insert_objective(
            mine(user),
            &new_objective(ObjectiveKind::ClassValue, Some(AssetClass::BrReits), 100),
        )
        .await
        .unwrap();
    let open_class = db
        .store
        .insert_objective(
            mine(user),
            &new_objective(ObjectiveKind::ClassValue, Some(AssetClass::Crypto), 5000),
        )
        .await
        .unwrap();
    let theirs = db
        .store
        .insert_objective(
            mine(db.store.ensure_user(&other.email).await.unwrap()),
            &new_objective(ObjectiveKind::NetWorth, None, 1_000_000_000),
        )
        .await
        .unwrap();

    // Duas réplicas ao mesmo tempo: cada objetivo é gravado uma vez só.
    let now = OffsetDateTime::now_utc();
    let (first, second) = tokio::join!(
        record_achieved_for(&db.store, mine(user), now),
        record_achieved_for(&db.store, mine(user), now),
    );
    assert_eq!(first.unwrap() + second.unwrap(), 3);

    let open = db
        .store
        .open_objectives(&Scope::One(PortfolioId(user)))
        .await
        .unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].id, open_class.id);
    // Idempotente: outra rodada não grava nem mexe na data.
    assert_eq!(
        record_achieved_for(&db.store, mine(user), now + Duration::hours(1))
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        record_achieved(&db.store, now + Duration::hours(1))
            .await
            .unwrap(),
        0
    );

    // As telas mostram a data que a tarefa gravou, sem mudá-la.
    let list = get(&me.router, "/api/v1/objectives").await;
    for id in [reached_total.id, reached_class.id] {
        let found = objective(&list.body, &id.to_string());
        assert_eq!(found["status"], "achieved");
        assert!(found["achieved_at"].as_str().is_some());
    }
    assert_eq!(
        objective(&list.body, &open_class.id.to_string())["status"],
        "active"
    );
    let goal = get(&me.router, "/api/v1/income/goal").await;
    assert!(goal.body["achieved_at"].as_str().is_some(), "{}", goal.text);
    assert_eq!(goal.body["reached"], true);

    // O objetivo de outra pessoa não foi tocado.
    let theirs_now = db
        .store
        .open_objectives(&Scope::One(PortfolioId(
            db.store.ensure_user(&other.email).await.unwrap(),
        )))
        .await
        .unwrap();
    assert_eq!(theirs_now.len(), 1);
    assert_eq!(theirs_now[0].id, theirs.id);

    // A tarefa diária faz a apuração sozinha, com o lock de job.
    let later = db
        .store
        .insert_objective(
            mine(user),
            &new_objective(ObjectiveKind::NetWorth, None, 200),
        )
        .await
        .unwrap();
    let job = Performance::new(db.store.clone(), std::sync::Arc::new(NoHistory));
    let report = job.run_daily(OffsetDateTime::now_utc()).await.unwrap();
    assert!(report.ran);
    assert!(report.objectives >= 1, "{report:?}");
    assert!(!db
        .store
        .open_objectives(&Scope::One(PortfolioId(user)))
        .await
        .unwrap()
        .iter()
        .any(|o| o.id == later.id));
}

/// `AAAA-MM` daqui a `months` meses.
fn month_ahead(months: i32) -> String {
    YearMonth::of(today()).shift(months).label()
}

/// O prazo guardado e o "só para ver", e o aporte que ele pede: o mesmo
/// número da conta inversa do domínio, e posto como premissa ele devolve o
/// prazo como a data do cenário base em reais de hoje.
async fn deadline_and_the_contribution_it_asks(db: &Database, dir: &tempfile_dir::Dir) {
    let me = person(db, "obj-prazo@prumo.test", dir);
    let other = person(db, "obj-prazo-outra@prumo.test", dir);
    let deadline = month_ahead(120);

    for (body, code) in [
        (
            json!({ "kind": "net_worth", "target": 10, "target_date": month_ahead(0) }),
            "deadline_in_the_past",
        ),
        (
            json!({ "kind": "net_worth", "target": 10, "target_date": "2020-01" }),
            "deadline_in_the_past",
        ),
        (
            json!({ "kind": "net_worth", "target": 10, "target_date": "2034-1" }),
            "validation_failed",
        ),
        (
            json!({ "kind": "net_worth", "target": 10, "target_date": "2034-12-01" }),
            "validation_failed",
        ),
    ] {
        let reply = post(&me.router, "/api/v1/objectives", body).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            reply.text
        );
        assert_eq!(reply.body["code"], code, "{}", reply.text);
    }

    let created = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 1000000, "monthly_contribution": 2400, "real_return": 5,
                "inflation": 4, "scenario_spread": 2, "target_date": deadline }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let id = created.body["id"].as_str().unwrap().to_owned();
    assert_eq!(created.body["target_date"], deadline.as_str());
    // Carteira vazia: falta a meta inteira.
    assert_eq!(created.body["missing"], 1000000.0);
    assert_eq!(created.body["income_capacity"], Value::Null);
    // A curva vai até o prazo (o traço em pé) e até as datas do título, em reais de hoje.
    let last = created.body["curve"]["points"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["months"]
        .as_u64()
        .unwrap();
    assert!(last >= 120, "a curva para em {last}");
    let pessimistic = &created.body["scenarios"]["pessimistic"]["today"];
    if pessimistic["state"] == "eta" {
        assert!(last >= pessimistic["months"].as_u64().unwrap());
    }

    let uri = format!("/api/v1/objectives/{id}/need");
    let need = get(&me.router, &uri).await;
    assert_eq!(need.status, StatusCode::OK, "{}", need.text);
    let body = &need.body;
    assert_eq!(body["measure"], "value");
    assert_eq!(body["deadline"], deadline.as_str());
    assert_eq!(body["deadline_source"], "saved");
    assert_eq!(body["months"], 120);
    assert_eq!(body["missing"], 1000000.0);
    assert_eq!(body["target_nominal_today"], 675564.17);
    assert_eq!(body["missing_nominal"], 675564.17);
    // O mesmo número da conta do domínio, nos três cenários e nas duas leituras.
    let premises = Premises {
        monthly_contribution: 2400.0,
        real_return: 0.05,
        inflation: 0.04,
        reinvest: true,
        income_growth: 0.0,
        income_yield: 0.0,
        spread: 0.02,
    };
    let start = Start {
        value: 0.0,
        monthly_income: 0.0,
    };
    for (scenario, name) in [
        (Scenario::Pessimistic, "pessimistic"),
        (Scenario::Base, "base"),
        (Scenario::Optimistic, "optimistic"),
    ] {
        for (basis, reading) in [
            (TargetBasis::Today, "today"),
            (TargetBasis::Nominal, "nominal"),
        ] {
            let expected =
                required_contribution(start, 1e6, Measure::Value, &premises, scenario, basis, 120)
                    .unwrap();
            let got = &body["required_contribution"][name][reading];
            assert_eq!(
                got["amount"].as_f64().unwrap(),
                expected.amount.to_f64().unwrap(),
                "{name} {reading}"
            );
            assert_eq!(got["already_enough"], false);
            assert_eq!(got["reason"], Value::Null);
        }
    }
    let base_today = body["required_contribution"]["base"]["today"]["amount"]
        .as_f64()
        .unwrap();
    let times = body["times_average"].as_f64().unwrap();
    assert!((times - (base_today / 2400.0 * 100.0).round() / 100.0).abs() < 1e-9);
    assert_eq!(body["sensitivity"]["lever"], "real_return");
    let rates: Vec<f64> = body["sensitivity"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["rate_percent"].as_f64().unwrap())
        .collect();
    assert_eq!(rates, [0.0, 2.0, 4.0, 5.0, 6.0, 8.0]);
    assert_eq!(body["sensitivity"]["rows"][3]["premise"], true);
    let factors: Vec<f64> = body["months_by_contribution"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["monthly_contribution"].as_f64().unwrap())
        .collect();
    assert_eq!(factors, [1200.0, 2400.0, 3600.0, 4800.0]);
    assert_eq!(body["assumptions"]["monthly_contribution"], 2400.0);

    // Posto como premissa, o aporte do base devolve o prazo em reais de hoje.
    let patched = patch(
        &me.router,
        &format!("/api/v1/objectives/{id}"),
        json!({ "monthly_contribution": base_today }),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    assert_eq!(patched.body["scenarios"]["base"]["today"]["months"], 120);
    assert_eq!(
        patched.body["scenarios"]["base"]["today"]["month"],
        deadline.as_str()
    );
    let again = get(&me.router, &uri).await;
    assert_eq!(
        again.body["required_contribution"]["base"]["today"]["already_enough"],
        true
    );
    assert_eq!(again.body["times_average"], 1.0);

    // "Só para ver": outro prazo na consulta não grava.
    let closer = month_ahead(60);
    let peek = get(&me.router, &format!("{uri}?deadline={closer}")).await;
    assert_eq!(peek.status, StatusCode::OK, "{}", peek.text);
    assert_eq!(peek.body["deadline"], closer.as_str());
    assert_eq!(peek.body["deadline_source"], "query");
    assert_eq!(peek.body["saved_deadline"], deadline.as_str());
    assert_eq!(peek.body["months"], 60);
    let list = get(&me.router, "/api/v1/objectives").await;
    assert_eq!(objective(&list.body, &id)["target_date"], deadline.as_str());
    for (query, code) in [
        (month_ahead(0), "deadline_in_the_past"),
        (month_ahead(-3), "deadline_in_the_past"),
        ("amanha".to_owned(), "validation_failed"),
    ] {
        let reply = get(&me.router, &format!("{uri}?deadline={query}")).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
        assert_eq!(reply.body["code"], code, "{query}");
    }
    let unknown = get(&me.router, &format!("{uri}?prazo={closer}")).await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Guardar outro prazo e tirar o prazo.
    let saved = patch(
        &me.router,
        &format!("/api/v1/objectives/{id}"),
        json!({ "target_date": closer }),
    )
    .await;
    assert_eq!(saved.body["target_date"], closer.as_str());
    let past = patch(
        &me.router,
        &format!("/api/v1/objectives/{id}"),
        json!({ "target_date": "2001-01" }),
    )
    .await;
    assert_eq!(past.body["code"], "deadline_in_the_past");
    let cleared = patch(
        &me.router,
        &format!("/api/v1/objectives/{id}"),
        json!({ "target_date": null, "target": 1000000 }),
    )
    .await;
    assert_eq!(cleared.body["target_date"], Value::Null);
    let without = get(&me.router, &uri).await;
    assert_eq!(without.body["deadline"], Value::Null);
    assert_eq!(without.body["deadline_source"], Value::Null);
    assert_eq!(without.body["months"], Value::Null);
    assert_eq!(without.body["required_contribution"], Value::Null);
    assert_eq!(without.body["times_average"], Value::Null);
    assert_eq!(without.body["target_nominal_today"], Value::Null);
    assert!(without.body["sensitivity"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["required_contribution"].is_null() && r["eta"]["state"] == "eta"));

    // Um prazo guardado que já passou (gravado antes de virar o mês).
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    sqlx::query("update objectives set target_date = date '2020-01-01' where id = $1::uuid")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    let stale = get(&me.router, &uri).await;
    assert_eq!(stale.status, StatusCode::OK, "{}", stale.text);
    assert_eq!(stale.body["deadline"], "2020-01");
    assert_eq!(stale.body["deadline_passed"], true);
    assert_eq!(stale.body["required_contribution"], Value::Null);

    // Só o dono.
    assert_eq!(get(&other.router, &uri).await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        get(
            &me.router,
            &format!("/api/v1/objectives/{}/need", uuid::Uuid::new_v4())
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
}

/// A meta de renda: quanto falta pela carteira de hoje, o recebido e o que a
/// carteira paga, e a tabela "e se" pelo rendimento do dinheiro novo.
async fn income_need_and_missing(db: &Database, dir: &tempfile_dir::Dir) {
    let me = person(db, "obj-renda-prazo@prumo.test", dir);
    let created = post(
        &me.router,
        "/api/v1/objectives",
        json!({ "kind": "monthly_income", "target": 500, "monthly_contribution": 1500, "income_yield": 9.6,
                "target_date": month_ahead(36) }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    // Nada recebido e nada estimado: falta a meta inteira, e quanto falta é
    // o da capacidade do cenário (uma conta só), com os 12 meses ao lado.
    assert_eq!(created.body["missing"], 500.0);
    assert_eq!(created.body["income_capacity"]["missing"], 500.0);
    assert_eq!(created.body["income_capacity"]["missing_12m"], 500.0);
    assert_eq!(created.body["income_capacity"]["monthly_12m"], 0.0);
    assert_eq!(created.body["income_received_closed"], 0.0);
    assert!(created.body.get("income_capacity_12m").is_none());
    assert!(created.body.get("income_months").is_none());
    let id = created.body["id"].as_str().unwrap().to_owned();
    let need = get(&me.router, &format!("/api/v1/objectives/{id}/need")).await;
    assert_eq!(need.status, StatusCode::OK, "{}", need.text);
    assert_eq!(need.body["measure"], "income_average");
    assert_eq!(need.body["sensitivity"]["lever"], "income_yield");
    let rows = need.body["sensitivity"]["rows"].as_array().unwrap();
    let rates: Vec<f64> = rows
        .iter()
        .map(|r| r["rate_percent"].as_f64().unwrap())
        .collect();
    assert_eq!(rates, [4.0, 6.0, 8.0, 9.6, 10.0, 12.0]);
    // O capital à vista: 12 × 500 ÷ 9,6% = 62.500.
    assert_eq!(rows[3]["capital"], 62500.0);
    assert_eq!(rows[3]["premise"], true);
    assert!(
        need.body["required_contribution"]["base"]["today"]["amount"]
            .as_f64()
            .unwrap()
            > 0.0
    );

    // Todo mês: o recebido é o menor mês (nada recebido, `null`) e os 12
    // meses do calendário.
    let floor = patch(
        &me.router,
        &format!("/api/v1/objectives/{id}"),
        json!({ "income_mode": "floor", "income_yield": 0 }),
    )
    .await;
    assert_eq!(floor.status, StatusCode::OK, "{}", floor.text);
    assert_eq!(floor.body["income_received_closed"], Value::Null);
    assert_eq!(
        floor.body["income_capacity"]["months"]
            .as_array()
            .unwrap()
            .len(),
        12
    );
    assert_eq!(
        floor.body["missing"],
        floor.body["income_capacity"]["missing"]
    );
    let need = get(&me.router, &format!("/api/v1/objectives/{id}/need")).await;
    assert_eq!(need.body["measure"], "income_floor");
    // Rendimento zero: aporte não compra renda.
    let base = &need.body["required_contribution"]["base"]["today"];
    assert_eq!(base["amount"], Value::Null);
    assert_eq!(base["reason"], "no_yield");
    assert_eq!(need.body["times_average"], Value::Null);
}

/// A versão anterior não conhece `target_date`: grava objetivos sem ela (a
/// coluna é opcional) e lê pela lista de colunas de antes, com ou sem prazo
/// gravado pela versão nova.
async fn an_older_version_works_on_the_new_column(db: &Database) {
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let user = db
        .store
        .ensure_user("obj-versao-anterior@prumo.test")
        .await
        .unwrap();
    let id = uuid::Uuid::new_v4();
    sqlx::query(
        "insert into objectives
             (id, user_id, kind, asset_class, target, monthly_contribution, real_return,
              inflation, reinvest_income, income_growth, income_yield, scenario_spread,
              income_mode, portfolio_id)
         values ($1, $2, 'net_worth', null, 1000, null, null, null, null, null, null, null,
                 null, $2)",
    )
    .bind(id)
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("update objectives set target_date = date '2040-06-01' where id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let rows: Vec<(uuid::Uuid, String, rust_decimal::Decimal)> = sqlx::query_as(
        "select id, kind, target from objectives where user_id = $1 order by created_at",
    )
    .bind(user)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1);
    let read = db
        .store
        .objectives(&Scope::One(PortfolioId(user)))
        .await
        .unwrap();
    assert_eq!(
        read[0].target_date,
        Some(time::macros::date!(2040 - 06 - 01))
    );
    // O dia fora do 1º não entra.
    let wrong = sqlx::query("update objectives set target_date = date '2040-06-15' where id = $1")
        .bind(id)
        .execute(&pool)
        .await;
    assert!(wrong.is_err());
}
