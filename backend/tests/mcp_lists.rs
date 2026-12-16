//! Os filtros guardados e as perguntas do questionário pelo MCP (docs/mcp.md,
//! "Filtros e perguntas"): `manage_saved_screen` com a regra da tela, no
//! histórico e com o "Desfazer" do motor de linhas — que recria o apagado
//! com o mesmo id e a mesma data, não passa por cima do que a pessoa fez
//! depois, nem do limite de 50, e segura a mais velha enquanto uma mais nova
//! no mesmo filtro estiver aberta. Filtros fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::mcp::*;
use common::*;
use serde_json::{json, Value};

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

/// Os filtros guardados da pessoa, pela tela.
async fn screens(f: &Fixture) -> Vec<Value> {
    let list = site(f, "GET", "/api/v1/market/screens", None).await;
    list.body["screens"].as_array().cloned().unwrap_or_default()
}

/// Um filtro guardado pela tela. Devolve o id.
async fn save_by_app(f: &Fixture, name: &str) -> String {
    let saved = site(
        f,
        "POST",
        "/api/v1/market/screens",
        Some(json!({ "name": name, "criteria": { "universe": "funds" } })),
    )
    .await;
    assert_eq!(saved.status.as_u16(), 201, "{}", saved.text);
    saved.body["id"].as_str().unwrap().to_owned()
}

fn payers() -> Value {
    json!({
        "universe": "stocks",
        "ranges": { "dividend_yield": { "min": 0.06 } },
        "sort": "dividend_yield",
        "direction": "desc"
    })
}

#[tokio::test]
async fn saved_screens_are_saved_deleted_and_undone_by_the_assistant() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;

    let saved = ok(
        &f,
        "manage_saved_screen",
        json!({ "action": "save", "name": " Pagadoras ", "criteria": payers() }),
    )
    .await;
    assert_eq!(saved["changed"], true);
    assert_eq!(saved["screen"]["name"], "Pagadoras");
    assert_eq!(saved["screen"]["criteria"], payers());
    let save = change_id(&saved);
    let listed = screens(&f).await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["name"], "Pagadoras");

    // O mesmo nome com os mesmos critérios: nada muda, nada se grava.
    let same = ok(
        &f,
        "manage_saved_screen",
        json!({ "action": "save", "name": "Pagadoras", "criteria": payers() }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert_eq!(same["change_id"], Value::Null);
    assert_eq!(changes(&f).await.len(), 1);

    // A regra da tela: o nome de outro filtro, sem nome, critério inválido; e
    // nenhum campo fora do esquema.
    assert!(refused(
        &f,
        "manage_saved_screen",
        json!({ "action": "save", "name": "Pagadoras", "criteria": { "universe": "funds" } })
    )
    .await
    .contains("outro nome"));
    for arguments in [
        json!({ "action": "save", "criteria": payers() }),
        json!({ "action": "save", "name": "  ", "criteria": payers() }),
        json!({ "action": "save", "name": "x", "criteria": { "universe": "outro" } }),
        json!({ "action": "save", "name": "x", "criteria": payers(), "cpf": "1" }),
        json!({ "action": "delete" }),
        json!({ "action": "delete", "screen": "Pagadoras", "name": "x" }),
        json!({ "action": "rename", "screen": "Pagadoras" }),
    ] {
        assert!(
            !refused(&f, "manage_saved_screen", arguments.clone())
                .await
                .is_empty(),
            "{arguments}"
        );
    }
    assert!(refused(
        &f,
        "manage_saved_screen",
        json!({ "action": "delete", "screen": "Não existe" })
    )
    .await
    .contains("Pagadoras"));

    // O histórico mostra o depois com o nome e os critérios.
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "save_screen");
    assert_eq!(history[0]["before"], Value::Null);
    assert_eq!(
        history[0]["after"],
        json!({ "name": "Pagadoras", "criteria": payers() })
    );
    assert_eq!(history[0]["can_undo"], true);

    // O Desfazer da tela tira o filtro guardado.
    assert_eq!(undo_reason(&f, &save).await, None);
    assert!(screens(&f).await.is_empty());
    assert_eq!(
        undo_reason(&f, &save).await.as_deref(),
        Some("already_undone")
    );

    // Apagar pelo nome (sem caixa) e o undo_last_batch recria com o mesmo id
    // e a mesma data.
    ok(
        &f,
        "manage_saved_screen",
        json!({ "action": "save", "name": "Tijolo", "criteria": { "universe": "funds" } }),
    )
    .await;
    let kept = screens(&f).await[0].clone();
    let deleted = ok(
        &f,
        "manage_saved_screen",
        json!({ "action": "delete", "screen": "tijolo" }),
    )
    .await;
    assert_eq!(deleted["changed"], true);
    assert_eq!(deleted["screen"]["id"], kept["id"]);
    assert!(screens(&f).await.is_empty());
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "delete_screen");
    assert_eq!(
        history[0]["before"],
        json!({ "name": "Tijolo", "criteria": { "universe": "funds" } })
    );
    assert_eq!(history[0]["after"], Value::Null);
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(
        undone["message"],
        "Desfeito: o filtro apagado Tijolo voltou."
    );
    assert_eq!(screens(&f).await, vec![kept.clone()]);

    // Apagar pelo id também vale.
    let by_id = ok(
        &f,
        "manage_saved_screen",
        json!({ "action": "delete", "screen": kept["id"] }),
    )
    .await;
    assert_eq!(by_id["changed"], true);
    assert!(screens(&f).await.is_empty());
}

#[tokio::test]
async fn the_undo_of_a_saved_screen_respects_later_changes_the_limit_and_the_target() {
    let db = database().await;
    let f = fixture(&db, 200).await;
    switch_on(&f).await;

    // Guardado pelo assistente e apagado pela pessoa: mudou depois.
    let saved = ok(
        &f,
        "manage_saved_screen",
        json!({ "action": "save", "name": "Bancos", "criteria": payers() }),
    )
    .await;
    let save = change_id(&saved);
    let id = saved["screen"]["id"].as_str().unwrap();
    let gone = site(&f, "DELETE", &format!("/api/v1/market/screens/{id}"), None).await;
    assert_eq!(gone.status.as_u16(), 204, "{}", gone.text);
    assert_eq!(changes(&f).await[0]["blocked"], "changed_later");
    assert_eq!(
        undo_reason(&f, &save).await.as_deref(),
        Some("changed_later")
    );

    // Apagado pelo assistente e o nome usado de novo pela pessoa: voltar
    // esbarraria no nome único.
    save_by_app(&f, "Papel").await;
    let deleted = ok(
        &f,
        "manage_saved_screen",
        json!({ "action": "delete", "screen": "Papel" }),
    )
    .await;
    let delete = change_id(&deleted);
    let again = save_by_app(&f, "Papel").await;
    assert_eq!(
        undo_reason(&f, &delete).await.as_deref(),
        Some("changed_later")
    );
    let gone = site(
        &f,
        "DELETE",
        &format!("/api/v1/market/screens/{again}"),
        None,
    )
    .await;
    assert_eq!(gone.status.as_u16(), 204);
    // Com o nome livre de novo, volta.
    assert_eq!(undo_reason(&f, &delete).await, None);
    assert_eq!(screens(&f).await.len(), 1);

    // O limite de 50: o 51º é recusado, e recriar o apagado com 50 guardados
    // pula com o motivo.
    for n in 2..=50 {
        save_by_app(&f, &format!("Filtro {n:02}")).await;
    }
    assert_eq!(screens(&f).await.len(), 50);
    assert!(refused(
        &f,
        "manage_saved_screen",
        json!({ "action": "save", "name": "Filtro 51", "criteria": payers() })
    )
    .await
    .contains("Limite de 50"));
    let deleted = ok(
        &f,
        "manage_saved_screen",
        json!({ "action": "delete", "screen": "Filtro 02" }),
    )
    .await;
    let full = change_id(&deleted);
    save_by_app(&f, "Filtro 51").await;
    assert_eq!(undo_reason(&f, &full).await.as_deref(), Some("limit"));
    let passed = ok(&f, "undo_last_batch", json!({})).await;
    assert!(
        passed["message"]
            .as_str()
            .unwrap()
            .contains("voltar o filtro passaria do limite de 50"),
        "{passed}"
    );
    assert_eq!(screens(&f).await.len(), 50);
}

#[tokio::test]
async fn two_changes_on_the_same_saved_screen_undo_from_the_newest() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;

    let saved = ok(
        &f,
        "manage_saved_screen",
        json!({ "action": "save", "name": "Renda", "criteria": payers() }),
    )
    .await;
    let save = change_id(&saved);
    let deleted = ok(
        &f,
        "manage_saved_screen",
        json!({ "action": "delete", "screen": "Renda" }),
    )
    .await;
    let delete = change_id(&deleted);
    // A mais velha espera a mais nova no mesmo filtro.
    let history = changes(&f).await;
    assert_eq!(history[1]["id"], save.as_str());
    assert_eq!(history[1]["blocked"], "changed_later");
    assert_eq!(history[0]["blocked"], Value::Null);
    assert_eq!(
        undo_reason(&f, &save).await.as_deref(),
        Some("changed_later")
    );
    // Desfeita a mais nova (o filtro volta igual), a mais velha se desfaz.
    assert_eq!(undo_reason(&f, &delete).await, None);
    assert_eq!(screens(&f).await.len(), 1);
    assert_eq!(changes(&f).await[1]["blocked"], Value::Null);
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["message"], "Desfeito: o filtro Renda saiu.");
    assert!(screens(&f).await.is_empty());
}
