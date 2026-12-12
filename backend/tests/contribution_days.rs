//! Carteira › Aportes: os aportes lidos do livro (`GET /contributions/overview`,
//! `/contributions/days` e `/contributions/entries`), com duas carteiras
//! fictícias da mesma pessoa. Aporte = as compras de um dia numa carteira;
//! venda no mesmo dia não desconta; saldo inicial e transferência ficam fora;
//! "Todas" é a soma das carteiras.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::history::{HistoryError, HistoryProvider, IndexCode, Series};
use prumo::performance::{local_date, Performance, BRASILIA};
use serde_json::{json, Value};
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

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

const EMAIL: &str = "aportes-livro@prumo.test";

struct Env {
    db: Database,
    app: TestApp,
    pool: PgPool,
    first: Uuid,
    second: Uuid,
    _dir: tempfile_dir::Dir,
}

impl Env {
    fn router(&self) -> &axum::Router {
        &self.app.router
    }

    async fn asset(&self, portfolio: Uuid, body: Value) -> String {
        let created = post(
            self.router(),
            &format!("/api/v1/portfolios/{portfolio}/assets"),
            body,
        )
        .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
        created.body["id"].as_str().unwrap().to_owned()
    }

    async fn entry(&self, portfolio: Uuid, body: Value) -> String {
        let created = post(
            self.router(),
            &format!("/api/v1/portfolios/{portfolio}/transactions"),
            body,
        )
        .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
        created.body["id"].as_str().unwrap().to_owned()
    }

    async fn read(&self, path: &str) -> Value {
        let reply = get(self.router(), path).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}: {}", reply.text);
        reply.body
    }

    fn all(&self, path: &str) -> String {
        format!("/api/v1/portfolios/all{path}")
    }

    fn one(&self, portfolio: Uuid, path: &str) -> String {
        format!("/api/v1/portfolios/{portfolio}{path}")
    }
}

/// O livro fictício:
///
/// - Carteira 1: em 02/03, KNRI11 10 × 100 (taxa 1,50) e WEGE3 20 × 40,
///   importadas da B3 (um aporte de R$ 1.801,50 com dois itens); em 06/04,
///   uma troca (compra KNRI11 5 × 110, vende WEGE3 10 × 45 com taxa 0,50);
///   em 04/05, só venda de KNRI11; em 01/06, 3 KNRI11 transferidos para a
///   carteira 2; hoje, KNRI11 1 × 130 pelo Aportar; HGLG11 com saldo
///   inicial.
/// - Carteira 2: MXRF11 100 × 10 em 02/03 e 50 × 10 em 01/07.
async fn env() -> Env {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = common::app(&db.store, EMAIL, FakeQuotes::with_market(), &dir.path());
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    let second = create_portfolio(&app.router, "Reserva").await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let env = Env {
        db,
        app,
        pool,
        first: user,
        second,
        _dir: dir,
    };
    let first = env.first;
    let knri = env
        .asset(
            first,
            json!({ "asset_class": "br_reits", "symbol": "KNRI11" }),
        )
        .await;
    let wege = env
        .asset(
            first,
            json!({ "asset_class": "br_stocks", "symbol": "WEGE3" }),
        )
        .await;
    env.asset(
        first,
        json!({ "asset_class": "br_reits", "symbol": "HGLG11", "quantity": 10, "average_price": 150 }),
    )
    .await;
    let mxrf = env
        .asset(
            second,
            json!({ "asset_class": "br_reits", "symbol": "MXRF11" }),
        )
        .await;
    let buy = |asset: &str, date: &str, quantity: i64, price: i64| json!({ "asset_id": asset, "kind": "buy", "trade_date": date, "quantity": quantity, "unit_price": price });
    let b3_knri = env
        .entry(
            first,
            json!({ "asset_id": knri, "kind": "buy", "trade_date": "2026-03-02", "quantity": 10,
                    "unit_price": 100, "fees": 1.5 }),
        )
        .await;
    let b3_wege = env.entry(first, buy(&wege, "2026-03-02", 20, 40)).await;
    env.entry(second, buy(&mxrf, "2026-03-02", 100, 10)).await;
    let swap_buy = env.entry(first, buy(&knri, "2026-04-06", 5, 110)).await;
    env.entry(
        first,
        json!({ "asset_id": wege, "kind": "sell", "trade_date": "2026-04-06", "quantity": 10,
                "unit_price": 45, "fees": 0.5 }),
    )
    .await;
    env.entry(
        first,
        json!({ "asset_id": knri, "kind": "sell", "trade_date": "2026-05-04", "quantity": 2, "unit_price": 120 }),
    )
    .await;
    let moved = post(
        env.router(),
        "/api/v1/transfers",
        json!({ "asset_id": knri, "to_portfolio_id": second, "trade_date": "2026-06-01", "quantity": 3 }),
    )
    .await;
    assert_eq!(moved.status, StatusCode::CREATED, "{}", moved.text);
    env.entry(second, buy(&mxrf, "2026-07-01", 50, 10)).await;
    let aportar = post(
        env.router(),
        "/api/v1/contributions",
        json!({ "amount": 130, "items": [{ "asset_id": knri, "quantity": 1, "unit_price": 130 }] }),
    )
    .await;
    assert_eq!(aportar.status, StatusCode::CREATED, "{}", aportar.text);
    // O que veio da B3 (a importação marca a origem e a linha do extrato) e
    // uma compra manual que a importação reconheceu depois.
    for (id, source) in [
        (&b3_knri, "b3_import"),
        (&b3_wege, "b3_import"),
        (&swap_buy, "manual"),
    ] {
        sqlx::query("update transactions set source = $2, external_ref = $3 where id = $1::uuid")
            .bind(id)
            .bind(source)
            .bind(format!("ref-{id}"))
            .execute(&env.pool)
            .await
            .unwrap();
    }
    env
}

fn dates(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|d| d["date"].as_str().unwrap().to_owned())
        .collect()
}

fn values(list: &Value, key: &str) -> Vec<f64> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|d| d[key].as_f64().unwrap_or(f64::NAN))
        .collect()
}

#[tokio::test]
async fn contributions_are_the_purchases_of_a_day_in_a_portfolio() {
    let env = env().await;
    let first = env.first;
    let today = prumo::domain::income::today_in_brazil(time::OffsetDateTime::now_utc()).to_string();

    let overview = env
        .read(&env.one(first, "/contributions/overview?period=all"))
        .await;
    assert_eq!(overview["period"]["key"], "all");
    assert_eq!(overview["period"]["from"], "2026-03-01", "{overview}");
    assert_eq!(overview["previous"], Value::Null);
    let totals = &overview["totals"];
    // 1.801,50 (dois itens, com a taxa) + 550 (a troca) + 130 (o Aportar).
    assert_eq!(totals["contributions"], 3, "{totals}");
    assert_eq!(totals["buys"], 4);
    assert_eq!(totals["bought"], 2481.5);
    // A venda da troca (449,50, líquida da taxa) e a de 04/05 (240).
    assert_eq!(totals["withdrawn"], 689.5);
    assert_eq!(totals["net"], 1792.0);
    assert_eq!(totals["fees"], 1.5);
    assert_eq!(totals["mean"], 827.17);
    assert_eq!(totals["median"], 550.0);
    assert_eq!(totals["largest"]["date"], "2026-03-02");
    assert_eq!(totals["largest"]["value"], 1801.5);
    assert_eq!(totals["last"]["date"], today.as_str());
    assert_eq!(totals["last"]["value"], 130.0);
    // O saldo inicial do HGLG11 fica à parte; a transferência, fora.
    assert_eq!(overview["opening"]["entries"], 1, "{}", overview["opening"]);
    assert_eq!(overview["opening"]["assets"], 1);
    assert_eq!(overview["excluded"]["transfers"], 1);
    assert_eq!(
        overview["origins"],
        json!({ "b3": 2, "manual": 1, "aportar": 1 })
    );
    let knri = find(&overview["by_asset"], "symbol", "KNRI11");
    assert_eq!(knri["bought"], 1681.5, "{knri}");
    assert_eq!(knri["contributions"], 3);
    assert_eq!(knri["quantity"], 16.0);
    assert_eq!(knri["unit"], "unit");
    let march = find(&overview["months"], "month", "2026-03");
    assert_eq!(march["bought"], 1801.5);
    assert_eq!(march["contributions"], 1);
    assert_eq!(overview["by_portfolio"], Value::Null);
    assert!(overview["bridges"]["objectives_monthly"]["value"].is_number());

    let days = env
        .read(&env.one(first, "/contributions/days?period=all"))
        .await;
    assert_eq!(days["total"], 4, "{days}");
    assert_eq!(
        dates(&days["days"]),
        [today.as_str(), "2026-05-04", "2026-04-06", "2026-03-02"]
    );
    let block = |date: &str| {
        days["days"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["date"] == date)
            .unwrap()
            .clone()
    };
    let march = block("2026-03-02");
    assert_eq!(march["kind"], "contribution");
    assert_eq!(march["key"], format!("2026-03-02:{first}"));
    assert_eq!(march["bought"], 1801.5);
    assert_eq!(march["origins"], json!(["b3"]));
    assert_eq!(march["items"].as_array().unwrap().len(), 2);
    assert_eq!(
        march["items"][0]["symbol"], "KNRI11",
        "do maior para o menor"
    );
    assert_eq!(march["items"][0]["value"], 1001.5);
    assert_eq!(march["items"][0]["origin"], "b3");
    assert_eq!(march["items"][0]["matched_b3"], false);
    // A troca: o aporte são as compras; a venda entra no líquido.
    let swap = block("2026-04-06");
    assert_eq!(swap["kind"], "contribution");
    assert_eq!(swap["sold_same_day"], true);
    assert_eq!(swap["bought"], 550.0);
    assert_eq!(swap["withdrawn"], 449.5);
    assert_eq!(swap["net"], 100.5);
    assert_eq!(values(&swap["items"], "value"), [550.0, -449.5]);
    assert_eq!(swap["items"][0]["matched_b3"], true);
    assert_eq!(swap["items"][0]["origin"], "manual");
    let sale = block("2026-05-04");
    assert_eq!(sale["kind"], "withdrawal");
    assert_eq!(sale["bought"], 0.0);
    assert_eq!(sale["net"], -240.0);
    let aportar = block(&today);
    assert_eq!(aportar["origins"], json!(["aportar"]));
    assert_eq!(aportar["registrations"][0]["amount"], 130.0, "{aportar}");
    assert!(aportar["registrations"][0]["cash_used"].is_number());
    assert_eq!(
        days["kinds"],
        json!({ "buy": 4, "withdrawal": 2, "amortization": 0, "opening": 1, "transfers": 1 })
    );

    // Também o saldo inicial e a transferência, como blocos à parte.
    let more = env
        .read(&env.one(
            first,
            "/contributions/days?period=all&include=opening,transfers",
        ))
        .await;
    assert_eq!(more["total"], 6, "{more}");
    let kinds: Vec<&str> = more["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["kind"].as_str().unwrap())
        .collect();
    assert!(kinds.contains(&"opening") && kinds.contains(&"transfer"));
    let transfer = more["days"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "transfer")
        .unwrap();
    assert_eq!(transfer["bought"], Value::Null);
    assert_eq!(transfer["items"][0]["kind"], "transfer_out");

    // O chip "Último aporte" do Aportar: a primeira compra da lista.
    let last = env
        .read(&env.one(
            first,
            "/contributions/days?period=all&kinds=buy&page_size=1",
        ))
        .await;
    assert_eq!(last["days"][0]["bought"], 130.0);
    assert_eq!(last["total"], 3);

    // O caminho sem prefixo é a carteira 1.
    let plain = env.read("/api/v1/contributions/overview?period=all").await;
    assert_eq!(plain["totals"], overview["totals"]);
}

/// Os blocos de cada tipo da lista inteira, com qualquer recorte: é deles que
/// sai "3 aportes e 1 retirada", e a página não corta a conta.
#[tokio::test]
async fn the_list_counts_its_blocks_by_kind_with_any_cut() {
    let env = env().await;
    let first = env.first;
    let counts = |page: &Value| page["counts"].clone();
    let plain = env
        .read(&env.one(first, "/contributions/days?period=all"))
        .await;
    assert_eq!(
        counts(&plain),
        json!({ "contribution": 3, "withdrawal": 1, "opening": 0, "transfer": 0 }),
        "{plain}"
    );
    // Também mostrar: o saldo inicial e a transferência entram na conta.
    let more = env
        .read(&env.one(
            first,
            "/contributions/days?period=all&include=opening,transfers",
        ))
        .await;
    assert_eq!(
        counts(&more),
        json!({ "contribution": 3, "withdrawal": 1, "opening": 1, "transfer": 1 })
    );
    // Só as vendas: a troca de 06/04 continua um aporte (com a venda à
    // vista), e a venda de 04/05 uma retirada.
    let sales = env
        .read(&env.one(first, "/contributions/days?period=all&kinds=withdrawal"))
        .await;
    assert_eq!(sales["total"], 2, "{sales}");
    assert_eq!(
        counts(&sales),
        json!({ "contribution": 1, "withdrawal": 1, "opening": 0, "transfer": 0 })
    );
    // Com filtro de classe e uma página de um: a conta é da lista inteira.
    let reits = env
        .read(&env.one(
            first,
            "/contributions/days?period=all&asset_class=br_stocks&page_size=1",
        ))
        .await;
    assert_eq!(reits["days"].as_array().unwrap().len(), 1);
    assert_eq!(
        counts(&reits),
        json!({ "contribution": 1, "withdrawal": 1, "opening": 0, "transfer": 0 }),
        "{reits}"
    );
    // Em "Todas", a soma das carteiras; a transferência de dentro, um bloco.
    let all = env
        .read(&env.all("/contributions/days?period=all&include=transfers&page_size=2"))
        .await;
    assert_eq!(
        counts(&all),
        json!({ "contribution": 5, "withdrawal": 1, "opening": 0, "transfer": 1 })
    );
    assert_eq!(all["total"], 7);
}

#[tokio::test]
async fn all_is_the_sum_of_the_portfolios() {
    let env = env().await;
    let all = env
        .read(&env.all("/contributions/overview?period=all"))
        .await;
    let first = env
        .read(&env.one(env.first, "/contributions/overview?period=all"))
        .await;
    let second = env
        .read(&env.one(env.second, "/contributions/overview?period=all"))
        .await;
    // Cada dia em cada carteira conta: 02/03 é um aporte em cada uma.
    assert_eq!(all["totals"]["contributions"], 5, "{}", all["totals"]);
    assert_eq!(second["totals"]["contributions"], 2);
    for key in ["bought", "withdrawn", "net"] {
        let sum = first["totals"][key].as_f64().unwrap() + second["totals"][key].as_f64().unwrap();
        assert!(
            (all["totals"][key].as_f64().unwrap() - sum).abs() < 0.005,
            "{key}"
        );
    }
    assert_eq!(all["totals"]["bought"], 3981.5);
    let parts = all["by_portfolio"].as_array().unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0]["portfolio_id"], env.first.to_string());
    assert_eq!(parts[0]["bought"], 2481.5);
    assert_eq!(parts[1]["bought"], 1500.0);
    assert!(all["months"][0]["by_portfolio"].is_object());
    // A transferência de dentro de "Todas" é uma só, e fica fora.
    assert_eq!(all["excluded"]["transfers"], 1);

    let days = env
        .read(&env.all("/contributions/days?period=all&include=transfers"))
        .await;
    let transfer = days["days"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "transfer")
        .unwrap();
    assert_eq!(transfer["portfolio_id"], Value::Null);
    assert_eq!(transfer["key"], "2026-06-01:all:transfer");
    let item = &transfer["items"][0];
    assert_eq!(item["kind"], "transfer");
    assert_eq!(item["transfer"]["from_portfolio_id"], env.first.to_string());
    assert_eq!(item["transfer"]["to_portfolio_id"], env.second.to_string());
    // No mesmo dia, a carteira 1 vem antes da 2.
    let march: Vec<String> = days["days"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["date"] == "2026-03-02")
        .map(|d| d["portfolio_id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(march, [env.first.to_string(), env.second.to_string()]);

    // A ponte com o Desempenho: com a série refeita, o "Aportes" dele no
    // mesmo trecho é o líquido mais o saldo inicial pelo preço do dia (a
    // transferência de dentro de "Todas" se anula), sem resto.
    let today = local_date(OffsetDateTime::now_utc());
    let first_day = time::macros::date!(2026 - 02 - 01);
    for (symbol, close) in [
        ("KNRI11.SA", 120),
        ("WEGE3.SA", 42),
        ("MXRF11.SA", 10),
        ("HGLG11.SA", 140),
    ] {
        let series: Series = (0..=(today - first_day).whole_days())
            .map(|i| {
                (
                    first_day + time::Duration::days(i),
                    rust_decimal::Decimal::from(close),
                )
            })
            .collect();
        env.db.store.insert_prices(symbol, &series).await.unwrap();
    }
    let job = Performance::new(env.db.store.clone(), Arc::new(NoHistory));
    let evening = today
        .with_time(time::macros::time!(20:00))
        .assume_offset(BRASILIA);
    assert!(job.run_daily(evening).await.unwrap().ran);
    let bridged = env
        .read(&env.all("/contributions/overview?period=all"))
        .await;
    let bridge = &bridged["bridges"]["performance"];
    assert!(bridge.is_object(), "{}", bridged["bridges"]);
    assert_eq!(bridge["net"], 3292.0);
    assert_eq!(bridge["opening"], bridged["opening"]["value_at_day_price"]);
    assert_eq!(bridge["transfers"], 0.0);
    assert_eq!(bridge["other"], 0.0, "{bridge}");
    let parts = ["net", "opening", "adjustments", "transfers", "other"]
        .iter()
        .map(|k| bridge[*k].as_f64().unwrap())
        .sum::<f64>();
    assert!((bridge["contributions"].as_f64().unwrap() - parts).abs() < 0.005);
    // Numa carteira, a perna que sai é fluxo pelo preço do dia (3 × 120).
    let mine = env
        .read(&env.one(env.first, "/contributions/overview?period=all"))
        .await;
    let bridge = &mine["bridges"]["performance"];
    assert_eq!(bridge["net"], 1792.0, "{bridge}");
    assert_eq!(bridge["transfers"], -360.0);
    assert_eq!(bridge["other"], 0.0);
}

#[tokio::test]
async fn the_list_sorts_on_the_server_before_the_page() {
    let env = env().await;
    let by_bought = env
        .read(&env.all("/contributions/days?period=all&sort=bought"))
        .await;
    assert_eq!(by_bought["sort"], "bought");
    assert_eq!(by_bought["direction"], "desc");
    assert_eq!(by_bought["total"], 6);
    assert_eq!(
        values(&by_bought["days"], "bought"),
        [1801.5, 1000.0, 550.0, 500.0, 130.0, 0.0]
    );
    let page = env
        .read(&env.all("/contributions/days?period=all&sort=bought&page=2&page_size=2"))
        .await;
    assert_eq!(
        (page["page"].clone(), page["page_size"].clone()),
        (json!(2), json!(2))
    );
    assert_eq!(page["total"], 6);
    assert_eq!(values(&page["days"], "bought"), [550.0, 500.0]);
    let up = env
        .read(&env.all("/contributions/days?period=all&sort=bought&direction=asc&page_size=2"))
        .await;
    assert_eq!(values(&up["days"], "bought"), [0.0, 130.0]);
    let names = env
        .read(&env.all("/contributions/days?period=all&sort=portfolio"))
        .await;
    // "Minha carteira" antes de "Reserva".
    assert_eq!(names["days"][0]["portfolio_id"], env.first.to_string());
    assert_eq!(names["days"][5]["portfolio_id"], env.second.to_string());

    let entries = env
        .read(&env.all("/contributions/entries?period=all&sort=value"))
        .await;
    assert_eq!(entries["total"], 8, "{entries}");
    let list = values(&entries["entries"], "value");
    assert_eq!(list[0], 1001.5);
    assert_eq!(list[7], -449.5);
    assert_eq!(entries["entries"][0]["date"], "2026-03-02");
    assert_eq!(entries["entries"][0]["portfolio_id"], env.first.to_string());
    let by_symbol = env
        .read(&env.all("/contributions/entries?period=all&sort=symbol&direction=asc&page_size=3"))
        .await;
    let symbols: Vec<&str> = by_symbol["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["symbol"].as_str().unwrap())
        .collect();
    assert_eq!(symbols, ["KNRI11", "KNRI11", "KNRI11"]);
}

#[tokio::test]
async fn filters_cut_items_first_and_the_value_last() {
    let env = env().await;
    let reits = env
        .read(&env.one(
            env.first,
            "/contributions/overview?period=all&asset_class=br_reits",
        ))
        .await;
    assert_eq!(reits["filtered"], true);
    assert_eq!(reits["bridges"], Value::Null);
    // Só o KNRI11 de cada dia: 1.001,50 + 550 + 130.
    assert_eq!(reits["totals"]["contributions"], 3);
    assert_eq!(reits["totals"]["bought"], 1681.5);
    assert_eq!(reits["totals"]["contributions_unfiltered"], 3);
    let days = env
        .read(&env.one(
            env.first,
            "/contributions/days?period=all&asset_class=br_reits",
        ))
        .await;
    let swap = days["days"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["date"] == "2026-04-06")
        .unwrap();
    // A venda de WEGE3 saiu com o filtro: sem venda no dia.
    assert_eq!(swap["sold_same_day"], false, "{swap}");

    let b3 = env
        .read(&env.all("/contributions/overview?period=all&origin=b3"))
        .await;
    assert_eq!(b3["totals"]["contributions"], 1);
    assert_eq!(b3["totals"]["bought"], 1801.5);
    let aportar = env
        .read(&env.all("/contributions/days?period=all&origin=aportar"))
        .await;
    assert_eq!(aportar["total"], 1);
    let wege = env
        .read(&env.all("/contributions/overview?period=all&symbol=wege3"))
        .await;
    assert_eq!(wege["totals"]["contributions"], 1);
    assert_eq!(wege["totals"]["bought"], 800.0);
    assert_eq!(wege["totals"]["withdrawn"], 449.5);
    let big = env
        .read(&env.all("/contributions/days?period=all&min=600&max=2000"))
        .await;
    assert_eq!(values(&big["days"], "bought"), [1801.5, 1000.0], "{big}");

    // As datas: março e abril; o livro não chega ao período anterior.
    let custom = env
        .read(&env.one(
            env.first,
            "/contributions/overview?from=2026-03-01&to=2026-04-30",
        ))
        .await;
    assert_eq!(custom["period"]["key"], "custom");
    assert_eq!(custom["period"]["months"], 2);
    assert_eq!(custom["totals"]["contributions"], 2);
    assert_eq!(custom["totals"]["bought"], 2351.5);
    assert_eq!(custom["previous"]["covered"], false);
    assert_eq!(custom["previous_totals"], Value::Null);
}

/// O ativo sem símbolo (um CDB fictício) aparece no explorador com o id e
/// filtra as três rotas por ele; id inválido, de outra carteira ou que não
/// existe é recusado como os outros valores.
#[tokio::test]
async fn an_asset_without_symbol_filters_by_its_id() {
    let env = env().await;
    let first = env.first;
    let cdb = env
        .asset(
            first,
            json!({ "asset_class": "fixed_income", "display_name": "CDB Fictício" }),
        )
        .await;
    for (date, amount) in [("2026-03-02", 500), ("2026-08-03", 300)] {
        env.entry(
            first,
            json!({ "asset_id": cdb, "kind": "buy", "trade_date": date, "quantity": amount }),
        )
        .await;
    }
    let overview = env
        .read(&env.one(first, "/contributions/overview?period=all"))
        .await;
    let row = find(&overview["by_asset"], "display_name", "CDB Fictício");
    assert_eq!(row["symbol"], Value::Null, "{row}");
    assert_eq!(row["asset_id"], cdb.as_str());
    assert_eq!(row["bought"], 800.0);
    let knri = find(&overview["by_asset"], "symbol", "KNRI11");
    assert_eq!(
        knri["asset_id"],
        Value::Null,
        "com símbolo, o filtro é symbol"
    );

    let only = env
        .read(&env.one(
            first,
            &format!("/contributions/overview?period=all&asset_id={cdb}"),
        ))
        .await;
    assert_eq!(only["filtered"], true);
    assert_eq!(only["bridges"], Value::Null);
    assert_eq!(only["totals"]["contributions"], 2, "{}", only["totals"]);
    assert_eq!(only["totals"]["bought"], 800.0);
    assert_eq!(only["totals"]["contributions_unfiltered"], 4);
    // O explorador não segue o filtro de ativo: é dele que o filtro sai.
    assert_eq!(
        only["by_asset"].as_array().unwrap().len(),
        overview["by_asset"].as_array().unwrap().len()
    );
    let days = env
        .read(&env.one(
            first,
            &format!("/contributions/days?period=all&asset_id={cdb}"),
        ))
        .await;
    assert_eq!(days["total"], 2, "{days}");
    assert_eq!(values(&days["days"], "bought"), [300.0, 500.0]);
    let march = &days["days"][1];
    assert_eq!(march["items"].as_array().unwrap().len(), 1);
    assert_eq!(march["items"][0]["asset_id"], cdb.as_str());
    let entries = env
        .read(&env.one(
            first,
            &format!("/contributions/entries?period=all&asset_id={cdb}"),
        ))
        .await;
    assert_eq!(entries["total"], 2);
    // Em "Todas", o mesmo ativo.
    let all = env
        .read(&env.all(&format!(
            "/contributions/overview?period=all&asset_id={cdb}"
        )))
        .await;
    assert_eq!(all["totals"]["bought"], 800.0);

    let stranger = Uuid::new_v4();
    for (path, message) in [
        (
            env.one(first, "/contributions/overview?asset_id=cdb-1"),
            "Valor desconhecido em asset_id: cdb-1.".to_owned(),
        ),
        (
            env.one(first, &format!("/contributions/days?asset_id={stranger}")),
            format!("Valor desconhecido em asset_id: {stranger}."),
        ),
        // O CDB é da carteira 1: na Reserva, não existe.
        (
            env.one(
                env.second,
                &format!("/contributions/entries?asset_id={cdb}"),
            ),
            format!("Valor desconhecido em asset_id: {cdb}."),
        ),
    ] {
        let reply = get(env.router(), &path).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{path}: {}",
            reply.text
        );
        assert_eq!(reply.body["code"], "validation_failed", "{path}");
        assert_eq!(reply.body["detail"], message.as_str(), "{path}");
    }
}

#[tokio::test]
async fn unknown_values_are_refused() {
    let env = env().await;
    for (path, message) in [
        (
            "/contributions/days?sort=foo",
            "Valor desconhecido em sort: foo.",
        ),
        (
            "/contributions/entries?sort=bought",
            "Valor desconhecido em sort: bought.",
        ),
        (
            "/contributions/days?direction=up",
            "Valor desconhecido em direction: up.",
        ),
        (
            "/contributions/overview?period=1y",
            "Valor desconhecido em period: 1y.",
        ),
        (
            "/contributions/overview?origin=plan",
            "Valor desconhecido em origin: plan.",
        ),
        (
            "/contributions/overview?asset_class=fiis",
            "Valor desconhecido em asset_class: fiis.",
        ),
        (
            "/contributions/days?kinds=sell",
            "Valor desconhecido em kinds: sell.",
        ),
        (
            "/contributions/days?include=splits",
            "Valor desconhecido em include: splits.",
        ),
        (
            "/contributions/days?page_size=500",
            "page_size vai de 1 a 100; veio 500.",
        ),
        (
            "/contributions/overview?period=12m&from=2026-01-01",
            "from e to vao com period=custom.",
        ),
        ("/contributions/overview?min=10&max=5", "min passa de max."),
    ] {
        let reply = get(env.router(), &env.all(path)).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{path}: {}",
            reply.text
        );
        assert_eq!(reply.body["code"], "validation_failed", "{path}");
        assert_eq!(reply.body["detail"], message, "{path}");
    }
    // A visão geral não ordena nem pagina.
    let reply = get(env.router(), &env.all("/contributions/overview?sort=date")).await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.text
    );
}

#[tokio::test]
async fn references_are_what_the_objectives_ask() {
    let env = env().await;
    let today = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());
    let deadline = prumo::domain::income::YearMonth::of(today)
        .shift(120)
        .label();
    let created = post(
        env.router(),
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 1000000, "monthly_contribution": 2400, "real_return": 5,
                "inflation": 4, "target_date": deadline }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let id = created.body["id"].as_str().unwrap().to_owned();
    let need = env.read(&format!("/api/v1/objectives/{id}/need")).await;
    let overview = env
        .read(&env.one(env.first, "/contributions/overview"))
        .await;
    let references = overview["references"].as_array().unwrap();
    assert_eq!(references.len(), 2, "{references:?}");
    let informed = find(&overview["references"], "kind", "objective_informed");
    assert_eq!(informed["objective_id"], id.as_str());
    assert_eq!(informed["objective_kind"], "net_worth");
    assert_eq!(informed["monthly"], 2400.0);
    let asked = find(&overview["references"], "kind", "objective_need");
    // O mesmo "Para chegar no prazo" (cenário base, reais de hoje) dos Objetivos.
    assert_eq!(
        asked["monthly"], need["required_contribution"]["base"]["today"]["amount"],
        "{asked}"
    );
    assert_eq!(asked["deadline"], deadline.as_str());
    assert_eq!(asked["target"], 1000000.0);
    // O nome pronto, o mesmo da tela de Objetivos, nas duas referências.
    assert_eq!(informed["label"], "Patrimônio total");
    assert_eq!(asked["label"], "Patrimônio total");
    for body in [
        json!({ "kind": "monthly_income", "target": 500, "income_mode": "floor",
                "monthly_contribution": 300 }),
        json!({ "kind": "class_value", "asset_class": "br_reits", "target": 50000,
                "monthly_contribution": 200 }),
    ] {
        let created = post(env.router(), "/api/v1/objectives", body).await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    }
    let overview = env
        .read(&env.one(env.first, "/contributions/overview"))
        .await;
    let labels: BTreeMap<String, String> = overview["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["kind"] == "objective_informed")
        .map(|r| {
            (
                r["objective_kind"].as_str().unwrap().to_owned(),
                r["label"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        labels,
        BTreeMap::from([
            (
                "class_value".to_owned(),
                "Valor em Fundos Imobiliários".to_owned()
            ),
            (
                "monthly_income".to_owned(),
                "Renda mensal (todo mês)".to_owned()
            ),
            ("net_worth".to_owned(), "Patrimônio total".to_owned()),
        ])
    );
    // A outra carteira não tem objetivo.
    let other = env
        .read(&env.one(env.second, "/contributions/overview"))
        .await;
    assert_eq!(other["references"], json!([]));
}
