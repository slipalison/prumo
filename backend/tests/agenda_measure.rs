//! A medida da leitura do IPE de toda a bolsa com os arquivos de verdade da CVM
//! (docs/agenda.md, "O IPE de toda a bolsa"). Fora do `cargo test` de sempre.
//!
//! - `IPE_BASE`: um servidor HTTP local (fora deste processo) com os arquivos em
//!   `dados/CIA_ABERTA/DOC/IPE/DADOS/ipe_cia_aberta_<ano>.zip`; tem de responder
//!   `304` a quem já tem a edição (o `python -m http.server` responde).
//! - `IPE_YEAR`: o ano corrente da medida; o anterior também é lido.
//! - `IPE_CODES`: um CSV com o emissor e o código CVM nas duas primeiras colunas,
//!   as companhias do universo.
//!
//! `cargo test --test agenda_measure -- --ignored --nocapture`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::memory::{mib, peak_resident};
use prumo::agenda::fundos_net::FundosNet;
use prumo::agenda::AgendaService;
use prumo::domain::agenda::disclosure::disclosure;
use prumo::domain::agenda::DocumentCategory;
use prumo::store::market::IssuerFacts;
use time::{Date, Month, OffsetDateTime};

fn setting(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name}: veja o começo do arquivo"))
}

#[tokio::test]
#[ignore = "pesado: arquivos da CVM de verdade"]
async fn measure_the_ipe_of_the_whole_market() {
    let year: i32 = setting("IPE_YEAR").parse().unwrap();
    let db = common::database().await;
    let companies: BTreeMap<String, i32> = std::fs::read_to_string(setting("IPE_CODES"))
        .unwrap()
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split(',');
            Some((fields.next()?.to_owned(), fields.next()?.parse().ok()?))
        })
        .collect();
    for (issuer, code) in &companies {
        let facts = IssuerFacts {
            venue: "company",
            trading_name: None,
            total_shares: None,
            cvm_code: Some(*code),
            cash: Vec::new(),
            stock: Vec::new(),
        };
        db.store
            .save_market_issuer(issuer, &facts, OffsetDateTime::now_utc())
            .await
            .unwrap();
    }
    let codes: Vec<i32> = db
        .store
        .market_company_codes()
        .await
        .unwrap()
        .into_iter()
        .collect();
    println!("companhias do universo: {}", codes.len());

    let http = reqwest::Client::new();
    let service = AgendaService::new(
        db.store.clone(),
        http.clone(),
        Arc::new(FundosNet::with_base(http, "http://127.0.0.1:9")),
    )
    .with_base(&setting("IPE_BASE"))
    .with_pause(Duration::ZERO);
    let last_day = Date::from_calendar_date(year, Month::December, 31).unwrap();
    // Na véspera do fim do ano: a segunda rodada ainda é do mesmo ano.
    let now = last_day
        .previous_day()
        .unwrap()
        .with_hms(12, 0, 0)
        .unwrap()
        .assume_utc();
    let before = peak_resident().unwrap_or(0);
    let started = Instant::now();
    let report = service.round(now).await;
    println!(
        "leitura dos dois anos: {:.1} s, {report:?}; pico do processo {:.1} MiB, {:.1} acima de antes",
        started.elapsed().as_secs_f64(),
        mib(peak_resident().unwrap_or(0)),
        mib(peak_resident().unwrap_or(0).saturating_sub(before)),
    );
    let started = Instant::now();
    let same = service.round(now + time::Duration::hours(21)).await;
    println!(
        "a mesma edição no dia seguinte: {:.2} s, {same:?}",
        started.elapsed().as_secs_f64()
    );
    assert_eq!((same.updated, same.failed), (0, 0));

    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    for table in ["corporate_documents", "corporate_results"] {
        let (rows, bytes): (i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "select count(*), pg_total_relation_size('{table}') from {table}"
        )))
        .fetch_one(&pool)
        .await
        .unwrap();
        println!(
            "{table}: {rows} linhas, {:.1} MiB com os indices",
            mib(u64::try_from(bytes).unwrap())
        );
    }

    let first_day = Date::from_calendar_date(year, Month::January, 1).unwrap();
    let started = Instant::now();
    let documents = db
        .store
        .sector_documents(
            &codes,
            &DocumentCategory::ALL,
            first_day,
            last_day,
            u32::MAX,
        )
        .await
        .unwrap();
    println!(
        "{year}: {} documentos em {:.0} ms, até {:?}",
        documents.len(),
        started.elapsed().as_secs_f64() * 1000.0,
        db.store.companies_documents_until(&codes).await.unwrap()
    );
    let mut roles: BTreeMap<String, usize> = BTreeMap::new();
    for found in &documents {
        let role = format!(
            "{} / {:?}",
            found.document.category.as_str(),
            disclosure(&found.document)
        );
        *roles.entry(role).or_default() += 1;
    }
    for (role, count) in roles {
        println!("  {role}: {count}");
    }
}
