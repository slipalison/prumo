//! O Selo Prumo contra um Postgres de verdade: a rodada que calcula os fatos a
//! partir do que as outras tarefas guardaram (CVM e B3), a nota de estabilidade
//! calculada, as rotas dos limites, das notas e dos selos, e o filtro do
//! Rastreador. Companhias, fundos, CNPJs, códigos e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::ops::RangeInclusive;
use std::time::Duration as StdDuration;

use axum::http::{Method, StatusCode};
use axum::Router;
use common::seal::{calculated_papers, screened, seed, seed_calculated, today, ENERGY, MINING};
use common::*;
use prumo::domain::asset_class::AssetClass;
use prumo::domain::fund_properties::{FundProperty, PropertyKind};
use prumo::domain::fundamentals::{
    Column, Filing, FilingKind, FundDebts, FundReport, Line, Registration, Scope, ShareKind,
    Statement,
};
use prumo::domain::portfolio::PortfolioId;
use prumo::domain::seal::facts::ShareType;
use prumo::domain::seal::tag_along::{DeclaredLine, GovernanceReport, PracticeAnswer};
use prumo::domain::sector::{FundComposition, SectorSource};
use prumo::domain::stability::{last_closed_year, OperatingYear};
use prumo::fund_properties::cvm::QuarterFile;
use prumo::fundamentals::b3::IssuerInfo;
use prumo::fundamentals::download::Validators;
use prumo::fundamentals::reference::TickerRow;
use prumo::fundamentals::tag_along::{DeclaredRow, ReportRow};
use prumo::itag::INDEX;
use prumo::seal::{SealReport, SealService, CLAIM_FOR};
use prumo::sectors::SectorEntry;
use prumo::store::{NewAsset, Store};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use sqlx::PgPool;
use time::macros::date;
use time::{Date, Duration, Month, OffsetDateTime};
use uuid::Uuid;

const SETTINGS: &str = "/api/v1/seal/settings";
const SEALS: &str = "/api/v1/seals";
const SCREEN: &str = "/api/v1/market/screen";

fn api(db: &Database, email: &str) -> Router {
    app(&db.store, email, FakeQuotes::with_market(), "/nonexistent").router
}

async fn seals(router: &Router, symbols: &[&str]) -> Value {
    let reply = post(router, SEALS, json!({ "symbols": symbols })).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    reply.body
}

async fn change(router: &Router, body: Value) -> Value {
    let reply = patch(router, SETTINGS, body).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    reply.body
}

/// O critério `name` de um selo.
fn criterion<'a>(seal: &'a Value, name: &str) -> &'a Value {
    find(&seal["criteria"], "criterion", name)
}

fn level<'a>(read: &'a Value, symbol: &str) -> &'a str {
    read["seals"][symbol]["level"].as_str().unwrap()
}

// ------------------------------------------------------------- a rodada --

fn day(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).unwrap()
}

/// Uma linha da DFP: do resultado e do valor adicionado (com o começo do
/// período) ou do balanço.
fn line(statement: Statement, year: i32, code: &str, description: &str, value: Decimal) -> Line {
    let flow = matches!(statement, Statement::Income | Statement::ValueAdded);
    Line {
        statement,
        column: Column::Current,
        period_start: flow.then(|| day(year, Month::January, 1)),
        period_end: day(year, Month::December, 31),
        code: code.to_owned(),
        description: description.to_owned(),
        value,
    }
}

/// A DFP de um exercício: EBITDA 250, dívida 300, caixa 100 (0,8 vez) e o lucro
/// dado.
fn dfp(cvm_code: i32, year: i32, profit: Decimal) -> Filing {
    use Statement::{Assets, Income, Liabilities, ValueAdded};
    Filing {
        cvm_code,
        kind: FilingKind::Annual,
        reference_date: day(year, Month::December, 31),
        version: 1,
        scope: Scope::Consolidated,
        company_name: "CIA FICTICIA SA".into(),
        lines: vec![
            line(Income, year, "3.01", "Receita de Venda", dec!(1000)),
            line(
                Income,
                year,
                "3.05",
                "Resultado Antes do Resultado Financeiro e dos Tributos",
                dec!(200),
            ),
            line(
                Income,
                year,
                "3.11",
                "Lucro/Prejuízo Consolidado do Período",
                profit,
            ),
            line(
                ValueAdded,
                year,
                "7.04.01",
                "Depreciação, Amortização e Exaustão",
                dec!(-50),
            ),
            line(
                Liabilities,
                year,
                "2.03",
                "Patrimônio Líquido Consolidado",
                dec!(1000),
            ),
            line(
                Liabilities,
                year,
                "2.01.04",
                "Empréstimos e Financiamentos",
                dec!(100),
            ),
            line(
                Liabilities,
                year,
                "2.02.01",
                "Empréstimos e Financiamentos",
                dec!(200),
            ),
            line(
                Assets,
                year,
                "1.01.01",
                "Caixa e Equivalentes de Caixa",
                dec!(100),
            ),
            line(Assets, year, "1.01.02", "Aplicações Financeiras", dec!(0)),
        ],
    }
}

const FORTE: i32 = 99901;
const FORTE_CNPJ: &str = "11111111000111";
const FUND_CNPJ: &str = "22.222.222/0001-22";

/// Uma companhia com dez DFP, o formulário cadastral com o começo em bolsa, o
/// setor e o nível de governança da B3.
async fn a_company(store: &Store, pool: &PgPool, now: OffsetDateTime) {
    let last = today().year() - 1;
    store
        .save_registry(
            "registry",
            &[Registration {
                cvm_code: FORTE,
                cnpj: "11.111.111/0001-11".into(),
                name: "FORTE FICTICIA S.A.".into(),
                status: "ATIVO".into(),
                issuer_status: Some("FASE OPERACIONAL".into()),
                sector: Some("Energia Elétrica".into()),
                constituted_on: None,
                share_control: None,
                category: None,
                market: None,
            }],
            &Validators::default(),
            now,
        )
        .await
        .unwrap();
    // `BETA` já foi procurado na B3 e não tem código CVM.
    for (issuer, cvm_code) in [("FORT", Some(FORTE)), ("BETA", None)] {
        let info = IssuerInfo {
            cvm_code,
            total_shares: Some(dec!(1000)),
        };
        store.save_issuer_code(issuer, &info, now).await.unwrap();
    }
    let filings: Vec<Filing> = (last - 9..=last)
        .map(|year| dfp(FORTE, year, dec!(120)))
        .collect();
    store
        .save_company_filings(
            &format!("annual:{last}"),
            &filings,
            &Validators::default(),
            &BTreeSet::from([FORTE]),
            now,
        )
        .await
        .unwrap();
    store
        .save_registration_form(
            &format!("registration_form:{last}"),
            &[TickerRow {
                cnpj: FORTE_CNPJ.into(),
                ticker: "FORT3".into(),
                kind: ShareKind::Common,
                preferred_class: String::new(),
                trading_since: Some(date!(2019 - 03 - 11)),
                listed_since: Some(date!(1994 - 06 - 15)),
                form: (day(last, Month::January, 1), 1),
            }],
            &Validators::default(),
            now,
        )
        .await
        .unwrap();
    store
        .replace_sector_reference(
            SectorSource::B3Stocks,
            &[SectorEntry {
                code: "FORT".into(),
                sector: "Utilidade Pública".into(),
                subsector: Some("Energia Elétrica".into()),
                segment: Some("Energia Elétrica".into()),
                composition: None,
                fund: None,
            }],
            now,
        )
        .await
        .unwrap();
    // A ON e a unit do emissor na série da B3 (a unit fora do Nível 2).
    for (symbol, kind, specification) in [
        ("FORT3", "stock", "ON  EJ  N1"),
        ("FORT11", "unit", "UNT     N2"),
    ] {
        sqlx::query(
            "insert into b3_history_assets
                    (isin, issuer, kind, symbol, short_name, specification, bdi, first_date,
                     last_date)
             values ('BR' || $1, 'FORT', $2, $1, 'FORTE', $3, 2, '2019-03-11', current_date - 1)",
        )
        .bind(symbol)
        .bind(kind)
        .bind(specification)
        .execute(pool)
        .await
        .unwrap();
    }
}

/// Um FII de tijolo com o informe do mês (a dívida e os outros a pagar) e doze
/// imóveis no do trimestre, e um fundo de papel.
async fn the_funds(store: &Store, now: OffsetDateTime) {
    let recent = today() - Duration::days(40);
    store
        .save_fund_monthly(
            &format!("fund_monthly:{}", recent.year()),
            &[FundReport {
                cnpj: FUND_CNPJ.into(),
                issuer: "FAKE".into(),
                isin: "BRFAKECTF000".into(),
                name: "FUNDO FICTICIO FII".into(),
                reference_date: recent,
                version: 1,
                net_assets: Some(dec!(1000000)),
                shares: Some(dec!(10000)),
                total_assets: Some(dec!(1300000)),
                liquid_assets: Some(dec!(50000)),
                debts: FundDebts {
                    property_acquisition: Some(dec!(60000)),
                    securitized_receivables: Some(dec!(40000)),
                    other_payables: Some(dec!(20000)),
                },
            }],
            &[],
            &Validators::default(),
            now,
        )
        .await
        .unwrap();
    let property = |n: u32| FundProperty {
        kind: PropertyKind::Rental,
        name: format!("Galpão {n}"),
        address: "Rua Fictícia, 1".into(),
        area: Some(dec!(1000)),
        vacancy: Some(if n == 1 { dec!(0.36) } else { dec!(0) }),
        delinquency: Some(dec!(0)),
        revenue_share: Some(dec!(0.08)),
    };
    store
        .save_fund_properties(
            &format!("fund_quarterly:{}", recent.year()),
            &[QuarterFile {
                cnpj: FUND_CNPJ.into(),
                reference_date: recent,
                version: 1,
                properties: (1..=12).map(property).collect(),
            }],
            &Validators::default(),
            date!(2016 - 01 - 01),
            now,
        )
        .await
        .unwrap();
    let entry = |code: &str, sector: &str, segment: &str| SectorEntry {
        code: code.into(),
        sector: sector.into(),
        subsector: None,
        segment: Some(segment.into()),
        composition: FundComposition::from_amounts(dec!(90), dec!(10), dec!(0)),
        fund: None,
    };
    store
        .replace_sector_reference(
            SectorSource::CvmReits,
            &[
                entry("FAKE", "Tijolo", "Logística"),
                entry("PAPE", "Papel", "Títulos e Val. Mob."),
            ],
            now,
        )
        .await
        .unwrap();
}

async fn hold(store: &Store, user: Uuid, class: AssetClass, symbol: &str) {
    store
        .insert_asset(
            user,
            PortfolioId::first_of(user),
            &NewAsset {
                asset_class: class,
                symbol: Some(symbol.into()),
                display_name: symbol.into(),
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
}

/// O mercado e a carteira da rodada: `FORT3`, `FORT11`, `FAKE11` e `PAPE11` no
/// Rastreador; `BETA3` e o ETF `ETFX11` só na carteira.
async fn raw_market(db: &Database, pool: &PgPool, email: &str, now: OffsetDateTime) -> Uuid {
    a_company(&db.store, pool, now).await;
    the_funds(&db.store, now).await;
    for (symbol, kind) in [
        ("FORT3", "stock"),
        ("FORT11", "unit"),
        ("FAKE11", "fund"),
        ("PAPE11", "fund"),
    ] {
        screened(pool, symbol, kind, dec!(1000000)).await;
    }
    sqlx::query(
        "insert into etf_b3_listing (acronym, b3_id, kind, name, trading_code, listed_at)
         values ('ETFX', 1, 'etf', 'ETF FICTICIO', 'ETFX11', now())",
    )
    .execute(pool)
    .await
    .unwrap();
    let user = db.store.ensure_user(email).await.unwrap();
    for symbol in ["FORT3", "BETA3", "ETFX11"] {
        hold(&db.store, user, AssetClass::BrStocks, symbol).await;
    }
    user
}

fn service(store: &Store) -> SealService {
    SealService::new(store.clone()).with_pause(StdDuration::ZERO)
}

const SKIPPED: SealReport = SealReport {
    ran: false,
    symbols: 0,
};

#[tokio::test]
async fn a_round_computes_every_paper_from_the_stored_data() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let now = OffsetDateTime::now_utc();
    raw_market(&db, &pool, "selo-rodada@prumo.test", now).await;
    let router = api(&db, "selo-rodada@prumo.test");

    // Antes da primeira rodada: o que ela vai calcular está à espera.
    let before = seals(
        &router,
        &["FORT3", "BETA3", "ETFX11", "ZZZZ3", "BTC", "AAPL"],
    )
    .await;
    assert_eq!(before["computed_at"], Value::Null);
    for (symbol, reason) in [
        ("FORT3", "pending"),
        ("BETA3", "pending"),
        ("ETFX11", "etf"),
        ("ZZZZ3", "no_data"),
        ("BTC", "not_b3"),
        ("AAPL", "not_b3"),
    ] {
        assert_eq!(
            before["seals"][symbol],
            json!({ "symbol": symbol, "kind": null, "level": "none", "reason": reason,
                    "counts": { "met": 0, "caution": 0, "unmet": 0, "missing": 0, "not_applicable": 0 },
                    "criteria": [], "computed_at": null })
        );
    }

    let report = service(&db.store).refresh(now).await.unwrap();
    assert_eq!(
        report,
        SealReport {
            ran: true,
            symbols: 6
        }
    );
    let read = seals(
        &router,
        &["FORT3", "FORT11", "FAKE11", "PAPE11", "BETA3", "ETFX11"],
    )
    .await;
    assert!(read["computed_at"].as_str().unwrap().ends_with('Z'));

    // A ação: dez lucros, listada desde 1994 (o código é de 2019), ON no
    // Nível 1 (o mínimo da lei) e sem nota.
    let forte = &read["seals"]["FORT3"];
    assert_eq!(forte["kind"], "company");
    assert_eq!(forte["level"], "incomplete");
    assert_eq!(forte["computed_at"], read["computed_at"]);
    let profit = criterion(forte, "profit");
    assert_eq!(profit["state"], "met", "{profit}");
    assert_eq!(profit["value"], 10.0);
    assert_eq!(profit["unit"], "years");
    assert_eq!(profit["listed_since"], "1994-06-15");
    assert_eq!(
        profit["limits"],
        json!({ "met": 10.0, "caution": 8.0, "listed_met": 10.0, "listed_caution": 5.0 })
    );
    assert_eq!(profit["facts"].as_array().unwrap().len(), 10);
    let debt = criterion(forte, "debt");
    assert_eq!(
        (&debt["state"], &debt["value"]),
        (&json!("met"), &json!(0.8))
    );
    assert_eq!(debt["facts"].as_array().unwrap().len(), 5);
    let tag = criterion(forte, "tag_along");
    assert_eq!(
        (&tag["state"], &tag["value"], &tag["note"]),
        (&json!("caution"), &json!(80.0), &json!("legal_minimum"))
    );
    let segment = criterion(forte, "segment");
    assert_eq!(segment["segment_key"], ENERGY);
    assert_eq!(segment["reason"], "stability_not_read");
    // A unit do mesmo emissor, no Nível 2.
    let unit = &read["seals"]["FORT11"];
    assert_eq!(criterion(unit, "tag_along")["state"], "met");
    assert_eq!(criterion(unit, "profit")["state"], "met");

    // O FII: 3% de vacância, doze imóveis, 10% de alavancagem (12% com os
    // outros a pagar).
    let fund = &read["seals"]["FAKE11"];
    assert_eq!(fund["kind"], "fund");
    assert_eq!(criterion(fund, "vacancy")["value"], 3.0, "{fund}");
    assert_eq!(criterion(fund, "properties")["value"], 12.0);
    let leverage = criterion(fund, "leverage");
    assert_eq!(leverage["state"], "met");
    assert_eq!(leverage["value"], 10.0);
    assert_eq!(leverage["note"], "other_payables");
    assert_eq!(leverage["facts"][1]["value"], "12");
    assert_eq!(criterion(fund, "segment")["segment_key"], "Logística");

    // Quem não tem selo diz por quê.
    for (symbol, reason) in [
        ("PAPE11", "paper_fund"),
        ("BETA3", "no_data"),
        ("ETFX11", "etf"),
    ] {
        assert_eq!(level(&read, symbol), "none");
        assert_eq!(read["seals"][symbol]["reason"], reason, "{symbol}");
    }
    // Os fatos do banco não têm nada da pessoa: nem limite, nem nota.
    let (facts,): (String,) =
        sqlx::query_as("select facts::text from seal_facts where symbol = 'FORT3'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        !facts.contains("state") && !facts.contains("grade"),
        "{facts}"
    );
}

#[tokio::test]
async fn a_round_runs_again_only_when_the_data_changes_and_once_among_replicas() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let now = OffsetDateTime::now_utc();
    let user = raw_market(&db, &pool, "selo-ritmo@prumo.test", now).await;
    let task = service(&db.store);
    assert!(task.refresh(now).await.unwrap().ran);
    let mut at = now;
    let mut later = || {
        at += Duration::minutes(30);
        at
    };
    assert_eq!(task.refresh(later()).await.unwrap(), SKIPPED);

    // Cada fonte nova muda a impressão: o formulário, o balanço do FII, o
    // nível de governança, as três leituras do tag along, o resultado da operação
    // das companhias e um papel novo na carteira.
    for sql in [
        "update cvm_tickers set listed_since = null",
        "update cvm_funds set updated_at = updated_at + interval '1 minute'",
        "update b3_history_assets set specification = 'ON      NM' where symbol = 'FORT3'",
        "insert into cvm_declared_tag_along
                (cnpj, share_type, percent, reference_date, version)
         values ('11111111000111', 'preferred', 100, '2022-01-01', 1)",
        "insert into cvm_governance_answers (cnpj, file_year, answer, reference_date, version)
         values ('11111111000111', 2026, 'yes', '2026-12-31', 1)",
        "update cvm_governance_answers
            set answer = 'no', version = 2, updated_at = updated_at + interval '1 minute'",
        "insert into b3_index_portfolios (index_code, listed_on, symbols, fetched_at)
         values ('ITAG', '2026-12-21', '{FORT5}', now())",
        "update b3_index_portfolios set listed_on = '2026-12-22'",
        "update b3_index_portfolios set symbols = '{FORT5,HOLD4}'",
        "insert into cvm_operating_results (cvm_code, fiscal_year, file_year, result)
         values (99901, 2010, 2010, 1)",
        "update cvm_operating_results
            set result = -1, updated_at = updated_at + interval '1 minute'",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
        assert!(task.refresh(later()).await.unwrap().ran, "{sql}");
        assert_eq!(task.refresh(later()).await.unwrap(), SKIPPED, "{sql}");
    }
    // Uma leitura do ITAG que falhou só grava a tentativa: não recalcula.
    sqlx::query("update b3_index_portfolios set attempted_at = now(), last_error = 'fora'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(task.refresh(later()).await.unwrap(), SKIPPED);
    // O provento de um pregão (`EJ`) não muda o nível: não recalcula.
    sqlx::query("update b3_history_assets set specification = 'ON  EJ  NM' where symbol = 'FORT3'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(task.refresh(later()).await.unwrap(), SKIPPED);
    hold(&db.store, user, AssetClass::BrStocks, "GAMA3").await;
    assert_eq!(task.refresh(later()).await.unwrap().symbols, 7);

    // Quem sai do Rastreador e das carteiras perde os fatos.
    sqlx::query("delete from market_screen where symbol = 'PAPE11'")
        .execute(&pool)
        .await
        .unwrap();
    let next_day = at + Duration::hours(24);
    assert_eq!(task.refresh(next_day).await.unwrap().symbols, 6);
    let kept = db
        .store
        .seal_facts(&["PAPE11".to_owned(), "FORT3".to_owned()])
        .await
        .unwrap();
    assert_eq!(kept.keys().collect::<Vec<_>>(), ["FORT3"]);

    // Outra réplica com a rodada: esta não entra, até a reserva vencer.
    let next_day = next_day + Duration::hours(24);
    assert!(db
        .store
        .claim_seal_run(next_day, CLAIM_FOR)
        .await
        .unwrap()
        .is_some());
    assert_eq!(task.refresh(next_day).await.unwrap(), SKIPPED);
    assert!(task.refresh(next_day + CLAIM_FOR).await.unwrap().ran);
}

/// As preferenciais de `FORT` no Rastreador: a PNA e a PNB, as duas no Nível 1.
async fn the_preferred(pool: &PgPool) {
    for (symbol, specification) in [("FORT5", "PNA     N1"), ("FORT6", "PNB EJ  N1")] {
        sqlx::query(
            "insert into b3_history_assets
                    (isin, issuer, kind, symbol, short_name, specification, bdi, first_date,
                     last_date)
             values ('BR' || $1, 'FORT', 'stock', $1, 'FORTE', $2, 2, '2019-03-11',
                     current_date - 1)",
        )
        .bind(symbol)
        .bind(specification)
        .execute(pool)
        .await
        .unwrap();
        screened(pool, symbol, "stock", dec!(1000000)).await;
    }
}

/// O Formulário de Referência de 2022 de `FORT`: 300% na classe A, 0% na B.
async fn the_form(store: &Store, now: OffsetDateTime) {
    let row = |class: &str, percent: Decimal| DeclaredRow {
        cnpj: FORTE_CNPJ.into(),
        line: DeclaredLine {
            share: ShareType::Preferred,
            class: Some(class.into()),
            percent: Some(percent),
            delivered_on: Some(date!(2022 - 11 - 10)),
        },
        form: (date!(2022 - 01 - 01), 2),
    };
    store
        .save_declared_tag_along(
            "declared_tag_along:2022",
            &[row("A", dec!(300)), row("B", dec!(0))],
            &Validators::default(),
            now,
        )
        .await
        .unwrap();
}

/// O informe de governança de `FORT` no arquivo de `year`.
async fn the_report(store: &Store, year: i32, answer: PracticeAnswer, now: OffsetDateTime) {
    let row = ReportRow {
        cnpj: FORTE_CNPJ.into(),
        report: GovernanceReport {
            answer: Some(answer),
            delivered_on: Some(day(year, Month::July, 29)),
        },
        form: (day(year, Month::December, 31), 1),
    };
    store
        .save_governance_answers(
            &format!("governance_report:{year}"),
            year,
            &[row],
            &Validators::default(),
            now,
        )
        .await
        .unwrap();
}

/// O tag along de PN e unit fora do Nível 2, do que está no banco até a API: o
/// que não foi lido, o que se leu e o que não combina.
#[tokio::test]
async fn the_declared_tag_along_goes_from_the_readings_to_the_seal() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let now = OffsetDateTime::now_utc();
    raw_market(&db, &pool, "selo-tag-along@prumo.test", now).await;
    the_preferred(&pool).await;
    let router = api(&db, "selo-tag-along@prumo.test");
    let task = service(&db.store);
    let mut at = now;
    let mut round = || {
        at += Duration::minutes(30);
        let (task, router, at) = (&task, &router, at);
        async move {
            assert!(task.refresh(at).await.unwrap().ran);
            let read = seals(router, &["FORT3", "FORT5", "FORT6", "FORT11"]).await;
            ["FORT3", "FORT5", "FORT6", "FORT11"]
                .map(|symbol| criterion(&read["seals"][symbol], "tag_along").clone())
        }
    };
    let value = |fact: &str, reading: &Value| find(&reading["facts"], "label", fact).clone();

    // Nada lido: a falta é da leitura, não da companhia.
    let [common, class_a, class_b, unit] = round().await;
    for reading in [&class_a, &class_b] {
        assert_eq!(reading["state"], "missing");
        assert_eq!(reading["reason"], "tag_along_not_read");
        assert_eq!(reading["source"], "b3_governance");
        assert_eq!(value("declared", reading)["value"], Value::Null);
        assert_eq!(value("governance_report", reading)["value"], "not_read");
        assert_eq!(value("itag", reading)["value"], "not_read");
    }

    // Só o formulário: o percentual aparece, a conferência falta.
    the_form(&db.store, now).await;
    let [_, class_a, ..] = round().await;
    assert_eq!(class_a["reason"], "tag_along_not_read");
    assert_eq!(class_a["source"], "cvm_reference_form");
    assert_eq!(value("declared", &class_a)["value"], "300");
    assert_eq!(
        value("governance_report", &class_a),
        json!({ "label": "governance_report", "value": "not_read", "unit": "text", "key": false })
    );

    // O informe do ano anterior responde. O de dois anos atrás não conta.
    let last = today().year() - 1;
    the_report(&db.store, last - 1, PracticeAnswer::Yes, now).await;
    let [_, class_a, ..] = round().await;
    assert_eq!(class_a["reason"], "tag_along_not_read");
    the_report(&db.store, last, PracticeAnswer::Partially, now).await;
    let [_, class_a, class_b, _] = round().await;
    assert_eq!(
        (&class_a["state"], &class_a["value"]),
        (&json!("met"), &json!(100.0))
    );
    assert_eq!(class_a["reason"], Value::Null);
    assert_eq!(class_b["reason"], "tag_along_conflict");

    // O do corrente responde Não: agora é a PNA que não combina; a PNB, sim, até
    // a lista da B3 dizer que ela tem tag along.
    the_report(&db.store, last + 1, PracticeAnswer::No, now).await;
    let [_, class_a, class_b, _] = round().await;
    assert_eq!(class_a["reason"], "tag_along_conflict");
    assert_eq!(
        (&class_b["state"], &class_b["value"]),
        (&json!("unmet"), &json!(0.0))
    );
    let claimed = db
        .store
        .claim_index_portfolio(INDEX, now, Duration::minutes(1))
        .await
        .unwrap();
    assert!(claimed.is_some());
    db.store
        .save_index_portfolio(INDEX, today(), &BTreeSet::from(["FORT6".to_owned()]), now)
        .await
        .unwrap();
    let [common_after, class_a, class_b, unit_after] = round().await;
    assert_eq!(value("itag", &class_a)["value"], "not_listed");
    assert_eq!(class_b["reason"], "tag_along_conflict");
    assert_eq!(
        class_b["period"],
        json!({ "from": "2022-11-10", "to": "2022-11-10" })
    );
    assert_eq!(
        class_b["facts"],
        json!([
            { "label": "governance", "value": "level_1", "unit": "text", "key": false },
            { "label": "share_type", "value": "preferred", "unit": "text", "key": false },
            { "label": "declared", "value": "0", "unit": "percent", "key": true,
              "date": "2022-11-10" },
            { "label": "governance_report", "value": "no", "unit": "text", "key": false,
              "date": format!("{}-07-29", last + 1) },
            { "label": "itag", "value": "listed", "unit": "text", "key": false,
              "date": today().to_string() },
        ])
    );

    // A ON e a unit do Nível 2 não mudaram em nada.
    assert_eq!(common, common_after);
    assert_eq!(unit, unit_after);
}

/// Sem a data do formulário e com a série da B3 carregada só em parte, o
/// primeiro pregão é um piso: o papel está em bolsa pelo menos desde ali.
#[tokio::test]
async fn the_first_session_is_a_floor_while_the_series_is_incomplete() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let now = OffsetDateTime::now_utc();
    raw_market(&db, &pool, "selo-serie@prumo.test", now).await;
    let router = api(&db, "selo-serie@prumo.test");
    let first = today().year() - 7;
    sqlx::query("update cvm_tickers set trading_since = null, listed_since = null")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("update b3_history_assets set first_date = make_date($1, 1, 5)")
        .bind(first)
        .execute(&pool)
        .await
        .unwrap();
    let load = |from: i32, to: i32| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "insert into b3_history_years (year, status, attempted_at)
                 select y, 'loaded', now() from generate_series($1, $2) y",
            )
            .bind(from)
            .bind(to)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    load(first, today().year()).await;
    service(&db.store).refresh(now).await.unwrap();
    let read = seals(&router, &["FORT3"]).await;
    let profit = criterion(&read["seals"]["FORT3"], "profit");
    assert_eq!(profit["state"], "missing", "{profit}");
    assert_eq!(profit["reason"], "no_listing_date");

    // Com a série desde 1995, o primeiro pregão é a data: sete anos em bolsa.
    load(1995, first - 1).await;
    let report = service(&db.store)
        .refresh(now + Duration::minutes(30))
        .await
        .unwrap();
    assert!(report.ran);
    let read = seals(&router, &["FORT3"]).await;
    let profit = criterion(&read["seals"]["FORT3"], "profit");
    assert_eq!(profit["state"], "caution", "{profit}");
    assert_eq!(profit["note"], "recently_listed");
    assert_eq!(profit["listed_since"], format!("{first}-01-05"));
}

// ---------------------------------------------------- a nota calculada --

const GAMA: i32 = 99903;
const LEFT: i32 = 99902;

/// As DFP de `years` na leitura do resultado da operação, com as três companhias:
/// `FORT` deu prejuízo em 2010 e entregou até 2020; `GAMA`, prejuízo nenhum; a que
/// saiu da bolsa, prejuízo em todos os anos até 2019.
async fn operated(store: &Store, years: RangeInclusive<i32>, now: OffsetDateTime) {
    for year in years {
        let rows: Vec<OperatingYear> =
            [(FORTE, 2020, 2010), (GAMA, year, 2009), (LEFT, 2019, 2019)]
                .into_iter()
                .filter(|(_, last, _)| year <= *last)
                .map(|(cvm_code, _, losses_to)| OperatingYear {
                    cvm_code,
                    year,
                    result: if year <= losses_to {
                        dec!(-100)
                    } else {
                        dec!(100)
                    },
                })
                .collect();
        store
            .save_operating_results(
                &format!("operating:{year}"),
                year,
                &rows,
                &Validators::default(),
                now,
            )
            .await
            .unwrap();
    }
}

/// O cadastro da CVM com as três companhias de energia. `left` é o mercado da que
/// saiu; `None`: o cadastro de antes da categoria e do mercado, sem os de ninguém.
async fn registry(store: &Store, left: Option<&str>, now: OffsetDateTime) {
    let companies: Vec<Registration> = [
        (
            FORTE,
            "11.111.111/0001-11",
            "ATIVO",
            "Energia Elétrica",
            "BOLSA",
        ),
        (
            GAMA,
            "33.333.333/0001-33",
            "ATIVO",
            "Energia Elétrica",
            "BOLSA",
        ),
        (
            LEFT,
            "44.444.444/0001-44",
            "CANCELADA",
            "Emp. Adm. Part. - Energia Elétrica",
            left.unwrap_or_default(),
        ),
    ]
    .into_iter()
    .map(|(cvm_code, cnpj, status, activity, market)| Registration {
        cvm_code,
        cnpj: cnpj.into(),
        name: format!("COMPANHIA FICTICIA {cvm_code} S.A."),
        status: status.into(),
        issuer_status: None,
        sector: Some(activity.into()),
        constituted_on: None,
        share_control: None,
        category: left.map(|_| "Categoria A".into()),
        market: left.map(|_| market.into()),
    })
    .collect();
    store
        .save_registry("registry", &companies, &Validators::default(), now)
        .await
        .unwrap();
}

/// `GAMA` no Rastreador, no mesmo segmento de `FORT`.
async fn gama_listed(store: &Store, pool: &PgPool, now: OffsetDateTime) {
    let info = IssuerInfo {
        cvm_code: Some(GAMA),
        total_shares: Some(dec!(1000)),
    };
    store.save_issuer_code("GAMA", &info, now).await.unwrap();
    screened(pool, "GAMA3", "stock", dec!(1000000)).await;
    sqlx::query(
        "insert into sector_reference (source, code, sector, subsector, segment)
         select source, 'GAMA', sector, subsector, segment from sector_reference
          where code = 'FORT'",
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Do resultado da operação no banco à nota no selo: ela espera a DFP de todos os
/// anos e o mercado das companhias no cadastro, conta quem saiu da bolsa, e a
/// carteira de ninguém muda o número.
#[tokio::test]
async fn the_calculated_grade_waits_for_every_year_and_counts_who_left() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let now = OffsetDateTime::now_utc();
    let user = raw_market(&db, &pool, "selo-calculada@prumo.test", now).await;
    gama_listed(&db.store, &pool, now).await;
    let router = api(&db, "selo-calculada@prumo.test");
    let task = service(&db.store);
    let mut at = now;
    let mut round = || {
        at += Duration::minutes(30);
        let (task, router, at) = (&task, &router, at);
        async move {
            assert!(task.refresh(at).await.unwrap().ran);
            let read = seals(router, &["FORT3", "FORT11", "FAKE11"]).await;
            ["FORT3", "FORT11", "FAKE11"]
                .map(|symbol| criterion(&read["seals"][symbol], "segment").clone())
        }
    };

    // O cadastro de antes da categoria e do mercado, e um arquivo por ler.
    let closed = last_closed_year(today());
    registry(&db.store, None, now).await;
    operated(&db.store, 2010..=2011, now).await;
    operated(&db.store, 2013..=today().year(), now).await;
    let [share, _, fund] = round().await;
    assert_eq!(share["reason"], "stability_not_read", "{share}");
    assert_eq!(share["source"], "calculated");
    assert_eq!(share["calculated"], Value::Null);
    assert_eq!(fund["reason"], "segment_not_graded");

    // Todos os arquivos, e o cadastro ainda sem o mercado: a que saiu ficaria de
    // fora da conta, que sairia errada.
    operated(&db.store, 2012..=2012, now + Duration::seconds(1)).await;
    let [share, ..] = round().await;
    assert_eq!(share["reason"], "stability_not_read", "{share}");

    let later = now + Duration::seconds(2);
    registry(&db.store, Some("BOLSA"), later).await;
    let [share, unit, fund] = round().await;
    // A bolsa: (1/11 + 0 + 100%) ÷ 3 = 36,4%, e as três são do mesmo segmento.
    // O exercício do ano corrente de `GAMA` conta, e não estica o período.
    assert_eq!(
        share["calculated"],
        json!({ "grade": "perennial", "segment_grade": "perennial", "history": "mixed",
                "segment_loss_percent": 36.3636, "market_loss_percent": 36.3636,
                "segment_companies": 3, "essential": true, "loss_years": 1,
                "loss_year_list": [2010], "measured_years": 11, "period": { "from": "2010", "to": closed.to_string() } })
    );
    assert_eq!(
        (&share["state"], &share["reason"], &share["grade"]),
        (&json!("met"), &Value::Null, &json!("perennial"))
    );
    assert_eq!(share["source"], "calculated");
    assert_eq!(share["grade_scope"], Value::Null);
    assert_eq!(share["period"], share["calculated"]["period"]);
    assert_eq!(unit["calculated"], share["calculated"]);
    // O FII continua como era.
    assert_eq!(fund["reason"], "segment_not_graded");
    assert_eq!(fund["source"], "person");
    assert_eq!(fund["calculated"], Value::Null);

    // Os fatos guardam os números, nunca uma nota nem um limite.
    let (facts,): (String,) =
        sqlx::query_as("select facts::text from seal_facts where symbol = 'FORT3'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(facts.contains("segment_loss_percent"), "{facts}");
    assert!(!facts.contains("grade"), "{facts}");

    // Um papel da companhia que saiu, na carteira de alguém, não a põe entre as
    // listadas: os números ficam iguais.
    let info = IssuerInfo {
        cvm_code: Some(LEFT),
        total_shares: None,
    };
    db.store.save_issuer_code("SAIU", &info, now).await.unwrap();
    hold(&db.store, user, AssetClass::BrStocks, "SAIU3").await;
    let [after, ..] = round().await;
    assert_eq!(after["calculated"], share["calculated"]);

    // Fora do cadastro como companhia de bolsa, ela deixa a conta.
    let later = now + Duration::seconds(3);
    registry(&db.store, Some("BALCÃO ORGANIZADO"), later).await;
    let [alone, ..] = round().await;
    assert_eq!(alone["calculated"]["segment_companies"], 2);
    assert_eq!(alone["calculated"]["market_loss_percent"], 4.5455);
    // Um ano em onze (9,1%) passa da média da bolsa agora: desce um degrau.
    assert_eq!(alone["calculated"]["history"], "worse");
    assert_eq!(alone["grade"], "intermediate");
}

/// A nota da pessoa vence em cada escopo, com a calculada à vista, e tirá-la
/// volta à calculada; as configurações mostram a do segmento.
#[tokio::test]
async fn the_persons_grade_wins_and_taking_it_out_goes_back_to_the_calculated() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed_calculated(&db.store, &pool, OffsetDateTime::now_utc()).await;
    let router = api(&db, "selo-vence@prumo.test");
    let start = get(&router, SETTINGS).await.body;
    let segment = |body: &Value, sector: usize| {
        body["catalog"]["sectors"][sector]["segments"][0]["calculated"].clone()
    };
    assert_eq!(
        segment(&start, 0),
        json!({ "grade": "intermediate", "loss_percent": 12.05, "essential": false,
                "companies": 21 })
    );
    assert_eq!(segment(&start, 1)["grade"], "unstable");
    assert_eq!(
        segment(&start, 2),
        json!({ "grade": "perennial", "loss_percent": 13.8649, "essential": true, "companies": 45 })
    );
    assert_eq!(start["catalog"]["market_loss_percent"], 20.2082);
    assert!(start["catalog"]["fund_segments"][0]
        .get("calculated")
        .is_none());
    assert_eq!(
        start["coverage"],
        json!({ "companies": 4, "companies_graded": 0, "companies_calculated": 4, "funds": 2,
                "funds_graded": 0 })
    );

    let read = seals(&router, &["FORT3", "BETA3", "GAMA4", "BANC3", "FAKE11"]).await;
    for (symbol, expected, grade, history) in [
        ("FORT3", "all_met", "perennial", "clean"),
        ("BETA3", "attention", "intermediate", "worse"),
        ("GAMA4", "not_met", "unstable", "short"),
        ("BANC3", "caveat", "intermediate", "mixed"),
    ] {
        assert_eq!(level(&read, symbol), expected, "{symbol}");
        let found = criterion(&read["seals"][symbol], "segment");
        assert_eq!(found["grade"], grade, "{symbol}");
        assert_eq!(found["calculated"]["history"], history, "{symbol}");
        assert_eq!(found["source"], "calculated");
    }
    let clean = criterion(&read["seals"]["FORT3"], "segment");
    assert_eq!(clean["calculated"]["loss_year_list"], json!([]));
    assert_eq!(level(&read, "FAKE11"), "incomplete");

    for (scope, key) in [
        ("sector", "Utilidade Pública"),
        ("segment", ENERGY),
        ("asset", "BETA3"),
    ] {
        let grade =
            |grade: Value| json!({ "grades": [{ "scope": scope, "key": key, "grade": grade }] });
        let changed = change(&router, grade(json!("perennial"))).await;
        // A cobertura da calculada não muda com a da pessoa.
        assert_eq!(changed["coverage"]["companies_calculated"], 4);
        assert_eq!(changed["catalog"], start["catalog"]);
        let read = seals(&router, &["BETA3"]).await;
        let found = criterion(&read["seals"]["BETA3"], "segment");
        assert_eq!(
            (&found["grade"], &found["grade_scope"], &found["source"]),
            (&json!("perennial"), &json!(scope), &json!("person"))
        );
        assert_eq!(found["period"], Value::Null);
        assert_eq!(found["calculated"]["grade"], "intermediate");
        assert_eq!(level(&read, "BETA3"), "caveat");

        assert_eq!(change(&router, grade(Value::Null)).await, start, "{scope}");
        let read = seals(&router, &["BETA3"]).await;
        assert_eq!(level(&read, "BETA3"), "attention", "{scope}");
    }
}

// --------------------------------------------------- limites e notas --

#[tokio::test]
async fn the_settings_start_at_the_defaults_with_the_whole_catalog() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed(&db.store, &pool, OffsetDateTime::now_utc()).await;
    let router = api(&db, "selo-padrao@prumo.test");
    let start = get(&router, SETTINGS).await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.text);
    let limits = start.body["limits"].as_array().unwrap();
    assert_eq!(limits.len(), 14);
    assert!(limits.iter().all(|l| l["custom"] == false));
    assert_eq!(
        *find(&start.body["limits"], "key", "debt_met_max"),
        json!({ "key": "debt_met_max", "criterion": "debt", "kind": "company", "role": "met",
                "bound": "max", "unit": "multiple", "value": 2.0, "default": 2,
                "min": 0, "max": 20, "integer": false, "custom": false })
    );
    assert_eq!(start.body["grades"], json!([]));
    assert_eq!(
        start.body["catalog"],
        json!({
            "sectors": [
                { "name": "Financeiro", "count": 1, "segments": [
                    { "key": "Financeiro|Intermediários Financeiros|Bancos",
                      "subsector": "Intermediários Financeiros", "name": "Bancos",
                      "count": 1, "examples": ["BANC3"], "calculated": null }] },
                { "name": "Materiais Básicos", "count": 1, "segments": [
                    { "key": MINING, "subsector": "Mineração", "name": "Minerais Metálicos",
                      "count": 1, "examples": ["GAMA4"], "calculated": null }] },
                { "name": "Utilidade Pública", "count": 2, "segments": [
                    { "key": ENERGY, "subsector": "Energia Elétrica", "name": "Energia Elétrica",
                      "count": 2, "examples": ["FORT3", "BETA3"], "calculated": null }] }
            ],
            "market_loss_percent": null,
            "fund_segments": [
                { "key": "Logística", "name": "Logística", "count": 1, "examples": ["FAKE11"] },
                { "key": "none", "name": null, "count": 1, "examples": [] }
            ]
        })
    );
    assert_eq!(
        start.body["coverage"],
        json!({ "companies": 4, "companies_graded": 0, "companies_calculated": 0, "funds": 2,
                "funds_graded": 0 })
    );
}

#[tokio::test]
async fn the_limits_and_the_grades_change_the_seal_at_once_and_only_for_the_person() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed(&db.store, &pool, OffsetDateTime::now_utc()).await;
    let mine = api(&db, "selo-eu@prumo.test");
    let other = api(&db, "selo-outra@prumo.test");
    let untouched = get(&other, SETTINGS).await.body;
    let all = ["FORT3", "BETA3", "GAMA4", "BANC3", "FAKE11", "AAAA11"];

    // Sem nota, só decide quem já tem dois que não atendem.
    let read = seals(&mine, &all).await;
    assert_eq!(level(&read, "GAMA4"), "not_met");
    for symbol in ["FORT3", "BETA3", "BANC3", "FAKE11", "AAAA11"] {
        assert_eq!(level(&read, symbol), "incomplete", "{symbol}");
    }

    let changed = change(
        &mine,
        json!({ "grades": [
            { "scope": "sector", "key": "Utilidade Pública", "grade": "perennial" },
            { "scope": "sector", "key": "Financeiro", "grade": "unstable" },
            { "scope": "fund_segment", "key": "Logística", "grade": "perennial" },
            { "scope": "fund_segment", "key": "none", "grade": "intermediate" }
        ] }),
    )
    .await;
    assert_eq!(changed["grades"].as_array().unwrap().len(), 4);
    assert_eq!(
        changed["coverage"],
        json!({ "companies": 4, "companies_graded": 3, "companies_calculated": 0, "funds": 2,
                "funds_graded": 2 })
    );
    assert_eq!(changed, get(&mine, SETTINGS).await.body);
    let read = seals(&mine, &all).await;
    assert_eq!(level(&read, "FORT3"), "all_met");
    assert_eq!(level(&read, "BETA3"), "caveat");
    // O banco: a dívida sai da conta, e só o segmento não atende.
    assert_eq!(level(&read, "BANC3"), "attention");
    assert_eq!(
        read["seals"]["BANC3"]["counts"],
        json!({ "met": 2, "caution": 0, "unmet": 1, "missing": 0, "not_applicable": 1 })
    );
    let debt = criterion(&read["seals"]["BANC3"], "debt");
    assert_eq!(debt["reason"], "financial_template");
    assert_eq!(debt["facts"], json!([]));
    assert_eq!(level(&read, "FAKE11"), "all_met");
    // Vacância 8%, seis imóveis e segmento intermediário: três em atenção.
    assert_eq!(level(&read, "AAAA11"), "attention");

    // A nota mais específica vale; tirar volta à do setor.
    change(
        &mine,
        json!({ "grades": [
            { "scope": "segment", "key": ENERGY, "grade": "intermediate" },
            { "scope": "asset", "key": " fort3 ", "grade": "unstable" }
        ] }),
    )
    .await;
    let read = seals(&mine, &["FORT3", "BETA3"]).await;
    let segment = criterion(&read["seals"]["FORT3"], "segment");
    assert_eq!(
        (&segment["grade"], &segment["grade_scope"]),
        (&json!("unstable"), &json!("asset"))
    );
    let segment = criterion(&read["seals"]["BETA3"], "segment");
    assert_eq!(
        (&segment["grade"], &segment["grade_scope"]),
        (&json!("intermediate"), &json!("segment"))
    );
    assert_eq!(level(&read, "BETA3"), "attention");

    // Um limite mais folgado: a dívida de 2,4 passa a atender. A nota do
    // segmento sai, a do setor volta a valer.
    let changed = change(
        &mine,
        json!({ "limits": { "debt_met_max": 2.5 },
                "grades": [{ "scope": "segment", "key": ENERGY, "grade": null },
                           { "scope": "asset", "key": "FORT3", "grade": null }] }),
    )
    .await;
    let limit = find(&changed["limits"], "key", "debt_met_max");
    assert_eq!(
        (&limit["value"], &limit["custom"]),
        (&json!(2.5), &json!(true))
    );
    let read = seals(&mine, &["BETA3"]).await;
    assert_eq!(level(&read, "BETA3"), "all_met");
    assert_eq!(
        criterion(&read["seals"]["BETA3"], "debt")["limits"],
        json!({ "met": 2.5, "caution": 3.0 })
    );

    // `null` e o próprio valor padrão voltam ao padrão, sem linha no banco.
    for value in [Value::Null, json!(2)] {
        change(&mine, json!({ "limits": { "debt_met_max": 2.5 } })).await;
        let back = change(&mine, json!({ "limits": { "debt_met_max": value } })).await;
        assert_eq!(
            find(&back["limits"], "key", "debt_met_max")["custom"],
            false
        );
    }
    let (rows,): (i64,) = sqlx::query_as("select count(*) from seal_limits")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);

    // A outra pessoa não viu nada disso.
    assert_eq!(get(&other, SETTINGS).await.body, untouched);
    let theirs = seals(&other, &["FORT3", "BETA3"]).await;
    assert_eq!(level(&theirs, "FORT3"), "incomplete");

    // Apagar a pessoa leva as escolhas dela.
    sqlx::query("delete from users where email = 'selo-eu@prumo.test'")
        .execute(&pool)
        .await
        .unwrap();
    let (grades,): (i64,) = sqlx::query_as("select count(*) from seal_grades")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(grades, 0);
}

#[tokio::test]
async fn a_change_that_does_not_hold_changes_nothing() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed(&db.store, &pool, OffsetDateTime::now_utc()).await;
    let router = api(&db, "selo-valida@prumo.test");
    let grade =
        |scope: &str, key: &str, grade: &str| json!({ "scope": scope, "key": key, "grade": grade });
    let energy = grade("sector", "Utilidade Pública", "perennial");
    let many: Vec<Value> = (0..201)
        .map(|n| json!({ "scope": "asset", "key": format!("A{n:03}3"), "grade": null }))
        .collect();
    let cases = [
        json!({ "limits": { "debt_max": 2 } }),
        json!({ "limits": { "debt_met_max": 21 } }),
        json!({ "limits": { "debt_met_max": -1 } }),
        // Os dois limites invertidos, com um só no pedido e com os dois.
        json!({ "limits": { "debt_met_max": 3.5 } }),
        json!({ "limits": { "vacancy_met_max": 20, "vacancy_caution_max": 12 } }),
        json!({ "limits": { "properties_met_min": 4 } }),
        // Anos e imóveis são inteiros; o resto tem até quatro casas.
        json!({ "limits": { "profit_met_years": 9.5 } }),
        json!({ "limits": { "debt_met_max": 1.23456 } }),
        json!({ "grades": [grade("region", "Sul", "perennial")] }),
        json!({ "grades": [grade("sector", "Setor que não existe", "perennial")] }),
        json!({ "grades": [grade("sector", "Utilidade Pública", "great")] }),
        json!({ "grades": [grade("segment", "Energia Elétrica", "perennial")] }),
        // Quem não tem selo não recebe nota.
        json!({ "grades": [grade("asset", "PAPE11", "perennial")] }),
        json!({ "grades": [grade("asset", " ", "perennial")] }),
        json!({ "grades": [energy, grade("sector", "Utilidade Pública", "unstable")] }),
        json!({ "grades": [{ "scope": "sector", "key": "Utilidade Pública" }] }),
        json!({ "grades": many }),
        json!({ "limites": {} }),
        // O pedido vale inteiro ou não vale: a nota certa não entra.
        json!({ "limits": { "debt_met_max": 99 }, "grades": [energy] }),
    ];
    for body in cases {
        let reply = patch(&router, SETTINGS, body.clone()).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{body}: {}",
            reply.text
        );
        assert_eq!(reply.body["code"], "validation_failed", "{}", reply.text);
    }
    let (rows,): (i64,) = sqlx::query_as(
        "select (select count(*) from seal_limits) + (select count(*) from seal_grades)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 0);
    // Limites iguais valem, e o pedido vazio responde as escolhas de hoje.
    change(
        &router,
        json!({ "limits": { "debt_met_max": 3, "leverage_met_max": 12.3456 } }),
    )
    .await;
    let same = change(&router, json!({})).await;
    assert_eq!(
        find(&same["limits"], "key", "leverage_met_max")["value"],
        12.3456
    );
    // Tirar a nota de uma chave que saiu do catálogo também vale.
    change(
        &router,
        json!({ "grades": [{ "scope": "sector", "key": "Setor que saiu", "grade": null }] }),
    )
    .await;

    for body in [
        json!({ "symbols": [] }),
        json!({ "symbols": vec!["FORT3"; 201] }),
        json!({ "symbols": [" "] }),
        json!({ "symbols": ["X".repeat(61)] }),
        json!({}),
    ] {
        let reply = post(&router, SEALS, body.clone()).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
}

// ---------------------------------------------------------------- selo --

/// O selo é da pessoa: com prefixo de carteira, inclusive o de "Todas", as
/// rotas dele não existem.
#[tokio::test]
async fn the_seal_is_not_of_a_portfolio() {
    let db = database().await;
    let router = api(&db, "selo-prefixo@prumo.test");
    let user = db
        .store
        .ensure_user("selo-prefixo@prumo.test")
        .await
        .unwrap();
    assert_eq!(get(&router, SETTINGS).await.status, StatusCode::OK);
    for portfolio in [user.to_string(), "all".to_owned()] {
        let at = |route: &str| format!("/api/v1/portfolios/{portfolio}{route}");
        let replies = [
            get(&router, &at("/seal/settings")).await,
            patch(&router, &at("/seal/settings"), json!({ "limits": {} })).await,
            post(&router, &at("/seals"), json!({ "symbols": ["FORT3"] })).await,
            get(&router, &at("/seals/FORT3")).await,
        ];
        for reply in replies {
            assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.text);
        }
    }
}

#[tokio::test]
async fn one_seal_and_many_seals_say_the_same() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let at = time::macros::datetime!(2026-12-22 21:00 UTC);
    seed(&db.store, &pool, at).await;
    let router = api(&db, "selo-lote@prumo.test");
    // Repetido, em minúsculas e com espaço: uma chave só.
    let read = seals(&router, &["fort3", " FORT3 ", "GAMA4", "NOVO3", "Tesouro"]).await;
    assert_eq!(read["computed_at"], "2026-12-22T21:00:00Z");
    let symbols: Vec<&String> = read["seals"].as_object().unwrap().keys().collect();
    assert_eq!(symbols, ["FORT3", "GAMA4", "NOVO3", "TESOURO"]);
    assert_eq!(read["seals"]["NOVO3"]["reason"], "pending");
    assert_eq!(read["seals"]["TESOURO"]["reason"], "not_b3");
    for symbol in ["FORT3", "GAMA4", "NOVO3"] {
        let one = get(&router, &format!("{SEALS}/{}", symbol.to_lowercase())).await;
        assert_eq!(one.status, StatusCode::OK, "{}", one.text);
        assert_eq!(one.body, read["seals"][symbol]);
    }

    // O critério da dívida como o contrato o descreve.
    let last = today().year() - 1;
    let debt = criterion(&read["seals"]["GAMA4"], "debt");
    let facts: Vec<Value> = (last - 4..=last)
        .map(|year| {
            json!({ "label": year.to_string(), "value": if year == last { "5" } else { "1" },
                    "unit": "multiple", "key": year == last })
        })
        .collect();
    assert_eq!(
        *debt,
        json!({ "criterion": "debt", "state": "unmet", "reason": null, "value": 5.0,
                "unit": "multiple", "limits": { "met": 2.0, "caution": 3.0 }, "facts": facts,
                "period": { "from": (last - 4).to_string(), "to": last.to_string() },
                "source": "cvm_annual", "note": null })
    );
    // O segmento sem nota nenhuma leva os nove campos dele.
    assert_eq!(
        *criterion(&read["seals"]["GAMA4"], "segment"),
        json!({ "criterion": "segment", "state": "missing", "reason": "stability_not_read",
                "value": null, "unit": null, "limits": null, "facts": [], "period": null,
                "source": "calculated", "note": null, "grade": null, "grade_scope": null,
                "sector": "Materiais Básicos", "subsector": "Mineração",
                "segment": "Minerais Metálicos", "segment_key": MINING, "calculated": null })
    );
    // PN no Nível 1, sem linha no formulário de 2022.
    let tag = criterion(&read["seals"]["GAMA4"], "tag_along");
    assert_eq!(tag["reason"], "no_tag_along_data");
    assert_eq!(tag["source"], "b3_governance");

    let missing = get(&router, &format!("{SEALS}/{}", "X".repeat(61))).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    let old = call(&router, Method::GET, SEALS, None).await;
    assert_ne!(old.status, StatusCode::OK);
}

/// Um fato de uma versão mais nova (campo a mais) se lê; o que não se lê
/// espera a próxima rodada, sem derrubar os outros.
#[tokio::test]
async fn facts_of_another_version_do_not_break_the_read() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed(&db.store, &pool, OffsetDateTime::now_utc()).await;
    for sql in [
        "update seal_facts set facts = facts || '{\"novo\": [1, 2]}' where symbol = 'FORT3'",
        "update seal_facts set facts = '{\"exercises\": \"texto\"}' where symbol = 'BETA3'",
        "update seal_facts set reason = 'motivo_novo' where symbol = 'DELT3'",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let router = api(&db, "selo-versao@prumo.test");
    let read = seals(&router, &["FORT3", "BETA3", "DELT3"]).await;
    assert_eq!(level(&read, "FORT3"), "incomplete");
    assert_eq!(read["seals"]["BETA3"]["reason"], "pending");
    assert_eq!(read["seals"]["DELT3"]["reason"], "pending");
}

// --------------------------------------------------------- rastreador --

async fn screen(router: &Router, criteria: Value, page: Value) -> Value {
    let mut body = json!({ "criteria": criteria });
    if let (Some(body), Some(page)) = (body.as_object_mut(), page.as_object()) {
        body.extend(page.clone());
    }
    let reply = post(router, SCREEN, body).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    reply.body
}

fn symbols(page: &Value) -> Vec<&str> {
    page["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["symbol"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn the_screener_filters_by_the_level_and_counts_each_one() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed(&db.store, &pool, OffsetDateTime::now_utc()).await;
    let router = api(&db, "selo-rastreador@prumo.test");
    change(
        &router,
        json!({ "grades": [
            { "scope": "sector", "key": "Utilidade Pública", "grade": "perennial" },
            { "scope": "fund_segment", "key": "Logística", "grade": "perennial" }
        ] }),
    )
    .await;

    // Sem filtro: todos, cada um com o selo; as contagens têm os seis níveis.
    let whole = screen(&router, json!({ "universe": "stocks" }), json!({})).await;
    assert_eq!(
        symbols(&whole),
        ["BANC3", "BETA3", "DELT3", "FORT3", "GAMA4", "NOVO3"]
    );
    let counts = json!({ "all_met": 1, "caveat": 1, "attention": 0, "not_met": 1,
                         "incomplete": 1, "none": 2 });
    assert_eq!(whole["facets"]["seals"], counts);
    assert_eq!(whole["facets"]["universe"], 6);
    assert_eq!(
        find(&whole["rows"], "symbol", "BETA3")["seal"],
        json!({ "level": "caveat", "reason": null,
                "counts": { "met": 3, "caution": 1, "unmet": 0, "missing": 0, "not_applicable": 0 },
                "states": { "profit": "met", "debt": "caution", "tag_along": "met",
                            "segment": "met" } })
    );
    assert_eq!(
        find(&whole["rows"], "symbol", "NOVO3")["seal"]["reason"],
        "pending"
    );

    // Com o filtro: só os níveis pedidos, e as contagens do universo inteiro.
    for (levels, expected) in [
        (json!(["all_met"]), vec!["FORT3"]),
        (json!(["all_met", "caveat"]), vec!["BETA3", "FORT3"]),
        (json!(["none"]), vec!["DELT3", "NOVO3"]),
        (json!(["attention"]), vec![]),
        (
            json!([]),
            vec!["BANC3", "BETA3", "DELT3", "FORT3", "GAMA4", "NOVO3"],
        ),
    ] {
        let page = screen(
            &router,
            json!({ "universe": "stocks", "seals": levels }),
            json!({}),
        )
        .await;
        assert_eq!(symbols(&page), expected, "{levels}");
        assert_eq!(page["total"], expected.len(), "{levels}");
        assert_eq!(page["facets"]["seals"], counts);
    }

    // O filtro vem antes da página: o total é o dos que passam.
    let query = json!({ "universe": "stocks", "seals": ["all_met", "caveat", "not_met"],
                        "sort": "liquidity", "direction": "asc" });
    let first = screen(&router, query.clone(), json!({ "page": 1, "page_size": 2 })).await;
    assert_eq!(symbols(&first), ["GAMA4", "BETA3"]);
    assert_eq!(first["total"], 3);
    let second = screen(&router, query, json!({ "page": 2, "page_size": 2 })).await;
    assert_eq!(symbols(&second), ["FORT3"]);

    // Junto de outro filtro, e nos FIIs.
    let narrow = screen(
        &router,
        json!({ "universe": "stocks", "seals": ["all_met", "caveat"],
                "ranges": { "liquidity": { "min": 8500000 } } }),
        json!({}),
    )
    .await;
    assert_eq!(symbols(&narrow), ["FORT3"]);
    assert_eq!(narrow["facets"]["seals"], counts);
    let funds = screen(
        &router,
        json!({ "universe": "funds", "seals": ["all_met"] }),
        json!({}),
    )
    .await;
    assert_eq!(symbols(&funds), ["FAKE11"]);
    assert_eq!(
        funds["facets"]["seals"],
        json!({ "all_met": 1, "caveat": 0, "attention": 0, "not_met": 0, "incomplete": 1,
                "none": 1 })
    );

    // O selo não ordena lista, e nível que não existe não passa em branco.
    for criteria in [
        json!({ "universe": "stocks", "sort": "seal" }),
        json!({ "universe": "stocks", "seals": ["great"] }),
        json!({ "universe": "stocks", "seals": "all_met" }),
    ] {
        let reply = post(&router, SCREEN, json!({ "criteria": criteria })).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{criteria}: {}",
            reply.text
        );
    }
}

/// O filtro, a linha e as contagens usam a nota que vale: a calculada, até a
/// pessoa dar a dela.
#[tokio::test]
async fn the_screener_uses_the_calculated_grade() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed_calculated(&db.store, &pool, OffsetDateTime::now_utc()).await;
    let router = api(&db, "selo-rastreador-calculada@prumo.test");
    let query = json!({ "universe": "stocks", "seals": ["all_met", "caveat"] });
    let page = screen(&router, query.clone(), json!({})).await;
    assert_eq!(symbols(&page), ["BANC3", "FORT3"]);
    assert_eq!(
        find(&page["rows"], "symbol", "BANC3")["seal"]["states"]["segment"],
        "caution"
    );
    assert_eq!(
        page["facets"]["seals"],
        json!({ "all_met": 1, "caveat": 1, "attention": 1, "not_met": 1, "incomplete": 0,
                "none": 2 })
    );
    change(
        &router,
        json!({ "grades": [
            { "scope": "sector", "key": "Utilidade Pública", "grade": "unstable" },
            { "scope": "asset", "key": "BETA3", "grade": "perennial" }
        ] }),
    )
    .await;
    let page = screen(&router, query, json!({})).await;
    assert_eq!(symbols(&page), ["BANC3", "BETA3"]);
    assert_eq!(
        page["facets"]["seals"],
        json!({ "all_met": 0, "caveat": 2, "attention": 1, "not_met": 1, "incomplete": 0,
                "none": 2 })
    );
}

#[tokio::test]
async fn the_saved_screen_keeps_the_levels() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    seed(&db.store, &pool, OffsetDateTime::now_utc()).await;
    let router = api(&db, "selo-lista@prumo.test");
    let uri = "/api/v1/market/screens";
    let saved = post(
        &router,
        uri,
        json!({ "name": "Com selo",
                "criteria": { "universe": "stocks", "seals": ["not_met", "all_met"] } }),
    )
    .await;
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.text);
    assert_eq!(
        saved.body["criteria"]["seals"],
        json!(["not_met", "all_met"])
    );
    let listed = get(&router, uri).await;
    let criteria = &listed.body["screens"][0]["criteria"];
    assert_eq!(criteria["seals"], json!(["not_met", "all_met"]));
    let page = screen(&router, criteria.clone(), json!({})).await;
    assert_eq!(symbols(&page), ["GAMA4"]);

    // A lista sem o filtro continua como era: sem a chave.
    let plain = post(
        &router,
        uri,
        json!({ "name": "Sem selo", "criteria": { "universe": "funds" } }),
    )
    .await;
    assert!(plain.body["criteria"].get("seals").is_none());
    let bad = post(
        &router,
        uri,
        json!({ "name": "Errada", "criteria": { "universe": "stocks", "seals": ["great"] } }),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
}

/// Todo papel que a tarefa conhece volta do banco como foi gravado.
#[tokio::test]
async fn the_facts_come_back_as_they_were_saved() {
    let db = database().await;
    let at = OffsetDateTime::now_utc();
    let known = calculated_papers();
    db.store.save_seal_facts(&known, at).await.unwrap();
    let symbols: Vec<String> = known.keys().cloned().collect();
    let read = db.store.seal_facts(&symbols).await.unwrap();
    assert_eq!(read.len(), known.len());
    for (symbol, facts) in known {
        assert_eq!(read[&symbol].facts, facts, "{symbol}");
    }
}
