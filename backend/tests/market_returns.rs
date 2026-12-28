//! O retorno no período do Rastreador contra uma B3 falsa, índices falsos e um
//! Postgres de verdade: os índices de referência completados no refazer da
//! tabela, o preenchimento dos pregões antigos da COTAHIST, os proventos que
//! acumulam e o retorno no período gravado no refazer da tabela. E o
//! Rastreador pela API: o período, o benchmark (índice, CDI, papel; um ou
//! vários), o `excess_return` na faixa e na ordem, as recusas com código e o
//! filtro guardado.
//!
//! Companhias, fundos, tickers e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::http::StatusCode;
use common::market::cash as cash_of;
use common::market::*;
use common::*;
use prumo::domain::income_auto::{trading_session, CashAnnouncement, StockAnnouncement};
use prumo::domain::market::{Kind, ScreenRow};
use prumo::domain::returns::{
    AssetReturn, BenchmarkReturn, DividendSource, Gap, Measure, PaidDividend, ReturnPeriod,
    Sessions,
};
use prumo::history::{HistoryError, HistoryProvider, IndexCode, Series};
use prumo::market::b3::{IssuerSource, SessionSource};
use prumo::market::MarketService;
use prumo::store::market::IssuerFacts;
use prumo::store::market_returns::{MarketBenchmarkReturn, MarketReturn, ReturnsSnapshot};
use prumo::store::Store;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::json;
use time::macros::{date, datetime};
use time::{Date, OffsetDateTime, Weekday};

/// Segunda, 30/11/2026, 20h30 em Brasília: o pregão do dia já saiu.
const NOW: OffsetDateTime = datetime!(2026-11-30 23:30 UTC);

/// Os índices em memória: um valor por dia útil (pontos crescendo devagar; o
/// CDI a 0,05% ao dia), até `until` (a fonte atrasada). Guarda cada pedido.
#[derive(Default)]
struct FakeIndexes {
    requests: Mutex<Vec<(IndexCode, Date, Date)>>,
    until: Option<Date>,
}

impl FakeIndexes {
    fn asked(&self) -> Vec<(IndexCode, Date, Date)> {
        self.requests.lock().unwrap().clone()
    }
}

#[async_trait]
impl HistoryProvider for FakeIndexes {
    async fn index(&self, code: IndexCode, from: Date, to: Date) -> Result<Series, HistoryError> {
        self.requests.lock().unwrap().push((code, from, to));
        let mut out = Series::new();
        let mut day = from;
        let mut level = dec!(1000);
        let to = self.until.map_or(to, |until| to.min(until));
        while day <= to {
            if !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday) {
                let value = if code == IndexCode::Cdi {
                    dec!(0.05)
                } else {
                    level
                };
                out.push((day, value));
                level += Decimal::ONE;
            }
            day = day.next_day().unwrap();
        }
        Ok(out)
    }

    async fn closes(&self, _: &str, _: Date, _: Date) -> Result<Series, HistoryError> {
        Err(HistoryError::NotFound)
    }
}

/// Dois pregões (27 e 30/11) com uma ação e um FII.
fn sources() -> (Arc<FakeSessions>, Arc<FakeIssuers>) {
    let sessions = Arc::new(FakeSessions::default());
    {
        let mut files = sessions.files.lock().unwrap();
        for (day, fort, fake) in [
            (date!(2026 - 11 - 27), 4000, 10000),
            (date!(2026 - 11 - 30), 4200, 9500),
        ] {
            files.insert(
                day,
                Ok(session(
                    day,
                    &[
                        paper("FORT3", "BRFORTACNOR1", fort, 100_000_000),
                        paper("FAKE11", "BRFAKECTF007", fake, 50_000_000),
                    ],
                )),
            );
        }
    }
    let issuers = Arc::new(FakeIssuers::default());
    issuers.facts.lock().unwrap().extend(HashMap::from([
        (
            "FORT".to_owned(),
            IssuerFacts {
                venue: "company",
                trading_name: Some("FORTE".into()),
                total_shares: Some(dec!(100)),
                cvm_code: None,
                cash: Vec::new(),
                stock: Vec::new(),
            },
        ),
        (
            "FAKE".to_owned(),
            IssuerFacts {
                venue: "fund",
                trading_name: Some("FII FAKE".into()),
                total_shares: Some(dec!(10000)),
                cvm_code: None,
                cash: Vec::new(),
                stock: Vec::new(),
            },
        ),
    ]));
    (sessions, issuers)
}

fn service(
    store: &Store,
    sessions: &Arc<FakeSessions>,
    issuers: &Arc<FakeIssuers>,
    indexes: &Arc<FakeIndexes>,
) -> MarketService {
    MarketService::new(
        store.clone(),
        Arc::clone(sessions) as Arc<dyn SessionSource>,
        Arc::clone(issuers) as Arc<dyn IssuerSource>,
    )
    .with_history(Arc::clone(indexes) as Arc<dyn HistoryProvider>)
    .with_pause(Duration::ZERO)
}

/// O refazer da tabela completa os índices do retorno no período e o CDI,
/// desde 420 dias antes de hoje e só até o pregão da tabela (o CDI até o
/// pregão anterior); com tudo guardado, a rodada seguinte não pede nada.
#[tokio::test]
async fn the_screen_refresh_completes_the_return_indexes_up_to_its_session() {
    let db = database().await;
    let (sessions, issuers) = sources();
    let indexes = Arc::new(FakeIndexes::default());
    let report = service(&db.store, &sessions, &issuers, &indexes)
        .round(NOW)
        .await;
    assert_eq!(report.screen_rows, Some(2), "{report:?}");

    let start = date!(2025 - 10 - 06);
    let mut asked = indexes.asked();
    asked.sort();
    assert_eq!(
        asked,
        vec![
            (IndexCode::Cdi, start, date!(2026 - 11 - 27)),
            (IndexCode::Ibov, start, date!(2026 - 11 - 30)),
            (IndexCode::Ifix, start, date!(2026 - 11 - 30)),
            (IndexCode::Smll, start, date!(2026 - 11 - 30)),
            (IndexCode::Idiv, start, date!(2026 - 11 - 30)),
            (IndexCode::Ibxx, start, date!(2026 - 11 - 30)),
        ]
    );
    // O piso caiu numa segunda; a fonte respondeu desde ela.
    for code in [
        IndexCode::Ibov,
        IndexCode::Ifix,
        IndexCode::Smll,
        IndexCode::Idiv,
        IndexCode::Ibxx,
    ] {
        assert_eq!(
            db.store.index_bounds(code).await.unwrap(),
            Some((start, date!(2026 - 11 - 30))),
            "{code:?}"
        );
    }
    assert_eq!(
        db.store.index_bounds(IndexCode::Cdi).await.unwrap(),
        Some((start, date!(2026 - 11 - 27)))
    );

    // Sete horas depois a tabela vence pela idade: refeita, sem pedir índice.
    let later = service(&db.store, &sessions, &issuers, &indexes)
        .round(NOW + time::Duration::hours(7))
        .await;
    assert!(later.screen_rows.is_some(), "{later:?}");
    assert_eq!(indexes.asked().len(), 6);
}

/// Sem as fontes de cotação ligadas (sem `with_history`), a tabela sai do
/// mesmo jeito e nenhum índice é pedido.
#[tokio::test]
async fn without_the_history_the_screen_is_built_without_indexes() {
    let db = database().await;
    let (sessions, issuers) = sources();
    let report = MarketService::new(
        db.store.clone(),
        Arc::clone(&sessions) as Arc<dyn SessionSource>,
        Arc::clone(&issuers) as Arc<dyn IssuerSource>,
    )
    .with_pause(Duration::ZERO)
    .round(NOW)
    .await;
    assert_eq!(report.screen_rows, Some(2), "{report:?}");
    assert_eq!(db.store.index_bounds(IndexCode::Smll).await.unwrap(), None);
}

/// O preenchimento dos pregões antigos: até 40 por rodada, do mais velho para
/// o mais novo, só entre 46 e 420 dias atrás; o pregão antigo fica guardado
/// (420 dias), com os ETFs dele (o mesmo tempo).
#[tokio::test]
async fn old_sessions_are_filled_a_few_per_round_and_kept() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (sessions, issuers) = sources();
    let etf = |day: Date| {
        let mut etf = paper("FETF11", "BRFETFCTF000", 10000, 5_000_000);
        etf.bdi = "14";
        session(
            day,
            &[paper("FORT3", "BRFORTACNOR1", 3000, 100_000_000), etf],
        )
    };
    let oldest = date!(2025 - 10 - 06);
    let base = date!(2025 - 12 - 30);
    let recent = date!(2026 - 09 - 01);
    {
        let mut files = sessions.files.lock().unwrap();
        for day in [oldest, base, recent] {
            files.insert(day, Ok(etf(day)));
        }
    }
    // O que já passou da janela guardada sai na rodada.
    for sql in [
        "insert into market_sessions (trade_date, status, rows) values ('2025-10-01', 'read', 1)",
        "insert into market_quotes (symbol, trade_date, isin, kind, short_name, close, traded_value, trades)
         values ('FORT3', '2025-10-01', 'BRFORTACNOR1', 'stock', 'FORTE', 29, 1000, 1)",
        "insert into etf_sessions (symbol, trade_date, close, traded_value, trades)
         values ('FETF11', '2025-10-01', 100, 1000, 1)",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let indexes = Arc::new(FakeIndexes::default());
    let first = service(&db.store, &sessions, &issuers, &indexes)
        .round(NOW)
        .await;
    assert_eq!(first.sessions_read, 2, "{first:?}");
    // Os 40 mais velhos: o de 06/10/2025 veio, o resto é 404 (ausente).
    assert_eq!(first.sessions_backfilled, 1, "{first:?}");
    let count = |sql: &'static str, day: Date| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(sql)
                .bind(day)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    let quotes = "select count(*) from market_quotes where trade_date = $1";
    let etfs = "select count(*) from etf_sessions where trade_date = $1";
    assert_eq!(count(quotes, oldest).await, 1);
    assert_eq!(count(quotes, date!(2025 - 10 - 01)).await, 0);
    assert_eq!(count(etfs, date!(2025 - 10 - 01)).await, 0);
    // O ETF entra com o pregão antigo.
    assert_eq!(count(etfs, oldest).await, 1);

    // As rodadas seguintes andam 40 por vez até o fim da janela antiga.
    let mut backfilled = first.sessions_backfilled;
    let mut rounds = 1;
    loop {
        let report = service(&db.store, &sessions, &issuers, &indexes)
            .round(NOW)
            .await;
        rounds += 1;
        backfilled += report.sessions_backfilled;
        if report.sessions_absent == 0 && report.sessions_backfilled == 0 {
            break;
        }
        assert!(rounds < 12, "o preenchimento não termina: {report:?}");
    }
    assert_eq!(backfilled, 3);
    assert!((7..=9).contains(&rounds), "{rounds} rodadas");
    assert_eq!(count(quotes, base).await, 1);
    assert_eq!(count(quotes, recent).await, 1);
    assert_eq!(count(etfs, base).await, 1);
    assert_eq!(count(etfs, recent).await, 1);
    // Preenchido: nenhum pregão antigo é pedido de novo.
    let calls = sessions.calls.load(std::sync::atomic::Ordering::SeqCst);
    let report = service(&db.store, &sessions, &issuers, &indexes)
        .round(NOW)
        .await;
    assert_eq!(report.sessions_backfilled, 0);
    assert_eq!(
        sessions.calls.load(std::sync::atomic::Ordering::SeqCst),
        calls
    );
}

/// Uma resposta da página do FII FAKE: rendimento de R$ 1,00 no dia 10 de
/// cada mês de `from` a `to` (inclusive), menos os de `skip`, com os valores
/// de `changed`.
fn fund_page(from: Date, to: Date, skip: &[Date], changed: &[(Date, Decimal)]) -> IssuerFacts {
    let mut cash = Vec::new();
    let mut day = from;
    while day <= to {
        if !skip.contains(&day) {
            let rate = changed
                .iter()
                .find(|(d, _)| *d == day)
                .map_or(dec!(1), |(_, r)| *r);
            cash.push(CashAnnouncement {
                label: "RENDIMENTO".into(),
                ..cash_of("FAKE", "BRFAKECTF007", day, rate)
            });
        }
        day = match day.month() {
            time::Month::December => day.replace_year(day.year() + 1).unwrap(),
            _ => day,
        }
        .replace_month(day.month().next())
        .unwrap();
    }
    IssuerFacts {
        venue: "fund",
        trading_name: Some("FII FAKE".into()),
        total_shares: Some(dec!(10000)),
        cvm_code: None,
        cash,
        stock: Vec::new(),
    }
}

/// Os proventos e os eventos em ações da página do emissor acumulam: a
/// leitura nova troca só o período que ela cobre (o corrigido muda, o
/// cancelado sai) e o mais velho fica. O DY do Rastreador continua olhando só
/// os 365 dias até hoje.
#[tokio::test]
async fn the_dividends_accumulate_and_the_yield_still_looks_at_twelve_months() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (sessions, issuers) = sources();
    // A primeira leitura (na rodada) lista de 10/10/2025 a 10/09/2026.
    issuers.facts.lock().unwrap().insert(
        "FAKE".into(),
        fund_page(date!(2025 - 10 - 10), date!(2026 - 09 - 10), &[], &[]),
    );
    let indexes = Arc::new(FakeIndexes::default());
    service(&db.store, &sessions, &issuers, &indexes)
        .round(NOW)
        .await;
    let isin = vec!["BRFAKECTF007".to_owned()];
    assert_eq!(
        db.store.market_dividends(&isin).await.unwrap()[&isin[0]].len(),
        12
    );

    // A seguinte cobre de 10/12/2025 a 10/11/2026: o de março foi cancelado e
    // o de maio corrigido para R$ 1,10.
    let page = fund_page(
        date!(2025 - 12 - 10),
        date!(2026 - 11 - 10),
        &[date!(2026 - 03 - 10)],
        &[(date!(2026 - 05 - 10), dec!(1.10))],
    );
    db.store
        .save_market_issuer("FAKE", &page, NOW)
        .await
        .unwrap();
    let stored = db.store.market_dividends(&isin).await.unwrap()[&isin[0]].clone();
    let dates: Vec<Date> = stored.iter().map(|d| d.record_date).collect();
    // Out/2025 e nov/2025 ficaram; mar/2026 saiu; maio sem repetir.
    assert_eq!(stored.len(), 13, "{stored:?}");
    assert_eq!(dates.first(), Some(&date!(2025 - 10 - 10)));
    assert!(!dates.contains(&date!(2026 - 03 - 10)));
    let may: Vec<(Date, Decimal)> = stored
        .iter()
        .filter(|d| d.record_date == date!(2026 - 05 - 10))
        .map(|d| (d.record_date, d.rate))
        .collect();
    assert_eq!(may, vec![(date!(2026 - 05 - 10), dec!(1.1))]);

    // Uma leitura sem provento nenhum não apaga o histórico.
    let empty = IssuerFacts {
        cash: Vec::new(),
        ..page.clone()
    };
    db.store
        .save_market_issuer("FAKE", &empty, NOW)
        .await
        .unwrap();
    assert_eq!(
        db.store.market_dividends(&isin).await.unwrap()[&isin[0]].len(),
        13
    );
    db.store
        .save_market_issuer("FAKE", &page, NOW)
        .await
        .unwrap();

    // Os eventos em ações também: o desdobramento antigo fica quando a página
    // passa a listar só o grupamento novo.
    let event = |record: Date, label: &str, factor: Decimal| StockAnnouncement {
        issuer: "FAKE".into(),
        isin: "BRFAKECTF007".into(),
        label: label.into(),
        record_date: record,
        factor,
        approved_on: None,
    };
    let with_split = IssuerFacts {
        stock: vec![event(date!(2025 - 10 - 20), "DESDOBRAMENTO", dec!(100))],
        ..page.clone()
    };
    db.store
        .save_market_issuer("FAKE", &with_split, NOW)
        .await
        .unwrap();
    let with_reverse = IssuerFacts {
        stock: vec![event(date!(2026 - 10 - 20), "GRUPAMENTO", dec!(0.5))],
        ..page.clone()
    };
    db.store
        .save_market_issuer("FAKE", &with_reverse, NOW)
        .await
        .unwrap();
    let events = db.store.market_stock_events(&isin).await.unwrap()[&isin[0]].clone();
    let labels: Vec<&str> = events.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, vec!["DESDOBRAMENTO", "GRUPAMENTO"]);
    db.store
        .save_market_issuer("FAKE", &page, NOW)
        .await
        .unwrap();
    sqlx::query("delete from market_stock_events")
        .execute(&pool)
        .await
        .unwrap();

    // O DY: só as datas com de 30/11/2025 a 30/11/2026 (10 × 1,00 + 1,10),
    // nunca os dois mais velhos guardados.
    let read = db.store.market_read_sessions(30).await.unwrap();
    let rows = prumo::market::build_screen(&db.store, &read, NOW)
        .await
        .unwrap();
    let fake = rows.iter().find(|r| r.symbol == "FAKE11").unwrap();
    assert_eq!(fake.dividends_12m, Some(dec!(11.1)));
}

/// Um retorno de papel inventado, com um motivo no total.
fn stored_return(symbol: &str, period: ReturnPeriod, total: Option<Decimal>) -> MarketReturn {
    let window = period.window(date!(2026 - 11 - 30));
    let mut gaps = std::collections::BTreeMap::new();
    if total.is_none() {
        gaps.insert(Measure::TotalReturn, Gap::NoDividendData);
    }
    MarketReturn {
        symbol: symbol.into(),
        isin: Some(format!("BR{symbol}000")),
        value: AssetReturn {
            window,
            base_price_date: Some(date!(2025 - 11 - 28)),
            base_close: Some(dec!(30)),
            price_date: Some(date!(2026 - 11 - 30)),
            close: Some(dec!(33)),
            split_factor: Some(dec!(1)),
            dividends: total.map(|_| dec!(1.2)),
            dividend_items: total.map(|_| {
                vec![
                    PaidDividend {
                        source: DividendSource::Yahoo,
                        label: None,
                        record_date: None,
                        ex_date: date!(2025 - 12 - 15),
                        rate: dec!(1.2),
                        amount: dec!(0.6),
                        pay_date: None,
                    },
                    PaidDividend {
                        source: DividendSource::B3,
                        label: Some("JRS CAP PROPRIO".into()),
                        record_date: Some(date!(2026 - 05 - 29)),
                        ex_date: date!(2026 - 06 - 01),
                        rate: dec!(0.6),
                        amount: dec!(0.6),
                        pay_date: Some(date!(2026 - 06 - 15)),
                    },
                ]
            }),
            price_return: Some(dec!(0.1)),
            total_return: total,
            gaps,
        },
    }
}

fn stored_benchmark(code: IndexCode, value_as_of: Date) -> MarketBenchmarkReturn {
    MarketBenchmarkReturn {
        benchmark: code,
        value: BenchmarkReturn {
            window: ReturnPeriod::TwelveMonths.window(date!(2026 - 11 - 30)),
            value_as_of: Some(value_as_of),
            total_return: Some(dec!(0.08)),
            gap: None,
        },
    }
}

/// A troca grava a tabela e os retornos juntos, lê de volta com os motivos,
/// deixa o ano fechado guardado e diz quando um índice novo deixou os
/// retornos para trás.
#[tokio::test]
async fn the_returns_are_swapped_with_the_screen_and_read_back() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    // Nada calculado ainda: atrás.
    assert!(db.store.market_returns_behind().await.unwrap());
    // Um ano fechado (ainda não calculado pela tarefa) fica na troca.
    sqlx::query(
        "insert into market_returns (symbol, isin, period, base_date, end_date, computed_at)
         values ('FORT3', 'BRFORT3000', '2025', '2024-12-31', '2025-12-31', now())",
    )
    .execute(&pool)
    .await
    .unwrap();
    let snapshot = ReturnsSnapshot {
        assets: vec![
            stored_return("FORT3", ReturnPeriod::TwelveMonths, Some(dec!(0.14))),
            stored_return("FORT3", ReturnPeriod::YearToDate, None),
        ],
        benchmarks: vec![
            stored_benchmark(IndexCode::Ibov, date!(2026 - 11 - 27)),
            stored_benchmark(IndexCode::Cdi, date!(2026 - 11 - 30)),
        ],
    };
    db.store
        .replace_market_screen_and_returns(&[], &snapshot, Some(date!(2026 - 11 - 30)), NOW)
        .await
        .unwrap();
    let symbols = vec!["FORT3".to_owned(), "NADA3".to_owned()];
    let twelve = db
        .store
        .market_returns(ReturnPeriod::TwelveMonths, &symbols)
        .await
        .unwrap();
    assert_eq!(twelve.len(), 1);
    assert_eq!(twelve["FORT3"], snapshot.assets[0]);
    let ytd = db
        .store
        .market_returns(ReturnPeriod::YearToDate, &symbols)
        .await
        .unwrap();
    assert_eq!(ytd["FORT3"], snapshot.assets[1]);
    let gaps: serde_json::Value = sqlx::query_scalar(
        "select gaps from market_returns where symbol = 'FORT3' and period = 'ytd'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        gaps,
        serde_json::json!({ "total_return": "no_dividend_data" })
    );
    let benchmarks = db
        .store
        .market_benchmark_returns(ReturnPeriod::TwelveMonths)
        .await
        .unwrap();
    assert_eq!(benchmarks.len(), 2);
    assert!(benchmarks.contains(&snapshot.benchmarks[0]));
    let run = db.store.market_screen_run().await.unwrap();
    assert_eq!(run.session, Some(date!(2026 - 11 - 30)));

    // A segunda troca apaga os retornos de ytd e 12m, nunca o ano fechado.
    db.store
        .replace_market_screen_and_returns(
            &[],
            &ReturnsSnapshot::default(),
            Some(date!(2026 - 11 - 30)),
            NOW,
        )
        .await
        .unwrap();
    let periods: Vec<String> = sqlx::query_scalar("select period from market_returns")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(periods, vec!["2025".to_owned()]);
    db.store
        .replace_market_screen_and_returns(&[], &snapshot, Some(date!(2026 - 11 - 30)), NOW)
        .await
        .unwrap();

    // O índice guardado não é mais novo que o usado: em dia.
    for sql in [
        "insert into index_history (code, date, value) values ('ibov', '2026-11-27', 1000)",
        "insert into index_history (code, date, value) values ('cdi', '2026-11-27', 0.05)",
        // Depois do fim da janela não conta.
        "insert into index_history (code, date, value) values ('ibov', '2026-12-01', 1010)",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    assert!(!db.store.market_returns_behind().await.unwrap());
    // A taxa do CDI de 30/11 só rende depois do fim: em dia.
    sqlx::query("insert into index_history (code, date, value) values ('cdi', '2026-11-30', 0.05)")
        .execute(&pool)
        .await
        .unwrap();
    assert!(!db.store.market_returns_behind().await.unwrap());
    // O Ibovespa de 30/11 chegou: atrás.
    sqlx::query(
        "insert into index_history (code, date, value) values ('ibov', '2026-11-30', 1005)",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(db.store.market_returns_behind().await.unwrap());
}

/// Um ano de pregões (todo pregão do calendário desde o piso de 420 dias):
/// a FORT3 a R$ 30,00 até 29/12/2025, R$ 35,00 até 26/11/2026, R$ 40,00 em
/// 27/11 e R$ 42,00 em 30/11/2026, com R$ 1,50 de dividendo com data com
/// 30/04/2026; o FAKE11 só negocia desde 02/03/2026.
fn year_of_sessions() -> (Arc<FakeSessions>, Arc<FakeIssuers>) {
    year_of_sessions_with(|_| Vec::new())
}

/// [`year_of_sessions`] com os papéis de `extra(dia)` em cada pregão (os ETFs).
fn year_of_sessions_with(
    extra: impl Fn(Date) -> Vec<Paper<'static>>,
) -> (Arc<FakeSessions>, Arc<FakeIssuers>) {
    let (sessions, issuers) = sources();
    {
        let mut files = sessions.files.lock().unwrap();
        let mut day = date!(2025 - 10 - 06);
        while day <= date!(2026 - 11 - 30) {
            if trading_session(day) {
                let fort = match day {
                    d if d < date!(2025 - 12 - 30) => 3000,
                    d if d < date!(2026 - 11 - 27) => 3500,
                    d if d < date!(2026 - 11 - 30) => 4000,
                    _ => 4200,
                };
                let mut papers = vec![paper("FORT3", "BRFORTACNOR1", fort, 100_000_000)];
                if day >= date!(2026 - 03 - 02) {
                    papers.push(paper("FAKE11", "BRFAKECTF007", 10000, 50_000_000));
                }
                papers.extend(extra(day));
                files.insert(day, Ok(session(day, &papers)));
            }
            day = day.next_day().unwrap();
        }
    }
    issuers.facts.lock().unwrap().get_mut("FORT").unwrap().cash = vec![cash_of(
        "FORT",
        "BRFORTACNOR1",
        date!(2026 - 04 - 30),
        dec!(1.50),
    )];
    (sessions, issuers)
}

/// O refazer da tabela grava o retorno no período de cada papel e de cada
/// índice, nos dois períodos, na mesma troca; o papel que estreou depois da
/// data-base fica sem número, com o motivo.
#[tokio::test]
async fn the_screen_refresh_writes_the_returns_of_papers_and_indexes() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (sessions, issuers) = year_of_sessions();
    let indexes = Arc::new(FakeIndexes::default());
    let report = service(&db.store, &sessions, &issuers, &indexes)
        .with_backfill(400)
        .round(NOW)
        .await;
    assert_eq!(report.screen_rows, Some(2), "{report:?}");
    let symbols = vec!["FORT3".to_owned(), "FAKE11".to_owned()];

    // 12 meses: de 28/11/2025 (30/11 é domingo) a 30/11/2026.
    let twelve = db
        .store
        .market_returns(ReturnPeriod::TwelveMonths, &symbols)
        .await
        .unwrap();
    let fort = &twelve["FORT3"].value;
    assert_eq!(fort.window.base_date, date!(2025 - 11 - 30));
    assert_eq!(fort.window.end_date, date!(2026 - 11 - 30));
    assert_eq!(fort.base_price_date, Some(date!(2025 - 11 - 28)));
    assert_eq!(fort.base_close, Some(dec!(30)));
    assert_eq!(fort.price_date, Some(date!(2026 - 11 - 30)));
    assert_eq!(fort.close, Some(dec!(42)));
    assert_eq!(fort.split_factor, Some(dec!(1)));
    assert_eq!(fort.dividends, Some(dec!(1.5)));
    assert_eq!(fort.price_return, Some(dec!(0.4)));
    // 30 → 35 em 30/12; na data ex (04/05) (35 + 1,50) ÷ 35; depois 40 ÷ 35 e
    // 42 ÷ 40: 30 → 43,80.
    assert_eq!(fort.total_return, Some(dec!(0.46)));
    assert!(fort.gaps.is_empty(), "{:?}", fort.gaps);
    // O provento que a conta usou, guardado com ela (o get_asset_profile o
    // mostra): tipo, data com, data ex (o pregão seguinte), valor.
    let items = fort
        .dividend_items
        .as_ref()
        .expect("a lista vem com a soma");
    let used: Vec<_> = items
        .iter()
        .map(|d| (d.label.as_deref(), d.record_date, d.ex_date, d.amount))
        .collect();
    assert_eq!(
        used,
        vec![(
            Some("DIVIDENDO"),
            Some(date!(2026 - 04 - 30)),
            date!(2026 - 05 - 04),
            dec!(1.5)
        )]
    );
    let fake = &twelve["FAKE11"].value;
    assert_eq!(fake.price_return, None);
    assert_eq!(fake.total_return, None);
    let gaps: serde_json::Value = sqlx::query_scalar(
        "select gaps from market_returns where symbol = 'FAKE11' and period = '12m'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        gaps,
        serde_json::json!({
            "price_return": "listed_after_base_date",
            "total_return": "listed_after_base_date",
        })
    );

    // No ano: de 30/12/2025 (31/12 sem pregão).
    let ytd = db
        .store
        .market_returns(ReturnPeriod::YearToDate, &symbols)
        .await
        .unwrap();
    let fort = &ytd["FORT3"].value;
    assert_eq!(fort.window.base_date, date!(2025 - 12 - 31));
    assert_eq!(fort.base_price_date, Some(date!(2025 - 12 - 30)));
    assert_eq!(fort.price_return, Some(dec!(0.2)));
    // 35 → 43,80.
    assert_eq!(fort.total_return, Some(dec!(0.25142857)));

    // Os índices: o nível do fim sobre o da base (o falso sobe um ponto por
    // dia útil desde 1.000 em 06/10/2025); o CDI a 0,05% ao dia de [base, fim).
    let benchmarks = db
        .store
        .market_benchmark_returns(ReturnPeriod::TwelveMonths)
        .await
        .unwrap();
    assert_eq!(benchmarks.len(), 6);
    let of = |code: IndexCode| {
        benchmarks
            .iter()
            .find(|b| b.benchmark == code)
            .map(|b| b.value)
            .unwrap()
    };
    let ibov = of(IndexCode::Ibov);
    assert_eq!(ibov.total_return, Some(dec!(0.25120308)));
    assert_eq!(ibov.value_as_of, Some(date!(2026 - 11 - 30)));
    assert_eq!(ibov.gap, None);
    for code in [
        IndexCode::Ifix,
        IndexCode::Smll,
        IndexCode::Idiv,
        IndexCode::Ibxx,
    ] {
        assert_eq!(of(code).total_return, Some(dec!(0.25120308)), "{code:?}");
    }
    let cdi = of(IndexCode::Cdi);
    assert_eq!(cdi.total_return, Some(dec!(0.13936078)));
    assert_eq!(cdi.value_as_of, Some(date!(2026 - 11 - 30)));
    let ytd_benchmarks = db
        .store
        .market_benchmark_returns(ReturnPeriod::YearToDate)
        .await
        .unwrap();
    let cdi = ytd_benchmarks
        .iter()
        .find(|b| b.benchmark == IndexCode::Cdi)
        .unwrap();
    assert_eq!(cdi.value.total_return, Some(dec!(0.12689959)));

    // A troca é uma só: a tabela e os retornos têm o mesmo cálculo.
    let stamps: Vec<OffsetDateTime> = sqlx::query_scalar(
        "select distinct computed_at from market_screen
         union select computed_at from market_returns
         union select computed_at from market_benchmark_returns",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(stamps.len(), 1, "{stamps:?}");
}

/// Índice que chega depois da tabela (a tarefa do Desempenho, a fonte
/// atrasada) refaz a tabela na rodada seguinte, mesmo sem pregão novo; sem
/// nada novo, a rodada não refaz.
#[tokio::test]
async fn a_newer_index_rebuilds_the_returns() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (sessions, issuers) = year_of_sessions();
    let indexes = Arc::new(FakeIndexes {
        until: Some(date!(2026 - 11 - 27)),
        ..FakeIndexes::default()
    });
    let first = service(&db.store, &sessions, &issuers, &indexes)
        .with_backfill(400)
        .round(NOW)
        .await;
    assert_eq!(first.screen_rows, Some(2), "{first:?}");
    let ibov = |db: &Database| {
        let store = db.store.clone();
        async move {
            store
                .market_benchmark_returns(ReturnPeriod::TwelveMonths)
                .await
                .unwrap()
                .into_iter()
                .find(|b| b.benchmark == IndexCode::Ibov)
                .unwrap()
                .value
        }
    };
    // O Ibovespa de 30/11 ainda não saiu: vale até 27/11.
    assert_eq!(ibov(&db).await.value_as_of, Some(date!(2026 - 11 - 27)));

    let quiet = service(&db.store, &sessions, &issuers, &indexes)
        .round(NOW + time::Duration::hours(1))
        .await;
    assert_eq!(quiet.screen_rows, None, "{quiet:?}");

    sqlx::query(
        "insert into index_history (code, date, value) values ('ibov', '2026-11-30', 1300)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let rebuilt = service(&db.store, &sessions, &issuers, &indexes)
        .round(NOW + time::Duration::hours(2))
        .await;
    assert_eq!(rebuilt.screen_rows, Some(2), "{rebuilt:?}");
    let value = ibov(&db).await;
    assert_eq!(value.value_as_of, Some(date!(2026 - 11 - 30)));
    assert_eq!(value.total_return, Some(dec!(0.25120308)));
}

// ------------------------------------------------- o Rastreador pela API --

/// O pregão da tabela dos testes do Rastreador.
const SESSION: Date = date!(2026 - 11 - 30);

/// Uma linha inventada da tabela do Rastreador.
fn screen_line(symbol: &str, kind: Kind, sector: &str, name: &str) -> ScreenRow {
    ScreenRow {
        symbol: symbol.into(),
        kind,
        issuer: symbol[..4].into(),
        isin: format!("BR{}000", &symbol[..4]),
        name: name.into(),
        price: dec!(10),
        price_date: SESSION,
        previous_close: Some(dec!(10)),
        liquidity: Some(dec!(1000000)),
        sessions: 30,
        sector: Some(sector.into()),
        subsector: None,
        segment: None,
        values: Default::default(),
        gaps: Default::default(),
        earnings_per_share: None,
        book_value_per_share: None,
        dividends_12m: None,
        total_shares: None,
        judicial_recovery: Some(false),
    }
}

/// O retorno inventado de um papel: preço e total, ou o motivo dos dois.
fn period_return(
    symbol: &str,
    period: ReturnPeriod,
    price: Option<Decimal>,
    total: Option<Decimal>,
    gap: Gap,
) -> MarketReturn {
    let window = period.window(SESSION);
    let base_session = Sessions::default()
        .last_on_or_before(window.base_date)
        .unwrap();
    let mut gaps = std::collections::BTreeMap::new();
    if price.is_none() {
        gaps.insert(Measure::PriceReturn, gap);
    }
    if total.is_none() {
        gaps.insert(Measure::TotalReturn, gap);
    }
    MarketReturn {
        symbol: symbol.into(),
        isin: Some(format!("BR{}000", &symbol[..4])),
        value: AssetReturn {
            window,
            base_price_date: price.map(|_| base_session),
            base_close: price.map(|_| dec!(10)),
            price_date: price.map(|_| SESSION),
            close: price.map(|p| dec!(10) * (Decimal::ONE + p)),
            split_factor: price.map(|_| Decimal::ONE),
            dividends: total.map(|_| dec!(0.4)),
            dividend_items: None,
            price_return: price,
            total_return: total,
            gaps,
        },
    }
}

fn index_return(
    code: IndexCode,
    period: ReturnPeriod,
    total: Option<Decimal>,
) -> MarketBenchmarkReturn {
    MarketBenchmarkReturn {
        benchmark: code,
        value: BenchmarkReturn {
            window: period.window(SESSION),
            value_as_of: total.map(|_| SESSION),
            total_return: total,
            gap: total.is_none().then_some(Gap::HistoryPending),
        },
    }
}

/// A tabela do Rastreador com o retorno no período, inventada (frações):
///
/// | papel  | setor            | ytd preço/total | 12m preço/total |
/// | BANC4  | Financeiro       | 0,12 / 0,15     | 0,20 / 0,25     |
/// | CRED3  | Financeiro       | 0,18 / 0,20     | 0,08 / 0,10     |
/// | POUP3  | Financeiro       | 0,03 / 0,05     | 0,35 / 0,40     |
/// | NOVO3  | Financeiro       | estreou depois  | estreou depois  |
/// | FORT3  | Bens Industriais | 0,10 / 0,12     | 0,26 / 0,30     |
/// | LENT3  | Bens Industriais | 0,01 / 0,02     | 0,04 / 0,05     | (base antes)
/// | PEND3  | Bens Industriais | 0,08 / sem prov.| não calculado   |
/// | FAKE11 | Tijolo           | 0,04 / 0,09     | 0,05 / 0,14     |
/// | PAPL11 | Papel            | -0,02 / 0,01    | -0,05 / 0,03    | (fim antes)
///
/// O LENT3 não negociou no pregão-base comum do ano (a base dele é
/// 23/12/2025) e o PAPL11 não negociou no fim (o fim dele é 25/11/2026).
///
/// Índices (ytd / 12m): IBOV 0,10 / 0,20; IFIX 0,05 / 0,08; SMLL 0,07 /
/// 0,15; IDIV sem dado / 0,18; IBXX 0,11 / 0,19; CDI 0,13 / 0,14.
async fn returns_table(store: &Store) {
    let rows = vec![
        screen_line("BANC4", Kind::Stock, "Financeiro", "BANCO FICTICIO"),
        screen_line("CRED3", Kind::Stock, "Financeiro", "CREDITO FICTICIO"),
        screen_line("POUP3", Kind::Stock, "Financeiro", "POUPANCA FICTICIA"),
        screen_line("NOVO3", Kind::Stock, "Financeiro", "NOVO FICTICIO"),
        screen_line("FORT3", Kind::Stock, "Bens Industriais", "FORTE"),
        screen_line("LENT3", Kind::Stock, "Bens Industriais", "LENTA FICTICIA"),
        screen_line(
            "PEND3",
            Kind::Stock,
            "Bens Industriais",
            "PENDENTE FICTICIA",
        ),
        screen_line("FAKE11", Kind::Fund, "Tijolo", "FII FAKE"),
        screen_line("PAPL11", Kind::Fund, "Papel", "FII PAPEL FICTICIO"),
    ];
    let ytd = ReturnPeriod::YearToDate;
    let twelve = ReturnPeriod::TwelveMonths;
    let both = |symbol: &str, y: (Decimal, Decimal), t: (Decimal, Decimal)| {
        [
            period_return(symbol, ytd, Some(y.0), Some(y.1), Gap::HistoryPending),
            period_return(symbol, twelve, Some(t.0), Some(t.1), Gap::HistoryPending),
        ]
    };
    let mut assets = Vec::new();
    assets.extend(both(
        "BANC4",
        (dec!(0.12), dec!(0.15)),
        (dec!(0.20), dec!(0.25)),
    ));
    assets.extend(both(
        "CRED3",
        (dec!(0.18), dec!(0.20)),
        (dec!(0.08), dec!(0.10)),
    ));
    assets.extend(both(
        "POUP3",
        (dec!(0.03), dec!(0.05)),
        (dec!(0.35), dec!(0.40)),
    ));
    for period in ReturnPeriod::ALL {
        assets.push(period_return(
            "NOVO3",
            period,
            None,
            None,
            Gap::ListedAfterBaseDate,
        ));
    }
    assets.extend(both(
        "FORT3",
        (dec!(0.10), dec!(0.12)),
        (dec!(0.26), dec!(0.30)),
    ));
    assets.extend(both(
        "LENT3",
        (dec!(0.01), dec!(0.02)),
        (dec!(0.04), dec!(0.05)),
    ));
    assets.push(period_return(
        "PEND3",
        ytd,
        Some(dec!(0.08)),
        None,
        Gap::NoDividendData,
    ));
    assets.extend(both(
        "FAKE11",
        (dec!(0.04), dec!(0.09)),
        (dec!(0.05), dec!(0.14)),
    ));
    assets.extend(both(
        "PAPL11",
        (dec!(-0.02), dec!(0.01)),
        (dec!(-0.05), dec!(0.03)),
    ));
    for asset in &mut assets {
        match (asset.symbol.as_str(), asset.value.window.period) {
            ("LENT3", ReturnPeriod::YearToDate) => {
                asset.value.base_price_date = Some(date!(2025 - 12 - 23));
            }
            ("PAPL11", _) => asset.value.price_date = Some(date!(2026 - 11 - 25)),
            _ => {}
        }
    }
    let mut benchmarks = Vec::new();
    for (code, y, t) in [
        (IndexCode::Ibov, Some(dec!(0.10)), dec!(0.20)),
        (IndexCode::Ifix, Some(dec!(0.05)), dec!(0.08)),
        (IndexCode::Smll, Some(dec!(0.07)), dec!(0.15)),
        (IndexCode::Idiv, None, dec!(0.18)),
        (IndexCode::Ibxx, Some(dec!(0.11)), dec!(0.19)),
        (IndexCode::Cdi, Some(dec!(0.13)), dec!(0.14)),
    ] {
        benchmarks.push(index_return(code, ytd, y));
        benchmarks.push(index_return(code, twelve, Some(t)));
    }
    store
        .replace_market_screen_and_returns(
            &rows,
            &ReturnsSnapshot { assets, benchmarks },
            Some(SESSION),
            NOW,
        )
        .await
        .unwrap();
}

fn number(value: &serde_json::Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("sem numero: {value}"))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn symbols(page: &serde_json::Value) -> Vec<&str> {
    page["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["symbol"].as_str().unwrap())
        .collect()
}

async fn screener(store: &Store, dir: &tempfile_dir::Dir) -> TestApp {
    returns_table(store).await;
    app(
        store,
        "retornos@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    )
}

async fn screen(app: &TestApp, criteria: serde_json::Value) -> Reply {
    post(
        &app.router,
        "/api/v1/market/screen",
        json!({ "criteria": criteria }),
    )
    .await
}

/// Os critérios de aceite do retorno no período: acima do benchmark padrão
/// da classe no ano, acima de vários ao mesmo tempo em 12 meses e os bancos
/// acima de um banco no ano, cada resposta com o retorno do benchmark usado.
#[tokio::test]
async fn the_screener_compares_the_period_return_with_the_benchmark() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = screener(&db.store, &dir).await;

    // (a) No ano, acima do benchmark, sem escolher: o Ibovespa nas ações...
    let above = screen(
        &app,
        json!({ "universe": "stocks", "period": "ytd",
                "ranges": { "excess_return": { "min": 0 } }, "sort": "excess_return" }),
    )
    .await;
    assert_eq!(above.status, StatusCode::OK, "{}", above.text);
    assert_eq!(symbols(&above.body), vec!["CRED3", "BANC4", "FORT3"]);
    // A janela nominal e a base efetiva comum (o 31/12 não tem pregão).
    assert_eq!(
        above.body["period"],
        json!({ "code": "ytd", "base_date": "2025-12-31", "base_session": "2025-12-30",
                "end_date": "2026-11-30" })
    );
    assert_eq!(
        above.body["benchmarks"],
        json!([{ "code": "IBOV", "label": "Ibovespa", "kind": "index", "total_return": 0.1,
                 "base_date": "2025-12-31", "end_date": "2026-11-30",
                 "value_as_of": "2026-11-30", "gap": null }])
    );
    let cred = &above.body["rows"][0];
    assert!(close(number(&cred["values"]["price_return"]), 0.18));
    assert!(close(number(&cred["values"]["total_return"]), 0.20));
    assert!(close(number(&cred["values"]["excess_return"]), 0.10));
    assert_eq!(cred["is_benchmark"], false);
    // As datas efetivas de cada linha: a comum, ou a do papel quando foge.
    assert_eq!(
        cred["return_dates"],
        json!({ "base": "2025-12-30", "end": "2026-11-30" })
    );
    let lent = screen(&app, json!({ "universe": "stocks", "period": "ytd" })).await;
    assert_eq!(
        find(&lent.body["rows"], "symbol", "LENT3")["return_dates"],
        json!({ "base": "2025-12-23", "end": "2026-11-30" })
    );
    // ... e o IFIX nos FIIs.
    let funds = screen(
        &app,
        json!({ "universe": "funds", "period": "ytd",
                "ranges": { "excess_return": { "min": 0 } } }),
    )
    .await;
    assert_eq!(funds.status, StatusCode::OK, "{}", funds.text);
    assert_eq!(symbols(&funds.body), vec!["FAKE11"]);
    let papel = screen(&app, json!({ "universe": "funds", "period": "ytd" })).await;
    assert_eq!(
        find(&papel.body["rows"], "symbol", "PAPL11")["return_dates"],
        json!({ "base": "2025-12-30", "end": "2026-11-25" })
    );
    assert_eq!(funds.body["benchmarks"][0]["code"], "IFIX");
    assert!(close(
        number(&funds.body["benchmarks"][0]["total_return"]),
        0.05
    ));
    assert!(close(
        number(&funds.body["rows"][0]["values"]["excess_return"]),
        0.04
    ));

    // (b) Em 12 meses, acima do Ibovespa e do CDI ao mesmo tempo: a folga é
    // sobre o maior (0,20).
    let both = screen(
        &app,
        json!({ "universe": "stocks", "period": "12m", "beat": ["IBOV", "CDI"],
                "ranges": { "excess_return": { "min": 0 } } }),
    )
    .await;
    assert_eq!(both.status, StatusCode::OK, "{}", both.text);
    assert_eq!(symbols(&both.body), vec!["BANC4", "FORT3", "POUP3"]);
    let codes: Vec<(&str, &str)> = both.body["benchmarks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b["code"].as_str().unwrap(), b["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(codes, vec![("IBOV", "index"), ("CDI", "rate")]);
    assert!(close(
        number(&both.body["benchmarks"][1]["total_return"]),
        0.14
    ));
    let fort = find(&both.body["rows"], "symbol", "FORT3");
    assert!(close(number(&fort["values"]["excess_return"]), 0.10));
    // Sem período, 12 meses: a mesma resposta.
    let default = screen(
        &app,
        json!({ "universe": "stocks", "beat": ["ibovespa", "cdi"],
                "ranges": { "excess_return": { "min": 0 } } }),
    )
    .await;
    assert_eq!(default.body["period"]["code"], "12m");
    assert_eq!(default.body["period"]["base_date"], "2025-11-30");
    // 30/11/2025 é domingo: a base efetiva é a sexta.
    assert_eq!(default.body["period"]["base_session"], "2025-11-28");
    assert_eq!(symbols(&default.body), symbols(&both.body));

    // (c) No ano, os bancos acima de um banco: com a faixa no excess_return,
    // o próprio benchmark sai do resultado e da contagem (a folga dele para
    // si mesmo é zero e não responde "quem ficou acima").
    let banks = screen(
        &app,
        json!({ "universe": "stocks", "period": "ytd", "benchmark": "banc4",
                "sectors": ["Financeiro"], "ranges": { "excess_return": { "min": 0 } } }),
    )
    .await;
    assert_eq!(banks.status, StatusCode::OK, "{}", banks.text);
    assert_eq!(symbols(&banks.body), vec!["CRED3"]);
    assert_eq!(banks.body["total"], 1);
    assert_eq!(
        banks.body["benchmarks"],
        json!([{ "code": "BANC4", "label": "BANCO FICTICIO", "kind": "asset",
                 "total_return": 0.15, "base_date": "2025-12-31", "end_date": "2026-11-30",
                 "value_as_of": "2026-11-30", "gap": null }])
    );
    assert_eq!(
        find(&banks.body["rows"], "symbol", "CRED3")["is_benchmark"],
        false
    );
    // Abaixo dele (máximo), também sem ele; e com "incluir quem não tem o
    // dado", o papel sem número entra e o benchmark continua fora.
    let below = screen(
        &app,
        json!({ "universe": "stocks", "period": "ytd", "benchmark": "BANC4",
                "sectors": ["Financeiro"], "ranges": { "excess_return": { "max": 0 } },
                "include_missing": ["excess_return"] }),
    )
    .await;
    assert_eq!(below.status, StatusCode::OK, "{}", below.text);
    assert_eq!(symbols(&below.body), vec!["NOVO3", "POUP3"]);
    assert_eq!(below.body["total"], 2);
    // Sem a faixa, o benchmark fica na lista, marcado, com folga zero.
    let all = screen(
        &app,
        json!({ "universe": "stocks", "period": "ytd", "benchmark": "BANC4",
                "sectors": ["Financeiro"],
                "ranges": { "excess_return": { "min": null, "max": null } } }),
    )
    .await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    assert_eq!(symbols(&all.body), vec!["BANC4", "CRED3", "NOVO3", "POUP3"]);
    let bank = find(&all.body["rows"], "symbol", "BANC4");
    assert_eq!(bank["is_benchmark"], true);
    assert!(close(number(&bank["values"]["excess_return"]), 0.0));
    // Com um índice e um papel, sai só o papel (o índice não é linha).
    let over_index = screen(
        &app,
        json!({ "universe": "stocks", "period": "ytd", "beat": ["IBOV", "BANC4"],
                "sectors": ["Financeiro"], "ranges": { "excess_return": { "min": 0 } } }),
    )
    .await;
    assert_eq!(over_index.status, StatusCode::OK, "{}", over_index.text);
    assert_eq!(symbols(&over_index.body), vec!["CRED3"]);

    // O excesso contra cada tipo: índice da B3, CDI e papel.
    for (benchmark, period, expected) in [
        ("SMLL", "12m", 0.15),
        ("IBrX-100", "12m", 0.11),
        ("cdi", "ytd", -0.01),
        ("POUP3", "12m", -0.10),
        ("FAKE11", "ytd", 0.03),
    ] {
        let page = screen(
            &app,
            json!({ "universe": "stocks", "period": period, "benchmark": benchmark }),
        )
        .await;
        assert_eq!(page.status, StatusCode::OK, "{benchmark}: {}", page.text);
        let fort = find(&page.body["rows"], "symbol", "FORT3");
        assert!(
            close(number(&fort["values"]["excess_return"]), expected),
            "{benchmark}: {fort}"
        );
    }
}

/// Ordenar pelo excesso abre do maior e deixa quem não tem número no fim, nas
/// duas direções; com `include_missing`, quem não tem número passa na faixa,
/// com o motivo.
#[tokio::test]
async fn the_excess_return_sorts_with_the_missing_last_and_can_include_them() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = screener(&db.store, &dir).await;
    let desc = screen(
        &app,
        json!({ "universe": "stocks", "sort": "excess_return" }),
    )
    .await;
    assert_eq!(desc.status, StatusCode::OK, "{}", desc.text);
    assert_eq!(
        symbols(&desc.body),
        vec!["POUP3", "FORT3", "BANC4", "CRED3", "LENT3", "NOVO3", "PEND3"]
    );
    let asc = screen(
        &app,
        json!({ "universe": "stocks", "sort": "excess_return", "direction": "asc" }),
    )
    .await;
    assert_eq!(
        symbols(&asc.body),
        vec!["LENT3", "CRED3", "BANC4", "FORT3", "POUP3", "NOVO3", "PEND3"]
    );
    // Os motivos: estreou depois da data-base; em 12 meses, ainda não
    // calculado (e sem a conta).
    let novo = find(&desc.body["rows"], "symbol", "NOVO3");
    assert_eq!(novo["gaps"]["price_return"], "listed_after_base_date");
    assert_eq!(novo["gaps"]["excess_return"], "listed_after_base_date");
    assert!(novo["values"].get("excess_return").is_none());
    assert_eq!(novo["return_dates"], serde_json::Value::Null);
    let pending = find(&desc.body["rows"], "symbol", "PEND3");
    assert_eq!(pending["gaps"]["total_return"], "history_pending");
    assert_eq!(pending["return_dates"], serde_json::Value::Null);
    // Quantos papéis da tabela (antes dos critérios) esperam o histórico:
    // em 12 meses, o PEND3 (o NOVO3 tem outro motivo); no ano, nenhum.
    assert_eq!(desc.body["facets"]["universe"], 7);
    assert_eq!(desc.body["facets"]["returns_pending"], 1);
    let with_missing = screen(
        &app,
        json!({ "universe": "stocks", "ranges": { "excess_return": { "min": 0 } },
                "include_missing": ["excess_return"], "sort": "excess_return" }),
    )
    .await;
    assert_eq!(
        symbols(&with_missing.body),
        vec!["POUP3", "FORT3", "BANC4", "NOVO3", "PEND3"]
    );
    // No ano, o PEND3 tem o preço e não o total (proventos desconhecidos).
    let ytd = screen(
        &app,
        json!({ "universe": "stocks", "period": "ytd", "sort": "price_return" }),
    )
    .await;
    let pending = find(&ytd.body["rows"], "symbol", "PEND3");
    assert!(close(number(&pending["values"]["price_return"]), 0.08));
    assert_eq!(pending["gaps"]["total_return"], "no_dividend_data");
    assert_eq!(pending["gaps"]["excess_return"], "no_dividend_data");
    assert_eq!(symbols(&ytd.body)[0], "CRED3");
    assert_eq!(ytd.body["facets"]["returns_pending"], 0);
    // Fora do rastreador a linha não tem o retorno do pedido.
    let page = get(&app.router, "/api/v1/market/assets/FORT3").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(
        page.body.get("return_dates"),
        Some(&serde_json::Value::Null)
    );
    assert_eq!(page.body["is_benchmark"], false);
}

/// Benchmark escolhido que não existe, sem retorno ou sem dado: `422` com o
/// código, e o benchmark e o motivo em campos próprios do problema; nunca uma
/// lista vazia no lugar.
#[tokio::test]
async fn a_chosen_benchmark_without_a_number_is_refused_with_its_code() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = screener(&db.store, &dir).await;
    let none = serde_json::Value::Null;
    for (criteria, code, benchmark, gap) in [
        (
            json!({ "universe": "stocks", "benchmark": "XPTO" }),
            "benchmark_unknown",
            json!("XPTO"),
            &none,
        ),
        (
            json!({ "universe": "stocks", "beat": ["IBOV", "selic"] }),
            "benchmark_unknown",
            json!("selic"),
            &none,
        ),
        (
            json!({ "universe": "stocks", "benchmark": "ZZZZ3" }),
            "benchmark_unknown",
            json!("ZZZZ3"),
            &none,
        ),
        (
            json!({ "universe": "stocks", "period": "ytd", "benchmark": "NOVO3" }),
            "benchmark_without_return",
            json!("NOVO3"),
            &json!("listed_after_base_date"),
        ),
        (
            json!({ "universe": "funds", "benchmark": "PEND3" }),
            "benchmark_without_return",
            json!("PEND3"),
            &json!("history_pending"),
        ),
        (
            json!({ "universe": "stocks", "period": "ytd", "benchmark": "PEND3" }),
            "benchmark_without_return",
            json!("PEND3"),
            &json!("no_dividend_data"),
        ),
        (
            json!({ "universe": "stocks", "period": "ytd", "benchmark": "IDIV" }),
            "benchmark_unavailable",
            json!("IDIV"),
            &json!("history_pending"),
        ),
        (
            json!({ "universe": "stocks", "period": "ytd", "beat": ["IBOV", "idiv"] }),
            "benchmark_unavailable",
            json!("IDIV"),
            &json!("history_pending"),
        ),
        (
            json!({ "universe": "stocks", "benchmark": "IBOV", "beat": ["CDI"] }),
            "validation_failed",
            none.clone(),
            &none,
        ),
        (
            json!({ "universe": "stocks", "beat": ["IBOV", "Ibovespa"] }),
            "validation_failed",
            none.clone(),
            &none,
        ),
        (
            json!({ "universe": "stocks",
                    "beat": ["IBOV", "IFIX", "SMLL", "IDIV", "IBXX", "CDI", "FORT3"] }),
            "validation_failed",
            none.clone(),
            &none,
        ),
        (
            json!({ "universe": "stocks", "period": "5y" }),
            "validation_failed",
            none.clone(),
            &none,
        ),
    ] {
        let refused = screen(&app, criteria.clone()).await;
        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{criteria}"
        );
        assert_eq!(refused.body["code"], code, "{criteria}: {}", refused.text);
        assert_eq!(
            refused.body["benchmark"], benchmark,
            "{criteria}: {}",
            refused.text
        );
        assert_eq!(&refused.body["gap"], gap, "{criteria}: {}", refused.text);
        assert!(refused.body["detail"]
            .as_str()
            .is_some_and(|d| !d.is_empty()));
    }
}

/// O benchmark padrão da classe sem número não derruba a tabela: ela sai com
/// o benchmark sem `total_return` (e o motivo) e o `excess_return` de toda
/// linha sem número. A faixa do excesso fica sem ninguém, a menos que o
/// pedido inclua quem não tem o dado. Escolhido, o mesmo índice recusa.
#[tokio::test]
async fn the_class_benchmark_without_a_number_keeps_the_table() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = screener(&db.store, &dir).await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    sqlx::query("delete from market_benchmark_returns where benchmark = 'ibov'")
        .execute(&pool)
        .await
        .unwrap();
    let plain = screen(&app, json!({ "universe": "stocks" })).await;
    assert_eq!(plain.status, StatusCode::OK, "{}", plain.text);
    assert_eq!(plain.body["total"], 7);
    assert_eq!(
        plain.body["benchmarks"],
        json!([{ "code": "IBOV", "label": "Ibovespa", "kind": "index", "total_return": null,
                 "base_date": "2025-11-30", "end_date": "2026-11-30",
                 "value_as_of": null, "gap": "history_pending" }])
    );
    let fort = find(&plain.body["rows"], "symbol", "FORT3");
    assert_eq!(fort["gaps"]["excess_return"], "benchmark_unavailable");
    assert!(fort["values"].get("excess_return").is_none());
    assert!(close(number(&fort["values"]["total_return"]), 0.30));
    // O papel sem retorno total guarda o motivo dele.
    let novo = find(&plain.body["rows"], "symbol", "NOVO3");
    assert_eq!(novo["gaps"]["excess_return"], "listed_after_base_date");

    let ranged = screen(
        &app,
        json!({ "universe": "stocks", "ranges": { "excess_return": { "min": 0 } } }),
    )
    .await;
    assert_eq!(ranged.status, StatusCode::OK, "{}", ranged.text);
    assert_eq!(ranged.body["total"], 0);
    assert_eq!(ranged.body["benchmarks"][0]["gap"], "history_pending");
    let included = screen(
        &app,
        json!({ "universe": "stocks", "ranges": { "excess_return": { "min": 0 } },
                "include_missing": ["excess_return"] }),
    )
    .await;
    assert_eq!(included.body["total"], 7);
    let sorted = screen(
        &app,
        json!({ "universe": "stocks", "sort": "excess_return" }),
    )
    .await;
    assert_eq!(sorted.status, StatusCode::OK, "{}", sorted.text);
    assert_eq!(
        symbols(&sorted.body),
        vec!["BANC4", "CRED3", "FORT3", "LENT3", "NOVO3", "PEND3", "POUP3"]
    );

    let chosen = screen(&app, json!({ "universe": "stocks", "benchmark": "IBOV" })).await;
    assert_eq!(chosen.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(chosen.body["code"], "benchmark_unavailable");
    assert_eq!(chosen.body["benchmark"], "IBOV");
    assert_eq!(chosen.body["gap"], "history_pending");
}

/// Uma réplica da versão anterior refaz a tabela (a rodada vai para o pregão
/// seguinte) sem refazer os retornos: a linha não leva o retorno da janela
/// velha com o período da nova. Sem o da janela da rodada, conta como ainda
/// não calculado, e a contagem dos que esperam diz isso.
#[tokio::test]
async fn returns_of_another_window_never_reach_the_rows() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = screener(&db.store, &dir).await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    sqlx::query("update market_screen_runs set session = '2026-12-01'")
        .execute(&pool)
        .await
        .unwrap();
    let page = screen(&app, json!({ "universe": "stocks", "period": "12m" })).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(page.body["period"]["end_date"], "2026-12-01");
    let fort = page.body["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["symbol"] == "FORT3")
        .unwrap();
    assert_eq!(
        fort["values"]["price_return"],
        serde_json::Value::Null,
        "{fort}"
    );
    assert_eq!(fort["gaps"]["price_return"], "history_pending");
    assert_eq!(fort["return_dates"], serde_json::Value::Null);
    assert_eq!(page.body["facets"]["returns_pending"], 7);
}

/// A tarefa troca a tabela e os retornos no meio de uma leitura do
/// Rastreador: a leitura vê o banco de antes inteiro (a rodada e os
/// benchmarks do mesmo pregão), nunca a rodada de um pregão com os
/// benchmarks do outro (o falso `benchmark_unavailable` no escolhido).
#[tokio::test]
async fn a_swap_in_the_middle_of_a_read_does_not_mix_two_sessions() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = screener(&db.store, &dir).await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    // A troca segura os benchmarks enquanto grava o pregão seguinte.
    let mut swap = pool.begin().await.unwrap();
    for statement in [
        "lock table market_benchmark_returns in access exclusive mode",
        "update market_screen_runs set session = '2026-12-01'",
        "update market_benchmark_returns set end_date = '2026-12-01'",
    ] {
        sqlx::query(statement).execute(&mut *swap).await.unwrap();
    }
    let router = app.router.clone();
    let reading = tokio::spawn(async move {
        post(
            &router,
            "/api/v1/market/screen",
            json!({ "criteria": { "universe": "stocks", "benchmark": "IBOV" } }),
        )
        .await
    });
    // A leitura já leu a rodada e espera pelos benchmarks.
    let mut waited = 0;
    loop {
        let waiting: i64 = sqlx::query_scalar(
            "select count(*) from pg_stat_activity
              where datname = current_database()
                and wait_event_type = 'Lock' and query like '%from market_benchmark_returns%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if waiting > 0 {
            break;
        }
        waited += 1;
        assert!(waited < 200, "a leitura não chegou aos benchmarks");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    swap.commit().await.unwrap();
    let page = reading.await.unwrap();
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(page.body["period"]["end_date"], "2026-11-30");
    assert_eq!(page.body["benchmarks"][0]["code"], "IBOV");
    assert!(close(
        number(&page.body["benchmarks"][0]["total_return"]),
        0.20
    ));
}

/// Banco sem rodada da tabela (antes da primeira montagem): não há janela,
/// e o `period` vem `null` inteiro (o contrato), nunca um código com datas
/// nulas que a tela leria como datas. O padrão da classe vem sem número.
#[tokio::test]
async fn without_a_screen_run_the_period_is_null() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "sem-rodada@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    for criteria in [
        json!({ "universe": "stocks" }),
        json!({ "universe": "funds", "period": "ytd" }),
    ] {
        let page = screen(&app, criteria.clone()).await;
        assert_eq!(page.status, StatusCode::OK, "{criteria}: {}", page.text);
        assert_eq!(page.body["as_of"], serde_json::Value::Null, "{criteria}");
        assert_eq!(page.body["period"], serde_json::Value::Null, "{criteria}");
        assert_eq!(page.body["total"], 0, "{criteria}");
        assert_eq!(
            page.body["benchmarks"][0]["gap"], "history_pending",
            "{criteria}"
        );
    }
}

/// O filtro guardado leva o período e o benchmark de ida e volta; o filtro
/// de antes (sem eles) continua abrindo, nos 12 meses e no padrão da classe.
#[tokio::test]
async fn saved_screens_keep_the_period_and_the_benchmark() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = screener(&db.store, &dir).await;
    let criteria = json!({ "universe": "stocks", "period": "ytd", "benchmark": "BANC4",
                           "sectors": ["Financeiro"],
                           "ranges": { "excess_return": { "min": 0 } },
                           "sort": "excess_return", "direction": "desc" });
    let saved = post(
        &app.router,
        "/api/v1/market/screens",
        json!({ "name": "Bancos acima do BANC4", "criteria": criteria }),
    )
    .await;
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.text);
    let list = get(&app.router, "/api/v1/market/screens").await;
    let back = &find(&list.body["screens"], "name", "Bancos acima do BANC4")["criteria"];
    assert_eq!(back, &criteria);
    let page = screen(&app, back.clone()).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    // Com a faixa no excess_return, o BANC4 (o benchmark) sai do resultado.
    assert_eq!(symbols(&page.body), vec!["CRED3"]);

    let old = json!({ "universe": "funds", "sort": "dividend_yield", "direction": "desc" });
    let saved = post(
        &app.router,
        "/api/v1/market/screens",
        json!({ "name": "FIIs de antes", "criteria": old }),
    )
    .await;
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.text);
    let page = screen(&app, old).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(page.body["period"]["code"], "12m");
    assert_eq!(page.body["benchmarks"][0]["code"], "IFIX");

    for (criteria, code) in [
        (
            json!({ "universe": "stocks", "benchmark": "o melhor" }),
            "benchmark_unknown",
        ),
        (
            json!({ "universe": "stocks", "benchmark": "IBOV", "beat": ["CDI"] }),
            "validation_failed",
        ),
        (
            json!({ "universe": "stocks", "period": "ontem" }),
            "validation_failed",
        ),
    ] {
        let refused = post(
            &app.router,
            "/api/v1/market/screens",
            json!({ "name": "Recusado", "criteria": criteria }),
        )
        .await;
        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{criteria}"
        );
        assert_eq!(refused.body["code"], code, "{criteria}");
    }
}

/// Um ETF da B3 no pregão (BDI 14, cota de fundo de índice).
fn etf_paper(symbol: &'static str, isin: &'static str, close_cents: i64) -> Paper<'static> {
    let mut etf = paper(symbol, isin, close_cents, 20_000_000);
    etf.bdi = "14";
    etf
}

/// O FETF11 a R$ 100,00 até 29/12/2025, R$ 108,00 até 26/11/2026 e
/// R$ 120,00 desde 27/11 (acumula: nada pago no Yahoo); o SALT11 desdobra de
/// 1 para 10 em junho de 2026 sem ajuste (de R$ 100,00 para R$ 10,50).
fn sessions_with_etfs() -> (Arc<FakeSessions>, Arc<FakeIssuers>) {
    year_of_sessions_with(|day| {
        let fetf = match day {
            d if d < date!(2025 - 12 - 30) => 10000,
            d if d < date!(2026 - 11 - 27) => 10800,
            _ => 12000,
        };
        let salt = if day < date!(2026 - 06 - 01) {
            10000
        } else {
            1050
        };
        vec![
            etf_paper("FETF11", "BRFETFCTF000", fetf),
            etf_paper("SALT11", "BRSALTCTF000", salt),
        ]
    })
}

/// ETF como benchmark pelo ticker: a tarefa guarda os ETFs pelo mesmo tempo
/// da série e grava o retorno de cada um (sem ISIN, fora da tabela); o
/// Rastreador mede o excesso contra ele, com o nome da lista da B3. O ETF com
/// um desdobramento que ninguém ajustou fica sem número e recusa.
#[tokio::test]
async fn an_etf_is_a_benchmark_by_its_ticker() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (sessions, issuers) = sessions_with_etfs();
    for sql in [
        "insert into dividend_fetches (symbol, currency, fetched_at)
         values ('FETF11.SA', 'BRL', '2026-11-29T12:00:00Z'), ('SALT11.SA', 'BRL', '2026-11-29T12:00:00Z')",
        "insert into etf_b3_listing (acronym, b3_id, kind, name, listed_at)
         values ('FETF', 1, 'etf', 'FETF FUNDO DE INDICE FICTICIO', now())",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let indexes = Arc::new(FakeIndexes::default());
    let report = service(&db.store, &sessions, &issuers, &indexes)
        .with_backfill(400)
        .round(NOW)
        .await;
    assert_eq!(report.screen_rows, Some(2), "{report:?}");

    // O retorno do ETF fica gravado pelo ticker, sem ISIN.
    let etfs = vec!["FETF11".to_owned(), "SALT11".to_owned()];
    let twelve = db
        .store
        .market_returns(ReturnPeriod::TwelveMonths, &etfs)
        .await
        .unwrap();
    let fetf = &twelve["FETF11"];
    assert_eq!(fetf.isin, None);
    assert_eq!(fetf.value.base_price_date, Some(date!(2025 - 11 - 28)));
    assert_eq!(fetf.value.price_return, Some(dec!(0.2)));
    assert_eq!(fetf.value.total_return, Some(dec!(0.2)));
    let salt = &twelve["SALT11"].value;
    assert_eq!(salt.total_return, None);
    assert_eq!(
        salt.gaps.get(&Measure::TotalReturn),
        Some(&Gap::UnadjustedCorporateEvent)
    );
    let ytd = db
        .store
        .market_returns(ReturnPeriod::YearToDate, &etfs)
        .await
        .unwrap();
    assert_eq!(ytd["FETF11"].value.total_return, Some(dec!(0.11111111)));

    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "etf@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let page = screen(&app, json!({ "universe": "stocks", "benchmark": "fetf11" })).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(
        page.body["benchmarks"],
        json!([{ "code": "FETF11", "label": "FETF FUNDO DE INDICE FICTICIO", "kind": "asset",
                 "total_return": 0.2, "base_date": "2025-11-30", "end_date": "2026-11-30",
                 "value_as_of": "2026-11-30", "gap": null }])
    );
    // O ETF não entra na tabela; a FORT3 rendeu 46% no total, 26 p.p. acima.
    assert_eq!(symbols(&page.body), vec!["FORT3"]);
    let fort = find(&page.body["rows"], "symbol", "FORT3");
    assert!(close(number(&fort["values"]["excess_return"]), 0.26));
    let both = screen(
        &app,
        json!({ "universe": "funds", "period": "ytd", "beat": ["IFIX", "FETF11"] }),
    )
    .await;
    assert_eq!(both.status, StatusCode::OK, "{}", both.text);
    assert_eq!(both.body["benchmarks"][1]["code"], "FETF11");

    let refused = screen(&app, json!({ "universe": "stocks", "benchmark": "SALT11" })).await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text
    );
    assert_eq!(refused.body["code"], "benchmark_without_return");
    assert_eq!(refused.body["benchmark"], "SALT11");
    assert_eq!(refused.body["gap"], "unadjusted_corporate_event");
    let unknown = screen(&app, json!({ "universe": "stocks", "benchmark": "ZZZZ11" })).await;
    assert_eq!(
        unknown.body["code"], "benchmark_unknown",
        "{}",
        unknown.text
    );
}

/// O pregão antigo que a B3 respondeu sem arquivo (404) é pedido de novo:
/// enquanto a resposta não vale (três tentativas), ele é "ainda em leitura",
/// não feriado; o arquivo que volta é lido. O que nunca volta, num dia em que
/// o Ibovespa fechou, é pregão que a B3 não tem mais, com motivo próprio.
/// Antes, um 404 no preenchimento virava feriado para sempre e a data-base
/// andava para o pregão anterior.
#[tokio::test]
async fn an_old_session_without_a_file_is_tried_again_before_it_counts() {
    let base = date!(2025 - 11 - 28);
    let later = |hours: i64| NOW + time::Duration::hours(hours);
    for comes_back in [true, false] {
        let db = database().await;
        let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
        let (sessions, issuers) = year_of_sessions();
        let file = sessions.files.lock().unwrap().remove(&base).unwrap();
        let indexes = Arc::new(FakeIndexes::default());
        let market = service(&db.store, &sessions, &issuers, &indexes).with_backfill(400);
        market.round(NOW).await;
        let store = &db.store;
        let fort_in = |period| async move {
            store
                .market_returns(period, &["FORT3".to_owned()])
                .await
                .unwrap()["FORT3"]
                .value
                .clone()
        };
        // Uma resposta sem arquivo ainda não vale: a data-base fica em leitura.
        let first = fort_in(ReturnPeriod::TwelveMonths).await;
        assert_eq!(
            first.gaps.get(&Measure::PriceReturn),
            Some(&Gap::HistoryPending),
            "{first:?}"
        );
        if comes_back {
            sessions.files.lock().unwrap().insert(base, file);
            let report = market.round(later(13)).await;
            assert_eq!(report.sessions_backfilled, 1, "{report:?}");
            let fort = fort_in(ReturnPeriod::TwelveMonths).await;
            assert_eq!(fort.base_price_date, Some(base));
            assert_eq!(fort.price_return, Some(dec!(0.4)));
            continue;
        }
        market.round(later(13)).await;
        market.round(later(26)).await;
        // Três respostas sem arquivo num dia em que o Ibovespa fechou: a B3
        // não tem mais o arquivo. Nada de pedir de novo, e o motivo é dele.
        market.round(later(39)).await;
        let tries: i32 =
            sqlx::query_scalar("select absent_tries from market_sessions where trade_date = $1")
                .bind(base)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(tries, 3, "o pregão sem arquivo foi pedido de novo");
        let fort = fort_in(ReturnPeriod::TwelveMonths).await;
        assert_eq!(fort.base_price_date, None, "{fort:?}");
        assert_eq!(
            fort.gaps.get(&Measure::PriceReturn),
            Some(&Gap::SessionUnavailable)
        );
        // O ano (data-base 31/12/2025) não passa por ele.
        let ytd = fort_in(ReturnPeriod::YearToDate).await;
        assert!(ytd.price_return.is_some(), "{ytd:?}");
    }
}

/// O emissor relido depois do fim da janela continua cobrindo a borda dos 12
/// meses: a leitura de 27/11 já listava desde 27/11/2025, e a de 01/12 (que
/// sozinha lista só desde 01/12/2025, depois da data-base de 30/11/2025) soma
/// com ela. Antes, a cobertura olhava só a última leitura, e o FORT3 (que não
/// tem Yahoo) caía em `no_dividend_data` a cada releitura.
#[tokio::test]
async fn an_issuer_read_after_the_window_end_keeps_the_border_covered() {
    let db = database().await;
    let (sessions, issuers) = year_of_sessions();
    let indexes = Arc::new(FakeIndexes::default());
    let market = service(&db.store, &sessions, &issuers, &indexes).with_backfill(400);
    let first = market.round(datetime!(2026-11-27 23:30 UTC)).await;
    assert!(first.issuers_fetched > 0, "{first:?}");
    let later = market.round(datetime!(2026-12-01 12:00 UTC)).await;
    assert!(
        later.issuers_fetched > 0,
        "o emissor tem de ser relido: {later:?}"
    );
    assert_eq!(later.screen_rows, Some(2), "{later:?}");
    let twelve = db
        .store
        .market_returns(ReturnPeriod::TwelveMonths, &["FORT3".to_owned()])
        .await
        .unwrap();
    let fort = &twelve["FORT3"].value;
    assert_eq!(fort.window.base_date, date!(2025 - 11 - 30));
    assert_eq!(fort.window.end_date, date!(2026 - 11 - 30));
    assert_eq!(
        fort.gaps.get(&Measure::TotalReturn),
        None,
        "{:?}",
        fort.gaps
    );
    assert_eq!(fort.total_return, Some(dec!(0.46)));
}

/// O ticker que negociou como ETF (BDI 14) e depois como FII (BDI 12) dentro
/// da janela de 420 dias aparece nas duas séries: a troca grava uma linha só,
/// a da tabela (a classe de agora vence), em vez de violar a chave de
/// `market_returns` e derrubar a troca inteira a cada rodada.
#[tokio::test]
async fn a_ticker_that_was_an_etf_and_is_now_in_the_table_keeps_one_return() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (sessions, issuers) = year_of_sessions_with(|day| {
        if day < date!(2026 - 06 - 01) {
            vec![etf_paper("TROC11", "BRTROCCTF000", 10000)]
        } else {
            vec![paper("TROC11", "BRTROCCTF000", 11000, 30_000_000)]
        }
    });
    let indexes = Arc::new(FakeIndexes::default());
    let report = service(&db.store, &sessions, &issuers, &indexes)
        .with_backfill(400)
        .round(NOW)
        .await;
    assert_eq!(report.screen_rows, Some(3), "{report:?}");
    let as_etf: i64 =
        sqlx::query_scalar("select count(*) from etf_sessions where symbol = 'TROC11'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(as_etf > 0, "o TROC11 tem de estar também na série dos ETFs");
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "select period, isin from market_returns where symbol = 'TROC11' order by period",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![
            ("12m".to_owned(), Some("BRTROCCTF000".to_owned())),
            ("ytd".to_owned(), Some("BRTROCCTF000".to_owned())),
        ]
    );
}

/// O volume dos ETFs que uma réplica da versão anterior apagou (guardava 120
/// dias) volta: o pregão que gravou ETF e perdeu as linhas é lido de novo só
/// para eles; o pregão que não tinha ETF nenhum, não.
#[tokio::test]
async fn etf_sessions_lost_to_the_old_version_are_read_again() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (sessions, issuers) = sessions_with_etfs();
    let indexes = Arc::new(FakeIndexes::default());
    service(&db.store, &sessions, &issuers, &indexes)
        .with_backfill(400)
        .round(NOW)
        .await;
    let lost = date!(2025 - 11 - 28);
    let empty = date!(2025 - 11 - 27);
    sqlx::query("delete from etf_sessions where trade_date = $1")
        .bind(lost)
        .execute(&pool)
        .await
        .unwrap();
    db.store.save_etf_session(empty, &[]).await.unwrap();
    let states = db
        .store
        .market_sessions(date!(2025 - 11 - 01))
        .await
        .unwrap();
    assert!(!states[&lost].etf_read);
    assert!(states[&empty].etf_read);
    assert_eq!(
        prumo::market::etf_sessions_due(&states, date!(2025 - 11 - 01)),
        vec![lost]
    );

    let calls = sessions.calls.load(std::sync::atomic::Ordering::SeqCst);
    let report = service(&db.store, &sessions, &issuers, &indexes)
        .round(NOW + time::Duration::hours(1))
        .await;
    assert_eq!(report.etf_sessions_read, 1, "{report:?}");
    assert_eq!(
        sessions.calls.load(std::sync::atomic::Ordering::SeqCst),
        calls + 1
    );
    let back: i64 = sqlx::query_scalar("select count(*) from etf_sessions where trade_date = $1")
        .bind(lost)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(back, 2);
}

/// A unit FICU11, com a classe `UNT` no ISIN, que a versão 2 do universo
/// aceita: R$ 20,00 até 29/05/2026 e R$ 25,00 depois.
fn unt_unit(day: Date) -> Paper<'static> {
    let close = if day < date!(2026 - 06 - 01) {
        2000
    } else {
        2500
    };
    paper("FICU11", "BRFICUUNT006", close, 40_000_000)
}

/// As linhas de uma tabela, em texto, para comparar antes e depois.
async fn rows_of(
    pool: &sqlx::PgPool,
    sql: &'static str,
) -> Vec<(String, String, String, String, i32)> {
    sqlx::query_as(sql).fetch_all(pool).await.unwrap()
}

/// O pregão guardado que uma versão anterior do universo leu (sem a unit
/// `UNT`, que ela deixava de fora) é lido de novo pela tarefa de sempre, do
/// mais novo ao mais velho, 40 por rodada, com os ETFs do mesmo arquivo (sem
/// baixar duas vezes). Enquanto a releitura não chega à data-base, o retorno
/// da unit espera (`history_pending`, nunca "estreou depois"); no fim, ela tem
/// a série inteira e o retorno no período, refeito pela rodada. O resto da
/// série, os ETFs e o retorno dos outros papéis não mudam.
#[tokio::test]
async fn sessions_read_by_an_older_universe_are_read_again_for_the_new_unit() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (sessions, issuers) = year_of_sessions_with(|day| {
        vec![unt_unit(day), etf_paper("FETF11", "BRFETFCTF000", 10000)]
    });
    issuers.facts.lock().unwrap().insert(
        "FICU".to_owned(),
        IssuerFacts {
            venue: "company",
            trading_name: Some("FICTICIA UNIT".into()),
            total_shares: Some(dec!(1000)),
            cvm_code: None,
            cash: Vec::new(),
            stock: Vec::new(),
        },
    );
    let indexes = Arc::new(FakeIndexes::default());
    let market = service(&db.store, &sessions, &issuers, &indexes).with_backfill(400);
    let first = market.round(NOW).await;
    assert_eq!(first.screen_rows, Some(3), "{first:?}");
    assert_eq!(first.universe_sessions_read, 0, "{first:?}");
    let returns_of = |symbol: &'static str| {
        let store = db.store.clone();
        async move {
            store
                .market_returns(ReturnPeriod::TwelveMonths, &[symbol.to_owned()])
                .await
                .unwrap()
                .remove(symbol)
                .unwrap()
                .value
        }
    };
    let fort_before = returns_of("FORT3").await;
    assert_eq!(returns_of("FICU11").await.price_return, Some(dec!(0.25)));

    // Como a versão anterior deixou o banco: os pregões lidos sem a unit.
    for sql in [
        "update market_sessions set universe_version = null",
        "delete from market_quotes where isin = 'BRFICUUNT006'",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let quotes_sql = "select symbol, trade_date::text, coalesce(close::text, ''), \
                      traded_value::text, trades from market_quotes order by 1, 2";
    let etfs_sql = "select symbol, trade_date::text, coalesce(close::text, ''), \
                    traded_value::text, trades from etf_sessions order by 1, 2";
    let quotes_before = rows_of(&pool, quotes_sql).await;
    let etfs_before = rows_of(&pool, etfs_sql).await;
    let read: i64 =
        sqlx::query_scalar("select count(*) from market_sessions where status = 'read'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(read > 250, "{read} pregões lidos");

    let calls = || sessions.calls.load(std::sync::atomic::Ordering::SeqCst);
    let before = calls();
    let later = |minutes: i64| NOW + time::Duration::minutes(minutes);
    let report = market.round(later(10)).await;
    assert_eq!(report.universe_sessions_read, 40, "{report:?}");
    assert_eq!(report.etf_sessions_read, 0, "{report:?}");
    assert_eq!(calls() - before, 40, "um download por pregão relido");
    assert_eq!(
        report.screen_rows,
        Some(3),
        "a releitura refaz a tabela: {report:?}"
    );
    // Os 40 mais novos já têm a unit; a data-base de 12 meses ainda não.
    let newest: Vec<Date> = sqlx::query_scalar(
        "select trade_date from market_quotes where isin = 'BRFICUUNT006' order by trade_date",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(newest.len(), 40);
    assert_eq!(newest.last(), Some(&date!(2026 - 11 - 30)));
    let pending = returns_of("FICU11").await;
    assert_eq!(
        pending.gaps.get(&Measure::PriceReturn),
        Some(&Gap::HistoryPending),
        "{pending:?}"
    );

    let mut rounds = 1;
    loop {
        let report = market.round(later(10 + rounds * 10)).await;
        if report.universe_sessions_read == 0 {
            break;
        }
        rounds += 1;
        assert!(rounds < 12, "a releitura não termina: {report:?}");
    }
    assert!((7..=9).contains(&rounds), "{rounds} rodadas");
    let behind: i64 = sqlx::query_scalar(
        "select count(*) from market_sessions
          where status = 'read' and coalesce(universe_version, 1) < 2",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(behind, 0);
    let unit_days: i64 =
        sqlx::query_scalar("select count(*) from market_quotes where isin = 'BRFICUUNT006'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(unit_days, read, "a unit em todo pregão lido");
    // O retorno da unit, refeito pela rodada.
    let ficu = returns_of("FICU11").await;
    assert_eq!(
        ficu.base_price_date,
        Some(date!(2025 - 11 - 28)),
        "{ficu:?}"
    );
    assert_eq!(ficu.price_return, Some(dec!(0.25)));
    // O resto não muda: a série, os ETFs e o retorno dos outros.
    let mut quotes_after = rows_of(&pool, quotes_sql).await;
    quotes_after.retain(|(symbol, ..)| symbol != "FICU11");
    assert_eq!(quotes_after, quotes_before);
    assert_eq!(rows_of(&pool, etfs_sql).await, etfs_before);
    assert_eq!(returns_of("FORT3").await, fort_before);
    // Nada mais a reler: a rodada seguinte não baixa pregão nenhum.
    let settled = calls();
    let quiet = market.round(later(200)).await;
    assert_eq!(quiet.universe_sessions_read, 0, "{quiet:?}");
    assert_eq!(calls(), settled);
}

/// A linha cujo fechamento ficou mais de 5 pregões atrás do pregão da tabela
/// vem com `stale_price`, contados pelo calendário da B3 (o feriado de 20/11
/// não conta); fora do Rastreador (a página do ativo), nunca.
#[tokio::test]
async fn a_price_more_than_five_sessions_behind_the_table_is_stale() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let dated = |symbol: &str, price_date: Date| ScreenRow {
        price_date,
        ..screen_line(symbol, Kind::Stock, "Financeiro", "PAPEL FICTICIO")
    };
    let rows = vec![
        dated("HOJE3", SESSION),
        // 24, 25, 26, 27 e 30/11: cinco pregões, no limite.
        dated("CINC3", date!(2026 - 11 - 23)),
        // 20/11 é feriado: de 19/11 a 30/11 são seis pregões.
        dated("SEIS3", date!(2026 - 11 - 19)),
    ];
    db.store
        .replace_market_screen_and_returns(&rows, &ReturnsSnapshot::default(), Some(SESSION), NOW)
        .await
        .unwrap();
    let app = app(
        &db.store,
        "preco-antigo@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let page = screen(&app, json!({ "universe": "stocks" })).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(page.body["as_of"], "2026-11-30");
    let stale: Vec<(&str, bool)> = page.body["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["symbol"].as_str().unwrap(),
                r["stale_price"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        stale,
        vec![("CINC3", false), ("HOJE3", false), ("SEIS3", true)]
    );
}
