//! O retorno no período nas leituras (docs/api.md § Mercado, docs/mcp.md):
//! o benchmark que o pedido do Rastreador escolheu, resolvido contra o que a
//! tarefa do mercado gravou (`market_benchmark_returns` e, para um papel, o
//! `market_returns` dele no mesmo período: ação, unit, FII ou ETF da B3), e o
//! retorno de um papel nos dois períodos para o perfil do MCP. Nada vai à
//! rede; regra pura em `domain::returns`.
//!
//! - **Mesma janela.** O benchmark vale só com a janela do período no pregão
//!   da tabela (a dos papéis): um retorno guardado com outra janela conta como
//!   sem número.
//! - **Uma leitura só.** Tudo vem da mesma fotografia do banco
//!   (`Store::market_snapshot`) que leu a rodada: uma troca da tabela no meio
//!   não faz a rodada de um pregão encontrar os benchmarks de outro.
//! - **Sem lista vazia no lugar de erro.** O benchmark escolhido (`benchmark`
//!   ou `beat`) sem número recusa o pedido com o código do motivo
//!   (`benchmark_unknown`, `benchmark_without_return`,
//!   `benchmark_unavailable`), e o corpo do problema leva o `benchmark` e o
//!   `gap` em campos próprios.
//! - **O padrão não derruba a tabela.** Sem escolha, o benchmark é o da classe
//!   (escolha do servidor): sem número, a tabela sai assim mesmo, com o
//!   benchmark sem `total_return` (e o `gap`) e o `excess_return` de toda
//!   linha sem número (`benchmark_unavailable`). Uma faixa do
//!   `excess_return` fica sem ninguém, a menos que o pedido inclua quem não
//!   tem o dado.

use std::collections::HashMap;

use rust_decimal::Decimal;
use time::{Date, Duration};

use crate::domain::market::{Criteria, Universe};
use crate::domain::returns::{
    AssetReturn, Benchmark, BenchmarkReturn, Gap, Measure, ReferenceIndex, ReturnPeriod, Window,
    WALK_DAYS,
};
use crate::error::{ApiError, ApiResult};
use crate::store::market_returns::MarketReturn;
use crate::store::market_snapshot::MarketSnapshot;
use crate::store::StoreError;

/// Um benchmark com o retorno dele no período.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkValue {
    pub benchmark: Benchmark,
    /// O nome do índice, o nome de pregão do papel ou o nome do ETF na lista
    /// da B3 (sem ele, o ticker).
    pub label: String,
    /// A janela do período (a mesma dos papéis); `None` antes da primeira
    /// montagem da tabela.
    pub window: Option<Window>,
    /// Até quando o dado vai: o fechamento do fim (do índice ou do papel); no
    /// CDI, o pregão até onde as taxas rendem.
    pub value_as_of: Option<Date>,
    /// Fração (0,08 = 8%): o retorno total do índice ou do papel; o CDI
    /// acumulado.
    pub total_return: Option<Decimal>,
    /// Por que não tem número (só o padrão da classe chega sem número: o
    /// escolhido sem número recusa o pedido).
    pub gap: Option<Gap>,
}

impl BenchmarkValue {
    /// `index` (índice da B3), `rate` (o CDI) ou `asset` (um papel).
    pub fn kind(&self) -> &'static str {
        match &self.benchmark {
            Benchmark::Index(index) if index.is_rate() => "rate",
            Benchmark::Index(_) => "index",
            Benchmark::Asset(_) => "asset",
        }
    }
}

/// O retorno no período de um pedido do Rastreador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenReturns {
    pub period: ReturnPeriod,
    /// A janela nominal do período no pregão da tabela; `None` antes da
    /// primeira montagem.
    pub window: Option<Window>,
    /// A base efetiva comum: o último pregão em ou antes da data-base (o
    /// fechamento-base de todo papel que negociou nele).
    pub base_session: Option<Date>,
    /// Os escolhidos, na ordem do pedido; sem escolha, o padrão da classe.
    pub benchmarks: Vec<BenchmarkValue>,
    /// O que o `excess_return` desconta: o maior retorno total dos
    /// benchmarks; `None` quando algum não tem número.
    pub excess_over: Option<Decimal>,
}

impl ScreenReturns {
    /// Se o papel é um dos benchmarks do pedido (a linha dele fica na lista,
    /// marcada: nenhum filtro escondido).
    pub fn is_benchmark(&self, symbol: &str) -> bool {
        self.benchmarks
            .iter()
            .any(|b| matches!(&b.benchmark, Benchmark::Asset(s) if s == symbol))
    }

    /// Os papéis que saem do resultado do pedido: os benchmarks que são papel,
    /// só quando o pedido filtra pelo `excess_return`
    /// ([`Criteria::filters_excess_return`]); sem esse filtro, nenhum.
    pub fn hidden_benchmarks(&self, criteria: &Criteria) -> Vec<String> {
        if !criteria.filters_excess_return() {
            return Vec::new();
        }
        self.benchmarks
            .iter()
            .filter_map(|b| match &b.benchmark {
                Benchmark::Asset(symbol) => Some(symbol.clone()),
                Benchmark::Index(_) => None,
            })
            .collect()
    }
}

/// Os retornos guardados dos índices no período, só os da janela `window`.
async fn index_values(
    market: &mut MarketSnapshot,
    period: ReturnPeriod,
    window: Option<Window>,
) -> Result<HashMap<ReferenceIndex, BenchmarkReturn>, StoreError> {
    Ok(market
        .benchmark_returns(period)
        .await?
        .into_iter()
        .filter(|b| Some(b.value.window) == window)
        .filter_map(|b| Some((ReferenceIndex::from_code(b.benchmark.as_str())?, b.value)))
        .collect())
}

/// O valor de um índice, com o motivo quando não tem número (sem nada
/// guardado, `history_pending`).
fn index_value(
    index: ReferenceIndex,
    window: Option<Window>,
    stored: Option<&BenchmarkReturn>,
) -> BenchmarkValue {
    let total_return = stored.and_then(|s| s.total_return);
    BenchmarkValue {
        benchmark: Benchmark::Index(index),
        label: index.label().to_owned(),
        window,
        value_as_of: stored.and_then(|s| s.value_as_of),
        total_return,
        gap: total_return
            .is_none()
            .then(|| stored.and_then(|s| s.gap).unwrap_or(Gap::HistoryPending)),
    }
}

/// O retorno total guardado de um papel no período, só o da janela `window`.
fn asset_total(stored: Option<&MarketReturn>, window: Option<Window>) -> Result<&AssetReturn, Gap> {
    let value = stored
        .map(|r| &r.value)
        .filter(|v| Some(v.window) == window)
        .ok_or(Gap::HistoryPending)?;
    match value.total_return {
        Some(_) => Ok(value),
        None => Err(value
            .gaps
            .get(&Measure::TotalReturn)
            .copied()
            .unwrap_or(Gap::HistoryPending)),
    }
}

/// A base efetiva comum da janela ([`Sessions::last_on_or_before`]).
///
/// [`Sessions::last_on_or_before`]: crate::domain::returns::Sessions::last_on_or_before
async fn base_session(
    market: &mut MarketSnapshot,
    window: Option<Window>,
) -> Result<Option<Date>, StoreError> {
    let Some(window) = window else {
        return Ok(None);
    };
    let from = window.base_date - Duration::days(WALK_DAYS);
    Ok(market
        .session_statuses(from, window.base_date)
        .await?
        .last_on_or_before(window.base_date))
}

/// Resolve o benchmark do pedido do Rastreador no período dele, com a tabela
/// do pregão `session` (lida na mesma fotografia, `market`). Os critérios já
/// passaram por `Criteria::validate`.
pub async fn screen_returns(
    market: &mut MarketSnapshot,
    criteria: &Criteria,
    session: Option<Date>,
) -> ApiResult<ScreenReturns> {
    let period = criteria.return_period();
    let window = session.map(|s| period.window(s));
    let chosen = criteria.chosen_benchmarks().map_err(ApiError::from)?;
    let explicit = !chosen.is_empty();
    let wanted = if explicit {
        chosen
    } else {
        vec![Benchmark::default_for(criteria.universe)]
    };
    let indexes = if wanted.iter().any(|b| matches!(b, Benchmark::Index(_))) {
        index_values(market, period, window).await?
    } else {
        HashMap::new()
    };
    let symbols: Vec<String> = wanted
        .iter()
        .filter_map(|b| match b {
            Benchmark::Asset(symbol) => Some(symbol.clone()),
            Benchmark::Index(_) => None,
        })
        .collect();
    let (names, assets) = if symbols.is_empty() {
        (HashMap::new(), HashMap::new())
    } else {
        (
            market.screen_rows(&symbols).await?,
            market.returns(period, &symbols).await?,
        )
    };
    // O ETF (fora da tabela, com linha de retorno) leva o nome da lista da B3.
    let etfs = if symbols
        .iter()
        .any(|s| !names.contains_key(s) && assets.contains_key(s))
    {
        market.etf_listings().await?
    } else {
        HashMap::new()
    };
    let mut benchmarks = Vec::with_capacity(wanted.len());
    for benchmark in wanted {
        let value = match &benchmark {
            Benchmark::Index(index) => {
                let value = index_value(*index, window, indexes.get(index));
                if let (Some(gap), true) = (value.gap, explicit) {
                    return Err(ApiError::benchmark_unavailable(
                        index.symbol(),
                        gap.as_str(),
                        format!(
                            "{} ainda sem dado no periodo {}: {} ({}).",
                            index.symbol(),
                            period.as_str(),
                            gap.describe(),
                            gap.as_str()
                        ),
                    ));
                }
                value
            }
            Benchmark::Asset(symbol) => {
                let label = match (names.get(symbol), assets.contains_key(symbol)) {
                    (Some(row), _) => row.name.clone(),
                    (None, true) => symbol
                        .get(..4)
                        .and_then(|acronym| etfs.get(acronym))
                        .map_or_else(|| symbol.clone(), |l| l.fund_name.clone()),
                    (None, false) => {
                        return Err(ApiError::benchmark_unknown(
                            symbol,
                            format!(
                                "{symbol} nao esta entre as acoes, units, FIIs e ETFs da B3 \
                                 do Prumo."
                            ),
                        ))
                    }
                };
                let stored = asset_total(assets.get(symbol), window).map_err(|gap| {
                    ApiError::benchmark_without_return(
                        symbol,
                        gap.as_str(),
                        format!(
                            "{symbol} sem retorno total no periodo {}: {} ({}).",
                            period.as_str(),
                            gap.describe(),
                            gap.as_str()
                        ),
                    )
                })?;
                BenchmarkValue {
                    label,
                    window,
                    value_as_of: stored.price_date,
                    total_return: stored.total_return,
                    gap: None,
                    benchmark,
                }
            }
        };
        benchmarks.push(value);
    }
    let excess_over = benchmarks
        .iter()
        .map(|b| b.total_return)
        .collect::<Option<Vec<Decimal>>>()
        .and_then(|totals| totals.into_iter().max());
    Ok(ScreenReturns {
        period,
        window,
        base_session: base_session(market, window).await?,
        benchmarks,
        excess_over,
    })
}

/// O retorno de um papel num período, com o benchmark padrão da classe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetPeriodReturn {
    pub period: ReturnPeriod,
    pub window: Option<Window>,
    /// O retorno guardado (`None`: ainda não calculado; só da janela do
    /// período).
    pub stored: Option<AssetReturn>,
    pub benchmark: BenchmarkValue,
}

/// O retorno de um papel do universo nos dois períodos, cada um com o
/// benchmark padrão da classe (o Ibovespa nas ações e units, o IFIX nos
/// FIIs), com a tabela do pregão `session` (lida na mesma fotografia,
/// `market`). Sem número, o motivo; nunca recusa.
pub async fn asset_returns(
    market: &mut MarketSnapshot,
    symbol: &str,
    universe: Universe,
    session: Option<Date>,
) -> Result<Vec<AssetPeriodReturn>, StoreError> {
    let default = ReferenceIndex::default_for(universe);
    let symbols = [symbol.to_owned()];
    let mut out = Vec::with_capacity(ReturnPeriod::ALL.len());
    for period in ReturnPeriod::ALL {
        let window = session.map(|s| period.window(s));
        let indexes = index_values(market, period, window).await?;
        let stored = market
            .returns(period, &symbols)
            .await?
            .remove(symbol)
            .map(|r| r.value)
            .filter(|v| Some(v.window) == window);
        out.push(AssetPeriodReturn {
            period,
            window,
            stored,
            benchmark: index_value(default, window, indexes.get(&default)),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::IndexCode;
    use crate::market::RETURN_INDEXES;

    /// Os índices que a tarefa grava são os que o benchmark aceita, pelo
    /// mesmo código.
    #[test]
    fn the_reference_indexes_are_the_ones_the_task_writes() {
        let written: Vec<&str> = RETURN_INDEXES.iter().map(|c| c.as_str()).collect();
        let accepted: Vec<&str> = ReferenceIndex::ALL.iter().map(|i| i.code()).collect();
        assert_eq!(written, accepted);
        for index in ReferenceIndex::ALL {
            assert!(IndexCode::parse(index.code()).is_some(), "{index:?}");
        }
    }

    #[test]
    fn the_kind_says_index_rate_or_asset() {
        let value = |benchmark| BenchmarkValue {
            benchmark,
            label: String::new(),
            window: None,
            value_as_of: None,
            total_return: None,
            gap: None,
        };
        assert_eq!(
            value(Benchmark::Index(ReferenceIndex::Ibov)).kind(),
            "index"
        );
        assert_eq!(value(Benchmark::Index(ReferenceIndex::Cdi)).kind(), "rate");
        assert_eq!(value(Benchmark::Asset("FICT4".into())).kind(), "asset");
    }
}
