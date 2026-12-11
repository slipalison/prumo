//! O retorno no período do Rastreador contra uma B3 falsa, índices falsos e um
//! Postgres de verdade: os índices de referência completados no refazer da
//! tabela, o preenchimento dos pregões antigos da COTAHIST, os proventos que
//! acumulam e o retorno no período gravado no refazer da tabela.
//!
//! Companhias, fundos, tickers e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use common::market::cash as cash_of;
use common::market::*;
use common::*;
use prumo::domain::income_auto::{trading_session, CashAnnouncement, StockAnnouncement};
use prumo::domain::returns::{AssetReturn, BenchmarkReturn, Gap, Measure, ReturnPeriod};
use prumo::history::{HistoryError, HistoryProvider, IndexCode, Series};
use prumo::market::b3::{IssuerSource, SessionSource};
use prumo::market::MarketService;
use prumo::store::market::IssuerFacts;
use prumo::store::market_returns::{MarketBenchmarkReturn, MarketReturn, ReturnsSnapshot};
use prumo::store::Store;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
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
/// (420 dias), o volume dos ETFs só nos últimos 120.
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
         values ('FETF11', '2026-07-01', 100, 1000, 1)",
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
    assert_eq!(count(etfs, date!(2026 - 07 - 01)).await, 0);
    // O volume do ETF de um pregão com mais de 120 dias não é gravado.
    assert_eq!(count(etfs, oldest).await, 0);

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
    // Dentro dos 120 dias, o ETF entra com o pregão.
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
    let dates: Vec<Date> = stored.iter().map(|(d, _)| *d).collect();
    // Out/2025 e nov/2025 ficaram; mar/2026 saiu; maio sem repetir.
    assert_eq!(stored.len(), 13, "{stored:?}");
    assert_eq!(dates.first(), Some(&date!(2025 - 10 - 10)));
    assert!(!dates.contains(&date!(2026 - 03 - 10)));
    let may: Vec<&(Date, Decimal)> = stored
        .iter()
        .filter(|(d, _)| *d == date!(2026 - 05 - 10))
        .collect();
    assert_eq!(may, vec![&(date!(2026 - 05 - 10), dec!(1.1))]);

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
        isin: format!("BR{symbol}000"),
        value: AssetReturn {
            window,
            base_price_date: Some(date!(2025 - 11 - 28)),
            base_close: Some(dec!(30)),
            price_date: Some(date!(2026 - 11 - 30)),
            close: Some(dec!(33)),
            split_factor: Some(dec!(1)),
            dividends: total.map(|_| dec!(1.2)),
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
