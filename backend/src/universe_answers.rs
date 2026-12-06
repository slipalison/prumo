//! Respostas automáticas do universo (proposta de Metas § 4.3 e § 6.4): o
//! cache `auto_answers` (por símbolo, igual para todo mundo) passa a ter os
//! papéis de fora da carteira, para a régua "Seus critérios" e a cesta.
//!
//! **À parte da tarefa de 10 minutos da carteira** (`crate::auto_answers`): os
//! sujeitos dela não mudam, e ela não fica mais lenta. Esta rodada pula os
//! símbolos que a da carteira já calcula e reusa as mesmas peças
//! (`auto_answers::subject_for`, `domain::auto_answers::answers`,
//! `Store::save_auto_answers`): o mesmo papel responde igual dentro e fora da
//! carteira.
//!
//! **Os sujeitos** são um `enum` ([`UniverseSubject`]): a frente D põe as
//! ações, units e FIIs da B3 (a tabela do rastreador); a frente F acrescenta
//! uma variante para os ETFs da B3 (`etf_b3_listing`), a fonte dela em
//! [`universe_subjects`] e o braço dela em [`answer`]. Os EUA (frente G)
//! entram pela lista de estudo na tarefa da carteira
//! (`us_auto_answer_subjects`), não aqui.

use crate::auto_answers::subject_for;
use crate::domain::asset_class::AssetClass;
use crate::domain::auto_answers::{self, AutoRule, Outcome};
use crate::domain::market::Kind;
use crate::market::income::class_of;
use crate::store::{Store, StoreError};

/// Um papel de fora da carteira que ganha respostas automáticas.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum UniverseSubject {
    /// Ação, unit ou FII do universo da B3 (frente D): o questionário da
    /// classe (empresas ou imóveis).
    B3 { symbol: String, class: AssetClass },
    // Frente F: `Etf { symbol: String }`, com `etf_subject(.., EtfVenue::B3, ..)`.
}

impl UniverseSubject {
    /// A chave do cache (`auto_answers.symbol`).
    pub fn symbol(&self) -> &str {
        match self {
            UniverseSubject::B3 { symbol, .. } => symbol,
        }
    }
}

/// Os papéis do universo que a tarefa da carteira **não** calcula, pelo
/// símbolo. A frente F acrescenta os ETFs da B3 aqui.
pub async fn universe_subjects(store: &Store) -> Result<Vec<UniverseSubject>, StoreError> {
    let portfolio: std::collections::BTreeSet<String> = store
        .auto_answer_subjects()
        .await?
        .into_iter()
        .map(|(symbol, _)| symbol)
        .collect();
    let mut out: Vec<UniverseSubject> = store
        .universe_papers()
        .await?
        .into_iter()
        .filter(|p| !portfolio.contains(&p.symbol))
        .filter_map(|p| {
            let kind = Kind::parse(&p.kind)?;
            Some(UniverseSubject::B3 {
                symbol: p.symbol,
                class: class_of(kind),
            })
        })
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// As respostas de um sujeito, do que está guardado (nada vai à rede).
pub async fn answer(
    store: &Store,
    subject: &UniverseSubject,
    today: time::Date,
) -> Result<Vec<(AutoRule, Outcome)>, StoreError> {
    match subject {
        UniverseSubject::B3 { symbol, class } => {
            let Some(checklist) = class.checklist() else {
                return Ok(Vec::new());
            };
            let data = subject_for(store, symbol, *class, today).await?;
            Ok(auto_answers::answers(checklist, &data, today))
        }
    }
}
