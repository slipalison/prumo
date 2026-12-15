//! As referências de preço de **qualquer** papel, para a página do ativo: o da
//! B3 (`GET /market/assets/{symbol}/references`) e o dos EUA
//! (`GET /market/us/{symbol}/references`). A conta é a mesma da Análise
//! (`crate::ceiling` e `domain::analysis::{references, fund_references}`),
//! agora com as entradas abertas (as cinco janelas do Bazin, o LPA e o VPA do
//! Graham, o patrimônio e as cotas do VP) e o motivo de cada falta. É só
//! informação: o teto segue escolha da pessoa e nada aqui o preenche.
//! Contrato em `docs/api.md` ("Página do ativo: cadastro e referências de
//! preço").

use std::sync::Arc;

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::Serialize;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::dto::decimal_out;
use super::market::{marks, priced, valid_symbol};
use super::references::{day, CeilingDto, CompositionDto, MarketDto, TargetDto};
use super::us_fundamentals::{held as held_us, valid_us_symbol, FxDto};
use super::{ApiPath, AppState, CurrentUser};
use crate::ceiling::{self, family, references_of, ReferenceContext, Subject};
use crate::domain::analysis::fund_references::FundReferences;
use crate::domain::analysis::references::{
    bazin, bazin_windows, graham_of, BazinWindow, PriceReferences, ReferenceGap,
};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::ceiling::{AssetReferences, Ceiling, CeilingChoice};
use crate::domain::fundamentals::us::{sec_ticker, UsCompany, REIT_SIC};
use crate::domain::fundamentals::{AssetFundamentals, Gap, Unsupported};
use crate::domain::income::{today_in_brazil, DividendPoint};
use crate::domain::market::Kind;
use crate::domain::portfolio::Scope;
use crate::domain::sector::reference_key;
use crate::error::{ApiError, ApiResult};
use crate::income::{payer_symbol, IncomeService};
use crate::market::probe_asset;
use crate::sec::views::{snapshots, UsEntry, USD_BRL};
use crate::service::QuoteService;
use crate::store::{Asset, Store, StoreError};

/// O fator do Graham (√(22,5 × LPA × VPA)).
const GRAHAM_FACTOR: Decimal = Decimal::from_parts(225, 0, 0, false, 1);

/// Uma janela de 12 meses do Bazin; `amount` `null` = fora da média.
#[derive(Debug, Serialize, PartialEq)]
pub struct WindowDto {
    pub from: String,
    pub to: String,
    #[serde(with = "decimal_out::option")]
    pub amount: Option<Decimal>,
}

impl From<BazinWindow> for WindowDto {
    fn from(w: BazinWindow) -> Self {
        Self {
            from: day(w.from),
            to: day(w.to),
            amount: w.amount.map(|a| a.normalize()),
        }
    }
}

/// O Bazin com a conta aberta.
#[derive(Debug, Serialize, PartialEq)]
pub struct OpenBazinDto {
    #[serde(with = "decimal_out::option")]
    pub value: Option<Decimal>,
    pub gap: Option<ReferenceGap>,
    #[serde(with = "decimal_out::option")]
    pub annual_average: Option<Decimal>,
    pub years: Option<u32>,
    /// O rendimento-alvo que entrou, em % ao ano.
    #[serde(with = "decimal_out")]
    pub target_yield: Decimal,
    pub windows: Vec<WindowDto>,
}

/// O Graham com as entradas, mesmo quando o valor não sai.
#[derive(Debug, Serialize, PartialEq)]
pub struct OpenGrahamDto {
    #[serde(with = "decimal_out::option")]
    pub value: Option<Decimal>,
    pub gap: Option<ReferenceGap>,
    #[serde(with = "decimal_out")]
    pub factor: Decimal,
    #[serde(with = "decimal_out::option")]
    pub eps: Option<Decimal>,
    /// Só nos EUA: `ttm` ou `annual`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eps_basis: Option<&'static str>,
    #[serde(with = "decimal_out::option")]
    pub bvps: Option<Decimal>,
    pub period_end: Option<String>,
    #[serde(with = "decimal_out::option")]
    pub shares: Option<Decimal>,
}

/// "Pelas duas": o menor, e de qual método saiu.
#[derive(Debug, Serialize, PartialEq)]
pub struct CombinedDto {
    #[serde(with = "decimal_out::option")]
    pub value: Option<Decimal>,
    pub gap: Option<ReferenceGap>,
    pub source: Option<&'static str>,
}

impl CombinedDto {
    /// O menor de `first` e `second` (o primeiro vence o empate).
    fn of(
        result: Result<Decimal, ReferenceGap>,
        first: (&'static str, Option<Decimal>),
        second: (&'static str, Option<Decimal>),
    ) -> Self {
        let source = result.ok().and_then(|value| {
            [first, second]
                .into_iter()
                .find(|(_, v)| *v == Some(value))
                .map(|(name, _)| name)
        });
        Self {
            value: result.ok(),
            gap: result.err(),
            source,
        }
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct StockBlockDto {
    pub bazin: OpenBazinDto,
    pub graham: OpenGrahamDto,
    pub combined: CombinedDto,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct NavDto {
    #[serde(with = "decimal_out::option")]
    pub value: Option<Decimal>,
    pub gap: Option<ReferenceGap>,
    #[serde(with = "decimal_out::option")]
    pub net_assets: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub shares: Option<Decimal>,
    pub as_of: Option<String>,
    /// Preço ÷ VP; `null` sem preço ou sem VP.
    #[serde(with = "decimal_out::option")]
    pub price_to_book: Option<Decimal>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct OpenFundYieldDto {
    #[serde(with = "decimal_out::option")]
    pub value: Option<Decimal>,
    pub gap: Option<ReferenceGap>,
    #[serde(with = "decimal_out::option")]
    pub dividends_12m: Option<Decimal>,
    pub target: Option<TargetDto>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct FundBlockDto {
    pub fund_type: Option<crate::domain::sector::FundType>,
    pub composition: Option<CompositionDto>,
    pub nav: NavDto,
    pub fund_yield: OpenFundYieldDto,
    pub combined: CombinedDto,
}

/// `GET /market/assets/{symbol}/references`.
#[derive(Debug, Serialize)]
pub struct B3ReferencesDto {
    pub symbol: String,
    pub kind: Kind,
    pub family: &'static str,
    pub currency: &'static str,
    #[serde(with = "decimal_out::option")]
    pub price: Option<Decimal>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub price_as_of: Option<OffsetDateTime>,
    #[serde(with = "decimal_out")]
    pub bazin_yield: Decimal,
    pub in_portfolio: bool,
    pub asset_id: Option<Uuid>,
    pub ceiling: Option<CeilingDto>,
    pub stock: Option<StockBlockDto>,
    pub fund: Option<FundBlockDto>,
    pub market: MarketDto,
}

/// `GET /market/us/{symbol}/references`.
#[derive(Debug, Serialize)]
pub struct UsReferencesDto {
    pub symbol: String,
    pub class: AssetClass,
    pub currency: &'static str,
    #[serde(with = "decimal_out::option")]
    pub price: Option<Decimal>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub price_as_of: Option<OffsetDateTime>,
    pub usd_brl: Option<FxDto>,
    #[serde(with = "decimal_out")]
    pub bazin_yield_us: Decimal,
    pub in_portfolio: bool,
    pub asset_id: Option<Uuid>,
    pub ceiling: Option<CeilingDto>,
    pub sec_reason: Option<Unsupported>,
    pub bazin: OpenBazinDto,
    pub graham: OpenGrahamDto,
    pub combined: CombinedDto,
}

/// O histórico de dividendos de um símbolo do provedor (`FORT3.SA`, `AAPL`)
/// na moeda pedida, e se ainda não foi lido (nem achado, nem dado como
/// ausente pelo provedor).
struct Dividends {
    points: Option<Vec<DividendPoint>>,
    pending: bool,
}

async fn dividends(
    store: &Store,
    provider_symbol: Option<&str>,
    currency: &str,
) -> Result<Dividends, StoreError> {
    let Some(symbol) = provider_symbol else {
        return Ok(Dividends {
            points: None,
            pending: false,
        });
    };
    let wanted = [symbol.to_owned()];
    let cache = store.dividend_cache(&wanted).await?;
    let cached = cache.get(symbol);
    let pending = cached.is_none() && store.dividend_misses(&wanted).await?.is_empty();
    let points = cached.filter(|c| c.currency == currency).map(|c| {
        c.events
            .iter()
            .map(|e| DividendPoint {
                ex_date: e.ex_date,
                amount: e.amount,
            })
            .collect()
    });
    Ok(Dividends { points, pending })
}

/// "Sem dividendo" vira "ainda não lido" enquanto o histórico não chegou.
fn pending_dividends<T>(result: Result<T, ReferenceGap>, pending: bool) -> Result<T, ReferenceGap> {
    match result {
        Err(ReferenceGap::NoDividends) if pending => Err(ReferenceGap::DividendsPending),
        other => other,
    }
}

/// "Sem fundamentos" vira "ainda não lidos" quando a fonte ainda busca.
fn pending_fundamentals<T>(
    result: Result<T, ReferenceGap>,
    fundamentals: Option<&AssetFundamentals>,
) -> Result<T, ReferenceGap> {
    match (result, fundamentals) {
        (
            Err(ReferenceGap::NoFundamentals),
            Some(AssetFundamentals::Unsupported(Unsupported::Pending)),
        ) => Err(ReferenceGap::FundamentalsPending),
        (other, _) => other,
    }
}

fn open_bazin(
    result: Result<crate::domain::analysis::references::Bazin, ReferenceGap>,
    target_yield: Decimal,
    windows: Vec<BazinWindow>,
) -> OpenBazinDto {
    let found = result.ok();
    OpenBazinDto {
        value: found.map(|b| b.price),
        gap: result.err(),
        annual_average: found.map(|b| b.annual_average.round_dp(6).normalize()),
        years: found.map(|b| b.years),
        target_yield: target_yield.normalize(),
        windows: windows.into_iter().map(WindowDto::from).collect(),
    }
}

/// O bloco das ações da B3: os números de [`PriceReferences`] (a mesma conta
/// da Análise, com a unit sem Graham) com as entradas e os motivos de leitura
/// pendente.
fn stock_block(
    refs: &PriceReferences,
    fundamentals: Option<&AssetFundamentals>,
    dividends: &Dividends,
    ctx: &ReferenceContext,
    today: Date,
) -> StockBlockDto {
    let bazin_result = pending_dividends(refs.bazin, dividends.pending);
    let graham_result = pending_fundamentals(refs.graham, fundamentals);
    let refined = PriceReferences {
        bazin: bazin_result,
        graham: graham_result,
    };
    let windows = bazin_windows(dividends.points.as_deref().unwrap_or_default(), today);
    let metrics = match fundamentals {
        Some(AssetFundamentals::Company(m)) => Some(m.as_ref()),
        _ => None,
    };
    StockBlockDto {
        bazin: open_bazin(bazin_result, ctx.bazin_yield, windows),
        graham: OpenGrahamDto {
            value: graham_result.ok(),
            gap: graham_result.err(),
            factor: GRAHAM_FACTOR,
            eps: metrics.and_then(|m| m.earnings_per_share.value()),
            eps_basis: None,
            bvps: metrics.and_then(|m| m.book_value_per_share.value()),
            period_end: metrics
                .and_then(|m| m.trailing.as_ref())
                .map(|t| day(t.period_end)),
            shares: metrics.and_then(|m| m.shares),
        },
        combined: CombinedDto::of(
            refined.combined(),
            ("bazin", bazin_result.ok().map(|b| b.price)),
            ("graham", graham_result.ok()),
        ),
    }
}

fn fund_block(
    refs: &FundReferences,
    fundamentals: Option<&AssetFundamentals>,
    dividends: &Dividends,
    price: Option<Decimal>,
) -> FundBlockDto {
    let nav = pending_fundamentals(refs.nav, fundamentals);
    let fund_yield = pending_dividends(refs.fund_yield, dividends.pending);
    let refined = FundReferences {
        nav,
        fund_yield,
        ..*refs
    };
    let metrics = match fundamentals {
        Some(AssetFundamentals::Fund(m)) => Some(m.as_ref()),
        _ => None,
    };
    let found = fund_yield.ok();
    FundBlockDto {
        fund_type: refs.fund_type,
        composition: refs.composition.map(CompositionDto::from),
        nav: NavDto {
            value: nav.ok(),
            gap: nav.err(),
            net_assets: metrics.and_then(|m| m.net_assets.value()),
            shares: metrics.and_then(|m| m.shares.value()),
            as_of: metrics.map(|m| day(m.reference_date)),
            price_to_book: price
                .zip(nav.ok())
                .filter(|(_, v)| *v > Decimal::ZERO)
                .map(|(p, v)| (p / v).round_dp(4).normalize()),
        },
        fund_yield: OpenFundYieldDto {
            value: found.map(|y| y.price),
            gap: fund_yield.err(),
            dividends_12m: found.map(|y| y.dividends_12m.round_dp(6).normalize()),
            target: found.map(|y| TargetDto::from(y.target)),
        },
        combined: CombinedDto::of(
            refined.combined(),
            ("nav", nav.ok()),
            ("fund_yield", found.map(|y| y.price)),
        ),
    }
}

/// O ativo da carteira do prefixo com o símbolo (só numa carteira: em
/// "Todas" o teto é de cada uma).
async fn in_scope<F>(store: &Store, scope: &Scope, matches: F) -> Result<Option<Asset>, StoreError>
where
    F: Fn(&Asset) -> bool,
{
    let Some(portfolio) = scope.one() else {
        return Ok(None);
    };
    Ok(store
        .assets(&Scope::One(portfolio))
        .await?
        .into_iter()
        .find(|a| matches(a)))
}

/// `GET /market/assets/{symbol}/references`: as referências de um papel do
/// universo da B3 (`404` fora dele).
pub async fn b3_references(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiPath(raw): ApiPath<String>,
) -> ApiResult<Json<B3ReferencesDto>> {
    let sources = ReferenceSources::of(&state);
    Ok(Json(
        b3_references_of(&sources, user.id, &scope, &raw).await?,
    ))
}

/// O que as referências de preço leem: o banco, as cotações (a do papel dos
/// EUA fora da carteira vem do provedor na hora) e os proventos (o histórico
/// que falta é pedido).
pub struct ReferenceSources<'a> {
    pub store: &'a Store,
    pub quotes: &'a QuoteService,
    pub income: &'a Arc<IncomeService>,
}

impl<'a> ReferenceSources<'a> {
    fn of(state: &'a AppState) -> Self {
        Self {
            store: &state.store,
            quotes: state.quotes.as_ref(),
            income: &state.income,
        }
    }
}

/// As referências de um papel do universo da B3, como a rota as monta (a
/// página do ativo e o MCP, `get_asset_profile`, leem o mesmo).
pub async fn b3_references_of(
    sources: &ReferenceSources<'_>,
    user: Uuid,
    scope: &Scope,
    raw: &str,
) -> ApiResult<B3ReferencesDto> {
    let store = sources.store;
    let symbol = valid_symbol(raw)?;
    let row = store
        .market_screen_rows(std::slice::from_ref(&symbol))
        .await?
        .remove(&symbol)
        .ok_or_else(ApiError::not_found)?;
    let kind = row.kind;
    let (row, now) = priced(store, vec![row])
        .await?
        .pop()
        .ok_or_else(ApiError::internal)?;
    let price = (row.price > Decimal::ZERO).then_some(row.price);
    let today = today_in_brazil(OffsetDateTime::now_utc());
    let ctx = ceiling::context(store, user, today).await?;

    let probe = probe_asset(&symbol, kind);
    let held = in_scope(store, scope, |a| {
        a.listed_on_b3
            && a.symbol
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(&symbol))
            && family(a) == family(&probe)
    })
    .await?;
    let subject_asset = held.as_ref().unwrap_or(&probe);
    let sector = match reference_key(subject_asset.asset_class, &symbol) {
        Some(key) => store
            .sector_reference(std::slice::from_ref(&key))
            .await?
            .remove(&key),
        None => None,
    };
    let subject = Subject {
        asset: subject_asset,
        sector: sector.as_ref(),
    };
    let fundamentals = store.fundamentals_for_assets(&[subject_asset]).await?;
    let found = references_of(store, &ctx, &[subject], today, &fundamentals)
        .await?
        .remove(&subject_asset.id)
        .ok_or_else(ApiError::not_found)?;
    let provider = Market::B3.quote_symbol(&symbol);
    let dividends = dividends(store, provider.as_deref(), "BRL").await?;
    if dividends.pending {
        sources.income.prefetch(Market::B3, Some(&symbol));
    }
    let facts = fundamentals.get(&symbol);
    let (_, in_portfolio) = marks(store, user).await?;
    let (stock, fund, family_name) = match &found {
        AssetReferences::Stock(refs) => (
            Some(stock_block(refs, facts, &dividends, &ctx, today)),
            None,
            "stock",
        ),
        AssetReferences::Fund(refs) => (
            None,
            Some(fund_block(refs, facts, &dividends, price)),
            "fund",
        ),
    };
    Ok(B3ReferencesDto {
        asset_id: in_portfolio.get(&symbol).copied(),
        in_portfolio: in_portfolio.contains_key(&symbol),
        // O teto com os números da Análise (sem os motivos refinados acima).
        ceiling: held.as_ref().and_then(|a| {
            CeilingDto::of(crate::domain::ceiling::effective(a.ceiling, Some(&found)))
        }),
        symbol,
        kind,
        family: family_name,
        currency: "BRL",
        price,
        price_as_of: price.map(|_| now.as_of),
        bazin_yield: ctx.bazin_yield.normalize(),
        stock,
        fund,
        market: MarketDto::from(&ctx),
    })
}

/// A cotação de agora de um símbolo do provedor (o papel dos EUA, o câmbio): a
/// guardada; sem ela (papel fora da carteira), a do provedor agora, sem gravar.
async fn us_price(
    sources: &ReferenceSources<'_>,
    quote_symbol: &str,
) -> Result<Option<(Decimal, String, OffsetDateTime)>, StoreError> {
    let stored = sources
        .store
        .quotes(std::slice::from_ref(&quote_symbol.to_owned()))
        .await?
        .remove(quote_symbol)
        .filter(|q| q.price > Decimal::ZERO)
        .map(|q| (q.price, q.currency.clone(), q.as_of()));
    if stored.is_some() {
        return Ok(stored);
    }
    Ok(match sources.quotes.provider().quote(quote_symbol).await {
        Ok(q) if q.price > Decimal::ZERO => Some((q.price, q.currency, OffsetDateTime::now_utc())),
        _ => None,
    })
}

/// O LPA diluído do Graham dos EUA e a base: o lucro dos 12 meses ÷ as ações
/// diluídas médias do trimestre mais novo (`ttm`), ou, sem isso, o LPA
/// diluído do último 10-K como a empresa reporta (`annual`).
fn us_eps(company: &UsCompany) -> Option<(Decimal, &'static str)> {
    let ttm = company
        .metrics
        .trailing
        .as_ref()
        .and_then(|t| t.net_income.value())
        .zip(
            company
                .trailing
                .as_ref()
                .and_then(|t| t.diluted_shares.value()),
        )
        .filter(|(_, shares)| *shares > Decimal::ZERO)
        .map(|(income, shares)| ((income / shares).round_dp(4).normalize(), "ttm"));
    ttm.or_else(|| {
        company
            .history
            .iter()
            .rev()
            .find_map(|(_, extra)| extra.as_ref()?.diluted_eps.value())
            .map(|eps| (eps.normalize(), "annual"))
    })
}

/// O Graham dos EUA com as entradas. REIT: a linha fica, com o porquê.
fn us_graham(entry: Option<&UsEntry>, reit: bool) -> OpenGrahamDto {
    let company = match entry {
        Some(UsEntry::Ready(snapshot)) => Some(&snapshot.company),
        _ => None,
    };
    let eps = company.and_then(us_eps);
    let bvps = company.and_then(|c| c.metrics.book_value_per_share.value());
    // REIT primeiro: o motivo vale com ou sem a SEC lida.
    let result = match (company, entry) {
        _ if reit => Err(ReferenceGap::NotForReit),
        (_, None) | (None, Some(UsEntry::Unsupported(Unsupported::Pending))) => {
            Err(ReferenceGap::FundamentalsPending)
        }
        (None, _) => Err(ReferenceGap::NoFundamentals),
        (Some(c), _) => match c.shares.gap {
            Some(Gap::ForeignIssuer) => Err(ReferenceGap::ForeignIssuer),
            Some(Gap::ShareClasses) => Err(ReferenceGap::ShareClasses),
            Some(_) => Err(ReferenceGap::NoFundamentals),
            None => graham_of(eps.map(|(v, _)| v), bvps),
        },
    };
    OpenGrahamDto {
        value: result.ok(),
        gap: result.err(),
        factor: GRAHAM_FACTOR,
        eps: eps.map(|(v, _)| v),
        eps_basis: Some(eps.map_or("ttm", |(_, basis)| basis)),
        bvps: bvps.map(|v| v.round_dp(4).normalize()),
        period_end: company
            .and_then(|c| c.metrics.trailing.as_ref())
            .map(|t| day(t.period_end)),
        shares: company.and_then(|c| c.shares.current),
    }
}

/// `GET /market/us/{symbol}/references`: as referências de uma ação ou REIT
/// dos EUA, em dólar. Pede a leitura da SEC, como `GET /market/us/{symbol}`.
pub async fn us_references(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiPath(raw): ApiPath<String>,
) -> ApiResult<Json<UsReferencesDto>> {
    let sources = ReferenceSources::of(&state);
    Ok(Json(
        us_references_of(&sources, user.id, &scope, &raw).await?,
    ))
}

/// As referências de uma ação ou REIT dos EUA, como a rota as monta (a página
/// do ativo e o MCP, `get_asset_profile`, leem o mesmo).
pub async fn us_references_of(
    sources: &ReferenceSources<'_>,
    user: Uuid,
    scope: &Scope,
    raw: &str,
) -> ApiResult<UsReferencesDto> {
    let store = sources.store;
    let symbol = valid_us_symbol(raw).ok_or_else(ApiError::not_found)?;
    let now = OffsetDateTime::now_utc();
    let today = today_in_brazil(now);
    store.request_sec_symbol(&symbol, now).await?;
    let entry = snapshots(
        store,
        Some(sources.quotes),
        std::slice::from_ref(&symbol),
        today,
    )
    .await?
    .remove(&symbol);
    let quote_symbol = Market::Us.quote_symbol(&symbol).unwrap_or_default();
    let quote = us_price(sources, &quote_symbol).await?;
    if quote.is_none() && !matches!(entry, Some(UsEntry::Ready(_))) {
        return Err(ApiError::not_found());
    }
    let (price, price_as_of) = match &quote {
        Some((p, currency, at)) if currency == "USD" => (Some(*p), Some(*at)),
        _ => (None, None),
    };
    // O câmbio guardado; sem ele, o do provedor agora (como o preço).
    let usd_brl = us_price(sources, USD_BRL)
        .await?
        .map(|(rate, _, as_of)| FxDto { rate, as_of });
    let held = held_us(store, user, &symbol).await?;
    let sic = match &entry {
        Some(UsEntry::Ready(s)) => s.company.filer.sic.clone(),
        _ => None,
    };
    let class = held
        .map(|(_, c)| c)
        .unwrap_or(if sic.as_deref() == Some(REIT_SIC) {
            AssetClass::UsReits
        } else {
            AssetClass::IntlStocks
        });
    let reit = class == AssetClass::UsReits;
    let ctx = ceiling::context(store, user, today).await?;

    let provider = payer_symbol(Market::Us, Some(&symbol));
    let dividends = dividends(store, provider.as_deref(), "USD").await?;
    if dividends.pending {
        sources.income.prefetch(Market::Us, Some(&symbol));
    }
    let points = dividends.points.as_deref().unwrap_or_default();
    let bazin_result = pending_dividends(
        bazin(points, today, ctx.bazin_yield_us).ok_or(ReferenceGap::NoDividends),
        dividends.pending,
    );
    let graham = us_graham(entry.as_ref(), reit);
    let graham_result = graham
        .value
        .ok_or(graham.gap.unwrap_or(ReferenceGap::NoFundamentals));
    let combined = PriceReferences {
        bazin: bazin_result,
        graham: graham_result,
    }
    .combined();

    let wanted = sec_ticker(&symbol);
    let in_scope_asset = in_scope(store, scope, |a| {
        !a.listed_on_b3
            && matches!(a.asset_class, AssetClass::IntlStocks | AssetClass::UsReits)
            && a.symbol.as_deref().is_some_and(|s| sec_ticker(s) == wanted)
    })
    .await?;
    // Nos EUA o teto é só por valor próprio: não há referência a carregar.
    let ceiling = in_scope_asset
        .map(|a| a.ceiling)
        .filter(|choice| *choice != CeilingChoice::None)
        .map(|choice| crate::domain::ceiling::effective(choice, None))
        .and_then(|c: Ceiling| CeilingDto::of(c));
    let sec_reason = match &entry {
        Some(UsEntry::Ready(_)) => None,
        Some(UsEntry::Unsupported(reason)) => Some(*reason),
        None => Some(Unsupported::Pending),
    };
    Ok(UsReferencesDto {
        symbol,
        class,
        currency: "USD",
        price,
        price_as_of,
        usd_brl,
        bazin_yield_us: ctx.bazin_yield_us.normalize(),
        in_portfolio: held.is_some(),
        asset_id: held.map(|(id, _)| id),
        ceiling,
        sec_reason,
        bazin: open_bazin(
            bazin_result,
            ctx.bazin_yield_us,
            bazin_windows(points, today),
        ),
        graham,
        combined: CombinedDto::of(
            combined,
            ("bazin", bazin_result.ok().map(|b| b.price)),
            ("graham", graham_result.ok()),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn combined_names_the_method_that_gave_the_smaller_value() {
        let both = CombinedDto::of(
            Ok(dec!(10)),
            ("bazin", Some(dec!(10))),
            ("graham", Some(dec!(12))),
        );
        assert_eq!(both.source, Some("bazin"));
        let graham = CombinedDto::of(
            Ok(dec!(8)),
            ("bazin", Some(dec!(10))),
            ("graham", Some(dec!(8))),
        );
        assert_eq!(graham.source, Some("graham"));
        let none = CombinedDto::of(
            Err(ReferenceGap::NoReference),
            ("bazin", None),
            ("graham", None),
        );
        assert_eq!(
            (none.source, none.gap),
            (None, Some(ReferenceGap::NoReference))
        );
    }

    #[test]
    fn pending_reads_refine_only_the_missing_reason() {
        assert_eq!(
            pending_dividends::<Decimal>(Err(ReferenceGap::NoDividends), true),
            Err(ReferenceGap::DividendsPending)
        );
        assert_eq!(
            pending_dividends::<Decimal>(Err(ReferenceGap::NoDividends), false),
            Err(ReferenceGap::NoDividends)
        );
        assert_eq!(
            pending_dividends::<Decimal>(Err(ReferenceGap::UnknownFundType), true),
            Err(ReferenceGap::UnknownFundType)
        );
        let pending = AssetFundamentals::Unsupported(Unsupported::Pending);
        assert_eq!(
            pending_fundamentals::<Decimal>(Err(ReferenceGap::NoFundamentals), Some(&pending)),
            Err(ReferenceGap::FundamentalsPending)
        );
        let missing = AssetFundamentals::Unsupported(Unsupported::NoFilings);
        assert_eq!(
            pending_fundamentals::<Decimal>(Err(ReferenceGap::NoFundamentals), Some(&missing)),
            Err(ReferenceGap::NoFundamentals)
        );
        assert_eq!(
            pending_fundamentals(Ok(dec!(3)), Some(&pending)),
            Ok(dec!(3))
        );
    }

    #[test]
    fn the_graham_factor_is_twenty_two_and_a_half() {
        assert_eq!(GRAHAM_FACTOR, dec!(22.5));
    }
}
