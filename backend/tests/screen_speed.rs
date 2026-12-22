//! O tempo do Rastreador com os filtros de "Seus critérios" (proposta de
//! Metas § 4.3.5): com `adherence_min`, `coverage_min` ou a ordem pela
//! aderência, a régua é da pessoa e a tabela inteira é medida antes de
//! paginar. Um banco do tamanho do de produção (~700 papéis, 26 respostas
//! automáticas por papel com a evidência, uma carteira com 12 FIIs e 8
//! ações do universo) e a régua de FIIs tem de abrir em menos de 2 s (aqui
//! em build de depuração, mais lenta que a de produção). O retorno no
//! período entra na consulta (junção com `market_returns` e o excesso sobre
//! o benchmark), com e sem a régua. O Selo Prumo de todo o universo se calcula
//! em cada pedido (as contagens por nível), com e sem o filtro. Papéis e
//! números inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::*;
use prumo::domain::returns::ReturnPeriod;
use prumo::store::Store;
use serde_json::json;
use time::macros::date;
use time::{Date, OffsetDateTime};

const STOCKS: i32 = 420;
const FUNDS: i32 = 280;
/// O pregão da tabela.
const SESSION: Date = date!(2026 - 11 - 30);

/// O universo e o cache, por SQL: ações `S0001` a `S0420` (final 3) e FIIs
/// `F0001` a `F0280` (final 11), cada um com as 26 regras respondidas e a
/// evidência no tamanho das de verdade (quatro fatos).
async fn seed(pool: &sqlx::PgPool) {
    sqlx::query(
        "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, liquidity,
                                    sessions, sector, segment, dividend_yield, price_to_book, vacancy,
                                    judicial_recovery, computed_at)
         select s.symbol, s.kind, left(s.symbol, 4), 'BR' || s.symbol, s.symbol || ' FICTICIO', 10 + n % 90,
                current_date, 500000 + n * 25000, 30, 'Setor ' || (n % 12), 'Segmento ' || (n % 9),
                (n % 15)::numeric / 100, (n % 20)::numeric / 10, (n % 30)::numeric / 100, false, now()
           from (select n, 'S' || lpad(n::text, 4, '0') || '3' as symbol, 'stock' as kind
                   from generate_series(1, $1) n
                 union all
                 select n, 'F' || lpad(n::text, 3, '0') || '11', 'fund'
                   from generate_series(1, $2) n) s",
    )
    .bind(STOCKS)
    .bind(FUNDS)
    .execute(pool)
    .await
    .unwrap();
    let rules: Vec<&str> = prumo::domain::auto_answers::AutoRule::ALL
        .iter()
        .map(|r| r.code())
        .collect();
    sqlx::query(
        "insert into auto_answers (rule, symbol, answer, evidence, computed_at, answer_since)
         select r.rule, m.symbol,
                case get_byte(decode(md5(m.symbol || r.rule), 'hex'), 0) % 4
                  when 0 then null when 1 then false else true end,
                jsonb_build_object(
                  'source', 'cvm', 'reason', null,
                  'period', jsonb_build_object('start', '2025-01-01', 'end', '2025-12-31'),
                  'facts', jsonb_build_array(
                    jsonb_build_object('label', 'Valor medido', 'value', '12.34', 'unit', 'percent'),
                    jsonb_build_object('label', 'Limite', 'value', '10', 'unit', 'percent'),
                    jsonb_build_object('label', 'Mediana do tipo', 'value', '9.87', 'unit', 'percent'),
                    jsonb_build_object('label', 'Janela', 'value', '12 meses', 'unit', 'text'))),
                now(), now()
           from market_screen m cross join unnest($1::text[]) as r(rule)",
    )
    .bind(&rules)
    .execute(pool)
    .await
    .unwrap();
    seed_returns(pool).await;
}

/// Os fatos do selo de todo papel, com os dez exercícios nas ações: metade das
/// ações não atende, e metade dos FIIs tem o segmento que a pessoa avalia.
async fn seed_seals(store: &Store) {
    let known = common::seal::papers();
    let stocks = (1..=STOCKS).map(|n| {
        let like = if n % 2 == 0 { "GAMA4" } else { "FORT3" };
        (format!("S{n:04}3"), known[like].clone())
    });
    let funds = (1..=FUNDS).map(|n| {
        let like = if n % 2 == 0 { "AAAA11" } else { "FAKE11" };
        (format!("F{n:03}11"), known[like].clone())
    });
    store
        .save_seal_facts(&stocks.chain(funds).collect(), OffsetDateTime::now_utc())
        .await
        .unwrap();
}

/// O retorno no período dos dois períodos para todo papel (um em cada dez
/// ainda à espera do histórico) e dos seis índices, na janela do pregão da
/// tabela.
async fn seed_returns(pool: &sqlx::PgPool) {
    let windows = ReturnPeriod::ALL.map(|p| p.window(SESSION));
    let periods: Vec<&str> = windows.iter().map(|w| w.period.as_str()).collect();
    let bases: Vec<Date> = windows.iter().map(|w| w.base_date).collect();
    let ends: Vec<Date> = windows.iter().map(|w| w.end_date).collect();
    sqlx::query(
        "insert into market_screen_runs (id, computed_at, session) values (true, now(), $1)
         on conflict (id) do update set computed_at = now(), session = $1",
    )
    .bind(SESSION)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into market_returns (symbol, isin, period, base_date, end_date, base_price_date,
                                     base_close, price_date, close, split_factor, dividends,
                                     price_return, total_return, gaps, computed_at)
         select m.symbol, m.isin, p.period, p.base_date, p.end_date, p.base_date - 1, 10, p.end_date,
                11, 1, 0.5,
                case when m.n % 10 = 0 then null else ((m.n % 40) - 15)::numeric / 100 end,
                case when m.n % 10 = 0 then null else ((m.n % 40) - 12)::numeric / 100 end,
                case when m.n % 10 = 0
                     then '{\"price_return\":\"history_pending\",\"total_return\":\"history_pending\"}'
                     else '{}' end::jsonb,
                now()
           from (select symbol, isin, row_number() over (order by symbol) as n from market_screen) m
          cross join unnest($1::text[], $2::date[], $3::date[]) as p (period, base_date, end_date)",
    )
    .bind(&periods)
    .bind(&bases)
    .bind(&ends)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into market_benchmark_returns (benchmark, period, base_date, end_date, value_as_of,
                                               total_return, computed_at)
         select b.code, p.period, p.base_date, p.end_date, p.end_date, b.total, now()
           from unnest(array['ibov', 'ifix', 'smll', 'idiv', 'ibxx', 'cdi'],
                       array[0.08, 0.05, 0.03, 0.10, 0.09, 0.12]::numeric[]) as b (code, total)
          cross join unnest($1::text[], $2::date[], $3::date[]) as p (period, base_date, end_date)",
    )
    .bind(&periods)
    .bind(&bases)
    .bind(&ends)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn the_screener_with_your_criteria_opens_the_funds_in_under_two_seconds() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    seed(&pool).await;
    seed_seals(&db.store).await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "rastreador-tempo@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    // Uma carteira com papéis do universo: a régua de quem está nela vem da
    // leitura da carteira (com a nota completa).
    for (class, symbol) in (1..=12)
        .map(|n| ("br_reits", format!("F{n:03}11")))
        .chain((1..=8).map(|n| ("br_stocks", format!("S{n:04}3"))))
    {
        let reply = post(
            &app.router,
            "/api/v1/assets",
            json!({ "asset_class": class, "symbol": symbol, "quantity": 10, "score_override": 7 }),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    }

    let graded = patch(
        &app.router,
        "/api/v1/seal/settings",
        json!({ "grades": [{ "scope": "fund_segment", "key": "Logística", "grade": "perennial" }] }),
    )
    .await;
    assert_eq!(graded.status, StatusCode::OK, "{}", graded.text);

    let ask = |body: serde_json::Value| {
        let router = app.router.clone();
        async move {
            let started = Instant::now();
            let reply = post(&router, "/api/v1/market/screen", body).await;
            let took = started.elapsed();
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
            (took, reply.body)
        }
    };
    let cases = [
        json!({ "criteria": { "universe": "funds", "adherence_min": 50 } }),
        json!({ "criteria": { "universe": "funds", "coverage_min": 60, "sort": "criteria", "direction": "desc" } }),
        json!({ "criteria": { "universe": "stocks", "adherence_min": 40, "sort": "criteria" } }),
        // O retorno no período: sem a régua (paginado no banco) e com ela.
        json!({ "criteria": { "universe": "stocks", "period": "ytd",
                              "ranges": { "excess_return": { "min": 0 } },
                              "sort": "excess_return", "direction": "desc" } }),
        json!({ "criteria": { "universe": "funds", "beat": ["IFIX", "CDI"], "adherence_min": 50,
                              "ranges": { "total_return": { "min": 0 } } } }),
        json!({ "criteria": { "universe": "stocks", "benchmark": "S00023", "sort": "excess_return",
                              "ranges": { "excess_return": { "min": 0 } } } }),
        // O Selo Prumo: sozinho e junto da régua.
        json!({ "criteria": { "universe": "stocks", "seals": ["not_met"] } }),
        json!({ "criteria": { "universe": "funds", "seals": ["all_met"], "adherence_min": 40 } }),
    ];
    let mut slowest = Duration::ZERO;
    for body in cases {
        for round in 0..3 {
            let (took, page) = ask(body.clone()).await;
            println!(
                "rastreador {} rodada {round}: {took:?}, {} de {}",
                body["criteria"],
                page["rows"].as_array().unwrap().len(),
                page["total"]
            );
            let total = page["total"].as_u64().unwrap();
            assert!(total > 0, "{body}");
            let universe = if body["criteria"]["universe"] == "funds" {
                FUNDS
            } else {
                STOCKS
            };
            assert!(
                total < u64::try_from(universe).unwrap(),
                "o filtro corta alguém: {body}"
            );
            slowest = slowest.max(took);
        }
    }
    // Duzentos selos de uma vez (a carteira inteira de uma pessoa).
    let symbols: Vec<String> = (1..=200).map(|n| format!("S{n:04}3")).collect();
    let started = Instant::now();
    let read = post(&app.router, "/api/v1/seals", json!({ "symbols": symbols })).await;
    slowest = slowest.max(started.elapsed());
    assert_eq!(read.body["seals"].as_object().unwrap().len(), 200);
    println!("o mais lento: {slowest:?}");
    assert!(
        slowest < Duration::from_secs(2),
        "a régua pessoal levou {slowest:?}"
    );
}
