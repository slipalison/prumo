//! O Selo Prumo pelo assistente (docs/mcp.md, docs/selo.md): `get_seal` lê o
//! selo e as escolhas da pessoa, `set_seal` as muda com a regra da tela, no
//! histórico (só das chaves que mudaram) e com Desfazer, e `screen_assets`
//! filtra pelo nível. Papéis e números inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::mcp::*;
use common::seal::{seed, seed_calculated, ENERGY};
use common::*;
use serde_json::{json, Value};
use sqlx::PgPool;
use time::OffsetDateTime;

const SETTINGS: &str = "/api/v1/seal/settings";

async fn started(db: &Database) -> Fixture {
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed(&db.store, &pool, OffsetDateTime::now_utc()).await;
    let f = fixture(db, 200).await;
    switch_on(&f).await;
    f
}

/// As escolhas da pessoa, pela tela.
async fn settings(f: &Fixture) -> Value {
    let reply = site(f, "GET", SETTINGS, None).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text);
    reply.body
}

/// Uma mudança pela tela.
async fn change_by_app(f: &Fixture, body: Value) {
    let reply = site(f, "PATCH", SETTINGS, Some(body)).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text);
}

/// As ações do histórico, da mais nova.
async fn changes(f: &Fixture) -> Vec<Value> {
    let uri = "/api/v1/assistants/activity?view=changes&period=all";
    let activity = site(f, "GET", uri, None).await;
    activity.body["changes"].as_array().unwrap().clone()
}

/// O motivo de um desfazer pela tela (`None`: desfez).
async fn undo_reason(f: &Fixture, id: &str) -> Option<String> {
    let reply = undo_by_app(f, id).await;
    reply.body["reason"].as_str().map(str::to_owned)
}

fn limit(settings: &Value, key: &str) -> Value {
    find(&settings["limits"], "key", key)["value"].clone()
}

#[tokio::test]
async fn the_assistant_reads_the_seal_and_the_choices() {
    let db = database().await;
    let f = started(&db).await;

    // Sem símbolos: o corpo do GET da tela, com o catálogo.
    let mut choices = ok(&f, "get_seal", json!({})).await;
    let note = choices.as_object_mut().unwrap().remove("note").unwrap();
    assert!(note.as_str().unwrap().contains("não é recomendação"));
    let guide = choices
        .as_object_mut()
        .unwrap()
        .remove("grade_guide")
        .unwrap();
    assert_eq!(
        guide["grades"][0],
        json!({ "grade": "perennial", "name": "Estável", "answers": "sim nas três",
                "meaning": "o negócio dá resultado em qualquer fase da economia" })
    );
    assert_eq!(guide["calculated"].as_array().unwrap().len(), 4);
    assert_eq!(guide["questions"].as_array().unwrap().len(), 3);
    assert!(guide["note"].as_str().unwrap().contains("nem proponha"));
    assert_eq!(choices, settings(&f).await);

    // Com símbolos: o mesmo selo do `/seals`.
    let symbols = json!({ "symbols": ["FORT3", "fake11", "PAPE11", "AAPL"] });
    let read = ok(&f, "get_seal", symbols.clone()).await;
    let by_app = site(&f, "POST", "/api/v1/seals", Some(symbols)).await;
    assert_eq!(read["seals"], by_app.body["seals"]);
    assert_eq!(read["grade_guide"], Value::Null);
    assert_eq!(read["computed_at"], by_app.body["computed_at"]);
    assert_eq!(read["seals"]["FORT3"]["level"], "incomplete");
    assert_eq!(read["seals"]["PAPE11"]["reason"], "paper_fund");
    assert_eq!(read["seals"]["AAPL"]["reason"], "not_b3");

    for arguments in [
        json!({ "symbols": [] }),
        json!({ "symbols": vec!["FORT3"; 21] }),
        json!({ "symbols": "FORT3" }),
        json!({ "symbol": "FORT3" }),
    ] {
        assert!(
            !refused(&f, "get_seal", arguments.clone()).await.is_empty(),
            "{arguments}"
        );
    }
}

/// A nota calculada pelo assistente: a mesma da tela, com os motivos; a da
/// pessoa a vence, e `null` volta a ela.
#[tokio::test]
async fn the_assistant_reads_the_calculated_grade_and_null_goes_back_to_it() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed_calculated(&db.store, &pool, OffsetDateTime::now_utc()).await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    let choices = ok(&f, "get_seal", json!({})).await;
    let energy = &choices["catalog"]["sectors"][2]["segments"][0]["calculated"];
    assert_eq!(energy["grade"], "perennial");
    assert_eq!(energy["essential"], true);
    assert_eq!(choices["catalog"]["market_loss_percent"], 20.2082);

    let symbols = json!({ "symbols": ["BETA3"] });
    let segment =
        |read: &Value| find(&read["seals"]["BETA3"]["criteria"], "criterion", "segment").clone();
    let start = segment(&ok(&f, "get_seal", symbols.clone()).await);
    assert_eq!(start["source"], "calculated");
    assert_eq!(
        start["calculated"],
        json!({ "grade": "intermediate", "segment_grade": "perennial", "history": "worse",
                "segment_loss_percent": 13.8649, "market_loss_percent": 20.2082,
                "segment_companies": 45, "essential": true, "loss_years": 8,
                "loss_year_list": [2010, 2011, 2012, 2013, 2014, 2015, 2016, 2017],
                "measured_years": 16, "period": { "from": "2010", "to": "2025" } })
    );
    let grade =
        |grade: Value| json!({ "grades": [{ "scope": "asset", "key": "BETA3", "grade": grade }] });
    let set = ok(&f, "set_seal", grade(json!("unstable"))).await;
    assert_eq!(set["settings"]["coverage"]["companies_calculated"], 4);
    let mine = segment(&ok(&f, "get_seal", symbols.clone()).await);
    assert_eq!(
        (&mine["source"], &mine["grade"]),
        (&json!("person"), &json!("unstable"))
    );
    assert_eq!(mine["calculated"], start["calculated"]);
    ok(&f, "set_seal", grade(Value::Null)).await;
    assert_eq!(segment(&ok(&f, "get_seal", symbols).await), start);
}

#[tokio::test]
async fn the_limits_and_the_grades_are_set_and_undone() {
    let db = database().await;
    let f = started(&db).await;
    change_by_app(&f, json!({ "limits": { "vacancy_met_max": 4 } })).await;
    let start = settings(&f).await;

    let set = ok(
        &f,
        "set_seal",
        json!({ "limits": { "debt_met_max": 2.5, "vacancy_met_max": null,
                            "debt_caution_max": 3 },
                "grades": [{ "scope": "sector", "key": "Utilidade Pública",
                             "grade": "perennial" }] }),
    )
    .await;
    assert_eq!(set["changed"], true);
    let first = change_id(&set);
    let now = settings(&f).await;
    assert_eq!(limit(&now, "debt_met_max"), 2.5);
    assert_eq!(limit(&now, "vacancy_met_max"), 5.0);
    assert_eq!(set["settings"]["limits"], now["limits"]);
    assert_eq!(set["settings"]["grades"], now["grades"]);
    assert_eq!(set["settings"]["coverage"]["companies_graded"], 2);

    // O histórico guarda só as chaves que mudaram, com `null` onde não havia
    // (ou não há mais) escolha; o limite pedido igual ao padrão não entra.
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "set_seal");
    assert_eq!(
        history[0]["before"],
        json!({ "limit:debt_met_max": null, "limit:vacancy_met_max": "4",
                "grade:sector:Utilidade Pública": null })
    );
    assert_eq!(
        history[0]["after"],
        json!({ "limit:debt_met_max": "2.5", "limit:vacancy_met_max": null,
                "grade:sector:Utilidade Pública": "perennial" })
    );

    // Igual ao de hoje: nada se grava.
    let same = ok(
        &f,
        "set_seal",
        json!({ "limits": { "debt_met_max": 2.5 },
                "grades": [{ "scope": "asset", "key": "FORT3", "grade": null }] }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert_eq!(same["change_id"], Value::Null);
    assert_eq!(changes(&f).await.len(), 1);

    // Desfeito, volta tudo como estava.
    assert_eq!(undo_reason(&f, &first).await, None);
    assert_eq!(settings(&f).await, start);
    assert_eq!(changes(&f).await[0]["undone"]["origin"], "app");
}

#[tokio::test]
async fn the_undo_does_not_run_over_a_later_choice() {
    let db = database().await;
    let f = started(&db).await;

    // A pessoa mexe em outra chave: o desfazer passa. Na mesma: não.
    ok(&f, "set_seal", json!({ "limits": { "debt_met_max": 1.5 } })).await;
    change_by_app(&f, json!({ "limits": { "leverage_met_max": 12 } })).await;
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(undone["change"]["action"], "set_seal");
    let now = settings(&f).await;
    assert_eq!(limit(&now, "debt_met_max"), 2.0);
    assert_eq!(limit(&now, "leverage_met_max"), 12.0);

    let grade = |scope: &str, key: &str, grade: Value| json!({ "grades": [{ "scope": scope, "key": key, "grade": grade }] });
    let set = ok(&f, "set_seal", grade("segment", ENERGY, json!("perennial"))).await;
    change_by_app(&f, grade("segment", ENERGY, json!("unstable"))).await;
    assert_eq!(
        undo_reason(&f, &change_id(&set)).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(settings(&f).await["grades"][0]["grade"], "unstable");

    // Duas mudanças do assistente no selo: a mais velha espera a mais nova.
    let older = ok(&f, "set_seal", grade("asset", "FORT3", json!("perennial"))).await;
    let newer = ok(
        &f,
        "set_seal",
        grade("asset", "FORT3", json!("intermediate")),
    )
    .await;
    let (older, newer) = (change_id(&older), change_id(&newer));
    assert_eq!(
        undo_reason(&f, &older).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(undo_reason(&f, &newer).await, None);
    assert_eq!(undo_reason(&f, &older).await, None);
    assert_eq!(settings(&f).await["grades"].as_array().unwrap().len(), 1);
}

/// O limite de antes não volta se ficasse invertido com o outro do critério,
/// que a pessoa mudou depois.
#[tokio::test]
async fn the_undo_never_inverts_the_two_limits() {
    let db = database().await;
    let f = started(&db).await;
    let set = ok(&f, "set_seal", json!({ "limits": { "debt_met_max": 1 } })).await;
    change_by_app(&f, json!({ "limits": { "debt_caution_max": 1.5 } })).await;
    assert_eq!(
        undo_reason(&f, &change_id(&set)).await.as_deref(),
        Some("changed_later")
    );
    let now = settings(&f).await;
    assert_eq!(limit(&now, "debt_met_max"), 1.0);
    assert_eq!(limit(&now, "debt_caution_max"), 1.5);
}

/// A nota de um segmento que saiu do catálogo ainda se desfaz.
#[tokio::test]
async fn the_undo_works_for_a_segment_that_left_the_catalog() {
    let db = database().await;
    let f = started(&db).await;
    change_by_app(
        &f,
        json!({ "grades": [{ "scope": "segment", "key": ENERGY, "grade": "perennial" }] }),
    )
    .await;
    let set = ok(
        &f,
        "set_seal",
        json!({ "grades": [{ "scope": "segment", "key": ENERGY, "grade": null }] }),
    )
    .await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    sqlx::query("delete from seal_facts where symbol in ('FORT3', 'BETA3')")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(undo_reason(&f, &change_id(&set)).await, None);
    assert_eq!(settings(&f).await["grades"][0]["grade"], "perennial");
}

#[tokio::test]
async fn what_the_screen_refuses_the_assistant_refuses_too() {
    let db = database().await;
    let f = started(&db).await;
    for arguments in [
        json!({}),
        json!({ "limits": {}, "grades": [] }),
        json!({ "limits": { "debt_met_max": 21 } }),
        json!({ "limits": { "debt_met_max": 3.5 } }),
        json!({ "limits": { "profit_met_years": 9.5 } }),
        json!({ "limits": { "price_max": 1 } }),
        json!({ "grades": [{ "scope": "sector", "key": "Setor inventado", "grade": "perennial" }] }),
        json!({ "grades": [{ "scope": "asset", "key": "PAPE11", "grade": "perennial" }] }),
        json!({ "grades": [{ "scope": "asset", "key": "FORT3", "grade": "great" }] }),
        json!({ "grades": [{ "scope": "asset", "key": "FORT3" }] }),
        json!({ "limits": { "debt_met_max": 2.5 }, "cpf": "1" }),
    ] {
        assert!(
            !refused(&f, "set_seal", arguments.clone()).await.is_empty(),
            "{arguments}"
        );
    }
    assert!(changes(&f).await.is_empty());
    assert!(settings(&f).await["limits"]
        .as_array()
        .unwrap()
        .iter()
        .all(|l| l["custom"] == false));
}

#[tokio::test]
async fn the_assistant_screens_by_the_level() {
    let db = database().await;
    let f = started(&db).await;
    let page = ok(
        &f,
        "screen_assets",
        json!({ "universe": "stocks", "seals": ["not_met"] }),
    )
    .await;
    assert_eq!(page["total"], 1, "{page}");
    assert_eq!(page["rows"][0]["symbol"], "GAMA4");
    assert_eq!(
        page["rows"][0]["seal"],
        json!({ "level": "not_met", "reason": null })
    );
    assert_eq!(
        page["facets"]["seals"],
        json!({ "all_met": 0, "caveat": 0, "attention": 0, "not_met": 1, "incomplete": 3,
                "none": 2 })
    );
    assert!(!refused(
        &f,
        "screen_assets",
        json!({ "universe": "stocks", "seals": ["great"] })
    )
    .await
    .is_empty());
    assert!(!refused(
        &f,
        "screen_assets",
        json!({ "universe": "stocks", "sort": "seal" })
    )
    .await
    .is_empty());
}
