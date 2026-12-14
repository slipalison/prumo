//! `get_price_history` e `simulate` de ponta a ponta pelo MCP, contra um
//! Postgres de verdade: índices (CDI, IPCA, Ibovespa), o dólar, um título do
//! Tesouro, um símbolo dos EUA por um Yahoo falso, um papel da B3 pelo
//! provisório (`.SA`) e outro pelo histórico desde 1995; as recusas (data
//! futura, antes da cobertura, pontos demais, identificador desconhecido,
//! ativos demais) e o determinismo. Ativos, tickers, ISINs e números são
//! inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use common::market::{paper, session};
use common::mcp::{fixture_with_history, ok, refused, switch_on, Fixture};
use common::{database, Database};
use prumo::b3_history::events::CashRecord;
use prumo::b3_history::save_session;
use prumo::dividends::{DividendEvent, DividendHistory};
use prumo::domain::history_archive::{ArchiveSummary, DemandState, TreasuryDay, TreasuryRow};
use prumo::domain::income_auto::StockAnnouncement;
use prumo::domain::tax::abroad::Ptax;
use prumo::fundamentals::download::Validators;
use prumo::history::{Chart, FullChart, HistoryError, HistoryProvider, IndexCode, Series};
use prumo::store::b3_history::LoadedYear;
use prumo::store::history_archive::{ArchiveFile, DividendCoverage};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::macros::{date, datetime};
use time::{Date, Duration, OffsetDateTime, Weekday};

const LOADED_AT: OffsetDateTime = datetime!(2025-01-02 12:00 UTC);

/// O Yahoo falso: devolve as respostas na ordem; sem resposta, fora do ar.
#[derive(Default)]
struct FakeYahoo {
    answers: Mutex<VecDeque<FullChart>>,
    calls: Mutex<u32>,
}

#[async_trait]
impl HistoryProvider for FakeYahoo {
    async fn index(&self, _: IndexCode, _: Date, _: Date) -> Result<Series, HistoryError> {
        Ok(Vec::new())
    }

    async fn closes(&self, _: &str, _: Date, _: Date) -> Result<Series, HistoryError> {
        Ok(Vec::new())
    }

    async fn full_chart(&self, _: &str, _: Date, _: Date) -> Result<FullChart, HistoryError> {
        *self.calls.lock().unwrap() += 1;
        self.answers
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| HistoryError::Unavailable("sem resposta".into()))
    }
}

/// Os dias de segunda a sexta de `from` a `to`.
fn weekdays(from: Date, to: Date) -> Vec<Date> {
    let mut out = Vec::new();
    let mut d = from;
    while d <= to {
        if !matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday) {
            out.push(d);
        }
        d += Duration::days(1);
    }
    out
}

/// CDI de 0,04% ao dia útil em 2023 e 2024, IPCA de 0,5% ao mês até
/// novembro de 2024, Ibovespa subindo 10 pontos por pregão, PTAX de 5,00 até
/// janeiro de 2024 e 5,50 depois, e o Tesouro Prefixado 2026 (PU de venda
/// subindo R$ 0,20 por dia, o de compra R$ 1 acima; fora de venda em
/// 1º/02/2024).
async fn seed_public(db: &Database) {
    let days = weekdays(date!(2023 - 01 - 02), date!(2024 - 12 - 31));
    let cdi: Series = days.iter().map(|d| (*d, dec!(0.04))).collect();
    db.store.upsert_index(IndexCode::Cdi, &cdi).await.unwrap();
    let mut ipca: Series = Vec::new();
    for year in [2023, 2024] {
        for month in 1..=12u8 {
            if (year, month) != (2024, 12) {
                let first = Date::from_calendar_date(year, month.try_into().unwrap(), 1).unwrap();
                ipca.push((first, dec!(0.5)));
            }
        }
    }
    db.store.upsert_index(IndexCode::Ipca, &ipca).await.unwrap();
    let ibov: Series = days
        .iter()
        .enumerate()
        .map(|(i, d)| (*d, Decimal::from(100_000 + 10 * i as i64)))
        .collect();
    db.store.upsert_index(IndexCode::Ibov, &ibov).await.unwrap();
    let ptax: Vec<(Date, Ptax)> = days
        .iter()
        .map(|d| {
            let sell = if *d < date!(2024 - 02 - 01) {
                dec!(5.00)
            } else {
                dec!(5.50)
            };
            (
                *d,
                Ptax {
                    buy: sell - dec!(0.01),
                    sell,
                },
            )
        })
        .collect();
    db.store.upsert_tax_ptax(&ptax).await.unwrap();
    let rows: Vec<TreasuryRow> = days
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let sell = dec!(800) + Decimal::from(i as i64) * dec!(0.2);
            TreasuryRow {
                symbol: "TD-PRE-20260101".to_owned(),
                day: TreasuryDay {
                    date: *d,
                    buy_rate: Some(dec!(10.1)),
                    sell_rate: Some(dec!(10.2)),
                    buy_price: (*d != date!(2024 - 02 - 01)).then_some(sell + dec!(1)),
                    sell_price: Some(sell),
                    base_price: Some(sell),
                },
            }
        })
        .collect();
    db.store.upsert_treasury_history(&rows).await.unwrap();
    // O Prefixado com Juros Semestrais 2031: paga cupom em janeiro e julho.
    let coupons: Vec<TreasuryRow> = rows
        .iter()
        .map(|r| TreasuryRow {
            symbol: "TD-PREJS-20310101".to_owned(),
            day: r.day,
        })
        .collect();
    db.store.upsert_treasury_history(&coupons).await.unwrap();
    db.store
        .save_treasury_history_load(
            &ArchiveFile {
                etag: None,
                last_modified: None,
            },
            &ArchiveSummary {
                first: days[0],
                last: days[days.len() - 1],
                bonds: 1,
                rows: rows.len(),
                unreadable: 0,
            },
            LOADED_AT,
        )
        .await
        .unwrap();
}

async fn setup(yahoo: Arc<FakeYahoo>) -> (Database, Fixture) {
    let db = database().await;
    seed_public(&db).await;
    let f = fixture_with_history(&db, yahoo).await;
    switch_on(&f).await;
    (db, f)
}

fn num(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("não é número: {value}"))
}

fn close_to(value: &Value, expected: f64, tolerance: f64) {
    let got = num(value);
    assert!(
        (got - expected).abs() <= tolerance,
        "{got} != {expected} (±{tolerance})"
    );
}

fn texts(value: &Value) -> String {
    value.to_string()
}

#[tokio::test]
async fn indexes_the_dollar_and_a_treasury_bond_with_refusals_and_determinism() {
    let (_db, f) = setup(Arc::new(FakeYahoo::default())).await;

    // Por mês, de janeiro a junho de 2024: 130 dias úteis de 0,04%.
    let read = ok(
        &f,
        "get_price_history",
        json!({
            "assets": ["CDI", "ipca", "Ibovespa", "Tesouro Prefixado 2026", "USDBRL"],
            "from": "2024-01-01", "to": "2024-06-30", "interval": "month"
        }),
    )
    .await;
    assert_eq!(read["request"]["interval"], "month");
    let assets = read["assets"].as_array().unwrap();
    assert_eq!(assets.len(), 5);
    let cdi = &assets[0];
    assert_eq!(cdi["symbol"], "CDI");
    assert_eq!(cdi["series"], "rate_index");
    assert_eq!(cdi["points"].as_array().unwrap().len(), 6);
    assert_eq!(cdi["points"][0]["date"], "2024-01-31");
    assert_eq!(cdi["points"][0]["rate"], 0.04);
    // 1,0004^130 − 1 = 5,3365%; ao ano, 1,0004^252 − 1 = 10,6033%.
    close_to(&cdi["stats"]["period_rate_percent"], 5.3365, 0.0001);
    close_to(&cdi["stats"]["annualized_rate_percent"], 10.6033, 0.0001);
    assert_eq!(cdi["stats"]["observations"], 130);
    assert_eq!(cdi["adjustment"]["applied"], "not_applicable");
    // Janeiro: 23 dias úteis, o índice do último (31/01) soma 22 deles, e
    // a variação do mês inclui o do próprio dia 31: 1,0004^23 − 1.
    close_to(&cdi["points"][0]["period_change_percent"], 0.9241, 0.0001);
    // IPCA de 0,5% em seis meses: 1,005^6 − 1 = 3,0378%.
    let ipca = &assets[1];
    close_to(&ipca["stats"]["period_rate_percent"], 3.0378, 0.0001);
    assert_eq!(ipca["points"].as_array().unwrap().len(), 6);
    let ibov = &assets[2];
    assert_eq!(ibov["series"], "points");
    assert!(texts(&ibov["adjustment"]["note"]).contains("retorno total"));
    let bond = &assets[3];
    assert_eq!(bond["symbol"], "TD-PRE-20260101");
    assert_eq!(bond["market"], "treasury");
    let first = &bond["points"][0];
    assert_eq!(first["value"], first["sell_price"]);
    close_to(&first["buy_price"], num(&first["sell_price"]) + 1.0, 1e-9);
    assert!(texts(&bond["fields"]["sell_price"]).contains("resgate"));
    let dollar = &assets[4];
    assert_eq!(dollar["points"][0]["value"], 5.0);
    assert_eq!(dollar["points"][1]["value"], 5.5);
    assert_eq!(dollar["stats"]["min"]["value"], 5.0);

    // O dia exato num sábado vale a sexta, e diz.
    let saturday = ok(
        &f,
        "get_price_history",
        json!({ "assets": ["USDBRL", "TD-PRE-20260101"], "date": "2024-02-03" }),
    )
    .await;
    let usd = &saturday["assets"][0];
    assert_eq!(usd["price_date"], "2024-02-02");
    assert_eq!(usd["value"], 5.5);
    assert!(texts(&usd["warnings"]).contains("vale o de 2024-02-02"));
    // Fora de venda em 1º/02: o PU de compra é nulo.
    let off = ok(
        &f,
        "get_price_history",
        json!({ "assets": ["TD-PRE-20260101"], "date": "2024-02-01" }),
    )
    .await;
    assert_eq!(off["assets"][0]["buy_price"], Value::Null);

    // As recusas.
    let future = refused(
        &f,
        "get_price_history",
        json!({ "assets": ["CDI"], "date": common::mcp::day(5) }),
    )
    .await;
    assert!(future.contains("futuro"), "{future}");
    let before = refused(
        &f,
        "get_price_history",
        json!({ "assets": ["CDI"], "from": "2010-01-04", "to": "2023-06-30" }),
    )
    .await;
    assert!(before.contains("2023-01-02 a 2024-12-31"), "{before}");
    let many = refused(
        &f,
        "get_price_history",
        json!({ "assets": ["CDI"], "from": "2023-01-02", "to": "2024-12-31", "max_points": 100 }),
    )
    .await;
    assert!(
        many.contains("daria 522 pontos (semanal: 105; mensal: 24)"),
        "{many}"
    );
    let unknown = refused(
        &f,
        "get_price_history",
        json!({ "assets": ["Tesouro Fantasia 2099"], "from": "2024-01-02" }),
    )
    .await;
    assert!(unknown.contains("Nenhum ativo"), "{unknown}");
    let eleven: Vec<&str> = vec!["CDI"; 11];
    let too_many = refused(&f, "get_price_history", json!({ "assets": eleven })).await;
    assert!(too_many.contains("de 1 a 10"), "{too_many}");
    let both = refused(
        &f,
        "get_price_history",
        json!({ "assets": ["CDI"], "date": "2024-01-02", "from": "2024-01-02" }),
    )
    .await;
    assert!(both.contains("não os dois"), "{both}");

    // A renda fixa pelo indexador e o título, com os mesmos aportes: R$ 1.000
    // em 1º/01, 1º/02 e 1º/03/2024. No CDI, cada um rende 1,0004 por dia
    // útil até 29/03 (65, 42 e 21 dias): 1000 × (1,0004^65 + 1,0004^42 +
    // 1,0004^21) = 3.051,71; a 110%, 1,00044 por dia: 3.056,93.
    let args = json!({
        "asset": "CDI", "from": "2024-01-01", "to": "2024-03-31", "monthly": 1000,
        "compare_with": [ { "indexer": "CDI", "rate_percent": 110 }, "TD-PRE-20260101",
                          { "indexer": "IPCA", "spread": 6 }, { "indexer": "PRE", "rate": 12 } ]
    });
    let run = ok(&f, "simulate", args.clone()).await;
    let results = run["results"].as_array().unwrap();
    assert_eq!(results.len(), 5);
    assert_eq!(run["contributions_scheduled"], 3);
    for result in results {
        assert_eq!(result["invested"], 3000.0, "{result}");
    }
    assert_eq!(results[0]["name"], "100% do CDI");
    close_to(&results[0]["final_value"], 3051.71, 0.011);
    close_to(&results[1]["final_value"], 3056.93, 0.011);
    assert_eq!(results[0]["purchases"], 3);
    assert_eq!(results[0]["years"][0]["year"], 2024);
    // O título: fora de venda em 1º/02, o aporte espera até 1º/03.
    let bond = &results[2];
    assert_eq!(bond["purchases"], 2);
    assert!(texts(&bond["warnings"]).contains("fora de venda"));
    assert_eq!(bond["unit"], "centésimo");
    // O IPCA de 2024 está guardado até novembro: o período (jan a mar) não
    // avisa nada.
    assert_eq!(results[3]["warnings"], json!([]));
    assert_eq!(results[4]["name"], "Prefixado 12% a.a.");
    assert!(texts(&run["premises"]).contains("Rentabilidade passada não garante a futura"));
    // A mesma entrada dá a mesma saída.
    assert_eq!(ok(&f, "simulate", args).await, run);

    // O IPCA sem dezembro de 2024 avisa.
    let december = ok(
        &f,
        "simulate",
        json!({ "asset": { "indexer": "IPCA", "spread": 6 }, "from": "2024-11-01",
                "to": "2024-12-31", "initial": 1000 }),
    )
    .await;
    assert!(texts(&december["results"][0]["warnings"]).contains("2024-12"));
    let none = refused(
        &f,
        "simulate",
        json!({ "asset": "CDI", "from": "2024-01-01" }),
    )
    .await;
    assert!(none.contains("initial"), "{none}");
    let five = refused(
        &f,
        "simulate",
        json!({ "asset": "CDI", "from": "2024-01-01", "initial": 1,
                "compare_with": ["CDI", "CDI", "CDI", "CDI", "CDI"] }),
    )
    .await;
    assert!(five.contains("até 4"), "{five}");
    let old = refused(
        &f,
        "simulate",
        json!({ "asset": "IBOV", "from": "2020-01-02", "initial": 1000 }),
    )
    .await;
    assert!(old.contains("peça a partir de 2023-01-02"), "{old}");
    let old_cdi = refused(
        &f,
        "simulate",
        json!({ "asset": { "indexer": "PRE", "rate": 10 }, "from": "2020-01-02", "initial": 1000 }),
    )
    .await;
    assert!(old_cdi.contains("calendário da renda fixa"), "{old_cdi}");
    let selic = refused(
        &f,
        "simulate",
        json!({ "asset": "SELIC", "from": "2024-01-02", "initial": 1000 }),
    )
    .await;
    assert!(selic.contains("não tem o"), "{selic}");
    // O título com cupom no período: recusa, com o caminho.
    let coupon = refused(
        &f,
        "simulate",
        json!({ "asset": "TD-PREJS-20310101", "from": "2024-01-02", "to": "2024-12-31",
                "initial": 1000 }),
    )
    .await;
    assert!(coupon.contains("2024-07-01"), "{coupon}");
    assert!(coupon.contains("indexer"), "{coupon}");
    let read = ok(
        &f,
        "get_price_history",
        json!({ "assets": ["TD-PREJS-20310101"], "from": "2024-01-02", "to": "2024-12-31",
                "interval": "week" }),
    )
    .await;
    assert!(texts(&read["assets"][0]["warnings"]).contains("paga antes do vencimento"));
    // Além do último dado: a taxa para, e o aporte sem dia útil não entra.
    let beyond = ok(
        &f,
        "simulate",
        json!({ "asset": "IBOV", "from": "2024-11-01", "to": "2025-03-31", "monthly": 100,
                "whole_units": false }),
    )
    .await;
    let warnings = texts(&beyond["results"][0]["warnings"]);
    assert!(warnings.contains("Dado só até 2024-12-31"), "{warnings}");
    assert!(warnings.contains("não entraram (3)"), "{warnings}");
    assert_eq!(beyond["results"][0]["invested"], 200.0);
    let cdi_beyond = ok(
        &f,
        "simulate",
        json!({ "asset": "CDI", "from": "2024-12-02", "to": "2025-02-28", "monthly": 100 }),
    )
    .await;
    assert!(
        texts(&cdi_beyond["results"][0]["warnings"]).contains("Taxa guardada só até 2024-12-31")
    );
}

/// XMPL: US$ 10 em 2023 e até fevereiro de 2024, US$ 11 desde 1º/03/2024;
/// provento de US$ 0,50 com data ex em 15/02/2024.
fn xmpl() -> FullChart {
    let closes = weekdays(date!(2023 - 01 - 03), date!(2024 - 12 - 31))
        .into_iter()
        .map(|d| {
            let price = if d < date!(2024 - 03 - 01) {
                dec!(10)
            } else {
                dec!(11)
            };
            (d, price)
        })
        .collect();
    FullChart {
        chart: Chart {
            closes,
            splits: Vec::new(),
            traded: Vec::new(),
        },
        dividends: vec![(date!(2024 - 02 - 15), dec!(0.5))],
        currency: Some("USD".into()),
    }
}

#[tokio::test]
async fn a_us_symbol_comes_from_the_source_once_in_dollars_or_reais() {
    let yahoo = Arc::new(FakeYahoo::default());
    yahoo.answers.lock().unwrap().push_back(xmpl());
    let (_db, f) = setup(Arc::clone(&yahoo)).await;

    // Retorno total bruto, em reais: uma cota de US$ 10 com o provento de
    // US$ 0,50 reinvestido a US$ 10 vira 1,05 cota; a US$ 11, US$ 11,55.
    // Ancorado no último preço (US$ 11): antes da data ex, 11 × 10 / 11,55 =
    // 9,52380952; de 15/02 a 29/02, 10; desde 1º/03, 11. Em reais pela PTAX
    // do dia (5,00 em janeiro, 5,50 depois).
    let read = ok(
        &f,
        "get_price_history",
        json!({ "assets": ["XMPL"], "from": "2024-01-02", "to": "2024-03-28",
                "adjustment": "total_return", "currency": "BRL" }),
    )
    .await;
    let asset = &read["assets"][0];
    assert_eq!(asset["market"], "us");
    assert_eq!(asset["currency"], "BRL");
    assert!(texts(&asset["conversion"]).contains("PTAX de venda"));
    assert_eq!(asset["adjustment"]["applied"], "total_return");
    let points = asset["points"].as_array().unwrap();
    assert_eq!(points[0]["date"], "2024-01-02");
    close_to(&points[0]["value"], 47.6190476, 1e-6);
    let feb20 = points.iter().find(|p| p["date"] == "2024-02-20").unwrap();
    close_to(&feb20["value"], 55.0, 1e-6);
    assert_eq!(points.last().unwrap()["value"], 60.5);
    // 60,5 / 47,6190476 − 1 = 27,05%.
    close_to(&asset["stats"]["change_percent"], 27.05, 0.001);
    assert_eq!(asset["stats"]["annualized_percent"], Value::Null);

    // O dia exato num sábado, em dólar: a sexta.
    let day = ok(
        &f,
        "get_price_history",
        json!({ "assets": [{ "symbol": "xmpl", "market": "us" }], "date": "2024-02-17" }),
    )
    .await;
    assert_eq!(day["assets"][0]["price_date"], "2024-02-16");
    assert_eq!(day["assets"][0]["value"], 10.0);
    assert_eq!(day["assets"][0]["currency"], "USD");

    // R$ 1.000 em 1º/01, 1º/02 e 1º/03/2024, em cota inteira:
    // 01/01: US$ 10 × 5,00 = R$ 50 → 20 cotas.
    // 01/02: US$ 10 × 5,50 = R$ 55 → 18 cotas (R$ 990), sobram R$ 10.
    // 15/02: 38 cotas × US$ 0,35 (0,50 menos 30% retidos nos EUA) = US$ 13,30
    //        × 5,50 = R$ 73,15; com os R$ 10, compra 1 cota (R$ 55), sobram
    //        R$ 28,15.
    // 01/03: US$ 11 × 5,50 = R$ 60,50; R$ 1.028,15 compram 16 (R$ 968),
    //        sobram R$ 60,15.
    // 29/03: 55 cotas × 60,50 + 60,15 = R$ 3.387,65.
    let run = ok(
        &f,
        "simulate",
        json!({ "asset": "XMPL", "from": "2024-01-01", "to": "2024-03-31", "monthly": 1000 }),
    )
    .await;
    let r = &run["results"][0];
    assert_eq!(r["units"], 55.0);
    assert_eq!(r["purchases"], 4);
    assert_eq!(r["dividends_received"], 73.15);
    assert_eq!(r["leftover_cash"], 60.15);
    assert_eq!(r["final_value"], 3387.65);
    assert_eq!(r["gain"], 387.65);
    close_to(&r["total_return_percent"], 12.9217, 0.0001);
    assert_eq!(r["unit"], "inteira");
    assert!(texts(&r["conversion"]).contains("PTAX"));
    // Fracionado: o mesmo dinheiro, sem sobra parada.
    let fractional = ok(
        &f,
        "simulate",
        json!({ "asset": "XMPL", "from": "2024-01-01", "to": "2024-03-31", "monthly": 1000,
                "whole_units": false, "reinvest_dividends": false }),
    )
    .await;
    let r = &fractional["results"][0];
    assert_eq!(r["unit"], "fração (8 casas)");
    // Sem reinvestir, o provento fica em caixa: 38,18181818 cotas × 0,35 ×
    // 5,50 = R$ 73,50.
    close_to(&r["dividends_received"], 73.5, 0.001);
    close_to(&r["leftover_cash"], 73.5, 0.001);

    // A fonte foi chamada uma vez para a série inteira; depois, só a ponta
    // (que falha e não impede a leitura).
    assert!(*yahoo.calls.lock().unwrap() >= 1);
    let before = refused(
        &f,
        "simulate",
        json!({ "asset": "XMPL", "from": "2020-01-02", "initial": 1000 }),
    )
    .await;
    assert!(before.contains("2023-01-03"), "{before}");
}

async fn seed_b3(db: &Database) {
    // FICT4 só no que o Prumo guarda do Yahoo (`FICT4.SA`), em 2023.
    let closes: Series = weekdays(date!(2023 - 01 - 02), date!(2023 - 12 - 29))
        .into_iter()
        .map(|d| (d, dec!(20)))
        .collect();
    db.store.insert_prices("FICT4.SA", &closes).await.unwrap();
    // FAKE3 no histórico da B3 de 2024 (ano carregado): R$ 20 até o
    // desdobramento de 1 para 2 (data com 04/03), R$ 10 depois; JCP de R$ 1
    // com data com em 06/03; R$ 9 e R$ 9,50 nos dois últimos pregões.
    let sessions = [
        (date!(2024 - 03 - 01), 2_000),
        (date!(2024 - 03 - 04), 2_000),
        (date!(2024 - 03 - 05), 1_000),
        (date!(2024 - 03 - 06), 1_000),
        (date!(2024 - 03 - 07), 900),
        (date!(2024 - 03 - 08), 950),
    ];
    for (day, cents) in sessions {
        let text = session(day, &[paper("FAKE3", "BRFAKEACNOR1", cents, 1_000_000)]);
        save_session(&db.store, day, &text, LOADED_AT)
            .await
            .unwrap();
    }
    db.store
        .save_b3_history_year(
            &LoadedYear {
                year: 2024,
                rows: 6,
                sessions: 6,
                first_session: Some(date!(2024 - 03 - 01)),
                last_session: Some(date!(2024 - 03 - 08)),
                complete: true,
                validators: Validators::default(),
                downloaded_bytes: 0,
            },
            LOADED_AT,
        )
        .await
        .unwrap();
    db.store
        .save_b3_history_issuer(
            "FAKE",
            Some("FAKE SA"),
            &[CashRecord {
                type_stock: "ON".to_owned(),
                label: "JRS CAP PROPRIO".to_owned(),
                record_date: date!(2024 - 03 - 06),
                rate: dec!(1),
                approved_on: None,
            }],
            &[StockAnnouncement {
                issuer: "FAKE".to_owned(),
                isin: "BRFAKEACNOR1".to_owned(),
                label: "DESDOBRAMENTO".to_owned(),
                record_date: date!(2024 - 03 - 04),
                factor: dec!(100),
                approved_on: None,
            }],
            LOADED_AT,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn a_b3_paper_comes_from_the_b3_history_or_from_the_provisional_series() {
    let (db, f) = setup(Arc::new(FakeYahoo::default())).await;
    seed_b3(&db).await;

    // 2023 não está carregado: o provisório, com a cobertura real.
    let provisional = ok(
        &f,
        "get_price_history",
        json!({ "assets": ["FICT4"], "from": "2023-01-02", "to": "2023-12-29" }),
    )
    .await;
    let asset = &provisional["assets"][0];
    assert_eq!(asset["market"], "b3");
    assert!(texts(&asset["source"]).contains("FICT4.SA"));
    assert!(texts(&asset["notes"]).contains("faltam os anos 2023"));
    assert_eq!(asset["coverage"]["first"], "2023-01-02");

    // FAKE3 pelo histórico da B3. Retorno total bruto (o JCP inteiro,
    // reinvestido no fechamento em que sai do preço): de 10 + 1 sobre 10,
    // zero; ancorado em 9,50, os cinco primeiros valem 9,00.
    let read = ok(
        &f,
        "get_price_history",
        json!({ "assets": ["fake3"], "from": "2024-03-01", "to": "2024-03-08",
                "adjustment": "total_return" }),
    )
    .await;
    let asset = &read["assets"][0];
    assert_eq!(asset["isin"], "BRFAKEACNOR1");
    assert_eq!(asset["kind"], "stock");
    assert!(texts(&asset["source"]).contains("COTAHIST"));
    let values: Vec<f64> = asset["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| num(&p["value"]))
        .collect();
    assert_eq!(values, vec![9.0, 9.0, 9.0, 9.0, 9.0, 9.5]);
    close_to(&asset["stats"]["change_percent"], 5.5556, 0.0001);
    assert!(texts(&asset["notes"]).contains("JCP sem o IR retido"));
    // Por desdobramento: 10, 10, 10, 10, 9 e 9,50.
    let splits = ok(
        &f,
        "get_price_history",
        json!({ "assets": ["FAKE3"], "from": "2024-03-01", "to": "2024-03-08" }),
    )
    .await;
    assert_eq!(splits["assets"][0]["points"][0]["value"], 10.0);
    // Sem ajuste: o que a B3 publicou.
    let raw = ok(
        &f,
        "get_price_history",
        json!({ "assets": ["FAKE3"], "date": "2024-03-04", "adjustment": "none" }),
    )
    .await;
    assert_eq!(raw["assets"][0]["value"], 20.0);

    // A simulação usa o dinheiro líquido: R$ 1.000 em 01/03 compram 50 a
    // R$ 20; o desdobramento deixa 100; o JCP de R$ 1 perde 15% (2024):
    // R$ 85, que compram 9 a R$ 9 (sobram R$ 4). No fim, 109 × 9,50 + 4 =
    // R$ 1.039,50.
    let run = ok(
        &f,
        "simulate",
        json!({ "asset": "FAKE3", "from": "2024-03-01", "to": "2024-03-08", "initial": 1000 }),
    )
    .await;
    let r = &run["results"][0];
    assert_eq!(r["units"], 109.0);
    assert_eq!(r["dividends_received"], 85.0);
    assert_eq!(r["leftover_cash"], 4.0);
    assert_eq!(r["final_value"], 1039.5);
    assert_eq!(r["purchases"], 2);

    // O papel que nenhuma fonte tem.
    let nothing = refused(
        &f,
        "get_price_history",
        json!({ "assets": ["NADA3"], "from": "2024-03-01", "to": "2024-03-08" }),
    )
    .await;
    assert!(nothing.contains("NADA3"), "{nothing}");
}

/// Os proventos da simulação na base de cotas da data ex: a janela de 10 anos
/// da Renda (que o Yahoo dá na base de hoje) volta pelos desdobramentos
/// guardados, e a cobertura diz desde quando a lista é completa.
#[tokio::test]
async fn simulation_dividends_come_in_the_ex_date_share_base() {
    let db = database().await;
    let store = &db.store;
    assert_eq!(
        store.simulation_dividend_coverage("XMPL").await.unwrap(),
        DividendCoverage::Unknown
    );
    // US$ 0,25 em março de 2020 na base de hoje, depois do desdobramento de
    // 1 para 4 de agosto de 2020: US$ 1,00 por cota da época. O de 2021 fica.
    let fetched_at = datetime!(2026-12-01 12:00 UTC);
    store
        .save_dividends(
            "XMPL",
            &DividendHistory {
                currency: "USD".into(),
                events: vec![
                    DividendEvent {
                        ex_date: date!(2020 - 03 - 02),
                        amount: dec!(0.25),
                    },
                    DividendEvent {
                        ex_date: date!(2021 - 03 - 01),
                        amount: dec!(0.5),
                    },
                ],
            },
            fetched_at,
        )
        .await
        .unwrap();
    store
        .save_price_splits(
            "XMPL",
            date!(2000 - 01 - 03),
            &[(date!(2020 - 08 - 31), dec!(4))],
            fetched_at,
        )
        .await
        .unwrap();
    assert_eq!(
        store
            .simulation_dividends("XMPL", date!(2020 - 01 - 01), date!(2021 - 12 - 31))
            .await
            .unwrap(),
        vec![
            (date!(2020 - 03 - 02), dec!(1)),
            (date!(2021 - 03 - 01), dec!(0.5)),
        ]
    );
    assert_eq!(
        store.simulation_dividend_coverage("XMPL").await.unwrap(),
        DividendCoverage::Since(date!(2016 - 12 - 01))
    );
    // A busca sob demanda completa: todo o histórico (o arquivo dela, aqui
    // vazio), já na base da data ex.
    store
        .save_price_demand(
            "XMPL",
            &DemandState {
                found: true,
                currency: Some("USD".into()),
                first_date: Some(date!(2000 - 01 - 03)),
                fetched_at,
                full_at: Some(fetched_at),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        store.simulation_dividend_coverage("XMPL").await.unwrap(),
        DividendCoverage::All
    );
    assert!(store
        .simulation_dividends("XMPL", date!(2020 - 01 - 01), date!(2021 - 12 - 31))
        .await
        .unwrap()
        .is_empty());
}
