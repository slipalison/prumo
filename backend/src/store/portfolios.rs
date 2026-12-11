//! As carteiras da pessoa (migração 0045). Contrato das consultas por carteira
//! em `docs/api.md`, "Carteiras": leitura recebe `&Scope` e filtra
//! `portfolio_id = any($1)`; escrita recebe `PortfolioId`.

use serde_json::{json, Map, Value};
use sqlx::{Postgres, Transaction as DbTransaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::assistant_changes::{record_change, NewChange};
use super::{Store, StoreError};
use crate::domain::portfolio::{PortfolioId, Scope};

/// Nome da carteira 1 de quem chega. Texto que a pessoa lê.
pub const FIRST_PORTFOLIO_NAME: &str = "Minha carteira";
/// Nome do titular da própria pessoa.
pub const SELF_TAXPAYER_NAME: &str = "Eu";
/// Quantas carteiras uma pessoa pode ter (arquivadas inclusive): "Todas" e as
/// tarefas diárias percorrem cada uma.
pub const MAX_PORTFOLIOS: usize = 20;

/// O que muda numa carteira (`PATCH /portfolios/{id}`); `None` = fica.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PortfolioChanges {
    pub name: Option<String>,
    /// A posição nova (1 = primeira); as outras se ajeitam em volta.
    pub position: Option<i16>,
    /// `Some(None)` tira a carteira do IR.
    pub taxpayer_id: Option<Option<Uuid>>,
    pub archived: Option<bool>,
}

/// Por que a criação ou a mudança não entrou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortfolioRefusal {
    NotFound,
    /// Outra carteira da pessoa já tem esse nome.
    NameTaken,
    /// A carteira 1 não é arquivada (a rota sem prefixo aponta para ela).
    FirstNotArchived,
    /// O titular não é da pessoa.
    UnknownTaxpayer,
    /// A pessoa já tem [`MAX_PORTFOLIOS`].
    Limit,
}

const PORTFOLIO_COLUMNS: &str = "id, name, position, taxpayer_id, cash_since, archived_at";

/// Uma escrita por pessoa de cada vez na lista de carteiras: duas criações
/// não passam juntas do limite, duas reordenações não se cruzam.
pub(crate) async fn lock_person(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
) -> Result<(), StoreError> {
    sqlx::query("select pg_advisory_xact_lock(hashtext('portfolios:' || $1::text))")
        .bind(user)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Portfolio {
    pub id: PortfolioId,
    pub name: String,
    pub position: i16,
    /// O titular do IR; nulo = a carteira fica fora do IR.
    pub taxpayer_id: Option<Uuid>,
    /// A partir de quando o caixa da carteira conta (`domain::cash`).
    pub cash_since: Date,
    pub archived_at: Option<OffsetDateTime>,
}

type PortfolioRow = (
    Uuid,
    String,
    i16,
    Option<Uuid>,
    Date,
    Option<OffsetDateTime>,
);

fn from_row((id, name, position, taxpayer_id, cash_since, archived_at): PortfolioRow) -> Portfolio {
    Portfolio {
        id: PortfolioId(id),
        name,
        position,
        taxpayer_id,
        cash_since,
        archived_at,
    }
}

async fn portfolio_in(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    id: PortfolioId,
) -> Result<Option<Portfolio>, StoreError> {
    let row: Option<PortfolioRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "select {PORTFOLIO_COLUMNS} from portfolios where user_id = $1 and id = $2"
    )))
    .bind(user)
    .bind(id.0)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(from_row))
}

/// Os campos que mudaram de `before` para `after`, no formato do histórico do
/// assistente: (antes, depois), só as chaves trocadas.
fn changed_fields(
    before: &Portfolio,
    after: &Portfolio,
) -> (Map<String, Value>, Map<String, Value>) {
    let mut was = Map::new();
    let mut is = Map::new();
    let mut put = |key: &str, old: Value, new: Value| {
        if old != new {
            was.insert(key.to_owned(), old);
            is.insert(key.to_owned(), new);
        }
    };
    put("name", json!(before.name), json!(after.name));
    put("position", json!(before.position), json!(after.position));
    put(
        "taxpayer_id",
        json!(before.taxpayer_id),
        json!(after.taxpayer_id),
    );
    put(
        "archived",
        json!(before.archived_at.is_some()),
        json!(after.archived_at.is_some()),
    );
    (was, is)
}

/// Muda nome, posição, titular e arquivamento de uma carteira da pessoa, na
/// transação de quem chama (que já tem [`lock_person`]). Recusada, quem
/// chama desfaz a transação.
pub(crate) async fn update_portfolio_in(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    id: PortfolioId,
    changes: &PortfolioChanges,
) -> Result<Result<Portfolio, PortfolioRefusal>, StoreError> {
    let found: Option<(Uuid,)> =
        sqlx::query_as("select id from portfolios where user_id = $1 and id = $2")
            .bind(user)
            .bind(id.0)
            .fetch_optional(&mut **tx)
            .await?;
    if found.is_none() {
        return Ok(Err(PortfolioRefusal::NotFound));
    }
    if changes.archived == Some(true) && id.is_first_of(user) {
        return Ok(Err(PortfolioRefusal::FirstNotArchived));
    }
    if let Some(name) = &changes.name {
        let renamed = sqlx::query("update portfolios set name = $3 where user_id = $1 and id = $2")
            .bind(user)
            .bind(id.0)
            .bind(name)
            .execute(&mut **tx)
            .await;
        match renamed {
            Ok(_) => {}
            Err(error) if super::is_unique_violation(&error) => {
                return Ok(Err(PortfolioRefusal::NameTaken))
            }
            Err(error) => return Err(error.into()),
        }
    }
    if let Some(taxpayer) = changes.taxpayer_id {
        if let Some(taxpayer) = taxpayer {
            if !taxpayer_known(tx, user, taxpayer).await? {
                return Ok(Err(PortfolioRefusal::UnknownTaxpayer));
            }
        }
        sqlx::query("update portfolios set taxpayer_id = $3 where user_id = $1 and id = $2")
            .bind(user)
            .bind(id.0)
            .bind(taxpayer)
            .execute(&mut **tx)
            .await?;
    }
    if let Some(archived) = changes.archived {
        sqlx::query(
            "update portfolios
                set archived_at = case when $3 then coalesce(archived_at, now()) end
              where user_id = $1 and id = $2",
        )
        .bind(user)
        .bind(id.0)
        .bind(archived)
        .execute(&mut **tx)
        .await?;
    }
    if let Some(position) = changes.position {
        // A ordem inteira de novo, 1, 2, 3…: a carteira vai para a posição
        // pedida (limitada às que existem) e as outras andam uma casa.
        let order: Vec<(Uuid,)> = sqlx::query_as(
            "select id from portfolios where user_id = $1 order by position, name, id",
        )
        .bind(user)
        .fetch_all(&mut **tx)
        .await?;
        let mut ids: Vec<Uuid> = order
            .into_iter()
            .map(|(p,)| p)
            .filter(|p| *p != id.0)
            .collect();
        let at = usize::try_from(position.max(1) - 1)
            .unwrap_or(0)
            .min(ids.len());
        ids.insert(at, id.0);
        sqlx::query(
            "update portfolios p set position = o.n
               from unnest($2::uuid[]) with ordinality as o (id, n)
              where p.user_id = $1 and p.id = o.id",
        )
        .bind(user)
        .bind(&ids)
        .execute(&mut **tx)
        .await?;
    }
    portfolio_in(tx, user, id)
        .await?
        .map(Ok)
        .ok_or(StoreError::NotFound)
}

async fn taxpayer_known(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    taxpayer: Uuid,
) -> Result<bool, StoreError> {
    let known: Option<(Uuid,)> =
        sqlx::query_as("select id from taxpayers where user_id = $1 and id = $2")
            .bind(user)
            .bind(taxpayer)
            .fetch_optional(&mut **tx)
            .await?;
    Ok(known.is_some())
}

impl Store {
    /// As carteiras da pessoa, arquivadas inclusive, na ordem dela.
    pub async fn portfolios(&self, user: Uuid) -> Result<Vec<Portfolio>, StoreError> {
        let rows: Vec<PortfolioRow> = sqlx::query_as(
            "select id, name, position, taxpayer_id, cash_since, archived_at
               from portfolios where user_id = $1
              order by position, name, id",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(from_row).collect())
    }

    /// A carteira, se for da pessoa (de outra pessoa = não existe).
    pub async fn portfolio(
        &self,
        user: Uuid,
        id: PortfolioId,
    ) -> Result<Option<Portfolio>, StoreError> {
        let row: Option<PortfolioRow> = sqlx::query_as(
            "select id, name, position, taxpayer_id, cash_since, archived_at
               from portfolios where user_id = $1 and id = $2",
        )
        .bind(user)
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(from_row))
    }

    /// Uma carteira nova no fim da ordem, com o caixa começando hoje
    /// (Brasília). O titular do IR: `None`, o "Eu"; `Some(None)`, fora do IR;
    /// `Some(Some(id))`, um titular da pessoa. Com `change` (o assistente), a
    /// criação entra no histórico na mesma transação.
    pub async fn create_portfolio(
        &self,
        user: Uuid,
        name: &str,
        taxpayer: Option<Option<Uuid>>,
        change: Option<&NewChange<'_>>,
    ) -> Result<Result<Portfolio, PortfolioRefusal>, StoreError> {
        let mut tx = self.pool.begin().await?;
        lock_person(&mut tx, user).await?;
        let (count, last): (i64, Option<i16>) =
            sqlx::query_as("select count(*), max(position) from portfolios where user_id = $1")
                .bind(user)
                .fetch_one(&mut *tx)
                .await?;
        if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_PORTFOLIOS {
            return Ok(Err(PortfolioRefusal::Limit));
        }
        let taxpayer = match taxpayer {
            None => {
                let (own,): (Uuid,) =
                    sqlx::query_as("select id from taxpayers where user_id = $1 and is_self")
                        .bind(user)
                        .fetch_one(&mut *tx)
                        .await?;
                Some(own)
            }
            Some(Some(chosen)) => {
                if !taxpayer_known(&mut tx, user, chosen).await? {
                    return Ok(Err(PortfolioRefusal::UnknownTaxpayer));
                }
                Some(chosen)
            }
            Some(None) => None,
        };
        let created: Result<PortfolioRow, sqlx::Error> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "insert into portfolios (id, user_id, name, position, taxpayer_id, cash_since)
             values ($1, $2, $3, $4, $5, (now() at time zone 'America/Sao_Paulo')::date)
             returning {PORTFOLIO_COLUMNS}"
            )))
            .bind(Uuid::new_v4())
            .bind(user)
            .bind(name)
            .bind(last.unwrap_or(0).saturating_add(1))
            .bind(taxpayer)
            .fetch_one(&mut *tx)
            .await;
        let row = match created {
            Ok(row) => row,
            Err(error) if super::is_unique_violation(&error) => {
                return Ok(Err(PortfolioRefusal::NameTaken))
            }
            Err(error) => return Err(error.into()),
        };
        let created = from_row(row);
        if let Some(change) = change {
            let change = NewChange {
                portfolio: Some(created.id),
                after: Some(json!({ "name": created.name, "taxpayer_id": created.taxpayer_id })),
                ..change.clone()
            };
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(Ok(created))
    }

    /// Muda nome, posição, titular e arquivamento de uma carteira da pessoa,
    /// tudo ou nada. Com `change` (o assistente), a mudança que trocou algum
    /// campo entra no histórico na mesma transação, com o antes e o depois
    /// só dos campos trocados.
    pub async fn update_portfolio(
        &self,
        user: Uuid,
        id: PortfolioId,
        changes: &PortfolioChanges,
        change: Option<&NewChange<'_>>,
    ) -> Result<Result<Portfolio, PortfolioRefusal>, StoreError> {
        let mut tx = self.pool.begin().await?;
        lock_person(&mut tx, user).await?;
        let Some(before) = portfolio_in(&mut tx, user, id).await? else {
            return Ok(Err(PortfolioRefusal::NotFound));
        };
        let after = match update_portfolio_in(&mut tx, user, id, changes).await? {
            Ok(after) => after,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let (was, is) = changed_fields(&before, &after);
        if let Some(change) = change.filter(|_| !is.is_empty()) {
            let change = NewChange {
                portfolio: Some(id),
                before: Some(Value::Object(was)),
                after: Some(Value::Object(is)),
                ..change.clone()
            };
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(Ok(after))
    }

    /// As carteiras de "Todas": as não arquivadas, na ordem da pessoa.
    pub async fn active_portfolio_ids(&self, user: Uuid) -> Result<Vec<PortfolioId>, StoreError> {
        let rows: Vec<(Uuid,)> = sqlx::query_as(
            "select id from portfolios
              where user_id = $1 and archived_at is null
              order by position, name, id",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(id,)| PortfolioId(id)).collect())
    }

    /// A união das carteiras da pessoa ("Todas"): o alcance das rotas da
    /// pessoa que marcam "está na carteira" e das tarefas que olham a pessoa
    /// inteira.
    pub async fn person_scope(&self, user: Uuid) -> Result<Scope, StoreError> {
        Ok(Scope::All {
            user,
            ids: self.active_portfolio_ids(user).await?,
        })
    }
}

/// Garante a carteira 1 e o titular "Eu" da pessoa, com o id dela. O gatilho
/// de `users` (0045/0046) já cria os dois quando a pessoa entra; aqui é o
/// caminho do código, que não depende dele. O caixa começa hoje (Brasília):
/// `users.cash_since` sai na 0046, e este caminho não o lê mais.
pub(super) async fn ensure_first_portfolio(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
) -> Result<(), StoreError> {
    sqlx::query(
        "insert into taxpayers (id, user_id, name, is_self, created_at)
         select id, id, $2, true, created_at from users where id = $1
         on conflict do nothing",
    )
    .bind(user)
    .bind(SELF_TAXPAYER_NAME)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "insert into portfolios (id, user_id, name, position, taxpayer_id, cash_since, created_at)
         select id, id, $2, 1, id, (now() at time zone 'America/Sao_Paulo')::date, created_at
           from users where id = $1
         on conflict do nothing",
    )
    .bind(user)
    .bind(FIRST_PORTFOLIO_NAME)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
