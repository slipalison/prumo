//! A renda fixa e o Tesouro pelo MCP (docs/mcp.md, "Renda fixa e Tesouro"):
//! `add_to_portfolio` com a renda fixa por valor, o título do Tesouro Direto
//! e o Treasury americano, pela regra da tela, no histórico e com o
//! "Desfazer" — que tira o ativo, o livro da adição e os cupons gerados do
//! Treasury, e não passa por cima de um lançamento da pessoa. O Treasury vem
//! de uma fonte falsa (o Fiscal Data escrito à mão). Ativos fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use common::mcp::*;
use common::*;
use prumo::auth::{AccessAuthenticator, Authenticator};
use prumo::domain::income::today_in_brazil;
use prumo::domain::us_treasury::{shift_months, Curve, CurveKind, Security, SecurityKind};
use prumo::mcp::McpSettings;
use prumo::quotes::Quote;
use prumo::store::Store;
use prumo::us_treasury::sources::{Download, SourceError, UsTreasurySource, Validators};
use prumo::us_treasury::UsTreasuryService;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::{Date, Duration, OffsetDateTime};

const NOTE: &str = "91282CZZ7";
/// Um CUSIP válido que a fonte não conhece.
const UNKNOWN: &str = "912810ZZ4";

/// O Fiscal Data falso: a Note fictícia e as curvas dos últimos dias; fora
/// do ar quando `down`.
struct FakeSource {
    securities: HashMap<String, Security>,
    curves: Vec<Curve>,
    down: bool,
}

#[async_trait]
impl UsTreasurySource for FakeSource {
    async fn security(&self, cusip: &str) -> Result<Option<Security>, SourceError> {
        if self.down {
            return Err(SourceError::Unavailable("fiscal data fora do ar".into()));
        }
        Ok(self.securities.get(cusip).cloned())
    }

    async fn ref_cpi(
        &self,
        _cusip: &str,
        _from: Date,
        _to: Date,
    ) -> Result<Vec<(Date, Decimal)>, SourceError> {
        Ok(Vec::new())
    }

    async fn cpi_u(&self) -> Result<Vec<(Date, Decimal)>, SourceError> {
        Ok(Vec::new())
    }

    async fn curve_year(
        &self,
        kind: CurveKind,
        year: i32,
        _cached: &Validators,
    ) -> Result<Download<Vec<Curve>>, SourceError> {
        let body = self
            .curves
            .iter()
            .filter(|c| c.kind == kind && c.date.year() == year)
            .cloned()
            .collect();
        Ok(Download::Fresh {
            body,
            validators: Validators::default(),
        })
    }
}

fn today() -> Date {
    today_in_brazil(OffsetDateTime::now_utc())
}

/// Uma Note fictícia de 5 anos que vence daqui a ~3 anos, dia 15.
fn note() -> Security {
    let maturity = Date::from_calendar_date(today().year() + 3, time::Month::June, 15).unwrap();
    let dated = shift_months(maturity, -60).unwrap();
    Security {
        cusip: NOTE.into(),
        kind: SecurityKind::Note,
        coupon_rate: dec!(4.5),
        issue_date: dated,
        dated_date: dated,
        first_coupon: shift_months(dated, 6),
        maturity,
        ref_cpi_base: None,
        term: "5-Year".into(),
    }
}

fn nominal(day: Date) -> Curve {
    Curve {
        kind: CurveKind::Nominal,
        date: day,
        points: vec![
            (1.0 / 12.0, 4.30),
            (0.5, 4.50),
            (1.0, 4.60),
            (2.0, 4.70),
            (5.0, 4.90),
            (10.0, 5.00),
            (30.0, 5.40),
        ],
    }
}

fn source(down: bool) -> Arc<FakeSource> {
    let curves = (1..12)
        .map(|k| nominal(today() - Duration::days(k)))
        .collect();
    Arc::new(FakeSource {
        securities: HashMap::from([(NOTE.to_owned(), note())]),
        curves,
        down,
    })
}

/// O dólar guardado de hoje.
async fn dollar(store: &Store, price: Decimal) {
    store
        .upsert_quote(
            &Quote {
                symbol: "USDBRL=X".into(),
                price,
                currency: "BRL".into(),
                name: Some("USD/BRL".into()),
                traded_at: Some(OffsetDateTime::now_utc()),
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
}

/// O app de teste com o MCP ligado e o Treasury pela fonte falsa: o mesmo
/// Access falso do `fixture`, com o roteador refeito.
async fn fixture_with_treasury(db: &Database, down: bool) -> Fixture {
    let mut f = fixture(db, 100).await;
    let certs = format!("{}/cdn-cgi/access/certs", f.issuer);
    let access = |aud: &str| {
        AccessAuthenticator::with_endpoints(&f.issuer, &certs, aud, reqwest::Client::new())
    };
    let site: Arc<dyn Authenticator> = Arc::new(access(SITE_AUD));
    let app = app_with_auth(&db.store, site, FakeQuotes::with_market(), ".");
    let service = Arc::new(UsTreasuryService::new(db.store.clone(), source(down)));
    let settings = McpSettings {
        auth: Some(Arc::new(access(MCP_AUD).header_only())),
        public_url: Some(format!("https://{HOST}/mcp")),
        public_host: Some(HOST.to_owned()),
        app_url: Some("https://app.prumo.test".to_owned()),
        writes_per_minute: 100,
        missing: Vec::new(),
    };
    let state = app
        .state
        .with_us_treasury_service(service)
        .with_mcp(settings);
    f.router = prumo::http::public_router(state, ".");
    f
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

/// Os ativos da carteira, pela tela.
async fn assets(f: &Fixture) -> Vec<Value> {
    let portfolio = site(f, "GET", "/api/v1/portfolio", None).await;
    portfolio.body["assets"].as_array().cloned().unwrap()
}

/// Quantas linhas uma consulta conta.
async fn count(url: &str, sql: &'static str) -> i64 {
    let pool = sqlx::PgPool::connect(url).await.unwrap();
    let (n,): (i64,) = sqlx::query_as(sql).fetch_one(&pool).await.unwrap();
    n
}

/// Quantos cupons gerados o ativo tem.
async fn coupons_of(url: &str, asset: &str) -> i64 {
    let pool = sqlx::PgPool::connect(url).await.unwrap();
    let (n,): (i64,) = sqlx::query_as(
        "select count(*) from income_events where source = 'us_treasury' and asset_id = $1",
    )
    .bind(uuid::Uuid::parse_str(asset).unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    n
}

#[tokio::test]
async fn fixed_income_by_value_and_the_treasury_bond_are_added_and_undone() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;

    // Renda fixa por valor: nome, valor de hoje e o aplicado.
    let cdb = ok(
        &f,
        "add_to_portfolio",
        json!({ "asset_class": "fixed_income", "name": " CDB Fictício 2030 ",
                "amount": 10500, "invested": 10000 }),
    )
    .await;
    assert_eq!(cdb["changed"], true, "{cdb}");
    assert_eq!(cdb["name"], "CDB Fictício 2030");
    assert_eq!(cdb["symbol"], Value::Null);
    assert_eq!(cdb["market"], "manual");
    assert_eq!(cdb["asset_class"], "fixed_income");
    assert_eq!(cdb["quantity"], 10500.0);
    assert_eq!(cdb["cost_basis"], 10000.0);
    assert!(cdb["message"]
        .as_str()
        .unwrap()
        .contains("Nenhum aporte foi registrado"));
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "add_asset");
    assert_eq!(history[0]["after"]["name"], "CDB Fictício 2030");
    assert_eq!(history[0]["can_undo"], true, "{}", history[0]);

    // No exterior também; sem o aplicado, custo desconhecido.
    let abroad = ok(
        &f,
        "add_to_portfolio",
        json!({ "asset_class": "intl_fixed_income", "name": "Fundo de renda fixa fictício",
                "amount": 2000 }),
    )
    .await;
    assert_eq!(abroad["asset_class"], "intl_fixed_income");
    assert_eq!(abroad["cost_basis"], Value::Null);

    // Tesouro Direto: a chave da busca, centésimos e o preço médio.
    let bond = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "td-ipca-20350515", "quantity": 1.5, "average_price": 3000 }),
    )
    .await;
    assert_eq!(bond["changed"], true, "{bond}");
    assert_eq!(bond["symbol"], "TD-IPCA-20350515");
    assert_eq!(bond["market"], "treasury");
    assert_eq!(bond["asset_class"], "fixed_income");
    assert_eq!(bond["quantity"], 1.5);
    assert_eq!(bond["average_price"], 3000.0);
    assert!(refused(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "TD-IPCA-20350515", "market": "treasury" })
    )
    .await
    .contains("já está na carteira"));
    assert_eq!(assets(&f).await.len(), 3);

    // As recusas: o que não vale para cada tipo e o que falta.
    for (arguments, hint) in [
        (json!({ "name": "Sem classe", "amount": 1 }), "asset_class"),
        (
            json!({ "asset_class": "br_stocks", "name": "x", "amount": 1 }),
            "asset_class",
        ),
        (
            json!({ "asset_class": "fixed_income", "amount": 1 }),
            "nome",
        ),
        (
            json!({ "asset_class": "fixed_income", "name": "x", "quantity": 1 }),
            "quantity",
        ),
        (
            json!({ "asset_class": "fixed_income", "name": "x", "face_value": 100 }),
            "face_value",
        ),
        (json!({ "market": "b3" }), "symbol"),
        (
            json!({ "symbol": "TD-IPCA-20350515", "amount": 1 }),
            "amount",
        ),
        (
            json!({ "symbol": "TD-PRE-20300101", "asset_class": "br_stocks" }),
            "fixed_income",
        ),
        (
            json!({ "symbol": "TD-PRE-20300101", "bring_study_answers": true }),
            "bring_study_answers",
        ),
        (json!({ "symbol": "FORT3", "name": "x" }), "name"),
        (json!({ "symbol": "FORT3", "fx_rate": 5 }), "fx_rate"),
        (
            json!({ "symbol": "VOO", "asset_class": "intl_fixed_income" }),
            "us_treasury",
        ),
        (
            json!({ "asset_class": "fixed_income", "name": "x", "amount": 1, "cpf": "1" }),
            "cpf",
        ),
    ] {
        let text = refused(&f, "add_to_portfolio", arguments.clone()).await;
        assert!(text.contains(hint), "{arguments}: {text}");
    }

    // O desfazer tira cada um, com o livro da adição.
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(
        undone["message"],
        "Desfeito: TD-IPCA-20350515 saiu da carteira Minha carteira."
    );
    let reply = undo_by_app(&f, &change_id(&cdb)).await;
    assert_eq!(reply.body["reason"], Value::Null, "{}", reply.text);
    let names: Vec<String> = assets(&f)
        .await
        .iter()
        .map(|a| a["display_name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, vec!["Fundo de renda fixa fictício".to_owned()]);
    assert_eq!(
        count(
            &db.url,
            "select count(*) from transactions where asset_id is null"
        )
        .await,
        0
    );
}

#[tokio::test]
async fn the_us_treasury_is_bought_and_undone_with_its_coupons() {
    let db = database().await;
    dollar(&db.store, dec!(5)).await;
    let f = fixture_with_treasury(&db, false).await;
    switch_on(&f).await;

    // Recusas antes de buscar: o que não vale e o CUSIP inválido ou desconhecido.
    for (arguments, hint) in [
        (json!({ "symbol": NOTE, "quantity": 10 }), "quantity"),
        (json!({ "symbol": NOTE, "amount": 10 }), "amount"),
        (
            json!({ "symbol": NOTE, "asset_class": "fixed_income" }),
            "intl_fixed_income",
        ),
        (
            json!({ "symbol": NOTE, "purchase_date": "15/06/2025" }),
            "AAAA-MM-DD",
        ),
        (
            json!({ "symbol": "91282CZZ8", "market": "us_treasury" }),
            "dígito verificador",
        ),
        (json!({ "symbol": UNKNOWN }), "não tem título"),
        (
            json!({ "symbol": NOTE, "face_value": 150 }),
            "múltiplos de US$ 100",
        ),
    ] {
        let text = refused(&f, "add_to_portfolio", arguments.clone()).await;
        assert!(text.contains(hint), "{arguments}: {text}");
    }

    // A compra há ~200 dias: o livro com a compra e os cupons gerados.
    let bought_on = today() - Duration::days(200);
    let added = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": NOTE.to_lowercase(), "face_value": 5000,
                "purchase_date": bought_on.to_string(), "purchase_price": 99.5,
                "fx_rate": 5.2 }),
    )
    .await;
    assert_eq!(added["changed"], true, "{added}");
    assert_eq!(added["symbol"], NOTE);
    assert_eq!(added["market"], "us_treasury");
    assert_eq!(added["asset_class"], "intl_fixed_income");
    assert_eq!(added["quantity"], 50.0);
    assert_eq!(added["currency"], "USD");
    assert!(added["message"]
        .as_str()
        .unwrap()
        .contains("A compra foi registrada no livro"));
    let asset = added["asset_id"].as_str().unwrap().to_owned();
    assert!(coupons_of(&db.url, &asset).await > 0, "cupons gerados");
    let history = changes(&f).await;
    assert_eq!(history[0]["action"], "add_asset");
    assert_eq!(history[0]["after"]["quantity"], "50");
    // A compra e os cupons que o Prumo gerou não seguram o desfazer.
    assert_eq!(history[0]["can_undo"], true, "{}", history[0]);
    assert_eq!(history[0]["blocked"], Value::Null);
    assert!(refused(&f, "add_to_portfolio", json!({ "symbol": NOTE }))
        .await
        .contains("já está na carteira"));

    // O desfazer tira o ativo, a compra e os cupons, sem órfão.
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert!(assets(&f).await.is_empty());
    assert_eq!(
        count(
            &db.url,
            "select count(*) from income_events where source = 'us_treasury'"
        )
        .await,
        0
    );
    assert_eq!(count(&db.url, "select count(*) from transactions").await, 0);

    // Sem compra (só o título): nada no livro; um lançamento da pessoa
    // depois segura o desfazer.
    let bare = ok(&f, "add_to_portfolio", json!({ "symbol": NOTE })).await;
    assert_eq!(bare["quantity"], 0.0, "{bare}");
    assert!(bare["message"]
        .as_str()
        .unwrap()
        .contains("Nenhuma compra foi registrada"));
    let bought = site(
        &f,
        "POST",
        "/api/v1/transactions",
        Some(json!({ "asset_id": bare["asset_id"], "kind": "buy",
                     "trade_date": today().to_string(), "quantity": 10,
                     "unit_price": 100, "currency": "USD", "fx_rate": 5 })),
    )
    .await;
    assert!(bought.status.is_success(), "{}", bought.text);
    let reply = undo_by_app(&f, &change_id(&bare)).await;
    assert_eq!(reply.body["reason"], "has_records", "{}", reply.text);
    assert_eq!(assets(&f).await.len(), 1);
}

#[tokio::test]
async fn the_us_treasury_source_down_fails_without_saving() {
    let db = database().await;
    let f = fixture_with_treasury(&db, true).await;
    switch_on(&f).await;
    let text = refused(
        &f,
        "add_to_portfolio",
        json!({ "symbol": NOTE, "market": "us_treasury" }),
    )
    .await;
    assert!(text.contains("O Tesouro americano não respondeu"), "{text}");
    assert!(assets(&f).await.is_empty());
    assert!(changes(&f).await.is_empty());
    assert!(outcomes(&f).await.iter().any(|o| o == "failed"));
}
