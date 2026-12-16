//! Os objetivos "ganhar de um índice" (`benchmark_objectives`, migração
//! `0061`). Como os outros objetivos, são de uma carteira ou de "Todas"
//! (`portfolio_id` nulo, medido sobre a soma das carteiras). Tabela à parte
//! de `objectives`: a versão anterior não a conhece (o motivo está na
//! migração).

use rust_decimal::Decimal;
use sqlx::{FromRow, PgConnection};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::assistant_changes::rows::{rows_before, Effect, Kept, RowKey, RowsBefore};
use super::assistant_changes::NewChange;
use super::objectives::{owner_binds, owner_filter, record, ObjectiveOwner};
use super::{decode_error, lock_user, Store, StoreError};
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::history::IndexCode;

/// Os índices que o objetivo aceita (o Bitcoin e a Selic ficam de fora).
pub const BENCHMARK_INDEXES: [IndexCode; 5] = [
    IndexCode::Cdi,
    IndexCode::Ipca,
    IndexCode::Ibov,
    IndexCode::Ifix,
    IndexCode::Sp500Brl,
];

/// A regra do alvo, como o banco guarda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchmarkRule {
    /// `value` % do CDI (110 = 110%).
    PercentOf,
    /// O índice mais `value` pontos ao ano.
    Spread,
}

impl BenchmarkRule {
    pub fn as_str(self) -> &'static str {
        match self {
            BenchmarkRule::PercentOf => "percent_of",
            BenchmarkRule::Spread => "spread",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [BenchmarkRule::PercentOf, BenchmarkRule::Spread]
            .into_iter()
            .find(|r| r.as_str() == value)
    }
}

/// A janela principal do placar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BenchmarkWindow {
    Months12,
    Months24,
    Months36,
    Months60,
    /// Desde a primeira cota da carteira.
    SinceStart,
    /// Desde o dia em que o objetivo foi criado.
    SinceCreated,
}

impl BenchmarkWindow {
    pub const ALL: [BenchmarkWindow; 6] = [
        BenchmarkWindow::Months12,
        BenchmarkWindow::Months24,
        BenchmarkWindow::Months36,
        BenchmarkWindow::Months60,
        BenchmarkWindow::SinceStart,
        BenchmarkWindow::SinceCreated,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            BenchmarkWindow::Months12 => "12m",
            BenchmarkWindow::Months24 => "24m",
            BenchmarkWindow::Months36 => "36m",
            BenchmarkWindow::Months60 => "60m",
            BenchmarkWindow::SinceStart => "since_start",
            BenchmarkWindow::SinceCreated => "since_created",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        BenchmarkWindow::ALL
            .into_iter()
            .find(|w| w.as_str() == value)
    }

    /// Os meses da janela; `None` nas que começam numa data.
    pub fn months(self) -> Option<u32> {
        match self {
            BenchmarkWindow::Months12 => Some(12),
            BenchmarkWindow::Months24 => Some(24),
            BenchmarkWindow::Months36 => Some(36),
            BenchmarkWindow::Months60 => Some(60),
            BenchmarkWindow::SinceStart | BenchmarkWindow::SinceCreated => None,
        }
    }
}

/// O que a pessoa guardou de uma conquista: o alvo daquele dia, a janela e os
/// dois números dela.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BenchmarkAchievement {
    pub at: OffsetDateTime,
    /// O índice, a regra, o valor e a janela conquistados.
    pub goal: BenchmarkFields,
    pub from: Date,
    pub to: Date,
    /// Frações.
    pub portfolio_return: Decimal,
    pub target_return: Decimal,
}

/// Um objetivo "ganhar de um índice".
#[derive(Debug, Clone, PartialEq)]
pub struct BenchmarkObjective {
    pub id: Uuid,
    pub index: IndexCode,
    pub rule: BenchmarkRule,
    /// 110 (% do CDI) ou 6 (pontos ao ano).
    pub value: Decimal,
    pub main_window: BenchmarkWindow,
    pub created_at: OffsetDateTime,
    pub achievement: Option<BenchmarkAchievement>,
}

/// O que a folha grava (criar e trocar).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BenchmarkFields {
    pub index: IndexCode,
    pub rule: BenchmarkRule,
    pub value: Decimal,
    pub main_window: BenchmarkWindow,
}

#[derive(FromRow)]
struct BenchmarkRow {
    id: Uuid,
    index_code: String,
    rule: String,
    value: Decimal,
    main_window: String,
    created_at: OffsetDateTime,
    achieved_at: Option<OffsetDateTime>,
    achieved_from: Option<Date>,
    achieved_to: Option<Date>,
    achieved_portfolio_return: Option<Decimal>,
    achieved_target_return: Option<Decimal>,
    achieved_index_code: Option<String>,
    achieved_rule: Option<String>,
    achieved_value: Option<Decimal>,
    achieved_window: Option<String>,
}

macro_rules! benchmark_columns {
    () => {
        "id, index_code, rule, value, main_window, created_at, achieved_at, achieved_from, \
         achieved_to, achieved_portfolio_return, achieved_target_return, achieved_index_code, \
         achieved_rule, achieved_value, achieved_window"
    };
}

/// Um índice do objetivo, guardado como texto.
fn index_code(text: &str) -> Result<IndexCode, sqlx::Error> {
    IndexCode::parse(text)
        .filter(|code| BENCHMARK_INDEXES.contains(code))
        .ok_or_else(|| decode_error(text))
}

impl TryFrom<BenchmarkRow> for BenchmarkObjective {
    type Error = sqlx::Error;

    fn try_from(row: BenchmarkRow) -> Result<Self, Self::Error> {
        let goal = match (
            row.achieved_index_code.as_deref(),
            row.achieved_rule.as_deref(),
            row.achieved_value,
            row.achieved_window.as_deref(),
        ) {
            (Some(index), Some(rule), Some(value), Some(window)) => Some(BenchmarkFields {
                index: index_code(index)?,
                rule: BenchmarkRule::parse(rule).ok_or_else(|| decode_error(rule))?,
                value: value.normalize(),
                main_window: BenchmarkWindow::parse(window).ok_or_else(|| decode_error(window))?,
            }),
            _ => None,
        };
        let achievement = match (
            row.achieved_at,
            goal,
            row.achieved_from,
            row.achieved_to,
            row.achieved_portfolio_return,
            row.achieved_target_return,
        ) {
            (Some(at), Some(goal), Some(from), Some(to), Some(portfolio), Some(target)) => {
                Some(BenchmarkAchievement {
                    at,
                    goal,
                    from,
                    to,
                    portfolio_return: portfolio.normalize(),
                    target_return: target.normalize(),
                })
            }
            _ => None,
        };
        Ok(BenchmarkObjective {
            id: row.id,
            index: index_code(&row.index_code)?,
            rule: BenchmarkRule::parse(&row.rule).ok_or_else(|| decode_error(&row.rule))?,
            value: row.value.normalize(),
            main_window: BenchmarkWindow::parse(&row.main_window)
                .ok_or_else(|| decode_error(&row.main_window))?,
            created_at: row.created_at,
            achievement,
        })
    }
}

/// Com `change` (o assistente), na transação da escrita: a pessoa travada
/// (a ordem do desfazer), a linha do objetivo travada e lida como está. Sem
/// `change` (a tela), nada.
async fn benchmark_before(
    conn: &mut PgConnection,
    change: Option<&NewChange<'_>>,
    id: Uuid,
    effect: Effect,
) -> Result<Option<RowsBefore>, StoreError> {
    let Some(change) = change else {
        return Ok(None);
    };
    lock_user(conn, change.user).await?;
    sqlx::query("select 1 from benchmark_objectives where id = $1 and user_id = $2 for update")
        .bind(id)
        .bind(change.user)
        .execute(&mut *conn)
        .await?;
    let key = RowKey::Id(id);
    Ok(Some(
        rows_before(conn, change.user, Kept::BenchmarkObjective, &key, effect).await?,
    ))
}

impl Store {
    /// Os objetivos de índice do alcance, do mais antigo para o mais novo.
    /// "Todas" lê só os de "Todas".
    pub async fn benchmark_objectives(
        &self,
        scope: &Scope,
    ) -> Result<Vec<BenchmarkObjective>, StoreError> {
        let (portfolio, user) = owner_binds(scope);
        let rows: Vec<BenchmarkRow> = sqlx::query_as(concat!(
            "select ",
            benchmark_columns!(),
            " from benchmark_objectives where ",
            owner_filter!(),
            " order by created_at, id"
        ))
        .bind(portfolio)
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(BenchmarkObjective::try_from)
            .collect::<Result<_, _>>()?)
    }

    pub async fn insert_benchmark_objective(
        &self,
        owner: ObjectiveOwner,
        fields: BenchmarkFields,
    ) -> Result<BenchmarkObjective, StoreError> {
        self.insert_benchmark_objective_with(owner, fields, None)
            .await
    }

    /// O mesmo, e com `change` (o assistente) a ação entra no histórico na
    /// mesma transação, pelo motor de linhas.
    pub async fn insert_benchmark_objective_with(
        &self,
        owner: ObjectiveOwner,
        fields: BenchmarkFields,
        change: Option<&NewChange<'_>>,
    ) -> Result<BenchmarkObjective, StoreError> {
        let id = Uuid::new_v4();
        let mut tx = self.pool.begin().await?;
        let before = benchmark_before(&mut tx, change, id, Effect::Writes).await?;
        let row: BenchmarkRow = sqlx::query_as(concat!(
            "insert into benchmark_objectives
                 (id, user_id, portfolio_id, index_code, rule, value, main_window)
             values ($1, $2, $3, $4, $5, $6, $7)
             returning ",
            benchmark_columns!()
        ))
        .bind(id)
        .bind(owner.user)
        .bind(owner.portfolio.map(PortfolioId::as_uuid))
        .bind(fields.index.as_str())
        .bind(fields.rule.as_str())
        .bind(fields.value)
        .bind(fields.main_window.as_str())
        .fetch_one(&mut *tx)
        .await?;
        record(&mut tx, change, before.as_ref()).await?;
        tx.commit().await?;
        Ok(BenchmarkObjective::try_from(row)?)
    }

    /// Troca o índice, a regra, o valor e a janela. Trocar o alvo apaga a
    /// conquista (o que o objetivo mede mudou), como trocar o valor ou o modo
    /// nos outros objetivos; a tarefa diária volta a apurar o alvo novo. O
    /// mesmo alvo de antes deixa a conquista como está. `None`: não é do alcance.
    /// Com `change` (o assistente), a ação entra no histórico na mesma
    /// transação (nada muda, nada se grava).
    pub async fn update_benchmark_objective(
        &self,
        scope: &Scope,
        id: Uuid,
        fields: BenchmarkFields,
        change: Option<&NewChange<'_>>,
    ) -> Result<Option<BenchmarkObjective>, StoreError> {
        let (portfolio, user) = owner_binds(scope);
        let mut tx = self.pool.begin().await?;
        let before = benchmark_before(&mut tx, change, id, Effect::Writes).await?;
        let row: Option<BenchmarkRow> = sqlx::query_as(concat!(
            "with old as (
                 select (index_code, rule, value, main_window)
                        is not distinct from ($3::text, $4::text, $5::numeric, $6::text) as same
                   from benchmark_objectives where id = $7
             )
             update benchmark_objectives
                set index_code = $3, rule = $4, value = $5, main_window = $6,
                    achieved_at = case when old.same then achieved_at end,
                    achieved_from = case when old.same then achieved_from end,
                    achieved_to = case when old.same then achieved_to end,
                    achieved_portfolio_return = case when old.same then achieved_portfolio_return end,
                    achieved_target_return = case when old.same then achieved_target_return end,
                    achieved_index_code = case when old.same then achieved_index_code end,
                    achieved_rule = case when old.same then achieved_rule end,
                    achieved_value = case when old.same then achieved_value end,
                    achieved_window = case when old.same then achieved_window end
               from old
              where id = $7 and ",
            owner_filter!(),
            " returning ",
            benchmark_columns!()
        ))
        .bind(portfolio)
        .bind(user)
        .bind(fields.index.as_str())
        .bind(fields.rule.as_str())
        .bind(fields.value)
        .bind(fields.main_window.as_str())
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        record(&mut tx, change, before.as_ref()).await?;
        tx.commit().await?;
        Ok(Some(BenchmarkObjective::try_from(row)?))
    }

    /// Apaga o objetivo de índice do alcance (`false`: não existe nele). Com
    /// `change` (o assistente), a ação entra no histórico na mesma transação,
    /// com a linha inteira para o desfazer.
    pub async fn delete_benchmark_objective(
        &self,
        scope: &Scope,
        id: Uuid,
        change: Option<&NewChange<'_>>,
    ) -> Result<bool, StoreError> {
        let (portfolio, user) = owner_binds(scope);
        let mut tx = self.pool.begin().await?;
        let before = benchmark_before(&mut tx, change, id, Effect::Removes).await?;
        let done = sqlx::query(concat!(
            "delete from benchmark_objectives where id = $3 and ",
            owner_filter!()
        ))
        .bind(portfolio)
        .bind(user)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            return Ok(false);
        }
        record(&mut tx, change, before.as_ref()).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Grava a conquista se ainda não há uma (duas réplicas nunca gravam duas
    /// datas) e se o alvo apurado ainda é o do objetivo (uma troca no meio da
    /// apuração não herda a conquista do alvo antigo). `true` se gravou agora.
    pub async fn achieve_benchmark_objective(
        &self,
        id: Uuid,
        achievement: BenchmarkAchievement,
    ) -> Result<bool, StoreError> {
        let goal = achievement.goal;
        let done = sqlx::query(
            "update benchmark_objectives
                set achieved_at = $2, achieved_from = $3, achieved_to = $4,
                    achieved_portfolio_return = $5, achieved_target_return = $6,
                    achieved_index_code = index_code, achieved_rule = rule,
                    achieved_value = value, achieved_window = main_window
              where id = $1 and achieved_at is null
                and index_code = $7 and rule = $8 and value = $9 and main_window = $10",
        )
        .bind(id)
        .bind(achievement.at)
        .bind(achievement.from)
        .bind(achievement.to)
        .bind(achievement.portfolio_return.round_dp(8))
        .bind(achievement.target_return.round_dp(8))
        .bind(goal.index.as_str())
        .bind(goal.rule.as_str())
        .bind(goal.value)
        .bind(goal.main_window.as_str())
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() > 0)
    }

    /// Os donos (carteira ou "Todas" da pessoa) com objetivo de índice ainda
    /// não conquistado, para a tarefa diária.
    pub async fn owners_with_open_benchmarks(&self) -> Result<Vec<ObjectiveOwner>, StoreError> {
        let rows: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "select distinct user_id, portfolio_id from benchmark_objectives
              where achieved_at is null
              order by user_id, portfolio_id nulls first",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(user, portfolio)| ObjectiveOwner {
                user,
                portfolio: portfolio.map(PortfolioId),
            })
            .collect())
    }
}
