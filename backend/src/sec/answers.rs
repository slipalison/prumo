//! O que as respostas automáticas do checklist leem de um papel dos EUA, do
//! que está guardado (a SEC, os proventos e o volume do Yahoo, o câmbio): as
//! mesmas regras e limiares da B3 (`domain::auto_answers`), com a fonte SEC.
//! O que a SEC não tem (fundação, controle estatal, vacância, P/VP de REIT)
//! fica sem resposta, com o motivo. Nada vai à rede.

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use time::Date;

use super::views::{snapshots, UsEntry, USD_BRL};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::auto_answers::{
    CompanyData, CompanyYear, Filer, FundData, PropertyReport, Reason, Subject,
};
use crate::domain::fund_market::average_traded;
use crate::domain::fundamentals::{Figure, Gap, Unsupported};
use crate::income::payer_symbol;
use crate::store::{Store, StoreError};

fn reason_of(reason: Unsupported) -> Reason {
    match reason {
        Unsupported::SecDisabled => Reason::SecDisabled,
        Unsupported::Pending => Reason::Pending,
        _ => Reason::NoSecData,
    }
}

/// As datas ex dos proventos com valor (o cache do Yahoo); `None`: nunca lido.
async fn dividend_dates(store: &Store, symbol: &str) -> Result<Option<Vec<Date>>, StoreError> {
    let Some(payer) = payer_symbol(Market::Us, Some(symbol)) else {
        return Ok(None);
    };
    Ok(store
        .dividend_cache(std::slice::from_ref(&payer))
        .await?
        .remove(&payer)
        .map(|cache| {
            cache
                .events
                .into_iter()
                .filter(|e| e.amount > Decimal::ZERO)
                .map(|e| e.ex_date)
                .collect()
        }))
}

/// O assunto das regras para um papel dos EUA.
pub async fn us_subject(
    store: &Store,
    symbol: &str,
    class: AssetClass,
    today: Date,
) -> Result<Subject, StoreError> {
    let entry = snapshots(store, None, &[symbol.to_owned()], today)
        .await?
        .remove(symbol);
    let snapshot = match entry {
        None => return Ok(Subject::Unsupported(Reason::NoSecData)),
        Some(UsEntry::Unsupported(reason)) => return Ok(Subject::Unsupported(reason_of(reason))),
        Some(UsEntry::Ready(s)) => s,
    };
    let company = &snapshot.company;
    let dividend_dates = dividend_dates(store, symbol).await?;
    if class != AssetClass::UsReits {
        let years = company
            .history
            .iter()
            .filter_map(|(row, _)| {
                row.figures.as_ref().map(|f| CompanyYear {
                    year: row.year,
                    revenue: f.revenue,
                    net_income: f.net_income,
                    roe: f.roe,
                    net_debt_to_ebitda: f.net_debt_to_ebitda,
                    distributions: f.distributions,
                })
            })
            .collect();
        return Ok(Subject::Company(Box::new(CompanyData {
            years,
            template: Some(company.metrics.template),
            holding: false,
            constituted_on: None,
            share_control: None,
            dividend_dates,
            filer: Filer::Sec,
            currency: Some(company.currency.clone()),
        })));
    }
    let quote = Market::Us.quote_symbol(symbol).unwrap_or_default();
    let close = store
        .price_series(
            std::slice::from_ref(&quote),
            today - time::Duration::days(30),
            today,
        )
        .await?
        .remove(&quote)
        .and_then(|series| series.into_iter().max_by_key(|(day, _)| *day));
    // O volume do Yahoo é em dólar: em reais pelo câmbio do dia, para o
    // limiar de R$ 1 milhão da pergunta.
    let traded = store
        .traded_values(
            std::slice::from_ref(&quote),
            today - time::Duration::days(60),
            today,
        )
        .await?
        .remove(&quote)
        .unwrap_or_default();
    let fx = store
        .quotes(&[USD_BRL.to_owned()])
        .await?
        .remove(USD_BRL)
        .map(|q| q.price)
        .filter(|p| *p > Decimal::ZERO);
    let liquidity = match (average_traded(&traded, today, 30).value(), fx) {
        (Some(usd), Some(rate)) => Figure::known((usd * rate).round_dp(2).normalize()),
        (Some(_), None) => Figure::missing(Gap::NoQuote),
        (None, _) => Figure::missing(Gap::InsufficientHistory),
    };
    let properties = company.properties.and_then(|(count, reference)| {
        count.trunc().to_u32().map(|count| PropertyReport {
            count,
            top_revenue_share: None,
            reference,
        })
    });
    Ok(Subject::Fund(Box::new(FundData {
        vacancy: Figure::missing(Gap::NotReported),
        vacancy_reference: None,
        nav_per_share: company.metrics.book_value_per_share,
        nav_reference: None,
        close,
        liquidity_30: liquidity,
        properties,
        dividend_dates,
        type_yield: None,
        us: true,
    })))
}
