//! A medida e a conferência do histórico da B3 com os arquivos de verdade
//! (docs/mercado.md § Histórico desde 1995). Pesado e com rede: fica fora do
//! `cargo test` de sempre.
//!
//! - `measure_the_annual_load`: a tarefa lê os anuais servidos em
//!   `HIST_BASE` (uma pasta com os `COTAHIST_A<AAAA>.ZIP` baixados da B3,
//!   servida por um servidor HTTP local, fora deste processo) e grava no
//!   banco de `HIST_DB` (sem ele, um Postgres no Docker). Mede o tempo, o
//!   pico de memória do processo e o tamanho das tabelas.
//! - `confer_with_the_b3_and_the_yahoo`: no banco carregado (`HIST_DB`), lê
//!   os eventos de alguns emissores na B3, os proventos dos fundos (B3 e
//!   Yahoo, como a tarefa do mercado) e compara o fechamento cru, o ajuste
//!   por desdobramento e o retorno total com o `adjclose` do Yahoo.
//!   `HIST_EVENTS_BASE` troca o endereço das páginas do emissor da B3 (um
//!   servidor local que repete páginas salvas, quando a B3 não responde).
//! - `confer_the_yahoo_splits`: no banco carregado, a página de cada emissor
//!   listado (os eventos em ações; `HIST_SKIP_B3` pula) e a lista de
//!   desdobramentos do Yahoo de cada ação e unit listada, uma por segundo;
//!   conta o que a B3 já tem, o que o preço confirma e o que não confirma, e
//!   mostra o passo antes e depois nos casos conhecidos.
//!
//! `cargo test --test b3_history_measure -- --ignored --nocapture`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use prumo::b3_history::annual::B3Annuals;
use prumo::b3_history::events::{B3Events, CashPage, CompanyPage, EventSource};
use prumo::b3_history::read::{
    known_events, price_history, HistoryKey, HistoryQuery, PriceHistory,
};
use prumo::b3_history::splits::SplitSource;
use prumo::b3_history::{years_due, HistoryService};
use prumo::dividends::{DividendProvider, YahooDividends};
use prumo::domain::b3_history::{confirm_yahoo_splits, Adjust, PriceEventKind};
use prumo::etf_data::tracking::{OpenPrices, PriceSources};
use prumo::history::yahoo::YahooHistory;
use prumo::history::HistoryError;
use prumo::market::b3::{B3Series, B3Supplements, IssuerSource};
use prumo::store::Store;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use sqlx::PgPool;
use time::macros::date;
use time::{Date, OffsetDateTime};

/// O pico de memória residente do processo desde o começo, em bytes:
/// `VmHWM` no Linux (como no pod), o `PeakWorkingSet64` no Windows.
fn peak_resident() -> Option<u64> {
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
        let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        return Some(kib * 1024);
    }
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id()),
        ])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// Os eventos desligados (a medida é só da carga dos anos).
struct NoEvents;

#[async_trait]
impl EventSource for NoEvents {
    async fn company(&self, _issuer: &str) -> Result<Option<CompanyPage>, String> {
        Err("desligado na medida".to_owned())
    }

    async fn cash_page(&self, _trading_name: &str, _page: u32) -> Result<CashPage, String> {
        Err("desligado na medida".to_owned())
    }
}

async fn open_store() -> (Store, String, Option<common::Database>) {
    match std::env::var("HIST_DB") {
        Ok(url) => {
            let store = Store::connect(&url).await.unwrap();
            store.migrate().await.unwrap();
            (store, url, None)
        }
        Err(_) => {
            let db = common::database().await;
            (db.store.clone(), db.url.clone(), Some(db))
        }
    }
}

#[tokio::test]
#[ignore = "pesado: arquivos anuais de verdade"]
async fn measure_the_annual_load() {
    let base =
        std::env::var("HIST_BASE").expect("HIST_BASE: a pasta com os anuais, servida por HTTP");
    let (store, url, _db) = open_store().await;
    let pool = PgPool::connect(&url).await.unwrap();
    let http = reqwest::Client::new();
    let service = HistoryService::new(
        store.clone(),
        Arc::new(B3Annuals::with_base(http.clone(), &base)),
        Arc::new(B3Series::new(http)),
        Arc::new(NoEvents),
    )
    .without_pauses();
    let before = peak_resident().unwrap_or(0);
    let started = Instant::now();
    for round in 0..40 {
        let now = OffsetDateTime::now_utc();
        let report = service.round(now).await;
        println!(
            "rodada {round}: anos lidos {}, iguais {}, com falha {} ({:.0} s, pico {:.1} MiB)",
            report.years_loaded,
            report.years_unchanged,
            report.years_failed,
            started.elapsed().as_secs_f64(),
            mib(peak_resident().unwrap_or(0)),
        );
        let states = store.b3_history_years().await.unwrap();
        if years_due(&states, now).is_empty() {
            break;
        }
    }
    let elapsed = started.elapsed();
    let after = peak_resident().unwrap_or(0);
    println!(
        "carga: {:.0} s; pico do processo {:.1} MiB (antes da carga {:.1} MiB)",
        elapsed.as_secs_f64(),
        mib(after),
        mib(before)
    );
    for year in store.b3_history_years().await.unwrap() {
        println!(
            "{} {} linhas={:?} pregoes={:?} bytes={:?} erro={:?}",
            year.year, year.status, year.rows, year.sessions, year.downloaded_bytes, year.error
        );
    }
    let sizes: Vec<(String, i64, i64)> = sqlx::query_as(
        "select c.relname::text, c.reltuples::bigint, pg_total_relation_size(c.oid)
           from pg_class c join pg_namespace n on n.oid = c.relnamespace
          where n.nspname = 'public' and c.relkind = 'r' and c.relname like 'b3_history%'
          order by 3 desc",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    for (table, rows, bytes) in sizes {
        println!(
            "{table}: ~{rows} linhas, {:.1} MiB",
            mib(u64::try_from(bytes).unwrap())
        );
    }
}

// ------------------------------------------------------- a conferência --

async fn series(store: &Store, symbol: &str, from: Date, to: Date, adjust: Adjust) -> PriceHistory {
    price_history(
        store,
        &HistoryQuery {
            key: HistoryKey::Symbol(symbol.into()),
            from: Some(from),
            to: Some(to),
            adjust,
        },
    )
    .await
    .unwrap()
    .unwrap_or_else(|| panic!("{symbol} fora do historico"))
}

fn growth(first: Decimal, last: Decimal) -> f64 {
    (last / first).to_f64().unwrap() - 1.0
}

/// O retorno do Yahoo (`adjclose`) entre os pregões mais perto das datas.
async fn yahoo_return(
    prices: &OpenPrices,
    symbol: &str,
    from: Date,
    to: Date,
) -> Option<(f64, Date, Date)> {
    let adjusted = prices
        .adjusted(&format!("{symbol}.SA"), from, to)
        .await
        .ok()?;
    let (d0, first) = *adjusted.first()?;
    let (d1, last) = *adjusted.last()?;
    Some((growth(first, last), d0, d1))
}

#[tokio::test]
#[ignore = "rede: B3 e Yahoo de verdade, no banco carregado"]
async fn confer_with_the_b3_and_the_yahoo() {
    let url = std::env::var("HIST_DB").expect("HIST_DB: o banco carregado");
    let store = Store::connect(&url).await.unwrap();
    let http = reqwest::Client::builder()
        .user_agent("Mozilla/5.0")
        .build()
        .unwrap();
    let now = OffsetDateTime::now_utc();
    // `HIST_EVENTS_BASE`: outra B3 para as páginas do emissor (a que repete
    // páginas salvas quando o histórico de proventos está fora do ar).
    let events_base = std::env::var("HIST_EVENTS_BASE")
        .unwrap_or_else(|_| "https://sistemaswebb3-listados.b3.com.br".to_owned());
    let service = HistoryService::new(
        store.clone(),
        Arc::new(B3Annuals::with_base(http.clone(), "http://127.0.0.1:9")),
        Arc::new(B3Series::new(http.clone())),
        Arc::new(B3Events::with_base(http.clone(), &events_base)),
    );

    // Os eventos das companhias, como a tarefa lê. Com o histórico de
    // proventos da B3 fora do ar, ficam só os eventos em ações da página do
    // emissor (o retorno total dessas companhias sai sem proventos e diz
    // isso: `dividends_from` vazio).
    let events = B3Events::with_base(http.clone(), &events_base);
    for issuer in ["PETR", "VALE", "ITUB", "BBDC", "WEGE", "MGLU", "ABEV"] {
        let before = store.b3_history_issuer(issuer).await.unwrap();
        let mut read = service.read_issuer(issuer, now).await;
        // A leitura inteira de antes fica (como na tarefa, que só troca
        // quando lê tudo).
        let whole = before.is_some_and(|b| b.cash_rows.unwrap_or(0) > 0);
        if read.is_err() && !whole {
            if let Ok(Some(page)) = events.company(issuer).await {
                store
                    .save_b3_history_issuer(
                        issuer,
                        page.trading_name.as_deref(),
                        &[],
                        &page.stock,
                        now,
                    )
                    .await
                    .unwrap();
                read = Ok(false);
            }
        }
        let state = store.b3_history_issuer(issuer).await.unwrap();
        println!(
            "emissor {issuer}: {read:?}; nome {:?}, proventos {:?} desde {:?}",
            state.as_ref().and_then(|s| s.trading_name.clone()),
            state.as_ref().and_then(|s| s.cash_rows),
            state.as_ref().and_then(|s| s.cash_since)
        );
    }
    // Os fundos: a página da B3 (~12 meses) e o Yahoo (10 anos), como a
    // tarefa do mercado e a dos proventos gravam.
    let supplements = B3Supplements::new(http.clone());
    let yahoo = YahooDividends::new(http.clone());
    for (issuer, symbol) in [("HGLG", "HGLG11"), ("KNRI", "KNRI11"), ("BOVA", "BOVA11")] {
        match supplements.issuer(issuer, "fund").await {
            Ok(facts) => store.save_market_issuer(issuer, &facts, now).await.unwrap(),
            Err(e) => println!("pagina da b3 de {issuer}: {e}"),
        }
        match yahoo.history(&format!("{symbol}.SA")).await {
            Ok(history) => store
                .save_dividends(&format!("{symbol}.SA"), &history, now)
                .await
                .unwrap(),
            Err(e) => println!("yahoo de {symbol}: {e}"),
        }
    }

    // 1. O fechamento cru nas datas de amostra.
    let samples = [
        date!(1995 - 06 - 30),
        date!(2000 - 06 - 30),
        date!(2008 - 06 - 30),
        date!(2020 - 06 - 30),
        date!(2025 - 06 - 30),
    ];
    for symbol in ["PETR4", "VALE3", "ITUB4", "ITAU4", "BBDC4"] {
        for day in samples {
            let raw = series(
                &store,
                symbol,
                day - time::Duration::days(5),
                day,
                Adjust::None,
            )
            .await;
            let bar = raw.bars.last();
            println!(
                "cru {symbol} ate {day}: isin {} {:?} fechamento {:?} fator {:?}",
                raw.isin,
                bar.map(|b| b.date),
                bar.map(|b| b.raw_close),
                bar.map(|b| b.quote_factor)
            );
        }
    }

    // 2. O desdobramento, o grupamento e a bonificação conhecidos somem.
    let events = [
        ("PETR4", date!(2008 - 04 - 20), date!(2008 - 05 - 05)),
        ("PETR4", date!(2000 - 06 - 15), date!(2000 - 06 - 30)),
        ("MGLU3", date!(2017 - 09 - 01), date!(2017 - 09 - 15)),
        ("MGLU3", date!(2019 - 07 - 25), date!(2019 - 08 - 10)),
        ("MGLU3", date!(2020 - 10 - 08), date!(2020 - 10 - 20)),
        ("MGLU3", date!(2024 - 05 - 20), date!(2024 - 06 - 05)),
        ("MGLU3", date!(2025 - 12 - 20), date!(2026 - 01 - 10)),
        ("WEGE3", date!(2008 - 01 - 01), date!(2026 - 12 - 01)),
        ("ITUB4", date!(2018 - 01 - 01), date!(2026 - 12 - 01)),
    ];
    for (symbol, from, to) in events {
        let raw = series(&store, symbol, from, to, Adjust::None).await;
        let adjusted = series(&store, symbol, from, to, Adjust::Splits).await;
        let worst = |bars: &[prumo::domain::b3_history::Bar]| {
            bars.windows(2)
                .map(|w| (w[1].close / w[0].close).to_f64().unwrap())
                .fold((1.0f64, 1.0f64), |(lo, hi), r| (lo.min(r), hi.max(r)))
        };
        println!(
            "desdobramento {symbol} {from}..{to}: cru min/max passo {:?}; ajustado {:?}; confiavel {}; pontos {:?}",
            worst(&raw.bars),
            worst(&adjusted.bars),
            adjusted.reliable,
            adjusted
                .coverage
                .issues
                .iter()
                .map(|i| (i.date, i.kind, i.ratio, i.label.clone()))
                .collect::<Vec<_>>()
        );
        // Os passos crus de 8% ou mais e os de evento (o fator muda), com o
        // ajustado ao lado: o evento conhecido volta para perto de 1.
        let by_date: std::collections::HashMap<Date, (Decimal, Decimal)> = adjusted
            .bars
            .iter()
            .map(|b| (b.date, (b.close, b.factor)))
            .collect();
        for r in raw.bars.windows(2) {
            let step = (r[1].close / r[0].close).to_f64().unwrap();
            let pair = by_date.get(&r[0].date).zip(by_date.get(&r[1].date));
            let event = pair.is_some_and(|(a, b)| a.1 != b.1);
            if event || (step - 1.0).abs() >= 0.08 {
                let fixed = pair.map(|(a, b)| (b.0 / a.0).to_f64().unwrap());
                println!("  {} cru {step:.4} ajustado {fixed:.4?}", r[1].date);
            }
        }
    }

    // 3. O retorno total contra o `adjclose` do Yahoo.
    let prices = OpenPrices::new(http.clone());
    let windows = [
        (date!(2016 - 01 - 04), date!(2025 - 12 - 30)),
        (date!(2021 - 01 - 04), date!(2025 - 12 - 30)),
        (date!(2025 - 01 - 02), date!(2025 - 12 - 30)),
    ];
    for symbol in [
        "PETR4", "VALE3", "ITUB4", "BBDC4", "WEGE3", "ABEV3", "HGLG11", "KNRI11", "BOVA11",
    ] {
        for (from, to) in windows {
            let ours = series(&store, symbol, from, to, Adjust::TotalReturn).await;
            let price = series(&store, symbol, from, to, Adjust::Splits).await;
            let (Some(first), Some(last)) = (ours.bars.first(), ours.bars.last()) else {
                println!("{symbol} {from}..{to}: sem pregoes");
                continue;
            };
            let total = growth(first.close, last.close);
            let only_price = growth(price.bars[0].close, price.bars[price.bars.len() - 1].close);
            let theirs = yahoo_return(&prices, symbol, from, to).await;
            let years = (to - from).whole_days() as f64 / 365.25;
            match theirs {
                Some((yahoo, d0, d1)) => println!(
                    "retorno {symbol} {}..{}: prumo {:.2}% (preco {:.2}%), yahoo {:.2}% ({d0}..{d1}); diferenca {:.2} p.p. ({:.2} p.p. ao ano); confiavel {} desde {:?}",
                    first.date,
                    last.date,
                    total * 100.0,
                    only_price * 100.0,
                    yahoo * 100.0,
                    (total - yahoo) * 100.0,
                    (((1.0 + total) / (1.0 + yahoo)).powf(1.0 / years) - 1.0) * 100.0,
                    ours.reliable,
                    ours.coverage.dividends_from
                ),
                None => println!("retorno {symbol}: yahoo sem serie"),
            }
        }
    }
}

/// A página de cada emissor de companhia ainda não lida (só os eventos em
/// ações: com o histórico de proventos da B3 fora do ar, os proventos ficam
/// vazios), uma por segundo, os da conferência primeiro. Cinco falhas
/// seguidas: a B3 não está respondendo, e a leitura para.
async fn read_company_pages(
    store: &Store,
    events: &B3Events,
    issuers: &[String],
    now: OffsetDateTime,
) {
    let first = ["MGLU", "WEGE", "ITUB", "PETR", "VALE", "BBDC", "ABEV"];
    let ordered = first.iter().map(|i| (*i).to_owned()).chain(
        issuers
            .iter()
            .filter(|i| !first.contains(&i.as_str()))
            .cloned(),
    );
    let mut failures = 0;
    for issuer in ordered {
        let read = store.b3_history_issuer(&issuer).await.unwrap();
        if read.is_some_and(|r| r.fetched_at.is_some()) {
            continue;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        match events.company(&issuer).await {
            Ok(Some(page)) => {
                failures = 0;
                store
                    .save_b3_history_issuer(
                        &issuer,
                        page.trading_name.as_deref(),
                        &[],
                        &page.stock,
                        now,
                    )
                    .await
                    .unwrap();
            }
            Ok(None) => failures = 0,
            Err(e) => {
                failures += 1;
                println!("pagina da b3 de {issuer}: {e}");
                if failures == 5 {
                    println!("a b3 nao responde: leitura das paginas parou");
                    return;
                }
            }
        }
    }
}

/// O passo cru e o ajustado (`splits`) do pregão `day` de um papel.
async fn step_at(store: &Store, symbol: &str, day: Date) -> (f64, f64, Vec<String>) {
    let from = day - time::Duration::days(20);
    let to = day + time::Duration::days(5);
    let raw = series(store, symbol, from, to, Adjust::None).await;
    let adjusted = series(store, symbol, from, to, Adjust::Splits).await;
    let ratio = |bars: &[prumo::domain::b3_history::Bar]| {
        let at = bars.iter().position(|b| b.date >= day).unwrap();
        (bars[at].close / bars[at - 1].close).to_f64().unwrap()
    };
    let notes = adjusted
        .coverage
        .issues
        .iter()
        .map(|i| format!("{} {:?} {:?}", i.date, i.kind, i.label))
        .chain(
            adjusted
                .coverage
                .stock_events
                .iter()
                .map(|e| format!("{} {:?} x{} {}", e.date, e.source, e.multiplier, e.label)),
        )
        .collect();
    (ratio(&raw.bars), ratio(&adjusted.bars), notes)
}

#[tokio::test]
#[ignore = "rede: B3 e Yahoo de verdade, no banco carregado"]
async fn confer_the_yahoo_splits() {
    let url = std::env::var("HIST_DB").expect("HIST_DB: o banco carregado");
    let store = Store::connect(&url).await.unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    let http = reqwest::Client::builder()
        .user_agent("Mozilla/5.0")
        .build()
        .unwrap();
    let now = OffsetDateTime::now_utc();
    // Os papéis listados (ações e units), os emissores deles e os três
    // fundos da conferência.
    let papers: Vec<(String, String, String)> = sqlx::query_as(
        "select isin, symbol, issuer from b3_history_assets
          where (kind in ('stock', 'unit')
                 and last_date >= (select max(trade_date) from b3_history_sessions) - 45)
             or symbol in ('HGLG11', 'KNRI11', 'BOVA11')
          order by symbol",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut issuers: Vec<String> = papers
        .iter()
        .filter(|(_, _, issuer)| issuer.len() == 4)
        .map(|(_, _, issuer)| issuer.clone())
        .collect();
    issuers.sort();
    issuers.dedup();
    println!("papeis {}, emissores {}", papers.len(), issuers.len());
    let events = B3Events::new(http.clone());
    if std::env::var("HIST_SKIP_B3").is_err() {
        read_company_pages(&store, &events, &issuers, now).await;
    }

    // O passo do Yahoo, como a tarefa: um pedido leve por papel, um por
    // segundo, e a lista no cache.
    let yahoo = YahooHistory::new(http.clone());
    let from = date!(1995 - 01 - 01);
    let (mut found, mut absent, mut failed) = (0, 0, 0);
    for (i, (isin, symbol, _)) in papers.iter().enumerate() {
        if store
            .b3_history_yahoo(isin)
            .await
            .unwrap()
            .is_some_and(|c| c.checked_at.is_some())
        {
            continue;
        }
        if i > 0 {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        match SplitSource::splits(&yahoo, &format!("{symbol}.SA"), from).await {
            Ok(splits) => {
                found += 1;
                store
                    .save_b3_history_yahoo(isin, symbol, &splits, now)
                    .await
                    .unwrap();
            }
            Err(HistoryError::NotFound) => absent += 1,
            Err(e) => {
                failed += 1;
                println!("yahoo {symbol}: {e}");
            }
        }
    }
    println!("yahoo: lidos {found}, desconhecidos {absent}, com falha {failed}");

    // Cada evento do Yahoo: o que a B3 já tem, o que o preço confirma e o
    // que não confirma.
    // A companhia cuja página da B3 não foi lida fica marcada (`sem b3`): o
    // evento que a B3 tem conta ali como falta (a regra 1 não se aplica), e
    // a conta do preço vale do mesmo jeito.
    let (mut listed, mut near_b3, mut outside, mut unread) = (0, 0, 0, 0);
    let mut confirmed: Vec<(String, Date, Decimal, f64, f64)> = Vec::new();
    let mut denied: Vec<(String, Date, Option<String>, Option<Decimal>)> = Vec::new();
    for (isin, symbol, _) in &papers {
        let Some((_, splits)) = store.b3_history_yahoo_splits(isin).await.unwrap() else {
            continue;
        };
        if splits.is_empty() {
            continue;
        }
        let asset = store.b3_history_asset(isin).await.unwrap().unwrap();
        let b3_read = store
            .b3_history_issuer(&asset.issuer)
            .await
            .unwrap()
            .is_some_and(|r| r.fetched_at.is_some());
        let symbol = if asset.kind.is_company() && !b3_read {
            unread += 1;
            format!("{symbol} (sem b3)")
        } else {
            symbol.clone()
        };
        let raw = store
            .b3_history_bars(isin, asset.first_date, asset.last_date)
            .await
            .unwrap();
        let known = known_events(&store, &asset, Some(&splits)).await.unwrap();
        let out = confirm_yahoo_splits(&raw, &known.events, &splits);
        let inside = splits
            .iter()
            .filter(|s| s.ex_date > asset.first_date && s.ex_date <= asset.last_date)
            .count();
        listed += splits.len();
        outside += splits.len() - inside;
        near_b3 += inside.saturating_sub(out.events.len() + out.issues.len());
        for event in &out.events {
            let at = raw.iter().position(|b| b.date > event.record_date).unwrap();
            let step = (raw[at].close / raw[at - 1].close).to_f64().unwrap();
            let PriceEventKind::Split { multiplier, .. } = event.kind else {
                continue;
            };
            let adjusted = (multiplier.to_f64().unwrap() * step).ln().abs();
            confirmed.push((symbol.clone(), raw[at].date, multiplier, step, adjusted));
        }
        for issue in &out.issues {
            denied.push((symbol.clone(), issue.date, issue.label.clone(), issue.ratio));
        }
    }
    println!(
        "eventos do yahoo: {listed}; fora do periodo do papel {outside}; a b3 ja tem {near_b3}; confirmados {}; sem confirmacao {}; papeis sem a pagina da b3 {unread}",
        confirmed.len(),
        denied.len()
    );
    let mut spread: Vec<f64> = confirmed.iter().map(|c| c.4).collect();
    spread.sort_by(f64::total_cmp);
    if let Some(max) = spread.last() {
        let pick = |q: f64| spread[((spread.len() - 1) as f64 * q) as usize];
        println!(
            "|ln passo ajustado| dos confirmados: mediana {:.4}, p90 {:.4}, p99 {:.4}, max {max:.4}",
            pick(0.5),
            pick(0.9),
            pick(0.99)
        );
    }
    for (symbol, day, multiplier, step, adjusted) in &confirmed {
        println!(
            "  confirmado {symbol} {day} x{multiplier} cru {step:.4} |ln ajustado| {adjusted:.4}"
        );
    }
    for (symbol, day, label, ratio) in &denied {
        println!("  sem confirmacao {symbol} {day} {label:?} passo cru {ratio:?}");
    }

    // Os casos da conferência: antes (só a B3) e depois (com o Yahoo).
    for (symbol, day) in [
        ("MGLU3", date!(2017 - 09 - 05)),
        ("MGLU3", date!(2019 - 08 - 06)),
        ("WEGE3", date!(2015 - 04 - 01)),
        ("MGLU3", date!(2020 - 10 - 14)),
        ("WEGE3", date!(2021 - 04 - 28)),
        ("ITUB4", date!(2018 - 11 - 21)),
        ("HGLG11", date!(2018 - 04 - 18)),
        ("ABEV3", date!(2013 - 11 - 12)),
        ("BBDC3", date!(2004 - 12 - 14)),
        ("BRAP3", date!(2004 - 07 - 05)),
    ] {
        let (raw, adjusted, notes) = step_at(&store, symbol, day).await;
        println!("{symbol} {day}: cru {raw:.4} ajustado {adjusted:.4}; {notes:?}");
    }
}
