//! O ETF da B3 na régua (proposta de Metas § 6.7, frente F): todos os ETFs da
//! lista da B3 ganham respostas automáticas e renda por cota, não só os de
//! alguma carteira. O de fora responde, regra a regra, como o mesmo ETF
//! cadastrado sem escolha de tipo; o que ainda não tem o CNPJ fica com
//! `etf_data_pending`. Fundos, códigos e números inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use async_trait::async_trait;
use axum::http::StatusCode;
use common::*;
use prumo::auto_answers::AutoAnswerService;
use prumo::dividends::{DividendError, DividendEvent, DividendHistory, DividendProvider};
use prumo::domain::asset_class::AssetClass;
use prumo::domain::auto_answers::{AutoRule, Outcome, Reason, ETF_RULES};
use prumo::domain::etf_metrics::PortfolioStats;
use prumo::domain::market::{EtfSession, Kind, ScreenRow};
use prumo::domain::questionnaire::EtfType;
use prumo::domain::questionnaire::Questionnaire;
use prumo::etf_data::b3::{EtfDetail, EtfKind, ListedEtf};
use prumo::etf_data::cvm::{CdaFund, CvmFund};
use prumo::income::{IncomeService, UNIVERSE_PER_ROUND};
use prumo::market::income::refresh_etfs;
use prumo::quotes::Quote;
use prumo::store::market_income::{IncomeMarket, PaperKind};
use prumo::store::Store;
use prumo::universe_answers::{
    answer, b3_etfs, universe_subjects, OutsideEtf, UniverseAnswerService, UniverseSubject,
};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use time::macros::date;
use time::{Date, Duration, OffsetDateTime};

/// Os ETFs fictícios: um de Ibovespa e um de S&P 500 (alimentador) com CNPJ,
/// um de cripto ainda sem o detalhe da B3 e um de futuro de ouro (que não cabe
/// em classe nenhuma, mesmo com "B3" no nome).
const LIST: [(&str, EtfKind, &str, Option<&str>); 4] = [
    (
        "FICB",
        EtfKind::Equity,
        "FICTICIO IBOVESPA FUNDO DE INDICE",
        Some("11111111000191"),
    ),
    (
        "FICS",
        EtfKind::Equity,
        "FICTICIO S&P 500 FUNDO DE INDICE",
        Some("22222222000191"),
    ),
    (
        "QBTC",
        EtfKind::Crypto,
        "FICTICIO BITCOIN FUNDO DE INDICE",
        None,
    ),
    (
        "FICG",
        EtfKind::Equity,
        "FICTICIO FUTURO DE OURO B3 FUNDO DE INDICE",
        None,
    ),
];

fn today(now: OffsetDateTime) -> Date {
    prumo::domain::income::today_in_brazil(now)
}

/// Os 30 pregões mais recentes (dias úteis antes de hoje).
fn last_sessions(now: OffsetDateTime, count: usize) -> Vec<Date> {
    (1..)
        .map(|back| today(now) - Duration::days(back))
        .filter(|d| !matches!(d.weekday(), time::Weekday::Saturday | time::Weekday::Sunday))
        .take(count)
        .collect()
}

async fn seed(store: &Store, now: OffsetDateTime) {
    let listed: Vec<ListedEtf> = LIST
        .iter()
        .zip(1..)
        .map(|((acronym, kind, name, _), id)| ListedEtf {
            b3_id: id,
            acronym: (*acronym).into(),
            kind: *kind,
            name: (*name).into(),
        })
        .collect();
    store.replace_etf_b3_listing(&listed, now).await.unwrap();
    let mut funds = Vec::new();
    let mut portfolios = Vec::new();
    for (acronym, _, name, cnpj) in LIST {
        let Some(cnpj) = cnpj else { continue };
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
        funds.push(CvmFund {
            cnpj: cnpj.into(),
            name: name.into(),
            status: "EM FUNCIONAMENTO NORMAL".into(),
            constituted_on: Some(date!(2012 - 03 - 01)),
            fiscal_year_end_month: Some(3),
            net_assets: Some(Decimal::from(400_000_000)),
            net_assets_on: Some(today(now) - Duration::days(5)),
            manager: Some("GESTORA FICTICIA LTDA".into()),
        });
        // O de S&P 500 compra o ETF de fora (alimentador).
        let feeder = acronym == "FICS";
        portfolios.push(CdaFund {
            cnpj: cnpj.into(),
            stats: PortfolioStats {
                reference: today(now) - Duration::days(40),
                net_assets: Decimal::from(400_000_000),
                holdings: if feeder { 2 } else { 85 },
                top_weight: Some(if feeder { dec!(0.97) } else { dec!(0.11) }),
                top10_weight: Some(if feeder { dec!(1) } else { dec!(0.52) }),
                lent_share: dec!(0.02),
                government_share: Decimal::ZERO,
                private_share: if feeder { dec!(0.03) } else { dec!(0.99) },
                fund_share: if feeder { dec!(0.97) } else { Decimal::ZERO },
                confidential: false,
            },
        });
    }
    store.replace_etf_cvm_funds(&funds).await.unwrap();
    store.save_etf_portfolios(&portfolios).await.unwrap();
    for day in last_sessions(now, 30) {
        store
            .record_market_session(day, "read", None, now)
            .await
            .unwrap();
        let sessions: Vec<EtfSession> = LIST
            .iter()
            .map(|(acronym, ..)| EtfSession {
                symbol: format!("{acronym}11"),
                close: Some(Decimal::from(100)),
                traded_value: Decimal::from(3_000_000),
                trades: 50,
            })
            .collect();
        store.save_etf_session(day, &sessions).await.unwrap();
    }
}

async fn outside(store: &Store, symbol: &str) -> OutsideEtf {
    b3_etfs(store)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.paper.symbol == symbol)
        .unwrap_or_else(|| panic!("{symbol} na lista"))
}

fn by_rule(outcomes: &[(AutoRule, Outcome)]) -> HashMap<AutoRule, (Option<bool>, Value)> {
    outcomes
        .iter()
        .map(|(rule, o)| {
            (
                *rule,
                (o.answer, serde_json::to_value(&o.evidence).unwrap()),
            )
        })
        .collect()
}

/// A rodada do universo como a tarefa da frente D a faz: cada sujeito, as
/// respostas do dado guardado e o cache.
async fn universe_round(store: &Store, now: OffsetDateTime) -> Vec<UniverseSubject> {
    let subjects = universe_subjects(store).await.unwrap();
    for subject in &subjects {
        let outcomes = answer(store, subject, today(now)).await.unwrap();
        store
            .save_auto_answers(subject.symbol(), &outcomes, now)
            .await
            .unwrap();
    }
    subjects
}

#[tokio::test]
async fn the_outside_etf_answers_rule_by_rule_like_the_same_etf_registered_without_a_type_choice() {
    let db = database().await;
    let store = &db.store;
    let now = OffsetDateTime::now_utc();
    seed(store, now).await;

    // Fora de qualquer carteira: os três ETFs são sujeitos do universo.
    let subjects = universe_round(store, now).await;
    for symbol in ["FICB11", "FICS11", "QBTC11"] {
        assert!(
            subjects.contains(&UniverseSubject::Etf {
                symbol: symbol.into()
            }),
            "{symbol} em {subjects:?}"
        );
    }
    let mut seen: HashMap<&str, HashMap<AutoRule, (Option<bool>, Value)>> = HashMap::new();
    for symbol in ["FICB11", "FICS11"] {
        let subject = UniverseSubject::Etf {
            symbol: symbol.into(),
        };
        let outcomes = answer(store, &subject, today(now)).await.unwrap();
        assert_eq!(outcomes.len(), ETF_RULES.len());
        seen.insert(symbol, by_rule(&outcomes));
    }
    // A classe e o questionário que o cadastro sugeriria.
    let ibov = outside(store, "FICB11").await;
    assert_eq!(ibov.class, Ok(AssetClass::BrStocks));
    assert_eq!(ibov.suggested_type(), Some(EtfType::Broad));
    assert_eq!(ibov.index.map(|i| i.code), Some("IBOV"));
    assert_eq!(ibov.diversification_key(), "index:IBOV");
    let sp = outside(store, "FICS11").await;
    assert_eq!(sp.class, Ok(AssetClass::IntlStocks));
    assert_eq!(sp.index.map(|i| i.code), Some("SP500"));
    assert!(sp.paper.feeder);
    assert!(!ibov.data_pending() && !sp.data_pending());

    // A pessoa cadastra os dois na classe sugerida, sem escolher o tipo.
    let dir = tempfile_dir::Dir::new();
    let app = app(
        store,
        "etf-universe@prumo.test",
        FakeQuotes::with_market(),
        &dir.path(),
    );
    for body in [
        json!({ "asset_class": "br_stocks", "symbol": "FICB11", "quantity": 10,
                "display_name": "Fictício Ibovespa" }),
        json!({ "asset_class": "intl_stocks", "symbol": "FICS11", "quantity": 10,
                "listed_on_b3": true, "display_name": "Fictício S&P 500" }),
    ] {
        let reply = post(&app.router, "/api/v1/assets", body).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    }
    AutoAnswerService::new(store.clone())
        .refresh(now)
        .await
        .unwrap();

    // Agora a tarefa da carteira calcula os dois, e o universo os pula.
    let subjects = universe_subjects(store).await.unwrap();
    assert!(!subjects.contains(&UniverseSubject::Etf {
        symbol: "FICB11".into()
    }));
    assert!(subjects.contains(&UniverseSubject::Etf {
        symbol: "QBTC11".into()
    }));
    let cache = store
        .auto_answers_for(&["FICB11".to_owned(), "FICS11".to_owned()])
        .await
        .unwrap();
    for (symbol, outside_answers) in &seen {
        for rule in ETF_RULES {
            let cached = &cache[&((*symbol).to_owned(), rule)];
            let (answer, evidence) = &outside_answers[&rule];
            assert_eq!(&cached.answer, answer, "{symbol} {rule:?}");
            assert_eq!(&cached.evidence, evidence, "{symbol} {rule:?}");
        }
    }
    // Com dado de verdade dos dois lados: patrimônio, idade, volume e
    // concentração respondem (não é a igualdade de dois brancos).
    let ibov_answers = &seen["FICB11"];
    assert_eq!(ibov_answers[&AutoRule::EtfNetAssetsMin].0, Some(true));
    assert_eq!(ibov_answers[&AutoRule::EtfAgeMin].0, Some(true));
    assert_eq!(ibov_answers[&AutoRule::EtfVolume30dMin].0, Some(true));
    assert_eq!(ibov_answers[&AutoRule::EtfHoldingsMin].0, Some(true));
    assert_eq!(ibov_answers[&AutoRule::EtfTop10Max].0, Some(false));
    assert_eq!(
        seen["FICS11"][&AutoRule::EtfHoldingsMin].1["reason"],
        "feeder_fund"
    );

    // O questionário da carteira é o que a régua de fora usa.
    let portfolio = get(&app.router, "/api/v1/portfolio").await.body;
    for (symbol, profile) in [("FICB11", &ibov), ("FICS11", &sp)] {
        let asset = portfolio["assets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["symbol"] == symbol)
            .unwrap();
        let questionnaire = profile.questionnaire().unwrap();
        assert_eq!(
            asset["questionnaire"]["kind"],
            questionnaire.code(),
            "{symbol}"
        );
        assert_eq!(
            asset["questionnaire"]["checklists"],
            serde_json::to_value(questionnaire.checklists()).unwrap(),
            "{symbol}"
        );
    }
    assert_eq!(
        serde_json::to_value(sp.questionnaire().unwrap().checklists()).unwrap(),
        json!(["etf_core", "etf_broad", "etf_foreign", "etf_feeder"])
    );
}

#[tokio::test]
async fn an_etf_without_its_cnpj_yet_is_etf_data_pending_out_of_the_scale_with_the_reason() {
    let db = database().await;
    let store = &db.store;
    let now = OffsetDateTime::now_utc();
    seed(store, now).await;
    universe_round(store, now).await;

    let crypto = outside(store, "QBTC11").await;
    assert!(crypto.data_pending());
    assert_eq!(crypto.class, Ok(AssetClass::Crypto));
    assert_eq!(crypto.suggested_type(), Some(EtfType::Crypto));
    // Sem índice reconhecido nem gestora no registro: só ele.
    assert_eq!(crypto.diversification_key(), "etf:QBTC");

    let cache = store
        .auto_answers_for(&["QBTC11".to_owned()])
        .await
        .unwrap();
    let mut answered = 0;
    for rule in ETF_RULES {
        let cached = &cache[&("QBTC11".to_owned(), rule)];
        match rule {
            // O volume é da COTAHIST, pela sigla: responde.
            AutoRule::EtfVolume30dMin => assert_eq!(cached.answer, Some(true)),
            // O giro do ETF da B3 nunca tem dado aberto; a distância para o
            // índice é pela sigla e ainda não foi conferida.
            AutoRule::EtfTurnoverMax => {
                assert_eq!(cached.evidence["reason"], "no_open_data");
            }
            AutoRule::EtfTracking12m => assert_eq!(cached.evidence["reason"], "pending"),
            _ => {
                assert_eq!(cached.answer, None, "{rule:?}");
                assert_eq!(
                    cached.evidence["reason"],
                    serde_json::to_value(Reason::EtfDataPending).unwrap(),
                    "{rule:?}"
                );
            }
        }
        answered += usize::from(cached.answer.is_some());
    }
    // Uma resposta só: abaixo das 3 que a régua pede, fica fora com o motivo.
    assert_eq!(answered, 1);

    // O detalhe da B3 chega: o ETF sai do "pendente".
    store
        .save_etf_detail(
            "QBTC",
            &EtfDetail {
                trading_code: Some("QBTC11".into()),
                cnpj: Some("33333333000191".into()),
            },
            now,
        )
        .await
        .unwrap();
    assert!(!outside(store, "QBTC11").await.data_pending());
    let outcomes = answer(
        store,
        &UniverseSubject::Etf {
            symbol: "QBTC11".into(),
        },
        today(now),
    )
    .await
    .unwrap();
    assert!(outcomes
        .iter()
        .all(|(_, o)| o.evidence.reason != Some(Reason::EtfDataPending)));
}

async fn save_history(
    store: &Store,
    symbol: &str,
    events: Vec<DividendEvent>,
    now: OffsetDateTime,
) {
    store
        .save_dividends(
            symbol,
            &DividendHistory {
                currency: "BRL".into(),
                events,
            },
            now,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn every_listed_etf_gets_income_per_share_and_one_that_accumulates_is_zero() {
    let db = database().await;
    let store = &db.store;
    let now = OffsetDateTime::now_utc();
    seed(store, now).await;

    // A rodada semanal lê os ETFs da lista pelo Yahoo (`.SA`): nenhum lido.
    let due = store.etf_dividend_fetches().await.unwrap();
    assert_eq!(
        due.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>(),
        ["FICB11.SA", "FICG11.SA", "FICS11.SA", "QBTC11.SA"]
    );
    assert!(due.iter().all(|(_, at)| at.is_none()));

    // O de Ibovespa distribui R$ 1 por cota por ano há mais de 5 anos; o de
    // cripto acumula (o Yahoo volta sem provento); o de S&P 500 ainda não foi
    // lido.
    let t = today(now);
    let paying: Vec<DividendEvent> = (0..6)
        .map(|k| DividendEvent {
            ex_date: t - Duration::days(365 * k + 100),
            amount: Decimal::ONE,
        })
        .collect();
    save_history(store, "FICB11.SA", paying, now).await;
    save_history(store, "QBTC11.SA", Vec::new(), now).await;
    let due = store.etf_dividend_fetches().await.unwrap();
    assert_eq!(due.iter().filter(|(_, at)| at.is_some()).count(), 2);

    assert_eq!(refresh_etfs(store, now).await.unwrap(), 2);
    let rows = store
        .market_income_of_kind(IncomeMarket::B3, &[PaperKind::Etf])
        .await
        .unwrap();
    let get = |s: &str| rows.iter().find(|r| r.symbol == s);
    let ibov = get("FICB11").unwrap();
    assert_eq!(ibov.kind, PaperKind::Etf);
    assert_eq!(ibov.income.count, 5);
    // 15% retidos na distribuição do ETF de renda variável (Lei 14.754/2023).
    assert_eq!(ibov.income.net_factor, dec!(0.85));
    assert_eq!(ibov.income.unit, Some(dec!(0.85)));
    assert!(ibov.income.marks.is_empty(), "{:?}", ibov.income.marks);
    let crypto = get("QBTC11").unwrap();
    assert_eq!(crypto.income.unit, Some(Decimal::ZERO));
    assert!(crypto.income.has("never_paid"), "{:?}", crypto.income.marks);
    // Sem histórico lido, sem linha (a rodada do Yahoo o lê).
    assert!(get("FICS11").is_none());

    // A troca dos ETFs não apaga as linhas da frente D (outro tipo).
    store
        .replace_market_income(
            IncomeMarket::B3,
            &[PaperKind::Fund],
            &[{
                let mut fund = ibov.clone();
                fund.symbol = "FICT11".into();
                fund.kind = PaperKind::Fund;
                fund
            }],
        )
        .await
        .unwrap();
    refresh_etfs(store, now).await.unwrap();
    let funds = store
        .market_income_of_kind(IncomeMarket::B3, &[PaperKind::Fund])
        .await
        .unwrap();
    assert_eq!(funds.len(), 1);
}

/// O Yahoo de mentira da rodada semanal: o ETF de Ibovespa distribui R$ 1 por
/// cota por ano há seis anos, o de cripto acumula, o resto paga uma vez.
#[derive(Default)]
struct WeeklyYahoo {
    calls: Mutex<Vec<String>>,
}

#[async_trait]
impl DividendProvider for WeeklyYahoo {
    async fn history(&self, symbol: &str) -> Result<DividendHistory, DividendError> {
        self.calls.lock().unwrap().push(symbol.to_owned());
        let t = today(OffsetDateTime::now_utc());
        let events = match symbol {
            "FICB11.SA" => (0..6)
                .map(|k| DividendEvent {
                    ex_date: t - Duration::days(365 * k + 100),
                    amount: Decimal::ONE,
                })
                .collect(),
            "QBTC11.SA" => Vec::new(),
            _ => vec![DividendEvent {
                ex_date: t - Duration::days(40),
                amount: dec!(0.10),
            }],
        };
        Ok(DividendHistory {
            currency: "BRL".into(),
            events,
        })
    }
}

#[tokio::test]
async fn the_weekly_yahoo_round_reads_the_listed_etfs_within_the_same_limit() {
    let db = database().await;
    let store = &db.store;
    let now = OffsetDateTime::now_utc();
    seed(store, now).await;
    // 125 papéis no rastreador, mais os 4 ETFs da lista: 129 candidatos.
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    for i in 0..125 {
        sqlx::query(
            "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, sessions, computed_at)
             values ($1, 'fund', substr($1, 1, 4), 'BR' || $1, $1, 10, current_date, 30, now())",
        )
        .bind(format!("U{i:03}11"))
        .execute(&pool)
        .await
        .unwrap();
    }
    let yahoo = Arc::new(WeeklyYahoo::default());
    let service = IncomeService::new(
        store.clone(),
        Arc::clone(&yahoo) as Arc<dyn DividendProvider>,
    );

    // O limite vale para o total: 120 na primeira rodada, os ETFs entre eles
    // (nunca lidos, pela ordem do símbolo).
    assert_eq!(service.refresh_universe(now).await, UNIVERSE_PER_ROUND);
    let calls = yahoo.calls.lock().unwrap().clone();
    for etf in ["FICB11.SA", "FICG11.SA", "FICS11.SA", "QBTC11.SA"] {
        assert!(calls.contains(&etf.to_owned()), "{etf} na rodada");
    }
    assert_eq!(
        service.refresh_universe(now).await,
        129 - UNIVERSE_PER_ROUND
    );
    // Lidos há menos de uma semana: nada na rodada seguinte.
    assert_eq!(service.refresh_universe(now).await, 0);

    // A renda por cota sai do que a rodada leu.
    refresh_etfs(store, now).await.unwrap();
    let rows = store
        .market_income(
            IncomeMarket::B3,
            &["FICB11".into(), "QBTC11".into(), "FICS11".into()],
        )
        .await
        .unwrap();
    assert_eq!(rows["FICB11"].income.count, 5);
    assert!(
        rows["QBTC11"].income.has("never_paid"),
        "{:?}",
        rows["QBTC11"].income.marks
    );
    assert_eq!(rows["QBTC11"].income.unit, Some(Decimal::ZERO));
    assert_eq!(rows["FICS11"].kind, PaperKind::Etf);
}

#[tokio::test]
async fn new_etf_data_triggers_the_universe_answers_without_waiting_a_day() {
    let db = database().await;
    let store = &db.store;
    let now = OffsetDateTime::now_utc();
    seed(store, now).await;
    let service = UniverseAnswerService::new(store.clone()).with_pause(StdDuration::ZERO);
    let at = |minutes: i64| now + Duration::minutes(minutes);
    assert!(service.refresh(at(0)).await.unwrap().ran);
    assert!(!service.refresh(at(30)).await.unwrap().ran);

    // Uma conferência das fontes que não trouxe nada novo não dispara.
    store
        .record_etf_source_read("cvm:registry", None, at(31))
        .await
        .unwrap();
    assert!(!service.refresh(at(32)).await.unwrap().ran);

    // O CNPJ novo do ETF de cripto (o detalhe da B3) dispara na hora.
    store
        .save_etf_detail(
            "QBTC",
            &EtfDetail {
                trading_code: Some("QBTC11".into()),
                cnpj: Some("33333333000191".into()),
            },
            at(33),
        )
        .await
        .unwrap();
    assert!(service.refresh(at(34)).await.unwrap().ran);
    assert!(!service.refresh(at(35)).await.unwrap().ran);

    // A carteira nova da CVM (outro mês de referência) também.
    store
        .save_etf_portfolios(&[CdaFund {
            cnpj: "11111111000191".into(),
            stats: PortfolioStats {
                reference: today(now) - Duration::days(10),
                net_assets: Decimal::from(410_000_000),
                holdings: 86,
                top_weight: Some(dec!(0.11)),
                top10_weight: Some(dec!(0.52)),
                lent_share: dec!(0.02),
                government_share: Decimal::ZERO,
                private_share: dec!(0.99),
                fund_share: Decimal::ZERO,
                confidential: false,
            },
        }])
        .await
        .unwrap();
    assert!(service.refresh(at(36)).await.unwrap().ran);
    assert!(!service.refresh(at(37)).await.unwrap().ran);
}

/// Uma linha do rastreador inventada (ação ou FII), líquida e com preço de
/// hoje.
fn screen_row(symbol: &str, kind: Kind, segment: &str, now: OffsetDateTime) -> ScreenRow {
    ScreenRow {
        symbol: symbol.to_owned(),
        kind,
        issuer: symbol[..4].to_owned(),
        isin: format!("BR{}CTF000", &symbol[..4]),
        name: format!("{} FICTICIA", &symbol[..4]),
        price: dec!(50),
        price_date: today(now),
        previous_close: Some(dec!(49)),
        liquidity: Some(dec!(5000000)),
        sessions: 30,
        sector: Some(segment.to_owned()),
        subsector: None,
        segment: Some(segment.to_owned()),
        values: Default::default(),
        gaps: Default::default(),
        earnings_per_share: None,
        book_value_per_share: None,
        dividends_12m: None,
        total_shares: None,
        judicial_recovery: Some(false),
    }
}

/// "Sim" em toda regra ligada às perguntas de empresas e de imóveis da
/// pessoa, para cada símbolo (o cache que as rodadas enchem).
async fn all_yes(store: &Store, user: uuid::Uuid, symbols: &[&str], now: OffsetDateTime) {
    let rules: Vec<AutoRule> = store
        .questions(user)
        .await
        .unwrap()
        .into_iter()
        .filter(|q| {
            Questionnaire::Stocks.contains(q.checklist)
                || Questionnaire::RealEstate.contains(q.checklist)
        })
        .filter_map(|q| q.auto_rule.filter(|r| r.applies_to(q.checklist)))
        .collect();
    assert!(!rules.is_empty(), "a régua padrão liga regras");
    for symbol in symbols {
        let outcomes: Vec<(AutoRule, Outcome)> = rules
            .iter()
            .map(|rule| {
                let mut outcome = Outcome::without_data(Reason::Pending);
                outcome.answer = Some(true);
                (*rule, outcome)
            })
            .collect();
        store
            .save_auto_answers(symbol, &outcomes, now)
            .await
            .unwrap();
    }
}

/// A cesta traz candidatos das quatro origens (§ 4.3.6): ação e FII do
/// universo da B3, ETF da lista da B3 e papel da lista de estudo dos EUA. O
/// plano nunca dá dinheiro a quem está fora: `items` só tem ativos da
/// carteira; os de fora que entraram na cesta vão para `study`.
#[tokio::test]
async fn the_basket_brings_the_four_origins_and_never_pays_an_outsider() {
    let db = database().await;
    let store = &db.store;
    let now = OffsetDateTime::now_utc();
    seed(store, now).await;
    universe_round(store, now).await;
    let rows = vec![
        screen_row("WEGE3", Kind::Stock, "Maquinas", now),
        screen_row("CCCC3", Kind::Stock, "Energia", now),
        screen_row("KNRI11", Kind::Fund, "Logistica", now),
        screen_row("DDDD11", Kind::Fund, "Lajes", now),
    ];
    store
        .replace_market_screen(&rows, Some(today(now)), now)
        .await
        .unwrap();
    for (symbol, price, currency) in [("XMPL", dec!(100), "USD"), ("USDBRL=X", dec!(5.5), "BRL")] {
        store
            .upsert_quote(
                &Quote {
                    symbol: symbol.to_owned(),
                    price,
                    currency: currency.to_owned(),
                    name: Some(format!("{symbol} ficticio")),
                    traded_at: None,
                },
                now,
            )
            .await
            .unwrap();
    }

    let dir = tempfile_dir::Dir::new();
    let email = "quatro-origens@prumo.test";
    let app = app(store, email, FakeQuotes::with_market(), &dir.path());
    let goals = put(
        &app.router,
        "/api/v1/goals",
        json!({ "targets": { "br_stocks": 30, "br_reits": 30, "intl_stocks": 40 } }),
    )
    .await;
    assert_eq!(goals.status, StatusCode::OK, "{}", goals.text);
    for body in [
        json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 10, "score_override": 8 }),
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10, "score_override": 8 }),
        json!({ "asset_class": "intl_stocks", "symbol": "AAPL", "quantity": 2, "score_override": 8 }),
    ] {
        let reply = post(&app.router, "/api/v1/assets", body).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    }
    let added = post(
        &app.router,
        "/api/v1/study-list",
        json!({ "symbol": "XMPL", "asset_class": "intl_stocks" }),
    )
    .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    // A régua de imóveis padrão liga duas regras; a cesta pede três.
    let checklists = get(&app.router, "/api/v1/portfolio").await.body["checklists"].clone();
    let free = checklists["real_estate"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["auto_rule"].is_null())
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let linked = patch(
        &app.router,
        &format!("/api/v1/checklist-questions/{free}"),
        json!({ "auto_rule": AutoRule::LiquidityAbove1m.code() }),
    )
    .await;
    assert_eq!(linked.status, StatusCode::OK, "{}", linked.text);
    let user = store.ensure_user(email).await.unwrap();
    all_yes(
        store,
        user,
        &["WEGE3", "CCCC3", "KNRI11", "DDDD11", "AAPL", "XMPL"],
        now,
    )
    .await;

    // A régua de cada classe, com a origem de cada linha.
    let ruler = |class: &'static str| {
        let router = app.router.clone();
        async move {
            let reply = get(
                &router,
                &format!("/api/v1/strategies/candidates?class={class}&page_size=100"),
            )
            .await;
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
            reply.body
        }
    };
    let stocks = ruler("br_stocks").await;
    assert_eq!(find(&stocks["rows"], "symbol", "CCCC3")["kind"], "stock");
    let etf = find(&stocks["rows"], "symbol", "FICB11");
    assert_eq!(etf["kind"], "etf", "{etf}");
    assert_eq!(etf["in_portfolio"], false);
    assert!(etf["criteria"]["rules"].as_u64().unwrap() > 0, "{etf}");
    let reits = ruler("br_reits").await;
    assert_eq!(
        find(&reits["rows"], "symbol", "DDDD11")["kind"],
        "fund",
        "{reits}"
    );
    let intl = ruler("intl_stocks").await;
    let study = find(&intl["rows"], "symbol", "XMPL");
    assert_eq!(study["kind"], "stock", "{study}");
    assert_eq!(study["market"], "us");
    // Sem a SEC configurada no teste, a leitura ainda não deu a régua.
    assert!(study["reading"].is_string(), "{study}");
    assert_eq!(find(&intl["rows"], "symbol", "FICS11")["kind"], "etf");
    assert!(find(&intl["rows"], "symbol", "AAPL")["in_portfolio"] == true);
    // As fichas: o ETF da B3 pela régua de ETF; o papel dos EUA com a leitura.
    let sheet = get(&app.router, "/api/v1/market/assets/FICB11/criteria").await;
    assert_eq!(sheet.status, StatusCode::OK, "{}", sheet.text);
    assert_eq!(sheet.body["criteria"]["scale"], "etf");
    assert_eq!(sheet.body["asset_class"], "br_stocks");
    assert!(sheet.body.get("off_class").is_none(), "{}", sheet.text);
    // O ETF de futuro de ouro não entra em régua de classe nenhuma; a ficha
    // dele diz por quê (e mede pela régua de ETF da classe que o nome daria).
    for ruler in [&stocks, &intl, &reits] {
        assert!(
            !ruler["rows"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["symbol"] == "FICG11"),
            "{ruler}"
        );
    }
    let gold = get(&app.router, "/api/v1/market/assets/FICG11/criteria").await;
    assert_eq!(gold.status, StatusCode::OK, "{}", gold.text);
    assert_eq!(gold.body["off_class"], "precious_metal");
    assert_eq!(gold.body["criteria"]["scale"], "etf");
    let us = get(&app.router, "/api/v1/market/us/XMPL/criteria").await;
    assert_eq!(us.status, StatusCode::OK, "{}", us.text);
    assert_eq!(us.body["reading"], study["reading"]);

    let objective = post(
        &app.router,
        "/api/v1/objectives",
        json!({ "kind": "net_worth", "target": 1000000, "monthly_contribution": 2500 }),
    )
    .await;
    assert_eq!(objective.status, StatusCode::CREATED, "{}", objective.text);
    let id = objective.body["id"].as_str().unwrap();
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
        json!({ "amount": 6000, "strategy": { "kind": "basket", "objective_id": id,
                "classes": [{ "asset_class": "br_stocks", "share": "30" },
                            { "asset_class": "br_reits", "share": "30" },
                            { "asset_class": "intl_stocks", "share": "40" }] } }),
    )
    .await;
    assert_eq!(plan.status, StatusCode::OK, "{}", plan.text);
    let items = plan.body["items"].as_array().unwrap();
    assert!(!items.is_empty(), "{}", plan.text);
    let outsiders = ["CCCC3", "FICB11", "DDDD11", "XMPL", "FICS11"];
    for item in items {
        assert!(
            held.contains(&item["asset_id"].as_str().unwrap().to_owned()),
            "{item}"
        );
        let symbol = item["symbol"].as_str().unwrap_or_default();
        assert!(!outsiders.contains(&symbol), "{symbol} recebeu dinheiro");
    }
    let study: Vec<&str> = plan.body["study"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["symbol"].as_str().unwrap())
        .collect();
    // Os de fora que entraram na cesta, de cada origem, ficam para estudar.
    for symbol in ["CCCC3", "DDDD11", "FICB11", "XMPL"] {
        assert!(
            study.contains(&symbol),
            "{symbol} em {study:?}: {}",
            plan.text
        );
    }
    for s in plan.body["study"].as_array().unwrap() {
        assert!(
            s.get("value").is_none() && s.get("quantity").is_none(),
            "{s}"
        );
    }
}

/// Mesmo ativo, mesmo número (conferência C-2): o ETF da B3 cadastrado em
/// Ações Nacionais rende na carteira o mesmo que fora dela, com o fator do
/// ETF (não o da ação, 0,825 sem rótulo).
#[tokio::test]
async fn the_same_b3_etf_yields_the_same_inside_and_outside_the_portfolio() {
    let db = database().await;
    let store = &db.store;
    let now = OffsetDateTime::now_utc();
    seed(store, now).await;
    let t = today(now);
    let paying: Vec<DividendEvent> = (0..6)
        .map(|k| DividendEvent {
            ex_date: t - Duration::days(365 * k + 100),
            amount: dec!(2),
        })
        .collect();
    save_history(store, "FICB11.SA", paying, now).await;
    refresh_etfs(store, now).await.unwrap();
    let outside = store
        .market_income(IncomeMarket::B3, &["FICB11".to_owned()])
        .await
        .unwrap()
        .remove("FICB11")
        .unwrap()
        .income;

    let dir = tempfile_dir::Dir::new();
    let email = "etf-mesmo-numero@prumo.test";
    let app = app(store, email, FakeQuotes::with_market(), &dir.path());
    let reply = post(
        &app.router,
        "/api/v1/assets",
        json!({ "asset_class": "br_stocks", "symbol": "FICB11", "quantity": 10,
                "display_name": "Fictício Ibovespa" }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    let user = store.ensure_user(email).await.unwrap();
    let scope = store.person_scope(user).await.unwrap();
    let loaded = prumo::strategy::load(store, user, &scope, now)
        .await
        .unwrap();
    let inside = loaded.assets[0].income.clone().unwrap();
    assert_eq!(inside.net_factor, dec!(0.85));
    assert_eq!(inside.net_factor, outside.net_factor);
    assert_eq!(inside.unit, outside.unit);
    assert_eq!(inside.unit_12m, outside.unit_12m);
    assert_eq!(inside.marks, outside.marks);
}
