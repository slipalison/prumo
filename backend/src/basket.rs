//! A cesta pelos seus critérios sobre o dado de verdade (proposta § 4.3,
//! `docs/estrategias.md`; a regra pura em `domain::strategy::basket`).
//!
//! Os candidatos de uma classe vêm de quatro origens (§ 4.3.4 e § 4.3.6):
//! os ativos da carteira naquela classe; o universo da B3 (ações e units,
//! FIIs: a tabela do rastreador); os ETFs da lista da B3 cuja classe sugerida
//! é aquela (`universe_answers::b3_etfs`); e os papéis da lista de estudo dos
//! EUA da pessoa naquela classe. Cada um é medido pela régua da pessoa
//! (`crate::criteria`), com o rendimento do cenário ao lado (a carteira:
//! `crate::strategy`; quem está fora: a renda por cota de `market_income`).
//! Tudo do banco: nada espera pela rede no caminho da requisição.

use std::collections::{BTreeSet, HashMap};

use rust_decimal::Decimal;
use time::{Date, Duration};
use uuid::Uuid;

use crate::criteria::{self, Measured};
use crate::domain::allocation::Holding;
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::auto_answers::{AutoRule, MAX_CLOSE_AGE_DAYS};
use crate::domain::ceiling::Ceiling;
use crate::domain::market::{Kind, ScreenRow, Universe};
use crate::domain::questionnaire::EtfType;
use crate::domain::strategy::basket::{
    b3_issuer, rule_positions, select, Basket, Candidate, CeilingCheck, Settings, Status,
};
use crate::domain::strategy::yields::ScenarioIncome;
use crate::domain::strategy::{payer, AssetYield, BasketMix, Book, ClassShare};
use crate::market::income::paper_kind;
use crate::sec::views::USD_BRL;
use crate::store::auto_answers::CachedAnswer;
use crate::store::etf::EtfMarket;
use crate::store::market_income::{IncomeMarket, PaperKind};
use crate::store::{Question, Store, StoreError};
use crate::strategy::Loaded;
use crate::study_list::{StudyStatus, UsReading};
use crate::universe_answers::{b3_etfs, OutsideEtf};

/// As classes em que o universo da B3 (a tabela do rastreador) tem papéis:
/// ações e units (empresas) e FIIs (imóveis). ETF da B3 e lista de estudo
/// dos EUA entram por [`class_basket`], pela classe de cada um.
pub fn universe_of(class: AssetClass) -> Option<Universe> {
    match class {
        AssetClass::BrStocks => Some(Universe::Stocks),
        AssetClass::BrReits => Some(Universe::Funds),
        _ => None,
    }
}

/// As classes que servem à cesta por padrão: as que têm régua (questionário
/// de empresas ou de imóveis). Todas pagam provento, então valem para renda e
/// para patrimônio. O ETF de renda fixa ou de cripto da B3 entra pela régua
/// de ETF, na classe dele, quando a pessoa a escolhe.
pub fn default_classes() -> Vec<AssetClass> {
    vec![
        AssetClass::BrStocks,
        AssetClass::BrReits,
        AssetClass::IntlStocks,
        AssetClass::UsReits,
    ]
}

/// Um candidato com o que a tabela mostra.
#[derive(Debug, Clone)]
pub struct Row {
    pub candidate: Candidate,
    pub asset_class: AssetClass,
    pub market: Market,
    pub name: String,
    /// O tipo (`None`: só na carteira, sem tipo conhecido).
    pub kind: Option<PaperKind>,
    pub measured: Option<Measured>,
    /// Em reais por cota.
    pub price: Option<Decimal>,
    pub price_date: Option<Date>,
    pub income: Option<ScenarioIncome>,
    /// O índice em `Loaded::book.holdings` (quem está na carteira).
    pub holding: Option<usize>,
    /// O estado da leitura da SEC de um papel dos EUA que ainda não tem
    /// régua (`None`: pronta, ou não é dos EUA).
    pub reading: Option<StudyStatus>,
}

impl Row {
    pub fn symbol(&self) -> &str {
        &self.candidate.symbol
    }

    /// `u ÷ preço` e `u12 ÷ preço`, em fração.
    pub fn yields(&self) -> AssetYield {
        match (&self.income, self.price) {
            (Some(income), Some(price)) => AssetYield::of(income, price),
            _ => AssetYield::default(),
        }
    }
}

/// A cesta de uma classe, com a régua inteira (todas as linhas, pelo
/// ticker).
#[derive(Debug, Clone)]
pub struct ClassBasket {
    pub asset_class: AssetClass,
    pub rows: Vec<Row>,
    pub basket: Basket,
}

impl ClassBasket {
    /// Os membros, na ordem da caminhada.
    pub fn members(&self) -> impl Iterator<Item = &Row> {
        self.basket.members.iter().map(|i| &self.rows[*i])
    }

    pub fn status(&self, index: usize) -> &Status {
        &self.basket.statuses[index]
    }

    /// A posição de cada linha (na ordem de `rows`) na ordem da regra
    /// ([`rule_positions`]): membros, elegíveis que sobraram, pulados, de fora.
    pub fn rule_positions(&self) -> Vec<usize> {
        let candidates: Vec<&Candidate> = self.rows.iter().map(|r| &r.candidate).collect();
        rule_positions(&candidates, &self.basket)
    }
}

/// O que a cesta lê do banco uma vez por pedido.
pub struct Inputs<'a> {
    /// A pessoa (a lista de estudo dela).
    pub user: Uuid,
    pub loaded: &'a Loaded,
    pub questions: &'a [Question],
    pub settings: Settings,
    pub income_objective: bool,
    pub today: Date,
}

fn segment_of(row: &ScreenRow) -> Option<String> {
    match row.kind {
        Kind::Fund => match (&row.sector, &row.segment) {
            (Some(t), Some(s)) => Some(format!("{t} · {s}")),
            (Some(t), None) => Some(t.clone()),
            (None, Some(s)) => Some(s.clone()),
            (None, None) => None,
        },
        Kind::Stock | Kind::Unit => row.subsector.clone().or_else(|| row.sector.clone()),
    }
}

/// O teto por tipo de ETF (amplo, setorial, renda fixa, cripto).
fn etf_segment(etf: &OutsideEtf) -> Option<String> {
    let label = match etf.suggested_type()? {
        EtfType::Broad => "ETF amplo",
        EtfType::Sector => "ETF setorial",
        EtfType::FixedIncome => "ETF de renda fixa",
        EtfType::Crypto => "ETF de cripto",
    };
    Some(label.to_owned())
}

/// O teto por setor de um papel dos EUA: o SIC de dois dígitos da empresa.
/// REIT e ETF não têm tipo pelo SIC: sem teto por segmento (dito na tela).
fn us_segment(reading: &UsReading, class: AssetClass) -> Option<String> {
    if class != AssetClass::IntlStocks || reading.kind == PaperKind::Etf {
        return None;
    }
    let sic = reading.sic.as_deref()?;
    sic.get(..2).map(|two| format!("SIC {two}"))
}

/// Um por emissor nos EUA: o CIK da SEC; sem ele, o próprio símbolo.
fn us_issuer(symbol: &str, reading: Option<&UsReading>) -> String {
    reading
        .and_then(|r| r.cik)
        .map_or_else(|| symbol.to_owned(), |cik| format!("cik:{cik}"))
}

fn ceiling_check(holding: &Holding) -> CeilingCheck {
    if holding.ceiling_unavailable().is_some() {
        CeilingCheck::Unavailable
    } else if holding.above_ceiling() {
        CeilingCheck::Above
    } else {
        CeilingCheck::Clear
    }
}

fn fresh(date: Date, today: Date) -> bool {
    today - date <= Duration::days(MAX_CLOSE_AGE_DAYS)
}

/// A renda por cota dos papéis de fora da carteira de um mercado
/// (`market_income`, refeita pelas rodadas com a mesma função da carteira).
/// Sem linha, o papel fica sem rendimento na conta e sem dado para dizer se
/// paga ([`payer`]): no objetivo de renda, sai da cesta (`no_income_data`).
pub async fn outside_incomes(
    store: &Store,
    market: IncomeMarket,
    symbols: &[String],
) -> Result<HashMap<String, ScenarioIncome>, StoreError> {
    if symbols.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(store
        .market_income(market, symbols)
        .await?
        .into_iter()
        .map(|(symbol, row)| (symbol, row.income))
        .collect())
}

/// O preço em reais dos papéis dos EUA (a cotação guardada vezes o câmbio do
/// dia) e o dia dela, e a renda por cota, guardada em dólar, pelo mesmo
/// câmbio (conferência C-9). Sem câmbio, nenhuma renda.
async fn us_prices(
    store: &Store,
    symbols: &[String],
) -> Result<
    (
        HashMap<String, (Decimal, Date)>,
        HashMap<String, ScenarioIncome>,
    ),
    StoreError,
> {
    if symbols.is_empty() {
        return Ok((HashMap::new(), HashMap::new()));
    }
    let mut wanted: Vec<String> = symbols
        .iter()
        .filter_map(|s| Market::Us.quote_symbol(s))
        .collect();
    wanted.push(USD_BRL.to_owned());
    let quotes = store.quotes(&wanted).await?;
    let fx = quotes
        .get(USD_BRL)
        .map(|q| q.price)
        .filter(|p| *p > Decimal::ZERO);
    let incomes = match fx {
        Some(rate) => outside_incomes(store, IncomeMarket::Us, symbols)
            .await?
            .into_iter()
            .map(|(symbol, income)| (symbol, income.converted(rate)))
            .collect(),
        None => HashMap::new(),
    };
    let prices = symbols
        .iter()
        .filter_map(|s| {
            let quote = quotes.get(&Market::Us.quote_symbol(s)?)?;
            let rate = if quote.currency == "BRL" {
                Decimal::ONE
            } else {
                fx?
            };
            let price = quote.price * rate;
            (price > Decimal::ZERO).then(|| (s.clone(), (price, quote.as_of().date())))
        })
        .collect();
    Ok((prices, incomes))
}

/// O que a cesta de uma classe lê do banco, das quatro origens.
struct ClassData {
    /// O universo da B3 da classe (e as linhas de quem está na carteira).
    rows: Vec<ScreenRow>,
    /// Os ETFs da lista da B3 (todos: os da classe entram como candidatos de
    /// fora; os da carteira dão o emissor e o tipo).
    etfs: HashMap<String, OutsideEtf>,
    etf_market: HashMap<String, EtfMarket>,
    /// A lista de estudo da pessoa nesta classe.
    study: Vec<String>,
    /// Tipo, leitura e cadastro dos papéis dos EUA (lista e carteira).
    us: HashMap<String, UsReading>,
    us_prices: HashMap<String, (Decimal, Date)>,
    cache: HashMap<(String, AutoRule), CachedAnswer>,
    b3_incomes: HashMap<String, ScenarioIncome>,
    us_incomes: HashMap<String, ScenarioIncome>,
}

/// As classes que podem ter ETF da B3 (a classe sugerida pelo cadastro).
fn etf_classes(class: AssetClass) -> bool {
    matches!(
        class,
        AssetClass::BrStocks
            | AssetClass::IntlStocks
            | AssetClass::FixedIncome
            | AssetClass::Crypto
    )
}

async fn class_data(
    store: &Store,
    inputs: &Inputs<'_>,
    class: AssetClass,
    held: &[(usize, String)],
) -> Result<ClassData, StoreError> {
    let held_symbols: Vec<String> = held.iter().map(|(_, s)| s.clone()).collect();
    let mut rows = match universe_of(class) {
        Some(universe) => store.market_screen_universe(universe).await?,
        None => Vec::new(),
    };
    // A linha do universo de quem está na carteira (liquidez, setor) mesmo
    // quando a classe do ativo não é a do universo.
    let missing: Vec<String> = held_symbols
        .iter()
        .filter(|s| !rows.iter().any(|r| &r.symbol == *s))
        .cloned()
        .collect();
    if !missing.is_empty() {
        rows.extend(store.market_screen_rows(&missing).await?.into_values());
    }
    let etfs: HashMap<String, OutsideEtf> = if etf_classes(class) {
        b3_etfs(store)
            .await?
            .into_iter()
            .map(|e| (e.paper.symbol.clone(), e))
            .collect()
    } else {
        HashMap::new()
    };
    let outside_etfs: Vec<String> = etfs
        .values()
        .filter(|e| e.in_class(class) && !held_symbols.contains(&e.paper.symbol))
        .map(|e| e.paper.symbol.clone())
        .collect();
    let etf_market = if outside_etfs.is_empty() {
        HashMap::new()
    } else {
        store.etf_market(&outside_etfs, inputs.today).await?
    };
    let study: Vec<String> = if matches!(class, AssetClass::IntlStocks | AssetClass::UsReits) {
        store
            .study_list(inputs.user)
            .await?
            .into_iter()
            .filter(|e| e.asset_class == class && !held_symbols.contains(&e.symbol))
            .map(|e| e.symbol)
            .collect()
    } else {
        Vec::new()
    };
    let held_us: Vec<String> = held
        .iter()
        .filter(|(i, _)| inputs.loaded.view.assets[*i].asset.market() == Market::Us)
        .map(|(_, s)| s.clone())
        .collect();
    let us_entries: Vec<(String, AssetClass)> = study
        .iter()
        .chain(&held_us)
        .map(|s| (s.clone(), class))
        .collect();
    let us = if us_entries.is_empty() {
        HashMap::new()
    } else {
        crate::study_list::readings(store, &us_entries).await?
    };
    let outside_b3: Vec<String> = rows
        .iter()
        .map(|r| r.symbol.clone())
        .filter(|s| !held_symbols.contains(s))
        .chain(outside_etfs.iter().cloned())
        .collect();
    let symbols: Vec<String> = rows
        .iter()
        .map(|r| r.symbol.clone())
        .chain(held_symbols.iter().cloned())
        .chain(outside_etfs.iter().cloned())
        .chain(study.iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let (us_prices, us_incomes) = us_prices(store, &study).await?;
    Ok(ClassData {
        cache: store.auto_answers_for(&symbols).await?,
        b3_incomes: outside_incomes(store, IncomeMarket::B3, &outside_b3).await?,
        us_incomes,
        us_prices,
        rows,
        etfs,
        etf_market,
        study,
        us,
    })
}

/// As linhas de quem está na carteira na classe.
fn held_rows(
    inputs: &Inputs<'_>,
    data: &ClassData,
    class: AssetClass,
    held: &[(usize, String)],
) -> Vec<Row> {
    let loaded = inputs.loaded;
    let by_symbol: HashMap<&str, &ScreenRow> =
        data.rows.iter().map(|r| (r.symbol.as_str(), r)).collect();
    held.iter()
        .map(|(i, symbol)| {
            let view = &loaded.view.assets[*i];
            let screen = by_symbol.get(symbol.as_str()).copied();
            let measured = criteria::measure_held(view, inputs.questions);
            let holding = &loaded.book.holdings[*i];
            let income = loaded.assets[*i].income.clone();
            let market = view.asset.market();
            let etf = (market == Market::B3)
                .then(|| data.etfs.get(symbol))
                .flatten();
            let us = (market == Market::Us)
                .then(|| data.us.get(symbol))
                .flatten();
            let (issuer, index, segment) = match (etf, market) {
                (Some(etf), _) => (
                    etf.diversification_key(),
                    etf.index.map(|x| x.code.to_owned()),
                    etf_segment(etf),
                ),
                (None, Market::B3) => (b3_issuer(symbol), None, screen.and_then(segment_of)),
                (None, _) => (
                    us_issuer(symbol, us),
                    None,
                    us.and_then(|r| us_segment(r, class)),
                ),
            };
            let kind = screen
                .map(|r| paper_kind(r.kind))
                .or(etf.map(|_| PaperKind::Etf))
                .or(us.map(|r| r.kind));
            Row {
                candidate: Candidate {
                    symbol: symbol.clone(),
                    in_portfolio: true,
                    score: measured.as_ref().map(|m| m.score).unwrap_or_default(),
                    full_score: measured.as_ref().and_then(|m| m.full_score),
                    ceiling: ceiling_check(holding),
                    has_price: view.unit_price.is_some_and(|p| p > Decimal::ZERO),
                    liquidity: screen.and_then(|r| r.liquidity),
                    judicial_recovery: screen.and_then(|r| r.judicial_recovery) == Some(true),
                    payer: payer(income.as_ref()),
                    issuer,
                    index,
                    segment,
                },
                asset_class: class,
                market,
                name: screen.map_or_else(|| view.asset.display_name.clone(), |r| r.name.clone()),
                kind,
                measured,
                price: view.unit_price,
                price_date: screen.map(|r| r.price_date),
                income,
                holding: Some(*i),
                reading: us.map(|r| r.status).filter(|s| *s != StudyStatus::Ready),
            }
        })
        .collect()
}

/// As linhas do universo da B3 (ações e units, FIIs) de fora da carteira.
fn universe_rows(
    inputs: &Inputs<'_>,
    data: &ClassData,
    class: AssetClass,
    held: &[String],
) -> Vec<Row> {
    let Some(universe) = universe_of(class) else {
        return Vec::new();
    };
    data.rows
        .iter()
        .filter(|r| !held.contains(&r.symbol) && r.kind.universe() == universe)
        .map(|screen| {
            let questionnaire = criteria::universe_questionnaire(screen.kind);
            let measured = criteria::measure_outside(
                inputs.questions,
                questionnaire,
                &screen.symbol,
                &data.cache,
            );
            let income = data.b3_incomes.get(&screen.symbol).cloned();
            Row {
                candidate: Candidate {
                    symbol: screen.symbol.clone(),
                    in_portfolio: false,
                    score: measured.score,
                    full_score: None,
                    ceiling: CeilingCheck::Clear,
                    has_price: screen.price > Decimal::ZERO
                        && fresh(screen.price_date, inputs.today),
                    liquidity: screen.liquidity,
                    judicial_recovery: screen.judicial_recovery == Some(true),
                    payer: payer(income.as_ref()),
                    issuer: b3_issuer(&screen.symbol),
                    index: None,
                    segment: segment_of(screen),
                },
                asset_class: class,
                market: Market::B3,
                name: screen.name.clone(),
                kind: Some(paper_kind(screen.kind)),
                measured: Some(measured),
                price: Some(screen.price).filter(|p| *p > Decimal::ZERO),
                price_date: Some(screen.price_date),
                income,
                holding: None,
                reading: None,
            }
        })
        .collect()
}

/// As linhas dos ETFs da B3 de fora da carteira cuja classe sugerida é esta.
fn etf_rows(inputs: &Inputs<'_>, data: &ClassData, class: AssetClass, held: &[String]) -> Vec<Row> {
    data.etfs
        .values()
        .filter(|e| e.in_class(class) && !held.contains(&e.paper.symbol))
        .map(|etf| {
            let symbol = &etf.paper.symbol;
            let measured = etf
                .questionnaire()
                .map(|q| criteria::measure_outside(inputs.questions, q, symbol, &data.cache));
            let market = data.etf_market.get(symbol);
            let close = market.and_then(|m| m.close);
            let income = data.b3_incomes.get(symbol).cloned();
            Row {
                candidate: Candidate {
                    symbol: symbol.clone(),
                    in_portfolio: false,
                    score: measured.as_ref().map(|m| m.score).unwrap_or_default(),
                    full_score: None,
                    ceiling: CeilingCheck::Clear,
                    has_price: close.is_some_and(|(day, price)| {
                        price > Decimal::ZERO && fresh(day, inputs.today)
                    }),
                    liquidity: market.and_then(|m| m.volume_30.value()),
                    judicial_recovery: false,
                    payer: payer(income.as_ref()),
                    issuer: etf.diversification_key(),
                    index: etf.index.map(|x| x.code.to_owned()),
                    segment: etf_segment(etf),
                },
                asset_class: class,
                market: Market::B3,
                name: etf.paper.name.clone(),
                kind: Some(PaperKind::Etf),
                measured,
                price: close.map(|(_, p)| p).filter(|p| *p > Decimal::ZERO),
                price_date: close.map(|(d, _)| d),
                income,
                holding: None,
                reading: None,
            }
        })
        .collect()
}

/// As linhas da lista de estudo dos EUA da pessoa nesta classe.
fn study_rows(inputs: &Inputs<'_>, data: &ClassData, class: AssetClass) -> Vec<Row> {
    data.study
        .iter()
        .map(|symbol| {
            let reading = data.us.get(symbol);
            let kind = reading.map_or(PaperKind::Stock, |r| r.kind);
            let name = reading
                .and_then(|r| r.name.clone())
                .unwrap_or_else(|| symbol.clone());
            let measured = crate::study_list::resolution(symbol, class, &name, kind)
                .questionnaire
                .map(|q| criteria::measure_outside(inputs.questions, q, symbol, &data.cache));
            let price = data.us_prices.get(symbol).copied();
            let income = data.us_incomes.get(symbol).cloned();
            Row {
                candidate: Candidate {
                    symbol: symbol.clone(),
                    in_portfolio: false,
                    score: measured.as_ref().map(|m| m.score).unwrap_or_default(),
                    full_score: None,
                    ceiling: CeilingCheck::Clear,
                    has_price: price.is_some_and(|(_, day)| fresh(day, inputs.today)),
                    liquidity: None,
                    judicial_recovery: false,
                    payer: payer(income.as_ref()),
                    issuer: us_issuer(symbol, reading),
                    index: None,
                    segment: reading.and_then(|r| us_segment(r, class)),
                },
                asset_class: class,
                market: Market::Us,
                name,
                kind: Some(kind),
                measured,
                price: price.map(|(p, _)| p),
                price_date: price.map(|(_, d)| d),
                income,
                holding: None,
                reading: reading
                    .map(|r| r.status)
                    .filter(|s| *s != StudyStatus::Ready),
            }
        })
        .collect()
}

/// A cesta de uma classe: os candidatos das quatro origens medidos e a
/// seleção.
pub async fn class_basket(
    store: &Store,
    inputs: &Inputs<'_>,
    class: AssetClass,
) -> Result<ClassBasket, StoreError> {
    let held: Vec<(usize, String)> = inputs
        .loaded
        .view
        .assets
        .iter()
        .enumerate()
        .filter(|(_, a)| a.asset.asset_class == class)
        .map(|(i, a)| (i, a.label().to_uppercase()))
        .collect();
    let held_symbols: Vec<String> = held.iter().map(|(_, s)| s.clone()).collect();
    let data = class_data(store, inputs, class, &held).await?;
    let mut rows = held_rows(inputs, &data, class, &held);
    rows.extend(universe_rows(inputs, &data, class, &held_symbols));
    rows.extend(etf_rows(inputs, &data, class, &held_symbols));
    rows.extend(study_rows(inputs, &data, class));
    rows.sort_by(|a, b| a.candidate.symbol.cmp(&b.candidate.symbol));
    rows.dedup_by(|a, b| a.candidate.symbol == b.candidate.symbol);
    let candidates: Vec<Candidate> = rows.iter().map(|r| r.candidate.clone()).collect();
    let basket = select(&candidates, &inputs.settings, inputs.income_objective);
    Ok(ClassBasket {
        asset_class: class,
        rows,
        basket,
    })
}

/// A cesta de cada classe pedida.
pub async fn baskets(
    store: &Store,
    inputs: &Inputs<'_>,
    classes: &[AssetClass],
) -> Result<Vec<ClassBasket>, StoreError> {
    let mut out = Vec::with_capacity(classes.len());
    for class in classes {
        out.push(class_basket(store, inputs, *class).await?);
    }
    Ok(out)
}

/// O `Book` da cesta: o da carteira com os membros de fora acrescentados
/// como ativos de valor zero, fora de toda estratégia do motor (`excluded`),
/// com o rendimento do cenário deles; e a estratégia com os membros.
pub fn scenario_book(
    book: &Book,
    baskets: &[ClassBasket],
    shares: &[ClassShare],
) -> (Book, BasketMix) {
    let mut extended = book.clone();
    let mut members = Vec::new();
    let mut symbols = Vec::new();
    for class in baskets {
        for row in class.members() {
            symbols.push(row.symbol().to_owned());
            if let Some(i) = row.holding {
                members.push(i);
                continue;
            }
            members.push(extended.holdings.len());
            extended.holdings.push(Holding {
                asset_id: Uuid::new_v4(),
                asset_class: row.asset_class,
                label: row.symbol().to_owned(),
                value: Decimal::ZERO,
                unit_price: row.price,
                unit: row.market.unit_kind(),
                score: None,
                ceiling: Ceiling::None,
                excluded: true,
            });
            extended.yields.push(row.yields());
        }
    }
    (
        extended,
        BasketMix {
            shares: shares.to_vec(),
            members,
            symbols,
        },
    )
}
