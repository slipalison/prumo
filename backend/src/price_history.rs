//! A leitura unificada do histórico (`PriceHistory`): de um identificador
//! (`PETR4`, `MSFT`, `BTC-USD`, `TD-PRE-20320101`, "Tesouro IPCA+ 2035",
//! `CDI`, `USDBRL`) ao ativo ([`Instrument`]) e dele à série guardada
//! ([`AssetData`]): o preço real do dia (ou os pontos, ou a taxa), os
//! desdobramentos, os proventos líquidos, o que está guardado e desde quando
//! o ajuste é confiável. Quem lê é o MCP (`get_price_history`, `simulate`);
//! as contas são do domínio (`domain::price_history`, `domain::simulation`).
//!
//! Cada fonte é um braço de [`load`]:
//!
//! - **B3** ([`b3`]): o histórico diário da B3 desde 1995 (COTAHIST,
//!   `b3_history::read`), com os ajustes e a cobertura dele; enquanto a carga
//!   não tem os anos pedidos, o que o Prumo guarda do Yahoo em
//!   `price_history` (`PETR4.SA`), com a cobertura real.
//! - **EUA e cripto**: a busca sob demanda do Yahoo
//!   (`history::on_demand`), que guarda tudo na primeira vez.
//! - **Tesouro Direto**: a carga do CSV do Tesouro Transparente
//!   (`treasury_history`), os dois preços e as duas taxas do dia.
//! - **Índices e dólar**: `index_history` e a PTAX (`tax_ptax_daily`).
//!
//! Nada aqui vai à rede, fora a busca sob demanda dos EUA e da cripto.

use rust_decimal::Decimal;
use time::Date;

use crate::answers::b3_symbol;
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::history_archive::{Coverage, TreasuryDay};
use crate::domain::income::withholding::{foreign_withholding_rate, Origin};
use crate::domain::price_history::Known;
use crate::domain::retro::Series;
use crate::domain::simulation::{Payment, Step};
use crate::domain::treasury::{matches_query, unique_names, Bond};
use crate::history::on_demand::{EnsureError, OnDemandHistory};
use crate::history::IndexCode;
use crate::store::answers::study_symbol_ok;
use crate::store::history_archive::{DailySource, DividendCoverage};
use crate::store::{Store, StoreError};

mod b3;

/// O tamanho do texto de fora (nome de empresa) numa resposta.
const NAME_MAX: usize = 120;

/// O que tem histórico no Prumo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Instrument {
    /// Ação, FII, ETF ou BDR da B3, pelo código (`PETR4`).
    B3(String),
    /// Ação, ETF ou REIT dos EUA (`MSFT`).
    Us(String),
    /// Cripto, pelo código (`BTC`), cotada em dólar.
    Crypto(String),
    /// Título do Tesouro Direto.
    Treasury(Bond),
    /// Índice de `index_history`.
    Index(IndexCode),
    /// O dólar em reais (PTAX de venda).
    UsdBrl,
}

/// O que a série mede.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesKind {
    /// Preço, numa moeda.
    Price,
    /// Pontos de um índice (Ibovespa, IFIX).
    Points,
    /// Taxa em % ao dia (CDI, Selic).
    DailyRate,
    /// Taxa em % no mês (IPCA).
    MonthlyRate,
}

impl Instrument {
    /// O mercado como a resposta diz.
    pub fn market_text(&self) -> &'static str {
        match self {
            Instrument::B3(_) => "b3",
            Instrument::Us(_) => "us",
            Instrument::Crypto(_) => "crypto",
            Instrument::Treasury(_) => "treasury",
            Instrument::Index(_) | Instrument::UsdBrl => "index",
        }
    }

    /// O símbolo como a resposta diz.
    pub fn symbol(&self) -> String {
        match self {
            Instrument::B3(s) | Instrument::Us(s) | Instrument::Crypto(s) => s.clone(),
            Instrument::Treasury(bond) => bond.symbol(),
            Instrument::Index(code) => code.as_str().to_ascii_uppercase(),
            Instrument::UsdBrl => "USDBRL".to_owned(),
        }
    }

    pub fn kind(&self) -> SeriesKind {
        match self {
            Instrument::Index(IndexCode::Cdi | IndexCode::Selic) => SeriesKind::DailyRate,
            Instrument::Index(IndexCode::Ipca) => SeriesKind::MonthlyRate,
            Instrument::Index(_) => SeriesKind::Points,
            Instrument::B3(_)
            | Instrument::Us(_)
            | Instrument::Crypto(_)
            | Instrument::Treasury(_)
            | Instrument::UsdBrl => SeriesKind::Price,
        }
    }

    /// O pedaço da compra quando `whole_units` vale (o do Prumo para o
    /// mercado: ação e cota inteiras, título em centésimos, cripto e índice em
    /// fração).
    pub fn step(&self) -> Step {
        match self {
            Instrument::B3(_) | Instrument::Us(_) => Step::Whole,
            Instrument::Treasury(_) => Step::Hundredth,
            Instrument::Crypto(_) | Instrument::Index(_) | Instrument::UsdBrl => Step::Fractional,
        }
    }

    /// Paga provento (o ajuste de retorno total muda alguma coisa).
    pub fn pays_dividends(&self) -> bool {
        matches!(self, Instrument::B3(_) | Instrument::Us(_))
    }

    /// Tem desdobramento (o ajuste por desdobramento se aplica).
    pub fn splits(&self) -> bool {
        matches!(
            self,
            Instrument::B3(_) | Instrument::Us(_) | Instrument::Crypto(_)
        )
    }
}

// ----------------------------------------------------------- identificar --

/// Um identificador lido, antes de ir ao banco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Instrument(Instrument),
    /// O nome legível de um título ("Tesouro IPCA+ 2035"), para achar entre
    /// os guardados.
    TreasuryName(String),
}

/// O índice de um nome: `CDI`, `SELIC`, `IPCA`, `IBOV`, `IFIX`, `SMLL`,
/// `IDIV`, `IBXX` e o dólar (`USDBRL`, `PTAX`, `DOLAR`).
pub fn index_alias(upper: &str) -> Option<Instrument> {
    let code = match upper {
        "CDI" => IndexCode::Cdi,
        "SELIC" => IndexCode::Selic,
        "IPCA" => IndexCode::Ipca,
        "IBOV" | "IBOVESPA" | "^BVSP" => IndexCode::Ibov,
        "IFIX" => IndexCode::Ifix,
        "SMLL" => IndexCode::Smll,
        "IDIV" => IndexCode::Idiv,
        "IBXX" | "IBRX100" | "IBRX 100" | "IBRX-100" => IndexCode::Ibxx,
        "USDBRL" | "USD/BRL" | "USDBRL=X" | "USD" | "DOLAR" | "DÓLAR" | "PTAX" => {
            return Some(Instrument::UsdBrl);
        }
        _ => return None,
    };
    Some(Instrument::Index(code))
}

/// Lê um identificador. Sem `market`, nesta ordem: o nome de um índice ou do
/// dólar, a chave de um título (`TD-…`) ou o nome dele ("Tesouro …"), a cripto
/// com o sufixo `-USD` (`BTC-USD`), o código no formato da B3 e o dos EUA. Com
/// `market` (`b3`, `us`, `crypto`, `treasury`, `index`), só nele.
pub fn parse(raw: &str, market: Option<&str>) -> Result<Parsed, String> {
    let text = raw.trim();
    let upper = text.to_uppercase();
    if upper.is_empty() || upper.chars().count() > 80 {
        return Err("Identificador vazio ou longo demais.".to_owned());
    }
    match market.map(|m| m.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") => Ok(guess(text, &upper)),
        Some("b3") => b3_symbol(&upper)
            .map(|s| Parsed::Instrument(Instrument::B3(s)))
            .ok_or_else(|| format!("{upper} não é um código da B3.")),
        Some("us") => us(&upper).ok_or_else(|| format!("{upper} não é um código dos EUA.")),
        Some("crypto") => {
            crypto(&upper).ok_or_else(|| format!("{upper} não é um código de cripto."))
        }
        Some("treasury") => Ok(treasury(text, &upper)),
        Some("index") => index_alias(&upper).map(Parsed::Instrument).ok_or_else(|| {
            format!(
                "{upper} não é um índice do Prumo: CDI, SELIC, IPCA, IBOV, IFIX, SMLL, IDIV, \
                     IBXX ou USDBRL."
            )
        }),
        Some(other) => Err(format!(
            "Mercado desconhecido: {other}. Use b3, us, crypto, treasury ou index."
        )),
    }
}

fn guess(text: &str, upper: &str) -> Parsed {
    if let Some(index) = index_alias(upper) {
        return Parsed::Instrument(index);
    }
    if upper.starts_with(crate::domain::treasury::SYMBOL_PREFIX) || upper.starts_with("TESOURO") {
        return treasury(text, upper);
    }
    if upper.ends_with("-USD") {
        if let Some(found) = crypto(upper) {
            return found;
        }
    }
    if let Some(symbol) = b3_symbol(upper) {
        return Parsed::Instrument(Instrument::B3(symbol));
    }
    us(upper).unwrap_or_else(|| Parsed::TreasuryName(text.to_owned()))
}

fn us(upper: &str) -> Option<Parsed> {
    study_symbol_ok(Market::Us, upper).then(|| Parsed::Instrument(Instrument::Us(upper.to_owned())))
}

fn crypto(upper: &str) -> Option<Parsed> {
    let base = upper.strip_suffix("-USD").unwrap_or(upper);
    let ok =
        !base.is_empty() && base.len() <= 12 && base.chars().all(|c| c.is_ascii_alphanumeric());
    ok.then(|| Parsed::Instrument(Instrument::Crypto(base.to_owned())))
}

fn treasury(text: &str, upper: &str) -> Parsed {
    match Bond::from_symbol(upper) {
        Some(bond) => Parsed::Instrument(Instrument::Treasury(bond)),
        None => Parsed::TreasuryName(text.to_owned()),
    }
}

/// Por que um identificador não vira ativo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    /// Formato ou mercado inválido.
    Invalid(String),
    /// Nenhum ativo com esse nome ou código.
    NotFound(String),
    /// Mais de um título com esse nome.
    Ambiguous(String),
}

/// O ativo de um identificador (os títulos pelo nome vêm dos guardados,
/// vencidos inclusive).
pub async fn resolve(
    store: &Store,
    raw: &str,
    market: Option<&str>,
) -> Result<Instrument, ResolveFailure> {
    match parse(raw, market).map_err(ResolveError::Invalid)? {
        Parsed::Instrument(found) => Ok(found),
        Parsed::TreasuryName(name) => {
            let bonds: Vec<Bond> = store
                .treasury_archive()
                .await?
                .into_iter()
                .filter_map(|(symbol, _)| Bond::from_symbol(&symbol))
                .collect();
            Ok(pick_bond(&bonds, &name)?)
        }
    }
}

/// O título pelo nome entre `bonds`: o nome exato (com ou sem a data do
/// vencimento, sem diferenciar maiúscula); sem exato, o único cujo nome tem
/// todas as palavras pedidas.
pub fn pick_bond(bonds: &[Bond], name: &str) -> Result<Instrument, ResolveError> {
    let names = unique_names(bonds);
    let wanted = name.trim().to_lowercase();
    let exact: Vec<&Bond> = bonds
        .iter()
        .zip(&names)
        .filter(|(b, n)| n.to_lowercase() == wanted || b.name_with_date().to_lowercase() == wanted)
        .map(|(b, _)| b)
        .collect();
    let found: Vec<&Bond> = if exact.is_empty() {
        bonds
            .iter()
            .zip(&names)
            .filter(|(_, n)| matches_query(name, n))
            .map(|(b, _)| b)
            .collect()
    } else {
        exact
    };
    match found.as_slice() {
        [one] => Ok(Instrument::Treasury(**one)),
        [] => Err(ResolveError::NotFound(format!(
            "Nenhum ativo, índice ou título do Tesouro se chama \"{}\". Use o código (PETR4, \
             MSFT, BTC-USD), a chave do título (TD-PRE-20320101) ou o índice (CDI, IPCA, IBOV).",
            name.trim()
        ))),
        several => {
            let list: Vec<String> = several
                .iter()
                .take(10)
                .map(|b| format!("{} ({})", b.name_with_date(), b.symbol()))
                .collect();
            Err(ResolveError::Ambiguous(format!(
                "Mais de um título do Tesouro casa com \"{}\": {}. Mande a chave (TD-…).",
                name.trim(),
                list.join("; ")
            )))
        }
    }
}

/// A falha de [`resolve`]: o identificador, ou o banco.
#[derive(Debug, thiserror::Error)]
pub enum ResolveFailure {
    #[error("{0:?}")]
    Resolve(ResolveError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<ResolveError> for ResolveFailure {
    fn from(error: ResolveError) -> Self {
        ResolveFailure::Resolve(error)
    }
}

// ----------------------------------------------------------------- ler --

/// A série de um ativo numa janela, com o que a simulação e as
/// estatísticas precisam.
#[derive(Debug, Clone, PartialEq)]
pub struct AssetData {
    pub instrument: Instrument,
    pub name: Option<String>,
    /// O papel da B3 no histórico desde 1995: o ISIN e o tipo.
    pub listing: Option<Listing>,
    /// A moeda do preço (`BRL`, `USD`); `None` em pontos e taxas.
    pub currency: Option<String>,
    /// De onde vem, em uma frase.
    pub source: String,
    /// Os valores da janela, em ordem: o fechamento real, o PU de venda do
    /// Tesouro, os pontos ou a taxa.
    pub points: Series,
    /// Os dias inteiros do título do Tesouro na janela (vazio fora dele).
    pub treasury: Vec<TreasuryDay>,
    /// Todos os desdobramentos e grupamentos conhecidos: a data em que o
    /// preço já está na base nova e o fator (cotas novas por cota velha).
    pub splits: Vec<(Date, Decimal)>,
    /// Os proventos da janela, por cota da data ex, bruto e líquido.
    pub payments: Vec<Payment>,
    /// Os ajustes que a própria fonte calcula (o histórico da B3); `None`:
    /// o Prumo ajusta pelos `splits` e `payments`.
    pub adjusted: Option<SourceAdjusted>,
    /// Fechamentos suspeitos (saltam e voltam): fora dos ajustados e da
    /// simulação.
    pub suspect: Vec<Date>,
    /// O que está guardado no total (não só na janela).
    pub coverage: Option<Coverage>,
    /// Desde quando os eventos são conhecidos.
    pub known: Known,
    /// Por que a série começa ou termina onde começa ou termina (troca de
    /// código, saída da bolsa), quando se sabe.
    pub boundary: Option<String>,
    /// O que a resposta precisa dizer sobre a fonte.
    pub notes: Vec<String>,
}

/// O papel no histórico da B3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub isin: String,
    /// `stock`, `unit`, `fii`, `fiagro`, `etf` ou `bdr`.
    pub kind: &'static str,
}

/// As séries ajustadas pela fonte, nas mesmas datas entre si (sem os
/// fechamentos suspeitos).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceAdjusted {
    /// Por desdobramento, grupamento e bonificação.
    pub splits: Series,
    /// Retorno total com os proventos brutos reinvestidos.
    pub total_return: Series,
}

impl AssetData {
    /// Uma série sem eventos, a completar.
    pub fn plain(instrument: Instrument, source: impl Into<String>) -> Self {
        Self {
            instrument,
            name: None,
            listing: None,
            currency: None,
            source: source.into(),
            points: Vec::new(),
            treasury: Vec::new(),
            splits: Vec::new(),
            payments: Vec::new(),
            adjusted: None,
            suspect: Vec::new(),
            coverage: None,
            known: Known::default(),
            boundary: None,
            notes: Vec::new(),
        }
    }

    /// Os preços para a simulação: sem os fechamentos suspeitos.
    pub fn trading_points(&self) -> Series {
        self.points
            .iter()
            .filter(|(d, _)| !self.suspect.contains(d))
            .copied()
            .collect()
    }
}

/// Por que a série não veio.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// Ninguém tem o ativo (a frase para a pessoa).
    #[error("{0}")]
    NotFound(String),
    /// A fonte não respondeu agora (a frase para a pessoa).
    #[error("{0}")]
    Unavailable(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<EnsureError> for LoadError {
    fn from(error: EnsureError) -> Self {
        match error {
            EnsureError::UnknownSymbol(_) | EnsureError::Unsupported(_) => {
                LoadError::NotFound(error.user_message())
            }
            EnsureError::Store(error) => LoadError::Store(error),
            EnsureError::TreasuryNotLoaded
            | EnsureError::Unavailable(_)
            | EnsureError::Timeout(_)
            | EnsureError::RateLimited(_) => LoadError::Unavailable(error.user_message()),
        }
    }
}

/// A série de `instrument` de `from` a `to`. Cada fonte é um braço.
pub async fn load(
    store: &Store,
    on_demand: &OnDemandHistory,
    instrument: &Instrument,
    from: Date,
    to: Date,
) -> Result<AssetData, LoadError> {
    match instrument {
        // O histórico da B3 desde 1995; enquanto a carga não tem os anos
        // pedidos, o provisório do Yahoo (`b3.rs`).
        Instrument::B3(symbol) => b3::load(store, symbol, from, to).await,
        Instrument::Us(symbol) => yahoo(store, on_demand, Market::Us, symbol, from, to).await,
        Instrument::Crypto(symbol) => {
            yahoo(store, on_demand, Market::Crypto, symbol, from, to).await
        }
        Instrument::Treasury(bond) => treasury_data(store, on_demand, bond, from, to).await,
        Instrument::Index(code) => index(store, *code, from, to).await,
        Instrument::UsdBrl => usd_brl(store, from, to).await,
    }
}

/// O dólar (PTAX de venda) de `from` a `to`, para converter.
pub async fn ptax(store: &Store, from: Date, to: Date) -> Result<Series, StoreError> {
    store.usd_brl(from, to).await
}

/// As taxas de um índice de `from` a `to` (o calendário da renda fixa).
pub async fn rates(
    store: &Store,
    code: IndexCode,
    from: Date,
    to: Date,
) -> Result<(Series, Option<Coverage>), StoreError> {
    let daily = store
        .daily_series(&DailySource::Index(code), from, to)
        .await?;
    Ok((daily.points, daily.coverage))
}

/// Os proventos da janela como pagamentos (data ex, sem data de pagamento:
/// nenhuma das fontes de hoje a dá), líquidos do IR retido na fonte pela
/// regra da Renda para a origem.
fn payments(points: &Series, origin: Origin) -> Vec<Payment> {
    let keep = Decimal::ONE - foreign_withholding_rate(origin);
    points
        .iter()
        .map(|(ex_date, gross)| Payment {
            ex_date: *ex_date,
            pay_date: None,
            gross: *gross,
            net: (gross * keep).round_dp(10),
        })
        .collect()
}

/// Desde quando os proventos são conhecidos, dada a cobertura.
fn dividends_since(coverage: DividendCoverage, first: Option<Date>) -> Option<Date> {
    match coverage {
        DividendCoverage::All => first,
        DividendCoverage::Since(since) => Some(since),
        DividendCoverage::Unknown => None,
    }
}

/// Os eventos de um símbolo da fonte (`price_history`): desdobramentos,
/// desde quando foram conferidos, proventos e desde quando são conhecidos.
async fn events(
    store: &Store,
    series: &str,
    from: Date,
    to: Date,
    coverage: Option<&Coverage>,
) -> Result<(Vec<(Date, Decimal)>, Series, Known), StoreError> {
    let splits = store
        .price_splits(&[series.to_owned()])
        .await?
        .remove(series)
        .unwrap_or_default();
    let splits_since = store.split_check(series).await?.map(|(from, _)| from);
    let dividends = store.simulation_dividends(series, from, to).await?;
    let dividend_coverage = store.simulation_dividend_coverage(series).await?;
    let known = Known {
        splits_since,
        dividends_since: dividends_since(dividend_coverage, coverage.map(|c| c.first)),
        dividends_until: None,
        uncertain: Vec::new(),
    };
    Ok((splits, dividends, known))
}

/// Um símbolo do que o Prumo guarda do Yahoo em `price_history`: a série,
/// os desdobramentos e os proventos líquidos pela origem.
async fn stored_symbol(
    store: &Store,
    instrument: Instrument,
    series: &str,
    origin: Origin,
    (from, to): (Date, Date),
) -> Result<AssetData, StoreError> {
    let daily = store
        .daily_series(&DailySource::Symbol(series.to_owned()), from, to)
        .await?;
    let (splits, dividends, known) =
        events(store, series, from, to, daily.coverage.as_ref()).await?;
    let mut data = AssetData::plain(
        instrument,
        format!("Yahoo ({series}): o fechamento real do dia, na moeda da bolsa"),
    );
    data.points = daily.points;
    data.splits = splits;
    data.payments = payments(&dividends, origin);
    data.coverage = daily.coverage;
    data.known = known;
    Ok(data)
}

/// EUA e cripto: a busca sob demanda e o que ela guardou.
async fn yahoo(
    store: &Store,
    on_demand: &OnDemandHistory,
    market: Market,
    symbol: &str,
    from: Date,
    to: Date,
) -> Result<AssetData, LoadError> {
    let found = on_demand.ensure_history(market, symbol, from).await?;
    let (instrument, class, note) = match market {
        Market::Crypto => (
            Instrument::Crypto(found.symbol.clone()),
            AssetClass::Crypto,
            "Cripto: negociada todo dia, cotada em dólar (o Yahoo não cota em reais).",
        ),
        _ => (
            Instrument::Us(found.symbol.clone()),
            AssetClass::IntlStocks,
            "Proventos dos EUA líquidos dos 30% retidos lá (a regra da Renda do Prumo).",
        ),
    };
    let mut data = stored_symbol(
        store,
        instrument,
        &found.series_symbol,
        Origin::of(class, market),
        (from, to),
    )
    .await?;
    data.currency = found.currency.clone();
    data.coverage = found.coverage.or(data.coverage);
    data.notes.push(note.to_owned());
    Ok(data)
}

/// O título do Tesouro: o que a carga do CSV guardou.
async fn treasury_data(
    store: &Store,
    on_demand: &OnDemandHistory,
    bond: &Bond,
    from: Date,
    to: Date,
) -> Result<AssetData, LoadError> {
    let found = on_demand
        .ensure_history(Market::Treasury, &bond.symbol(), from)
        .await?;
    let days = store.treasury_days(&bond.symbol(), from, to).await?;
    let mut data = AssetData::plain(
        Instrument::Treasury(*bond),
        "Tesouro Transparente: os preços e as taxas da manhã de cada dia",
    );
    data.name = Some(bond.name_with_date());
    data.currency = Some("BRL".to_owned());
    data.points = days
        .iter()
        .filter_map(|d| d.sell_price.map(|p| (d.date, p)))
        .collect();
    data.treasury = days;
    data.coverage = found.coverage;
    Ok(data)
}

/// Um índice de `index_history`.
async fn index(
    store: &Store,
    code: IndexCode,
    from: Date,
    to: Date,
) -> Result<AssetData, LoadError> {
    let daily = store
        .daily_series(&DailySource::Index(code), from, to)
        .await?;
    let source = match code {
        IndexCode::Cdi => "Banco Central, SGS 12: o CDI de cada dia útil, em % ao dia",
        IndexCode::Selic => "Banco Central, SGS 11: a Selic de cada dia útil, em % ao dia",
        IndexCode::Ipca => "Banco Central, SGS 433: o IPCA de cada mês, em %, datado no dia 1º",
        IndexCode::Ibov => "Yahoo (^BVSP): o fechamento do Ibovespa, em pontos",
        _ => "B3, estatísticas históricas: o fechamento do índice, em pontos",
    };
    let mut data = AssetData::plain(Instrument::Index(code), source);
    data.name = Some(code.label().to_owned());
    data.points = daily.points;
    data.coverage = daily.coverage;
    Ok(data)
}

/// O dólar em reais.
async fn usd_brl(store: &Store, from: Date, to: Date) -> Result<AssetData, LoadError> {
    let daily = store.daily_series(&DailySource::UsdBrl, from, to).await?;
    let mut data = AssetData::plain(
        Instrument::UsdBrl,
        "Banco Central: a PTAX de venda de cada dia útil",
    );
    data.name = Some("Dólar (PTAX de venda)".to_owned());
    data.currency = Some("BRL".to_owned());
    data.points = daily.points;
    data.coverage = daily.coverage;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn instrument(raw: &str, market: Option<&str>) -> Instrument {
        match parse(raw, market).unwrap() {
            Parsed::Instrument(i) => i,
            Parsed::TreasuryName(n) => panic!("nome de título: {n}"),
        }
    }

    #[test]
    fn identifiers_are_read_in_order() {
        assert_eq!(instrument("cdi", None), Instrument::Index(IndexCode::Cdi));
        assert_eq!(
            instrument("Ibovespa", None),
            Instrument::Index(IndexCode::Ibov)
        );
        assert_eq!(
            instrument("IBrX 100", None),
            Instrument::Index(IndexCode::Ibxx)
        );
        assert_eq!(instrument("dólar", None), Instrument::UsdBrl);
        assert_eq!(instrument(" petr4 ", None), Instrument::B3("PETR4".into()));
        assert_eq!(instrument("hglg11", None), Instrument::B3("HGLG11".into()));
        assert_eq!(instrument("msft", None), Instrument::Us("MSFT".into()));
        assert_eq!(
            instrument("btc-usd", None),
            Instrument::Crypto("BTC".into())
        );
        assert_eq!(
            instrument("BTC", Some("crypto")),
            Instrument::Crypto("BTC".into())
        );
        assert_eq!(instrument("BTC", None), Instrument::Us("BTC".into()));
        assert_eq!(
            instrument("PETR4", Some("us")),
            Instrument::Us("PETR4".into())
        );
        assert_eq!(
            instrument("cdi", Some("index")),
            Instrument::Index(IndexCode::Cdi)
        );
        let bond = Bond::from_symbol("TD-PRE-20320101").unwrap();
        assert_eq!(
            instrument("td-pre-20320101", None),
            Instrument::Treasury(bond)
        );
        assert_eq!(
            instrument("TD-PRE-20320101", Some("treasury")),
            Instrument::Treasury(bond)
        );
        assert_eq!(
            parse("Tesouro IPCA+ 2035", None),
            Ok(Parsed::TreasuryName("Tesouro IPCA+ 2035".into()))
        );
        assert_eq!(
            parse("IPCA 2035", Some("treasury")),
            Ok(Parsed::TreasuryName("IPCA 2035".into()))
        );
        assert!(parse("", None).is_err());
        assert!(parse("XMPL", Some("b3")).is_err());
        assert!(parse("1ABC", Some("us")).is_err());
        assert!(parse("BTC!", Some("crypto")).is_err());
        assert!(parse("PETR4", Some("index")).is_err());
        assert!(parse("PETR4", Some("lua")).is_err());
        // O que não é código de lugar nenhum vira busca de título pelo nome.
        assert_eq!(
            parse("ipca mais", None),
            Ok(Parsed::TreasuryName("ipca mais".into()))
        );
    }

    #[test]
    fn instruments_say_their_market_unit_and_kind() {
        let bond = Bond::from_symbol("TD-IPCA-20350515").unwrap();
        let cases = [
            (
                Instrument::B3("PETR4".into()),
                "b3",
                Step::Whole,
                SeriesKind::Price,
            ),
            (
                Instrument::Us("MSFT".into()),
                "us",
                Step::Whole,
                SeriesKind::Price,
            ),
            (
                Instrument::Crypto("BTC".into()),
                "crypto",
                Step::Fractional,
                SeriesKind::Price,
            ),
            (
                Instrument::Treasury(bond),
                "treasury",
                Step::Hundredth,
                SeriesKind::Price,
            ),
            (
                Instrument::Index(IndexCode::Cdi),
                "index",
                Step::Fractional,
                SeriesKind::DailyRate,
            ),
            (
                Instrument::Index(IndexCode::Ipca),
                "index",
                Step::Fractional,
                SeriesKind::MonthlyRate,
            ),
            (
                Instrument::Index(IndexCode::Ifix),
                "index",
                Step::Fractional,
                SeriesKind::Points,
            ),
            (
                Instrument::UsdBrl,
                "index",
                Step::Fractional,
                SeriesKind::Price,
            ),
        ];
        for (instrument, market, step, kind) in cases {
            assert_eq!(instrument.market_text(), market);
            assert_eq!(instrument.step(), step);
            assert_eq!(instrument.kind(), kind);
        }
        assert_eq!(Instrument::Treasury(bond).symbol(), "TD-IPCA-20350515");
        assert_eq!(Instrument::Index(IndexCode::Ifix).symbol(), "IFIX");
        assert_eq!(Instrument::UsdBrl.symbol(), "USDBRL");
        assert!(Instrument::B3("X".into()).pays_dividends());
        assert!(!Instrument::Crypto("X".into()).pays_dividends());
        assert!(Instrument::Crypto("X".into()).splits());
        assert!(!Instrument::Treasury(bond).splits());
    }

    #[test]
    fn a_bond_is_found_by_its_name() {
        let bonds = [
            Bond::from_symbol("TD-IPCA-20350515").unwrap(),
            Bond::from_symbol("TD-IPCAJS-20350515").unwrap(),
            Bond::from_symbol("TD-PRE-20080101").unwrap(),
        ];
        assert_eq!(
            pick_bond(&bonds, "tesouro ipca+ 2035"),
            Ok(Instrument::Treasury(bonds[0]))
        );
        assert_eq!(
            pick_bond(&bonds, "Prefixado 2008"),
            Ok(Instrument::Treasury(bonds[2]))
        );
        let several = pick_bond(&bonds, "IPCA 2035").unwrap_err();
        assert!(
            matches!(several, ResolveError::Ambiguous(ref m) if m.contains("TD-IPCAJS-20350515"))
        );
        assert!(matches!(
            pick_bond(&bonds, "Renda+ 2065"),
            Err(ResolveError::NotFound(_))
        ));
    }

    /// O líquido dos EUA perde os 30% retidos lá; o da B3 pelo Yahoo, nada.
    #[test]
    fn payments_are_net_of_the_withholding_of_their_origin() {
        let points = vec![(date!(2026 - 01 - 05), dec!(1))];
        let us = payments(&points, Origin::of(AssetClass::IntlStocks, Market::Us));
        assert_eq!((us[0].gross, us[0].net), (dec!(1), dec!(0.70)));
        assert_eq!(us[0].pay_date, None);
        let br = payments(&points, Origin::Brazil);
        assert_eq!(br[0].net, dec!(1));
        assert_eq!(
            dividends_since(DividendCoverage::All, Some(date!(1990 - 01 - 02))),
            Some(date!(1990 - 01 - 02))
        );
        assert_eq!(
            dividends_since(DividendCoverage::Since(date!(2016 - 12 - 14)), None),
            Some(date!(2016 - 12 - 14))
        );
        assert_eq!(dividends_since(DividendCoverage::Unknown, None), None);
    }

    #[test]
    fn source_errors_become_load_errors() {
        assert!(matches!(
            LoadError::from(EnsureError::UnknownSymbol("XPTO".into())),
            LoadError::NotFound(m) if m.contains("XPTO")
        ));
        assert!(matches!(
            LoadError::from(EnsureError::Timeout(20)),
            LoadError::Unavailable(_)
        ));
        assert!(matches!(
            LoadError::from(EnsureError::Store(StoreError::NotFound)),
            LoadError::Store(_)
        ));
    }
}
