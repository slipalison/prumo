//! Calibração dos limiares das regras de ETF (docs/dados-etf.md): uma vez,
//! sobre todos os ETFs listados na B3, com os mesmos leitores da tarefa e a
//! rede de verdade. Não é tarefa diária nem teste.
//!
//! ```text
//! cargo run --example etf_calibration -- <arquivo de saída .md>
//! ```
//!
//! Lê: a lista e o detalhe da B3, o registro de fundos, a CDA mais nova e os
//! balancetes dos últimos 24 meses da CVM (com a pausa de 10 s do
//! `Crawl-Delay`), o fechamento ajustado e o volume do Yahoo, os índices da
//! B3 e a PTAX do Banco Central. Escreve a distribuição de cada medida e,
//! por regra, quantos ETFs passam no limiar padrão e a proposta pela regra
//! declarada. Nenhum dado de carteira entra.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fmt::Write as _;
use std::time::Duration;

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use prumo::domain::etf_metrics::{
    distribution, estimate_fee, Distribution, FeeEstimate, LedgerMonth, PortfolioStats,
};
use prumo::domain::questionnaire::limits;
use prumo::domain::tax::abroad::Ptax;
use prumo::etf_data::b3::{B3Etfs, EtfDetail, EtfDirectory, EtfKind, ListedEtf};
use prumo::etf_data::tracking::{compute, OpenPrices};
use prumo::etf_data::{cvm, list_kind, months_before, LEDGER_MONTHS, PORTFOLIO_LOOKBACK};
use prumo::fundamentals::download::{self, FetchError, Opened};
use prumo::history::bcb::BcbClient;
use prumo::history::yahoo::YahooHistory;

const CVM: &str = "https://dados.cvm.gov.br";
const CVM_PAUSE: Duration = Duration::from_secs(10);

type Failure = Box<dyn Error + Send + Sync>;

async fn cvm_file<T, F>(http: &reqwest::Client, path: &str, parse: F) -> Result<Option<T>, Failure>
where
    T: Send + 'static,
    F: FnOnce(download::ChannelReader) -> Result<T, FetchError> + Send + 'static,
{
    tokio::time::sleep(CVM_PAUSE).await;
    match download::open(http, &format!("{CVM}{path}"), None).await {
        Ok(Opened::Body(body)) => Ok(Some(body.parse(parse).await?)),
        Ok(Opened::NotModified) | Err(FetchError::NotFound) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

struct Etf {
    listed: ListedEtf,
    trading_code: Option<String>,
    fund: Option<cvm::CvmFund>,
    portfolio: Option<PortfolioStats>,
    fee: Option<FeeEstimate>,
    tracking: Option<Decimal>,
    volume_30d: Option<Decimal>,
}

fn pct(v: Decimal) -> String {
    format!("{}%", (v * Decimal::ONE_HUNDRED).round_dp(3).normalize())
}

fn millions(v: Decimal) -> String {
    format!(
        "R$ {} mi",
        (v / Decimal::from(1_000_000)).round_dp(1).normalize()
    )
}

fn plain(v: Decimal) -> String {
    v.round_dp(1).normalize().to_string()
}

fn row(name: &str, d: Option<Distribution>, show: fn(Decimal) -> String) -> String {
    match d {
        Some(d) => format!(
            "| {name} | {} | {} | {} | {} | {} | {} |\n",
            d.n,
            show(d.min),
            show(d.q1),
            show(d.median),
            show(d.q3),
            show(d.max)
        ),
        None => format!("| {name} | 0 | | | | | |\n"),
    }
}

/// Arredonda para cima (`up`) ou para baixo no múltiplo de `step`.
fn round_to(v: Decimal, step: Decimal, up: bool) -> Decimal {
    let n = v / step;
    let n = if up { n.ceil() } else { n.floor() };
    n * step
}

#[tokio::main]
async fn main() -> Result<(), Failure> {
    let out = std::env::args()
        .nth(1)
        .ok_or("uso: cargo run --example etf_calibration -- <saida.md>")?;
    let http = prumo::http_client()?;
    let today = OffsetDateTime::now_utc().date();

    let etfs = read_b3(&http).await?;
    let cvm = read_cvm(&http, today).await?;

    // Preços: diferença para o índice e volume de 30 pregões.
    let bcb = BcbClient::new(http.clone());
    let from = today - time::Duration::days(400);
    let sell = bcb.series(1, from, today).await?;
    let ptax: BTreeMap<Date, Ptax> = sell
        .into_iter()
        .map(|(d, v)| (d, Ptax { buy: v, sell: v }))
        .collect();
    let markets = Markets {
        prices: OpenPrices::new(http.clone()),
        yahoo: YahooHistory::new(http.clone()),
        ptax,
        today,
    };

    let mut all = Vec::new();
    for (listed, trading_code, cnpj) in etfs {
        let fund = cnpj.as_ref().and_then(|c| cvm.funds.get(c)).cloned();
        let portfolio = cnpj.as_ref().and_then(|c| cvm.portfolios.get(c)).cloned();
        let months: Vec<LedgerMonth> = cnpj
            .as_ref()
            .and_then(|c| cvm.ledger.get(c))
            .map(|m| m.values().copied().collect())
            .unwrap_or_default();
        let fee = estimate_fee(&months, fund.as_ref().and_then(|f| f.fiscal_year_end_month));
        let (tracking, volume_30d) = match &trading_code {
            Some(code) => (
                markets.tracking(code, &listed.name).await,
                markets.volume_30d(code).await,
            ),
            None => (None, None),
        };
        all.push(Etf {
            listed,
            trading_code,
            fund,
            portfolio,
            fee,
            tracking,
            volume_30d,
        });
    }

    let report = render(&all, today, cvm.portfolio_month);
    let path = out.clone();
    tokio::task::spawn_blocking(move || std::fs::write(path, report)).await??;
    eprintln!("escrito em {out}");
    Ok(())
}

/// B3: a lista e, de cada ETF, o código de negociação e o CNPJ do detalhe.
async fn read_b3(
    http: &reqwest::Client,
) -> Result<Vec<(ListedEtf, Option<String>, Option<String>)>, Failure> {
    let b3 = B3Etfs::new(http.clone());
    let mut listed = Vec::new();
    for kind in EtfKind::ALL {
        let got = list_kind(&b3, kind, Duration::from_secs(2)).await;
        listed.extend(got?);
    }
    eprintln!("B3: {} ETFs listados", listed.len());
    let mut etfs = Vec::new();
    for etf in listed {
        let (trading_code, cnpj) = match detail_with_retry(&b3, &etf).await {
            Ok(d) => (d.trading_code, d.cnpj),
            Err(e) => {
                eprintln!("detalhe {}: {e}", etf.acronym);
                (None, None)
            }
        };
        etfs.push((etf, trading_code, cnpj));
    }
    Ok(etfs)
}

/// A B3 às vezes responde vazio: tenta de novo com espera crescente.
async fn detail_with_retry(b3: &B3Etfs, etf: &ListedEtf) -> Result<EtfDetail, String> {
    let mut detail = Err(String::new());
    for attempt in 0..4u32 {
        tokio::time::sleep(Duration::from_millis(500 * 2u64.pow(attempt))).await;
        detail = b3.detail(etf.kind, etf.b3_id, &etf.acronym).await;
        if detail.is_ok() {
            break;
        }
    }
    detail
}

/// O que a CVM dá de cada fundo, pelo CNPJ.
struct CvmData {
    funds: HashMap<String, cvm::CvmFund>,
    portfolios: HashMap<String, PortfolioStats>,
    portfolio_month: Option<(i32, u8)>,
    ledger: HashMap<String, BTreeMap<Date, LedgerMonth>>,
}

/// CVM: registro, CDA mais nova e balancetes.
async fn read_cvm(http: &reqwest::Client, today: Date) -> Result<CvmData, Failure> {
    let funds: HashMap<String, cvm::CvmFund> =
        cvm_file(http, cvm::REGISTRY_PATH, cvm::parse_registry)
            .await?
            .ok_or("registro da CVM ausente")?
            .into_iter()
            .map(|f| (f.cnpj.clone(), f))
            .collect();
    eprintln!("CVM: {} fundos de indice no registro", funds.len());
    let mut portfolios: HashMap<String, PortfolioStats> = HashMap::new();
    // A CVM publica o mês aos poucos: cada fundo fica com a carteira mais nova.
    let mut portfolio_month = None;
    for (year, month) in months_before(today, PORTFOLIO_LOOKBACK) {
        if let Some(found) = cvm_file(
            http,
            &cvm::portfolio_path(year, month),
            cvm::parse_portfolios,
        )
        .await?
        {
            portfolio_month = portfolio_month.or(Some((year, month)));
            for f in found {
                portfolios.entry(f.cnpj).or_insert(f.stats);
            }
        }
    }
    eprintln!("CVM: CDA {portfolio_month:?}, {} fundos", portfolios.len());
    let mut ledger: HashMap<String, BTreeMap<Date, LedgerMonth>> = HashMap::new();
    for (year, month) in months_before(today, LEDGER_MONTHS) {
        let Some(rows) = cvm_file(http, &cvm::ledger_path(year, month), cvm::parse_ledger).await?
        else {
            continue;
        };
        for r in rows {
            ledger.entry(r.cnpj).or_default().insert(
                r.month,
                LedgerMonth {
                    month: r.month,
                    fee_accumulated: r.fee_accumulated,
                    net_assets: r.net_assets,
                },
            );
        }
    }
    eprintln!("CVM: balancete de {} fundos", ledger.len());
    Ok(CvmData {
        funds,
        portfolios,
        portfolio_month,
        ledger,
    })
}

/// As fontes de preço: o fechamento ajustado e o índice, a PTAX e o volume.
struct Markets {
    prices: OpenPrices,
    yahoo: YahooHistory,
    ptax: BTreeMap<Date, Ptax>,
    today: Date,
}

impl Markets {
    /// A diferença para o índice em 12 meses pelo preço de fechamento.
    async fn tracking(&self, code: &str, name: &str) -> Option<Decimal> {
        tokio::time::sleep(Duration::from_millis(300)).await;
        match compute(&self.prices, &self.ptax, code, name, self.today).await {
            Ok(row) => {
                if let Some(t) = &row.tracking {
                    eprintln!(
                        "diferenca {code} ({}): ETF {} indice {} de {} a {}",
                        t.index_label, t.etf_return, t.index_return, t.from, t.to
                    );
                }
                row.tracking.map(|t| t.difference())
            }
            Err(e) => {
                eprintln!("diferenca {code}: {e}");
                None
            }
        }
    }

    /// O volume médio dos últimos 30 pregões (nada com menos de 30).
    async fn volume_30d(&self, code: &str) -> Option<Decimal> {
        let from = self.today - time::Duration::days(60);
        match self
            .yahoo
            .chart(&format!("{code}.SA"), from, self.today)
            .await
        {
            Ok(chart) => {
                let last: Vec<Decimal> = chart
                    .traded
                    .iter()
                    .rev()
                    .take(30)
                    .map(|(_, v)| *v)
                    .collect();
                (last.len() == 30)
                    .then(|| last.iter().copied().sum::<Decimal>() / Decimal::from(30))
            }
            Err(e) => {
                eprintln!("volume {code}: {e}");
                None
            }
        }
    }
}

fn values(etfs: &[&Etf], pick: impl Fn(&Etf) -> Option<Decimal>) -> Vec<Decimal> {
    etfs.iter().filter_map(|e| pick(e)).collect()
}

/// A carteira aberta (posição confidencial deixa a conta incompleta; o
/// alimentador, em cotas de outro fundo, tem a concentração do fundo de fora).
fn open(e: &Etf) -> Option<&PortfolioStats> {
    e.portfolio
        .as_ref()
        .filter(|p| !p.confidential && !p.is_feeder())
}

fn render(all: &[Etf], today: Date, portfolio_month: Option<(i32, u8)>) -> String {
    let groups: [(&str, Vec<&Etf>); 4] = [
        ("Todos", all.iter().collect()),
        (
            "Renda variável",
            all.iter()
                .filter(|e| e.listed.kind == EtfKind::Equity)
                .collect(),
        ),
        (
            "Renda fixa",
            all.iter()
                .filter(|e| e.listed.kind == EtfKind::FixedIncome)
                .collect(),
        ),
        (
            "Cripto",
            all.iter()
                .filter(|e| e.listed.kind == EtfKind::Crypto)
                .collect(),
        ),
    ];
    let age = |e: &Etf| {
        let since = e.fund.as_ref()?.constituted_on?;
        Some((Decimal::from((today - since).whole_days()) / Decimal::new(36525, 2)).round_dp(2))
    };
    let net = |e: &Etf| e.fund.as_ref()?.net_assets.filter(|v| *v > Decimal::ZERO);
    let mut md = String::new();
    let _ = writeln!(md, "# Calibração dos limiares das regras de ETF\n");
    let _ = writeln!(
        md,
        "Gerado em {today} por `cargo run --example etf_calibration` (backend do Prumo), \
         sobre os ETFs listados na B3. Nenhum dado de carteira.\n"
    );
    let with_cnpj = all.iter().filter(|e| e.fund.is_some()).count();
    let _ = writeln!(
        md,
        "Universo: {} ETFs na lista da B3 ({} RV, {} RF, {} cripto); {} com CNPJ no registro da CVM; \
         {} com código de negociação. CDA de {:?}.\n",
        all.len(),
        groups[1].1.len(),
        groups[2].1.len(),
        groups[3].1.len(),
        with_cnpj,
        all.iter().filter(|e| e.trading_code.is_some()).count(),
        portfolio_month
    );
    let _ = writeln!(
        md,
        "Nº de ativos e concentração sem os {} alimentadores (mais de 50% em cotas de outro fundo:          a carteira aberta tem 1 ou 2 posições e a concentração é a do fundo de fora) e sem os {}          com posição confidencial no mês.
",
        all.iter().filter(|e| e.portfolio.as_ref().is_some_and(|p| p.is_feeder())).count(),
        all.iter().filter(|e| e.portfolio.as_ref().is_some_and(|p| p.confidential)).count()
    );
    for (name, etfs) in &groups {
        let _ = writeln!(md, "## {name}\n");
        let _ = writeln!(md, "| Medida | N | Mínimo | Q1 | Mediana | Q3 | Máximo |");
        let _ = writeln!(md, "|---|---|---|---|---|---|---|");
        md.push_str(&row(
            "Taxa estimada ao ano",
            distribution(&values(etfs, |e| e.fee.map(|f| f.rate))),
            pct,
        ));
        md.push_str(&row(
            "Diferença para o índice 12m (preço)",
            distribution(&values(etfs, |e| e.tracking)),
            pct,
        ));
        md.push_str(&row(
            "Patrimônio",
            distribution(&values(etfs, net)),
            millions,
        ));
        md.push_str(&row(
            "Idade (anos)",
            distribution(&values(etfs, age)),
            plain,
        ));
        md.push_str(&row(
            "Volume médio 30 pregões",
            distribution(&values(etfs, |e| e.volume_30d)),
            millions,
        ));
        md.push_str(&row(
            "Nº de ativos",
            distribution(&values(etfs, |e| {
                open(e).map(|p| Decimal::from(p.holdings))
            })),
            plain,
        ));
        md.push_str(&row(
            "Maior peso",
            distribution(&values(etfs, |e| open(e).and_then(|p| p.top_weight))),
            pct,
        ));
        md.push_str(&row(
            "10 maiores",
            distribution(&values(etfs, |e| open(e).and_then(|p| p.top10_weight))),
            pct,
        ));
        md.push('\n');
    }

    // O limiar padrão contra a distribuição: quantos ETFs da B3 passam. Regra
    // declarada: a pergunta só informa se separa; o padrão fica se passam
    // entre 20% e 80% dos ETFs, senão a proposta é o número redondo perto da
    // mediana. Nº de ativos e concentração sobre a renda variável (o ETF de
    // Tesouro tem poucos títulos por natureza e tem a pergunta própria).
    let everyone = &groups[0].1;
    let equity = &groups[1].1;
    let _ = writeln!(
        md,
        "## Limiar padrão × ETFs da B3
"
    );
    let _ = writeln!(
        md,
        "Regra: a pergunta só informa se separa. O limiar padrão (`domain::questionnaire::limits`)          fica se passam entre 20% e 80% dos ETFs; fora disso, a proposta é o número redondo          perto da mediana. Nº de ativos e concentração usam só renda variável.
"
    );
    let _ = writeln!(
        md,
        "| Regra | Limiar padrão | N | Passam | Mediana | Proposta |"
    );
    let _ = writeln!(md, "|---|---|---|---|---|---|");
    let mut line = |rule: &str,
                    limit: String,
                    values: Vec<Decimal>,
                    passes: &dyn Fn(Decimal) -> bool,
                    near_median: &dyn Fn(Decimal) -> String| {
        let n = values.len();
        let pass = values.iter().filter(|v| passes(**v)).count();
        let share = if n == 0 {
            Decimal::ZERO
        } else {
            Decimal::from(pass) / Decimal::from(n)
        };
        let median = distribution(&values).map(|d| d.median);
        let proposal = if n == 0 {
            "sem amostra".to_owned()
        } else if share >= Decimal::new(2, 1) && share <= Decimal::new(8, 1) {
            "manter".to_owned()
        } else {
            median.map_or_else(|| "sem amostra".to_owned(), near_median)
        };
        let _ = writeln!(
            md,
            "| `{rule}` | {limit} | {n} | {pass} ({}) | {} | {proposal} |",
            pct(share.round_dp(3)),
            median.map_or_else(String::new, |m| m.round_dp(4).normalize().to_string()),
        );
    };
    line(
        "etf_fee_max",
        format!("≤ {}", pct(limits::FEE_MAX)),
        values(everyone, |e| e.fee.map(|f| f.rate)),
        &|v| v <= limits::FEE_MAX,
        &|m| format!("≤ {}", pct(round_to(m, Decimal::new(5, 4), true))),
    );
    line(
        "etf_tracking_12m",
        format!("≥ −{}", pct(limits::TRACKING_GAP_MAX)),
        values(everyone, |e| e.tracking),
        &|v| v >= -limits::TRACKING_GAP_MAX,
        &|m| format!("≥ {}", pct(round_to(m, Decimal::new(5, 3), false))),
    );
    line(
        "etf_net_assets_min",
        format!("> {}", millions(limits::NET_ASSETS_MIN)),
        values(everyone, net),
        &|v| v > limits::NET_ASSETS_MIN,
        &|m| {
            format!(
                "> {}",
                millions(round_to(m, Decimal::from(10_000_000), false))
            )
        },
    );
    line(
        "etf_age_min",
        format!("≥ {} anos", limits::AGE_MIN_YEARS),
        values(everyone, age),
        &|v| v >= Decimal::from(limits::AGE_MIN_YEARS),
        &|m| format!("≥ {} anos", m.floor()),
    );
    line(
        "etf_volume_30d_min",
        format!("> {}", millions(limits::VOLUME_MIN_BRL)),
        values(everyone, |e| e.volume_30d),
        &|v| v > limits::VOLUME_MIN_BRL,
        &|m| format!("> {}", millions(round_to(m, Decimal::from(100_000), false))),
    );
    line(
        "etf_holdings_min",
        format!("≥ {}", limits::HOLDINGS_MIN),
        values(equity, |e| open(e).map(|p| Decimal::from(p.holdings))),
        &|v| v >= Decimal::from(limits::HOLDINGS_MIN),
        &|m| format!("≥ {}", round_to(m, Decimal::TEN, false)),
    );
    line(
        "etf_top_weight_max",
        format!("≤ {}", pct(limits::TOP_WEIGHT_MAX)),
        values(equity, |e| open(e).and_then(|p| p.top_weight)),
        &|v| v <= limits::TOP_WEIGHT_MAX,
        &|m| format!("≤ {}", pct(round_to(m, Decimal::new(5, 2), true))),
    );
    line(
        "etf_top10_max",
        format!("≤ {}", pct(limits::TOP10_MAX)),
        values(equity, |e| open(e).and_then(|p| p.top10_weight)),
        &|v| v <= limits::TOP10_MAX,
        &|m| format!("≤ {}", pct(round_to(m, Decimal::new(5, 2), true))),
    );
    md
}
