//! O orçamento de conexões (proposta de Metas § 6.4): cada réplica tem quatro
//! conexões; as telas ficam com três, só delas, e as tarefas em segundo plano
//! dividem uma (`Config::pool_split`). Nenhuma conexão fica presa enquanto uma
//! tarefa espera a rede, e as rodadas de proventos do Yahoo usam no máximo uma
//! por vez. Papéis inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration as StdDuration, Instant};

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::dividends::{DividendError, DividendEvent, DividendHistory, DividendProvider};
use prumo::income::IncomeService;
use prumo::performance::JOB_LOCK_KEY;
use prumo::seal::{seals_of, SealService, BATCH};
use prumo::store::Store;
use rust_decimal_macros::dec;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

/// O Yahoo de mentira que olha o pool no meio de cada pedido: quantas
/// conexões a rodada tinha emprestadas enquanto esperava a "rede".
struct WatchingYahoo {
    store: Store,
    calls: AtomicUsize,
    /// O maior número de conexões emprestadas visto no meio de um pedido.
    held_during_fetch: AtomicU32,
    running: AtomicUsize,
    peak: AtomicUsize,
    /// Metade do tempo de um pedido.
    half: StdDuration,
}

impl WatchingYahoo {
    fn new(store: Store, half: StdDuration) -> Self {
        Self {
            store,
            half,
            calls: AtomicUsize::new(0),
            held_during_fetch: AtomicU32::new(0),
            running: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl DividendProvider for WatchingYahoo {
    async fn history(&self, _symbol: &str) -> Result<DividendHistory, DividendError> {
        let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        tokio::time::sleep(self.half).await;
        self.held_during_fetch
            .fetch_max(self.store.connections_in_use(), Ordering::SeqCst);
        tokio::time::sleep(self.half).await;
        self.running.fetch_sub(1, Ordering::SeqCst);
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(DividendHistory {
            currency: "BRL".into(),
            events: vec![DividendEvent {
                ex_date: time::macros::date!(2026 - 01 - 15),
                amount: dec!(0.10),
            }],
        })
    }
}

/// Mede, do lado do Postgres, o maior número de conexões trabalhando ao mesmo
/// tempo (consulta rodando ou transação aberta) enquanto `work` roda. A conta
/// do lado do pool não serve: o sqlx devolve a conexão numa tarefa à parte, e
/// duas consultas seguidas apareceriam juntas por um instante.
async fn peak_while<F: std::future::Future>(monitor: &PgPool, work: F) -> (F::Output, i64) {
    let peak = Arc::new(AtomicI64::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let sampler = {
        let (monitor, peak, done) = (monitor.clone(), Arc::clone(&peak), Arc::clone(&done));
        tokio::spawn(async move {
            while !done.load(Ordering::SeqCst) {
                let (working,): (i64,) = sqlx::query_as(
                    "select count(*) from pg_stat_activity
                      where datname = current_database() and pid <> pg_backend_pid()
                        and backend_type = 'client backend'
                        and state in ('active', 'idle in transaction')",
                )
                .fetch_one(&monitor)
                .await
                .unwrap();
                peak.fetch_max(working, Ordering::SeqCst);
            }
        })
    };
    let out = work.await;
    done.store(true, Ordering::SeqCst);
    sampler.await.unwrap();
    (out, peak.load(Ordering::SeqCst))
}

/// Faz cada consulta das conexões novas levar milissegundos (o Postgres compila
/// todas), para duas ao mesmo tempo não passarem entre duas medidas. A conexão
/// que mede é uma de antes: compilando também, ela mediria poucas vezes.
async fn slow_queries(pool: &PgPool) {
    let (available,): (bool,) = sqlx::query_as("select pg_jit_available()")
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(available, "sem o JIT a medida não vê consultas curtas");
    sqlx::query(
        "do $$
         declare setting text;
         begin
            foreach setting in array array['jit_above_cost', 'jit_inline_above_cost',
                                           'jit_optimize_above_cost'] loop
                execute format('alter database %I set %I = 0', current_database(), setting);
            end loop;
         end $$",
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn seed_screen(pool: &PgPool, count: usize) {
    for i in 0..count {
        sqlx::query(
            "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, sessions, computed_at)
             values ($1, 'fund', substr($1, 1, 4), 'BR' || $1, $1, 10, current_date, 30, now())",
        )
        .bind(format!("P{i:03}11"))
        .execute(pool)
        .await
        .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_yahoo_rounds_hold_no_connection_while_waiting_and_use_one_at_a_time() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed_screen(&pool, 24).await;
    // Um pool largo: se a rodada pedisse mais de uma conexão por vez, ela as
    // teria (e a medida mostraria).
    let store = Store::connect_with(&db.url, 8).await.unwrap();
    let yahoo = Arc::new(WatchingYahoo::new(
        store.clone(),
        StdDuration::from_millis(15),
    ));
    let service = IncomeService::new(
        store.clone(),
        Arc::clone(&yahoo) as Arc<dyn DividendProvider>,
    );

    let now = OffsetDateTime::now_utc();
    let monitor = PgPool::connect(&db.url).await.unwrap();
    let (fetched, peak) = peak_while(&monitor, service.refresh_universe(now)).await;
    assert_eq!(fetched, 24);
    assert_eq!(yahoo.calls.load(Ordering::SeqCst), 24);
    assert!(
        yahoo.peak.load(Ordering::SeqCst) > 1,
        "os pedidos ao provedor seguem em paralelo"
    );
    assert_eq!(
        yahoo.held_during_fetch.load(Ordering::SeqCst),
        0,
        "nenhuma conexão emprestada enquanto o pedido espera a rede"
    );
    assert!(
        peak <= 1,
        "a rodada do universo usou {peak} conexões ao mesmo tempo"
    );
    let (cached,): (i64,) = sqlx::query_as("select count(*) from dividend_fetches")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(cached, 24);

    // A rodada diária (lotes de 8): o mesmo orçamento.
    let symbols: Vec<String> = (0..16).map(|i| format!("Q{i:03}11.SA")).collect();
    let (filled, peak) = peak_while(&monitor, service.fill(&symbols, now)).await;
    assert_eq!(filled, 16);
    assert_eq!(yahoo.held_during_fetch.load(Ordering::SeqCst), 0);
    assert!(
        peak <= 1,
        "a rodada diária usou {peak} conexões ao mesmo tempo"
    );
}

/// A rodada dos fatos do Selo Prumo, em vários lotes, usa no máximo uma conexão
/// por vez, e a leitura de muitos selos também: as consultas vão em sequência.
/// Sem o app: a tarefa dos preços ao vivo que ele liga consulta o mesmo banco a
/// cada poucos milissegundos, e entraria na medida.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_seal_round_and_the_seal_read_use_one_connection_at_a_time() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let count = 3 * BATCH;
    seed_screen(&pool, count).await;
    slow_queries(&pool).await;
    let store = Store::connect_with(&db.url, 8).await.unwrap();
    let user = store.ensure_user("selo-folga@prumo.test").await.unwrap();

    let service = SealService::new(store.clone()).with_pause(StdDuration::ZERO);
    let now = OffsetDateTime::now_utc();
    let (report, peak) = peak_while(&pool, service.refresh(now)).await;
    assert_eq!(report.unwrap().symbols, count);
    assert!(peak <= 1, "a rodada do selo usou {peak} conexões");

    // Um código que a tarefa não calculou, para a leitura fazer também as
    // consultas do motivo.
    let symbols: Vec<String> = (0..count)
        .map(|i| format!("P{i:03}11"))
        .chain(["FORT3".to_owned()])
        .collect();
    let (read, peak) = peak_while(&pool, seals_of(&store, user, &symbols, now.date())).await;
    assert_eq!(read.unwrap().seals.len(), count + 1);
    assert!(peak <= 1, "a leitura dos selos usou {peak} conexões");
}

#[tokio::test]
async fn the_turn_of_a_job_holds_no_connection_and_expires_after_a_crash() {
    let db = database().await;
    let replica = Store::connect_with(&db.url, 4).await.unwrap();
    let other = Store::connect_with(&db.url, 4).await.unwrap();

    let held = replica.try_job_lock(JOB_LOCK_KEY).await.unwrap().unwrap();
    tokio::time::sleep(StdDuration::from_millis(50)).await;
    assert_eq!(
        replica.connections_in_use(),
        0,
        "a vez da tarefa não prende conexão"
    );
    assert!(replica.try_job_lock(JOB_LOCK_KEY).await.unwrap().is_none());
    assert!(other.try_job_lock(JOB_LOCK_KEY).await.unwrap().is_none());
    held.release().await;
    let theirs = other.try_job_lock(JOB_LOCK_KEY).await.unwrap().unwrap();
    assert!(replica.try_job_lock(JOB_LOCK_KEY).await.unwrap().is_none());
    theirs.release().await;

    // Abandonada sem `release` (a tarefa caiu): a mesma réplica pega de novo
    // na hora; a outra, quando a vez vence.
    drop(replica.try_job_lock(JOB_LOCK_KEY).await.unwrap().unwrap());
    assert!(other.try_job_lock(JOB_LOCK_KEY).await.unwrap().is_none());
    let again = replica.try_job_lock(JOB_LOCK_KEY).await.unwrap().unwrap();
    drop(again);
    let pool = PgPool::connect(&db.url).await.unwrap();
    sqlx::query("update job_leases set claimed_until = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    other
        .try_job_lock(JOB_LOCK_KEY)
        .await
        .unwrap()
        .unwrap()
        .release()
        .await;

    // A versão anterior (advisory lock de sessão) rodando: a nova não entra.
    let mut old = pool.acquire().await.unwrap();
    let (taken,): (bool,) = sqlx::query_as("select pg_try_advisory_lock($1)")
        .bind(JOB_LOCK_KEY)
        .fetch_one(&mut *old)
        .await
        .unwrap();
    assert!(taken);
    assert!(replica.try_job_lock(JOB_LOCK_KEY).await.unwrap().is_none());
    sqlx::query("select pg_advisory_unlock($1)")
        .bind(JOB_LOCK_KEY)
        .execute(&mut *old)
        .await
        .unwrap();
    assert!(replica.try_job_lock(JOB_LOCK_KEY).await.unwrap().is_some());

    // A vez é renovada enquanto a tarefa roda.
    let (before,): (OffsetDateTime,) =
        sqlx::query_as("select claimed_until from job_leases where key = $1")
            .bind(JOB_LOCK_KEY)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(before > OffsetDateTime::now_utc() + Duration::seconds(60));
}

/// A medida da folga: com a conexão das tarefas ocupada o tempo todo (uma
/// rodada lenta do Yahoo em cima de um pool de uma conexão, como em
/// produção), as telas, no pool delas, respondem sem esperar.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_screens_answer_while_the_background_pool_is_busy() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed_screen(&pool, 40).await;
    let screens = Store::connect_with(&db.url, 3).await.unwrap();
    let background = Store::connect_background(&db.url, 1).await.unwrap();

    let app = app(
        &screens,
        "folga@prumo.test",
        Arc::new(FakeQuotes::default()),
        "static",
    );
    // O primeiro pedido cria a pessoa (antes das rodadas).
    assert_eq!(
        get(&app.router, "/api/v1/portfolio").await.status,
        StatusCode::OK
    );
    // Duas rodadas do Yahoo ao mesmo tempo na conexão das tarefas.
    let rounds = {
        let background = background.clone();
        tokio::spawn(async move {
            let yahoo = Arc::new(WatchingYahoo::new(
                background.clone(),
                StdDuration::from_millis(150),
            ));
            let service = IncomeService::new(background, yahoo as Arc<dyn DividendProvider>);
            let now = OffsetDateTime::now_utc();
            let symbols: Vec<String> = (0..40).map(|i| format!("Q{i:03}11.SA")).collect();
            let (universe, daily) =
                tokio::join!(service.refresh_universe(now), service.fill(&symbols, now));
            universe + daily
        })
    };

    // As telas enquanto as rodadas correm.
    let mut slowest = StdDuration::ZERO;
    let mut asked = 0;
    while !rounds.is_finished() {
        let started = Instant::now();
        let reply = get(&app.router, "/api/v1/portfolio").await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
        slowest = slowest.max(started.elapsed());
        asked += 1;
    }
    assert!(asked >= 3, "só {asked} pedidos durante as rodadas");
    assert!(
        slowest < StdDuration::from_secs(1),
        "uma tela esperou {slowest:?} com o segundo plano ocupado"
    );
    assert_eq!(rounds.await.unwrap(), 80);
}
