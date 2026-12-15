//! A declaração anual pelo MCP (docs/mcp.md, "Declaração anual") e a multa e
//! os juros do DARF em atraso no `get_taxes`, de ponta a ponta contra um
//! Postgres de verdade: as fichas da B3 (Bens e Direitos com o CNPJ do
//! emissor, rendimentos por fonte pagadora, renda variável e DARFs) e o
//! exterior, o CNPJ público da empresa e do fundo que sai e o que nunca sai
//! (CPF, conta e CNPJ de corretora, e-mail), as recusas e o corte das listas.
//!
//! Tudo fictício: o cadastro da CVM (empresa, fundo e CNPJs), a corretora, o
//! CPF, a conta, os tickers, as quantidades e os preços.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::mcp::*;
use common::*;
use prumo::domain::tax::abroad::Ptax;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use sqlx::PgPool;
use time::macros::date;
use uuid::Uuid;

/// O CNPJ público (inventado) da empresa e do fundo: sai, a ficha pede.
const COMPANY_CNPJ: &str = "00.000.000/0001-91";
const FUND_CNPJ: &str = "22.222.222/0001-22";
/// Documentos inventados que nunca saem: o CPF da pessoa, o CNPJ e a conta da
/// corretora.
const CPF: &str = "123.456.789-09";
const BROKER_CNPJ: &str = "98.765.432/0001-10";
const ACCOUNT: &str = "4321-0";

/// O cadastro fictício da CVM: a companhia do emissor FORT e o fundo FAKE.
async fn registry(pool: &PgPool) {
    sqlx::query(
        "insert into b3_issuer_cvm (issuer, cvm_code, fetched_at) values ('FORT', 99901, now())",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into cvm_companies (cvm_code, cnpj, name, status, updated_at)
         values (99901, $1, 'EMPRESA FICTICIA S.A.', 'ATIVO', now())",
    )
    .bind(COMPANY_CNPJ)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into cvm_funds (cnpj, issuer, isin, name, reference_date, version, updated_at)
         values ($1, 'FAKE', 'BRFAKECTF000', 'FUNDO FICTICIO FII', '2025-10-01', 1, now())",
    )
    .bind(FUND_CNPJ)
    .execute(pool)
    .await
    .unwrap();
}

/// A corretora do extrato ligada à carteira, com o CNPJ, o CPF e a conta no
/// texto: o que o Prumo guarda de mais perto de um documento.
async fn broker(pool: &PgPool, user: Uuid, portfolio: &str) {
    sqlx::query(
        "insert into portfolio_b3_institutions (user_id, institution, portfolio_id)
         values ($1, $2, $3::uuid)",
    )
    .bind(user)
    .bind(format!(
        "CORRETORA FICTICIA S A CNPJ {BROKER_CNPJ} CPF {CPF} CONTA {ACCOUNT}"
    ))
    .bind(portfolio)
    .execute(pool)
    .await
    .unwrap();
}

async fn launch(f: &Fixture, body: Value) {
    let reply = site(f, "POST", "/api/v1/transactions", Some(body)).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
}

async fn income(f: &Fixture, body: Value) {
    let reply = site(f, "POST", "/api/v1/income", Some(body)).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
}

/// O livro de 2025: FORT3 comprada e com dividendo; FAKE11 comprada em
/// janeiro e metade vendida com lucro em maio (DARF 6015).
async fn b3_book(f: &Fixture) {
    let fort = add_by_app(
        f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 0 }),
    )
    .await;
    let fake = add_by_app(
        f,
        json!({ "asset_class": "br_reits", "symbol": "FAKE11", "quantity": 0 }),
    )
    .await;
    launch(f, json!({ "asset_id": fort, "kind": "buy", "trade_date": "2025-01-10", "quantity": 100, "unit_price": 10 })).await;
    launch(f, json!({ "asset_id": fake, "kind": "buy", "trade_date": "2025-01-10", "quantity": 100, "unit_price": 100 })).await;
    launch(f, json!({ "asset_id": fake, "kind": "sell", "trade_date": "2025-05-20", "quantity": 50, "unit_price": 120 })).await;
    income(f, json!({ "asset_id": fort, "kind": "dividend", "pay_date": "2025-04-15", "amount_per_unit": 0.5, "quantity": 100 })).await;
    income(f, json!({ "asset_id": fake, "kind": "reit_income", "pay_date": "2025-02-14", "amount_per_unit": 1, "quantity": 100 })).await;
}

/// Uma ação dos EUA (fictícia) comprada em dólar em 2025, com dividendo.
async fn abroad_book(db: &Database, pool: &PgPool, user: Uuid, portfolio: &str) {
    let id = Uuid::new_v4();
    sqlx::query(
        "insert into assets (id, user_id, portfolio_id, asset_class, symbol, display_name, quantity, listed_on_b3, tax_instrument)
         values ($1, $2, $3::uuid, 'intl_stocks', 'XMPL', 'Exemplo Ficticio Inc.', 0, false, 'unsupported')",
    )
    .bind(id)
    .bind(user)
    .bind(portfolio)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into transactions (id, user_id, portfolio_id, asset_id, symbol, asset_class, display_name, kind,
                                   trade_date, quantity, unit_price, currency, fx_rate)
         select gen_random_uuid(), a.user_id, a.portfolio_id, a.id, a.symbol, a.asset_class, a.display_name,
                'buy', '2025-03-10', 10, 100, 'USD', 5
           from assets a where a.id = $1",
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into income_events (id, user_id, portfolio_id, asset_id, symbol, display_name, kind, pay_date,
                                    amount_per_unit, quantity, gross, withholding, net, source)
         select gen_random_uuid(), a.user_id, a.portfolio_id, a.id, a.symbol, a.display_name, 'dividend',
                '2025-06-13', 50, 1, 50, 15, 35, 'manual'
           from assets a where a.id = $1",
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
    db.store
        .upsert_tax_ptax(&[
            (
                date!(2025 - 03 - 10),
                Ptax {
                    buy: dec!(4.99),
                    sell: dec!(5.00),
                },
            ),
            (
                date!(2025 - 06 - 13),
                Ptax {
                    buy: dec!(5.39),
                    sell: dec!(5.40),
                },
            ),
        ])
        .await
        .unwrap();
}

fn by<'a>(list: &'a Value, key: &str, value: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|item| item[key] == value)
        .unwrap_or_else(|| panic!("sem {key} = {value} em {list}"))
}

#[tokio::test]
async fn the_tax_return_brings_the_sheets_with_the_public_cnpj_and_no_document() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    let pool = PgPool::connect(&db.url).await.unwrap();

    // Sem nada no livro: as fichas vazias, sem falhar.
    let empty = ok(&f, "get_tax_return", json!({ "year": 2025 })).await;
    assert_eq!(empty["assets"], json!([]), "{empty}");
    assert_eq!(empty["exempt_income"], json!([]));
    assert_eq!(empty["variable_income"], json!([]));
    assert_eq!(empty["darfs"], json!([]));
    assert_eq!(empty["truncated"], json!([]));

    registry(&pool).await;
    b3_book(&f).await;
    let portfolio = ok(&f, "get_portfolio", json!({})).await;
    let portfolio_id = portfolio["portfolios"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    broker(&pool, user, &portfolio_id).await;
    abroad_book(&db, &pool, user, &portfolio_id).await;

    let sheets = ok(&f, "get_tax_return", json!({ "year": 2025 })).await;
    assert_eq!(sheets["year"], 2025, "{sheets}");
    assert_eq!(sheets["exercise"], 2026);
    assert!(sheets["taxpayer"].is_string());

    // Bens e Direitos: o CNPJ do emissor pelo cadastro da CVM.
    let fort = by(&sheets["assets"], "symbol", "FORT3");
    assert_eq!(fort["cnpj"], COMPANY_CNPJ);
    assert_eq!(fort["issuer"], "EMPRESA FICTICIA S.A.");
    assert_eq!(fort["cnpj_source"], "cvm_company");
    assert_eq!(fort["country_code"], "105");
    assert_eq!(fort["listed"], true);
    assert_eq!(fort["group"], "03");
    assert_eq!(fort["previous"], Value::Null);
    assert_eq!(fort["current"]["quantity"], 100.0);
    assert_eq!(fort["current"]["total_cost"], 1000.0);
    let fake = by(&sheets["assets"], "symbol", "FAKE11");
    assert_eq!(fake["cnpj"], FUND_CNPJ);
    assert_eq!(fake["group"], "07");
    assert_eq!(fake["current"]["quantity"], 50.0);
    assert_eq!(sheets["counts"]["assets"], 2);

    // Rendimentos isentos por fonte pagadora, com o CNPJ de quem pagou.
    let payers: Vec<&Value> = sheets["exempt_income"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|line| line["by_payer"].as_array().unwrap())
        .collect();
    let company = payers
        .iter()
        .find(|p| p["symbols"] == json!(["FORT3"]))
        .unwrap();
    assert_eq!(company["cnpj"], COMPANY_CNPJ);
    assert_eq!(company["net"], 50.0);
    let fund = payers
        .iter()
        .find(|p| p["symbols"] == json!(["FAKE11"]))
        .unwrap();
    assert_eq!(fund["cnpj"], FUND_CNPJ);
    assert_eq!(fund["name"], "FUNDO FICTICIO FII");

    // A renda variável de maio (FII: lucro de R$ 1.000, 20%) e o DARF do mês.
    let months: Vec<i64> = sheets["variable_income"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["month"].as_i64().unwrap())
        .collect();
    assert!(months.contains(&5), "{months:?}");
    let may = sheets["variable_income"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["month"] == 5)
        .unwrap();
    assert_eq!(may["real_estate_fund"]["result"], 1000.0, "{may}");
    assert_eq!(may["real_estate_fund"]["tax"], 200.0);
    let darf = &sheets["darfs"][0];
    assert_eq!(darf["month"], 5, "{sheets}");
    assert_eq!(darf["code"], "6015");
    assert_eq!(darf["due_date"], "2025-06-30");
    assert_eq!(darf["paid"], Value::Null);
    assert!(sheets["darf_total"].as_f64().unwrap() > 0.0);
    assert!(sheets["year_end"].is_object());

    // O exterior (Lei 14.754): o bem no país 249 e o provento do ano.
    let abroad = &sheets["abroad"];
    let xmpl = by(&abroad["assets"], "symbol", "XMPL");
    assert_eq!(xmpl["country_code"], "249", "{abroad}");
    assert_eq!(xmpl["current"]["cost"], 5000.0);
    assert_eq!(abroad["incomes"][0]["symbol"], "XMPL");
    assert_eq!(abroad["incomes"][0]["name"], "Exemplo Ficticio Inc.");
    assert!(abroad["summary"].is_object());
    assert_eq!(abroad["counts"]["assets"], 1);

    // O CNPJ público da empresa sai; documento nenhum sai.
    let text = sheets.to_string();
    assert!(text.contains(COMPANY_CNPJ));
    let lower = text.to_lowercase();
    for secret in [
        CPF,
        "12345678909",
        BROKER_CNPJ,
        "98765432000110",
        ACCOUNT,
        "corretora ficticia",
        "cpf",
        EMAIL,
    ] {
        assert!(
            !lower.contains(&secret.to_lowercase()),
            "{secret} em {text}"
        );
    }
    // Nem em get_taxes, que segue sem CNPJ nenhum.
    let taxes = ok(&f, "get_taxes", json!({ "year": 2025 })).await;
    let taxes = taxes.to_string().to_lowercase();
    for secret in ["cnpj", "cpf", COMPANY_CNPJ, BROKER_CNPJ, EMAIL] {
        assert!(!taxes.contains(secret), "{secret} em {taxes}");
    }

    // O corte: um item por lista, com o nome da que foi cortada e o total.
    let cut = ok(&f, "get_tax_return", json!({ "year": 2025, "limit": 1 })).await;
    assert_eq!(cut["assets"].as_array().unwrap().len(), 1);
    assert_eq!(cut["counts"]["assets"], 2);
    assert!(cut["truncated"]
        .as_array()
        .unwrap()
        .contains(&json!("assets")));
    // Pela carteira: o titular dela (o "Eu").
    let same = ok(
        &f,
        "get_tax_return",
        json!({ "year": 2025, "portfolio": portfolio["portfolios"][0]["name"] }),
    )
    .await;
    assert_eq!(same["assets"], sheets["assets"]);
}

#[tokio::test]
async fn the_tax_return_refuses_what_it_cannot_answer() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;

    // Sem ano: o que se declara agora, um ano com regra.
    let now = ok(&f, "get_tax_return", json!({})).await;
    let year = now["year"].as_i64().unwrap();
    assert!(now["covered_years"]
        .as_array()
        .unwrap()
        .contains(&json!(year)));
    assert_eq!(now["exercise"].as_i64().unwrap(), year + 1);
    assert!(now["note"].as_str().unwrap().contains("Bens e Direitos"));

    assert!(refused(&f, "get_tax_return", json!({ "year": 2019 }))
        .await
        .contains("regra de IR"));
    assert!(
        refused(&f, "get_tax_return", json!({ "portfolio": "Outra" }))
            .await
            .contains("não encontrada")
    );
    for limit in [0, 501] {
        assert!(refused(&f, "get_tax_return", json!({ "limit": limit }))
            .await
            .contains("limit vai de 1 a 500"));
    }
    assert!(refused(&f, "get_tax_return", json!({ "cpf": "x" }))
        .await
        .contains("Argumentos inválidos"));
}

#[tokio::test]
async fn get_taxes_brings_the_late_charge_of_the_page() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    // Lucro de R$ 3.000 em ações em maio de 2025 (vendas de R$ 30 mil): DARF
    // 6015 de R$ 448,50 que venceu em 30/06/2025.
    let fort = add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 0 }),
    )
    .await;
    launch(&f, json!({ "asset_id": fort, "kind": "buy", "trade_date": "2025-02-03", "quantity": 1000, "unit_price": 27 })).await;
    launch(&f, json!({ "asset_id": fort, "kind": "sell", "trade_date": "2025-05-20", "quantity": 1000, "unit_price": 30 })).await;
    // Parte da Selic (fictícia): o resto falta.
    db.store
        .upsert_tax_selic(&[
            (date!(2025 - 06 - 01), dec!(1.10)),
            (date!(2025 - 07 - 01), dec!(1.28)),
            (date!(2025 - 08 - 01), dec!(1.16)),
        ])
        .await
        .unwrap();

    let taxes = ok(&f, "get_taxes", json!({ "year": 2025 })).await;
    let darf = &taxes["unpaid_darfs"][0];
    assert_eq!(darf["month"], 5, "{taxes}");
    assert_eq!(darf["amount"], 448.5);
    assert_eq!(darf["overdue"], true);
    let late = &darf["late"];
    assert_eq!(late["principal"], 448.5);
    // Bem mais de 61 dias: a multa no teto de 20%.
    assert_eq!(late["penalty_rate"], 0.2);
    assert_eq!(late["penalty"], 89.7);
    assert_eq!(late["selic_months"][0]["rate"], 1.28);
    assert!(taxes["note"].as_str().unwrap().contains("Sicalc"));

    // A mesma conta da calculadora da página, pago hoje.
    let page = site(&f, "GET", "/api/v1/tax/darfs/2025/5/late?code=6015", None).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    for key in [
        "pay_date",
        "days_late",
        "penalty",
        "interest_rate",
        "interest",
        "total",
        "missing_selic",
        "selic_months",
    ] {
        let mine = if key == "pay_date" {
            &late["pay_on"]
        } else {
            &late[key]
        };
        assert_eq!(*mine, page.body[key], "{key}");
    }
    assert!(!late["missing_selic"].as_array().unwrap().is_empty());
    assert_eq!(late["total"], Value::Null);

    // Pago, sai da lista.
    let paid = site(
        &f,
        "POST",
        "/api/v1/tax/darfs/2025/5/paid",
        Some(json!({ "code": "6015" })),
    )
    .await;
    assert_eq!(paid.status, StatusCode::OK, "{}", paid.text);
    let after = ok(&f, "get_taxes", json!({ "year": 2025 })).await;
    assert_eq!(after["unpaid_darfs"], json!([]));
}

/// O DARF do mês corrente ainda não venceu (vence no fim do mês seguinte):
/// entra na lista sem atraso, e a Selic nem é lida. As datas saem de hoje.
#[tokio::test]
async fn get_taxes_lists_the_darf_not_due_yet_without_a_late_charge() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    let fort = add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 0 }),
    )
    .await;
    let today = day(0);
    launch(&f, json!({ "asset_id": fort, "kind": "buy", "trade_date": day(-40), "quantity": 1000, "unit_price": 27 })).await;
    launch(&f, json!({ "asset_id": fort, "kind": "sell", "trade_date": today, "quantity": 1000, "unit_price": 30 })).await;
    let (year, month) = (&today[..4], &today[5..7]);

    let taxes = ok(
        &f,
        "get_taxes",
        json!({ "year": year.parse::<i32>().unwrap() }),
    )
    .await;
    let darf = &taxes["unpaid_darfs"][0];
    assert_eq!(darf["month"], month.parse::<u8>().unwrap(), "{taxes}");
    assert_eq!(darf["amount"], 448.5);
    assert_eq!(darf["overdue"], false);
    assert_eq!(darf["late"], Value::Null);
    assert!(darf["due_date"].as_str().unwrap() > today.as_str());
}
