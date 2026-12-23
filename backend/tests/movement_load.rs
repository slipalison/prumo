//! O tempo e a memória da carga do movimento dos papéis com a bolsa de
//! verdade (docs/movimento.md, "Quanto custa"). Os arquivos são os da pesquisa
//! (`tests/movement_measure.rs` diz quais e o que têm), fora do repositório,
//! e o teste fica fora do `cargo test` de sempre:
//!
//! `cargo test --release --test movement_load -- --ignored --nocapture`
//!
//! O banco é um Postgres no Docker. Cada volta da tarefa roda num processo à
//! parte ([`one_round`]), com uma conexão só, como em produção: o pico de
//! memória é o dela, sem a semente. No fim, a classe de cada dia gravado é
//! comparada com a da pesquisa.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
mod movement_proof;

use std::collections::HashMap;
use std::time::Instant;

use movement_proof::files::{day, quotes, table};
use prumo::domain::movement::{INPUT_SESSIONS, KEPT_SESSIONS};
use prumo::movement::{MovementService, EVENTS_EVERY};
use prumo::store::Store;
use serde_json::{json, Value};
use sqlx::PgPool;
use time::{Date, OffsetDateTime};

/// Linhas por gravação da semente.
const CHUNK: usize = 500;

/// O pico de memória residente do processo, em bytes (como em
/// `tests/b3_history_measure.rs`).
fn peak_resident() -> u64 {
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        let line = status.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
        let kib: u64 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
        return kib * 1024;
    }
    let script = format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id());
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// Grava `rows` em `table`, pelos nomes das colunas.
async fn insert(pool: &PgPool, table: &str, columns: &str, rows: Vec<Value>) {
    let sql = format!(
        "insert into {table} ({columns})
         select {columns} from jsonb_populate_recordset(null::{table}, $1)
         on conflict do nothing"
    );
    for chunk in rows.chunks(CHUNK) {
        sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
            .bind(Value::Array(chunk.to_vec()))
            .execute(pool)
            .await
            .unwrap();
    }
}

/// Os pregões do arquivo, do mais velho ao mais novo.
fn sessions() -> Vec<Date> {
    let mut dates: Vec<Date> = Vec::new();
    for row in quotes().records() {
        let date = day(&row.unwrap()[4]);
        if let Err(at) = dates.binary_search(&date) {
            dates.insert(at, date);
        }
    }
    dates
}

async fn seed_quotes(pool: &PgPool, sessions: &[Date]) {
    let mut rows: Vec<Value> = Vec::with_capacity(CHUNK);
    let columns = "isin, trade_date, symbol, bdi, quote_factor, open_price, high_price, \
                   low_price, avg_price, close_price, trades, quantity, traded_cents";
    for row in quotes().records() {
        let row = row.unwrap();
        if sessions.binary_search(&day(&row[4])).is_err() {
            continue;
        }
        rows.push(json!({
            "isin": &row[0], "trade_date": &row[4], "symbol": &row[5], "bdi": 2,
            "quote_factor": 1, "open_price": &row[7], "high_price": &row[8],
            "low_price": &row[9], "avg_price": &row[10], "close_price": &row[11],
            "trades": &row[12], "quantity": &row[13], "traded_cents": &row[14],
        }));
        if rows.len() == CHUNK {
            insert(
                pool,
                "b3_history_quotes",
                columns,
                std::mem::take(&mut rows),
            )
            .await;
        }
    }
    insert(pool, "b3_history_quotes", columns, rows).await;
    for date in sessions {
        sqlx::query(
            "insert into b3_history_sessions (trade_date, source, rows, loaded_at)
             values ($1, 'annual', 1, now())",
        )
        .bind(date)
        .execute(pool)
        .await
        .unwrap();
    }
}

/// Os papéis, com a espécie que o fim do ISIN diz (a pesquisa não guardou a
/// especificação).
async fn seed_papers(pool: &PgPool) {
    let mut papers: HashMap<String, [String; 5]> = HashMap::new();
    for row in quotes().records() {
        let row = row.unwrap();
        let paper = papers
            .entry(row[0].to_owned())
            .or_insert_with(|| [1, 2, 3, 4, 4].map(|i| row[i].to_owned()));
        row[4].clone_into(&mut paper[4]);
    }
    let rows = papers
        .into_iter()
        .map(|(isin, [symbol, issuer, kind, from, to])| {
            let specification = match isin.get(6..11) {
                Some("ACNOR") => "ON",
                Some("ACNPR") => "PN",
                Some("ACNPA") => "PNA",
                Some("ACNPB") => "PNB",
                _ => "CI",
            };
            json!({
                "isin": isin, "issuer": issuer, "kind": kind, "symbol": symbol,
                "short_name": symbol, "specification": specification, "bdi": 2,
                "first_date": from, "last_date": to,
            })
        })
        .collect();
    let columns = "isin, issuer, kind, symbol, short_name, specification, bdi, first_date, \
                   last_date";
    insert(pool, "b3_history_assets", columns, rows).await;
}

async fn seed_events(pool: &PgPool) {
    let mut issuers: Vec<String> = Vec::new();
    let mut cash: HashMap<Vec<String>, i16> = HashMap::new();
    let mut rows = Vec::new();
    for mut row in table("proventos.csv") {
        issuers.push(row["issuer"].clone());
        let mut key: Vec<String> = row.values().cloned().collect();
        key.sort();
        let seq = cash.entry(key).and_modify(|n| *n += 1).or_insert(0);
        row.insert("seq".into(), seq.to_string());
        rows.push(json!(row));
    }
    let columns = "issuer, type_stock, record_date, label, rate, seq";
    insert(pool, "b3_history_cash", columns, rows).await;
    let rows = table("desdobramentos.csv")
        .into_iter()
        .map(|mut row| {
            issuers.push(row["issuer"].clone());
            row.insert("seq".into(), "0".into());
            json!(row)
        })
        .collect();
    let columns = "issuer, isin, record_date, label, factor, seq";
    insert(pool, "b3_history_stock_events", columns, rows).await;
    issuers.sort();
    issuers.dedup();
    let now = OffsetDateTime::now_utc();
    for issuer in issuers {
        sqlx::query(
            "insert into b3_history_issuers (issuer, status, fetched_at, attempted_at, cash_rows,
                                             cash_since)
             values ($1, 'read', $2, $2, 1, '1995-01-02')",
        )
        .bind(issuer)
        .bind(now)
        .execute(pool)
        .await
        .unwrap();
    }
    let splits = table("desdobramentos_yahoo.csv");
    let rows = splits.iter().map(|row| json!(row)).collect();
    insert(pool, "price_splits", "symbol, ex_date, factor", rows).await;
    sqlx::query(
        "insert into b3_history_yahoo (isin, symbol, status, splits, checked_at, attempted_at)
         select isin, symbol, 'read', 0, $1, $1 from b3_history_assets",
    )
    .bind(now)
    .execute(pool)
    .await
    .unwrap();
}

async fn seed_shares(pool: &PgPool) {
    let rows = table("acoes_emitidas_hoje.csv")
        .into_iter()
        .map(|mut row| {
            row.insert("venue".into(), "company".into());
            json!(row)
        })
        .collect();
    insert(pool, "market_issuers", "issuer, venue, total_shares", rows).await;
    let rows = table("emissor_cvm.csv")
        .iter()
        .filter(|row| !row["cvm_code"].is_empty())
        .map(|row| json!(row))
        .collect();
    insert(pool, "b3_issuer_cvm", "issuer, cvm_code", rows).await;
    let now = OffsetDateTime::now_utc().to_string();
    let capital = table("capital_por_classe.csv");
    let company = |row: &HashMap<String, String>| {
        json!({ "cvm_code": row["cvm_code"], "cnpj": row["cnpj"], "name": row["cnpj"],
                "status": "ATIVO", "updated_at": now })
    };
    let rows = capital.iter().map(company).collect();
    insert(
        pool,
        "cvm_companies",
        "cvm_code, cnpj, name, status, updated_at",
        rows,
    )
    .await;
    let filed = |row: &HashMap<String, String>| {
        let cnpj: String = row["cnpj"].chars().filter(char::is_ascii_digit).collect();
        json!({ "cnpj": cnpj, "common": row["common"], "preferred": row["preferred"],
                "reference_date": row["reference_date"], "version": 1, "updated_at": now })
    };
    let rows = capital.iter().map(filed).collect();
    let columns = "cnpj, common, preferred, reference_date, version, updated_at";
    insert(pool, "cvm_share_capital", columns, rows).await;
}

/// O banco que [`one_round`] lê, e quantas horas depois de agora ela roda.
const DATABASE: &str = "PRUMO_MOVEMENT_DB";
const HOURS: &str = "PRUMO_MOVEMENT_HOURS";

/// Uma volta da tarefa, no processo que [`round`] abre.
#[tokio::test]
#[ignore = "uma volta da medida, num processo à parte"]
async fn one_round() {
    let Ok(url) = std::env::var(DATABASE) else {
        return;
    };
    let hours: i32 = std::env::var(HOURS).unwrap().parse().unwrap();
    let store = Store::connect_background(&url, 1).await.unwrap();
    let before = peak_resident();
    let started = Instant::now();
    let report = MovementService::new(store)
        .round(OffsetDateTime::now_utc() + EVENTS_EVERY * hours)
        .await
        .unwrap();
    println!(
        "{:.2} s, pico {:.1} MiB (antes da volta, {:.1}); {report:?}",
        started.elapsed().as_secs_f64(),
        mib(peak_resident()),
        mib(before),
    );
}

/// O que a volta em outro processo disse.
fn round(name: &str, url: &str, hours: i32) -> String {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["one_round", "--exact", "--ignored", "--nocapture"])
        .env(DATABASE, url)
        .env(HOURS, hours.to_string())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.contains("pico")).unwrap_or(&text);
    println!("{name}: {line}");
    line.to_owned()
}

#[tokio::test]
#[ignore = "lê os arquivos da pesquisa, fora do repositório"]
async fn measure_the_first_load_and_the_next_day() {
    let db = common::database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let all = sessions();
    let window = &all[all.len() - INPUT_SESSIONS - 1..];
    let (next, first) = window.split_last().unwrap();
    seed_quotes(&pool, first).await;
    seed_papers(&pool).await;
    seed_events(&pool).await;
    seed_shares(&pool).await;
    sqlx::query("vacuum analyze").execute(&pool).await.unwrap();

    assert!(round("primeira carga", &db.url, 0).contains("changed"));
    assert!(round("sem novidade", &db.url, 1).ends_with("None"));
    seed_quotes(&pool, &[*next]).await;
    assert!(round("pregão novo", &db.url, 2).contains(&next.to_string()));
    sqlx::query("update b3_history_sessions set loaded_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    assert!(round("refeita sem mudança", &db.url, 3).contains("changed: 0"));

    let sizes: Vec<(String, i64)> = sqlx::query_as(
        "select relname::text, pg_total_relation_size(oid) from pg_class
          where relname in ('movement_days', 'movement_papers', 'movement_crowds')
          order by relname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    for (name, bytes) in sizes {
        println!("{name}: {:.1} MiB", mib(bytes as u64));
    }
    compare(&pool, &window[window.len() - KEPT_SESSIONS..]).await;
}

/// O nome gravado da classe da pesquisa (o lado dela é o da coluna
/// `beyond_market`).
fn ours(theirs: &str) -> &'static str {
    match theirs.trim_end_matches("_alta").trim_end_matches("_queda") {
        "sem_base" => "no_base",
        "comum" => "common",
        "fragil" => "fragile",
        "poucos_negocios" => "few_trades",
        "com_lastro" => "backed",
        "euforia" => "euphoria",
        "panico" => "panic",
        other => panic!("classe {other}"),
    }
}

/// A classe gravada contra a da pesquisa, nos pregões guardados.
async fn compare(pool: &PgPool, kept: &[Date]) {
    let rows: Vec<(String, Date, String, String)> = sqlx::query_as(
        "select d.isin, d.trade_date, p.symbol, d.class from movement_days d
           join movement_papers p using (isin) where d.trades is not null",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let stored: HashMap<(String, Date), (String, String)> = rows
        .into_iter()
        .map(|(isin, date, symbol, class)| ((isin, date), (symbol, class)))
        .collect();
    let (mut compared, mut different) = (0, 0);
    for row in movement_proof::files::classes().records() {
        let row = row.unwrap();
        let date = day(&row[1]);
        if kept.binary_search(&date).is_err() {
            continue;
        }
        let (symbol, class) = &stored[&(row[0].to_owned(), date)];
        compared += 1;
        let theirs = &row[2];
        if class != ours(theirs) {
            different += 1;
            println!("   {symbol} {date}: {theirs} -> {class}");
        }
    }
    println!("classes: {compared} comparadas, {different} diferentes");
    assert_eq!(compared, stored.len());
}
