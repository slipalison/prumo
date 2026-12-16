//! Os filtros guardados e as perguntas do questionário pelo MCP (docs/mcp.md,
//! "Filtros e perguntas"): `manage_saved_screen` com a regra da tela, no
//! histórico e com o "Desfazer" do motor de linhas — que recria o apagado
//! com o mesmo id e a mesma data, não passa por cima do que a pessoa fez
//! depois, nem do limite de 50, e segura a mais velha enquanto uma mais nova
//! no mesmo filtro estiver aberta. `manage_checklist` com o mesmo motor — a
//! pergunta apagada volta com as respostas e o histórico delas — e o "usar o
//! dado" (`adopt_auto_answers`), num lote de respostas que o
//! `undo_last_batch` desfaz. Filtros, perguntas e ativos fictícios.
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

// ------------------------------------------------------------- perguntas --

/// Um ativo no rastreador da B3, para a tela de respostas o conhecer.
async fn screen(url: &str, symbol: &str) {
    let pool = sqlx::PgPool::connect(url).await.unwrap();
    sqlx::query(
        "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, sessions, computed_at)
         values ($1, 'stock', substr($1, 1, 4), 'BR' || $1, 'Empresa Ficticia', 10, current_date, 30, now())",
    )
    .bind(symbol)
    .execute(&pool)
    .await
    .unwrap();
}

/// Quantas linhas uma consulta conta.
async fn count(url: &str, sql: &'static str, id: &str) -> i64 {
    let pool = sqlx::PgPool::connect(url).await.unwrap();
    let (n,): (i64,) = sqlx::query_as(sql)
        .bind(uuid::Uuid::parse_str(id).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    n
}

/// As perguntas de um questionário, pela tela.
async fn checklist(f: &Fixture, code: &str) -> Vec<Value> {
    let portfolio = site(f, "GET", "/api/v1/portfolio", None).await;
    portfolio.body["checklists"][code]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// A pergunta `id` do questionário, se ainda existe.
async fn question_in(f: &Fixture, code: &str, id: &str) -> Option<Value> {
    checklist(f, code).await.into_iter().find(|q| q["id"] == id)
}

/// Responde a pergunta pelo app, no estudo do símbolo.
async fn answer_by_app(f: &Fixture, symbol: &str, question: &str, answer: bool) {
    let put = site(
        f,
        "PUT",
        &format!("/api/v1/market/assets/{symbol}/answers/{question}"),
        Some(json!({ "answer": answer })),
    )
    .await;
    assert!(put.status.is_success(), "{}", put.text);
}

/// Responde a pergunta pelo app, na aba Nota do ativo da carteira.
async fn answer_held(f: &Fixture, asset: &str, question: &str, answer: bool) {
    let patched = site(
        f,
        "PATCH",
        &format!("/api/v1/assets/{asset}"),
        Some(json!({ "answers": { question: answer } })),
    )
    .await;
    assert!(patched.status.is_success(), "{}", patched.text);
}

/// A resposta da pessoa à pergunta, pela tela de respostas.
async fn mine(f: &Fixture, symbol: &str, question: &str) -> Value {
    let page = site(
        f,
        "GET",
        &format!("/api/v1/market/assets/{symbol}/answers"),
        None,
    )
    .await;
    page.body["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["question_id"] == question)
        .map(|q| q["mine"]["answer"].clone())
        .unwrap_or(Value::Null)
}

#[tokio::test]
async fn questions_are_added_edited_and_undone_by_the_assistant() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;

    let added = ok(
        &f,
        "manage_checklist",
        json!({ "action": "add", "checklist": "stocks", "prompt": " A empresa é fictícia? " }),
    )
    .await;
    assert_eq!(added["changed"], true, "{added}");
    assert_eq!(added["question"]["prompt"], "A empresa é fictícia?");
    assert_eq!(added["question"]["checklist"], "stocks");
    assert_eq!(added["question"]["auto_rule"], Value::Null);
    assert!(added["message"].as_str().unwrap().ends_with(UNDO));
    let id = added["question"]["id"].as_str().unwrap().to_owned();
    let listed = question_in(&f, "stocks", &id).await.unwrap();
    assert_eq!(listed["position"], added["question"]["position"]);
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "add_question");
    assert_eq!(history[0]["before"], Value::Null);
    assert_eq!(
        history[0]["after"],
        json!({ "checklist": "stocks", "prompt": "A empresa é fictícia?", "auto_rule": null })
    );

    // A parte do ETF também é um questionário.
    let etf = ok(
        &f,
        "manage_checklist",
        json!({ "action": "add", "checklist": "etf_core", "prompt": "A empresa é fictícia?" }),
    )
    .await;
    assert_eq!(etf["question"]["checklist"], "etf_core");

    // As recusas: o que falta, o que sobra, o que não existe e o campo de fora.
    for arguments in [
        json!({ "action": "add", "checklist": "stocks" }),
        json!({ "action": "add", "prompt": "Sem questionário?" }),
        json!({ "action": "add", "checklist": "stocks", "prompt": "  " }),
        json!({ "action": "add", "checklist": "etf", "prompt": "Outra?" }),
        json!({ "action": "add", "checklist": "stocks", "prompt": "Outra?", "question": "x" }),
        json!({ "action": "add", "checklist": "stocks", "prompt": "Outra?", "auto_rule": null }),
        json!({ "action": "add", "checklist": "stocks", "prompt": "Outra?", "cpf": "1" }),
        json!({ "action": "update", "prompt": "Sem pergunta?" }),
        json!({ "action": "update", "question": id }),
        json!({ "action": "update", "question": id, "auto_rule": "regra_inexistente" }),
        json!({ "action": "update", "question": id, "auto_rule": "vacancy_below_10" }),
        json!({ "action": "delete", "question": id, "prompt": "x" }),
        json!({ "action": "rename", "question": id }),
    ] {
        assert!(
            !refused(&f, "manage_checklist", arguments.clone())
                .await
                .is_empty(),
            "{arguments}"
        );
    }
    assert!(refused(
        &f,
        "manage_checklist",
        json!({ "action": "update", "question": "Não existe?", "prompt": "x" })
    )
    .await
    .contains("não encontrada"));
    // O mesmo texto em dois questionários: diga qual.
    assert!(refused(
        &f,
        "manage_checklist",
        json!({ "action": "delete", "question": "a empresa é fictícia?" })
    )
    .await
    .contains("etf_core"));

    // Editar pelo texto, com o questionário para escolher: o texto e a regra.
    let edited = ok(
        &f,
        "manage_checklist",
        json!({ "action": "update", "question": "A empresa é fictícia?", "checklist": "stocks",
                "prompt": "A empresa existe de verdade?", "auto_rule": "roe_above_5_history" }),
    )
    .await;
    assert_eq!(edited["changed"], true, "{edited}");
    assert_eq!(edited["question"]["id"], id.as_str());
    assert_eq!(edited["question"]["auto_rule"], "roe_above_5_history");
    assert!(edited["question"]["auto_rule_label"].is_string());
    assert_eq!(edited["before"]["prompt"], "A empresa é fictícia?");
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "update_question");
    assert_eq!(
        history[0]["before"],
        json!({ "checklist": "stocks", "prompt": "A empresa é fictícia?", "auto_rule": null })
    );
    assert_eq!(
        history[0]["after"],
        json!({ "checklist": "stocks", "prompt": "A empresa existe de verdade?",
                "auto_rule": "roe_above_5_history" })
    );

    // O mesmo de novo: nada muda, nada se grava.
    let total = changes(&f).await.len();
    let same = ok(
        &f,
        "manage_checklist",
        json!({ "action": "update", "question": id, "prompt": "A empresa existe de verdade?",
                "auto_rule": "roe_above_5_history" }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert_eq!(same["change_id"], Value::Null);
    assert_eq!(changes(&f).await.len(), total);

    // Só pela pessoa (null) e o undo_last_batch volta a regra.
    let cleared = ok(
        &f,
        "manage_checklist",
        json!({ "action": "update", "question": id, "auto_rule": null }),
    )
    .await;
    assert_eq!(cleared["question"]["auto_rule"], Value::Null);
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(
        undone["message"],
        "Desfeito: a pergunta \"A empresa existe de verdade?\" voltou ao que era antes."
    );
    let back = question_in(&f, "stocks", &id).await.unwrap();
    assert_eq!(back["auto_rule"], "roe_above_5_history");

    // A edição da pessoa depois segura o desfazer da edição do assistente.
    let mine = site(
        &f,
        "PATCH",
        &format!("/api/v1/checklist-questions/{id}"),
        Some(json!({ "prompt": "Texto da pessoa?" })),
    )
    .await;
    assert!(mine.status.is_success(), "{}", mine.text);
    assert_eq!(
        undo_reason(&f, &change_id(&edited)).await.as_deref(),
        Some("changed_later")
    );

    // A criação pela tela do assistente se desfaz pelo app: a pergunta sai.
    let etf_id = etf["question"]["id"].as_str().unwrap();
    assert_eq!(undo_reason(&f, &change_id(&etf)).await, None);
    assert!(question_in(&f, "etf_core", etf_id).await.is_none());
}

#[tokio::test]
async fn a_deleted_question_comes_back_with_its_answers_and_history() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    screen(&db.url, "FORT3").await;
    screen(&db.url, "BETA3").await;
    let fort = add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": "5" }),
    )
    .await;

    // Respondida depois de criada pelo assistente: criar não se desfaz mais.
    let added = ok(
        &f,
        "manage_checklist",
        json!({ "action": "add", "checklist": "stocks", "prompt": "Tem lucro fictício?" }),
    )
    .await;
    let id = added["question"]["id"].as_str().unwrap().to_owned();
    let position = added["question"]["position"].clone();
    answer_held(&f, &fort, &id, true).await;
    answer_by_app(&f, "BETA3", &id, false).await;
    answer_by_app(&f, "BETA3", &id, true).await;
    assert_eq!(
        undo_reason(&f, &change_id(&added)).await.as_deref(),
        Some("has_records")
    );
    let events = "select count(*) from answer_events where question_id = $1";
    let kept_events = count(&db.url, events, &id).await;
    assert!(kept_events >= 3, "{kept_events}");

    // Apagar a respondida leva as respostas; o histórico guarda quantas.
    let deleted = ok(
        &f,
        "manage_checklist",
        json!({ "action": "delete", "question": id }),
    )
    .await;
    assert_eq!(deleted["changed"], true, "{deleted}");
    assert_eq!(deleted["answers_removed"], 2);
    assert!(deleted["message"]
        .as_str()
        .unwrap()
        .contains("as 2 respostas dela"));
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "delete_question");
    assert_eq!(history[0]["before"]["answers"], 2);
    assert_eq!(history[0]["after"], Value::Null);
    assert!(question_in(&f, "stocks", &id).await.is_none());
    assert_eq!(count(&db.url, events, &id).await, 0);

    // O desfazer pela tela devolve a pergunta (mesmo id e posição), as
    // respostas da carteira e do estudo e o histórico delas.
    assert_eq!(undo_reason(&f, &change_id(&deleted)).await, None);
    let back = question_in(&f, "stocks", &id).await.unwrap();
    assert_eq!(back["position"], position);
    assert_eq!(back["prompt"], "Tem lucro fictício?");
    assert_eq!(mine(&f, "FORT3", &id).await, true);
    assert_eq!(mine(&f, "BETA3", &id).await, true);
    assert_eq!(count(&db.url, events, &id).await, kept_events);

    // Apagada de novo e o ativo que respondeu saiu: voltar não cabe mais.
    let again = ok(
        &f,
        "manage_checklist",
        json!({ "action": "delete", "question": "Tem lucro fictício?" }),
    )
    .await;
    let gone = site(&f, "DELETE", &format!("/api/v1/assets/{fort}"), None).await;
    assert!(gone.status.is_success(), "{}", gone.text);
    assert_eq!(changes(&f).await[0]["blocked"], "changed_later");
    assert_eq!(
        undo_reason(&f, &change_id(&again)).await.as_deref(),
        Some("changed_later")
    );
    assert!(question_in(&f, "stocks", &id).await.is_none());

    // Sem resposta, apagar não leva nada e o undo_last_batch a recria.
    let lone = ok(
        &f,
        "manage_checklist",
        json!({ "action": "add", "checklist": "real_estate", "prompt": "O imóvel é fictício?" }),
    )
    .await;
    let lone_id = lone["question"]["id"].as_str().unwrap().to_owned();
    let removed = ok(
        &f,
        "manage_checklist",
        json!({ "action": "delete", "question": lone_id }),
    )
    .await;
    assert_eq!(removed["answers_removed"], 0);
    assert_eq!(removed["message"], format!("Pergunta apagada. {}", UNDO));
    // A criação espera a mais nova na mesma pergunta.
    assert_eq!(changes(&f).await[1]["blocked"], "changed_later");
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(
        undone["message"],
        "Desfeito: a pergunta \"O imóvel é fictício?\" voltou, com as respostas dela."
    );
    assert!(question_in(&f, "real_estate", &lone_id).await.is_some());
    assert_eq!(changes(&f).await[1]["blocked"], Value::Null);
}

/// A frase do desfazer que toda escrita leva.
const UNDO: &str = "Para desfazer: undo_last_batch, ou o Desfazer no app.";

// ---------------------------------------------------------- usar o dado --

#[tokio::test]
async fn using_the_data_previews_then_applies_in_a_batch_that_undoes() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    screen(&db.url, "FORT3").await;
    let fort = add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": "5" }),
    )
    .await;
    let added = ok(
        &f,
        "manage_checklist",
        json!({ "action": "add", "checklist": "stocks", "prompt": "O ROE fictício passa de 5%?" }),
    )
    .await;
    let id = added["question"]["id"].as_str().unwrap().to_owned();
    ok(
        &f,
        "manage_checklist",
        json!({ "action": "update", "question": id, "auto_rule": "roe_above_5_history" }),
    )
    .await;
    // A pessoa diz Não; o dado diz Sim.
    answer_held(&f, &fort, &id, false).await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    sqlx::query(
        "insert into auto_answers (rule, symbol, answer, evidence, computed_at, answer_since)
         values ('roe_above_5_history', 'FORT3', true, '{\"source\": \"cvm_annual\", \"facts\": []}',
                 now(), now())",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Recusas: símbolo fora da carteira, lista vazia, campo de fora, sem apply.
    assert!(refused(
        &f,
        "adopt_auto_answers",
        json!({ "apply": false, "symbols": ["BETA3"] })
    )
    .await
    .contains("não está na carteira"));
    for arguments in [
        json!({ "apply": false, "symbols": [] }),
        json!({ "apply": false, "asset_ids": [] }),
        json!({ "symbols": ["FORT3"] }),
    ] {
        assert!(
            !refused(&f, "adopt_auto_answers", arguments.clone())
                .await
                .is_empty(),
            "{arguments}"
        );
    }

    // A prévia: nada se grava.
    let preview = ok(
        &f,
        "adopt_auto_answers",
        json!({ "apply": false, "symbols": ["fort3"] }),
    )
    .await;
    assert_eq!(preview["applied"], false, "{preview}");
    assert_eq!(preview["changed"], false);
    assert_eq!(preview["batch_id"], Value::Null);
    assert_eq!(preview["handed_over"], 1);
    assert_eq!(preview["answers_changed"], 1);
    let item = &preview["assets"][0];
    assert_eq!(item["label"], "FORT3");
    assert_eq!(item["handovers"][0]["question_id"], id.as_str());
    assert_eq!(item["handovers"][0]["from"], false);
    assert_eq!(item["handovers"][0]["to"], true);
    assert!(preview["message"].as_str().unwrap().contains("Prévia"));
    assert_eq!(mine(&f, "FORT3", &id).await, false);

    // Aplicado: a resposta da pessoa sai, num lote com origem mcp.
    let applied = ok(&f, "adopt_auto_answers", json!({ "apply": true })).await;
    assert_eq!(applied["applied"], true, "{applied}");
    assert_eq!(applied["changed"], true);
    let batch = applied["batch_id"].as_str().unwrap().to_owned();
    assert_eq!(mine(&f, "FORT3", &id).await, Value::Null);
    let page = site(&f, "GET", "/api/v1/market/assets/FORT3/answers", None).await;
    let handed: Vec<&Value> = page.body["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["batch_id"] == batch.as_str())
        .collect();
    assert_eq!(handed.len(), 1, "{}", page.text);
    assert_eq!(handed[0]["origin"], "mcp");
    assert_eq!(handed[0]["after"], Value::Null);

    // De novo: nada a passar.
    let again = ok(&f, "adopt_auto_answers", json!({ "apply": true })).await;
    assert_eq!(again["changed"], false);
    assert_eq!(again["handed_over"], 0);
    assert!(again["message"].as_str().unwrap().starts_with("Nada mudou"));

    // O undo_last_batch devolve a resposta da pessoa.
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(mine(&f, "FORT3", &id).await, false);
}
