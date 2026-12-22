//! Mercado: as regras puras do universo de ações e FIIs da B3, do rastreador e
//! dos ativos seguidos (docs/mercado.md).
//!
//! - **A série diária da B3 (COTAHIST).** Um arquivo de texto por pregão, uma
//!   linha de 245 caracteres por papel e mercado, com campos de largura fixa.
//!   [`parse_cotahist`] fica só com o universo: ações (ISIN com `ACN`), units
//!   (`CDA` ou `UNT`) e FIIs (código BDI 12, ISIN com `CTF`), do mercado à
//!   vista ([`classify`], [`UNIVERSE_VERSION`]). O preço
//!   é o do **lote padrão**, dividido pelo **fator de cotação** (o papel cotado
//!   por lote de mil vale o preço ÷ 1000 por unidade); o fracionário só soma o
//!   volume, nunca o preço.
//! - **O rastreador** é uma tabela pronta ([`ScreenRow`]): cada indicador é
//!   número ou motivo, como nos fundamentos. Os filtros ([`Criteria`]) são
//!   critérios da pessoa; o Prumo não ordena por "melhor" nem traz lista
//!   pronta. O Selo Prumo ([`super::seal`]) é só um filtro, com os limites e
//!   as notas dela.

use std::collections::{BTreeMap, BTreeSet};

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, Duration};

use super::fundamentals::{AssetFundamentals, Figure};
use super::income::estimate::shares_after;
use super::income_auto::{parse_ticker, trading_session, StockAnnouncement};
use super::returns::{AssetReturn, Benchmark, Gap, Measure, ReturnPeriod, BENCHMARK_UNAVAILABLE};
use super::seal::Level;
use super::sorting::OrderError;

/// O tamanho de uma linha da COTAHIST (sem a quebra).
pub const LINE: usize = 245;
/// Pregões na liquidez média diária.
pub const LIQUIDITY_SESSIONS: usize = 30;
/// Janela dos proventos de 12 meses (pela data com).
pub const DIVIDEND_WINDOW_DAYS: i64 = 365;

/// O que é o papel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Ação (ON, PN, PNA...).
    Stock,
    /// Unit: certificado com mais de uma ação dentro.
    Unit,
    /// Cota de FII.
    Fund,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Stock => "stock",
            Kind::Unit => "unit",
            Kind::Fund => "fund",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "stock" => Some(Kind::Stock),
            "unit" => Some(Kind::Unit),
            "fund" => Some(Kind::Fund),
            _ => None,
        }
    }

    /// Ação e unit são da companhia; o FII, do fundo.
    pub fn universe(self) -> Universe {
        match self {
            Kind::Stock | Kind::Unit => Universe::Stocks,
            Kind::Fund => Universe::Funds,
        }
    }
}

/// As duas tabelas do rastreador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Universe {
    Stocks,
    Funds,
}

impl Universe {
    pub fn kinds(self) -> &'static [&'static str] {
        match self {
            Universe::Stocks => &["stock", "unit"],
            Universe::Funds => &["fund"],
        }
    }
}

// ----------------------------------------------------------- COTAHIST --

/// Um papel do universo num pregão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionQuote {
    pub symbol: String,
    pub isin: String,
    pub kind: Kind,
    pub short_name: String,
    /// Preço de fechamento por unidade, no lote padrão; `None` se só o
    /// fracionário negociou.
    pub close: Option<Decimal>,
    /// Volume em reais, lote padrão mais fracionário.
    pub traded_value: Decimal,
    pub trades: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CotahistError {
    #[error("cotahist sem cabecalho")]
    MissingHeader,
    #[error("cotahist com linha ilegivel na posicao {0}")]
    BadLine(usize),
    #[error("cotahist de {found}, esperado {expected}")]
    WrongDate { expected: Date, found: Date },
}

fn field(line: &[u8], from: usize, to: usize) -> &str {
    std::str::from_utf8(&line[from..to]).unwrap_or("").trim()
}

fn latin1_field(line: &[u8], from: usize, to: usize) -> String {
    line[from..to]
        .iter()
        .map(|&b| char::from(b))
        .collect::<String>()
        .trim()
        .to_owned()
}

fn integer(line: &[u8], from: usize, to: usize) -> Option<i64> {
    field(line, from, to).parse().ok()
}

/// Um preço da B3: inteiro com duas casas implícitas.
fn cents(line: &[u8], from: usize, to: usize) -> Option<Decimal> {
    integer(line, from, to).map(|v| Decimal::new(v, 2))
}

fn ymd(text: &str) -> Option<Date> {
    if text.len() != 8 {
        return None;
    }
    let year: i32 = text[..4].parse().ok()?;
    let month: u8 = text[4..6].parse().ok()?;
    let day: u8 = text[6..8].parse().ok()?;
    Date::from_calendar_date(year, time::Month::try_from(month).ok()?, day).ok()
}

/// A versão da regra do universo ([`classify`]). Sobe quando a regra passa a
/// aceitar papel que ela deixava de fora: `market_quotes` só guarda os papéis
/// do universo, então o pregão lido por uma versão anterior
/// (`market_sessions.universe_version`; nulo, lido antes da coluna, é a 1)
/// não tem o papel novo e é lido de novo pela tarefa (docs/mercado.md).
///
/// 1. Ações (ISIN `ACN`), units (`CDA`) e FIIs (`CTF`).
/// 2. Units também com a classe `UNT` no ISIN (a BPAC11, `BRBPACUNT006`).
pub const UNIVERSE_VERSION: i16 = 2;

/// A classe do ISIN (posições 7 a 9) de um papel de companhia: ação (`ACN`)
/// ou unit (`CDA`, e `UNT` na BPAC11). Vale para o lote padrão ([`classify`],
/// que confere também o código BDI e o mercado) e para o papel que só
/// negociou no fracionário (o BDI do fracionário é sempre 96: quem diz é o
/// ISIN).
pub fn share_kind(isin: &str) -> Option<Kind> {
    match isin.get(6..9)? {
        "ACN" => Some(Kind::Stock),
        "CDA" | "UNT" => Some(Kind::Unit),
        _ => None,
    }
}

/// A primeira versão do universo ([`UNIVERSE_VERSION`]) que tem o papel deste
/// ISIN: a unit `UNT` entrou na 2; o resto já estava na 1. O pregão lido com
/// uma versão anterior conta, para esse papel, como ainda não lido.
pub fn universe_version_of(isin: &str) -> i16 {
    if isin.get(6..9) == Some("UNT") {
        2
    } else {
        1
    }
}

/// O que o papel é, pelo código BDI, o tipo de mercado e o ISIN; `None` fora
/// do universo (opção, termo, BDR, ETF, FIAGRO, direito, recibo...). A unit
/// de BDR (classe `UNT` com o BDI 35 do segmento de BDR) fica fora pelo BDI.
pub fn classify(bdi: &str, market: &str, isin: &str) -> Option<Kind> {
    if !isin.starts_with("BR") || isin.len() != 12 {
        return None;
    }
    match (market, bdi) {
        // Lote padrão e os regimes especiais (recuperação judicial e
        // extrajudicial, concordata, intervenção): a ação continua no universo.
        ("010", "02" | "05" | "06" | "07" | "08" | "09" | "11") => share_kind(isin),
        ("010", "12") if isin.get(6..9) == Some("CTF") => Some(Kind::Fund),
        _ => None,
    }
}

/// A data do pregão de um registro (DATPRE), conferida com a dos registros
/// anteriores ou, no primeiro, com a esperada: um arquivo é de um pregão só.
fn check_session(
    seen: &mut Option<Date>,
    session: Date,
    expected: Option<Date>,
) -> Result<(), CotahistError> {
    match seen.or(expected) {
        Some(reference) if reference != session => Err(CotahistError::WrongDate {
            expected: reference,
            found: session,
        }),
        _ => {
            *seen = Some(session);
            Ok(())
        }
    }
}

/// Lê o arquivo de um pregão (o `.TXT` de dentro do zip). Devolve a data do
/// pregão e os papéis do universo. O fracionário (`PETR4F`, mercado 020)
/// soma o volume e os negócios ao papel do lote padrão do mesmo ISIN; papel que
/// só negociou no fracionário entra sem preço.
///
/// A data do pregão é a dos registros (DATPRE, posições 3 a 10 de cada linha
/// `01`). A do cabeçalho é a da **geração** do arquivo: a B3 às vezes gera
/// depois da meia-noite (o pregão de 28/11/2025 num arquivo de 29/11), e ela
/// só vale para o arquivo sem nenhum registro.
pub fn parse_cotahist(
    text: &[u8],
    expected: Option<Date>,
) -> Result<(Date, Vec<SessionQuote>), CotahistError> {
    let mut lines = text
        .split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l));
    let header = lines.next().ok_or(CotahistError::MissingHeader)?;
    if !header.starts_with(b"00COTAHIST") || header.len() < 31 {
        return Err(CotahistError::MissingHeader);
    }
    let generated = ymd(field(header, 23, 31)).ok_or(CotahistError::MissingHeader)?;
    let mut session: Option<Date> = None;
    let mut standard: BTreeMap<String, SessionQuote> = BTreeMap::new();
    // Volume do fracionário por ISIN, para somar depois.
    let mut odd_lots: BTreeMap<String, (Decimal, i32, String, String)> = BTreeMap::new();
    for (index, line) in lines.enumerate() {
        if line.is_empty() || line.starts_with(b"99") {
            continue;
        }
        if !line.starts_with(b"01") {
            continue;
        }
        if line.len() < LINE {
            return Err(CotahistError::BadLine(index + 2));
        }
        let day = ymd(field(line, 2, 10)).ok_or(CotahistError::BadLine(index + 2))?;
        check_session(&mut session, day, expected)?;
        let bdi = field(line, 10, 12);
        let market = field(line, 24, 27);
        let isin = field(line, 230, 242);
        let symbol = field(line, 12, 24);
        let bad = || CotahistError::BadLine(index + 2);
        let volume = cents(line, 170, 188).ok_or_else(bad)?;
        let trades = i32::try_from(integer(line, 147, 152).ok_or_else(bad)?).map_err(|_| bad())?;
        if market == "020" && bdi == "96" {
            let entry = odd_lots.entry(isin.to_owned()).or_insert((
                Decimal::ZERO,
                0,
                symbol.trim_end_matches('F').to_owned(),
                latin1_field(line, 27, 39),
            ));
            entry.0 += volume;
            entry.1 += trades;
            continue;
        }
        let Some(kind) = classify(bdi, market, isin) else {
            continue;
        };
        if parse_ticker(symbol).is_none_or(|t| t.code != symbol) {
            continue;
        }
        let factor = integer(line, 210, 217).filter(|f| *f > 0).ok_or_else(bad)?;
        let close = cents(line, 108, 121)
            .filter(|p| *p > Decimal::ZERO)
            .map(|p| (p / Decimal::from(factor)).normalize());
        standard.insert(
            symbol.to_owned(),
            SessionQuote {
                symbol: symbol.to_owned(),
                isin: isin.to_owned(),
                kind,
                short_name: latin1_field(line, 27, 39),
                close,
                traded_value: volume,
                trades,
            },
        );
    }
    let mut by_isin: BTreeMap<String, String> = BTreeMap::new();
    for quote in standard.values() {
        by_isin
            .entry(quote.isin.clone())
            .or_insert_with(|| quote.symbol.clone());
    }
    for (isin, (volume, trades, symbol, name)) in odd_lots {
        if let Some(main) = by_isin.get(&isin).and_then(|s| standard.get_mut(s)) {
            main.traded_value += volume;
            main.trades += trades;
            continue;
        }
        // Só o fracionário negociou: entra o volume, sem preço, se o papel é do
        // universo (o ISIN diz; o BDI do fracionário é sempre 96).
        let Some(kind) = share_kind(&isin) else {
            continue;
        };
        if parse_ticker(&symbol).is_none_or(|t| t.code != symbol) {
            continue;
        }
        standard.insert(
            symbol.clone(),
            SessionQuote {
                symbol,
                isin,
                kind,
                short_name: name,
                close: None,
                traded_value: volume,
                trades,
            },
        );
    }
    let date = match session {
        Some(day) => day,
        None => {
            check_session(&mut session, generated, expected)?;
            generated
        }
    };
    Ok((date, standard.into_values().collect()))
}

/// Um ETF da B3 num pregão (COTAHIST, BDI 14): fora do universo do
/// rastreador, guardado só para a liquidez do questionário de ETF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EtfSession {
    pub symbol: String,
    pub close: Option<Decimal>,
    pub traded_value: Decimal,
    pub trades: i32,
}

/// Os ETFs de um pregão: BDI 14 (cotas de fundo de índice), lote padrão
/// (mercado 010), ISIN de cota (`CTF`) e sigla de cota (`XXXX11`). O mesmo
/// arquivo de [`parse_cotahist`], que deixa o ETF de fora do universo.
pub fn parse_cotahist_etfs(text: &[u8]) -> Result<Vec<EtfSession>, CotahistError> {
    let mut lines = text
        .split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l));
    let header = lines.next().ok_or(CotahistError::MissingHeader)?;
    if !header.starts_with(b"00COTAHIST") {
        return Err(CotahistError::MissingHeader);
    }
    let mut out: BTreeMap<String, EtfSession> = BTreeMap::new();
    for (index, line) in lines.enumerate() {
        if !line.starts_with(b"01") {
            continue;
        }
        if line.len() < LINE {
            return Err(CotahistError::BadLine(index + 2));
        }
        let (bdi, market, isin, symbol) = (
            field(line, 10, 12),
            field(line, 24, 27),
            field(line, 230, 242),
            field(line, 12, 24),
        );
        let etf = bdi == "14"
            && market == "010"
            && isin.starts_with("BR")
            && isin.get(6..9) == Some("CTF")
            && super::questionnaire::b3_fund_issuer(symbol).is_some();
        if !etf {
            continue;
        }
        let bad = || CotahistError::BadLine(index + 2);
        let factor = integer(line, 210, 217).filter(|f| *f > 0).ok_or_else(bad)?;
        out.insert(
            symbol.to_owned(),
            EtfSession {
                symbol: symbol.to_owned(),
                close: cents(line, 108, 121)
                    .filter(|p| *p > Decimal::ZERO)
                    .map(|p| (p / Decimal::from(factor)).normalize()),
                traded_value: cents(line, 170, 188).ok_or_else(bad)?,
                trades: i32::try_from(integer(line, 147, 152).ok_or_else(bad)?)
                    .map_err(|_| bad())?,
            },
        );
    }
    Ok(out.into_values().collect())
}

/// O nome do arquivo do pregão na B3 (`COTAHIST_D27112026.ZIP`).
pub fn session_file(date: Date) -> String {
    format!(
        "COTAHIST_D{:02}{:02}{:04}.ZIP",
        date.day(),
        u8::from(date.month()),
        date.year()
    )
}

// ----------------------------------------------------------- medidas --

/// Liquidez média diária: o volume dos últimos `sessions` pregões do mercado
/// (dia sem negócio do papel conta como zero) dividido pelos pregões.
/// `None` sem pregão.
pub fn average_liquidity(traded: &[Decimal], sessions: usize) -> Option<Decimal> {
    if sessions == 0 {
        return None;
    }
    let total: Decimal = traded.iter().copied().sum();
    Some((total / Decimal::from(sessions)).round_dp(2))
}

/// A liquidez de um papel pelos pregões do mercado (`sessions`), com zero no
/// pregão em que ele não negociou: a mesma conta do rastreador
/// ([`average_liquidity`]) para quem lê a série de um papel só (a resposta
/// automática de liquidez do FII). `None` sem pregão ou sem negócio do papel
/// em nenhum deles.
pub fn liquidity_over_sessions(traded: &[(Date, Decimal)], sessions: &[Date]) -> Option<Decimal> {
    let days: Vec<Decimal> = traded
        .iter()
        .filter(|(day, _)| sessions.contains(day))
        .map(|(_, value)| *value)
        .collect();
    if days.is_empty() {
        return None;
    }
    average_liquidity(&days, sessions.len())
}

/// Uma linha de provento em dinheiro que a B3 publica para um ISIN
/// (`market_dividends`): a data com, o tipo como a B3 escreve (`DIVIDENDO`,
/// `JRS CAP PROPRIO`, `RENDIMENTO`...), o valor bruto por cota da época e a
/// data de pagamento. A B3 publica o provento pago em parcelas em uma linha
/// por parcela (mesma data com, datas de pagamento diferentes): cada parcela
/// é um pagamento e conta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashDividend {
    pub record_date: Date,
    pub label: String,
    pub rate: Decimal,
    pub pay_date: Option<Date>,
}

/// As linhas sem repetição: a idêntica (mesma data com, tipo, valor e data de
/// pagamento; o ISIN é o da lista) conta uma vez só, a primeira; a parcela,
/// que difere na data de pagamento, fica. A ordem é a de `lines`.
pub fn distinct_dividends(lines: &[CashDividend]) -> Vec<&CashDividend> {
    let mut seen = BTreeSet::new();
    lines
        .iter()
        .filter(|d| {
            seen.insert((
                d.record_date,
                d.label.as_str(),
                d.rate.normalize(),
                d.pay_date,
            ))
        })
        .collect()
}

/// Os proventos com data com nos 365 dias até `today`, por cota **de hoje**.
///
/// O valor que a B3 publica é por cota da época. Cada provento é dividido
/// pelos eventos em ações (`stock`: bonificação, desdobramento, grupamento)
/// com data com no mesmo dia ou depois e data ex até hoje — a mesma regra da
/// estimativa da carteira ([`shares_after`]). Sem isso, um fundo que paga
/// R$ 1,00 por mês e desdobra 1:10 depois do sexto mês somaria
/// `6 × 1,00 + 6 × 0,10 = 6,60` (DY de 66% na cota de R$ 10) em vez de
/// `12 × 0,10 = 1,20` (12%).
pub fn dividends_12m(
    events: &[(Date, Decimal)],
    stock: &[StockAnnouncement],
    today: Date,
) -> Decimal {
    let since = today - Duration::days(DIVIDEND_WINDOW_DAYS);
    events
        .iter()
        .filter(|(record, _)| *record > since && *record <= today)
        .filter_map(|(record, rate)| rate.checked_div(shares_after(*record, stock, today)))
        .sum()
}

/// Quantos pregões o fechamento de um papel pode ficar atrás do pregão da
/// tabela antes de a linha do Rastreador ser marcada (`stale_price`).
pub const STALE_PRICE_SESSIONS: usize = 5;

/// O fechamento de `price_date` ficou mais de [`STALE_PRICE_SESSIONS`]
/// pregões atrás de `as_of` (o pregão da tabela): os pregões de
/// `(price_date, as_of]` pelo calendário da B3 (`trading_session`), não dias
/// corridos. Feriado e fim de semana não contam.
pub fn stale_price(price_date: Date, as_of: Date) -> bool {
    let mut sessions = 0;
    let mut day = price_date;
    while day < as_of {
        let Some(next) = day.next_day() else {
            return false;
        };
        day = next;
        if trading_session(day) {
            sessions += 1;
            if sessions > STALE_PRICE_SESSIONS {
                return true;
            }
        }
    }
    false
}

/// A variação de `previous` a `price` (fração); `None` sem base.
pub fn change(price: Decimal, previous: Option<Decimal>) -> Option<Decimal> {
    let previous = previous.filter(|p| *p > Decimal::ZERO)?;
    Some((price / previous - Decimal::ONE).round_dp(6))
}

// ------------------------------------------------------------ indicadores --

/// Um indicador do rastreador. O nome é também a coluna de `market_screen`,
/// menos os três do retorno no período ([`Indicator::is_period_return`]), que
/// a consulta lê de `market_returns` no período pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Indicator {
    Price,
    Liquidity,
    PriceToEarnings,
    PriceToBook,
    DividendYield,
    Roe,
    NetMargin,
    EbitdaMargin,
    NetDebtToEbitda,
    NetDebtToEquity,
    RevenueCagr,
    EarningsCagr,
    MarketCap,
    Vacancy,
    NetAssets,
    /// Retorno do preço no período (ajustado pelos eventos em ações).
    PriceReturn,
    /// Retorno total no período: o preço e os proventos reinvestidos.
    TotalReturn,
    /// O retorno total menos o do benchmark, em pontos percentuais (fração:
    /// 0,04 = 4 p.p.); com vários benchmarks, a folga sobre o maior.
    ExcessReturn,
}

impl Indicator {
    pub const ALL: [Indicator; 18] = [
        Indicator::Price,
        Indicator::Liquidity,
        Indicator::PriceToEarnings,
        Indicator::PriceToBook,
        Indicator::DividendYield,
        Indicator::Roe,
        Indicator::NetMargin,
        Indicator::EbitdaMargin,
        Indicator::NetDebtToEbitda,
        Indicator::NetDebtToEquity,
        Indicator::RevenueCagr,
        Indicator::EarningsCagr,
        Indicator::MarketCap,
        Indicator::Vacancy,
        Indicator::NetAssets,
        Indicator::PriceReturn,
        Indicator::TotalReturn,
        Indicator::ExcessReturn,
    ];

    /// A coluna da consulta do rastreador (só estes nomes vão para o SQL).
    pub fn column(self) -> &'static str {
        match self {
            Indicator::Price => "price",
            Indicator::Liquidity => "liquidity",
            Indicator::PriceToEarnings => "price_to_earnings",
            Indicator::PriceToBook => "price_to_book",
            Indicator::DividendYield => "dividend_yield",
            Indicator::Roe => "roe",
            Indicator::NetMargin => "net_margin",
            Indicator::EbitdaMargin => "ebitda_margin",
            Indicator::NetDebtToEbitda => "net_debt_to_ebitda",
            Indicator::NetDebtToEquity => "net_debt_to_equity",
            Indicator::RevenueCagr => "revenue_cagr",
            Indicator::EarningsCagr => "earnings_cagr",
            Indicator::MarketCap => "market_cap",
            Indicator::Vacancy => "vacancy",
            Indicator::NetAssets => "net_assets",
            Indicator::PriceReturn => "price_return",
            Indicator::TotalReturn => "total_return",
            Indicator::ExcessReturn => "excess_return",
        }
    }

    /// Os três do retorno no período: dependem do período (e o
    /// `excess_return`, do benchmark) do pedido.
    pub fn is_period_return(self) -> bool {
        matches!(
            self,
            Indicator::PriceReturn | Indicator::TotalReturn | Indicator::ExcessReturn
        )
    }

    pub fn parse(value: &str) -> Option<Self> {
        Indicator::ALL.into_iter().find(|i| i.column() == value)
    }

    /// Se o indicador existe na tabela.
    pub fn applies_to(self, universe: Universe) -> bool {
        match self {
            Indicator::Price
            | Indicator::Liquidity
            | Indicator::PriceToBook
            | Indicator::DividendYield
            | Indicator::PriceReturn
            | Indicator::TotalReturn
            | Indicator::ExcessReturn => true,
            Indicator::Vacancy | Indicator::NetAssets => universe == Universe::Funds,
            _ => universe == Universe::Stocks,
        }
    }
}

/// Uma linha pronta do rastreador.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenRow {
    pub symbol: String,
    pub kind: Kind,
    pub issuer: String,
    pub isin: String,
    pub name: String,
    pub price: Decimal,
    pub price_date: Date,
    pub previous_close: Option<Decimal>,
    pub liquidity: Option<Decimal>,
    pub sessions: i32,
    /// Empresa: setor, subsetor e segmento da B3. FII: o tipo pelo balanço
    /// (em `sector`) e o segmento que o administrador declara (em `segment`).
    pub sector: Option<String>,
    pub subsector: Option<String>,
    pub segment: Option<String>,
    pub values: BTreeMap<Indicator, Decimal>,
    pub gaps: BTreeMap<Indicator, String>,
    pub earnings_per_share: Option<Decimal>,
    pub book_value_per_share: Option<Decimal>,
    pub dividends_12m: Option<Decimal>,
    pub total_shares: Option<Decimal>,
    pub judicial_recovery: Option<bool>,
}

impl ScreenRow {
    pub fn value(&self, indicator: Indicator) -> Option<Decimal> {
        self.values.get(&indicator).copied()
    }

    fn set(&mut self, indicator: Indicator, cell: Result<Decimal, String>) {
        match cell {
            Ok(value) => {
                self.values.insert(indicator, value);
                self.gaps.remove(&indicator);
            }
            Err(gap) => {
                self.values.remove(&indicator);
                self.gaps.insert(indicator, gap);
            }
        }
    }

    /// Põe os três do retorno no período do pedido, cada um número ou
    /// motivo. `stored`: o retorno guardado do papel (`None`: ainda não
    /// calculado, `history_pending`); `over`: o retorno total do benchmark
    /// que o `excess_return` desconta (com vários, o maior; `None`: o
    /// benchmark sem número, `benchmark_unavailable`). Sem retorno total, o
    /// `excess_return` leva o motivo dele.
    pub fn set_returns(&mut self, stored: Option<&AssetReturn>, over: Option<Decimal>) {
        let cell = |measure: Measure| {
            stored.and_then(|r| r.value(measure)).ok_or_else(|| {
                stored
                    .and_then(|r| r.gaps.get(&measure).copied())
                    .unwrap_or(Gap::HistoryPending)
                    .as_str()
                    .to_owned()
            })
        };
        let total = cell(Measure::TotalReturn);
        let excess = match (&total, over) {
            (Ok(total), Some(over)) => Ok((*total - over).normalize()),
            (Ok(_), None) => Err(BENCHMARK_UNAVAILABLE.to_owned()),
            (Err(gap), _) => Err(gap.clone()),
        };
        self.set(Indicator::PriceReturn, cell(Measure::PriceReturn));
        self.set(Indicator::TotalReturn, total);
        self.set(Indicator::ExcessReturn, excess);
    }
}

/// A classificação do emissor (a referência de setor).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Classification {
    pub sector: Option<String>,
    pub subsector: Option<String>,
    pub segment: Option<String>,
}

/// O que entra numa linha.
#[derive(Debug, Clone)]
pub struct ScreenInput<'a> {
    pub symbol: &'a str,
    pub kind: Kind,
    pub isin: &'a str,
    pub short_name: &'a str,
    pub price: Decimal,
    pub price_date: Date,
    pub previous_close: Option<Decimal>,
    pub liquidity: Option<Decimal>,
    pub sessions: i32,
    /// Nome de pregão da B3, quando o emissor já foi lido.
    pub trading_name: Option<&'a str>,
    pub fundamentals: Option<&'a AssetFundamentals>,
    pub classification: Classification,
    /// Os proventos do ISIN (data com, valor por cota); `None`: o emissor
    /// ainda não foi lido na B3.
    pub dividends: Option<&'a [(Date, Decimal)]>,
    /// Os eventos em ações do ISIN (bonificação, desdobramento, grupamento):
    /// o DY divide cada provento por eles ([`dividends_12m`]).
    pub stock_events: &'a [StockAnnouncement],
    /// Ações (ou cotas) que a B3 informa.
    pub total_shares: Option<Decimal>,
    pub today: Date,
}

fn gap_of(figure: Figure) -> String {
    figure
        .gap()
        .map_or("not_reported", |g| g.as_str())
        .to_owned()
}

fn of_figure(figure: Figure) -> Result<Decimal, String> {
    figure.value().ok_or_else(|| gap_of(figure))
}

/// O motivo de um indicador de fundamentos faltar quando o ativo inteiro não
/// tem fundamentos (ou ainda não foi lido).
fn without_fundamentals(fundamentals: Option<&AssetFundamentals>) -> String {
    match fundamentals {
        Some(AssetFundamentals::Unsupported(reason)) => reason.as_str().to_owned(),
        _ => "pending".to_owned(),
    }
}

/// Preço sobre uma medida por ação: sem número, o motivo; base zero ou
/// negativa (prejuízo, patrimônio negativo), `non_positive_base`.
fn ratio(price: Decimal, base: Result<Decimal, String>) -> Result<Decimal, String> {
    let base = base?;
    if base <= Decimal::ZERO {
        return Err("non_positive_base".to_owned());
    }
    Ok((price / base).round_dp(6))
}

fn round(value: Decimal) -> Decimal {
    value.round_dp(6).normalize()
}

/// Monta a linha do rastreador. Toda medida é número ou motivo; a unit (uma
/// cesta de ações) não tem P/L, P/VP nem valor de mercado pelo preço dela.
pub fn screen_row(input: &ScreenInput<'_>) -> ScreenRow {
    let issuer = input.symbol.get(..4).unwrap_or(input.symbol).to_owned();
    let mut name = input
        .trading_name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(input.short_name)
        .to_owned();
    let mut row = ScreenRow {
        symbol: input.symbol.to_owned(),
        kind: input.kind,
        issuer,
        isin: input.isin.to_owned(),
        name: String::new(),
        price: input.price,
        price_date: input.price_date,
        previous_close: input.previous_close,
        liquidity: input.liquidity,
        sessions: input.sessions,
        sector: input.classification.sector.clone(),
        subsector: input.classification.subsector.clone(),
        segment: input.classification.segment.clone(),
        values: BTreeMap::new(),
        gaps: BTreeMap::new(),
        earnings_per_share: None,
        book_value_per_share: None,
        dividends_12m: input
            .dividends
            .map(|events| dividends_12m(events, input.stock_events, input.today)),
        total_shares: input.total_shares,
        judicial_recovery: None,
    };
    row.set(Indicator::Price, Ok(input.price));
    row.set(
        Indicator::Liquidity,
        input.liquidity.ok_or_else(|| "no_trades".to_owned()),
    );
    match input.kind.universe() {
        Universe::Stocks => company_cells(&mut row, input),
        Universe::Funds => fund_cells(&mut row, input),
    }
    if name.is_empty() {
        name.clone_from(&row.symbol);
    }
    row.name = name;
    reprice(&mut row, input.price);
    row
}

fn company_cells(row: &mut ScreenRow, input: &ScreenInput<'_>) {
    let company = match input.fundamentals {
        Some(AssetFundamentals::Company(metrics)) => Some(metrics.as_ref()),
        _ => None,
    };
    let missing = without_fundamentals(input.fundamentals);
    let Some(company) = company else {
        for indicator in [
            Indicator::Roe,
            Indicator::NetMargin,
            Indicator::EbitdaMargin,
            Indicator::NetDebtToEbitda,
            Indicator::NetDebtToEquity,
            Indicator::RevenueCagr,
            Indicator::EarningsCagr,
        ] {
            row.set(indicator, Err(missing.clone()));
        }
        row.gaps.insert(Indicator::PriceToEarnings, missing.clone());
        row.gaps.insert(Indicator::PriceToBook, missing);
        return;
    };
    row.judicial_recovery = company.judicial_recovery;
    row.earnings_per_share = company.earnings_per_share.value();
    row.book_value_per_share = company.book_value_per_share.value();
    if row.earnings_per_share.is_none() {
        row.gaps.insert(
            Indicator::PriceToEarnings,
            gap_of(company.earnings_per_share),
        );
    }
    if row.book_value_per_share.is_none() {
        row.gaps
            .insert(Indicator::PriceToBook, gap_of(company.book_value_per_share));
    }
    match company.trailing.as_ref() {
        Some(period) => {
            row.set(Indicator::Roe, of_figure(period.roe).map(round));
            row.set(
                Indicator::NetMargin,
                of_figure(period.net_margin).map(round),
            );
            row.set(
                Indicator::EbitdaMargin,
                of_figure(period.ebitda_margin).map(round),
            );
            row.set(
                Indicator::NetDebtToEbitda,
                of_figure(period.net_debt_to_ebitda).map(round),
            );
            row.set(
                Indicator::NetDebtToEquity,
                of_figure(period.net_debt_to_equity).map(round),
            );
        }
        None => {
            for indicator in [
                Indicator::Roe,
                Indicator::NetMargin,
                Indicator::EbitdaMargin,
                Indicator::NetDebtToEbitda,
                Indicator::NetDebtToEquity,
            ] {
                row.set(indicator, Err("no_filing".to_owned()));
            }
        }
    }
    row.set(
        Indicator::RevenueCagr,
        of_figure(company.revenue_cagr).map(round),
    );
    row.set(
        Indicator::EarningsCagr,
        of_figure(company.earnings_cagr).map(round),
    );
    if row.total_shares.is_none() {
        row.total_shares = company.shares;
    }
}

fn fund_cells(row: &mut ScreenRow, input: &ScreenInput<'_>) {
    let fund = match input.fundamentals {
        Some(AssetFundamentals::Fund(metrics)) => Some(metrics.as_ref()),
        _ => None,
    };
    let Some(fund) = fund else {
        let missing = without_fundamentals(input.fundamentals);
        row.gaps.insert(Indicator::PriceToBook, missing.clone());
        row.set(Indicator::Vacancy, Err(missing.clone()));
        row.set(Indicator::NetAssets, Err(missing));
        return;
    };
    row.book_value_per_share = fund.nav_per_share.value();
    if row.book_value_per_share.is_none() {
        row.gaps
            .insert(Indicator::PriceToBook, gap_of(fund.nav_per_share));
    }
    row.set(Indicator::Vacancy, of_figure(fund.vacancy).map(round));
    row.set(
        Indicator::NetAssets,
        of_figure(fund.net_assets).map(|v| v.round_dp(2)),
    );
}

/// Refaz os indicadores que dependem do preço (P/L, P/VP, rendimento de 12
/// meses, valor de mercado) com outro preço: o ao vivo, na página do ativo e
/// nos seguidos. Os motivos de fundamentos guardados ficam.
pub fn reprice(row: &mut ScreenRow, price: Decimal) {
    row.price = price;
    row.values.insert(Indicator::Price, price);
    let unit = row.kind == Kind::Unit;
    if row.kind.universe() == Universe::Stocks {
        if unit {
            row.set(Indicator::PriceToEarnings, Err("unit".to_owned()));
            row.set(Indicator::MarketCap, Err("unit".to_owned()));
        } else {
            if let Some(eps) = row.earnings_per_share {
                row.set(Indicator::PriceToEarnings, ratio(price, Ok(eps)));
            }
            let cap = row
                .total_shares
                .map(|shares| (shares * price).round_dp(2))
                .ok_or_else(|| "no_shares".to_owned());
            row.set(Indicator::MarketCap, cap);
        }
    }
    if unit {
        row.set(Indicator::PriceToBook, Err("unit".to_owned()));
    } else if let Some(book) = row.book_value_per_share {
        row.set(Indicator::PriceToBook, ratio(price, Ok(book)));
    }
    let dy = match row.dividends_12m {
        None => Err("no_dividend_data".to_owned()),
        Some(paid) if price > Decimal::ZERO => Ok((paid / price).round_dp(6)),
        Some(_) => Err("no_price".to_owned()),
    };
    row.set(Indicator::DividendYield, dy);
}

// --------------------------------------------------------------- filtros --

/// Uma faixa: os dois lados opcionais, inclusive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Range {
    #[serde(default)]
    pub min: Option<Decimal>,
    #[serde(default)]
    pub max: Option<Decimal>,
}

/// Por onde ordenar. Sai como o nome do campo ou do indicador; entra pelo
/// mesmo nome, e o nome desconhecido é recusado com o texto das outras rotas
/// que ordenam ("Valor desconhecido em sort: X."), não com o do serde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum SortKey {
    Field(SortField),
    Indicator(Indicator),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortField {
    Symbol,
    Name,
    Sector,
    Segment,
    /// A aderência de "Seus critérios" (só quando a pessoa toca no cabeçalho;
    /// sem dado vai para o fim). Não é coluna da tabela: a API ordena depois
    /// de medir, e o SQL fica com o ticker.
    Criteria,
}

impl SortField {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "symbol" => Some(SortField::Symbol),
            "name" => Some(SortField::Name),
            "sector" => Some(SortField::Sector),
            "segment" => Some(SortField::Segment),
            "criteria" => Some(SortField::Criteria),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for SortKey {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        SortKey::parse(&text)
            .ok_or_else(|| serde::de::Error::custom(OrderError::UnknownKey(text).to_string()))
    }
}

impl SortKey {
    pub fn parse(value: &str) -> Option<Self> {
        SortField::parse(value)
            .map(SortKey::Field)
            .or_else(|| Indicator::parse(value).map(SortKey::Indicator))
    }

    /// A primeira direção do tipo da chave, quando o pedido HTTP não diz o
    /// sentido (`docs/api.md`, "Ordenar no servidor"): indicador e "Seus
    /// critérios" são números (maior primeiro); ticker, nome, setor e
    /// segmento são texto (de A a Z).
    pub fn first_direction(self) -> Direction {
        match self {
            SortKey::Field(SortField::Criteria) | SortKey::Indicator(_) => Direction::Desc,
            SortKey::Field(SortField::Symbol | SortField::Name)
            | SortKey::Field(SortField::Sector | SortField::Segment) => Direction::Asc,
        }
    }

    pub fn column(self) -> &'static str {
        match self {
            SortKey::Field(SortField::Symbol | SortField::Criteria) => "symbol",
            SortKey::Field(SortField::Name) => "name",
            SortKey::Field(SortField::Sector) => "sector",
            SortKey::Field(SortField::Segment) => "segment",
            SortKey::Indicator(indicator) => indicator.column(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Asc,
    Desc,
}

/// `asc` ou `desc`; o resto é recusado com o texto das outras rotas que
/// ordenam ("Valor desconhecido em direction: X.").
impl<'de> Deserialize<'de> for Direction {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        match text.as_str() {
            "asc" => Ok(Direction::Asc),
            "desc" => Ok(Direction::Desc),
            _ => Err(serde::de::Error::custom(
                OrderError::UnknownDirection(text).to_string(),
            )),
        }
    }
}

/// Os critérios da pessoa no rastreador. Nada aqui é "o melhor": são faixas,
/// listas e a ordem que ela escolheu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Criteria {
    pub universe: Universe,
    #[serde(default)]
    pub ranges: BTreeMap<Indicator, Range>,
    /// Indicadores em que quem não tem o número também passa no filtro.
    #[serde(default)]
    pub include_missing: BTreeSet<Indicator>,
    /// Empresa: setor da B3; FII: o tipo pelo balanço.
    #[serde(default)]
    pub sectors: Vec<String>,
    /// Empresa: segmento da B3; FII: o segmento declarado.
    #[serde(default)]
    pub segments: Vec<String>,
    /// Tirar as empresas em recuperação judicial.
    #[serde(default)]
    pub exclude_judicial_recovery: bool,
    #[serde(default)]
    pub sort: Option<SortKey>,
    #[serde(default)]
    pub direction: Direction,
    /// "Seus critérios": aderência mínima, em % (vazia por padrão). A régua é
    /// da pessoa: a API filtra depois de medir, não o SQL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adherence_min: Option<Decimal>,
    /// "Seus critérios": cobertura mínima, em %.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_min: Option<Decimal>,
    /// O período de `price_return`, `total_return` e `excess_return` (`ytd`
    /// ou `12m`); sem ele, 12 meses ([`ReturnPeriod::DEFAULT`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<ReturnPeriod>,
    /// O benchmark do `excess_return`, como a pessoa escreveu
    /// ([`Benchmark::parse`]); sem ele (e sem `beat`), o padrão da classe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benchmark: Option<String>,
    /// Vários benchmarks ao mesmo tempo (de 1 a [`MAX_BEAT`], sem repetir;
    /// nunca junto com `benchmark`): o `excess_return` é a folga sobre o
    /// maior deles (`min: 0` é acima de todos).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beat: Vec<String>,
    /// Os níveis do Selo Prumo que passam (vazia: sem filtro). Os limites e as
    /// notas são da pessoa: a API filtra depois de ler, não o SQL.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub seals: BTreeSet<Level>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CriteriaError {
    #[error("indicador {0} nao existe nesta tabela")]
    NotApplicable(&'static str),
    #[error("faixa invertida em {0}")]
    Inverted(&'static str),
    #[error("lista grande demais")]
    TooMany,
    #[error("texto grande demais")]
    TooLong,
    #[error("percentual de seus criterios fora de 0 a 100")]
    PercentOutOfRange,
    #[error("use benchmark ou beat, nao os dois")]
    BenchmarkAndBeat,
    #[error("beat aceita de 1 a {MAX_BEAT} benchmarks")]
    TooManyBenchmarks,
    #[error("benchmark repetido em beat: {0}")]
    RepeatedBenchmark(String),
    /// Nem índice nem ticker da B3 (o código da API é `benchmark_unknown`).
    #[error(
        "benchmark desconhecido: {0} (use IBOV, IFIX, SMLL, IDIV, IBXX, CDI ou o ticker \
         de uma acao ou FII da B3)"
    )]
    UnknownBenchmark(String),
}

pub const MAX_LIST: usize = 60;
const MAX_TEXT: usize = 120;
/// Quantos benchmarks `beat` aceita.
pub const MAX_BEAT: usize = 6;
/// Quanto do texto de um benchmark desconhecido volta no erro.
const ECHO_TEXT: usize = 20;

impl Criteria {
    /// O período do retorno do pedido.
    pub fn return_period(&self) -> ReturnPeriod {
        self.period.unwrap_or(ReturnPeriod::DEFAULT)
    }

    /// Os benchmarks que a pessoa escolheu (`benchmark` ou `beat`), lidos e
    /// na ordem dela. Vazio: nenhum escolhido (vale o padrão da classe,
    /// [`Benchmark::default_for`]).
    pub fn chosen_benchmarks(&self) -> Result<Vec<Benchmark>, CriteriaError> {
        if self.benchmark.is_some() && !self.beat.is_empty() {
            return Err(CriteriaError::BenchmarkAndBeat);
        }
        if self.beat.len() > MAX_BEAT {
            return Err(CriteriaError::TooManyBenchmarks);
        }
        let mut out: Vec<Benchmark> = Vec::new();
        for text in self.benchmark.iter().chain(&self.beat) {
            let benchmark = Benchmark::parse(text).ok_or_else(|| {
                CriteriaError::UnknownBenchmark(text.trim().chars().take(ECHO_TEXT).collect())
            })?;
            if out.contains(&benchmark) {
                return Err(CriteriaError::RepeatedBenchmark(
                    benchmark.code().to_owned(),
                ));
            }
            out.push(benchmark);
        }
        Ok(out)
    }

    /// Se o pedido filtra pelo `excess_return` (faixa com mínimo ou máximo):
    /// aí o papel escolhido como benchmark sai do resultado, antes da contagem
    /// e da página. A diferença dele para si mesmo é 0 por construção e não
    /// responde à pergunta "quem ficou acima (ou abaixo) dele". Sem esse
    /// filtro, ele fica na lista, marcado.
    pub fn filters_excess_return(&self) -> bool {
        self.ranges
            .get(&Indicator::ExcessReturn)
            .is_some_and(|r| r.min.is_some() || r.max.is_some())
    }

    /// Se o pedido usa "Seus critérios" (os mínimos ou a ordem) ou filtra pelo
    /// Selo Prumo: a API lê a tabela inteira antes de paginar.
    pub fn personal(&self) -> bool {
        !self.seals.is_empty()
            || self.adherence_min.is_some()
            || self.coverage_min.is_some()
            || self.sort == Some(SortKey::Field(SortField::Criteria))
    }

    pub fn validate(&self) -> Result<(), CriteriaError> {
        for (indicator, range) in &self.ranges {
            if !indicator.applies_to(self.universe) {
                return Err(CriteriaError::NotApplicable(indicator.column()));
            }
            if let (Some(min), Some(max)) = (range.min, range.max) {
                if min > max {
                    return Err(CriteriaError::Inverted(indicator.column()));
                }
            }
        }
        for indicator in &self.include_missing {
            if !indicator.applies_to(self.universe) {
                return Err(CriteriaError::NotApplicable(indicator.column()));
            }
        }
        if let Some(SortKey::Indicator(indicator)) = self.sort {
            if !indicator.applies_to(self.universe) {
                return Err(CriteriaError::NotApplicable(indicator.column()));
            }
        }
        if self.sectors.len() > MAX_LIST || self.segments.len() > MAX_LIST {
            return Err(CriteriaError::TooMany);
        }
        if [self.adherence_min, self.coverage_min]
            .into_iter()
            .flatten()
            .any(|p| p < Decimal::ZERO || p > Decimal::ONE_HUNDRED)
        {
            return Err(CriteriaError::PercentOutOfRange);
        }
        if self
            .sectors
            .iter()
            .chain(&self.segments)
            .any(|s| s.chars().count() > MAX_TEXT)
        {
            return Err(CriteriaError::TooLong);
        }
        self.chosen_benchmarks()?;
        Ok(())
    }

    /// Se a linha passa (a mesma regra do SQL, para a demonstração e os
    /// testes). Os mínimos de "Seus critérios" e o selo ficam de fora: dependem
    /// das escolhas da pessoa, que a API aplica depois de medir
    /// ([`Criteria::personal`]).
    pub fn accepts(&self, row: &ScreenRow) -> bool {
        if row.kind.universe() != self.universe {
            return false;
        }
        let ranges_ok = self
            .ranges
            .iter()
            .all(|(indicator, range)| match row.value(*indicator) {
                None => self.include_missing.contains(indicator),
                Some(value) => {
                    range.min.is_none_or(|min| value >= min)
                        && range.max.is_none_or(|max| value <= max)
                }
            });
        let listed = |list: &[String], value: &Option<String>| {
            list.is_empty() || value.as_ref().is_some_and(|v| list.contains(v))
        };
        ranges_ok
            && listed(&self.sectors, &row.sector)
            && listed(&self.segments, &row.segment)
            && !(self.exclude_judicial_recovery && row.judicial_recovery == Some(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::fundamentals::{
        CompanyMetrics, FundMetrics, Gap, PeriodFigures, Template, Unsupported, YearCount,
    };
    use crate::domain::returns::Gap as ReturnGap;
    use proptest::prelude::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    /// Um papel numa linha da COTAHIST.
    struct Paper<'a> {
        bdi: &'a str,
        symbol: &'a str,
        market: &'a str,
        name: &'a str,
        spec: &'a str,
        close_cents: i64,
        trades: i64,
        volume_cents: i64,
        factor: i64,
        isin: &'a str,
    }

    /// Lote padrão, fator 1, um negócio de R$ 1,00.
    fn paper<'a>(bdi: &'a str, symbol: &'a str, isin: &'a str) -> Paper<'a> {
        Paper {
            bdi,
            symbol,
            market: "010",
            name: "FICTICIA",
            spec: "ON",
            close_cents: 100,
            trades: 1,
            volume_cents: 100,
            factor: 1,
            isin,
        }
    }

    /// A linha no formato real (245 caracteres), do pregão de 27/11/2026.
    fn line(p: &Paper<'_>) -> String {
        line_of("20261127", p)
    }

    /// A linha no formato real, do pregão `session` (AAAAMMDD).
    fn line_of(session: &str, p: &Paper<'_>) -> String {
        let mut s = String::new();
        s.push_str("01");
        s.push_str(session);
        s.push_str(p.bdi);
        s.push_str(&format!("{:<12}", p.symbol));
        s.push_str(p.market);
        s.push_str(&format!("{:<12}", p.name));
        s.push_str(&format!("{:<10}", p.spec));
        s.push_str("   ");
        s.push_str("R$  ");
        for _ in 0..7 {
            s.push_str(&format!("{:013}", p.close_cents));
        }
        s.push_str(&format!("{:05}", p.trades));
        s.push_str(&format!("{:018}", 1000));
        s.push_str(&format!("{:018}", p.volume_cents));
        s.push_str(&format!("{:013}", 0));
        s.push('0');
        s.push_str("99991231");
        s.push_str(&format!("{:07}", p.factor));
        s.push_str(&format!("{:013}", 0));
        s.push_str(&format!("{:<12}", p.isin));
        s.push_str("100");
        assert_eq!(s.len(), LINE, "{s}");
        s
    }

    /// O arquivo gerado em 27/11/2026.
    fn file(lines: &[String]) -> Vec<u8> {
        file_generated("20261127", lines)
    }

    /// O arquivo com a data de geração `generated` (AAAAMMDD) no cabeçalho.
    fn file_generated(generated: &str, lines: &[String]) -> Vec<u8> {
        let mut text = format!("{:<245}", format!("00COTAHIST.2026BOVESPA {generated}"));
        text.push_str("\r\n");
        for l in lines {
            text.push_str(l);
            text.push_str("\r\n");
        }
        text.push_str(&format!(
            "{:<245}\r\n",
            "99COTAHIST.2026BOVESPA 20261127000000004"
        ));
        text.into_bytes()
    }

    #[test]
    fn etfs_are_read_apart_from_the_universe() {
        let etf = Paper {
            close_cents: 17_187,
            trades: 42,
            volume_cents: 79_250_000_000,
            ..paper("14", "FICB11", "BRFICBCTF009")
        };
        let reit = paper("12", "FICR11", "BRFICRCTF001");
        let stock = paper("02", "FICT3", "BRFICTACNOR1");
        let text = file(&[line(&etf), line(&reit), line(&stock)]);
        let etfs = parse_cotahist_etfs(&text).unwrap();
        assert_eq!(
            etfs,
            vec![EtfSession {
                symbol: "FICB11".into(),
                close: Some(dec!(171.87)),
                traded_value: dec!(792500000),
                trades: 42,
            }]
        );
        // O universo do rastreador continua sem o ETF.
        let (_, universe) = parse_cotahist(&text, None).unwrap();
        assert!(universe.iter().all(|q| q.symbol != "FICB11"));
        assert_eq!(
            parse_cotahist_etfs(b"lixo"),
            Err(CotahistError::MissingHeader)
        );
    }

    #[test]
    fn the_file_keeps_stocks_units_and_reits_with_the_unit_price() {
        let fict = Paper {
            spec: "PN      N2",
            close_cents: 4214,
            trades: 900,
            volume_cents: 274_400_141_200,
            ..paper("02", "FICT4", "BRFICTACNPR6")
        };
        let odd = Paper {
            market: "020",
            close_cents: 4213,
            trades: 20,
            volume_cents: 1_128_878_855,
            ..paper("96", "FICT4F", "BRFICTACNPR6")
        };
        let fund = Paper {
            name: "FII FAKE",
            spec: "CI",
            close_cents: 15172,
            ..paper("12", "FAKE11", "BRFAKECTF007")
        };
        // Cotado por lote de mil: o preço por unidade é ÷ 1000.
        let thousand = Paper {
            close_cents: 125_000,
            factor: 1000,
            ..paper("02", "LOTE3", "BRLOTEACNOR1")
        };
        // Só fracionário: volume sem preço.
        let only_odd = Paper {
            market: "020",
            volume_cents: 10_000,
            ..paper("96", "ONLY3F", "BRONLYACNOR2")
        };
        let lines: Vec<String> = [
            fict,
            odd,
            paper("02", "FICT11", "BRFICTCDAM10"),
            fund,
            thousand,
            // Fora do universo: ETF, BDR, opção, direito.
            paper("14", "ETFX11", "BRETFXCTF005"),
            paper("34", "AAPL34", "BRAAPLBDR004"),
            Paper {
                market: "070",
                ..paper("78", "FICTA420", "BRFICTACNPR6")
            },
            Paper {
                factor: 100,
                ..paper("10", "FICT1", "BRFICTD01OR4")
            },
            only_odd,
        ]
        .iter()
        .map(line)
        .collect();
        let (date, quotes) = parse_cotahist(&file(&lines), Some(date!(2026 - 11 - 27))).unwrap();
        assert_eq!(date, date!(2026 - 11 - 27));
        let by = |s: &str| quotes.iter().find(|q| q.symbol == s).cloned().unwrap();
        assert_eq!(quotes.len(), 5);
        let fict = by("FICT4");
        assert_eq!(fict.kind, Kind::Stock);
        assert_eq!(fict.close, Some(dec!(42.14)));
        // Lote padrão + fracionário.
        assert_eq!(fict.traded_value, dec!(2744001412.00) + dec!(11288788.55));
        assert_eq!(fict.trades, 920);
        assert_eq!(by("FICT11").kind, Kind::Unit);
        assert_eq!(by("FAKE11").kind, Kind::Fund);
        assert_eq!(by("FAKE11").short_name, "FII FAKE");
        assert_eq!(by("LOTE3").close, Some(dec!(1.25)));
        let only = by("ONLY3");
        assert_eq!(only.close, None);
        assert_eq!(only.traded_value, dec!(100));
    }

    /// O preço é antigo com mais de 5 pregões entre ele e o da tabela, pelo
    /// calendário da B3: o feriado e o fim de semana não contam.
    #[test]
    fn a_price_more_than_five_sessions_behind_is_stale() {
        // Pregão da tabela: segunda, 30/11/2026.
        let as_of = date!(2026 - 11 - 30);
        assert!(!stale_price(as_of, as_of));
        assert!(!stale_price(date!(2026 - 11 - 27), as_of));
        // 23/11: 5 pregões depois dele (24, 25, 26, 27 e 30/11), no limite.
        assert!(!stale_price(date!(2026 - 11 - 23), as_of));
        // 19/11: o sexto (20/11 é feriado; não conta).
        assert!(stale_price(date!(2026 - 11 - 19), as_of));
        assert!(stale_price(date!(2026 - 06 - 01), as_of));
        // Terça, 24/11: de 16/11 (seg) até ela são 5 pregões (17, 18, 19, 23 e
        // 24), porque 20/11 é feriado; por dias úteis seriam 6.
        let after_holiday = date!(2026 - 11 - 24);
        assert!(!stale_price(date!(2026 - 11 - 16), after_holiday));
        assert!(stale_price(date!(2026 - 11 - 13), after_holiday));
    }

    /// A unit com a classe `UNT` no ISIN (a BPAC11) entra como a de `CDA`: no
    /// lote padrão, com o fracionário somado, e quando só o fracionário
    /// negociou. A unit de BDR (classe `UNT`, BDI 35 do segmento de BDR) fica
    /// fora pelo BDI. Antes, só a `CDA` era unit e a BPAC11 sumia do universo.
    #[test]
    fn a_unit_with_the_unt_class_is_in_the_universe_and_a_bdr_unit_is_not() {
        let unit = Paper {
            spec: "UNT     N2",
            close_cents: 5_210,
            trades: 300,
            volume_cents: 90_000_000,
            ..paper("02", "FICU11", "BRFICUUNT006")
        };
        let unit_odd = Paper {
            market: "020",
            spec: "UNT     N2",
            trades: 7,
            volume_cents: 52_100,
            ..paper("96", "FICU11F", "BRFICUUNT006")
        };
        let only_odd = Paper {
            market: "020",
            spec: "UNT     N2",
            volume_cents: 10_000,
            ..paper("96", "FICV11F", "BRFICVUNT001")
        };
        let bdr_unit = Paper {
            spec: "UNT",
            ..paper("35", "FICP11", "BRFICPUNT007")
        };
        let lines: Vec<String> = [unit, unit_odd, only_odd, bdr_unit]
            .iter()
            .map(line)
            .collect();
        let (_, quotes) = parse_cotahist(&file(&lines), Some(date!(2026 - 11 - 27))).unwrap();
        let by = |s: &str| quotes.iter().find(|q| q.symbol == s).cloned();
        let fict = by("FICU11").expect("a unit UNT entra no universo");
        assert_eq!(fict.kind, Kind::Unit);
        assert_eq!(fict.isin, "BRFICUUNT006");
        assert_eq!(fict.close, Some(dec!(52.10)));
        assert_eq!(fict.traded_value, dec!(900000) + dec!(521));
        assert_eq!(fict.trades, 307);
        let only = by("FICV11").expect("o fracionário sozinho entra sem preço");
        assert_eq!((only.kind, only.close), (Kind::Unit, None));
        assert_eq!(by("FICP11"), None, "a unit de BDR fica fora");
        assert_eq!(quotes.len(), 2);
    }

    #[test]
    fn a_file_of_another_day_or_without_header_is_refused() {
        assert_eq!(
            parse_cotahist(&file(&[]), Some(date!(2026 - 11 - 26))),
            Err(CotahistError::WrongDate {
                expected: date!(2026 - 11 - 26),
                found: date!(2026 - 11 - 27)
            })
        );
        assert_eq!(
            parse_cotahist(b"<html>manutencao</html>", None),
            Err(CotahistError::MissingHeader)
        );
        let mut broken = file(&[]);
        broken.extend_from_slice(b"01short\r\n");
        assert!(matches!(
            parse_cotahist(&broken, None),
            Err(CotahistError::BadLine(_))
        ));
    }

    /// O cabeçalho traz a data da geração do arquivo, que a B3 às vezes faz
    /// depois da meia-noite: o pregão é o dos registros.
    #[test]
    fn a_file_generated_after_midnight_is_the_session_of_its_records() {
        let stock = line_of("20251128", &paper("02", "FICT3", "BRFICTACNOR1"));
        let text = file_generated("20251129", &[stock]);
        let (date, quotes) = parse_cotahist(&text, Some(date!(2025 - 11 - 28))).unwrap();
        assert_eq!(date, date!(2025 - 11 - 28));
        assert_eq!(quotes.len(), 1);
        // Sem a data esperada, a devolvida também é a do pregão.
        let (date, _) = parse_cotahist(&text, None).unwrap();
        assert_eq!(date, date!(2025 - 11 - 28));
    }

    /// Registro de outro pregão que o esperado, ou dois pregões no mesmo
    /// arquivo: recusado, mesmo com o cabeçalho na data esperada.
    #[test]
    fn records_of_another_session_are_refused() {
        let stock = paper("02", "FICT3", "BRFICTACNOR1");
        let other = paper("12", "FAKE11", "BRFAKECTF007");
        assert_eq!(
            parse_cotahist(
                &file_generated("20261126", &[line(&stock)]),
                Some(date!(2026 - 11 - 26))
            ),
            Err(CotahistError::WrongDate {
                expected: date!(2026 - 11 - 26),
                found: date!(2026 - 11 - 27)
            })
        );
        assert_eq!(
            parse_cotahist(&file(&[line(&stock), line_of("20261126", &other)]), None),
            Err(CotahistError::WrongDate {
                expected: date!(2026 - 11 - 27),
                found: date!(2026 - 11 - 26)
            })
        );
        let mut unreadable = line(&stock);
        unreadable.replace_range(2..10, "2026XX27");
        assert_eq!(
            parse_cotahist(&file(&[unreadable]), None),
            Err(CotahistError::BadLine(2))
        );
    }

    #[test]
    fn file_names_and_kinds() {
        assert_eq!(
            session_file(date!(2026 - 03 - 02)),
            "COTAHIST_D02032026.ZIP"
        );
        for kind in [Kind::Stock, Kind::Unit, Kind::Fund] {
            assert_eq!(Kind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(Kind::parse("etf"), None);
        assert_eq!(classify("08", "010", "BRFICTACNOR1"), Some(Kind::Stock));
        assert_eq!(classify("12", "010", "BRFICTACNOR1"), None);
        assert_eq!(classify("02", "010", "USFICTACNOR1"), None);
        // Unit pela classe do ISIN: CDA ou UNT, no lote padrão e nos regimes
        // especiais; a de BDR (BDI 35) e a de outro mercado, fora.
        assert_eq!(classify("02", "010", "BRFICTCDAM10"), Some(Kind::Unit));
        assert_eq!(classify("02", "010", "BRFICTUNT006"), Some(Kind::Unit));
        assert_eq!(classify("06", "010", "BRFICTUNT006"), Some(Kind::Unit));
        assert_eq!(classify("35", "010", "BRFICPUNT007"), None);
        assert_eq!(classify("02", "070", "BRFICTUNT006"), None);
        assert_eq!(classify("12", "010", "BRFICTUNT006"), None);
        assert_eq!(share_kind("BRFICTUNT006"), Some(Kind::Unit));
        assert_eq!(share_kind("BRFICTBDR004"), None);
        // A unit UNT entrou na versão 2 do universo; o resto já estava na 1.
        assert_eq!(universe_version_of("BRFICTUNT006"), 2);
        assert_eq!(universe_version_of("BRFICTCDAM10"), 1);
        assert_eq!(universe_version_of("BRFAKECTF007"), 1);
        assert!(UNIVERSE_VERSION >= universe_version_of("BRFICTUNT006"));
        for indicator in Indicator::ALL {
            assert_eq!(Indicator::parse(indicator.column()), Some(indicator));
        }
        assert!(Indicator::Vacancy.applies_to(Universe::Funds));
        assert!(!Indicator::Vacancy.applies_to(Universe::Stocks));
        assert!(!Indicator::Roe.applies_to(Universe::Funds));
        assert_eq!(Universe::Stocks.kinds(), &["stock", "unit"]);
    }

    #[test]
    fn liquidity_dividends_and_change() {
        assert_eq!(average_liquidity(&[dec!(100), dec!(50)], 3), Some(dec!(50)));
        assert_eq!(average_liquidity(&[], 0), None);
        let today = date!(2026 - 11 - 30);
        let events = [
            (date!(2025 - 11 - 30), dec!(9)),
            (date!(2025 - 12 - 01), dec!(1)),
            (date!(2026 - 11 - 30), dec!(2)),
            (date!(2026 - 12 - 15), dec!(5)),
        ];
        assert_eq!(dividends_12m(&events, &[], today), dec!(3));
        assert_eq!(change(dec!(11), Some(dec!(10))), Some(dec!(0.1)));
        assert_eq!(change(dec!(11), Some(dec!(0))), None);
        assert_eq!(change(dec!(11), None), None);
    }

    /// Conferência C-5: o FII que negocia R$ 1,3 milhão em 19 dos 30 últimos
    /// pregões do mercado tem a liquidez do rastreador (823.333,33), não a
    /// média das linhas que tem (1.300.000,00).
    #[test]
    fn the_liquidity_counts_the_market_sessions_with_zero_when_it_did_not_trade() {
        let day = |i: i64| date!(2026 - 11 - 30) - Duration::days(i);
        let sessions: Vec<Date> = (0..30).map(day).collect();
        // 19 dos 30 pregões, e mais 11 dias com negócio fora da janela.
        let traded: Vec<(Date, Decimal)> = (0..19)
            .chain(30..41)
            .map(|i| (day(i), dec!(1300000)))
            .collect();
        assert_eq!(
            liquidity_over_sessions(&traded, &sessions),
            Some(dec!(823333.33))
        );
        assert_eq!(liquidity_over_sessions(&[], &sessions), None);
        assert_eq!(liquidity_over_sessions(&traded, &[]), None);
    }

    fn stock_event(label: &str, record_date: Date, factor: Decimal) -> StockAnnouncement {
        StockAnnouncement {
            issuer: "FICT".into(),
            isin: "BRFICTCTF000".into(),
            label: label.into(),
            record_date,
            factor,
            approved_on: None,
        }
    }

    /// Um provento por mês, no dia 10, de dez/2025 a nov/2026.
    fn monthly(rate: impl Fn(u8) -> Decimal) -> Vec<(Date, Decimal)> {
        (0..12u8)
            .map(|i| {
                let (year, month) = if i == 0 { (2025, 12) } else { (2026, i) };
                let day = Date::from_calendar_date(year, time::Month::try_from(month).unwrap(), 10)
                    .unwrap();
                (day, rate(i))
            })
            .collect()
    }

    /// Proposta § 2.3, D2: o fundo a R$ 100 paga R$ 1,00 por mês e desdobra
    /// 1:10 depois do sexto mês (cota a R$ 10, R$ 0,10 por mês). A soma crua
    /// dá 6,60 (DY de 66%); na cota de hoje, 1,20 (12%).
    #[test]
    fn universe_yield_survives_a_split() {
        let events = monthly(|i| if i < 6 { dec!(1.00) } else { dec!(0.10) });
        // 1:10 é "DESDOBRAMENTO" de 900% na B3: cada cota vira dez.
        let split = [stock_event(
            "DESDOBRAMENTO",
            date!(2026 - 05 - 20),
            dec!(900),
        )];
        let today = date!(2026 - 11 - 30);
        assert_eq!(dividends_12m(&events, &[], today), dec!(6.60));
        assert_eq!(dividends_12m(&events, &split, today), dec!(1.20));
        let mut fund = input(Kind::Fund, None, Some(&events));
        fund.stock_events = &split;
        let row = screen_row(&fund);
        assert_eq!(row.dividends_12m, Some(dec!(1.20)));
        assert_eq!(row.value(Indicator::DividendYield), Some(dec!(0.12)));
        // Desdobramento anunciado que ainda não ficou ex: a cota de hoje ainda
        // é a velha, nada muda.
        let ahead = [stock_event(
            "DESDOBRAMENTO",
            date!(2026 - 12 - 15),
            dec!(900),
        )];
        assert_eq!(dividends_12m(&events, &ahead, today), dec!(6.60));
    }

    #[test]
    fn bonus_and_reverse_split_are_discounted_too() {
        let today = date!(2026 - 11 - 30);
        // Bonificação de 10%: R$ 1,10 por cota velha é R$ 1,00 por cota de hoje.
        let events = [(date!(2026 - 03 - 10), dec!(1.10))];
        let bonus = [stock_event("BONIFICACAO", date!(2026 - 04 - 01), dec!(10))];
        assert_eq!(dividends_12m(&events, &bonus, today), dec!(1));
        // Grupamento de 10 para 1 (multiplicador 0,1): R$ 0,10 por cota velha
        // é R$ 1,00 por cota de hoje; o provento depois do grupamento fica.
        let events = [
            (date!(2026 - 03 - 10), dec!(0.10)),
            (date!(2026 - 09 - 10), dec!(1.00)),
        ];
        let reverse = [stock_event("GRUPAMENTO", date!(2026 - 06 - 01), dec!(0.1))];
        assert_eq!(dividends_12m(&events, &reverse, today), dec!(2));
        // Outro rótulo (resgate, por exemplo) não mexe na cota.
        let other = [stock_event("RESGATE", date!(2026 - 06 - 01), dec!(0.1))];
        assert_eq!(dividends_12m(&events, &other, today), dec!(1.10));
    }

    fn figure(value: Decimal) -> Figure {
        Figure::known(value)
    }

    fn period() -> PeriodFigures {
        let gap = Figure::missing(Gap::NotReported);
        PeriodFigures {
            period_start: date!(2025 - 10 - 01),
            period_end: date!(2026 - 09 - 30),
            template: Template::Commercial,
            sources: Vec::new(),
            revenue: figure(dec!(1000)),
            net_income: figure(dec!(100)),
            equity: figure(dec!(500)),
            equity_controlling: figure(dec!(500)),
            gross_debt: gap,
            cash: gap,
            net_debt: gap,
            ebit: gap,
            depreciation_amortization: gap,
            ebitda: gap,
            operating_cash_flow: gap,
            roe: figure(dec!(0.2)),
            net_margin: figure(dec!(0.1)),
            ebitda_margin: Figure::missing(Gap::Holding),
            net_debt_to_ebitda: Figure::missing(Gap::Holding),
            net_debt_to_equity: figure(dec!(0.5)),
        }
    }

    fn company(eps: Figure) -> AssetFundamentals {
        let count = YearCount {
            positive: 0,
            known: 0,
            window: 5,
            gap: Some(Gap::NoFiling),
        };
        AssetFundamentals::Company(Box::new(CompanyMetrics {
            cvm_code: 99901,
            name: "CIA FICTICIA SA".into(),
            template: Template::Commercial,
            holding: false,
            judicial_recovery: Some(false),
            issuer_status: None,
            registration_status: None,
            years: Vec::new(),
            trailing: Some(period()),
            profitable_years: count,
            positive_operating_cash_years: count,
            revenue_cagr: figure(dec!(0.05)),
            earnings_cagr: Figure::missing(Gap::InsufficientHistory),
            latest_filing: None,
            shares: Some(dec!(1000)),
            earnings_per_share: eps,
            book_value_per_share: figure(dec!(20)),
            synced_at: None,
        }))
    }

    fn input<'a>(
        kind: Kind,
        fundamentals: Option<&'a AssetFundamentals>,
        dividends: Option<&'a [(Date, Decimal)]>,
    ) -> ScreenInput<'a> {
        ScreenInput {
            symbol: "FICT3",
            kind,
            isin: "BRFICTACNOR1",
            short_name: "FICTICIA",
            price: dec!(10),
            price_date: date!(2026 - 11 - 27),
            previous_close: Some(dec!(9.5)),
            liquidity: Some(dec!(1000000)),
            sessions: 30,
            trading_name: Some("FICTICIA SA"),
            fundamentals,
            classification: Classification {
                sector: Some("Bens Industriais".into()),
                subsector: None,
                segment: Some("Motores".into()),
            },
            dividends,
            stock_events: &[],
            total_shares: None,
            today: date!(2026 - 11 - 30),
        }
    }

    #[test]
    fn a_company_row_has_each_indicator_or_its_reason() {
        let fundamentals = company(figure(dec!(2)));
        let events = [(date!(2026 - 06 - 01), dec!(0.6))];
        let row = screen_row(&input(Kind::Stock, Some(&fundamentals), Some(&events)));
        assert_eq!(row.name, "FICTICIA SA");
        assert_eq!(row.issuer, "FICT");
        assert_eq!(row.value(Indicator::PriceToEarnings), Some(dec!(5)));
        assert_eq!(row.value(Indicator::PriceToBook), Some(dec!(0.5)));
        assert_eq!(row.value(Indicator::DividendYield), Some(dec!(0.06)));
        assert_eq!(row.value(Indicator::Roe), Some(dec!(0.2)));
        assert_eq!(row.value(Indicator::MarketCap), Some(dec!(10000)));
        assert_eq!(row.gaps[&Indicator::EbitdaMargin], "holding");
        assert_eq!(row.gaps[&Indicator::EarningsCagr], "insufficient_history");
        assert_eq!(row.judicial_recovery, Some(false));

        // Prejuízo: P/L sem número.
        let loss = company(figure(dec!(-1)));
        let row = screen_row(&input(Kind::Stock, Some(&loss), None));
        assert_eq!(row.gaps[&Indicator::PriceToEarnings], "non_positive_base");
        assert_eq!(row.gaps[&Indicator::DividendYield], "no_dividend_data");

        // Unit: nem P/L, nem P/VP, nem valor de mercado pelo preço dela.
        let row = screen_row(&input(Kind::Unit, Some(&fundamentals), Some(&events)));
        assert_eq!(row.gaps[&Indicator::PriceToEarnings], "unit");
        assert_eq!(row.gaps[&Indicator::PriceToBook], "unit");
        assert_eq!(row.gaps[&Indicator::MarketCap], "unit");
        assert_eq!(row.value(Indicator::DividendYield), Some(dec!(0.06)));
    }

    #[test]
    fn without_fundamentals_the_reason_is_written() {
        let row = screen_row(&input(Kind::Stock, None, Some(&[])));
        assert_eq!(row.gaps[&Indicator::Roe], "pending");
        assert_eq!(row.gaps[&Indicator::PriceToEarnings], "pending");
        // Sem provento nos 12 meses que a B3 lista: 0%, número de verdade.
        assert_eq!(row.value(Indicator::DividendYield), Some(dec!(0)));
        let unsupported = AssetFundamentals::Unsupported(Unsupported::NoCvmCode);
        let row = screen_row(&input(Kind::Stock, Some(&unsupported), None));
        assert_eq!(row.gaps[&Indicator::PriceToBook], "no_cvm_code");
        assert_eq!(row.gaps[&Indicator::MarketCap], "no_shares");
    }

    fn fund(nav: Figure) -> AssetFundamentals {
        AssetFundamentals::Fund(Box::new(FundMetrics {
            cnpj: "00.000.000/0001-91".into(),
            issuer: "FAKE".into(),
            name: "FII FICTICIO".into(),
            reference_date: date!(2026 - 10 - 31),
            net_assets: figure(dec!(1000000.123)),
            shares: figure(dec!(10000)),
            nav_per_share: nav,
            price: None,
            price_to_book: Figure::missing(Gap::NoQuote),
            vacancy: Figure::missing(Gap::NoRentalProperty),
            debts: Default::default(),
            vacancy_reference_date: None,
            vacancy_skipped: None,
            total_assets: figure(dec!(1100000)),
            cash_share: figure(dec!(0.05)),
            synced_at: None,
        }))
    }

    #[test]
    fn a_fund_row_uses_the_value_per_share_and_the_b3_dividends() {
        let fundamentals = fund(figure(dec!(12.5)));
        let events = [
            (date!(2026 - 10 - 31), dec!(0.1)),
            (date!(2026 - 09 - 30), dec!(0.1)),
        ];
        let mut base = input(Kind::Fund, Some(&fundamentals), Some(&events));
        base.trading_name = None;
        let row = screen_row(&base);
        assert_eq!(row.name, "FICTICIA");
        assert_eq!(row.value(Indicator::PriceToBook), Some(dec!(0.8)));
        assert_eq!(row.value(Indicator::DividendYield), Some(dec!(0.02)));
        assert_eq!(row.value(Indicator::NetAssets), Some(dec!(1000000.12)));
        assert_eq!(row.gaps[&Indicator::Vacancy], "no_rental_property");
        assert!(!row.gaps.contains_key(&Indicator::Roe));
        let missing = screen_row(&input(Kind::Fund, None, None));
        assert_eq!(missing.gaps[&Indicator::PriceToBook], "pending");
        let negative = fund(Figure::missing(Gap::NonPositiveBase));
        let row = screen_row(&input(Kind::Fund, Some(&negative), None));
        assert_eq!(row.gaps[&Indicator::PriceToBook], "non_positive_base");
    }

    #[test]
    fn the_live_price_redoes_only_what_depends_on_it() {
        let fundamentals = company(figure(dec!(2)));
        let events = [(date!(2026 - 06 - 01), dec!(0.6))];
        let mut row = screen_row(&input(Kind::Stock, Some(&fundamentals), Some(&events)));
        reprice(&mut row, dec!(20));
        assert_eq!(row.value(Indicator::PriceToEarnings), Some(dec!(10)));
        assert_eq!(row.value(Indicator::DividendYield), Some(dec!(0.03)));
        assert_eq!(row.value(Indicator::Roe), Some(dec!(0.2)));
        assert_eq!(row.value(Indicator::Price), Some(dec!(20)));
    }

    fn criteria(universe: Universe) -> Criteria {
        Criteria {
            universe,
            ranges: BTreeMap::new(),
            include_missing: BTreeSet::new(),
            sectors: Vec::new(),
            segments: Vec::new(),
            exclude_judicial_recovery: false,
            sort: None,
            direction: Direction::Asc,
            adherence_min: None,
            coverage_min: None,
            period: None,
            benchmark: None,
            beat: Vec::new(),
            seals: BTreeSet::new(),
        }
    }

    #[test]
    fn criteria_are_the_persons_and_missing_data_passes_only_if_asked() {
        let fundamentals = company(figure(dec!(2)));
        let row = screen_row(&input(Kind::Stock, Some(&fundamentals), None));
        let mut c = criteria(Universe::Stocks);
        assert!(c.accepts(&row));
        c.ranges.insert(
            Indicator::PriceToEarnings,
            Range {
                min: Some(dec!(0)),
                max: Some(dec!(6)),
            },
        );
        assert!(c.accepts(&row));
        c.ranges.insert(
            Indicator::DividendYield,
            Range {
                min: Some(dec!(0.05)),
                max: None,
            },
        );
        // Sem dado de provento: fora, a menos que a pessoa queira.
        assert!(!c.accepts(&row));
        c.include_missing.insert(Indicator::DividendYield);
        assert!(c.accepts(&row));
        c.sectors = vec!["Financeiro".into()];
        assert!(!c.accepts(&row));
        c.sectors = vec!["Bens Industriais".into()];
        assert!(c.accepts(&row));
        assert!(!criteria(Universe::Funds).accepts(&row));
        assert!(c.validate().is_ok());
    }

    #[test]
    fn invalid_criteria_are_refused() {
        let mut c = criteria(Universe::Funds);
        c.ranges.insert(Indicator::Roe, Range::default());
        assert_eq!(c.validate(), Err(CriteriaError::NotApplicable("roe")));
        let mut c = criteria(Universe::Stocks);
        c.ranges.insert(
            Indicator::Price,
            Range {
                min: Some(dec!(2)),
                max: Some(dec!(1)),
            },
        );
        assert_eq!(c.validate(), Err(CriteriaError::Inverted("price")));
        let mut c = criteria(Universe::Stocks);
        c.sort = Some(SortKey::Indicator(Indicator::Vacancy));
        assert!(c.validate().is_err());
        let mut c = criteria(Universe::Stocks);
        c.include_missing.insert(Indicator::NetAssets);
        assert!(c.validate().is_err());
        let mut c = criteria(Universe::Stocks);
        c.sectors = vec!["x".into(); MAX_LIST + 1];
        assert_eq!(c.validate(), Err(CriteriaError::TooMany));
        let mut c = criteria(Universe::Stocks);
        c.segments = vec!["x".repeat(200)];
        assert_eq!(c.validate(), Err(CriteriaError::TooLong));
    }

    #[test]
    fn the_period_return_is_in_both_tables_and_opens_from_the_largest() {
        for indicator in [
            Indicator::PriceReturn,
            Indicator::TotalReturn,
            Indicator::ExcessReturn,
        ] {
            assert!(indicator.is_period_return());
            assert!(indicator.applies_to(Universe::Stocks));
            assert!(indicator.applies_to(Universe::Funds));
            assert_eq!(
                SortKey::Indicator(indicator).first_direction(),
                Direction::Desc
            );
        }
        assert!(!Indicator::DividendYield.is_period_return());
        let c: Criteria = serde_json::from_value(serde_json::json!({
            "universe": "funds",
            "period": "ytd",
            "ranges": {"excess_return": {"min": 0}, "total_return": {"max": 0.5}},
            "include_missing": ["price_return"],
            "sort": "excess_return"
        }))
        .unwrap();
        assert_eq!(c.return_period(), ReturnPeriod::YearToDate);
        assert!(c.validate().is_ok());
        // Sem período, 12 meses; período desconhecido, recusado.
        assert_eq!(
            criteria(Universe::Stocks).return_period(),
            ReturnPeriod::TwelveMonths
        );
        assert!(serde_json::from_value::<Criteria>(
            serde_json::json!({"universe": "stocks", "period": "5y"})
        )
        .is_err());
    }

    #[test]
    fn the_benchmark_is_one_or_a_list_of_up_to_six_without_repeats() {
        let mut c = criteria(Universe::Stocks);
        assert_eq!(c.chosen_benchmarks(), Ok(Vec::new()));
        c.benchmark = Some("fict4".into());
        assert_eq!(
            c.chosen_benchmarks(),
            Ok(vec![Benchmark::Asset("FICT4".into())])
        );
        c.beat = vec!["IBOV".into()];
        assert_eq!(c.validate(), Err(CriteriaError::BenchmarkAndBeat));
        c.benchmark = None;
        c.beat = vec!["IBOV".into(), "cdi".into(), "FICT4".into()];
        assert_eq!(c.chosen_benchmarks().map(|b| b.len()), Ok(3));
        assert!(c.validate().is_ok());
        // A mesma referência por outro nome é repetição.
        c.beat = vec!["IBOV".into(), "Ibovespa".into()];
        assert_eq!(
            c.validate(),
            Err(CriteriaError::RepeatedBenchmark("IBOV".into()))
        );
        c.beat = ["IBOV", "IFIX", "SMLL", "IDIV", "IBXX", "CDI", "FICT4"]
            .map(String::from)
            .to_vec();
        assert_eq!(c.validate(), Err(CriteriaError::TooManyBenchmarks));
        c.beat.pop();
        assert!(c.validate().is_ok());
        c.beat = vec!["o melhor de todos os tempos, sem dúvida".into()];
        let refused = c.validate();
        assert_eq!(
            refused,
            Err(CriteriaError::UnknownBenchmark(
                "o melhor de todos os".into()
            ))
        );
        c.beat = Vec::new();
        c.benchmark = Some(String::new());
        assert!(matches!(
            c.validate(),
            Err(CriteriaError::UnknownBenchmark(_))
        ));
        // O filtro guardado de antes (sem os campos novos) continua valendo
        // e não ganha campo nenhum ao voltar para JSON.
        let old = serde_json::json!({"universe": "funds", "sort": "dividend_yield"});
        let read: Criteria = serde_json::from_value(old).unwrap();
        assert!(read.validate().is_ok());
        let back = serde_json::to_value(&read).unwrap();
        for field in ["period", "benchmark", "beat"] {
            assert!(back.get(field).is_none(), "{field}");
        }
    }

    /// Só a faixa no `excess_return` com mínimo ou máximo tira o benchmark do
    /// resultado; a faixa vazia e a de outro indicador, não.
    #[test]
    fn only_a_bound_on_the_excess_return_filters_by_it() {
        let read =
            |value: serde_json::Value| -> Criteria { serde_json::from_value(value).unwrap() };
        assert!(!read(serde_json::json!({ "universe": "stocks" })).filters_excess_return());
        assert!(!read(serde_json::json!({ "universe": "stocks",
            "ranges": { "excess_return": {}, "total_return": { "min": 0 } } }))
        .filters_excess_return());
        assert!(read(serde_json::json!({ "universe": "stocks",
            "ranges": { "excess_return": { "min": 0 } } }))
        .filters_excess_return());
        assert!(read(serde_json::json!({ "universe": "funds",
            "ranges": { "excess_return": { "max": -0.02 } } }))
        .filters_excess_return());
    }

    fn stored(total: Option<Decimal>, gaps: &[(Measure, ReturnGap)]) -> AssetReturn {
        let window = ReturnPeriod::YearToDate.window(date!(2026 - 11 - 30));
        AssetReturn {
            window,
            base_price_date: Some(date!(2025 - 12 - 30)),
            base_close: Some(dec!(10)),
            price_date: Some(date!(2026 - 11 - 30)),
            close: Some(dec!(11)),
            split_factor: Some(dec!(1)),
            dividends: total.map(|_| dec!(0.5)),
            dividend_items: None,
            price_return: Some(dec!(0.1)),
            total_return: total,
            gaps: gaps.iter().copied().collect(),
        }
    }

    #[test]
    fn the_period_return_cells_are_a_number_or_a_reason() {
        let fundamentals = company(figure(dec!(2)));
        let mut row = screen_row(&input(Kind::Stock, Some(&fundamentals), None));
        row.set_returns(Some(&stored(Some(dec!(0.15)), &[])), Some(dec!(0.12)));
        assert_eq!(row.value(Indicator::PriceReturn), Some(dec!(0.1)));
        assert_eq!(row.value(Indicator::TotalReturn), Some(dec!(0.15)));
        assert_eq!(row.value(Indicator::ExcessReturn), Some(dec!(0.03)));
        assert!(!row.gaps.contains_key(&Indicator::ExcessReturn));
        // Abaixo do benchmark: negativo, e a faixa da pessoa vale nele.
        row.set_returns(Some(&stored(Some(dec!(0.05)), &[])), Some(dec!(0.12)));
        assert_eq!(row.value(Indicator::ExcessReturn), Some(dec!(-0.07)));
        let mut c = criteria(Universe::Stocks);
        c.ranges.insert(
            Indicator::ExcessReturn,
            Range {
                min: Some(Decimal::ZERO),
                max: None,
            },
        );
        assert!(!c.accepts(&row));
        // Sem retorno total, o excesso leva o motivo dele.
        row.set_returns(
            Some(&stored(
                None,
                &[(Measure::TotalReturn, ReturnGap::NoDividendData)],
            )),
            Some(dec!(0.12)),
        );
        assert_eq!(row.value(Indicator::PriceReturn), Some(dec!(0.1)));
        assert_eq!(
            row.gaps[&Indicator::TotalReturn],
            ReturnGap::NoDividendData.as_str()
        );
        assert_eq!(
            row.gaps[&Indicator::ExcessReturn],
            ReturnGap::NoDividendData.as_str()
        );
        assert!(!c.accepts(&row));
        c.include_missing.insert(Indicator::ExcessReturn);
        assert!(c.accepts(&row));
        // O benchmark sem número no período.
        row.set_returns(Some(&stored(Some(dec!(0.15)), &[])), None);
        assert_eq!(row.gaps[&Indicator::ExcessReturn], BENCHMARK_UNAVAILABLE);
        // Ainda não calculado: os três pendentes.
        row.set_returns(None, Some(dec!(0.12)));
        for indicator in [
            Indicator::PriceReturn,
            Indicator::TotalReturn,
            Indicator::ExcessReturn,
        ] {
            assert_eq!(row.gaps[&indicator], "history_pending");
            assert_eq!(row.value(indicator), None);
        }
    }

    #[test]
    fn every_sort_key_round_trips_by_its_name() {
        let fields = [
            ("symbol", SortField::Symbol),
            ("name", SortField::Name),
            ("sector", SortField::Sector),
            ("segment", SortField::Segment),
            ("criteria", SortField::Criteria),
        ]
        .map(|(name, field)| (name, SortKey::Field(field)));
        let indicators = Indicator::ALL.map(|i| (i.column(), SortKey::Indicator(i)));
        for (name, key) in fields.into_iter().chain(indicators) {
            let json = serde_json::to_value(key).unwrap();
            assert_eq!(json, serde_json::json!(name), "{key:?}");
            let back: SortKey = serde_json::from_value(json).unwrap();
            assert_eq!(back, key);
        }
    }

    #[test]
    fn unknown_sort_and_direction_are_refused_with_the_shared_text() {
        let sort = serde_json::from_value::<Criteria>(
            serde_json::json!({"universe": "stocks", "sort": "nope"}),
        )
        .unwrap_err();
        assert_eq!(sort.to_string(), "Valor desconhecido em sort: nope.");
        let direction = serde_json::from_value::<Criteria>(
            serde_json::json!({"universe": "stocks", "sort": "roe", "direction": "sideways"}),
        )
        .unwrap_err();
        assert_eq!(
            direction.to_string(),
            "Valor desconhecido em direction: sideways."
        );
    }

    #[test]
    fn criteria_round_trip_through_json() {
        let json = serde_json::json!({
            "universe": "funds",
            "ranges": {"price_to_book": {"min": 0.8, "max": 1.0}, "liquidity": {"min": 100000}},
            "include_missing": ["vacancy"],
            "sectors": ["Tijolo"],
            "sort": "dividend_yield",
            "direction": "desc"
        });
        let c: Criteria = serde_json::from_value(json).unwrap();
        assert_eq!(c.sort, Some(SortKey::Indicator(Indicator::DividendYield)));
        assert_eq!(c.direction, Direction::Desc);
        assert_eq!(c.ranges[&Indicator::Liquidity].min, Some(dec!(100000)));
        let by_name: Criteria =
            serde_json::from_value(serde_json::json!({"universe": "stocks", "sort": "name"}))
                .unwrap();
        assert_eq!(by_name.sort.map(SortKey::column), Some("name"));
        assert!(c.validate().is_ok());
    }

    proptest! {
        /// Sem evento em ações, a soma é a de sempre; um desdobramento 1:k
        /// com data com antes de todos os proventos não muda nada (a cota
        /// deles já é a de depois).
        #[test]
        fn a_split_before_every_payment_changes_nothing(
            payments in proptest::collection::vec((0i64..360, 1i64..1_000_000), 0..24),
            k in 2i64..=20,
            before in 1i64..60,
        ) {
            let today = date!(2026 - 11 - 30);
            let events: Vec<(Date, Decimal)> = payments
                .iter()
                .map(|(back, cents)| (today - Duration::days(*back), Decimal::new(*cents, 4)))
                .collect();
            let plain: Decimal = events.iter().map(|(_, rate)| *rate).sum();
            prop_assert_eq!(dividends_12m(&events, &[], today), plain);
            let first = events.iter().map(|(d, _)| *d).min().unwrap_or(today);
            let split = [stock_event(
                "DESDOBRAMENTO",
                first - Duration::days(before),
                Decimal::from((k - 1) * 100),
            )];
            prop_assert_eq!(dividends_12m(&events, &split, today), plain);
        }

        #[test]
        fn liquidity_is_never_above_the_largest_day(days in proptest::collection::vec(0i64..1_000_000_000, 0..30), extra in 0usize..10) {
            let traded: Vec<Decimal> = days.iter().map(|d| Decimal::new(*d, 2)).collect();
            let sessions = traded.len() + extra;
            if let Some(avg) = average_liquidity(&traded, sessions) {
                let largest = traded.iter().copied().max().unwrap_or(Decimal::ZERO);
                prop_assert!(avg <= largest + dec!(0.01));
                prop_assert!(avg >= Decimal::ZERO);
            }
        }

        #[test]
        fn a_range_accepts_exactly_its_inside(value in -1000i64..1000, min in -1000i64..1000, width in 0i64..500) {
            let fundamentals = company(figure(Decimal::ONE));
            let mut row = screen_row(&input(Kind::Stock, Some(&fundamentals), None));
            row.values.insert(Indicator::Roe, Decimal::from(value));
            let mut c = criteria(Universe::Stocks);
            c.ranges.insert(Indicator::Roe, Range { min: Some(Decimal::from(min)), max: Some(Decimal::from(min + width)) });
            prop_assert_eq!(c.accepts(&row), value >= min && value <= min + width);
        }
    }
}
