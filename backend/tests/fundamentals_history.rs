//! Histórico ano a ano e desconto de holding contra um Postgres de verdade e
//! uma CVM falsa: a gravação do Formulário de Referência e do Cadastral (a
//! versão mais nova vence, quem vendeu sai), os anos de FII sem tocar o
//! informe de hoje, a rodada que lê o FRE, o FCA, as DFP antigas e relê a DFP
//! lida por um leitor velho, e as duas rotas.
//!
//! Companhias, fundos, CNPJs, códigos e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::http::{Method, StatusCode};
use common::*;
use prumo::dividends::{DividendEvent, DividendHistory};
use prumo::domain::asset_class::AssetClass;
use prumo::domain::fundamentals::{
    Column, Figure, Filing, FilingKind, FundMonth, Gap, Line, Position, Registration, Scope,
    ShareKind, Statement, Vacancy,
};
use prumo::fundamentals::b3::{IssuerDirectory, IssuerInfo};
use prumo::fundamentals::cvm::FundMonthly;
use prumo::fundamentals::download::Validators;
use prumo::fundamentals::reference::{
    CapitalRow, DeclaredStake, HolderPosition, ReferenceForm, TickerRow,
};
use prumo::fundamentals::{FundamentalsService, ANNUAL_READER_VERSION};
use prumo::quotes::Quote;
use prumo::store::fundamentals::FundVacancy;
use prumo::store::{NewAsset, Store};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::{date, datetime};
use time::{Date, OffsetDateTime};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const NOW: OffsetDateTime = datetime!(2026-11-26 15:00 UTC);
const FORM: (Date, i32) = (date!(2026 - 12 - 31), 2);

fn known(figure: &serde_json::Value) -> f64 {
    figure["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("sem numero: {figure}"))
}

fn flow(year: i32, code: &str, desc: &str, value: Decimal) -> Line {
    Line {
        statement: if code.starts_with('7') {
            Statement::ValueAdded
        } else {
            Statement::Income
        },
        column: Column::Current,
        period_start: Date::from_calendar_date(year, time::Month::January, 1).ok(),
        period_end: Date::from_calendar_date(year, time::Month::December, 31).unwrap(),
        code: code.to_owned(),
        description: desc.to_owned(),
        value,
    }
}

fn balance(statement: Statement, year: i32, code: &str, desc: &str, value: Decimal) -> Line {
    Line {
        statement,
        column: Column::Current,
        period_start: None,
        period_end: Date::from_calendar_date(year, time::Month::December, 31).unwrap(),
        code: code.to_owned(),
        description: desc.to_owned(),
        value,
    }
}

/// A DFP fictícia de um exercício: receita 1000, EBIT 200, lucro 135, PL
/// 1000, dívida 300, caixa 100, JCP 20 e dividendos 34 (em reais). Com
/// `equity_income`, a equivalência patrimonial (a holding).
fn dfp(cvm: i32, year: i32, equity_income: Option<Decimal>) -> Filing {
    let mut lines = vec![
        flow(
            year,
            "3.01",
            "Receita de Venda de Bens e/ou Serviços",
            dec!(1000),
        ),
        flow(year, "3.03", "Resultado Bruto", dec!(400)),
        flow(
            year,
            "3.05",
            "Resultado Antes do Resultado Financeiro e dos Tributos",
            dec!(200),
        ),
        flow(
            year,
            "3.07",
            "Resultado Antes dos Tributos sobre o Lucro",
            dec!(180),
        ),
        flow(
            year,
            "3.08",
            "Imposto de Renda e Contribuição Social sobre o Lucro",
            dec!(-45),
        ),
        flow(
            year,
            "3.11",
            "Lucro/Prejuízo Consolidado do Período",
            dec!(135),
        ),
        flow(
            year,
            "7.04.01",
            "Depreciação, Amortização e Exaustão",
            dec!(-50),
        ),
        flow(
            year,
            "7.08.04.01",
            "Juros sobre o Capital Próprio",
            dec!(20),
        ),
        flow(year, "7.08.04.02", "Dividendos", dec!(34)),
        balance(
            Statement::Liabilities,
            year,
            "2.03",
            "Patrimônio Líquido Consolidado",
            dec!(1000),
        ),
        balance(
            Statement::Liabilities,
            year,
            "2.01.04",
            "Empréstimos e Financiamentos",
            dec!(100),
        ),
        balance(
            Statement::Liabilities,
            year,
            "2.02.01",
            "Empréstimos e Financiamentos",
            dec!(200),
        ),
        balance(
            Statement::Assets,
            year,
            "1.01.01",
            "Caixa e Equivalentes de Caixa",
            dec!(100),
        ),
        balance(
            Statement::Assets,
            year,
            "1.01.02",
            "Aplicações Financeiras",
            dec!(0),
        ),
    ];
    if let Some(value) = equity_income {
        lines.push(flow(
            year,
            "3.04.06",
            "Resultado de Equivalência Patrimonial",
            value,
        ));
    }
    Filing {
        cvm_code: cvm,
        kind: FilingKind::Annual,
        reference_date: Date::from_calendar_date(year, time::Month::December, 31).unwrap(),
        version: 1,
        scope: Scope::Consolidated,
        company_name: "CIA FICTICIA SA".into(),
        lines,
    }
}

fn registration(cvm: i32, cnpj: &str, name: &str, sector: &str) -> Registration {
    Registration {
        cvm_code: cvm,
        cnpj: cnpj.into(),
        name: name.into(),
        status: "ATIVO".into(),
        issuer_status: Some("FASE OPERACIONAL".into()),
        sector: Some(sector.into()),
        constituted_on: None,
        share_control: None,
        category: None,
        market: None,
    }
}

/// Uma indústria (INDU, 2.000 ações hoje, desdobramento de 2 por 1 em
/// 2025) e uma holding (HOLD) com o balanço de 2023 e 2024 gravados.
async fn companies(store: &Store) {
    store
        .save_registry(
            "registry",
            &[
                registration(
                    99931,
                    "11.111.111/0001-11",
                    "INDUSTRIA FICTICIA S.A.",
                    "Máquinas",
                ),
                registration(
                    99932,
                    "22.222.222/0001-22",
                    "HOLDING FICTICIA S.A.",
                    "Emp. Adm. Part. - Sem Setor Principal",
                ),
            ],
            &Validators::default(),
            NOW,
        )
        .await
        .unwrap();
    for (issuer, cvm, shares) in [("INDU", 99931, dec!(2000)), ("HOLD", 99932, dec!(300))] {
        store
            .save_issuer_code(
                issuer,
                &IssuerInfo {
                    cvm_code: Some(cvm),
                    total_shares: Some(shares),
                },
                NOW,
            )
            .await
            .unwrap();
    }
    let filings = vec![
        dfp(99931, 2023, None),
        dfp(99931, 2024, None),
        dfp(99932, 2024, Some(dec!(120))),
    ];
    store
        .save_company_filings(
            "annual:2024",
            &filings,
            &Validators::default(),
            &BTreeSet::from([99931, 99932]),
            NOW,
        )
        .await
        .unwrap();
}

async fn market(store: &Store) {
    let closes = vec![
        (date!(2023 - 12 - 28), dec!(30)),
        (date!(2024 - 12 - 26), dec!(26.5)),
        (date!(2024 - 12 - 27), dec!(27)),
        (date!(2025 - 01 - 02), dec!(27.5)),
    ];
    store
        .record_prices("INDU3.SA", &closes, &[], NOW)
        .await
        .unwrap();
    store
        .set_price_coverage("INDU3.SA", date!(2000 - 01 - 01))
        .await
        .unwrap();
    store
        .save_price_splits(
            "INDU3.SA",
            date!(2000 - 01 - 01),
            &[(date!(2025 - 06 - 02), dec!(2))],
            NOW,
        )
        .await
        .unwrap();
    store
        .save_dividends(
            "INDU3.SA",
            &DividendHistory {
                currency: "BRL".into(),
                events: vec![
                    DividendEvent {
                        ex_date: date!(2022 - 05 - 10),
                        amount: dec!(0.2),
                    },
                    DividendEvent {
                        ex_date: date!(2024 - 05 - 10),
                        amount: dec!(0.5),
                    },
                ],
            },
            NOW,
        )
        .await
        .unwrap();
}

async fn quote(store: &Store, symbol: &str, price: Decimal) {
    store
        .upsert_quote(
            &Quote {
                symbol: symbol.into(),
                price,
                currency: "BRL".into(),
                name: None,
                traded_at: None,
            },
            NOW,
        )
        .await
        .unwrap();
}

fn ticker(cnpj: &str, code: &str, kind: ShareKind) -> TickerRow {
    TickerRow {
        cnpj: cnpj.into(),
        ticker: code.into(),
        kind,
        preferred_class: String::new(),
        trading_since: None,
        listed_since: None,
        form: (date!(2026 - 01 - 01), 1),
    }
}

const HOLDER: &str = "22222222000122";
const BANK: &str = "33333333000133";
const PRIVATE: &str = "44444444000144";
const MINING: &str = "55555555000155";

fn stake(investee: &str, name: &str, percent: Decimal) -> DeclaredStake {
    DeclaredStake {
        holder_cnpj: HOLDER.into(),
        investee_cnpj: investee.into(),
        investee_name: name.into(),
        percent: Some(percent),
        form: FORM,
    }
}

fn capital(cnpj: &str, common: Decimal, preferred: Decimal) -> CapitalRow {
    CapitalRow {
        cnpj: cnpj.into(),
        common,
        preferred,
        approved_on: Some(date!(2025 - 12 - 15)),
        form: FORM,
    }
}

/// O FRE fictício: a holding declara 50% do banco (400 ON + 100 PN de 1.000
/// ações) e 100% de uma fechada.
fn reference_form() -> ReferenceForm {
    ReferenceForm {
        stakes: vec![
            stake(BANK, "BANCO FICTICIO S.A.", dec!(50)),
            stake(PRIVATE, "FECHADA FICTICIA S.A.", dec!(100)),
        ],
        investees: vec![(BANK.into(), (date!(2026 - 12 - 31), 5))],
        positions: vec![HolderPosition {
            holder_cnpj: HOLDER.into(),
            investee_cnpj: BANK.into(),
            position: Position {
                common: dec!(400),
                preferred: dec!(100),
                via: vec!["INTERMEDIARIA FICTICIA S.A.".into()],
                changed_on: Some(date!(2026 - 05 - 19)),
            },
            form: (date!(2026 - 12 - 31), 5),
        }],
        capital: vec![
            capital(HOLDER, dec!(100), dec!(200)),
            capital(BANK, dec!(600), dec!(400)),
        ],
    }
}

async fn holding_data(store: &Store) {
    store
        .save_reference_form(
            "reference_form:2026",
            &reference_form(),
            &Validators::default(),
            &BTreeSet::from([99932]),
            1,
            NOW,
        )
        .await
        .unwrap();
    store
        .save_registration_form(
            "registration_form:2026",
            &[
                ticker(HOLDER, "HOLD3", ShareKind::Common),
                ticker(HOLDER, "HOLD4", ShareKind::Preferred),
                ticker(BANK, "BANC3", ShareKind::Common),
                ticker(BANK, "BANC4", ShareKind::Preferred),
            ],
            &Validators::default(),
            NOW,
        )
        .await
        .unwrap();
    quote(store, "BANC3.SA", dec!(10)).await;
    quote(store, "BANC4.SA", dec!(12)).await;
    quote(store, "HOLD3.SA", dec!(9)).await;
}

async fn user(store: &Store, email: &str) {
    let user = store.ensure_user(email).await.unwrap();
    store
        .insert_asset(
            user,
            prumo::domain::portfolio::PortfolioId::first_of(user),
            &NewAsset {
                asset_class: AssetClass::BrStocks,
                symbol: Some("INDU3".into()),
                display_name: "INDU3".into(),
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

#[tokio::test]
async fn the_history_of_a_company_with_the_market_at_each_year_end() {
    let db = database().await;
    companies(&db.store).await;
    market(&db.store).await;
    user(&db.store, "historico@teste.local").await;
    let app = app(
        &db.store,
        "historico@teste.local",
        FakeQuotes::with_market(),
        "static",
    );

    let reply = call(
        &app.router,
        Method::GET,
        "/api/v1/fundamentals/history?symbol=indu3",
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["kind"], "company");
    let c = &reply.body["company"];
    assert_eq!(c["shares_basis"], "current_adjusted_by_splits");
    assert_eq!(c["holding"], false);
    let years = c["years"].as_array().unwrap();
    assert_eq!(years.len(), 2);
    let y = &years[1]["figures"];
    assert_eq!(years[1]["year"], 2024);
    assert_eq!(known(&y["gross_margin"]), 0.4);
    assert_eq!(known(&y["roic"]), 0.125);
    assert_eq!(known(&y["payout"]), 0.4);
    // Último pregão até 31/12/2024: 27, com as 1.000 ações daquele dia (2.000
    // de hoje desfeito o desdobramento de 2025).
    assert_eq!(y["price_date"], "2024-12-27");
    assert_eq!(known(&y["shares"]), 1000.0);
    assert_eq!(known(&y["market_cap"]), 27000.0);
    assert_eq!(known(&y["price_to_earnings"]), 200.0);
    assert_eq!(known(&y["price_to_book"]), 27.0);
    // (27.000 + 200) ÷ 200.
    assert_eq!(known(&y["ev_to_ebit"]), 136.0);
    // 0,5 na base de hoje = 1,0 na base de 2024, sobre 27.
    assert_eq!(known(&y["dividend_yield"]), 0.037037);
    // 2023: o histórico de proventos começa antes dele, e não houve provento.
    let y2023 = &years[0]["figures"];
    assert_eq!(known(&y2023["dividend_yield"]), 0.0);
    assert_eq!(y2023["price_date"], "2023-12-28");

    // FII e ETF: pela classe; símbolo inválido: 422.
    let fii = call(
        &app.router,
        Method::GET,
        "/api/v1/fundamentals/history?symbol=FICT11&class=br_reits",
        None,
    )
    .await;
    assert_eq!(fii.body["kind"], "unsupported");
    assert_eq!(fii.body["reason"], "pending");
    let etf = call(
        &app.router,
        Method::GET,
        "/api/v1/fundamentals/history?symbol=HASH11&class=crypto",
        None,
    )
    .await;
    assert_eq!(etf.body["reason"], "exchange_traded_product");
    for bad in [
        "/api/v1/fundamentals/history?symbol=W",
        "/api/v1/fundamentals/history?symbol=WEGE3&class=x",
    ] {
        let reply = call(&app.router, Method::GET, bad, None).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
    let pending = call(
        &app.router,
        Method::GET,
        "/api/v1/fundamentals/history?symbol=NADA3",
        None,
    )
    .await;
    assert_eq!(pending.body["reason"], "pending");
}

#[tokio::test]
async fn the_discount_of_a_holding_and_why_a_stake_stays_out() {
    let db = database().await;
    companies(&db.store).await;
    holding_data(&db.store).await;
    let quotes = FakeQuotes::with_market();
    // A PN da holding não está guardada: vem do provedor, sem gravar.
    quotes
        .prices
        .lock()
        .unwrap()
        .insert("HOLD4.SA".into(), (dec!(10), "BRL", "Holding PN"));
    let app = app(&db.store, "holding@teste.local", quotes, "static");

    let reply = call(
        &app.router,
        Method::GET,
        "/api/v1/fundamentals/holding?symbol=HOLD4",
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["kind"], "holding");
    let h = &reply.body["holding"];
    // 400 × 10 + 100 × 12 = 5.200; a holding: 100 × 9 + 200 × 10 = 2.900.
    assert_eq!(h["stakes_value"], 5200.0);
    assert_eq!(h["holding_value"], 2900.0);
    assert_eq!(h["discount"], 0.442308);
    assert_eq!(h["gap"], serde_json::Value::Null);
    assert_eq!(h["stakes_reference"], "2026-12-31");
    assert_eq!(h["counted"][0]["name"], "BANCO FICTICIO S.A.");
    assert_eq!(h["counted"][0]["counted_percent"], 50.0);
    assert_eq!(h["counted"][0]["via"][0], "INTERMEDIARIA FICTICIA S.A.");
    assert_eq!(h["counted"][0]["weight"], 1.0);
    assert_eq!(h["outside"][0]["issue"], "not_listed");
    assert!(db
        .store
        .quotes(&["HOLD4.SA".into()])
        .await
        .unwrap()
        .is_empty());

    // Quem não é holding: nada a mostrar.
    let industry = call(
        &app.router,
        Method::GET,
        "/api/v1/fundamentals/holding?symbol=INDU3",
        None,
    )
    .await;
    assert_eq!(industry.body["kind"], "not_holding");

    // A holding passa a declarar uma mineradora listada sem a quantidade de
    // ações na posição acionária: o desconto fica sem número.
    let mut newer = reference_form();
    newer
        .stakes
        .push(stake(MINING, "MINERADORA FICTICIA S.A.", dec!(3.6)));
    for s in &mut newer.stakes {
        s.form = (date!(2026 - 12 - 31), 3);
    }
    newer.positions.clear();
    newer.investees.clear();
    newer.capital.clear();
    db.store
        .save_reference_form(
            "reference_form:2026",
            &newer,
            &Validators::default(),
            &BTreeSet::from([99932]),
            1,
            NOW,
        )
        .await
        .unwrap();
    db.store
        .save_registration_form(
            "registration_form:2026",
            &[ticker(MINING, "MINE3", ShareKind::Common)],
            &Validators::default(),
            NOW,
        )
        .await
        .unwrap();
    let reply = call(
        &app.router,
        Method::GET,
        "/api/v1/fundamentals/holding?symbol=HOLD4",
        None,
    )
    .await;
    let h = &reply.body["holding"];
    assert_eq!(h["discount"], serde_json::Value::Null);
    assert_eq!(h["gap"], "incomplete_stakes");
    let issues: Vec<&str> = h["outside"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["issue"].as_str().unwrap())
        .collect();
    assert!(issues.contains(&"quantity_not_declared"), "{issues:?}");
}

#[tokio::test]
async fn a_newer_form_replaces_the_older_and_an_older_never_undoes_it() {
    let db = database().await;
    holding_data(&db.store).await;
    // O formulário do banco de 2025 (versão menor), com outra quantidade: não
    // troca a posição gravada da versão mais nova.
    let mut older = reference_form();
    older.stakes.clear();
    older.capital.clear();
    older.investees = vec![(BANK.into(), (date!(2025 - 12 - 31), 9))];
    older.positions[0].position.common = dec!(1);
    older.positions[0].form = (date!(2025 - 12 - 31), 9);
    db.store
        .save_reference_form(
            "reference_form:2025",
            &older,
            &Validators::default(),
            &BTreeSet::new(),
            1,
            NOW,
        )
        .await
        .unwrap();
    let inputs = db.store.holding_inputs(HOLDER).await.unwrap();
    let bank = inputs
        .stakes
        .iter()
        .find(|s| s.investee_cnpj == BANK)
        .unwrap();
    assert_eq!(bank.position.as_ref().unwrap().common, dec!(400));
    assert_eq!(bank.tickers.len(), 2);
    assert_eq!(inputs.tickers.len(), 2);
    assert_eq!(
        inputs.capital.unwrap().preferred,
        dec!(200),
        "capital da holding"
    );

    // A versão nova do formulário do banco sem a holding: a posição sai.
    let mut sold = reference_form();
    sold.stakes.clear();
    sold.capital.clear();
    sold.positions.clear();
    sold.investees = vec![(BANK.into(), (date!(2027 - 12 - 31), 1))];
    db.store
        .save_reference_form(
            "reference_form:2027",
            &sold,
            &Validators::default(),
            &BTreeSet::new(),
            1,
            NOW,
        )
        .await
        .unwrap();
    let inputs = db.store.holding_inputs(HOLDER).await.unwrap();
    assert!(inputs
        .stakes
        .iter()
        .find(|s| s.investee_cnpj == BANK)
        .unwrap()
        .position
        .is_none());

    // A companhia que deixou a bolsa: a versão nova sem código apaga a velha.
    db.store
        .save_registration_form(
            "registration_form:2027",
            &[TickerRow {
                cnpj: BANK.into(),
                ticker: String::new(),
                kind: ShareKind::Common,
                preferred_class: String::new(),
                trading_since: None,
                listed_since: None,
                form: (date!(2027 - 01 - 01), 1),
            }],
            &Validators::default(),
            NOW,
        )
        .await
        .unwrap();
    let inputs = db.store.holding_inputs(HOLDER).await.unwrap();
    assert!(inputs
        .stakes
        .iter()
        .find(|s| s.investee_cnpj == BANK)
        .unwrap()
        .tickers
        .is_empty());
}

fn month(cnpj: &str, day: Date, version: i32, net_assets: Decimal) -> FundMonth {
    FundMonth {
        cnpj: cnpj.into(),
        reference_date: day,
        version,
        net_assets: Some(net_assets),
        shares: Some(dec!(10000)),
        dividend_yield: Some(dec!(0.007)),
    }
}

#[tokio::test]
async fn an_old_fund_year_feeds_the_history_and_leaves_today_alone() {
    let db = database().await;
    let cnpj = "00.000.000/0001-91";
    let year_end = vec![month(cnpj, date!(2018 - 12 - 01), 1, dec!(900000))];
    db.store
        .save_fund_monthly_years(
            "fund_monthly:2018",
            &FundMonthly {
                reports: Vec::new(),
                months: year_end,
            },
            false,
            &Validators::default(),
            NOW,
        )
        .await
        .unwrap();
    // Um mês mais velho do mesmo ano não troca o de dezembro.
    let november = vec![month(cnpj, date!(2018 - 11 - 01), 1, dec!(1))];
    db.store
        .save_fund_monthly_years(
            "fund_monthly:2018",
            &FundMonthly {
                reports: Vec::new(),
                months: november,
            },
            false,
            &Validators::default(),
            NOW,
        )
        .await
        .unwrap();
    db.store
        .save_fund_quarterly_years(
            "fund_quarterly:2018",
            &[FundVacancy {
                cnpj: cnpj.into(),
                vacancy: Vacancy {
                    reference_date: date!(2018 - 12 - 31),
                    value: Figure::known(dec!(0.07)),
                    properties: 3,
                },
            }],
            false,
            &Validators::default(),
            NOW,
        )
        .await
        .unwrap();
    db.store
        .save_fund_quarterly_years(
            "fund_quarterly:2019",
            &[FundVacancy {
                cnpj: cnpj.into(),
                vacancy: Vacancy {
                    reference_date: date!(2019 - 12 - 31),
                    value: Figure::missing(Gap::NoRentalProperty),
                    properties: 0,
                },
            }],
            false,
            &Validators::default(),
            NOW,
        )
        .await
        .unwrap();
    let years = db.store.fund_year_reports(cnpj).await.unwrap();
    assert_eq!(years.len(), 2);
    assert_eq!(years[0].year, 2018);
    assert_eq!(years[0].net_assets, Some(dec!(900000)));
    assert_eq!(years[0].nav_reference_date, Some(date!(2018 - 12 - 01)));
    assert_eq!(years[0].vacancy, Some(Figure::known(dec!(0.07))));
    assert_eq!(
        years[1].vacancy,
        Some(Figure::missing(Gap::NoRentalProperty))
    );
    assert_eq!(years[1].net_assets, None);
    // O informe de hoje e a série mensal não foram tocados.
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (funds,): (i64,) = sqlx::query_as("select count(*) from cvm_funds")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (months,): (i64,) = sqlx::query_as("select count(*) from cvm_fund_months")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (vacancy,): (i64,) = sqlx::query_as("select count(*) from cvm_fund_vacancy")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!((funds, months, vacancy), (0, 0, 0));
}

// ------------------------------------------------------------ a rodada --

fn latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .collect()
}

/// Escrito em fluxo: o tamanho de cada entrada só no data descriptor, depois
/// dos dados (o caso que a leitura do zip em fluxo recusava).
fn zip(files: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut writer = zip::ZipWriter::new_stream(&mut out);
        let options = zip::write::SimpleFileOptions::default();
        for (name, content) in files {
            writer.start_file(name.as_str(), options).unwrap();
            writer.write_all(&latin1(content)).unwrap();
        }
        writer.finish().unwrap();
    }
    out
}

const FLOW: &str = "CNPJ_CIA;DT_REFER;VERSAO;DENOM_CIA;CD_CVM;GRUPO_DFP;MOEDA;ESCALA_MOEDA;ORDEM_EXERC;DT_INI_EXERC;DT_FIM_EXERC;CD_CONTA;DS_CONTA;VL_CONTA;ST_CONTA_FIXA";
const BALANCE: &str = "CNPJ_CIA;DT_REFER;VERSAO;DENOM_CIA;CD_CVM;GRUPO_DFP;MOEDA;ESCALA_MOEDA;ORDEM_EXERC;DT_FIM_EXERC;CD_CONTA;DS_CONTA;VL_CONTA;ST_CONTA_FIXA";

/// A DFP de 2012 de uma companhia fictícia, com os proventos na DVA.
fn old_dfp() -> Vec<u8> {
    let row = |code: &str, desc: &str, value: i64| {
        format!("00.000.000/0001-00;2012-12-31;1;CIA FICTICIA SA;099931;DF;REAL;MIL;ÚLTIMO;2012-01-01;2012-12-31;{code};{desc};{value}.0000000000;S")
    };
    let dre = [
        FLOW.to_owned(),
        row("3.01", "Receita de Venda de Bens e/ou Serviços", 1000),
        row(
            "3.05",
            "Resultado Antes do Resultado Financeiro e dos Tributos",
            150,
        ),
        row("3.11", "Lucro/Prejuízo Consolidado do Período", 100),
    ]
    .join("\r\n");
    let dva = [
        FLOW.to_owned(),
        row("7.08.04.01", "Juros sobre o Capital Próprio", 10),
        row("7.08.04.02", "Dividendos", 15),
    ]
    .join("\r\n");
    let bpp = [
        BALANCE.to_owned(),
        "00.000.000/0001-00;2012-12-31;1;CIA FICTICIA SA;099931;DF;REAL;MIL;ÚLTIMO;2012-12-31;2.03;Patrimônio Líquido Consolidado;500.0000000000;S".to_owned(),
    ]
    .join("\r\n");
    zip(&[
        ("dfp_cia_aberta_BPA_con_2012.csv".into(), BALANCE.to_owned()),
        ("dfp_cia_aberta_BPP_con_2012.csv".into(), bpp),
        ("dfp_cia_aberta_DRE_con_2012.csv".into(), dre),
        ("dfp_cia_aberta_DRE_ind_2012.csv".into(), FLOW.to_owned()),
        ("dfp_cia_aberta_DVA_con_2012.csv".into(), dva),
    ])
}

fn fre_2026() -> Vec<u8> {
    let capital = [
        "CNPJ_Companhia;Data_Referencia;Versao;ID_Documento;Nome_Companhia;ID_Capital_Social;Tipo_Capital;Data_Autorizacao_Aprovacao;Valor_Capital;Prazo_Integralizacao;Quantidade_Acoes_Ordinarias;Quantidade_Acoes_Preferenciais;Quantidade_Total_Acoes",
        "11.111.111/0001-11;2026-12-31;1;1;INDUSTRIA;1;Capital Emitido;2025-01-01;1;;2000;0;2000",
    ]
    .join("\r\n");
    let stakes = [
        "CNPJ_Companhia;Data_Referencia;Versao;ID_Documento;Nome_Companhia;ID_Sociedade;Razao_Social;CNPJ;Tipo_Sociedade;Descricao_Atividades;Pais_Sede;UF_Sede;Municipio_Sede;Participacao_Emissor;Possui_Registro_CVM;Codigo_CVM;Razao_Aquisicao_Manutencao;Data_Valor_Mercado;Data_Valor_Contabil;Valor_Mercado;Valor_Contabil",
        "11.111.111/0001-11;2026-12-31;1;1;INDUSTRIA;1;CONTROLADA FICTICIA;66666666000166;;;;;;100.00000000;;;;;;;",
    ]
    .join("\r\n");
    let positions = "CNPJ_Companhia;Data_Referencia;Versao;ID_Documento;Nome_Companhia;ID_Acionista;Acionista;Tipo_Pessoa_Acionista;CPF_CNPJ_Acionista;ID_Acionista_Relacionado;Acionista_Relacionado;Tipo_Pessoa_Acionista_Relacionado;CPF_CNPJ_Acionista_Relacionado;Quantidade_Acao_Ordinaria_Circulacao;Percentual_Acao_Ordinaria_Circulacao;Quantidade_Acao_Preferencial_Circulacao;Percentual_Acao_Preferencial_Circulacao;Quantidade_Total_Acoes_Circulacao;Percentual_Total_Acoes_Circulacao;Nacionalidade;Sigla_UF;Residente_Exterior;Representante_Legal;Tipo_Pessoa_Representante_Legal;CPF_CNPJ_Representante_legal;Data_Composicao_Capital_Social;Data_Ultima_Alteracao;Acionista_Controlador;Participante_Acordo_Acionistas".to_owned();
    zip(&[
        ("fre_cia_aberta_capital_social_2026.csv".into(), capital),
        (
            "fre_cia_aberta_participacao_sociedade_2026.csv".into(),
            stakes,
        ),
        (
            "fre_cia_aberta_posicao_acionaria_2026.csv".into(),
            positions,
        ),
    ])
}

fn fca_2026() -> Vec<u8> {
    let rows = [
        "CNPJ_Companhia;Data_Referencia;Versao;ID_Documento;Nome_Empresarial;Valor_Mobiliario;Sigla_Classe_Acao_Preferencial;Classe_Acao_Preferencial;Codigo_Negociacao;Composicao_BDR_Unit;Mercado;Sigla_Entidade_Administradora;Entidade_Administradora;Data_Inicio_Negociacao;Data_Fim_Negociacao;Segmento;Data_Inicio_Listagem;Data_Fim_Listagem",
        "11.111.111/0001-11;2026-01-01;1;1;INDUSTRIA;Ações Ordinárias;;;INDU3;;Bolsa;B3;B3;2006-01-01;;Novo Mercado;1990-01-01;",
    ]
    .join("\r\n");
    zip(&[("fca_cia_aberta_valor_mobiliario_2026.csv".into(), rows)])
}

fn fund_monthly_2016() -> Vec<u8> {
    // O formato antigo: `CNPJ_Fundo` e `Nome_Fundo`, sem o "Classe".
    let general = [
        "CNPJ_Fundo;Data_Referencia;Versao;Data_Entrega;Nome_Fundo;Data_Funcionamento;Publico_Alvo;Codigo_ISIN;Quantidade_Cotas_Emitidas",
        "00.000.000/0001-91;2016-12-01;1;2017-01-10;FUNDO FICTICIO FII;2010-01-01;Geral;BRFICTCTF000;10000",
    ]
    .join("\r\n");
    let complement = [
        "CNPJ_Fundo;Data_Referencia;Versao;Data_Informacao_Numero_Cotistas;Total_Numero_Cotistas;Valor_Ativo;Patrimonio_Liquido;Cotas_Emitidas;Valor_Patrimonial_Cotas",
        "00.000.000/0001-91;2016-11-01;1;2016-11-01;10;0;800000;10000;80",
        "00.000.000/0001-91;2016-12-01;1;2016-12-01;10;0;850000;10000;85",
    ]
    .join("\r\n");
    zip(&[
        ("inf_mensal_fii_complemento_2016.csv".into(), complement),
        ("inf_mensal_fii_geral_2016.csv".into(), general),
    ])
}

struct Codes;

#[async_trait]
impl IssuerDirectory for Codes {
    async fn issuer(&self, issuer: &str) -> Result<IssuerInfo, String> {
        let code = (issuer == "INDU").then_some(99931);
        Ok(IssuerInfo {
            cvm_code: code,
            total_shares: code.map(|_| dec!(2000)),
        })
    }
}

async fn serve(server: &MockServer, route: &str, body: Vec<u8>) {
    Mock::given(method("GET"))
        .and(path(route.to_owned()))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("etag", format!("\"{route}\"").as_str())
                .set_body_bytes(body),
        )
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_round_reads_the_old_filings_the_forms_and_the_old_fund_reports() {
    let db = database().await;
    let server = MockServer::start().await;
    let registry = "CNPJ_CIA;DENOM_SOCIAL;DENOM_COMERC;DT_REG;DT_CONST;DT_CANCEL;MOTIVO_CANCEL;SIT;DT_INI_SIT;CD_CVM;SETOR_ATIV;TP_MERC;CATEG_REG;DT_INI_CATEG;SIT_EMISSOR;DT_INI_SIT_EMISSOR;CONTROLE_ACIONARIO;TP_ENDER\r\n11.111.111/0001-11;INDUSTRIA FICTICIA S.A.;X;2010-01-01;2000-01-01;;;ATIVO;2010-01-01;99931;Máquinas;BOLSA;A;2010-01-01;FASE OPERACIONAL;2010-01-01;PRIVADO;SEDE";
    serve(
        &server,
        "/dados/CIA_ABERTA/CAD/DADOS/cad_cia_aberta.csv",
        latin1(registry),
    )
    .await;
    serve(
        &server,
        "/dados/CIA_ABERTA/DOC/DFP/DADOS/dfp_cia_aberta_2012.zip",
        old_dfp(),
    )
    .await;
    serve(
        &server,
        "/dados/CIA_ABERTA/DOC/FRE/DADOS/fre_cia_aberta_2026.zip",
        fre_2026(),
    )
    .await;
    serve(
        &server,
        "/dados/CIA_ABERTA/DOC/FCA/DADOS/fca_cia_aberta_2026.zip",
        fca_2026(),
    )
    .await;
    serve(
        &server,
        "/dados/FII/DOC/INF_MENSAL/DADOS/inf_mensal_fii_2016.zip",
        fund_monthly_2016(),
    )
    .await;
    let owner = db.store.ensure_user("rodada@teste.local").await.unwrap();
    for (class, symbol) in [
        (AssetClass::BrStocks, "INDU3"),
        (AssetClass::BrReits, "FICT11"),
    ] {
        db.store
            .insert_asset(
                owner,
                prumo::domain::portfolio::PortfolioId::first_of(owner),
                &NewAsset {
                    asset_class: class,
                    symbol: Some(symbol.into()),
                    display_name: symbol.into(),
                    quantity: dec!(1),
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
    let service =
        FundamentalsService::new(db.store.clone(), reqwest::Client::new(), Arc::new(Codes))
            .with_base(&server.uri())
            .with_timing(Duration::ZERO, Duration::ZERO);
    let report = service.round(NOW).await;
    assert_eq!(report.failed, 0, "{report:?}");
    // Cadastro, a DFP de 2012 (e, dela, o resultado da operação), o FRE, o FCA e o
    // informe mensal de 2016.
    assert_eq!(report.updated, 6, "{report:?}");

    let states = db.store.cvm_source_states().await.unwrap();
    assert_eq!(states["annual:2012"].reader_version, ANNUAL_READER_VERSION);
    assert_eq!(states["reference_form:2026"].reader_version, 1);
    // O ano que não existe (404) também fica com a versão: não é pedido de novo.
    assert_eq!(states["annual:2011"].reader_version, ANNUAL_READER_VERSION);
    // A DFP de 2012 trouxe os proventos da DVA.
    let inputs = db.store.company_inputs("INDU").await.unwrap().unwrap();
    let lines = &inputs.filings[0].lines;
    assert!(lines.iter().any(|l| l.code == "7.08.04.02"));
    // O FRE: a participação declarada e o capital; o FCA: o código.
    let holding = db.store.holding_inputs("11111111000111").await.unwrap();
    assert_eq!(holding.stakes.len(), 1);
    assert_eq!(holding.stakes[0].investee_cnpj, "66666666000166");
    assert_eq!(holding.capital.unwrap().common, dec!(2000));
    assert_eq!(holding.tickers[0].code, "INDU3");
    // O informe de 2016 (formato antigo) foi para o histórico, e só para ele.
    let years = db
        .store
        .fund_year_reports("00.000.000/0001-91")
        .await
        .unwrap();
    assert_eq!(years.len(), 1);
    assert_eq!(years[0].net_assets, Some(dec!(850000)));
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (funds,): (i64,) = sqlx::query_as("select count(*) from cvm_funds")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(funds, 0);

    // O formulário trouxe o começo da negociação e da listagem do código.
    let dates: Vec<(String, Option<Date>, Option<Date>)> =
        sqlx::query_as("select ticker, trading_since, listed_since from cvm_tickers")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        dates,
        vec![(
            "INDU3".to_owned(),
            Some(date!(2006 - 01 - 01)),
            Some(date!(1990 - 01 - 01))
        )]
    );
    assert!(!db.store.ticker_dates_missing(2026).await.unwrap());
    // Um pod de antes das datas regrava os códigos: o arquivo é lido de novo,
    // inteiro, e uma vez só.
    sqlx::query("update cvm_tickers set dates_read = false, listed_since = null")
        .execute(&pool)
        .await
        .unwrap();
    assert!(db.store.ticker_dates_missing(2026).await.unwrap());
    let filled = service.round(NOW + time::Duration::minutes(10)).await;
    assert_eq!(filled.updated, 1, "{filled:?}");
    assert!(!db.store.ticker_dates_missing(2026).await.unwrap());
    let settled = service.round(NOW + time::Duration::minutes(20)).await;
    assert_eq!(settled.updated, 0, "{settled:?}");

    // Um leitor de DFP mais velho tinha lido o arquivo: a rodada seguinte o lê
    // de novo, inteiro (sem o GET condicional).
    sqlx::query("update cvm_sources set reader_version = 0 where source = 'annual:2012'")
        .execute(&pool)
        .await
        .unwrap();
    let again = service.round(NOW + time::Duration::hours(1)).await;
    assert_eq!(again.updated, 1, "{again:?}");
    let states = db.store.cvm_source_states().await.unwrap();
    assert_eq!(states["annual:2012"].reader_version, ANNUAL_READER_VERSION);
}
