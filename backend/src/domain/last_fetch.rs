//! A última busca de um item numa fonte de fora que se consulta sob demanda (as
//! manchetes de um papel, os documentos de um fundo): se o que há está em dia, se
//! é hora de buscar ou se é preciso esperar. É a regra das reservas do banco
//! (`Store::claim_news_fetch`, `Store::claim_fund_documents`), que decidem de novo
//! antes de buscar; aqui ela diz à tela em que pé está.

use time::{Duration, OffsetDateTime};

/// O que ficou registrado da última busca.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LastFetch {
    /// A última que deu certo.
    pub fetched_at: Option<OffsetDateTime>,
    /// A última tentativa.
    pub attempted_at: Option<OffsetDateTime>,
    /// Se a última tentativa falhou.
    pub failed: bool,
}

/// Os intervalos da fonte.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// Quanto vale uma busca que deu certo.
    pub ttl: Duration,
    /// Quanto esperar depois de uma falha.
    pub retry: Duration,
}

/// Em que pé está o item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Buscado há menos que o intervalo.
    Fresh,
    /// Nunca buscado, ou já passou do intervalo: é hora.
    Due,
    /// A última busca falhou, e ainda não é hora de tentar de novo.
    Waiting,
}

/// Em que pé está `last` em `now`, no ritmo da fonte.
pub fn standing(last: Option<&LastFetch>, pace: Pace, now: OffsetDateTime) -> Standing {
    let Some(last) = last else {
        return Standing::Due;
    };
    if last.fetched_at.is_some_and(|at| now - at < pace.ttl) {
        return Standing::Fresh;
    }
    let waiting = last.failed && last.attempted_at.is_some_and(|at| now - at < pace.retry);
    if waiting {
        Standing::Waiting
    } else {
        Standing::Due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn the_pace_of_the_source_decides() {
        let now = datetime!(2026-12-23 14:30 UTC);
        let pace = Pace {
            ttl: Duration::hours(6),
            retry: Duration::hours(3),
        };
        let ago = |hours: i64| Some(now - Duration::hours(hours));
        let fetch = |fetched: Option<i64>, attempted: i64, failed: bool| LastFetch {
            fetched_at: fetched.and_then(ago),
            attempted_at: ago(attempted),
            failed,
        };
        for (last, expected) in [
            (None, Standing::Due),
            // Reservado por alguém que está buscando agora: ainda não chegou.
            (Some(LastFetch::default()), Standing::Due),
            (Some(fetch(Some(5), 5, false)), Standing::Fresh),
            (Some(fetch(Some(6), 6, false)), Standing::Due),
            (Some(fetch(None, 1, true)), Standing::Waiting),
            (Some(fetch(Some(9), 1, true)), Standing::Waiting),
            (Some(fetch(Some(9), 3, true)), Standing::Due),
        ] {
            assert_eq!(standing(last.as_ref(), pace, now), expected, "{last:?}");
        }
    }
}
