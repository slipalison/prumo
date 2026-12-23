//! A medida da rodada do universo (proposta § 6.4, relatório da frente D):
//! um banco cheio como o de produção (~660 ações, units e FIIs, com balanços,
//! informes, proventos, 10 anos de histórico do Yahoo e ~290 pregões da
//! COTAHIST, tudo inventado) e o pool de 4 conexões de uma réplica. Mede o tempo, o pico de memória do heap,
//! as conexões em uso e os pedidos ao Yahoo de cada passo.
//!
//! Pesado: fica fora do `cargo test` de sempre. Rodar com
//! `cargo test --test universe_measure -- --ignored --nocapture`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration as StdDuration, Instant};

use async_trait::async_trait;
use common::*;
use prumo::auto_answers::AutoAnswerService;
use prumo::dividends::{DividendError, DividendEvent, DividendHistory, DividendProvider};
use prumo::domain::fundamentals::{
    Column, Figure, Filing, FilingKind, FundReport, Line, Registration, Scope, Statement, Vacancy,
};
use prumo::domain::income::today_in_brazil;
use prumo::domain::income_auto::CashAnnouncement;
use prumo::domain::sector::{FundComposition, SectorSource};
use prumo::fundamentals::download::Validators;
use prumo::income::IncomeService;
use prumo::sectors::SectorEntry;
use prumo::store::fundamentals::FundVacancy;
use prumo::store::market::IssuerFacts;
use prumo::store::Store;
use prumo::universe_answers::UniverseAnswerService;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use sqlx::PgPool;
use time::{Date, Duration, Month, OffsetDateTime, Weekday};

// ------------------------------------------------- a memória --

/// A memória residente do processo de teste, em bytes: `/proc/self/status`
/// no Linux (como no pod), o working set pelo PowerShell no Windows.
fn resident() -> Option<u64> {
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
        let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        return Some(kib * 1024);
    }
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("(Get-Process -Id {}).WorkingSet64", std::process::id()),
        ])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

// ------------------------------------------------- o banco cheio --

const STOCKS: usize = 370;
/// Dias úteis da COTAHIST guardada: os 420 dias de calendário do retorno de 12
/// meses (`market::HISTORY_DAYS`).
const SESSIONS: usize = 290;
const UNITS: usize = 11;
const FUNDS: usize = 280;
/// ETFs da B3 com pregão guardado (a lista da B3 tem ~150, de ações, de
/// renda fixa e de cripto).
const ETFS: usize = 150;

fn issuer(i: usize) -> String {
    let letter = |n: usize| char::from(b'A' + u8::try_from(n % 26).unwrap());
    format!("Z{}{}{}", letter(i / 676), letter(i / 26), letter(i))
}

fn today() -> Date {
    today_in_brazil(OffsetDateTime::now_utc())
}

fn weekdays(count: usize) -> Vec<Date> {
    let mut out = Vec::new();
    let mut day = today();
    while out.len() < count {
        if !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday) {
            out.push(day);
        }
        day -= Duration::days(1);
    }
    out
}

struct Paper {
    symbol: String,
    issuer: String,
    isin: String,
    kind: &'static str,
    code: i32,
}

fn papers() -> Vec<Paper> {
    (0..STOCKS + UNITS + FUNDS)
        .map(|i| {
            let issuer = issuer(i);
            let (kind, suffix) = if i < STOCKS {
                ("stock", "3")
            } else if i < STOCKS + UNITS {
                ("unit", "11")
            } else {
                ("fund", "11")
            };
            Paper {
                symbol: format!("{issuer}{suffix}"),
                isin: format!("BR{issuer}X{i:05}"),
                issuer,
                kind,
                code: 900_000 + i32::try_from(i).unwrap(),
            }
        })
        .collect()
}

fn line(
    statement: Statement,
    year: i32,
    code: &str,
    description: &str,
    value: i64,
    flow: bool,
) -> Line {
    Line {
        statement,
        column: Column::Current,
        period_start: flow.then(|| Date::from_calendar_date(year, Month::January, 1).unwrap()),
        period_end: Date::from_calendar_date(year, Month::December, 31).unwrap(),
        code: code.to_owned(),
        description: description.to_owned(),
        value: Decimal::from(value),
    }
}

fn dfp(code: i32, year: i32) -> Filing {
    Filing {
        cvm_code: code,
        kind: FilingKind::Annual,
        reference_date: Date::from_calendar_date(year, Month::December, 31).unwrap(),
        version: 1,
        scope: Scope::Consolidated,
        company_name: format!("COMPANHIA {code}"),
        lines: vec![
            line(
                Statement::Income,
                year,
                "3.01",
                "Receita de Venda de Bens e/ou Serviços",
                1800,
                true,
            ),
            line(
                Statement::Income,
                year,
                "3.05",
                "Resultado Antes do Resultado Financeiro e dos Tributos",
                270,
                true,
            ),
            line(
                Statement::Income,
                year,
                "3.11",
                "Lucro/Prejuízo Consolidado do Período",
                180,
                true,
            ),
            line(
                Statement::Income,
                year,
                "3.11.01",
                "Atribuído a Sócios da Empresa Controladora",
                180,
                true,
            ),
            line(
                Statement::Liabilities,
                year,
                "2.03",
                "Patrimônio Líquido Consolidado",
                1000,
                false,
            ),
        ],
    }
}

fn cnpj(i: usize) -> String {
    format!("{:02}.{:03}.{:03}/0001-{:02}", i % 100, i % 1000, i, i % 97)
}

async fn seed(store: &Store, pool: &PgPool, papers: &[Paper]) {
    let now = OffsetDateTime::now_utc();
    let today = today();
    let v = Validators::default();
    // A COTAHIST: ~290 pregões de cada papel (os 420 dias de calendário do
    // retorno de 12 meses), todos lidos.
    let dates = weekdays(SESSIONS);
    let symbols: Vec<&str> = papers.iter().map(|p| p.symbol.as_str()).collect();
    let isins: Vec<&str> = papers.iter().map(|p| p.isin.as_str()).collect();
    let kinds: Vec<&str> = papers.iter().map(|p| p.kind).collect();
    sqlx::query(
        "insert into market_quotes (symbol, trade_date, isin, kind, short_name, close, traded_value, trades)
         select s, d, i, k, s, 50, 1500000, 100
           from unnest($1::text[], $2::text[], $3::text[]) as p (s, i, k), unnest($4::date[]) as t (d)",
    )
    .bind(&symbols)
    .bind(&isins)
    .bind(&kinds)
    .bind(&dates)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into market_sessions (trade_date, status, rows, attempted_at, etf_read, etf_rows)
         select d, 'read', 1, now(), true, $2 from unnest($1::date[]) as t (d)",
    )
    .bind(&dates)
    .bind(i32::try_from(ETFS).unwrap())
    .execute(pool)
    .await
    .unwrap();
    // Os ETFs da B3 nos mesmos pregões (o mesmo tempo da série: o ETF como
    // benchmark do retorno no período), com o histórico do Yahoo baixado
    // (acumulam: nada pago).
    let etfs: Vec<String> = (1..=ETFS).map(|i| format!("E{i:03}11")).collect();
    sqlx::query(
        "insert into etf_sessions (symbol, trade_date, close, traded_value, trades)
         select s, d, 100, 2000000, 50 from unnest($1::text[]) as e (s), unnest($2::date[]) as t (d)",
    )
    .bind(&etfs)
    .bind(&dates)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into dividend_fetches (symbol, currency, fetched_at)
         select s || '.SA', 'BRL', now() from unnest($1::text[]) as e (s)",
    )
    .bind(&etfs)
    .execute(pool)
    .await
    .unwrap();
    // Os índices de referência do retorno: um valor por dia útil.
    sqlx::query(
        "insert into index_history (code, date, value)
         select c, d::date, case when c = 'cdi' then 0.05 else 1000 + extract(doy from d) end
           from unnest(array['ibov', 'ifix', 'smll', 'idiv', 'ibxx', 'cdi']) as c,
                generate_series($1::date, $2::date, interval '1 day') as d
          where extract(isodow from d) < 6",
    )
    .bind(dates[dates.len() - 1])
    .bind(dates[0])
    .execute(pool)
    .await
    .unwrap();
    // A página de cada emissor: proventos de 12 meses e o código CVM.
    for (i, p) in papers.iter().enumerate() {
        let fund = p.kind == "fund";
        let cash: Vec<CashAnnouncement> = if fund {
            (0..12)
                .map(|m| {
                    (
                        "RENDIMENTO".to_owned(),
                        today - Duration::days(15 + 30 * m),
                        dec!(0.40),
                    )
                })
                .collect::<Vec<_>>()
        } else {
            vec![
                (
                    "DIVIDENDO".to_owned(),
                    today - Duration::days(60),
                    dec!(1.00),
                ),
                (
                    "JRS CAP PROPRIO".to_owned(),
                    today - Duration::days(150),
                    dec!(0.50),
                ),
                (
                    "DIVIDENDO".to_owned(),
                    today - Duration::days(240),
                    dec!(0.80),
                ),
                (
                    "JRS CAP PROPRIO".to_owned(),
                    today - Duration::days(330),
                    dec!(0.50),
                ),
            ]
        }
        .into_iter()
        .map(|(label, record, rate)| CashAnnouncement {
            issuer: p.issuer.clone(),
            isin: p.isin.clone(),
            label,
            record_date: record,
            rate,
            pay_date: Some(record + Duration::days(20)),
            approved_on: None,
            related_to: None,
        })
        .collect();
        let facts = IssuerFacts {
            venue: if fund { "fund" } else { "company" },
            trading_name: Some(format!("EMISSOR {i}")),
            total_shares: Some(dec!(1000000)),
            cvm_code: (!fund).then_some(p.code),
            cash,
            stock: Vec::new(),
        };
        store
            .save_market_issuer(&p.issuer, &facts, now)
            .await
            .unwrap();
    }
    // Os balanços das companhias (5 exercícios) e o cadastro.
    let companies: Vec<&Paper> = papers.iter().filter(|p| p.kind != "fund").collect();
    let codes: BTreeSet<i32> = companies.iter().map(|p| p.code).collect();
    for year in (today.year() - 5)..today.year() {
        let filings: Vec<Filing> = companies.iter().map(|p| dfp(p.code, year)).collect();
        store
            .save_company_filings(&format!("annual:{year}"), &filings, &v, &codes, now)
            .await
            .unwrap();
    }
    let registrations: Vec<Registration> = companies
        .iter()
        .enumerate()
        .map(|(i, p)| Registration {
            cvm_code: p.code,
            cnpj: cnpj(10_000 + i),
            name: format!("COMPANHIA {}", p.code),
            status: "ATIVO".to_owned(),
            issuer_status: Some("FASE OPERACIONAL".to_owned()),
            sector: None,
            constituted_on: Some(Date::from_calendar_date(1980, Month::March, 1).unwrap()),
            share_control: None,
            category: None,
            market: None,
        })
        .collect();
    store
        .save_registry("registry", &registrations, &v, now)
        .await
        .unwrap();
    // Os informes dos FIIs e o cadastro de tipo.
    let funds: Vec<(usize, &Paper)> = papers
        .iter()
        .enumerate()
        .filter(|(_, p)| p.kind == "fund")
        .collect();
    let month_end =
        Date::from_calendar_date(today.year(), today.month(), 1).unwrap() - Duration::days(1);
    let reports: Vec<FundReport> = funds
        .iter()
        .map(|(i, p)| FundReport {
            cnpj: cnpj(*i),
            issuer: p.issuer.clone(),
            isin: p.isin.clone(),
            name: format!("FUNDO {}", p.issuer),
            reference_date: month_end,
            version: 1,
            net_assets: Some(dec!(60000000)),
            shares: Some(dec!(1000000)),
            total_assets: Some(dec!(62000000)),
            liquid_assets: Some(dec!(2000000)),
            debts: Default::default(),
        })
        .collect();
    store
        .save_fund_reports(&format!("fund_monthly:{}", today.year()), &reports, &v, now)
        .await
        .unwrap();
    let vacancies: Vec<FundVacancy> = funds
        .iter()
        .map(|(i, _)| FundVacancy {
            cnpj: cnpj(*i),
            vacancy: Vacancy {
                reference_date: month_end - Duration::days(60),
                value: Figure::known(dec!(0.06)),
                properties: 8,
            },
        })
        .collect();
    store
        .save_fund_vacancy(
            &format!("fund_quarterly:{}", today.year()),
            &vacancies,
            &v,
            now,
        )
        .await
        .unwrap();
    let entries: Vec<SectorEntry> = funds
        .iter()
        .map(|(i, p)| SectorEntry {
            code: p.issuer.clone(),
            sector: if i % 2 == 0 { "Tijolo" } else { "Papel" }.into(),
            subsector: None,
            segment: Some("Logística".into()),
            composition: FundComposition::from_shares(dec!(0.9), dec!(0.1), dec!(0)),
            fund: Some(prumo::domain::fund_issuer::FundClaim {
                cnpj: cnpj(*i),
                first_reported: today - Duration::days(2000),
                last_reported: month_end,
            }),
        })
        .collect();
    store
        .replace_sector_reference(SectorSource::CvmReits, &entries, now)
        .await
        .unwrap();
    // O rastreador, como a rodada do mercado o monta.
    let sessions: Vec<Date> = weekdays(30);
    let rows = prumo::market::build_screen(store, &sessions, now)
        .await
        .unwrap();
    assert_eq!(rows.len(), papers.len());
    store
        .replace_market_screen(&rows, sessions.first().copied(), now)
        .await
        .unwrap();
    // Dez anos de histórico do Yahoo: mensal nos FIIs, quatro por ano nas ações.
    let provider: Vec<String> = papers.iter().map(|p| format!("{}.SA", p.symbol)).collect();
    let monthly: Vec<bool> = papers.iter().map(|p| p.kind == "fund").collect();
    sqlx::query(
        "insert into dividend_history (symbol, ex_date, amount)
         select s, current_date - (k * case when m then 30 else 91 end + 16), case when m then 0.40 else 0.70 end
           from unnest($1::text[], $2::bool[]) as p (s, m), generate_series(0, 119) as k
          where k < case when m then 120 else 40 end",
    )
    .bind(&provider)
    .bind(&monthly)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into dividend_fetches (symbol, currency, fetched_at)
         select s, 'BRL', now() from unnest($1::text[]) as p (s)",
    )
    .bind(&provider)
    .execute(pool)
    .await
    .unwrap();
}

// ------------------------------------------------- a medida --

/// O nome das conexões do pool medido (`application_name`).
const MEASURED: &str = "prumo_medida";

/// O maior número de conexões do pool medido em uso (ativas ou em transação),
/// amostrado a cada 5 ms, e a maior memória residente do processo, amostrada
/// numa thread à parte, enquanto o passo roda.
struct Watch {
    stop: Arc<AtomicBool>,
    busy: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
    memory: std::thread::JoinHandle<u64>,
}

async fn watch(url: &str) -> Watch {
    let observer = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(url)
        .await
        .unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let busy = Arc::new(AtomicUsize::new(0));
    let (s, b) = (Arc::clone(&stop), Arc::clone(&busy));
    let task = tokio::spawn(async move {
        while !s.load(Ordering::Relaxed) {
            let busy_now: i64 = sqlx::query_scalar(
                "select count(*) from pg_stat_activity
                  where backend_type = 'client backend' and pid <> pg_backend_pid()
                    and datname = current_database() and application_name = $1
                    and state in ('active', 'idle in transaction')",
            )
            .bind(MEASURED)
            .fetch_one(&observer)
            .await
            .unwrap();
            b.fetch_max(usize::try_from(busy_now).unwrap(), Ordering::Relaxed);
            tokio::time::sleep(StdDuration::from_millis(5)).await;
        }
    });
    let s = Arc::clone(&stop);
    let memory = std::thread::spawn(move || {
        let mut peak = 0;
        while !s.load(Ordering::Relaxed) {
            peak = peak.max(resident().unwrap_or(0));
            std::thread::sleep(StdDuration::from_millis(20));
        }
        peak
    });
    Watch {
        stop,
        busy,
        task,
        memory,
    }
}

async fn measure<F, T>(url: &str, name: &str, step: F) -> T
where
    F: std::future::Future<Output = T>,
{
    let before = resident().unwrap_or(0);
    let watch = watch(url).await;
    let started = Instant::now();
    let out = step.await;
    let elapsed = started.elapsed();
    watch.stop.store(true, Ordering::Relaxed);
    watch.task.await.unwrap();
    let peak = watch.memory.join().unwrap().max(resident().unwrap_or(0));
    let mib = |b: u64| b as f64 / 1_048_576.0;
    println!(
        "MEDIDA {name}: {:.2} s, memoria residente {:.1} MiB antes, pico {:.1} MiB (+{:.1}), conexoes em uso (max) {}",
        elapsed.as_secs_f64(),
        mib(before),
        mib(peak),
        mib(peak.saturating_sub(before)),
        watch.busy.load(Ordering::Relaxed),
    );
    out
}

/// O Yahoo de mentira: 80 ms por pedido, conta os pedidos.
#[derive(Default)]
struct SlowYahoo {
    calls: AtomicUsize,
}

#[async_trait]
impl DividendProvider for SlowYahoo {
    async fn history(&self, _symbol: &str) -> Result<DividendHistory, DividendError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(StdDuration::from_millis(80)).await;
        Ok(DividendHistory {
            currency: "BRL".into(),
            events: (0..120)
                .map(|k| DividendEvent {
                    ex_date: today() - Duration::days(16 + 30 * k),
                    amount: dec!(0.40),
                })
                .collect(),
        })
    }
}

#[tokio::test]
#[ignore = "medida pesada da rodada do universo; rodar com --ignored --nocapture"]
async fn measure_the_universe_round() {
    let db = database().await;
    let seed_pool = PgPool::connect(&db.url).await.unwrap();
    let papers = papers();
    seed(&db.store, &seed_pool, &papers).await;
    // Uma carteira com uma ação e um FII do universo (o cadastro de sempre).
    let held = [&papers[0], &papers[STOCKS + UNITS]];
    let quotes = FakeQuotes::with_market();
    for p in held {
        quotes
            .prices
            .lock()
            .unwrap()
            .insert(format!("{}.SA", p.symbol), (dec!(50), "BRL", "Ficticio"));
    }
    let dir = tempfile_dir::Dir::new();
    let app = app(&db.store, "medida@prumo.test", quotes, &dir.path());
    for p in held {
        let class = if p.kind == "fund" {
            "br_reits"
        } else {
            "br_stocks"
        };
        let created = post(
            &app.router,
            "/api/v1/assets",
            serde_json::json!({ "asset_class": class, "symbol": p.symbol, "quantity": 10 }),
        )
        .await;
        assert_eq!(
            created.status,
            axum::http::StatusCode::CREATED,
            "{}",
            created.text
        );
    }
    seed_pool.close().await;
    // O pool de uma réplica de produção.
    // (com nome, para a medida contar só as conexões dele).
    let store = Store::connect_with(&format!("{}?application_name={MEASURED}", db.url), 4)
        .await
        .unwrap();
    let now = OffsetDateTime::now_utc();
    println!(
        "MEDIDA universo: {} papeis ({STOCKS} acoes, {UNITS} units, {FUNDS} FIIs)",
        papers.len()
    );

    // O retorno no período: a leitura e a conta de todos os papéis nos dois
    // períodos, e a troca da tabela com eles.
    let sessions = store.market_read_sessions(30).await.unwrap();
    let screen = prumo::market::build_screen(&store, &sessions, now)
        .await
        .unwrap();
    let returns = measure(
        &db.url,
        "retornos no periodo (market::returns::build_returns)",
        async {
            prumo::market::returns::build_returns(&store, &screen, sessions[0])
                .await
                .unwrap()
        },
    )
    .await;
    println!(
        "MEDIDA retornos: {} linhas de papel ({} com retorno total; {} de ETF), {} de indice",
        returns.assets.len(),
        returns
            .assets
            .iter()
            .filter(|r| r.value.total_return.is_some())
            .count(),
        returns.assets.iter().filter(|r| r.isin.is_none()).count(),
        returns.benchmarks.len()
    );
    measure(&db.url, "troca da tabela com os retornos", async {
        store
            .replace_market_screen_and_returns(&screen, &returns, Some(sessions[0]), now)
            .await
            .unwrap()
    })
    .await;

    let rows = measure(&db.url, "renda por cota (market::income::refresh)", async {
        prumo::market::income::refresh(&store, now).await.unwrap()
    })
    .await;
    println!("MEDIDA renda por cota: {rows} linhas gravadas");

    let carteira = AutoAnswerService::new(store.clone());
    let before = measure(&db.url, "tarefa da carteira (antes do universo)", async {
        carteira.refresh(now).await.unwrap()
    })
    .await;
    let service = UniverseAnswerService::new(store.clone());
    let report = measure(
        &db.url,
        "respostas do universo (lotes de 25, pausa de 200 ms)",
        async { service.refresh(now).await.unwrap() },
    )
    .await;
    println!(
        "MEDIDA respostas do universo: {} simbolos, {} mudancas",
        report.symbols, report.changed
    );
    let fresh = AutoAnswerService::new(store.clone());
    let after = measure(&db.url, "tarefa da carteira (depois do universo)", async {
        fresh.refresh(now).await.unwrap()
    })
    .await;
    assert_eq!(
        before.symbols, after.symbols,
        "os sujeitos da carteira não mudam"
    );
    println!(
        "MEDIDA tarefa da carteira: {} simbolos antes e depois",
        after.symbols
    );

    // A rodada semanal do Yahoo: tudo vencido (lido há 8 dias).
    let pool = PgPool::connect(&db.url).await.unwrap();
    sqlx::query("update dividend_fetches set fetched_at = now() - interval '8 days'")
        .execute(&pool)
        .await
        .unwrap();
    let yahoo = Arc::new(SlowYahoo::default());
    let income = IncomeService::new(
        store.clone(),
        Arc::clone(&yahoo) as Arc<dyn DividendProvider>,
    );
    let mut rounds = 0;
    let mut hour = now;
    loop {
        let fetched = measure(&db.url, &format!("rodada do Yahoo {}", rounds + 1), async {
            income.refresh_universe(hour).await
        })
        .await;
        if fetched == 0 {
            break;
        }
        rounds += 1;
        hour += Duration::hours(1);
    }
    println!(
        "MEDIDA Yahoo: {} pedidos em {rounds} rodadas de hora em hora (vencidos depois de 7 dias)",
        yahoo.calls.load(Ordering::SeqCst)
    );
}
