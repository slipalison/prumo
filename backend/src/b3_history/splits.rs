//! Os desdobramentos do Yahoo que completam a lista de eventos em ações da B3
//! (docs/mercado.md § Histórico desde 1995, "O ajuste"): o quarto passo da
//! rodada lê a lista de cada papel listado, uma vez e depois a cada
//! [`YAHOO_WINDOWS`]`.every_days` dias, um pedido leve por papel e uma pausa
//! entre eles. A decisão de usar cada evento é da leitura
//! (`domain::b3_history::confirm_yahoo_splits`): a B3 vence e o preço tem de
//! confirmar.

use async_trait::async_trait;
use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use super::{HistoryService, RoundReport};
use crate::domain::b3_history::FIRST_YEAR;
use crate::history::yahoo::YahooHistory;
use crate::history::HistoryError;
use crate::store::b3_history_yahoo::{yahoo_symbol, YahooWindows};
use crate::store::StoreError;

/// Quantos papéis cada rodada consulta no Yahoo (a pausa da rodada entre
/// eles): os ~2.000 listados em umas 50 rodadas na primeira vez.
pub const YAHOO_PER_ROUND: i64 = 40;

pub const YAHOO_WINDOWS: YahooWindows = YahooWindows {
    listed_days: 45,
    every_days: 30,
    absent_days: 30,
    retry_hours: 6,
};

/// Quem lista os desdobramentos de um ticker do Yahoo (`MGLU3.SA`): a data
/// do evento e o fator (cotas novas por cota antiga), desde `from`.
#[async_trait]
pub trait SplitSource: Send + Sync {
    async fn splits(&self, symbol: &str, from: Date) -> Result<Vec<(Date, Decimal)>, HistoryError>;
}

#[async_trait]
impl SplitSource for YahooHistory {
    async fn splits(&self, symbol: &str, from: Date) -> Result<Vec<(Date, Decimal)>, HistoryError> {
        YahooHistory::splits(self, symbol, from).await
    }
}

impl HistoryService {
    /// O quarto passo: a lista do Yahoo dos papéis listados que faltam.
    pub(super) async fn read_yahoo_splits(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        let Some(source) = &self.yahoo else {
            return Ok(());
        };
        let due = self
            .store
            .b3_history_yahoo_due(now, YAHOO_WINDOWS, YAHOO_PER_ROUND)
            .await?;
        let from = Date::from_ordinal_date(FIRST_YEAR, 1).unwrap_or(Date::MIN);
        for (i, paper) in due.iter().enumerate() {
            if i > 0 {
                tokio::time::sleep(self.request_pause).await;
            }
            match source.splits(&yahoo_symbol(&paper.symbol), from).await {
                Ok(splits) => {
                    self.store
                        .save_b3_history_yahoo(&paper.isin, &paper.symbol, &splits, now)
                        .await?;
                    report.yahoo_read += 1;
                }
                Err(HistoryError::NotFound) => {
                    self.store
                        .record_b3_history_yahoo(&paper.isin, &paper.symbol, "absent", None, now)
                        .await?;
                }
                Err(error) => {
                    report.yahoo_failed += 1;
                    let reason = error.to_string();
                    tracing::warn!(symbol = %paper.symbol, reason = %reason, "desdobramentos do yahoo nao lidos");
                    self.store
                        .record_b3_history_yahoo(
                            &paper.isin,
                            &paper.symbol,
                            "failed",
                            Some(&reason),
                            now,
                        )
                        .await?;
                }
            }
        }
        Ok(())
    }
}
