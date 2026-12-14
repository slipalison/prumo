//! A busca sob demanda do histórico de um símbolo fora da B3: ação ou ETF dos
//! EUA (o que a busca do Prumo acha fora da B3) e criptomoeda (`BTC` →
//! `BTC-USD`), para a simulação.
//!
//! Quem chama é a ferramenta do MCP que lê o histórico (dentro de uma
//! requisição), por [`OnDemandHistory::ensure_history`]:
//!
//! - **Primeira vez**: um pedido só ao `chart` do Yahoo, desde o primeiro
//!   pregão ([`FULL_FROM`]), com os desdobramentos e os proventos. O
//!   fechamento real vai para `price_history` pelo caminho de sempre
//!   (`Store::record_prices`: o filtro de fechamento ruim, o pregão aberto de
//!   fora), os desdobramentos para `price_splits`, os proventos para
//!   `dividend_archive`, e a busca fica em `price_demands`.
//! - **Depois**: nada vai à rede se o que foi pedido já está guardado; só a
//!   ponta, no máximo a cada [`crate::domain::history_archive::TIP_EVERY`]
//!   ([`plan`]). Falha na ponta não derruba a leitura: o que está guardado
//!   continua valendo ([`Fetch::TipFailed`]).
//! - **Limite**: uma busca por vez na réplica, um pedido a cada
//!   [`SPACING`], no máximo [`PER_MINUTE`] por minuto ([`Gate`]) e
//!   [`MAX_WAIT`] de espera no total, com a fila: passou disso, o erro diz.
//! - **Título do Tesouro Direto**: não vai à rede; a série vem da carga do
//!   CSV do Tesouro (`treasury_history`), e aqui só se confere o que ela tem.
//!
//! Método e limites em `docs/mercado.md` ("Histórico sob demanda").

use std::sync::Arc;
use std::time::{Duration as StdDuration, Instant};

use time::{Date, OffsetDateTime};
use tokio::sync::Mutex;

use super::{FullChart, HistoryError, HistoryProvider};
use crate::domain::asset_class::{normalize_symbol, Market};
use crate::domain::history_archive::{plan, Cached, Coverage, DemandState, Gate, Plan, FULL_FROM};
use crate::domain::income::today_in_brazil;
use crate::domain::treasury::Bond;
use crate::store::{Store, StoreError};

/// A espera máxima de uma busca, com a fila da réplica.
pub const MAX_WAIT: StdDuration = StdDuration::from_secs(20);
/// O espaço mínimo entre dois pedidos ao Yahoo pela busca sob demanda.
pub const SPACING: StdDuration = StdDuration::from_secs(1);
/// Quantos pedidos, no máximo, por minuto e por réplica.
pub const PER_MINUTE: usize = 20;

#[derive(Debug, thiserror::Error)]
pub enum EnsureError {
    #[error("simbolo desconhecido: {0}")]
    UnknownSymbol(String),
    #[error("historico fora da busca sob demanda: {0:?}")]
    Unsupported(Market),
    #[error("tabela do tesouro ainda nao carregada")]
    TreasuryNotLoaded,
    #[error("yahoo indisponivel: {0}")]
    Unavailable(String),
    #[error("yahoo nao respondeu em {0} s")]
    Timeout(u64),
    #[error("limite de buscas: tente de novo em {0} s")]
    RateLimited(u64),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl EnsureError {
    /// O texto que a pessoa lê.
    pub fn user_message(&self) -> String {
        match self {
            EnsureError::UnknownSymbol(symbol) => {
                format!("Símbolo desconhecido: {symbol}. Confira o código na busca de ativos.")
            }
            EnsureError::Unsupported(market) => unsupported_message(*market).to_owned(),
            EnsureError::TreasuryNotLoaded => {
                "A tabela do Tesouro Direto ainda não foi carregada. Tente de novo em uma hora."
                    .to_owned()
            }
            EnsureError::Unavailable(_) => {
                "O Yahoo não respondeu agora. Tente de novo em alguns minutos.".to_owned()
            }
            EnsureError::Timeout(seconds) => {
                format!("O Yahoo demorou mais de {seconds} s para responder. Tente de novo.")
            }
            EnsureError::RateLimited(seconds) => {
                format!("Muitas buscas seguidas: tente de novo em {seconds} s.")
            }
            EnsureError::Store(_) => "Não deu para ler o histórico agora.".to_owned(),
        }
    }
}

fn unsupported_message(market: Market) -> &'static str {
    match market {
        Market::B3 => "O histórico das ações e fundos da B3 vem do arquivo da B3, não do Yahoo.",
        Market::UsTreasury => {
            "O Treasury americano é avaliado pela curva do Tesouro americano: não há série de \
             preço para buscar."
        }
        Market::Manual => {
            "Ativo de valor informado não tem série de preço: a simulação usa o índice dele."
        }
        Market::Us | Market::Crypto | Market::Treasury => "Histórico indisponível.",
    }
}

/// O que a chamada fez na fonte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fetch {
    /// Nada foi à rede: o guardado bastou.
    Cached,
    /// Só a ponta foi pedida.
    Tip,
    /// Tudo desde o primeiro pregão.
    Full,
    /// A ponta falhou; vale o que está guardado.
    TipFailed,
}

/// O que está guardado de um símbolo depois da busca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryCoverage {
    pub market: Market,
    /// A chave do ativo no Prumo (`MSFT`, `BTC`, `TD-PRE-20320101`).
    pub symbol: String,
    /// Onde a série mora: `price_history.symbol` (`MSFT`, `BTC-USD`) ou
    /// `treasury_history.symbol`.
    pub series_symbol: String,
    pub currency: Option<String>,
    pub coverage: Option<Coverage>,
    pub fetch: Fetch,
}

/// A busca sob demanda (uma por réplica: a vez e o limite moram aqui).
pub struct OnDemandHistory {
    store: Store,
    provider: Arc<dyn HistoryProvider>,
    gate: Mutex<Gate>,
    max_wait: StdDuration,
}

impl OnDemandHistory {
    pub fn new(store: Store, provider: Arc<dyn HistoryProvider>) -> Self {
        Self {
            store,
            provider,
            gate: Mutex::new(Gate::new(SPACING, PER_MINUTE)),
            max_wait: MAX_WAIT,
        }
    }

    /// Troca os limites (os testes não esperam um segundo entre pedidos).
    pub fn with_limits(
        mut self,
        max_wait: StdDuration,
        spacing: StdDuration,
        per_minute: usize,
    ) -> Self {
        self.max_wait = max_wait;
        self.gate = Mutex::new(Gate::new(spacing, per_minute));
        self
    }

    /// Garante guardado o histórico diário de `symbol` (a chave do ativo no
    /// Prumo, no `market` dado) desde `from`, até o último fechamento que a
    /// fonte tem. Nada vai à rede se já está guardado.
    pub async fn ensure_history(
        &self,
        market: Market,
        symbol: &str,
        from: Date,
    ) -> Result<HistoryCoverage, EnsureError> {
        self.ensure_history_at(market, symbol, from, OffsetDateTime::now_utc())
            .await
    }

    /// [`OnDemandHistory::ensure_history`] com o relógio dado (para teste).
    pub async fn ensure_history_at(
        &self,
        market: Market,
        symbol: &str,
        from: Date,
        now: OffsetDateTime,
    ) -> Result<HistoryCoverage, EnsureError> {
        let key = normalize_symbol(symbol)
            .ok_or_else(|| EnsureError::UnknownSymbol(symbol.trim().to_owned()))?;
        match market {
            Market::Us | Market::Crypto => {}
            Market::Treasury => return self.treasury(key).await,
            Market::B3 | Market::UsTreasury | Market::Manual => {
                return Err(EnsureError::Unsupported(market));
            }
        }
        let series = market
            .quote_symbol(&key)
            .ok_or(EnsureError::Unsupported(market))?;
        let cached = Cached {
            demand: self.store.price_demand(&series).await?,
            covered_from: self.store.price_covered_from(&series).await?,
            last: self.store.last_price_date(&series).await?,
        };
        let fetch = match plan(&cached, from.min(today_in_brazil(now)), now) {
            Plan::Unknown => return Err(EnsureError::UnknownSymbol(key)),
            Plan::Cached => Fetch::Cached,
            Plan::Full => {
                self.full(&key, &series, now).await?;
                Fetch::Full
            }
            Plan::Tip { from } => match self.tip(&series, from, now).await {
                Ok(()) => Fetch::Tip,
                Err(EnsureError::Store(error)) => return Err(EnsureError::Store(error)),
                Err(error) => {
                    tracing::warn!(symbol = %series, error = %error, "ponta do historico nao baixada");
                    Fetch::TipFailed
                }
            },
        };
        Ok(HistoryCoverage {
            market,
            currency: self.store.symbol_currency(&series).await?,
            coverage: self.store.price_span(&series).await?,
            symbol: key,
            series_symbol: series,
            fetch,
        })
    }

    /// O título do Tesouro: o que a carga do CSV guardou.
    async fn treasury(&self, key: String) -> Result<HistoryCoverage, EnsureError> {
        if Bond::from_symbol(&key).is_none() {
            return Err(EnsureError::UnknownSymbol(key));
        }
        let loaded = self
            .store
            .treasury_history_load()
            .await?
            .is_some_and(|load| load.loaded_at.is_some());
        if !loaded {
            return Err(EnsureError::TreasuryNotLoaded);
        }
        let Some(coverage) = self.store.treasury_coverage(&key).await? else {
            return Err(EnsureError::UnknownSymbol(key));
        };
        Ok(HistoryCoverage {
            market: Market::Treasury,
            series_symbol: key.clone(),
            symbol: key,
            currency: Some("BRL".to_owned()),
            coverage: Some(coverage),
            fetch: Fetch::Cached,
        })
    }

    /// Tudo desde o primeiro pregão.
    async fn full(&self, key: &str, series: &str, now: OffsetDateTime) -> Result<(), EnsureError> {
        let today = today_in_brazil(now);
        let chart = match self.fetch(series, FULL_FROM, today).await? {
            Ok(chart) if !chart.chart.closes.is_empty() => chart,
            Ok(_) | Err(HistoryError::NotFound) => {
                self.store
                    .save_price_demand(
                        series,
                        &DemandState {
                            found: false,
                            currency: None,
                            first_date: None,
                            fetched_at: now,
                            full_at: None,
                        },
                    )
                    .await?;
                return Err(EnsureError::UnknownSymbol(key.to_owned()));
            }
            Err(HistoryError::Unavailable(error)) => return Err(EnsureError::Unavailable(error)),
        };
        let first_date = chart.chart.closes.first().map(|(d, _)| *d);
        self.record(series, FULL_FROM, &chart, now).await?;
        self.store.set_price_coverage(series, FULL_FROM).await?;
        self.store.set_traded_coverage(series, FULL_FROM).await?;
        // A busca por último: se a gravação parar no meio, a próxima chamada
        // pede tudo de novo (a gravação é idempotente).
        self.store
            .save_price_demand(
                series,
                &DemandState {
                    found: true,
                    currency: chart.currency,
                    first_date,
                    fetched_at: now,
                    full_at: Some(now),
                },
            )
            .await?;
        Ok(())
    }

    /// A ponta, de `from` até hoje.
    async fn tip(&self, series: &str, from: Date, now: OffsetDateTime) -> Result<(), EnsureError> {
        let chart = match self.fetch(series, from, today_in_brazil(now)).await? {
            Ok(chart) => chart,
            Err(HistoryError::NotFound) => {
                return Err(EnsureError::Unavailable(
                    "a fonte nao respondeu pelo simbolo".into(),
                ));
            }
            Err(HistoryError::Unavailable(error)) => return Err(EnsureError::Unavailable(error)),
        };
        self.record(series, from, &chart, now).await?;
        self.store
            .save_price_demand(
                series,
                &DemandState {
                    found: true,
                    currency: chart.currency,
                    first_date: None,
                    fetched_at: now,
                    full_at: None,
                },
            )
            .await?;
        Ok(())
    }

    /// Grava o que a fonte disse de `from` até hoje: os desdobramentos antes
    /// dos preços (como a sincronia do Desempenho), os fechamentos e o
    /// volume, os proventos; e marca para refazer a série de quem tem o
    /// ativo, se entrou dia que já passou.
    async fn record(
        &self,
        series: &str,
        from: Date,
        chart: &FullChart,
        now: OffsetDateTime,
    ) -> Result<(), EnsureError> {
        self.store
            .save_price_splits(series, from, &chart.chart.splits, now)
            .await?;
        let inserted = self
            .store
            .record_prices(series, &chart.chart.closes, &chart.chart.traded, now)
            .await?;
        self.store
            .replace_archived_dividends(series, from, &chart.dividends)
            .await?;
        if let Some(first) = inserted.first().filter(|d| **d < today_in_brazil(now)) {
            self.store.mark_history_holders(series, *first).await?;
        }
        Ok(())
    }

    /// Um pedido à fonte, na vez da réplica e dentro de [`MAX_WAIT`] (com a
    /// fila). O erro de fora é a busca que não aconteceu (limite, tempo); o
    /// de dentro, o que a fonte respondeu.
    async fn fetch(
        &self,
        series: &str,
        from: Date,
        to: Date,
    ) -> Result<Result<FullChart, HistoryError>, EnsureError> {
        let attempt = async {
            let mut gate = self.gate.lock().await;
            let pause = gate
                .admit(Instant::now())
                .map_err(|retry| EnsureError::RateLimited(retry.as_secs().max(1)))?;
            tokio::time::sleep(pause).await;
            let answer = self.provider.full_chart(series, from, to).await;
            drop(gate);
            Ok(answer)
        };
        tokio::time::timeout(self.max_wait, attempt)
            .await
            .map_err(|_| EnsureError::Timeout(self.max_wait.as_secs().max(1)))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_has_a_message_for_the_person() {
        let errors = [
            EnsureError::UnknownSymbol("XPTO".into()),
            EnsureError::Unsupported(Market::B3),
            EnsureError::Unsupported(Market::UsTreasury),
            EnsureError::Unsupported(Market::Manual),
            EnsureError::Unsupported(Market::Us),
            EnsureError::TreasuryNotLoaded,
            EnsureError::Unavailable("503".into()),
            EnsureError::Timeout(20),
            EnsureError::RateLimited(30),
            EnsureError::Store(StoreError::NotFound),
        ];
        for error in &errors {
            let text = error.user_message();
            assert!(text.ends_with('.'), "{text}");
            assert!(!error.to_string().is_empty());
        }
        assert!(errors[0].user_message().contains("XPTO"));
        assert!(errors[1].user_message().contains("B3"));
        assert!(errors[7].user_message().contains("20 s"));
        assert!(errors[8].user_message().contains("30 s"));
    }
}
