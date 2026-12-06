//! A renda por cota de quem está fora da carteira (`market_income`, 0058):
//! a gravação por (mercado, tipo), a leitura de volta e a versão anterior
//! subindo sobre o banco novo. Papéis e números inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::borrow::Cow;

use common::*;
use prumo::dividends::{DividendEvent, DividendHistory};
use prumo::domain::income::IncomeKind;
use prumo::domain::market::{Kind, ScreenRow};
use prumo::domain::strategy::yields::{self, Payout, RecentSource, Sources, TaxOrigin};
use prumo::etf_data::b3::{EtfKind, ListedEtf};
use prumo::market::income::IncomeTask;
use prumo::store::market_income::{IncomeMarket, MarketIncome, PaperKind};
use prumo::store::Store;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::{date, datetime};
use time::{Date, Duration, OffsetDateTime};

const NOW: OffsetDateTime = datetime!(2026-12-04 15:00 UTC);
const TODAY: Date = date!(2026 - 12 - 04);

/// Um provento no meio da janela `k`.
fn mid(k: i64) -> Date {
    TODAY - Duration::days(365 * k + 100)
}

fn history(windows: &[Decimal]) -> Vec<Payout> {
    let mut out: Vec<Payout> = windows
        .iter()
        .zip(0..)
        .filter(|(g, _)| **g > Decimal::ZERO)
        .map(|(g, k)| Payout {
            ex_date: mid(k),
            pay_date: None,
            gross: *g,
            kind: IncomeKind::Dividend,
        })
        .collect();
    out.push(Payout {
        ex_date: mid(i64::try_from(windows.len()).unwrap()),
        pay_date: None,
        gross: dec!(0.01),
        kind: IncomeKind::Dividend,
    });
    out
}

fn row(market: IncomeMarket, symbol: &str, kind: PaperKind, windows: &[Decimal]) -> MarketIncome {
    let points = history(windows);
    let origin = if market == IncomeMarket::Us {
        TaxOrigin::UsEquity
    } else {
        TaxOrigin::BrazilReit
    };
    let income = yields::scenario(
        Sources {
            labeled: None,
            history: Some(&points),
            history_as_of: None,
        },
        origin,
        TODAY,
    )
    .unwrap();
    MarketIncome {
        market,
        symbol: symbol.to_owned(),
        kind,
        income,
        recent_source: RecentSource::Yahoo,
        history_fetched_at: Some(NOW - Duration::days(2)),
        computed_at: NOW,
    }
}

#[tokio::test]
async fn each_front_replaces_only_its_kind_and_the_rows_read_back() {
    let db = database().await;
    let store = &db.store;
    let cut = row(
        IncomeMarket::B3,
        "FICT11",
        PaperKind::Fund,
        &[dec!(0.60), dec!(0.90), dec!(1.10), dec!(1.20), dec!(1.30)],
    );
    let stock = row(
        IncomeMarket::B3,
        "FICT3",
        PaperKind::Stock,
        &[dec!(1.10), dec!(1.00), dec!(0.90)],
    );
    let etf = row(IncomeMarket::B3, "FETF11", PaperKind::Etf, &[dec!(0.30)]);
    let us = row(IncomeMarket::Us, "FAKE", PaperKind::Reit, &[dec!(2.00); 5]);
    let d = [PaperKind::Stock, PaperKind::Unit, PaperKind::Fund];
    assert_eq!(
        store
            .replace_market_income(IncomeMarket::B3, &d, &[cut.clone(), stock.clone()])
            .await
            .unwrap(),
        2
    );
    store
        .replace_market_income(
            IncomeMarket::B3,
            &[PaperKind::Etf],
            std::slice::from_ref(&etf),
        )
        .await
        .unwrap();
    store
        .replace_market_income(
            IncomeMarket::Us,
            &[PaperKind::Stock, PaperKind::Reit, PaperKind::Etf],
            std::slice::from_ref(&us),
        )
        .await
        .unwrap();

    // Leitura de volta: a mesma renda, janela a janela, com as marcas.
    let read = store
        .market_income(
            IncomeMarket::B3,
            &[
                "FICT11".to_owned(),
                "FICT3".to_owned(),
                "FETF11".to_owned(),
                "FAKE".to_owned(),
            ],
        )
        .await
        .unwrap();
    assert_eq!(read.len(), 3, "{read:?}");
    let back = &read["FICT11"];
    assert_eq!(back.income.windows, cut.income.windows);
    assert_eq!(back.income.unit, cut.income.unit.map(|u| u.round_dp(12)));
    assert!(back.income.has("cut") && back.income.has("falling"));
    assert_eq!(back.income.marks, cut.income.marks);
    assert_eq!(back.income.months, cut.income.months);
    assert_eq!(back.kind, PaperKind::Fund);
    assert_eq!(back.history_fetched_at, cut.history_fetched_at);
    assert!(read["FICT3"].income.has("short_history"));
    assert_eq!(read["FICT3"].income.count, 3);

    // A frente D troca as dela: FICT3 saiu do universo, o ETF (da F) e o dos
    // EUA (da G) ficam.
    store
        .replace_market_income(IncomeMarket::B3, &d, std::slice::from_ref(&cut))
        .await
        .unwrap();
    let all = store
        .market_income_of_kind(
            IncomeMarket::B3,
            &[PaperKind::Fund, PaperKind::Stock, PaperKind::Etf],
        )
        .await
        .unwrap();
    let symbols: Vec<&str> = all.iter().map(|r| r.symbol.as_str()).collect();
    assert_eq!(symbols, ["FETF11", "FICT11"]);
    let us_back = store
        .market_income(IncomeMarket::Us, &["FAKE".to_owned()])
        .await
        .unwrap();
    assert_eq!(us_back["FAKE"].income.net_factor, dec!(0.7));

    // Linha fora do (mercado, tipo) pedido é recusada, e nada muda.
    assert!(store
        .replace_market_income(
            IncomeMarket::B3,
            &[PaperKind::Etf],
            std::slice::from_ref(&cut)
        )
        .await
        .is_err());
    assert_eq!(
        store
            .market_income_of_kind(IncomeMarket::B3, &[PaperKind::Etf])
            .await
            .unwrap()
            .len(),
        1
    );
}

/// A versão anterior não conhece a 0058: o migrador dela (até a 0057, sem
/// reclamar da que não conhece) sobe sobre o banco novo, e o que ela faz no
/// mercado (trocar a tabela do rastreador, ler e regravar o emissor) segue
/// funcionando com as tabelas novas cheias.
#[tokio::test]
async fn the_previous_version_starts_on_the_0058_database() {
    let db = database().await;
    let store = &db.store;
    store
        .replace_market_income(
            IncomeMarket::B3,
            &[PaperKind::Fund],
            &[row(
                IncomeMarket::B3,
                "FICT11",
                PaperKind::Fund,
                &[dec!(1.00); 5],
            )],
        )
        .await
        .unwrap();
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    sqlx::query(
        "insert into universe_answer_runs (id, fingerprint, computed_at) values (true, 'x', now())",
    )
    .execute(&pool)
    .await
    .unwrap();

    let mut previous = sqlx::migrate!("./migrations");
    previous.migrations = Cow::Owned(
        previous
            .migrations
            .iter()
            .filter(|m| m.version < 58)
            .cloned()
            .collect(),
    );
    previous.ignore_missing = true;
    previous.run(&pool).await.unwrap();

    // O que a versão anterior grava no mercado.
    store.replace_market_screen(&[], None, NOW).await.unwrap();
    sqlx::query(
        "insert into market_issuers (issuer, venue, fetched_at) values ('FICT', 'fund', now())",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("delete from market_issuers where issuer = 'FICT'")
        .execute(&pool)
        .await
        .unwrap();
    let (kept,): (i64,) = sqlx::query_as("select count(*) from market_income")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 1);
}

/// Uma linha do rastreador inventada, com o pregão de ontem.
fn screen_row(symbol: &str, kind: Kind) -> ScreenRow {
    ScreenRow {
        symbol: symbol.to_owned(),
        kind,
        issuer: symbol[..4].to_owned(),
        isin: format!("BR{}CTF000", &symbol[..4]),
        name: format!("{} FICTICIA", &symbol[..4]),
        price: dec!(50),
        price_date: TODAY - Duration::days(1),
        previous_close: Some(dec!(49)),
        liquidity: Some(dec!(5000000)),
        sessions: 30,
        sector: None,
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

/// O histórico do Yahoo de `symbol`: R$ `amount` por ano há 6 anos.
async fn yearly(store: &Store, symbol: &str, amount: Decimal, at: OffsetDateTime) {
    let events = (0..6)
        .map(|k| DividendEvent {
            ex_date: TODAY - Duration::days(365 * k + 100),
            amount,
        })
        .collect();
    store
        .save_dividends(
            symbol,
            &DividendHistory {
                currency: "BRL".into(),
                events,
            },
            at,
        )
        .await
        .unwrap();
}

async fn b3_rows(store: &Store) -> Vec<MarketIncome> {
    store
        .market_income_of_kind(
            IncomeMarket::B3,
            &[PaperKind::Fund, PaperKind::Stock, PaperKind::Etf],
        )
        .await
        .unwrap()
}

/// Defeito de 06/12/2026: depois do deploy, sem pregão novo, a tabela do
/// rastreador não era refeita e `market_income` ficava vazia (a renda só era
/// refeita junto com ela). A tarefa própria enche com a tabela que já está
/// pronta, os ETFs da lista que a tarefa de ETF gravou entram junto, e ela só
/// refaz quando o dado muda.
#[tokio::test]
async fn the_income_task_fills_right_after_a_deploy_and_redoes_only_on_new_data() {
    let db = database().await;
    let store = &db.store;
    // A tabela do rastreador pronta antes do deploy (nenhum pregão novo) e a
    // lista de ETFs da B3, gravada pela tarefa de ETF.
    store
        .replace_market_screen(
            &[
                screen_row("FICT11", Kind::Fund),
                screen_row("FICA3", Kind::Stock),
            ],
            Some(TODAY - Duration::days(1)),
            NOW - Duration::hours(3),
        )
        .await
        .unwrap();
    store
        .replace_etf_b3_listing(
            &[ListedEtf {
                b3_id: 1,
                acronym: "FICB".into(),
                kind: EtfKind::Equity,
                name: "FICTICIO IBOVESPA FUNDO DE INDICE".into(),
            }],
            NOW - Duration::hours(10),
        )
        .await
        .unwrap();
    yearly(store, "FICT11.SA", dec!(1.2), NOW - Duration::days(2)).await;
    yearly(store, "FICB11.SA", dec!(0.5), NOW - Duration::days(2)).await;
    assert!(b3_rows(store).await.is_empty());

    // A primeira volta (na subida do processo) enche sem esperar o mercado.
    let task = IncomeTask::new(store.clone());
    let first = task.round(NOW).await.unwrap();
    let rows = b3_rows(store).await;
    assert_eq!(first, Some(rows.len()), "{rows:?}");
    let get = |rows: &[MarketIncome], s: &str| rows.iter().find(|r| r.symbol == s).cloned();
    let fund = get(&rows, "FICT11").expect("FII do rastreador");
    assert_eq!(fund.kind, PaperKind::Fund);
    assert!(
        fund.income.unit.is_some_and(|u| u > Decimal::ZERO),
        "{fund:?}"
    );
    let etf = get(&rows, "FICB11").expect("ETF da lista da B3");
    assert_eq!(etf.kind, PaperKind::Etf);

    // Sem dado novo, nem meia hora depois nem no mesmo dia: não refaz.
    assert_eq!(task.round(NOW + Duration::minutes(15)).await.unwrap(), None);
    assert_eq!(task.round(NOW + Duration::hours(2)).await.unwrap(), None);
    // Uma releitura do Yahoo que não trouxe nada novo também não.
    yearly(store, "FICT11.SA", dec!(1.2), NOW + Duration::hours(2)).await;
    assert_eq!(task.round(NOW + Duration::hours(3)).await.unwrap(), None);

    // Histórico novo no cache do Yahoo (a ação passou a ter proventos):
    // refaz, sem pregão novo nem tabela refeita.
    yearly(store, "FICA3.SA", dec!(2), NOW + Duration::hours(3)).await;
    let again = task.round(NOW + Duration::hours(4)).await.unwrap();
    assert!(again.is_some());
    let stock = get(&b3_rows(store).await, "FICA3").expect("ação com histórico");
    assert!(
        stock.income.unit.is_some_and(|u| u > Decimal::ZERO),
        "{stock:?}"
    );
    assert_eq!(task.round(NOW + Duration::hours(5)).await.unwrap(), None);

    // Um ETF novo na lista da B3 (dado de ETF): refaz.
    store
        .replace_etf_b3_listing(
            &[
                ListedEtf {
                    b3_id: 1,
                    acronym: "FICB".into(),
                    kind: EtfKind::Equity,
                    name: "FICTICIO IBOVESPA FUNDO DE INDICE".into(),
                },
                ListedEtf {
                    b3_id: 2,
                    acronym: "FICD".into(),
                    kind: EtfKind::Equity,
                    name: "FICTICIO DIVIDENDOS FUNDO DE INDICE".into(),
                },
            ],
            NOW + Duration::hours(5),
        )
        .await
        .unwrap();
    yearly(store, "FICD11.SA", dec!(0.8), NOW + Duration::hours(5)).await;
    assert!(task
        .round(NOW + Duration::hours(6))
        .await
        .unwrap()
        .is_some());
    assert!(get(&b3_rows(store).await, "FICD11").is_some());

    // Outro dia (as janelas andam): refaz uma vez.
    let tomorrow = NOW + Duration::days(1);
    assert!(task.round(tomorrow).await.unwrap().is_some());
    assert_eq!(
        task.round(tomorrow + Duration::minutes(15)).await.unwrap(),
        None
    );

    // A tabela esvaziada depois de uma rodada que gravou: refaz na hora.
    store
        .replace_market_income(
            IncomeMarket::B3,
            &[
                PaperKind::Fund,
                PaperKind::Stock,
                PaperKind::Unit,
                PaperKind::Etf,
            ],
            &[],
        )
        .await
        .unwrap();
    assert!(task
        .round(tomorrow + Duration::minutes(30))
        .await
        .unwrap()
        .is_some());
    assert!(!b3_rows(store).await.is_empty());

    // Outra réplica com a vez: esta não roda.
    let lock = store
        .try_job_lock(prumo::market::income::LOCK_KEY)
        .await
        .unwrap()
        .unwrap();
    let other = IncomeTask::new(store.clone());
    store
        .replace_market_income(
            IncomeMarket::B3,
            &[
                PaperKind::Fund,
                PaperKind::Stock,
                PaperKind::Unit,
                PaperKind::Etf,
            ],
            &[],
        )
        .await
        .unwrap();
    assert_eq!(
        other.round(tomorrow + Duration::hours(1)).await.unwrap(),
        None
    );
    lock.release().await;
    assert!(other
        .round(tomorrow + Duration::hours(1))
        .await
        .unwrap()
        .is_some());
}

/// A 0064 só acrescenta `market_income_runs`: a versão anterior sobe sobre o
/// banco novo, com a rodada gravada.
#[tokio::test]
async fn the_previous_version_starts_on_the_0064_database() {
    let db = database().await;
    let store = &db.store;
    IncomeTask::new(store.clone()).round(NOW).await.unwrap();
    assert!(store.market_income_run().await.unwrap().is_some());
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let mut previous = sqlx::migrate!("./migrations");
    previous.migrations = Cow::Owned(
        previous
            .migrations
            .iter()
            .filter(|m| m.version < 64)
            .cloned()
            .collect(),
    );
    previous.ignore_missing = true;
    previous.run(&pool).await.unwrap();
    let (runs,): (i64,) = sqlx::query_as("select count(*) from market_income_runs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(runs, 1);
}
