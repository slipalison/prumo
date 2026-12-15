//! `GET /api/v1/fundamentals/history` (o histórico ano a ano de um símbolo) e
//! `GET /api/v1/fundamentals/holding` (o desconto de holding). Por símbolo,
//! não por ativo da carteira: a folha do ativo e a página de qualquer ativo
//! montam as mesmas seções. A regra está em
//! `domain::fundamentals::{history, holding}`; a junção, em
//! `crate::fundamentals::views`; o contrato, em `docs/api.md`.
//!
//! Toda medida é `{"value": número | null, "gap": motivo | null}`, como em
//! `GET /fundamentals`.

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

use super::dto::decimal_out;
use super::fundamentals::{FigureDto, FilingRefDto};
use super::{ApiQuery, AppState, CurrentUser};
use crate::compare::Sources;
use crate::domain::asset_class::AssetClass;
use crate::domain::fundamentals::{
    AnnualRow, CountedStake, DiscountGap, FundYear, MarketYear, OutsideStake, SharesBasis,
    StakeIssue, Template, Unsupported,
};
use crate::error::{ApiError, ApiResult};
use crate::fundamentals::views::{self, HistoryView, HoldingView};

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

fn sources(state: &AppState) -> Sources<'_> {
    Sources {
        store: &state.store,
        history: state.history.as_ref(),
        income: state.income.as_ref(),
        quotes: state.quotes.as_ref(),
    }
}

/// O símbolo como a B3 escreve (`WEGE3`, `KNRI11`): 4 a 12 letras e dígitos.
fn symbol_of(raw: &str) -> Result<String, ApiError> {
    let symbol = raw.trim().to_uppercase();
    let valid = (4..=12).contains(&symbol.len())
        && symbol
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    if valid {
        Ok(symbol)
    } else {
        Err(ApiError::validation(
            "O simbolo precisa ter de 4 a 12 letras e digitos (ex.: WEGE3).",
        ))
    }
}

#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    pub symbol: String,
    /// `br_stocks` (padrão) ou `br_reits`.
    pub class: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct HoldingQuery {
    pub symbol: String,
}

#[derive(Debug, Serialize)]
pub struct CompanyYearFiguresDto {
    #[serde(with = "iso_date")]
    pub period_start: Date,
    #[serde(with = "iso_date")]
    pub period_end: Date,
    pub source: FilingRefDto,
    pub template: Template,
    pub revenue: FigureDto,
    pub net_income: FigureDto,
    pub gross_margin: FigureDto,
    pub ebit_margin: FigureDto,
    pub net_margin: FigureDto,
    pub roe: FigureDto,
    pub roic: FigureDto,
    pub net_debt_to_ebitda: FigureDto,
    pub payout: FigureDto,
    /// O pregão do fechamento usado nos indicadores de mercado.
    #[serde(with = "iso_date_option")]
    pub price_date: Option<Date>,
    pub price: FigureDto,
    pub shares: FigureDto,
    pub market_cap: FigureDto,
    pub price_to_earnings: FigureDto,
    pub price_to_book: FigureDto,
    pub dividend_yield: FigureDto,
    pub ev_to_ebit: FigureDto,
}

#[derive(Debug, Serialize)]
pub struct CompanyYearDto {
    pub year: i32,
    /// `null`: a CVM não tem o exercício (um buraco na série).
    pub figures: Option<CompanyYearFiguresDto>,
    /// EUA: o fluxo de caixa livre, a recompra, o LPA diluído e o FFO do ano.
    pub us: Option<UsYearDto>,
}

/// O que só a SEC dá de um exercício.
#[derive(Debug, Serialize)]
pub struct UsYearDto {
    pub free_cash_flow: FigureDto,
    pub net_buyback: FigureDto,
    pub dividends_paid: FigureDto,
    pub diluted_eps: FigureDto,
    pub ffo: FigureDto,
    pub ffo_per_share: FigureDto,
    pub dividends_to_ffo: FigureDto,
    pub price_to_ffo: FigureDto,
}

impl CompanyYearDto {
    fn new(row: &AnnualRow, market: Option<&MarketYear>) -> Self {
        Self {
            year: row.year,
            figures: row
                .figures
                .as_ref()
                .zip(market)
                .map(|(f, m)| CompanyYearFiguresDto {
                    period_start: f.period_start,
                    period_end: f.period_end,
                    source: FilingRefDto::from(&f.source),
                    template: f.template,
                    revenue: f.revenue.into(),
                    net_income: f.net_income.into(),
                    gross_margin: f.gross_margin.into(),
                    ebit_margin: f.ebit_margin.into(),
                    net_margin: f.net_margin.into(),
                    roe: f.roe.into(),
                    roic: f.roic.into(),
                    net_debt_to_ebitda: f.net_debt_to_ebitda.into(),
                    payout: f.payout.into(),
                    price_date: m.price_date,
                    price: m.price.into(),
                    shares: m.shares.into(),
                    market_cap: m.market_cap.into(),
                    price_to_earnings: m.price_to_earnings.into(),
                    price_to_book: m.price_to_book.into(),
                    dividend_yield: m.dividend_yield.into(),
                    ev_to_ebit: m.ev_to_ebit.into(),
                }),
            us: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CompanyHistoryDto {
    /// `null` numa empresa dos EUA.
    pub cvm_code: Option<i32>,
    /// A moeda dos valores (`BRL` na B3; `USD` ou a do emissor estrangeiro).
    pub currency: String,
    /// REIT dos EUA: o FFO é o número principal (o P/L engana).
    pub reit: bool,
    pub name: String,
    pub template: Template,
    pub holding: bool,
    /// Com que ações o valor de mercado de cada ano foi contado.
    pub shares_basis: SharesBasis,
    #[serde(with = "decimal_out::option")]
    pub current_shares: Option<Decimal>,
    /// Do exercício mais velho ao mais novo, sem pular ano.
    pub years: Vec<CompanyYearDto>,
}

#[derive(Debug, Serialize)]
pub struct FundYearDto {
    pub year: i32,
    #[serde(with = "iso_date_option")]
    pub nav_reference_date: Option<Date>,
    pub nav_per_share: FigureDto,
    #[serde(with = "iso_date_option")]
    pub price_date: Option<Date>,
    pub price: FigureDto,
    pub price_to_book: FigureDto,
    pub dividends_per_share: FigureDto,
    pub dividend_yield: FigureDto,
    #[serde(with = "iso_date_option")]
    pub vacancy_reference_date: Option<Date>,
    pub vacancy: FigureDto,
}

impl From<&FundYear> for FundYearDto {
    fn from(y: &FundYear) -> Self {
        Self {
            year: y.year,
            nav_reference_date: y.nav_reference_date,
            nav_per_share: y.nav_per_share.into(),
            price_date: y.price_date,
            price: y.price.into(),
            price_to_book: y.price_to_book.into(),
            dividends_per_share: y.dividends_per_share.into(),
            dividend_yield: y.dividend_yield.into(),
            vacancy_reference_date: y.vacancy_reference_date,
            vacancy: y.vacancy.into(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct FundHistoryDto {
    pub cnpj: String,
    pub name: String,
    /// Os anos fechados, do mais velho ao mais novo.
    pub years: Vec<FundYearDto>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryKind {
    Company,
    Fund,
    Unsupported,
}

#[derive(Debug, Serialize)]
pub struct HistoryDto {
    pub symbol: String,
    pub kind: HistoryKind,
    pub company: Option<CompanyHistoryDto>,
    pub fund: Option<FundHistoryDto>,
    pub reason: Option<Unsupported>,
}

pub async fn history(
    State(state): State<AppState>,
    _user: CurrentUser,
    ApiQuery(query): ApiQuery<HistoryQuery>,
) -> ApiResult<Json<HistoryDto>> {
    let class = match query.class.as_deref() {
        None => AssetClass::BrStocks,
        Some(raw) => AssetClass::parse(raw).ok_or_else(|| {
            ApiError::validation("Classe desconhecida (use br_stocks ou br_reits).")
        })?,
    };
    let now = OffsetDateTime::now_utc();
    Ok(Json(
        history_of(&sources(&state), &query.symbol, class, now).await?,
    ))
}

/// O histórico ano a ano de um símbolo da classe dada, como a rota o monta: a
/// conta que a página do ativo e o MCP (`get_results` com `symbol`) leem.
pub async fn history_of(
    sources: &Sources<'_>,
    raw: &str,
    class: AssetClass,
    now: OffsetDateTime,
) -> ApiResult<HistoryDto> {
    if super::us_fundamentals::us_class(class) {
        return us_history(sources, raw, now).await;
    }
    let symbol = symbol_of(raw)?;
    let view = views::history(sources, &symbol, class, now).await?;
    let mut dto = HistoryDto {
        symbol,
        kind: HistoryKind::Unsupported,
        company: None,
        fund: None,
        reason: None,
    };
    match view {
        HistoryView::Company(c) => {
            dto.kind = HistoryKind::Company;
            dto.company = Some(CompanyHistoryDto {
                cvm_code: Some(c.cvm_code),
                currency: "BRL".to_owned(),
                reit: false,
                name: c.name.clone(),
                template: c.template,
                holding: c.holding,
                shares_basis: c.shares_basis,
                current_shares: c.current_shares,
                years: c
                    .years
                    .iter()
                    .map(|(row, market)| CompanyYearDto::new(row, market.as_ref()))
                    .collect(),
            });
        }
        HistoryView::Fund(f) => {
            dto.kind = HistoryKind::Fund;
            dto.fund = Some(FundHistoryDto {
                cnpj: f.cnpj.clone(),
                name: f.name.clone(),
                years: f.years.iter().map(FundYearDto::from).collect(),
            });
        }
        HistoryView::Unsupported(reason) => dto.reason = Some(reason),
    }
    Ok(dto)
}

#[derive(Debug, Serialize)]
pub struct CountedStakeDto {
    pub investee_cnpj: String,
    pub name: String,
    #[serde(with = "decimal_out::option")]
    pub declared_percent: Option<Decimal>,
    #[serde(with = "decimal_out")]
    pub counted_percent: Decimal,
    #[serde(with = "decimal_out")]
    pub common: Decimal,
    #[serde(with = "decimal_out")]
    pub preferred: Decimal,
    pub common_ticker: Option<String>,
    pub preferred_ticker: Option<String>,
    #[serde(with = "decimal_out::option")]
    pub common_price: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub preferred_price: Option<Decimal>,
    #[serde(with = "decimal_out")]
    pub value: Decimal,
    #[serde(with = "decimal_out")]
    pub weight: Decimal,
    pub via: Vec<String>,
    #[serde(with = "iso_date_option")]
    pub changed_on: Option<Date>,
}

impl From<&CountedStake> for CountedStakeDto {
    fn from(c: &CountedStake) -> Self {
        Self {
            investee_cnpj: c.investee_cnpj.clone(),
            name: c.name.clone(),
            declared_percent: c.declared_percent,
            counted_percent: c.counted_percent,
            common: c.common,
            preferred: c.preferred,
            common_ticker: c.common_ticker.clone(),
            preferred_ticker: c.preferred_ticker.clone(),
            common_price: c.common_price,
            preferred_price: c.preferred_price,
            value: c.value,
            weight: c.weight,
            via: c.via.clone(),
            changed_on: c.changed_on,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct OutsideStakeDto {
    pub investee_cnpj: String,
    pub name: String,
    #[serde(with = "decimal_out::option")]
    pub declared_percent: Option<Decimal>,
    pub issue: StakeIssue,
}

impl From<&OutsideStake> for OutsideStakeDto {
    fn from(o: &OutsideStake) -> Self {
        Self {
            investee_cnpj: o.investee_cnpj.clone(),
            name: o.name.clone(),
            declared_percent: o.declared_percent,
            issue: o.issue,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct HoldingDiscountDto {
    pub name: String,
    /// A data de referência do Formulário de Referência das participações.
    #[serde(with = "iso_date_option")]
    pub stakes_reference: Option<Date>,
    #[serde(with = "decimal_out::option")]
    pub holding_value: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub stakes_value: Option<Decimal>,
    /// `1 − holding ÷ participações`, em fração; `null` com `gap`.
    #[serde(with = "decimal_out::option")]
    pub discount: Option<Decimal>,
    pub gap: Option<DiscountGap>,
    pub counted: Vec<CountedStakeDto>,
    pub outside: Vec<OutsideStakeDto>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HoldingKind {
    Holding,
    NotHolding,
    Unsupported,
}

#[derive(Debug, Serialize)]
pub struct HoldingDto {
    pub symbol: String,
    pub kind: HoldingKind,
    pub holding: Option<HoldingDiscountDto>,
    pub reason: Option<Unsupported>,
}

pub async fn holding(
    State(state): State<AppState>,
    _user: CurrentUser,
    ApiQuery(query): ApiQuery<HoldingQuery>,
) -> ApiResult<Json<HoldingDto>> {
    Ok(Json(holding_of(&sources(&state), &query.symbol).await?))
}

/// O desconto de holding de um símbolo, como a rota o monta (a página do ativo
/// e o MCP leem o mesmo).
pub async fn holding_of(sources: &Sources<'_>, raw: &str) -> ApiResult<HoldingDto> {
    let symbol = symbol_of(raw)?;
    let view = views::holding(sources, &symbol).await?;
    let (kind, holding, reason) = match view {
        HoldingView::Holding {
            name,
            discount,
            stakes_reference,
        } => (
            HoldingKind::Holding,
            Some(HoldingDiscountDto {
                name,
                stakes_reference,
                holding_value: discount.holding_value,
                stakes_value: discount.stakes_value,
                discount: discount.discount,
                gap: discount.gap,
                counted: discount.counted.iter().map(CountedStakeDto::from).collect(),
                outside: discount.outside.iter().map(OutsideStakeDto::from).collect(),
            }),
            None,
        ),
        HoldingView::NotHolding => (HoldingKind::NotHolding, None, None),
        HoldingView::Unsupported(reason) => (HoldingKind::Unsupported, None, Some(reason)),
    };
    Ok(HoldingDto {
        symbol,
        kind,
        holding,
        reason,
    })
}

/// O histórico ano a ano de um papel dos EUA (a SEC), no mesmo formato.
async fn us_history(
    sources: &Sources<'_>,
    raw: &str,
    now: OffsetDateTime,
) -> ApiResult<HistoryDto> {
    use crate::sec::views::{self as us_views, UsEntry};
    let symbol = super::us_fundamentals::valid_us_symbol(raw).ok_or_else(|| {
        ApiError::validation("O simbolo precisa ter de 1 a 12 letras, digitos, ponto ou hifen.")
    })?;
    sources.store.request_sec_symbol(&symbol, now).await?;
    let today = crate::domain::income::today_in_brazil(now);
    let entry = us_views::snapshots(
        sources.store,
        Some(sources.quotes),
        std::slice::from_ref(&symbol),
        today,
    )
    .await?
    .remove(&symbol)
    .unwrap_or(UsEntry::Unsupported(Unsupported::Pending));
    let mut dto = HistoryDto {
        symbol: symbol.clone(),
        kind: HistoryKind::Unsupported,
        company: None,
        fund: None,
        reason: None,
    };
    match entry {
        UsEntry::Unsupported(reason) => dto.reason = Some(reason),
        UsEntry::Ready(snapshot) => {
            let years = us_views::history(sources, &snapshot, &symbol, now).await?;
            let c = &snapshot.company;
            dto.kind = HistoryKind::Company;
            dto.company = Some(CompanyHistoryDto {
                cvm_code: None,
                currency: c.currency.clone(),
                reit: c.reit,
                name: c.filer.name.clone(),
                template: c.metrics.template,
                holding: false,
                shares_basis: SharesBasis::CoverOfEachYear,
                current_shares: c.shares.current,
                years: years
                    .iter()
                    .map(|y| {
                        let mut row = CompanyYearDto::new(&y.row, y.market.as_ref());
                        row.us = y.extra.as_ref().map(|e| {
                            let ffo = e.ffo.as_ref();
                            let missing = || {
                                crate::domain::fundamentals::Figure::missing(
                                    crate::domain::fundamentals::Gap::NotReported,
                                )
                            };
                            UsYearDto {
                                free_cash_flow: e.free_cash_flow.into(),
                                net_buyback: e.net_buyback.into(),
                                dividends_paid: e.dividends_paid.into(),
                                diluted_eps: e.diluted_eps.into(),
                                ffo: ffo.map_or_else(missing, |f| f.value).into(),
                                ffo_per_share: ffo.map_or_else(missing, |f| f.per_share).into(),
                                dividends_to_ffo: ffo
                                    .map_or_else(missing, |f| f.dividends_to_ffo)
                                    .into(),
                                price_to_ffo: y.price_to_ffo.into(),
                            }
                        });
                        row
                    })
                    .collect(),
            });
        }
    }
    Ok(dto)
}
