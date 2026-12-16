//! O Treasury americano na API: a consulta pelo CUSIP (a prévia do
//! cadastro), o cadastro com a compra e o bloco do título na folha do ativo.
//! A regra está em `domain::us_treasury`; a busca e a gravação, em
//! `crate::us_treasury`; o contrato, em `docs/api.md`.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::dto::{decimal_out, optional_decimal};
use super::handlers::asset_response;
use super::portfolios::WritablePortfolio;
use super::{ApiJson, ApiPath, AppState, CurrentUser};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::ceiling::CeilingChoice;
use crate::domain::income::withholding::foreign_rate;
use crate::domain::income::{today_in_brazil, IncomeKind, Origin};
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::us_treasury::ref_cpi::RefCpiOrigin;
use crate::domain::us_treasury::{
    index_ratio, maturity_principal, normalize_cusip, value_from_clean, CurveKind, RateSource,
    Security, SecurityKind, Valuation, ValuationError, LOT_FACE,
};
use crate::error::{ApiError, ApiResult};
use crate::history::USD_BRL_SYMBOL;
use crate::store::assistant_changes::NewChange;
use crate::store::{Asset, NewAsset, Purchase, Store};
use crate::us_treasury::sources::SourceError;
use crate::us_treasury::{LookupError, UsTreasuryService};

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// Teto do valor de face (US$ 10 bilhões): número absurdo não vira overflow.
const MAX_FACE: Decimal = Decimal::from_parts(1_410_065_408, 2, 0, false, 0);

// ------------------------------------------------------------------- DTOs --

#[derive(Debug, Serialize)]
pub struct SecurityDto {
    pub cusip: String,
    pub kind: SecurityKind,
    /// O nome do ativo (`Treasury Note 4,375% 30/11/2028`).
    pub name: String,
    /// Cupom em % ao ano (zero no Bill).
    #[serde(with = "decimal_out")]
    pub coupon_rate: Decimal,
    #[serde(with = "iso_date")]
    pub issue_date: Date,
    #[serde(with = "iso_date")]
    pub dated_date: Date,
    #[serde(with = "iso_date")]
    pub maturity: Date,
    /// O prazo como o Tesouro escreve ("10-Year").
    pub term: String,
    /// As datas de pagamento do cupom que ainda vão cair.
    #[serde(serialize_with = "dates")]
    pub next_coupon_dates: Vec<Date>,
    /// TIPS: o CPI de referência da dated date (a base do index ratio).
    #[serde(with = "decimal_out::option")]
    pub ref_cpi_base: Option<Decimal>,
}

fn dates<S: serde::Serializer>(list: &[Date], serializer: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut seq = serializer.serialize_seq(Some(list.len()))?;
    for day in list {
        seq.serialize_element(&day.to_string())?;
    }
    seq.end()
}

impl SecurityDto {
    fn new(security: &Security, today: Date) -> Self {
        Self {
            cusip: security.cusip.clone(),
            kind: security.kind,
            name: security.name(),
            coupon_rate: security.coupon_rate,
            issue_date: security.issue_date,
            dated_date: security.dated_date,
            maturity: security.maturity,
            term: security.term.clone(),
            next_coupon_dates: security
                .coupon_dates()
                .into_iter()
                .filter(|d| *d > today)
                .take(4)
                .collect(),
            ref_cpi_base: security.ref_cpi_base,
        }
    }
}

/// O título num dia. Preços por US$ 100 de face; no TIPS os `clean`,
/// `accrued` e `dirty` são os reais e os `adjusted_*` multiplicam pelo index
/// ratio.
#[derive(Debug, Serialize)]
pub struct ValuationDto {
    /// O dia da avaliação (o da curva).
    #[serde(with = "iso_date")]
    pub date: Date,
    /// `curve` (a curva par do Tesouro no prazo que falta) ou `price`.
    pub rate_source: &'static str,
    /// A curva usada (`nominal` ou `real`).
    pub curve: CurveKind,
    /// O prazo ficou fora da curva e a taxa é a da ponta.
    pub extrapolated: bool,
    /// Rentabilidade até o vencimento, % ao ano (semestral; Bill: taxa de
    /// investimento; TIPS: real).
    #[serde(with = "decimal_out")]
    pub yield_percent: Decimal,
    #[serde(with = "decimal_out")]
    pub clean: Decimal,
    #[serde(with = "decimal_out")]
    pub accrued: Decimal,
    #[serde(with = "decimal_out")]
    pub dirty: Decimal,
    #[serde(with = "decimal_out::option")]
    pub index_ratio: Option<Decimal>,
    /// De onde veio o CPI de referência do dia do index ratio: `official`
    /// (publicado pelo Tesouro) ou `computed` (a regra do Tesouro com o CPI-U
    /// do BLS, até o oficial sair); `null` fora do TIPS.
    pub index_ratio_source: Option<RefCpiOrigin>,
    #[serde(with = "decimal_out::option")]
    pub adjusted_clean: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub adjusted_accrued: Option<Decimal>,
    /// O que um lote de US$ 100 de face vale, em dólares (sujo × index ratio).
    #[serde(with = "decimal_out")]
    pub value_per_lot: Decimal,
    #[serde(with = "decimal_out::option")]
    pub current_yield: Option<Decimal>,
    /// Duration modificada, em anos.
    #[serde(with = "decimal_out::option")]
    pub modified_duration: Option<Decimal>,
    /// Bill: a taxa de desconto (actual/360), em %.
    #[serde(with = "decimal_out::option")]
    pub discount_rate: Option<Decimal>,
}

impl ValuationDto {
    fn new(security: &Security, v: &Valuation, ratio_origin: Option<RefCpiOrigin>) -> Self {
        let adjust = |value: Decimal| v.index_ratio.map(|r| (value * r).round_dp(6));
        let (rate_source, extrapolated) = match v.source {
            RateSource::Curve(rate) => ("curve", rate.extrapolated),
            RateSource::Price => ("price", false),
        };
        Self {
            date: v.settle,
            rate_source,
            curve: CurveKind::for_security(security.kind),
            extrapolated,
            yield_percent: v.yield_percent,
            clean: v.clean,
            accrued: v.accrued,
            dirty: v.dirty,
            index_ratio: v.index_ratio,
            index_ratio_source: v.index_ratio.and(ratio_origin),
            adjusted_clean: adjust(v.clean),
            adjusted_accrued: adjust(v.accrued),
            value_per_lot: v.value_per_lot,
            current_yield: v.current_yield,
            modified_duration: v.modified_duration,
            discount_rate: v.discount_rate,
        }
    }
}

/// Por que não há avaliação.
fn unavailable(error: ValuationError) -> &'static str {
    match error {
        ValuationError::Matured => "matured",
        ValuationError::MissingIndexRatio => "missing_index_ratio",
        ValuationError::EmptyCurve => "no_curve",
        ValuationError::OutOfRange => "out_of_range",
    }
}

#[derive(Debug, Serialize)]
pub struct LookupDto {
    pub security: SecurityDto,
    pub valuation: Option<ValuationDto>,
    /// `no_curve`, `missing_index_ratio`, `matured` ou `out_of_range`.
    pub unavailable_reason: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct CouponDto {
    #[serde(with = "iso_date")]
    pub pay_date: Date,
    /// Por lote de US$ 100 de face, em dólares (TIPS: com o index ratio mais
    /// recente).
    #[serde(with = "decimal_out")]
    pub per_lot_usd: Decimal,
    /// Com a quantidade de hoje.
    #[serde(with = "decimal_out")]
    pub total_usd: Decimal,
    /// Em reais pelo câmbio de hoje; `null` sem câmbio.
    #[serde(with = "decimal_out::option")]
    pub total_brl: Option<Decimal>,
    /// O IR retido lá fora (zero: portfolio interest).
    #[serde(with = "decimal_out")]
    pub withholding_rate: Decimal,
}

#[derive(Debug, Serialize)]
pub struct PositionDto {
    /// Lotes de US$ 100 de face (a quantidade do ativo).
    #[serde(with = "decimal_out")]
    pub lots: Decimal,
    #[serde(with = "decimal_out")]
    pub face_value: Decimal,
    /// Valor de hoje, em dólares; `null` sem avaliação.
    #[serde(with = "decimal_out::option")]
    pub value_usd: Option<Decimal>,
    /// Reais por dólar (o câmbio da carteira); `null` sem câmbio.
    #[serde(with = "decimal_out::option")]
    pub fx_rate: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub value_brl: Option<Decimal>,
    /// O principal no vencimento, em dólares (TIPS: face × index ratio com o
    /// piso da face).
    #[serde(with = "decimal_out")]
    pub maturity_principal_usd: Decimal,
}

#[derive(Debug, Serialize)]
pub struct AssetTreasuryDto {
    pub security: SecurityDto,
    pub valuation: Option<ValuationDto>,
    pub unavailable_reason: Option<&'static str>,
    pub position: PositionDto,
    /// Os cupons dos próximos 12 meses, com a quantidade de hoje.
    pub coupons: Vec<CouponDto>,
}

// ---------------------------------------------------------------- consultas --

fn lookup_error(error: LookupError, cusip: &str) -> ApiError {
    match error {
        LookupError::NotFound => ApiError::validation(format!(
            "O Tesouro americano não tem título com o CUSIP {cusip}."
        )),
        LookupError::Source(SourceError::Unsupported(reason)) => ApiError::validation(format!(
            "O CUSIP {cusip} é um título que o Prumo não cobre: {reason}."
        )),
        LookupError::Source(error) => {
            tracing::warn!(cusip = %cusip, error = %error, "consulta do treasury falhou");
            ApiError {
                status: StatusCode::BAD_GATEWAY,
                code: "source_unavailable",
                title: "Fonte do Tesouro americano indisponivel",
                detail: "Nao foi possivel consultar o Tesouro americano agora. Tente de novo em instantes."
                    .to_owned(),
                extensions: Vec::new(),
            }
        }
        LookupError::Store(detail) => {
            tracing::error!(error = %detail, "banco na consulta do treasury");
            ApiError::internal()
        }
    }
}

fn cusip_from(raw: &str) -> ApiResult<String> {
    normalize_cusip(raw).ok_or_else(|| {
        ApiError::validation(
            "CUSIP inválido: são 9 caracteres e o último é o dígito verificador (ex.: 91282CJN2).",
        )
    })
}

/// De onde veio o CPI de referência do index ratio da avaliação (só no TIPS).
async fn ratio_origin(
    state: &AppState,
    valued: &Result<Valuation, ValuationError>,
) -> ApiResult<Option<RefCpiOrigin>> {
    match valued {
        Ok(v) if v.index_ratio.is_some() => Ok(state.us_treasury.ref_cpi_origin(v.settle).await?),
        _ => Ok(None),
    }
}

/// `GET /api/v1/us-treasuries/{cusip}`: o título e a avaliação de hoje.
pub async fn lookup(
    State(state): State<AppState>,
    _user: CurrentUser,
    ApiPath(raw): ApiPath<String>,
) -> ApiResult<Json<LookupDto>> {
    let cusip = cusip_from(&raw)?;
    let now = OffsetDateTime::now_utc();
    let today = today_in_brazil(now);
    let security = state
        .us_treasury
        .security(&cusip, now)
        .await
        .map_err(|e| lookup_error(e, &cusip))?;
    let valued = state.us_treasury.preview_valuation(&security, now).await?;
    let ratio_origin = ratio_origin(&state, &valued).await?;
    Ok(Json(LookupDto {
        security: SecurityDto::new(&security, today),
        valuation: valued
            .as_ref()
            .ok()
            .map(|v| ValuationDto::new(&security, v, ratio_origin)),
        unavailable_reason: valued.err().map(unavailable),
    }))
}

/// `GET /api/v1/assets/{id}/us-treasury`: o bloco do título na folha do ativo.
pub async fn asset_treasury(
    State(state): State<AppState>,
    scope: Scope,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<Json<AssetTreasuryDto>> {
    let asset = state
        .store
        .asset(&scope, id)
        .await?
        .filter(|a| a.market() == Market::UsTreasury)
        .ok_or_else(ApiError::not_found)?;
    let cusip = asset.symbol.clone().ok_or_else(ApiError::not_found)?;
    let now = OffsetDateTime::now_utc();
    let today = today_in_brazil(now);
    let security = state
        .us_treasury
        .security(&cusip, now)
        .await
        .map_err(|e| lookup_error(e, &cusip))?;
    let valued = state.us_treasury.valuation(&security, today).await?;
    let ratio_origin = ratio_origin(&state, &valued).await?;
    let fx_rate = state
        .store
        .quotes(&[USD_BRL_SYMBOL.to_owned()])
        .await?
        .remove(USD_BRL_SYMBOL)
        .map(|q| q.price);
    // Em "Todas", o mesmo título de várias carteiras é uma linha só: a soma.
    let lots: Decimal = state
        .store
        .assets(&scope)
        .await?
        .iter()
        .filter(|a| a.market() == Market::UsTreasury && a.symbol.as_deref() == Some(cusip.as_str()))
        .map(|a| a.quantity)
        .sum();
    let value_usd = valued
        .as_ref()
        .ok()
        .map(|v| (v.value_per_lot * lots).round_dp(2));
    // O index ratio de hoje (ou o mais novo) para o cupom e o principal.
    let ratio = match &valued {
        Ok(v) => v.index_ratio,
        Err(_) => state.us_treasury.ratio_on(&security, today).await?,
    };
    let coupon_ratio = if security.kind == SecurityKind::Tips {
        ratio
    } else {
        Some(Decimal::ONE)
    };
    // A retenção lá fora pelo tipo de rendimento: o juro de Treasury é isento.
    let interest_withholding = foreign_rate(
        Origin::of(AssetClass::IntlFixedIncome, Market::UsTreasury),
        IncomeKind::Interest,
    );
    let coupons = security
        .coupons_ahead(today)
        .into_iter()
        .filter_map(|(pay_date, amount)| {
            let per_lot_usd = (amount * coupon_ratio?).round_dp(6);
            let total_usd = (per_lot_usd * lots).round_dp(2);
            Some(CouponDto {
                pay_date,
                per_lot_usd,
                total_usd,
                total_brl: fx_rate.map(|fx| (total_usd * fx).round_dp(2)),
                withholding_rate: interest_withholding,
            })
        })
        .collect();
    Ok(Json(AssetTreasuryDto {
        security: SecurityDto::new(&security, today),
        valuation: valued
            .as_ref()
            .ok()
            .map(|v| ValuationDto::new(&security, v, ratio_origin)),
        unavailable_reason: valued.as_ref().err().map(|e| unavailable(*e)),
        position: PositionDto {
            lots,
            face_value: lots * LOT_FACE,
            value_usd,
            fx_rate,
            value_brl: value_usd.zip(fx_rate).map(|(v, fx)| (v * fx).round_dp(2)),
            maturity_principal_usd: (maturity_principal(ratio) * lots).round_dp(2),
        },
        coupons,
    }))
}

// ----------------------------------------------------------------- cadastro --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRequest {
    pub cusip: String,
    /// Valor de face em dólares, múltiplo de 100. Ausente: 0 (ainda não
    /// comprou).
    #[serde(default, deserialize_with = "optional_decimal")]
    pub face_value: Option<Decimal>,
    /// A data da compra (a da liquidação). Ausente: hoje.
    #[serde(default, with = "iso_date::option")]
    pub purchase_date: Option<Date>,
    /// O preço limpo pago, por US$ 100 de face (no TIPS, o preço real, sem a
    /// correção). Sem ele, o custo fica desconhecido.
    #[serde(default, deserialize_with = "optional_decimal")]
    pub purchase_price: Option<Decimal>,
    /// Reais por dólar no dia da compra. Ausente: o dólar guardado do dia.
    #[serde(default, deserialize_with = "optional_decimal")]
    pub fx_rate: Option<Decimal>,
    #[serde(default)]
    pub score_override: Option<i64>,
    #[serde(default)]
    pub display_name: Option<String>,
}

fn format_day(day: Date) -> String {
    format!(
        "{:02}/{:02}/{}",
        day.day(),
        u8::from(day.month()),
        day.year()
    )
}

/// Os lotes do valor de face (múltiplo de US$ 100).
fn lots_of(face: Decimal) -> ApiResult<Decimal> {
    if face < Decimal::ZERO || face > MAX_FACE {
        return Err(ApiError::validation(
            "O valor de face precisa estar entre 0 e US$ 10 bilhoes.",
        ));
    }
    let lots = face / LOT_FACE;
    if lots.fract() != Decimal::ZERO {
        return Err(ApiError::validation(
            "O valor de face e em multiplos de US$ 100, como o Tesouro americano emite.",
        ));
    }
    Ok(lots.normalize())
}

/// O dólar do dia da compra: o informado, o fechamento guardado (até 7 dias
/// antes, o fim de semana) ou, se a compra é de hoje, o de agora.
async fn fx_for(
    store: &Store,
    informed: Option<Decimal>,
    day: Date,
    today: Date,
) -> ApiResult<Decimal> {
    if let Some(rate) = informed {
        if rate <= Decimal::ZERO || rate > Decimal::ONE_THOUSAND {
            return Err(ApiError::validation(
                "O câmbio (fx_rate) precisa ser maior que zero.",
            ));
        }
        return Ok(rate);
    }
    let stored = store
        .closes_between(USD_BRL_SYMBOL, day, day)
        .await?
        .range(..=day)
        .next_back()
        .map(|(_, close)| *close);
    if let Some(rate) = stored {
        return Ok(rate);
    }
    if day == today {
        if let Some(quote) = store
            .quotes(&[USD_BRL_SYMBOL.to_owned()])
            .await?
            .remove(USD_BRL_SYMBOL)
        {
            return Ok(quote.price);
        }
    }
    Err(ApiError::validation(format!(
        "Informe o câmbio (fx_rate, reais por dólar) de {}: o Prumo não tem o dólar desse dia.",
        format_day(day)
    )))
}

/// O index ratio do TIPS no dia da compra: o CPI guardado ou, se faltar, o do
/// Fiscal Data na hora.
async fn purchase_ratio(
    service: &UsTreasuryService,
    security: &Security,
    day: Date,
) -> ApiResult<Option<Decimal>> {
    if security.kind != SecurityKind::Tips {
        return Ok(None);
    }
    if let Some(ratio) = service.ratio_on(security, day).await? {
        return Ok(Some(ratio));
    }
    let fetched = service
        .fetch_ref_cpi(&security.cusip, day)
        .await
        .map_err(|e| lookup_error(e, &security.cusip))?;
    fetched
        .and_then(|cpi| index_ratio(cpi, security.ref_cpi_base?))
        .map(Some)
        .ok_or_else(|| {
            ApiError::validation(format!(
                "O Tesouro americano não publicou o CPI de referência de {}: sem ele não há index ratio.",
                format_day(day)
            ))
        })
}

/// `POST /api/v1/us-treasuries`: cadastra o Treasury e a compra.
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiJson(body): ApiJson<CreateRequest>,
) -> ApiResult<impl IntoResponse> {
    let asset = create_in(
        &state.store,
        &state.us_treasury,
        user.id,
        portfolio,
        &body,
        OffsetDateTime::now_utc(),
        None,
    )
    .await?;
    let dto = asset_response(&state.store, user.id, portfolio, asset.id).await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

/// Cadastra o Treasury do pedido na carteira, com a compra: a mesma regra de
/// `POST /us-treasuries`, que o assistente também usa (`add_to_portfolio`).
/// O título vem do Tesouro americano (o guardado ou a consulta); com
/// `change` (o assistente), a adição entra no histórico na mesma transação
/// do cadastro. Depois de gravado, a curva, o preço e os cupons (fonte fora
/// do ar não impede o cadastro: a rodada de hora em hora completa).
pub(crate) async fn create_in(
    store: &Store,
    service: &UsTreasuryService,
    user: Uuid,
    portfolio: PortfolioId,
    body: &CreateRequest,
    now: OffsetDateTime,
    change: Option<&NewChange<'_>>,
) -> ApiResult<Asset> {
    let cusip = cusip_from(&body.cusip)?;
    let lots = lots_of(body.face_value.unwrap_or_default())?;
    let score_override = score_of(body.score_override)?;
    let today = today_in_brazil(now);
    let day = purchase_day(body, lots, today)?;
    let security = service
        .security(&cusip, now)
        .await
        .map_err(|e| lookup_error(e, &cusip))?;
    if security.maturity <= today {
        return Err(ApiError::validation(format!(
            "Esse título venceu em {}.",
            format_day(security.maturity)
        )));
    }
    let display_name = name_of(body.display_name.as_deref(), &security)?;
    let purchase = purchase_of(store, service, &security, body, lots, day, today).await?;
    let new = NewAsset {
        asset_class: AssetClass::IntlFixedIncome,
        symbol: Some(cusip),
        display_name,
        quantity: lots,
        manual_price: None,
        score_override,
        listed_on_b3: false,
        treasury: true,
        ceiling: CeilingChoice::None,
    };
    let asset = store
        .insert_us_treasury(user, portfolio, &new, purchase.as_ref(), change)
        .await?;
    if let Err(error) = service.prepare(user, portfolio, &security, now).await {
        tracing::warn!(error = %error, "treasury cadastrado sem preco ainda");
    }
    Ok(asset)
}

/// A nota própria, de 0 a 10.
fn score_of(raw: Option<i64>) -> ApiResult<Option<u8>> {
    raw.map(|s| {
        u8::try_from(s)
            .ok()
            .filter(|v| *v <= 10)
            .ok_or_else(|| ApiError::validation("A nota precisa estar entre 0 e 10."))
    })
    .transpose()
}

/// O dia da compra: o pedido (nunca no futuro) ou hoje. Data e preço só vão
/// com o valor de face comprado.
fn purchase_day(body: &CreateRequest, lots: Decimal, today: Date) -> ApiResult<Date> {
    let day = body.purchase_date.unwrap_or(today);
    if day > today {
        return Err(ApiError::validation(
            "A data da compra não pode ser no futuro.",
        ));
    }
    if lots.is_zero() && (body.purchase_price.is_some() || body.purchase_date.is_some()) {
        return Err(ApiError::validation(
            "Data e preço de compra vão com o valor de face comprado.",
        ));
    }
    Ok(day)
}

/// O nome informado (até 120 caracteres) ou o do título.
fn name_of(informed: Option<&str>, security: &Security) -> ApiResult<String> {
    match informed.map(str::trim) {
        Some(name) if !name.is_empty() => {
            if name.chars().count() > 120 {
                return Err(ApiError::validation("O nome pode ter ate 120 caracteres."));
            }
            Ok(name.to_owned())
        }
        _ => Ok(security.name()),
    }
}

/// A compra no livro: sem lotes, nenhuma; sem preço, o saldo inicial sem
/// custo; com o preço limpo, o preço sujo por lote (× index ratio no TIPS) e
/// o câmbio do dia.
async fn purchase_of(
    store: &Store,
    service: &UsTreasuryService,
    security: &Security,
    body: &CreateRequest,
    lots: Decimal,
    day: Date,
    today: Date,
) -> ApiResult<Option<Purchase>> {
    if lots.is_zero() {
        return Ok(None);
    }
    let Some(clean) = body.purchase_price else {
        return Ok(Some(Purchase {
            trade_date: day,
            lots,
            unit_price_usd: None,
            fx_rate: None,
        }));
    };
    if clean <= Decimal::ZERO || clean > Decimal::from(300) {
        return Err(ApiError::validation(
            "O preço de compra é o preço limpo por US$ 100 de face (ex.: 99,5).",
        ));
    }
    if day < security.dated_date {
        return Err(ApiError::validation(format!(
            "A compra é antes da emissão do título ({}).",
            format_day(security.dated_date)
        )));
    }
    let ratio = purchase_ratio(service, security, day).await?;
    let valued = value_from_clean(security, day, clean, ratio).map_err(|_| {
        ApiError::validation("O preço de compra não fecha com o título nessa data.")
    })?;
    let fx = fx_for(store, body.fx_rate, day, today).await?;
    Ok(Some(Purchase {
        trade_date: day,
        lots,
        unit_price_usd: Some(valued.value_per_lot),
        fx_rate: Some(fx),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn face_value_goes_in_hundred_dollar_lots() {
        assert_eq!(lots_of(dec!(10000)).unwrap(), dec!(100));
        assert_eq!(lots_of(dec!(0)).unwrap(), dec!(0));
        assert!(lots_of(dec!(150)).is_err());
        assert!(lots_of(dec!(-100)).is_err());
        assert!(lots_of(dec!(100000000000)).is_err());
    }

    #[test]
    fn days_read_like_the_screen() {
        assert_eq!(
            format_day(time::macros::date!(2026 - 03 - 05)),
            "05/03/2026"
        );
    }
}
