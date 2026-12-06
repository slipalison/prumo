//! A medida da rodada dos ETFs da B3 na régua (proposta de Metas § 6.4,
//! frente F): tempo, memória e conexões das respostas automáticas e da renda
//! por cota dos ~244 ETFs da lista da B3, num banco de demonstração cheio com
//! dado fictício. Não é tarefa nem teste; a conta é a mesma da produção.
//!
//! ```text
//! docker run -d --rm --name prumo-f-pg -e POSTGRES_PASSWORD=postgres -p 55240:5432 postgres:17-alpine
//! cargo run --release --example etf_universe_round -- seed  postgres://postgres:postgres@127.0.0.1:55240/postgres
//! cargo run --release --example etf_universe_round -- round postgres://postgres:postgres@127.0.0.1:55240/postgres
//! ```
//!
//! `seed` migra e enche o banco (244 ETFs: 138 de renda variável, 79 de renda
//! fixa, 27 de cripto; 4 sem o detalhe da B3; registro, carteira e 24 meses de
//! balancete da CVM; 30 pregões; 5 anos de proventos para os que distribuem).
//! `round` roda, num processo limpo, os três passos e diz de cada um a duração,
//! a memória do processo (Windows: `WorkingSet64` e `PeakWorkingSet64`) e o
//! máximo de conexões do app abertas e ativas no Postgres (amostrado a cada
//! 5 ms por uma conexão à parte).

use std::error::Error;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rust_decimal::Decimal;
use time::OffsetDateTime;

use prumo::dividends::{DividendEvent, DividendHistory};
use prumo::domain::etf_metrics::{universe_medians, PortfolioStats};
use prumo::domain::income::today_in_brazil;
use prumo::domain::market::EtfSession;
use prumo::etf_data::b3::{EtfDetail, EtfKind, ListedEtf};
use prumo::etf_data::cvm::{CdaFund, CvmFund, LedgerRow};
use prumo::market::income::refresh_etfs;
use prumo::store::Store;
use prumo::universe_answers::{answer, b3_etfs, universe_subjects, UniverseSubject};

type Failure = Box<dyn Error + Send + Sync>;

const EQUITY: usize = 138;
const FIXED_INCOME: usize = 79;
const CRYPTO: usize = 27;
const WITHOUT_CNPJ: usize = 4;

fn kind_of(i: usize) -> EtfKind {
    if i < EQUITY {
        EtfKind::Equity
    } else if i < EQUITY + FIXED_INCOME {
        EtfKind::FixedIncome
    } else {
        EtfKind::Crypto
    }
}

fn name_of(i: usize, kind: EtfKind) -> String {
    let index = match kind {
        EtfKind::Equity => [
            "IBOVESPA",
            "S&P 500",
            "SMALL CAP",
            "IDIV",
            "NASDAQ 100",
            "IFIX",
        ][i % 6],
        EtfKind::FixedIncome => ["IMA-B 5", "IRF-M 1", "TESOURO SELIC"][i % 3],
        EtfKind::Crypto => "BITCOIN",
    };
    format!("FICTICIO {index} {i} FUNDO DE INDICE")
}

/// Sigla fictícia de 4 caracteres (`Z000` a `Z243`).
fn acronym(i: usize) -> String {
    format!("Z{i:03}")
}

async fn seed(store: &Store) -> Result<(), Failure> {
    store.migrate().await?;
    let now = OffsetDateTime::now_utc();
    let today = today_in_brazil(now);
    let total = EQUITY + FIXED_INCOME + CRYPTO;
    let listed: Vec<ListedEtf> = (0..total)
        .map(|i| ListedEtf {
            b3_id: i64::try_from(i).unwrap_or_default() + 1,
            acronym: acronym(i),
            kind: kind_of(i),
            name: name_of(i, kind_of(i)),
        })
        .collect();
    store.replace_etf_b3_listing(&listed, now).await?;
    let mut funds = Vec::new();
    let mut portfolios = Vec::new();
    let mut ledger = Vec::new();
    for i in WITHOUT_CNPJ..total {
        let cnpj = format!("{:014}", 10_000_000_000_000_u64 + i as u64);
        store
            .save_etf_detail(
                &acronym(i),
                &EtfDetail {
                    trading_code: Some(format!("{}11", acronym(i))),
                    cnpj: Some(cnpj.clone()),
                },
                now,
            )
            .await?;
        let assets = Decimal::from(20_000_000 + 5_000_000 * i as i64);
        funds.push(CvmFund {
            cnpj: cnpj.clone(),
            name: name_of(i, kind_of(i)),
            status: "EM FUNCIONAMENTO NORMAL".into(),
            constituted_on: Some(today - time::Duration::days(200 + 30 * i as i64)),
            fiscal_year_end_month: Some(3),
            net_assets: Some(assets),
            net_assets_on: Some(today - time::Duration::days(3)),
            manager: Some(format!("GESTORA FICTICIA {}", i % 17)),
        });
        portfolios.push(CdaFund {
            cnpj: cnpj.clone(),
            stats: PortfolioStats {
                reference: today - time::Duration::days(35),
                net_assets: assets,
                holdings: u32::try_from(5 + i % 120).unwrap_or(5),
                top_weight: Some(Decimal::new(5 + (i % 30) as i64, 2)),
                top10_weight: Some(Decimal::new(30 + (i % 60) as i64, 2)),
                lent_share: Decimal::new(2, 2),
                government_share: Decimal::ZERO,
                private_share: Decimal::new(98, 2),
                fund_share: if i % 6 == 1 {
                    Decimal::new(97, 2)
                } else {
                    Decimal::ZERO
                },
                confidential: false,
            },
        });
        for m in 0..24_i64 {
            let month = today.replace_day(1)? - time::Duration::days(31 * m);
            ledger.push(LedgerRow {
                cnpj: cnpj.clone(),
                month: month.replace_day(1)?,
                fee_accumulated: Decimal::new(1_000 * (24 - m), 0),
                net_assets: assets,
            });
        }
    }
    store.replace_etf_cvm_funds(&funds).await?;
    store.save_etf_portfolios(&portfolios).await?;
    store.save_etf_ledger(&ledger, today).await?;
    let medians = universe_medians(&store.etf_universe().await?, today);
    store.replace_etf_medians(&medians, now).await?;
    let days: Vec<_> = (1..)
        .map(|back| today - time::Duration::days(back))
        .filter(|d| !matches!(d.weekday(), time::Weekday::Saturday | time::Weekday::Sunday))
        .take(30)
        .collect();
    for day in days {
        store.record_market_session(day, "read", None, now).await?;
        let sessions: Vec<EtfSession> = (0..total)
            .map(|i| EtfSession {
                symbol: format!("{}11", acronym(i)),
                close: Some(Decimal::from(50 + i as i64)),
                traded_value: Decimal::from(100_000 * (i as i64 % 40)),
                trades: 20,
            })
            .collect();
        store.save_etf_session(day, &sessions).await?;
    }
    // Proventos: os de IDIV, IFIX e renda fixa distribuem há 6 anos; os outros
    // acumulam; os 4 últimos ainda não foram lidos.
    for i in 0..total - 4 {
        let pays = (kind_of(i) == EtfKind::Equity && matches!(i % 6, 3 | 5))
            || kind_of(i) == EtfKind::FixedIncome;
        let events = if pays {
            (0..24_i64)
                .map(|q| DividendEvent {
                    ex_date: today - time::Duration::days(20 + 91 * q),
                    amount: Decimal::new(35 + (q % 4), 2),
                })
                .collect()
        } else {
            Vec::new()
        };
        store
            .save_dividends(
                &format!("{}11.SA", acronym(i)),
                &DividendHistory {
                    currency: "BRL".into(),
                    events,
                },
                now,
            )
            .await?;
    }
    println!("semeado: {total} ETFs");
    Ok(())
}

/// A memória do processo (Windows: bytes do conjunto de trabalho e o pico).
fn memory() -> Option<(i64, i64)> {
    let script = format!(
        "$p = Get-Process -Id {}; \"$($p.WorkingSet64) $($p.PeakWorkingSet64)\"",
        std::process::id()
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut parts = text.split_whitespace().map(|p| p.parse::<i64>().ok());
    Some((parts.next()??, parts.next()??))
}

fn mib(bytes: i64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// Amostra as conexões do app no Postgres até `stop`.
struct Sampler {
    stop: Arc<AtomicBool>,
    open: Arc<AtomicI64>,
    active: Arc<AtomicI64>,
    task: tokio::task::JoinHandle<()>,
}

impl Sampler {
    async fn start(url: &str) -> Result<Self, Failure> {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(url)
            .await?;
        let stop = Arc::new(AtomicBool::new(false));
        let open = Arc::new(AtomicI64::new(0));
        let active = Arc::new(AtomicI64::new(0));
        let (s, o, a) = (stop.clone(), open.clone(), active.clone());
        let task = tokio::spawn(async move {
            while !s.load(Ordering::Relaxed) {
                let row: Result<(i64, i64), _> = sqlx::query_as(
                    "select count(*), count(*) filter (where state = 'active')
                       from pg_stat_activity
                      where datname = current_database() and backend_type = 'client backend'
                        and pid <> pg_backend_pid()",
                )
                .fetch_one(&pool)
                .await;
                if let Ok((n, busy)) = row {
                    o.fetch_max(n, Ordering::Relaxed);
                    a.fetch_max(busy, Ordering::Relaxed);
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        });
        Ok(Self {
            stop,
            open,
            active,
            task,
        })
    }

    async fn finish(self) -> (i64, i64) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.task.await;
        (
            self.open.load(Ordering::Relaxed),
            self.active.load(Ordering::Relaxed),
        )
    }
}

async fn phase<F, Fut>(url: &str, name: &str, run: F) -> Result<(), Failure>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<String, Failure>>,
{
    let before = memory();
    let sampler = Sampler::start(url).await?;
    let started = Instant::now();
    let what = run().await?;
    let elapsed = started.elapsed();
    let (open, active) = sampler.finish().await;
    let after = memory();
    let mem = match (before, after) {
        (Some((ws0, peak0)), Some((ws1, peak1))) => format!(
            "memoria {:.1} -> {:.1} MiB (pico do processo {:.1} -> {:.1} MiB)",
            mib(ws0),
            mib(ws1),
            mib(peak0),
            mib(peak1)
        ),
        _ => "memoria: sem leitura".to_owned(),
    };
    println!(
        "{name}: {what}; {:.2} s; {mem}; conexoes do app abertas <= {open}, ativas <= {active}",
        elapsed.as_secs_f64()
    );
    Ok(())
}

async fn round(store: &Store, url: &str) -> Result<(), Failure> {
    let now = OffsetDateTime::now_utc();
    let today = today_in_brazil(now);
    if let Some((ws, _)) = memory() {
        println!("processo conectado: {:.1} MiB", mib(ws));
    }
    phase(url, "respostas automaticas dos ETFs", || async {
        let subjects: Vec<UniverseSubject> = universe_subjects(store)
            .await?
            .into_iter()
            .filter(|s| matches!(s, UniverseSubject::Etf { .. }))
            .collect();
        let mut changed = 0;
        // Lotes de 25, como a rodada do universo da frente D.
        for batch in subjects.chunks(25) {
            for subject in batch {
                let outcomes = answer(store, subject, today).await?;
                changed += store
                    .save_auto_answers(subject.symbol(), &outcomes, now)
                    .await?;
            }
        }
        Ok(format!(
            "{} ETFs, {changed} respostas mudaram",
            subjects.len()
        ))
    })
    .await?;
    phase(
        url,
        "respostas automaticas dos ETFs (de novo, sem mudanca)",
        || async {
            let subjects = universe_subjects(store).await?;
            let mut changed = 0;
            for subject in subjects
                .iter()
                .filter(|s| matches!(s, UniverseSubject::Etf { .. }))
            {
                let outcomes = answer(store, subject, today).await?;
                changed += store
                    .save_auto_answers(subject.symbol(), &outcomes, now)
                    .await?;
            }
            Ok(format!("{changed} respostas mudaram"))
        },
    )
    .await?;
    phase(url, "renda por cota dos ETFs", || async {
        let rows = refresh_etfs(store, now).await?;
        Ok(format!("{rows} linhas em market_income"))
    })
    .await?;
    phase(url, "leitura da regua (b3_etfs + etf_market)", || async {
        let etfs = b3_etfs(store).await?;
        let symbols: Vec<String> = etfs.iter().map(|e| e.paper.symbol.clone()).collect();
        let market = store.etf_market(&symbols, today).await?;
        Ok(format!("{} ETFs, {} com pregao", etfs.len(), market.len()))
    })
    .await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Failure> {
    let args: Vec<String> = std::env::args().collect();
    let (Some(mode), Some(url)) = (args.get(1), args.get(2)) else {
        return Err("uso: etf_universe_round seed|round <url do postgres>".into());
    };
    let store = Store::connect(url).await?;
    match mode.as_str() {
        "seed" => seed(&store).await,
        "round" => round(&store, url).await,
        _ => Err("modo: seed ou round".into()),
    }
}
