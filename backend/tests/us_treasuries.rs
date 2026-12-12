//! O Treasury americano de ponta a ponta, contra um Postgres de verdade e
//! fontes falsas com respostas escritas à mão: a consulta pelo CUSIP, o
//! cadastro com a compra (custo em reais pelo câmbio do dia), o preço do dia
//! pela curva, o histórico, os cupons na Renda e na Agenda sem a retenção de
//! 30%, o vencimento na Agenda, a estimativa e a folha do ativo. E o cliente
//! HTTP de verdade contra um servidor de mentira (download condicional).
//!
//! As datas são relativas a hoje: os handlers usam o relógio de verdade.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::auth::DevAuthenticator;
use prumo::domain::income::today_in_brazil;
use prumo::domain::tax::abroad::Ptax;
use prumo::domain::us_treasury::ref_cpi::{reference_cpi, RefCpiOrigin};
use prumo::domain::us_treasury::{
    index_ratio, shift_months, Curve, CurveKind, Security, SecurityKind, ValuationError,
};
use prumo::http::{AppState, BuildInfo};
use prumo::live::LiveQuotes;
use prumo::quotes::Quote;
use prumo::service::QuoteService;
use prumo::store::Store;
use prumo::us_treasury::sources::{
    Download, SourceError, TreasuryOpenData, UsTreasurySource, Validators,
};
use prumo::us_treasury::UsTreasuryService;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::{Date, Duration, OffsetDateTime};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const NOTE: &str = "91282CZZ7";
const BILL: &str = "912797ZZ3";
const TIPS: &str = "91282CYY1";
const FRN: &str = "91282CXX4";

/// As fontes falsas: títulos, curvas e CPI escritos à mão, e quantas vezes
/// cada coisa foi pedida.
#[derive(Default)]
struct FakeSource {
    securities: HashMap<String, Security>,
    curves: Mutex<Vec<Curve>>,
    cpi: Mutex<BTreeMap<Date, Decimal>>,
    curve_calls: Mutex<usize>,
    /// O CPI-U do BLS; `None` é o BLS fora do ar.
    cpi_u: Mutex<Option<Vec<(Date, Decimal)>>>,
    cpi_u_calls: Mutex<usize>,
}

#[async_trait]
impl UsTreasurySource for FakeSource {
    async fn security(&self, cusip: &str) -> Result<Option<Security>, SourceError> {
        if cusip == FRN {
            return Err(SourceError::Unsupported(
                "FRN (taxa flutuante) nao e coberto".into(),
            ));
        }
        Ok(self.securities.get(cusip).cloned())
    }

    async fn ref_cpi(
        &self,
        _cusip: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<(Date, Decimal)>, SourceError> {
        Ok(self
            .cpi
            .lock()
            .unwrap()
            .range(from..=to)
            .map(|(d, c)| (*d, *c))
            .collect())
    }

    async fn cpi_u(&self) -> Result<Vec<(Date, Decimal)>, SourceError> {
        *self.cpi_u_calls.lock().unwrap() += 1;
        self.cpi_u
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| SourceError::Unavailable("bls fora do ar".into()))
    }

    async fn curve_year(
        &self,
        kind: CurveKind,
        year: i32,
        _cached: &Validators,
    ) -> Result<Download<Vec<Curve>>, SourceError> {
        *self.curve_calls.lock().unwrap() += 1;
        let body = self
            .curves
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.kind == kind && c.date.year() == year)
            .cloned()
            .collect();
        Ok(Download::Fresh {
            body,
            validators: Validators {
                etag: Some(format!("\"{year}\"")),
                last_modified: None,
            },
        })
    }
}

fn today() -> Date {
    today_in_brazil(OffsetDateTime::now_utc())
}

/// Um dia útil antes de hoje (a curva sai depois do fechamento).
fn last_business_day() -> Date {
    let mut day = today() - Duration::days(1);
    while matches!(
        day.weekday(),
        time::Weekday::Saturday | time::Weekday::Sunday
    ) {
        day -= Duration::days(1);
    }
    day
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

/// Um Bill fictício que vence em 20 dias.
fn bill() -> Security {
    Security {
        cusip: BILL.into(),
        kind: SecurityKind::Bill,
        coupon_rate: Decimal::ZERO,
        issue_date: today() - Duration::days(70),
        dated_date: today() - Duration::days(70),
        first_coupon: None,
        maturity: today() + Duration::days(20),
        ref_cpi_base: None,
        term: "13-Week".into(),
    }
}

/// Um TIPS fictício de 10 anos, emitido há um ano.
fn tips() -> Security {
    let maturity = Date::from_calendar_date(today().year() + 9, time::Month::July, 15).unwrap();
    let dated = shift_months(maturity, -120).unwrap();
    Security {
        cusip: TIPS.into(),
        kind: SecurityKind::Tips,
        coupon_rate: dec!(2),
        issue_date: dated + Duration::days(15),
        dated_date: dated,
        first_coupon: shift_months(dated, 6),
        maturity,
        ref_cpi_base: Some(dec!(300)),
        term: "10-Year".into(),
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

fn real(day: Date) -> Curve {
    Curve {
        kind: CurveKind::Real,
        date: day,
        points: vec![(5.0, 2.60), (10.0, 2.90), (30.0, 3.20)],
    }
}

fn source() -> Arc<FakeSource> {
    let mut securities = HashMap::new();
    for security in [note(), bill(), tips()] {
        securities.insert(security.cusip.clone(), security);
    }
    let last = last_business_day();
    let curves = (0..10)
        .map(|k| last - Duration::days(k))
        .flat_map(|d| [nominal(d), real(d)])
        .collect();
    // CPI fictício crescendo devagar desde a dated date do TIPS.
    let start = tips().dated_date;
    let cpi = (0..((today() - start).whole_days() + 60))
        .map(|k| {
            (
                start + Duration::days(k),
                (dec!(300) + Decimal::from(k) * dec!(0.01)).round_dp(5),
            )
        })
        .collect();
    Arc::new(FakeSource {
        securities,
        curves: Mutex::new(curves),
        cpi: Mutex::new(cpi),
        ..FakeSource::default()
    })
}

/// O app com o serviço do Treasury ligado às fontes falsas.
fn app_with(
    store: &Store,
    email: &str,
    fake: Arc<FakeSource>,
) -> (TestApp, Arc<UsTreasuryService>) {
    let live = LiveQuotes::new(store.clone());
    let quotes = Arc::new(QuoteService::new(
        store.clone(),
        FakeQuotes::with_market(),
        Arc::clone(&live),
    ));
    let service = Arc::new(UsTreasuryService::new(store.clone(), fake).with_live(live));
    let state = AppState::new(
        store.clone(),
        Arc::new(DevAuthenticator::new(email)),
        quotes,
        BuildInfo {
            version: "9.9.9".into(),
            commit: "abc1234".into(),
        },
        None,
    )
    .with_us_treasury_service(Arc::clone(&service));
    let app = TestApp {
        router: prumo::http::public_router(state.clone(), "."),
        ops: prumo::http::operational_router(state.clone()),
        state,
    };
    (app, service)
}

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

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("numero esperado, veio {value}"))
}

#[tokio::test]
async fn us_treasuries_end_to_end() {
    let db = database().await;
    dollar(&db.store, dec!(5)).await;
    let fake = source();
    let (app, service) = app_with(&db.store, "treasury@exemplo.test", Arc::clone(&fake));

    // ---- consulta pelo CUSIP --------------------------------------------
    let invalid = get(&app.router, "/api/v1/us-treasuries/91282CZZ8").await;
    assert_eq!(
        invalid.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        invalid.text
    );
    assert!(invalid.text.contains("digito verificador"));
    let unknown = get(&app.router, "/api/v1/us-treasuries/912810ZZ4").await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(unknown.text.contains("nao tem titulo"));
    let frn = get(&app.router, &format!("/api/v1/us-treasuries/{FRN}")).await;
    assert_eq!(frn.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(frn.text.contains("FRN"));
    let found = get(
        &app.router,
        &format!("/api/v1/us-treasuries/{}", NOTE.to_lowercase()),
    )
    .await;
    assert_eq!(found.status, StatusCode::OK, "{}", found.text);
    assert_eq!(found.body["security"]["kind"], "note");
    assert_eq!(found.body["security"]["coupon_rate"], 4.5);
    // A prévia busca a curva que falta (nenhuma carteira tem Treasury ainda)
    // e já traz a avaliação do dia.
    assert_eq!(
        found.body["unavailable_reason"],
        Value::Null,
        "{}",
        found.text
    );
    assert!(number(&found.body["valuation"]["dirty"]) > 0.0);
    let calls_after_preview = *fake.curve_calls.lock().unwrap();
    assert!(calls_after_preview > 0);
    // A segunda prévia usa o que ficou no banco: nada de rede de novo.
    let again = get(&app.router, &format!("/api/v1/us-treasuries/{NOTE}")).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);
    assert_eq!(*fake.curve_calls.lock().unwrap(), calls_after_preview);

    // ---- cadastro com a compra ------------------------------------------
    let bought_on = today() - Duration::days(200);
    let refused = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "intl_fixed_income", "symbol": NOTE, "treasury": true, "quantity": 1 }),
    )
    .await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(refused.text.contains("us-treasuries"));
    for (body, hint) in [
        (
            json!({ "cusip": NOTE, "face_value": 150 }),
            "multiplos de US$ 100",
        ),
        (
            json!({ "cusip": NOTE, "face_value": 1000, "purchase_date": (today() + Duration::days(1)).to_string() }),
            "futuro",
        ),
        (
            json!({ "cusip": NOTE, "purchase_price": 99 }),
            "valor de face",
        ),
        (
            json!({ "cusip": NOTE, "face_value": 1000, "purchase_price": 99, "purchase_date": "2001-01-02" }),
            "antes da emissao",
        ),
    ] {
        let reply = post(&app.router, "/api/v1/us-treasuries", body).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            reply.text
        );
        assert!(reply.text.contains(hint), "{hint}: {}", reply.text);
    }
    let created = post(
        &app.router,
        "/api/v1/us-treasuries",
        json!({
            "cusip": NOTE,
            "face_value": 5000,
            "purchase_date": bought_on.to_string(),
            "purchase_price": 99.5,
            "fx_rate": 5.2,
            "score_override": 7
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let note_id = created.body["id"].as_str().unwrap().to_owned();
    assert_eq!(created.body["asset_class"], "intl_fixed_income");
    assert_eq!(created.body["treasury"], true);
    assert_eq!(created.body["symbol"], NOTE);
    assert_eq!(created.body["quantity"], 50.0);
    assert_eq!(created.body["currency"], "USD");
    assert_eq!(created.body["price_source"], "quote");
    assert!(created.body["display_name"]
        .as_str()
        .unwrap()
        .starts_with("Treasury Note 4,5% 15/06/"));
    // O custo é o preço sujo (limpo + juros acumulados) × câmbio da compra.
    let cost = number(&created.body["cost_basis"]);
    assert!(
        cost > 50.0 * 99.5 * 5.2 && cost < 50.0 * 101.75 * 5.2,
        "{cost}"
    );
    // Vale o preço da curva × o dólar de hoje.
    let value = number(&created.body["current_value"]);
    assert!(
        value > 50.0 * 95.0 * 5.0 && value < 50.0 * 105.0 * 5.0,
        "{value}"
    );
    let again = post(
        &app.router,
        "/api/v1/us-treasuries",
        json!({ "cusip": NOTE }),
    )
    .await;
    assert_eq!(again.status, StatusCode::CONFLICT);

    // ---- a folha do ativo ------------------------------------------------
    let sheet = get(
        &app.router,
        &format!("/api/v1/assets/{note_id}/us-treasury"),
    )
    .await;
    assert_eq!(sheet.status, StatusCode::OK, "{}", sheet.text);
    let valuation = &sheet.body["valuation"];
    assert_eq!(valuation["rate_source"], "curve");
    assert_eq!(valuation["curve"], "nominal");
    assert_eq!(valuation["date"], last_business_day().to_string());
    let (clean, accrued, dirty) = (
        number(&valuation["clean"]),
        number(&valuation["accrued"]),
        number(&valuation["dirty"]),
    );
    assert!((clean + accrued - dirty).abs() < 1e-6);
    assert!(number(&valuation["yield_percent"]) > 4.6 && number(&valuation["yield_percent"]) < 4.9);
    assert!(number(&valuation["modified_duration"]) > 2.0);
    assert!(number(&valuation["current_yield"]) > 4.0);
    assert_eq!(valuation["index_ratio"], Value::Null);
    assert_eq!(valuation["index_ratio_source"], Value::Null);
    assert_eq!(sheet.body["position"]["face_value"], 5000.0);
    assert_eq!(sheet.body["position"]["maturity_principal_usd"], 5000.0);
    let coupons = sheet.body["coupons"].as_array().unwrap();
    assert_eq!(coupons.len(), 2, "dois cupons em 12 meses");
    for coupon in coupons {
        assert_eq!(coupon["per_lot_usd"], 2.25);
        assert_eq!(coupon["total_usd"], 112.5);
        assert_eq!(coupon["withholding_rate"], 0.0);
    }

    // ---- cupons na Renda, sem retenção ------------------------------------
    let income = get(&app.router, "/api/v1/income").await;
    let coupons: Vec<&Value> = income
        .body
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["source"] == "us_treasury")
        .collect();
    assert!(!coupons.is_empty(), "{}", income.text);
    for coupon in &coupons {
        assert_eq!(coupon["kind"], "interest");
        assert_eq!(coupon["withholding"], 0.0);
        assert_eq!(coupon["net"], coupon["gross"]);
        assert_eq!(coupon["quantity"], 50.0);
    }
    // O que vai cair usa o dólar de hoje: 50 × US$ 2,25 × R$ 5.
    assert!(coupons
        .iter()
        .any(|c| c["status"] == "upcoming" && c["gross"] == 562.5));
    // Na Agenda, o pagamento do cupom.
    let agenda = get(
        &app.router,
        &format!(
            "/api/v1/agenda?from={}&to={}",
            today() - Duration::days(200),
            today() + Duration::days(199)
        ),
    )
    .await;
    assert_eq!(agenda.status, StatusCode::OK, "{}", agenda.text);
    let paid: Vec<&Value> = agenda.body["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "income_payment" && e["income"]["kind"] == "interest")
        .collect();
    assert!(!paid.is_empty(), "{}", agenda.text);
    assert!(paid
        .iter()
        .all(|e| e["income"]["net"] == e["income"]["gross"]));

    // A estimativa da Renda: o contrato dos próximos 12 meses.
    let summary = get(&app.router, "/api/v1/income/summary").await;
    assert_eq!(summary.status, StatusCode::OK, "{}", summary.text);
    let estimated = find(&summary.body["estimate"]["assets"], "asset_id", &note_id);
    assert_eq!(estimated["source"], "us_treasury");
    // 2 cupons × US$ 2,25 × R$ 5 por lote, 50 lotes, ÷ 12 = 93,75 bruto; o
    // líquido desconta os 15% da declaração anual (o cupom não tem retenção
    // nos EUA, mas é tributado aqui): 93,75 × 0,85 = 79,69.
    assert_eq!(estimated["monthly_gross"], 93.75);
    assert_eq!(estimated["monthly"], 79.69);
    // O último cupom pago, por lote: US$ 2,25 × R$ 5, menos os 15%; o dia do
    // cupom é o da data ex e o do pagamento, e data com não há.
    let last = &estimated["last_payment"];
    assert_eq!(last["per_unit_gross"], 11.25, "{estimated}");
    assert_eq!(last["per_unit"], 9.5625);
    assert_eq!(last["record_date"], Value::Null);
    assert_eq!(last["pay_date"], last["ex_date"]);
    assert!(last["pay_date"].as_str().unwrap() <= today().to_string().as_str());

    // ---- apagar um cupom: não volta ---------------------------------------
    let first = coupons[0]["id"].as_str().unwrap().to_owned();
    let gone = delete(&app.router, &format!("/api/v1/income/{first}")).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    let report = service.round(OffsetDateTime::now_utc()).await.unwrap();
    assert!(!report.skipped);
    let after = get(&app.router, "/api/v1/income").await;
    assert!(!after.text.contains(&first));

    // ---- o Bill: desconto, sem cupom, vencimento na Agenda ----------------
    let bill_reply = post(
        &app.router,
        "/api/v1/us-treasuries",
        json!({ "cusip": BILL, "face_value": 1000, "purchase_price": 98.9, "fx_rate": 5.1, "purchase_date": (today() - Duration::days(10)).to_string() }),
    )
    .await;
    assert_eq!(
        bill_reply.status,
        StatusCode::CREATED,
        "{}",
        bill_reply.text
    );
    let bill_id = bill_reply.body["id"].as_str().unwrap().to_owned();
    let bill_sheet = get(
        &app.router,
        &format!("/api/v1/assets/{bill_id}/us-treasury"),
    )
    .await;
    assert_eq!(bill_sheet.body["valuation"]["accrued"], 0.0);
    assert!(bill_sheet.body["valuation"]["discount_rate"]
        .as_f64()
        .is_some());
    assert_eq!(bill_sheet.body["valuation"]["current_yield"], Value::Null);
    assert!(bill_sheet.body["coupons"].as_array().unwrap().is_empty());
    let agenda = get(
        &app.router,
        &format!(
            "/api/v1/agenda?from={}&to={}",
            today(),
            today() + Duration::days(30)
        ),
    )
    .await;
    let maturity = agenda.body["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "maturity")
        .unwrap_or_else(|| panic!("vencimento na agenda: {}", agenda.text));
    assert_eq!(maturity["date"], bill().maturity.to_string());
    assert_eq!(maturity["maturity"]["face_usd"], 1000.0);
    assert_eq!(maturity["maturity"]["principal_usd"], 1000.0);

    // ---- o TIPS: index ratio no custo, na folha e no principal -------------
    let tips_reply = post(
        &app.router,
        "/api/v1/us-treasuries",
        json!({ "cusip": TIPS, "face_value": 2000, "purchase_price": 97, "fx_rate": 5, "purchase_date": (today() - Duration::days(30)).to_string() }),
    )
    .await;
    assert_eq!(
        tips_reply.status,
        StatusCode::CREATED,
        "{}",
        tips_reply.text
    );
    let tips_id = tips_reply.body["id"].as_str().unwrap().to_owned();
    let tips_sheet = get(
        &app.router,
        &format!("/api/v1/assets/{tips_id}/us-treasury"),
    )
    .await;
    let valuation = &tips_sheet.body["valuation"];
    assert_eq!(valuation["curve"], "real");
    let ratio = number(&valuation["index_ratio"]);
    assert!(ratio > 1.0, "{ratio}");
    // O Fiscal Data falso tem o CPI do dia: o oficial, sem ir ao BLS.
    assert_eq!(valuation["index_ratio_source"], "official");
    assert_eq!(*fake.cpi_u_calls.lock().unwrap(), 0);
    assert!(
        (number(&valuation["adjusted_clean"]) - number(&valuation["clean"]) * ratio).abs() < 1e-4
    );
    assert!(
        (number(&valuation["value_per_lot"]) - number(&valuation["dirty"]) * ratio).abs() < 1e-4
    );
    assert!(number(&tips_sheet.body["position"]["maturity_principal_usd"]) > 2000.0);

    // ---- a rodada: histórico de preço desde a compra ----------------------
    let report = service.round(OffsetDateTime::now_utc()).await.unwrap();
    assert_eq!(report.priced, 3);
    let days = db
        .store
        .last_price_day(&format!("UST-{NOTE}"))
        .await
        .unwrap();
    assert_eq!(days, Some(last_business_day()));

    // ---- IR do exterior (Lei 14.754): o Treasury entra pela PTAX ----------
    let ptax: Vec<(Date, Ptax)> = (0..=(today() - bought_on).whole_days() + 10)
        .map(|k| {
            (
                bought_on - Duration::days(10) + Duration::days(k),
                Ptax {
                    buy: dec!(4.99),
                    sell: dec!(5.00),
                },
            )
        })
        .collect();
    db.store.upsert_tax_ptax(&ptax).await.unwrap();
    let year = bought_on.year();
    let abroad = get(&app.router, &format!("/api/v1/tax/abroad/{year}")).await;
    assert_eq!(abroad.status, StatusCode::OK, "{}", abroad.text);
    let bond = find(&abroad.body["assets"], "symbol", NOTE);
    assert_eq!(bond["kind"], "treasury");
    assert_eq!(
        (bond["group"].as_str(), bond["code"].as_str()),
        (Some("04"), Some("02"))
    );
    // O custo é o preço sujo da compra pela PTAX de venda (5,00), não pelo
    // câmbio digitado (5,20).
    let held = &bond["current"];
    assert_eq!(held["quantity"], 50.0);
    let cost = number(&held["cost"]);
    assert!(
        cost > 50.0 * 99.5 * 5.0 && cost < 50.0 * 101.75 * 5.0,
        "{cost}"
    );
    assert!(abroad.body["doubts"]
        .as_array()
        .unwrap()
        .contains(&json!("abroad_accrued_interest")));
    for income in abroad.body["incomes"].as_array().unwrap() {
        assert_eq!(income["income"], "treasury_interest");
        assert_eq!(income["foreign_tax"], 0.0);
    }

    // ---- automáticos desligados: os cupons saem ---------------------------
    let user = db.store.ensure_user("treasury@exemplo.test").await.unwrap();
    db.store.set_income_auto(user, false).await.unwrap();
    service.round(OffsetDateTime::now_utc()).await.unwrap();
    let after = get(&app.router, "/api/v1/income").await;
    assert!(!after.text.contains("us_treasury"), "{}", after.text);
}

/// O TIPS 91282CRE3 (dados públicos do título: dated date 15/07/2026, CPI de
/// referência 333,96974 nela) com o CUSIP fictício do teste.
fn tips_2036() -> Security {
    Security {
        cusip: TIPS.into(),
        kind: SecurityKind::Tips,
        coupon_rate: dec!(2.375),
        issue_date: date(2026, 7, 31),
        dated_date: date(2026, 7, 15),
        first_coupon: Some(date(2027, 1, 15)),
        maturity: date(2036, 7, 15),
        ref_cpi_base: Some(dec!(333.96974)),
        term: "10-Year".into(),
    }
}

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, time::Month::try_from(month).unwrap(), day).unwrap()
}

/// 15h em Brasília do dia.
fn afternoon(day: Date) -> OffsetDateTime {
    day.with_hms(18, 0, 0).unwrap().assume_utc()
}

/// O defeito de 02/12/2026: a curva é de 01/12, mas o Fiscal Data só tem o
/// CPI de referência até 30/11. O dia que falta sai da regra do Tesouro com o
/// CPI-U do BLS (os índices de agosto a outubro de 2026 são os publicados);
/// o BLS fora do ar deixa como estava e só é pedido uma vez por dia; o
/// oficial, quando chega, troca o calculado; e o mês cujo CPI-U de M−2 ainda
/// não saiu continua sem índice.
#[tokio::test]
async fn tips_reference_cpi_falls_back_to_the_treasury_rule() {
    let db = database().await;
    let security = tips_2036();
    // O Fiscal Data falso: novembro inteiro pela própria fórmula, nada de
    // dezembro.
    let november: BTreeMap<Date, Decimal> = (1..=30)
        .map(|d| {
            let day = date(2026, 11, d);
            let cpi = reference_cpi(day, dec!(334.980), dec!(336.940)).unwrap();
            (day, cpi)
        })
        .collect();
    assert_eq!(november[&date(2026, 11, 30)], dec!(336.87467));
    let fake = Arc::new(FakeSource {
        securities: HashMap::from([(TIPS.to_owned(), security.clone())]),
        curves: Mutex::new(vec![real(date(2026, 11, 30)), real(date(2026, 12, 1))]),
        cpi: Mutex::new(november),
        ..FakeSource::default()
    });
    let service = UsTreasuryService::new(
        db.store.clone(),
        Arc::clone(&fake) as Arc<dyn UsTreasurySource>,
    );
    let now = afternoon(date(2026, 12, 2));

    // ---- o BLS fora do ar: fica como hoje, sem índice ---------------------
    let valued = service.preview_valuation(&security, now).await.unwrap();
    assert_eq!(valued, Err(ValuationError::MissingIndexRatio));
    assert_eq!(*fake.cpi_u_calls.lock().unwrap(), 1);
    // Na mesma janela de um dia, o BLS não é pedido de novo.
    let again = service
        .preview_valuation(&security, now + Duration::hours(2))
        .await
        .unwrap();
    assert_eq!(again, Err(ValuationError::MissingIndexRatio));
    assert_eq!(*fake.cpi_u_calls.lock().unwrap(), 1);

    // ---- o BLS de volta: o dia sai da fórmula -----------------------------
    *fake.cpi_u.lock().unwrap() = Some(vec![
        (date(2026, 8, 1), dec!(334.980)),
        (date(2026, 9, 1), dec!(336.940)),
        (date(2026, 10, 1), dec!(337.511)),
    ]);
    let later = now + Duration::hours(21);
    let valued = service
        .preview_valuation(&security, later)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(*fake.cpi_u_calls.lock().unwrap(), 2);
    assert_eq!(valued.settle, date(2026, 12, 1));
    // 01/12: o CPI-U de setembro, 336,94000.
    assert_eq!(
        valued.index_ratio,
        index_ratio(dec!(336.94), dec!(333.96974))
    );
    assert_eq!(
        service.ref_cpi_origin(date(2026, 12, 1)).await.unwrap(),
        Some(RefCpiOrigin::Computed)
    );
    // 02/12: 336,940 + 1/31 × 0,571 = 336,958419… → 336,95842.
    let stored = db
        .store
        .us_treasury_ref_cpi(date(2026, 11, 30), date(2026, 12, 2))
        .await
        .unwrap();
    assert_eq!(stored[&date(2026, 12, 2)], dec!(336.95842));
    // O oficial guardado não é tocado pela fórmula.
    assert_eq!(stored[&date(2026, 11, 30)], dec!(336.87467));
    assert_eq!(
        service.ref_cpi_origin(date(2026, 11, 30)).await.unwrap(),
        Some(RefCpiOrigin::Official)
    );

    // ---- o oficial chega e troca o calculado ------------------------------
    // (valor fictício, diferente do calculado, para ver a troca)
    fake.cpi
        .lock()
        .unwrap()
        .insert(date(2026, 12, 1), dec!(336.95));
    assert_eq!(
        service
            .fetch_ref_cpi(TIPS, date(2026, 12, 1))
            .await
            .unwrap(),
        Some(dec!(336.95))
    );
    assert_eq!(
        service.ref_cpi_origin(date(2026, 12, 1)).await.unwrap(),
        Some(RefCpiOrigin::Official)
    );
    // O calculado gravado de novo não volta o dia oficial para a fórmula.
    db.store
        .save_computed_us_treasury_ref_cpi(&[(date(2026, 12, 1), dec!(336.94))], later)
        .await
        .unwrap();
    let valued = service
        .valuation(&security, date(2026, 12, 2))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        valued.index_ratio,
        index_ratio(dec!(336.95), dec!(333.96974))
    );
    assert_eq!(
        service.ref_cpi_origin(date(2026, 12, 1)).await.unwrap(),
        Some(RefCpiOrigin::Official)
    );

    // ---- a compra num dia que o Fiscal Data ainda não tem -----------------
    assert_eq!(
        service
            .fetch_ref_cpi(TIPS, date(2026, 12, 2))
            .await
            .unwrap(),
        Some(dec!(336.95842))
    );

    // ---- janeiro sem o CPI-U de novembro (M−2): sem índice ----------------
    let first_week = real(date(2027, 1, 4));
    fake.curves.lock().unwrap().push(first_week.clone());
    db.store
        .save_us_treasury_curves(&[first_week])
        .await
        .unwrap();
    let january = afternoon(date(2027, 1, 5));
    let valued = service.preview_valuation(&security, january).await.unwrap();
    assert_eq!(valued, Err(ValuationError::MissingIndexRatio));
    assert_eq!(*fake.cpi_u_calls.lock().unwrap(), 3);
    assert!(db
        .store
        .us_treasury_ref_cpi(date(2027, 1, 1), date(2027, 1, 5))
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn nothing_goes_out_without_a_treasury_in_a_portfolio() {
    let db = database().await;
    let fake = source();
    let service = UsTreasuryService::new(
        db.store.clone(),
        Arc::clone(&fake) as Arc<dyn UsTreasurySource>,
    );
    let report = service.round(OffsetDateTime::now_utc()).await.unwrap();
    assert_eq!(report.priced, 0);
    assert_eq!(*fake.curve_calls.lock().unwrap(), 0);
}

/// A resposta da v1 do BLS para a série CUUR0000SA0, gravada à mão no formato
/// de `Results.series[0].data[]` (índices públicos de 2026; a média anual e o
/// mês sem dado de 2025 como o BLS os manda).
const BLS_RECORDED: &str = r#"{"status":"REQUEST_SUCCEEDED","responseTime":21,"message":[],"Results":{
"series":
[{"seriesID":"CUUR0000SA0","data":[{"year":"2026","period":"M10","periodName":"October","latest":"true","value":"337.511","footnotes":[{}]},{"year":"2026","period":"M09","periodName":"September","value":"336.940","footnotes":[{}]},{"year":"2026","period":"M08","periodName":"August","value":"334.980","footnotes":[{}]},{"year":"2025","period":"M13","periodName":"Annual","value":"321.943","footnotes":[{}]},{"year":"2025","period":"M10","periodName":"October","value":"-","footnotes":[{"code":"X","text":"Data unavailable due to the 2025 lapse in appropriations"}]}]}]
}}"#;

#[tokio::test]
async fn the_real_client_asks_the_official_sources_and_downloads_conditionally() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/services/api/fiscal_service/v1/accounting/od/auctions_query"))
        .and(query_param("filter", format!("cusip:eq:{NOTE}")))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!(
            r#"{{"data":[{{"cusip":"{NOTE}","security_type":"Note","security_term":"5-Year","original_security_term":"5-Year","auction_date":"2026-01-26","issue_date":"2026-01-31","original_issue_date":"null","dated_date":"2026-01-31","original_dated_date":"null","maturity_date":"2031-01-31","int_rate":"4.000000","first_int_payment_date":"2026-07-31","inflation_index_security":"No","floating_rate":"No","ref_cpi_on_dated_date":"null"}}]}}"#
        )))
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(
            "/services/api/fiscal_service/v1/accounting/od/auctions_query",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"data":[]}"#))
        .with_priority(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(
            "/services/api/fiscal_service/v1/accounting/od/tips_cpi_data_detail",
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(r#"{"data":[{"index_date":"2026-12-01","ref_cpi":"337.00000"}]}"#),
        )
        .mount(&server)
        .await;
    let archive = "/resource-center/data-chart-center/interest-rates/daily-treasury-rate-archives";
    Mock::given(method("GET"))
        .and(path(format!("{archive}/par-yield-curve-rates-2026.csv")))
        .and(header("if-none-match", "\"v1\""))
        .respond_with(ResponseTemplate::new(304))
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{archive}/par-yield-curve-rates-2026.csv")))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("etag", "\"v1\"")
                .insert_header("last-modified", "Tue, 01 Dec 2026 20:48:40 GMT")
                .set_body_string("Date,\"1 Mo\",\"10 Yr\"\n12/01/2026,4.30,5.06\n"),
        )
        .with_priority(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!(
            "{archive}/par-real-yield-curve-rates-2026.csv"
        )))
        .respond_with(ResponseTemplate::new(404).set_body_string("<html>404</html>"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/publicAPI/v1/timeseries/data/CUUR0000SA0"))
        .respond_with(ResponseTemplate::new(200).set_body_string(BLS_RECORDED))
        .mount(&server)
        .await;
    let client = TreasuryOpenData::with_bases(reqwest::Client::new(), &server.uri(), &server.uri())
        .with_bls_base(&server.uri());

    let security = client.security(NOTE).await.unwrap().unwrap();
    assert_eq!(security.kind, SecurityKind::Note);
    assert_eq!(security.coupon_rate, dec!(4));
    assert_eq!(client.security("91282CYY1").await.unwrap(), None);
    let cpi = client.ref_cpi(TIPS, today(), today()).await.unwrap();
    assert_eq!(cpi.len(), 1);
    // O CPI-U do BLS: a resposta gravada, sem a média anual nem o mês vazio.
    assert_eq!(
        client.cpi_u().await.unwrap(),
        vec![
            (date(2026, 8, 1), dec!(334.98)),
            (date(2026, 9, 1), dec!(336.94)),
            (date(2026, 10, 1), dec!(337.511)),
        ]
    );
    // O BLS fora do ar é a fonte indisponível.
    let down = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&down)
        .await;
    let offline =
        TreasuryOpenData::with_bases(reqwest::Client::new(), &server.uri(), &server.uri())
            .with_bls_base(&down.uri());
    assert!(matches!(
        offline.cpi_u().await,
        Err(SourceError::Unavailable(_))
    ));

    let fresh = client
        .curve_year(CurveKind::Nominal, 2026, &Validators::default())
        .await
        .unwrap();
    let Download::Fresh { body, validators } = fresh else {
        panic!("primeiro download traz o arquivo");
    };
    assert_eq!(body.len(), 1);
    assert_eq!(validators.etag.as_deref(), Some("\"v1\""));
    let again = client
        .curve_year(CurveKind::Nominal, 2026, &validators)
        .await
        .unwrap();
    assert_eq!(again, Download::NotModified);
    assert!(matches!(
        client
            .curve_year(CurveKind::Real, 2026, &Validators::default())
            .await,
        Err(SourceError::Unavailable(_))
    ));
}
