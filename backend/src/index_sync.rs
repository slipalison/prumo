//! A sincronia dos índices de referência em `index_history`: o que falta antes
//! e depois do que já está guardado, pedido à fonte ([`HistoryProvider`]) e
//! gravado. Duas tarefas chamam: a diária do Desempenho (todos os índices,
//! desde a primeira foto, revisando os últimos dias) e o refazer da tabela do
//! Rastreador (os índices do retorno no período e o CDI, só os últimos
//! [`crate::market::HISTORY_DAYS`] dias e só até o pregão da tabela; não
//! depende de `SNAPSHOT_AT`). Quem decide desde quando e até quando é quem
//! chama ([`Want`]); aqui fica só o pedido e a gravação.

use time::{Date, Duration, OffsetDateTime};

use crate::domain::price_check;
use crate::history::{HistoryProvider, IndexCode, Series, IBOV_SYMBOL};
use crate::store::{Store, StoreError};

/// Se a sincronia pede de novo os últimos dias para corrigir o que a fonte
/// mudou: só a tarefa diária do Desempenho (as outras só pedem o que falta).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Revise {
    Recent,
    No,
}

/// A folga do começo de uma série com começo fixo: a primeira data guardada
/// até uma semana depois do começo pedido conta como o começo (o começo cai
/// em feriado ou fim de semana, e pedir esse buraco toda vez não traz nada).
pub const START_SLACK_DAYS: i64 = 7;

/// O que uma tarefa quer de um índice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Want {
    pub code: IndexCode,
    /// A primeira data que precisa estar guardada.
    pub start: Date,
    /// `true`: o começo é fixo (um piso, como 2011 ou os últimos ~420 dias),
    /// e vale a folga [`START_SLACK_DAYS`].
    pub floor: bool,
    /// A última data pedida (hoje, ou o pregão da tabela).
    pub to: Date,
}

/// Os trechos a pedir: o que falta antes do que está guardado (a série pode
/// passar a começar mais cedo) e depois dele; com [`Revise::Recent`], os
/// últimos dias de novo (o upsert corrige). Trecho vazio fica de fora.
pub fn ranges(
    want: &Want,
    bounds: Option<(Date, Date)>,
    revise: Revise,
    now: OffsetDateTime,
) -> Vec<(Date, Date)> {
    let ranges = match bounds {
        None => vec![(want.start, want.to)],
        Some((first, last)) => {
            let start = if want.floor && first <= want.start + Duration::days(START_SLACK_DAYS) {
                first
            } else {
                want.start
            };
            let next = last + Duration::days(1);
            let next = match revise {
                Revise::Recent if !want.code.monthly() => next.min(price_check::revise_from(now)),
                _ => next,
            };
            vec![(start, first - Duration::days(1)), (next, want.to)]
        }
    };
    ranges.into_iter().filter(|(from, to)| from <= to).collect()
}

/// Pede e grava o que falta de cada índice. Falha da fonte vai ao log e o
/// índice fica como estava; falha do banco para a sincronia. Devolve quantos
/// valores foram gravados.
pub async fn sync(
    store: &Store,
    history: &dyn HistoryProvider,
    wants: &[Want],
    now: OffsetDateTime,
    revise: Revise,
) -> Result<usize, StoreError> {
    let mut stored = 0;
    for want in wants {
        let code = want.code;
        let bounds = store.index_bounds(code).await?;
        for (from, to) in ranges(want, bounds, revise, now) {
            match history.index(code, from, to).await {
                Ok(values) => {
                    // Índice da B3 do pregão aberto não entra: é o valor do
                    // meio do dia, não o fechamento. O horário de fechamento é
                    // o da B3, o mesmo do Ibovespa.
                    let values: Series = values
                        .into_iter()
                        .filter(|(date, _)| {
                            !code.b3_close() || price_check::settled(IBOV_SYMBOL, *date, now)
                        })
                        .collect();
                    stored += values.len();
                    store.upsert_index(code, &values).await?;
                }
                Err(error) => {
                    tracing::warn!(index = code.as_str(), error = %error, "indice nao baixado");
                }
            }
        }
    }
    Ok(stored)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::{date, datetime};

    const NOW: OffsetDateTime = datetime!(2026-12-11 23:00 UTC);

    fn want(code: IndexCode, start: Date, floor: bool, to: Date) -> Want {
        Want {
            code,
            start,
            floor,
            to,
        }
    }

    #[test]
    fn nothing_stored_asks_the_whole_window() {
        let w = want(
            IndexCode::Smll,
            date!(2025 - 10 - 17),
            true,
            date!(2026 - 12 - 10),
        );
        assert_eq!(
            ranges(&w, None, Revise::No, NOW),
            vec![(date!(2025 - 10 - 17), date!(2026 - 12 - 10))]
        );
    }

    #[test]
    fn a_fixed_start_on_a_weekend_is_not_asked_again() {
        // O piso caiu num sábado; a fonte começou na segunda.
        let w = want(
            IndexCode::Smll,
            date!(2025 - 10 - 18),
            true,
            date!(2026 - 12 - 10),
        );
        let stored = Some((date!(2025 - 10 - 20), date!(2026 - 12 - 10)));
        assert!(ranges(&w, stored, Revise::No, NOW).is_empty());
        // Sem piso fixo, o buraco do começo é pedido (a regra de sempre da
        // série que começa na primeira foto).
        let loose = Want { floor: false, ..w };
        assert_eq!(
            ranges(&loose, stored, Revise::No, NOW),
            vec![(date!(2025 - 10 - 18), date!(2025 - 10 - 19))]
        );
    }

    #[test]
    fn only_up_to_the_wanted_end_and_the_recent_days_on_revise() {
        let w = want(
            IndexCode::Ifix,
            date!(2025 - 10 - 17),
            true,
            date!(2026 - 12 - 10),
        );
        // Já guardado até o pregão pedido: nada a pedir.
        let full = Some((date!(2025 - 10 - 17), date!(2026 - 12 - 10)));
        assert!(ranges(&w, full, Revise::No, NOW).is_empty());
        // Falta o último pregão.
        let behind = Some((date!(2025 - 10 - 17), date!(2026 - 12 - 09)));
        assert_eq!(
            ranges(&w, behind, Revise::No, NOW),
            vec![(date!(2026 - 12 - 10), date!(2026 - 12 - 10))]
        );
        // A tarefa diária pede os últimos dias de novo.
        let today = want(
            IndexCode::Ifix,
            date!(2025 - 10 - 17),
            true,
            date!(2026 - 12 - 11),
        );
        assert_eq!(
            ranges(&today, full, Revise::Recent, NOW),
            vec![(price_check::revise_from(NOW), date!(2026 - 12 - 11))]
        );
        // O IPCA (mensal) não é revisado.
        let ipca = want(
            IndexCode::Ipca,
            date!(2025 - 10 - 01),
            false,
            date!(2026 - 12 - 11),
        );
        let months = Some((date!(2025 - 10 - 01), date!(2026 - 11 - 01)));
        assert_eq!(
            ranges(&ipca, months, Revise::Recent, NOW),
            vec![(date!(2026 - 11 - 02), date!(2026 - 12 - 11))]
        );
    }

    #[test]
    fn a_series_that_must_start_earlier_asks_the_gap_before() {
        let w = want(
            IndexCode::Cdi,
            date!(2025 - 10 - 17),
            true,
            date!(2026 - 12 - 09),
        );
        let late = Some((date!(2025 - 11 - 13), date!(2026 - 12 - 09)));
        assert_eq!(
            ranges(&w, late, Revise::No, NOW),
            vec![(date!(2025 - 10 - 17), date!(2025 - 11 - 12))]
        );
    }
}
