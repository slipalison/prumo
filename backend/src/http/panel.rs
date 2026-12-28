//! Painel da Carteira: `GET /api/v1/portfolio/month` (a faixa de indicadores
//! do mês) e `GET /api/v1/portfolio/day-reference` (o fechamento anterior de
//! cada ativo e o que os negócios mudaram depois dele, para a tela medir o dia
//! contra a cotação ao vivo). A conta está em `domain::panel`; o método, em
//! `docs/painel.md`.

use std::collections::BTreeMap;

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::Serialize;
use time::macros::format_description;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::dto::decimal_out;
use super::{AppState, CurrentUser};
use crate::domain::panel::{
    self, DayPoint, DayReference, MonthEnd, MonthReturn, MonthSummary, MonthTotals,
};
use crate::domain::performance::to_percent;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::error::ApiResult;
use crate::history::IndexCode;
use crate::performance::{local_date, price_symbol, series};
use crate::service::{self, PortfolioView, PriceSource};
use crate::store::{Snapshot, Store, Transaction, TransactionFilter};

/// Casas do percentual (0,0123%).
const PERCENT_DP: u32 = 4;

fn day(date: Date) -> String {
    date.format(format_description!("[year]-[month]-[day]"))
        .unwrap_or_default()
}

#[derive(Debug, Serialize, PartialEq)]
pub struct MonthEndDto {
    date: String,
    #[serde(with = "decimal_out")]
    value: Decimal,
}

impl From<MonthEnd> for MonthEndDto {
    fn from(end: MonthEnd) -> Self {
        Self {
            date: day(end.date),
            value: end.value,
        }
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct MonthReturnDto {
    from: String,
    to: String,
    /// Rentabilidade pela cota (TWR), em %.
    #[serde(with = "decimal_out")]
    return_percent: Decimal,
    /// `false`: a série começou no meio do mês, e a janela é mais curta.
    full_window: bool,
    /// O CDI acumulado de `from` até `cdi_as_of`, em %; `null` sem taxa
    /// publicada na janela.
    #[serde(with = "decimal_out::option")]
    cdi_percent: Option<Decimal>,
    /// Até onde o CDI foi: o dia seguinte à última taxa publicada (o CDI de
    /// hoje sai amanhã).
    cdi_as_of: Option<String>,
}

impl From<MonthReturn> for MonthReturnDto {
    fn from(r: MonthReturn) -> Self {
        Self {
            from: day(r.from),
            to: day(r.to),
            return_percent: to_percent(r.ret, PERCENT_DP),
            full_window: r.full,
            cdi_percent: r.cdi.as_of.map(|_| to_percent(r.cdi.ret, PERCENT_DP)),
            cdi_as_of: r.cdi.as_of.map(day),
        }
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct MonthTotalsDto {
    /// Proventos líquidos recebidos no mês.
    #[serde(with = "decimal_out")]
    income: Decimal,
    /// Aportes menos retiradas do mês.
    #[serde(with = "decimal_out")]
    contribution: Decimal,
}

impl From<MonthTotals> for MonthTotalsDto {
    fn from(t: MonthTotals) -> Self {
        Self {
            income: t.income,
            contribution: t.contribution,
        }
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct MonthDto {
    /// O último dia da série; `null` quando a pessoa ainda não tem série.
    as_of: Option<String>,
    /// O primeiro dia do mês que os números "do mês" cobrem.
    month_starts_on: String,
    /// Patrimônio no fim do mês anterior; `null` se a série começou depois.
    previous_month_end: Option<MonthEndDto>,
    current_return: Option<MonthReturnDto>,
    previous_return: Option<MonthReturnDto>,
    current: MonthTotalsDto,
    previous: MonthTotalsDto,
}

impl MonthDto {
    pub(crate) fn build(summary: Option<MonthSummary>, today: Date) -> Self {
        let month_starts_on = day(today.replace_day(1).unwrap_or(today));
        match summary {
            None => Self {
                as_of: None,
                month_starts_on,
                previous_month_end: None,
                current_return: None,
                previous_return: None,
                current: MonthTotals::default().into(),
                previous: MonthTotals::default().into(),
            },
            Some(s) => Self {
                as_of: Some(day(s.as_of)),
                month_starts_on,
                previous_month_end: s.previous_month_end.map(Into::into),
                current_return: s.current_return.map(Into::into),
                previous_return: s.previous_return.map(Into::into),
                current: s.current.into(),
                previous: s.previous.into(),
            },
        }
    }
}

pub async fn month(State(state): State<AppState>, scope: Scope) -> ApiResult<Json<MonthDto>> {
    let now = OffsetDateTime::now_utc();
    let summary = month_summary(&state.store, &scope, now).await?;
    Ok(Json(MonthDto::build(summary, local_date(now))))
}

/// O resumo do mês do alcance (a faixa de indicadores): a conta de
/// `GET /portfolio/month`, que o assistente também lê pelo MCP
/// (`get_portfolio`). `None` sem série.
pub(crate) async fn month_summary(
    store: &Store,
    scope: &Scope,
    now: OffsetDateTime,
) -> ApiResult<Option<MonthSummary>> {
    let today = local_date(now);
    let points: Vec<DayPoint> = series(store, scope, now)
        .await?
        .into_iter()
        .map(|p| DayPoint {
            date: p.date,
            market_value: p.market_value,
            net_flow: p.net_flow,
            income: p.income,
            quota_value: p.quota_value,
        })
        .collect();
    let cdi = match panel::cdi_from(&points, today) {
        Some(from) => store.index_series(IndexCode::Cdi, from, today).await?,
        None => Vec::new(),
    };
    Ok(panel::month_summary(&points, &cdi, today))
}

#[derive(Debug, Serialize, PartialEq)]
pub struct DayReferenceDto {
    asset_id: Uuid,
    /// O preço do ativo no fechamento anterior, em reais por unidade. `null`
    /// para o ativo que não estava na foto e teve compra ou venda depois dela.
    #[serde(with = "decimal_out::option")]
    previous_close: Option<Decimal>,
    /// O dia desse fechamento. A foto da carteira é diária: a de domingo repete
    /// o preço de sexta, e o dia é sexta (`domain::panel::closing_day`).
    date: String,
    /// As cotas que havia nesse fechamento.
    #[serde(with = "decimal_out")]
    previous_quantity: Decimal,
    /// O que as compras depois do fechamento custaram, com taxas, em reais.
    #[serde(with = "decimal_out")]
    bought: Decimal,
    /// O líquido das vendas e resgates depois do fechamento, em reais.
    #[serde(with = "decimal_out")]
    sold: Decimal,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct DayReferencesDto {
    assets: Vec<DayReferenceDto>,
}

/// A referência de uma linha da carteira juntando as partes dela (em "Todas",
/// o mesmo papel em várias carteiras): só existe se toda parte tem a sua; as
/// quantidades e o dinheiro somam, e o fechamento é o mesmo (mesmo papel).
fn joined(references: Vec<Option<DayReference>>) -> Option<DayReference> {
    let mut references = references.into_iter();
    let mut total = references.next()??;
    for reference in references {
        let reference = reference?;
        total.previous_close = total.previous_close.or(reference.previous_close);
        total.date = total.date.max(reference.date);
        total.previous_quantity += reference.previous_quantity;
        total.bought += reference.bought;
        total.sold += reference.sold;
    }
    Some(total)
}

pub async fn day_reference(
    State(state): State<AppState>,
    user: CurrentUser,
    scope: Scope,
) -> ApiResult<Json<DayReferencesDto>> {
    let today = local_date(OffsetDateTime::now_utc());
    let view = service::portfolio(&state.store, user.id, &scope).await?;
    let assets = day_references(&state.store, &scope, &view, today)
        .await?
        .into_iter()
        .map(|(asset_id, reference)| DayReferenceDto {
            asset_id,
            previous_close: reference.previous_close,
            date: day(reference.date),
            previous_quantity: reference.previous_quantity,
            bought: reference.bought,
            sold: reference.sold,
        })
        .collect();
    Ok(Json(DayReferencesDto { assets }))
}

/// A referência do dia de cada linha cotada da carteira (`view`, do alcance
/// `scope`), pelo id da linha: a conta de `GET /portfolio/day-reference`, que o
/// assistente também lê pelo MCP (`get_portfolio`, o resumo do dia).
pub(crate) async fn day_references(
    store: &Store,
    scope: &Scope,
    view: &PortfolioView,
    today: Date,
) -> ApiResult<Vec<(Uuid, DayReference)>> {
    let priced = priced_assets(view);
    let snapshots = reference_snapshots(store, &priced).await?;
    let entries = entries_after(store, scope, &snapshots).await?;
    Ok(priced
        .into_iter()
        .filter_map(|(price_date, asset)| {
            let references = asset
                .parts
                .iter()
                .map(|part| part_reference(part, price_date, today, &snapshots, &entries))
                .collect();
            joined(references).map(|reference| {
                let date = panel::closing_day(reference.date, asset.asset.market());
                (asset.asset.id, DayReference { date, ..reference })
            })
        })
        .collect())
}

/// As linhas com cotação e o dia dela. Cada ativo mede contra a foto anterior
/// ao dia da cotação dele: no fim de semana a cotação de sexta mede contra
/// quinta, não contra ela mesma.
fn priced_assets(view: &PortfolioView) -> Vec<(Date, &service::AssetView)> {
    view.assets
        .iter()
        .filter_map(|asset| {
            match (
                price_symbol(asset),
                asset.quote_updated_at,
                asset.price_source,
            ) {
                (Some(_), Some(at), PriceSource::Quote) => Some((local_date(at), asset)),
                _ => None,
            }
        })
        .collect()
}

/// A foto de cada carteira de cada parte antes do dia da cotação.
async fn reference_snapshots(
    store: &Store,
    priced: &[(Date, &service::AssetView)],
) -> ApiResult<BTreeMap<(PortfolioId, Date), Snapshot>> {
    let mut wanted: Vec<(PortfolioId, Date)> = Vec::new();
    for (price_date, asset) in priced {
        for part in &asset.parts {
            if !wanted.contains(&(part.portfolio_id, *price_date)) {
                wanted.push((part.portfolio_id, *price_date));
            }
        }
    }
    let mut snapshots = BTreeMap::new();
    for (portfolio, price_date) in wanted {
        if let Some(snapshot) = store.snapshot_before(portfolio, price_date).await? {
            snapshots.insert((portfolio, price_date), snapshot);
        }
    }
    Ok(snapshots)
}

/// Os lançamentos depois da foto mais antiga, de uma vez: a quantidade de
/// agora já conta todos eles, então nenhum fica de fora (nem o de data
/// futura).
async fn entries_after(
    store: &Store,
    scope: &Scope,
    snapshots: &BTreeMap<(PortfolioId, Date), Snapshot>,
) -> ApiResult<Vec<Transaction>> {
    let Some(oldest) = snapshots.values().map(|s| s.date).min() else {
        return Ok(Vec::new());
    };
    let filter = TransactionFilter {
        asset_id: None,
        from: Some(oldest + Duration::days(1)),
        to: None,
    };
    Ok(store.transactions(scope, filter).await?)
}

/// A referência de uma parte (o ativo numa carteira): a foto da carteira dela
/// e os lançamentos dela depois da foto.
fn part_reference(
    part: &service::AssetPart,
    price_date: Date,
    today: Date,
    snapshots: &BTreeMap<(PortfolioId, Date), Snapshot>,
    entries: &[Transaction],
) -> Option<DayReference> {
    let snapshot = snapshots.get(&(part.portfolio_id, price_date))?;
    let position = snapshot
        .positions
        .iter()
        .find(|p| p.asset_id == part.asset_id);
    let own: Vec<_> = entries
        .iter()
        .filter(|t| t.asset_id == Some(part.asset_id))
        .map(Transaction::entry)
        .collect();
    let trades = panel::day_trades(&own, snapshot.date);
    panel::day_reference(
        position,
        snapshot.date,
        price_date,
        today,
        part.quantity,
        trades,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::performance::Accrued;
    use rust_decimal_macros::dec;
    use time::macros::date;

    #[test]
    fn a_joined_reference_needs_every_part_and_sums_them() {
        let one = |quantity: Decimal, close: Option<Decimal>| DayReference {
            previous_close: close,
            date: date!(2026 - 11 - 24),
            previous_quantity: quantity,
            bought: dec!(10),
            sold: dec!(1),
        };
        let both = joined(vec![
            Some(one(dec!(5), None)),
            Some(one(dec!(3), Some(dec!(9)))),
        ])
        .unwrap();
        assert_eq!(both.previous_quantity, dec!(8));
        assert_eq!(both.previous_close, Some(dec!(9)));
        assert_eq!((both.bought, both.sold), (dec!(20), dec!(2)));
        assert_eq!(joined(vec![Some(one(dec!(5), None)), None]), None);
        assert_eq!(joined(Vec::new()), None);
    }

    #[test]
    fn an_empty_series_serializes_with_nulls_and_zeros() {
        let dto = MonthDto::build(None, date!(2026 - 11 - 25));
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(json["as_of"], serde_json::Value::Null);
        assert_eq!(json["month_starts_on"], "2026-11-01");
        assert_eq!(json["current"]["income"], 0.0);
        assert!(json["previous_month_end"].is_null());
    }

    #[test]
    fn the_return_goes_out_in_percent() {
        let dto = MonthReturnDto::from(MonthReturn {
            from: date!(2026 - 10 - 31),
            to: date!(2026 - 11 - 25),
            ret: dec!(0.0123456),
            full: true,
            cdi: Accrued {
                ret: dec!(0.0091234),
                as_of: Some(date!(2026 - 11 - 25)),
            },
        });
        assert_eq!(dto.return_percent, dec!(1.2346));
        assert_eq!(dto.from, "2026-10-31");
        assert_eq!(dto.cdi_percent, Some(dec!(0.9123)));
        assert_eq!(dto.cdi_as_of.as_deref(), Some("2026-11-25"));
    }

    #[test]
    fn a_window_without_a_published_rate_has_no_cdi() {
        let dto = MonthReturnDto::from(MonthReturn {
            from: date!(2026 - 11 - 30),
            to: date!(2026 - 12 - 01),
            ret: dec!(0.001),
            full: true,
            cdi: Accrued {
                ret: Decimal::ZERO,
                as_of: None,
            },
        });
        let json = serde_json::to_value(&dto).unwrap();
        assert!(json["cdi_percent"].is_null());
        assert!(json["cdi_as_of"].is_null());
    }
}
