//! Fundamentos dos EUA pela SEC (docs/fundamentos.md, seção EUA; contrato em
//! docs/api.md): a seção Fundamentos de um papel americano (folha do ativo e
//! página de qualquer ativo), o cabeçalho da página do ativo dos EUA e o
//! pedaço dos EUA das outras telas (carteira, resultados, histórico).
//!
//! Toda medida é `{"value": número | null, "gap": motivo | null}`, como nos
//! fundamentos da B3. Valor em dinheiro vem na moeda do balanço (`currency`,
//! quase sempre `USD`) e o valor de mercado também em reais (câmbio do dia).

use std::collections::HashMap;

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::Serialize;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::dto::decimal_out;
use super::fundamentals::{
    AssetFundamentalsDto, CompanyDto, FigureDto, FundamentalsKind, RatesDto,
};
use super::market::SymbolFundamentalsDto;
use super::references::{CdiDto, RealRateDto};
use super::{ApiPath, AppState, CurrentUser};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::fundamentals::us::{sec_ticker, Ffo, UsPeriod, REIT_SIC};
use crate::domain::fundamentals::Unsupported;
use crate::domain::income::today_in_brazil;
use crate::error::{ApiError, ApiResult};
use crate::sec::views::{snapshots, UsEntry, UsSnapshot, USD_BRL};
use crate::service::PortfolioView;
use crate::store::StoreError;

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

mod iso_date_option {
    use serde::Serializer;
    use time::Date;

    pub fn serialize<S: Serializer>(
        value: &Option<Date>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(date) => super::iso_date::serialize(date, serializer),
            None => serializer.serialize_none(),
        }
    }
}

/// Se a classe é das que a SEC cobre (Ações Internacionais e REITs).
pub fn us_class(class: AssetClass) -> bool {
    matches!(class, AssetClass::IntlStocks | AssetClass::UsReits)
}

/// O símbolo americano como o app guarda (`AAPL`, `O`, `BRK-B`, `BRK.B`).
pub fn valid_us_symbol(raw: &str) -> Option<String> {
    let upper = raw.trim().to_ascii_uppercase();
    let valid = (1..=12).contains(&upper.len())
        && upper
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        && upper
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    valid.then_some(upper)
}

#[derive(Debug, Serialize)]
pub struct FfoDto {
    pub net_income: FigureDto,
    pub depreciation: FigureDto,
    #[serde(with = "decimal_out")]
    pub impairment: Decimal,
    pub impairment_reported: bool,
    #[serde(with = "decimal_out")]
    pub gains: Decimal,
    pub gains_reported: bool,
    pub value: FigureDto,
    pub per_share: FigureDto,
    pub dividends_to_ffo: FigureDto,
    /// Sempre sem número (`not_computable`): ver `docs/fundamentos.md`.
    pub affo: FigureDto,
    /// O FFO que a empresa declara numa extensão própria do XBRL, quando há.
    #[serde(with = "decimal_out::option")]
    pub reported: Option<Decimal>,
}

impl From<&Ffo> for FfoDto {
    fn from(f: &Ffo) -> Self {
        Self {
            net_income: f.net_income.into(),
            depreciation: f.depreciation.into(),
            impairment: f.impairment,
            impairment_reported: f.impairment_reported,
            gains: f.gains,
            gains_reported: f.gains_reported,
            value: f.value.into(),
            per_share: f.per_share.into(),
            dividends_to_ffo: f.dividends_to_ffo.into(),
            affo: f.affo.into(),
            reported: f.reported,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct UsPeriodDto {
    #[serde(with = "iso_date")]
    pub period_start: Date,
    #[serde(with = "iso_date")]
    pub period_end: Date,
    pub operating_cash_flow: FigureDto,
    pub capex: FigureDto,
    pub free_cash_flow: FigureDto,
    pub dividends_paid: FigureDto,
    pub buybacks: FigureDto,
    #[serde(with = "decimal_out")]
    pub stock_issued: Decimal,
    pub stock_issued_reported: bool,
    pub net_buyback: FigureDto,
    pub diluted_eps: FigureDto,
    pub diluted_shares: FigureDto,
    pub ffo: Option<FfoDto>,
}

impl From<&UsPeriod> for UsPeriodDto {
    fn from(p: &UsPeriod) -> Self {
        Self {
            period_start: p.period_start,
            period_end: p.period_end,
            operating_cash_flow: p.operating_cash_flow.into(),
            capex: p.capex.into(),
            free_cash_flow: p.free_cash_flow.into(),
            dividends_paid: p.dividends_paid.into(),
            buybacks: p.buybacks.into(),
            stock_issued: p.stock_issued,
            stock_issued_reported: p.stock_issued_reported,
            net_buyback: p.net_buyback.into(),
            diluted_eps: p.diluted_eps.into(),
            diluted_shares: p.diluted_shares.into(),
            ffo: p.ffo.as_ref().map(FfoDto::from),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct UsMarketDto {
    #[serde(with = "decimal_out::option")]
    pub price: Option<Decimal>,
    pub price_currency: Option<String>,
    pub market_cap: FigureDto,
    pub market_cap_brl: FigureDto,
    pub price_to_earnings: FigureDto,
    pub price_to_book: FigureDto,
    pub ev_to_ebit: FigureDto,
    pub dividend_yield: FigureDto,
    pub shareholder_yield: FigureDto,
    pub buyback_yield: FigureDto,
    pub fcf_yield: FigureDto,
    pub price_to_ffo: FigureDto,
}

#[derive(Debug, Serialize)]
pub struct FxDto {
    /// Reais por dólar (`USDBRL=X`).
    #[serde(with = "decimal_out")]
    pub rate: Decimal,
    #[serde(with = "time::serde::rfc3339")]
    pub as_of: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub struct SharesDto {
    /// A contagem que a SEC traz e a data dela.
    #[serde(with = "decimal_out::option")]
    pub reported: Option<Decimal>,
    #[serde(with = "iso_date_option")]
    pub reported_on: Option<Date>,
    /// `dei:EntityCommonStockSharesOutstanding` (capa) ou
    /// `us-gaap:CommonStockSharesOutstanding` (balanço).
    pub source: Option<&'static str>,
    /// A contagem levada a hoje pelos desdobramentos depois da data dela.
    #[serde(with = "decimal_out::option")]
    pub current: Option<Decimal>,
    pub other_classes: Vec<String>,
    /// Por que a contagem não entra nas contas por ação.
    pub gap: Option<crate::domain::fundamentals::Gap>,
}

#[derive(Debug, Serialize)]
pub struct UsFilingDto {
    pub form: String,
    #[serde(with = "iso_date")]
    pub period_end: Date,
    #[serde(with = "iso_date")]
    pub filed: Date,
}

#[derive(Debug, Serialize)]
pub struct PropertiesDto {
    #[serde(with = "decimal_out")]
    pub count: Decimal,
    #[serde(with = "iso_date")]
    pub as_of: Date,
}

/// O que só a SEC dá de uma empresa dos EUA.
#[derive(Debug, Serialize)]
pub struct UsDto {
    pub cik: i32,
    /// A moeda dos valores do balanço (`USD`; outra em emissor estrangeiro).
    pub currency: String,
    pub reit: bool,
    pub sic: Option<String>,
    pub sic_description: Option<String>,
    /// `10-K`, `20-F` ou `40-F`.
    pub annual_form: Option<String>,
    /// Emissor estrangeiro (20-F/40-F): o papel nos EUA costuma ser ADR.
    pub foreign: bool,
    pub latest: Option<UsFilingDto>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub synced_at: Option<OffsetDateTime>,
    /// A última tentativa falhou (o dado é o da leitura anterior).
    pub stale: bool,
    /// A leitura da SEC está desligada agora (o dado é o da última leitura).
    pub disabled_reason: Option<String>,
    pub shares: SharesDto,
    pub trailing: Option<UsPeriodDto>,
    /// O LPA diluído do último exercício, como a empresa reporta.
    pub annual_diluted_eps: FigureDto,
    pub market: UsMarketDto,
    pub usd_brl: Option<FxDto>,
    pub properties: Option<PropertiesDto>,
}

impl From<&UsSnapshot> for UsDto {
    fn from(s: &UsSnapshot) -> Self {
        let c = &s.company;
        let m = &s.market;
        Self {
            cik: c.filer.cik,
            currency: c.currency.clone(),
            reit: c.reit,
            sic: c.filer.sic.clone(),
            sic_description: c.filer.sic_description.clone(),
            annual_form: c.filer.annual_form.clone(),
            foreign: c.filer.foreign(),
            latest: c.latest.as_ref().map(|l| UsFilingDto {
                form: l.form.clone(),
                period_end: l.period_end,
                filed: l.filed,
            }),
            synced_at: s.synced_at,
            stale: s.last_error.as_deref().is_some_and(|e| !e.is_empty()),
            disabled_reason: s.disabled_reason.clone(),
            shares: SharesDto {
                reported: c.shares.reported.map(|(v, _)| v),
                reported_on: c.shares.reported.map(|(_, d)| d),
                source: c.shares.source,
                current: c.shares.current,
                other_classes: c.shares.other_classes.clone(),
                gap: c.shares.gap,
            },
            trailing: c.trailing.as_ref().map(UsPeriodDto::from),
            annual_diluted_eps: c
                .history
                .iter()
                .rev()
                .find_map(|(_, extra)| extra.as_ref().map(|e| e.diluted_eps))
                .unwrap_or(crate::domain::fundamentals::Figure::missing(
                    crate::domain::fundamentals::Gap::NotReported,
                ))
                .into(),
            market: UsMarketDto {
                price: s.price,
                price_currency: s.price_currency.clone(),
                market_cap: m.market_cap.into(),
                market_cap_brl: m.market_cap_brl.into(),
                price_to_earnings: m.price_to_earnings.into(),
                price_to_book: m.price_to_book.into(),
                ev_to_ebit: m.ev_to_ebit.into(),
                dividend_yield: m.dividend_yield.into(),
                shareholder_yield: m.shareholder_yield.into(),
                buyback_yield: m.buyback_yield.into(),
                fcf_yield: m.fcf_yield.into(),
                price_to_ffo: m.price_to_ffo.into(),
            },
            usd_brl: s.usd_brl.map(|(rate, as_of)| FxDto { rate, as_of }),
            properties: c
                .properties
                .map(|(count, as_of)| PropertiesDto { count, as_of }),
        }
    }
}

/// O DTO de fundamentos de um papel dos EUA (o mesmo formato da B3).
pub fn asset_dto(asset_id: Uuid, symbol: &str, entry: &UsEntry) -> AssetFundamentalsDto {
    match entry {
        UsEntry::Ready(snapshot) => {
            let mut company = CompanyDto::from(&snapshot.company.metrics);
            company.cvm_code = None;
            AssetFundamentalsDto {
                asset_id,
                symbol: symbol.to_owned(),
                kind: FundamentalsKind::Company,
                company: Some(company),
                fund: None,
                reason: None,
                us: Some(UsDto::from(snapshot.as_ref())),
            }
        }
        UsEntry::Unsupported(reason) => AssetFundamentalsDto {
            asset_id,
            symbol: symbol.to_owned(),
            kind: FundamentalsKind::Unsupported,
            company: None,
            fund: None,
            reason: Some(*reason),
            us: None,
        },
    }
}

/// Os fundamentos dos papéis dos EUA da carteira, por id do ativo.
pub async fn for_assets(
    state: &AppState,
    view: &PortfolioView,
    today: Date,
) -> Result<HashMap<Uuid, UsEntry>, StoreError> {
    let us: Vec<(Uuid, String)> = view
        .assets
        .iter()
        .filter(|a| us_class(a.asset.asset_class) && a.asset.market() == Market::Us)
        .filter_map(|a| a.asset.symbol.clone().map(|s| (a.asset.id, s)))
        .collect();
    if us.is_empty() {
        return Ok(HashMap::new());
    }
    let symbols: Vec<String> = us.iter().map(|(_, s)| s.clone()).collect();
    let mut found = snapshots(&state.store, None, &symbols, today).await?;
    Ok(us
        .into_iter()
        .filter_map(|(id, symbol)| found.remove(&symbol).map(|entry| (id, entry)))
        .collect())
}

/// O ativo da carteira da pessoa com este símbolo dos EUA.
pub(super) async fn held(
    state: &AppState,
    user: Uuid,
    symbol: &str,
) -> ApiResult<Option<(Uuid, AssetClass)>> {
    let wanted = sec_ticker(symbol);
    Ok(state
        .store
        .assets(&state.store.person_scope(user).await?)
        .await?
        .into_iter()
        .filter(|a| us_class(a.asset_class) && !a.listed_on_b3)
        .find(|a| a.symbol.as_deref().is_some_and(|s| sec_ticker(s) == wanted))
        .map(|a| (a.id, a.asset_class)))
}

/// `GET /market/assets/{symbol}/fundamentals?class=intl_stocks|us_reits`: a
/// seção Fundamentos de um papel dos EUA. Abrir pede a leitura da SEC (a
/// tarefa lê em até um minuto); até lá, `pending`.
pub async fn symbol_fundamentals(
    state: &AppState,
    user: Uuid,
    raw: &str,
) -> ApiResult<Json<SymbolFundamentalsDto>> {
    let symbol = valid_us_symbol(raw).ok_or_else(ApiError::not_found)?;
    let now = OffsetDateTime::now_utc();
    let today = today_in_brazil(now);
    state.store.request_sec_symbol(&symbol, now).await?;
    let entry = snapshots(
        &state.store,
        Some(state.quotes.as_ref()),
        std::slice::from_ref(&symbol),
        today,
    )
    .await?
    .remove(&symbol)
    .unwrap_or(UsEntry::Unsupported(Unsupported::Pending));
    let asset_id = held(state, user, &symbol)
        .await?
        .map_or(Uuid::nil(), |(id, _)| id);
    Ok(Json(SymbolFundamentalsDto {
        asset: asset_dto(asset_id, &symbol, &entry),
        rates: RatesDto {
            cdi_12m: state.store.cdi_12m(today).await?.map(CdiDto::from),
            real_rate: state.store.real_rate().await?.map(RealRateDto::from),
        },
    }))
}

#[derive(Debug, Serialize)]
pub struct PriceDto {
    #[serde(with = "decimal_out")]
    pub price: Decimal,
    pub currency: String,
    #[serde(with = "time::serde::rfc3339")]
    pub as_of: OffsetDateTime,
    #[serde(with = "decimal_out::option")]
    pub previous_close: Option<Decimal>,
    #[serde(with = "iso_date_option")]
    pub previous_date: Option<Date>,
    /// Fração (0,012 = +1,2%) sobre o fechamento anterior.
    #[serde(with = "decimal_out::option")]
    pub day_change: Option<Decimal>,
}

/// O cabeçalho da página de um papel dos EUA.
#[derive(Debug, Serialize)]
pub struct UsAssetDto {
    pub symbol: String,
    pub name: Option<String>,
    /// `intl_stocks` ou `us_reits` (o da carteira; senão, REIT pelo SIC 6798).
    pub class: AssetClass,
    pub sic_description: Option<String>,
    /// O estado da leitura da SEC: `null` com os fundamentos prontos.
    pub reason: Option<Unsupported>,
    pub asset_id: Option<Uuid>,
    pub now: Option<PriceDto>,
    pub usd_brl: Option<FxDto>,
}

/// `GET /market/us/{symbol}`: o nome, a classe e o preço de agora de um papel
/// dos EUA (a página de qualquer ativo); pede a leitura da SEC.
pub async fn asset(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(raw): ApiPath<String>,
) -> ApiResult<Json<UsAssetDto>> {
    let symbol = valid_us_symbol(&raw).ok_or_else(ApiError::not_found)?;
    let now = OffsetDateTime::now_utc();
    let today = today_in_brazil(now);
    state.store.request_sec_symbol(&symbol, now).await?;
    let entry = snapshots(
        &state.store,
        Some(state.quotes.as_ref()),
        std::slice::from_ref(&symbol),
        today,
    )
    .await?
    .remove(&symbol);
    let held = held(&state, user.id, &symbol).await?;
    let quote_symbol = Market::Us.quote_symbol(&symbol).unwrap_or_default();
    let mut stored = state
        .store
        .quotes(&[quote_symbol.clone(), USD_BRL.to_owned()])
        .await?;
    let mut quote = stored
        .remove(&quote_symbol)
        .filter(|q| q.price > Decimal::ZERO)
        .map(|q| (q.price, q.currency.clone(), q.as_of(), q.name.clone()));
    if quote.is_none() {
        if let Ok(q) = state.quotes.provider().quote(&quote_symbol).await {
            if q.price > Decimal::ZERO {
                quote = Some((q.price, q.currency, now, q.name));
            }
        }
    }
    if quote.is_none()
        && entry
            .as_ref()
            .is_none_or(|e| matches!(e, UsEntry::Unsupported(_)))
    {
        return Err(ApiError::not_found());
    }
    let usd_brl = stored
        .remove(USD_BRL)
        .filter(|q| q.price > Decimal::ZERO)
        .map(|q| FxDto {
            rate: q.price,
            as_of: q.as_of(),
        });
    let now_dto = match &quote {
        Some((price, currency, as_of, _)) => {
            let day = today_in_brazil(*as_of);
            let closes = state
                .store
                .price_series(
                    std::slice::from_ref(&quote_symbol),
                    day - time::Duration::days(10),
                    day,
                )
                .await?
                .remove(&quote_symbol)
                .unwrap_or_default();
            let previous = closes
                .iter()
                .filter(|(d, c)| *d < day && *c > Decimal::ZERO)
                .max_by_key(|(d, _)| *d)
                .copied();
            Some(PriceDto {
                price: *price,
                currency: currency.clone(),
                as_of: *as_of,
                previous_close: previous.map(|(_, c)| c),
                previous_date: previous.map(|(d, _)| d),
                day_change: previous
                    .and_then(|(_, c)| (price / c - Decimal::ONE).round_dp(6).into()),
            })
        }
        None => None,
    };
    let (name, sic, sic_description, reason) = match &entry {
        Some(UsEntry::Ready(s)) => (
            Some(s.company.filer.name.clone()),
            s.company.filer.sic.clone(),
            s.company.filer.sic_description.clone(),
            None,
        ),
        Some(UsEntry::Unsupported(r)) => (None, None, None, Some(*r)),
        None => (None, None, None, Some(Unsupported::Pending)),
    };
    let class = held
        .map(|(_, c)| c)
        .unwrap_or(if sic.as_deref() == Some(REIT_SIC) {
            AssetClass::UsReits
        } else {
            AssetClass::IntlStocks
        });
    Ok(Json(UsAssetDto {
        symbol,
        name: name.or_else(|| quote.and_then(|(_, _, _, n)| n)),
        class,
        sic_description,
        reason,
        asset_id: held.map(|(id, _)| id),
        now: now_dto,
        usd_brl,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn us_symbols_are_short_and_may_carry_a_class() {
        assert_eq!(valid_us_symbol(" o "), Some("O".to_owned()));
        assert_eq!(valid_us_symbol("brk-b"), Some("BRK-B".to_owned()));
        assert_eq!(valid_us_symbol("BRK.B"), Some("BRK.B".to_owned()));
        assert_eq!(valid_us_symbol(""), None);
        assert_eq!(valid_us_symbol("1ABC"), None);
        assert_eq!(valid_us_symbol("AAPL;DROP"), None);
        assert!(us_class(AssetClass::UsReits));
        assert!(!us_class(AssetClass::BrStocks));
    }
}
