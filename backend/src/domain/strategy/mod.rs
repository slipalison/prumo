//! Estratégias de aporte (proposta § 4, `docs/estrategias.md`): "se o
//! dinheiro novo entrar **assim**, o que acontece?". Para a conta, uma
//! estratégia é três coisas:
//!
//! ```text
//! onde entra    Δ_i(x): quanto de um aporte x vai para cada ativo
//! o que compra  y(x) = 12·ΔI(x) ÷ x, o rendimento líquido do dinheiro novo
//! quando paga   q[k] = Σ_i Δ_i(x)·v_i[k] ÷ (preço_i · x), o que R$ 1 paga no mês k
//! ```
//!
//! Duas na fase 1: o **balanceado** (onde o motor poria: [`desired_allocation`]
//! com as metas de sempre) e o **direcionado** (uma chamada ao motor por
//! classe, com a meta só daquela classe e a parte do aporte dela; dentro da
//! classe nada muda). Na fase 2, a **cesta** ([`basket`]): no cenário, partes
//! iguais entre os membros de cada classe, dentro e fora da carteira; no
//! plano, o direcionado com quem não é da cesta fora (só os membros que já
//! estão na carteira e têm nota recebem).
//!
//! O capital que leva um objetivo à meta é o menor `x` cuja divisão chega
//! nela: busca monótona no centavo ([`need::solve_capital`]), porque a
//! divisão do balanceado muda com `x`.

pub mod basket;
mod basket_plan;
pub mod distance;
pub mod need;
pub mod payer;
pub mod timeline;
pub mod yields;

pub use payer::{payer, Payer};

use rust_decimal::Decimal;
use serde::Serialize;

use crate::domain::allocation::{
    class_index, desired_allocation, plan, ClassOutcome, ClassStatus, Desired, Holding, Limits,
    Notice, Plan, Targets,
};
use crate::domain::asset_class::AssetClass;
use distance::ClassValues;
use need::{solve_capital, MAX_CAPITAL};
use yields::ScenarioIncome;

const TWELVE: Decimal = Decimal::from_parts(12, 0, 0, false, 0);
const HUNDRED: Decimal = Decimal::ONE_HUNDRED;
const CENT: Decimal = Decimal::from_parts(1, 0, 0, false, 2);
/// Meta de 100% em pontos-base: a de uma classe sozinha no direcionado.
const FULL_BP: u32 = 10_000;

/// A base da conta: o cenário (a média de até 5 anos, no título) ou os 12
/// meses (ao lado).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    Scenario,
    Recent,
}

/// O que R$ 1 posto num ativo, ao preço de hoje, paga líquido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AssetYield {
    /// Por ano, pela média (fração). `None`: fora da conta do rendimento
    /// (`insufficient_history`, sem preço ou sem estimativa); o ativo ainda
    /// pode receber no plano, mas não compra renda na conta.
    pub scenario: Option<Decimal>,
    /// Por ano, pelos 12 meses.
    pub recent: Decimal,
    /// Por mês do calendário (janeiro a dezembro), pela média: `Σ = scenario`.
    pub months: [Decimal; 12],
    /// O mesmo pelos 12 meses: `Σ = recent`.
    pub months_recent: [Decimal; 12],
}

impl AssetYield {
    /// Do rendimento por cota e do preço de hoje.
    pub fn of(income: &ScenarioIncome, price: Decimal) -> Self {
        if price <= Decimal::ZERO {
            return Self::default();
        }
        Self {
            scenario: income.unit.map(|u| u / price),
            recent: income.unit_12m / price,
            months: income.months.map(|v| v / price),
            months_recent: income.months_12m.map(|v| v / price),
        }
    }

    /// Um rendimento que paga igual todo mês (renda fixa sem calendário, os
    /// testes).
    pub fn flat(scenario: Decimal, recent: Decimal) -> Self {
        Self {
            scenario: Some(scenario),
            recent,
            months: [scenario / TWELVE; 12],
            months_recent: [recent / TWELVE; 12],
        }
    }

    fn annual(&self, basis: Basis) -> Decimal {
        match basis {
            Basis::Scenario => self.scenario.unwrap_or(Decimal::ZERO),
            Basis::Recent => self.recent,
        }
    }

    fn calendar(&self, basis: Basis) -> [Decimal; 12] {
        match (basis, self.scenario) {
            (Basis::Scenario, Some(_)) => self.months,
            (Basis::Scenario, None) => [Decimal::ZERO; 12],
            (Basis::Recent, _) => self.months_recent,
        }
    }
}

/// A parte de uma classe num direcionado, em % (duas casas).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ClassShare {
    pub asset_class: AssetClass,
    pub share: Decimal,
}

/// A cesta de agora: as classes com as partes e os membros (índices em
/// `Book::holdings`). Quem está fora da carteira entra no `Book` como um
/// ativo de valor zero e `excluded`: o motor nunca lhe dá dinheiro; só o
/// cenário (partes iguais) o conta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasketMix {
    pub shares: Vec<ClassShare>,
    pub members: Vec<usize>,
    /// Os símbolos dos membros, na mesma ordem (o que o aporte registra).
    pub symbols: Vec<String>,
}

/// Onde o dinheiro novo entra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Strategy {
    /// Onde o motor poria, pela meta da carteira.
    Balanced,
    /// Nas classes escolhidas, cada uma com a sua parte (somam 100).
    Directed(Vec<ClassShare>),
    /// A cesta pelos seus critérios.
    Basket(BasketMix),
}

impl Strategy {
    /// As classes que recebem, na ordem dada; vazio no balanceado.
    pub fn classes(&self) -> Vec<AssetClass> {
        match self {
            Strategy::Balanced => Vec::new(),
            Strategy::Directed(shares) => shares.iter().map(|s| s.asset_class).collect(),
            Strategy::Basket(mix) => mix.shares.iter().map(|s| s.asset_class).collect(),
        }
    }
}

/// O direcionado padrão para várias classes: a proporção das metas delas
/// (duas casas; a última fecha os 100). Sem meta em nenhuma, partes iguais.
pub fn shares_by_target(classes: &[AssetClass], targets: Targets) -> Vec<ClassShare> {
    let sum: u32 = classes.iter().map(|c| targets.get(*c)).sum();
    let mut out = Vec::with_capacity(classes.len());
    let mut given = Decimal::ZERO;
    for (i, class) in classes.iter().enumerate() {
        let share = if i + 1 == classes.len() {
            HUNDRED - given
        } else if sum == 0 {
            (HUNDRED / Decimal::from(classes.len())).round_dp(2)
        } else {
            (HUNDRED * Decimal::from(targets.get(*class)) / Decimal::from(sum)).round_dp(2)
        };
        given += share;
        out.push(ClassShare {
            asset_class: *class,
            share,
        });
    }
    out
}

fn only(class: AssetClass) -> Targets {
    let mut t = Targets::default();
    t.set(class, FULL_BP);
    t
}

/// As partes em reais de `amount`, na proporção das partes dadas (que somam
/// 100 no direcionado; na cesta, depois que uma classe sai, menos): para
/// baixo no centavo, e a última classe leva o que sobra dos centavos.
fn split(amount: Decimal, shares: &[ClassShare]) -> Vec<Decimal> {
    let total: Decimal = shares.iter().map(|s| s.share).sum();
    let total = if total > Decimal::ZERO {
        total
    } else {
        HUNDRED
    };
    let mut out = Vec::with_capacity(shares.len());
    let mut given = Decimal::ZERO;
    for (i, share) in shares.iter().enumerate() {
        let part = if i + 1 == shares.len() {
            amount - given
        } else {
            (amount * share.share / total)
                .round_dp_with_strategy(2, rust_decimal::RoundingStrategy::ToZero)
        };
        given += part;
        out.push(part);
    }
    out
}

/// Por que um capital não sai.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoCapital {
    /// A estratégia não compra renda (nenhum ativo que recebe paga).
    NoYield,
    /// Nada recebe: sem ativo elegível nas classes da estratégia.
    NothingToBuy,
    /// Nem R$ 10^9 chega (classe bloqueada, sobra sem destino).
    NotReached,
    /// Algum mês abaixo da meta não recebe nada da estratégia.
    UncoveredMonths,
}

/// O capital à vista de uma estratégia para um objetivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capital {
    /// `Ok(0)` quando a meta já chegou.
    pub amount: Result<Decimal, NoCapital>,
    /// Os meses (1 a 12) que mandam no piso.
    pub binding_months: Vec<u8>,
    /// Os meses abaixo da meta sem pagamento da estratégia (piso).
    pub uncovered_months: Vec<u8>,
    /// O que ficou sem destino no maior aporte testado (com `NotReached`).
    pub unallocated: Decimal,
}

impl Capital {
    fn found(amount: Result<Decimal, NoCapital>) -> Self {
        Self {
            amount,
            binding_months: Vec::new(),
            uncovered_months: Vec::new(),
            unallocated: Decimal::ZERO,
        }
    }
}

/// A carteira, vista pela conta das estratégias.
#[derive(Debug, Clone)]
pub struct Book {
    pub holdings: Vec<Holding>,
    /// Na ordem de `holdings`.
    pub yields: Vec<AssetYield>,
    pub targets: Targets,
    pub limits: Limits,
    /// `I[k]`: o que a carteira de hoje paga em cada mês, pelo cenário.
    pub income: [Decimal; 12],
    /// O mesmo pelos 12 meses.
    pub income_recent: [Decimal; 12],
}

impl Book {
    /// A capacidade de renda por mês (`I0` ou `I0_12`): `Σ I[k] ÷ 12`.
    pub fn capacity(&self, basis: Basis) -> Decimal {
        self.months(basis).iter().copied().sum::<Decimal>() / TWELVE
    }

    /// O piso de hoje (`F0`): o mês mais fraco.
    pub fn floor(&self, basis: Basis) -> Decimal {
        self.months(basis)
            .iter()
            .copied()
            .min()
            .unwrap_or(Decimal::ZERO)
    }

    pub fn months(&self, basis: Basis) -> &[Decimal; 12] {
        match basis {
            Basis::Scenario => &self.income,
            Basis::Recent => &self.income_recent,
        }
    }

    /// O valor de cada classe hoje.
    pub fn class_values(&self) -> ClassValues {
        let mut out = [Decimal::ZERO; 7];
        for h in &self.holdings {
            out[class_index(h.asset_class)] += h.value;
        }
        out
    }

    /// O que `per_holding` põe em cada classe.
    pub fn class_added(&self, per_holding: &[Decimal]) -> ClassValues {
        let mut out = [Decimal::ZERO; 7];
        for (h, v) in self.holdings.iter().zip(per_holding) {
            out[class_index(h.asset_class)] += *v;
        }
        out
    }

    /// Onde a estratégia quer pôr `amount`, contínuo (sem cotas).
    pub fn desired(&self, strategy: &Strategy, amount: Decimal) -> Desired {
        let amount = amount.max(Decimal::ZERO);
        match strategy {
            Strategy::Balanced => {
                desired_allocation(amount, self.targets, &self.holdings, self.limits)
            }
            Strategy::Directed(shares) => {
                let mut per_holding = vec![Decimal::ZERO; self.holdings.len()];
                let mut unallocated = Decimal::ZERO;
                for (share, part) in shares.iter().zip(split_exact(amount, shares)) {
                    let d = desired_allocation(
                        part,
                        only(share.asset_class),
                        &self.holdings,
                        self.limits,
                    );
                    for (slot, v) in per_holding.iter_mut().zip(d.per_holding) {
                        *slot += v;
                    }
                    unallocated += d.unallocated;
                }
                Desired {
                    per_holding,
                    unallocated,
                }
            }
            Strategy::Basket(mix) => self.basket_desired(amount, mix),
        }
    }

    /// O cenário da cesta: a parte de cada classe em partes iguais entre os
    /// membros dela (nenhum peso pela nota: a de quem está fora não existe).
    /// Classe sem membro: a parte fica sem destino.
    fn basket_desired(&self, amount: Decimal, mix: &BasketMix) -> Desired {
        let mut per_holding = vec![Decimal::ZERO; self.holdings.len()];
        let mut unallocated = Decimal::ZERO;
        for (share, part) in mix.shares.iter().zip(split_exact(amount, &mix.shares)) {
            let members: Vec<usize> = mix
                .members
                .iter()
                .copied()
                .filter(|i| {
                    self.holdings
                        .get(*i)
                        .is_some_and(|h| h.asset_class == share.asset_class)
                })
                .collect();
            if members.is_empty() {
                unallocated += part;
                continue;
            }
            let each = part / Decimal::from(members.len());
            for i in members {
                per_holding[i] += each;
            }
        }
        Desired {
            per_holding,
            unallocated,
        }
    }

    /// A renda média por mês que `per_holding` compra.
    pub fn income_added(&self, per_holding: &[Decimal], basis: Basis) -> Decimal {
        self.yields
            .iter()
            .zip(per_holding)
            .map(|(y, v)| *v * y.annual(basis))
            .sum::<Decimal>()
            / TWELVE
    }

    /// O que `per_holding` paga em cada mês.
    pub fn calendar_added(&self, per_holding: &[Decimal], basis: Basis) -> [Decimal; 12] {
        let mut out = [Decimal::ZERO; 12];
        for (y, v) in self.yields.iter().zip(per_holding) {
            for (slot, m) in out.iter_mut().zip(y.calendar(basis)) {
                *slot += *v * m;
            }
        }
        out
    }

    /// O rendimento líquido ao ano (fração) do dinheiro novo num aporte
    /// `amount`: `12·ΔI ÷ x`. `None` com aporte zero.
    pub fn yield_of(&self, strategy: &Strategy, amount: Decimal, basis: Basis) -> Option<Decimal> {
        if amount <= Decimal::ZERO {
            return None;
        }
        let d = self.desired(strategy, amount);
        Some(TWELVE * self.income_added(&d.per_holding, basis) / amount)
    }

    /// O `Book` do objetivo de renda: quem não paga provento (`payers`, na
    /// ordem de `holdings`) fica fora do motor (`excluded`). Nunca recebe e
    /// guarda o espaço dele na classe; a renda de hoje não muda. Quem já está
    /// fora continua fora.
    #[must_use]
    pub fn paying_only(&self, payers: &[Payer]) -> Book {
        let mut out = self.clone();
        for (h, p) in out.holdings.iter_mut().zip(payers) {
            h.excluded = h.excluded || !p.pays();
        }
        out
    }

    /// Nada recebe porque quem receberia está fora do motor (no objetivo de
    /// renda, quem não paga provento): a estratégia não compra renda. A cesta
    /// sem membro continua "nada a comprar".
    fn only_excluded_would_receive(&self, strategy: &Strategy) -> bool {
        let classes: Vec<AssetClass> = match strategy {
            Strategy::Basket(_) => return false,
            Strategy::Balanced => AssetClass::ALL
                .into_iter()
                .filter(|c| self.targets.get(*c) > 0)
                .collect(),
            Strategy::Directed(_) => strategy.classes(),
        };
        let mut members = self
            .holdings
            .iter()
            .filter(|h| classes.contains(&h.asset_class))
            .peekable();
        members.peek().is_some() && members.all(|h| h.excluded)
    }

    /// O capital de renda de quem só tem gente de fora do motor (no objetivo
    /// de renda, quem não paga provento): `no_yield`, antes de olhar a meta.
    /// Nem com a renda de hoje já cobrindo a meta o caminho vira "já chegou",
    /// porque ele não é um caminho de renda. `None` no resto.
    fn buys_no_income(&self, strategy: &Strategy) -> Option<Capital> {
        self.only_excluded_would_receive(strategy).then(|| Capital {
            unallocated: self.desired(strategy, MAX_CAPITAL).unallocated.round_dp(2),
            ..Capital::found(Err(NoCapital::NoYield))
        })
    }

    /// Por que a busca não chegou, olhando o maior aporte (quem só tem gente
    /// de fora do motor já saiu antes, em [`Book::buys_no_income`]).
    fn why_not(&self, strategy: &Strategy, basis: Basis) -> (NoCapital, Decimal) {
        let d = self.desired(strategy, MAX_CAPITAL);
        let given: Decimal = d.per_holding.iter().copied().sum();
        let reason = if given <= Decimal::ZERO {
            NoCapital::NothingToBuy
        } else if self.income_added(&d.per_holding, basis) <= Decimal::ZERO {
            NoCapital::NoYield
        } else {
            NoCapital::NotReached
        };
        (reason, d.unallocated.round_dp(2))
    }

    /// O capital para a renda **média** chegar a `target` por mês.
    pub fn capital_for_average(
        &self,
        strategy: &Strategy,
        target: Decimal,
        basis: Basis,
    ) -> Capital {
        if let Some(none) = self.buys_no_income(strategy) {
            return none;
        }
        let start = self.capacity(basis);
        let reach =
            |x: Decimal| start + self.income_added(&self.desired(strategy, x).per_holding, basis);
        match solve_capital(reach, target) {
            Some(x) => Capital::found(Ok(x)),
            None => {
                let (reason, unallocated) = self.why_not(strategy, basis);
                Capital {
                    unallocated,
                    ..Capital::found(Err(reason))
                }
            }
        }
    }

    /// O capital para o **piso** (todo mês) chegar a `target`.
    pub fn capital_for_floor(&self, strategy: &Strategy, target: Decimal, basis: Basis) -> Capital {
        if let Some(none) = self.buys_no_income(strategy) {
            return none;
        }
        let income = *self.months(basis);
        let floor_after = |x: Decimal| {
            let add = self.calendar_added(&self.desired(strategy, x).per_holding, basis);
            (0..12)
                .map(|k| income[k] + add[k])
                .min()
                .unwrap_or(Decimal::ZERO)
        };
        if let Some(x) = solve_capital(floor_after, target) {
            let add = self.calendar_added(&self.desired(strategy, x).per_holding, basis);
            let paid: Vec<Decimal> = (0..12).map(|k| income[k] + add[k]).collect();
            let low = paid.iter().copied().min().unwrap_or(Decimal::ZERO);
            let binding = if x.is_zero() {
                Vec::new()
            } else {
                (1u8..=12)
                    .zip(&paid)
                    .filter(|(_, p)| **p - low < CENT)
                    .map(|(m, _)| m)
                    .collect()
            };
            return Capital {
                binding_months: binding,
                ..Capital::found(Ok(x))
            };
        }
        let probe = self.desired(strategy, MAX_CAPITAL);
        let add = self.calendar_added(&probe.per_holding, basis);
        let uncovered: Vec<u8> = (1u8..=12)
            .zip(income.iter().zip(add))
            .filter(|(_, (i, a))| **i < target && a.is_zero())
            .map(|(m, _)| m)
            .collect();
        let (reason, unallocated) = self.why_not(strategy, basis);
        let reason = if uncovered.is_empty() || reason == NoCapital::NothingToBuy {
            reason
        } else {
            NoCapital::UncoveredMonths
        };
        Capital {
            uncovered_months: uncovered,
            unallocated,
            ..Capital::found(Err(reason))
        }
    }

    /// O capital para o **valor** de uma classe (ou da carteira, com `None`)
    /// chegar a `target`. Na carteira é o que falta, em toda estratégia (o
    /// dinheiro entra inteiro); numa classe, o menor aporte cuja divisão a
    /// leva lá.
    pub fn capital_for_value(
        &self,
        strategy: &Strategy,
        class: Option<AssetClass>,
        target: Decimal,
    ) -> Capital {
        let values = self.class_values();
        let Some(class) = class else {
            let total: Decimal = values.iter().copied().sum();
            return Capital::found(Ok(need::missing(total, target)));
        };
        let current = values[class_index(class)];
        let reach = |x: Decimal| {
            current + self.class_added(&self.desired(strategy, x).per_holding)[class_index(class)]
        };
        match solve_capital(reach, target) {
            Some(x) => Capital::found(Ok(x)),
            None => {
                let probe = self.desired(strategy, MAX_CAPITAL);
                let reason = if self.class_added(&probe.per_holding)[class_index(class)].is_zero() {
                    NoCapital::NothingToBuy
                } else {
                    NoCapital::NotReached
                };
                Capital {
                    unallocated: probe.unallocated.round_dp(2),
                    ..Capital::found(Err(reason))
                }
            }
        }
    }

    /// O plano de compra de `amount` (cotas inteiras) por uma estratégia. O
    /// balanceado é o plano de sempre; o direcionado soma os planos de cada
    /// classe (a meta só dela e a parte dela), com as classes lidas contra a
    /// meta de verdade da carteira.
    pub fn plan(&self, strategy: &Strategy, amount: Decimal) -> Plan {
        match strategy {
            Strategy::Balanced => plan(amount, self.targets, &self.holdings, self.limits),
            Strategy::Directed(shares) => self.directed_plan(amount, shares),
            Strategy::Basket(mix) => self.basket_plan(amount, mix),
        }
    }

    fn directed_plan(&self, amount: Decimal, shares: &[ClassShare]) -> Plan {
        let amount = cents(amount);
        let parts = split(amount, shares);
        let chosen: Vec<AssetClass> = shares.iter().map(|s| s.asset_class).collect();
        let by_class: Vec<(AssetClass, Decimal)> = chosen.iter().copied().zip(parts).collect();
        self.parts_plan(amount, &by_class, &chosen)
    }

    /// Soma os planos de cada classe (a meta só dela e a parte dela), com as
    /// classes lidas contra a meta de verdade da carteira. Os avisos de ativo
    /// ficam os das classes `chosen`.
    fn parts_plan(
        &self,
        amount: Decimal,
        parts: &[(AssetClass, Decimal)],
        chosen: &[AssetClass],
    ) -> Plan {
        let at_rest = plan(Decimal::ZERO, self.targets, &self.holdings, self.limits);
        let mut items = Vec::new();
        let (mut invested, mut change, mut unallocated) =
            (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
        let mut notices: Vec<Notice> = Vec::new();
        let mut asset_notices: Vec<Notice> = Vec::new();
        for (class, part) in parts {
            let p = plan(*part, only(*class), &self.holdings, self.limits);
            invested += p.invested;
            change += p.change;
            unallocated += p.unallocated;
            items.extend(p.items);
            for notice in p.notices {
                match notice {
                    Notice::ClassBlocked {
                        asset_class,
                        reason,
                        ..
                    } if asset_class == *class => notices.push(Notice::ClassBlocked {
                        asset_class,
                        amount: *part,
                        reason,
                    }),
                    Notice::ClassBlocked { .. } | Notice::NoTargets => {}
                    Notice::ConcentrationLimit {
                        max_percent,
                        assets,
                        amount: stuck,
                    } => merge_limit(&mut notices, max_percent, assets, stuck),
                    other => {
                        if let Some(kept) = self.only_in(other, chosen) {
                            if !asset_notices.contains(&kept) {
                                asset_notices.push(kept);
                            }
                        }
                    }
                }
            }
        }
        notices.extend(asset_notices);
        let total_before = at_rest.total_before;
        let total_after = total_before + invested;
        let values = self.class_values();
        let mut added = [Decimal::ZERO; 7];
        for item in &items {
            added[class_index(item.asset_class)] += item.value;
        }
        let pct = |part: Decimal, whole: Decimal| {
            if whole > Decimal::ZERO {
                (part * HUNDRED / whole).round_dp(2)
            } else {
                Decimal::ZERO
            }
        };
        let classes = at_rest
            .classes
            .into_iter()
            .map(|c| {
                let i = class_index(c.asset_class);
                ClassOutcome {
                    percent_after: pct(values[i] + added[i], total_after),
                    allocated: added[i],
                    status: if added[i] > Decimal::ZERO {
                        ClassStatus::Receiving
                    } else {
                        c.status
                    },
                    ..c
                }
            })
            .collect();
        Plan {
            amount,
            invested,
            change,
            unallocated,
            total_before,
            total_after,
            items,
            classes,
            notices,
        }
    }

    fn class_of_label(&self, label: &str) -> Option<AssetClass> {
        self.holdings
            .iter()
            .find(|h| h.label == label)
            .map(|h| h.asset_class)
    }

    fn class_of_id(&self, id: uuid::Uuid) -> Option<AssetClass> {
        self.holdings
            .iter()
            .find(|h| h.asset_id == id)
            .map(|h| h.asset_class)
    }

    /// O aviso de ativo restrito às classes do direcionado; `None` quando não
    /// sobra nada dele.
    fn only_in(&self, notice: Notice, chosen: &[AssetClass]) -> Option<Notice> {
        let keep_label = |label: &String| {
            self.class_of_label(label)
                .is_some_and(|c| chosen.contains(&c))
        };
        let labels = |labels: Vec<String>| {
            let kept: Vec<String> = labels.into_iter().filter(|l| keep_label(l)).collect();
            (!kept.is_empty()).then_some(kept)
        };
        match notice {
            Notice::AssetsWithoutPrice { labels: l } => {
                labels(l).map(|labels| Notice::AssetsWithoutPrice { labels })
            }
            Notice::AssetsWithoutScore { labels: l } => {
                labels(l).map(|labels| Notice::AssetsWithoutScore { labels })
            }
            Notice::AssetsWithNegativeScore { labels: l } => {
                labels(l).map(|labels| Notice::AssetsWithNegativeScore { labels })
            }
            Notice::AssetAboveCeiling { asset_id, .. }
            | Notice::AssetCeilingUnavailable { asset_id, .. } => self
                .class_of_id(asset_id)
                .is_some_and(|c| chosen.contains(&c))
                .then_some(notice),
            other => Some(other),
        }
    }
}

fn merge_limit(
    notices: &mut Vec<Notice>,
    max_percent: Decimal,
    assets: Vec<(uuid::Uuid, String)>,
    stuck: Decimal,
) {
    for notice in notices.iter_mut() {
        if let Notice::ConcentrationLimit {
            assets: kept,
            amount,
            ..
        } = notice
        {
            for asset in assets {
                if !kept.contains(&asset) {
                    kept.push(asset);
                }
            }
            *amount += stuck;
            return;
        }
    }
    notices.push(Notice::ConcentrationLimit {
        max_percent,
        assets,
        amount: stuck,
    });
}

/// O aporte do plano: sem negativo, para baixo no centavo.
fn cents(amount: Decimal) -> Decimal {
    amount
        .max(Decimal::ZERO)
        .round_dp_with_strategy(2, rust_decimal::RoundingStrategy::ToZero)
}

/// As partes de um aporte contínuo, sem arredondar (para a busca do capital).
fn split_exact(amount: Decimal, shares: &[ClassShare]) -> Vec<Decimal> {
    shares.iter().map(|s| amount * s.share / HUNDRED).collect()
}

#[cfg(test)]
mod tests;
