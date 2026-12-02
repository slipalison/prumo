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
//! A primeira rodada baixa a série desde [`FIRST_DAY`] (três janelas de dez
//! anos por série, algumas centenas de KB); as seguintes, só os dias depois
//! do último guardado. Falha de rede não derruba nada: o que já está no banco
//! continua valendo, e a conta diz qual PTAX falta.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use time::macros::date;
use time::{Date, OffsetDateTime};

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
/// precisa da PTAX do dia dela para o custo em reais.
pub const FIRST_DAY: Date = date!(2000 - 01 - 01);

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

    /// Uma rodada: baixa os dias depois do último guardado (ou desde
    /// [`FIRST_DAY`]) até hoje. Devolve quantos dias gravou.
    pub async fn run_once(&self, today: Date) -> Result<usize, SyncError> {
        // Volta uma semana sobre o último dia guardado: um dia que só uma
        // das séries tinha na rodada anterior entra agora (gravar de novo é
        // o mesmo valor).
        let from = match self.store.tax_ptax_span().await? {
            Some((_, last)) if last >= today => return Ok(0),
            Some((_, last)) => last.saturating_sub(time::Duration::days(REVISIT_DAYS)),
            None => FIRST_DAY,
        };
        let sell = self.bcb.series(SELL_SERIES, from, today).await?;
        if sell.is_empty() {
            return Ok(0);
        }
        let buy = self.bcb.series(BUY_SERIES, from, today).await?;
        let days = join(&sell, &buy);
        self.store.upsert_tax_ptax(&days).await?;
        Ok(days.len())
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
