//! Os objetivos no motor de linhas (docs/mcp.md, "Objetivos"; frente A do
//! PR 2): o objetivo de patrimônio, de classe ou de renda (`objectives`), o
//! de índice (`benchmark_objectives`) e a estratégia escolhida de cada um
//! (`objective_strategies`).
//!
//! Esqueleto: a tabela, a chave, o dono e a trava valem; as colunas
//! comparadas, `records` (o objetivo criado já tem estratégia escolhida ou
//! aporte ligado) e as ligações do apagar (a estratégia e o `objective_id`
//! dos aportes, que a cascata leva ou zera) são da frente A.

use super::{Lock, Spec};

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
    records: None,
    conflicts: None,
    limit: None,
    links: None,
};

/// O objetivo de índice ("ganhar do CDI"). Alvo `benchmark:<id>`.
pub(super) static BENCHMARK_OBJECTIVE: Spec = Spec {
    table: "benchmark_objectives",
    target: "benchmark",
    key: &["id"],
    owner: "t.user_id = $1",
    compared: &["portfolio_id", "index_code", "rule", "value", "main_window"],
    lock: Lock::Person,
    records: None,
    conflicts: None,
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
    conflicts: None,
    limit: None,
    links: None,
};
