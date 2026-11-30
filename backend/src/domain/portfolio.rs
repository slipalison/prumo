//! Carteiras: de qual carteira (ou de todas) um pedido fala.
//!
//! A carteira 1 de cada pessoa tem o mesmo id da pessoa (migração 0045): é a
//! carteira das rotas sem prefixo, para sempre. Contrato em `docs/api.md`,
//! "Carteiras".

use serde::Serialize;
use uuid::Uuid;

/// O id de uma carteira.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct PortfolioId(pub Uuid);

impl PortfolioId {
    /// A carteira 1 da pessoa: o id dela.
    pub fn first_of(user: Uuid) -> Self {
        Self(user)
    }

    /// É a carteira 1 de `user`.
    pub fn is_first_of(self, user: Uuid) -> bool {
        self.0 == user
    }

    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

/// O alcance de uma leitura: uma carteira, ou todas as da pessoa ("Todas").
///
/// A consulta filtra `portfolio_id = any($1)` com [`Scope::ids`], que vale
/// para os dois casos. "Todas" só lê: escrita pede uma carteira só
/// (`http::portfolios::WritablePortfolio`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    One(PortfolioId),
    /// As carteiras não arquivadas da pessoa, na ordem dela (nunca vazia: a
    /// carteira 1 não é arquivada).
    All {
        user: Uuid,
        ids: Vec<PortfolioId>,
    },
}

impl Scope {
    /// A carteira 1 da pessoa (a das rotas sem prefixo).
    pub fn first_of(user: Uuid) -> Self {
        Scope::One(PortfolioId::first_of(user))
    }

    /// As carteiras do alcance, para o `any($1)`.
    pub fn ids(&self) -> Vec<Uuid> {
        match self {
            Scope::One(id) => vec![id.0],
            Scope::All { ids, .. } => ids.iter().map(|id| id.0).collect(),
        }
    }

    /// A carteira, quando o alcance é uma só.
    pub fn one(&self) -> Option<PortfolioId> {
        match self {
            Scope::One(id) => Some(*id),
            Scope::All { .. } => None,
        }
    }

    pub fn is_all(&self) -> bool {
        matches!(self, Scope::All { .. })
    }

    /// A carteira, quando o alcance é uma só — inclusive "Todas" com uma
    /// carteira só, que responde o mesmo que ela (metas, por exemplo).
    pub fn single(&self) -> Option<PortfolioId> {
        match self {
            Scope::One(id) => Some(*id),
            Scope::All { ids, .. } => match ids.as_slice() {
                [only] => Some(*only),
                _ => None,
            },
        }
    }
}

/// O que vem logo depois de `/api/v1/portfolios/` no caminho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selector {
    One(PortfolioId),
    All,
}

impl Selector {
    /// `all` ou um uuid; o resto não é carteira.
    pub fn parse(segment: &str) -> Option<Self> {
        if segment == "all" {
            return Some(Selector::All);
        }
        Uuid::parse_str(segment)
            .ok()
            .map(|id| Selector::One(PortfolioId(id)))
    }
}

/// Separa o prefixo de carteira de um caminho da API:
/// `/api/v1/portfolios/{pid}/resto` → (`pid`, `/api/v1/resto`). `None` quando
/// o caminho não tem prefixo — inclusive `/api/v1/portfolios` e
/// `/api/v1/portfolios/{id}`, que são rotas da própria lista. `Some(Err(()))`
/// quando o prefixo existe mas o `pid` não é `all` nem uuid.
pub fn split_prefix(path: &str) -> Option<Result<(Selector, String), ()>> {
    const PREFIX: &str = "/api/v1/portfolios/";
    let rest = path.strip_prefix(PREFIX)?;
    let (segment, tail) = rest.split_once('/')?;
    Some(
        Selector::parse(segment)
            .map(|selector| (selector, format!("/api/v1/{tail}")))
            .ok_or(()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "6f1c2a4e-8b1d-4c3e-9a55-0d2b7c9e1f00";

    #[test]
    fn the_first_portfolio_has_the_id_of_the_person() {
        let user = Uuid::new_v4();
        assert_eq!(PortfolioId::first_of(user).as_uuid(), user);
        assert!(PortfolioId::first_of(user).is_first_of(user));
        assert!(!PortfolioId(Uuid::new_v4()).is_first_of(user));
    }

    #[test]
    fn scope_ids_cover_one_and_all() {
        let a = PortfolioId(Uuid::new_v4());
        let b = PortfolioId(Uuid::new_v4());
        let one = Scope::One(a);
        assert_eq!(one.ids(), vec![a.0]);
        assert_eq!(one.one(), Some(a));
        assert!(!one.is_all());
        let all = Scope::All {
            user: a.0,
            ids: vec![a, b],
        };
        assert_eq!(all.ids(), vec![a.0, b.0]);
        assert_eq!(all.one(), None);
        assert!(all.is_all());
        assert_eq!(all.single(), None);
        assert_eq!(one.single(), Some(a));
        let alone = Scope::All {
            user: a.0,
            ids: vec![a],
        };
        assert_eq!(alone.single(), Some(a));
    }

    #[test]
    fn selector_is_all_or_a_uuid() {
        assert_eq!(Selector::parse("all"), Some(Selector::All));
        assert_eq!(
            Selector::parse(ID),
            Some(Selector::One(PortfolioId(Uuid::parse_str(ID).unwrap())))
        );
        assert_eq!(Selector::parse("ALL"), None);
        assert_eq!(Selector::parse("1"), None);
        assert_eq!(Selector::parse(""), None);
    }

    #[test]
    fn prefix_is_taken_out_of_the_path() {
        let id = PortfolioId(Uuid::parse_str(ID).unwrap());
        assert_eq!(
            split_prefix(&format!("/api/v1/portfolios/{ID}/assets/x")),
            Some(Ok((Selector::One(id), "/api/v1/assets/x".to_owned())))
        );
        assert_eq!(
            split_prefix("/api/v1/portfolios/all/portfolio/stream"),
            Some(Ok((Selector::All, "/api/v1/portfolio/stream".to_owned())))
        );
        assert_eq!(
            split_prefix("/api/v1/portfolios/all/"),
            Some(Ok((Selector::All, "/api/v1/".to_owned())))
        );
        assert_eq!(split_prefix("/api/v1/portfolios/abc/assets"), Some(Err(())));
    }

    #[test]
    fn paths_without_prefix_stay() {
        assert_eq!(split_prefix("/api/v1/portfolio"), None);
        assert_eq!(split_prefix("/api/v1/portfolios"), None);
        assert_eq!(split_prefix(&format!("/api/v1/portfolios/{ID}")), None);
        assert_eq!(split_prefix("/assets/app.js"), None);
        assert_eq!(split_prefix("/portfolios/all/x"), None);
    }
}
