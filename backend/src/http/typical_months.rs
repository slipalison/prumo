//! Os meses em que o ativo costuma pagar: `GET /api/v1/income/typical-months`.
//! A regra está em `domain::typical_months`; o método e os limites, em
//! `docs/renda.md` (§ "Meses em que costuma pagar").
//!
//! Dois usos, o mesmo contrato:
//!
//! - **sem parâmetro**: os ativos da carteira que pagam provento (ações, FIIs,
//!   ETFs e BDRs da B3 e ativos dos EUA), para o calendário típico da Renda;
//! - **`symbol` + `asset_class`**: um ativo qualquer, na carteira ou não, para a
//!   seção da folha do ativo e para a página de um ativo do mercado.
//!
//! Nenhuma requisição espera pela rede: a conta sai do histórico de dividendos
//! que a tarefa em segundo plano já guardou (`dividend_history`). O símbolo que
//! ainda não está guardado volta `pending` e dispara a busca.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::dto::decimal_out;
use super::{ApiQuery, AppState, CurrentUser};
use crate::domain::asset_class::{normalize_symbol, AssetClass, Market};
use crate::domain::income::today_in_brazil;
use crate::domain::income_auto::record_date_before;
use crate::domain::portfolio::Scope;
use crate::domain::typical_months::{
    analyze, Analysis, Cadence, MonthStat, Payment, WINDOW_MONTHS,
};
use crate::error::{ApiError, ApiResult};
use crate::income::{payer_symbol, IncomeService};
use crate::quotes::fx_symbol;
use crate::service::{self, PortfolioView};
use crate::store::{CachedDividends, Store};

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// `GET /income/typical-months`: sem parâmetro, a carteira; com `symbol`, um
/// ativo (e então `asset_class` é obrigatório: é ele que diz de que bolsa é).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypicalQuery {
    pub symbol: Option<String>,
    pub asset_class: Option<AssetClass>,
    /// ETF e BDR negociados na B3 (as classes de fora dela com cota na B3).
    #[serde(default)]
    pub listed_on_b3: bool,
}

/// Como está o histórico de um ativo.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TypicalStatus {
    /// Há pagamento nos últimos 5 anos: `months` e `history_months` valem.
    Ok,
    /// O histórico foi buscado e o ativo não pagou nos últimos 5 anos.
    NoPayments,
    /// O histórico ainda não chegou (ativo novo, provedor fora do ar ou sem
    /// câmbio): a busca roda em segundo plano.
    Pending,
    /// Ativo de uma classe que não paga provento pela fonte (cripto, renda fixa).
    Unsupported,
}

#[derive(Debug, Serialize)]
pub struct MonthDto {
    /// De 1 a 12.
    pub month: u8,
    pub years_paid: u8,
    pub years_observed: u8,
    /// O que o mês costuma pagar por cota, em reais, **bruto** (a fonte não
    /// separa o JCP). `null` sem pagamento.
    #[serde(with = "decimal_out::option")]
    pub typical: Option<Decimal>,
    pub typical_day: Option<u8>,
    #[serde(with = "iso_date::option")]
    pub last_record_date: Option<Date>,
    pub paid_last_12m: bool,
}

impl From<&MonthStat> for MonthDto {
    fn from(stat: &MonthStat) -> Self {
        Self {
            month: stat.month,
            years_paid: stat.years_paid,
            years_observed: stat.years_observed,
            typical: stat.typical,
            typical_day: stat.typical_day,
            last_record_date: stat.last_record_date,
            paid_last_12m: stat.paid_last_12m,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CadenceDto {
    /// Meses com pagamento nos últimos 12 meses fechados.
    pub recent_months: u8,
    /// A média de meses com pagamento por ano nos anos completos anteriores.
    pub earlier_months: Option<u8>,
    /// Os dois diferem em 3 meses ou mais (mensal para semestral).
    pub changed: bool,
}

impl From<Cadence> for CadenceDto {
    fn from(cadence: Cadence) -> Self {
        Self {
            recent_months: cadence.recent_months,
            earlier_months: cadence.earlier_months,
            changed: cadence.changed,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TypicalAssetDto {
    pub symbol: String,
    /// O ativo da carteira, quando a consulta é a da carteira.
    pub asset_id: Option<Uuid>,
    pub status: TypicalStatus,
    /// Quantos meses fechados (até 60) o histórico cobre; só com `status: ok`.
    pub history_months: Option<u32>,
    /// Quantos pagamentos entraram na conta; só com `status: ok`.
    pub payments: Option<usize>,
    /// Janeiro a dezembro; vazio sem `status: ok`.
    pub months: Vec<MonthDto>,
    pub cadence: Option<CadenceDto>,
}

#[derive(Debug, Serialize)]
pub struct TypicalMonthsDto {
    #[serde(with = "iso_date")]
    pub today: Date,
    /// Quantos meses fechados antes de hoje a conta olha.
    pub window_months: i32,
    pub assets: Vec<TypicalAssetDto>,
}

/// Um ativo a analisar: o símbolo como a pessoa o conhece e a bolsa dele.
struct Target {
    symbol: String,
    asset_id: Option<Uuid>,
    market: Market,
}

/// O que o histórico guardado e o câmbio dão a um símbolo do provedor.
enum Source<'a> {
    Cached(&'a CachedDividends, Decimal),
    /// Não está guardado, ou falta o câmbio da moeda dele.
    Missing,
}

/// A data que põe o pagamento no mês: a data com. Na B3 é o último pregão antes
/// da data ex; nos EUA (liquidação em D+1), a própria data ex.
fn record_date(market: Market, ex_date: Date) -> Date {
    if market == Market::B3 {
        record_date_before(ex_date)
    } else {
        ex_date
    }
}

fn analyze_target(target: &Target, source: &Source<'_>, today: Date) -> TypicalAssetDto {
    let base = |status, analysis: Option<&Analysis>| TypicalAssetDto {
        symbol: target.symbol.clone(),
        asset_id: target.asset_id,
        status,
        history_months: analysis.map(|a| a.history_months),
        payments: analysis.map(|a| a.payments),
        months: analysis.map_or_else(Vec::new, |a| a.months.iter().map(MonthDto::from).collect()),
        cadence: analysis.and_then(|a| a.cadence).map(CadenceDto::from),
    };
    let Source::Cached(cached, rate) = source else {
        return base(TypicalStatus::Pending, None);
    };
    let payments: Vec<Payment> = cached
        .events
        .iter()
        .map(|event| Payment {
            record_date: record_date(target.market, event.ex_date),
            amount: event.amount * *rate,
        })
        .collect();
    match analyze(&payments, today) {
        Some(analysis) => base(TypicalStatus::Ok, Some(&analysis)),
        None => base(TypicalStatus::NoPayments, None),
    }
}

fn targets_of_query(query: &TypicalQuery) -> ApiResult<Option<Target>> {
    let Some(raw) = &query.symbol else {
        return Ok(None);
    };
    let class = query
        .asset_class
        .ok_or_else(|| ApiError::validation("asset_class e obrigatorio com symbol"))?;
    let symbol = normalize_symbol(raw).ok_or_else(|| ApiError::validation("simbolo invalido"))?;
    Ok(Some(Target {
        symbol,
        asset_id: None,
        market: class.market(query.listed_on_b3),
    }))
}

pub async fn show(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiQuery(query): ApiQuery<TypicalQuery>,
) -> ApiResult<Json<TypicalMonthsDto>> {
    let today = today_in_brazil(OffsetDateTime::now_utc());
    Ok(Json(
        typical_months_dto(&state.store, &state.income, user.id, &scope, &query, today).await?,
    ))
}

/// Os meses em que cada ativo costuma pagar (`GET /income/typical-months`);
/// o assistente lê o mesmo pelo MCP (`get_income_history`).
pub(crate) async fn typical_months_dto(
    store: &Store,
    income: &Arc<IncomeService>,
    user: Uuid,
    scope: &Scope,
    query: &TypicalQuery,
    today: Date,
) -> ApiResult<TypicalMonthsDto> {
    let targets: Vec<Target> = match targets_of_query(query)? {
        Some(target) => vec![target],
        None => portfolio_targets(&service::portfolio(store, user, scope).await?),
    };
    typical_months_for(store, income, &targets, query.symbol.is_some(), today).await
}

/// Os meses típicos dos ativos de uma carteira já lida (o MCP lê a carteira
/// uma vez por chamada).
pub(crate) async fn portfolio_typical_months(
    store: &Store,
    income: &Arc<IncomeService>,
    view: &PortfolioView,
    today: Date,
) -> ApiResult<TypicalMonthsDto> {
    typical_months_for(store, income, &portfolio_targets(view), false, today).await
}

fn portfolio_targets(view: &PortfolioView) -> Vec<Target> {
    view.assets
        .iter()
        .filter_map(|a| {
            Some(Target {
                symbol: a.asset.symbol.clone()?,
                asset_id: Some(a.asset.id),
                market: a.asset.market(),
            })
        })
        .collect()
}

async fn typical_months_for(
    store: &Store,
    income: &Arc<IncomeService>,
    targets: &[Target],
    single: bool,
    today: Date,
) -> ApiResult<TypicalMonthsDto> {
    // O símbolo no provedor de quem paga provento; o resto fica `unsupported`.
    let provider: Vec<Option<String>> = targets
        .iter()
        .map(|t| payer_symbol(t.market, Some(&t.symbol)))
        .collect();
    let symbols: Vec<String> = provider.iter().flatten().cloned().collect();
    let cache = store.dividend_cache(&symbols).await?;
    let currencies: Vec<String> = cache
        .values()
        .filter(|c| c.currency != "BRL")
        .map(|c| fx_symbol(&c.currency))
        .collect();
    let fx = store.quotes(&currencies).await?;

    let mut assets = Vec::with_capacity(targets.len());
    for (target, provider_symbol) in targets.iter().zip(&provider) {
        let Some(provider_symbol) = provider_symbol else {
            // Só a consulta de um ativo mostra o que não paga; a da carteira
            // deixa de fora cripto e renda fixa sem alarde.
            if single {
                assets.push(unsupported(target));
            }
            continue;
        };
        let source = source_of(&cache, &fx, provider_symbol);
        if matches!(source, Source::Missing) {
            income.prefetch(target.market, Some(&target.symbol));
        }
        assets.push(analyze_target(target, &source, today));
    }
    Ok(TypicalMonthsDto {
        today,
        window_months: WINDOW_MONTHS,
        assets,
    })
}

fn unsupported(target: &Target) -> TypicalAssetDto {
    TypicalAssetDto {
        symbol: target.symbol.clone(),
        asset_id: target.asset_id,
        status: TypicalStatus::Unsupported,
        history_months: None,
        payments: None,
        months: Vec::new(),
        cadence: None,
    }
}

fn source_of<'a>(
    cache: &'a HashMap<String, CachedDividends>,
    fx: &HashMap<String, crate::store::StoredQuote>,
    provider_symbol: &str,
) -> Source<'a> {
    let Some(cached) = cache.get(provider_symbol) else {
        return Source::Missing;
    };
    let rate = if cached.currency == "BRL" {
        Some(Decimal::ONE)
    } else {
        fx.get(&fx_symbol(&cached.currency)).map(|q| q.price)
    };
    rate.map_or(Source::Missing, |rate| Source::Cached(cached, rate))
}
