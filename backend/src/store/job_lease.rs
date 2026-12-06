//! A vez de uma tarefa em segundo plano entre as réplicas (`job_leases`).
//!
//! Duas réplicas pedem a mesma chave; só uma leva. Antes era um advisory lock
//! de sessão, que prendia uma conexão do pool durante a rodada inteira, também
//! enquanto a tarefa esperava a rede: com quatro conexões por réplica, três
//! tarefas assim deixavam as telas sem conexão. Agora a vez é uma linha com
//! prazo ([`LEASE`]), renovada a cada [`RENEW_EVERY`] enquanto a tarefa roda;
//! cada consulta pega uma conexão e a devolve na hora.
//!
//! - Se o processo cair, a vez vence em até [`LEASE`] e outra réplica entra.
//! - A mesma réplica (o mesmo `Store` e seus clones) não segura a mesma chave
//!   duas vezes; uma vez abandonada sem `release` (pânico, tarefa cancelada)
//!   ela pode pegar de novo na hora, porque a linha diz que a vez é dela.
//! - No canário, a versão anterior ainda usa o advisory lock de sessão: ao
//!   pegar a vez, a versão nova confere o mesmo número com um lock de
//!   transação e desiste se a anterior está rodando.

use std::time::Duration;

use sqlx::postgres::types::PgInterval;
use tokio::task::JoinHandle;

use super::{Store, StoreError};

/// Quanto a vez vale sem renovação.
pub const LEASE: Duration = Duration::from_secs(120);
/// De quanto em quanto tempo a tarefa que roda renova a vez.
pub const RENEW_EVERY: Duration = Duration::from_secs(30);

fn interval(d: Duration) -> PgInterval {
    PgInterval {
        months: 0,
        days: 0,
        microseconds: i64::try_from(d.as_micros()).unwrap_or(i64::MAX),
    }
}

/// A vez de uma tarefa. Solte com [`JobLock::release`]; sem isso (pânico,
/// tarefa cancelada), a renovação para e a vez vence sozinha.
pub struct JobLock {
    key: i64,
    store: Store,
    renew: Option<JoinHandle<()>>,
}

impl JobLock {
    /// Devolve a vez (as outras réplicas entram na hora).
    pub async fn release(mut self) {
        self.stop();
        if let Err(error) = sqlx::query("delete from job_leases where key = $1 and holder = $2")
            .bind(self.key)
            .bind(self.store.replica)
            .execute(&self.store.pool)
            .await
        {
            tracing::warn!(error = %error, key = self.key, "vez da tarefa nao devolvida: vence sozinha");
        }
    }

    fn stop(&mut self) {
        if let Some(renew) = self.renew.take() {
            renew.abort();
            self.store.forget_lease(self.key);
        }
    }
}

impl Drop for JobLock {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Store {
    /// Tenta a vez da tarefa `key` sem esperar. `None`: outra réplica (ou
    /// outra rodada desta) está com ela. Não prende conexão nenhuma.
    pub async fn try_job_lock(&self, key: i64) -> Result<Option<JobLock>, StoreError> {
        if !self.reserve_lease(key) {
            return Ok(None);
        }
        let taken = match self.claim_lease(key).await {
            Ok(taken) => taken,
            Err(error) => {
                self.forget_lease(key);
                return Err(error);
            }
        };
        if !taken {
            self.forget_lease(key);
            return Ok(None);
        }
        let store = self.clone();
        let renew = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(RENEW_EVERY);
            ticker.tick().await;
            loop {
                ticker.tick().await;
                let renewed = sqlx::query(
                    "update job_leases set claimed_until = now() + $3
                      where key = $1 and holder = $2",
                )
                .bind(key)
                .bind(store.replica)
                .bind(interval(LEASE))
                .execute(&store.pool)
                .await;
                if let Err(error) = renewed {
                    tracing::warn!(error = %error, key, "vez da tarefa nao renovada");
                }
            }
        });
        Ok(Some(JobLock {
            key,
            store: self.clone(),
            renew: Some(renew),
        }))
    }

    /// Marca a chave como segura por esta réplica; `false` se já estava.
    fn reserve_lease(&self, key: i64) -> bool {
        self.leases
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key)
    }

    fn forget_lease(&self, key: i64) {
        self.leases
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&key);
    }

    /// A linha da vez: livre, vencida ou já desta réplica. Numa transação
    /// curta, com o lock de transação do mesmo número para não rodar junto
    /// com a versão anterior (advisory lock de sessão).
    async fn claim_lease(&self, key: i64) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        let (free,): (bool,) = sqlx::query_as("select pg_try_advisory_xact_lock($1)")
            .bind(key)
            .fetch_one(&mut *tx)
            .await?;
        if !free {
            return Ok(false);
        }
        let claimed: Option<(i64,)> = sqlx::query_as(
            "insert into job_leases as l (key, holder, claimed_until)
             values ($1, $2, now() + $3)
             on conflict (key) do update
                set holder = excluded.holder, claimed_until = excluded.claimed_until
              where l.claimed_until <= now() or l.holder = excluded.holder
             returning key",
        )
        .bind(key)
        .bind(self.replica)
        .bind(interval(LEASE))
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(claimed.is_some())
    }
}
