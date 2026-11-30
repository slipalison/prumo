//! O histórico ano a ano e o desconto de holding de um símbolo, para a folha
//! do ativo e a página de qualquer ativo: junta o que a CVM deu (guardado pela
//! tarefa dos fundamentos) com o preço e os proventos de cada ano (o mesmo
//! cache do comparador: buscados sob demanda, no máximo uma conferência por
//! símbolo por dia). Nada aqui dispara a leitura da CVM: ativo que ninguém tem
//! na carteira fica `pending` até alguém ter.
//!
//! A regra está em `domain::fundamentals::{history, holding}`; o método e os
//! limites, em `docs/fundamentos.md`.

use std::collections::HashMap;

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use crate::compare::{ensure_prices, Sources};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::fund_issuer::cnpj_digits;
use crate::domain::fundamentals::{
    annual_history, close_on_or_before, company_metrics, coverage, dividends_in, fund_history,
    holding_discount, market_year, split_factor_after, AnnualRow, Coverage, FundYear,
    HoldingDiscount, MarketInputs, MarketYear, SharesBasis, Template, Unsupported,
};
use crate::income::payer_symbol;
use crate::performance::local_date;
use crate::store::fundamentals::IssuerCode;
use crate::store::{Store, StoreError};

/// O histórico de uma companhia: cada exercício com os indicadores de mercado
/// do fim dele.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyHistory {
    pub cvm_code: i32,
    pub name: String,
    pub template: Template,
    pub holding: bool,
    pub shares_basis: SharesBasis,
    /// O total de ações de hoje (B3), a base da conta das ações de cada ano.
    pub current_shares: Option<Decimal>,
    pub years: Vec<(AnnualRow, Option<MarketYear>)>,
}

/// O histórico de um FII, ano a ano.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FundHistory {
    pub cnpj: String,
    pub name: String,
    pub years: Vec<FundYear>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryView {
    Company(Box<CompanyHistory>),
    Fund(Box<FundHistory>),
    Unsupported(Unsupported),
}

/// O desconto de uma holding, ou por que não se aplica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoldingView {
    /// A companhia é holding (`CompanyMetrics::holding`): a conta.
    Holding {
        name: String,
        discount: Box<HoldingDiscount>,
        /// A versão do Formulário de Referência das participações.
        stakes_reference: Option<Date>,
    },
    /// A companhia tem balanço, mas não é holding de participações.
    NotHolding,
    Unsupported(Unsupported),
}

/// Folga antes do primeiro fim de exercício no pedido de preço histórico.
const PRICE_SLACK_DAYS: i64 = 15;

fn unsupported_company(code: Option<&IssuerCode>) -> Unsupported {
    match code {
        Some(IssuerCode {
            fetched_at: Some(_),
            cvm_code: None,
            ..
        }) => Unsupported::NoCvmCode,
        _ => Unsupported::Pending,
    }
}

/// Garante e lê os fechamentos reais, os desdobramentos e os proventos do
/// símbolo desde `from`.
async fn market_data(
    sources: &Sources<'_>,
    symbol: &str,
    from: Date,
    now: OffsetDateTime,
) -> Result<MarketData, StoreError> {
    let Some(quote_symbol) = Market::B3.quote_symbol(symbol) else {
        return Ok(MarketData::default());
    };
    ensure_prices(sources, &quote_symbol, from, now).await;
    let payer = payer_symbol(Market::B3, Some(symbol));
    if let Some(payer) = &payer {
        sources.income.fill(std::slice::from_ref(payer), now).await;
    }
    let store = sources.store;
    let closes = store
        .price_series(std::slice::from_ref(&quote_symbol), from, local_date(now))
        .await?
        .remove(&quote_symbol)
        .unwrap_or_default();
    let splits = store
        .price_splits(std::slice::from_ref(&quote_symbol))
        .await?
        .remove(&quote_symbol)
        .unwrap_or_default();
    let dividends = match payer {
        Some(payer) => store
            .dividend_cache(std::slice::from_ref(&payer))
            .await?
            .remove(&payer)
            .map(|cache| {
                cache
                    .events
                    .into_iter()
                    .map(|e| (e.ex_date, e.amount))
                    .collect()
            })
            .unwrap_or_default(),
        None => Vec::new(),
    };
    Ok(MarketData {
        closes,
        splits,
        dividends,
    })
}

#[derive(Debug, Default)]
struct MarketData {
    closes: Vec<(Date, Decimal)>,
    splits: Vec<(Date, Decimal)>,
    dividends: Vec<(Date, Decimal)>,
}

/// O histórico ano a ano de `symbol` (ação ou FII da B3, pela classe).
pub async fn history(
    sources: &Sources<'_>,
    symbol: &str,
    class: AssetClass,
    now: OffsetDateTime,
) -> Result<HistoryView, StoreError> {
    match coverage(class, Market::B3, Some(symbol)) {
        Coverage::Unsupported(reason) => Ok(HistoryView::Unsupported(reason)),
        Coverage::Company { issuer } => company(sources, symbol, &issuer, now).await,
        Coverage::Fund { issuer } => fund(sources, symbol, &issuer, now).await,
    }
}

async fn company(
    sources: &Sources<'_>,
    symbol: &str,
    issuer: &str,
    now: OffsetDateTime,
) -> Result<HistoryView, StoreError> {
    let store = sources.store;
    let codes = store.issuer_codes(&[issuer.to_owned()]).await?;
    let Some(inputs) = store.company_inputs(issuer).await? else {
        return Ok(HistoryView::Unsupported(unsupported_company(
            codes.get(issuer),
        )));
    };
    let Some(metrics) = company_metrics(
        inputs.cvm_code,
        &inputs.filings,
        inputs.registration.as_ref(),
        inputs.total_shares,
        None,
    ) else {
        return Ok(HistoryView::Unsupported(
            no_filings(store, inputs.cvm_code).await?,
        ));
    };
    let rows = annual_history(&inputs.filings, metrics.holding);
    let first_end = rows
        .iter()
        .filter_map(|r| r.figures.as_ref().map(|f| f.period_end))
        .min();
    let market = match first_end {
        Some(end) => {
            market_data(
                sources,
                symbol,
                end - time::Duration::days(PRICE_SLACK_DAYS),
                now,
            )
            .await?
        }
        None => MarketData::default(),
    };
    let years = rows
        .into_iter()
        .map(|row| {
            let market_row = row.figures.as_ref().map(|f| {
                let shares = inputs
                    .total_shares
                    .map(|total| total / split_factor_after(&market.splits, f.period_end));
                market_year(
                    f,
                    metrics.holding,
                    &MarketInputs {
                        close: close_on_or_before(&market.closes, f.period_end),
                        shares,
                        dividends_per_share: dividends_in(
                            &market.dividends,
                            &market.splits,
                            f.period_start,
                            f.period_end,
                        ),
                    },
                )
            });
            (row, market_row)
        })
        .collect();
    Ok(HistoryView::Company(Box::new(CompanyHistory {
        cvm_code: metrics.cvm_code,
        name: metrics.name,
        template: metrics.template,
        holding: metrics.holding,
        shares_basis: SharesBasis::CurrentAdjustedBySplits,
        current_shares: inputs.total_shares,
        years,
    })))
}

/// Sem documento: "sem DFP" se algum arquivo anual já leu a companhia, senão
/// a primeira leitura ainda não terminou.
async fn no_filings(store: &Store, cvm_code: i32) -> Result<Unsupported, StoreError> {
    let states = store.cvm_source_states().await?;
    let scanned = states.iter().any(|(key, s)| {
        key.starts_with("annual:") && s.checked_at.is_some() && s.scanned.contains(&cvm_code)
    });
    Ok(if scanned {
        Unsupported::NoFilings
    } else {
        Unsupported::Pending
    })
}

async fn fund(
    sources: &Sources<'_>,
    symbol: &str,
    issuer: &str,
    now: OffsetDateTime,
) -> Result<HistoryView, StoreError> {
    let store = sources.store;
    let chosen = store.fund_cnpjs(&[issuer.to_owned()]).await?;
    let Some(choice) = chosen.get(issuer) else {
        let synced = store
            .cvm_source_states()
            .await?
            .iter()
            .any(|(key, s)| key.starts_with("fund_monthly:") && s.checked_at.is_some());
        return Ok(HistoryView::Unsupported(if synced {
            Unsupported::FundNotFound
        } else {
            Unsupported::Pending
        }));
    };
    let reports = store.fund_year_reports(&choice.cnpj).await?;
    let name = store.fund_name(&choice.cnpj).await?;
    let first_year = reports
        .iter()
        .map(|r| r.year)
        .min()
        .unwrap_or(crate::fundamentals::FIRST_FUND_YEAR);
    let from = Date::from_calendar_date(first_year, time::Month::January, 1).unwrap_or(Date::MIN)
        - time::Duration::days(PRICE_SLACK_DAYS);
    let market = market_data(sources, symbol, from, now).await?;
    let last_year = local_date(now).year() - 1;
    Ok(HistoryView::Fund(Box::new(FundHistory {
        cnpj: choice.cnpj.clone(),
        name: name.unwrap_or_default(),
        years: fund_history(
            &reports,
            &market.closes,
            &market.splits,
            &market.dividends,
            last_year,
        ),
    })))
}

/// O desconto de holding de `symbol` (ação da B3).
pub async fn holding(sources: &Sources<'_>, symbol: &str) -> Result<HoldingView, StoreError> {
    let Coverage::Company { issuer } = coverage(AssetClass::BrStocks, Market::B3, Some(symbol))
    else {
        return Ok(HoldingView::Unsupported(Unsupported::NoCvmCode));
    };
    let store = sources.store;
    let codes = store.issuer_codes(std::slice::from_ref(&issuer)).await?;
    let Some(inputs) = store.company_inputs(&issuer).await? else {
        return Ok(HoldingView::Unsupported(unsupported_company(
            codes.get(&issuer),
        )));
    };
    let Some(metrics) = company_metrics(
        inputs.cvm_code,
        &inputs.filings,
        inputs.registration.as_ref(),
        inputs.total_shares,
        None,
    ) else {
        return Ok(HoldingView::Unsupported(
            no_filings(store, inputs.cvm_code).await?,
        ));
    };
    let Some(registration) = inputs.registration.as_ref().filter(|_| metrics.holding) else {
        return Ok(HoldingView::NotHolding);
    };
    let holder = cnpj_digits(&registration.cnpj);
    let data = store.holding_inputs(&holder).await?;
    let mut tickers: Vec<String> = data.tickers.iter().map(|t| t.code.clone()).collect();
    for stake in data.stakes.iter().filter(|s| s.position.is_some()) {
        tickers.extend(stake.tickers.iter().map(|t| t.code.clone()));
    }
    let prices = prices_of(sources, &tickers).await?;
    Ok(HoldingView::Holding {
        name: metrics.name,
        discount: Box::new(holding_discount(
            data.capital,
            &data.tickers,
            &data.stakes,
            &prices,
        )),
        stakes_reference: data.stakes_reference,
    })
}

/// A cotação de cada código: a guardada; sem ela, a do provedor agora (nada é
/// gravado, como no comparador).
async fn prices_of(
    sources: &Sources<'_>,
    tickers: &[String],
) -> Result<HashMap<String, Decimal>, StoreError> {
    let by_quote: HashMap<String, String> = tickers
        .iter()
        .filter_map(|t| Market::B3.quote_symbol(t).map(|q| (q, t.clone())))
        .collect();
    let symbols: Vec<String> = by_quote.keys().cloned().collect();
    let stored = sources.store.quotes(&symbols).await?;
    let mut prices: HashMap<String, Decimal> = HashMap::new();
    for (quote_symbol, ticker) in &by_quote {
        let price = match stored.get(quote_symbol).filter(|q| q.price > Decimal::ZERO) {
            Some(q) => Some(q.price),
            None => sources
                .quotes
                .provider()
                .quote(quote_symbol)
                .await
                .ok()
                .map(|q| q.price),
        };
        if let Some(price) = price.filter(|p| *p > Decimal::ZERO) {
            prices.insert(ticker.clone(), price);
        }
    }
    Ok(prices)
}
