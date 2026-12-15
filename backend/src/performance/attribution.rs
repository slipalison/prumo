//! De onde veio o retorno: a contribuição de cada classe e de cada ativo para
//! a rentabilidade da carteira no período. A regra está em
//! [`crate::domain::attribution`]; o método, em `docs/desempenho.md` ("De onde
//! veio o retorno").
//!
//! A janela é a mesma da rentabilidade da carteira (o fechamento de base até o
//! último ponto, que pode ser o de hoje, parcial), e o retorno de cada dia é o
//! da série que a tela mostra: a soma das contribuições é o `return_percent` de
//! `GET /performance` no mesmo período. Os dias são refeitos na hora, do livro
//! e dos preços guardados, com as posições de cada dia; nada é gravado.

use std::collections::HashMap;

use time::OffsetDateTime;
use uuid::Uuid;

use super::{labeled_asset_histories, local_date, quota_points, series, window, SeriesPoint};
use crate::domain::asset_class::AssetClass;
use crate::domain::attribution::{self, Attribution};
use crate::domain::performance::{Period, Window};
use crate::domain::portfolio::Scope;
use crate::store::{Store, StoreError};

#[derive(Debug, Clone, PartialEq)]
pub struct AttributionReport {
    pub period: Period,
    /// A janela da carteira; `None` sem série.
    pub window: Option<Window>,
    pub attribution: Option<Attribution>,
    /// O nome de cada ativo que aparece em `attribution.assets`.
    pub labels: HashMap<Uuid, String>,
}

pub async fn attribution_report(
    store: &Store,
    scope: &Scope,
    period: Period,
    now: OffsetDateTime,
) -> Result<AttributionReport, StoreError> {
    let points = series(store, scope, now).await?;
    attribution_report_from(store, scope, &points, period, now).await
}

/// Como [`attribution_report`], com a série do alcance já carregada.
pub async fn attribution_report_from(
    store: &Store,
    scope: &Scope,
    points: &[SeriesPoint],
    period: Period,
    now: OffsetDateTime,
) -> Result<AttributionReport, StoreError> {
    let today = local_date(now);
    let Some(window) = window(points, period, today) else {
        return Ok(AttributionReport {
            period,
            window: None,
            attribution: None,
            labels: HashMap::new(),
        });
    };
    let histories = labeled_asset_histories(store, scope, window.from, window.to, now).await?;
    let income = store
        .received_income_by_asset(scope, window.from, window.to)
        .await?;
    let labels = histories
        .iter()
        .map(|h| (h.history.asset_id, h.label.clone()))
        .collect();
    let assets: Vec<(AssetClass, _)> = histories
        .into_iter()
        .map(|h| (h.class, h.history))
        .collect();
    let official = quota_points(points);
    let attribution = attribution::attribute(&assets, &income, &official, window.from, window.to);
    Ok(AttributionReport {
        period,
        window: Some(window),
        attribution,
        labels,
    })
}
