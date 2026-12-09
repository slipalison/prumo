//! As estratégias de aporte sobre a carteira de verdade (`docs/estrategias.md`,
//! regra pura em `domain::strategy`): monta o [`Book`] com o rendimento do
//! cenário de cada ativo e o motor de sempre.
//!
//! **Fontes, só o banco** (nenhuma requisição espera pela rede, como a Renda):
//! para cada ativo que paga provento, os anúncios da B3 com rótulo
//! (`b3_income_sources`, a janela 0 de ações e FIIs da B3: o JCP se separa, a
//! amortização sai) e o histórico do Yahoo guardado (`dividend_cache`, as
//! janelas antigas e tudo de EUA, ETF e BDR). Sem o histórico guardado, a
//! marca `history_pending` e os 12 meses. O Treasury americano paga por
//! contrato (os cupons dos próximos 12 meses).

use std::collections::{BTreeSet, HashMap};

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::domain::allocation::{Holding, Limits};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::income::estimate::b3_window_start;
use crate::domain::income::estimate::B3_FRESH_FOR;
use crate::domain::portfolio::Scope;
use crate::domain::strategy::yields::{
    self, Announced, Payout, RecentSource, ScenarioIncome, TaxOrigin,
};
use crate::domain::strategy::{payer, AssetYield, Book, Payer};

use crate::income::payer_symbol;
use crate::quotes::fx_symbol;
use crate::service::{self, AssetView, PortfolioView};
use crate::store::{Store, StoreError};

/// O rendimento do cenário de um ativo da carteira, para a tela "De onde vem
/// o rendimento".
#[derive(Debug, Clone)]
pub struct AssetScenario {
    pub asset_id: Uuid,
    pub label: String,
    pub asset_class: AssetClass,
    pub quantity: Decimal,
    /// O preço de hoje em reais.
    pub price: Option<Decimal>,
    /// `None`: o ativo não paga provento por cota (renda fixa, cripto, Tesouro
    /// Direto) ou nenhuma fonte o tem.
    pub income: Option<ScenarioIncome>,
    pub yields: AssetYield,
}

/// A carteira pronta para as estratégias.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub view: PortfolioView,
    pub book: Book,
    /// Na ordem de `book.holdings`.
    pub assets: Vec<AssetScenario>,
    /// Ativos que pagam provento e ficaram sem nenhuma fonte.
    pub missing: Vec<String>,
    /// O dado mais velho que entrou na conta.
    pub updated_at: Option<OffsetDateTime>,
    pub today: Date,
}

impl Loaded {
    /// Se cada ativo paga proventos, na ordem de `book.holdings`
    /// (`domain::strategy::payer`).
    pub fn payers(&self) -> Vec<Payer> {
        self.assets
            .iter()
            .map(|a| payer(a.income.as_ref()))
            .collect()
    }

    /// O `Book` do objetivo de renda: quem não paga provento (sem cenário,
    /// parou, nunca pagou ou sem dado) fica fora do motor nos caminhos.
    pub fn income_book(&self) -> Book {
        self.book.paying_only(&self.payers())
    }

    /// A carteira das estratégias de um objetivo de renda: a mesma, com o
    /// [`Loaded::income_book`].
    #[must_use]
    pub fn for_income(&self) -> Loaded {
        Loaded {
            book: self.income_book(),
            ..self.clone()
        }
    }
}

/// Carrega a carteira do alcance e o rendimento do cenário de cada ativo. Em
/// "Todas" vale a soma das carteiras, sem limite de concentração (cada
/// carteira tem o seu).
pub async fn load(
    store: &Store,
    user: Uuid,
    scope: &Scope,
    now: OffsetDateTime,
) -> Result<Loaded, StoreError> {
    let today = crate::domain::income::today_in_brazil(now);
    let view = service::portfolio(store, user, scope).await?;
    let ceilings = crate::ceiling::resolve_ceilings(store, user, &view, today).await?;
    let limits = match scope.single() {
        Some(portfolio) => store.allocation_limits(portfolio).await?,
        None => Limits::default(),
    };
    let holdings: Vec<Holding> = view
        .assets
        .iter()
        .map(|a| a.holding(ceilings.get(&a.asset.id).copied().unwrap_or_default()))
        .collect();
    let refs: Vec<&AssetView> = view.assets.iter().collect();
    let (scenarios, missing, updated_at) = scenario_incomes(store, &refs, today, now).await;
    let mut income = [Decimal::ZERO; 12];
    let mut income_recent = [Decimal::ZERO; 12];
    let mut assets = Vec::with_capacity(view.assets.len());
    for a in &view.assets {
        let found = scenarios.get(&a.asset.id).cloned();
        let price = a.unit_price.filter(|p| *p > Decimal::ZERO);
        let ay = match (&found, price) {
            (Some(s), Some(p)) => AssetYield::of(s, p),
            _ => AssetYield::default(),
        };
        if let Some(s) = &found {
            for (slot, v) in income.iter_mut().zip(s.months) {
                *slot += a.asset.quantity * v;
            }
            for (slot, v) in income_recent.iter_mut().zip(s.months_12m) {
                *slot += a.asset.quantity * v;
            }
        }
        assets.push(AssetScenario {
            asset_id: a.asset.id,
            label: a.label(),
            asset_class: a.asset.asset_class,
            quantity: a.asset.quantity,
            price,
            income: found,
            yields: ay,
        });
    }
    let book = Book {
        holdings,
        yields: assets.iter().map(|a| a.yields).collect(),
        targets: view.targets,
        limits,
        income,
        income_recent,
    };
    Ok(Loaded {
        view,
        book,
        assets,
        missing,
        updated_at,
        today,
    })
}

/// As ações e FIIs da B3: a B3 é a fonte da janela 0 deles.
fn b3_sourced(market: Market, class: AssetClass) -> bool {
    market == Market::B3 && matches!(class, AssetClass::BrStocks | AssetClass::BrReits)
}

/// O rendimento do cenário de cada ativo que paga, os que ficaram sem fonte e
/// a data do dado mais velho.
async fn scenario_incomes(
    store: &Store,
    assets: &[&AssetView],
    today: Date,
    now: OffsetDateTime,
) -> (
    HashMap<Uuid, ScenarioIncome>,
    Vec<String>,
    Option<OffsetDateTime>,
) {
    let b3_candidates: Vec<(Uuid, AssetClass, String)> = assets
        .iter()
        .filter(|a| b3_sourced(a.asset.market(), a.asset.asset_class))
        .filter_map(|a| Some((a.asset.id, a.asset.asset_class, a.asset.symbol.clone()?)))
        .collect();
    let b3 = store
        .b3_income_sources(&b3_candidates, b3_window_start(today))
        .await
        .unwrap_or_else(|error| {
            tracing::error!(error = %error, "anuncios da B3 ilegiveis para as estrategias");
            HashMap::new()
        });
    let payers: Vec<(&AssetView, String)> = assets
        .iter()
        .filter_map(|a| {
            Some((
                *a,
                payer_symbol(a.asset.market(), a.asset.symbol.as_deref())?,
            ))
        })
        .collect();
    let symbols: Vec<String> = payers
        .iter()
        .map(|(_, s)| s.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let cache = store
        .dividend_cache(&symbols)
        .await
        .unwrap_or_else(|error| {
            tracing::error!(error = %error, "cache de dividendos ilegivel para as estrategias");
            HashMap::new()
        });
    let currencies: Vec<String> = cache
        .values()
        .filter(|c| c.currency != "BRL")
        .map(|c| fx_symbol(&c.currency))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let fx = store.quotes(&currencies).await.unwrap_or_default();
    let misses = store
        .dividend_misses(&symbols)
        .await
        .unwrap_or_else(|error| {
            tracing::error!(error = %error, "faltas do provedor ilegiveis para as estrategias");
            HashMap::new()
        });

    let mut out = HashMap::new();
    let mut missing = BTreeSet::new();
    let mut updated_at: Option<OffsetDateTime> = None;
    let mut oldest = |at: OffsetDateTime| updated_at = Some(updated_at.map_or(at, |u| u.min(at)));
    for (asset, symbol) in payers {
        let class = asset.asset.asset_class;
        let market = asset.asset.market();
        let Some(origin) = TaxOrigin::of_asset(class, market, &asset.resolution) else {
            continue;
        };
        // O histórico do Yahoo em reais por cota de hoje.
        let history: Option<(Vec<Payout>, OffsetDateTime)> =
            cache.get(&symbol).and_then(|cached| {
                let rate = if cached.currency == "BRL" {
                    Some(Decimal::ONE)
                } else {
                    fx.get(&fx_symbol(&cached.currency)).map(|q| q.price)
                }?;
                let points = yields::history_payouts(
                    cached.events.iter().map(|e| (e.ex_date, e.amount)),
                    rate,
                );
                Some((points, cached.fetched_at))
            });
        let announced = b3.get(&asset.asset.id);
        let found = yields::scenario_of(
            announced.map(|a| Announced {
                cash: &a.cash,
                stock: &a.stock,
                fetched_at: a.fetched_at,
                fresh_for: B3_FRESH_FOR,
            }),
            match (&history, misses.get(&symbol)) {
                (Some((points, at)), _) => yields::YahooRead::Read(points, *at),
                (None, Some(at)) => yields::YahooRead::Missing(*at),
                (None, None) => yields::YahooRead::NotYet,
            },
            class,
            origin,
            today,
            now,
        );
        match found {
            Some((found, source)) => {
                if let (RecentSource::B3, Some(a)) = (source, announced) {
                    oldest(a.fetched_at);
                }
                if let Some((_, at)) = &history {
                    oldest(*at);
                }
                out.insert(asset.asset.id, found);
            }
            None => {
                missing.insert(symbol.trim_end_matches(".SA").to_owned());
            }
        }
    }
    // O Treasury americano: o cupom é contrato.
    let (treasuries, unpriced) =
        crate::us_treasury::estimate(store, assets, &HashMap::new(), false, today).await;
    for found in treasuries {
        let payments: Vec<(Date, Decimal)> = found
            .payments
            .iter()
            .map(|p| (p.pay_date.unwrap_or(p.ex_date), p.net))
            .collect();
        out.insert(found.asset_id, yields::contract(&payments));
    }
    missing.extend(unpriced);
    (out, missing.into_iter().collect(), updated_at)
}
