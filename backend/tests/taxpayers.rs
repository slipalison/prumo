//! IR por titular (o CPF) contra um Postgres de verdade, com carteiras
//! fictícias: dois titulares e quatro carteiras (duas do "Eu", uma de outro
//! titular e uma fora do IR). A apuração do "Eu" junta as duas dele (preço
//! médio único por ticker, day trade entre carteiras, transferência entre
//! elas sem efeito) e nunca a do outro; o outro tem a dele (isenção, DARF,
//! saldo, IR retido); a carteira fora do IR dá `not_taxed`; a transferência
//! entre titulares fica pendente, sem imposto. E o cadastro `/taxpayers`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

/// Um ativo fictício numa carteira, direto no banco (a escrita por carteira
/// pela API é da fatia do livro).
async fn asset(
    pool: &PgPool,
    user: Uuid,
    portfolio: Uuid,
    class: &str,
    symbol: &str,
    instrument: &str,
) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "insert into assets (id, user_id, portfolio_id, asset_class, symbol, display_name, quantity, listed_on_b3, tax_instrument)
         values ($1, $2, $3, $4, $5, $5, 0, true, $6)",
    )
    .bind(id)
    .bind(user)
    .bind(portfolio)
    .bind(class)
    .bind(symbol)
    .bind(instrument)
    .execute(pool)
    .await
    .unwrap();
    id
}

/// Um lançamento fictício no ativo (na carteira e da pessoa dele);
/// `transfer` só nas pernas de transferência.
async fn trade(
    pool: &PgPool,
    asset: Uuid,
    kind: &str,
    date: &str,
    quantity: i64,
    price: i64,
    transfer: Option<Uuid>,
) {
    sqlx::query(
        "insert into transactions (id, user_id, portfolio_id, asset_id, symbol, asset_class, display_name, kind,
                                   trade_date, quantity, unit_price, transfer_id)
         select gen_random_uuid(), a.user_id, a.portfolio_id, a.id, a.symbol, a.asset_class, a.display_name,
                $2, $3::date, $4, $5, $6
           from assets a where a.id = $1",
    )
    .bind(asset)
    .bind(kind)
    .bind(date)
    .bind(rust_decimal::Decimal::from(quantity))
    .bind(rust_decimal::Decimal::from(price))
    .bind(transfer)
    .execute(pool)
    .await
    .unwrap();
}

fn month(body: &Value, number: u64) -> &Value {
    body["months"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["month"] == number)
        .unwrap_or_else(|| panic!("mes {number} nao veio em {body}"))
}

fn exemption(month: &Value) -> &Value {
    find(&month["exemptions"], "id", "stock_sales")
}

fn darf_6015(month: &Value) -> &Value {
    find(&month["darfs"], "code", "6015")
}

#[tokio::test]
async fn each_taxpayer_has_its_own_assessment() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = common::app(
        &db.store,
        "titulares@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let user = db.store.ensure_user("titulares@prumo.test").await.unwrap();
    let pool = PgPool::connect(&db.url).await.unwrap();
    let reserve = add_portfolio(&db.url, user, "Reserva", 2).await;
    let family = add_portfolio(&db.url, user, "Da Ana", 3).await;
    let outside = add_portfolio(&db.url, user, "Fora do IR", 4).await;

    // --- cadastro de titulares (rota da pessoa) --------------------------
    let created = post(
        &app.router,
        "/api/v1/taxpayers",
        json!({ "name": "  Ana  " }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    assert_eq!(created.body["name"], "Ana");
    assert_eq!(created.body["is_self"], false);
    let ana: Uuid = created.body["id"].as_str().unwrap().parse().unwrap();
    let again = post(&app.router, "/api/v1/taxpayers", json!({ "name": "Ana" })).await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.body["code"], "taxpayer_name_taken");
    let empty = post(&app.router, "/api/v1/taxpayers", json!({ "name": " " })).await;
    assert_eq!(empty.status, StatusCode::UNPROCESSABLE_ENTITY);
    let scoped = get(&app.router, &format!("/api/v1/portfolios/{user}/taxpayers")).await;
    assert_eq!(scoped.status, StatusCode::NOT_FOUND, "rota da pessoa");

    // Até a 0046 (chaves do IR por pessoa de pé), carteira de outro titular
    // fica para depois; o "Eu" e "fora do IR" já valem.
    let early = put(
        &app.router,
        &format!("/api/v1/portfolios/{family}/tax/taxpayer"),
        json!({ "taxpayer_id": ana }),
    )
    .await;
    assert_eq!(
        early.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        early.text
    );
    assert_eq!(early.body["code"], "taxpayer_unavailable");
    let out = put(
        &app.router,
        &format!("/api/v1/portfolios/{outside}/tax/taxpayer"),
        json!({ "taxpayer_id": null }),
    )
    .await;
    assert_eq!(out.status, StatusCode::OK, "{}", out.text);
    assert_eq!(
        out.body,
        json!({ "portfolio_id": outside, "taxpayer": null })
    );

    release_person_keys(&db.url).await;
    let linked = put(
        &app.router,
        &format!("/api/v1/portfolios/{family}/tax/taxpayer"),
        json!({ "taxpayer_id": ana }),
    )
    .await;
    assert_eq!(linked.status, StatusCode::OK, "{}", linked.text);
    assert_eq!(linked.body["taxpayer"]["name"], "Ana");
    let all = put(
        &app.router,
        "/api/v1/portfolios/all/tax/taxpayer",
        json!({ "taxpayer_id": ana }),
    )
    .await;
    assert_eq!(all.body["code"], "portfolio_required");
    let unknown = put(
        &app.router,
        &format!("/api/v1/portfolios/{family}/tax/taxpayer"),
        json!({ "taxpayer_id": Uuid::new_v4() }),
    )
    .await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);

    let list = get(&app.router, "/api/v1/taxpayers").await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(
        list.body,
        json!({ "taxpayers": [
            { "id": user, "name": "Eu", "is_self": true, "portfolio_ids": [user, reserve] },
            { "id": ana, "name": "Ana", "is_self": false, "portfolio_ids": [family] },
        ]})
    );

    // --- livro fictício ---------------------------------------------------
    // "Eu": o mesmo ticker nas duas carteiras dele.
    let mine = asset(&pool, user, user, "br_stocks", "XMPL3", "stock").await;
    let mine_reserve = asset(&pool, user, reserve, "br_stocks", "XMPL3", "stock").await;
    trade(&pool, mine, "buy", "2025-03-03", 1000, 10, None).await;
    trade(&pool, mine_reserve, "buy", "2025-03-04", 1000, 20, None).await;
    // Venda na Reserva pelo preço médio do CPF (15), não o da carteira (20):
    // R$ 15.000 vendidos, isentos, lucro isento de R$ 7.500.
    trade(&pool, mine_reserve, "sell", "2025-03-10", 500, 30, None).await;
    // Day trade entre as carteiras do mesmo CPF: compra numa, venda na outra.
    trade(&pool, mine, "buy", "2025-04-07", 100, 10, None).await;
    trade(&pool, mine_reserve, "sell", "2025-04-07", 100, 12, None).await;
    // Transferência entre as carteiras dele: não é evento.
    let inside = Some(Uuid::new_v4());
    trade(&pool, mine, "transfer_out", "2025-05-05", 200, 15, inside).await;
    trade(
        &pool,
        mine_reserve,
        "transfer_in",
        "2025-05-05",
        200,
        15,
        inside,
    )
    .await;

    // Ana: vende R$ 30.000 em março, passa da isenção dela.
    let hers = asset(&pool, user, family, "br_stocks", "XMPL3", "stock").await;
    trade(&pool, hers, "buy", "2025-03-03", 2000, 10, None).await;
    trade(&pool, hers, "sell", "2025-03-20", 2000, 15, None).await;

    // Fora do IR: uma venda grande que não entra em apuração nenhuma.
    let theirs = asset(&pool, user, outside, "br_stocks", "XMPL3", "stock").await;
    trade(&pool, theirs, "buy", "2025-03-03", 5000, 10, None).await;
    trade(&pool, theirs, "sell", "2025-03-21", 5000, 11, None).await;

    // Transferência do "Eu" para a Ana: pendente nos dois, sem imposto.
    let fund_mine = asset(&pool, user, user, "br_reits", "FICT11", "real_estate_fund").await;
    let fund_hers = asset(
        &pool,
        user,
        family,
        "br_reits",
        "FICT11",
        "real_estate_fund",
    )
    .await;
    trade(&pool, fund_mine, "buy", "2025-06-02", 100, 100, None).await;
    let across = Some(Uuid::new_v4());
    trade(
        &pool,
        fund_mine,
        "transfer_out",
        "2025-07-01",
        50,
        100,
        across,
    )
    .await;
    trade(
        &pool,
        fund_hers,
        "transfer_in",
        "2025-07-01",
        50,
        100,
        across,
    )
    .await;

    // --- apuração do "Eu" -------------------------------------------------
    let me = get(&app.router, "/api/v1/tax/months?year=2025").await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.text);
    assert_eq!(
        me.body["taxpayer"],
        json!({ "id": user, "name": "Eu", "is_self": true })
    );
    let march = month(&me.body, 3);
    assert_eq!(exemption(march)["sales"], 15000.0, "{march}");
    assert_eq!(exemption(march)["exempt"], true);
    assert_eq!(
        exemption(march)["exempt_gain"],
        7500.0,
        "preco medio do CPF"
    );
    assert_eq!(darf_6015(march)["payable"], false);
    let april = month(&me.body, 4);
    let day_trade = find(&april["pools"], "pool", "day_trade");
    assert_eq!(
        day_trade["result"], 200.0,
        "day trade entre carteiras: {april}"
    );
    assert_eq!(day_trade["tax"], 40.0);
    assert_eq!(
        darf_6015(april)["amount"],
        38.0,
        "40 menos 1% retido de 200"
    );
    // A transferência para a Ana: o ticker sai da conta, pendente.
    let skipped = find(&me.body["skipped"], "subject", "FICT11");
    assert_eq!(skipped["reason"], "transfer_between_taxpayers");
    assert_eq!(skipped["date"], "2025-07-01");
    assert_eq!(
        me.body["pending_transfers"],
        json!([{
            "symbol": "FICT11", "date": "2025-07-01", "quantity": 50.0, "unit_cost": 100.0,
            "direction": "out", "counterpart": "other_taxpayer", "portfolio": "Minha carteira",
            "counterpart_portfolio": "Da Ana", "counterpart_taxpayer": "Ana"
        }])
    );
    assert_eq!(me.body["doubts"], json!(["transfer_between_taxpayers"]));

    // A Reserva e "Todas" são o mesmo titular: a mesma apuração.
    for prefix in [reserve.to_string(), "all".to_owned()] {
        let same = get(
            &app.router,
            &format!("/api/v1/portfolios/{prefix}/tax/months?year=2025"),
        )
        .await;
        assert_eq!(same.status, StatusCode::OK, "{prefix}: {}", same.text);
        assert_eq!(same.body, me.body, "{prefix}");
    }

    // Bens e Direitos: 1.500 XMPL3 ao custo médio do CPF (a transferência
    // interna não mexe), e o fundo transferido fora.
    let irpf = get(&app.router, "/api/v1/tax/irpf/2025").await;
    assert_eq!(irpf.status, StatusCode::OK, "{}", irpf.text);
    let stock = find(&irpf.body["assets"], "symbol", "XMPL3");
    assert_eq!(stock["quantity"], 1500.0, "{stock}");
    assert_eq!(stock["total_cost"], 22500.0);
    assert!(irpf.body["assets"]
        .as_array()
        .unwrap()
        .iter()
        .all(|a| a["symbol"] != "FICT11"));
    assert_eq!(irpf.body["pending_transfers"][0]["direction"], "out");
    assert!(irpf.body["doubts"]
        .as_array()
        .unwrap()
        .contains(&json!("transfer_between_taxpayers")));
    let program = get(&app.router, "/api/v1/tax/irpf/2025/program").await;
    assert_eq!(program.status, StatusCode::OK, "{}", program.text);
    assert_eq!(program.body["taxpayer"]["name"], "Eu");
    assert_eq!(program.body["pending_transfers"][0]["symbol"], "FICT11");

    // --- apuração da Ana: à parte ----------------------------------------
    let theirs_path = format!("/api/v1/portfolios/{family}/tax");
    let her = get(&app.router, &format!("{theirs_path}/months?year=2025")).await;
    assert_eq!(her.status, StatusCode::OK, "{}", her.text);
    assert_eq!(her.body["taxpayer"]["name"], "Ana");
    let her_march = month(&her.body, 3);
    assert_eq!(exemption(her_march)["sales"], 30000.0, "so as vendas dela");
    assert_eq!(exemption(her_march)["exempt"], false);
    let common = find(&her_march["pools"], "pool", "common");
    assert_eq!(common["result"], 10000.0);
    assert_eq!(common["tax"], 1500.0);
    assert_eq!(
        darf_6015(her_march)["amount"],
        1498.5,
        "1.500 menos 0,005% de 30.000"
    );
    assert_eq!(her.body["pending_transfers"][0]["direction"], "in");
    assert_eq!(
        her.body["pending_transfers"][0]["counterpart_taxpayer"],
        "Eu"
    );
    let her_irpf = get(&app.router, &format!("{theirs_path}/irpf/2025")).await;
    assert_eq!(her_irpf.status, StatusCode::OK, "{}", her_irpf.text);
    assert!(her_irpf.body["assets"]
        .as_array()
        .unwrap()
        .iter()
        .all(|a| a["symbol"] != "FICT11"));

    // DARF pago, IR retido e saldo da Ana não aparecem no "Eu".
    let paid = post(
        &app.router,
        &format!("{theirs_path}/darfs/2025/3/paid"),
        json!({ "code": "6015" }),
    )
    .await;
    assert_eq!(paid.status, StatusCode::OK, "{}", paid.text);
    let informed = put(
        &app.router,
        &format!("{theirs_path}/withholding/2025/3"),
        json!({ "amount": 1.5 }),
    )
    .await;
    assert_eq!(informed.status, StatusCode::OK, "{}", informed.text);
    let balance = put(
        &app.router,
        &format!("{theirs_path}/carryforward"),
        json!({ "year": 2025, "common_loss": 1000 }),
    )
    .await;
    assert_eq!(balance.status, StatusCode::OK, "{}", balance.text);
    assert_eq!(balance.body["taxpayer"]["name"], "Ana");
    // O "Eu" grava o dele ao lado (chave por titular).
    let mine_balance = put(
        &app.router,
        "/api/v1/tax/carryforward",
        json!({ "year": 2025, "common_loss": 10 }),
    )
    .await;
    assert_eq!(mine_balance.status, StatusCode::OK, "{}", mine_balance.text);

    let her = get(&app.router, &format!("{theirs_path}/months?year=2025")).await;
    let her_march = month(&her.body, 3);
    assert_eq!(her_march["withholding"]["informed"], 1.5);
    assert_eq!(
        find(&her_march["pools"], "pool", "common")["loss_used"],
        1000.0,
        "o saldo dela compensa o lucro dela"
    );
    assert!(darf_6015(her_march)["paid"].is_object());
    let me = get(&app.router, "/api/v1/tax/months?year=2025").await;
    let march = month(&me.body, 3);
    assert_eq!(march["withholding"]["informed"], Value::Null);
    assert_eq!(darf_6015(march)["paid"], Value::Null);
    let mine_carry = get(&app.router, "/api/v1/tax/carryforward").await;
    assert_eq!(mine_carry.body["common_loss"], 10.0);
    assert_eq!(mine_carry.body["taxpayer"]["is_self"], true);

    // --- fora do IR -------------------------------------------------------
    for route in [
        "months?year=2025",
        "irpf/2025",
        "irpf/2025/program",
        "carryforward",
    ] {
        let none = get(
            &app.router,
            &format!("/api/v1/portfolios/{outside}/tax/{route}"),
        )
        .await;
        assert_eq!(none.status, StatusCode::NOT_FOUND, "{route}");
        assert_eq!(none.body["code"], "not_taxed", "{route}");
    }

    // --- tirar titular ------------------------------------------------------
    let me_out = delete(&app.router, &format!("/api/v1/taxpayers/{user}")).await;
    assert_eq!(me_out.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(me_out.body["code"], "taxpayer_is_self");
    let in_use = delete(&app.router, &format!("/api/v1/taxpayers/{ana}")).await;
    assert_eq!(in_use.status, StatusCode::CONFLICT);
    assert_eq!(in_use.body["code"], "taxpayer_in_use");
    let renamed = patch(
        &app.router,
        &format!("/api/v1/taxpayers/{ana}"),
        json!({ "name": "Ana Ficticia" }),
    )
    .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.text);
    assert_eq!(renamed.body["name"], "Ana Ficticia");
    let clash = patch(
        &app.router,
        &format!("/api/v1/taxpayers/{ana}"),
        json!({ "name": "Eu" }),
    )
    .await;
    assert_eq!(clash.status, StatusCode::CONFLICT);
    let back = put(
        &app.router,
        &format!("/api/v1/portfolios/{family}/tax/taxpayer"),
        json!({ "taxpayer_id": user }),
    )
    .await;
    assert_eq!(back.status, StatusCode::OK, "{}", back.text);
    let removed = delete(&app.router, &format!("/api/v1/taxpayers/{ana}")).await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{}", removed.text);
    let gone = delete(&app.router, &format!("/api/v1/taxpayers/{ana}")).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    let (left,): (i64,) =
        sqlx::query_as("select count(*) from tax_carryforward where taxpayer_id = $1")
            .bind(ana)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(left, 0, "o saldo dela saiu junto");

    // Com a carteira da Ana de volta no "Eu", a transferência virou interna.
    let me = get(&app.router, "/api/v1/tax/months?year=2025").await;
    assert_eq!(me.body["pending_transfers"], json!([]));
    assert_eq!(me.body["doubts"], json!([]));
}

/// Com uma carteira só, o IR com prefixo da carteira 1 e com "Todas" é o
/// mesmo da rota sem prefixo (o "Eu").
#[tokio::test]
async fn with_one_portfolio_all_is_the_first() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = common::app(
        &db.store,
        "um-titular@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let user = db.store.ensure_user("um-titular@prumo.test").await.unwrap();
    let pool = PgPool::connect(&db.url).await.unwrap();
    let id = asset(&pool, user, user, "br_stocks", "XMPL3", "stock").await;
    trade(&pool, id, "buy", "2025-03-03", 100, 10, None).await;
    trade(&pool, id, "sell", "2025-03-10", 100, 12, None).await;
    for route in [
        "months?year=2025",
        "irpf/2025",
        "irpf/2025/program",
        "carryforward",
    ] {
        let plain = get(&app.router, &format!("/api/v1/tax/{route}")).await;
        assert_eq!(plain.status, StatusCode::OK, "{route}: {}", plain.text);
        for prefix in [user.to_string(), "all".to_owned()] {
            let scoped = get(
                &app.router,
                &format!("/api/v1/portfolios/{prefix}/tax/{route}"),
            )
            .await;
            assert_eq!(scoped.body, plain.body, "{prefix} {route}");
        }
    }
}
