//! O plano da cesta pelos seus critérios (`docs/estrategias.md`, "A parte
//! que não compra"): o direcionado às classes da cesta, com quem não é membro
//! fora do motor (só os membros que já estão na carteira e têm nota recebem).
//!
//! **A parte que não compra.** Uma classe cuja parte não compra nenhum membro
//! da carteira (nenhum membro na carteira, ou uma unidade do mais barato
//! custa mais que a parte) passa a parte para as outras classes escolhidas da
//! cesta, na proporção delas, e cada uma compra pela mesma regra (o motor só
//! naquela classe). A conta se repete até toda classe que sobrou comprar; se
//! nenhuma compra, o valor fica de fora como no direcionado. Cada classe que
//! passou a parte ganha o aviso [`Notice::BasketPartMoved`]: a classe, a
//! parte em reais, o motivo e para onde o valor foi.
//!
//! O balanceado já passa o troco entre as classes (um plano só, com a rodada
//! do troco); o direcionado soma planos por classe e não tinha esse caminho.

use rust_decimal::Decimal;

use super::{cents, only, split, BasketMix, Book, ClassShare};
use crate::domain::allocation::{plan, Holding, Notice, PartReason, Plan};
use crate::domain::asset_class::{AssetClass, UnitKind};

const CENT: Decimal = Decimal::from_parts(1, 0, 0, false, 2);

/// A parte de uma classe que não comprou: quanto era e por quê.
struct Stuck {
    asset_class: AssetClass,
    amount: Decimal,
    reason: PartReason,
}

impl Book {
    /// O `Book` do plano da cesta: nas classes escolhidas, quem não é membro
    /// fica fora do motor (os de fora da carteira já entram assim).
    fn only_members(&self, mix: &BasketMix) -> Book {
        let chosen: Vec<AssetClass> = mix.shares.iter().map(|s| s.asset_class).collect();
        let mut out = self.clone();
        for (i, h) in out.holdings.iter_mut().enumerate() {
            if chosen.contains(&h.asset_class) && !mix.members.contains(&i) {
                h.excluded = true;
            }
        }
        out
    }

    /// O plano de compra de `amount` pela cesta, com a parte das classes que
    /// não compram passada às outras.
    pub(super) fn basket_plan(&self, amount: Decimal, mix: &BasketMix) -> Plan {
        let amount = cents(amount);
        let book = self.only_members(mix);
        let chosen: Vec<AssetClass> = mix.shares.iter().map(|s| s.asset_class).collect();
        let mut active: Vec<ClassShare> = mix.shares.clone();
        let mut stuck: Vec<Stuck> = Vec::new();
        while !active.is_empty() {
            let failing: Vec<Stuck> = active
                .iter()
                .zip(split(amount, &active))
                .filter_map(|(share, part)| {
                    book.stuck_reason(mix, share.asset_class, part)
                        .map(|reason| Stuck {
                            asset_class: share.asset_class,
                            amount: part,
                            reason,
                        })
                })
                .collect();
            if failing.is_empty() {
                break;
            }
            active.retain(|s| !failing.iter().any(|f| f.asset_class == s.asset_class));
            stuck.extend(failing);
        }
        let mut out = if active.is_empty() {
            // Nenhuma classe compra: o plano de sempre da cesta (o valor fica
            // de fora, como troco ou sem destino).
            book.directed_plan(amount, &mix.shares)
        } else {
            let classes: Vec<AssetClass> = active.iter().map(|s| s.asset_class).collect();
            let parts: Vec<(AssetClass, Decimal)> = classes
                .iter()
                .copied()
                .zip(split(amount, &active))
                .collect();
            book.parts_plan(amount, &parts, &chosen)
        };
        let to: Vec<AssetClass> = active.iter().map(|s| s.asset_class).collect();
        // O aviso da cesta diz mais que o da classe bloqueada do motor.
        out.notices.retain(|n| match n {
            Notice::ClassBlocked { asset_class, .. } => {
                !stuck.iter().any(|s| s.asset_class == *asset_class)
            }
            _ => true,
        });
        let moved: Vec<Notice> = stuck
            .into_iter()
            .map(|s| Notice::BasketPartMoved {
                asset_class: s.asset_class,
                amount: s.amount,
                reason: s.reason,
                to: to.clone(),
            })
            .collect();
        out.notices.splice(0..0, moved);
        out
    }

    /// Por que a parte `part` de `class` não compra nada; `None` quando
    /// compra (ou quando não há parte).
    fn stuck_reason(
        &self,
        mix: &BasketMix,
        class: AssetClass,
        part: Decimal,
    ) -> Option<PartReason> {
        if part < CENT {
            return None;
        }
        let alone = plan(part, only(class), &self.holdings, self.limits);
        if alone.invested > Decimal::ZERO {
            return None;
        }
        // Os membros da carteira: neste `Book`, só eles ficam no motor.
        let held: Vec<&Holding> = mix
            .members
            .iter()
            .filter_map(|i| self.holdings.get(*i))
            .filter(|h| h.asset_class == class && !h.excluded)
            .collect();
        if held.is_empty() {
            return Some(PartReason::NoMemberInPortfolio);
        }
        let receivers: Vec<&&Holding> = held.iter().filter(|h| h.is_eligible()).collect();
        let whole = receivers.iter().all(|h| h.unit == UnitKind::Whole);
        let cheapest = receivers
            .iter()
            .filter_map(|h| h.unit_price.map(|p| (*h, p)))
            .min_by(|a, b| a.1.cmp(&b.1));
        match cheapest {
            Some((h, price)) if whole && price > part => Some(PartReason::PriceAbovePart {
                label: h.label.clone(),
                price,
            }),
            _ => Some(PartReason::MembersCannotReceive {
                labels: held.iter().map(|h| h.label.clone()).collect(),
            }),
        }
    }
}

#[cfg(test)]
mod tests;
