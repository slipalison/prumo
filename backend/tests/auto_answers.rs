//! Respostas automáticas contra um Postgres de verdade: a ligação das
//! perguntas que já existiam pela migração 0047 (texto normalizado), o
//! recálculo do cache quando o dado muda, a precedência da resposta da pessoa
//! (a nota de quem respondeu tudo não muda), "usar o dado" (uma pergunta e o
//! lote com prévia), o histórico das mudanças e a regra em Critérios.
//!
//! Companhias, tickers, CNPJs, códigos e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use axum::http::StatusCode;
use common::*;
use prumo::auto_answers::AutoAnswerService;
use prumo::dividends::{DividendEvent, DividendHistory};
use prumo::domain::asset_class::AssetClass;
use prumo::domain::fundamentals::{
    Column, Filing, FilingKind, Line, Registration, Scope, Statement,
};
use prumo::fundamentals::b3::IssuerInfo;
use prumo::fundamentals::download::Validators;
use prumo::store::{NewAsset, Store};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

const EMAIL: &str = "respostas@teste.local";
const CVM: i32 = 99941;

/// As perguntas do checklist de ações como a pessoa escreveu (caixa e acento
/// trocados de propósito nas que têm regra) e as cinco de julgamento.
const LINKED: [(&str, &str); 6] = [
    (
        "roe",
        "O ROE é HISTORICAMENTE maior que 5%? (olhe também 2015)",
    ),
    (
        "growth",
        "Crescimento de receita ou lucro acima de 5% nos ultimos 5 anos.",
    ),
    (
        "leverage",
        "DÍVIDA LÍQUIDA/EBITDA MENOR QUE 2 NOS ÚLTIMOS 5 ANOS",
    ),
    ("founded", "Está no mercado há mais de 30 anos?"),
    ("dividends", "Tem histórico de pagar dividendos?"),
    ("control", "Livre de controle estatal (e de cliente único)?"),
];
const JUDGMENT: [&str; 5] = [
    "É líder no setor?",
    "Investe em inovação?",
    "É uma empresa grande e conhecida?",
    "A gestão é boa?",
    "O setor existe há muito tempo?",
];

fn year_end(year: i32) -> Date {
    Date::from_calendar_date(year, time::Month::December, 31).unwrap()
}

fn line(
    statement: Statement,
    year: i32,
    code: &str,
    desc: &str,
    value: Decimal,
    flow: bool,
) -> Line {
    Line {
        statement,
        column: Column::Current,
        period_start: flow
            .then(|| Date::from_calendar_date(year, time::Month::January, 1).unwrap()),
        period_end: year_end(year),
        code: code.into(),
        description: desc.into(),
        value,
    }
}

/// Uma DFP fictícia: receita 1000, EBIT 200, lucro 135, D&A 50, PL 1000,
/// dívida 300, caixa 100 → ROE 13,5%, Dív. líquida/EBITDA 0,8; crescimento 0.
fn dfp(year: i32) -> Filing {
    let i = Statement::Income;
    let l = Statement::Liabilities;
    let a = Statement::Assets;
    let v = Statement::ValueAdded;
    Filing {
        cvm_code: CVM,
        kind: FilingKind::Annual,
        reference_date: year_end(year),
        version: 1,
        scope: Scope::Consolidated,
        company_name: "CIA RESPOSTA FICTICIA SA".into(),
        lines: vec![
            line(
                i,
                year,
                "3.01",
                "Receita de Venda de Bens e/ou Serviços",
                dec!(1000),
                true,
            ),
            line(i, year, "3.03", "Resultado Bruto", dec!(400), true),
            line(
                i,
                year,
                "3.05",
                "Resultado Antes do Resultado Financeiro e dos Tributos",
                dec!(200),
                true,
            ),
            line(
                i,
                year,
                "3.07",
                "Resultado Antes dos Tributos sobre o Lucro",
                dec!(180),
                true,
            ),
            line(
                i,
                year,
                "3.08",
                "Imposto de Renda e Contribuição Social sobre o Lucro",
                dec!(-45),
                true,
            ),
            line(
                i,
                year,
                "3.11",
                "Lucro/Prejuízo Consolidado do Período",
                dec!(135),
                true,
            ),
            line(
                v,
                year,
                "7.04.01",
                "Depreciação, Amortização e Exaustão",
                dec!(-50),
                true,
            ),
            line(v, year, "7.08.04.02", "Dividendos", dec!(34), true),
            line(
                l,
                year,
                "2.03",
                "Patrimônio Líquido Consolidado",
                dec!(1000),
                false,
            ),
            line(
                l,
                year,
                "2.01.04",
                "Empréstimos e Financiamentos",
                dec!(100),
                false,
            ),
            line(
                l,
                year,
                "2.02.01",
                "Empréstimos e Financiamentos",
                dec!(200),
                false,
            ),
            line(
                a,
                year,
                "1.01.01",
                "Caixa e Equivalentes de Caixa",
                dec!(100),
                false,
            ),
            line(a, year, "1.01.02", "Aplicações Financeiras", dec!(0), false),
        ],
    }
}

fn dividends(years: impl IntoIterator<Item = i32>) -> DividendHistory {
    DividendHistory {
        currency: "BRL".into(),
        events: years
            .into_iter()
            .map(|y| DividendEvent {
                ex_date: Date::from_calendar_date(y, time::Month::May, 10).unwrap(),
                amount: dec!(0.4),
            })
            .collect(),
    }
}

/// Uma companhia fictícia (RESP3) com os 5 últimos exercícios, constituída em
/// 1960, de controle privado, pagando proventos todo ano.
async fn company(store: &Store, now: OffsetDateTime) {
    store
        .save_registry(
            "registry",
            &[Registration {
                cvm_code: CVM,
                cnpj: "44.444.444/0001-44".into(),
                name: "CIA RESPOSTA FICTICIA S.A.".into(),
                status: "ATIVO".into(),
                issuer_status: Some("FASE OPERACIONAL".into()),
                sector: Some("Máquinas".into()),
                constituted_on: Some(
                    Date::from_calendar_date(1960, time::Month::March, 1).unwrap(),
                ),
                share_control: Some("PRIVADO".into()),
                category: None,
                market: None,
            }],
            &Validators::default(),
            now,
        )
        .await
        .unwrap();
    store
        .save_issuer_code(
            "RESP",
            &IssuerInfo {
                cvm_code: Some(CVM),
                total_shares: Some(dec!(1000)),
            },
            now,
        )
        .await
        .unwrap();
    let last = now.year() - 1;
    let filings: Vec<Filing> = (last - 4..=last).map(dfp).collect();
    store
        .save_company_filings(
            &format!("annual:{last}"),
            &filings,
            &Validators::default(),
            &BTreeSet::from([CVM]),
            now,
        )
        .await
        .unwrap();
    store
        .save_dividends("RESP3.SA", &dividends(last - 4..=last), now)
        .await
        .unwrap();
}

/// A pessoa com RESP3, um papel do exterior e um checklist de ações próprio no
/// lugar do padrão. Devolve (app, id do ativo, perguntas por nome).
async fn person(db: &Database) -> (TestApp, Uuid, Vec<(String, String)>) {
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    let portfolio = prumo::domain::portfolio::PortfolioId::first_of(user);
    let mut ids = Vec::new();
    for (class, symbol) in [
        (AssetClass::BrStocks, "RESP3"),
        (AssetClass::IntlStocks, "FAKEX"),
    ] {
        let asset = db
            .store
            .insert_asset(
                user,
                portfolio,
                &NewAsset {
                    asset_class: class,
                    symbol: Some(symbol.into()),
                    display_name: symbol.into(),
                    quantity: dec!(10),
                    manual_price: None,
                    score_override: None,
                    listed_on_b3: class == AssetClass::BrStocks,
                    treasury: false,
                    ceiling: prumo::domain::ceiling::CeilingChoice::None,
                },
            )
            .await
            .unwrap();
        ids.push(asset.id);
    }
    let app = app(&db.store, EMAIL, FakeQuotes::with_market(), "static");
    let portfolio = get(&app.router, "/api/v1/portfolio").await;
    for q in portfolio.body["checklists"]["stocks"].as_array().unwrap() {
        let id = q["id"].as_str().unwrap();
        let gone = delete(&app.router, &format!("/api/v1/checklist-questions/{id}")).await;
        assert_eq!(gone.status, StatusCode::NO_CONTENT);
    }
    let mut questions = Vec::new();
    for (name, prompt) in LINKED.iter().map(|(n, p)| ((*n).to_owned(), *p)).chain(
        JUDGMENT
            .iter()
            .enumerate()
            .map(|(i, p)| (format!("j{i}"), *p)),
    ) {
        let created = post(
            &app.router,
            "/api/v1/checklists/stocks/questions",
            json!({ "prompt": prompt }),
        )
        .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
        questions.push((name, created.body["id"].as_str().unwrap().to_owned()));
    }
    (app, ids[0], questions)
}

fn id_of<'a>(questions: &'a [(String, String)], name: &str) -> &'a str {
    &questions.iter().find(|(n, _)| n == name).unwrap().1
}

async fn asset(app: &TestApp, symbol: &str) -> Value {
    let portfolio = get(&app.router, "/api/v1/portfolio").await;
    assert_eq!(portfolio.status, StatusCode::OK, "{}", portfolio.text);
    find(&portfolio.body["assets"], "symbol", symbol).clone()
}

async fn answer_all(app: &TestApp, id: Uuid, questions: &[(String, String)], value: bool) {
    let answers: serde_json::Map<String, Value> = questions
        .iter()
        .map(|(_, q)| (q.clone(), Value::Bool(value)))
        .collect();
    let saved = patch(
        &app.router,
        &format!("/api/v1/assets/{id}"),
        json!({ "answers": answers }),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
}

#[tokio::test]
async fn questions_get_their_rule_from_the_text_and_criteria_can_change_it() {
    let db = database().await;
    let (app, _, questions) = person(&db).await;
    let portfolio = get(&app.router, "/api/v1/portfolio").await;
    let stocks = &portfolio.body["checklists"]["stocks"];
    let rule = |name: &str| find(stocks, "id", id_of(&questions, name))["auto_rule"].clone();
    assert_eq!(rule("roe"), "roe_above_5_history");
    assert_eq!(rule("growth"), "growth_5y_above_5");
    assert_eq!(rule("leverage"), "net_debt_ebitda_below_2_5y");
    assert_eq!(rule("founded"), "founded_30_years");
    assert_eq!(rule("dividends"), "dividend_history_5y");
    assert_eq!(rule("control"), "state_control");
    for i in 0..5 {
        assert!(rule(&format!("j{i}")).is_null());
    }
    // O checklist padrão de FII de quem chega já vem com as regras.
    let reits = &portfolio.body["checklists"]["real_estate"];
    let linked: Vec<&str> = reits
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|q| q["auto_rule"].as_str())
        .collect();
    assert_eq!(linked, vec!["vacancy_below_10", "price_to_book_below_1"]);

    let rules = get(&app.router, "/api/v1/auto-rules").await;
    assert_eq!(rules.status, StatusCode::OK);
    assert_eq!(rules.body["stocks"].as_array().unwrap().len(), 9);
    assert_eq!(rules.body["real_estate"][0]["code"], "vacancy_below_10");
    assert!(rules.body["stocks"][0]["label"]
        .as_str()
        .unwrap()
        .contains("ROE"));

    let roe = id_of(&questions, "roe");
    let uri = format!("/api/v1/checklist-questions/{roe}");
    // Editar o texto não tira a regra.
    let edited = patch(
        &app.router,
        &uri,
        json!({ "prompt": "ROE bom ao longo dos anos?" }),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    assert_eq!(edited.body["auto_rule"], "roe_above_5_history");
    // Tirar e escolher outra regra do mesmo checklist.
    let removed = patch(&app.router, &uri, json!({ "auto_rule": null })).await;
    assert!(removed.body["auto_rule"].is_null());
    let chosen = patch(
        &app.router,
        &uri,
        json!({ "auto_rule": "roe_average_5y_above_10" }),
    )
    .await;
    assert_eq!(chosen.body["auto_rule"], "roe_average_5y_above_10");
    // Regra de FII em pergunta de ação, regra desconhecida, corpo vazio: 422.
    for body in [
        json!({ "auto_rule": "vacancy_below_10" }),
        json!({ "auto_rule": "inventada" }),
        json!({}),
    ] {
        let refused = patch(&app.router, &uri, body).await;
        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            refused.text
        );
    }
}

#[tokio::test]
async fn the_cache_follows_the_data_and_only_fills_what_the_person_left_blank() {
    let db = database().await;
    let now = OffsetDateTime::now_utc();
    company(&db.store, now).await;
    let (app, resp, questions) = person(&db).await;

    // Antes do primeiro cálculo: as ligadas ficam "buscando", e o papel do
    // exterior fica sem resposta pelo motivo certo.
    let before = asset(&app, "RESP3").await;
    assert_eq!(before["score_source"], "none");
    let pending = &before["auto_answers"][id_of(&questions, "roe")];
    assert!(pending["answer"].is_null());
    assert_eq!(pending["evidence"]["reason"], "pending");
    // O papel dos EUA (Ações Internacionais) responde pela SEC: antes da
    // primeira leitura dela, fica "buscando", com o mesmo checklist de ações.
    let abroad = asset(&app, "FAKEX").await;
    let outside = &abroad["auto_answers"][id_of(&questions, "roe")];
    assert_eq!(outside["evidence"]["reason"], "pending");

    let service = AutoAnswerService::new(db.store.clone());
    let report = service.refresh(now).await.unwrap();
    assert!(report.ran);
    // A ação da B3 e a dos EUA (esta sem a SEC lida: sem resposta, buscando).
    assert_eq!(report.symbols, 2);
    let abroad = asset(&app, "FAKEX").await;
    assert_eq!(
        abroad["auto_answers"][id_of(&questions, "roe")]["evidence"]["reason"],
        "pending"
    );
    assert_eq!(report.changed, 0, "a primeira resposta não é mudança");
    // Nada mudou no dado: a conferência seguinte não recalcula.
    assert!(!service.refresh(now).await.unwrap().ran);

    let a = asset(&app, "RESP3").await;
    let auto = |name: &str| a["auto_answers"][id_of(&questions, name)].clone();
    assert_eq!(auto("roe")["answer"], true);
    assert_eq!(auto("roe")["evidence"]["source"], "cvm_annual");
    let last = now.year() - 1;
    assert_eq!(
        auto("roe")["evidence"]["period"]["from"],
        (last - 4).to_string()
    );
    let roe_avg = auto("roe")["evidence"]["facts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == "ROE médio")
        .unwrap()
        .clone();
    assert_eq!(roe_avg["value"], "0.135");
    assert_eq!(roe_avg["key"], true);
    assert_eq!(auto("growth")["answer"], false);
    assert_eq!(auto("leverage")["answer"], true);
    assert_eq!(auto("founded")["answer"], true);
    assert_eq!(auto("dividends")["answer"], true);
    assert!(auto("control")["answer"].is_null());
    assert_eq!(auto("control")["evidence"]["reason"], "private_control");
    // As de julgamento não têm regra.
    assert!(a["auto_answers"].get(id_of(&questions, "j0")).is_none());
    // Nota só com as automáticas: 4 sins − 1 não.
    assert_eq!(a["score"], 3);
    assert_eq!(a["score_source"], "checklist");
    assert_eq!(a["answers"].as_object().unwrap().len(), 0);

    // A resposta da pessoa vence a do dado (e a nota usa a dela).
    let growth = id_of(&questions, "growth");
    let mine = patch(
        &app.router,
        &format!("/api/v1/assets/{resp}"),
        json!({ "answers": { growth: true } }),
    )
    .await;
    assert_eq!(mine.status, StatusCode::OK);
    let a = asset(&app, "RESP3").await;
    assert_eq!(a["answers"][growth], true);
    assert_eq!(
        a["auto_answers"][growth]["answer"], false,
        "a divergência fica à vista"
    );
    assert_eq!(a["score"], 5);
    // "Usar o dado" numa pergunta: apaga a dela, a automática volta a valer.
    patch(
        &app.router,
        &format!("/api/v1/assets/{resp}"),
        json!({ "answers": { growth: null } }),
    )
    .await;
    assert_eq!(asset(&app, "RESP3").await["score"], 3);
}

#[tokio::test]
async fn whoever_answered_everything_keeps_the_same_score() {
    let db = database().await;
    let now = OffsetDateTime::now_utc();
    company(&db.store, now).await;
    let (app, resp, questions) = person(&db).await;
    // Tudo respondido à mão (todos "não": −11) antes do cache existir.
    answer_all(&app, resp, &questions, false).await;
    let before = asset(&app, "RESP3").await;
    assert_eq!(before["score"], -11);
    AutoAnswerService::new(db.store.clone())
        .refresh(now)
        .await
        .unwrap();
    let after = asset(&app, "RESP3").await;
    assert_eq!(after["score"], before["score"]);
    assert_eq!(after["score_source"], before["score_source"]);
    assert_eq!(after["ideal_class_percent"], before["ideal_class_percent"]);
    assert_eq!(after["answers"], before["answers"]);
    // O dado diverge em 4 delas, à vista, sem mudar nada.
    assert_eq!(
        after["auto_answers"][id_of(&questions, "roe")]["answer"],
        true
    );
}

#[tokio::test]
async fn using_the_data_in_bulk_shows_the_preview_then_follows_the_data() {
    let db = database().await;
    let now = OffsetDateTime::now_utc();
    company(&db.store, now).await;
    let (app, resp, questions) = person(&db).await;
    answer_all(&app, resp, &questions, false).await;
    let service = AutoAnswerService::new(db.store.clone());
    service.refresh(now).await.unwrap();

    // A prévia: 5 perguntas o dado responde (4 sins, 1 não); mudam 4; a nota
    // vai de −11 para −3 (6 "não" dela + 4 sins − 1 não do dado). Nada é gravado.
    let preview = post(
        &app.router,
        "/api/v1/auto-answers/adopt",
        json!({ "apply": false }),
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert_eq!(preview.body["applied"], false);
    assert_eq!(preview.body["handed_over"], 5);
    assert_eq!(preview.body["changed"], 4);
    assert_eq!(preview.body["scores_changed"], 1);
    let item = &preview.body["assets"][0];
    assert_eq!(item["label"], "RESP3");
    assert_eq!(item["score_before"], -11);
    assert_eq!(item["score_after"], -3);
    assert_eq!(asset(&app, "RESP3").await["score"], -11);

    // Ativo de outra pessoa ou inexistente: 404.
    let unknown = post(
        &app.router,
        "/api/v1/auto-answers/adopt",
        json!({ "apply": false, "asset_ids": [Uuid::new_v4()] }),
    )
    .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);

    // Confirmado: as 5 viram automáticas.
    let applied = post(
        &app.router,
        "/api/v1/auto-answers/adopt",
        json!({ "apply": true, "asset_ids": [resp] }),
    )
    .await;
    assert_eq!(applied.body["applied"], true);
    let a = asset(&app, "RESP3").await;
    assert_eq!(a["score"], -3);
    assert_eq!(a["answers"].as_object().unwrap().len(), 6);
    // As 5 respostas entregues ficam no histórico, num lote que se desfaz.
    let history = get(&app.router, "/api/v1/market/assets/RESP3/answers").await;
    let handed: Vec<&Value> = history.body["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["after"].is_null() && e["scope"] == "portfolio")
        .collect();
    assert_eq!(handed.len(), 5, "{}", history.text);
    assert!(handed
        .iter()
        .all(|e| e["batch_id"] == handed[0]["batch_id"]));
    // De novo: nada a entregar.
    let again = post(
        &app.router,
        "/api/v1/auto-answers/adopt",
        json!({ "apply": false }),
    )
    .await;
    assert_eq!(again.body["handed_over"], 0);

    // O dado muda (sem provento num dos anos): a resposta que virou automática
    // acompanha sozinha, a nota muda e a mudança fica no histórico.
    let last = now.year() - 1;
    db.store
        .save_dividends(
            "RESP3.SA",
            &dividends([last - 4, last - 3, last - 1, last]),
            now,
        )
        .await
        .unwrap();
    let report = service.refresh(now).await.unwrap();
    assert!(report.ran, "dado novo dispara o recálculo");
    assert_eq!(report.changed, 1);
    let a = asset(&app, "RESP3").await;
    let dividends_q = id_of(&questions, "dividends");
    assert!(a["auto_answers"][dividends_q]["answer"].is_null());
    assert_eq!(
        a["auto_answers"][dividends_q]["evidence"]["reason"],
        "mixed_dividends"
    );
    assert_eq!(a["score"], -4);
    let changes = a["auto_changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["question_id"], dividends_q);
    assert_eq!(changes[0]["previous"], true);
    assert!(changes[0]["answer"].is_null());
    assert_eq!(changes[0]["rule"], "dividend_history_5y");
    assert!(changes[0]["changed_at"].as_str().is_some());

    // Responder por cima volta a ser dela e para de acompanhar: a mudança sai
    // do que conta na nota.
    patch(
        &app.router,
        &format!("/api/v1/assets/{resp}"),
        json!({ "answers": { dividends_q: true } }),
    )
    .await;
    // 6 "não" e 1 "sim" dela, 3 sins e 1 não do dado.
    let a = asset(&app, "RESP3").await;
    assert_eq!(a["score"], -3);
    assert_eq!(a["auto_changes"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn the_questions_that_existed_are_linked_once_by_their_text() {
    let db = database().await;
    // Um banco novo, só com as migrações até a 0046 (a versão de antes).
    let admin = PgPoolOptions::new().connect(&db.url).await.unwrap();
    sqlx::query("create database prumo_old")
        .execute(&admin)
        .await
        .unwrap();
    let url = format!("{}/prumo_old", db.url.rsplit_once('/').unwrap().0);
    let pool = PgPoolOptions::new().connect(&url).await.unwrap();
    let mut before = sqlx::migrate::Migrator::new(Path::new("./migrations"))
        .await
        .unwrap();
    before.migrations = before
        .migrations
        .iter()
        .filter(|m| m.version < 47)
        .cloned()
        .collect::<Vec<_>>()
        .into();
    before.run(&pool).await.unwrap();

    let user = Uuid::new_v4();
    sqlx::query("insert into users (id, email) values ($1, 'migra@teste.local')")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    // Frases fictícias, parafraseadas (pontuação, acento, caixa e parêntese
    // com comentário da pessoa trocados).
    let cases: [(&str, &str, Option<&str>); 18] = [
        (
            "stocks",
            "ROE HISTORICAMENTE MAIOR QUE 5% (olhe 2010 também)",
            Some("roe_above_5_history"),
        ),
        (
            "stocks",
            "Crescimento de receita ou lucro acima de 5% em 5 anos",
            Some("growth_5y_above_5"),
        ),
        (
            "stocks",
            "Div. Liquida/EBITDA menor que 2 nos ultimos 5 anos.",
            Some("net_debt_ebitda_below_2_5y"),
        ),
        (
            "stocks",
            "mais de 30 anos de mercado?",
            Some("founded_30_years"),
        ),
        (
            "stocks",
            "Tem histórico de dividendos",
            Some("dividend_history_5y"),
        ),
        (
            "stocks",
            "é livre de controle estatal?",
            Some("state_control"),
        ),
        ("stocks", "ROE historicamente maior que 10%?", None),
        ("stocks", "É líder no setor?", None),
        ("real_estate", "ROE historicamente maior que 5%?", None),
        (
            "real_estate",
            "A vacância está abaixo de 10%?",
            Some("vacancy_below_10"),
        ),
        ("real_estate", "Os imóveis estão em bairros nobres?", None),
        (
            "real_estate",
            "Paga rendimentos há mais de 4 anos, com regularidade?",
            Some("consistent_income_4y"),
        ),
        (
            "real_estate",
            "Os prédios são novos e sem muita manutenção?",
            None,
        ),
        (
            "real_estate",
            "O DY está na média dos FIIs do mesmo tipo ou acima?",
            Some("yield_vs_type_median"),
        ),
        (
            "real_estate",
            "Não depende de um só imóvel ou inquilino?",
            Some("single_property_dependence"),
        ),
        (
            "real_estate",
            "P/VP abaixo de 1? (aceitaria até 1,5)",
            Some("price_to_book_below_1"),
        ),
        ("real_estate", "P/VP abaixo de 1,05?", None),
        (
            "real_estate",
            "Tem liquidez diária acima de R$ 1 milhão?",
            Some("liquidity_above_1m"),
        ),
    ];
    let mut ids = Vec::new();
    for (i, (checklist, prompt, _)) in cases.iter().enumerate() {
        let id = Uuid::new_v4();
        sqlx::query(
            "insert into checklist_questions (id, user_id, checklist, position, prompt)
             values ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(user)
        .bind(checklist)
        .bind(i32::try_from(i).unwrap())
        .bind(prompt)
        .execute(&pool)
        .await
        .unwrap();
        ids.push(id);
    }

    // O binário novo migra (só a 0047 falta): nada é ligado na migração, que
    // não carrega texto de pergunta nenhum.
    let store = Store::connect(&url).await.unwrap();
    store.migrate().await.unwrap();
    let rule_of = |id: Uuid| {
        let pool = pool.clone();
        async move {
            let (rule, reviewed): (Option<String>, bool) = sqlx::query_as(
                "select auto_rule, auto_rule_reviewed from checklist_questions where id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
            (rule, reviewed)
        }
    };
    assert_eq!(rule_of(ids[0]).await, (None, false));

    // A primeira volta da tarefa liga cada uma pela mesma regra do cadastro.
    let linked = store.link_unreviewed_questions().await.unwrap();
    assert_eq!(linked, 12);
    for (id, (checklist, prompt, expected)) in ids.iter().zip(cases.iter()) {
        let (rule, reviewed) = rule_of(*id).await;
        assert!(reviewed);
        assert_eq!(rule.as_deref(), *expected, "{prompt}");
        // A mesma função do código dá o mesmo resultado.
        let checklist = prumo::domain::asset_class::Checklist::parse(checklist).unwrap();
        assert_eq!(
            prumo::domain::auto_answers::rule_for_prompt(checklist, prompt).map(|r| r.code()),
            *expected,
            "{prompt}"
        );
    }
    // A pessoa tira uma regra: a volta seguinte não a liga de novo.
    store
        .update_question(user, ids[0], None, Some(None))
        .await
        .unwrap();
    assert_eq!(store.link_unreviewed_questions().await.unwrap(), 0);
    assert_eq!(rule_of(ids[0]).await, (None, true));

    // A versão de antes sobe sobre o banco novo: a 0047 é desconhecida para
    // ela e é ignorada, e o que ela lê continua lá. Pergunta que ela criar
    // nasce sem revisão e é ligada depois.
    before.ignore_missing = true;
    before.run(&pool).await.unwrap();
    let late = Uuid::new_v4();
    sqlx::query(
        "insert into checklist_questions (id, user_id, checklist, position, prompt)
         values ($1, $2, 'real_estate', 99, 'Tem mais de 5 imóveis?')",
    )
    .bind(late)
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(store.link_unreviewed_questions().await.unwrap(), 1);
    assert_eq!(
        rule_of(late).await,
        (Some("more_than_5_properties".to_owned()), true)
    );
}

fn weekdays_until(last: Date, count: usize) -> Vec<Date> {
    let mut days = Vec::new();
    let mut day = last;
    while days.len() < count {
        if !matches!(
            day.weekday(),
            time::Weekday::Saturday | time::Weekday::Sunday
        ) {
            days.push(day);
        }
        day = day.previous_day().unwrap();
    }
    days.reverse();
    days
}

#[tokio::test]
async fn a_fund_is_answered_from_the_reports_the_properties_and_the_trading() {
    let db = database().await;
    let now = OffsetDateTime::now_utc();
    let today = prumo::domain::income::today_in_brazil(now);
    let cnpj = "55.555.555/0001-55";
    db.store
        .save_fund_reports(
            "fund_monthly:2026",
            &[prumo::domain::fundamentals::FundReport {
                cnpj: cnpj.into(),
                issuer: "FUNR".into(),
                isin: "BRFUNRCTF001".into(),
                name: "FUNDO RESPOSTA FICTICIO FII".into(),
                reference_date: today - time::Duration::days(40),
                version: 1,
                net_assets: Some(dec!(1000000)),
                shares: Some(dec!(100000)),
                total_assets: Some(dec!(1100000)),
                liquid_assets: Some(dec!(50000)),
                debts: Default::default(),
            }],
            &Validators::default(),
            now,
        )
        .await
        .unwrap();
    // O informe trimestral: 7 imóveis para renda com 5% vagos e um terreno.
    let pool = PgPoolOptions::new().connect(&db.url).await.unwrap();
    let quarter = today - time::Duration::days(60);
    sqlx::query(
        "insert into cvm_fund_quarters (cnpj, reference_date, version, updated_at)
         values ($1, $2, 1, now())",
    )
    .bind(cnpj)
    .bind(quarter)
    .execute(&pool)
    .await
    .unwrap();
    for position in 0..8 {
        let kind = if position == 7 { "land" } else { "rental" };
        sqlx::query(
            "insert into cvm_fund_properties
                (cnpj, reference_date, position, kind, name, address, area, vacancy, revenue_share)
             values ($1, $2, $3, $4, 'Galpão fictício', 'Rua Fictícia, 1', 100, 0.05, 0.14)",
        )
        .bind(cnpj)
        .bind(quarter)
        .bind(position)
        .bind(kind)
        .execute(&pool)
        .await
        .unwrap();
    }
    // Rendimento todo mês nos últimos 50 meses.
    let first_month = today.year() * 12 + i32::from(u8::from(today.month())) - 1 - 50;
    let monthly: Vec<DividendEvent> = (0..50)
        .map(|i| {
            let m = first_month + i;
            DividendEvent {
                ex_date: Date::from_calendar_date(
                    m.div_euclid(12),
                    time::Month::try_from(u8::try_from(m.rem_euclid(12) + 1).unwrap()).unwrap(),
                    10,
                )
                .unwrap(),
                amount: dec!(0.08),
            }
        })
        .collect();
    db.store
        .save_dividends(
            "FUNR11.SA",
            &DividendHistory {
                currency: "BRL".into(),
                events: monthly,
            },
            now,
        )
        .await
        .unwrap();
    // O rastreador: 11 FIIs fictícios de tijolo (DY de 8,1% a 9,1%) e o fundo
    // com 9,5%.
    let screen = |symbol: String, dy: Decimal| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date,
                                            sessions, sector, dividend_yield, computed_at)
                 values ($1, 'fund', left($1, 4), 'BR' || $1, $1, 10, current_date, 30, 'Tijolo', $2, now())",
            )
            .bind(symbol)
            .bind(dy)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    for i in 0..11 {
        screen(format!("TJL{i:01}11"), Decimal::new(81 + i64::from(i), 3)).await;
    }
    screen("FUNR11".to_owned(), dec!(0.095)).await;

    // 40 pregões a R$ 9,50 com R$ 2 milhões por dia.
    let days = weekdays_until(today - time::Duration::days(1), 40);
    let closes: Vec<(Date, Decimal)> = days.iter().map(|d| (*d, dec!(9.5))).collect();
    let traded: Vec<(Date, Decimal)> = days.iter().map(|d| (*d, dec!(2000000))).collect();
    db.store
        .record_prices("FUNR11.SA", &closes, &traded, now)
        .await
        .unwrap();

    let user = db.store.ensure_user(EMAIL).await.unwrap();
    db.store
        .insert_asset(
            user,
            prumo::domain::portfolio::PortfolioId::first_of(user),
            &NewAsset {
                asset_class: AssetClass::BrReits,
                symbol: Some("FUNR11".into()),
                display_name: "FUNR11".into(),
                quantity: dec!(10),
                manual_price: None,
                score_override: None,
                listed_on_b3: true,
                treasury: false,
                ceiling: prumo::domain::ceiling::CeilingChoice::None,
            },
        )
        .await
        .unwrap();
    AutoAnswerService::new(db.store.clone())
        .refresh(now)
        .await
        .unwrap();
    let cache = db
        .store
        .auto_answers_for(&["FUNR11".to_owned()])
        .await
        .unwrap();
    let rule = |code: &str| {
        let rule = prumo::domain::auto_answers::AutoRule::parse(code).unwrap();
        cache.get(&("FUNR11".to_owned(), rule)).unwrap().clone()
    };
    assert_eq!(rule("vacancy_below_10").answer, Some(true));
    assert_eq!(rule("price_to_book_below_1").answer, Some(true));
    assert_eq!(
        rule("price_to_book_below_1").evidence["facts"][0]["value"],
        "0.95"
    );
    assert_eq!(rule("liquidity_above_1m").answer, Some(true));
    assert_eq!(rule("more_than_5_properties").answer, Some(true));
    assert_eq!(
        rule("more_than_5_properties").evidence["facts"][0]["value"],
        "7"
    );
    assert_eq!(rule("consistent_income_4y").answer, Some(true));
    // Grupo de 12 (11 + o fundo): mediana entre 8,6% e 8,7%; o fundo tem 9,5%.
    assert_eq!(rule("yield_vs_type_median").answer, Some(true));
    assert_eq!(
        rule("yield_vs_type_median").evidence["facts"][1]["value"],
        "0.0865"
    );
    // 7 imóveis, nenhum com 90% da receita: a dependência de inquilino não tem dado.
    assert_eq!(rule("single_property_dependence").answer, None);
    assert_eq!(
        rule("single_property_dependence").evidence["reason"],
        "no_tenant_data"
    );

    // Na carteira: as duas perguntas padrão de FII ligadas a regra.
    let app = app(&db.store, EMAIL, FakeQuotes::with_market(), "static");
    let fund = asset(&app, "FUNR11").await;
    let answered: Vec<bool> = fund["auto_answers"]
        .as_object()
        .unwrap()
        .values()
        .map(|v| v["answer"].as_bool().unwrap())
        .collect();
    assert_eq!(answered, vec![true, true]);
    assert_eq!(fund["score"], 2);
}
