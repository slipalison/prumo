//! Desempenho contra um Postgres de verdade: a tarefa diária (idempotente,
//! uma réplica por vez), o fluxo dos aportes, as rotas e o dono. A série sai do
//! livro: o saldo inicial do cadastro é datado no dia simulado. Carteira
//! fictícia.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::domain::portfolio::PortfolioId;
use prumo::domain::price_check::revise_from;
use prumo::domain::risk::history_start;
use prumo::domain::treasury::Bond;
use prumo::history::{HistoryError, HistoryProvider, IndexCode, Series};
use prumo::performance::{local_date, Performance, BRASILIA, JOB_LOCK_KEY};
use prumo::quotes::Quote;
use prumo::treasury::history::TreasuryHistory;
use prumo::treasury::FeedError;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::{Date, Duration, OffsetDateTime};

/// Séries em memória; guarda cada pedido para o teste conferir o incremental.
#[derive(Default)]
struct FakeHistory {
    closes: Mutex<HashMap<String, Series>>,
    indexes: Mutex<HashMap<IndexCode, Series>>,
    requests: Mutex<Vec<(String, Date, Date)>>,
}

impl FakeHistory {
    fn set_close(&self, symbol: &str, date: Date, close: Decimal) {
        let mut closes = self.closes.lock().unwrap();
        let series = closes.entry(symbol.to_owned()).or_default();
        series.retain(|(d, _)| *d != date);
        series.push((date, close));
        series.sort_by_key(|(d, _)| *d);
    }
}

fn window(series: Option<&Series>, from: Date, to: Date) -> Series {
    series
        .map(|s| {
            s.iter()
                .filter(|(d, _)| *d >= from && *d <= to)
                .copied()
                .collect()
        })
        .unwrap_or_default()
}

#[async_trait]
impl HistoryProvider for FakeHistory {
    async fn index(&self, code: IndexCode, from: Date, to: Date) -> Result<Series, HistoryError> {
        self.requests
            .lock()
            .unwrap()
            .push((code.as_str().to_owned(), from, to));
        Ok(window(self.indexes.lock().unwrap().get(&code), from, to))
    }

    async fn closes(&self, symbol: &str, from: Date, to: Date) -> Result<Series, HistoryError> {
        self.requests
            .lock()
            .unwrap()
            .push((symbol.to_owned(), from, to));
        Ok(window(self.closes.lock().unwrap().get(symbol), from, to))
    }
}

/// Histórico do Tesouro em memória: guarda o que foi pedido.
#[derive(Default)]
struct FakeBonds {
    asked: Mutex<Vec<(Bond, Date)>>,
}

#[async_trait]
impl TreasuryHistory for FakeBonds {
    async fn history(
        &self,
        wanted: &std::collections::BTreeMap<Bond, Date>,
    ) -> Result<std::collections::BTreeMap<Bond, Series>, FeedError> {
        let mut asked = self.asked.lock().unwrap();
        asked.extend(wanted.iter().map(|(b, d)| (*b, *d)));
        Ok(wanted.keys().map(|b| (*b, Series::new())).collect())
    }
}

/// 19h30 de Brasília no dia: depois do fechamento.
fn evening(date: Date) -> OffsetDateTime {
    date.with_time(time::macros::time!(19:30))
        .assume_offset(BRASILIA)
}

/// Leva todos os lançamentos do ativo para `date`: o cadastro de hoje vira um
/// saldo inicial no dia que o teste simula.
async fn backdate(router: &axum::Router, asset_id: &str, date: Date) {
    let list = get(router, &format!("/api/v1/transactions?asset_id={asset_id}")).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    for item in list.body.as_array().unwrap() {
        let id = item["id"].as_str().unwrap();
        let moved = patch(
            router,
            &format!("/api/v1/transactions/{id}"),
            json!({ "trade_date": date.to_string() }),
        )
        .await;
        assert_eq!(moved.status, StatusCode::OK, "{}", moved.text);
    }
}

async fn snapshot_rows(db: &Database, email: &str) -> Vec<(Date, Decimal, Decimal, Decimal)> {
    let user = db.store.ensure_user(email).await.unwrap();
    db.store
        .snapshot_points(PortfolioId(user))
        .await
        .unwrap()
        .into_iter()
        .map(|p| (p.date, p.market_value, p.net_flow, p.quota_value))
        .collect()
}

#[tokio::test]
async fn performance_end_to_end() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();

    daily_job_is_idempotent_and_separates_flow_from_return(&db, &dir).await;
    one_replica_at_a_time(&db, &dir).await;
    today_is_partial_until_the_close(&db, &dir).await;
    each_person_sees_only_their_own_series(&db, &dir).await;
    rejects_unknown_period_and_index(&db, &dir).await;
    treasury_title_is_valued_by_its_daily_quote(&db, &dir).await;
    crypto_class_with_same_day_adjustments(&db, &dir).await;
}

async fn daily_job_is_idempotent_and_separates_flow_from_return(
    db: &Database,
    dir: &tempfile_dir::Dir,
) {
    let email = "cotas@exemplo.com";
    let app = app(&db.store, email, FakeQuotes::with_market(), &dir.path());
    let knri = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10 }),
    )
    .await;
    assert_eq!(knri.status, StatusCode::CREATED, "{}", knri.text);
    let cdb = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "fixed_income", "display_name": "CDB ficticio", "amount": 1000 }),
    )
    .await;
    assert_eq!(cdb.status, StatusCode::CREATED, "{}", cdb.text);

    // Dois fechamentos: ontem (dia 1) e agora (dia 2).
    // As rodadas da tarefa são às 19h30 de Brasília: o fechamento do dia já é
    // o do dia (antes disso a barra de hoje não é gravada, `price_check`).
    let now = OffsetDateTime::now_utc();
    let day1 = local_date(now) - Duration::days(1);
    let day1_at = evening(day1);
    let history = Arc::new(FakeHistory::default());
    history.set_close("KNRI11.SA", day1, dec!(142));
    history.indexes.lock().unwrap().insert(
        IndexCode::Cdi,
        (0..20)
            .map(|n| (day1 + Duration::days(1) - Duration::days(n), dec!(0.050788)))
            .collect(),
    );
    // O IFIX, em pontos: +1% do dia 1 para o dia 2.
    history.indexes.lock().unwrap().insert(
        IndexCode::Ifix,
        vec![
            (day1 - Duration::days(3), dec!(3480)),
            (day1, dec!(3500)),
            (day1 + Duration::days(1), dec!(3535)),
        ],
    );
    let job = Performance::new(db.store.clone(), history.clone());
    backdate(&app.router, knri.body["id"].as_str().unwrap(), day1).await;
    backdate(&app.router, cdb.body["id"].as_str().unwrap(), day1).await;

    let first = job.run_daily(day1_at).await.unwrap();
    assert!(first.ran);
    assert_eq!(first.snapshots, 1);
    // Rodar de novo no mesmo dia refaz a foto, não cria outra.
    let again = job.run_daily(day1_at + Duration::minutes(5)).await.unwrap();
    assert!(again.ran);
    let rows = snapshot_rows(db, email).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, day1);
    // A primeira foto entra inteira como aplicado, com a cota em 1.
    assert_eq!(
        (rows[0].1, rows[0].2, rows[0].3),
        (dec!(2420), dec!(2420), dec!(1))
    );

    // Dia 2: KNRI11 fecha a 150; a pessoa registra 5 cotas pagas a 148 e
    // informa que o CDB rendeu R$ 10.
    let knri_id = knri.body["id"].as_str().unwrap();
    let contribution = post(
        &app.router,
        "/api/v1/contributions",
        json!({ "amount": 740, "items": [{ "asset_id": knri_id, "quantity": 5, "unit_price": 148 }] }),
    )
    .await;
    assert_eq!(
        contribution.status,
        StatusCode::CREATED,
        "{}",
        contribution.text
    );
    let cdb_id = cdb.body["id"].as_str().unwrap();
    let edited = patch(
        &app.router,
        &format!("/api/v1/assets/{cdb_id}"),
        json!({ "amount": 1010 }),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);

    // Depois do aporte: ele cai na janela desta foto.
    let day2 = local_date(OffsetDateTime::now_utc());
    let at = evening(day2);
    history.set_close("KNRI11.SA", day2, dec!(150));
    job.run_daily(at).await.unwrap();
    job.run_daily(at + Duration::seconds(1)).await.unwrap();
    let rows = snapshot_rows(db, email).await;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].0, day2);
    // 15 × 150 + 1010; o fluxo é só o aporte (740), o resto é rendimento. As
    // 5 cotas custaram 740 e valem 750 no fechamento: o preço anda sobre as
    // cotas de ontem e o ganho da compra (+10) é de todo o dinheiro do dia.
    assert_eq!((rows[1].1, rows[1].2), (dec!(3260), dec!(740)));
    let expected = (dec!(2510) / dec!(2420) * dec!(3260) / dec!(3250)).round_dp(12);
    assert_eq!(rows[1].3, expected);

    // Incremental: o primeiro pedido começa no começo da janela mais longa
    // do risco (antes do lançamento mais antigo); cada rodada seguinte da
    // tarefa diária só pede os últimos dias de novo (a revisão da fonte).
    let requests = history.requests.lock().unwrap().clone();
    let knri_requests: Vec<_> = requests.iter().filter(|r| r.0 == "KNRI11.SA").collect();
    assert_eq!(knri_requests.len(), 4, "{knri_requests:?}");
    assert_eq!(knri_requests[0].1, history_start(day1));
    assert_eq!(knri_requests[1].1, revise_from(day1_at));
    assert!(knri_requests[2..].iter().all(|r| r.1 == revise_from(at)));
    let symbol = ["KNRI11.SA".to_owned()];
    assert_eq!(
        db.store.closes_on(&symbol, day1).await.unwrap()["KNRI11.SA"],
        dec!(142)
    );
    assert_eq!(
        db.store.closes_on(&symbol, day2).await.unwrap()["KNRI11.SA"],
        dec!(150)
    );
    assert_eq!(
        db.store.last_price_date("KNRI11.SA").await.unwrap(),
        Some(day2)
    );
    let (cdi_from, cdi_to) = db
        .store
        .index_bounds(IndexCode::Cdi)
        .await
        .unwrap()
        .unwrap();
    // O CDI é pedido desde 400 dias antes de hoje (os 12 meses dele são o alvo
    // do FII de papel), mesmo com a primeira foto de ontem; o falso só tem 20
    // dias, que entram todos.
    assert_eq!(cdi_from, day1 + Duration::days(1) - Duration::days(19));
    assert_eq!(cdi_to, day1 + Duration::days(1));
    // O Ibovespa é pedido desde 2011 (o histórico fundo do objetivo de
    // índice), antes do começo da janela mais longa do risco.
    let ibov_from = requests
        .iter()
        .filter(|r| r.0 == "ibov")
        .map(|r| r.1)
        .min()
        .unwrap();
    assert_eq!(ibov_from, prumo::benchmark::HISTORY_START);
    assert!(ibov_from <= history_start(day1));
    let first_cdi = requests
        .iter()
        .find(|r| r.0 == "cdi")
        .expect("o CDI foi pedido");
    assert!(first_cdi.1 <= day1 - Duration::days(365), "{first_cdi:?}");
    assert!(db
        .store
        .index_bounds(IndexCode::Ipca)
        .await
        .unwrap()
        .is_none());
    // O IFIX anda com os outros índices e cabe na tabela (migração 0027).
    assert!(requests.iter().any(|r| r.0 == "ifix"), "{requests:?}");
    assert_eq!(
        db.store.index_bounds(IndexCode::Ifix).await.unwrap(),
        Some((day1 - Duration::days(3), day1 + Duration::days(1)))
    );

    // A tela: patrimônio (aplicado × ganho) e a rentabilidade contra o CDI.
    let worth = get(&app.router, "/api/v1/history/net-worth?period=all").await;
    assert_eq!(worth.status, StatusCode::OK, "{}", worth.text);
    let points = worth.body["points"].as_array().unwrap();
    assert_eq!(points.len(), 2);
    assert_eq!(points[1]["market_value"], 3260.0);
    assert_eq!(points[1]["invested"], 3160.0);
    assert_eq!(points[1]["gain"], 100.0);
    assert_eq!(points[1]["income"], 0.0);
    assert_eq!(points[1]["partial"], false);
    assert_eq!(worth.body["starts_on"], Value::String(day1.to_string()));
    assert_eq!(worth.body["rebuilding_since"], Value::Null);
    // Patrimônio × aportado: desde o começo, tudo é aporte ou mercado.
    let bridge = &worth.body["summary"];
    assert_eq!(bridge["from"], Value::Null);
    assert_eq!(bridge["start_value"], 0.0);
    assert_eq!(bridge["contributions"], 3160.0);
    assert_eq!(bridge["market"], 100.0);
    assert_eq!(bridge["income"], 0.0);
    assert_eq!(bridge["end_value"], 3260.0);
    assert_eq!(
        (bridge["invested"].clone(), bridge["gain"].clone()),
        (json!(3160.0), json!(100.0))
    );
    // Série mais nova que o período: a janela também começa do zero.
    let month = get(&app.router, "/api/v1/history/net-worth?period=2y").await;
    assert_eq!(month.status, StatusCode::OK, "{}", month.text);
    assert_eq!(month.body["period"], "2y");
    assert_eq!(month.body["summary"]["from"], Value::Null);

    let perf = get(
        &app.router,
        "/api/v1/performance?period=all&benchmarks=cdi,ipca,ibov",
    )
    .await;
    assert_eq!(perf.status, StatusCode::OK, "{}", perf.text);
    let ret = perf.body["return_percent"].as_f64().unwrap();
    assert!((ret - 4.0381).abs() < 0.0001, "{ret}");
    let benchmarks = perf.body["benchmarks"].as_array().unwrap();
    assert_eq!(benchmarks.len(), 3);
    assert_eq!(benchmarks[0]["code"], "cdi");
    assert!(benchmarks[0]["return_percent"].as_f64().unwrap() > 0.0);
    // Sem IPCA e Ibovespa no falso: sem número, em vez de zero.
    assert_eq!(benchmarks[1]["return_percent"], Value::Null);
    assert_eq!(benchmarks[2]["as_of"], Value::Null);
    let since = &perf.body["summary"]["since_start"];
    assert_eq!(since["full_window"], true);
    assert!(since["excess_over_cdi"].as_f64().unwrap() > 3.0);
    assert!(since["percent_of_cdi"].as_f64().unwrap() > 100.0);
    assert_eq!(perf.body["summary"]["twelve_months"]["full_window"], false);
    let years = perf.body["years"].as_array().unwrap();
    assert!(!years.is_empty());
    assert_eq!(years[0]["months"].as_array().unwrap().len(), 12);
    // Ano a ano: um mês medido (dia 1 → dia 2, caia ou não na virada do mês),
    // o acumulado é a série inteira e o CDI fica abaixo.
    let last_year = years.last().unwrap();
    let accumulated = last_year["accumulated_percent"].as_f64().unwrap();
    assert!((accumulated - 4.0381).abs() < 0.0001, "{accumulated}");
    assert_eq!(last_year["accumulated"].as_array().unwrap().len(), 12);
    let cdi_year = &last_year["benchmarks"]["cdi"];
    assert!(cdi_year["return_percent"].as_f64().unwrap() > 0.0);
    assert_eq!(cdi_year["months"].as_array().unwrap().len(), 12);
    assert_eq!(
        last_year["benchmarks"]["ipca"]["return_percent"],
        Value::Null
    );
    let summary = &perf.body["months_summary"];
    assert_eq!(
        (summary["positive"].clone(), summary["negative"].clone()),
        (json!(1), json!(0))
    );
    assert_eq!(summary["best"], summary["worst"]);
    assert!((summary["best"]["return_percent"].as_f64().unwrap() - 4.0381).abs() < 0.0001);
    assert_eq!(
        summary["versus"][0],
        json!({ "code": "cdi", "label": "CDI", "above": 1, "compared": 1 })
    );
    assert_eq!(summary["versus"][1]["compared"], 0);

    // Por classe: cada uma pelo método de cotas, sem o aporte no meio.
    let classes = get(&app.router, "/api/v1/performance/classes?period=all").await;
    assert_eq!(classes.status, StatusCode::OK, "{}", classes.text);
    assert_eq!(
        classes.body["window"]["from"],
        Value::String(day1.to_string())
    );
    let rows = classes.body["classes"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    // FIIs: (2.250 − 740 − 10) / 1.420 × 2.250 / 2.240 = +6,1054%; peso
    // 2.250 / 3.260.
    assert_eq!(rows[0]["asset_class"], "br_reits");
    assert_eq!(rows[0]["market_value"], 2250.0);
    assert_eq!(rows[0]["return_percent"], 6.1054);
    assert_eq!(rows[0]["weight_percent"], 69.0184);
    assert_eq!(rows[0]["full_window"], true);
    assert_eq!(rows[0]["benchmark"]["code"], "ifix");
    assert_eq!(rows[0]["benchmark"]["return_percent"], 1.0);
    // Renda Fixa: o CDB rendeu 10 sobre 1.000 (o ajuste é rendimento).
    assert_eq!(rows[1]["asset_class"], "fixed_income");
    assert_eq!(rows[1]["return_percent"], 1.0);
    assert_eq!(rows[1]["weight_percent"], 30.9816);
    assert_eq!(rows[1]["benchmark"]["code"], "cdi");
    assert!(rows[1]["benchmark"]["return_percent"].as_f64().unwrap() > 0.0);
    // De onde veio o retorno: o dia 2 dividido entre os dois ativos. KNRI11
    // ganhou 2.250 − 740 − 10 − 1.420 = 80 de preço sobre os 2.420 de ontem,
    // mais o custo da compra (+10) que a cota repartiu por todo o dinheiro;
    // o CDB, 10. 80/2.420 × 3.260/3.250 + 10/3.250 = 3,6237 p.p. e 10/2.420 ×
    // 3.260/3.250 = 0,4145 p.p.: somam os 4,0381% da carteira. Com duas
    // casas, os maiores restos levam o CDB a 0,42 para a soma dar 4,04.
    let attribution = get(&app.router, "/api/v1/performance/attribution?period=all").await;
    assert_eq!(attribution.status, StatusCode::OK, "{}", attribution.text);
    assert_eq!(
        attribution.body["window"]["from"],
        Value::String(day1.to_string())
    );
    assert_eq!(attribution.body["return_percent"], 4.0381);
    assert_eq!(attribution.body["total_pp"], 4.04);
    let by_class = attribution.body["classes"].as_array().unwrap();
    assert_eq!(by_class.len(), 2, "{by_class:?}");
    assert_eq!(by_class[0]["asset_class"], "br_reits");
    assert_eq!(by_class[0]["contribution_pp"], 3.62);
    assert_eq!(by_class[0]["return_percent"], 6.1054);
    assert_eq!(by_class[0]["average_weight_percent"], 58.6777);
    assert_eq!(by_class[0]["from"], Value::String(day1.to_string()));
    assert_eq!(by_class[1]["asset_class"], "fixed_income");
    assert_eq!(by_class[1]["contribution_pp"], 0.42);
    assert_eq!(by_class[1]["return_percent"], 1.0);
    let by_asset = attribution.body["assets"].as_array().unwrap();
    assert_eq!(by_asset.len(), 2);
    assert_eq!(by_asset[0]["label"], "KNRI11");
    assert_eq!(by_asset[0]["asset_class"], "br_reits");
    assert_eq!(by_asset[0]["contribution_pp"], 3.62);
    assert_eq!(by_asset[1]["contribution_pp"], 0.42);
    let ifix = get(
        &app.router,
        "/api/v1/performance?period=all&benchmarks=ifix",
    )
    .await;
    assert_eq!(ifix.body["benchmarks"][0]["return_percent"], 1.0);
    assert_eq!(ifix.body["benchmarks"][0]["label"], "IFIX");
    let curve = perf.body["points"].as_array().unwrap();
    assert_eq!(curve.len(), 2);
    assert_eq!(curve[0]["portfolio"], 0.0);
    assert_eq!(curve[0]["benchmarks"]["cdi"], 0.0);
}

/// Duas réplicas: quem não pega o lock pula; rodando juntas, uma foto só.
async fn one_replica_at_a_time(db: &Database, dir: &tempfile_dir::Dir) {
    let email = "replicas@exemplo.com";
    let app = app(&db.store, email, FakeQuotes::with_market(), &dir.path());
    let created = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 4 }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let history: Arc<FakeHistory> = Arc::new(FakeHistory::default());
    let job = Performance::new(db.store.clone(), history.clone());

    let held = db.store.try_job_lock(JOB_LOCK_KEY).await.unwrap().unwrap();
    assert!(db.store.try_job_lock(JOB_LOCK_KEY).await.unwrap().is_none());
    let skipped = job.run_daily(OffsetDateTime::now_utc()).await.unwrap();
    assert!(!skipped.ran);
    held.release().await;

    let other = Performance::new(db.store.clone(), history);
    let now = OffsetDateTime::now_utc();
    let (a, b) = tokio::join!(job.run_daily(now), other.run_daily(now));
    let (a, b) = (a.unwrap(), b.unwrap());
    assert!(a.ran || b.ran);
    assert_eq!(snapshot_rows(db, email).await.len(), 1);
    // O lock foi solto: a próxima rodada entra.
    assert!(job.run_daily(now).await.unwrap().ran);
    // Lock abandonado (sem `release`) não fica preso numa conexão do pool.
    drop(db.store.try_job_lock(JOB_LOCK_KEY).await.unwrap().unwrap());
    assert!(job.run_daily(now).await.unwrap().ran);
}

async fn today_is_partial_until_the_close(db: &Database, dir: &tempfile_dir::Dir) {
    let app = app(
        &db.store,
        "parcial@exemplo.com",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let empty = get(&app.router, "/api/v1/performance").await;
    assert_eq!(empty.status, StatusCode::OK, "{}", empty.text);
    assert_eq!(empty.body["starts_on"], Value::Null);
    assert_eq!(empty.body["return_percent"], Value::Null);
    assert_eq!(empty.body["points"], json!([]));
    assert_eq!(empty.body["summary"]["since_start"], Value::Null);

    let created = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "br_reits", "symbol": "MXRF11", "quantity": 100 }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let worth = get(&app.router, "/api/v1/history/net-worth").await;
    assert_eq!(worth.body["period"], "12m");
    let points = worth.body["points"].as_array().unwrap();
    assert_eq!(points.len(), 1);
    assert_eq!(points[0]["partial"], true);
    assert_eq!(points[0]["market_value"], 837.0);
    assert_eq!(points[0]["invested"], 837.0);
    let perf = get(&app.router, "/api/v1/performance?period=month").await;
    assert_eq!(perf.body["return_percent"], 0.0);
    assert_eq!(perf.body["window"]["from"], perf.body["window"]["to"]);
    // A foto parcial não fica gravada.
    assert!(snapshot_rows(db, "parcial@exemplo.com").await.is_empty());
}

async fn each_person_sees_only_their_own_series(db: &Database, dir: &tempfile_dir::Dir) {
    let other = app(
        &db.store,
        "outra@exemplo.com",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let worth = get(&other.router, "/api/v1/history/net-worth?period=all").await;
    assert_eq!(worth.status, StatusCode::OK);
    assert_eq!(worth.body["starts_on"], Value::Null);
    assert_eq!(worth.body["points"], json!([]));
    let perf = get(&other.router, "/api/v1/performance?period=all").await;
    assert_eq!(perf.body["years"], json!([]));
    assert_eq!(perf.body["months_summary"]["best"], Value::Null);
    assert_eq!(worth.body["summary"], Value::Null);
    let classes = get(&other.router, "/api/v1/performance/classes?period=all").await;
    assert_eq!(classes.status, StatusCode::OK, "{}", classes.text);
    assert_eq!(classes.body["window"], Value::Null);
    assert_eq!(classes.body["classes"], json!([]));
    let attribution = get(&other.router, "/api/v1/performance/attribution?period=all").await;
    assert_eq!(attribution.status, StatusCode::OK, "{}", attribution.text);
    assert_eq!(attribution.body["window"], Value::Null);
    assert_eq!(attribution.body["total_pp"], Value::Null);
    assert_eq!(attribution.body["assets"], json!([]));
}

async fn rejects_unknown_period_and_index(db: &Database, dir: &tempfile_dir::Dir) {
    let app = app(
        &db.store,
        "valida@exemplo.com",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let bad_period = get(&app.router, "/api/v1/performance?period=10y").await;
    assert_eq!(bad_period.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_period.body["code"], "validation_failed");
    let bad_index = get(&app.router, "/api/v1/performance?benchmarks=cdi,ivvb11").await;
    assert_eq!(bad_index.status, StatusCode::UNPROCESSABLE_ENTITY);
    let bad_classes = get(&app.router, "/api/v1/performance/classes?period=semana").await;
    assert_eq!(bad_classes.status, StatusCode::UNPROCESSABLE_ENTITY);
    let bad_attribution = get(&app.router, "/api/v1/performance/attribution?period=semana").await;
    assert_eq!(bad_attribution.status, StatusCode::UNPROCESSABLE_ENTITY);
    for period in ["2y", "5y"] {
        let ok = get(&app.router, &format!("/api/v1/performance?period={period}")).await;
        assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
        assert_eq!(ok.body["period"], period);
    }
    let bad_worth = get(&app.router, "/api/v1/history/net-worth?period=semana").await;
    assert_eq!(bad_worth.status, StatusCode::UNPROCESSABLE_ENTITY);
}

/// Título do Tesouro (`TD-...`) não existe no Yahoo: o job não pede histórico
/// dele lá. Hoje vale o preço de resgate do dia guardado em `quotes`; o
/// passado vem do histórico do Tesouro, pedido uma vez só, e, sem ele, do que
/// a foto daquele dia guardou. O aporte nele é fluxo pela quantidade, não por
/// valor.
async fn treasury_title_is_valued_by_its_daily_quote(db: &Database, dir: &tempfile_dir::Dir) {
    let email = "tesouro-desempenho@exemplo.com";
    let symbol = "TD-IPCA-20350515";
    let quote = |price: Decimal| Quote {
        symbol: symbol.to_owned(),
        price,
        currency: "BRL".to_owned(),
        name: Some("Tesouro IPCA+ 2035".to_owned()),
        traded_at: None,
    };
    db.store
        .upsert_quote(&quote(dec!(3000)), OffsetDateTime::now_utc())
        .await
        .unwrap();
    let app = app(&db.store, email, FakeQuotes::with_market(), &dir.path());
    let bond = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "fixed_income", "symbol": symbol, "treasury": true, "quantity": 1.5, "score_override": 5 }),
    )
    .await;
    assert_eq!(bond.status, StatusCode::CREATED, "{}", bond.text);

    let history = Arc::new(FakeHistory::default());
    let bonds = Arc::new(FakeBonds::default());
    let job =
        Performance::new(db.store.clone(), history.clone()).with_treasury_history(bonds.clone());
    let day1_at = OffsetDateTime::now_utc() - Duration::days(1);
    let day1 = local_date(day1_at);
    backdate(&app.router, bond.body["id"].as_str().unwrap(), day1).await;
    job.run_daily(day1_at).await.unwrap();
    // O título sem cupom entra no risco por ativo: a tabela é pedida já no
    // dia 1, desde o começo da janela mais longa.
    let bond_key = Bond::from_symbol(symbol).unwrap();
    assert_eq!(
        bonds.asked.lock().unwrap().clone(),
        vec![(bond_key, history_start(day1))]
    );

    let id = bond.body["id"].as_str().unwrap();
    let contribution = post(
        &app.router,
        "/api/v1/contributions",
        json!({ "amount": 1500, "items": [{ "asset_id": id, "quantity": 0.5, "unit_price": 3000 }] }),
    )
    .await;
    assert_eq!(
        contribution.status,
        StatusCode::CREATED,
        "{}",
        contribution.text
    );
    db.store
        .upsert_quote(&quote(dec!(3010)), OffsetDateTime::now_utc())
        .await
        .unwrap();
    job.run_daily(OffsetDateTime::now_utc()).await.unwrap();

    let rows = snapshot_rows(db, email).await;
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!((rows[0].1, rows[0].2), (dec!(4500), dec!(4500)));
    // 2 × 3.010; o fluxo é o aporte (0,5 × 3.000); o resto é a alta do título.
    // O meio título custou 1.500 e vale 1.505 no fechamento: o preço anda
    // sobre a cota de ontem e o ganho da compra (+5) é de todo o dinheiro.
    assert_eq!((rows[1].1, rows[1].2), (dec!(6020), dec!(1500)));
    assert_eq!(
        rows[1].3,
        (dec!(4515) / dec!(4500) * dec!(6020) / dec!(6015)).round_dp(12)
    );

    let asked = history.requests.lock().unwrap().clone();
    assert!(
        asked.iter().all(|(s, _, _)| !s.starts_with("TD-")),
        "{asked:?}"
    );
    // Uma vez só: a fonte não tinha nada, e a marca de cobertura evita pedir
    // de novo.
    assert_eq!(bonds.asked.lock().unwrap().len(), 1);
    job.run_daily(OffsetDateTime::now_utc()).await.unwrap();
    assert_eq!(bonds.asked.lock().unwrap().len(), 1);
    assert_eq!(snapshot_rows(db, email).await.len(), 2);
}

/// Cripto por classe, pelo caminho inteiro (livro, `price_history`, cotação ao
/// vivo de hoje): um ETF de cripto da B3 comprado em julho, de 100 para 107, e
/// um ativo cripto (`BTC-USD` em reais pelo câmbio) com um ajuste pequeno ontem
/// e, hoje, +1 e −1,01. Os ajustes são posição que entrou e saiu pelo preço do
/// dia: não mexem na cota da classe, que fica com a alta do ETF, nem na da
/// carteira. A carteira é mais velha que o ETF (a classe começa no meio da
/// janela). Carteira fictícia.
async fn crypto_class_with_same_day_adjustments(db: &Database, dir: &tempfile_dir::Dir) {
    let email = "cripto-classe@exemplo.com";
    let quotes = FakeQuotes::with_market();
    quotes
        .prices
        .lock()
        .unwrap()
        .insert("QBTC11.SA".to_owned(), (dec!(107), "BRL", "QR Bitcoin"));
    let app = app(&db.store, email, quotes, &dir.path());
    let now = OffsetDateTime::now_utc();
    let today = local_date(now);
    let yesterday = today - Duration::days(1);
    let july = today - Duration::days(126);

    let etf = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "crypto", "symbol": "QBTC11", "listed_on_b3": true, "quantity": 20 }),
    )
    .await;
    assert_eq!(etf.status, StatusCode::CREATED, "{}", etf.text);
    backdate(&app.router, etf.body["id"].as_str().unwrap(), july).await;
    let fii = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "br_reits", "symbol": "HGLG11", "quantity": 30 }),
    )
    .await;
    assert_eq!(fii.status, StatusCode::CREATED, "{}", fii.text);
    let old = today - Duration::days(400);
    backdate(&app.router, fii.body["id"].as_str().unwrap(), old).await;
    let btc = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "crypto", "symbol": "BTC", "quantity": 0 }),
    )
    .await;
    assert_eq!(btc.status, StatusCode::CREATED, "{}", btc.text);
    let btc_id = btc.body["id"].as_str().unwrap().to_owned();
    let set = |quantity: Decimal| {
        let router = app.router.clone();
        let id = btc_id.clone();
        async move {
            let r = patch(
                &router,
                &format!("/api/v1/assets/{id}"),
                json!({ "quantity": quantity }),
            )
            .await;
            assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        }
    };
    set(dec!(0.01)).await;
    backdate(&app.router, &btc_id, yesterday).await;
    set(dec!(1.01)).await;
    set(dec!(0)).await;

    let history = Arc::new(FakeHistory::default());
    let days = (today - july).whole_days();
    for n in 0..days {
        let date = july + Duration::days(n);
        let close = dec!(100) + Decimal::from(n) * dec!(7) / Decimal::from(days - 1);
        history.set_close("QBTC11.SA", date, close.round_dp(2));
    }
    for n in 0..400 {
        history.set_close("HGLG11.SA", old + Duration::days(n), dec!(140.80));
    }
    for n in 1..=9 {
        history.set_close("BTC-USD", today - Duration::days(n), dec!(60000));
        history.set_close("USDBRL=X", today - Duration::days(n), dec!(5.5));
    }
    let job = Performance::new(db.store.clone(), history);
    job.run_daily(now - Duration::days(1)).await.unwrap();

    let classes = get(&app.router, "/api/v1/performance/classes?period=all").await;
    assert_eq!(classes.status, StatusCode::OK, "{}", classes.text);
    let rows = classes.body["classes"].as_array().unwrap();
    let crypto = rows.iter().find(|r| r["asset_class"] == "crypto").unwrap();
    assert_eq!(crypto["return_percent"], 7.0, "{crypto}");
    assert_eq!(crypto["from"], Value::String(july.to_string()));
    assert_eq!(crypto["full_window"], false);
    // O FII parado e o ETF a +7%: a carteira só tem a alta do ETF, pesada.
    let fii_row = rows
        .iter()
        .find(|r| r["asset_class"] == "br_reits")
        .unwrap();
    assert_eq!(fii_row["return_percent"], 0.0, "{fii_row}");
    let perf = get(&app.router, "/api/v1/performance?period=all&benchmarks=cdi").await;
    let portfolio = perf.body["return_percent"].as_f64().unwrap();
    assert!(portfolio > 0.0 && portfolio < 7.0, "{portfolio}");
}

/// Ações dos EUA e cripto contra os índices delas em reais, pelo caminho
/// inteiro: os fechamentos do `^SP500TR`, do `BTC-USD` e do dólar entram por
/// `price_history` (com o filtro de fechamento ruim, como os de qualquer
/// ativo) e a leitura monta o S&P 500 e o Bitcoin em reais. Base próprio
/// (os mesmos símbolos com outros preços no teste de cripto acima).
/// Carteira e preços fictícios.
#[tokio::test]
async fn foreign_classes_measure_against_indexes_in_reais() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "exterior-indice@exemplo.com",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let now = OffsetDateTime::now_utc();
    let today = local_date(now);
    let (d0, d1, d2) = (
        today - Duration::days(6),
        today - Duration::days(5),
        today - Duration::days(4),
    );
    for body in [
        json!({ "asset_class": "intl_stocks", "symbol": "AAPL", "quantity": 10 }),
        json!({ "asset_class": "crypto", "symbol": "BTC", "quantity": 0.01 }),
    ] {
        let created = post(&app.router, "/api/v1/assets", body).await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
        backdate(&app.router, created.body["id"].as_str().unwrap(), d0).await;
    }

    let history = Arc::new(FakeHistory::default());
    for (date, aapl, usd, sp500, btc) in [
        (d0, dec!(100), dec!(5.0), dec!(6000), dec!(90000)),
        // O S&P 500 de d1 vem 100× menor: fechamento ruim da fonte, que volta
        // no dia seguinte. Não entra, como não entraria o de um ativo.
        (d1, dec!(105), dec!(5.0), dec!(60.60), dec!(99000)),
        (d2, dec!(110), dec!(5.5), dec!(6120), dec!(94500)),
    ] {
        history.set_close("AAPL", date, aapl);
        history.set_close("USDBRL=X", date, usd);
        history.set_close("^SP500TR", date, sp500);
        history.set_close("BTC-USD", date, btc);
    }
    let job = Performance::new(db.store.clone(), history.clone());
    job.run_daily(now).await.unwrap();

    // Na primeira rodada ainda não há foto: o índice começa um pouco antes do
    // lançamento mais antigo. Ninguém tem `^SP500TR`; ele não vira índice
    // guardado em `index_history`, e o fechamento ruim ficou de fora.
    let requests = history.requests.lock().unwrap().clone();
    let sp500_from = requests
        .iter()
        .filter(|r| r.0 == "^SP500TR")
        .map(|r| r.1)
        .min()
        .expect("o S&P 500 foi pedido");
    assert_eq!(sp500_from, d0 - Duration::days(10));
    assert!(requests
        .iter()
        .all(|r| r.0 != "sp500_brl" && r.0 != "btc_brl"));
    assert_eq!(
        db.store.index_bounds(IndexCode::Sp500Brl).await.unwrap(),
        None
    );
    let sp500 = ["^SP500TR".to_owned()];
    assert!(db.store.closes_on(&sp500, d1).await.unwrap().is_empty());
    assert_eq!(
        db.store.closes_on(&sp500, d2).await.unwrap()["^SP500TR"],
        dec!(6120)
    );

    let classes = get(&app.router, "/api/v1/performance/classes?period=all").await;
    assert_eq!(classes.status, StatusCode::OK, "{}", classes.text);
    let rows = classes.body["classes"].as_array().unwrap();
    let benchmark = |class: &str| {
        rows.iter()
            .find(|r| r["asset_class"] == class)
            .unwrap_or_else(|| panic!("{class}: {rows:?}"))["benchmark"]
            .clone()
    };
    // S&P 500 em reais: 6.120 × 5,5 sobre 6.000 × 5,0 = +12,2%.
    let stocks = benchmark("intl_stocks");
    assert_eq!(stocks["code"], "sp500_brl");
    assert_eq!(stocks["label"], "S&P 500 em reais");
    assert_eq!(stocks["return_percent"], 12.2);
    assert_eq!(stocks["as_of"], Value::String(d2.to_string()));
    // Bitcoin em reais: 94.500 × 5,5 sobre 90.000 × 5,0 = +15,5%.
    let crypto = benchmark("crypto");
    assert_eq!(crypto["code"], "btc_brl");
    assert_eq!(crypto["label"], "Bitcoin em reais");
    assert_eq!(crypto["return_percent"], 15.5);

    // Os dois também podem ser pedidos na rentabilidade da carteira.
    let perf = get(
        &app.router,
        "/api/v1/performance?period=all&benchmarks=sp500_brl,btc_brl",
    )
    .await;
    assert_eq!(perf.status, StatusCode::OK, "{}", perf.text);
    let benchmarks = perf.body["benchmarks"].as_array().unwrap();
    assert_eq!(benchmarks[0]["code"], "sp500_brl");
    assert_eq!(benchmarks[0]["return_percent"], 12.2);
    assert_eq!(benchmarks[1]["code"], "btc_brl");
    assert_eq!(benchmarks[1]["return_percent"], 15.5);
}
