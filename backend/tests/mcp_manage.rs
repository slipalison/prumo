//! A gestão da carteira pelo MCP (docs/mcp.md, "Ferramentas" e "Desfazer"):
//! criar e editar carteira, metas por classe, caixa, lançamentos, o aporte
//! registrado e a transferência entre carteiras. Cada escrita com a regra da
//! tela, no histórico e com o "Desfazer" — que não passa por cima do que a
//! pessoa fez depois, nem de um lançamento posterior que depende do desfeito.
//! Carteiras e papéis fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::mcp::*;
use common::*;
use prumo::domain::portfolio::{PortfolioId, Scope};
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

/// O id da carteira pelo nome.
async fn portfolio_id(f: &Fixture, name: &str) -> String {
    let list = site(f, "GET", "/api/v1/portfolios", None).await;
    find(&list.body["portfolios"], "name", name)["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// O nome das carteiras da pessoa, arquivadas inclusive.
async fn portfolio_names(f: &Fixture) -> Vec<String> {
    let list = site(f, "GET", "/api/v1/portfolios", None).await;
    list.body["portfolios"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn portfolios_are_created_edited_and_undone_by_the_assistant() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;

    let created = ok(&f, "create_portfolio", json!({ "name": "Reserva" })).await;
    assert_eq!(created["portfolio"]["name"], "Reserva");
    assert_eq!(created["portfolio"]["taxpayer"]["name"], "Eu");
    assert_eq!(created["changed"], true);
    let create = change_id(&created);
    // A regra da tela: nome repetido, nome vazio, titular que não existe.
    assert!(
        refused(&f, "create_portfolio", json!({ "name": "Reserva" }))
            .await
            .contains("recusou")
    );
    assert!(!refused(&f, "create_portfolio", json!({ "name": "  " }))
        .await
        .is_empty());
    assert!(refused(
        &f,
        "create_portfolio",
        json!({ "name": "Da Ana", "taxpayer": "Bia" })
    )
    .await
    .contains("Titular"));
    let outside = ok(
        &f,
        "create_portfolio",
        json!({ "name": "Fora", "taxpayer": "none" }),
    )
    .await;
    assert_eq!(outside["portfolio"]["taxpayer"], Value::Null);

    // Editar: renomear e arquivar numa chamada; o antes e o depois só dos
    // campos trocados.
    let edited = ok(
        &f,
        "update_portfolio",
        json!({ "portfolio": "reserva", "name": "Reserva 2", "archived": true }),
    )
    .await;
    assert_eq!(edited["changed"], true);
    assert_eq!(
        edited["before"],
        json!({ "name": "Reserva", "archived": false })
    );
    assert_eq!(
        edited["after"],
        json!({ "name": "Reserva 2", "archived": true })
    );
    let update = change_id(&edited);
    let same = ok(
        &f,
        "update_portfolio",
        json!({ "portfolio": "Reserva 2", "archived": true }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert_eq!(same["change_id"], Value::Null);
    assert!(refused(
        &f,
        "update_portfolio",
        json!({ "portfolio": "Minha carteira", "archived": true })
    )
    .await
    .contains("recusou"));
    assert!(refused(
        &f,
        "update_portfolio",
        json!({ "portfolio": "Nenhuma", "name": "X" })
    )
    .await
    .contains("não encontrada"));
    assert!(
        refused(&f, "update_portfolio", json!({ "portfolio": "Fora" }))
            .await
            .contains("Nada a mudar")
    );

    // A criação tem uma edição mais nova na mesma carteira: não desfaz.
    assert_eq!(
        undo_reason(&f, &create).await.as_deref(),
        Some("changed_later")
    );
    // O assistente desfaz a mais nova (a edição), depois a criação de "Fora".
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["change"]["action"], "update_portfolio");
    assert!(portfolio_names(&f).await.contains(&"Reserva".to_owned()));
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["change"]["action"], "create_portfolio");
    assert!(undone["message"].as_str().unwrap().contains("Fora"));
    assert_eq!(
        undo_reason(&f, &update).await.as_deref(),
        Some("already_undone")
    );
    // Agora a criação sai: a carteira estava vazia e como foi criada.
    assert_eq!(undo_reason(&f, &create).await, None);
    assert_eq!(portfolio_names(&f).await, vec!["Minha carteira".to_owned()]);
    let history = changes(&f).await;
    let gone = history.iter().find(|c| c["id"] == create.as_str()).unwrap();
    assert_eq!(gone["portfolio"], Value::Null);
    assert_eq!(gone["after"]["name"], "Reserva");
    assert_eq!(gone["market"], Value::Null);

    // Com um ativo dentro, a carteira criada fica: tem registro da pessoa.
    let renda = ok(&f, "create_portfolio", json!({ "name": "Renda" })).await;
    let renda_id = renda["portfolio"]["id"].as_str().unwrap().to_owned();
    let added = site(
        &f,
        "POST",
        &format!("/api/v1/portfolios/{renda_id}/assets"),
        Some(json!({ "asset_class": "br_stocks", "symbol": "FORT3" })),
    )
    .await;
    assert_eq!(added.status.as_u16(), 201, "{}", added.text);
    assert_eq!(
        undo_reason(&f, &change_id(&renda)).await.as_deref(),
        Some("has_records")
    );
    // Renomeada pela pessoa depois: também fica.
    let extra = ok(&f, "create_portfolio", json!({ "name": "Extra" })).await;
    let extra_id = extra["portfolio"]["id"].as_str().unwrap().to_owned();
    let renamed = site(
        &f,
        "PATCH",
        &format!("/api/v1/portfolios/{extra_id}"),
        Some(json!({ "name": "Extra da pessoa" })),
    )
    .await;
    assert_eq!(renamed.status.as_u16(), 200, "{}", renamed.text);
    assert_eq!(
        undo_reason(&f, &change_id(&extra)).await.as_deref(),
        Some("changed_later")
    );
}

#[tokio::test]
async fn class_targets_and_cash_by_the_assistant() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;

    let set = ok(
        &f,
        "set_class_targets",
        json!({ "targets": { "br_stocks": 60, "fixed_income": 40 } }),
    )
    .await;
    assert_eq!(set["changed"], true);
    assert_eq!(set["after"]["br_stocks"], 60.0);
    let first = change_id(&set);
    // A regra da tela: soma 100, de 0 a 100, classe conhecida.
    assert!(refused(
        &f,
        "set_class_targets",
        json!({ "targets": { "br_stocks": 60, "fixed_income": 30 } })
    )
    .await
    .contains("90"));
    assert!(refused(
        &f,
        "set_class_targets",
        json!({ "targets": { "br_stocks": 120 } })
    )
    .await
    .contains("entre 0 e 100"));
    assert!(refused(
        &f,
        "set_class_targets",
        json!({ "targets": { "gold": 100 } })
    )
    .await
    .contains("Classe desconhecida"));
    let same = ok(
        &f,
        "set_class_targets",
        json!({ "targets": { "br_stocks": 60, "fixed_income": 40 } }),
    )
    .await;
    assert_eq!(same["changed"], false);

    // A pessoa troca as metas pela tela: o desfazer do assistente pula.
    let by_app = site(
        &f,
        "PUT",
        "/api/v1/goals",
        Some(json!({ "targets": { "fixed_income": 100 } })),
    )
    .await;
    assert_eq!(by_app.status.as_u16(), 200, "{}", by_app.text);
    assert_eq!(
        undo_reason(&f, &first).await.as_deref(),
        Some("changed_later")
    );
    let again = ok(
        &f,
        "set_class_targets",
        json!({ "targets": { "br_reits": 50, "fixed_income": 50 } }),
    )
    .await;
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["change"]["action"], "set_class_targets");
    assert_eq!(undone["change"]["id"], change_id(&again).as_str());
    // Voltou às de antes (as da pessoa): mandar as mesmas não muda nada.
    let back = ok(
        &f,
        "set_class_targets",
        json!({ "targets": { "fixed_income": 100 } }),
    )
    .await;
    assert_eq!(back["changed"], false, "{back}");

    // Com duas carteiras, a escrita pede a carteira.
    create_portfolio_by_app(&f, "Reserva").await;
    assert!(refused(
        &f,
        "set_class_targets",
        json!({ "targets": { "fixed_income": 100 } })
    )
    .await
    .contains("mais de uma carteira"));

    // O caixa: calculado, sem lançamento próprio.
    let cash = ok(&f, "get_cash", json!({ "portfolio": "Minha carteira" })).await;
    assert_eq!(cash["balance"], 0.0);
    assert_eq!(cash["portfolio"]["name"], "Minha carteira");
    assert!(cash["how"].as_str().unwrap().contains("Calculado"));
    assert!(refused(&f, "get_cash", json!({ "portfolio": "Nenhuma" }))
        .await
        .contains("não encontrada"));
}

async fn create_portfolio_by_app(f: &Fixture, name: &str) -> String {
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

#[tokio::test]
async fn transactions_by_the_assistant_and_their_undo() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    add_by_app(&f, json!({ "asset_class": "br_stocks", "symbol": "FORT3" })).await;

    let buy = ok(
        &f,
        "add_transaction",
        json!({ "symbol": "fort3", "kind": "buy", "quantity": 10, "unit_price": 20,
                "trade_date": day(-10) }),
    )
    .await;
    assert_eq!(buy["position"]["quantity"], 10.0);
    assert_eq!(buy["position"]["average_price"], 20.0);
    let buy_id = buy["transaction"]["id"].as_str().unwrap().to_owned();
    let add = change_id(&buy);
    // A regra do formulário: venda que passa da posição, data no futuro,
    // compra sem preço, transferência pela ferramenta dela, ativo fora.
    assert!(refused(
        &f,
        "add_transaction",
        json!({ "symbol": "FORT3", "kind": "sell", "quantity": 15, "unit_price": 20,
                "trade_date": day(-1) })
    )
    .await
    .contains("passa da posicao"));
    assert!(refused(
        &f,
        "add_transaction",
        json!({ "symbol": "FORT3", "kind": "buy", "quantity": 1, "unit_price": 20,
                "trade_date": day(2) })
    )
    .await
    .contains("futuro"));
    assert!(refused(
        &f,
        "add_transaction",
        json!({ "symbol": "FORT3", "kind": "buy", "quantity": 1 })
    )
    .await
    .contains("preco"));
    assert!(refused(
        &f,
        "add_transaction",
        json!({ "symbol": "FORT3", "kind": "transfer_out", "quantity": 1 })
    )
    .await
    .contains("transfer_position"));
    assert!(refused(
        &f,
        "add_transaction",
        json!({ "symbol": "QBTC11", "kind": "buy", "quantity": 1, "unit_price": 10 })
    )
    .await
    .contains("add_to_portfolio"));

    let listed = ok(&f, "list_transactions", json!({ "symbol": "FORT3" })).await;
    assert_eq!(listed["total"], 1);
    assert_eq!(listed["transactions"][0]["id"], buy_id.as_str());
    assert!(refused(&f, "list_transactions", json!({ "limit": 500 }))
        .await
        .contains("limit"));

    // Editar: só o que veio; igual não registra.
    let edited = ok(
        &f,
        "update_transaction",
        json!({ "transaction_id": buy_id, "quantity": 12 }),
    )
    .await;
    assert_eq!(edited["changed"], true);
    assert_eq!(edited["before"]["quantity"], 10.0);
    assert_eq!(edited["position"]["quantity"], 12.0);
    let update = change_id(&edited);
    let same = ok(
        &f,
        "update_transaction",
        json!({ "transaction_id": buy_id, "quantity": 12 }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert!(refused(
        &f,
        "update_transaction",
        json!({ "transaction_id": uuid::Uuid::new_v4() , "quantity": 1 })
    )
    .await
    .contains("não encontrado"));

    // Uma venda de 11 depende da edição (12): voltar a 10 não cabe.
    let sell = ok(
        &f,
        "add_transaction",
        json!({ "symbol": "FORT3", "kind": "sell", "quantity": 11, "unit_price": 25,
                "trade_date": day(-5) }),
    )
    .await;
    let sell_id = sell["transaction"]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        undo_reason(&f, &update).await.as_deref(),
        Some("has_records")
    );

    // Apagar a venda e desfazer: ela volta igual, com o mesmo id.
    let deleted = ok(
        &f,
        "delete_transaction",
        json!({ "transaction_id": sell_id }),
    )
    .await;
    assert_eq!(deleted["deleted"]["kind"], "sell");
    let delete = change_id(&deleted);
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["change"]["action"], "delete_transaction");
    let listed = ok(
        &f,
        "list_transactions",
        json!({ "symbol": "FORT3", "direction": "asc" }),
    )
    .await;
    assert_eq!(listed["total"], 2);
    assert_eq!(listed["transactions"][0]["id"], buy_id.as_str());
    assert_eq!(listed["transactions"][1]["id"], sell_id.as_str());
    assert_eq!(
        undo_reason(&f, &delete).await.as_deref(),
        Some("already_undone")
    );

    // A pessoa edita a compra pela tela: o lançamento do assistente mudou
    // depois (a edição dele também).
    let by_app = site(
        &f,
        "PATCH",
        &format!("/api/v1/transactions/{buy_id}"),
        Some(json!({ "quantity": 13 })),
    )
    .await;
    assert_eq!(by_app.status.as_u16(), 200, "{}", by_app.text);
    assert_eq!(
        undo_reason(&f, &add).await.as_deref(),
        Some("changed_later")
    );
    // A venda do assistente se desfaz: nada depende dela.
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["change"]["action"], "add_transaction");
    assert_eq!(undone["change"]["id"], change_id(&sell).as_str());
    let listed = ok(&f, "list_transactions", json!({})).await;
    assert_eq!(listed["total"], 1);

    // No histórico, com o ativo e o antes e o depois.
    let history = changes(&f).await;
    let edit = history.iter().find(|c| c["id"] == update.as_str()).unwrap();
    assert_eq!(edit["action"], "update_transaction");
    assert_eq!(edit["symbol"], "FORT3");
    assert_eq!(edit["market"], "b3");
    assert_eq!(edit["before"]["quantity"], "10");
    assert_eq!(edit["after"]["quantity"], "12");
}

#[tokio::test]
async fn contributions_and_transfers_by_the_assistant_and_their_undo() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    add_by_app(&f, json!({ "asset_class": "br_stocks", "symbol": "FORT3" })).await;
    let reserva = create_portfolio_by_app(&f, "Reserva").await;

    let registered = ok(
        &f,
        "register_contribution",
        json!({ "portfolio": "Minha carteira",
                "items": [{ "symbol": "FORT3", "quantity": 5, "unit_price": 10 }] }),
    )
    .await;
    assert_eq!(registered["contribution"]["amount"], 50.0);
    assert_eq!(registered["contribution"]["cash_used"], 0.0);
    let contribution = change_id(&registered);
    // A regra do Aportar: a carteira, o ativo dela, o caixa que existe.
    assert!(refused(
        &f,
        "register_contribution",
        json!({ "items": [{ "symbol": "FORT3", "quantity": 1, "unit_price": 10 }] })
    )
    .await
    .contains("mais de uma carteira"));
    assert!(refused(
        &f,
        "register_contribution",
        json!({ "portfolio": "Reserva",
                "items": [{ "symbol": "FORT3", "quantity": 1, "unit_price": 10 }] })
    )
    .await
    .contains("add_to_portfolio"));
    assert!(!refused(
        &f,
        "register_contribution",
        json!({ "portfolio": "Minha carteira", "cash_used": 1000,
                "items": [{ "symbol": "FORT3", "quantity": 1, "unit_price": 10 }] })
    )
    .await
    .is_empty());
    assert!(refused(
        &f,
        "register_contribution",
        json!({ "portfolio": "Minha carteira", "items": [] })
    )
    .await
    .contains("pelo menos um item"));

    let moved = ok(
        &f,
        "transfer_position",
        json!({ "symbol": "FORT3", "to_portfolio": "Reserva", "quantity": 2 }),
    )
    .await;
    assert_eq!(moved["created_asset"], true);
    assert_eq!(moved["to"]["name"], "Reserva");
    assert!(refused(
        &f,
        "transfer_position",
        json!({ "symbol": "FORT3", "from_portfolio": "Minha carteira",
                "to_portfolio": "Reserva", "quantity": 100 })
    )
    .await
    .contains("passa da posicao"));
    assert!(refused(
        &f,
        "transfer_position",
        json!({ "symbol": "FORT3", "to_portfolio": "Nenhuma", "quantity": 1 })
    )
    .await
    .contains("não encontrada"));

    // A transferência depende das compras do aporte: o aporte não se desfaz.
    assert_eq!(
        undo_reason(&f, &contribution).await.as_deref(),
        Some("has_records")
    );
    // A transferência sai (as duas pernas e o ativo que ela criou no destino);
    // aí o aporte sai, com as compras.
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["change"]["action"], "transfer_position");
    let reserva = Scope::One(PortfolioId(reserva.parse().unwrap()));
    assert!(db.store.assets(&reserva).await.unwrap().is_empty());
    assert_eq!(undo_reason(&f, &contribution).await, None);
    let listed = ok(&f, "list_transactions", json!({})).await;
    assert_eq!(listed["total"], 0);
    let mine = Scope::One(PortfolioId(
        portfolio_id(&f, "Minha carteira").await.parse().unwrap(),
    ));
    assert!(db
        .store
        .contributions(&mine, None)
        .await
        .unwrap()
        .is_empty());
    let history = changes(&f).await;
    let actions: Vec<&str> = history
        .iter()
        .map(|c| c["action"].as_str().unwrap())
        .collect();
    assert!(actions.contains(&"register_contribution"), "{actions:?}");
    assert!(actions.contains(&"transfer_position"), "{actions:?}");
}

#[tokio::test]
async fn the_new_writes_count_toward_the_write_limit() {
    let db = database().await;
    let f = fixture(&db, 2).await;
    switch_on(&f).await;
    ok(&f, "create_portfolio", json!({ "name": "Reserva" })).await;
    ok(
        &f,
        "set_class_targets",
        json!({ "portfolio": "Reserva", "targets": { "fixed_income": 100 } }),
    )
    .await;
    assert!(!refused(&f, "create_portfolio", json!({ "name": "Extra" }))
        .await
        .is_empty());
    // Leitura não conta.
    ok(&f, "get_cash", json!({})).await;
    ok(&f, "list_transactions", json!({})).await;
    let log = outcomes(&f).await;
    assert!(log.iter().any(|o| o == "refused_rate_limit"), "{log:?}");
}
