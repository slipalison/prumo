//! Várias carteiras, fatia B (a leitura): renda, desempenho, risco, objetivos,
//! análise, saúde, agenda, resultados, notícias e as tarefas em segundo plano,
//! com duas carteiras fictícias da mesma pessoa. O dado de uma nunca aparece na
//! outra; "Todas" é a soma; com uma carteira só (a outra arquivada), "Todas"
//! responde o mesmo que a carteira 1.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::{Method, StatusCode};
use common::*;
use prumo::alerts::AlertService;
use prumo::domain::portfolio::PortfolioId;
use prumo::history::{HistoryError, HistoryProvider, IndexCode, Series};
use prumo::performance::{local_date, Performance, BRASILIA};
use prumo::telegram::{TelegramApi, TelegramError, Update};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use sqlx::PgPool;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

const EMAIL: &str = "duas-carteiras@prumo.test";

struct NoHistory;

#[async_trait]
impl HistoryProvider for NoHistory {
    async fn index(&self, _: IndexCode, _: Date, _: Date) -> Result<Series, HistoryError> {
        Ok(Vec::new())
    }

    async fn closes(&self, _: &str, _: Date, _: Date) -> Result<Series, HistoryError> {
        Ok(Vec::new())
    }
}

/// A pessoa com duas carteiras fictícias: "Minha carteira" (a 1, com KNRI11)
/// e "Reserva" (com WEGE3), cada uma com o seu livro, preços diários e um
/// provento.
struct Two {
    db: Database,
    app: TestApp,
    pool: PgPool,
    user: Uuid,
    second: Uuid,
    knri: Uuid,
    wege: Uuid,
    today: Date,
    _dir: tempfile_dir::Dir,
}

/// O fechamento fictício de cada dia (`i` dias depois do primeiro).
fn knri_close(i: i64) -> Decimal {
    Decimal::from(100 + i)
}

fn wege_close(i: i64) -> Decimal {
    Decimal::from(40 + i % 5)
}

const DAYS: i64 = 40;

/// Um ativo e a compra dele, direto no banco (criar na segunda carteira pela
/// API é da fatia A): a posição em cache bate com o livro.
struct Holding {
    portfolio: Uuid,
    class: &'static str,
    symbol: &'static str,
    instrument: &'static str,
    quantity: Decimal,
    price: Decimal,
}

async fn seed_asset(pool: &PgPool, user: Uuid, holding: Holding, on: Date) -> Uuid {
    let Holding {
        portfolio,
        class,
        symbol,
        instrument,
        quantity,
        price,
    } = holding;
    let id = Uuid::new_v4();
    sqlx::query(
        "insert into assets (id, user_id, portfolio_id, asset_class, symbol, display_name, quantity,
                             listed_on_b3, tax_instrument, cost_basis, realized_gain, score_override)
         values ($1, $2, $3, $4, $5, $5, $6, true, $7, $6 * $8, 0, 5)",
    )
    .bind(id)
    .bind(user)
    .bind(portfolio)
    .bind(class)
    .bind(symbol)
    .bind(quantity)
    .bind(instrument)
    .bind(price)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into transactions (id, user_id, portfolio_id, asset_id, symbol, asset_class,
                                   display_name, kind, trade_date, quantity, unit_price)
         values (gen_random_uuid(), $1, $2, $3, $4, $5, $4, 'buy', $6, $7, $8)",
    )
    .bind(user)
    .bind(portfolio)
    .bind(id)
    .bind(symbol)
    .bind(class)
    .bind(on)
    .bind(quantity)
    .bind(price)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn two() -> Two {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = common::app(&db.store, EMAIL, FakeQuotes::with_market(), &dir.path());
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    let second = add_portfolio(&db.url, user, "Reserva", 2).await;
    release_person_keys(&db.url).await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let today = local_date(OffsetDateTime::now_utc());
    let first_day = today - Duration::days(DAYS);
    let knri = seed_asset(
        &pool,
        user,
        Holding {
            portfolio: user,
            class: "br_reits",
            symbol: "KNRI11",
            instrument: "real_estate_fund",
            quantity: dec!(10),
            price: knri_close(0),
        },
        first_day,
    )
    .await;
    let wege = seed_asset(
        &pool,
        user,
        Holding {
            portfolio: second,
            class: "br_stocks",
            symbol: "WEGE3",
            instrument: "stock",
            quantity: dec!(20),
            price: wege_close(0),
        },
        first_day,
    )
    .await;
    let days = 0..=DAYS;
    let closes = |f: fn(i64) -> Decimal| -> Series {
        days.clone()
            .map(|i| (first_day + Duration::days(i), f(i)))
            .collect()
    };
    db.store
        .insert_prices("KNRI11.SA", &closes(knri_close))
        .await
        .unwrap();
    db.store
        .insert_prices("WEGE3.SA", &closes(wege_close))
        .await
        .unwrap();
    // As cotações do momento (do provedor falso) e um provento em cada uma.
    let refreshed = post(&app.router, "/api/v1/quotes/refresh", json!({})).await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
    for (portfolio, asset, kind, per_unit, ago) in [
        (user, knri, "reit_income", 1, 10),
        (second, wege, "dividend", 2, 5),
    ] {
        let created = post(
            &app.router,
            &format!("/api/v1/portfolios/{portfolio}/income"),
            json!({ "asset_id": asset, "kind": kind, "pay_date": (today - Duration::days(ago)).to_string(),
                    "amount_per_unit": per_unit }),
        )
        .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
        assert_eq!(created.body["portfolio_id"], portfolio.to_string());
    }
    // A tarefa diária refaz a série de cada carteira até hoje.
    let job = Performance::new(db.store.clone(), Arc::new(NoHistory));
    let evening = today
        .with_time(time::macros::time!(20:00))
        .assume_offset(BRASILIA);
    let report = job.run_daily(evening).await.unwrap();
    assert!(report.ran);
    assert_eq!((report.snapshots, report.failed), (2, 0), "{report:?}");
    Two {
        db,
        app,
        pool,
        user,
        second,
        knri,
        wege,
        today,
        _dir: dir,
    }
}

impl Two {
    fn uri(&self, prefix: &str, path: &str) -> String {
        format!("/api/v1/portfolios/{prefix}{path}")
    }

    async fn get_in(&self, prefix: &str, path: &str) -> Reply {
        let reply = get(&self.app.router, &self.uri(prefix, path)).await;
        assert_eq!(
            reply.status,
            StatusCode::OK,
            "{prefix}{path}: {}",
            reply.text
        );
        reply
    }

    /// As três respostas de uma rota: carteira 1, Reserva e "Todas".
    async fn three(&self, path: &str) -> (Reply, Reply, Reply) {
        (
            self.get_in(&self.user.to_string(), path).await,
            self.get_in(&self.second.to_string(), path).await,
            self.get_in("all", path).await,
        )
    }
}

/// O que é de uma carteira não aparece na outra; "Todas" tem as duas. Vale o
/// id do ativo e o ticker.
fn assert_isolated(path: &str, first: &Reply, second: &Reply, all: &Reply, t: &Two) {
    let (knri, wege) = (t.knri.to_string(), t.wege.to_string());
    for (text, absent) in [
        (&first.text, [wege.as_str(), "WEGE3"]),
        (&second.text, [knri.as_str(), "KNRI11"]),
    ] {
        for word in absent {
            assert!(!text.contains(word), "{path}: {word} vazou\n{text}");
        }
    }
    for word in ["KNRI11", "WEGE3"] {
        let somewhere = [&first.text, &second.text].iter().any(|t| t.contains(word));
        if somewhere {
            assert!(
                all.text.contains(word),
                "{path}: {word} fora de Todas\n{}",
                all.text
            );
        }
    }
}

fn number(value: &Value) -> Decimal {
    value
        .as_f64()
        .map(|v| Decimal::try_from(v).unwrap().round_dp(2))
        .unwrap_or_else(|| value.as_str().unwrap().parse().unwrap())
}

fn last_value(reply: &Reply) -> Decimal {
    let points = reply.body["points"].as_array().unwrap();
    number(&points.last().unwrap()["market_value"])
}

/// Tira o que muda de uma leitura para outra (horas e instantes), para
/// comparar duas respostas.
fn stable(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(k, _)| !k.ends_with("_at") && k.as_str() != "updated")
                .map(|(k, v)| (k.clone(), stable(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(stable).collect()),
        other => other.clone(),
    }
}

/// As leituras que "Todas" aceita e que a fatia B escopou.
const READS: &[&str] = &[
    "/income",
    "/income/summary",
    "/income/yield-on-cost",
    "/income/projection",
    "/income/history",
    "/income/typical-months",
    "/income/heatmap",
    "/history/net-worth?period=all",
    "/history/allocation?period=all",
    "/performance?period=all",
    "/performance/classes?period=all",
    "/performance/attribution?period=all",
    "/risk",
    "/risk/diversification",
    "/agenda",
    "/agenda/unusual-income",
    "/results",
    "/analysis",
    "/analysis/rules",
    "/health",
    "/news",
    "/fii/magic-number?symbol=KNRI11",
    "/compare/returns?period=max&assets=HGLG11",
];

#[tokio::test]
async fn each_portfolio_reads_only_its_own_and_all_is_the_sum() {
    let t = two().await;
    let pool = &t.pool;
    let news = OffsetDateTime::now_utc() - Duration::days(1);
    for symbol in ["KNRI11", "WEGE3"] {
        sqlx::query(
            "insert into news_items (symbol, item_id, title, outlet, published_at, url, fetched_at)
             values ($1, $1, 'Manchete ficticia de ' || $1, 'Veiculo', $2, 'https://exemplo.test/' || $1, $2)",
        )
        .bind(symbol)
        .bind(news)
        .execute(pool)
        .await
        .unwrap();
    }

    // Toda leitura: nada de uma carteira na outra (o número mágico repete o
    // ticker pedido: é conferido pelas cotas, abaixo).
    for path in READS.iter().filter(|p| !p.starts_with("/fii/")) {
        let (first, second, all) = t.three(path).await;
        assert_isolated(path, &first, &second, &all, &t);
    }

    // Patrimônio: a soma do último dia de cada carteira.
    let (first, second, all) = t.three("/history/net-worth?period=all").await;
    let knri_value = dec!(10) * knri_close(DAYS);
    let wege_value = dec!(20) * wege_close(DAYS);
    assert_eq!(last_value(&first), knri_value);
    assert_eq!(last_value(&second), wege_value);
    assert_eq!(last_value(&all), knri_value + wege_value);
    assert_eq!(
        all.body["points"].as_array().unwrap().len(),
        first.body["points"].as_array().unwrap().len()
    );

    // Rentabilidade de "Todas": a cota da soma, entre as duas (as duas
    // começaram no mesmo dia, sem aporte depois); a conta exata está no
    // proptest de `domain::retro` (agregado = livro das duas juntas).
    let (first, second, all) = t.three("/performance?period=all").await;
    let ret = |r: &Reply| r.body["return_percent"].as_f64().unwrap();
    let (a, b, c) = (ret(&first), ret(&second), ret(&all));
    assert!(c > a.min(b) && c < a.max(b), "{a} {b} {c}");

    // Classes: cada carteira com a sua; "Todas" com as duas.
    let (first, second, all) = t.three("/performance/classes?period=all").await;
    let classes = |r: &Reply| -> Vec<String> {
        r.body["classes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["asset_class"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(classes(&first), ["br_reits"]);
    assert_eq!(classes(&second), ["br_stocks"]);
    assert_eq!(classes(&all), ["br_stocks", "br_reits"]);

    // Proventos: cada um na carteira dele, com a carteira; "Todas" com os dois.
    let (first, second, all) = t.three("/income").await;
    assert_eq!(first.body.as_array().unwrap().len(), 1);
    assert_eq!(second.body.as_array().unwrap().len(), 1);
    assert_eq!(all.body.as_array().unwrap().len(), 2);
    assert_eq!(second.body[0]["portfolio_id"], t.second.to_string());
    let (first, second, all) = t.three("/income/summary").await;
    let total = |r: &Reply| number(&r.body["total_12m"]);
    assert_eq!(total(&first), dec!(10));
    assert_eq!(total(&second), dec!(40));
    assert_eq!(total(&all), dec!(50));

    // Número mágico: as cotas da carteira (na Reserva, nenhuma).
    let (first, second, all) = t.three("/fii/magic-number?symbol=KNRI11").await;
    assert_eq!(number(&first.body["owned"]), dec!(10));
    assert!(second.body["owned"].is_null());
    assert_eq!(number(&all.body["owned"]), dec!(10));

    // Notícias sem símbolo: os tickers da carteira; em "Todas", a união.
    let (first, second, all) = t.three("/news").await;
    assert_eq!(first.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(second.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(all.body["items"].as_array().unwrap().len(), 2);

    // Alocação: "Todas" com mais de uma carteira não tem meta.
    let (first, _, all) = t.three("/history/allocation?period=all").await;
    assert_eq!(first.body["has_targets"], true);
    assert_eq!(all.body["has_targets"], false);

    // Risco: os ativos de cada uma; em "Todas", os dois.
    let (first, second, all) = t.three("/risk").await;
    let assets = |r: &Reply| r.body["assets"].as_array().unwrap().len();
    assert_eq!((assets(&first), assets(&second), assets(&all)), (1, 1, 2));

    // Sem prefixo é a carteira 1.
    for path in READS {
        let plain = get(&t.app.router, &format!("/api/v1{path}")).await;
        let first = t.get_in(&t.user.to_string(), path).await;
        assert_eq!(stable(&plain.body), stable(&first.body), "{path}");
    }

    // A série suja de uma carteira só aparece nela e em "Todas".
    t.db.store
        .mark_dirty(&[PortfolioId(t.second)], t.today - Duration::days(3))
        .await
        .unwrap();
    let (first, second, all) = t.three("/performance?period=all").await;
    assert!(first.body["rebuilding_since"].is_null());
    assert!(second.body["rebuilding_since"].is_string());
    assert_eq!(
        all.body["rebuilding_since"],
        second.body["rebuilding_since"]
    );

    // Com uma carteira só (a Reserva arquivada), "Todas" = carteira 1, em
    // toda leitura (os objetivos de "Todas" são outros, por escolha).
    sqlx::query("update portfolios set archived_at = now() where id = $1")
        .bind(t.second)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("delete from performance_rebuilds")
        .execute(pool)
        .await
        .unwrap();
    for path in READS {
        let all = t.get_in("all", path).await;
        let first = t.get_in(&t.user.to_string(), path).await;
        assert_eq!(stable(&all.body), stable(&first.body), "{path}");
    }
    // A carteira arquivada continua respondendo pelo id.
    let archived = t
        .get_in(&t.second.to_string(), "/history/net-worth?period=all")
        .await;
    assert_eq!(last_value(&archived), wege_value);
}

#[tokio::test]
async fn writes_stay_in_their_portfolio() {
    let t = two().await;
    let (p1, p2) = (t.user.to_string(), t.second.to_string());
    let router = &t.app.router;

    // Provento: ativo de outra carteira não serve; editar ou apagar o de outra
    // carteira é 404; em "Todas", 422.
    let crossed = post(
        router,
        &t.uri(&p2, "/income"),
        json!({ "asset_id": t.knri, "kind": "reit_income", "pay_date": t.today.to_string(), "amount_per_unit": 1 }),
    )
    .await;
    assert_eq!(crossed.status, StatusCode::NOT_FOUND, "{}", crossed.text);
    let knri_income = t.get_in(&p1, "/income").await.body[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let other = patch(
        router,
        &t.uri(&p2, &format!("/income/{knri_income}")),
        json!({ "amount_per_unit": 3 }),
    )
    .await;
    assert_eq!(other.status, StatusCode::NOT_FOUND);
    assert_eq!(
        delete(router, &t.uri(&p2, &format!("/income/{knri_income}")))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    for (method, path) in [
        (Method::POST, "/income".to_owned()),
        (Method::PATCH, format!("/income/{knri_income}")),
        (Method::DELETE, format!("/income/{knri_income}")),
        (Method::GET, format!("/income/entitlement?asset={}", t.knri)),
        (Method::GET, "/health/rules".to_owned()),
        (Method::PUT, "/health/rules".to_owned()),
    ] {
        let reply = call(router, method, &t.uri("all", &path), Some(json!({}))).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{path}");
        assert_eq!(reply.body["code"], "portfolio_required", "{path}");
    }
    let entitled = t
        .get_in(
            &p2,
            &format!("/income/entitlement?asset={}&pay_date={}", t.wege, t.today),
        )
        .await;
    assert_eq!(number(&entitled.body["quantity"]), dec!(20));
    assert_eq!(
        get(
            router,
            &t.uri(&p2, &format!("/income/entitlement?asset={}", t.knri))
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        delete(router, &t.uri(&p1, &format!("/income/{knri_income}")))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        t.get_in(&p2, "/income")
            .await
            .body
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Objetivos: de uma carteira, de outra e de "Todas", cada um no seu lugar.
    let mut ids = Vec::new();
    for prefix in [p1.as_str(), p2.as_str(), "all"] {
        let created = post(
            router,
            &t.uri(prefix, "/objectives"),
            json!({ "kind": "net_worth", "target": 1_000_000 }),
        )
        .await;
        assert_eq!(
            created.status,
            StatusCode::CREATED,
            "{prefix}: {}",
            created.text
        );
        ids.push(created.body["id"].as_str().unwrap().to_owned());
    }
    for (prefix, id) in [p1.as_str(), p2.as_str(), "all"].iter().zip(&ids) {
        let list = t.get_in(prefix, "/objectives").await;
        let found: Vec<&str> = list.body["objectives"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["id"].as_str().unwrap())
            .collect();
        assert_eq!(found, [id.as_str()], "{prefix}");
    }
    // Objetivo de outra carteira (ou de "Todas") não se edita nem se apaga daqui.
    let theirs = patch(
        router,
        &t.uri(&p1, &format!("/objectives/{}", ids[1])),
        json!({ "target": 5 }),
    )
    .await;
    assert_eq!(theirs.status, StatusCode::NOT_FOUND);
    assert_eq!(
        delete(router, &t.uri(&p1, &format!("/objectives/{}", ids[2])))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        delete(router, &t.uri("all", &format!("/objectives/{}", ids[2])))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    // A meta de renda: uma por alcance, a da carteira e a de "Todas" juntas.
    for prefix in [p1.as_str(), "all"] {
        let goal = put(
            router,
            &t.uri(prefix, "/income/goal"),
            json!({ "target": 100 }),
        )
        .await;
        assert_eq!(goal.status, StatusCode::OK, "{prefix}: {}", goal.text);
    }
    assert!(t.get_in(&p2, "/income/goal").await.body.is_null());
    let all_goal = t.get_in("all", "/income/goal").await;
    assert_eq!(number(&all_goal.body["target"]), dec!(100));

    // Regras: cada carteira com as suas; "Todas" lê as da carteira 1 e só
    // muda o Bazin (da pessoa).
    let off = put(
        router,
        &t.uri(&p2, "/health/rules"),
        json!({ "rules": { "max_asset": { "enabled": false } } }),
    )
    .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.text);
    let max_asset = |body: &Value| -> Value {
        body["rules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["rule"] == "max_asset")
            .unwrap()["enabled"]
            .clone()
    };
    assert_eq!(max_asset(&t.get_in(&p1, "/health/rules").await.body), true);
    assert_eq!(max_asset(&t.get_in(&p2, "/health/rules").await.body), false);
    assert_eq!(
        max_asset(&t.get_in("all", "/analysis/rules").await.body),
        true
    );
    let rule_in_all = put(
        router,
        &t.uri("all", "/analysis/rules"),
        json!({ "rules": { "max_asset": { "enabled": false } } }),
    )
    .await;
    assert_eq!(rule_in_all.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(rule_in_all.body["code"], "portfolio_required");
    let bazin = put(
        router,
        &t.uri("all", "/analysis/rules"),
        json!({ "bazin_yield": 8 }),
    )
    .await;
    assert_eq!(bazin.status, StatusCode::OK, "{}", bazin.text);
    for prefix in [p1.as_str(), p2.as_str()] {
        assert_eq!(
            t.get_in(prefix, "/analysis/rules").await.body["bazin_yield"],
            8.0,
            "{prefix}"
        );
    }
}

/// Os objetivos são apurados no alcance deles: o de "Todas" pela soma das
/// carteiras, o de uma carteira só por ela.
#[tokio::test]
async fn objectives_are_achieved_in_their_own_scope() {
    let t = two().await;
    // O valor de hoje é o da cotação do momento (o provedor falso).
    let knri_value = dec!(10) * dec!(142);
    let wege_value = dec!(20) * dec!(50);
    // Acima de cada carteira sozinha, abaixo da soma.
    let target = knri_value.max(wege_value) + dec!(1);
    assert!(target < knri_value + wege_value);
    for prefix in [t.user.to_string(), t.second.to_string(), "all".to_owned()] {
        let created = post(
            &t.app.router,
            &t.uri(&prefix, "/objectives"),
            json!({ "kind": "net_worth", "target": target }),
        )
        .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    }
    prumo::objectives::record_achieved(&t.db.store, OffsetDateTime::now_utc())
        .await
        .unwrap();
    let achieved: Vec<(Option<Uuid>, bool)> = sqlx::query_as(
        "select portfolio_id, achieved_at is not null from objectives
          where user_id = $1 order by portfolio_id nulls first",
    )
    .bind(t.user)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    let mut expected = vec![(None, true), (Some(t.user), false), (Some(t.second), false)];
    expected[1..].sort_by_key(|(p, _)| *p);
    assert_eq!(achieved, expected);
}

// ------------------------------------------------------------ alertas --

#[derive(Default)]
struct FakeTelegram {
    sent: Mutex<Vec<String>>,
}

#[async_trait]
impl TelegramApi for FakeTelegram {
    async fn username(&self) -> Result<String, TelegramError> {
        Ok("prumo_exemplo_bot".to_owned())
    }

    async fn updates(&self, _: i64, _: std::time::Duration) -> Result<Vec<Update>, TelegramError> {
        Ok(Vec::new())
    }

    async fn send(&self, _: i64, text: &str) -> Result<(), TelegramError> {
        self.sent.lock().unwrap().push(text.to_owned());
        Ok(())
    }
}

/// O resumo diário percorre as carteiras, com o nome de cada uma; o que já foi
/// avisado na carteira 1 antes das várias carteiras (chave de antes, no id da
/// pessoa) não volta.
#[tokio::test]
async fn the_daily_digest_goes_through_each_portfolio() {
    let t = two().await;
    let fake = Arc::new(FakeTelegram::default());
    let today = t.today;
    let noon = move |days: i64| {
        (today + Duration::days(days))
            .with_time(time::macros::time!(12:00))
            .assume_offset(BRASILIA)
    };
    let alerts = AlertService::new(
        t.db.store.clone(),
        Some(Arc::clone(&fake) as Arc<dyn TelegramApi>),
    )
    .with_clock(Arc::new(move || noon(0)));
    t.db.store
        .link_alert_chat(t.user, 4242, noon(0))
        .await
        .unwrap();
    // Um provento amanhã em cada carteira.
    for (portfolio, asset, kind) in [
        (t.user, t.knri, "reit_income"),
        (t.second, t.wege, "dividend"),
    ] {
        let created = post(
            &t.app.router,
            &t.uri(&portfolio.to_string(), "/income"),
            json!({ "asset_id": asset, "kind": kind, "pay_date": (today + Duration::days(1)).to_string(),
                    "amount_per_unit": 1 }),
        )
        .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    }
    let report = alerts.run_digest(noon(0)).await.unwrap();
    assert_eq!(report.sent, 1, "{report:?}");
    let text = fake.sent.lock().unwrap().pop().unwrap();
    let mine = text.find("== Minha carteira ==").expect(&text);
    let reserve = text.find("== Reserva ==").expect(&text);
    assert!(mine < reserve, "{text}");
    assert!(text[mine..reserve].contains("KNRI11 paga amanhã"), "{text}");
    assert!(text[reserve..].contains("WEGE3 paga amanhã"), "{text}");

    // O já avisado: cada carteira com o seu `scope_id`.
    let scopes: Vec<(Uuid,)> =
        sqlx::query_as("select distinct scope_id from alert_seen where user_id = $1 order by 1")
            .bind(t.user)
            .fetch_all(&t.pool)
            .await
            .unwrap();
    let mut expected = vec![(t.user,), (t.second,)];
    expected.sort();
    assert_eq!(scopes, expected);
}
