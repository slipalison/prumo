//! Os ajustes pelo MCP (docs/mcp.md, "Ajustes"): o limite por ativo, as regras
//! da análise, os proventos automáticos, os alertas e os ajustes da cesta.
//! Cada um com a regra da tela, no histórico (só das chaves mexidas) e com o
//! "Desfazer" do motor de valores — que não passa por cima de uma chave que a
//! pessoa mexeu depois, mas deixa passar uma que a ação não tocou. Carteiras
//! e papéis fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::mcp::*;
use common::*;
use prumo::domain::income_auto::CashAnnouncement;
use prumo::income_auto::Supplement;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::macros::date;
use time::OffsetDateTime;
use uuid::Uuid;

/// O motivo de um desfazer pela tela (`None`: desfez).
async fn undo_reason(f: &Fixture, id: &str) -> Option<String> {
    let reply = undo_by_app(f, id).await;
    reply.body["reason"].as_str().map(str::to_owned)
}

/// As ações do histórico, da mais nova.
async fn changes(f: &Fixture) -> Vec<Value> {
    let activity = site(
        f,
        "GET",
        "/api/v1/assistants/activity?view=changes&period=all",
        None,
    )
    .await;
    activity.body["changes"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Um GET da tela que tem de dar 200.
async fn read(f: &Fixture, uri: &str) -> Value {
    let reply = site(f, "GET", uri, None).await;
    assert_eq!(reply.status.as_u16(), 200, "{uri}: {}", reply.text);
    reply.body
}

/// Um PUT da tela que tem de dar 200.
async fn put_ok(f: &Fixture, uri: &str, body: Value) -> Value {
    let reply = site(f, "PUT", uri, Some(body)).await;
    assert_eq!(reply.status.as_u16(), 200, "{uri}: {}", reply.text);
    reply.body
}

/// Uma carteira nova, pela tela. Devolve o id.
async fn wallet(f: &Fixture, name: &str) -> String {
    let created = site(
        f,
        "POST",
        "/api/v1/portfolios",
        Some(json!({ "name": name })),
    )
    .await;
    assert_eq!(created.status.as_u16(), 201, "{}", created.text);
    created.body["id"].as_str().unwrap().to_owned()
}

/// A pessoa dos testes.
async fn user_of(db: &Database) -> Uuid {
    db.store.ensure_user(EMAIL).await.unwrap()
}

/// Os argumentos que nenhuma ferramenta de ajuste aceita.
async fn refuses_documents(f: &Fixture, name: &str, base: Value) {
    for extra in ["cpf", "document", "telegram_chat_id"] {
        let mut arguments = base.clone();
        arguments[extra] = json!("1");
        assert!(
            !refused(f, name, arguments).await.is_empty(),
            "{name} aceitou {extra}"
        );
    }
}

// ------------------------------------------------------ limite por ativo --

#[tokio::test]
async fn the_asset_limit_is_set_shown_and_undone_by_both_doors() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    let renda = wallet(&f, "Renda").await;
    let uri = format!("/api/v1/portfolios/{renda}/settings/allocation");
    let start = read(&f, &uri).await;
    assert_eq!(start["max_asset_percent"], Value::Null);

    // A escrita pelo MCP dá o mesmo GET que a rota daria.
    let set = ok(
        &f,
        "set_asset_limit",
        json!({ "portfolio": "Renda", "max_asset_percent": 15 }),
    )
    .await;
    assert_eq!(set["changed"], true);
    assert_eq!(set["max_asset_percent"], 15.0);
    assert_eq!(set["portfolio"]["name"], "Renda");
    assert!(set["message"].as_str().unwrap().contains("Desfazer"));
    let first = change_id(&set);
    assert_eq!(read(&f, &uri).await["max_asset_percent"], 15.0);

    // O histórico: o antes e o depois, em texto exato.
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "set_asset_limit");
    assert_eq!(history[0]["before"], json!({ "max_asset_percent": null }));
    assert_eq!(history[0]["after"], json!({ "max_asset_percent": "15" }));
    assert_eq!(history[0]["can_undo"], true);

    // Nada muda: nada se grava.
    let same = ok(
        &f,
        "set_asset_limit",
        json!({ "portfolio": "Renda", "max_asset_percent": 15 }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert_eq!(same["change_id"], Value::Null);
    assert_eq!(changes(&f).await.len(), 1);

    // Pela tela, o Desfazer volta o GET de antes, campo a campo.
    assert_eq!(undo_reason(&f, &first).await, None);
    assert_eq!(read(&f, &uri).await, start);

    // O undo_last_batch faz a volta de um limite desligado.
    ok(
        &f,
        "set_asset_limit",
        json!({ "portfolio": "Renda", "max_asset_percent": 12.5 }),
    )
    .await;
    let off = ok(
        &f,
        "set_asset_limit",
        json!({ "portfolio": "Renda", "max_asset_percent": null }),
    )
    .await;
    assert_eq!(off["max_asset_percent"], Value::Null);
    assert_eq!(read(&f, &uri).await["max_asset_percent"], Value::Null);
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(read(&f, &uri).await["max_asset_percent"], 12.5);
}

#[tokio::test]
async fn the_asset_limit_follows_the_screen_rules_and_refuses_what_it_refuses() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    wallet(&f, "Renda").await;
    for arguments in [
        json!({ "portfolio": "Todas", "max_asset_percent": 10 }),
        json!({ "portfolio": "Renda", "max_asset_percent": 0 }),
        json!({ "portfolio": "Renda", "max_asset_percent": 100.01 }),
        json!({ "portfolio": "Renda", "max_asset_percent": 12.345 }),
        json!({ "portfolio": "Renda" }),
        json!({ "portfolio": "Não existe", "max_asset_percent": 10 }),
    ] {
        assert!(
            !refused(&f, "set_asset_limit", arguments.clone())
                .await
                .is_empty(),
            "{arguments}"
        );
    }
    assert!(refused(
        &f,
        "set_asset_limit",
        json!({ "portfolio": "Todas", "max_asset_percent": 10 })
    )
    .await
    .contains("uma carteira só"));
    refuses_documents(
        &f,
        "set_asset_limit",
        json!({ "portfolio": "Renda", "max_asset_percent": 10 }),
    )
    .await;
    assert!(changes(&f).await.is_empty());
    // Os limites das pontas passam.
    for percent in [0.01, 100.0] {
        let reply = ok(
            &f,
            "set_asset_limit",
            json!({ "portfolio": "Renda", "max_asset_percent": percent }),
        )
        .await;
        assert_eq!(reply["max_asset_percent"], percent);
    }
}

#[tokio::test]
async fn the_asset_limit_undo_respects_a_later_change_and_waits_for_the_newer_one() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    let renda = wallet(&f, "Renda").await;
    let uri = format!("/api/v1/portfolios/{renda}/settings/allocation");

    // A pessoa mudou depois: o Desfazer recusa e nada muda.
    let set = ok(
        &f,
        "set_asset_limit",
        json!({ "portfolio": "Renda", "max_asset_percent": 15 }),
    )
    .await;
    let first = change_id(&set);
    put_ok(&f, &uri, json!({ "max_asset_percent": 20 })).await;
    assert_eq!(changes(&f).await[0]["blocked"], "changed_later");
    assert_eq!(
        undo_reason(&f, &first).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(read(&f, &uri).await["max_asset_percent"], 20.0);

    // Duas mudanças do MCP na mesma carteira: a mais velha espera a mais nova.
    put_ok(&f, &uri, json!({ "max_asset_percent": null })).await;
    let older = ok(
        &f,
        "set_asset_limit",
        json!({ "portfolio": "Renda", "max_asset_percent": 10 }),
    )
    .await;
    let newer = ok(
        &f,
        "set_asset_limit",
        json!({ "portfolio": "Renda", "max_asset_percent": 30 }),
    )
    .await;
    let (older, newer) = (change_id(&older), change_id(&newer));
    assert_eq!(
        undo_reason(&f, &older).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(undo_reason(&f, &newer).await, None);
    assert_eq!(read(&f, &uri).await["max_asset_percent"], 10.0);
    assert_eq!(undo_reason(&f, &older).await, None);
    assert_eq!(read(&f, &uri).await["max_asset_percent"], Value::Null);
}

// ------------------------------------------------- regras da análise --

/// A regra `code` como a tela mostra.
fn rule(config: &Value, code: &str) -> Value {
    config["rules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["rule"] == code)
        .unwrap_or_else(|| panic!("sem a regra {code}"))
        .clone()
}

/// A carteira que o assistente criou sai no desfazer mesmo depois de ele
/// mexer e desfazer o limite e as regras dela: o limite desligado e a regra
/// de fábrica que esses desfazer deixam gravados são o mesmo que nada. A
/// regra diferente da de fábrica segura a carteira (`has_records`), e o
/// desfazer pelo id não mexe em mais nada.
#[tokio::test]
async fn a_created_portfolio_still_goes_after_its_limit_and_rules_are_undone() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let leftovers = |id: Uuid| {
        let pool = pool.clone();
        async move {
            let (limits, rules): (i64, i64) = sqlx::query_as(
                "select (select count(*) from allocation_settings where portfolio_id = $1),
                        (select count(*) from health_rules where portfolio_id = $1)",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
            (limits, rules)
        }
    };

    let created = ok(&f, "create_portfolio", json!({ "name": "Teste fictícia" })).await;
    let id: Uuid = created["portfolio"]["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let limit = json!({ "portfolio": "Teste fictícia", "max_asset_percent": 20 });
    ok(&f, "set_asset_limit", limit).await;
    let rules = json!({ "portfolio": "Teste fictícia",
                        "rules": { "max_asset": { "enabled": false, "threshold": 25 } } });
    ok(&f, "set_analysis_rules", rules).await;
    for action in ["set_analysis_rules", "set_asset_limit"] {
        let undone = ok(&f, "undo_last_batch", json!({})).await;
        assert_eq!(undone["undone"], 1, "{undone}");
        assert_eq!(undone["change"]["action"], action);
    }
    // As linhas ficam, iguais a nada gravado.
    let (limits, rules) = leftovers(id).await;
    assert_eq!(limits, 1);
    assert!(rules > 0);
    let gone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(gone["undone"], 1, "{gone}");
    assert_eq!(gone["change"]["action"], "create_portfolio");
    let list = read(&f, "/api/v1/portfolios").await;
    assert!(
        list["portfolios"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["name"] != "Teste fictícia"),
        "{list}"
    );

    // Com uma regra diferente da de fábrica, a carteira fica; pelo id, nada
    // mais se desfaz no lugar dela.
    let created = ok(&f, "create_portfolio", json!({ "name": "Outra fictícia" })).await;
    let created_id = change_id(&created);
    let rules = json!({ "portfolio": "Outra fictícia",
                        "rules": { "top_five": { "threshold": 70 } } });
    ok(&f, "set_analysis_rules", rules).await;
    let held = ok(&f, "undo_last_batch", json!({ "change": &created_id })).await;
    assert_eq!(held["undone"], 0, "{held}");
    assert_eq!(held["reason"], "has_records");
    assert!(held["message"]
        .as_str()
        .unwrap()
        .starts_with("Nada foi desfeito em carteira Outra fictícia (criar carteira)"));
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "set_analysis_rules");
    assert_eq!(history[0]["undone"], Value::Null, "a regra ficou");
}

#[tokio::test]
async fn the_analysis_rules_and_references_are_set_and_undone_key_by_key() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    let renda = wallet(&f, "Renda").await;
    let uri = format!("/api/v1/portfolios/{renda}/analysis/rules");
    let start = read(&f, &uri).await;
    let abroad = rule(&start, "min_abroad");
    assert_eq!(abroad["enabled"], true);

    let set = ok(
        &f,
        "set_analysis_rules",
        json!({
            "portfolio": "Renda",
            "rules": { "min_abroad": { "enabled": false, "threshold": 50 },
                       "top_five": { "threshold": 60 } },
            "bazin_yield": 8,
            "brick_premium": 3
        }),
    )
    .await;
    assert_eq!(set["changed"], true);
    let first = change_id(&set);
    // O GET da tela é o da rota.
    let now = read(&f, &uri).await;
    assert_eq!(rule(&now, "min_abroad")["enabled"], false);
    assert_eq!(rule(&now, "min_abroad")["threshold"], 50.0);
    assert_eq!(rule(&now, "top_five")["threshold"], 60.0);
    assert_eq!(now["bazin_yield"], 8.0);
    assert_eq!(now["market"]["brick_premium"], 3.0);
    // A mesma tabela serve a Saúde.
    let health = read(&f, &format!("/api/v1/portfolios/{renda}/health/rules")).await;
    assert!(health.is_object() || health.is_array(), "{health}");

    // O histórico guarda só as chaves que mudaram.
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "set_analysis_rules");
    assert_eq!(history[0]["after"]["bazin_yield"], "8");
    assert_eq!(history[0]["after"]["brick_premium"], "3");
    assert_eq!(
        history[0]["after"]["rules"]["min_abroad"],
        json!({ "enabled": false, "threshold": "50" })
    );
    assert_eq!(history[0]["before"]["rules"]["min_abroad"]["enabled"], true);
    assert!(history[0]["after"].get("paper_premium").is_none());
    assert!(history[0]["after"].get("bazin_yield_us").is_none());

    // Uma regra no padrão, pedida igual: nada muda e nada se grava.
    let same = ok(
        &f,
        "set_analysis_rules",
        json!({ "portfolio": "Renda", "rules": { "min_abroad": { "enabled": false } },
                "bazin_yield": 8 }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert_eq!(same["change_id"], Value::Null);
    assert_eq!(changes(&f).await.len(), 1);

    // O Desfazer pela tela volta o GET de antes.
    assert_eq!(undo_reason(&f, &first).await, None);
    assert_eq!(read(&f, &uri).await, start);

    // E pelo undo_last_batch.
    ok(
        &f,
        "set_analysis_rules",
        json!({ "portfolio": "Renda", "rules": { "min_abroad": { "threshold": 40 } } }),
    )
    .await;
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(read(&f, &uri).await, start);
}

#[tokio::test]
async fn analysis_rules_only_hold_the_undo_for_the_keys_the_action_touched() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    let renda = wallet(&f, "Renda").await;
    let uri = format!("/api/v1/portfolios/{renda}/analysis/rules");
    let start = read(&f, &uri).await;

    // A pessoa mexe, depois, numa chave que a ação não tocou: desfaz.
    let set = ok(
        &f,
        "set_analysis_rules",
        json!({ "portfolio": "Renda", "rules": { "min_abroad": { "threshold": 50 } } }),
    )
    .await;
    put_ok(&f, &uri, json!({ "bazin_yield": 9 })).await;
    assert_eq!(changes(&f).await[0]["blocked"], Value::Null);
    assert_eq!(undo_reason(&f, &change_id(&set)).await, None);
    let after = read(&f, &uri).await;
    assert_eq!(rule(&after, "min_abroad"), rule(&start, "min_abroad"));
    assert_eq!(after["bazin_yield"], 9.0);

    // Na mesma chave: mudou depois, e nada muda.
    let set = ok(
        &f,
        "set_analysis_rules",
        json!({ "portfolio": "Renda", "rules": { "min_abroad": { "threshold": 50 } },
                "bazin_yield": 7 }),
    )
    .await;
    put_ok(
        &f,
        &uri,
        json!({ "rules": { "min_abroad": { "threshold": 55 } } }),
    )
    .await;
    assert_eq!(
        undo_reason(&f, &change_id(&set)).await.as_deref(),
        Some("changed_later")
    );
    let held = read(&f, &uri).await;
    assert_eq!(rule(&held, "min_abroad")["threshold"], 55.0);
    assert_eq!(held["bazin_yield"], 7.0);
}

#[tokio::test]
async fn the_analysis_rules_in_all_only_change_the_references() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    wallet(&f, "Renda").await;

    // Em "Todas", regra é recusada (como o 422 da tela).
    let all = refused(
        &f,
        "set_analysis_rules",
        json!({ "portfolio": "Todas", "rules": { "min_abroad": { "enabled": false } } }),
    )
    .await;
    assert!(all.contains("carteira so"), "{all}");
    // Só as referências da pessoa passam, com ou sem "Todas".
    let set = ok(
        &f,
        "set_analysis_rules",
        json!({ "portfolio": "Todas", "paper_premium": 2, "bazin_yield_us": 4 }),
    )
    .await;
    assert_eq!(set["changed"], true);
    assert_eq!(set["portfolio"], "all");
    let config = read(&f, "/api/v1/portfolios/all/analysis/rules").await;
    assert_eq!(config["market"]["paper_premium"], 2.0);
    assert_eq!(config["bazin_yield_us"], 4.0);
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    let config = read(&f, "/api/v1/portfolios/all/analysis/rules").await;
    assert_eq!(config["market"]["paper_premium"], 1.0);
    assert_eq!(config["bazin_yield_us"], 3.0);

    // A regra da tela vale: faixa, regra desconhecida, pedido vazio, documento.
    for arguments in [
        json!({ "portfolio": "Renda" }),
        json!({ "portfolio": "Renda", "rules": { "min_abroad": {} } }),
        json!({ "portfolio": "Renda", "rules": { "min_abroad": { "threshold": 150 } } }),
        json!({ "portfolio": "Renda", "rules": { "nao_existe": { "enabled": true } } }),
        json!({ "portfolio": "Renda", "brick_premium": 20.01 }),
        json!({ "portfolio": "Renda", "bazin_yield": 0 }),
    ] {
        assert!(
            !refused(&f, "set_analysis_rules", arguments.clone())
                .await
                .is_empty(),
            "{arguments}"
        );
    }
    refuses_documents(
        &f,
        "set_analysis_rules",
        json!({ "portfolio": "Renda", "bazin_yield": 7 }),
    )
    .await;
}

// -------------------------------------------- proventos automáticos --

/// Um provento anunciado de um emissor fictício, na B3 de mentira.
async fn announce(db: &Database, user: Uuid) {
    let announcements = |record, rate, pay| CashAnnouncement {
        issuer: "FICT".into(),
        isin: "BRFICTACNPR1".into(),
        label: "DIVIDENDO".into(),
        record_date: record,
        rate,
        pay_date: Some(pay),
        approved_on: None,
        related_to: None,
    };
    let supplement = Supplement {
        code_cvm: None,
        cash: vec![
            announcements(date!(2026 - 02 - 02), dec!(0.5), date!(2026 - 02 - 20)),
            announcements(date!(2026 - 03 - 02), dec!(0.25), date!(2026 - 03 - 20)),
            announcements(date!(2026 - 04 - 01), dec!(0.3), date!(2026 - 04 - 20)),
        ],
        stock: Vec::new(),
    };
    db.store
        .save_b3_announcements("FICT", &supplement, &[], OffsetDateTime::now_utc())
        .await
        .unwrap();
    db.store.regenerate_income_auto(user).await.unwrap();
}

/// Quantos proventos automáticos a tela lista.
async fn automatic(f: &Fixture) -> usize {
    let list = read(f, "/api/v1/income?limit=1000").await;
    list.as_array()
        .unwrap()
        .iter()
        .filter(|e| e["source"] == "b3_announcement")
        .count()
}

#[tokio::test]
async fn the_automatic_income_switch_deletes_on_off_and_the_undo_brings_it_back() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    let user = user_of(&db).await;
    let fict = add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FICT4", "quantity": 0 }),
    )
    .await;
    let bought = site(
        &f,
        "POST",
        "/api/v1/transactions",
        Some(
            json!({ "asset_id": fict, "kind": "buy", "trade_date": "2026-01-05",
                      "quantity": 100, "unit_price": 10 }),
        ),
    )
    .await;
    assert_eq!(bought.status.as_u16(), 201, "{}", bought.text);
    announce(&db, user).await;
    assert_eq!(read(&f, "/api/v1/income/auto").await["enabled"], true);
    let before = automatic(&f).await;
    assert_eq!(before, 3);

    // Já ligado: nada muda, nada se grava.
    let same = ok(&f, "set_income_auto", json!({ "enabled": true })).await;
    assert_eq!(same["changed"], false);
    assert_eq!(changes(&f).await.len(), 0);

    // Desligar apaga os automáticos, e a resposta diz quantos.
    let off = ok(&f, "set_income_auto", json!({ "enabled": false })).await;
    assert_eq!(off["changed"], true);
    assert_eq!(off["deleted"], 3);
    assert_eq!(read(&f, "/api/v1/income/auto").await["enabled"], false);
    assert_eq!(automatic(&f).await, 0);
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "set_income_auto");
    assert_eq!(history[0]["before"], json!({ "enabled": true }));
    assert_eq!(
        history[0]["after"],
        json!({ "enabled": false, "deleted": 3 })
    );

    // O Desfazer pelo undo_last_batch religa e refaz a mesma contagem.
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(read(&f, "/api/v1/income/auto").await["enabled"], true);
    assert_eq!(automatic(&f).await, before);

    // Pela tela também.
    let off = ok(&f, "set_income_auto", json!({ "enabled": false })).await;
    assert_eq!(undo_reason(&f, &change_id(&off)).await, None);
    assert_eq!(automatic(&f).await, before);

    // Ligar pelo assistente refaz os automáticos na hora; desfazer apaga.
    put_ok(&f, "/api/v1/income/auto", json!({ "enabled": false })).await;
    assert_eq!(automatic(&f).await, 0);
    let on = ok(&f, "set_income_auto", json!({ "enabled": true })).await;
    assert_eq!(on["changed"], true);
    assert_eq!(automatic(&f).await, before);
    assert_eq!(undo_reason(&f, &change_id(&on)).await, None);
    assert_eq!(read(&f, "/api/v1/income/auto").await["enabled"], false);
    assert_eq!(automatic(&f).await, 0);

    // A pessoa mexeu na chave depois: mudou depois.
    put_ok(&f, "/api/v1/income/auto", json!({ "enabled": true })).await;
    let off = ok(&f, "set_income_auto", json!({ "enabled": false })).await;
    put_ok(&f, "/api/v1/income/auto", json!({ "enabled": true })).await;
    assert_eq!(
        undo_reason(&f, &change_id(&off)).await.as_deref(),
        Some("changed_later")
    );
    refuses_documents(&f, "set_income_auto", json!({ "enabled": true })).await;
    assert!(!refused(&f, "set_income_auto", json!({})).await.is_empty());
}

// ------------------------------------------------------------ alertas --

#[tokio::test]
async fn the_alerts_are_set_undone_and_never_touch_the_telegram_chat() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    let user = user_of(&db).await;
    db.store
        .link_alert_chat(user, 4242, OffsetDateTime::now_utc())
        .await
        .unwrap();
    let start = read(&f, "/api/v1/alerts").await;
    assert_eq!(start["telegram"]["linked"], true);
    let send_at = start["send_at"].as_str().unwrap().to_owned();

    let set = ok(
        &f,
        "set_alerts",
        json!({ "send_at": "07:30", "hide_values": true,
                "types": { "class_drift": { "threshold": 7.5 },
                           "health_warning": { "enabled": false } } }),
    )
    .await;
    assert_eq!(set["changed"], true);
    assert_eq!(set["send_at"], "07:30");
    // A resposta e o histórico não trazem nada do chat.
    assert!(!set.to_string().contains("telegram"), "{set}");
    let first = change_id(&set);
    let now = read(&f, "/api/v1/alerts").await;
    assert_eq!(now["send_at"], "07:30");
    assert_eq!(now["hide_values"], true);
    assert_eq!(now["telegram"], start["telegram"]);

    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "set_alerts");
    assert_eq!(history[0]["before"]["send_at"], send_at.as_str());
    assert_eq!(history[0]["after"]["send_at"], "07:30");
    assert_eq!(history[0]["after"]["hide_values"], true);
    assert_eq!(
        history[0]["after"]["types"]["class_drift"]["threshold"],
        "7.5"
    );
    assert!(!history[0].to_string().contains("telegram_chat_id"));

    // Nada muda: nada se grava.
    let same = ok(&f, "set_alerts", json!({ "send_at": "07:30" })).await;
    assert_eq!(same["changed"], false);
    assert_eq!(changes(&f).await.len(), 1);

    // O Desfazer volta o GET de antes, e o chat continua vinculado.
    assert_eq!(undo_reason(&f, &first).await, None);
    assert_eq!(read(&f, "/api/v1/alerts").await, start);
    assert_eq!(
        db.store.alert_settings(user).await.unwrap().chat_id,
        Some(4242)
    );
    ok(&f, "set_alerts", json!({ "hide_values": true })).await;
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(read(&f, "/api/v1/alerts").await, start);
    assert_eq!(
        db.store.alert_settings(user).await.unwrap().chat_id,
        Some(4242)
    );

    // A regra da tela: horário, tipo, limite e documento.
    for arguments in [
        json!({}),
        json!({ "send_at": "25:00" }),
        json!({ "send_at": "7:30" }),
        json!({ "types": { "nao_existe": { "enabled": true } } }),
        json!({ "types": { "class_drift": {} } }),
        json!({ "types": { "class_drift": { "threshold": 0 } } }),
        json!({ "types": { "income_tomorrow": { "threshold": 5 } } }),
    ] {
        assert!(
            !refused(&f, "set_alerts", arguments.clone())
                .await
                .is_empty(),
            "{arguments}"
        );
    }
    refuses_documents(&f, "set_alerts", json!({ "hide_values": true })).await;
    assert!(changes(&f).await.len() == 2);
}

#[tokio::test]
async fn the_alerts_undo_only_holds_for_the_keys_the_action_touched() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    let start = read(&f, "/api/v1/alerts").await;

    // A pessoa mexe, depois, numa chave que a ação não tocou: desfaz.
    let set = ok(&f, "set_alerts", json!({ "send_at": "06:15" })).await;
    put_ok(&f, "/api/v1/alerts", json!({ "hide_values": true })).await;
    assert_eq!(changes(&f).await[0]["blocked"], Value::Null);
    assert_eq!(undo_reason(&f, &change_id(&set)).await, None);
    let now = read(&f, "/api/v1/alerts").await;
    assert_eq!(now["send_at"], start["send_at"]);
    assert_eq!(now["hide_values"], true);

    // Na mesma chave: mudou depois, e nada muda.
    let set = ok(
        &f,
        "set_alerts",
        json!({ "send_at": "06:15", "types": { "class_drift": { "threshold": 9 } } }),
    )
    .await;
    put_ok(
        &f,
        "/api/v1/alerts",
        json!({ "types": { "class_drift": { "threshold": 8 } } }),
    )
    .await;
    assert_eq!(
        undo_reason(&f, &change_id(&set)).await.as_deref(),
        Some("changed_later")
    );
    let held = read(&f, "/api/v1/alerts").await;
    assert_eq!(held["send_at"], "06:15");

    // Duas mudanças no mesmo alvo: a mais velha espera a mais nova.
    let older = ok(&f, "set_alerts", json!({ "send_at": "05:00" })).await;
    let newer = ok(&f, "set_alerts", json!({ "send_at": "04:00" })).await;
    let (older, newer) = (change_id(&older), change_id(&newer));
    assert_eq!(
        undo_reason(&f, &older).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(undo_reason(&f, &newer).await, None);
    assert_eq!(undo_reason(&f, &older).await, None);
    assert_eq!(read(&f, "/api/v1/alerts").await["send_at"], "06:15");
}

// ------------------------------------------------------------- cesta --

#[tokio::test]
async fn the_basket_settings_are_set_partially_and_undone() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    let uri = "/api/v1/settings/strategy";
    let start = read(&f, uri).await;

    // Campo ausente fica com o valor de hoje.
    let set = ok(
        &f,
        "set_basket_settings",
        json!({ "basket_size": 7, "min_liquidity": 500000 }),
    )
    .await;
    assert_eq!(set["changed"], true);
    let first = change_id(&set);
    let now = read(&f, uri).await;
    assert_eq!(now["basket_size"], 7);
    assert_eq!(now["min_liquidity"], 500000.0);
    assert_eq!(now["max_per_segment"], start["max_per_segment"]);
    assert_eq!(set["settings"], now);

    // O histórico guarda só as chaves que mudaram.
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "set_basket_settings");
    assert_eq!(
        history[0]["after"],
        json!({ "basket_size": 7, "min_liquidity": "500000" })
    );
    assert_eq!(history[0]["before"]["basket_size"], start["basket_size"]);
    assert!(history[0]["after"].get("max_per_segment").is_none());

    // Pedido igual ao de hoje (e uma chave já igual): nada se grava.
    let same = ok(
        &f,
        "set_basket_settings",
        json!({ "basket_size": 7, "max_per_segment": start["max_per_segment"] }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert_eq!(same["change_id"], Value::Null);
    assert_eq!(changes(&f).await.len(), 1);

    // Pela tela, o GET de antes volta campo a campo.
    assert_eq!(undo_reason(&f, &first).await, None);
    assert_eq!(read(&f, uri).await, start);

    // A pessoa mexe numa chave que a ação não tocou: desfaz; na mesma: não.
    ok(&f, "set_basket_settings", json!({ "basket_size": 8 })).await;
    put_ok(
        &f,
        uri,
        json!({ "basket_size": 8, "min_liquidity": 100000, "max_per_segment": 3 }),
    )
    .await;
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    let after = read(&f, uri).await;
    assert_eq!(after["basket_size"], start["basket_size"]);
    assert_eq!(after["max_per_segment"], 3);
    let set = ok(&f, "set_basket_settings", json!({ "max_per_segment": 4 })).await;
    put_ok(
        &f,
        uri,
        json!({ "basket_size": 5, "min_liquidity": 100000, "max_per_segment": 6 }),
    )
    .await;
    assert_eq!(
        undo_reason(&f, &change_id(&set)).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(read(&f, uri).await["max_per_segment"], 6);

    // Duas mudanças no mesmo alvo: a mais velha espera a mais nova.
    let older = ok(&f, "set_basket_settings", json!({ "basket_size": 9 })).await;
    let newer = ok(&f, "set_basket_settings", json!({ "basket_size": 10 })).await;
    let (older, newer) = (change_id(&older), change_id(&newer));
    assert_eq!(
        undo_reason(&f, &older).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(undo_reason(&f, &newer).await, None);
    assert_eq!(undo_reason(&f, &older).await, None);
    assert_eq!(read(&f, uri).await["basket_size"], 5);
}

#[tokio::test]
async fn the_basket_settings_follow_the_screen_ranges() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;
    for arguments in [
        json!({}),
        json!({ "basket_size": 2 }),
        json!({ "basket_size": 11 }),
        json!({ "basket_size": 300 }),
        json!({ "max_per_segment": 0 }),
        json!({ "max_per_segment": 11 }),
        json!({ "min_liquidity": -1 }),
        json!({ "min_liquidity": 1.234 }),
    ] {
        assert!(
            !refused(&f, "set_basket_settings", arguments.clone())
                .await
                .is_empty(),
            "{arguments}"
        );
    }
    refuses_documents(&f, "set_basket_settings", json!({ "basket_size": 4 })).await;
    assert!(changes(&f).await.is_empty());
    // As pontas passam.
    for arguments in [
        json!({ "basket_size": 3, "max_per_segment": 1, "min_liquidity": 0 }),
        json!({ "basket_size": 10, "max_per_segment": 10 }),
    ] {
        assert_eq!(
            ok(&f, "set_basket_settings", arguments).await["changed"],
            true
        );
    }
}
