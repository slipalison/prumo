//! O capital que leva um objetivo de renda à meta (proposta §§ 3.2, 3.3 e
//! 4.1). A conta mora **uma vez só**, em `projection::need` (a mesma dos
//! objetivos): a fechada da média (`ΔK = 12·falta ÷ y`), a do piso pelo
//! calendário (`x* = max_k (M − I[k]) ÷ q[k]`) e a busca monótona do capital
//! quando a divisão do aporte muda com o valor (o balanceado e o direcionado,
//! em que o motor reparte diferente para cada `x`). Este módulo só a expõe às
//! estratégias, com o calendário de cada caminho.

pub use crate::domain::projection::need::{
    capital_for_average, capital_for_floor, ceil_cents, missing, solve_capital, FloorNeed,
    MAX_CAPITAL,
};
