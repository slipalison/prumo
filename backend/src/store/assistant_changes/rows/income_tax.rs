//! Os proventos lançados à mão e os dados do IR no motor de linhas
//! (docs/mcp.md, "Renda e impostos"; frente B do PR 2): o provento
//! (`income_events`, só o manual), o DARF pago, o IR retido informado, o
//! saldo de antes do Prumo e o titular (só o nome: nenhum documento).
//!
//! O que segura o desfazer, além do resumo das colunas da pessoa:
//! - o provento apagado não volta se o ativo dele saiu da carteira (ou a
//!   carteira saiu): a chave estrangeira recusaria;
//! - a marca de DARF, o IR retido e o saldo apagados não voltam se o titular
//!   saiu;
//! - o titular criado não sai se já tem carteira ou dado do IR (decisão 15:
//!   apagar levaria esse dado junto, em cascata);
//! - o nome de antes de um titular renomeado não volta se já é de outro
//!   titular da pessoa (o nome é único).
//!
//! Nada guardado no IR depende de um provento (a apuração e a declaração são
//! calculadas na hora; o DARF pago guarda o próprio valor): o provento não tem
//! `records`, e desfazer a exclusão de um que já entra na declaração vale
//! (decisão 5).

use super::{Lock, Spec};

/// A trava do titular da chave, antes das linhas dele.
const TAXPAYER_LOCK: &str = "select 1 from taxpayers p
  where p.id = ($2::jsonb ->> 'taxpayer_id')::uuid and p.user_id = $1
    for update";

/// O titular das linhas de antes saiu: voltar esbarraria na chave
/// estrangeira. `$table` é a tabela do IR.
macro_rules! taxpayer_gone {
    ($table:literal) => {
        concat!(
            "exists (select 1 from ",
            before_rows!($table),
            " b where not exists (select 1 from taxpayers p
                                   where p.id = b.taxpayer_id and p.user_id = $1))"
        )
    };
}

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
    // O ativo do provento apagado saiu da carteira (ou a carteira saiu).
    conflicts: Some(concat!(
        "exists (select 1 from ",
        before_rows!("income_events"),
        " b where (b.asset_id is not null
                   and not exists (select 1 from assets a
                                    where a.id = b.asset_id and a.portfolio_id = b.portfolio_id))
               or not exists (select 1 from portfolios p
                               where p.id = b.portfolio_id and p.user_id = $1))"
    )),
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
    conflicts: Some(taxpayer_gone!("tax_darf_payments")),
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
    conflicts: Some(taxpayer_gone!("tax_withholding_informed")),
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
    conflicts: Some(taxpayer_gone!("tax_carryforward")),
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
    // O titular criado já tem carteira ou dado do IR (decisão 15).
    records: Some(
        "exists (select 1 from portfolios p where p.taxpayer_id = k.id)
         or exists (select 1 from tax_darf_payments d where d.taxpayer_id = k.id)
         or exists (select 1 from tax_withholding_informed w where w.taxpayer_id = k.id)
         or exists (select 1 from tax_carryforward f where f.taxpayer_id = k.id)",
    ),
    // O nome de antes já é de outro titular da pessoa.
    conflicts: Some(concat!(
        "exists (select 1 from ",
        before_rows!("taxpayers"),
        " b join taxpayers o on o.user_id = $1 and o.name = b.name and o.id <> b.id)"
    )),
    limit: None,
    links: None,
};
