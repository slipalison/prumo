//! Os filtros guardados do Rastreador e as perguntas do questionário no motor
//! de linhas (docs/mcp.md, "Filtros e perguntas"; frente D do PR 2).
//!
//! O filtro guardado é o exemplo inteiro do motor: as colunas da pessoa, o
//! nome único que pode já ser de outro e o limite de 50 ao recriar o
//! apagado. A pergunta é esqueleto: as colunas comparadas, `records` (a
//! pergunta criada já tem resposta) e as ligações do apagar (decisão 11(b):
//! as respostas da pergunta e os eventos do histórico delas voltam com ela)
//! são da frente D.

use super::{Limit, Lock, Spec};
use crate::store::market::MAX_SAVED_SCREENS;

/// Um filtro guardado do Rastreador. Alvo `screen:<id>`.
pub(super) static SAVED_SCREEN: Spec = Spec {
    table: "market_saved_screens",
    target: "screen",
    key: &["id"],
    owner: "t.user_id = $1",
    compared: &["name", "criteria"],
    // A pessoa: o nome é único por pessoa e o limite é dela.
    lock: Lock::Person,
    records: None,
    // O nome de antes já é de outro filtro da pessoa.
    conflicts: Some(concat!(
        "exists (select 1 from ",
        before_rows!("market_saved_screens"),
        " b join market_saved_screens o
               on o.user_id = $1 and o.name = b.name and o.id <> b.id)"
    )),
    limit: Some(Limit {
        count: "select count(*) from market_saved_screens s where s.user_id = $1",
        max: MAX_SAVED_SCREENS,
    }),
    links: None,
};

/// Uma pergunta do questionário. Alvo `question:<id>`. A posição e
/// `auto_rule_reviewed` voltam junto, mas ficam fora do resumo.
pub(super) static QUESTION: Spec = Spec {
    table: "checklist_questions",
    target: "question",
    key: &["id"],
    owner: "t.user_id = $1",
    compared: &["prompt", "auto_rule"],
    lock: Lock::Person,
    records: None,
    conflicts: None,
    limit: None,
    links: None,
};
