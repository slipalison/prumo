//! O questionário de ETF (`docs/questionario-etf.md`): qual questionário cada
//! ativo recebe, a migração congelada (nenhuma nota muda), a troca com
//! prévia, as perguntas padrão semeadas uma vez e as respostas automáticas de
//! idade e volume. Dado fictício.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::auto_answers::AutoAnswerService;
use prumo::domain::market::EtfSession;
use prumo::domain::questionnaire::B3EtfListing;
use prumo::etf::{EtfListSource, EtfService, InstrumentSource, ListedEtf};
use prumo::store::etf::UsInstrument;
use prumo::store::Store;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use testcontainers::runners::AsyncRunner;
use testcontainers::ImageExt;
use testcontainers_modules::postgres::Postgres;
use time::macros::date;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

fn asset<'a>(portfolio: &'a Value, symbol: &str) -> &'a Value {
    portfolio["assets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["symbol"] == symbol)
        .unwrap_or_else(|| panic!("{symbol} na carteira"))
}

fn questions(portfolio: &Value, checklist: &str) -> Vec<(Uuid, String, Option<String>)> {
    portfolio["checklists"][checklist]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| {
            (
                q["id"].as_str().unwrap().parse().unwrap(),
                q["prompt"].as_str().unwrap().to_owned(),
                q["auto_rule"].as_str().map(str::to_owned),
            )
        })
        .collect()
}

async fn create(app: &TestApp, body: Value) -> Uuid {
    let reply = post(&app.router, "/api/v1/assets", body).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    reply.body["id"].as_str().unwrap().parse().unwrap()
}

async fn portfolio(app: &TestApp) -> Value {
    let reply = get(&app.router, "/api/v1/portfolio").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    reply.body
}

/// Um banco na versão anterior (até a 0051), com a carteira de antes da
/// migração escrita direto nas tabelas.
mod before_migration {
    use super::*;

    pub struct Old {
        pub url: String,
        pub _container: testcontainers::ContainerAsync<Postgres>,
    }

    pub async fn database() -> Old {
        let container = Postgres::default()
            .with_tag("17-alpine")
            .start()
            .await
            .unwrap();
        let port = container.get_host_port_ipv4(5432).await.unwrap();
        let host = container.get_host().await.unwrap();
        let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        let mut migrator = sqlx::migrate!("./migrations");
        migrator.migrations = Cow::Owned(
            migrator
                .migrations
                .iter()
                .filter(|m| m.version < 52)
                .cloned()
                .collect(),
        );
        migrator.run(&pool).await.unwrap();
        Old {
            url,
            _container: container,
        }
    }
}

#[tokio::test]
async fn migrating_keeps_every_score() {
    let old = before_migration::database().await;
    let pool = sqlx::PgPool::connect(&old.url).await.unwrap();
    let email = "guarda@prumo.test";
    let user = Uuid::new_v4();
    sqlx::query("insert into users (id, email) values ($1, $2)")
        .bind(user)
        .bind(email)
        .execute(&pool)
        .await
        .unwrap();
    let mut q = Vec::new();
    for (i, checklist) in ["stocks", "stocks", "stocks", "real_estate", "real_estate"]
        .iter()
        .enumerate()
    {
        let id = Uuid::new_v4();
        sqlx::query(
            "insert into checklist_questions (id, user_id, checklist, position, prompt, auto_rule_reviewed)
             values ($1, $2, $3, $4, $5, true)",
        )
        .bind(id)
        .bind(user)
        .bind(checklist)
        .bind(i32::try_from(i + 1).unwrap())
        .bind(format!("Pergunta fictícia {i}?"))
        .execute(&pool)
        .await
        .unwrap();
        q.push(id);
    }
    // (classe, símbolo, nome, na B3, instrumento, nota manual, respostas)
    type Seed<'a> = (
        &'a str,
        &'a str,
        &'a str,
        bool,
        &'a str,
        Option<i16>,
        Vec<(usize, bool)>,
    );
    let assets: [Seed<'_>; 7] = [
        (
            "br_stocks",
            "FICT3",
            "Fictícia ON",
            true,
            "stock",
            None,
            vec![(0, true), (1, true), (2, false)],
        ),
        (
            "br_reits",
            "FICR11",
            "Fictício FII",
            true,
            "real_estate_fund",
            None,
            vec![(3, true), (4, true)],
        ),
        // ETF respondido no de empresas: fica nele (congelado).
        (
            "br_stocks",
            "FICB11",
            "Fictício ETF Ibovespa Fundo de Índice",
            true,
            "stock",
            None,
            vec![(0, true), (1, false), (2, false)],
        ),
        // ETF sem resposta: nasce no de ETF, sem dado ainda, sem nota.
        (
            "br_stocks",
            "FICS11",
            "Fictício ETF Small",
            true,
            "stock",
            None,
            vec![],
        ),
        (
            "crypto",
            "QBTC11",
            "QR Bitcoin",
            true,
            "etf",
            Some(6),
            vec![],
        ),
        (
            "crypto",
            "HASH11",
            "Hashdex Nasdaq Crypto Index",
            true,
            "etf",
            None,
            vec![],
        ),
        (
            "intl_stocks",
            "FICV",
            "Fictício Total Market",
            false,
            "stock",
            None,
            vec![(0, true)],
        ),
    ];
    for (class, symbol, name, listed, tax, manual, answers) in &assets {
        let id = Uuid::new_v4();
        sqlx::query(
            "insert into assets (id, user_id, asset_class, symbol, display_name, quantity, listed_on_b3,
                                 score_override, tax_instrument, portfolio_id)
             values ($1, $2, $3, $4, $5, 10, $6, $7, $8, $2)",
        )
        .bind(id)
        .bind(user)
        .bind(class)
        .bind(symbol)
        .bind(name)
        .bind(listed)
        .bind(manual)
        .bind(tax)
        .execute(&pool)
        .await
        .unwrap();
        for (question, answer) in answers {
            sqlx::query(
                "insert into asset_answers (asset_id, question_id, answer) values ($1, $2, $3)",
            )
            .bind(id)
            .bind(q[*question])
            .bind(answer)
            .execute(&pool)
            .await
            .unwrap();
        }
    }
    // A nota de antes, pela regra de antes (Sim − Não no checklist da
    // classe; a manual vence; sem resposta, sem nota).
    let before = [
        ("FICT3", 1, "checklist"),
        ("FICR11", 2, "checklist"),
        ("FICB11", -1, "checklist"),
        ("FICS11", 0, "none"),
        ("QBTC11", 6, "manual"),
        ("HASH11", 0, "none"),
        ("FICV", 1, "checklist"),
    ];

    // A versão nova sobe: a 0052 roda, a pessoa entra, a tarefa das
    // automáticas recalcula.
    let store = Store::connect(&old.url).await.unwrap();
    store.migrate().await.unwrap();
    let dir = tempfile_dir::Dir::new();
    let app = app(&store, email, FakeQuotes::with_market(), &dir.path());
    AutoAnswerService::new(store.clone())
        .refresh(OffsetDateTime::now_utc())
        .await
        .unwrap();
    let after = portfolio(&app).await;
    for (symbol, score, source) in before {
        let a = asset(&after, symbol);
        assert_eq!(a["score"], score, "{symbol}: {a}");
        assert_eq!(a["score_source"], source, "{symbol}: {a}");
    }
    // O ETF respondido no de empresas ficou nele, com o aviso da troca.
    let frozen = &asset(&after, "FICB11")["questionnaire"];
    assert_eq!(frozen["kind"], "stocks");
    assert_eq!(frozen["why"], "frozen");
    assert_eq!(frozen["offer"], true);
    assert_eq!(frozen["etf"]["evidence"], "index_fund_name");
    // O sem resposta nasce no de ETF; o cripto também (com a manual).
    assert_eq!(
        asset(&after, "FICS11")["questionnaire"]["kind"],
        "etf_sector"
    );
    assert_eq!(
        asset(&after, "QBTC11")["questionnaire"]["kind"],
        "etf_crypto"
    );
    assert_eq!(asset(&after, "FICT3")["questionnaire"]["why"], "class");
    // As perguntas de antes continuam lá, e as de ETF chegaram.
    assert_eq!(questions(&after, "stocks").len(), 3);
    assert_eq!(questions(&after, "etf_core").len(), 6);
}

#[tokio::test]
async fn the_etf_defaults_arrive_once_and_a_deleted_one_stays_deleted() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "semente@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let first = portfolio(&app).await;
    let core = questions(&first, "etf_core");
    assert_eq!(core.len(), 6);
    let rules: Vec<Option<String>> = core.iter().map(|(_, _, r)| r.clone()).collect();
    assert_eq!(
        rules,
        [
            Some("etf_fee_max".to_owned()),
            Some("etf_tracking_12m".to_owned()),
            Some("etf_net_assets_min".to_owned()),
            Some("etf_age_min".to_owned()),
            Some("etf_volume_30d_min".to_owned()),
            None,
        ]
    );
    for (checklist, count) in [
        ("etf_broad", 3),
        ("etf_sector", 4),
        ("etf_fixed_income", 4),
        ("etf_crypto", 3),
        ("etf_foreign", 1),
        ("etf_feeder", 1),
    ] {
        assert_eq!(questions(&first, checklist).len(), count, "{checklist}");
    }
    let gone = core[5].0;
    let deleted = delete(&app.router, &format!("/api/v1/checklist-questions/{gone}")).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.text);

    // Outra sessão da mesma pessoa (o cache de usuários vazio): nada volta.
    let again = app_fresh(&db.store, "semente@prumo.test", &dir);
    let second = portfolio(&again).await;
    assert_eq!(questions(&second, "etf_core").len(), 5);

    // As regras de ETF aparecem em Ajustes › Critérios.
    let rules = get(&app.router, "/api/v1/auto-rules").await;
    assert_eq!(rules.status, StatusCode::OK);
    let codes: Vec<&str> = rules.body["etf_core"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        [
            "etf_fee_max",
            "etf_tracking_12m",
            "etf_net_assets_min",
            "etf_age_min",
            "etf_volume_30d_min"
        ]
    );
    assert_eq!(rules.body["etf_sector"].as_array().unwrap().len(), 2);
}

fn app_fresh(store: &Store, email: &str, dir: &tempfile_dir::Dir) -> TestApp {
    app(store, email, FakeQuotes::with_market(), &dir.path())
}

#[tokio::test]
async fn switching_type_shows_a_preview_and_going_back_restores_the_score() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "troca@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let etf = create(
        &app,
        json!({ "asset_class": "br_stocks", "symbol": "FICB11", "quantity": 10,
                "display_name": "Fictício ETF Ibovespa Fundo de Índice" }),
    )
    .await;
    let stock = create(
        &app,
        json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 10 }),
    )
    .await;
    let p = portfolio(&app).await;
    // Novo e sem resposta: nasce no de ETF.
    assert_eq!(asset(&p, "FICB11")["questionnaire"]["why"], "etf");
    assert_eq!(asset(&p, "FICB11")["questionnaire"]["kind"], "etf_broad");
    assert_eq!(
        asset(&p, "FICB11")["questionnaire"]["checklists"],
        json!(["etf_core", "etf_broad"])
    );
    let stocks = questions(&p, "stocks");
    let core = questions(&p, "etf_core");
    let broad = questions(&p, "etf_broad");

    // Pergunta de empresas num ETF que está no de ETF: recusada.
    let wrong = patch(
        &app.router,
        &format!("/api/v1/assets/{etf}"),
        json!({ "answers": { stocks[0].0.to_string(): true } }),
    )
    .await;
    assert_eq!(
        wrong.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        wrong.text
    );

    // Volta ao de empresas e responde lá: −1.
    let to_stocks = patch(
        &app.router,
        &format!("/api/v1/assets/{etf}"),
        json!({ "questionnaire": "stocks", "answers": {
            stocks[0].0.to_string(): true, stocks[1].0.to_string(): false, stocks[2].0.to_string(): false } }),
    )
    .await;
    assert_eq!(to_stocks.status, StatusCode::OK, "{}", to_stocks.text);
    assert_eq!(to_stocks.body["score"], -1);
    assert_eq!(to_stocks.body["questionnaire"]["why"], "chosen");
    assert_eq!(to_stocks.body["questionnaire"]["chosen"], "stocks");

    // Padrão de novo: com resposta no de empresas, fica congelado nele, com
    // o aviso.
    let default = patch(
        &app.router,
        &format!("/api/v1/assets/{etf}"),
        json!({ "questionnaire": null }),
    )
    .await;
    assert_eq!(default.status, StatusCode::OK, "{}", default.text);
    assert_eq!(default.body["questionnaire"]["why"], "frozen");
    assert_eq!(default.body["questionnaire"]["offer"], true);
    assert_eq!(default.body["score"], -1);

    // "Ver como fica": a nota de hoje e a do ETF (sem resposta ainda).
    let preview = get(
        &app.router,
        &format!("/api/v1/assets/{etf}/questionnaire-preview?kind=etf_broad"),
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert_eq!(preview.body["from"]["kind"], "stocks");
    assert_eq!(preview.body["from"]["score"], -1);
    assert_eq!(preview.body["from"]["weight"], 0);
    assert_eq!(preview.body["to"]["kind"], "etf_broad");
    assert_eq!(preview.body["to"]["score_source"], "none");
    assert_eq!(preview.body["to"]["questions"], 9);
    assert_eq!(preview.body["to"]["answered"], 0);
    assert_eq!(preview.body["manual"], false);
    let unknown = get(
        &app.router,
        &format!("/api/v1/assets/{etf}/questionnaire-preview?kind=real_estate"),
    )
    .await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Confirma a troca e responde o de ETF: +3, peso 4; a fatia na classe
    // divide com a ação (sem nota, peso 0).
    let confirmed = patch(
        &app.router,
        &format!("/api/v1/assets/{etf}"),
        json!({ "questionnaire": "etf_broad", "answers": {
            core[0].0.to_string(): true, core[1].0.to_string(): true, broad[0].0.to_string(): true } }),
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["score"], 3);
    assert_eq!(confirmed.body["questionnaire"]["offer"], false);
    let preview_back = get(
        &app.router,
        &format!("/api/v1/assets/{etf}/questionnaire-preview?kind=stocks"),
    )
    .await;
    assert_eq!(preview_back.body["from"]["weight"], 4);
    assert_eq!(preview_back.body["from"]["class_share"], "1");
    assert_eq!(preview_back.body["to"]["score"], -1);

    // "Manter o de empresas": a nota de antes volta inteira (as respostas
    // ficaram guardadas).
    let back = patch(
        &app.router,
        &format!("/api/v1/assets/{etf}"),
        json!({ "questionnaire": "stocks" }),
    )
    .await;
    assert_eq!(back.body["score"], -1);
    assert_eq!(back.body["questionnaire"]["offer"], false);
    let again = patch(
        &app.router,
        &format!("/api/v1/assets/{etf}"),
        json!({ "questionnaire": "etf_broad" }),
    )
    .await;
    assert_eq!(again.body["score"], 3);

    // A ação comum segue no de empresas, sem aviso; escolha desconhecida é
    // recusada.
    let p = portfolio(&app).await;
    assert_eq!(asset(&p, "WEGE3")["questionnaire"]["why"], "class");
    assert_eq!(asset(&p, "WEGE3")["questionnaire"]["etf"], Value::Null);
    let bad = patch(
        &app.router,
        &format!("/api/v1/assets/{stock}"),
        json!({ "questionnaire": "fund_active" }),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_crypto_etf_keeps_its_manual_score_with_the_questionnaire_offered() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "cripto@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    let id = create(
        &app,
        json!({ "asset_class": "crypto", "symbol": "QBTC11", "quantity": 4, "listed_on_b3": true,
                "score_override": 7 }),
    )
    .await;
    let p = portfolio(&app).await;
    let crypto = asset(&p, "QBTC11");
    assert_eq!(crypto["score"], 7);
    assert_eq!(crypto["score_source"], "manual");
    assert_eq!(crypto["questionnaire"]["kind"], "etf_crypto");
    assert_eq!(crypto["questionnaire"]["etf"]["evidence"], "tax_instrument");
    assert_eq!(
        crypto["questionnaire"]["options"],
        json!(["etf_broad", "etf_sector", "etf_fixed_income", "etf_crypto"])
    );
    let crypto_q = questions(&p, "etf_crypto");
    let answered = patch(
        &app.router,
        &format!("/api/v1/assets/{id}"),
        json!({ "answers": { crypto_q[0].0.to_string(): false } }),
    )
    .await;
    assert_eq!(answered.body["score"], 7, "a manual vence");
    let preview = get(
        &app.router,
        &format!("/api/v1/assets/{id}/questionnaire-preview?kind=etf_crypto"),
    )
    .await;
    assert_eq!(preview.body["manual"], true);
    let class = patch(
        &app.router,
        &format!("/api/v1/assets/{id}"),
        json!({ "questionnaire": "stocks" }),
    )
    .await;
    assert_eq!(
        class.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "cripto não tem o da classe"
    );
}

async fn read_sessions(store: &Store, symbol: &str, days: &[Date], traded: Decimal) {
    let now = OffsetDateTime::now_utc();
    for day in days {
        store
            .record_market_session(*day, "read", None, now)
            .await
            .unwrap();
        store
            .save_etf_session(
                *day,
                &[EtfSession {
                    symbol: symbol.to_owned(),
                    close: Some(Decimal::from(100)),
                    traded_value: traded,
                    trades: 10,
                }],
            )
            .await
            .unwrap();
    }
}

fn last_sessions(count: usize) -> Vec<Date> {
    let today = prumo::domain::income::today_in_brazil(OffsetDateTime::now_utc());
    (1..)
        .map(|back| today - time::Duration::days(back))
        .filter(|d| !matches!(d.weekday(), time::Weekday::Saturday | time::Weekday::Sunday))
        .take(count)
        .collect()
}

#[tokio::test]
async fn volume_and_age_answer_by_themselves() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "volume@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    create(
        &app,
        json!({ "asset_class": "br_stocks", "symbol": "FICB11", "quantity": 10,
                "display_name": "Fictício ETF Ibovespa Fundo de Índice" }),
    )
    .await;
    create(&app, json!({ "asset_class": "intl_stocks", "symbol": "FICV", "quantity": 3, "manual_price": 100 })).await;
    let now = OffsetDateTime::now_utc();
    // 29 pregões não bastam; com o 30º, a média é R$ 2 milhões.
    let days = last_sessions(30);
    read_sessions(&db.store, "FICB11", &days[..29], Decimal::from(2_000_000)).await;
    let service = AutoAnswerService::new(db.store.clone());
    service.refresh(now).await.unwrap();
    let p = portfolio(&app).await;
    let core = questions(&p, "etf_core");
    let volume_q = core[4].0.to_string();
    let age_q = core[3].0.to_string();
    let fee_q = core[0].0.to_string();
    let etf = asset(&p, "FICB11");
    assert!(etf["auto_answers"][&volume_q]["answer"].is_null(), "{etf}");
    assert_eq!(
        etf["auto_answers"][&volume_q]["evidence"]["reason"],
        "insufficient_history"
    );
    // Sem os dados de ETF ainda: a taxa sem balancete, a idade buscando.
    assert_eq!(
        etf["auto_answers"][&fee_q]["evidence"]["reason"],
        "no_ledger_data"
    );
    assert_eq!(etf["auto_answers"][&age_q]["evidence"]["reason"], "pending");

    read_sessions(&db.store, "FICB11", &days[29..], Decimal::from(2_000_000)).await;
    service.refresh(now).await.unwrap();
    let p = portfolio(&app).await;
    let etf = asset(&p, "FICB11");
    assert_eq!(etf["auto_answers"][&volume_q]["answer"], true, "{etf}");
    assert_eq!(
        etf["auto_answers"][&volume_q]["evidence"]["source"],
        "b3_trading"
    );
    assert_eq!(etf["score"], 1);
    assert_eq!(etf["score_source"], "checklist");

    // Os dados de ETF chegam (docs/dados-etf.md): a idade pela constituição
    // do fundo na CVM e o patrimônio pelo registro.
    seed_cvm_fund(&db.store, "FICB", date!(2010 - 01 - 04), now).await;
    service.refresh(now).await.unwrap();
    let p = portfolio(&app).await;
    let etf = asset(&p, "FICB11");
    let assets_q = core[2].0.to_string();
    assert_eq!(etf["auto_answers"][&age_q]["answer"], true, "{etf}");
    assert_eq!(
        etf["auto_answers"][&age_q]["evidence"]["source"],
        "cvm_fund_registry"
    );
    assert_eq!(etf["auto_answers"][&assets_q]["answer"], true, "{etf}");
    assert_eq!(etf["score"], 3);
    // "O que a regra garante": o emprestado sai da carteira da CVM.
    assert!(etf["questionnaire"]["lending"].is_null(), "{etf}");
    seed_cda(&db.store, now.date()).await;
    let p = portfolio(&app).await;
    let lending = &asset(&p, "FICB11")["questionnaire"]["lending"];
    assert_eq!(lending["share"], 0.031, "{lending}");
    assert_eq!(lending["reference"], json!(now.date().to_string()));
    let us = asset(&p, "FICV");
    assert!(us["questionnaire"]["lending"].is_null());

    // O papel dos EUA vira ETF quando o Yahoo diz; a idade vem do primeiro
    // pregão.
    db.store
        .save_us_instrument(
            "FICV",
            Ok(&UsInstrument {
                instrument_type: Some("ETF".into()),
                first_trade_date: Some(date!(2001 - 05 - 24)),
            }),
            now,
        )
        .await
        .unwrap();
    service.refresh(now).await.unwrap();
    let p = portfolio(&app).await;
    let us = asset(&p, "FICV");
    assert_eq!(us["questionnaire"]["kind"], "etf_broad");
    assert_eq!(us["questionnaire"]["etf"]["evidence"], "yahoo_etf");
    assert_eq!(
        us["questionnaire"]["checklists"],
        json!(["etf_core", "etf_broad", "etf_foreign"])
    );
    assert_eq!(us["auto_answers"][&age_q]["answer"], true, "{us}");
    assert_eq!(
        us["auto_answers"][&age_q]["evidence"]["source"],
        "yahoo_chart"
    );
}

/// O ETF da B3 na lista da B3 (com o CNPJ do detalhe) e no registro da CVM,
/// com R$ 500 milhões.
async fn seed_cvm_fund(store: &Store, acronym: &str, constituted_on: Date, now: OffsetDateTime) {
    use prumo::etf_data::b3::{EtfDetail, EtfKind, ListedEtf as B3Listed};
    use prumo::etf_data::cvm::CvmFund;
    let cnpj = "11111111000191";
    store
        .replace_etf_b3_listing(
            &[B3Listed {
                b3_id: 1,
                acronym: acronym.into(),
                kind: EtfKind::Equity,
                name: "FICTICIO IBOVESPA FUNDO DE INDICE".into(),
            }],
            now,
        )
        .await
        .unwrap();
    store
        .save_etf_detail(
            acronym,
            &EtfDetail {
                trading_code: Some(format!("{acronym}11")),
                cnpj: Some(cnpj.into()),
            },
            now,
        )
        .await
        .unwrap();
    store
        .replace_etf_cvm_funds(&[CvmFund {
            cnpj: cnpj.into(),
            name: "FICTICIO IBOVESPA FUNDO DE INDICE".into(),
            status: "EM FUNCIONAMENTO NORMAL".into(),
            constituted_on: Some(constituted_on),
            fiscal_year_end_month: Some(12),
            net_assets: Some(Decimal::from(500_000_000)),
            net_assets_on: Some(now.date()),
            manager: None,
        }])
        .await
        .unwrap();
}

/// A carteira do mês do ETF semeado, com 3,1% emprestado.
async fn seed_cda(store: &Store, reference: Date) {
    use prumo::domain::etf_metrics::PortfolioStats;
    use prumo::etf_data::cvm::CdaFund;
    store
        .save_etf_portfolios(&[CdaFund {
            cnpj: "11111111000191".into(),
            stats: PortfolioStats {
                reference,
                net_assets: Decimal::from(500_000_000),
                holdings: 80,
                top_weight: Some(Decimal::new(12, 2)),
                top10_weight: Some(Decimal::new(55, 2)),
                lent_share: Decimal::new(31, 3),
                government_share: Decimal::ZERO,
                private_share: Decimal::new(99, 2),
                fund_share: Decimal::ZERO,
                confidential: false,
            },
        }])
        .await
        .unwrap();
}

struct FakeList {
    fail: bool,
}

#[async_trait]
impl EtfListSource for FakeList {
    async fn list(&self, fixed_income: bool) -> Result<Vec<ListedEtf>, String> {
        if self.fail {
            return Err("fora do ar".into());
        }
        Ok(if fixed_income {
            vec![ListedEtf {
                issuer: "FICF".into(),
                fund_name: "FICTICIO IMA-B FUNDO DE INDICE".into(),
            }]
        } else {
            vec![ListedEtf {
                issuer: "FICB".into(),
                fund_name: "FICTICIO IBOVESPA FUNDO DE INDICE".into(),
            }]
        })
    }
}

struct FakeYahoo;

#[async_trait]
impl InstrumentSource for FakeYahoo {
    async fn instrument(&self, symbol: &str) -> Result<Option<UsInstrument>, String> {
        Ok(Some(UsInstrument {
            instrument_type: Some(if symbol == "FICV" { "ETF" } else { "EQUITY" }.into()),
            first_trade_date: Some(date!(2010 - 01 - 04)),
        }))
    }
}

#[tokio::test]
async fn the_identity_job_reads_the_b3_list_and_the_yahoo_type() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(
        &db.store,
        "lista@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    create(
        &app,
        json!({ "asset_class": "br_stocks", "symbol": "FICB11", "quantity": 10 }),
    )
    .await;
    create(&app, json!({ "asset_class": "fixed_income", "symbol": "FICF11", "quantity": 10, "listed_on_b3": true })).await;
    create(&app, json!({ "asset_class": "intl_stocks", "symbol": "FICV", "quantity": 3, "manual_price": 100 })).await;
    create(&app, json!({ "asset_class": "intl_stocks", "symbol": "FAKEX", "quantity": 3, "manual_price": 100 })).await;
    let p = portfolio(&app).await;
    // Sem a lista, o nome não diz ETF: o de empresas.
    assert_eq!(asset(&p, "FICB11")["questionnaire"]["kind"], "stocks");
    assert_eq!(
        asset(&p, "FICF11")["questionnaire"]["kind"],
        "etf_fixed_income"
    );

    let now = OffsetDateTime::now_utc();
    let job = EtfService::new(
        db.store.clone(),
        Some(Arc::new(FakeList { fail: false })),
        Some(Arc::new(FakeYahoo)),
    )
    .with_pause(std::time::Duration::ZERO);
    let report = job.refresh(now).await.unwrap().unwrap();
    assert_eq!(report.listed, Some(2));
    assert_eq!(report.instruments_read, 2);
    // A rodada seguinte não vai à rede (tudo em dia).
    let quiet = job.refresh(now).await.unwrap().unwrap();
    assert_eq!(quiet.listed, None);
    assert_eq!(quiet.instruments_read, 0);

    let p = portfolio(&app).await;
    let b3 = &asset(&p, "FICB11")["questionnaire"];
    assert_eq!(b3["kind"], "etf_broad");
    assert_eq!(b3["etf"]["evidence"], "b3_list");
    assert_eq!(b3["etf"]["fund_name"], "FICTICIO IBOVESPA FUNDO DE INDICE");
    assert_eq!(
        asset(&p, "FICF11")["questionnaire"]["etf"]["evidence"],
        "b3_list_fixed_income"
    );
    assert_eq!(asset(&p, "FICV")["questionnaire"]["kind"], "etf_broad");
    assert_eq!(asset(&p, "FAKEX")["questionnaire"]["kind"], "stocks");

    // A lista que falha não apaga a de antes.
    let failing = EtfService::new(
        db.store.clone(),
        Some(Arc::new(FakeList { fail: true })),
        None,
    );
    let later = now + time::Duration::days(8);
    assert_eq!(failing.refresh(later).await.unwrap().unwrap().listed, None);
    assert_eq!(db.store.b3_etf_listings().await.unwrap().len(), 2);
    let listing: B3EtfListing = db
        .store
        .b3_etf_listings()
        .await
        .unwrap()
        .remove("FICF")
        .unwrap();
    assert!(listing.fixed_income);
}

#[tokio::test]
async fn a_session_read_without_etfs_is_read_again_once() {
    let db = database().await;
    let now = OffsetDateTime::now_utc();
    let day = date!(2026 - 11 - 27);
    db.store
        .record_market_session(day, "read", None, now)
        .await
        .unwrap();
    let states = db.store.market_sessions(day).await.unwrap();
    assert!(!states[&day].etf_read);
    assert_eq!(prumo::market::etf_sessions_due(&states), vec![day]);
    let lease = time::Duration::hours(6);
    assert!(db.store.claim_etf_session(day, now, lease).await.unwrap());
    assert!(
        !db.store.claim_etf_session(day, now, lease).await.unwrap(),
        "outra réplica"
    );
    db.store.save_etf_session(day, &[]).await.unwrap();
    let states = db.store.market_sessions(day).await.unwrap();
    assert!(states[&day].etf_read);
    assert!(prumo::market::etf_sessions_due(&states).is_empty());
    assert!(!db
        .store
        .claim_etf_session(day, now + lease, lease)
        .await
        .unwrap());
}
