//! O retorno no período do Rastreador contra uma B3 falsa, índices falsos e um
//! Postgres de verdade: os índices de referência completados no refazer da
//! tabela e o preenchimento dos pregões antigos da COTAHIST.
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
use prumo::domain::income_auto::{CashAnnouncement, StockAnnouncement};
use prumo::history::{HistoryError, HistoryProvider, IndexCode, Series};
use prumo::market::b3::{IssuerSource, SessionSource};
use prumo::market::MarketService;
use prumo::store::market::IssuerFacts;
use prumo::store::Store;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::{date, datetime};
use time::{Date, OffsetDateTime, Weekday};

/// Segunda, 30/11/2026, 20h30 em Brasília: o pregão do dia já saiu.
const NOW: OffsetDateTime = datetime!(2026-11-30 23:30 UTC);

/// Os índices em memória: um valor por dia útil (pontos crescendo devagar; o
/// CDI a 0,05% ao dia). Guarda cada pedido.
#[derive(Default)]
struct FakeIndexes {
    requests: Mutex<Vec<(IndexCode, Date, Date)>>,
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
