//! Apuração dos objetivos em segundo plano: quem passou da meta ganha o
//! `achieved_at` no dia, sem depender de alguém abrir uma tela. A tarefa diária
//! de desempenho chama [`record_achieved`] já com o lock de job, e o `update`
//! só vale onde `achieved_at is null`, então duas réplicas (ou a tela, que faz
//! a mesma apuração ao ler) nunca gravam duas datas.
//!
//! Aqui também mora o progresso da meta de renda nos dois modos (média e
//! piso), que a tela Renda e a de Objetivos leem igual.

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use crate::domain::asset_class::AssetClass;
use crate::domain::income::{today_in_brazil, Entry, GoalProgress, ObjectiveKind};
use crate::domain::objectives::is_reached;
use crate::domain::portfolio::Scope;
use crate::domain::projection::goal::IncomeMode;
use crate::domain::projection::progress::{
    progress, received_average, received_floor, Estimated, Received,
};
use crate::income::PortfolioIncome;
use crate::projection::portfolio_shape;
use crate::service::{self, PortfolioView};
use crate::store::{IncomeEvent, Objective, ObjectiveOwner, Store, StoreError};

/// O que o objetivo de patrimônio ou de classe mede na carteira de agora.
/// `None` na meta de renda mensal, que se mede pelo livro de proventos.
pub fn current_value(view: &PortfolioView, objective: &Objective) -> Option<Decimal> {
    match (objective.kind, objective.asset_class) {
        (ObjectiveKind::NetWorth, _) => Some(view.total_value),
        (ObjectiveKind::ClassValue, Some(class)) => Some(class_value(view, class)),
        _ => None,
    }
}

/// O valor de uma classe na carteira de agora.
pub fn class_value(view: &PortfolioView, class: AssetClass) -> Decimal {
    view.classes
        .iter()
        .find(|c| c.asset_class == class)
        .map_or(Decimal::ZERO, |c| c.current_value)
}

/// O recebido, como a meta de renda lê: a média e o piso dos 12 meses
/// fechados antes do mês de hoje (nos dois modos; o mês corrente ainda tem
/// pagamento por vir).
pub fn received_income(entries: &[Entry], today: Date) -> Received {
    Received {
        average: received_average(entries, today),
        floor: received_floor(entries, today),
    }
}

/// A estimativa, como a meta de renda lê: a da Renda e o piso pelo
/// calendário da carteira.
pub fn estimated_income(income: &PortfolioIncome) -> Estimated {
    Estimated::of(income.monthly_total, &portfolio_shape(income))
}

/// O progresso da meta de renda no modo dela.
pub fn income_progress(
    objective: &Objective,
    received: Received,
    estimated: Estimated,
) -> GoalProgress {
    progress(
        objective.income_mode.unwrap_or_default(),
        objective.target,
        received,
        estimated,
    )
}

/// Se a meta de renda precisa da estimativa: só quando nada foi recebido na
/// janela que o modo dela olha.
pub fn needs_estimate(objective: &Objective, received: Received) -> bool {
    match objective.income_mode.unwrap_or_default() {
        IncomeMode::Average => received.average <= Decimal::ZERO,
        IncomeMode::Floor => received.floor.is_none(),
    }
}

/// O alcance em que os objetivos de um dono são medidos: a carteira, ou a soma
/// das carteiras da pessoa ("Todas").
pub async fn objective_scope(store: &Store, owner: ObjectiveOwner) -> Result<Scope, StoreError> {
    match owner.portfolio {
        Some(portfolio) => Ok(Scope::One(portfolio)),
        None => store.person_scope(owner.user).await,
    }
}

/// Grava a data de conquista dos objetivos abertos do dono (uma carteira, ou
/// "Todas" da pessoa) que já chegaram à meta (patrimônio, classe e renda
/// mensal), medidos no alcance dele. Devolve quantos foram gravados agora. A
/// meta de renda só conquista com proventos recebidos, nunca pela estimativa,
/// como na tela Renda.
pub async fn record_achieved_for(
    store: &Store,
    owner: ObjectiveOwner,
    now: OffsetDateTime,
) -> Result<usize, StoreError> {
    let user = owner.user;
    let scope = objective_scope(store, owner).await?;
    let open = store.open_objectives(&scope).await?;
    if open.is_empty() {
        return Ok(0);
    }
    let view = if open.iter().any(|o| o.kind != ObjectiveKind::MonthlyIncome) {
        Some(service::portfolio(store, user, &scope).await?)
    } else {
        None
    };
    let received = if open.iter().any(|o| o.kind == ObjectiveKind::MonthlyIncome) {
        let ledger = store.income_ledger(&scope).await?;
        let entries: Vec<_> = ledger.iter().filter_map(IncomeEvent::entry).collect();
        Some(received_income(&entries, today_in_brazil(now)))
    } else {
        None
    };

    let mut recorded = 0;
    for objective in open {
        let reached = match (objective.kind, &view, received) {
            (ObjectiveKind::MonthlyIncome, _, Some(received)) => {
                income_progress(&objective, received, Estimated::default()).reached
            }
            (_, Some(view), _) => current_value(view, &objective)
                .is_some_and(|current| is_reached(current, objective.target)),
            _ => false,
        };
        if reached && store.achieve_objective(user, objective.id, now).await? {
            recorded += 1;
        }
    }
    Ok(recorded)
}

/// A apuração de cada carteira (e de cada "Todas") com objetivo aberto. Falha
/// numa é registrada e não impede as outras; o que falhou é refeito na
/// próxima rodada.
pub async fn record_achieved(store: &Store, now: OffsetDateTime) -> Result<usize, StoreError> {
    let mut total = 0;
    for owner in store.owners_with_open_objectives().await? {
        match record_achieved_for(store, owner, now).await {
            Ok(count) => total += count,
            Err(error) => {
                tracing::error!(error = %error, "objetivos da carteira nao apurados");
            }
        }
    }
    Ok(total)
}
