//! Análise da carteira: junta o banco (carteira, proventos, série de cotas,
//! índices, histórico de preço e de dividendos) e as regras puras de
//! [`crate::domain::analysis`]. As regras, as fórmulas e os limiares estão em
//! `docs/analise.md`.
//!
//! Nada aqui espera pela rede: tudo vem do que já está guardado. Série curta,
//! índice que ainda não chegou ou histórico de preço que não alcança 12 meses
//! viram "sem dado" — nunca erro, nunca aviso.

use std::collections::{BTreeSet, HashMap};

use rust_decimal::Decimal;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use crate::ceiling::ReferencesReport;
use crate::domain::analysis::highlights::{self, Mover, Ranking};
use crate::domain::analysis::profile::{self, Mix};
use crate::domain::analysis::quality::{self, Attention};
use crate::domain::analysis::returns::{self, Benchmark, Horizon, ReturnsFacts};
use crate::domain::analysis::{
    self as rules, AnalysisAsset, AnalysisConfig, DimensionReport, Input, RuleResult,
};
use crate::domain::fundamentals::AssetFundamentals;
use crate::domain::income::today_in_brazil;
use crate::domain::performance::months_before;
use crate::domain::portfolio::Scope;
use crate::domain::retro;
use crate::domain::sector::SectorSource;
use crate::history::IndexCode;
use crate::performance::{self as series, Indexes};
use crate::quotes::fx_symbol;
use crate::service::{self, AssetView, PortfolioView};
use crate::store::{rules_portfolio, Store, StoreError};

/// O fechamento de base dos 12 meses pode ser de até 10 dias antes da data
/// (fim de semana, feriado, papel sem negócio): mais velho que isso o preço
/// não representa a data.
const BASE_PRICE_SLACK_DAYS: i64 = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct ProfileReport {
    pub current: Option<Mix>,
    /// O que a pessoa quer: o perfil das metas por classe.
    pub target: Option<Mix>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct HighlightsReport {
    /// Pela variação do preço nos últimos 12 meses.
    pub price_12m: Ranking,
    /// Pela rentabilidade desde a compra (preço de hoje contra o preço médio).
    pub since_purchase: Ranking,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisReport {
    pub today: Date,
    pub total_value: Decimal,
    pub dimensions: Vec<DimensionReport>,
    /// Quantas regras estão em aviso: "N pontos a ver".
    pub attention_count: u32,
    /// Os pontos de atenção dos ativos (fundamentos e queda da renda).
    pub asset_attention: Attention,
    pub profile: ProfileReport,
    pub highlights: HighlightsReport,
    /// As referências de preço das ações e dos FIIs, com o teto de cada um.
    pub references: ReferencesReport,
    /// O caixa, a liquidez e os CAGRs de cada FII das referências, por id do
    /// ativo (`crate::fund_indicators`).
    pub fund_indicators: HashMap<Uuid, crate::fund_indicators::FundIndicators>,
    /// Ativos com valor em Ações Nacionais e FIIs que a fonte de setor não
    /// classificou.
    pub unclassified_count: usize,
}

/// Quantos ativos com valor em Ações Nacionais e FIIs a fonte de setor não
/// classificou.
pub fn unclassified_count(view: &PortfolioView) -> usize {
    view.assets
        .iter()
        .filter(|a| {
            a.current_value > Decimal::ZERO
                && a.sector.is_none()
                && SectorSource::ALL
                    .iter()
                    .any(|s| s.class() == a.asset.asset_class)
        })
        .count()
}

/// Os ativos como as regras os enxergam.
/// Os ativos como as regras os leem. Em "Todas", o mesmo papel (classe e
/// símbolo) em mais de uma carteira é um ativo só, com a soma do valor e do
/// custo: a concentração é a do papel, não a de cada pedaço.
pub fn analysis_assets(view: &PortfolioView) -> Vec<AnalysisAsset> {
    let mut out: Vec<AnalysisAsset> = Vec::with_capacity(view.assets.len());
    for a in &view.assets {
        let symbol = a.asset.symbol.clone();
        let same = out.iter_mut().find(|o| {
            symbol.is_some() && o.symbol == symbol && o.asset_class == a.asset.asset_class
        });
        match same {
            Some(same) => {
                same.value += a.current_value;
                same.cost_basis = same
                    .cost_basis
                    .zip(a.performance.cost_basis)
                    .map(|(x, y)| x + y);
            }
            None => out.push(AnalysisAsset {
                id: a.asset.id,
                label: a.label(),
                asset_class: a.asset.asset_class,
                symbol,
                value: a.current_value,
                sector: a.sector.as_ref().map(|s| s.sector.clone()),
                cost_basis: a.performance.cost_basis,
            }),
        }
    }
    out
}

fn index_code(benchmark: Benchmark) -> IndexCode {
    match benchmark {
        Benchmark::Cdi => IndexCode::Cdi,
        Benchmark::Ibov => IndexCode::Ibov,
        Benchmark::Ipca => IndexCode::Ipca,
    }
}

/// A rentabilidade da carteira e as comparações com os índices.
async fn returns_facts(
    store: &Store,
    scope: &Scope,
    now: OffsetDateTime,
    today: Date,
) -> Result<ReturnsFacts, StoreError> {
    let points = series::series(store, scope, now).await?;
    let quotas = series::quota_points(&points);
    let codes = Benchmark::ALL.map(index_code);
    let indexes: Indexes = series::load_indexes(store, &codes, &points, today).await?;
    let mut comparisons = Vec::new();
    for benchmark in Benchmark::ALL {
        let code = index_code(benchmark);
        let values = indexes.get(&code).map_or(&[][..], Vec::as_slice);
        let index_start = values.first().map(|(date, _)| *date);
        for horizon in Horizon::ALL {
            if let Some(comparison) =
                returns::compare(&quotas, today, horizon, index_start, |from, to| {
                    series::accrue(code, values, from, to)
                })
            {
                comparisons.push((benchmark, horizon, comparison));
            }
        }
    }
    Ok(ReturnsFacts::from_series(&quotas, today, comparisons))
}

/// Destaques: o preço em 12 meses (ajustado por desdobramentos) e a
/// rentabilidade desde a compra.
async fn build_highlights(
    store: &Store,
    scope: &Scope,
    view: &PortfolioView,
    today: Date,
) -> Result<HighlightsReport, StoreError> {
    let owned: Vec<&AssetView> = view
        .assets
        .iter()
        .filter(|a| a.current_value > Decimal::ZERO)
        .collect();

    let since_purchase = rank(owned.iter().filter_map(|a| {
        let change = a.performance.return_percent?;
        Some(mover(a, change.round_dp(2)))
    }));

    let base_day = months_before(today, 12);
    let mut symbols: BTreeSet<String> = BTreeSet::new();
    for asset in &owned {
        if let Some(symbol) = series::price_symbol(asset) {
            symbols.insert(symbol);
            let currency = series::price_currency(asset);
            if currency != "BRL" {
                symbols.insert(fx_symbol(&currency));
            }
        }
    }
    let symbols: Vec<String> = symbols.into_iter().collect();
    let closes = store.price_series(&symbols, base_day, today).await?;
    let entries = store.ledger_entries(scope).await?;
    let empty = retro::Series::new();
    let price_12m = rank(owned.iter().filter_map(|a| {
        let symbol = series::price_symbol(a)?;
        let now = a.unit_price.filter(|p| *p > Decimal::ZERO)?;
        let currency = series::price_currency(a);
        let fx = (currency != "BRL").then(|| closes.get(&fx_symbol(&currency)).unwrap_or(&empty));
        let in_reais = retro::in_reais(closes.get(&symbol)?, fx);
        let (base_date, base) = in_reais.iter().rev().find(|(d, _)| *d <= base_day)?;
        if base_day - *base_date > Duration::days(BASE_PRICE_SLACK_DAYS) {
            return None;
        }
        let book = entries.get(&a.asset.id).map_or(&[][..], Vec::as_slice);
        let factor = highlights::share_factor_after(book, *base_date)?;
        Some(mover(a, highlights::price_change(now, *base, factor)?))
    }));

    Ok(HighlightsReport {
        price_12m,
        since_purchase,
    })
}

fn mover(asset: &AssetView, change_percent: Decimal) -> Mover {
    Mover {
        asset_id: asset.asset.id,
        label: asset.label(),
        asset_class: asset.asset.asset_class,
        change_percent,
    }
}

fn rank(movers: impl Iterator<Item = Mover>) -> Ranking {
    highlights::rank(movers.collect())
}

/// As referências de preço (Bazin e Graham nas ações, VP e Rendimento nos FIIs)
/// de cada ação e FII da B3 da carteira, com o teto que a pessoa escolheu: a
/// mesma conta do plano de aporte (`crate::ceiling`). Ativo sem nenhuma
/// referência também entra: é dali que a pessoa escolhe ou tira o teto.
async fn build_references(
    store: &Store,
    user: Uuid,
    view: &PortfolioView,
    today: Date,
    fundamentals: &HashMap<String, AssetFundamentals>,
) -> Result<ReferencesReport, StoreError> {
    let assets: Vec<&AssetView> = view.assets.iter().collect();
    crate::ceiling::report(store, user, &assets, today, Some(fundamentals)).await
}

/// A análise inteira do alcance (uma carteira ou "Todas"). As regras são as
/// da carteira; em "Todas", as da carteira 1 (`store::rules_portfolio`). O
/// teto e o Bazin são da pessoa.
pub async fn report(
    store: &Store,
    user: Uuid,
    scope: &Scope,
    now: OffsetDateTime,
    fundamentals: &HashMap<String, AssetFundamentals>,
) -> Result<AnalysisReport, StoreError> {
    let today = today_in_brazil(now);
    let view = service::portfolio(store, user, scope).await?;
    let config: AnalysisConfig = store.analysis_config(rules_portfolio(scope)).await?;
    let income = store.income_history(scope, today).await?;
    let returns = returns_facts(store, scope, now, today).await?;
    let assets = analysis_assets(&view);
    let quality = quality::quality_assets(&assets, fundamentals);
    let results: Vec<RuleResult> = rules::evaluate(
        &config,
        &Input {
            assets: &assets,
            targets: view.targets,
            income: &income,
            returns: &returns,
            quality: &quality,
        },
    );
    let attention_count = rules::attention_count(&results);
    let references = build_references(store, user, &view, today, fundamentals).await?;
    let views: Vec<&AssetView> = view.assets.iter().collect();
    let fund_indicators =
        crate::fund_indicators::for_references(store, &references, &views, fundamentals, today)
            .await?;
    Ok(AnalysisReport {
        today,
        total_value: view.total_value,
        dimensions: rules::dimensions(results),
        attention_count,
        asset_attention: quality::attention(&assets, &quality, &income),
        profile: ProfileReport {
            current: profile::current(
                view.assets
                    .iter()
                    .map(|a| (a.asset.asset_class, a.current_value)),
            ),
            target: profile::target(view.targets),
        },
        highlights: build_highlights(store, scope, &view, today).await?,
        references,
        fund_indicators,
        unclassified_count: unclassified_count(&view),
    })
}
