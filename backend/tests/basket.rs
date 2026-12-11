//! A cesta pelos seus critérios (proposta § 4.3, `docs/estrategias.md`): a
//! régua da pessoa dentro e fora da carteira, a régua inteira de uma classe,
//! o caminho (c), o plano que nunca dá dinheiro a quem está fora, a coluna
//! "Seus critérios" do Rastreador, os números da cesta e a migração `0060`
//! sob a versão anterior.
//!
//! Fundos, tickers, respostas e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::*;
use prumo::dividends::{DividendEvent, DividendHistory};
use prumo::domain::auto_answers::{AutoRule, Outcome, Reason};
use prumo::domain::income::{today_in_brazil, IncomeKind};
use prumo::domain::market::{Kind, ScreenRow};
use prumo::domain::questionnaire::Questionnaire;
use prumo::domain::strategy::basket::polarity;
use prumo::domain::strategy::yields::{self, Payout, RecentSource, Sources, TaxOrigin};
use prumo::store::market_income::{IncomeMarket, MarketIncome, PaperKind};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

/// Como cada fundo de mentira responde às regras ligadas da pessoa.
#[derive(Clone, Copy)]
enum Answers {
    AllYes,
    /// O último "Não", o resto "Sim".
    OneNo,
    /// Metade "Sim", metade "Não".
    Half,
    AllNo,
    /// Nenhuma resposta do dado.
    Nothing,
}

struct Fund {
    symbol: &'static str,
    liquidity: Decimal,
    kind_of: &'static str,
    segment: &'static str,
    answers: Answers,
}

const FUNDS: [Fund; 8] = [
    Fund {
        symbol: "KNRI11",
        liquidity: dec!(5000000),
        kind_of: "Tijolo",
        segment: "Logistica",
        answers: Answers::AllYes,
    },
    Fund {
        symbol: "AAAA11",
        liquidity: dec!(3000000),
        kind_of: "Tijolo",
        segment: "Lajes",
        answers: Answers::AllYes,
    },
    Fund {
        symbol: "BBBB11",
        liquidity: dec!(2000000),
        kind_of: "Papel",
        segment: "Recebiveis",
        answers: Answers::OneNo,
    },
    Fund {
        symbol: "CCCC11",
        liquidity: dec!(2000000),
        kind_of: "Tijolo",
        segment: "Shoppings",
        answers: Answers::Half,
    },
    Fund {
        symbol: "DDDD11",
        liquidity: dec!(2500000),
        kind_of: "Papel",
        segment: "Recebiveis",
        answers: Answers::OneNo,
    },
    Fund {
        symbol: "EEEE11",
        liquidity: dec!(2000000),
        kind_of: "Tijolo",
        segment: "Hibrido",
        answers: Answers::AllNo,
    },
    Fund {
        symbol: "FFFF11",
        liquidity: dec!(10000),
        kind_of: "Tijolo",
        segment: "Agro",
        answers: Answers::AllYes,
    },
    Fund {
        symbol: "GGGG11",
        liquidity: dec!(2000000),
        kind_of: "Papel",
        segment: "Hedge",
        answers: Answers::Nothing,
    },
];

fn screen_row(fund: &Fund, today: Date) -> ScreenRow {
    ScreenRow {
        symbol: fund.symbol.to_owned(),
        kind: Kind::Fund,
        issuer: fund.symbol[..4].to_owned(),
        isin: format!("BR{}CTF000", &fund.symbol[..4]),
        name: format!("FII {} FICTICIO", &fund.symbol[..4]),
        price: dec!(100),
        price_date: today,
        previous_close: Some(dec!(99)),
        liquidity: Some(fund.liquidity),
        sessions: 30,
        sector: Some(fund.kind_of.to_owned()),
        subsector: None,
        segment: Some(fund.segment.to_owned()),
        values: Default::default(),
        gaps: Default::default(),
        earnings_per_share: None,
        book_value_per_share: None,
        dividends_12m: None,
        total_shares: None,
        judicial_recovery: Some(false),
    }
}

/// As regras de imóveis da régua dos testes: as duas que o checklist padrão
/// já liga e mais quatro, todas de dois lados.
const RULES: [AutoRule; 6] = [
    AutoRule::VacancyBelow10,
    AutoRule::PriceToBookBelow1,
    AutoRule::LiquidityAbove1m,
    AutoRule::MoreThan5Properties,
    AutoRule::ConsistentIncome4y,
    AutoRule::YieldVsTypeMedian,
];

/// Uma pessoa com a régua dos testes: liga as regras que faltam às perguntas
/// de imóveis ainda sem regra (como ela faria em Critérios).
async fn person(db: &Database, dir: &tempfile_dir::Dir, email: &str) -> TestApp {
    let app = app(&db.store, email, FakeQuotes::with_market(), &dir.path());
    let portfolio = get(&app.router, "/api/v1/portfolio").await;
    let questions = portfolio.body["checklists"]["real_estate"]
        .as_array()
        .unwrap()
        .clone();
    let linked: Vec<&str> = questions
        .iter()
        .filter_map(|q| q["auto_rule"].as_str())
        .collect();
    let mut missing = RULES.iter().filter(|r| !linked.contains(&r.code()));
    for q in questions.iter().filter(|q| q["auto_rule"].is_null()) {
        let Some(rule) = missing.next() else { break };
        let uri = format!("/api/v1/checklist-questions/{}", q["id"].as_str().unwrap());
        let reply = patch(&app.router, &uri, json!({ "auto_rule": rule.code() })).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    }
    assert!(missing.next().is_none(), "perguntas de imóveis de menos");
    let user = db.store.ensure_user(email).await.unwrap();
    let mine: Vec<AutoRule> = db
        .store
        .questions(user)
        .await
        .unwrap()
        .into_iter()
        .filter(|q| Questionnaire::RealEstate.contains(q.checklist))
        .filter_map(|q| q.auto_rule)
        .collect();
    for rule in RULES {
        let p = polarity(rule);
        assert!(p.can_yes && p.can_no && mine.contains(&rule), "{rule:?}");
    }
    app
}

/// Grava a resposta do cache `auto_answers` (a mesma tabela que a tarefa de
/// 10 minutos e a rodada do universo enchem).
async fn answer(pool: &sqlx::PgPool, symbol: &str, rule: AutoRule, value: bool) {
    let mut evidence =
        serde_json::to_value(Outcome::without_data(Reason::Pending).evidence).unwrap();
    evidence["reason"] = Value::Null;
    let now = OffsetDateTime::now_utc();
    sqlx::query(
        "insert into auto_answers (rule, symbol, answer, evidence, computed_at, answer_since)
         values ($1, $2, $3, $4, $5, $5)",
    )
    .bind(rule.code())
    .bind(symbol)
    .bind(value)
    .bind(evidence)
    .bind(now)
    .execute(pool)
    .await
    .unwrap();
}

async fn seed_answers(pool: &sqlx::PgPool, rules: &[AutoRule]) {
    for fund in &FUNDS {
        let n = rules.len();
        for (i, rule) in rules.iter().enumerate() {
            let value = match fund.answers {
                Answers::AllYes => Some(true),
                Answers::OneNo => Some(i + 1 < n),
                Answers::Half => Some(i % 2 == 0),
                Answers::AllNo => Some(false),
                Answers::Nothing => None,
            };
            if let Some(v) = value {
                answer(pool, fund.symbol, *rule, v).await;
            }
        }
    }
}

/// Os fundos que pagam (R$ 1,00 por janela) e o que nunca pagou, na renda
/// por cota de quem está fora (`market_income`). CCCC11 e GGGG11 ficam sem
/// linha: sem dado para dizer se pagam.
const PAYING: [&str; 4] = ["AAAA11", "BBBB11", "DDDD11", "EEEE11"];
const NEVER_PAID: &str = "FFFF11";

fn fund_income(symbol: &str, points: &[Payout], today: Date) -> MarketIncome {
    let income = yields::scenario(
        Sources {
            labeled: None,
            history: Some(points),
            history_as_of: None,
        },
        TaxOrigin::BrazilReit,
        today,
    )
    .unwrap();
    MarketIncome {
        market: IncomeMarket::B3,
        symbol: symbol.to_owned(),
        kind: PaperKind::Fund,
        income,
        recent_source: RecentSource::Yahoo,
        history_fetched_at: Some(OffsetDateTime::now_utc()),
        computed_at: OffsetDateTime::now_utc(),
    }
}

/// A renda por cota de quem está fora (`market_income`) e o histórico de
/// proventos da KNRI11, que está na carteira (R$ 1,20 por janela).
async fn seed_income(db: &Database, today: Date) {
    let points: Vec<Payout> = (0..6)
        .map(|k| Payout {
            ex_date: today - Duration::days(365 * k + 100),
            pay_date: None,
            gross: dec!(1.00),
            kind: IncomeKind::Dividend,
        })
        .collect();
    let mut rows: Vec<MarketIncome> = PAYING
        .iter()
        .map(|s| fund_income(s, &points, today))
        .collect();
    rows.push(fund_income(NEVER_PAID, &[], today));
    db.store
        .replace_market_income(
            IncomeMarket::B3,
            &[PaperKind::Stock, PaperKind::Unit, PaperKind::Fund],
            &rows,
        )
        .await
        .unwrap();
    let events = (0..6)
        .map(|k| DividendEvent {
            ex_date: today - Duration::days(365 * k + 100),
            amount: dec!(1.20),
        })
        .collect();
    db.store
        .save_dividends(
            "KNRI11.SA",
            &DividendHistory {
                currency: "BRL".into(),
                events,
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
}

/// "Informa, não recomenda": nenhuma resposta da cesta usa as palavras que
/// empurram uma escolha.
fn informs_only(text: &str) {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .collect();
    for banned in [
        "compre",
        "venda",
        "recomendado",
        "recomendados",
        "melhor",
        "melhores",
        "top",
        "oportunidade",
        "deveria",
        "garantido",
        "barato",
        "caro",
    ] {
        assert!(!words.contains(&banned), "{banned} em {text}");
    }
    for banned in [
        "vale a pena",
        "carteira ideal",
        "preco justo",
        "preço justo",
    ] {
        assert!(!lower.contains(banned), "{banned} em {text}");
    }
}

async fn create(app: &TestApp, body: Value) -> Value {
    let reply = post(&app.router, "/api/v1/assets", body).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    reply.body
}

/// FIIs 14.200 (KNRI11, meta 50%) e renda fixa 10.000 (meta 50%), com um
/// objetivo de renda.
async fn holder(db: &Database, dir: &tempfile_dir::Dir, email: &str) -> (TestApp, String) {
    let app = person(db, dir, email).await;
    let goals = put(
        &app.router,
        "/api/v1/goals",
        json!({ "targets": { "br_reits": 50, "fixed_income": 50 } }),
    )
    .await;
    assert_eq!(goals.status, StatusCode::OK, "{}", goals.text);
    create(
        &app,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 100, "score_override": 8 }),
    )
    .await;
    create(
        &app,
        json!({ "asset_class": "fixed_income", "display_name": "Tesouro Selic", "amount": 10000, "score_override": 5 }),
    )
    .await;
    let objective = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "monthly_income", "target": 500, "monthly_contribution": 1500 }),
    )
    .await;
    assert_eq!(objective.status, StatusCode::CREATED, "{}", objective.text);
    (app, objective.body["id"].as_str().unwrap().to_owned())
}

fn row<'a>(rows: &'a Value, symbol: &str) -> &'a Value {
    find(rows, "symbol", symbol)
}

fn symbols(rows: &Value) -> Vec<String> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|r| r["symbol"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn the_basket_by_your_criteria() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let today = today_in_brazil(OffsetDateTime::now_utc());
    let rows: Vec<ScreenRow> = FUNDS.iter().map(|f| screen_row(f, today)).collect();
    db.store
        .replace_market_screen(&rows, Some(today), OffsetDateTime::now_utc())
        .await
        .unwrap();
    let rules = RULES;
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    seed_answers(&pool, &rules).await;
    seed_income(&db, today).await;

    the_same_symbol_measures_the_same_inside_and_outside(&db, &dir).await;
    the_whole_ruler_of_a_class(&db, &dir, rules.len()).await;
    an_outsider_never_receives_money(&db, &dir).await;
    a_class_that_buys_nothing_passes_its_part(&db, &dir).await;
    the_basket_path(&db, &dir).await;
    the_basket_among_the_paths(&db, &dir).await;
    your_criteria_in_the_screener(&db, &dir).await;
    the_basket_settings(&db, &dir).await;
    the_criteria_sheets(&db, &dir).await;
    the_previous_version_runs_on_the_new_database(&db, &dir, &pool).await;
}

/// O mesmo símbolo tem a mesma aderência dentro e fora da carteira: a régua é
/// a mesma função sobre o mesmo cache; só a nota completa vai ao lado.
async fn the_same_symbol_measures_the_same_inside_and_outside(
    db: &Database,
    dir: &tempfile_dir::Dir,
) {
    let (inside, _) = holder(db, dir, "cesta-dentro@prumo.test").await;
    let outside = person(db, dir, "cesta-fora@prumo.test").await;
    let mine = get(&inside.router, "/api/v1/market/assets/KNRI11/criteria").await;
    let theirs = get(&outside.router, "/api/v1/market/assets/KNRI11/criteria").await;
    assert_eq!(mine.status, StatusCode::OK, "{}", mine.text);
    assert_eq!(theirs.status, StatusCode::OK, "{}", theirs.text);
    informs_only(&mine.text);
    let (a, b) = (&mine.body["criteria"], &theirs.body["criteria"]);
    for field in [
        "scale",
        "yes",
        "no",
        "no_data",
        "out_of_scale",
        "rules",
        "answered",
        "calculable_score",
        "adherence_percent",
        "coverage_percent",
        "sufficient",
    ] {
        assert_eq!(a[field], b[field], "{field}: {a} x {b}");
    }
    assert_eq!(a["adherence_percent"], 100.0, "{a}");
    assert_eq!(mine.body["in_portfolio"], true);
    assert_eq!(mine.body["needs_study"], false);
    assert!(mine.body["asset_id"].is_string());
    assert_eq!(a["full_score"], 8);
    assert_eq!(theirs.body["in_portfolio"], false);
    assert_eq!(theirs.body["needs_study"], true);
    assert_eq!(b["full_score"], Value::Null);
    // As perguntas com a resposta do dado, no texto da pessoa.
    let questions = mine.body["questions"].as_array().unwrap();
    assert!(questions.iter().any(|q| q["placement"] == "yes"));
    // As mesmas respostas (os ids das perguntas são de cada pessoa).
    let without_ids = |body: &Value| -> Vec<Value> {
        body["questions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| {
                let mut q = q.clone();
                q.as_object_mut().unwrap().remove("question_id");
                q
            })
            .collect()
    };
    assert_eq!(without_ids(&mine.body), without_ids(&theirs.body));

    // O mesmo na régua da classe e no Rastreador.
    let path = "/api/v1/strategies/candidates?class=br_reits";
    let in_ruler = get(&inside.router, path).await;
    let out_ruler = get(&outside.router, path).await;
    assert_eq!(in_ruler.status, StatusCode::OK, "{}", in_ruler.text);
    let (x, y) = (
        &row(&in_ruler.body["rows"], "KNRI11")["criteria"],
        &row(&out_ruler.body["rows"], "KNRI11")["criteria"],
    );
    assert_eq!(x["adherence_percent"], y["adherence_percent"]);
    assert_eq!(x["coverage_percent"], y["coverage_percent"]);
    let screen = json!({ "criteria": { "universe": "funds" } });
    let in_screen = post(&inside.router, "/api/v1/market/screen", screen.clone()).await;
    let out_screen = post(&outside.router, "/api/v1/market/screen", screen).await;
    let (p, q) = (
        &row(&in_screen.body["rows"], "KNRI11")["criteria"],
        &row(&out_screen.body["rows"], "KNRI11")["criteria"],
    );
    assert_eq!(p["adherence_percent"], q["adherence_percent"]);
    assert_eq!(p["in_portfolio"], true);
    assert_eq!(q["in_portfolio"], false);
}

/// A régua inteira de uma classe: pelo ticker, cada linha com o porquê.
async fn the_whole_ruler_of_a_class(db: &Database, dir: &tempfile_dir::Dir, linked: usize) {
    let (app, id) = holder(db, dir, "cesta-candidatos@prumo.test").await;
    let reply = get(&app.router, "/api/v1/strategies/candidates?class=br_reits").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    informs_only(&reply.text);
    let body = &reply.body;
    // A ordem padrão é a da regra: os membros pela posição, depois os de
    // fora pela ordem fixa da caminhada (aderência primeiro: FFFF11 só tem
    // "Sim", GGGG11 nenhuma resposta, EEEE11 só "Não"), e não pelo ticker.
    let ranked: Vec<u64> = body["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map_while(|r| r["rank"].as_u64())
        .collect();
    assert_eq!(ranked, vec![1, 2, 3, 4, 5], "{body}");
    let rest: Vec<String> = symbols(&body["rows"]).split_off(5);
    assert_eq!(rest, ["FFFF11", "GGGG11", "EEEE11"], "{body}");
    assert_eq!(body["total"], 8);
    assert_eq!(body["matched"], 8);
    assert_eq!(body["settings"]["basket_size"], 5);
    assert!(body["criteria_count"].as_u64().unwrap() >= linked as u64);
    assert_eq!(body["income_objective"], false);
    let rows = &body["rows"];
    assert_eq!(
        row(rows, "EEEE11")["excluded_reason"],
        "negative_calculable_score"
    );
    assert_eq!(row(rows, "FFFF11")["excluded_reason"], "low_liquidity");
    assert_eq!(row(rows, "GGGG11")["excluded_reason"], "insufficient_data");
    assert_eq!(row(rows, "GGGG11")["criteria"]["sufficient"], false);
    // Cinco membros: KNRI11 (na carteira) antes de AAAA11 no empate; os dois
    // de "Recebiveis" cabem no teto de 2 por segmento.
    let members: Vec<&Value> = rows
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["selected"] == true)
        .collect();
    assert_eq!(members.len(), 5, "{rows}");
    assert_eq!(body["members"], 5);
    assert_eq!(body["incomplete"], false);
    assert_eq!(row(rows, "KNRI11")["rank"], 1);
    assert_eq!(row(rows, "AAAA11")["rank"], 2);
    for m in &members {
        assert_eq!(m["weight_percent"], 20.0);
        assert_eq!(m["status"], "selected");
        assert_eq!(m["needs_study"], m["in_portfolio"] == false);
    }
    assert_eq!(row(rows, "EEEE11")["weight_percent"], Value::Null);
    // A renda por cota de quem está fora vem de `market_income`.
    let aaaa = row(rows, "AAAA11");
    assert_eq!(aaaa["income_pending"], false, "{aaaa}");
    assert!(aaaa["yield_percent"].as_f64().unwrap() > 0.0);
    assert_eq!(row(rows, "GGGG11")["income_pending"], true);
    // Se paga proventos: a regra única, ao lado do motivo de fora.
    assert_eq!(aaaa["payer"], "pays");
    assert_eq!(row(rows, "KNRI11")["payer"], "pays");
    assert_eq!(row(rows, NEVER_PAID)["payer"], "never_paid");
    assert_eq!(row(rows, "CCCC11")["payer"], "unknown");
    assert_eq!(row(rows, "GGGG11")["payer"], "unknown");
    // Sem objetivo de renda, quem não paga ainda entra na cesta.
    assert_eq!(row(rows, "CCCC11")["selected"], true);
    the_ruler_filters(&app, body).await;

    // Com o objetivo de renda; o objetivo de outro é 404; "Todas" mede junto.
    let with = get(
        &app.router,
        &format!("/api/v1/strategies/candidates?class=br_reits&objective_id={id}"),
    )
    .await;
    assert_eq!(with.status, StatusCode::OK, "{}", with.text);
    assert_eq!(with.body["income_objective"], true);
    // No objetivo de renda, quem não tem dado de provento sai da cesta, com
    // o motivo dito; a linha continua na régua.
    let cccc = row(&with.body["rows"], "CCCC11");
    assert_eq!(cccc["excluded_reason"], "no_income_data", "{cccc}");
    assert_eq!(cccc["payer"], "unknown");
    assert_eq!(with.body["members"], 4);
    assert!(with.body["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["selected"] == true)
        .all(|r| r["payer"] == "pays"));
    let stranger = get(
        &app.router,
        &format!(
            "/api/v1/strategies/candidates?class=br_reits&objective_id={}",
            Uuid::new_v4()
        ),
    )
    .await;
    assert_eq!(stranger.status, StatusCode::NOT_FOUND);
    let all = get(
        &app.router,
        "/api/v1/portfolios/all/strategies/candidates?class=br_reits",
    )
    .await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    assert_eq!(row(&all.body["rows"], "KNRI11")["in_portfolio"], true);
    let missing = get(&app.router, "/api/v1/strategies/candidates").await;
    assert_eq!(missing.status, StatusCode::UNPROCESSABLE_ENTITY);
    // Classe sem régua: todos de fora da cesta, com o motivo.
    let fixed = get(
        &app.router,
        "/api/v1/strategies/candidates?class=fixed_income",
    )
    .await;
    assert_eq!(fixed.status, StatusCode::OK, "{}", fixed.text);
    assert_eq!(fixed.body["members"], 0);
    assert_eq!(
        fixed.body["rows"][0]["excluded_reason"],
        "no_calculable_score"
    );
}

/// Os filtros da régua (combinados com E, em memória) e as contagens dos
/// chips, sobre a classe inteira.
async fn the_ruler_filters(app: &TestApp, whole: &Value) {
    let ruler = |query: &'static str| {
        let router = app.router.clone();
        async move {
            let uri = format!("/api/v1/strategies/candidates?class=br_reits&{query}");
            let reply = get(&router, &uri).await;
            assert_eq!(reply.status, StatusCode::OK, "{query}: {}", reply.text);
            assert_eq!(reply.body["total"], 8, "{query}");
            reply.body
        }
    };
    let rows = whole["rows"].as_array().unwrap();
    let count = |keep: &dyn Fn(&Value) -> bool| rows.iter().filter(|r| keep(r)).count();
    let without_no =
        |r: &Value| r["criteria"]["no"] == 0 || r["selected"] == true || r["in_portfolio"] == true;
    let paying = |r: &Value| r["payer"] == "pays" || r["payer"] == "young";
    let facets = &whole["facets"];
    assert_eq!(facets["total"], 8);
    assert_eq!(facets["members"], 5);
    assert_eq!(facets["in_portfolio"], 1);
    assert_eq!(facets["without_no"], count(&without_no));
    assert_eq!(facets["paying"], count(&paying));
    // O que `answers=without_no` tira: só EEEE11 (só "Não", e paga); todo
    // fundo tem régua.
    assert_eq!(
        facets["answers_out"],
        json!({ "with_no": 1, "no_criteria": 0 })
    );
    assert_eq!(
        facets["answers_out_paying"],
        json!({ "with_no": 1, "no_criteria": 0 })
    );
    assert_eq!(
        facets["reasons"],
        json!([{ "key": "insufficient_data", "count": 1 },
               { "key": "low_liquidity", "count": 1 },
               { "key": "negative_calculable_score", "count": 1 }])
    );

    // Sem nenhum "Não": o membro com um "Não" continua à vista; quem só tem
    // "Não" e não é membro nem da carteira sai.
    let clean = ruler("answers=without_no").await;
    assert_eq!(clean["matched"], facets["without_no"]);
    assert_eq!(
        clean["facets"], *facets,
        "as contagens não mudam com o filtro"
    );
    let bbbb = row(&clean["rows"], "BBBB11");
    assert_eq!(bbbb["criteria"]["no"], 1, "{bbbb}");
    assert_eq!(bbbb["selected"], true);
    assert!(!symbols(&clean["rows"]).contains(&"EEEE11".to_owned()));
    // Pagam proventos: sem exceção para membro ou carteira.
    let payers = ruler("payer=paying").await;
    assert_eq!(payers["matched"], facets["paying"]);
    assert!(payers["rows"].as_array().unwrap().iter().all(paying));
    assert!(!symbols(&payers["rows"]).contains(&"CCCC11".to_owned()));
    // Na carteira ou fora.
    assert_eq!(symbols(&ruler("holding=in").await["rows"]), ["KNRI11"]);
    let out = ruler("holding=out").await;
    assert_eq!(out["matched"], 7);
    assert!(out["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["in_portfolio"] == false));
    // Membros ("A cesta de hoje"), pela posição; e os de fora.
    let members = ruler("status=members").await;
    assert_eq!(members["matched"], 5);
    assert_eq!(symbols(&members["rows"])[..2], ["KNRI11", "AAAA11"]);
    let excluded = ruler("status=excluded&sort=symbol").await;
    assert_eq!(symbols(&excluded["rows"]), ["EEEE11", "FFFF11", "GGGG11"]);
    // Um motivo; o texto no ticker ou no nome, sem diferenciar maiúscula.
    assert_eq!(
        symbols(&ruler("reason=low_liquidity").await["rows"]),
        ["FFFF11"]
    );
    assert_eq!(symbols(&ruler("q=bBbB").await["rows"]), ["BBBB11"]);
    assert_eq!(symbols(&ruler("q=dddd%20fict").await["rows"]), ["DDDD11"]);
    // Pelo ticker.
    let by_symbol = symbols(&ruler("sort=symbol").await["rows"]);
    let mut sorted = by_symbol.clone();
    sorted.sort();
    assert_eq!(by_symbol, sorted);
    // Combinados com E, e a página depois dos filtros.
    let both = ruler("answers=without_no&holding=out&payer=paying").await;
    for r in both["rows"].as_array().unwrap() {
        assert!(
            without_no(r) && paying(r) && r["in_portfolio"] == false,
            "{r}"
        );
    }
    let page = ruler("status=members&page=2&page_size=2").await;
    assert_eq!(page["matched"], 5);
    let ranks: Vec<u64> = page["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["rank"].as_u64().unwrap())
        .collect();
    assert_eq!(ranks, [3, 4]);
    // Valor fora da lista e parâmetro desconhecido: 422. O `order` de antes
    // saiu (virou `sort`).
    for query in [
        "answers=some",
        "reason=nope",
        "order=rule",
        "order=adherence",
        "colour=red",
        "sort=adherence&direction=up",
        "direction=desc",
    ] {
        let uri = format!("/api/v1/strategies/candidates?class=br_reits&{query}");
        let reply = get(&app.router, &uri).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
    }
    let unknown = get(
        &app.router,
        "/api/v1/strategies/candidates?class=br_reits&sort=preco",
    )
    .await;
    assert_eq!(
        unknown.body["detail"], "Valor desconhecido em sort: preco.",
        "{}",
        unknown.text
    );
    the_ruler_sorts_before_the_page(app, whole).await;
}

/// `sort` e `direction` na régua: a ordem vale sobre a classe inteira, antes
/// da página (a página 2 continua a 1); sem dado no fim nos dois sentidos; o
/// empate fica na ordem da regra.
async fn the_ruler_sorts_before_the_page(app: &TestApp, whole: &Value) {
    let ruler = |query: String| {
        let router = app.router.clone();
        async move {
            let uri = format!("/api/v1/strategies/candidates?class=br_reits&{query}");
            let reply = get(&router, &uri).await;
            assert_eq!(reply.status, StatusCode::OK, "{query}: {}", reply.text);
            reply.body
        }
    };
    let adherence = |r: &Value| r["criteria"]["adherence_percent"].as_f64();
    let yield_of = |r: &Value| r["yield_percent"].as_f64();
    // A régua inteira na ordem da regra (a padrão), reordenada de forma
    // estável, com o vazio no fim: o que o servidor tem de devolver.
    let expected = |value: &dyn Fn(&Value) -> Option<f64>, desc: bool| {
        let mut rows = whole["rows"].as_array().unwrap().clone();
        rows.sort_by(|a, b| match (value(a), value(b)) {
            (Some(x), Some(y)) if desc => y.total_cmp(&x),
            (Some(x), Some(y)) => x.total_cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });
        symbols(&Value::Array(rows))
    };
    for (direction, desc) in [("desc", true), ("asc", false)] {
        let all = ruler(format!("sort=adherence&direction={direction}")).await;
        assert_eq!(
            symbols(&all["rows"]),
            expected(&adherence, desc),
            "{direction}"
        );
        // Página de 3: a 2 começa onde a 1 parou, sobre a classe inteira.
        let first = ruler(format!("sort=adherence&direction={direction}&page_size=3")).await;
        let second = ruler(format!(
            "sort=adherence&direction={direction}&page_size=3&page=2"
        ))
        .await;
        let pages: Vec<String> = symbols(&first["rows"])
            .into_iter()
            .chain(symbols(&second["rows"]))
            .collect();
        assert_eq!(pages, symbols(&all["rows"])[..6], "{direction}");
        // Rendimento: quem não tem o número fica no fim nos dois sentidos.
        let yields = ruler(format!("sort=yield&direction={direction}")).await;
        assert_eq!(
            symbols(&yields["rows"]),
            expected(&yield_of, desc),
            "{direction}"
        );
        let values: Vec<Option<f64>> = yields["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(yield_of)
            .collect();
        let first_empty = values.iter().position(Option::is_none).unwrap();
        assert!(
            values[first_empty..].iter().all(Option::is_none),
            "{values:?}"
        );
        assert!(symbols(&yields["rows"])[first_empty..].contains(&"GGGG11".to_owned()));
    }
    // Sem `direction`, número abre do maior; a regra ao contrário é a padrão
    // de trás para a frente.
    let opened = ruler("sort=adherence".to_owned()).await;
    assert_eq!(symbols(&opened["rows"]), expected(&adherence, true));
    let mut reversed = symbols(&whole["rows"]);
    reversed.reverse();
    let backwards = ruler("sort=rule&direction=desc".to_owned()).await;
    assert_eq!(symbols(&backwards["rows"]), reversed);
    assert_eq!(
        symbols(&ruler("sort=rule".to_owned()).await["rows"]),
        symbols(&whole["rows"])
    );
}

/// Ativo de fora nunca aparece em `items` do plano: só os membros que já
/// estão na carteira recebem; os de fora vão para `study`, sem valor.
async fn an_outsider_never_receives_money(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = holder(db, dir, "cesta-plano@prumo.test").await;
    let portfolio = get(&app.router, "/api/v1/portfolio").await;
    let held: Vec<String> = portfolio.body["assets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap().to_owned())
        .collect();
    let plan = post(
        &app.router,
        "/api/v1/plans",
        json!({ "amount": 2000, "strategy": { "kind": "basket", "objective_id": id,
                "classes": [{ "asset_class": "br_reits", "share": "100" }] } }),
    )
    .await;
    assert_eq!(plan.status, StatusCode::OK, "{}", plan.text);
    informs_only(&plan.text);
    let items = plan.body["items"].as_array().unwrap();
    assert!(!items.is_empty(), "{}", plan.text);
    let study = symbols(&plan.body["study"]);
    assert!(!study.is_empty());
    assert!(!study.contains(&"KNRI11".to_owned()));
    for item in items {
        assert!(held.contains(&item["asset_id"].as_str().unwrap().to_owned()));
        assert!(!study.contains(&item["symbol"].as_str().unwrap_or_default().to_owned()));
    }
    for s in plan.body["study"].as_array().unwrap() {
        assert_eq!(s["needs_study"], true);
        assert!(s.get("value").is_none() && s.get("quantity").is_none());
    }
    assert_eq!(plan.body["strategy"]["kind"], "basket");
    let members: Vec<String> = plan.body["strategy"]["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect();
    assert!(members.contains(&"KNRI11".to_owned()));
    assert!(study.iter().all(|s| members.contains(s)));

    // O aporte registrado com a cesta guarda os membros do dia.
    let knri = held
        .iter()
        .find(|id| find(&portfolio.body["assets"], "id", id)["symbol"] == "KNRI11")
        .unwrap();
    let recorded = post(
        &app.router,
        "/api/v1/contributions",
        json!({ "amount": 142, "items": [{ "asset_id": knri, "quantity": 1, "unit_price": 142 }],
                "strategy": { "kind": "basket", "objective_id": id,
                              "classes": [{ "asset_class": "br_reits", "share": "100" }] } }),
    )
    .await;
    assert_eq!(recorded.status, StatusCode::CREATED, "{}", recorded.text);
    let history = get(&app.router, "/api/v1/contributions").await;
    let kept = find(&history.body, "id", recorded.body["id"].as_str().unwrap());
    assert_eq!(kept["strategy"]["kind"], "basket");
    assert!(kept["strategy"]["symbols"]
        .as_array()
        .unwrap()
        .contains(&json!("AAAA11")));
    // A escolha da cesta guarda as classes.
    let chosen = put(
        &app.router,
        &format!("/api/v1/objectives/{id}/strategy"),
        json!({ "kind": "basket", "classes": [{ "asset_class": "br_reits", "share": 100 }] }),
    )
    .await;
    assert_eq!(chosen.status, StatusCode::OK, "{}", chosen.text);
}

/// A parte de uma classe que não compra nenhum membro da carteira passa para
/// as outras classes da cesta, com o aviso (classe, parte, motivo e destino);
/// se nenhuma compra, fica de fora, com um aviso por classe.
async fn a_class_that_buys_nothing_passes_its_part(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = holder(db, dir, "cesta-parte@prumo.test").await;
    let plan_of = |reits: &str, fixed: &str| {
        json!({ "amount": 2000, "strategy": { "kind": "basket", "objective_id": id,
                "classes": [{ "asset_class": "br_reits", "share": reits },
                            { "asset_class": "fixed_income", "share": fixed }] } })
    };
    // Renda Fixa não tem membro da cesta na carteira (o Tesouro Selic não tem
    // régua): os R$ 1.000 dela vão para os FIIs, e a KNRI11 (R$ 142) leva 14
    // cotas em vez de 7, sem os R$ 1.000 sem destino.
    let plan = post(&app.router, "/api/v1/plans", plan_of("50", "50")).await;
    assert_eq!(plan.status, StatusCode::OK, "{}", plan.text);
    informs_only(&plan.text);
    let notice = plan.body["notices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["code"] == "basket_part_moved")
        .unwrap_or_else(|| panic!("sem aviso: {}", plan.text));
    assert_eq!(notice["asset_class"], "fixed_income");
    assert_eq!(notice["amount"], 1000.0);
    assert_eq!(notice["reason"], "no_member_in_portfolio");
    assert_eq!(notice["to"], json!(["br_reits"]));
    assert!(!plan.body["notices"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["code"] == "class_blocked"));
    assert_eq!(plan.body["invested"], 1988.0);
    assert_eq!(plan.body["change"], 12.0);
    assert_eq!(plan.body["unallocated"], 0.0);
    assert_eq!(plan.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(plan.body["items"][0]["symbol"], "KNRI11");

    // R$ 100 dos FIIs não compram uma KNRI11 e Renda Fixa não tem membro:
    // nenhuma classe compra, e cada uma diz por quê.
    let none = post(&app.router, "/api/v1/plans", plan_of("5", "95")).await;
    assert_eq!(none.status, StatusCode::OK, "{}", none.text);
    assert!(none.body["items"].as_array().unwrap().is_empty());
    let moved: Vec<&Value> = none.body["notices"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["code"] == "basket_part_moved")
        .collect();
    assert_eq!(moved.len(), 2, "{}", none.text);
    let reits = moved
        .iter()
        .find(|n| n["asset_class"] == "br_reits")
        .unwrap();
    assert_eq!(reits["reason"], "price_above_part");
    assert_eq!(reits["symbols"], json!(["KNRI11"]));
    assert_eq!(reits["unit_price"], 142.0);
    assert_eq!(reits["amount"], 100.0);
    assert!(moved.iter().all(|n| n["to"] == json!([])));
}

/// A cesta é um caminho do "O mesmo valor em cada caminho": com as classes
/// que servem à cesta (pela meta) ou as do seletor, antes do sob medida, e
/// só os membros da carteira recebem.
async fn the_basket_among_the_paths(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = holder(db, dir, "cesta-caminhos@prumo.test").await;
    let reply = post(
        &app.router,
        "/api/v1/plans/paths",
        json!({ "amount": 2000 }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    informs_only(&reply.text);
    let paths = reply.body["paths"].as_array().unwrap();
    let kinds: Vec<&str> = paths
        .iter()
        .map(|p| p["strategy"]["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds.first(), Some(&"balanced"));
    assert_eq!(kinds.last(), Some(&"basket"), "{kinds:?}");
    let basket = paths.last().unwrap();
    assert_eq!(
        basket["strategy"]["classes"],
        json!([{ "asset_class": "br_reits", "share": 100.0 }])
    );
    assert_eq!(basket["custom"], false);
    let effect = &basket["goal_effect"];
    // Só a KNRI11 (da carteira) recebe: 14 cotas de R$ 142.
    assert_eq!(effect["invested"], 1988.0);
    for class in effect["classes"].as_array().unwrap() {
        let added = class["added"].as_f64().unwrap();
        assert!(
            class["asset_class"] == "br_reits" || added == 0.0,
            "{class}"
        );
    }
    assert!(effect["income_added"].as_f64().unwrap() >= 0.0);

    // As classes do seletor e o objetivo; a cesta vem antes do sob medida.
    let chosen = post(
        &app.router,
        "/api/v1/plans/paths",
        json!({ "amount": 2000, "objective_id": id,
                "basket": [{ "asset_class": "br_reits", "share": "50" },
                           { "asset_class": "fixed_income", "share": "50" }],
                "mix": [{ "asset_class": "br_reits", "share": "60" },
                        { "asset_class": "fixed_income", "share": "40" }] }),
    )
    .await;
    assert_eq!(chosen.status, StatusCode::OK, "{}", chosen.text);
    let paths = chosen.body["paths"].as_array().unwrap();
    let at = paths
        .iter()
        .position(|p| p["strategy"]["kind"] == "basket")
        .unwrap();
    assert_eq!(paths[at + 1]["custom"], true, "{}", chosen.text);
    assert_eq!(
        paths[at]["strategy"]["classes"].as_array().unwrap().len(),
        2
    );
    // Renda Fixa sem membro: a parte dela foi para os FIIs também aqui.
    assert_eq!(paths[at]["goal_effect"]["invested"], 1988.0);

    let stranger = post(
        &app.router,
        "/api/v1/plans/paths",
        json!({ "amount": 2000, "objective_id": Uuid::new_v4() }),
    )
    .await;
    assert_eq!(stranger.status, StatusCode::NOT_FOUND);
}

/// O caminho (c) ao lado dos outros: o cenário conta os membros de fora, a
/// compra só tem ativos da carteira.
async fn the_basket_path(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, id) = holder(db, dir, "cesta-caminho@prumo.test").await;
    let reply = get(
        &app.router,
        &format!("/api/v1/objectives/{id}/strategies?basket=br_reits%3A100"),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    informs_only(&reply.text);
    let strategies = reply.body["strategies"].as_array().unwrap();
    let basket = strategies.iter().find(|s| s["kind"] == "basket").unwrap();
    assert_eq!(basket["custom"], true);
    let entry = &basket["basket"];
    // CCCC11, sem dado de provento, sai da cesta do objetivo de renda.
    assert_eq!(entry["in_portfolio"], 1, "{entry}");
    assert_eq!(entry["outside"], 3);
    assert_eq!(entry["classes"][0]["asset_class"], "br_reits");
    assert_eq!(entry["classes"][0]["members"].as_array().unwrap().len(), 4);
    let buys = symbols(&basket["buys"]);
    assert_eq!(buys, vec!["KNRI11".to_owned()]);
    assert!(strategies
        .iter()
        .filter(|s| s["kind"] != "basket")
        .all(|s| s["basket"].is_null()));
    let bad = get(
        &app.router,
        &format!("/api/v1/objectives/{id}/strategies?basket=br_reits%3A60"),
    )
    .await;
    assert_eq!(bad.body["code"], "shares_must_sum_100");
}

/// "Seus critérios" no Rastreador: a tabela abre pelo ticker, o título é a
/// contagem, e os mínimos e a ordem só valem quando a pessoa pede.
async fn your_criteria_in_the_screener(db: &Database, dir: &tempfile_dir::Dir) {
    let app = person(db, dir, "cesta-rastreador@prumo.test").await;
    let all = post(
        &app.router,
        "/api/v1/market/screen",
        json!({ "criteria": { "universe": "funds" } }),
    )
    .await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    informs_only(&all.text);
    let order = symbols(&all.body["rows"]);
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(order, sorted, "pelo ticker");
    assert_eq!(all.body["total"], 8);
    assert_eq!(all.body["facets"]["universe"], 8);
    assert!(all.body["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["criteria"].is_object()));

    let min = post(
        &app.router,
        "/api/v1/market/screen",
        json!({ "criteria": { "universe": "funds", "adherence_min": 60, "coverage_min": 50 },
                "page": 1, "page_size": 2 }),
    )
    .await;
    assert_eq!(min.status, StatusCode::OK, "{}", min.text);
    // Fora: EEEE11 (0%), GGGG11 (sem dado) e CCCC11 (metade).
    assert_eq!(min.body["total"], 5, "{}", min.text);
    assert_eq!(symbols(&min.body["rows"]), vec!["AAAA11", "BBBB11"]);
    assert_eq!(min.body["facets"]["universe"], 8);

    let by = post(
        &app.router,
        "/api/v1/market/screen",
        json!({ "criteria": { "universe": "funds", "sort": "criteria", "direction": "asc" } }),
    )
    .await;
    assert_eq!(by.status, StatusCode::OK, "{}", by.text);
    assert_eq!(by.body["rows"][0]["symbol"], "EEEE11");
    assert_eq!(by.body["total"], 8);

    let wrong = post(
        &app.router,
        "/api/v1/market/screen",
        json!({ "criteria": { "universe": "funds", "adherence_min": 101 } }),
    )
    .await;
    assert_eq!(wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
}

/// Os números da cesta são da pessoa, e mudam a caminhada.
async fn the_basket_settings(db: &Database, dir: &tempfile_dir::Dir) {
    let (app, _) = holder(db, dir, "cesta-numeros@prumo.test").await;
    let first = get(&app.router, "/api/v1/settings/strategy").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(
        first.body,
        json!({ "basket_size": 5, "min_liquidity": 1000000.0, "max_per_segment": 2 })
    );
    let saved = put(
        &app.router,
        "/api/v1/settings/strategy",
        json!({ "basket_size": 4, "min_liquidity": "2100000", "max_per_segment": 1 }),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(saved.body["basket_size"], 4);
    let again = get(&app.router, "/api/v1/settings/strategy").await;
    assert_eq!(again.body, saved.body);
    // Com 2,1 milhões, os de 2 milhões saem; um por segmento: DDDD11 (mais
    // líquido) fica com "Recebiveis" e BBBB11 sairia pelo segmento.
    let ruler = get(&app.router, "/api/v1/strategies/candidates?class=br_reits").await;
    let rows = &ruler.body["rows"];
    assert_eq!(ruler.body["members"], 3, "{rows}");
    assert_eq!(ruler.body["incomplete"], false);
    assert_eq!(row(rows, "BBBB11")["excluded_reason"], "low_liquidity");
    assert_eq!(row(rows, "DDDD11")["selected"], true);
    let loose = put(
        &app.router,
        "/api/v1/settings/strategy",
        json!({ "basket_size": 4, "min_liquidity": 2000000, "max_per_segment": 1 }),
    )
    .await;
    assert_eq!(loose.status, StatusCode::OK, "{}", loose.text);
    let ruler = get(&app.router, "/api/v1/strategies/candidates?class=br_reits").await;
    let rows = &ruler.body["rows"];
    assert_eq!(ruler.body["members"], 4, "{rows}");
    assert_eq!(row(rows, "BBBB11")["status"], "skipped");
    assert_eq!(
        row(rows, "BBBB11")["skipped_reason"],
        json!({ "code": "segment_full", "segment": "Papel · Recebiveis" })
    );
    assert_eq!(row(rows, "CCCC11")["selected"], true);
    // A ordem da regra: os membros pela posição, depois o pulado, depois os
    // de fora (cada grupo pela ordem fixa da caminhada).
    assert_eq!(
        symbols(rows),
        ["KNRI11", "AAAA11", "DDDD11", "CCCC11", "BBBB11", "FFFF11", "GGGG11", "EEEE11"]
    );
    // A regra "só para ver": a consulta monta a cesta sem gravar.
    let preview = get(
        &app.router,
        "/api/v1/strategies/candidates?class=br_reits&basket_size=4&min_liquidity=2100000&max_per_segment=1",
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert_eq!(preview.body["preview"], true);
    assert_eq!(preview.body["members"], 3);
    assert_eq!(
        row(&preview.body["rows"], "BBBB11")["excluded_reason"],
        "low_liquidity"
    );
    let kept = get(&app.router, "/api/v1/settings/strategy").await;
    assert_eq!(kept.body["min_liquidity"], 2000000.0, "a prévia não grava");
    assert_eq!(ruler.body["preview"], false);
    for bad in [
        "basket_size=4",
        "basket_size=4&min_liquidity=0",
        "basket_size=11&min_liquidity=0&max_per_segment=2",
        "basket_size=5&min_liquidity=-1&max_per_segment=2",
        "basket_size=x&min_liquidity=0&max_per_segment=2",
    ] {
        let reply = get(
            &app.router,
            &format!("/api/v1/strategies/candidates?class=br_reits&{bad}"),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
    for bad in [
        json!({ "basket_size": 11, "min_liquidity": 0, "max_per_segment": 2 }),
        json!({ "basket_size": 5, "min_liquidity": -1, "max_per_segment": 2 }),
        json!({ "basket_size": 5, "min_liquidity": "0.001", "max_per_segment": 2 }),
        json!({ "basket_size": 5, "min_liquidity": 0, "max_per_segment": 0 }),
        json!({ "basket_size": 5, "min_liquidity": 0 }),
        json!({ "basket_size": 5, "min_liquidity": 0, "max_per_segment": 2, "top": 1 }),
    ] {
        let reply = put(&app.router, "/api/v1/settings/strategy", bad.clone()).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
}

/// A ficha "Seus critérios" de qualquer ativo, na B3 e nos EUA.
async fn the_criteria_sheets(db: &Database, dir: &tempfile_dir::Dir) {
    let app = person(db, dir, "cesta-ficha@prumo.test").await;
    let fund = get(&app.router, "/api/v1/market/assets/bbbb11/criteria").await;
    assert_eq!(fund.status, StatusCode::OK, "{}", fund.text);
    assert_eq!(fund.body["symbol"], "BBBB11");
    assert_eq!(fund.body["criteria"]["scale"], "real_estate");
    assert_eq!(fund.body["criteria"]["no"], 1);
    assert!(fund.body["manual_questions"].as_u64().unwrap() > 0);
    let unknown = get(&app.router, "/api/v1/market/assets/ZZZZ11/criteria").await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    let us = get(&app.router, "/api/v1/market/us/FAKE/criteria").await;
    assert_eq!(us.status, StatusCode::OK, "{}", us.text);
    assert_eq!(us.body["market"], "us");
    assert_eq!(us.body["asset_class"], "intl_stocks");
    assert_eq!(us.body["needs_study"], true);
    assert_eq!(us.body["criteria"]["scale"], "stocks");
    let reit = get(
        &app.router,
        "/api/v1/market/us/FAKE/criteria?class=us_reits",
    )
    .await;
    assert_eq!(reit.body["criteria"]["scale"], "real_estate");
    let wrong = get(
        &app.router,
        "/api/v1/market/us/FAKE/criteria?class=br_reits",
    )
    .await;
    assert_eq!(wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
}

/// A versão anterior não conhece `strategy_settings` nem os símbolos da
/// cesta: as consultas dela (copiadas como estavam) continuam valendo sobre o
/// banco da `0060`, e apagar a pessoa leva os números da cesta junto.
async fn the_previous_version_runs_on_the_new_database(
    db: &Database,
    dir: &tempfile_dir::Dir,
    pool: &sqlx::PgPool,
) {
    let email = "cesta-versao-anterior@prumo.test";
    let (app, _) = holder(db, dir, email).await;
    put(
        &app.router,
        "/api/v1/settings/strategy",
        json!({ "basket_size": 4, "min_liquidity": 0, "max_per_segment": 2 }),
    )
    .await;
    let user = db.store.ensure_user(email).await.unwrap();

    // O `strategy_params` que a versão anterior lê, com o struct dela.
    #[derive(serde::Deserialize, Default)]
    struct ShareJson {
        asset_class: String,
        #[allow(dead_code)]
        share: Decimal,
    }
    #[derive(serde::Deserialize, Default)]
    struct ParamsJson {
        #[serde(default)]
        classes: Vec<ShareJson>,
    }
    let params: Vec<(Option<String>, Option<Value>)> = sqlx::query_as(
        "select strategy_kind, strategy_params from contributions where strategy_kind = 'basket'",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(!params.is_empty());
    for (kind, value) in params {
        assert_eq!(kind.as_deref(), Some("basket"));
        let parsed: ParamsJson =
            serde_json::from_value(value.unwrap_or(Value::Null)).unwrap_or_default();
        assert_eq!(parsed.classes[0].asset_class, "br_reits");
    }
    // O Rastreador da versão anterior: as colunas de sempre.
    let (count,): (i64,) =
        sqlx::query_as("select count(*) from market_screen where kind = any($1)")
            .bind(vec!["fund".to_owned()])
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(count, 8);
    // Apagar a pessoa (como sempre): os números da cesta vão junto.
    let (before,): (i64,) =
        sqlx::query_as("select count(*) from strategy_settings where user_id = $1")
            .bind(user)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(before, 1);
    sqlx::query("delete from users where id = $1")
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
    let (after,): (i64,) =
        sqlx::query_as("select count(*) from strategy_settings where user_id = $1")
            .bind(user)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(after, 0);
}
