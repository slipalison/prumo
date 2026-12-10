//! O cadastro dos papéis para a página do ativo (`crate::profiles`): a última
//! leitura de cada fonte por chave (`profile_fetches`), os pedidos das páginas
//! abertas (`profile_requests`) e o estado de cada fonte inteira
//! (`profile_sources`). Migração 0067.

use std::collections::HashMap;

use serde_json::Value;
use sqlx::types::Json;
use time::{Date, OffsetDateTime};

use super::{Store, StoreError};

/// O que a última leitura de uma fonte deixou para uma chave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchStatus {
    Found,
    Missing,
    /// A primeira tentativa falhou (sem leitura anterior).
    Failed,
}

impl FetchStatus {
    fn parse(text: &str) -> Self {
        match text {
            "found" => Self::Found,
            "missing" => Self::Missing,
            _ => Self::Failed,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProfileFetch {
    pub status: FetchStatus,
    pub profile: Option<Value>,
    /// Quando a fonte respondeu (achando ou não); `None` só com `Failed`.
    pub fetched_at: Option<OffsetDateTime>,
    pub attempted_at: OffsetDateTime,
    pub last_error: Option<String>,
}

/// O estado de uma fonte inteira.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileSource {
    pub disabled: bool,
    pub read_at: Option<OffsetDateTime>,
    pub attempted_at: Option<OffsetDateTime>,
    pub last_error: Option<String>,
}

/// O cadastro de uma companhia aberta na CVM (`cad_cia_aberta`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CvmCompany {
    pub cvm_code: i32,
    pub cnpj: String,
    pub name: String,
    pub status: String,
    pub issuer_status: Option<String>,
    pub constituted_on: Option<Date>,
    pub share_control: Option<String>,
}

type FetchRow = (
    String,
    String,
    Option<Json<Value>>,
    Option<OffsetDateTime>,
    OffsetDateTime,
    Option<String>,
);

type SourceRow = (
    String,
    bool,
    Option<OffsetDateTime>,
    Option<OffsetDateTime>,
    Option<String>,
);

type CompanyRow = (
    i32,
    String,
    String,
    String,
    Option<String>,
    Option<Date>,
    Option<String>,
);

impl Store {
    /// A última leitura de `source` para cada chave pedida (as nunca lidas não
    /// aparecem).
    pub async fn profile_fetches(
        &self,
        source: &str,
        keys: &[String],
    ) -> Result<HashMap<String, ProfileFetch>, StoreError> {
        if keys.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<FetchRow> = sqlx::query_as(
            "select key, status, profile, fetched_at, attempted_at, last_error
               from profile_fetches where source = $1 and key = any($2)",
        )
        .bind(source)
        .bind(keys)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(key, status, profile, fetched_at, attempted_at, last_error)| {
                    (
                        key,
                        ProfileFetch {
                            status: FetchStatus::parse(&status),
                            profile: profile.map(|p| p.0),
                            fetched_at,
                            attempted_at,
                            last_error,
                        },
                    )
                },
            )
            .collect())
    }

    /// Grava o que a fonte respondeu: o cadastro (`found`) ou que ela não tem
    /// a chave (`missing`, com o cadastro anterior apagado).
    pub async fn save_profile(
        &self,
        source: &str,
        key: &str,
        profile: Option<&Value>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into profile_fetches
                 (source, key, status, profile, fetched_at, attempted_at, last_error)
             values ($1, $2, $3, $4, $5, $5, null)
             on conflict (source, key) do update set
                 status = excluded.status, profile = excluded.profile,
                 fetched_at = excluded.fetched_at, attempted_at = excluded.attempted_at,
                 last_error = null",
        )
        .bind(source)
        .bind(key)
        .bind(if profile.is_some() {
            "found"
        } else {
            "missing"
        })
        .bind(profile.map(Json))
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Grava muitos cadastros de uma vez (o informe da CVM traz todos os FIIs).
    pub async fn save_profiles(
        &self,
        source: &str,
        found: &[(String, Value)],
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        for chunk in found.chunks(500) {
            let keys: Vec<&str> = chunk.iter().map(|(k, _)| k.as_str()).collect();
            let profiles: Vec<Json<&Value>> = chunk.iter().map(|(_, p)| Json(p)).collect();
            sqlx::query(
                "insert into profile_fetches
                     (source, key, status, profile, fetched_at, attempted_at, last_error)
                 select $1, k, 'found', p, $4, $4, null
                   from unnest($2::text[], $3::jsonb[]) as t(k, p)
                 on conflict (source, key) do update set
                     status = 'found', profile = excluded.profile,
                     fetched_at = excluded.fetched_at, attempted_at = excluded.attempted_at,
                     last_error = null",
            )
            .bind(source)
            .bind(&keys)
            .bind(&profiles)
            .bind(now)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    /// Grava uma falha: sem leitura anterior, `failed`; com ela, só a hora e o
    /// motivo (o dado bom fica).
    pub async fn record_profile_failure(
        &self,
        source: &str,
        key: &str,
        error: &str,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into profile_fetches (source, key, status, attempted_at, last_error)
             values ($1, $2, 'failed', $3, $4)
             on conflict (source, key) do update set
                 attempted_at = excluded.attempted_at, last_error = excluded.last_error",
        )
        .bind(source)
        .bind(key)
        .bind(now)
        .bind(error.chars().take(300).collect::<String>())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// As chaves de `source` lidas antes de `older_than` (para renovar), sem
    /// tentativa depois de `retry_before`, da mais velha para a mais nova.
    pub async fn stale_profiles(
        &self,
        source: &str,
        older_than: OffsetDateTime,
        retry_before: OffsetDateTime,
        limit: i64,
    ) -> Result<Vec<String>, StoreError> {
        Ok(sqlx::query_scalar(
            "select key from profile_fetches
              where source = $1 and coalesce(fetched_at, '-infinity') < $2
                and attempted_at < $3
              order by fetched_at nulls first, key
              limit $4",
        )
        .bind(source)
        .bind(older_than)
        .bind(retry_before)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Pede a leitura do cadastro de um papel (`b3` ou `us`).
    pub async fn request_profile(
        &self,
        market: &str,
        symbol: &str,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into profile_requests (market, symbol, requested_at) values ($1, $2, $3)
             on conflict (market, symbol) do update set requested_at = excluded.requested_at",
        )
        .bind(market)
        .bind(symbol)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Os pedidos em aberto, do mais velho para o mais novo.
    pub async fn profile_requests(
        &self,
        limit: i64,
    ) -> Result<Vec<(String, String, OffsetDateTime)>, StoreError> {
        Ok(sqlx::query_as(
            "select market, symbol, requested_at from profile_requests
              order by requested_at, market, symbol limit $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Apaga o pedido atendido (um pedido feito depois da leitura fica).
    pub async fn drop_profile_request(
        &self,
        market: &str,
        symbol: &str,
        requested_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "delete from profile_requests
              where market = $1 and symbol = $2 and requested_at <= $3",
        )
        .bind(market)
        .bind(symbol)
        .bind(requested_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// O estado de cada fonte inteira (as nunca registradas não aparecem).
    pub async fn profile_sources(&self) -> Result<HashMap<String, ProfileSource>, StoreError> {
        let rows: Vec<SourceRow> = sqlx::query_as(
            "select source, disabled, read_at, attempted_at, last_error from profile_sources",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(source, disabled, read_at, attempted_at, last_error)| {
                (
                    source,
                    ProfileSource {
                        disabled,
                        read_at,
                        attempted_at,
                        last_error,
                    },
                )
            })
            .collect())
    }

    /// Diz se a fonte está desligada no servidor (a tarefa grava a cada volta).
    pub async fn set_profile_source_disabled(
        &self,
        source: &str,
        disabled: bool,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into profile_sources (source, disabled) values ($1, $2)
             on conflict (source) do update set disabled = excluded.disabled",
        )
        .bind(source)
        .bind(disabled)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Grava uma tentativa de ler a fonte inteira: lida (`error` `None`) ou a
    /// falha.
    pub async fn record_profile_source(
        &self,
        source: &str,
        error: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into profile_sources (source, read_at, attempted_at, last_error)
             values ($1, case when $2::text is null then $3 end, $3, $2)
             on conflict (source) do update set
                 read_at = coalesce(excluded.read_at, profile_sources.read_at),
                 attempted_at = excluded.attempted_at, last_error = excluded.last_error",
        )
        .bind(source)
        .bind(error.map(|e| e.chars().take(300).collect::<String>()))
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// O cadastro da CVM de uma companhia pelo código CVM.
    pub async fn cvm_company(&self, cvm_code: i32) -> Result<Option<CvmCompany>, StoreError> {
        let row: Option<CompanyRow> = sqlx::query_as(
            "select cvm_code, cnpj, name, status, issuer_status, constituted_on, share_control
               from cvm_companies where cvm_code = $1",
        )
        .bind(cvm_code)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(
            |(cvm_code, cnpj, name, status, issuer_status, constituted_on, share_control)| {
                CvmCompany {
                    cvm_code,
                    cnpj,
                    name,
                    status,
                    issuer_status,
                    constituted_on,
                    share_control,
                }
            },
        ))
    }

    /// Quando a CVM (cadastro de companhias) foi lida pela última vez.
    pub async fn cvm_registry_read_at(&self) -> Result<Option<OffsetDateTime>, StoreError> {
        Ok(sqlx::query_scalar(
            "select max(checked_at) from cvm_sources where source like 'registry%'",
        )
        .fetch_one(&self.pool)
        .await?)
    }
}
