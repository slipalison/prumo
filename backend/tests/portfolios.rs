//! Várias carteiras, fatia 0 (o contrato): a migração 0045 sobre um banco com
//! dado de antes, o código de antes gravando por cima dela, o prefixo
//! `/api/v1/portfolios/{pid|all}/…`, os extratores e `GET /portfolios`.
//! Carteira fictícia.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use axum::routing;
use axum::{Json, Router};
use common::*;
use prumo::domain::portfolio::{PortfolioId, Scope};
use prumo::http::portfolios::{scoped, WritablePortfolio};
use prumo::http::AppState;
use prumo::store::Snapshot;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use sqlx::PgPool;
use testcontainers::runners::AsyncRunner;
use testcontainers::ImageExt;
use testcontainers_modules::postgres::Postgres;
use time::macros::date;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// As tabelas que ganham `portfolio_id` (e são preenchidas com o `user_id`).
const BY_PORTFOLIO: &[&str] = &[
    "assets",
    "goals",
    "goal_history",
    "contributions",
    "transactions",
    "income_events",
    "income_auto_dismissed",
    "objectives",
    "portfolio_snapshots",
    "performance_rebuilds",
    "allocation_settings",
    "health_rules",
];

/// As do IR, que ganham `taxpayer_id`.
const BY_TAXPAYER: &[&str] = &[
    "tax_carryforward",
    "tax_darf_payments",
    "tax_withholding_informed",
];

async fn exec(pool: &PgPool, sql: &'static str, user: Uuid) {
    sqlx::query(sql)
        .bind(user)
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

async fn count(pool: &PgPool, sql: &str) -> i64 {
    let (n,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_one(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
    n
}

/// Uma carteira fictícia com uma linha em cada tabela por carteira e por
/// titular, gravada com as colunas de antes da 0045.
async fn seed_before_0045(pool: &PgPool, user: Uuid) {
    let asset = Uuid::new_v4();
    sqlx::query(
        "insert into assets (id, user_id, asset_class, symbol, display_name, quantity, listed_on_b3, tax_instrument)
         values ($1, $2, 'br_reits', 'KNRI11', 'Fundo ficticio', 10, true, 'real_estate_fund')",
    )
    .bind(asset)
    .bind(user)
    .execute(pool)
    .await
    .unwrap();
    for sql in [
        "insert into goals (user_id, asset_class, target_bp) values ($1, 'br_reits', 10000)",
        "insert into goal_history (user_id, effective_on, asset_class, target_bp) values ($1, '2026-01-02', 'br_reits', 10000)",
        "insert into contributions (id, user_id, amount) values (gen_random_uuid(), $1, 1000)",
        "insert into income_auto_dismissed (user_id, external_ref) values ($1, 'b3:ficticio')",
        "insert into objectives (id, user_id, kind, target) values (gen_random_uuid(), $1, 'net_worth', 100000)",
        "insert into portfolio_snapshots (user_id, date, market_value, net_flow, quota_value, quotas, taken_at)
         values ($1, '2026-01-05', 1000, 1000, 1, 1000, now())",
        "insert into allocation_settings (user_id, max_asset_bp) values ($1, 1500)",
        "insert into health_rules (user_id, rule, enabled, threshold) values ($1, 'max_asset', true, 20)",
        "insert into tax_carryforward (user_id, year, common_loss) values ($1, 2025, 50)",
        "insert into tax_darf_payments (user_id, year, month, code, amount) values ($1, 2025, 3, '6015', 12.5)",
        "insert into tax_withholding_informed (user_id, year, month, amount) values ($1, 2025, 3, 0.4)",
        "insert into alert_seen (user_id, kind, key) values ($1, 'class_drift', 'br_reits')",
        "insert into analysis_settings (user_id, bazin_yield) values ($1, 7)",
    ] {
        exec(pool, sql, user).await;
    }
    for sql in [
        "insert into transactions (id, user_id, asset_id, symbol, asset_class, display_name, kind, trade_date, quantity, unit_price)
         values (gen_random_uuid(), $1, $2, 'KNRI11', 'br_reits', 'Fundo ficticio', 'buy', '2026-01-05', 10, 100)",
        "insert into income_events (id, user_id, asset_id, symbol, display_name, kind, pay_date, amount_per_unit, quantity, gross, net, source, external_ref)
         values (gen_random_uuid(), $1, $2, 'KNRI11', 'Fundo ficticio', 'reit_income', '2026-02-13', 1, 10, 10, 10, 'b3_import', 'b3:linha-1')",
    ] {
        sqlx::query(sql)
            .bind(user)
            .bind(asset)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

/// Produção tem dado de antes: banco nas migrações até a 0044, duas pessoas
/// com carteira fictícia (uma com tudo, outra sem nada), a 0045 por cima. Cada
/// linha vai para a carteira 1 (id da pessoa), cada pessoa ganha a carteira 1 e
/// o titular "Eu", e o código de antes continua gravando e achando os alvos
/// dos `on conflict` dele.
#[tokio::test]
async fn migration_0045_puts_everything_in_the_first_portfolio() {
    let container = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("postgres no docker");
    let port = container.get_host_port_ipv4(5432).await.unwrap();
    let host = container.get_host().await.unwrap();
    let pool = PgPool::connect(&format!(
        "postgres://postgres:postgres@{host}:{port}/postgres"
    ))
    .await
    .unwrap();
    let migrator = sqlx::migrate!("./migrations");
    migrator.run_to(44, &pool).await.unwrap();

    let (full, empty) = (Uuid::new_v4(), Uuid::new_v4());
    for (id, email) in [
        (full, "carteiras-a@prumo.test"),
        (empty, "carteiras-b@prumo.test"),
    ] {
        sqlx::query("insert into users (id, email) values ($1, $2)")
            .bind(id)
            .bind(email)
            .execute(&pool)
            .await
            .unwrap();
    }
    seed_before_0045(&pool, full).await;
    assert!(sqlx::query("select 1 from portfolios")
        .execute(&pool)
        .await
        .is_err());

    migrator.run_to(45, &pool).await.unwrap();

    // Carteira 1 e titular "Eu" de cada pessoa, com o id dela e o caixa dela.
    let portfolios: Vec<(Uuid, Uuid, String, i16, Option<Uuid>, bool)> = sqlx::query_as(
        "select p.id, p.user_id, p.name, p.position, p.taxpayer_id, p.cash_since = u.cash_since
           from portfolios p join users u on u.id = p.user_id order by p.id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(portfolios.len(), 2);
    for (id, user, name, position, taxpayer, same_cash) in &portfolios {
        assert_eq!(id, user);
        assert_eq!(name, "Minha carteira");
        assert_eq!(*position, 1);
        assert_eq!(*taxpayer, Some(*id));
        assert!(same_cash);
    }
    assert_eq!(
        count(
            &pool,
            "select count(*) from taxpayers where id = user_id and is_self and name = 'Eu'"
        )
        .await,
        2
    );

    // Cada linha na carteira 1; nenhuma tabela ficou sem linha da pessoa.
    for table in BY_PORTFOLIO {
        assert_eq!(
            count(
                &pool,
                &format!(
                    "select count(*) from {table} where portfolio_id is distinct from user_id"
                )
            )
            .await,
            0,
            "{table}"
        );
        assert!(
            count(
                &pool,
                &format!("select count(*) from {table} where portfolio_id = '{full}'")
            )
            .await
                > 0,
            "{table} sem linha"
        );
    }
    for table in BY_TAXPAYER {
        assert_eq!(
            count(
                &pool,
                &format!("select count(*) from {table} where taxpayer_id = '{full}'")
            )
            .await,
            1,
            "{table}"
        );
    }
    assert_eq!(
        count(
            &pool,
            &format!("select count(*) from alert_seen where scope_id = '{full}'")
        )
        .await,
        1
    );
    // A foto de antes não tem o custo da compra: é a marca de refazer.
    assert_eq!(
        count(
            &pool,
            "select count(*) from portfolio_snapshots where purchase_cost is null"
        )
        .await,
        1
    );

    // O código de antes, sem `portfolio_id`: o gatilho põe a carteira 1.
    exec(
        &pool,
        "insert into contributions (id, user_id, amount) values (gen_random_uuid(), $1, 10)",
        empty,
    )
    .await;
    exec(
        &pool,
        "insert into tax_carryforward (user_id, year) values ($1, 2025)",
        empty,
    )
    .await;
    exec(
        &pool,
        "insert into alert_seen (user_id, kind, key) values ($1, 'class_drift', 'crypto')",
        empty,
    )
    .await;
    assert_eq!(
        count(
            &pool,
            &format!("select count(*) from contributions where portfolio_id = '{empty}'")
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &pool,
            &format!("select count(*) from tax_carryforward where taxpayer_id = '{empty}'")
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &pool,
            &format!("select count(*) from alert_seen where scope_id = '{empty}'")
        )
        .await,
        1
    );
    // Os alvos dos `on conflict` do código de antes continuam de pé.
    for sql in [
        "insert into goals (user_id, asset_class, target_bp) values ($1, 'br_reits', 5000)
         on conflict (user_id, asset_class) do update set target_bp = excluded.target_bp",
        "insert into allocation_settings (user_id, max_asset_bp) values ($1, 2000)
         on conflict (user_id) do update set max_asset_bp = excluded.max_asset_bp",
        "insert into health_rules (user_id, rule, enabled) values ($1, 'max_asset', false)
         on conflict (user_id, rule) do update set enabled = excluded.enabled",
        "insert into tax_carryforward (user_id, year) values ($1, 2024)
         on conflict (user_id) do update set year = excluded.year",
        "insert into tax_darf_payments (user_id, year, month, code, amount) values ($1, 2025, 3, '6015', 13)
         on conflict (user_id, year, month, code) do update set amount = excluded.amount",
        "insert into tax_withholding_informed (user_id, year, month, amount) values ($1, 2025, 3, 0.5)
         on conflict (user_id, year, month) do update set amount = excluded.amount",
        "insert into income_events (id, user_id, display_name, kind, pay_date, amount_per_unit, quantity, gross, net, source, external_ref)
         values (gen_random_uuid(), $1, 'Fundo ficticio', 'reit_income', '2026-02-13', 1, 10, 10, 10, 'b3_import', 'b3:linha-1')
         on conflict (user_id, external_ref) where external_ref is not null do nothing",
        "insert into alert_seen (user_id, kind, key) values ($1, 'class_drift', 'br_reits') on conflict do nothing",
        "insert into income_auto_dismissed (user_id, external_ref) values ($1, 'b3:ficticio') on conflict do nothing",
    ] {
        exec(&pool, sql, full).await;
    }
    assert_eq!(
        count(
            &pool,
            &format!("select count(*) from income_events where user_id = '{full}'")
        )
        .await,
        1
    );
    // O duplicado continua recusado (23505), agora pela chave por carteira.
    let duplicate = sqlx::query(
        "insert into assets (id, user_id, asset_class, symbol, display_name, quantity, listed_on_b3, tax_instrument)
         values (gen_random_uuid(), $1, 'br_reits', 'KNRI11', 'Fundo ficticio', 0, true, 'real_estate_fund')",
    )
    .bind(full)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        duplicate
            .as_database_error()
            .and_then(|e| e.code())
            .as_deref(),
        Some("23505")
    );

    // A série suja é por carteira, com a mesma chamada do código de antes.
    sqlx::query("delete from performance_rebuilds")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("select performance_mark_dirty($1, '2026-01-10')")
        .bind(full)
        .execute(&pool)
        .await
        .unwrap();
    let marks: Vec<(Uuid, Uuid, Date)> =
        sqlx::query_as("select user_id, portfolio_id, dirty_since from performance_rebuilds")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(marks, vec![(full, full, date!(2026 - 01 - 10))]);

    // Objetivo: sem a coluna (código de antes) vai para a carteira 1; nulo
    // escolhido ("Todas") fica nulo.
    exec(
        &pool,
        "insert into objectives (id, user_id, kind, target, portfolio_id) values (gen_random_uuid(), $1, 'monthly_income', 500, null)",
        empty,
    )
    .await;
    exec(
        &pool,
        "insert into objectives (id, user_id, kind, target) values (gen_random_uuid(), $1, 'net_worth', 500)",
        empty,
    )
    .await;
    let objectives: Vec<(String, Option<Uuid>)> = sqlx::query_as(
        "select kind, portfolio_id from objectives where user_id = $1 order by kind",
    )
    .bind(empty)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        objectives,
        vec![
            ("monthly_income".into(), None),
            ("net_worth".into(), Some(empty))
        ]
    );

    // Pessoa nova, criada pelo código de antes: já nasce com carteira e titular.
    let newcomer = Uuid::new_v4();
    sqlx::query("insert into users (id, email) values ($1, 'carteiras-c@prumo.test')")
        .bind(newcomer)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        count(&pool, &format!("select count(*) from portfolios where id = '{newcomer}' and user_id = '{newcomer}'")).await,
        1
    );
    assert_eq!(
        count(
            &pool,
            &format!("select count(*) from taxpayers where id = '{newcomer}' and is_self")
        )
        .await,
        1
    );

    // Lançamento não aponta para ativo de outra carteira; a carteira 1 não
    // é arquivada; a carteira é da mesma pessoa da linha.
    let second = Uuid::new_v4();
    sqlx::query(
        "insert into portfolios (id, user_id, name, position, cash_since) values ($1, $2, 'Reserva', 2, '2026-01-01')",
    )
    .bind(second)
    .bind(full)
    .execute(&pool)
    .await
    .unwrap();
    let (knri,): (Uuid,) = sqlx::query_as("select id from assets where user_id = $1")
        .bind(full)
        .fetch_one(&pool)
        .await
        .unwrap();
    let crossed = sqlx::query(
        "insert into transactions (id, user_id, portfolio_id, asset_id, asset_class, display_name, kind, trade_date, quantity, unit_price)
         values (gen_random_uuid(), $1, $2, $3, 'br_reits', 'Fundo ficticio', 'buy', '2026-03-02', 1, 100)",
    )
    .bind(full)
    .bind(second)
    .bind(knri)
    .execute(&pool)
    .await;
    assert!(crossed.is_err(), "lancamento com ativo de outra carteira");
    assert!(
        sqlx::query("update portfolios set archived_at = now() where id = $1")
            .bind(full)
            .execute(&pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "insert into goals (user_id, portfolio_id, asset_class, target_bp) values ($1, $2, 'crypto', 100)",
    )
    .bind(empty)
    .bind(full)
    .execute(&pool)
    .await
    .is_err());

    // Transferência: as duas pernas com o mesmo `transfer_id`, em reais.
    let transfer = Uuid::new_v4();
    let leg = |kind: &'static str, portfolio: Uuid, asset: Option<Uuid>| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "insert into transactions (id, user_id, portfolio_id, asset_id, asset_class, display_name, kind, trade_date, quantity, unit_price, transfer_id)
                 values (gen_random_uuid(), $1, $2, $3, 'br_reits', 'Fundo ficticio', $4, '2026-03-02', 5, 100, $5)",
            )
            .bind(full)
            .bind(portfolio)
            .bind(asset)
            .bind(kind)
            .bind(transfer)
            .execute(&pool)
            .await
        }
    };
    leg("transfer_out", full, Some(knri)).await.unwrap();
    leg("transfer_in", second, None).await.unwrap();
    assert!(
        leg("transfer_in", second, None).await.is_err(),
        "duas pernas de entrada"
    );
    assert!(sqlx::query(
        "insert into transactions (id, user_id, asset_class, display_name, kind, trade_date, quantity)
         values (gen_random_uuid(), $1, 'br_reits', 'Fundo ficticio', 'transfer_in', '2026-03-02', 5)",
    )
    .bind(full)
    .execute(&pool)
    .await
    .is_err());

    // Corretora da B3 ligada a uma carteira, uma vez por pessoa.
    exec(
        &pool,
        "insert into portfolio_b3_institutions (user_id, institution, portfolio_id) values ($1, 'CORRETORA FICTICIA', $1)",
        full,
    )
    .await;
    assert!(sqlx::query(
        "insert into portfolio_b3_institutions (user_id, institution, portfolio_id) values ($1, 'CORRETORA FICTICIA', $2)",
    )
    .bind(full)
    .bind(second)
    .execute(&pool)
    .await
    .is_err());

    // Quem sai leva tudo junto.
    sqlx::query("delete from users where id = $1")
        .bind(full)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        count(
            &pool,
            &format!("select count(*) from portfolios where user_id = '{full}'")
        )
        .await,
        0
    );
    drop(container);
}

/// O `ensure_user` cria a carteira 1 e o titular mesmo sem o gatilho de
/// `users`, e não duplica nada quando eles já existem.
#[tokio::test]
async fn ensure_user_creates_the_first_portfolio() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let id = db
        .store
        .ensure_user("carteira-nova@prumo.test")
        .await
        .unwrap();
    assert_eq!(
        db.store
            .ensure_user("carteira-nova@prumo.test")
            .await
            .unwrap(),
        id
    );
    let portfolios = db.store.portfolios(id).await.unwrap();
    assert_eq!(portfolios.len(), 1);
    assert_eq!(portfolios[0].id.as_uuid(), id);
    assert_eq!(portfolios[0].name, "Minha carteira");

    sqlx::query("alter table users disable trigger users_first_portfolio")
        .execute(&pool)
        .await
        .unwrap();
    let id = db
        .store
        .ensure_user("sem-gatilho@prumo.test")
        .await
        .unwrap();
    let portfolios = db.store.portfolios(id).await.unwrap();
    assert_eq!(portfolios.len(), 1);
    assert_eq!(portfolios[0].taxpayer_id, Some(id));
    assert_eq!(
        count(
            &pool,
            &format!("select count(*) from taxpayers where id = '{id}' and is_self")
        )
        .await,
        1
    );
}

#[tokio::test]
async fn prefix_points_to_a_portfolio_of_the_person() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = common::app(
        &db.store,
        "prefixo@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let user = db.store.ensure_user("prefixo@prumo.test").await.unwrap();
    let created = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "fixed_income", "display_name": "CDB ficticio", "amount": 1000, "score_override": 5 }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);

    // GET /portfolios: só a carteira 1.
    let list = get(&app.router, "/api/v1/portfolios").await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(
        list.body,
        json!({ "portfolios": [{
            "id": user, "name": "Minha carteira", "position": 1, "first": true,
            "taxpayer_id": user, "archived": false
        }], "can_create": true })
    );

    // Sem prefixo, com o prefixo da carteira 1 e com "Todas": a mesma carteira.
    let plain = get(&app.router, "/api/v1/portfolio").await;
    assert_eq!(plain.status, StatusCode::OK);
    for prefix in [user.to_string(), "all".to_owned()] {
        let scoped = get(
            &app.router,
            &format!("/api/v1/portfolios/{prefix}/portfolio"),
        )
        .await;
        assert_eq!(scoped.status, StatusCode::OK, "{prefix}: {}", scoped.text);
        assert_eq!(scoped.body["assets"], plain.body["assets"], "{prefix}");
    }
    // A query continua depois do prefixo.
    let txs = get(
        &app.router,
        &format!("/api/v1/portfolios/{user}/transactions?from=2000-01-01"),
    )
    .await;
    assert_eq!(txs.status, StatusCode::OK, "{}", txs.text);
    assert_eq!(
        txs.body,
        get(&app.router, "/api/v1/transactions?from=2000-01-01")
            .await
            .body
    );

    // Escrita na carteira pelo prefixo vale; em "Todas", 422.
    let goals = json!({ "targets": { "fixed_income": 100 } });
    let own = put(
        &app.router,
        &format!("/api/v1/portfolios/{user}/goals"),
        goals.clone(),
    )
    .await;
    assert_eq!(own.status, StatusCode::OK, "{}", own.text);
    let all = put(&app.router, "/api/v1/portfolios/all/goals", goals).await;
    assert_eq!(all.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", all.text);
    assert_eq!(all.body["code"], "portfolio_required");
    for (method, uri) in [
        (
            axum::http::Method::POST,
            "/api/v1/portfolios/all/transactions",
        ),
        (axum::http::Method::POST, "/api/v1/portfolios/all/plans"),
        (
            axum::http::Method::GET,
            "/api/v1/portfolios/all/income/entitlement",
        ),
        (
            axum::http::Method::GET,
            "/api/v1/portfolios/all/settings/allocation",
        ),
    ] {
        let reply = call(&app.router, method, uri, Some(json!({}))).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
        assert_eq!(reply.body["code"], "portfolio_required", "{uri}");
    }

    // Carteira que não existe, de outra pessoa ou id que não é carteira: 404.
    let other = common::app(
        &db.store,
        "prefixo-outra@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let stranger = db
        .store
        .ensure_user("prefixo-outra@prumo.test")
        .await
        .unwrap();
    for uri in [
        format!("/api/v1/portfolios/{stranger}/portfolio"),
        format!("/api/v1/portfolios/{}/portfolio", Uuid::new_v4()),
        "/api/v1/portfolios/abc/portfolio".to_owned(),
        "/api/v1/portfolios/ALL/portfolio".to_owned(),
    ] {
        let reply = get(&app.router, &uri).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(reply.body["code"], "not_found", "{uri}");
    }
    let theirs = put(
        &app.router,
        &format!("/api/v1/portfolios/{stranger}/goals"),
        json!({ "targets": {} }),
    )
    .await;
    assert_eq!(theirs.status, StatusCode::NOT_FOUND);
    assert_eq!(
        get(
            &other.router,
            &format!("/api/v1/portfolios/{stranger}/portfolio")
        )
        .await
        .status,
        StatusCode::OK
    );

    // Rota da pessoa não aceita prefixo; rota que não existe continua 404.
    for uri in [
        format!("/api/v1/portfolios/{user}/me"),
        "/api/v1/portfolios/all/alerts".to_owned(),
        format!("/api/v1/portfolios/{user}/portfolios"),
        "/api/v1/portfolios/all/icons/KNRI11".to_owned(),
        "/api/v1/portfolios/all/nao-existe".to_owned(),
        "/api/v1/portfolios/all/".to_owned(),
    ] {
        assert_eq!(
            get(&app.router, &uri).await.status,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
    // A API continua `no-store` com prefixo.
    let headers = get(&app.router, "/api/v1/portfolios/all/portfolio")
        .await
        .headers;
    assert_eq!(headers["cache-control"], "no-store");
}

/// Rotas de prova com os extratores, atrás do mesmo prefixo da API.
fn probes(state: AppState) -> Router {
    async fn read(scope: Scope) -> Json<Value> {
        Json(json!({ "ids": scope.ids(), "all": scope.is_all() }))
    }
    async fn write(portfolio: WritablePortfolio) -> Json<Value> {
        Json(json!({ "id": portfolio.0 }))
    }
    scoped(
        Router::new()
            .route("/api/v1/portfolio", routing::get(read))
            // `POST /objectives` é aceito em "Todas" pelo guarda: o 422 aqui
            // é do extrator.
            .route("/api/v1/objectives", routing::post(write))
            .route("/api/v1/transactions", routing::post(write)),
        state,
    )
}

#[tokio::test]
async fn extractors_resolve_the_scope() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = common::app(
        &db.store,
        "extratores@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let user = db.store.ensure_user("extratores@prumo.test").await.unwrap();
    let second = create_portfolio(&app.router, "Reserva").await;
    let router = probes(app.state.clone());

    let plain = get(&router, "/api/v1/portfolio").await;
    assert_eq!(plain.body, json!({ "ids": [user], "all": false }));
    let one = get(&router, &format!("/api/v1/portfolios/{second}/portfolio")).await;
    assert_eq!(one.body, json!({ "ids": [second], "all": false }));
    let all = get(&router, "/api/v1/portfolios/all/portfolio").await;
    assert_eq!(all.body, json!({ "ids": [user, second], "all": true }));

    let write = post(
        &router,
        &format!("/api/v1/portfolios/{second}/objectives"),
        json!({}),
    )
    .await;
    assert_eq!(write.body, json!({ "id": second }));
    let write = post(&router, "/api/v1/objectives", json!({})).await;
    assert_eq!(write.body, json!({ "id": user }));
    for uri in [
        "/api/v1/portfolios/all/objectives",
        "/api/v1/portfolios/all/transactions",
    ] {
        let refused = post(&router, uri, json!({})).await;
        assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
        assert_eq!(refused.body["code"], "portfolio_required", "{uri}");
    }

    // Carteira arquivada sai de "Todas", mas continua alcançável pelo id.
    let pool = PgPool::connect(&db.url).await.unwrap();
    sqlx::query("update portfolios set archived_at = now() where id = $1")
        .bind(second)
        .execute(&pool)
        .await
        .unwrap();
    let all = get(&router, "/api/v1/portfolios/all/portfolio").await;
    assert_eq!(all.body, json!({ "ids": [user], "all": true }));
    assert_eq!(
        get(&router, &format!("/api/v1/portfolios/{second}/portfolio"))
            .await
            .body,
        json!({ "ids": [second], "all": false })
    );
    let listed = get(&app.router, "/api/v1/portfolios").await;
    assert_eq!(listed.body["portfolios"][1]["archived"], true);
    assert_eq!(listed.body["portfolios"][1]["first"], false);
}

/// A contração sobre um banco que viveu a 0045: dado gravado pelo código de
/// antes (sem as colunas novas, preenchido pelos gatilhos) e uma foto sem o
/// custo da compra. Depois da 0046, as chaves são por carteira e por titular,
/// linha sem carteira falha, `users.cash_since` saiu, a foto nula foi
/// marcada para refazer e a pessoa nova continua nascendo com carteira.
#[tokio::test]
async fn migration_0046_keys_rows_by_portfolio_and_taxpayer() {
    let container = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("postgres no docker");
    let port = container.get_host_port_ipv4(5432).await.unwrap();
    let host = container.get_host().await.unwrap();
    let pool = PgPool::connect(&format!(
        "postgres://postgres:postgres@{host}:{port}/postgres"
    ))
    .await
    .unwrap();
    let migrator = sqlx::migrate!("./migrations");
    migrator.run_to(44, &pool).await.unwrap();
    let user = Uuid::new_v4();
    sqlx::query("insert into users (id, email) values ($1, 'contracao@prumo.test')")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    seed_before_0045(&pool, user).await;
    migrator.run_to(45, &pool).await.unwrap();
    // Gravado pelo código da 0045 (o pod do canário anterior).
    exec(
        &pool,
        "insert into portfolio_snapshots (user_id, date, market_value, net_flow, quota_value, quotas, taken_at)
         values ($1, '2026-01-06', 1000, 0, 1, 1000, now())",
        user,
    )
    .await;
    sqlx::query("delete from performance_rebuilds")
        .execute(&pool)
        .await
        .unwrap();

    migrator.run(&pool).await.unwrap();

    // A foto sem custo da compra virou zero e a série ficou marcada desde ela.
    assert_eq!(
        count(
            &pool,
            "select count(*) from portfolio_snapshots where purchase_cost is null"
        )
        .await,
        0
    );
    let marks: Vec<(Uuid, Date)> =
        sqlx::query_as("select portfolio_id, dirty_since from performance_rebuilds")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(marks, vec![(user, date!(2026 - 01 - 05))]);
    assert!(
        sqlx::query("update portfolio_snapshots set purchase_cost = null")
            .execute(&pool)
            .await
            .is_err()
    );

    // Linha sem carteira (ou sem titular, ou sem escopo) não cai mais na 1.
    for sql in [
        "insert into contributions (id, user_id, amount) values (gen_random_uuid(), $1, 10)",
        "insert into goals (user_id, asset_class, target_bp) values ($1, 'crypto', 100)",
        "insert into tax_withholding_informed (user_id, year, month, amount) values ($1, 2026, 1, 1)",
        "insert into alert_seen (user_id, kind, key) values ($1, 'class_drift', 'crypto')",
    ] {
        assert!(
            sqlx::query(sql).bind(user).execute(&pool).await.is_err(),
            "{sql}"
        );
    }
    // Objetivo sem carteira é o de "Todas".
    exec(
        &pool,
        "insert into objectives (id, user_id, kind, target) values (gen_random_uuid(), $1, 'net_worth', 9)",
        user,
    )
    .await;
    assert_eq!(
        count(
            &pool,
            "select count(*) from objectives where portfolio_id is null"
        )
        .await,
        1
    );

    // Segunda carteira e segundo titular da mesma pessoa gravam o que a
    // primeira já tem: as chaves por pessoa saíram.
    let (second, other) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("insert into taxpayers (id, user_id, name) values ($1, $2, 'Filha')")
        .bind(other)
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into portfolios (id, user_id, name, position, taxpayer_id, cash_since)
         values ($1, $2, 'Reserva', 2, $3, '2026-01-01')",
    )
    .bind(second)
    .bind(user)
    .bind(other)
    .execute(&pool)
    .await
    .unwrap();
    for sql in [
        "insert into goals (user_id, portfolio_id, asset_class, target_bp) values ($1, $2, 'br_reits', 10000)",
        "insert into allocation_settings (user_id, portfolio_id, max_asset_bp) values ($1, $2, 1500)",
        "insert into health_rules (user_id, portfolio_id, rule, enabled) values ($1, $2, 'max_asset', true)",
        "insert into income_events (id, user_id, portfolio_id, display_name, kind, pay_date, amount_per_unit, quantity, gross, net, source, external_ref)
         values (gen_random_uuid(), $1, $2, 'Fundo ficticio', 'reit_income', '2026-02-13', 1, 10, 10, 10, 'b3_import', 'b3:linha-1')",
    ] {
        sqlx::query(sql)
            .bind(user)
            .bind(second)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    for sql in [
        "insert into tax_carryforward (user_id, taxpayer_id, year) values ($1, $2, 2025)",
        "insert into tax_darf_payments (user_id, taxpayer_id, year, month, code, amount) values ($1, $2, 2025, 3, '6015', 1)",
        "insert into tax_withholding_informed (user_id, taxpayer_id, year, month, amount) values ($1, $2, 2025, 3, 1)",
    ] {
        sqlx::query(sql)
            .bind(user)
            .bind(other)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    // A chave nova continua valendo dentro da carteira.
    assert!(sqlx::query(
        "insert into goals (user_id, portfolio_id, asset_class, target_bp) values ($1, $1, 'br_reits', 1)"
    )
    .bind(user)
    .execute(&pool)
    .await
    .is_err());

    // O caixa é só da carteira; a pessoa nova ganha carteira com caixa de hoje.
    assert!(sqlx::query("select cash_since from users")
        .execute(&pool)
        .await
        .is_err());
    let newcomer = Uuid::new_v4();
    sqlx::query("insert into users (id, email) values ($1, 'contracao-nova@prumo.test')")
        .bind(newcomer)
        .execute(&pool)
        .await
        .unwrap();
    let (since, today): (Date, Date) = sqlx::query_as(
        "select cash_since, (now() at time zone 'America/Sao_Paulo')::date from portfolios where id = $1",
    )
    .bind(newcomer)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(since, today);
    drop(container);
}

/// A foto grava o custo da compra, e o banco não aceita foto sem ele.
#[tokio::test]
async fn snapshots_keep_the_purchase_cost() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let user = db.store.ensure_user("custo@prumo.test").await.unwrap();
    let day = |date: Date, cost: Decimal| Snapshot {
        date,
        market_value: dec!(1000),
        net_flow: Decimal::ZERO,
        income: Decimal::ZERO,
        purchase_cost: cost,
        quota: prumo::domain::performance::Quota {
            quotas: dec!(1000),
            value: Decimal::ONE,
        },
        positions: Vec::new(),
        taken_at: OffsetDateTime::now_utc(),
    };
    let (d1, d2, d3) = (
        date!(2026 - 01 - 05),
        date!(2026 - 01 - 06),
        date!(2026 - 01 - 07),
    );
    db.store
        .replace_snapshots(
            PortfolioId(user),
            None,
            d1,
            &[day(d1, dec!(-1.5)), day(d2, dec!(9)), day(d3, dec!(0))],
        )
        .await
        .unwrap();
    let costs: Vec<(Date, Decimal)> = sqlx::query_as(
        "select date, purchase_cost from portfolio_snapshots where portfolio_id = $1 order by date",
    )
    .bind(user)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(costs, vec![(d1, dec!(-1.5)), (d2, dec!(9)), (d3, dec!(0))]);
    let read = db
        .store
        .snapshot_before(PortfolioId(user), d3)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(read.purchase_cost, dec!(9));
    assert!(sqlx::query(
        "update portfolio_snapshots set purchase_cost = null where portfolio_id = $1"
    )
    .bind(user)
    .execute(&pool)
    .await
    .is_err());
}
