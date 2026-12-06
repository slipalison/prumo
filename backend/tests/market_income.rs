//! A renda por cota de quem está fora da carteira (`market_income`, 0058):
//! a gravação por (mercado, tipo), a leitura de volta e a versão anterior
//! subindo sobre o banco novo. Papéis e números inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::borrow::Cow;

use common::*;
use prumo::domain::income::IncomeKind;
use prumo::domain::strategy::yields::{self, Payout, RecentSource, Sources, TaxOrigin};
use prumo::store::market_income::{IncomeMarket, MarketIncome, PaperKind};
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
