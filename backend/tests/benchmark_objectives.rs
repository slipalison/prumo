//! Ganhar de um índice (`docs/estrategias.md` § "Ganhar de um índice"): as
//! rotas, o placar contra a tela Desempenho, os estados de borda, a conquista
//! (só na tarefa diária, em fim de mês fechado, com o alvo daquele dia; trocar
//! o alvo apaga), a conta de empate no `POST /plans` e a
//! migração `0061` sob a versão anterior. Carteiras e índices fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::*;
use prumo::domain::performance::{advance, Position};
use prumo::domain::portfolio::PortfolioId;
use prumo::history::IndexCode;
use prumo::store::{BenchmarkFields, BenchmarkRule, BenchmarkWindow, ObjectiveOwner, Snapshot};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

fn today() -> Date {
    prumo::performance::local_date(OffsetDateTime::now_utc())
}

/// `days` fotos diárias até hoje: 100.000 no primeiro dia, `daily` por dia,
/// 2.000 todo dia 1º e 300 de provento todo dia 15.
fn days(count: i64, daily: Decimal) -> Vec<Snapshot> {
    let end = today();
    let mut out = Vec::new();
    let mut value = Decimal::ZERO;
    let mut quota = None;
    for i in 0..count {
        let date = end - Duration::days(count - 1 - i);
        let (flow, income) = match (i, date.day()) {
            (0, _) => (dec!(100000), Decimal::ZERO),
            (_, 1) => (dec!(2000), Decimal::ZERO),
            (_, 15) => (Decimal::ZERO, dec!(300)),
            _ => (Decimal::ZERO, Decimal::ZERO),
        };
        value = if i == 0 {
            flow
        } else {
            (value * (Decimal::ONE + daily) + flow - income).round_dp(2)
        };
        let next = advance(quota, value, flow - income);
        quota = Some(next);
        out.push(Snapshot {
            date,
            market_value: value,
            net_flow: flow,
            income,
            purchase_cost: Decimal::ZERO,
            quota: next,
            positions: Vec::<Position>::new(),
            taken_at: OffsetDateTime::now_utc(),
        });
    }
    out
}

/// O CDI de 0,035% ao dia, todo dia, nos últimos 900 dias (o mesmo banco
/// serve a todos os casos).
async fn cdi(db: &Database) {
    let end = today();
    let values: Vec<(Date, Decimal)> = (0..900)
        .map(|i| (end - Duration::days(899 - i), dec!(0.035)))
        .collect();
    db.store
        .upsert_index(IndexCode::Cdi, &values)
        .await
        .unwrap();
}

/// Uma pessoa com a série dada na carteira 1.
async fn person(
    db: &Database,
    dir: &tempfile_dir::Dir,
    email: &str,
    series: &[Snapshot],
) -> (TestApp, Uuid) {
    let user = db.store.ensure_user(email).await.unwrap();
    if let Some(first) = series.first() {
        db.store
            .replace_snapshots(PortfolioId::first_of(user), None, first.date, series)
            .await
            .unwrap();
    }
    (
        app(&db.store, email, FakeQuotes::with_market(), &dir.path()),
        user,
    )
}

fn window<'a>(objective: &'a Value, key: &str) -> &'a Value {
    find(&objective["windows"], "window", key)
}

/// "Informa, não recomenda": as respostas não empurram escolha.
fn informs_only(text: &str) {
    let lower = text.to_lowercase();
    for banned in ["compre", "recomendado", "melhores", "garantido", "deveria"] {
        assert!(!lower.contains(banned), "{banned} em {text}");
    }
}

#[tokio::test]
async fn benchmark_objectives() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    cdi(&db).await;

    routes_and_validation(&db, &dir).await;
    the_score_is_the_performance_card(&db, &dir).await;
    edge_states(&db, &dir).await;
    the_daily_job_records_the_conquest(&db, &dir).await;
    plans_carry_the_break_even(&db, &dir).await;
    the_previous_version_runs_on_the_new_database(&db, &dir).await;
}

async fn routes_and_validation(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, _) = person(db, dir, "indice-rotas@prumo.test", &[]).await;
    let created = post(
        &app.router,
        "/api/v1/benchmark-objectives",
        json!({ "index_code": "cdi", "rule": "percent_of", "value": 110, "main_window": "12m" }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let id = created.body["id"].as_str().unwrap().to_owned();
    assert_eq!(created.body["status"], "active");
    assert_eq!(created.body["value"], 110.0);
    // Sem série: nenhuma janela tem placar, e a resposta diz por quê.
    assert!(created.body["windows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|w| w["state"] == "no_series"));

    for (body, why) in [
        (
            json!({ "index_code": "ipca", "rule": "percent_of", "value": 100, "main_window": "12m" }),
            "percent_of so no CDI",
        ),
        (
            json!({ "index_code": "cdi", "rule": "spread", "value": 60, "main_window": "12m" }),
            "spread acima de 50",
        ),
        (
            json!({ "index_code": "cdi", "rule": "percent_of", "value": 0, "main_window": "12m" }),
            "zero por cento",
        ),
        (
            json!({ "index_code": "btc_brl", "rule": "spread", "value": 0, "main_window": "12m" }),
            "indice fora da lista",
        ),
        (
            json!({ "index_code": "cdi", "rule": "spread", "value": 2, "main_window": "7m" }),
            "janela",
        ),
    ] {
        let refused = post(&app.router, "/api/v1/benchmark-objectives", body).await;
        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{why}: {}",
            refused.text
        );
    }

    let changed = patch(
        &app.router,
        &format!("/api/v1/benchmark-objectives/{id}"),
        json!({ "main_window": "36m", "value": 105 }),
    )
    .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    assert_eq!(changed.body["main_window"], "36m");
    assert_eq!(changed.body["value"], 105.0);
    // Trocar para IPCA mantendo `percent_of` não fecha.
    let mixed = patch(
        &app.router,
        &format!("/api/v1/benchmark-objectives/{id}"),
        json!({ "index_code": "ipca" }),
    )
    .await;
    assert_eq!(
        mixed.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        mixed.text
    );

    // O de "Todas" não aparece na carteira, e o da carteira não aparece em "Todas".
    let all = post(
        &app.router,
        "/api/v1/portfolios/all/benchmark-objectives",
        json!({ "index_code": "ipca", "rule": "spread", "value": 6, "main_window": "since_start" }),
    )
    .await;
    assert_eq!(all.status, StatusCode::CREATED, "{}", all.text);
    let mine = get(&app.router, "/api/v1/benchmark-objectives").await;
    assert_eq!(mine.status, StatusCode::OK, "{}", mine.text);
    assert_eq!(mine.body["objectives"].as_array().unwrap().len(), 1);
    assert_eq!(mine.body["indexes"].as_array().unwrap().len(), 5);
    assert_eq!(
        find(&mine.body["indexes"], "code", "cdi")["until"],
        today().to_string()
    );
    let together = get(&app.router, "/api/v1/portfolios/all/benchmark-objectives").await;
    assert_eq!(together.body["objectives"][0]["index_code"], "ipca");

    let removed = delete(&app.router, &format!("/api/v1/benchmark-objectives/{id}")).await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    let again = delete(&app.router, &format!("/api/v1/benchmark-objectives/{id}")).await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
    let gone = get(&app.router, &format!("/api/v1/benchmark-objectives/{id}")).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
}

async fn the_score_is_the_performance_card(db: &Database, dir: &tempfile_dir::Dir) {
    // A carteira rende 0,04% ao dia contra 0,035% do CDI: acima.
    let (app, _) = person(
        db,
        dir,
        "indice-placar@prumo.test",
        &days(800, dec!(0.0004)),
    )
    .await;
    let created = post(
        &app.router,
        "/api/v1/benchmark-objectives",
        json!({ "index_code": "cdi", "rule": "percent_of", "value": 100, "main_window": "12m" }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let id = created.body["id"].as_str().unwrap().to_owned();
    let performance = get(&app.router, "/api/v1/performance?period=12m").await;
    assert_eq!(performance.status, StatusCode::OK, "{}", performance.text);
    let card = &performance.body["summary"]["twelve_months"];
    let twelve = window(&created.body, "12m");
    assert_eq!(twelve["state"], "scored");
    // O excesso de 12 meses contra 100% do CDI é o "acima do CDI" da tela Desempenho.
    assert_eq!(twelve["excess_percent"], card["excess_over_cdi"]);
    assert_eq!(twelve["portfolio_return_percent"], card["return_percent"]);
    assert_eq!(twelve["target_return_percent"], card["cdi_percent"]);
    assert_eq!(twelve["percent_of_index"], card["percent_of_cdi"]);
    assert_eq!(twelve["from"], card["from"]);
    assert_eq!(twelve["verdict"], "above");
    assert!(twelve["shadow"]["difference"].as_f64().unwrap() > 0.0);
    // Acima numa janela de um ano, mas a leitura não grava: a conquista é do
    // fechamento do mês, na tarefa diária.
    assert_eq!(created.body["status"], "active", "{}", created.text);
    assert_eq!(created.body["achievement"], Value::Null);
    assert_eq!(twelve["cut_to_index"], false);
    // A folha traz a frequência histórica: quatro outros índices × três janelas.
    let sheet = get(
        &app.router,
        &format!("/api/v1/benchmark-objectives/{id}?fixed_income_rate=12"),
    )
    .await;
    assert_eq!(sheet.status, StatusCode::OK, "{}", sheet.text);
    assert_eq!(sheet.body["history"].as_array().unwrap().len(), 12);
    assert_eq!(sheet.body["break_even"]["fixed_rate_percent"], 12.0);
    assert_eq!(sheet.body["break_even"]["fixed_rate_informed"], true);
    let list = get(&app.router, "/api/v1/benchmark-objectives").await;
    assert!(list.body["objectives"][0].get("history").is_none());
    informs_only(&list.text);
    let refused = get(
        &app.router,
        &format!("/api/v1/benchmark-objectives/{id}?fixed_income_rate=120"),
    )
    .await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
}

async fn edge_states(db: &Database, dir: &tempfile_dir::Dir) {
    // Carteira nova (120 dias) e abaixo do CDI (0,03% ao dia).
    let (app, _) = person(db, dir, "indice-borda@prumo.test", &days(120, dec!(0.0003))).await;
    let cdi = post(
        &app.router,
        "/api/v1/benchmark-objectives",
        json!({ "index_code": "cdi", "rule": "spread", "value": 0, "main_window": "12m" }),
    )
    .await;
    assert_eq!(window(&cdi.body, "12m")["state"], "short");
    let since = window(&cdi.body, "since_start");
    assert_eq!(since["state"], "scored");
    assert_eq!(since["verdict"], "below");
    assert_eq!(since["excess_annual_percent"], Value::Null);
    assert!(since["shadow"]["difference"].as_f64().unwrap() < 0.0);
    assert_eq!(cdi.body["status"], "active");
    // O IPCA sem nada guardado: sem placar, e sem caminho só se o Focus faltar.
    let ipca = post(
        &app.router,
        "/api/v1/benchmark-objectives",
        json!({ "index_code": "ipca", "rule": "spread", "value": 6, "main_window": "since_start" }),
    )
    .await;
    assert_eq!(window(&ipca.body, "since_start")["state"], "no_index");
    assert_eq!(
        window(&ipca.body, "since_start")["excess_percent"],
        Value::Null
    );
    // O Ibovespa não tem caminho para os próximos 12 meses.
    let ibov = post(
        &app.router,
        "/api/v1/benchmark-objectives",
        json!({ "index_code": "ibov", "rule": "spread", "value": 0, "main_window": "12m" }),
    )
    .await;
    assert_eq!(ibov.body["break_even"]["reason"], "no_forward_path");
    assert_eq!(ibov.body["break_even"]["rest_needed_percent"], Value::Null);
}

async fn the_daily_job_records_the_conquest(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, user) = person(
        db,
        dir,
        "indice-tarefa@prumo.test",
        &days(500, dec!(0.0004)),
    )
    .await;
    let owner = ObjectiveOwner {
        user,
        portfolio: Some(PortfolioId::first_of(user)),
    };
    let scope = prumo::domain::portfolio::Scope::One(PortfolioId::first_of(user));
    let hundred = BenchmarkFields {
        index: IndexCode::Cdi,
        rule: BenchmarkRule::PercentOf,
        value: dec!(100),
        main_window: BenchmarkWindow::Months12,
    };
    let stored = db
        .store
        .insert_benchmark_objective(owner, hundred)
        .await
        .unwrap();
    assert!(stored.achievement.is_none());
    let now = OffsetDateTime::now_utc();
    let recorded = prumo::benchmark::record_achieved(&db.store, now)
        .await
        .unwrap();
    assert!(recorded >= 1);
    let after = db.store.benchmark_objectives(&scope).await.unwrap();
    let achievement = after[0].achievement.unwrap();
    assert!(achievement.portfolio_return > achievement.target_return);
    // A janela é a do último fim de mês fechado, com o alvo daquele dia.
    assert_eq!(achievement.to, prumo::benchmark::last_month_end(today()));
    assert_eq!(achievement.goal, hundred);
    // De novo: nada a gravar (a data fica a primeira).
    let again = prumo::benchmark::record_achieved_for(&db.store, owner, now + Duration::days(1))
        .await
        .unwrap();
    assert_eq!(again, 0);
    let path = format!("/api/v1/benchmark-objectives/{}", stored.id);
    let shown = get(&app.router, &path).await;
    assert_eq!(shown.body["status"], "achieved", "{}", shown.text);
    assert_eq!(shown.body["achievement"]["index_code"], "cdi");
    assert_eq!(shown.body["achievement"]["rule"], "percent_of");
    assert_eq!(shown.body["achievement"]["value"], 100.0);
    assert_eq!(shown.body["achievement"]["window"], "12m");
    // O mesmo alvo de novo não mexe na conquista.
    let same = patch(
        &app.router,
        &path,
        json!({ "value": 100, "main_window": "12m" }),
    )
    .await;
    assert_eq!(same.body["status"], "achieved", "{}", same.text);

    // E-1 (conferência): trocar para "IPCA + 15% ao ano, 60 meses" não pode
    // dizer que o alvo novo foi conquistado. A troca apaga a conquista, e a
    // tarefa diária volta a apurar (sem IPCA guardado, não grava).
    let changed = patch(
        &app.router,
        &path,
        json!({ "index_code": "ipca", "rule": "spread", "value": 15, "main_window": "60m" }),
    )
    .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    assert_eq!(changed.body["status"], "active", "{}", changed.text);
    assert_eq!(changed.body["achieved_at"], Value::Null);
    assert_eq!(changed.body["achievement"], Value::Null);
    let open = db.store.owners_with_open_benchmarks().await.unwrap();
    assert!(open.contains(&owner));
    let none = prumo::benchmark::record_achieved_for(&db.store, owner, now)
        .await
        .unwrap();
    assert_eq!(none, 0);
    // A conquista apurada para o alvo antigo não entra depois da troca.
    assert!(!db
        .store
        .achieve_benchmark_objective(stored.id, achievement)
        .await
        .unwrap());
    // Trocar só o valor também apaga; voltar ao alvo batido, a tarefa grava de novo.
    let back = patch(
        &app.router,
        &path,
        json!({ "index_code": "cdi", "rule": "percent_of", "value": 100, "main_window": "12m" }),
    )
    .await;
    assert_eq!(back.body["status"], "active", "{}", back.text);
    let regained = prumo::benchmark::record_achieved_for(&db.store, owner, now)
        .await
        .unwrap();
    assert_eq!(regained, 1);
    let higher = patch(&app.router, &path, json!({ "value": 101 })).await;
    assert_eq!(higher.body["status"], "active", "{}", higher.text);
}

async fn plans_carry_the_break_even(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, _) = person(db, dir, "indice-aporte@prumo.test", &[]).await;
    let goals = put(
        &app.router,
        "/api/v1/goals",
        json!({ "targets": { "br_reits": 50, "fixed_income": 50 } }),
    )
    .await;
    assert_eq!(goals.status, StatusCode::OK, "{}", goals.text);
    for body in [
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 100, "score_override": 8 }),
        json!({ "asset_class": "fixed_income", "display_name": "Tesouro Selic", "amount": 6000, "score_override": 5 }),
    ] {
        let created = post(&app.router, "/api/v1/assets", body).await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    }
    let objective = post(
        &app.router,
        "/api/v1/benchmark-objectives",
        json!({ "index_code": "cdi", "rule": "spread", "value": 2, "main_window": "12m" }),
    )
    .await;
    assert_eq!(objective.status, StatusCode::CREATED, "{}", objective.text);
    let plan = post(
        &app.router,
        "/api/v1/plans",
        json!({ "amount": 4000, "strategy": { "kind": "directed",
                "classes": [{ "asset_class": "fixed_income", "share": 100 }] } }),
    )
    .await;
    assert_eq!(plan.status, StatusCode::OK, "{}", plan.text);
    let effects = plan.body["benchmark_effects"].as_array().unwrap();
    assert_eq!(effects.len(), 1, "{}", plan.text);
    let effect = &effects[0];
    assert_eq!(effect["scope"], "portfolio");
    let before = &effect["break_even_before"];
    let after = &effect["break_even_after"];
    // Mais renda fixa abaixo do alvo: o resto precisa render mais.
    assert!(
        after["fixed_share_percent"].as_f64().unwrap()
            > before["fixed_share_percent"].as_f64().unwrap()
    );
    assert!(
        after["rest_needed_percent"].as_f64().unwrap()
            > before["rest_needed_percent"].as_f64().unwrap()
    );
    // O alvo dos 12 meses não muda com o aporte.
    assert_eq!(after["target_12m_percent"], before["target_12m_percent"]);
    // Sem objetivo de índice, a lista vem vazia.
    let (other, _) = person(db, dir, "indice-sem@prumo.test", &[]).await;
    put(
        &other.router,
        "/api/v1/goals",
        json!({ "targets": { "fixed_income": 100 } }),
    )
    .await;
    post(
        &other.router,
        "/api/v1/assets",
        json!({ "asset_class": "fixed_income", "display_name": "CDB", "amount": 1000, "score_override": 5 }),
    )
    .await;
    let empty = post(&other.router, "/api/v1/plans", json!({ "amount": 100 })).await;
    assert_eq!(empty.body["benchmark_effects"], json!([]), "{}", empty.text);
}

/// A versão anterior não conhece a tabela nova: as consultas dela em
/// `objectives` (copiadas como estavam) e as rotas de sempre continuam
/// valendo com objetivos de índice no banco; apagar a pessoa leva tudo junto.
async fn the_previous_version_runs_on_the_new_database(db: &Database, dir: &tempfile_dir::Dir) {
    let email = "indice-versao-anterior@prumo.test";
    let (app, user) = person(db, dir, email, &days(400, dec!(0.0004))).await;
    let income = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 1000000 }),
    )
    .await;
    assert_eq!(income.status, StatusCode::CREATED, "{}", income.text);
    let index = post(
        &app.router,
        "/api/v1/benchmark-objectives",
        json!({ "index_code": "cdi", "rule": "percent_of", "value": 100, "main_window": "12m" }),
    )
    .await;
    assert_eq!(index.status, StatusCode::CREATED, "{}", index.text);

    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    // O que a versão anterior lê em `objectives` (store/objectives.rs da main 648f0b3).
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "select id, kind from objectives
          where (portfolio_id = $1 or ($1::uuid is null and portfolio_id is null and user_id = $2))
          order by created_at, id",
    )
    .bind(Some(user))
    .bind(Option::<Uuid>::None)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, "net_worth");
    let (open,): (i64,) = sqlx::query_as(
        "select count(*) from (select distinct user_id, portfolio_id from objectives where achieved_at is null) t",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(open >= 1);
    let objectives = get(&app.router, "/api/v1/objectives").await;
    assert_eq!(objectives.status, StatusCode::OK, "{}", objectives.text);
    assert_eq!(objectives.body["objectives"].as_array().unwrap().len(), 1);
    // A migração está registrada e a tabela nova é só dela.
    let (applied,): (i64,) =
        sqlx::query_as("select count(*) from _sqlx_migrations where version = 61")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(applied, 1);
    // Apagar a pessoa apaga os objetivos de índice (on delete cascade).
    sqlx::query("delete from users where id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let (left,): (i64,) =
        sqlx::query_as("select count(*) from benchmark_objectives where user_id = $1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(left, 0);
}
