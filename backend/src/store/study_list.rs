//! A lista de estudo dos EUA (`study_list`, migração 0059; proposta de Metas
//! § 4.3.6 e § 6.7, frente G): os papéis dos EUA que a pessoa quer na régua sem
//! ter na carteira. Os símbolos de todo mundo entram na união "de alguém" das
//! tarefas que já existem (a SEC e o N-PORT em `Store::sec_wanted_symbols`, o
//! Yahoo de primeiro pregão em `Store::us_instrument_candidates`, as respostas
//! automáticas em `Store::us_auto_answer_subjects`); nenhum leitor novo.

use std::collections::HashMap;

use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::assistant_changes::{record_change, NewChange};
use super::{lock_user, ListAdd, Store, StoreError};
use crate::domain::asset_class::AssetClass;
use crate::domain::fundamentals::us::sec_ticker;

/// Quantos papéis cabem na lista de uma pessoa.
pub const STUDY_LIST_LIMIT: usize = 100;

/// Um papel na lista de uma pessoa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudyEntry {
    pub symbol: String,
    /// Ações Internacionais ou REITs: a que a pessoa escolheu.
    pub asset_class: AssetClass,
    pub created_at: OffsetDateTime,
}

/// Onde está a leitura da SEC de um ETF dos EUA (a lista de fundos, o N-PORT e
/// o Risk/Return).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtfRead {
    /// A série está na lista de fundos e já tem carteira (N-PORT) ou custo.
    Ready,
    /// Na lista de fundos, ainda sem nada lido dela; ou a lista ainda não foi
    /// lida.
    Pending,
    /// A lista de fundos foi lida e o símbolo não está nela.
    NotInSec,
}

fn class_of(text: &str) -> Result<AssetClass, StoreError> {
    AssetClass::parse(text)
        .filter(|c| matches!(c, AssetClass::IntlStocks | AssetClass::UsReits))
        .ok_or_else(|| StoreError::Invalid(format!("classe da lista de estudo: {text}")))
}

impl Store {
    /// A lista de uma pessoa, pelo símbolo.
    pub async fn study_list(&self, user: Uuid) -> Result<Vec<StudyEntry>, StoreError> {
        let rows: Vec<(String, String, OffsetDateTime)> = sqlx::query_as(
            "select symbol, asset_class, created_at from study_list
              where user_id = $1 order by symbol",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(symbol, class, created_at)| {
                Ok(StudyEntry {
                    symbol,
                    asset_class: class_of(&class)?,
                    created_at,
                })
            })
            .collect()
    }

    /// Põe um papel na lista (ou troca a classe de quem já está). O limite é
    /// conferido numa transação que trava a pessoa: dois pedidos ao mesmo tempo
    /// não passam de [`STUDY_LIST_LIMIT`]. Com `change` (o assistente), a ação
    /// entra no histórico na mesma transação, só quando o papel entra; e a
    /// classe de quem já está fica a que a pessoa escolheu, porque o histórico
    /// só guarda o que a ação mudou.
    pub async fn add_to_study_list(
        &self,
        user: Uuid,
        symbol: &str,
        class: AssetClass,
        now: OffsetDateTime,
        change: Option<&NewChange<'_>>,
    ) -> Result<ListAdd, StoreError> {
        class_of(class.as_str())?;
        let mut tx = self.pool.begin().await?;
        lock_user(&mut tx, user).await?;
        let listed = study_since(&mut tx, user).await?;
        if listed.contains_key(symbol) {
            if change.is_none() {
                sqlx::query(
                    "update study_list set asset_class = $3 where user_id = $1 and symbol = $2",
                )
                .bind(user)
                .bind(symbol)
                .bind(class.as_str())
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
            return Ok(ListAdd::Kept);
        }
        if listed.len() >= STUDY_LIST_LIMIT {
            return Ok(ListAdd::Full);
        }
        insert_study(&mut tx, user, symbol, class, now).await?;
        if let Some(change) = change {
            record_change(&mut tx, change).await?;
        }
        tx.commit().await?;
        Ok(ListAdd::Added)
    }

    /// Tira um papel da lista e devolve a classe que ele tinha. Só a linha da
    /// lista: o que é de carteira (o ativo, o cache das respostas, a leitura
    /// da SEC) fica. Com `change` (o assistente), a ação entra no histórico,
    /// com a classe, na mesma transação. `NotFound`: não estava.
    pub async fn remove_from_study_list(
        &self,
        user: Uuid,
        symbol: &str,
        change: Option<&NewChange<'_>>,
    ) -> Result<AssetClass, StoreError> {
        let mut tx = self.pool.begin().await?;
        let class = delete_study(&mut tx, user, symbol)
            .await?
            .ok_or(StoreError::NotFound)?;
        if let Some(change) = change {
            let change = NewChange {
                asset_class: Some(class),
                ..change.clone()
            };
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(class)
    }

    /// Os papéis das listas de todo mundo, com a classe (um símbolo com duas
    /// classes, de duas pessoas, aparece duas vezes, como no cadastro).
    pub async fn study_list_symbols(&self) -> Result<Vec<(String, AssetClass)>, StoreError> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "select distinct symbol, asset_class from study_list order by symbol, asset_class",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(symbol, class)| class_of(&class).ok().map(|c| (symbol, c)))
            .collect())
    }

    /// Onde está a leitura da SEC de cada ETF dos EUA dado (uma consulta).
    pub async fn study_etf_reads(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<String, EtfRead>, StoreError> {
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }
        let tickers: Vec<String> = symbols.iter().map(|s| sec_ticker(s)).collect();
        let (list_read,): (bool,) = sqlx::query_as(
            "select exists (select 1 from etf_sources
                             where key = $1 and checked_at is not null)",
        )
        .bind(crate::etf_data::SEC_MF_KEY)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<(String, bool)> = sqlx::query_as(
            "select c.symbol,
                    bool_or(n.checked_at is not null
                            or exists (select 1 from sec_rr_facts r where r.series_id = c.series_id))
               from sec_fund_classes c left join sec_nport n on n.series_id = c.series_id
              where c.symbol = any($1)
              group by c.symbol",
        )
        .bind(&tickers)
        .fetch_all(&self.pool)
        .await?;
        let found: HashMap<String, bool> = rows.into_iter().collect();
        Ok(symbols
            .iter()
            .map(|symbol| {
                let read = match found.get(&sec_ticker(symbol)) {
                    Some(true) => EtfRead::Ready,
                    Some(false) => EtfRead::Pending,
                    None if list_read => EtfRead::NotInSec,
                    None => EtfRead::Pending,
                };
                (symbol.clone(), read)
            })
            .collect())
    }
}

/// A lista da pessoa, com desde quando cada papel está nela.
pub(super) async fn study_since(
    conn: &mut PgConnection,
    user: Uuid,
) -> Result<HashMap<String, OffsetDateTime>, StoreError> {
    let rows: Vec<(String, OffsetDateTime)> =
        sqlx::query_as("select symbol, created_at from study_list where user_id = $1")
            .bind(user)
            .fetch_all(conn)
            .await?;
    Ok(rows.into_iter().collect())
}

/// Põe o papel na lista, desde `now`. `false`: já estava (nada muda).
pub(super) async fn insert_study(
    conn: &mut PgConnection,
    user: Uuid,
    symbol: &str,
    class: AssetClass,
    now: OffsetDateTime,
) -> Result<bool, StoreError> {
    let inserted = sqlx::query(
        "insert into study_list (user_id, symbol, asset_class, created_at)
         values ($1, $2, $3, $4) on conflict (user_id, symbol) do nothing",
    )
    .bind(user)
    .bind(symbol)
    .bind(class_of(class.as_str())?.as_str())
    .bind(now)
    .execute(conn)
    .await?;
    Ok(inserted.rows_affected() > 0)
}

/// Tira o papel da lista; a classe que ele tinha, ou `None` se não estava.
pub(super) async fn delete_study(
    conn: &mut PgConnection,
    user: Uuid,
    symbol: &str,
) -> Result<Option<AssetClass>, StoreError> {
    let class: Option<(String,)> = sqlx::query_as(
        "delete from study_list where user_id = $1 and symbol = $2 returning asset_class",
    )
    .bind(user)
    .bind(symbol)
    .fetch_optional(conn)
    .await?;
    class.map(|(class,)| class_of(&class)).transpose()
}
