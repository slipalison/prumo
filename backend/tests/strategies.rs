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
/// (a mais velha incompleta: a média usa as 5 inteiras), espalhados por meses
/// do calendário diferentes (um por mês com 12; de 3 em 3 meses com 4), em
/// qualquer dia em que o teste rode: passo fixo em dias põe dois pagamentos
/// no mesmo mês e deixa outro vazio conforme a data.
async fn paid(db: &Database, symbol: &str, amount: Decimal, per_window: i64) {
    let today = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());
    let gap = 12 / per_window;
    let day = today.day().min(28);
    let events = (0..6)
        .flat_map(|k| {
            (0..per_window).map(move |j| {
                let back = i32::try_from(gap * j).unwrap();
                let months = today.year() * 12 + i32::from(u8::from(today.month())) - 1 - back;
                let month = time::Month::try_from(u8::try_from(months.rem_euclid(12) + 1).unwrap())
                    .unwrap();
                let date =
                    time::Date::from_calendar_date(months.div_euclid(12), month, day).unwrap();
                DividendEvent {
                    ex_date: date - Duration::days(365 * k),
                    amount,
                }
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
    curves_and_what_if(&db, &dir).await;
    already_reached_by_the_average(&db, &dir).await;
    the_saved_deadline(&db, &dir).await;
    the_same_amount_in_each_path(&db, &dir).await;
    income_paths_skip_who_pays_nothing(&db, &dir).await;
    the_headline_of_each_path(&db, &dir).await;
    the_chosen_strategy(&db, &dir).await;
    plans_by_strategy(&db, &dir).await;
    directed_notices_and_value_effects(&db, &dir).await;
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
    // Um balanceado, um direcionado por classe com meta (na ordem da carteira)
    // e a cesta das classes com régua, com as partes pela meta (30 e 40).
    let kinds: Vec<(String, Value)> = body["strategies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["kind"].as_str().unwrap().to_owned(), s["classes"].clone()))
        .collect();
    assert_eq!(kinds.len(), 5, "{kinds:?}");
    assert_eq!(kinds[0].0, "balanced");
    assert_eq!(kinds[1].1[0]["asset_class"], "br_stocks");
    assert_eq!(kinds[2].1[0]["asset_class"], "br_reits");
    assert_eq!(kinds[3].1[0]["asset_class"], "fixed_income");
    assert_eq!(kinds[4].0, "basket");
    assert_eq!(
        kinds[4].1,
        json!([{ "asset_class": "br_stocks", "share": 42.86 },
               { "asset_class": "br_reits", "share": 57.14 }])
    );
    // Sem universo nem resposta do dado, ninguém tem dado bastante: a cesta
    // sai vazia e incompleta, sem compra.
    let basket = &body["strategies"][4];
    assert_eq!(basket["basket"]["in_portfolio"], 0, "{basket}");
    assert_eq!(basket["basket"]["classes"][0]["incomplete"], true);
    assert_eq!(basket["buys"], json!([]));
    assert_eq!(body["strategies"][0]["basket"], Value::Null);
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
    // No objetivo de renda, o balanceado não compra a renda fixa (não paga
    // provento): o caminho inteiro não volta à meta da carteira.
    assert!(balanced["buys"]
        .as_array()
        .unwrap()
        .iter()
        .all(|b| b["asset_class"] != "fixed_income"));
    assert!(
        balanced["goal_effect_path"]["distance_after"]
            .as_f64()
            .unwrap()
            > 0.0
    );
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
    assert_eq!(mixed.body["strategies"].as_array().unwrap().len(), 4);
    // A cesta vem antes do sob medida.
    let list = mixed.body["strategies"].as_array().unwrap();
    let custom = list.iter().position(|s| s["custom"] == true).unwrap();
    assert_eq!(custom, 3, "{list:?}");
    assert!(list[custom - 1]["basket"].is_object(), "{list:?}");
    assert_eq!(list[custom]["classes"][1]["share"], 40.0);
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

/// Cada caminho com rendimento traz a curva do cenário base na mesma grade de
/// meses, e o "e se" da renda põe as linhas fixas e a de cada caminho.
async fn curves_and_what_if(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = portfolio(db, dir, "estrategias-curva@prumo.test").await;
    let reply = get(
        &app.router,
        &format!("/api/v1/objectives/{id}/strategies?deadline=2040-12"),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    let body = &reply.body;
    let reits = entry(body, "directed", Some("br_reits"));
    let curve = reits["curve"].as_array().unwrap();
    assert!(curve.len() > 2, "{reits}");
    assert_eq!(curve[0]["months"], 0);
    // O começo da curva é a renda de hoje pela média de até 5 anos.
    assert_eq!(curve[0]["base_today"], 23.75);
    assert_eq!(curve[0]["base"], 23.75);
    // A renda cresce com o aporte, e em reais da época fica acima da de hoje.
    let last = curve.last().unwrap();
    assert!(last["base_today"].as_f64().unwrap() > 23.75);
    assert!(last["base"].as_f64().unwrap() > last["base_today"].as_f64().unwrap());
    let grid = |e: &Value| -> Vec<u64> {
        e["curve"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["months"].as_u64().unwrap())
            .collect()
    };
    let balanced = entry(body, "balanced", None);
    assert_eq!(grid(reits), grid(balanced));
    // Renda fixa não rende: sem curva, sem linha no "e se".
    let fixed = entry(body, "directed", Some("fixed_income"));
    assert_eq!(fixed["curve"], json!([]));

    let rows = body["sensitivity"].as_array().unwrap();
    let rates: Vec<f64> = rows
        .iter()
        .map(|r| r["rate_percent"].as_f64().unwrap())
        .collect();
    let mut sorted = rates.clone();
    sorted.sort_by(f64::total_cmp);
    assert_eq!(rates, sorted);
    for step in [4.0, 6.0, 8.0, 10.0, 12.0] {
        let row = rows
            .iter()
            .find(|r| r["rate_percent"] == step && r["path"].is_null())
            .unwrap_or_else(|| panic!("sem {step}: {rows:?}"));
        assert_eq!(row["premise"], false);
        assert!(row["required_contribution"].is_number());
    }
    // A 12%: 12 × 476,25 ÷ 12% = 47.625,00.
    let twelve = rows.iter().find(|r| r["rate_percent"] == 12.0).unwrap();
    assert_eq!(twelve["capital"], 47625.0);
    // A linha do direcionado a FIIs é a do próprio caminho.
    let index = body["strategies"]
        .as_array()
        .unwrap()
        .iter()
        .position(|e| e == reits)
        .unwrap();
    let own = rows.iter().find(|r| r["path"] == index).unwrap();
    assert_eq!(own["rate_percent"], reits["net_yield_percent"]);
    assert_eq!(own["capital"], reits["capital"]["capital"]);
    assert_eq!(
        own["required_contribution"],
        reits["required_contribution"]["today"]["amount"]
    );
    assert_eq!(own["eta"], reits["eta"]["base"]["today"]);
    assert!(rows.iter().all(|r| r["path"] != json!(index + 2)));
    informs_only(&reply.text);

    // Patrimônio: 0 a 8% reais e a premissa marcada, sem linha de caminho.
    let worth = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 100000, "monthly_contribution": 1000, "real_return": 5 }),
    )
    .await;
    assert_eq!(worth.status, StatusCode::CREATED, "{}", worth.text);
    let worth_id = worth.body["id"].as_str().unwrap();
    let value = get(
        &app.router,
        &format!("/api/v1/objectives/{worth_id}/strategies"),
    )
    .await;
    assert_eq!(value.status, StatusCode::OK, "{}", value.text);
    let rows = value.body["sensitivity"].as_array().unwrap();
    let rates: Vec<f64> = rows
        .iter()
        .map(|r| r["rate_percent"].as_f64().unwrap())
        .collect();
    assert_eq!(rates, [0.0, 2.0, 4.0, 5.0, 6.0, 8.0]);
    assert!(rows.iter().all(|r| r["path"].is_null()));
    assert_eq!(rows[3]["premise"], true);
    // Sem prazo, sem aporte para o prazo; a curva do valor parte do valor de hoje.
    assert!(rows.iter().all(|r| r["required_contribution"].is_null()));
    let first = &entry(&value.body, "balanced", None)["curve"][0];
    assert_eq!(
        first["base_today"],
        value.body["assumptions"]["starting_value"]
    );
}

/// A meta de renda que a carteira de hoje já paga pela média de até 5 anos
/// (I0 = 23,75 contra a meta de 20), com um ETF que nunca distribuiu: capital
/// zero (`already_there`), prazo "já chega" e curva em todo caminho que
/// compra renda; o direcionado à renda fixa, onde ninguém paga provento,
/// continua fora dos caminhos de renda (`no_yield`, como com a meta
/// descoberta); e o ETF conta zero com a marca própria.
async fn already_reached_by_the_average(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = portfolio(db, dir, "estrategias-atingida@prumo.test").await;
    db.store
        .save_dividends(
            "IMAB11.SA",
            &DividendHistory {
                currency: "BRL".into(),
                events: Vec::new(),
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
    create(
        &app,
        json!({ "asset_class": "fixed_income", "symbol": "IMAB11", "quantity": 10, "listed_on_b3": true, "score_override": 6 }),
    )
    .await;
    let edited = patch(
        &app.router,
        &format!("/api/v1/objectives/{id}"),
        json!({ "target": 20 }),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    let reply = get(
        &app.router,
        &format!("/api/v1/objectives/{id}/strategies?deadline=2040-12"),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    informs_only(&reply.text);
    let body = &reply.body;
    assert_eq!(body["capacity"]["monthly"], 23.75);
    assert_eq!(body["capacity"]["missing"], 0.0);
    assert_eq!(body["capacity"]["never_paid"], json!(["IMAB11"]));
    assert_eq!(body["capacity"]["insufficient_history"], json!([]));
    let fixed = entry(body, "directed", Some("fixed_income"));
    for e in body["strategies"].as_array().unwrap() {
        if e == fixed {
            continue;
        }
        assert_eq!(e["capital"]["capital"], 0.0, "{e}");
        assert_eq!(e["capital"]["reason"], "already_there", "{e}");
        assert_eq!(e["eta"]["base"]["today"]["state"], "reached", "{e}");
        assert!(e["goal_effect_path"].is_null(), "{e}");
        assert!(!e["curve"].as_array().unwrap().is_empty(), "{e}");
    }
    let reits = entry(body, "directed", Some("br_reits"));
    assert_eq!(reits["capital"]["capital"], 0.0, "{reits}");
    assert_eq!(reits["capital"]["reason"], "already_there", "{reits}");
    // Na renda fixa ninguém paga provento (o Tesouro Selic não tem renda por
    // cota, o IMAB11 nunca distribuiu): a previsão cobrir a meta não faz dele
    // um caminho de renda. Sai como sai com a meta descoberta: sem capital,
    // `no_yield` nas duas bases e nos dois modos, o aviso da classe fora, sem
    // prazo, curva nem aporte para o prazo.
    assert_eq!(fixed["capital"]["capital"], Value::Null, "{fixed}");
    assert_eq!(fixed["capital"]["reason"], "no_yield", "{fixed}");
    assert_eq!(fixed["capital"]["capital_12m"], Value::Null, "{fixed}");
    assert_eq!(fixed["capital"]["reason_12m"], "no_yield", "{fixed}");
    assert_eq!(fixed["capital_other_mode"]["reason"], "no_yield", "{fixed}");
    assert!(
        fixed["notices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["code"] == "class_blocked"
                && n["asset_class"] == "fixed_income"
                && n["reason"] == "excluded"),
        "{fixed}"
    );
    assert_eq!(fixed["net_yield_percent"], 0.0);
    assert!(fixed["eta"].is_null(), "{fixed}");
    assert_eq!(fixed["curve"], json!([]));
    let required = &fixed["required_contribution"]["today"];
    assert!(required["amount"].is_null(), "{fixed}");
    assert_eq!(required["reason"], "no_yield", "{fixed}");
    assert!(fixed["headline"]["capital"].is_null(), "{fixed}");
    assert!(fixed["headline"]["time"].is_null(), "{fixed}");
    assert!(fixed["headline"]["deadline_monthly"].is_null(), "{fixed}");
    let etf = body["assets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["symbol"] == "IMAB11")
        .unwrap_or_else(|| panic!("sem IMAB11: {body}"));
    assert_eq!(etf["marks"][0]["code"], "never_paid");
    assert_eq!(etf["marks"].as_array().unwrap().len(), 1);
    assert!(etf["average_gross"].is_null());
    assert_eq!(etf["yield_percent"], 0.0);
    assert_eq!(etf["yield_12m_percent"], 0.0);
    // Pela estimativa a carteira cobre a meta, mas nada foi recebido: o
    // objetivo conta pelo recebido (decisão do dono, 2026-12-04). Falta a meta
    // inteira, e o recebido chega lá num mês dito, só com os ativos de hoje.
    assert_eq!(body["received"], 0.0);
    assert!(body["received_eta"]["month"].is_string(), "{body}");
    let listed = get(&app.router, "/api/v1/objectives").await;
    let goal = listed.body["objectives"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id.as_str())
        .unwrap_or_else(|| panic!("sem a meta: {}", listed.text))
        .clone();
    assert_eq!(goal["status"], "active");
    assert_eq!(goal["missing"], 20.0);
    assert_eq!(goal["income_capacity"]["missing"], 0.0);
    assert_eq!(goal["received_eta"], body["received_eta"]);
    // Um segundo degrau de renda é aceito e tem o seu próprio "falta".
    let second = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "monthly_income", "target": 40 }),
    )
    .await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.text);
    assert_eq!(second.body["missing"], 40.0);
    assert_eq!(second.body["income_capacity"]["missing"], 16.25);
    // Com os ativos de hoje (23,75 por mês) o recebido não chega a 40.
    assert!(second.body["received_eta"]["month"].is_null());
    let summary = get(&app.router, "/api/v1/income/summary").await;
    let steps: Vec<f64> = summary.body["goal_steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["target"].as_f64().unwrap())
        .collect();
    assert_eq!(steps, vec![20.0, 40.0]);
    // A Renda mostra o próximo degrau: o menor ainda não conquistado.
    assert_eq!(summary.body["goal"]["target"], 20.0);
}

/// Sem prazo na consulta, as estratégias usam o guardado no objetivo; o da
/// consulta é "só para ver"; o guardado vencido fica sem conta.
async fn the_saved_deadline(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = portfolio(db, dir, "estrategias-prazo@prumo.test").await;
    let uri = format!("/api/v1/objectives/{id}/strategies");
    let none = get(&app.router, &uri).await;
    assert_eq!(none.body["deadline"], Value::Null);
    assert_eq!(none.body["deadline_source"], Value::Null);
    assert_eq!(none.body["deadline_passed"], false);
    assert_eq!(
        entry(&none.body, "balanced", None)["required_contribution"],
        Value::Null
    );
    let saved = patch(
        &app.router,
        &format!("/api/v1/objectives/{id}"),
        json!({ "target_date": "2040-06" }),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    let stored = get(&app.router, &uri).await;
    assert_eq!(stored.body["deadline"], "2040-06");
    assert_eq!(stored.body["deadline_source"], "saved");
    assert_eq!(stored.body["saved_deadline"], "2040-06");
    assert!(stored.body["deadline_months"].as_u64().unwrap() > 12);
    assert!(
        entry(&stored.body, "directed", Some("br_reits"))["required_contribution"]["today"]
            ["amount"]
            .is_number()
    );
    let peek = get(&app.router, &format!("{uri}?deadline=2045-01")).await;
    assert_eq!(peek.body["deadline"], "2045-01");
    assert_eq!(peek.body["deadline_source"], "query");
    assert_eq!(peek.body["saved_deadline"], "2040-06");
    let bad = get(&app.router, &format!("{uri}?deadline=2045-1")).await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    // O guardado que passou (gravado antes, no banco): sem meses, sem conta.
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    sqlx::query("update objectives set target_date = date '2020-01-01' where id = $1")
        .bind(Uuid::parse_str(&id).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let stale = get(&app.router, &uri).await;
    assert_eq!(stale.status, StatusCode::OK, "{}", stale.text);
    assert_eq!(stale.body["deadline"], "2020-01");
    assert_eq!(stale.body["deadline_passed"], true);
    assert_eq!(stale.body["deadline_months"], Value::Null);
}

/// "O mesmo valor em cada caminho": uma chamada, o plano de cada caminho para
/// o mesmo valor, na ordem do quadro.
async fn the_same_amount_in_each_path(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, _) = portfolio(db, dir, "mesmo-valor@prumo.test").await;
    let reply = post(
        &app.router,
        "/api/v1/plans/paths",
        json!({ "amount": 1500 }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    informs_only(&reply.text);
    assert_eq!(reply.body["amount"], 1500.0);
    let paths = reply.body["paths"].as_array().unwrap();
    // Balanceado, um direcionado por classe e a cesta (sem o mercado lido, a
    // cesta não tem membro: não investe nada, e o valor fica sem destino).
    assert_eq!(paths.len(), 5, "{}", reply.text);
    assert_eq!(paths[4]["strategy"]["kind"], "basket");
    assert_eq!(paths[4]["goal_effect"]["invested"], 0.0);
    assert_eq!(paths[4]["goal_effect"]["unallocated"], 1500.0);
    assert_eq!(paths[0]["strategy"]["kind"], "balanced");
    assert_eq!(
        paths[1]["strategy"]["classes"][0]["asset_class"],
        "br_stocks"
    );
    assert_eq!(
        paths[2]["strategy"]["classes"][0]["asset_class"],
        "br_reits"
    );
    assert!(paths.iter().all(|p| p["custom"] == false));
    // O balanceado é o plano de sempre: o mesmo investido e a mesma distância.
    let plan = post(&app.router, "/api/v1/plans", json!({ "amount": 1500 })).await;
    assert_eq!(paths[0]["goal_effect"]["invested"], plan.body["invested"]);
    assert_eq!(paths[0]["goal_effect"], plan.body["goal_effect"]);
    let reits = post(
        &app.router,
        "/api/v1/plans",
        json!({ "amount": 1500, "strategy": { "kind": "directed",
                "classes": [{ "asset_class": "br_reits", "share": 100 }] } }),
    )
    .await;
    assert_eq!(paths[2]["goal_effect"], reits.body["goal_effect"]);
    assert!(paths[2]["goal_effect"]["income_added"].as_f64().unwrap() > 0.0);

    let mixed = post(
        &app.router,
        "/api/v1/plans/paths",
        json!({ "amount": 1500, "mix": [{ "asset_class": "br_reits", "share": 60 },
                                        { "asset_class": "br_stocks", "share": 40 }] }),
    )
    .await;
    assert_eq!(mixed.status, StatusCode::OK, "{}", mixed.text);
    let list = mixed.body["paths"].as_array().unwrap();
    assert_eq!(list.len(), 6);
    assert_eq!(list[4]["strategy"]["kind"], "basket");
    assert_eq!(list[5]["custom"], true);
    assert_eq!(list[5]["strategy"]["classes"][1]["share"], 40.0);
    for (body, code) in [
        (json!({ "amount": -1 }), "validation_failed"),
        (
            json!({ "amount": 10, "mix": [{ "asset_class": "br_reits", "share": 50 }] }),
            "shares_must_sum_100",
        ),
    ] {
        let reply = post(&app.router, "/api/v1/plans/paths", body).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            reply.text
        );
        assert_eq!(reply.body["code"], code, "{}", reply.text);
    }
    let all = post(
        &app.router,
        "/api/v1/portfolios/all/plans/paths",
        json!({ "amount": 1500 }),
    )
    .await;
    assert_eq!(all.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(all.body["code"], "portfolio_required");
}

/// No objetivo de renda, quem não paga provento fica fora de todo caminho
/// (decisão do dono, 2026-12-09): pela meta nenhum real vai para ele, e
/// direcionado a uma classe sem pagador o plano avisa. Sem objetivo de renda,
/// nada muda.
async fn income_paths_skip_who_pays_nothing(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = portfolio(db, dir, "renda-sem-quem-nao-paga@prumo.test").await;
    let fixed_buys = |items: &Value| {
        items
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["asset_class"] == "fixed_income")
            .count()
    };
    let directed = |class: &str, objective: Option<&str>| {
        json!({ "amount": 1500, "strategy": { "kind": "directed", "objective_id": objective,
                "classes": [{ "asset_class": class, "share": 100 }] } })
    };
    // Sem o objetivo, o balanceado de 1.500 completa a renda fixa (29% de 30%).
    let plain = post(&app.router, "/api/v1/plans", json!({ "amount": 1500 })).await;
    assert_eq!(fixed_buys(&plain.body["items"]), 1, "{}", plain.text);
    let balanced = post(
        &app.router,
        "/api/v1/plans",
        json!({ "amount": 1500, "strategy": { "kind": "balanced", "objective_id": id } }),
    )
    .await;
    assert_eq!(balanced.status, StatusCode::OK, "{}", balanced.text);
    assert_eq!(fixed_buys(&balanced.body["items"]), 0, "{}", balanced.text);
    assert!(balanced.body["invested"].as_f64().unwrap() > 0.0);
    // Direcionado à renda fixa, ninguém ali paga: nada comprado, com o aviso.
    let fixed = post(
        &app.router,
        "/api/v1/plans",
        directed("fixed_income", Some(&id)),
    )
    .await;
    assert_eq!(fixed.status, StatusCode::OK, "{}", fixed.text);
    assert_eq!(fixed.body["items"], json!([]), "{}", fixed.text);
    assert!(
        fixed.body["notices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["code"] == "class_blocked"
                && n["asset_class"] == "fixed_income"
                && n["reason"] == "excluded"),
        "{}",
        fixed.text
    );
    let outside = post(&app.router, "/api/v1/plans", directed("fixed_income", None)).await;
    assert_eq!(fixed_buys(&outside.body["items"]), 1, "{}", outside.text);
    // O mesmo valor em cada caminho, com o objetivo de renda.
    let paths = post(
        &app.router,
        "/api/v1/plans/paths",
        json!({ "amount": 1500, "objective_id": id }),
    )
    .await;
    assert_eq!(paths.status, StatusCode::OK, "{}", paths.text);
    let list = paths.body["paths"].as_array().unwrap();
    assert_eq!(list[0]["goal_effect"], balanced.body["goal_effect"]);
    let to_fixed = list
        .iter()
        .find(|p| p["strategy"]["classes"][0]["asset_class"] == "fixed_income")
        .unwrap();
    assert_eq!(to_fixed["goal_effect"]["invested"], 0.0, "{to_fixed}");
    // O quadro: cada ativo diz se paga; quem não paga não está em caminho.
    let board = get(&app.router, &format!("/api/v1/objectives/{id}/strategies")).await;
    assert_eq!(board.status, StatusCode::OK, "{}", board.text);
    let selic = find(&board.body["assets"], "asset_class", "fixed_income");
    assert_eq!(selic["payer"], "unknown", "{selic}");
    assert_eq!(selic["in_strategies"], json!([]), "{selic}");
    assert_eq!(
        find(&board.body["assets"], "symbol", "KNRI11")["payer"],
        "pays"
    );
    for e in board.body["strategies"].as_array().unwrap() {
        assert_eq!(fixed_buys(&e["buys"]), 0, "{e}");
    }
    // Patrimônio não é objetivo de renda: o direcionado compra a renda fixa.
    let worth = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 100000, "monthly_contribution": 1000 }),
    )
    .await;
    let worth_id = worth.body["id"].as_str().unwrap();
    let value = post(
        &app.router,
        "/api/v1/plans",
        directed("fixed_income", Some(worth_id)),
    )
    .await;
    assert_eq!(fixed_buys(&value.body["items"]), 1, "{}", value.text);
    let value_board = get(
        &app.router,
        &format!("/api/v1/objectives/{worth_id}/strategies"),
    )
    .await;
    let to_fixed = entry(&value_board.body, "directed", Some("fixed_income"));
    assert_eq!(fixed_buys(&to_fixed["buys"]), 1, "{to_fixed}");
}

/// Os meses do prazo base de um caminho numa leitura (`reached` é zero);
/// `None` sem prazo.
fn eta_months(entry: &Value, basis: &str) -> Option<u64> {
    let p = &entry["eta"]["base"][basis];
    match p["state"].as_str()? {
        "reached" => Some(0),
        "eta" => p["months"].as_u64(),
        _ => None,
    }
}

/// `AAAA-MM`, `months` meses depois do mês de `today` (`AAAA-MM-DD`).
fn month_after(today: &str, months: u64) -> String {
    let year: u64 = today[..4].parse().unwrap();
    let month: u64 = today[5..7].parse().unwrap();
    let total = year * 12 + month - 1 + months;
    format!("{:04}-{:02}", total / 12, total % 12 + 1)
}

/// A manchete de cada caminho bate com os campos de onde sai: o capital no
/// modo do objetivo, o prazo base, o aporte somado até lá e o do prazo.
fn headline_agrees(body: &Value, basis: &str, monthly: f64) {
    let today = body["today"].as_str().unwrap();
    for e in body["strategies"].as_array().unwrap() {
        let h = &e["headline"];
        assert_eq!(h["basis"], basis, "{e}");
        assert_eq!(h["capital"], e["capital"]["capital"], "{e}");
        assert_eq!(h["monthly"], monthly, "{h}");
        assert_eq!(
            h["deadline_monthly"], e["required_contribution"]["today"]["amount"],
            "{h}"
        );
        let Some(months) = eta_months(e, "today").filter(|_| eta_months(e, "nominal").is_some())
        else {
            assert!(h["time"].is_null(), "{h}");
            assert!(h["contributed"].is_null(), "{h}");
            continue;
        };
        let time = &h["time"]["today"];
        assert_eq!(time["months"], months, "{h}");
        assert_eq!(time["date"], month_after(today, months), "{h}");
        assert!(time["from"].as_str().unwrap() <= time["date"].as_str().unwrap());
        if let Some(to) = time["to"].as_str() {
            assert!(to >= time["date"].as_str().unwrap(), "{h}");
        }
        assert_eq!(
            h["time"]["nominal"]["months"],
            eta_months(e, "nominal").unwrap(),
            "{h}"
        );
        let contributed = h["contributed"].as_f64().unwrap();
        assert!((contributed - monthly * months as f64).abs() < 0.005, "{h}");
    }
}

/// Valor e Tempo por caminho (`headline`, decisão do dono, 2026-12-09), em
/// cada tipo de objetivo, com e sem prazo.
async fn the_headline_of_each_path(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = portfolio(db, dir, "manchete@prumo.test").await;
    let board = |objective: String, query: &'static str| {
        let router = app.router.clone();
        async move {
            let uri = format!("/api/v1/objectives/{objective}/strategies{query}");
            let reply = get(&router, &uri).await;
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
            informs_only(&reply.text);
            reply.body
        }
    };
    // Renda média, com prazo: o aporte para o prazo é o do caminho.
    let average = board(id.clone(), "?deadline=2060-12").await;
    headline_agrees(&average, "average", 1500.0);
    let today = average["today"].as_str().unwrap();
    let reits = entry(&average, "directed", Some("br_reits"));
    assert!(reits["headline"]["deadline_monthly"].is_number(), "{reits}");
    // Nada recebido ainda: o recebido chega depois da previsão (a janela de
    // 12 meses fechados precisa se encher da renda nova).
    let received = &reits["headline"]["received"];
    let months = received["months"].as_u64().unwrap();
    assert!(
        months
            >= reits["headline"]["time"]["today"]["months"]
                .as_u64()
                .unwrap()
    );
    assert_eq!(received["date"], month_after(today, months));
    // O balanceado compra menos renda por real que o direcionado a FIIs: o
    // recebido dele chega depois.
    let balanced = entry(&average, "balanced", None);
    assert!(balanced["headline"]["received"]["months"].as_u64().unwrap() > months);
    // A renda fixa não compra renda: sem prazo nem aporte somado.
    let fixed = entry(&average, "directed", Some("fixed_income"));
    assert!(fixed["headline"]["time"].is_null(), "{fixed}");
    assert!(fixed["headline"]["contributed"].is_null(), "{fixed}");
    // Sem prazo: nenhum aporte para o prazo.
    let open = board(id.clone(), "").await;
    headline_agrees(&open, "average", 1500.0);
    for e in open["strategies"].as_array().unwrap() {
        assert!(e["headline"]["deadline_monthly"].is_null(), "{e}");
    }

    // Renda todo mês: o recebido conta o menor mês da janela.
    let floor = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "monthly_income", "target": 300, "monthly_contribution": 1500, "income_mode": "floor" }),
    )
    .await;
    assert_eq!(floor.status, StatusCode::CREATED, "{}", floor.text);
    let floor_id = floor.body["id"].as_str().unwrap().to_owned();
    let every = board(floor_id.clone(), "?deadline=2060-12").await;
    headline_agrees(&every, "floor", 1500.0);
    let monthly = entry(&every, "directed", Some("br_reits"));
    let floor_months = monthly["headline"]["received"]["months"].as_u64().unwrap();
    // Com tudo zero nos 12 fechados, o menor mês só sai de zero quando a
    // janela inteira é da renda nova.
    assert!(floor_months >= 11, "{monthly}");
    headline_agrees(&board(floor_id, "").await, "floor", 1500.0);

    // Patrimônio: o mesmo capital e o mesmo prazo em todo caminho, sem
    // recebido.
    let worth = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 100000, "monthly_contribution": 1000 }),
    )
    .await;
    let worth_id = worth.body["id"].as_str().unwrap().to_owned();
    for query in ["", "?deadline=2040-12"] {
        let value = board(worth_id.clone(), query).await;
        headline_agrees(&value, "value", 1000.0);
        let list = value["strategies"].as_array().unwrap();
        for e in list {
            assert_eq!(
                e["headline"]["capital"], list[0]["headline"]["capital"],
                "{e}"
            );
            assert_eq!(e["headline"]["time"], list[0]["headline"]["time"], "{e}");
            assert!(e["headline"]["received"].is_null(), "{e}");
            assert_eq!(
                e["headline"]["deadline_monthly"].is_null(),
                query.is_empty()
            );
        }
        assert!(
            list[0]["headline"]["time"]["today"]["months"].is_u64(),
            "{value}"
        );
    }
    // Objetivo de classe: o direcionado a outra classe não serve a ele e fica
    // sem manchete.
    let class = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "class_value", "asset_class": "br_reits", "target": 30000, "monthly_contribution": 500 }),
    )
    .await;
    let class_board = board(class.body["id"].as_str().unwrap().to_owned(), "").await;
    let other = entry(&class_board, "directed", Some("br_stocks"));
    assert_eq!(other["capital"]["reason"], "not_this_objective");
    assert!(other["headline"].is_null(), "{other}");
    let own = entry(&class_board, "directed", Some("br_reits"));
    assert_eq!(own["headline"]["basis"], "value", "{own}");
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
        (json!({ "kind": "basket" }), "strategy_class_required"),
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
            "strategy_class_required",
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

/// O direcionado só leva os avisos das classes escolhidas (o limite de
/// concentração somado fica no teste do domínio), e os objetivos de valor
/// medem o antes e o depois pelo que foi investido (na carteira ou na classe).
async fn directed_notices_and_value_effects(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, _) = portfolio(db, dir, "avisos-direcionado@prumo.test").await;
    create(
        &app,
        json!({ "asset_class": "br_reits", "symbol": "MXRF11", "quantity": 10 }),
    )
    .await;
    let hglg = create(
        &app,
        json!({ "asset_class": "br_reits", "symbol": "HGLG11", "quantity": 1, "score_override": 6 }),
    )
    .await;
    let capped = patch(
        &app.router,
        &format!("/api/v1/assets/{}", hglg["id"].as_str().unwrap()),
        json!({ "ceiling": { "method": "manual", "value": 100 } }),
    )
    .await;
    assert_eq!(capped.status, StatusCode::OK, "{}", capped.text);
    let worth = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 100000 }),
    )
    .await;
    let worth_id = worth.body["id"].as_str().unwrap().to_owned();
    let reits_goal = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "class_value", "asset_class": "br_reits", "target": 20000 }),
    )
    .await;
    let reits_id = reits_goal.body["id"].as_str().unwrap().to_owned();
    let directed = |class: &str| {
        json!({ "amount": 1000, "strategy": { "kind": "directed",
                "classes": [{ "asset_class": class, "share": 100 }] } })
    };
    let codes = |body: &Value| -> Vec<String> {
        body["notices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["code"].as_str().unwrap().to_owned())
            .collect()
    };

    // Só FIIs: os avisos dos FIIs, com o valor de cada objetivo.
    let reits = post(&app.router, "/api/v1/plans", directed("br_reits")).await;
    assert_eq!(reits.status, StatusCode::OK, "{}", reits.text);
    let notices = codes(&reits.body);
    for code in ["assets_without_score", "asset_above_ceiling"] {
        assert!(notices.iter().any(|c| c == code), "{code}: {notices:?}");
    }
    let invested = reits.body["invested"].as_f64().unwrap();
    assert!(invested > 0.0);
    let effects = &reits.body["objective_effects"];
    for id in [&worth_id, &reits_id] {
        let effect = find(effects, "objective_id", id);
        let (before, after) = (
            effect["before"].as_f64().unwrap(),
            effect["after"].as_f64().unwrap(),
        );
        assert!((after - before - invested).abs() < 0.005, "{effect}");
        let target = effect["target"].as_f64().unwrap();
        assert!((effect["missing_after"].as_f64().unwrap() - (target - after)).abs() < 0.005);
        assert_eq!(effect["income_mode"], Value::Null);
        assert_eq!(effect["before_12m"], Value::Null);
        assert!(
            effect["projection_after"]["today"]["state"].is_string(),
            "{effect}"
        );
    }
    assert_eq!(
        find(effects, "objective_id", &reits_id)["asset_class"],
        "br_reits"
    );

    // Só ações: nenhum aviso dos FIIs, e a classe dos FIIs não ganha nada.
    let stocks = post(&app.router, "/api/v1/plans", directed("br_stocks")).await;
    assert_eq!(stocks.status, StatusCode::OK, "{}", stocks.text);
    let notices = codes(&stocks.body);
    for code in ["assets_without_score", "asset_above_ceiling"] {
        assert!(!notices.iter().any(|c| c == code), "{code}: {notices:?}");
    }
    let class_effect = find(&stocks.body["objective_effects"], "objective_id", &reits_id);
    assert_eq!(class_effect["before"], class_effect["after"]);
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
