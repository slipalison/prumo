//! Os objetivos pelo MCP (docs/mcp.md, "Objetivos"): `manage_objective` e
//! `set_objective_strategy` com a regra da tela (as `*_in` das rotas), no
//! histórico e com o "Desfazer" do motor de linhas — que recria o apagado com
//! o mesmo id, a estratégia e os aportes ligados, não passa por cima do que a
//! pessoa fez depois, não se prende à conquista que a tarefa diária marca e
//! segura a mais velha enquanto uma mais nova no mesmo objetivo estiver
//! aberta. Carteiras, papéis e objetivos fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::mcp::*;
use common::*;
use prumo::domain::income::{today_in_brazil, YearMonth};
use prumo::history::IndexCode;
use prumo::store::{BenchmarkAchievement, BenchmarkFields, BenchmarkRule, BenchmarkWindow};
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::{Duration, OffsetDateTime};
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

/// Um GET da tela que deu certo.
async fn read(f: &Fixture, uri: &str) -> Value {
    let reply = site(f, "GET", uri, None).await;
    assert_eq!(reply.status.as_u16(), 200, "{uri}: {}", reply.text);
    reply.body
}

/// Os objetivos da carteira 1 (sem prefixo) ou de "Todas".
async fn objectives(f: &Fixture, all: bool) -> Vec<Value> {
    let uri = if all {
        "/api/v1/portfolios/all/objectives"
    } else {
        "/api/v1/objectives"
    };
    read(f, uri).await["objectives"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Os objetivos de índice da carteira 1.
async fn indexes(f: &Fixture) -> Vec<Value> {
    read(f, "/api/v1/benchmark-objectives").await["objectives"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Um pedido da tela que cria (201). Devolve o corpo.
async fn created(f: &Fixture, uri: &str, body: Value) -> Value {
    let reply = site(f, "POST", uri, Some(body)).await;
    assert_eq!(reply.status.as_u16(), 201, "{uri}: {}", reply.text);
    reply.body
}

/// Um pedido da tela que deu certo (200 ou 204).
async fn done(f: &Fixture, method: &str, uri: &str, body: Option<Value>) -> Value {
    let reply = site(f, method, uri, body).await;
    assert!(reply.status.is_success(), "{method} {uri}: {}", reply.text);
    reply.body
}

/// O objeto sem o que muda de um para outro igual (os ids e a data).
fn same_but_id(value: &Value) -> Value {
    let mut value = value.clone();
    let map = value.as_object_mut().unwrap();
    map.remove("id");
    map.remove("objective_id");
    map.remove("created_at");
    if let Some(strategy) = map.get_mut("strategy").and_then(Value::as_object_mut) {
        strategy.remove("objective_id");
    }
    value
}

fn find<'a>(list: &'a [Value], id: &str) -> &'a Value {
    list.iter()
        .find(|o| o["id"] == id)
        .unwrap_or_else(|| panic!("{id} fora de {list:?}"))
}

/// Um prazo `meses` depois do mês de hoje (`AAAA-MM`).
fn deadline(months: i32) -> String {
    YearMonth::of(today_in_brazil(OffsetDateTime::now_utc()))
        .shift(months)
        .label()
}

/// O id da pessoa da fixture.
async fn person(pool: &sqlx::PgPool) -> Uuid {
    sqlx::query_scalar("select id from users where email = $1")
        .bind(EMAIL)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn objectives_are_created_by_the_assistant_like_the_screen_and_undone() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    let empty = read(&f, "/api/v1/portfolios/all/objectives").await;
    let prazo = deadline(60);
    let body = json!({ "kind": "net_worth", "target": 500000, "monthly_contribution": 2000,
                       "real_return": 4.5, "target_date": prazo });

    // Em "Todas", pelo assistente e pela tela: o mesmo objetivo.
    let mut asked = body.clone();
    asked["action"] = json!("create");
    asked["portfolio"] = json!("Todas");
    let made = ok(&f, "manage_objective", asked).await;
    assert_eq!(made["changed"], true);
    assert_eq!(made["objective"]["name"], "Patrimônio total");
    assert_eq!(made["objective"]["scope"], "all");
    assert_eq!(made["objective"]["status"], "active");
    assert_eq!(made["objective"]["target_date"], prazo.as_str());
    assert!(made["message"]
        .as_str()
        .unwrap()
        .contains("undo_last_batch"));
    let create = change_id(&made);
    let by_screen = created(&f, "/api/v1/portfolios/all/objectives", body.clone()).await;
    let listed = objectives(&f, true).await;
    assert_eq!(listed.len(), 2);
    let mine = find(&listed, made["objective"]["id"].as_str().unwrap());
    let theirs = find(&listed, by_screen["id"].as_str().unwrap());
    assert_eq!(same_but_id(mine), same_but_id(theirs));
    assert!(
        objectives(&f, false).await.is_empty(),
        "Todas não é a carteira"
    );

    // O histórico mostra o depois com o nome, a carteira e os campos.
    let history = changes(&f).await;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0]["action"], "create_objective");
    assert_eq!(history[0]["before"], Value::Null);
    assert_eq!(
        history[0]["after"],
        json!({ "name": "Patrimônio total", "portfolio": "Todas", "kind": "net_worth",
                "target": "500000", "monthly_contribution": "2000", "real_return": "4.5",
                "target_date": prazo })
    );
    assert_eq!(history[0]["can_undo"], true);

    // A volta completa pelo undo_last_batch: a lista de "Todas" como antes.
    let gone = site(
        &f,
        "DELETE",
        &format!(
            "/api/v1/portfolios/all/objectives/{}",
            by_screen["id"].as_str().unwrap()
        ),
        None,
    )
    .await;
    assert_eq!(gone.status.as_u16(), 204, "{}", gone.text);
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(
        undone["message"],
        "Desfeito: o objetivo Patrimônio total saiu."
    );
    assert_eq!(read(&f, "/api/v1/portfolios/all/objectives").await, empty);
    assert_eq!(
        undo_reason(&f, &create).await.as_deref(),
        Some("already_undone")
    );

    // Sem carteira, com uma só: a carteira. A meta de renda é um objetivo
    // como os outros (degraus).
    let income = ok(
        &f,
        "manage_objective",
        json!({ "action": "create", "kind": "monthly_income", "target": "500.004",
                "income_mode": "floor" }),
    )
    .await;
    assert_eq!(income["objective"]["name"], "Renda mensal (todo mês)");
    assert_eq!(income["objective"]["target"], 500.0);
    assert_eq!(income["objective"]["scope"]["name"], "Minha carteira");
    assert_eq!(objectives(&f, false).await.len(), 1);

    // A regra da tela, e nenhum campo fora do esquema.
    for (arguments, says) in [
        (
            json!({ "action": "create", "kind": "class_value", "target": 1000 }),
            "asset_class",
        ),
        (
            json!({ "action": "create", "kind": "net_worth", "asset_class": "br_stocks",
                    "target": 1000 }),
            "asset_class",
        ),
        (
            json!({ "action": "create", "kind": "net_worth", "target": 1000,
                    "income_mode": "floor" }),
            "income_mode",
        ),
        (
            json!({ "action": "create", "kind": "net_worth", "target": 0 }),
            "maior que zero",
        ),
        (
            json!({ "action": "create", "kind": "net_worth", "target": 1000,
                    "target_date": deadline(0) }),
            "prazo",
        ),
        (
            json!({ "action": "create", "kind": "net_worth", "target": 1000, "cpf": "1" }),
            "cpf",
        ),
        (
            json!({ "action": "create", "kind": "net_worth", "target": 1000,
                    "document": "1" }),
            "document",
        ),
        (
            json!({ "action": "create", "kind": "imovel", "target": 1000 }),
            "imovel",
        ),
        (
            json!({ "action": "create", "kind": "net_worth", "target": 1000,
                    "objective": "x" }),
            "objective é para",
        ),
        (json!({ "action": "rename" }), "Argumentos"),
        (json!({ "kind": "net_worth" }), "action"),
    ] {
        let text = refused(&f, "manage_objective", arguments.clone()).await;
        assert!(text.contains(says), "{arguments}: {text}");
    }
    assert_eq!(changes(&f).await.len(), 2, "recusa não grava");

    // Com mais de uma carteira, a pessoa diz onde (Todas inclusive).
    created(&f, "/api/v1/portfolios", json!({ "name": "Reserva" })).await;
    let which = refused(
        &f,
        "manage_objective",
        json!({ "action": "create", "kind": "net_worth", "target": 1000 }),
    )
    .await;
    assert!(
        which.contains("Reserva") && which.contains("Todas"),
        "{which}"
    );
    let reserve = ok(
        &f,
        "manage_objective",
        json!({ "action": "create", "kind": "class_value", "asset_class": "fixed_income",
                "target": 20000, "portfolio": "reserva" }),
    )
    .await;
    assert_eq!(reserve["objective"]["name"], "Valor em Renda Fixa");
    assert_eq!(reserve["objective"]["scope"]["name"], "Reserva");
    let history = changes(&f).await;
    assert_eq!(history[0]["portfolio"]["name"], "Reserva", "{}", history[0]);

    // O de "Todas" se apaga pelo nome, sem dizer onde: a busca passa por lá.
    ok(
        &f,
        "manage_objective",
        json!({ "action": "create", "kind": "net_worth", "target": 1000,
                "portfolio": "Todas" }),
    )
    .await;
    let gone = ok(
        &f,
        "manage_objective",
        json!({ "action": "delete", "objective": "patrimônio total" }),
    )
    .await;
    assert_eq!(gone["objective"]["scope"], "all");
    assert!(objectives(&f, true).await.is_empty());
    assert_eq!(changes(&f).await[0]["before"]["portfolio"], "Todas");
}

#[tokio::test]
async fn updates_and_deletes_undo_even_after_the_achievement() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let made = ok(
        &f,
        "manage_objective",
        json!({ "action": "create", "kind": "monthly_income", "target": 500 }),
    )
    .await;
    let id = made["objective"]["id"].as_str().unwrap().to_owned();
    let before = read(&f, "/api/v1/objectives").await;

    // Pelo nome do app: só os campos que mudam, com o nome sempre.
    let changed = ok(
        &f,
        "manage_objective",
        json!({ "action": "update", "objective": "renda mensal (média)", "target": 800,
                "income_mode": "floor", "target_date": null }),
    )
    .await;
    assert_eq!(changed["changed"], true);
    assert_eq!(changed["objective"]["name"], "Renda mensal (todo mês)");
    assert_eq!(changed["objective"]["target"], 800.0);
    let update = change_id(&changed);
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "update_objective");
    assert_eq!(
        history[0]["before"],
        json!({ "name": "Renda mensal (média)", "target": "500", "income_mode": null })
    );
    assert_eq!(
        history[0]["after"],
        json!({ "name": "Renda mensal (todo mês)", "target": "800", "income_mode": "floor" })
    );
    assert_eq!(changed["before"], history[0]["before"]);

    // O mesmo pedido de novo: nada muda, nada se grava.
    let same = ok(
        &f,
        "manage_objective",
        json!({ "action": "update", "objective": id, "target": 800, "income_mode": "floor" }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert_eq!(same["change_id"], Value::Null);
    assert!(same["message"].as_str().unwrap().starts_with("Nada mudou"));
    assert_eq!(changes(&f).await.len(), 2);

    // A tarefa diária marca a conquista depois da mudança: não segura o
    // desfazer, que volta o objetivo como era (sem a marca).
    let user = person(&pool).await;
    assert!(db
        .store
        .achieve_objective(user, id.parse().unwrap(), OffsetDateTime::now_utc())
        .await
        .unwrap());
    assert_eq!(changes(&f).await[0]["can_undo"], true);
    assert_eq!(undo_reason(&f, &update).await, None);
    assert_eq!(read(&f, "/api/v1/objectives").await, before);

    // A pessoa muda depois pela tela: mudou depois, e nada muda.
    let later = ok(
        &f,
        "manage_objective",
        json!({ "action": "update", "objective": id, "target": 900 }),
    )
    .await;
    let later = change_id(&later);
    done(
        &f,
        "PATCH",
        &format!("/api/v1/objectives/{id}"),
        Some(json!({ "target": 950 })),
    )
    .await;
    assert_eq!(changes(&f).await[0]["blocked"], "changed_later");
    assert_eq!(
        undo_reason(&f, &later).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(find(&objectives(&f, false).await, &id)["target"], 950.0);

    // Duas no mesmo objetivo: a mais velha espera a mais nova.
    let first = change_id(
        &ok(
            &f,
            "manage_objective",
            json!({ "action": "update", "objective": id, "target": 1000 }),
        )
        .await,
    );
    let second = change_id(
        &ok(
            &f,
            "manage_objective",
            json!({ "action": "update", "objective": id, "scenario_spread": 3 }),
        )
        .await,
    );
    assert_eq!(
        undo_reason(&f, &first).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(undo_reason(&f, &second).await, None);
    assert_eq!(undo_reason(&f, &first).await, None);
    assert_eq!(find(&objectives(&f, false).await, &id)["target"], 950.0);

    // Apagar pelo id e voltar com o mesmo id e a mesma data.
    let kept = read(&f, "/api/v1/objectives").await;
    let deleted = ok(
        &f,
        "manage_objective",
        json!({ "action": "delete", "objective": id }),
    )
    .await;
    assert_eq!(deleted["changed"], true);
    assert_eq!(deleted["objective"]["name"], "Renda mensal (média)");
    assert!(objectives(&f, false).await.is_empty());
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "delete_objective");
    assert_eq!(history[0]["after"], Value::Null);
    assert_eq!(history[0]["before"]["name"], "Renda mensal (média)");
    assert_eq!(history[0]["before"]["target"], "950");
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(
        undone["message"],
        "Desfeito: o objetivo Renda mensal (média) voltou, com a estratégia e os aportes \
         ligados a ele."
    );
    assert_eq!(read(&f, "/api/v1/objectives").await, kept);

    // Os pedidos que não servem.
    for (arguments, says) in [
        (
            json!({ "action": "update", "objective": id }),
            "Nada a mudar",
        ),
        (
            json!({ "action": "update", "target": 1 }),
            "Diga o objetivo",
        ),
        (
            json!({ "action": "update", "objective": id, "kind": "net_worth" }),
            "kind",
        ),
        (
            json!({ "action": "update", "objective": id, "rule": "spread" }),
            "rule",
        ),
        (
            json!({ "action": "update", "objective": id, "cpf": "1" }),
            "cpf",
        ),
        (
            json!({ "action": "delete", "objective": id, "target": 1 }),
            "só objective",
        ),
        (
            json!({ "action": "delete", "objective": "Patrimônio total" }),
            "não encontrado",
        ),
        (
            json!({ "action": "delete", "objective": Uuid::new_v4() }),
            "não encontrado",
        ),
        (
            json!({ "action": "delete", "objective": id, "portfolio": "Todas" }),
            "não encontrado",
        ),
        (
            json!({ "action": "delete", "objective": id, "portfolio": "Outra" }),
            "Outra",
        ),
    ] {
        let text = refused(&f, "manage_objective", arguments.clone()).await;
        assert!(text.contains(says), "{arguments}: {text}");
    }
}

/// Um papel na carteira 1, pela tela. Devolve o id.
async fn holding(f: &Fixture) -> String {
    add_by_app(
        f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 10 }),
    )
    .await
}

/// Um aporte de 50 em FORT3 ligado ao objetivo, pela tela.
async fn linked_contribution(f: &Fixture, asset: &str, objective: &str) -> String {
    let recorded = created(
        f,
        "/api/v1/contributions",
        json!({ "amount": 50, "items": [{ "asset_id": asset, "quantity": 5, "unit_price": 10 }],
                "strategy": { "kind": "balanced", "objective_id": objective } }),
    )
    .await;
    recorded["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn deleting_an_objective_takes_the_strategy_and_the_link_and_the_undo_brings_all_back() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    let asset = holding(&f).await;
    let objective = created(
        &f,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 1000000 }),
    )
    .await;
    let id = objective["id"].as_str().unwrap().to_owned();
    done(
        &f,
        "PUT",
        &format!("/api/v1/objectives/{id}/strategy"),
        Some(json!({ "kind": "directed", "classes": [{ "asset_class": "br_stocks", "share": 100 }] })),
    )
    .await;
    let contribution = linked_contribution(&f, &asset, &id).await;
    let listed = read(&f, "/api/v1/objectives").await;
    let contributions = read(&f, "/api/v1/contributions").await;
    assert_eq!(contributions[0]["strategy"]["objective_id"], id.as_str());

    let deleted = ok(
        &f,
        "manage_objective",
        json!({ "action": "delete", "objective": "Patrimônio total" }),
    )
    .await;
    let message = deleted["message"].as_str().unwrap();
    assert!(
        message.contains("a estratégia escolhida saiu junto"),
        "{message}"
    );
    assert!(message.contains("1 aporte ficou sem objetivo"), "{message}");
    assert!(objectives(&f, false).await.is_empty());
    let unlinked = read(&f, "/api/v1/contributions").await;
    assert_eq!(unlinked[0]["id"], contribution.as_str());
    assert_eq!(unlinked[0]["strategy"]["objective_id"], Value::Null);
    let history = changes(&f).await;
    assert_eq!(
        history[0]["before"],
        json!({ "name": "Patrimônio total", "portfolio": "Minha carteira",
                "kind": "net_worth", "target": "1000000" })
    );

    // O Desfazer da tela devolve os três: o objetivo, a estratégia e o aporte.
    assert_eq!(undo_reason(&f, &change_id(&deleted)).await, None);
    assert_eq!(read(&f, "/api/v1/objectives").await, listed);
    assert_eq!(read(&f, "/api/v1/contributions").await, contributions);
}

#[tokio::test]
async fn an_objective_created_with_a_linked_contribution_or_a_strategy_has_records() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    let asset = holding(&f).await;

    let made = ok(
        &f,
        "manage_objective",
        json!({ "action": "create", "kind": "net_worth", "target": 300000 }),
    )
    .await;
    let id = made["objective"]["id"].as_str().unwrap().to_owned();
    linked_contribution(&f, &asset, &id).await;
    assert_eq!(changes(&f).await[0]["blocked"], "has_records");
    assert_eq!(
        undo_reason(&f, &change_id(&made)).await.as_deref(),
        Some("has_records")
    );
    let passed = ok(&f, "undo_last_batch", json!({})).await;
    assert!(
        passed["message"]
            .as_str()
            .unwrap()
            .contains("estratégia escolhida ou aporte ligado"),
        "{passed}"
    );
    assert_eq!(objectives(&f, false).await.len(), 1);

    // A estratégia escolhida pela tela também segura.
    let other = ok(
        &f,
        "manage_objective",
        json!({ "action": "create", "kind": "class_value", "asset_class": "br_stocks",
                "target": 50000 }),
    )
    .await;
    let other_id = other["objective"]["id"].as_str().unwrap();
    done(
        &f,
        "PUT",
        &format!("/api/v1/objectives/{other_id}/strategy"),
        Some(json!({ "kind": "balanced" })),
    )
    .await;
    assert_eq!(
        undo_reason(&f, &change_id(&other)).await.as_deref(),
        Some("has_records")
    );
}

#[tokio::test]
async fn strategies_are_chosen_and_removed_by_the_assistant_and_undone() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    let id = created(
        &f,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 1000000 }),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let twin = created(
        &f,
        "/api/v1/objectives",
        json!({ "kind": "class_value", "asset_class": "br_reits", "target": 1000000 }),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let before = read(&f, "/api/v1/objectives").await;
    let directed = json!({ "kind": "directed",
                           "classes": [{ "asset_class": "br_reits", "share": 100 }] });

    // Escolher: o mesmo que a tela grava.
    let chosen = ok(
        &f,
        "set_objective_strategy",
        json!({ "objective": "Patrimônio total", "strategy": directed }),
    )
    .await;
    assert_eq!(chosen["changed"], true);
    assert_eq!(chosen["strategy"]["kind"], "directed");
    assert_eq!(chosen["objective"]["name"], "Patrimônio total");
    assert!(chosen["strategy"]["name"].as_str().unwrap().len() > 3);
    let choose = change_id(&chosen);
    done(
        &f,
        "PUT",
        &format!("/api/v1/objectives/{twin}/strategy"),
        Some(directed.clone()),
    )
    .await;
    let listed = objectives(&f, false).await;
    assert_eq!(
        same_but_id(&find(&listed, &id)["strategy"]),
        same_but_id(&find(&listed, &twin)["strategy"])
    );
    done(
        &f,
        "DELETE",
        &format!("/api/v1/objectives/{twin}/strategy"),
        None,
    )
    .await;
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "set_objective_strategy");
    assert_eq!(history[0]["before"], Value::Null);
    assert_eq!(history[0]["after"]["objective"], "Patrimônio total");
    assert_eq!(history[0]["after"]["kind"], "directed");
    assert_eq!(
        history[0]["after"]["params"]["classes"][0]["asset_class"],
        "br_reits"
    );

    // A mesma escolha de novo: nada muda.
    let same = ok(
        &f,
        "set_objective_strategy",
        json!({ "objective": id, "portfolio": "Minha carteira", "strategy": directed }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert_eq!(changes(&f).await.len(), 1);

    // A volta completa pelo undo_last_batch.
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(
        undone["message"],
        "Desfeito: a estratégia do objetivo Patrimônio total voltou à de antes."
    );
    assert_eq!(read(&f, "/api/v1/objectives").await, before);
    assert_eq!(
        undo_reason(&f, &choose).await.as_deref(),
        Some("already_undone")
    );

    // Tirar, e o Desfazer da tela devolve.
    done(
        &f,
        "PUT",
        &format!("/api/v1/objectives/{id}/strategy"),
        Some(json!({ "kind": "balanced" })),
    )
    .await;
    let with = read(&f, "/api/v1/objectives").await;
    let removed = ok(
        &f,
        "set_objective_strategy",
        json!({ "objective": id, "strategy": "none" }),
    )
    .await;
    assert_eq!(removed["changed"], true);
    assert_eq!(removed["strategy"], Value::Null);
    assert_eq!(removed["before"]["kind"], "balanced");
    assert_eq!(removed["after"], Value::Null);
    assert_eq!(
        find(&objectives(&f, false).await, &id)["strategy"],
        Value::Null
    );
    let none = ok(
        &f,
        "set_objective_strategy",
        json!({ "objective": id, "strategy": "none" }),
    )
    .await;
    assert_eq!(none["changed"], false, "sem estratégia, nada a tirar");
    assert_eq!(undo_reason(&f, &change_id(&removed)).await, None);
    assert_eq!(read(&f, "/api/v1/objectives").await, with);

    // Trocada depois pela tela: mudou depois.
    let mine = change_id(
        &ok(
            &f,
            "set_objective_strategy",
            json!({ "objective": id, "strategy": directed }),
        )
        .await,
    );
    done(
        &f,
        "PUT",
        &format!("/api/v1/objectives/{id}/strategy"),
        Some(json!({ "kind": "balanced" })),
    )
    .await;
    assert_eq!(
        undo_reason(&f, &mine).await.as_deref(),
        Some("changed_later")
    );

    // Duas no mesmo objetivo: a escolha espera o "tirar" ser desfeito, e a
    // estratégia e o objetivo se seguram.
    let pick = change_id(
        &ok(
            &f,
            "set_objective_strategy",
            json!({ "objective": id, "strategy": directed }),
        )
        .await,
    );
    let drop = change_id(
        &ok(
            &f,
            "set_objective_strategy",
            json!({ "objective": id, "strategy": "none" }),
        )
        .await,
    );
    assert_eq!(
        undo_reason(&f, &pick).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(undo_reason(&f, &drop).await, None);
    assert_eq!(undo_reason(&f, &pick).await, None);
    assert_eq!(
        find(&objectives(&f, false).await, &id)["strategy"]["kind"],
        "balanced"
    );

    // O objetivo que saiu pela tela: a estratégia de antes não tem onde voltar.
    let last = change_id(
        &ok(
            &f,
            "set_objective_strategy",
            json!({ "objective": twin, "strategy": directed }),
        )
        .await,
    );
    let cleared = change_id(
        &ok(
            &f,
            "set_objective_strategy",
            json!({ "objective": twin, "strategy": "none" }),
        )
        .await,
    );
    done(&f, "DELETE", &format!("/api/v1/objectives/{twin}"), None).await;
    assert_eq!(
        undo_reason(&f, &cleared).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(
        undo_reason(&f, &last).await.as_deref(),
        Some("changed_later")
    );

    // O objetivo e a estratégia dele são o mesmo alvo: a mudança do objetivo
    // espera a escolha feita depois ser desfeita.
    let target = change_id(
        &ok(
            &f,
            "manage_objective",
            json!({ "action": "update", "objective": id, "target": 2000000 }),
        )
        .await,
    );
    let then = change_id(
        &ok(
            &f,
            "set_objective_strategy",
            json!({ "objective": id, "strategy": directed }),
        )
        .await,
    );
    assert_eq!(
        undo_reason(&f, &target).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(undo_reason(&f, &then).await, None);
    assert_eq!(undo_reason(&f, &target).await, None);
    assert_eq!(find(&objectives(&f, false).await, &id)["target"], 1000000.0);

    // Os pedidos que não servem: "Todas", o de índice, a regra da tela, campo
    // fora do esquema.
    created(
        &f,
        "/api/v1/portfolios/all/objectives",
        json!({ "kind": "monthly_income", "target": 700 }),
    )
    .await;
    created(
        &f,
        "/api/v1/benchmark-objectives",
        json!({ "index_code": "ifix", "rule": "spread", "value": 0, "main_window": "24m" }),
    )
    .await;
    for (arguments, says) in [
        (
            json!({ "objective": "Renda mensal (média)", "portfolio": "Todas",
                    "strategy": "none" }),
            "\"Todas\"",
        ),
        (
            json!({ "objective": "Ganhar do IFIX", "strategy": "none" }),
            "índice",
        ),
        (
            json!({ "objective": id, "strategy": { "kind": "directed" } }),
            "classe",
        ),
        (
            json!({ "objective": id, "strategy": { "kind": "directed",
                    "classes": [{ "asset_class": "br_reits", "share": 90 }] } }),
            "100",
        ),
        (json!({ "objective": id, "strategy": 7 }), "none"),
        (
            json!({ "objective": id, "strategy": "none", "cpf": "1" }),
            "cpf",
        ),
        (
            json!({ "objective": id, "strategy": { "kind": "balanced", "document": "1" } }),
            "document",
        ),
        (
            json!({ "objective": " ", "strategy": "none" }),
            "Diga o objetivo",
        ),
    ] {
        let text = refused(&f, "set_objective_strategy", arguments.clone()).await;
        assert!(text.contains(says), "{arguments}: {text}");
    }
}

#[tokio::test]
async fn index_objectives_are_created_updated_and_deleted_with_undo() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    let empty = read(&f, "/api/v1/benchmark-objectives").await;
    let body = json!({ "index_code": "cdi", "rule": "percent_of", "value": 110,
                       "main_window": "12m" });

    let mut asked = body.clone();
    asked["action"] = json!("create");
    asked["kind"] = json!("benchmark");
    let made = ok(&f, "manage_objective", asked).await;
    assert_eq!(made["objective"]["name"], "Ganhar de 110% do CDI");
    assert_eq!(made["objective"]["kind"], "benchmark");
    assert_eq!(made["objective"]["status"], "active");
    let id = made["objective"]["id"].as_str().unwrap().to_owned();
    let create = change_id(&made);
    let by_screen = created(&f, "/api/v1/benchmark-objectives", body).await;
    let listed = indexes(&f).await;
    assert_eq!(
        same_but_id(find(&listed, &id)),
        same_but_id(find(&listed, by_screen["id"].as_str().unwrap()))
    );
    done(
        &f,
        "DELETE",
        &format!(
            "/api/v1/benchmark-objectives/{}",
            by_screen["id"].as_str().unwrap()
        ),
        None,
    )
    .await;
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "create_objective");
    assert_eq!(
        history[0]["after"],
        json!({ "name": "Ganhar de 110% do CDI", "portfolio": "Minha carteira",
                "kind": "benchmark", "index_code": "cdi", "rule": "percent_of",
                "value": "110", "main_window": "12m" })
    );
    let before = read(&f, "/api/v1/benchmark-objectives").await;

    // Mudar pelo nome: só o que muda, com o nome; o mesmo de novo, nada.
    let changed = ok(
        &f,
        "manage_objective",
        json!({ "action": "update", "objective": "ganhar de 110% do cdi", "value": 120 }),
    )
    .await;
    assert_eq!(changed["objective"]["name"], "Ganhar de 120% do CDI");
    let update = change_id(&changed);
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "update_objective");
    assert_eq!(
        history[0]["before"],
        json!({ "name": "Ganhar de 110% do CDI", "value": "110" })
    );
    assert_eq!(
        history[0]["after"],
        json!({ "name": "Ganhar de 120% do CDI", "value": "120" })
    );
    let same = ok(
        &f,
        "manage_objective",
        json!({ "action": "update", "objective": id, "value": 120, "main_window": "12m" }),
    )
    .await;
    assert_eq!(same["changed"], false);

    // A conquista que a tarefa diária grava depois não segura o desfazer.
    let today = today_in_brazil(OffsetDateTime::now_utc());
    let achievement = BenchmarkAchievement {
        at: OffsetDateTime::now_utc(),
        goal: BenchmarkFields {
            index: IndexCode::Cdi,
            rule: BenchmarkRule::PercentOf,
            value: dec!(120),
            main_window: BenchmarkWindow::Months12,
        },
        from: today - Duration::days(365),
        to: today,
        portfolio_return: dec!(0.15),
        target_return: dec!(0.12),
    };
    assert!(db
        .store
        .achieve_benchmark_objective(id.parse().unwrap(), achievement)
        .await
        .unwrap());
    assert_eq!(indexes(&f).await[0]["status"], "achieved");
    assert_eq!(changes(&f).await[0]["can_undo"], true);
    assert_eq!(undo_reason(&f, &update).await, None);
    assert_eq!(read(&f, "/api/v1/benchmark-objectives").await, before);

    // A pessoa muda pela tela depois: mudou depois.
    let later = change_id(
        &ok(
            &f,
            "manage_objective",
            json!({ "action": "update", "objective": "benchmark", "rule": "spread",
                    "value": 2 }),
        )
        .await,
    );
    done(
        &f,
        "PATCH",
        &format!("/api/v1/benchmark-objectives/{id}"),
        Some(json!({ "value": 3 })),
    )
    .await;
    assert_eq!(
        undo_reason(&f, &later).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(
        undo_reason(&f, &create).await.as_deref(),
        Some("changed_later"),
        "a mais nova no mesmo objetivo segura a criação"
    );

    // Apagar e voltar com o mesmo id.
    let kept = read(&f, "/api/v1/benchmark-objectives").await;
    let deleted = ok(
        &f,
        "manage_objective",
        json!({ "action": "delete", "objective": "Ganhar do CDI + 3% ao ano" }),
    )
    .await;
    assert_eq!(deleted["objective"]["id"], id.as_str());
    assert!(indexes(&f).await.is_empty());
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "delete_objective");
    assert_eq!(history[0]["before"]["kind"], "benchmark");
    assert_eq!(history[0]["after"], Value::Null);
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(read(&f, "/api/v1/benchmark-objectives").await, kept);

    // A regra da tela no de índice, e nenhum campo fora dele.
    for (arguments, says) in [
        (
            json!({ "action": "create", "kind": "benchmark", "index_code": "ibov",
                    "rule": "percent_of", "value": 100, "main_window": "12m" }),
            "CDI",
        ),
        (
            json!({ "action": "create", "kind": "benchmark", "index_code": "selic",
                    "rule": "spread", "value": 1, "main_window": "12m" }),
            "index_code",
        ),
        (
            json!({ "action": "create", "kind": "benchmark", "index_code": "cdi",
                    "rule": "spread", "value": 1, "main_window": "12m", "target": 1 }),
            "target",
        ),
        (
            json!({ "action": "update", "objective": id, "target": 1 }),
            "target",
        ),
        (
            json!({ "action": "update", "objective": id, "value": 90 }),
            "-50 a 50",
        ),
    ] {
        let text = refused(&f, "manage_objective", arguments.clone()).await;
        assert!(text.contains(says), "{arguments}: {text}");
    }

    // Dois de índice com o mesmo nome: a pessoa diz qual.
    created(
        &f,
        "/api/v1/benchmark-objectives",
        json!({ "index_code": "cdi", "rule": "spread", "value": 3, "main_window": "24m" }),
    )
    .await;
    let which = refused(
        &f,
        "manage_objective",
        json!({ "action": "delete", "objective": "Ganhar do CDI + 3% ao ano" }),
    )
    .await;
    assert!(which.contains("Mais de um"), "{which}");
    let unknown = refused(
        &f,
        "manage_objective",
        json!({ "action": "delete", "objective": "Ganhar do Ouro" }),
    )
    .await;
    assert!(unknown.contains("Os de índice em andamento"), "{unknown}");
    let _ = empty;
}
