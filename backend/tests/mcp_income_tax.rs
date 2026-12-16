//! Os proventos lançados à mão e o IR pelo MCP (docs/mcp.md, "Renda e
//! impostos"): `manage_income`, `update_taxes` e `manage_taxpayer` com a regra
//! da tela, no histórico e com o "Desfazer" do motor de linhas — que recria o
//! apagado com o mesmo id, não passa por cima do que a pessoa fez depois, não
//! apaga titular com carteira ou dado do IR e não devolve um nome que já é de
//! outro. Só o provento manual se mexe; nenhum documento entra. Dados
//! fictícios.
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

/// Os proventos da pessoa, pela tela.
async fn income(f: &Fixture) -> Vec<Value> {
    let list = site(f, "GET", "/api/v1/income", None).await;
    assert_eq!(list.status.as_u16(), 200, "{}", list.text);
    list.body.as_array().cloned().unwrap_or_default()
}

/// Um papel no rastreador, para o assistente achar.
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

/// Um provento lançado pela tela. Devolve o id.
async fn income_by_app(f: &Fixture, asset: &str) -> String {
    let created = site(
        f,
        "POST",
        "/api/v1/income",
        Some(
            json!({ "asset_id": asset, "kind": "dividend", "pay_date": day(-3),
                     "amount_per_unit": 0.2, "quantity": 10 }),
        ),
    )
    .await;
    assert_eq!(created.status.as_u16(), 201, "{}", created.text);
    created.body["id"].as_str().unwrap().to_owned()
}

/// Um lançamento do livro pela tela.
async fn launch(f: &Fixture, body: Value) {
    let reply = site(f, "POST", "/api/v1/transactions", Some(body)).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text);
}

/// O mês de maio de 2025 do IR, pela tela.
async fn may_2025(f: &Fixture) -> Value {
    let months = site(f, "GET", "/api/v1/tax/months?year=2025", None).await;
    assert_eq!(months.status.as_u16(), 200, "{}", months.text);
    months.body["months"][4].clone()
}

/// Os nomes dos titulares, pela tela.
async fn taxpayer_names(f: &Fixture) -> Vec<String> {
    let list = site(f, "GET", "/api/v1/taxpayers", None).await;
    list.body["taxpayers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn manual_income_is_added_edited_deleted_and_undone() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    let fort = add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 100 }),
    )
    .await;

    // Lançar: sem quantidade, a do livro na data com, como na tela.
    let added = ok(
        &f,
        "manage_income",
        json!({ "action": "add", "symbol": "fort3", "kind": "dividend",
                "pay_date": day(-5), "amount_per_unit": "0.5" }),
    )
    .await;
    assert_eq!(added["changed"], true, "{added}");
    assert_eq!(added["income"]["quantity"], 100.0);
    assert_eq!(added["income"]["gross"], 50.0);
    assert_eq!(added["income"]["source"], "manual");
    assert!(added["message"].as_str().unwrap().contains("Desfazer"));
    let id = added["income"]["id"].as_str().unwrap().to_owned();
    let add = change_id(&added);
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "add_income");
    assert_eq!(history[0]["before"], Value::Null);
    assert_eq!(history[0]["after"]["symbol"], "FORT3");
    assert_eq!(history[0]["after"]["gross"], "50");
    assert_eq!(history[0]["can_undo"], true);

    // get_income mostra o id e a origem.
    let read = ok(&f, "get_income", json!({ "symbol": "FORT3" })).await;
    assert_eq!(read["events"][0]["id"], id.as_str(), "{read}");
    assert_eq!(read["events"][0]["source"], "manual");

    // Editar: o valor por cota muda; o mesmo de novo não muda nada.
    let edited = ok(
        &f,
        "manage_income",
        json!({ "action": "update", "income": id, "amount_per_unit": 0.6 }),
    )
    .await;
    assert_eq!(edited["changed"], true, "{edited}");
    assert_eq!(edited["before"]["gross"], 50.0);
    assert_eq!(edited["income"]["gross"], 60.0);
    let edit = change_id(&edited);
    let same = ok(
        &f,
        "manage_income",
        json!({ "action": "update", "income": id, "amount_per_unit": 0.6 }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert_eq!(same["change_id"], Value::Null);
    assert_eq!(changes(&f).await.len(), 2);
    assert_eq!(undo_reason(&f, &edit).await, None);
    assert_eq!(income(&f).await[0]["gross"], 50.0);

    // Apagar e voltar: o mesmo id.
    let deleted = ok(
        &f,
        "manage_income",
        json!({ "action": "delete", "income": id }),
    )
    .await;
    assert_eq!(deleted["deleted"]["id"], id.as_str());
    assert!(income(&f).await.is_empty());
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    let back = income(&f).await;
    assert_eq!(back.len(), 1);
    assert_eq!(back[0]["id"], id.as_str());

    // A pessoa edita pela tela: o lançamento do assistente não sai.
    let theirs = site(
        &f,
        "PATCH",
        &format!("/api/v1/income/{id}"),
        Some(json!({ "amount_per_unit": 0.7 })),
    )
    .await;
    assert_eq!(theirs.status.as_u16(), 200, "{}", theirs.text);
    assert_eq!(
        undo_reason(&f, &add).await.as_deref(),
        Some("changed_later")
    );

    // O automático e o importado só se mexem pelo app.
    let auto = income_by_app(&f, &fort).await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    sqlx::query("update income_events set source = 'b3_announcement' where id = $1::uuid")
        .bind(&auto)
        .execute(&pool)
        .await
        .unwrap();
    for arguments in [
        json!({ "action": "delete", "income": auto }),
        json!({ "action": "update", "income": auto, "amount_per_unit": 1 }),
    ] {
        let text = refused(&f, "manage_income", arguments).await;
        assert!(text.contains("só pelo app"), "{text}");
    }
    assert_eq!(income(&f).await.len(), 2);

    // Recusas: o que a tela recusa, campo fora do esquema, ativo fora.
    for arguments in [
        json!({ "action": "add", "symbol": "FORT3", "kind": "dividend",
                "pay_date": day(-1), "amount_per_unit": 1, "cpf": "1" }),
        json!({ "action": "add", "symbol": "FORT3", "kind": "dividend" }),
        json!({ "action": "add", "symbol": "FORT3", "kind": "dividend",
                "pay_date": day(-1), "amount_per_unit": 0 }),
        json!({ "action": "add", "symbol": "FORT3", "kind": "dividend",
                "pay_date": "01/02/2026", "amount_per_unit": 1 }),
        json!({ "action": "add", "income": id }),
        json!({ "action": "update", "income": id }),
        json!({ "action": "update", "income": id, "symbol": "FORT3", "quantity": 1 }),
        json!({ "action": "update", "income": "nao-e-id", "quantity": 1 }),
        json!({ "action": "delete", "income": id, "quantity": 1 }),
        json!({ "action": "delete" }),
    ] {
        assert!(
            !refused(&f, "manage_income", arguments.clone())
                .await
                .is_empty(),
            "{arguments}"
        );
    }
    let not_held = refused(
        &f,
        "manage_income",
        json!({ "action": "add", "symbol": "HASH11", "kind": "reit_income",
                "pay_date": day(-1), "amount_per_unit": 1 }),
    )
    .await;
    assert!(not_held.contains("não está na carteira"), "{not_held}");
    let missing = refused(
        &f,
        "manage_income",
        json!({ "action": "delete", "income": uuid::Uuid::new_v4().to_string() }),
    )
    .await;
    assert!(missing.contains("não encontrado"), "{missing}");

    // O IR retido no editar (decisão 7): ausente mantém o modo (informado
    // fica o valor; pela regra, recalcula sobre o bruto novo), null volta à
    // regra (17,5% no JCP pago desde 2026), número informa.
    let jcp = ok(
        &f,
        "manage_income",
        json!({ "action": "add", "symbol": "FORT3", "kind": "jcp", "pay_date": day(-5),
                "amount_per_unit": 0.5, "withholding": 1 }),
    )
    .await;
    assert_eq!(jcp["income"]["withholding"], 1.0, "{jcp}");
    let jcp_id = jcp["income"]["id"].as_str().unwrap().to_owned();
    let edit = |fields: Value| {
        let mut arguments = fields;
        arguments["action"] = json!("update");
        arguments["income"] = json!(jcp_id);
        arguments
    };
    let kept = ok(&f, "manage_income", edit(json!({ "amount_per_unit": 0.6 }))).await;
    assert_eq!(kept["income"]["gross"], 60.0, "{kept}");
    assert_eq!(kept["income"]["withholding"], 1.0);
    let by_rule = ok(&f, "manage_income", edit(json!({ "withholding": null }))).await;
    assert_eq!(by_rule["changed"], true, "{by_rule}");
    assert_eq!(by_rule["income"]["withholding"], 10.5);
    assert_eq!(by_rule["income"]["net"], 49.5);
    let recalculated = ok(&f, "manage_income", edit(json!({ "amount_per_unit": 0.8 }))).await;
    assert_eq!(recalculated["income"]["gross"], 80.0, "{recalculated}");
    assert_eq!(recalculated["income"]["withholding"], 14.0);
    let still = ok(&f, "manage_income", edit(json!({ "ex_date": day(-30) }))).await;
    assert_eq!(still["income"]["withholding"], 14.0, "{still}");
    assert_eq!(still["income"]["amount_per_unit"], 0.8);
    let informed = ok(&f, "manage_income", edit(json!({ "withholding": "2" }))).await;
    assert_eq!(informed["income"]["withholding"], 2.0, "{informed}");
    assert_eq!(informed["income"]["gross"], 80.0);
    let fixed = ok(&f, "manage_income", edit(json!({ "amount_per_unit": 0.9 }))).await;
    assert_eq!(fixed["income"]["gross"], 90.0, "{fixed}");
    assert_eq!(fixed["income"]["withholding"], 2.0);
    assert_eq!(informed["income"]["ex_date"], day(-30).as_str());
}

#[tokio::test]
async fn deleted_income_does_not_come_back_without_its_asset() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    screen(&db.url, "BETA3").await;

    // O ativo que o assistente cadastrou fica enquanto tem provento.
    let asset = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "BETA3", "quantity": 10, "average_price": 9.5 }),
    )
    .await;
    let add_asset = change_id(&asset);
    let added = ok(
        &f,
        "manage_income",
        json!({ "action": "add", "symbol": "BETA3", "kind": "jcp",
                "pay_date": day(-2), "amount_per_unit": 1, "withholding": 1.5 }),
    )
    .await;
    assert_eq!(added["income"]["withholding"], 1.5, "{added}");
    assert_eq!(
        undo_reason(&f, &add_asset).await.as_deref(),
        Some("has_records")
    );

    // Apagado o provento e depois o ativo, o provento não volta.
    let id = added["income"]["id"].as_str().unwrap().to_owned();
    let deleted = ok(
        &f,
        "manage_income",
        json!({ "action": "delete", "income": id }),
    )
    .await;
    let delete = change_id(&deleted);
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "delete_income");
    assert_eq!(history[0]["after"], Value::Null);
    assert_eq!(history[0]["before"]["symbol"], "BETA3");
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (asset_id,): (uuid::Uuid,) = sqlx::query_as("select id from assets where symbol = 'BETA3'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let gone = site(&f, "DELETE", &format!("/api/v1/assets/{asset_id}"), None).await;
    assert_eq!(gone.status.as_u16(), 204, "{}", gone.text);
    assert_eq!(
        undo_reason(&f, &delete).await.as_deref(),
        Some("changed_later")
    );
    assert!(income(&f).await.is_empty());
}

#[tokio::test]
async fn darf_withholding_and_carryforward_by_the_assistant() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    // Lucro de R$ 3.000 em maio de 2025: DARF 6015 de R$ 448,50.
    let fort = add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 0 }),
    )
    .await;
    launch(
        &f,
        json!({ "asset_id": fort, "kind": "buy", "trade_date": "2025-02-03",
                       "quantity": 1000, "unit_price": 27 }),
    )
    .await;
    launch(
        &f,
        json!({ "asset_id": fort, "kind": "sell", "trade_date": "2025-05-20",
                       "quantity": 1000, "unit_price": 30 }),
    )
    .await;

    // Marcar: o valor é o calculado agora.
    let darf = json!({ "year": 2025, "month": 5, "code": "6015" });
    let mark = |action: &str| {
        let mut arguments = darf.clone();
        arguments["action"] = json!(action);
        arguments
    };
    let marked = ok(&f, "update_taxes", mark("mark_darf_paid")).await;
    assert_eq!(marked["changed"], true, "{marked}");
    assert_eq!(marked["taxpayer"]["name"], "Eu");
    assert_eq!(marked["darf"]["paid"]["amount"], 448.5);
    let first = change_id(&marked);
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "set_darf_paid");
    // O antes: o DARF não estava marcado.
    assert_eq!(history[0]["before"]["paid"], false);
    assert_eq!(history[0]["before"]["amount"], Value::Null);
    assert_eq!(
        history[0]["after"],
        json!({ "taxpayer": "Eu", "year": 2025, "month": 5, "code": "6015",
                "paid": true, "amount": "448.5" })
    );
    let again = ok(&f, "update_taxes", mark("mark_darf_paid")).await;
    assert_eq!(again["changed"], false);
    assert!(refused(
        &f,
        "update_taxes",
        json!({ "action": "mark_darf_paid", "year": 2025, "month": 4, "code": "6015" })
    )
    .await
    .contains("DARF"));

    // Desmarcar, de novo nada, e o Desfazer põe a marca de volta.
    let unmarked = ok(&f, "update_taxes", mark("unmark_darf_paid")).await;
    assert_eq!(unmarked["changed"], true, "{unmarked}");
    let unmark = change_id(&unmarked);
    assert_eq!(may_2025(&f).await["darfs"][0]["paid"], Value::Null);
    let nothing = ok(&f, "update_taxes", mark("unmark_darf_paid")).await;
    assert_eq!(nothing["changed"], false);
    assert_eq!(undo_reason(&f, &unmark).await, None);
    assert_eq!(may_2025(&f).await["darfs"][0]["paid"]["amount"], 448.5);
    // A pessoa desmarca pela tela: a marca do assistente não sai de novo.
    let theirs = site(
        &f,
        "DELETE",
        "/api/v1/tax/darfs/2025/5/paid?code=6015",
        None,
    )
    .await;
    assert_eq!(theirs.status.as_u16(), 204, "{}", theirs.text);
    assert_eq!(
        undo_reason(&f, &first).await.as_deref(),
        Some("changed_later")
    );

    // IR retido: informar, o mesmo de novo, limpar, e desfazer os dois.
    let set = ok(
        &f,
        "update_taxes",
        json!({ "action": "set_withholding", "year": 2025, "month": 5, "amount": 3 }),
    )
    .await;
    assert_eq!(set["changed"], true, "{set}");
    assert_eq!(may_2025(&f).await["withholding"]["withheld"], 3.0);
    let set_id = change_id(&set);
    let same = ok(
        &f,
        "update_taxes",
        json!({ "action": "set_withholding", "year": 2025, "month": 5, "amount": "3.00" }),
    )
    .await;
    assert_eq!(same["changed"], false);
    let cleared = ok(
        &f,
        "update_taxes",
        json!({ "action": "clear_withholding", "year": 2025, "month": 5 }),
    )
    .await;
    assert_eq!(cleared["changed"], true);
    assert_eq!(may_2025(&f).await["withholding"]["withheld"], 1.5);
    let clear_again = ok(
        &f,
        "update_taxes",
        json!({ "action": "clear_withholding", "year": 2025, "month": 5 }),
    )
    .await;
    assert_eq!(clear_again["changed"], false);
    // A mais velha espera a mais nova no mesmo mês.
    assert_eq!(
        undo_reason(&f, &set_id).await.as_deref(),
        Some("changed_later")
    );
    assert_eq!(undo_reason(&f, &change_id(&cleared)).await, None);
    assert_eq!(may_2025(&f).await["withholding"]["withheld"], 3.0);
    assert_eq!(undo_reason(&f, &set_id).await, None);
    assert_eq!(may_2025(&f).await["withholding"]["withheld"], 1.5);

    // Saldo de antes do Prumo: o campo omitido fica como está.
    let carry = ok(
        &f,
        "update_taxes",
        json!({ "action": "set_carryforward", "common_loss": 100 }),
    )
    .await;
    assert_eq!(carry["changed"], true, "{carry}");
    assert_eq!(carry["carryforward"]["year"], 2025);
    assert_eq!(carry["carryforward"]["common_loss"], 100.0);
    assert!(carry["carryforward"].get("taxpayer").is_none());
    let more = ok(
        &f,
        "update_taxes",
        json!({ "action": "set_carryforward", "real_estate_fund_loss": 50 }),
    )
    .await;
    assert_eq!(more["carryforward"]["common_loss"], 100.0);
    assert_eq!(more["carryforward"]["real_estate_fund_loss"], 50.0);
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "set_carryforward");
    assert_eq!(history[0]["before"]["common_loss"], "100");
    assert_eq!(history[0]["after"]["real_estate_fund_loss"], "50");
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    let stored = site(&f, "GET", "/api/v1/tax/carryforward", None).await;
    assert_eq!(stored.body["common_loss"], 100.0);
    assert_eq!(stored.body["real_estate_fund_loss"], 0.0);

    // Recusas: campo fora do esquema (nenhum documento), mês fora, os dois
    // jeitos de escolher o titular, campo de outra ação.
    for arguments in [
        json!({ "action": "set_carryforward", "common_loss": 1, "cpf": "1" }),
        json!({ "action": "set_carryforward" }),
        json!({ "action": "set_carryforward", "year": 2025, "month": 1 }),
        json!({ "action": "set_carryforward", "year": 2024 }),
        json!({ "action": "set_withholding", "year": 2025, "month": 13, "amount": 1 }),
        json!({ "action": "set_withholding", "year": 2025, "month": 5 }),
        json!({ "action": "set_withholding", "year": 2025, "month": 5, "amount": -1 }),
        json!({ "action": "clear_withholding", "year": 2025, "month": 5, "amount": 1 }),
        json!({ "action": "mark_darf_paid", "year": 2025, "month": 5 }),
        json!({ "action": "mark_darf_paid", "year": 2025, "month": 5, "code": "6015",
                "amount": 10 }),
        json!({ "action": "mark_darf_paid", "year": 2025, "month": 5, "code": "6015",
                "taxpayer": "Eu", "portfolio": "Minha carteira" }),
        json!({ "action": "mark_darf_paid", "year": 2025, "month": 5, "code": "6015",
                "taxpayer": "Ninguém" }),
        json!({ "action": "set_withholding", "year": 2025, "month": 5, "amount": 1,
                "common_loss": 1 }),
        json!({ "action": "apagar" }),
    ] {
        assert!(
            !refused(&f, "update_taxes", arguments.clone())
                .await
                .is_empty(),
            "{arguments}"
        );
    }

    // O titular pelo nome ou pela carteira.
    let by_portfolio = ok(
        &f,
        "update_taxes",
        json!({ "action": "set_withholding", "portfolio": "Minha carteira",
                "year": 2025, "month": 6, "amount": 1 }),
    )
    .await;
    assert_eq!(by_portfolio["taxpayer"]["name"], "Eu", "{by_portfolio}");
    let text = by_portfolio.to_string().to_lowercase();
    for secret in ["cpf", "document", EMAIL] {
        assert!(!text.contains(secret), "{secret} em {text}");
    }
}

#[tokio::test]
async fn taxpayers_are_created_renamed_and_undone_by_name_only() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;

    let created = ok(
        &f,
        "manage_taxpayer",
        json!({ "action": "create", "name": " Ana " }),
    )
    .await;
    assert_eq!(created["changed"], true, "{created}");
    assert_eq!(created["taxpayer"]["name"], "Ana");
    assert_eq!(created["taxpayer"]["is_self"], false);
    let ana = change_id(&created);
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "create_taxpayer");
    assert_eq!(history[0]["after"], json!({ "name": "Ana" }));
    assert_eq!(taxpayer_names(&f).await, vec!["Eu", "Ana"]);

    // Renomear; o mesmo nome de novo não muda nada; o Desfazer volta o nome.
    let renamed = ok(
        &f,
        "manage_taxpayer",
        json!({ "action": "rename", "taxpayer": "ana", "name": "Ana Lima" }),
    )
    .await;
    assert_eq!(renamed["changed"], true, "{renamed}");
    let rename = change_id(&renamed);
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "rename_taxpayer");
    assert_eq!(history[0]["before"], json!({ "name": "Ana" }));
    assert_eq!(history[0]["after"], json!({ "name": "Ana Lima" }));
    let same = ok(
        &f,
        "manage_taxpayer",
        json!({ "action": "rename", "taxpayer": "Ana Lima", "name": "Ana Lima" }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert_eq!(same["change_id"], Value::Null);
    assert_eq!(undo_reason(&f, &rename).await, None);
    assert_eq!(taxpayer_names(&f).await, vec!["Eu", "Ana"]);
    // A criação, sem carteira nem dado do IR, sai.
    assert_eq!(undo_reason(&f, &ana).await, None);
    assert_eq!(taxpayer_names(&f).await, vec!["Eu"]);

    // O "Eu" também se renomeia, como na tela.
    let me = ok(
        &f,
        "manage_taxpayer",
        json!({ "action": "rename", "taxpayer": "Eu", "name": "Titular 1" }),
    )
    .await;
    assert_eq!(me["taxpayer"]["is_self"], true, "{me}");
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(taxpayer_names(&f).await, vec!["Eu"]);

    // Com carteira ou dado do IR, a criação fica (decisão 15).
    let bia = ok(
        &f,
        "manage_taxpayer",
        json!({ "action": "create", "name": "Bia" }),
    )
    .await;
    let linked = ok(
        &f,
        "update_portfolio",
        json!({ "portfolio": "Minha carteira", "taxpayer": "Bia" }),
    )
    .await;
    assert_eq!(linked["portfolio"]["taxpayer"]["name"], "Bia", "{linked}");
    assert_eq!(
        undo_reason(&f, &change_id(&bia)).await.as_deref(),
        Some("has_records")
    );
    let caio = ok(
        &f,
        "manage_taxpayer",
        json!({ "action": "create", "name": "Caio" }),
    )
    .await;
    let informed = ok(
        &f,
        "update_taxes",
        json!({ "action": "set_withholding", "taxpayer": "Caio",
                "year": 2025, "month": 3, "amount": 2 }),
    )
    .await;
    assert_eq!(informed["taxpayer"]["name"], "Caio", "{informed}");
    assert_eq!(
        undo_reason(&f, &change_id(&caio)).await.as_deref(),
        Some("has_records")
    );

    // O nome de antes já é de outro titular: o renomear não volta.
    let moved = ok(
        &f,
        "manage_taxpayer",
        json!({ "action": "rename", "taxpayer": "Caio", "name": "Davi" }),
    )
    .await;
    let other = site(
        &f,
        "POST",
        "/api/v1/taxpayers",
        Some(json!({ "name": "Caio" })),
    )
    .await;
    assert_eq!(other.status.as_u16(), 201, "{}", other.text);
    assert_eq!(
        undo_reason(&f, &change_id(&moved)).await.as_deref(),
        Some("changed_later")
    );

    // Recusas: nome repetido, documento, apagar, renomear sem titular.
    assert!(!refused(
        &f,
        "manage_taxpayer",
        json!({ "action": "create", "name": "Davi" })
    )
    .await
    .is_empty());
    for arguments in [
        json!({ "action": "create", "name": "Eva", "cpf": "000.000.000-00" }),
        json!({ "action": "create", "name": "Eva", "document": "1" }),
        json!({ "action": "create", "name": "  " }),
        json!({ "action": "create" }),
        json!({ "action": "create", "name": "Eva", "taxpayer": "Eu" }),
        json!({ "action": "rename", "name": "Eva" }),
        json!({ "action": "rename", "taxpayer": "Ninguém", "name": "Eva" }),
    ] {
        assert!(
            !refused(&f, "manage_taxpayer", arguments.clone())
                .await
                .is_empty(),
            "{arguments}"
        );
    }
    let delete = refused(
        &f,
        "manage_taxpayer",
        json!({ "action": "delete", "name": "Davi" }),
    )
    .await;
    assert!(delete.contains("não se apaga"), "{delete}");
    assert!(taxpayer_names(&f).await.contains(&"Davi".to_owned()));
}
