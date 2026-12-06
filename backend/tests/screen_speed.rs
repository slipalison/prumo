//! O tempo do Rastreador com os filtros de "Seus critérios" (proposta de
//! Metas § 4.3.5): com `adherence_min`, `coverage_min` ou a ordem pela
//! aderência, a régua é da pessoa e a tabela inteira é medida antes de
//! paginar. Um banco do tamanho do de produção (~700 papéis, 26 respostas
//! automáticas por papel com a evidência, uma carteira com 12 FIIs e 8
//! ações do universo) e a régua de FIIs tem de abrir em menos de 2 s (aqui
//! em build de depuração, mais lenta que a de produção). Papéis inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::*;
use serde_json::json;

const STOCKS: i32 = 420;
const FUNDS: i32 = 280;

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
}

#[tokio::test]
async fn the_screener_with_your_criteria_opens_the_funds_in_under_two_seconds() {
    let db = database().await;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    seed(&pool).await;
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
    println!("o mais lento: {slowest:?}");
    assert!(
        slowest < Duration::from_secs(2),
        "a régua pessoal levou {slowest:?}"
    );
}
