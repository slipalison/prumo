//! A cesta pelos seus critérios sobre o dado de verdade (proposta § 4.3,
//! `docs/estrategias.md`; a regra pura em `domain::strategy::basket`).
//!
//! Os candidatos de uma classe são os ativos da carteira naquela classe ∪ o
//! universo dela (ações e units, FIIs: a tabela do rastreador). Cada um é
//! medido pela régua da pessoa (`crate::criteria`), com o rendimento do
//! cenário ao lado (a carteira: `crate::strategy`; quem está fora: a renda
//! por cota do universo, `market_income`). Tudo do banco: nada espera pela
//! rede no caminho da requisição.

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
use crate::domain::strategy::basket::{
    b3_issuer, select, Basket, Candidate, CeilingCheck, IncomeCheck, Settings, Status,
};
use crate::domain::strategy::yields::ScenarioIncome;
use crate::domain::strategy::{AssetYield, BasketMix, Book, ClassShare};
use crate::store::auto_answers::CachedAnswer;
use crate::store::market_income::IncomeMarket;
use crate::store::{Question, Store, StoreError};
use crate::strategy::Loaded;

/// As classes em que a cesta mede alguém de fora da carteira hoje: ações e
/// units da B3 (empresas) e FIIs (imóveis). As outras classes medem só quem
/// está na carteira (o ETF da B3 e a lista de estudo dos EUA entram pelas
/// frentes F e G).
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
/// de ETF (frente F), escolhido pela pessoa.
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
    /// O tipo no universo (`None`: só na carteira, fora do universo).
    pub kind: Option<Kind>,
    pub measured: Option<Measured>,
    pub price: Option<Decimal>,
    pub price_date: Option<Date>,
    pub income: Option<ScenarioIncome>,
    /// O índice em `Loaded::book.holdings` (quem está na carteira).
    pub holding: Option<usize>,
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
}

/// O que a cesta lê do banco uma vez por pedido.
pub struct Inputs<'a> {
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

fn income_check(income: Option<&ScenarioIncome>) -> IncomeCheck {
    match income {
        Some(i) if i.has("stopped") || i.has("never_paid") => IncomeCheck::Stopped,
        Some(i) if i.has("insufficient_history") => IncomeCheck::InsufficientHistory,
        _ => IncomeCheck::Paying,
    }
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

/// A renda por cota dos papéis de fora da carteira (`market_income`, refeita
/// pela rodada do mercado com a mesma função da carteira). Sem linha, o papel
/// fica sem rendimento na conta (não sai da cesta).
async fn outside_incomes(
    store: &Store,
    symbols: &[String],
) -> Result<HashMap<String, ScenarioIncome>, StoreError> {
    if symbols.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(store
        .market_income(IncomeMarket::B3, symbols)
        .await?
        .into_iter()
        .map(|(symbol, row)| (symbol, row.income))
        .collect())
}

/// O universo e as respostas do cache que a cesta de uma classe lê.
struct ClassData {
    rows: Vec<ScreenRow>,
    cache: HashMap<(String, AutoRule), CachedAnswer>,
    incomes: HashMap<String, ScenarioIncome>,
}

async fn universe_data(
    store: &Store,
    class: AssetClass,
    held: &[String],
) -> Result<ClassData, StoreError> {
    let mut rows = match universe_of(class) {
        Some(universe) => store.market_screen_universe(universe).await?,
        None => Vec::new(),
    };
    // A linha do universo de quem está na carteira (liquidez, setor) mesmo
    // quando a classe do ativo não é a do universo.
    let missing: Vec<String> = held
        .iter()
        .filter(|s| !rows.iter().any(|r| &r.symbol == *s))
        .cloned()
        .collect();
    if !missing.is_empty() {
        rows.extend(store.market_screen_rows(&missing).await?.into_values());
    }
    let symbols: Vec<String> = rows
        .iter()
        .map(|r| r.symbol.clone())
        .chain(held.iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let outside: Vec<String> = symbols
        .iter()
        .filter(|s| !held.contains(s))
        .cloned()
        .collect();
    Ok(ClassData {
        cache: store.auto_answers_for(&symbols).await?,
        incomes: outside_incomes(store, &outside).await?,
        rows,
    })
}

/// A cesta de uma classe: os candidatos medidos e a seleção.
pub async fn class_basket(
    store: &Store,
    inputs: &Inputs<'_>,
    class: AssetClass,
) -> Result<ClassBasket, StoreError> {
    let loaded = inputs.loaded;
    let held: Vec<(usize, String)> = loaded
        .view
        .assets
        .iter()
        .enumerate()
        .filter(|(_, a)| a.asset.asset_class == class)
        .map(|(i, a)| (i, a.label().to_uppercase()))
        .collect();
    let held_symbols: Vec<String> = held.iter().map(|(_, s)| s.clone()).collect();
    let data = universe_data(store, class, &held_symbols).await?;
    let by_symbol: HashMap<&str, &ScreenRow> =
        data.rows.iter().map(|r| (r.symbol.as_str(), r)).collect();
    let mut rows: Vec<Row> = Vec::new();
    for (i, symbol) in &held {
        let view = &loaded.view.assets[*i];
        let screen = by_symbol.get(symbol.as_str()).copied();
        let measured = criteria::measure_held(view, inputs.questions);
        let holding = &loaded.book.holdings[*i];
        let income = loaded.assets[*i].income.clone();
        let market = view.asset.market();
        rows.push(Row {
            candidate: Candidate {
                symbol: symbol.clone(),
                in_portfolio: true,
                score: measured.as_ref().map(|m| m.score).unwrap_or_default(),
                full_score: measured.as_ref().and_then(|m| m.full_score),
                ceiling: ceiling_check(holding),
                has_price: view.unit_price.is_some_and(|p| p > Decimal::ZERO),
                liquidity: screen.and_then(|r| r.liquidity),
                judicial_recovery: screen.and_then(|r| r.judicial_recovery) == Some(true),
                income: income_check(income.as_ref()),
                issuer: if market == Market::B3 {
                    b3_issuer(symbol)
                } else {
                    symbol.clone()
                },
                segment: screen.and_then(segment_of),
            },
            asset_class: class,
            market,
            name: screen.map_or_else(|| view.asset.display_name.clone(), |r| r.name.clone()),
            kind: screen.map(|r| r.kind),
            measured,
            price: view.unit_price,
            price_date: screen.map(|r| r.price_date),
            income,
            holding: Some(*i),
        });
    }
    if universe_of(class).is_some() {
        for screen in &data.rows {
            if held_symbols.contains(&screen.symbol)
                || universe_of(class) != Some(screen.kind.universe())
            {
                continue;
            }
            let questionnaire = criteria::universe_questionnaire(screen.kind);
            let measured = criteria::measure_outside(
                inputs.questions,
                questionnaire,
                &screen.symbol,
                &data.cache,
            );
            let income = data.incomes.get(&screen.symbol).cloned();
            rows.push(Row {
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
                    income: income_check(income.as_ref()),
                    issuer: b3_issuer(&screen.symbol),
                    segment: segment_of(screen),
                },
                asset_class: class,
                market: Market::B3,
                name: screen.name.clone(),
                kind: Some(screen.kind),
                measured: Some(measured),
                price: Some(screen.price).filter(|p| *p > Decimal::ZERO),
                price_date: Some(screen.price_date),
                income,
                holding: None,
            });
        }
    }
    rows.sort_by(|a, b| a.candidate.symbol.cmp(&b.candidate.symbol));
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
