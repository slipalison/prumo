//! Onde as leituras de Planejar procuram, pelo `portfolio` pedido. O app abre
//! a carteira quando a pessoa tem uma só (e nem mostra "Todas",
//! `frontend/src/app/portfolioScope.ts`); com várias, a pessoa escolhe. Sem
//! `portfolio`, o assistente faz o mesmo: a única carteira ativa ou, com
//! várias, "Todas" e cada carteira, cada uma no seu alcance.

use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

use super::super::contribute::{means_all, pick_objective_in, Reached};
use super::super::inputs::{self, PortfolioRef};
use super::super::tools::{Ctx, Refusal};
use crate::domain::income::{today_in_brazil, ObjectiveKind};
use crate::domain::objectives::MAX_MONTHS;
use crate::domain::portfolio::Scope;
use crate::store::Objective;

/// O alcance pedido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Reach {
    /// "Todas", pedida pelo nome.
    All,
    /// Uma carteira: a pedida ou, sem pedido, a única ativa.
    One(PortfolioRef),
    /// Sem pedido, com mais de uma carteira ativa (ou nenhuma): "Todas" e
    /// cada carteira.
    Every(Vec<PortfolioRef>),
}

impl Reach {
    pub(super) fn of(active: &[PortfolioRef], raw: Option<&str>) -> Result<Self, Refusal> {
        let raw = raw.map(str::trim).filter(|r| !r.is_empty());
        match inputs::pick_portfolio(active, raw) {
            Ok(Some(chosen)) => return Ok(Reach::One(chosen)),
            Ok(None) => {}
            Err(_) if raw.is_some_and(means_all) => return Ok(Reach::All),
            Err(refusal) => return Err(refusal),
        }
        Ok(match active {
            [only] => Reach::One(only.clone()),
            _ => Reach::Every(active.to_vec()),
        })
    }

    /// Onde a lista dos objetivos lê (`None` é "Todas").
    pub(super) fn listed(&self) -> Vec<Option<PortfolioRef>> {
        match self {
            Reach::All => vec![None],
            Reach::One(p) => vec![Some(p.clone())],
            Reach::Every(list) => every(list),
        }
    }

    /// Onde um objetivo pedido é procurado: numa carteira, também em "Todas"
    /// (como o Aportar).
    pub(super) fn searched(&self) -> Vec<Option<PortfolioRef>> {
        match self {
            Reach::All => vec![None],
            Reach::One(p) => vec![Some(p.clone()), None],
            Reach::Every(list) => every(list),
        }
    }

    /// O alcance de uma leitura que soma (a régua, as calculadoras): a
    /// carteira, ou "Todas" (`None`).
    pub(super) fn single(&self) -> Option<&PortfolioRef> {
        match self {
            Reach::One(p) => Some(p),
            _ => None,
        }
    }

    /// Onde a busca de um objetivo passou, na frase de quem não foi achado.
    pub(super) fn place_text(&self) -> &'static str {
        match self {
            Reach::All => "em \"Todas\"",
            Reach::One(_) => "nesta carteira nem em \"Todas\"",
            Reach::Every(_) => "em \"Todas\" nem nas carteiras ativas",
        }
    }
}

fn every(list: &[PortfolioRef]) -> Vec<Option<PortfolioRef>> {
    std::iter::once(None)
        .chain(list.iter().cloned().map(Some))
        .collect()
}

/// Um lugar lido: o alcance, a carteira (`None` é "Todas") e os objetivos
/// guardados dele, lidos uma vez.
pub(super) struct Place {
    pub(super) scope: Scope,
    pub(super) portfolio: Option<PortfolioRef>,
    pub(super) stored: Vec<Objective>,
}

/// O alcance de uma carteira, ou de "Todas".
pub(super) async fn scope_of(
    ctx: &Ctx<'_>,
    portfolio: Option<&PortfolioRef>,
) -> Result<Scope, Refusal> {
    match portfolio {
        Some(p) => Ok(Scope::One(p.id)),
        None => Ok(ctx.store.person_scope(ctx.user).await?),
    }
}

/// Os lugares, com os objetivos de cada um.
pub(super) async fn places(
    ctx: &Ctx<'_>,
    list: Vec<Option<PortfolioRef>>,
) -> Result<Vec<Place>, Refusal> {
    let mut out = Vec::with_capacity(list.len());
    for portfolio in list {
        let scope = scope_of(ctx, portfolio.as_ref()).await?;
        let stored = ctx.store.objectives(&scope).await?;
        out.push(Place {
            scope,
            portfolio,
            stored,
        });
    }
    Ok(out)
}

/// O objetivo achado: em que lugar, e como o resolvedor o descreve.
#[derive(Debug)]
pub(super) struct Found {
    pub(super) at: usize,
    pub(super) id: Uuid,
    pub(super) name: String,
    pub(super) kind: ObjectiveKind,
    pub(super) json: Value,
}

/// O objetivo pedido entre os lugares (pelo id, pelo nome ou pelo tipo, o
/// resolvedor do Aportar): achou num, usa; o mesmo nome em vários recusa
/// como ambíguo, com onde cada um está.
pub(super) fn find(places: &[Place], raw: &str, place_text: &str) -> Result<Found, Refusal> {
    let pool: Vec<Reached> = places
        .iter()
        .flat_map(|place| {
            place.stored.iter().map(|o| match &place.portfolio {
                Some(p) => Reached::of_portfolio(o.clone(), p),
                None => Reached::new(o.clone(), "all"),
            })
        })
        .collect();
    let found = pick_objective_in(&pool, raw, place_text)?;
    let id = found.objective.id;
    let at = places
        .iter()
        .position(|p| p.stored.iter().any(|o| o.id == id))
        .ok_or_else(|| Refusal::new("refused_not_found", "Objetivo não encontrado."))?;
    Ok(Found {
        at,
        id,
        name: found.name.clone(),
        kind: found.objective.kind,
        json: found.json(),
    })
}

/// O `objective` pedido, sem espaço nas pontas; vazio vale como não pedido.
pub(super) fn objective_arg(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|r| !r.is_empty())
}

/// O prazo "só para ver" (`AAAA-MM`), no máximo [`MAX_MONTHS`] meses depois
/// do mês de hoje (o horizonte da projeção). Vazio vale como não pedido; o
/// mês de hoje ou antes a rota recusa com o motivo dela.
pub(super) fn deadline_arg(
    raw: Option<&str>,
    now: OffsetDateTime,
) -> Result<Option<String>, Refusal> {
    let Some(raw) = raw.map(str::trim).filter(|r| !r.is_empty()) else {
        return Ok(None);
    };
    let wrong = || Refusal::invalid("deadline vai no formato AAAA-MM, como 2035-06.");
    let (year, month) = raw.split_once('-').ok_or_else(wrong)?;
    let well_formed = year.len() == 4 && month.len() == 2;
    let year: i64 = year.parse().map_err(|_| wrong())?;
    let month: i64 = month.parse().map_err(|_| wrong())?;
    if !well_formed || !(1..=12).contains(&month) {
        return Err(wrong());
    }
    let today = today_in_brazil(now);
    let this = i64::from(today.year()) * 12 + i64::from(u8::from(today.month())) - 1;
    let asked = year * 12 + month - 1;
    let last = this + i64::from(MAX_MONTHS);
    if asked > last {
        return Err(Refusal::invalid(format!(
            "deadline vai até {:04}-{:02} ({MAX_MONTHS} meses depois do mês de hoje, o horizonte \
             da projeção).",
            last.div_euclid(12),
            last.rem_euclid(12) + 1
        )));
    }
    Ok(Some(raw.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::portfolio::PortfolioId;
    use time::macros::datetime;

    fn portfolio(name: &str) -> PortfolioRef {
        PortfolioRef {
            id: PortfolioId(Uuid::new_v4()),
            name: name.to_owned(),
        }
    }

    #[test]
    fn without_portfolio_the_only_one_or_every_one() {
        let one = portfolio("Minha carteira");
        let other = portfolio("Renda");
        assert_eq!(
            Reach::of(std::slice::from_ref(&one), None).unwrap(),
            Reach::One(one.clone())
        );
        assert_eq!(
            Reach::of(std::slice::from_ref(&one), Some("  ")).unwrap(),
            Reach::One(one.clone())
        );
        let both = vec![one.clone(), other.clone()];
        let every = Reach::of(&both, None).unwrap();
        assert_eq!(every, Reach::Every(both.clone()));
        assert_eq!(every.listed(), vec![None, Some(one.clone()), Some(other)]);
        assert_eq!(every.single(), None);
        assert_eq!(Reach::of(&both, Some("todas")).unwrap(), Reach::All);
        let chosen = Reach::of(&both, Some("renda")).unwrap();
        assert_eq!(chosen.searched().len(), 2);
        assert_eq!(chosen.listed().len(), 1);
        assert!(Reach::of(&both, Some("Outra")).is_err());
        assert_eq!(Reach::of(&[], None).unwrap(), Reach::Every(vec![]));
        assert_eq!(Reach::All.listed(), vec![None]);
        assert!(Reach::All.place_text().contains("Todas"));
    }

    #[test]
    fn the_deadline_has_the_projection_horizon() {
        let now = datetime!(2026-12-15 12:00 UTC);
        assert_eq!(deadline_arg(None, now).unwrap(), None);
        assert_eq!(deadline_arg(Some(" "), now).unwrap(), None);
        assert_eq!(
            deadline_arg(Some("2030-06"), now).unwrap().as_deref(),
            Some("2030-06")
        );
        // Cem anos depois do mês de hoje: o último mês que vale.
        assert!(deadline_arg(Some("2126-12"), now).is_ok());
        let far = deadline_arg(Some("2127-01"), now).unwrap_err();
        assert!(far.message.contains("até 2126-12"), "{}", far.message);
        assert!(deadline_arg(Some("9999-12"), now).is_err());
        for wrong in ["2030", "2030-13", "30-01", "2030-1", "abcd-ef"] {
            let refused = deadline_arg(Some(wrong), now).unwrap_err();
            assert!(refused.message.contains("AAAA-MM"), "{wrong}");
        }
        // O passado vai para a rota, que recusa com o motivo dela.
        assert!(deadline_arg(Some("2000-01"), now).is_ok());
    }

    #[test]
    fn the_objective_argument_is_trimmed() {
        assert_eq!(
            objective_arg(Some("  Renda mensal  ")),
            Some("Renda mensal")
        );
        assert_eq!(objective_arg(Some("")), None);
        assert_eq!(objective_arg(None), None);
    }
}
