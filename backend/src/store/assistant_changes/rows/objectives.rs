//! Os objetivos no motor de linhas (docs/mcp.md, "Objetivos"; frente A do
//! PR 2): o objetivo de patrimônio, de classe ou de renda (`objectives`), o
//! de índice (`benchmark_objectives`) e a estratégia escolhida de cada um
//! (`objective_strategies`).
//!
//! O resumo compara só o que a pessoa escolhe: a conquista (`achieved_at` e,
//! no de índice, as `achieved_*`) e as datas (`created_at`, `updated_at`) são
//! do sistema e ficam fora, para a tarefa diária que marca o atingido não
//! segurar o desfazer (decisão 4 do desenho: o desfazer volta o objetivo como
//! era, a marca de atingido de antes inclusive).
//!
//! Apagar o objetivo leva a estratégia escolhida (cascata) e deixa os aportes
//! ligados sem objetivo (`on delete set null`, 0057), como a tela (decisões 1
//! e 2). As ligações ([`ObjectiveLinks`]) guardam os dois; o desfazer recria o
//! objetivo com o mesmo id, devolve a estratégia e religa os aportes que
//! continuam sem objetivo.

use async_trait::async_trait;
use serde_json::Value;
use sqlx::types::Json;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Links, Lock, Spec};
use crate::store::StoreError;

/// A carteira das linhas de antes já não existe: voltar esbarraria na chave
/// estrangeira (o objetivo de "Todas", sem carteira, sempre cabe).
macro_rules! portfolio_gone {
    ($table:literal) => {
        concat!(
            "exists (select 1 from ",
            before_rows!($table),
            " b where b.portfolio_id is not null
                and not exists (select 1 from portfolios p
                                 where p.id = b.portfolio_id and p.user_id = $1))"
        )
    };
}

/// O objetivo de patrimônio, de classe ou de renda. Alvo `objective:<id>`.
pub(super) static OBJECTIVE: Spec = Spec {
    table: "objectives",
    target: "objective",
    key: &["id"],
    owner: "t.user_id = $1",
    compared: &[
        "kind",
        "asset_class",
        "target",
        "monthly_contribution",
        "real_return",
        "inflation",
        "reinvest_income",
        "income_growth",
        "income_yield",
        "scenario_spread",
        "income_mode",
        "portfolio_id",
        "target_date",
    ],
    lock: Lock::Person,
    // O objetivo criado já tem aporte ligado ou estratégia escolhida.
    records: Some(
        "exists (select 1 from contributions x where x.objective_id = k.id and x.user_id = $1)
         or exists (select 1 from objective_strategies s where s.objective_id = k.id)",
    ),
    conflicts: Some(portfolio_gone!("objectives")),
    limit: None,
    links: Some(&ObjectiveLinks),
};

/// O objetivo de índice ("ganhar do CDI"). Alvo `benchmark:<id>`. Não tem
/// estratégia nem aporte ligado.
pub(super) static BENCHMARK_OBJECTIVE: Spec = Spec {
    table: "benchmark_objectives",
    target: "benchmark",
    key: &["id"],
    owner: "t.user_id = $1",
    compared: &["portfolio_id", "index_code", "rule", "value", "main_window"],
    lock: Lock::Person,
    records: None,
    conflicts: Some(portfolio_gone!("benchmark_objectives")),
    limit: None,
    links: None,
};

/// A estratégia escolhida de um objetivo (uma por objetivo). Alvo
/// `objective:<id do objetivo>`: a estratégia e o objetivo se seguram.
pub(super) static OBJECTIVE_STRATEGY: Spec = Spec {
    table: "objective_strategies",
    target: "objective",
    key: &["objective_id"],
    owner: "exists (select 1 from objectives o where o.id = t.objective_id and o.user_id = $1)",
    compared: &["kind", "params"],
    lock: Lock::Parent(
        "select 1 from objectives o
          where o.id = ($2::jsonb ->> 'objective_id')::uuid and o.user_id = $1
            for update",
    ),
    records: None,
    // O objetivo saiu depois: a estratégia de antes não tem onde voltar.
    conflicts: Some(
        "not exists (select 1 from objectives o where o.id = k.objective_id and o.user_id = $1)",
    ),
    limit: None,
    links: None,
};

/// O que apagar um objetivo leva junto: a estratégia escolhida (a linha
/// inteira) e os ids dos aportes ligados a ele.
struct ObjectiveLinks;

/// O objetivo da chave, a estratégia e os aportes dele, como texto JSON do
/// banco: `{"objective": id, "strategy": <linha ou null>, "contributions":
/// [ids]}`.
const CAPTURE: &str = "select jsonb_build_object(
        'objective', $2::jsonb -> 'id',
        'strategy', (select to_jsonb(s) from objective_strategies s
                      where s.objective_id = ($2::jsonb ->> 'id')::uuid),
        'contributions', coalesce((select jsonb_agg(x.id order by x.id) from contributions x
                                    where x.objective_id = ($2::jsonb ->> 'id')::uuid
                                      and x.user_id = $1), '[]'::jsonb))::text";

/// A estratégia guardada volta (o objetivo já voltou, com o mesmo id): só as
/// colunas que a tabela tem hoje, pelo nome.
const RESTORE_STRATEGY: &str =
    "insert into objective_strategies (objective_id, kind, params, updated_at)
     select r.objective_id, r.kind, r.params, r.updated_at
       from jsonb_populate_record(null::objective_strategies,
                                  nullif($2::jsonb -> 'strategy', 'null'::jsonb)) r
      where r.objective_id is not null
        and exists (select 1 from objectives o where o.id = r.objective_id and o.user_id = $1)
     on conflict (objective_id) do update
         set kind = excluded.kind, params = excluded.params, updated_at = excluded.updated_at";

/// Os aportes guardados que continuam sem objetivo voltam a apontar para ele
/// (o que a pessoa apagou ou ligou a outro objetivo depois fica como está).
const RESTORE_CONTRIBUTIONS: &str = "update contributions x
        set objective_id = o.id
       from objectives o
      where o.id = ($2::jsonb ->> 'objective')::uuid and o.user_id = $1
        and x.user_id = $1 and x.objective_id is null
        and x.id in (select (jsonb_array_elements_text($2::jsonb -> 'contributions'))::uuid)";

#[async_trait]
impl Links for ObjectiveLinks {
    async fn capture(
        &self,
        conn: &mut PgConnection,
        user: Uuid,
        key: &Value,
    ) -> Result<String, StoreError> {
        let (links,): (String,) = sqlx::query_as(CAPTURE)
            .bind(user)
            .bind(Json(key))
            .fetch_one(conn)
            .await?;
        Ok(links)
    }

    async fn restore(
        &self,
        conn: &mut PgConnection,
        user: Uuid,
        links: &str,
    ) -> Result<bool, StoreError> {
        for sql in [RESTORE_STRATEGY, RESTORE_CONTRIBUTIONS] {
            sqlx::query(sql)
                .bind(user)
                .bind(links)
                .execute(&mut *conn)
                .await?;
        }
        Ok(true)
    }
}
