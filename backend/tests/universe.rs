//! O universo da B3 fora da carteira (frente D): a renda por cota pela mesma
//! função da carteira, a rodada semanal do histórico do Yahoo e as respostas
//! automáticas do universo, sem mexer nos sujeitos da tarefa da carteira.
//! Papéis, fundos e números inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::auto_answers::AutoAnswerService;
use prumo::dividends::{DividendError, DividendEvent, DividendHistory, DividendProvider};
use prumo::domain::asset_class::AssetClass;
use prumo::domain::fundamentals::{Figure, FundReport, Vacancy};
use prumo::domain::income::today_in_brazil;
use prumo::domain::portfolio::Scope;
use prumo::domain::sector::{FundComposition, SectorSource};
use prumo::domain::strategy::yields::{RecentSource, ScenarioIncome};
use prumo::fundamentals::download::Validators;
use prumo::income::{IncomeService, UNIVERSE_PER_ROUND};
use prumo::sectors::SectorEntry;
use prumo::store::fundamentals::FundVacancy;
use prumo::store::market_income::{IncomeMarket, PaperKind};
use prumo::store::Store;
use prumo::universe_answers::{self, UniverseAnswerService, UniverseSubject};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::json;
use sqlx::PgPool;
use time::{Date, Duration, OffsetDateTime, Weekday};

fn today() -> Date {
    today_in_brazil(OffsetDateTime::now_utc())
}

fn days_ago(days: i64) -> Date {
    today() - Duration::days(days)
}

/// Os últimos `count` dias úteis (até hoje), do mais velho ao mais novo.
fn weekdays(count: usize) -> Vec<Date> {
    let mut out = Vec::new();
    let mut day = today();
    while out.len() < count {
        if !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday) {
            out.push(day);
        }
        day -= Duration::days(1);
    }
    out.reverse();
    out
}

/// Um papel no universo: 35 pregões na COTAHIST, o emissor lido agora e a
/// linha do rastreador.
async fn universe(pool: &PgPool, symbol: &str, isin: &str, kind: &str, close: Decimal) {
    let issuer = &symbol[..4];
    for day in weekdays(35) {
        sqlx::query(
            "insert into market_quotes (symbol, trade_date, isin, kind, short_name, close, traded_value, trades)
             values ($1, $2, $3, $4, $5, $6, 2000000, 100)",
        )
        .bind(symbol)
        .bind(day)
        .bind(isin)
        .bind(kind)
        .bind(format!("{issuer} FICT"))
        .bind(close)
        .execute(pool)
        .await
        .unwrap();
        // O pregão lido (a liquidez conta os pregões do mercado).
        sqlx::query(
            "insert into market_sessions (trade_date, status, attempted_at) values ($1, 'read', now())
             on conflict (trade_date) do nothing",
        )
        .bind(day)
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "insert into market_issuers (issuer, venue, fetched_at) values ($1, $2, now())
         on conflict (issuer) do update set fetched_at = excluded.fetched_at",
    )
    .bind(issuer)
    .bind(if kind == "fund" { "fund" } else { "company" })
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, sessions, computed_at)
         values ($1, $2, $3, $4, $5, $6, $7, 30, now())",
    )
    .bind(symbol)
    .bind(kind)
    .bind(issuer)
    .bind(isin)
    .bind(format!("{issuer} FICT"))
    .bind(close)
    .bind(today())
    .execute(pool)
    .await
    .unwrap();
}

/// O mesmo anúncio nas duas tabelas da B3: a da carteira (proventos
/// automáticos) e a do universo (mercado).
async fn announce(
    pool: &PgPool,
    symbol: &str,
    isin: &str,
    label: &str,
    record: Date,
    rate: Decimal,
) {
    let issuer = &symbol[..4];
    for table in ["b3_cash_announcements", "market_dividends"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "insert into {table} (issuer, isin, label, record_date, rate, pay_date)
             values ($1, $2, $3, $4, $5, $6)"
        )))
        .bind(issuer)
        .bind(isin)
        .bind(label)
        .bind(record)
        .bind(rate)
        .bind(record + Duration::days(15))
        .execute(pool)
        .await
        .unwrap();
    }
}

async fn split(pool: &PgPool, symbol: &str, isin: &str, record: Date, factor: Decimal) {
    for table in ["b3_stock_announcements", "market_stock_events"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "insert into {table} (issuer, isin, label, record_date, factor)
             values ($1, $2, 'DESDOBRAMENTO', $3, $4)"
        )))
        .bind(&symbol[..4])
        .bind(isin)
        .bind(record)
        .bind(factor)
        .execute(pool)
        .await
        .unwrap();
    }
}

/// A carteira enxerga a B3 do papel: o cadastro (ISIN) e o emissor lido.
async fn carteira_b3(pool: &PgPool, symbol: &str, isin: &str) {
    sqlx::query(
        "insert into b3_listings (ticker, issuer, isin, fetched_at) values ($1, $2, $3, now())",
    )
    .bind(symbol)
    .bind(&symbol[..4])
    .bind(isin)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into b3_issuer_fetches (issuer, fetched_at) values ($1, now())
         on conflict (issuer) do nothing",
    )
    .bind(&symbol[..4])
    .execute(pool)
    .await
    .unwrap();
}

async fn yahoo(store: &Store, provider: &str, events: Vec<(Date, Decimal)>) {
    store
        .save_dividends(
            provider,
            &DividendHistory {
                currency: "BRL".into(),
                events: events
                    .into_iter()
                    .map(|(ex_date, amount)| DividendEvent { ex_date, amount })
                    .collect(),
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
}

/// Uma carteira com um FII (pelo cadastro de sempre).
async fn hold(store: &Store, email: &str, symbol: &str) {
    let quotes = FakeQuotes::with_market();
    quotes
        .prices
        .lock()
        .unwrap()
        .insert(format!("{symbol}.SA"), (dec!(100), "BRL", "FII Ficticio"));
    let dir = tempfile_dir::Dir::new();
    let app = app(store, email, quotes, &dir.path());
    let created = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "br_reits", "symbol": symbol, "quantity": 1 }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
}

fn same(a: &ScenarioIncome, b: &ScenarioIncome) {
    let r = |d: Decimal| d.round_dp(12);
    assert_eq!(a.count, b.count);
    assert_eq!(a.windows, b.windows);
    assert_eq!(a.unit.map(r), b.unit.map(r));
    assert_eq!(r(a.unit_12m), r(b.unit_12m));
    assert_eq!(r(a.average_gross), r(b.average_gross));
    assert_eq!(r(a.recent_gross), r(b.recent_gross));
    assert_eq!(r(a.net_factor), r(b.net_factor));
    assert_eq!(a.months, b.months);
    assert_eq!(a.months_12m, b.months_12m);
    assert_eq!(a.marks, b.marks);
    assert_eq!(a.first_payment, b.first_payment);
}

#[tokio::test]
async fn the_income_per_share_is_the_same_inside_and_outside_the_portfolio() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let quotes = FakeQuotes::with_market();
    {
        let mut prices = quotes.prices.lock().unwrap();
        prices.insert("FICT11.SA".into(), (dec!(10), "BRL", "FII Ficticio"));
        prices.insert("FICT3.SA".into(), (dec!(30), "BRL", "Ficticia SA"));
    }
    let dir = tempfile_dir::Dir::new();
    let email = "mesma-renda@prumo.test";
    let app = app(&db.store, email, quotes, &dir.path());
    for (class, symbol) in [("br_reits", "FICT11"), ("br_stocks", "FICT3")] {
        let created = post(
            &app.router,
            "/api/v1/assets",
            json!({ "asset_class": class, "symbol": symbol, "quantity": 10 }),
        )
        .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    }

    // FII: 12 rendimentos mensais; desdobrou 1:2 há 200 dias (2,00 por cota
    // da época antes, 1,00 depois: na cota de hoje, 1,00 todo mês).
    let fii = "BRFICTCTF001";
    universe(&pool, "FICT11", fii, "fund", dec!(10)).await;
    carteira_b3(&pool, "FICT11", fii).await;
    for m in 0..12 {
        let record = days_ago(20 + 30 * m);
        let rate = if m >= 6 { dec!(0.20) } else { dec!(0.10) };
        announce(&pool, "FICT11", fii, "RENDIMENTO", record, rate).await;
    }
    split(&pool, "FICT11", fii, days_ago(200), dec!(100)).await;
    // O Yahoo (já em cotas de hoje): cinco anos de 1,00 por ano, menos no
    // terceiro (corte), e um centavo antes para fechar a quinta janela.
    let mut history: Vec<(Date, Decimal)> = Vec::new();
    for k in 0..5 {
        let per_month = if k == 2 { dec!(0.05) } else { dec!(0.10) };
        for m in 0..12 {
            history.push((days_ago(21 + 30 * m + 365 * k), per_month));
        }
    }
    history.push((days_ago(365 * 5 + 30), dec!(0.01)));
    yahoo(&db.store, "FICT11.SA", history).await;

    // Ação: dividendo e JCP nos 12 meses (o fator líquido sai do rótulo).
    let stock = "BRFICTACNOR3";
    universe(&pool, "FICT3", stock, "stock", dec!(30)).await;
    carteira_b3(&pool, "FICT3", stock).await;
    announce(&pool, "FICT3", stock, "DIVIDENDO", days_ago(60), dec!(1.20)).await;
    announce(
        &pool,
        "FICT3",
        stock,
        "JRS CAP PROPRIO",
        days_ago(150),
        dec!(0.80),
    )
    .await;
    yahoo(
        &db.store,
        "FICT3.SA",
        (0..4)
            .flat_map(|k| {
                [
                    (days_ago(61 + 365 * k), dec!(1.20)),
                    (days_ago(151 + 365 * k), dec!(0.80)),
                ]
            })
            .collect(),
    )
    .await;

    let now = OffsetDateTime::now_utc();
    let user = db.store.ensure_user(email).await.unwrap();
    let loaded = prumo::strategy::load(&db.store, user, &Scope::first_of(user), now)
        .await
        .unwrap();
    let inside: HashMap<String, ScenarioIncome> = loaded
        .assets
        .iter()
        .filter_map(|a| Some((a.label.clone(), a.income.clone()?)))
        .collect();

    assert_eq!(
        prumo::market::income::refresh(&db.store, now)
            .await
            .unwrap(),
        2
    );
    let outside = db
        .store
        .market_income(IncomeMarket::B3, &["FICT11".into(), "FICT3".into()])
        .await
        .unwrap();

    let fund = &outside["FICT11"];
    same(&inside["FICT11"], &fund.income);
    assert_eq!(fund.kind, PaperKind::Fund);
    assert_eq!(fund.recent_source, RecentSource::B3);
    assert_eq!(fund.income.recent_gross, dec!(1.20));
    assert_eq!(fund.income.count, 5);
    assert!(fund.history_fetched_at.is_some());

    let company = &outside["FICT3"];
    same(&inside["FICT3"], &company.income);
    assert_eq!(company.kind, PaperKind::Stock);
    // 40% de JCP a 17,5%: f = 1 − 0,4 × 0,175 = 0,93.
    assert_eq!(company.income.net_factor, dec!(0.93));
    assert!(company.income.has("short_history"));
}

/// O Yahoo de mentira: conta os pedidos, mede quantos ao mesmo tempo e falha
/// para os símbolos marcados.
#[derive(Default)]
struct CountingYahoo {
    calls: Mutex<Vec<String>>,
    running: AtomicUsize,
    peak: AtomicUsize,
    failing: Mutex<BTreeSet<String>>,
}

#[async_trait]
impl DividendProvider for CountingYahoo {
    async fn history(&self, provider_symbol: &str) -> Result<DividendHistory, DividendError> {
        let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        tokio::time::sleep(StdDuration::from_millis(5)).await;
        self.running.fetch_sub(1, Ordering::SeqCst);
        self.calls.lock().unwrap().push(provider_symbol.to_owned());
        if self.failing.lock().unwrap().contains(provider_symbol) {
            return Err(DividendError::Unavailable("falso fora do ar".into()));
        }
        Ok(DividendHistory {
            currency: "BRL".into(),
            events: vec![DividendEvent {
                ex_date: days_ago(40),
                amount: dec!(0.10),
            }],
        })
    }
}

#[tokio::test]
async fn the_weekly_universe_round_respects_validity_batch_and_rest() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    // 131 papéis no rastreador; um deles (UNIV0011) é de uma carteira.
    for i in 0..131 {
        let symbol = format!("U{i:03}11");
        sqlx::query(
            "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, sessions, computed_at)
             values ($1, 'fund', substr($1, 1, 4), 'BR' || $1, $1, 10, current_date, 30, now())",
        )
        .bind(&symbol)
        .execute(&pool)
        .await
        .unwrap();
    }
    hold(&db.store, "rodada@prumo.test", "U00011").await;
    // Um que a semana ainda cobre (lido há 6 dias) e um vencido (8 dias).
    let now = OffsetDateTime::now_utc();
    for (symbol, age) in [("U00111.SA", 6), ("U00211.SA", 8)] {
        sqlx::query(
            "insert into dividend_fetches (symbol, currency, fetched_at) values ($1, 'BRL', $2)",
        )
        .bind(symbol)
        .bind(now - Duration::days(age))
        .execute(&pool)
        .await
        .unwrap();
    }
    let yahoo = Arc::new(CountingYahoo::default());
    yahoo.failing.lock().unwrap().insert("U00311.SA".into());
    let service = IncomeService::new(
        db.store.clone(),
        Arc::clone(&yahoo) as Arc<dyn DividendProvider>,
    );

    // Rodada 1: 129 a buscar (131 menos o da carteira e o da semana), no
    // máximo 120, nunca lidos primeiro, de 4 em 4.
    let first = service.refresh_universe(now).await;
    assert_eq!(first, UNIVERSE_PER_ROUND);
    let calls: Vec<String> = yahoo.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), UNIVERSE_PER_ROUND);
    assert!(
        yahoo.peak.load(Ordering::SeqCst) <= 4,
        "{}",
        yahoo.peak.load(Ordering::SeqCst)
    );
    assert!(
        !calls.contains(&"U00011.SA".to_owned()),
        "o da carteira é da rodada diária"
    );
    assert!(
        !calls.contains(&"U00111.SA".to_owned()),
        "lido há 6 dias ainda vale"
    );
    assert!(
        !calls.contains(&"U00211.SA".to_owned()),
        "o vencido vem depois dos nunca lidos"
    );
    assert!(calls.contains(&"U00311.SA".to_owned()));

    // Rodada 2: o resto (o vencido de 8 dias entra); o que falhou descansa.
    yahoo.calls.lock().unwrap().clear();
    let second = service.refresh_universe(now).await;
    let calls: Vec<String> = yahoo.calls.lock().unwrap().clone();
    assert_eq!(second, calls.len());
    assert!(calls.contains(&"U00211.SA".to_owned()));
    assert!(
        !calls.contains(&"U00311.SA".to_owned()),
        "falhou há pouco: descansa"
    );
    assert_eq!(first + second, 131 - 2);

    // Rodada 3, no mesmo dia: nada vencido.
    yahoo.calls.lock().unwrap().clear();
    assert_eq!(service.refresh_universe(now).await, 0);
    // Uma semana depois, tudo de novo, no máximo 120.
    assert_eq!(
        service.refresh_universe(now + Duration::days(8)).await,
        UNIVERSE_PER_ROUND
    );
    // Sem provedor (fonte desligada), nada.
    assert_eq!(
        IncomeService::disabled(db.store.clone())
            .refresh_universe(now)
            .await,
        0
    );
}

/// Dois FIIs com informe da CVM: FAKE11 numa carteira, FICT11 só no universo.
async fn seed_funds(store: &Store) {
    let v = Validators::default();
    let now = OffsetDateTime::now_utc();
    let month_end =
        Date::from_calendar_date(today().year(), today().month(), 1).unwrap() - Duration::days(1);
    let report = |cnpj: &str, issuer: &str, isin: &str| FundReport {
        cnpj: cnpj.to_owned(),
        issuer: issuer.to_owned(),
        isin: isin.to_owned(),
        name: format!("FUNDO {issuer}"),
        reference_date: month_end,
        version: 1,
        net_assets: Some(dec!(1200000)),
        shares: Some(dec!(10000)),
        total_assets: Some(dec!(1300000)),
        liquid_assets: Some(dec!(50000)),
        debts: Default::default(),
    };
    store
        .save_fund_reports(
            "fund_monthly:2026",
            &[
                report("11.111.111/0001-11", "FAKE", "BRFAKECTF007"),
                report("22.222.222/0001-22", "FICT", "BRFICTCTF001"),
            ],
            &v,
            now,
        )
        .await
        .unwrap();
    let vacancy = |cnpj: &str| FundVacancy {
        cnpj: cnpj.to_owned(),
        vacancy: Vacancy {
            reference_date: month_end - Duration::days(40),
            value: Figure::known(dec!(0.05)),
            properties: 7,
        },
    };
    store
        .save_fund_vacancy(
            "fund_quarterly:2026",
            &[vacancy("11.111.111/0001-11"), vacancy("22.222.222/0001-22")],
            &v,
            now,
        )
        .await
        .unwrap();
    let entry = |code: &str, cnpj: &str| SectorEntry {
        code: code.into(),
        sector: "Tijolo".into(),
        subsector: None,
        segment: Some("Logística".into()),
        composition: FundComposition::from_shares(dec!(0.9), dec!(0.1), dec!(0)),
        fund: Some(prumo::domain::fund_issuer::FundClaim {
            cnpj: cnpj.into(),
            first_reported: today() - Duration::days(700),
            last_reported: month_end,
        }),
    };
    store
        .replace_sector_reference(
            SectorSource::CvmReits,
            &[
                entry("FAKE", "11.111.111/0001-11"),
                entry("FICT", "22.222.222/0001-22"),
            ],
            now,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn the_universe_answers_run_apart_and_answer_like_the_portfolio() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed_funds(&db.store).await;
    universe(&pool, "FAKE11", "BRFAKECTF007", "fund", dec!(100)).await;
    universe(&pool, "FICT11", "BRFICTCTF001", "fund", dec!(100)).await;
    hold(&db.store, "universo@prumo.test", "FAKE11").await;
    let now = OffsetDateTime::now_utc();

    // A tarefa de 10 minutos da carteira: os sujeitos dela não mudam com o
    // universo (só FAKE11), e ela calcula só ele.
    let portfolio = db.store.auto_answer_subjects().await.unwrap();
    assert_eq!(portfolio, vec![("FAKE11".to_owned(), AssetClass::BrReits)]);
    let carteira = AutoAnswerService::new(db.store.clone());
    let report = carteira.refresh(now).await.unwrap();
    assert!(report.ran);
    assert_eq!(report.symbols, 1);

    // O universo: só quem a carteira não calcula.
    let subjects = universe_answers::universe_subjects(&db.store)
        .await
        .unwrap();
    assert_eq!(
        subjects,
        vec![UniverseSubject::B3 {
            symbol: "FICT11".into(),
            class: AssetClass::BrReits
        }]
    );
    let service = UniverseAnswerService::new(db.store.clone()).with_pause(StdDuration::ZERO);
    let run = service.refresh(now).await.unwrap();
    assert!(run.ran);
    assert_eq!(run.symbols, 1);
    let recorded = db.store.universe_answer_run().await.unwrap();
    assert_eq!(recorded.symbols, 1);
    assert!(recorded.fingerprint.is_some());

    // FICT11 só existe no universo: o P/VP sai do fechamento da COTAHIST e a
    // liquidez dos 30 pregões dela (nenhum preço do Yahoo guardado).
    let cache = db
        .store
        .auto_answers_for(&["FICT11".into(), "FAKE11".into()])
        .await
        .unwrap();
    let rule = |symbol: &str, code: &str| {
        cache
            .iter()
            .find(|((s, r), _)| s == symbol && r.code() == code)
            .map(|(_, c)| c.answer)
            .unwrap_or_else(|| panic!("{symbol} sem {code}"))
    };
    // 100 ÷ (1.200.000 ÷ 10.000) = 0,83.
    assert_eq!(rule("FICT11", "price_to_book_below_1"), Some(true));
    assert_eq!(rule("FICT11", "liquidity_above_1m"), Some(true));
    assert_eq!(rule("FICT11", "vacancy_below_10"), Some(true));

    // O mesmo papel responde igual dentro e fora: as respostas do caminho do
    // universo para FAKE11 são as que a tarefa da carteira gravou.
    let outside = universe_answers::answer(
        &db.store,
        &UniverseSubject::B3 {
            symbol: "FAKE11".into(),
            class: AssetClass::BrReits,
        },
        today_in_brazil(now),
    )
    .await
    .unwrap();
    assert!(!outside.is_empty());
    for (r, outcome) in &outside {
        assert_eq!(rule("FAKE11", r.code()), outcome.answer, "{}", r.code());
    }

    // Sem dado novo, a rodada não roda de novo; outra réplica com a reserva
    // também não deixa.
    assert!(
        !service
            .refresh(now + Duration::minutes(30))
            .await
            .unwrap()
            .ran
    );
    sqlx::query("update universe_answer_runs set fingerprint = 'velha'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(db
        .store
        .claim_universe_answers(now, prumo::universe_answers::CLAIM_FOR)
        .await
        .unwrap()
        .is_some());
    assert!(!service.refresh(now).await.unwrap().ran);
    db.store.release_universe_answers().await.unwrap();
    assert!(service.refresh(now).await.unwrap().ran);
    // Um dia depois roda mesmo sem dado novo (a conferência).
    assert!(
        service
            .refresh(now + Duration::hours(25))
            .await
            .unwrap()
            .ran
    );
}
