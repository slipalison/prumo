//! De onde veio o retorno: a contribuição de cada ativo e de cada classe para
//! a rentabilidade da carteira no período. Regra pura; o método, com a
//! fórmula e um exemplo, está em `docs/desempenho.md` ("De onde veio o
//! retorno").
//!
//! **O dia.** Na regra da cota, o retorno do dia é
//! `1 + r = (P − F + R − C) / P_ontem × P / (P − C)` (patrimônio, fluxo,
//! proventos e custo da compra do dia). O ganho de cada ativo no dia, em
//! reais, é `G_i = P_i − F_i + R_i − C_i − P_i,ontem`, e a soma dos `G_i` é o
//! numerador de cima menos `P_ontem`. Por isso o retorno do dia se divide sem
//! sobra entre os ativos:
//!
//! `c_i = G_i / P_ontem × k + C_i / (P − C)`, com `k = P / (P − C)`
//!
//! (`k = 1` sem custo de compra). `G_i / P_ontem` é o peso de ontem vezes o
//! retorno do ativo no dia, `w_i(t−1) × r_i(t)`; o custo da compra, que a cota
//! divide por todo o dinheiro do dia, volta para o ativo comprado. A soma dos
//! `c_i` é `r`. Os centavos que o patrimônio e os fluxos arredondam (e as 12
//! casas da cota) deixam uma sobra minúscula entre essa soma e o retorno do dia
//! da série gravada; ela é repartida pelo peso de ontem, para cada dia fechar
//! exatamente com a cota.
//!
//! **O período (encadeamento GRAP).** Retornos diários não se somam: o período
//! é `Π (1 + r_t) − 1`. A contribuição de cada dia é levada para a moeda do
//! começo do período, multiplicada pelo quanto a carteira tinha crescido até a
//! véspera: `contribuição_i = Σ_t c_i(t) × Π_{s<t} (1 + r_s)`. É o
//! encadeamento do GRAP (o mesmo do Frongello, para contribuição sem
//! referência): a soma das contribuições é `Σ_t r_t × Π_{s<t} (1 + r_s)`, que
//! se desmancha em `Π (1 + r_t) − 1` — o retorno da carteira pelo método de
//! cotas, sem resíduo para esconder. Ao contrário do Carino, não precisa de
//! logaritmo nem trata o período de trás para a frente: cada real que o ativo
//! ganhou num dia vale o que a carteira valia naquele dia.

use std::collections::{BTreeMap, HashMap};

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use time::Date;
use uuid::Uuid;

use super::asset_class::AssetClass;
use super::performance::{net_flow, purchase_cost, Position, Purchase, QuotaPoint};
use super::retro::{self, AssetHistory, Series};

/// Uma linha do resultado: um ativo ou uma classe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Share {
    /// Contribuição para a rentabilidade da carteira, em fração (0,041 =
    /// 4,1 pontos percentuais).
    pub contribution: Decimal,
    /// A rentabilidade própria pelo método de cotas, nos dias em que teve
    /// dinheiro; `None` quando não teve em nenhum (só um provento depois de
    /// vender tudo).
    pub ret: Option<Decimal>,
    /// O peso médio na carteira, dia a dia (o peso de cada véspera), em fração.
    pub average_weight: Decimal,
    /// O primeiro e o último dia medidos (a véspera do primeiro dia com
    /// dinheiro e o dia em que zerou, quando foi no meio do período).
    pub from: Option<Date>,
    pub to: Option<Date>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetShare {
    pub asset_id: Uuid,
    pub class: AssetClass,
    pub share: Share,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassShare {
    pub class: AssetClass,
    pub share: Share,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribution {
    /// A rentabilidade da carteira no período, `Π (1 + r_t) − 1`: a soma das
    /// contribuições.
    pub total: Decimal,
    /// Na ordem de [`AssetClass::ALL`].
    pub classes: Vec<ClassShare>,
    /// Na ordem em que os ativos chegaram.
    pub assets: Vec<AssetShare>,
}

/// O que uma linha acumula no período.
#[derive(Debug, Clone, Copy, Default)]
struct Tally {
    contribution: Decimal,
    weight_sum: Decimal,
    growth: Option<Decimal>,
    from: Option<Date>,
    to: Option<Date>,
}

impl Tally {
    fn share(&self, measured: u32) -> Share {
        Share {
            contribution: self.contribution,
            // Entrou no último dia: nada a medir ainda, como no "Por classe".
            ret: self
                .growth
                .map(|g| g - Decimal::ONE)
                .or(self.from.map(|_| Decimal::ZERO)),
            average_weight: if measured == 0 {
                Decimal::ZERO
            } else {
                self.weight_sum / Decimal::from(measured)
            },
            from: self.from,
            to: self.to,
        }
    }

    fn present(&self) -> bool {
        self.from.is_some() || !self.contribution.is_zero()
    }

    /// Anda a cota própria um dia: o retorno de quem tinha dinheiro ontem. Quem
    /// recebeu o primeiro dinheiro hoje passa a medir daqui (o fechamento de
    /// hoje é a base dele).
    fn advance(&mut self, leg: &Leg, yesterday: Date, today: Date) {
        if let Some(factor) = leg.own_factor() {
            self.growth = Some(self.growth.unwrap_or(Decimal::ONE) * factor);
            self.from.get_or_insert(yesterday);
            self.to = Some(today);
        } else if leg.value > Decimal::ZERO && self.from.is_none() {
            self.from = Some(today);
            self.to = Some(today);
        }
    }
}

/// Os números de um ativo (ou de uma classe) num dia.
#[derive(Debug, Clone, Copy, Default)]
struct Leg {
    before: Decimal,
    value: Decimal,
    flow: Decimal,
    income: Decimal,
    cost: Decimal,
}

impl Leg {
    fn add(&mut self, other: &Leg) {
        self.before += other.before;
        self.value += other.value;
        self.flow += other.flow;
        self.income += other.income;
        self.cost += other.cost;
    }

    /// O ganho do dia em reais, antes do custo da compra ser repartido.
    fn gain(&self) -> Decimal {
        self.value - self.flow + self.income - self.cost - self.before
    }

    /// O fator da cota própria no dia, `None` sem dinheiro ontem (a cota fica
    /// parada, como na carteira).
    fn own_factor(&self) -> Option<Decimal> {
        if self.before <= Decimal::ZERO {
            return None;
        }
        let shared = self.value - self.cost;
        let cost = if self.cost.is_zero() || shared <= Decimal::ZERO {
            Decimal::ONE
        } else {
            self.value / shared
        };
        Some(
            ((self.value - self.flow + self.income - self.cost) / self.before * cost)
                .max(Decimal::ZERO),
        )
    }
}

/// A contribuição de cada ativo e de cada classe de `from` (o fechamento de
/// base) a `to`. `assets` são todos os ativos com a classe de hoje de cada um;
/// `income`, os proventos recebidos de cada ativo (data de pagamento, valor
/// líquido); `official`, a cota da série gravada (o retorno de cada dia sai
/// dela; dia que falta nela usa a cota refeita aqui). `None` sem nenhum dia.
pub fn attribute(
    assets: &[(AssetClass, AssetHistory)],
    income: &HashMap<Uuid, Series>,
    official: &[QuotaPoint],
    from: Date,
    to: Date,
) -> Option<Attribution> {
    let histories: Vec<AssetHistory> = assets.iter().map(|(_, h)| h.clone()).collect();
    let mut received: BTreeMap<Date, Decimal> = BTreeMap::new();
    for (_, history) in assets {
        for (date, value) in income.get(&history.asset_id).into_iter().flatten() {
            *received.entry(*date).or_default() += *value;
        }
    }
    let received: Series = received.into_iter().collect();
    let days = retro::rebuild(&histories, &received, None, from, to);
    if days.is_empty() {
        return None;
    }
    let quota: HashMap<Date, Decimal> = official.iter().map(|q| (q.date, q.value)).collect();
    // Os lançamentos de cada ativo por dia, como dinheiro (`retro::movement`).
    let trades: Vec<BTreeMap<Date, Vec<Purchase>>> = assets
        .iter()
        .map(|(_, h)| {
            let mut by_day: BTreeMap<Date, Vec<Purchase>> = BTreeMap::new();
            for entry in h
                .entries
                .iter()
                .filter(|e| e.trade_date > from && e.trade_date <= to)
            {
                if let Some(m) = retro::movement(entry, h.by_value) {
                    by_day.entry(entry.trade_date).or_default().push(Purchase {
                        asset_id: h.asset_id,
                        ..m
                    });
                }
            }
            by_day
        })
        .collect();
    let paid = |asset: Uuid, date: Date| -> Decimal {
        income
            .get(&asset)
            .into_iter()
            .flatten()
            .filter(|(d, _)| *d == date)
            .map(|(_, v)| *v)
            .sum()
    };

    let mut tallies = vec![Tally::default(); assets.len()];
    let mut class_tallies: BTreeMap<AssetClass, Tally> = BTreeMap::new();
    let mut growth = Decimal::ONE;
    let mut measured: u32 = 0;
    for pair in days.windows(2) {
        let (yesterday, today) = (&pair[0], &pair[1]);
        if yesterday.quota.quotas <= Decimal::ZERO {
            continue;
        }
        let legs: Vec<Leg> = assets
            .iter()
            .zip(&trades)
            .map(|((_, h), trades)| {
                let before = find(&yesterday.positions, h.asset_id);
                let now = find(&today.positions, h.asset_id);
                let bought = trades.get(&today.date).map_or(&[][..], Vec::as_slice);
                Leg {
                    before: before.map_or(Decimal::ZERO, Position::value),
                    value: now.map_or(Decimal::ZERO, Position::value),
                    flow: net_flow(
                        before.map(std::slice::from_ref).unwrap_or_default(),
                        now.map(std::slice::from_ref).unwrap_or_default(),
                        bought,
                    ),
                    income: paid(h.asset_id, today.date),
                    cost: now.map_or(Decimal::ZERO, |p| {
                        purchase_cost(std::slice::from_ref(p), bought)
                    }),
                }
            })
            .collect();
        let before: Decimal = legs.iter().map(|l| l.before).sum();
        if before <= Decimal::ZERO {
            continue;
        }
        let value = today.market_value;
        let cost: Decimal = legs.iter().map(|l| l.cost).sum();
        let shared = value - cost;
        let k = if cost.is_zero() || shared <= Decimal::ZERO {
            Decimal::ONE
        } else {
            value / shared
        };
        let mut parts: Vec<Decimal> = legs
            .iter()
            .map(|l| {
                let spread = if k == Decimal::ONE {
                    Decimal::ZERO
                } else {
                    l.cost / shared
                };
                l.gain() / before * k + spread
            })
            .collect();
        let day = day_return(&quota, yesterday, today);
        // A sobra do arredondamento (centavos, 12 casas da cota) pelo peso de ontem.
        let rest = day - parts.iter().sum::<Decimal>();
        let mut by_class: BTreeMap<AssetClass, (Decimal, Decimal, Leg)> = BTreeMap::new();
        for (((class, _), leg), (part, tally)) in assets
            .iter()
            .zip(&legs)
            .zip(parts.iter_mut().zip(tallies.iter_mut()))
        {
            let weight = leg.before / before;
            *part += rest * weight;
            tally.contribution += *part * growth;
            tally.weight_sum += weight;
            tally.advance(leg, yesterday.date, today.date);
            let slot = by_class.entry(*class).or_default();
            slot.0 += *part;
            slot.1 += weight;
            slot.2.add(leg);
        }
        for (class, (part, weight, leg)) in by_class {
            let tally = class_tallies.entry(class).or_default();
            tally.contribution += part * growth;
            tally.weight_sum += weight;
            tally.advance(&leg, yesterday.date, today.date);
        }
        growth *= Decimal::ONE + day;
        measured += 1;
    }

    let assets_out: Vec<AssetShare> = assets
        .iter()
        .zip(&tallies)
        .filter(|(_, t)| t.present())
        .map(|((class, h), t)| AssetShare {
            asset_id: h.asset_id,
            class: *class,
            share: t.share(measured),
        })
        .collect();
    let classes = AssetClass::ALL
        .into_iter()
        .filter_map(|class| {
            let t = class_tallies.get(&class)?;
            t.present().then(|| ClassShare {
                class,
                share: t.share(measured),
            })
        })
        .collect();
    Some(Attribution {
        total: growth - Decimal::ONE,
        classes,
        assets: assets_out,
    })
}

fn find(positions: &[Position], asset: Uuid) -> Option<&Position> {
    positions.iter().find(|p| p.asset_id == asset)
}

/// O retorno do dia pela cota gravada; sem as duas pontas nela, pela cota
/// refeita.
fn day_return(
    quota: &HashMap<Date, Decimal>,
    yesterday: &retro::Day,
    today: &retro::Day,
) -> Decimal {
    match (quota.get(&yesterday.date), quota.get(&today.date)) {
        (Some(before), Some(now)) if *before > Decimal::ZERO => now / before - Decimal::ONE,
        _ => today.quota.value / yesterday.quota.value - Decimal::ONE,
    }
}

/// Arredonda cada valor a `dp` casas de forma que a soma seja exatamente
/// `total` (maiores restos): cada valor vai para baixo e as unidades que
/// faltam vão para os de maior resto (no empate, o primeiro). `total` é a soma
/// já arredondada a `dp` casas, do jeito que a tela a mostra; com ele entre a
/// soma dos pisos e a soma dos pisos mais uma unidade por valor (o caso de
/// qualquer arredondamento da soma verdadeira), nenhum valor se afasta do
/// original uma unidade ou mais.
pub fn round_to_total(values: &[Decimal], total: Decimal, dp: u32) -> Vec<Decimal> {
    let unit = Decimal::new(1, dp);
    let floors: Vec<Decimal> = values
        .iter()
        .map(|v| v.round_dp_with_strategy(dp, RoundingStrategy::ToNegativeInfinity))
        .collect();
    let missing = ((total - floors.iter().sum::<Decimal>()) / unit)
        .round()
        .to_usize()
        .unwrap_or(0)
        .min(values.len());
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|a, b| {
        (values[*b] - floors[*b])
            .cmp(&(values[*a] - floors[*a]))
            .then(a.cmp(b))
    });
    let mut out = floors;
    for i in order.into_iter().take(missing) {
        out[i] += unit;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::class_returns::class_returns;
    use crate::domain::ledger::{Entry, Kind};
    use crate::domain::performance::period_return;
    use proptest::prelude::*;
    use rust_decimal_macros::dec;
    use time::macros::date;
    use time::Duration;

    fn entry(kind: Kind, date: Date, seq: i64, quantity: Decimal, price: Option<Decimal>) -> Entry {
        Entry {
            kind,
            trade_date: date,
            seq,
            quantity,
            unit_price: price,
            fees: Decimal::ZERO,
            fx_rate: Decimal::ONE,
        }
    }

    fn asset(id: u128, entries: Vec<Entry>, prices: Series) -> AssetHistory {
        AssetHistory {
            asset_id: Uuid::from_u128(id),
            by_value: false,
            entries,
            prices,
            fallback_price: None,
        }
    }

    fn quotas(days: &[retro::Day]) -> Vec<QuotaPoint> {
        days.iter()
            .map(|d| QuotaPoint {
                date: d.date,
                value: d.quota.value,
            })
            .collect()
    }

    const D0: Date = date!(2026 - 03 - 02);
    const D1: Date = date!(2026 - 03 - 03);
    const D2: Date = date!(2026 - 03 - 04);

    /// O exemplo de `docs/desempenho.md`: uma ação e um FII fictícios, de
    /// R$ 1.000 cada na base. No dia 1 a ação sobe 10% e o FII cai 5%; no dia
    /// 2 entra um aporte de R$ 1.045 no FII pelo fechamento, a ação fica
    /// parada e o FII sobe 10% e paga R$ 20 de rendimento.
    fn doc_case() -> (Vec<(AssetClass, AssetHistory)>, HashMap<Uuid, Series>) {
        let stock = asset(
            1,
            vec![entry(Kind::Buy, D0, 1, dec!(100), Some(dec!(10)))],
            vec![(D0, dec!(10)), (D1, dec!(11)), (D2, dec!(11))],
        );
        let fii = asset(
            2,
            vec![
                entry(Kind::Buy, D0, 2, dec!(10), Some(dec!(100))),
                entry(Kind::Buy, D2, 3, dec!(10), Some(dec!(104.5))),
            ],
            vec![(D0, dec!(100)), (D1, dec!(95)), (D2, dec!(104.5))],
        );
        let income = HashMap::from([(Uuid::from_u128(2), vec![(D2, dec!(20))])]);
        (
            vec![(AssetClass::BrStocks, stock), (AssetClass::BrReits, fii)],
            income,
        )
    }

    #[test]
    fn the_documented_example() {
        let (assets, income) = doc_case();
        let a = attribute(&assets, &income, &[], D0, D2).unwrap();
        // Dia 1: 1.100 + 950 = 2.050 sobre 2.000, +2,5%: ação +5 p.p., FII −2,5 p.p.
        // Dia 2: a ação parada; o FII ganha 95 de preço (950 → 1.045 nas cotas
        // de ontem) e 20 de rendimento sobre 2.050: +5,6098%, todo do FII.
        // Período: 1,025 × (1 + 115/2.050) − 1 = +8,25%.
        assert_eq!(
            a.total,
            dec!(1.025) * (dec!(2165) / dec!(2050)) - Decimal::ONE
        );
        assert_eq!(a.total.round_dp(6), dec!(0.0825));
        let stock = a.assets[0].share;
        let fii = a.assets[1].share;
        assert_eq!(stock.contribution, dec!(0.05));
        // O dia 2 do FII vale em reais de base: 115/2.050 × 1,025 = 115/2.000.
        assert_eq!(
            fii.contribution.round_dp(10),
            (dec!(-0.025) + dec!(115) / dec!(2000)).round_dp(10)
        );
        assert_eq!(stock.contribution + fii.contribution, a.total);
        // Rentabilidade própria: a ação +10%; o FII 0,95 × (1.045 + 20)/950 − 1 = +6,5%.
        assert_eq!(stock.ret, Some(dec!(0.1)));
        assert_eq!(fii.ret.unwrap().round_dp(10), dec!(0.065));
        // Peso médio: a véspera de cada dia, (50% + 1.100/2.050) / 2 para a ação.
        assert_eq!(
            stock.average_weight.round_dp(10),
            ((dec!(0.5) + dec!(1100) / dec!(2050)) / dec!(2)).round_dp(10)
        );
        assert_eq!(stock.average_weight + fii.average_weight, Decimal::ONE);
        assert_eq!((stock.from, stock.to), (Some(D0), Some(D2)));
        // As classes, uma por ativo, na ordem da interface.
        assert_eq!(a.classes.len(), 2);
        assert_eq!(a.classes[0].class, AssetClass::BrStocks);
        assert_eq!(a.classes[0].share.contribution, stock.contribution);
        assert_eq!(a.classes[1].share.contribution, fii.contribution);
    }

    /// Pagar acima do fechamento: a cota divide o custo por todo o dinheiro
    /// do dia; a contribuição o devolve a quem comprou, e a soma ainda fecha.
    #[test]
    fn the_purchase_cost_goes_to_the_asset_bought() {
        let stock = asset(
            1,
            vec![entry(Kind::Buy, D0, 1, dec!(100), Some(dec!(10)))],
            vec![(D0, dec!(10)), (D1, dec!(10))],
        );
        let fii = asset(
            2,
            vec![
                entry(Kind::Buy, D0, 2, dec!(10), Some(dec!(100))),
                // 10 cotas a 102 com o fechamento a 100: R$ 20 de custo.
                entry(Kind::Buy, D1, 3, dec!(10), Some(dec!(102))),
            ],
            vec![(D0, dec!(100)), (D1, dec!(100))],
        );
        let assets = vec![(AssetClass::BrStocks, stock), (AssetClass::BrReits, fii)];
        let a = attribute(&assets, &HashMap::new(), &[], D0, D1).unwrap();
        let days = retro::rebuild(
            &assets.iter().map(|(_, h)| h.clone()).collect::<Vec<_>>(),
            &[],
            None,
            D0,
            D1,
        );
        let portfolio = period_return(&quotas(&days), D0, D1).unwrap().ret;
        assert_eq!(a.total, portfolio);
        // O preço não andou: tudo o que a carteira perdeu foi o custo do FII
        // (a ação fica com a sobra das 12 casas da cota, nada mais).
        assert!(a.assets[0].share.contribution.abs() < dec!(0.000000000001));
        assert!((a.assets[1].share.contribution - portfolio).abs() < dec!(0.000000000001));
        assert!(portfolio < Decimal::ZERO);
    }

    /// Vendido no meio: entra pelos dias em que esteve, e o provento pago
    /// depois da venda conta na contribuição (a carteira recebeu), mas não na
    /// rentabilidade própria (não há cota do ativo para aumentar).
    #[test]
    fn an_asset_sold_midway_counts_for_its_days() {
        let d3 = date!(2026 - 03 - 05);
        let stock = asset(
            1,
            vec![entry(Kind::Buy, D0, 1, dec!(100), Some(dec!(10)))],
            vec![
                (D0, dec!(10)),
                (D1, dec!(10)),
                (D2, dec!(10)),
                (d3, dec!(10)),
            ],
        );
        let fii = asset(
            2,
            vec![
                entry(Kind::Buy, D0, 2, dec!(10), Some(dec!(100))),
                entry(Kind::Sell, D1, 3, dec!(10), Some(dec!(110))),
            ],
            vec![(D0, dec!(100)), (D1, dec!(110))],
        );
        let income = HashMap::from([(Uuid::from_u128(2), vec![(d3, dec!(30))])]);
        let assets = vec![(AssetClass::BrStocks, stock), (AssetClass::BrReits, fii)];
        let a = attribute(&assets, &income, &[], D0, d3).unwrap();
        let fii = a.assets[1].share;
        assert_eq!(fii.ret, Some(dec!(0.1)));
        assert_eq!((fii.from, fii.to), (Some(D0), Some(D1)));
        // Peso: metade no dia 1, nada nos dias 2 e 3.
        assert_eq!(fii.average_weight, dec!(0.5) / dec!(3));
        // +5% no dia 1 e, no dia 3, R$ 30 sobre R$ 1.000 de ação (em reais de base: × 1,05).
        assert_eq!(
            fii.contribution.round_dp(12),
            (dec!(0.05) + dec!(0.03) * dec!(1.05)).round_dp(12)
        );
        assert_eq!(a.assets[0].share.contribution, Decimal::ZERO);
        assert_eq!(a.total.round_dp(12), fii.contribution.round_dp(12));
    }

    /// Mês com resgate: a retirada é fluxo, não perda.
    #[test]
    fn a_withdrawal_is_not_a_loss() {
        let stock = asset(
            1,
            vec![
                entry(Kind::Buy, D0, 1, dec!(100), Some(dec!(10))),
                entry(Kind::Sell, D1, 2, dec!(60), Some(dec!(10.5))),
            ],
            vec![(D0, dec!(10)), (D1, dec!(10.5)), (D2, dec!(11))],
        );
        let assets = vec![(AssetClass::BrStocks, stock)];
        let a = attribute(&assets, &HashMap::new(), &[], D0, D2).unwrap();
        assert_eq!(a.total, dec!(0.1));
        assert_eq!(a.assets[0].share.contribution, dec!(0.1));
        assert_eq!(a.assets[0].share.ret, Some(dec!(0.1)));
    }

    #[test]
    fn the_official_series_sets_each_day() {
        let (assets, income) = doc_case();
        // Uma cota gravada que difere (arredondamento de outra época): o
        // período fecha com ela, e a sobra vai pelo peso de ontem.
        let official = [
            QuotaPoint {
                date: D0,
                value: dec!(1),
            },
            QuotaPoint {
                date: D1,
                value: dec!(1.0251),
            },
            QuotaPoint {
                date: D2,
                value: dec!(1.0826),
            },
        ];
        let a = attribute(&assets, &income, &official, D0, D2).unwrap();
        assert_eq!(a.total.round_dp(20), dec!(0.0826));
        let sum: Decimal = a.assets.iter().map(|s| s.share.contribution).sum();
        assert_eq!(sum.round_dp(20), dec!(0.0826));
    }

    #[test]
    fn no_days_and_a_single_day() {
        assert!(attribute(&[], &HashMap::new(), &[], D1, D0).is_none());
        let (assets, income) = doc_case();
        let one = attribute(&assets, &income, &[], D0, D0).unwrap();
        assert_eq!(one.total, Decimal::ZERO);
        assert!(one.assets.is_empty());
        assert!(one.classes.is_empty());
    }

    #[test]
    fn rounding_keeps_the_sum() {
        // Os pisos somam 11,39: o centavo que falta vai para o maior resto (4,104).
        let values = [
            dec!(4.104),
            dec!(3.603),
            dec!(2.402),
            dec!(1.801),
            dec!(-0.510),
        ];
        let rounded = round_to_total(&values, dec!(11.40), 2);
        assert_eq!(rounded.iter().sum::<Decimal>(), dec!(11.40));
        assert_eq!(
            rounded,
            vec![dec!(4.11), dec!(3.60), dec!(2.40), dec!(1.80), dec!(-0.51)]
        );
        // Três terços de 1: um deles leva o centavo que falta.
        let third = Decimal::ONE / dec!(3);
        let rounded = round_to_total(&[third, third, third], Decimal::ONE, 2);
        assert_eq!(rounded, vec![dec!(0.34), dec!(0.33), dec!(0.33)]);
        assert!(round_to_total(&[], Decimal::ZERO, 2).is_empty());
        // A soma arredondada de quatro casas (11,3950 → 11,40), não a de 11,39496.
        let rounded = round_to_total(&[dec!(6.19748), dec!(5.19748)], dec!(11.40), 2);
        assert_eq!(rounded, vec![dec!(6.20), dec!(5.20)]);
    }

    /// Um ativo fictício: compra antes da janela, preços diários, compras e
    /// vendas no meio dela, às vezes acima ou abaixo do fechamento.
    fn arb_asset(id: u128, days: usize) -> impl Strategy<Value = AssetHistory> {
        (
            1u32..200,
            prop::collection::vec(1_000u32..20_000, days),
            prop::collection::vec((1usize..40, -40i32..60, 95u32..106), 0..5),
        )
            .prop_map(move |(held, cents, mut trades)| {
                // Em ordem de data: a venda nunca passa do que se tem no dia.
                trades.sort_by_key(|(day, _, _)| day % days);
                let start = date!(2025 - 01 - 01);
                let prices: Series = cents
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        (
                            start + Duration::days(i as i64),
                            Decimal::new(i64::from(*c), 2),
                        )
                    })
                    .collect();
                let mut entries = vec![entry(
                    Kind::Buy,
                    start,
                    1,
                    Decimal::from(held),
                    Some(prices[0].1),
                )];
                let mut quantity = i64::from(held);
                for (n, (day, change, premium)) in trades.iter().enumerate() {
                    let day = day % prices.len();
                    let (date, close) = prices[day];
                    let price = (close * Decimal::from(*premium) / dec!(100)).round_dp(2);
                    let change = i64::from(*change).max(-quantity);
                    if change == 0 {
                        continue;
                    }
                    quantity += change;
                    let kind = if change > 0 { Kind::Buy } else { Kind::Sell };
                    entries.push(entry(
                        kind,
                        date,
                        10 + n as i64,
                        Decimal::from(change.abs()),
                        Some(price),
                    ));
                }
                asset(id, entries, prices)
            })
    }

    fn arb_income(days: usize) -> impl Strategy<Value = Vec<(usize, u32)>> {
        prop::collection::vec((1usize..days, 1u32..5_000), 0..4)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(160))]

        /// A soma das contribuições fecha com a rentabilidade da carteira
        /// pelo método de cotas, em qualquer janela: aportes, vendas (até
        /// zerar), compra acima ou abaixo do fechamento e proventos. A
        /// tolerância é a das 28 casas do `Decimal` nas divisões do dia
        /// (1e-15 na fração, mil vezes menos que o centavo de um patrimônio
        /// de R$ 1 bilhão); arredondada a 2 casas de %, a soma é exata.
        #[test]
        fn contributions_add_up_to_the_portfolio(
            a in arb_asset(1, 40),
            b in arb_asset(2, 40),
            c in arb_asset(3, 40),
            paid in arb_income(40),
            cut in 0usize..30,
            span in 1usize..10,
        ) {
            let start = date!(2025 - 01 - 01);
            let from = start + Duration::days(cut as i64);
            let to = from + Duration::days(span as i64);
            let assets = vec![
                (AssetClass::BrStocks, a),
                (AssetClass::BrReits, b),
                (AssetClass::BrStocks, c),
            ];
            let mut income: HashMap<Uuid, Series> = HashMap::new();
            for (n, (day, cents)) in paid.iter().enumerate() {
                let id = Uuid::from_u128(1 + (n as u128 % 3));
                income.entry(id).or_default().push((start + Duration::days(*day as i64), Decimal::new(i64::from(*cents), 2)));
            }
            for series in income.values_mut() {
                series.sort();
                series.dedup_by_key(|(d, _)| *d);
            }
            // A série gravada é a refeita desde o primeiro lançamento, como a tarefa diária.
            let histories: Vec<AssetHistory> = assets.iter().map(|(_, h)| h.clone()).collect();
            let mut received: BTreeMap<Date, Decimal> = BTreeMap::new();
            for series in income.values() {
                for (d, v) in series {
                    *received.entry(*d).or_default() += *v;
                }
            }
            let received: Series = received.into_iter().collect();
            let whole = retro::rebuild(&histories, &received, None, start, to);
            let official = quotas(&whole);
            let portfolio = period_return(&official, from, to).unwrap().ret;
            let a = attribute(&assets, &income, &official, from, to).unwrap();
            let tolerance = dec!(0.000000000000001);
            prop_assert!((a.total - portfolio).abs() < tolerance, "{} != {}", a.total, portfolio);
            let by_asset: Decimal = a.assets.iter().map(|s| s.share.contribution).sum();
            let by_class: Decimal = a.classes.iter().map(|s| s.share.contribution).sum();
            prop_assert!((by_asset - portfolio).abs() < tolerance, "ativos {by_asset} != {portfolio}");
            prop_assert!((by_class - portfolio).abs() < tolerance, "classes {by_class} != {portfolio}");
            // Arredondado a 2 casas de %, a soma é a rentabilidade arredondada.
            let pct: Vec<Decimal> = a.assets.iter().map(|s| s.share.contribution * Decimal::ONE_HUNDRED).collect();
            let shown = (portfolio * Decimal::ONE_HUNDRED)
                .round_dp_with_strategy(4, RoundingStrategy::MidpointAwayFromZero)
                .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
            let rounded = round_to_total(&pct, shown, 2);
            prop_assert_eq!(rounded.iter().sum::<Decimal>(), shown);
            for (r, raw) in rounded.iter().zip(&pct) {
                prop_assert!((r - raw).abs() < dec!(0.01));
            }
            // O peso médio soma 100% quando algum dia foi medido.
            let weights: Decimal = a.classes.iter().map(|s| s.share.average_weight).sum();
            prop_assert!(weights.is_zero() || (weights - Decimal::ONE).abs() < dec!(0.000000000001));
            // A rentabilidade própria de cada classe é a do "Por classe".
            let classes = class_returns(&assets, &income, from, to);
            for share in &a.classes {
                if let (Some(own), Some(panel)) = (share.share.ret, classes.iter().find(|c| c.class == share.class)) {
                    prop_assert!((own - panel.ret).abs() < dec!(0.0001), "{:?}: {} != {}", share.class, own, panel.ret);
                }
            }
        }

        /// O arredondamento por maiores restos nunca muda a soma.
        #[test]
        fn rounding_to_total_keeps_the_sum(values in prop::collection::vec(-100_000i64..100_000, 0..30)) {
            let values: Vec<Decimal> = values.iter().map(|v| Decimal::new(*v, 4)).collect();
            let total = values.iter().sum::<Decimal>().round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
            let rounded = round_to_total(&values, total, 2);
            prop_assert_eq!(rounded.iter().sum::<Decimal>(), total);
            for (r, v) in rounded.iter().zip(&values) {
                prop_assert!((r - v).abs() < dec!(0.01));
            }
        }
    }
}
