//! A distância da meta ao longo do tempo contra um Postgres de verdade: a rota
//! `/history/allocation` com fotos fictícias gravadas no banco, o histórico das
//! metas que `PUT /goals` e o `Store` gravam, e a migração 0038 sobre um banco
//! que já tinha metas. Carteira fictícia.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::*;
use prumo::domain::allocation::Targets;
use prumo::domain::asset_class::AssetClass;
use prumo::domain::performance::{Position, Quota};
use prumo::domain::portfolio::PortfolioId;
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

fn targets(list: &[(AssetClass, u32)]) -> Targets {
    let mut t = Targets::default();
    for (class, bp) in list {
        t.set(*class, *bp);
    }
    t
}

fn quoted(asset_id: Uuid, quantity: Decimal, price: Decimal) -> Position {
    Position {
        asset_id,
        by_value: false,
        quantity,
        unit_price: Some(price),
    }
}

fn valued(asset_id: Uuid, value: Decimal) -> Position {
    Position {
        asset_id,
        by_value: true,
        quantity: value,
        unit_price: None,
    }
}

/// Uma foto com as posições dadas; os demais campos não importam à rota.
fn snapshot(date: Date, positions: Vec<Position>) -> Snapshot {
    let market_value: Decimal = positions.iter().map(Position::value).sum();
    Snapshot {
        date,
        market_value,
        net_flow: Decimal::ZERO,
        income: Decimal::ZERO,
        purchase_cost: Decimal::ZERO,
        quota: Quota {
            quotas: market_value,
            value: Decimal::ONE,
        },
        positions,
        taken_at: OffsetDateTime::now_utc(),
    }
}

fn id_of(reply: &Reply) -> Uuid {
    reply.body["id"].as_str().unwrap().parse().unwrap()
}

fn class<'a>(point: &'a Value, name: &str) -> Option<&'a Value> {
    point["classes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["asset_class"] == name)
}

#[tokio::test]
async fn the_allocation_history_end_to_end() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let email = "alocacao@exemplo.com";
    let app = app(&db.store, email, FakeQuotes::with_market(), &dir.path());

    // Sem foto nem meta: a rota responde vazia, não falha.
    let empty = get(&app.router, "/api/v1/history/allocation?period=all").await;
    assert_eq!(empty.status, StatusCode::OK, "{}", empty.text);
    assert_eq!(empty.body["points"], json!([]));
    assert_eq!(empty.body["assets"], json!([]));
    assert_eq!(empty.body["targets_recorded_from"], Value::Null);
    assert_eq!(empty.body["step"], "month");

    let mut ids = Vec::new();
    for body in [
        json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 0 }),
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 0 }),
        json!({ "asset_class": "fixed_income", "display_name": "CDB ficticio", "amount": 100 }),
    ] {
        let created = post(&app.router, "/api/v1/assets", body).await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
        ids.push(id_of(&created));
    }
    let (wege, knri, cdb) = (ids[0], ids[1], ids[2]);
    let removed = Uuid::new_v4();
    let user = db.store.ensure_user(email).await.unwrap();

    // As metas mudam duas vezes; duas mudanças no mesmo dia ficam com a última,
    // e gravar o mesmo conjunto de novo não cria versão.
    let first = targets(&[
        (AssetClass::BrStocks, 5000),
        (AssetClass::BrReits, 4000),
        (AssetClass::FixedIncome, 1000),
    ]);
    let draft = targets(&[
        (AssetClass::BrStocks, 3000),
        (AssetClass::BrReits, 2000),
        (AssetClass::FixedIncome, 5000),
    ]);
    let last = targets(&[
        (AssetClass::BrStocks, 2500),
        (AssetClass::BrReits, 2500),
        (AssetClass::FixedIncome, 5000),
    ]);
    db.store
        .set_goals(
            user,
            prumo::domain::portfolio::PortfolioId::first_of(user),
            first,
            date!(2026 - 08 - 20),
            None,
        )
        .await
        .unwrap();
    db.store
        .set_goals(
            user,
            prumo::domain::portfolio::PortfolioId::first_of(user),
            first,
            date!(2026 - 08 - 25),
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        db.store
            .goal_versions(PortfolioId(user))
            .await
            .unwrap()
            .len(),
        1
    );
    db.store
        .set_goals(
            user,
            prumo::domain::portfolio::PortfolioId::first_of(user),
            draft,
            date!(2026 - 10 - 05),
            None,
        )
        .await
        .unwrap();
    db.store
        .set_goals(
            user,
            prumo::domain::portfolio::PortfolioId::first_of(user),
            last,
            date!(2026 - 10 - 05),
            None,
        )
        .await
        .unwrap();
    let versions = db.store.goal_versions(PortfolioId(user)).await.unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(
        (versions[0].from, versions[0].targets),
        (date!(2026 - 08 - 20), first)
    );
    assert_eq!(
        (versions[1].from, versions[1].targets),
        (date!(2026 - 10 - 05), last)
    );
    // A meta de agora segue em `goals`.
    assert_eq!(db.store.goals(PortfolioId(user)).await.unwrap(), last);

    // Fotos: julho (antes do primeiro registro), dois dias de agosto (vale o
    // último), setembro, nada em outubro (lacuna), dois de novembro, e uma foto
    // de 2001 que o período de 12 meses deixa de fora.
    let days = vec![
        snapshot(date!(2001 - 01 - 31), vec![valued(cdb, dec!(100))]),
        snapshot(
            date!(2026 - 07 - 31),
            vec![quoted(wege, dec!(10), dec!(30)), valued(cdb, dec!(100))],
        ),
        snapshot(
            date!(2026 - 08 - 15),
            vec![quoted(wege, dec!(10), dec!(10))],
        ),
        snapshot(
            date!(2026 - 08 - 31),
            vec![
                quoted(wege, dec!(10), dec!(40)),
                quoted(knri, dec!(5), dec!(100)),
                valued(cdb, dec!(100)),
            ],
        ),
        snapshot(
            date!(2026 - 09 - 30),
            vec![
                quoted(wege, dec!(10), dec!(50)),
                quoted(knri, dec!(5), dec!(100)),
                valued(cdb, dec!(1000)),
            ],
        ),
        snapshot(
            date!(2026 - 11 - 12),
            vec![quoted(wege, dec!(1), dec!(1)), valued(cdb, dec!(1))],
        ),
        snapshot(
            date!(2026 - 11 - 25),
            vec![
                quoted(wege, dec!(10), dec!(50)),
                quoted(knri, dec!(5), dec!(100)),
                valued(cdb, dec!(1000)),
                // Um ativo que já saiu do cadastro: sem classe, fica fora da conta.
                valued(removed, dec!(5000)),
            ],
        ),
    ];
    db.store
        .replace_snapshots(PortfolioId(user), None, date!(2001 - 01 - 01), &days)
        .await
        .unwrap();

    let all = get(
        &app.router,
        "/api/v1/history/allocation?period=all&step=month",
    )
    .await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    assert_eq!(all.body["period"], "all");
    assert_eq!(all.body["targets_recorded_from"], "2026-08-20");
    let points = all.body["points"].as_array().unwrap();
    let dates: Vec<&str> = points.iter().map(|p| p["date"].as_str().unwrap()).collect();
    // Um ponto por mês com foto, no último dia gravado; outubro não existe.
    assert_eq!(
        dates,
        vec![
            "2001-01-31",
            "2026-07-31",
            "2026-08-31",
            "2026-09-30",
            "2026-11-25"
        ]
    );

    // Julho: antes do primeiro registro, a meta de agora (25% em ações).
    let july = &points[1];
    let stocks = class(july, "br_stocks").unwrap();
    assert_eq!(stocks["percent"], 75.0);
    assert_eq!(stocks["target_percent"], 25.0);
    // Agosto: a primeira versão (50/40/10); 400 + 500 + 100 = 1.000.
    let august = &points[2];
    assert_eq!(class(august, "br_stocks").unwrap()["percent"], 40.0);
    assert_eq!(class(august, "br_stocks").unwrap()["target_percent"], 50.0);
    assert_eq!(class(august, "br_reits").unwrap()["percent"], 50.0);
    assert_eq!(class(august, "br_reits").unwrap()["target_percent"], 40.0);
    assert_eq!(class(august, "fixed_income").unwrap()["percent"], 10.0);
    // Setembro ainda vale a primeira versão.
    let september = &points[3];
    assert_eq!(class(september, "br_stocks").unwrap()["percent"], 25.0);
    assert_eq!(
        class(september, "br_stocks").unwrap()["target_percent"],
        50.0
    );
    assert_eq!(class(september, "fixed_income").unwrap()["percent"], 50.0);
    // Novembro: a segunda versão (a última do dia de 05/10); o ativo removido
    // não entra na conta.
    let november = &points[4];
    assert_eq!(class(november, "br_stocks").unwrap()["percent"], 25.0);
    assert_eq!(
        class(november, "br_stocks").unwrap()["target_percent"],
        25.0
    );
    assert_eq!(
        class(november, "fixed_income").unwrap()["target_percent"],
        50.0
    );
    // Classe sem meta e sem valor não aparece.
    assert!(class(november, "crypto").is_none());
    let share: Vec<(&str, f64)> = november["assets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["asset_id"].as_str().unwrap(),
                a["percent"].as_f64().unwrap(),
            )
        })
        .collect();
    assert_eq!(share.len(), 3);
    assert_eq!(share[0], (cdb.to_string().as_str(), 50.0));
    // O cadastro dos ativos que aparecem, com a classe de hoje.
    let catalog = all.body["assets"].as_array().unwrap();
    assert_eq!(catalog.len(), 3);
    let wege_row = catalog
        .iter()
        .find(|a| a["asset_id"] == wege.to_string())
        .unwrap();
    assert_eq!(wege_row["symbol"], "WEGE3");
    assert_eq!(wege_row["asset_class"], "br_stocks");
    let cdb_row = catalog
        .iter()
        .find(|a| a["asset_id"] == cdb.to_string())
        .unwrap();
    assert_eq!(cdb_row["symbol"], Value::Null);
    assert_eq!(cdb_row["name"], "CDB ficticio");

    // O período de 12 meses deixa de fora a foto de 2001; sem `period` vale o mesmo.
    let year = get(&app.router, "/api/v1/history/allocation").await;
    assert_eq!(year.body["period"], "12m");
    assert!(year.body["points"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p["date"] != "2001-01-31"));

    // `PUT /goals` grava a versão (só se mudou), com o dia de hoje.
    let same = put(
        &app.router,
        "/api/v1/goals",
        json!({ "targets": { "br_stocks": 25, "br_reits": 25, "fixed_income": 50 } }),
    )
    .await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.text);
    assert_eq!(
        db.store
            .goal_versions(PortfolioId(user))
            .await
            .unwrap()
            .len(),
        2
    );
    let changed = put(
        &app.router,
        "/api/v1/goals",
        json!({ "targets": { "br_stocks": 40, "br_reits": 10, "fixed_income": 50 } }),
    )
    .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    let versions = db.store.goal_versions(PortfolioId(user)).await.unwrap();
    assert_eq!(versions.len(), 3);
    assert_eq!(
        versions[2].targets.get(AssetClass::BrStocks),
        4000,
        "a versão nova guarda as sete classes"
    );
    assert_eq!(versions[2].targets.sum(), 10_000);

    // Validação e isolamento entre pessoas.
    let bad_period = get(&app.router, "/api/v1/history/allocation?period=7d").await;
    assert_eq!(bad_period.status, StatusCode::UNPROCESSABLE_ENTITY);
    let bad_step = get(&app.router, "/api/v1/history/allocation?step=week").await;
    assert_eq!(bad_step.status, StatusCode::UNPROCESSABLE_ENTITY);
    let other = common::app(
        &db.store,
        "outra-alocacao@exemplo.com",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let theirs = get(&other.router, "/api/v1/history/allocation?period=all").await;
    assert_eq!(theirs.body["points"], json!([]));
    assert_eq!(theirs.body["targets_recorded_from"], Value::Null);
}

/// Produção já tem metas salvas antes da 0038: monta o banco até a 0037, grava
/// as metas de uma pessoa (e de outra, sem nenhuma), aplica a 0038 por cima e
/// confere que `goals` não mudou, que a primeira versão é a meta de hoje, valendo
/// desde o dia do deploy em Brasília, e que a pessoa sem meta fica sem versão.
#[tokio::test]
async fn migration_0038_seeds_the_first_version_with_the_current_goals() {
    let container = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("postgres no docker");
    let port = container.get_host_port_ipv4(5432).await.unwrap();
    let host = container.get_host().await.unwrap();
    let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");
    let pool = PgPool::connect(&url).await.unwrap();
    let migrator = sqlx::migrate!("./migrations");
    migrator.run_to(37, &pool).await.unwrap();

    let with_goals = Uuid::new_v4();
    let without = Uuid::new_v4();
    for (id, email) in [
        (with_goals, "migra-metas@prumo.test"),
        (without, "migra-sem-metas@prumo.test"),
    ] {
        sqlx::query("insert into users (id, email) values ($1, $2)")
            .bind(id)
            .bind(email)
            .execute(&pool)
            .await
            .unwrap();
    }
    for (class, bp) in [
        ("br_stocks", 3000),
        ("br_reits", 1000),
        ("intl_stocks", 2000),
        ("us_reits", 0),
        ("crypto", 500),
        ("fixed_income", 3500),
        ("intl_fixed_income", 0),
    ] {
        sqlx::query("insert into goals (user_id, asset_class, target_bp) values ($1, $2, $3)")
            .bind(with_goals)
            .bind(class)
            .bind(bp)
            .execute(&pool)
            .await
            .unwrap();
    }
    // Antes da 0038 a tabela não existe.
    assert!(sqlx::query("select 1 from goal_history")
        .execute(&pool)
        .await
        .is_err());

    let before = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());
    migrator.run(&pool).await.unwrap();
    let after = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());

    let seeded: Vec<(Uuid, Date, String, i32)> = sqlx::query_as(
        "select user_id, effective_on, asset_class, target_bp from goal_history
          order by asset_class",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(seeded.len(), 7);
    assert!(seeded
        .iter()
        .all(|(user, on, _, _)| { *user == with_goals && (*on == before || *on == after) }));
    let kept: Vec<(String, i32)> = sqlx::query_as(
        "select asset_class, target_bp from goals where user_id = $1 order by asset_class",
    )
    .bind(with_goals)
    .fetch_all(&pool)
    .await
    .unwrap();
    let from_history: Vec<(String, i32)> = seeded
        .iter()
        .map(|(_, _, class, bp)| (class.clone(), *bp))
        .collect();
    assert_eq!(
        from_history, kept,
        "a versão inicial é a meta de hoje, inteira"
    );
    assert_eq!(kept.len(), 7);

    // A pessoa que apaga a conta leva o histórico junto (cascata).
    sqlx::query("delete from users where id = $1")
        .bind(with_goals)
        .execute(&pool)
        .await
        .unwrap();
    let (left,): (i64,) = sqlx::query_as("select count(*) from goal_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}
