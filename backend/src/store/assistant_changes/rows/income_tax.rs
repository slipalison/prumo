//! Os proventos lançados à mão e os dados do IR no motor de linhas
//! (docs/mcp.md, "Renda e impostos"; frente B do PR 2): o provento
//! (`income_events`, só o manual), o DARF pago, o IR retido informado, o
//! saldo de antes do Prumo e o titular (só o nome: nenhum documento).
//!
//! Esqueleto: a tabela, a chave, o dono e a trava valem; as colunas
//! comparadas, `records` (o titular criado já tem carteira ou dado do IR) e
//! `conflicts` (o nome de antes do titular já é de outro) são da frente B.

use super::{Lock, Spec};

/// A trava do titular da chave, antes das linhas dele.
const TAXPAYER_LOCK: &str = "select 1 from taxpayers p
  where p.id = ($2::jsonb ->> 'taxpayer_id')::uuid and p.user_id = $1
    for update";

/// Um provento lançado à mão. Alvo `income:<id>`.
pub(super) static INCOME_EVENT: Spec = Spec {
    table: "income_events",
    target: "income",
    key: &["id"],
    owner: "t.user_id = $1 and t.source = 'manual'",
    compared: &[
        "portfolio_id",
        "asset_id",
        "symbol",
        "display_name",
        "kind",
        "ex_date",
        "pay_date",
        "amount_per_unit",
        "quantity",
        "gross",
        "withholding",
        "net",
    ],
    lock: Lock::Rows,
    records: None,
    conflicts: None,
    limit: None,
    links: None,
};

/// A marca de pago de um DARF. Alvo `darf:<titular>:<aaaa-mm>:<código>`.
pub(super) static DARF_PAYMENT: Spec = Spec {
    table: "tax_darf_payments",
    target: "darf",
    key: &["taxpayer_id", "year", "month", "code"],
    owner: "t.user_id = $1",
    compared: &["amount"],
    lock: Lock::Parent(TAXPAYER_LOCK),
    records: None,
    conflicts: None,
    limit: None,
    links: None,
};

/// O IR retido informado de um mês. Alvo `withholding:<titular>:<aaaa-mm>`.
pub(super) static WITHHOLDING: Spec = Spec {
    table: "tax_withholding_informed",
    target: "withholding",
    key: &["taxpayer_id", "year", "month"],
    owner: "t.user_id = $1",
    compared: &["amount"],
    lock: Lock::Parent(TAXPAYER_LOCK),
    records: None,
    conflicts: None,
    limit: None,
    links: None,
};

/// O saldo de antes do Prumo de um titular. Alvo `carryforward:<titular>`.
pub(super) static CARRYFORWARD: Spec = Spec {
    table: "tax_carryforward",
    target: "carryforward",
    key: &["taxpayer_id"],
    owner: "t.user_id = $1",
    compared: &[
        "year",
        "common_loss",
        "day_trade_loss",
        "real_estate_fund_loss",
        "agribusiness_fund_loss",
        "pending_exchange_darf",
        "pending_capital_gain_darf",
        "abroad_loss",
    ],
    lock: Lock::Parent(TAXPAYER_LOCK),
    records: None,
    conflicts: None,
    limit: None,
    links: None,
};

/// Um titular do IR (só o nome). Alvo `taxpayer:<id>`.
pub(super) static TAXPAYER: Spec = Spec {
    table: "taxpayers",
    target: "taxpayer",
    key: &["id"],
    owner: "t.user_id = $1",
    compared: &["name"],
    lock: Lock::Person,
    records: None,
    conflicts: None,
    limit: None,
    links: None,
};
