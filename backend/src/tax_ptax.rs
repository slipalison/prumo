//! A PTAX do dólar de cada dia, para o IR do exterior (Lei 14.754/2023;
//! docs/ir.md § 10).
//!
//! A lei converte o custo, a venda e o rendimento pela cotação de fechamento
//! de **venda** do Banco Central da data do fato gerador (art. 15) e o imposto
//! pago lá fora pela de **compra** do dia do pagamento (art. 4º, § 2º). As
//! duas são séries do SGS, na mesma API da Selic (`api.bcb.gov.br`, nenhum
//! host novo): **1** (dólar, venda) e **10813** (dólar, compra). Conferidas
//! em 02/12/2026 contra a PTAX do Olinda (`CotacaoDolarPeriodo`) de 26/12/2025
//! a 05/01/2026: os mesmos números, inclusive o 31/12, que repete a PTAX do
//! último dia útil.
//!
//! A primeira rodada baixa a série desde [`FIRST_DAY`] (quatro janelas de
//! dez anos por série, algumas centenas de KB); as seguintes, só os dias
//! depois do último guardado. O que falta antes do primeiro dia guardado (a
//! série começava em 2000 e passou a começar em 1995, para a simulação em
//! dólar; `docs/desempenho.md`, "Fontes") é pedido uma vez. Falha de rede não
//! derruba nada: o que já está no banco continua valendo, e a conta diz qual
//! PTAX falta.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use time::{Date, OffsetDateTime};

use crate::domain::history_archive::SIMULATION_START;
use crate::domain::income::today_in_brazil;
use crate::domain::tax::abroad::Ptax;
use crate::history::bcb::BcbClient;
use crate::history::{HistoryError, Series};
use crate::store::{Store, StoreError};

/// Dólar americano, PTAX de venda (SGS).
pub const SELL_SERIES: u32 = 1;
/// Dólar americano, PTAX de compra (SGS).
pub const BUY_SERIES: u32 = 10_813;

/// Desde quando a série é guardada: a compra mais velha de ativo nos EUA
/// precisa da PTAX do dia dela para o custo em reais, e a simulação em dólar
/// converte desde o começo do Plano Real
/// ([`crate::domain::history_archive::SIMULATION_START`]).
pub const FIRST_DAY: Date = SIMULATION_START;

/// A folga do começo: o primeiro dia guardado até uma semana depois de
/// [`FIRST_DAY`] conta como o começo (1º/1 é feriado; o primeiro dia útil não
/// tem PTAX antes dele).
pub const START_SLACK_DAYS: i64 = 7;

/// Quantos dias antes do último guardado a rodada volta a pedir.
pub const REVISIT_DAYS: i64 = 7;

/// De quanto em quanto tempo a rodada confere se há dia novo.
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("ptax indisponivel: {0}")]
    Source(#[from] HistoryError),
    #[error("banco: {0}")]
    Store(#[from] StoreError),
}

/// Junta as duas séries pelo dia; dia que só uma tem fica de fora (a outra
/// chega na rodada seguinte).
pub fn join(sell: &Series, buy: &Series) -> Vec<(Date, Ptax)> {
    let buys: BTreeMap<Date, _> = buy.iter().copied().collect();
    sell.iter()
        .filter_map(|(day, sell)| {
            let buy = *buys.get(day)?;
            (buy > rust_decimal::Decimal::ZERO && *sell > rust_decimal::Decimal::ZERO)
                .then_some((*day, Ptax { buy, sell: *sell }))
        })
        .collect()
}

/// Os trechos a pedir, com o primeiro e o último dia guardados (`span`): o
/// que falta antes do primeiro (a série passou a começar mais cedo) e, se o
/// último é de antes de hoje, desde uma semana antes dele (um dia que só uma
/// das séries tinha na rodada anterior entra agora; gravar de novo é o mesmo
/// valor) até hoje.
pub fn ranges(span: Option<(Date, Date)>, today: Date) -> Vec<(Date, Date)> {
    let Some((first, last)) = span else {
        return vec![(FIRST_DAY, today)];
    };
    let mut out = Vec::new();
    if first > FIRST_DAY + time::Duration::days(START_SLACK_DAYS) {
        out.push((FIRST_DAY, first - time::Duration::days(1)));
    }
    if last < today {
        out.push((
            last.saturating_sub(time::Duration::days(REVISIT_DAYS)),
            today,
        ));
    }
    out
}

pub struct TaxPtaxSync {
    store: Store,
    bcb: BcbClient,
}

impl TaxPtaxSync {
    pub fn new(store: Store, http: reqwest::Client) -> Self {
        Self {
            store,
            bcb: BcbClient::new(http),
        }
    }

    pub fn with_base(store: Store, http: reqwest::Client, base: &str) -> Self {
        Self {
            store,
            bcb: BcbClient::with_base(http, base),
        }
    }

    /// Uma rodada: baixa o que falta antes do primeiro dia guardado e os dias
    /// depois do último (ou tudo desde [`FIRST_DAY`]) até hoje. Devolve
    /// quantos dias gravou.
    pub async fn run_once(&self, today: Date) -> Result<usize, SyncError> {
        let mut stored = 0;
        for (from, to) in ranges(self.store.tax_ptax_span().await?, today) {
            let sell = self.bcb.series(SELL_SERIES, from, to).await?;
            if sell.is_empty() {
                continue;
            }
            let buy = self.bcb.series(BUY_SERIES, from, to).await?;
            let days = join(&sell, &buy);
            self.store.upsert_tax_ptax(&days).await?;
            stored += days.len();
        }
        Ok(stored)
    }

    /// Roda já e depois a cada `every`, até o processo encerrar.
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            loop {
                let today = today_in_brazil(OffsetDateTime::now_utc());
                match self.run_once(today).await {
                    Ok(0) => {}
                    Ok(days) => tracing::info!(days, "ptax atualizada"),
                    Err(error) => tracing::warn!(error = %error, "ptax nao atualizada"),
                }
                tokio::time::sleep(every).await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    #[test]
    fn asks_what_is_missing_before_and_after_what_is_stored() {
        let today = date!(2026 - 12 - 14);
        assert_eq!(ranges(None, today), vec![(FIRST_DAY, today)]);
        // Guardada desde 2000 (a versão anterior): o que falta desde 1995 e a
        // semana antes do último dia.
        assert_eq!(
            ranges(Some((date!(2000 - 01 - 03), date!(2026 - 12 - 10))), today),
            vec![
                (FIRST_DAY, date!(2000 - 01 - 02)),
                (date!(2026 - 12 - 03), today)
            ]
        );
        // O primeiro dia útil de 1995 conta como o começo; em dia, nada.
        assert!(ranges(Some((date!(1995 - 01 - 02), today)), today).is_empty());
        assert_eq!(FIRST_DAY, date!(1995 - 01 - 01));
    }

    #[test]
    fn the_two_series_join_by_day() {
        let sell = vec![
            (date!(2025 - 12 - 30), dec!(5.5024)),
            (date!(2025 - 12 - 31), dec!(5.5024)),
            (date!(2026 - 01 - 02), dec!(5.4372)),
        ];
        let buy = vec![
            (date!(2025 - 12 - 30), dec!(5.5018)),
            (date!(2025 - 12 - 31), dec!(5.5018)),
        ];
        assert_eq!(
            join(&sell, &buy),
            vec![
                (
                    date!(2025 - 12 - 30),
                    Ptax {
                        buy: dec!(5.5018),
                        sell: dec!(5.5024)
                    }
                ),
                (
                    date!(2025 - 12 - 31),
                    Ptax {
                        buy: dec!(5.5018),
                        sell: dec!(5.5024)
                    }
                ),
            ]
        );
    }
}
