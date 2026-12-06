//! Os objetivos "ganhar de um índice" (`benchmark_objectives`, migração
//! `0061`). Como os outros objetivos, são de uma carteira ou de "Todas"
//! (`portfolio_id` nulo, medido sobre a soma das carteiras). Tabela à parte
//! de `objectives`: a versão anterior não a conhece (o motivo está na
//! migração).

use rust_decimal::Decimal;
use sqlx::FromRow;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::objectives::{owner_binds, owner_filter, ObjectiveOwner};
use super::{decode_error, Store, StoreError};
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

/// O que a pessoa guardou de uma conquista: a janela e os dois números dela.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BenchmarkAchievement {
    pub at: OffsetDateTime,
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
}

macro_rules! benchmark_columns {
    () => {
        "id, index_code, rule, value, main_window, created_at, achieved_at, achieved_from, \
         achieved_to, achieved_portfolio_return, achieved_target_return"
    };
}

impl TryFrom<BenchmarkRow> for BenchmarkObjective {
    type Error = sqlx::Error;

    fn try_from(row: BenchmarkRow) -> Result<Self, Self::Error> {
        let achievement = match (
            row.achieved_at,
            row.achieved_from,
            row.achieved_to,
            row.achieved_portfolio_return,
            row.achieved_target_return,
        ) {
            (Some(at), Some(from), Some(to), Some(portfolio), Some(target)) => {
                Some(BenchmarkAchievement {
                    at,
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
            index: IndexCode::parse(&row.index_code)
                .filter(|code| BENCHMARK_INDEXES.contains(code))
                .ok_or_else(|| decode_error(&row.index_code))?,
            rule: BenchmarkRule::parse(&row.rule).ok_or_else(|| decode_error(&row.rule))?,
            value: row.value.normalize(),
            main_window: BenchmarkWindow::parse(&row.main_window)
                .ok_or_else(|| decode_error(&row.main_window))?,
            created_at: row.created_at,
            achievement,
        })
    }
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
        let row: BenchmarkRow = sqlx::query_as(concat!(
            "insert into benchmark_objectives
                 (id, user_id, portfolio_id, index_code, rule, value, main_window)
             values ($1, $2, $3, $4, $5, $6, $7)
             returning ",
            benchmark_columns!()
        ))
        .bind(Uuid::new_v4())
        .bind(owner.user)
        .bind(owner.portfolio.map(PortfolioId::as_uuid))
        .bind(fields.index.as_str())
        .bind(fields.rule.as_str())
        .bind(fields.value)
        .bind(fields.main_window.as_str())
        .fetch_one(&self.pool)
        .await?;
        Ok(BenchmarkObjective::try_from(row)?)
    }

    /// Troca o índice, a regra, o valor e a janela. A conquista guardada fica
    /// (ela diz a janela e o alvo daquele dia). `None`: não é do alcance.
    pub async fn update_benchmark_objective(
        &self,
        scope: &Scope,
        id: Uuid,
        fields: BenchmarkFields,
    ) -> Result<Option<BenchmarkObjective>, StoreError> {
        let (portfolio, user) = owner_binds(scope);
        let row: Option<BenchmarkRow> = sqlx::query_as(concat!(
            "update benchmark_objectives
                set index_code = $3, rule = $4, value = $5, main_window = $6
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
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(BenchmarkObjective::try_from).transpose()?)
    }

    pub async fn delete_benchmark_objective(
        &self,
        scope: &Scope,
        id: Uuid,
    ) -> Result<bool, StoreError> {
        let (portfolio, user) = owner_binds(scope);
        let done = sqlx::query(concat!(
            "delete from benchmark_objectives where id = $3 and ",
            owner_filter!()
        ))
        .bind(portfolio)
        .bind(user)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() > 0)
    }

    /// Grava a conquista se ainda não há uma (duas réplicas, ou a tela e a
    /// tarefa diária, nunca gravam duas datas). `true` se gravou agora.
    pub async fn achieve_benchmark_objective(
        &self,
        id: Uuid,
        achievement: BenchmarkAchievement,
    ) -> Result<bool, StoreError> {
        let done = sqlx::query(
            "update benchmark_objectives
                set achieved_at = $2, achieved_from = $3, achieved_to = $4,
                    achieved_portfolio_return = $5, achieved_target_return = $6
              where id = $1 and achieved_at is null",
        )
        .bind(id)
        .bind(achievement.at)
        .bind(achievement.from)
        .bind(achievement.to)
        .bind(achievement.portfolio_return.round_dp(8))
        .bind(achievement.target_return.round_dp(8))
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
