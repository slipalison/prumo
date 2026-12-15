//! Risco da carteira: volatilidade, queda máxima, correlação e risco × retorno
//! (handler e DTOs). Método e limites em `docs/risco.md`.

use std::collections::HashMap;

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{ApiQuery, AppState, CurrentUser};
use crate::domain::portfolio::Scope;
use crate::domain::risk::{
    Drawdown, Metrics, RiskWindow, MIN_COMMON_RETURNS, MIN_RETURNS, ROLLING_DAYS,
    TRADING_DAYS_PER_YEAR,
};
use crate::error::{ApiError, ApiResult};
use crate::history::IndexCode;
use crate::risk::{self as service, AssetRisk, CurvePoint, ModelReport, PairReport};
use crate::store::Store;

#[derive(Debug, Deserialize)]
pub struct RiskQuery {
    pub(crate) window: Option<String>,
}

pub(crate) fn window(query: &RiskQuery) -> ApiResult<RiskWindow> {
    match query.window.as_deref().map(str::trim) {
        None | Some("") => Ok(RiskWindow::TwelveMonths),
        Some(value) => RiskWindow::parse(value)
            .ok_or_else(|| ApiError::validation("A janela precisa ser 6m, 12m, 24m, 36m ou 60m.")),
    }
}

fn day(date: Date) -> String {
    date.format(format_description!("[year]-[month]-[day]"))
        .unwrap_or_default()
}

/// Fração → percentual com 2 casas (0,1234 → 12,34).
fn percent(fraction: f64) -> f64 {
    (fraction * 10_000.0).round() / 100.0
}

/// Correlação com 3 casas.
fn coefficient(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

#[derive(Debug, Serialize)]
pub struct DrawdownDto {
    /// Negativo: −23,4 = o nível chegou a 23,4% abaixo do pico.
    depth_percent: f64,
    peak: String,
    trough: String,
    /// `null`: ainda não voltou ao pico.
    recovered: Option<String>,
}

impl From<Drawdown> for DrawdownDto {
    fn from(d: Drawdown) -> Self {
        Self {
            depth_percent: percent(d.depth),
            peak: day(d.peak),
            trough: day(d.trough),
            recovered: d.recovered.map(day),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct MetricsDto {
    from: String,
    to: String,
    full_window: bool,
    returns: usize,
    volatility_percent: Option<f64>,
    return_percent: Option<f64>,
    /// `null` com histórico curto ou sem queda nenhuma na janela.
    drawdown: Option<DrawdownDto>,
}

impl From<Metrics> for MetricsDto {
    fn from(m: Metrics) -> Self {
        Self {
            from: day(m.from),
            to: day(m.to),
            full_window: m.full,
            returns: m.returns,
            volatility_percent: m.volatility.map(percent),
            return_percent: m.ret.map(percent),
            drawdown: m.drawdown.map(DrawdownDto::from),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct BenchmarkDto {
    code: &'static str,
    label: &'static str,
    #[serde(flatten)]
    metrics: MetricsDto,
}

#[derive(Debug, Serialize)]
pub struct ModelDto {
    volatility_percent: f64,
    days: usize,
    covered_weight_percent: f64,
}

impl From<ModelReport> for ModelDto {
    fn from(m: ModelReport) -> Self {
        Self {
            volatility_percent: percent(m.volatility),
            days: m.days,
            covered_weight_percent: percent(m.covered_weight),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AssetDto {
    asset_id: String,
    label: String,
    asset_class: &'static str,
    weight_percent: f64,
    status: &'static str,
    metrics: Option<MetricsDto>,
    risk_share_percent: Option<f64>,
    in_correlation: bool,
}

impl From<&AssetRisk> for AssetDto {
    fn from(a: &AssetRisk) -> Self {
        Self {
            asset_id: a.asset_id.to_string(),
            label: a.label.clone(),
            asset_class: a.asset_class.as_str(),
            weight_percent: percent(a.weight),
            status: a.status.as_str(),
            metrics: a.metrics.map(MetricsDto::from),
            risk_share_percent: a.risk_share.map(percent),
            in_correlation: a.correlated,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PairDto {
    a: String,
    b: String,
    value: f64,
    days: usize,
}

impl From<&PairReport> for PairDto {
    fn from(p: &PairReport) -> Self {
        Self {
            a: p.a.to_string(),
            b: p.b.to_string(),
            value: coefficient(p.value),
            days: p.days,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CorrelationDto {
    asset_ids: Vec<String>,
    values: Vec<Vec<Option<f64>>>,
    top_pairs: Vec<PairDto>,
}

#[derive(Debug, Serialize)]
pub struct LimitsDto {
    min_returns: usize,
    min_common: usize,
    trading_days_per_year: f64,
    /// Pregões da janela da volatilidade móvel (`rolling_volatility`).
    rolling_days: usize,
}

/// Uma data de uma curva: o valor da carteira e o do Ibovespa, em %. Cada lado
/// é `null` onde a série não existe ou não tem pregões bastantes.
#[derive(Debug, Serialize)]
pub struct CurvePointDto {
    date: String,
    portfolio: Option<f64>,
    benchmark: Option<f64>,
}

impl From<&CurvePoint> for CurvePointDto {
    fn from(p: &CurvePoint) -> Self {
        Self {
            date: day(p.date),
            portfolio: p.portfolio.map(percent),
            benchmark: p.benchmark.map(percent),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct RiskResponse {
    window: &'static str,
    from: Option<String>,
    to: Option<String>,
    trading_days: usize,
    limits: LimitsDto,
    /// O livro mudou no passado e a série está sendo refeita desde esta data.
    rebuilding_since: Option<String>,
    portfolio: Option<MetricsDto>,
    benchmark: Option<BenchmarkDto>,
    model: Option<ModelDto>,
    assets: Vec<AssetDto>,
    correlation: CorrelationDto,
    /// Queda desde o pico da janela, em % (0 no pico, negativo abaixo). O menor
    /// valor de cada lado é a queda máxima de `portfolio` e `benchmark`.
    drawdown_series: Vec<CurvePointDto>,
    /// Volatilidade dos últimos `limits.rolling_days` pregões, anualizada, em %.
    rolling_volatility: Vec<CurvePointDto>,
}

pub async fn risk(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
    ApiQuery(query): ApiQuery<RiskQuery>,
) -> ApiResult<Json<RiskResponse>> {
    let window = window(&query)?;
    Ok(Json(
        risk_response(
            &state.store,
            user.id,
            &scope,
            window,
            OffsetDateTime::now_utc(),
        )
        .await?,
    ))
}

/// O risco da janela (a conta de `GET /risk`, também do MCP).
pub(crate) async fn risk_response(
    store: &Store,
    user: Uuid,
    scope: &Scope,
    window: RiskWindow,
    now: OffsetDateTime,
) -> ApiResult<RiskResponse> {
    let report = service::report(store, user, scope, window, now).await?;
    let rebuilding_since = store.rebuilding_since(scope).await?.map(day);
    Ok(RiskResponse {
        window: window.as_str(),
        from: report.from.map(day),
        to: report.to.map(day),
        trading_days: report.trading_days,
        limits: LimitsDto {
            min_returns: MIN_RETURNS,
            min_common: MIN_COMMON_RETURNS,
            trading_days_per_year: TRADING_DAYS_PER_YEAR,
            rolling_days: ROLLING_DAYS,
        },
        rebuilding_since,
        portfolio: report.portfolio.map(MetricsDto::from),
        benchmark: report.benchmark.map(|m| BenchmarkDto {
            code: IndexCode::Ibov.as_str(),
            label: IndexCode::Ibov.label(),
            metrics: MetricsDto::from(m),
        }),
        model: report.model.map(ModelDto::from),
        assets: report.assets.iter().map(AssetDto::from).collect(),
        correlation: CorrelationDto {
            asset_ids: report
                .correlation
                .assets
                .iter()
                .map(ToString::to_string)
                .collect(),
            values: report
                .correlation
                .values
                .iter()
                .map(|row| row.iter().map(|v| v.map(coefficient)).collect())
                .collect(),
            top_pairs: report.correlation.pairs.iter().map(PairDto::from).collect(),
        },
        drawdown_series: report
            .drawdown_series
            .iter()
            .map(CurvePointDto::from)
            .collect(),
        rolling_volatility: report
            .rolling_volatility
            .iter()
            .map(CurvePointDto::from)
            .collect(),
    })
}

/// Um par da diversificação, com o nome dos dois ativos.
#[derive(Debug, Serialize)]
pub struct LabeledPairDto {
    a: String,
    b: String,
    a_label: String,
    b_label: String,
    value: f64,
    days: usize,
}

#[derive(Debug, Serialize)]
pub struct DiversificationWindowDto {
    window: &'static str,
    /// Ativos que entram na matriz da janela (com pregões bastantes nela).
    assets: usize,
    /// Pares com número, fora da diagonal.
    pairs: usize,
    /// Média simples da correlação dos pares; `null` sem nenhum par.
    average: Option<f64>,
    /// Os pares de menor correlação, do menor para o maior.
    lowest_pairs: Vec<LabeledPairDto>,
}

#[derive(Debug, Serialize)]
pub struct DiversificationResponse {
    /// O último pregão guardado.
    to: Option<String>,
    min_common: usize,
    rebuilding_since: Option<String>,
    /// Uma por janela, da menor para a maior (6m, 12m, 24m, 36m, 60m).
    windows: Vec<DiversificationWindowDto>,
}

/// A correlação média dos pares em cada janela e os pares que mais andam em
/// sentido oposto: as cinco janelas de uma vez, sobre o que já está no banco.
pub async fn diversification(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
) -> ApiResult<Json<DiversificationResponse>> {
    Ok(Json(
        diversification_response(&state.store, user.id, &scope, OffsetDateTime::now_utc()).await?,
    ))
}

/// A correlação média e os pares em cada janela (a conta de
/// `GET /risk/diversification`, também do MCP).
pub(crate) async fn diversification_response(
    store: &Store,
    user: Uuid,
    scope: &Scope,
    now: OffsetDateTime,
) -> ApiResult<DiversificationResponse> {
    let reports = service::report_all_windows(store, user, scope, now).await?;
    let rebuilding_since = store.rebuilding_since(scope).await?.map(day);
    // Os nomes são os da carteira de hoje, os mesmos em todas as janelas.
    let labels: HashMap<Uuid, &str> = reports
        .iter()
        .flat_map(|r| r.assets.iter())
        .map(|a| (a.asset_id, a.label.as_str()))
        .collect();
    let name = |id: Uuid| labels.get(&id).copied().unwrap_or_default().to_owned();
    let windows = reports
        .iter()
        .map(|r| DiversificationWindowDto {
            window: r.window.as_str(),
            assets: r.correlation.assets.len(),
            pairs: r.correlation.average.map_or(0, |(_, count)| count),
            average: r.correlation.average.map(|(value, _)| coefficient(value)),
            lowest_pairs: r
                .correlation
                .lowest_pairs
                .iter()
                .map(|p| LabeledPairDto {
                    a: p.a.to_string(),
                    b: p.b.to_string(),
                    a_label: name(p.a),
                    b_label: name(p.b),
                    value: coefficient(p.value),
                    days: p.days,
                })
                .collect(),
        })
        .collect();
    Ok(DiversificationResponse {
        to: reports.last().and_then(|r| r.to).map(day),
        min_common: MIN_COMMON_RETURNS,
        rebuilding_since,
        windows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_window_and_rounds() {
        let q = |w: Option<&str>| RiskQuery {
            window: w.map(str::to_owned),
        };
        assert_eq!(window(&q(None)).unwrap(), RiskWindow::TwelveMonths);
        assert_eq!(window(&q(Some(" "))).unwrap(), RiskWindow::TwelveMonths);
        assert_eq!(window(&q(Some("60m"))).unwrap(), RiskWindow::FiveYears);
        assert_eq!(
            window(&q(Some("5y"))).unwrap_err().code,
            "validation_failed"
        );
        assert_eq!(percent(0.123_456), 12.35);
        assert_eq!(percent(-0.2), -20.0);
        assert_eq!(coefficient(0.876_54), 0.877);
    }
}
