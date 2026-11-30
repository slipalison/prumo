//! O desconto de holding: o valor de mercado das participações de uma
//! holding em companhias listadas contra o valor de mercado da própria
//! holding. Regra pura; o porquê de cada escolha está em
//! `docs/fundamentos.md`, § "Desconto de holding".
//!
//! **Quantas ações a holding tem.** Do Formulário de Referência da investida
//! ("posição acionária"): as ações ON e PN que a holding declara direto e as
//! que vêm pelas intermediárias que a própria tabela abre (a parte da holding
//! no capital total da intermediária × as ações da intermediária,
//! [`look_through`]). A soma é conferida com o percentual que a holding
//! declara no Formulário de Referência dela ("participações em sociedades"):
//! mais de [`MAX_PERCENT_GAP`] de diferença, a participação fica fora da conta
//! com o motivo. Participação abaixo de 5% de cada classe não aparece na
//! posição acionária da CVM: sem a quantidade declarada, sem valor (o
//! percentual sozinho não diz a classe nem se a base tem as ações em
//! tesouraria).
//!
//! **O desconto** é `1 − valor da holding ÷ valor das participações listadas`:
//! positivo quando a holding vale menos que as participações, negativo quando
//! vale mais. Só sai com todas as participações listadas na conta.

use std::collections::HashMap;

use rust_decimal::Decimal;
use serde::Serialize;
use time::Date;

use super::RATIO_DP;

/// A maior diferença, em pontos percentuais, entre a participação contada
/// pela posição acionária e a que a holding declara. Medido no Formulário de
/// Referência de 2026: a Itaúsa no Itaú Unibanco fecha em 0,02 ponto (direto
/// mais a IUPAR); na Alpargatas, na Dexco e na Motiva, entre 0,05 e 0,47 ponto
/// (as datas das duas tabelas e a base com ou sem as ações em tesouraria).
pub const MAX_PERCENT_GAP: Decimal = Decimal::from_parts(5, 0, 0, false, 1);

/// Uma linha da posição acionária de uma companhia, como a CVM publica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareholderRow {
    /// `ID_Acionista`.
    pub id: String,
    /// `ID_Acionista_Relacionado`: de quem esta linha é acionista (vazio: da
    /// própria companhia).
    pub related_id: Option<String>,
    /// CPF ou CNPJ do acionista, só os dígitos.
    pub holder: String,
    pub name: String,
    pub common: Decimal,
    pub preferred: Decimal,
    /// `Percentual_Total_Acoes_Circulacao`, de 0 a 100.
    pub percent_total: Option<Decimal>,
    pub changed_on: Option<Date>,
}

/// As ações de uma holding numa investida, direto e pelas intermediárias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Position {
    pub common: Decimal,
    pub preferred: Decimal,
    /// Os nomes das intermediárias; vazio quando é tudo direto.
    pub via: Vec<String>,
    pub changed_on: Option<Date>,
}

/// As ações que `holder` (CNPJ, só dígitos) tem na companhia das `rows`:
/// as linhas dele que são acionistas da própria companhia, mais, para cada
/// linha dele dentro de uma intermediária que é acionista direta da
/// companhia, a parte dele no capital total dela vezes as ações dela. `None`
/// sem nenhuma linha dele. Linha repetida (o mesmo `ID_Acionista`) conta uma
/// vez.
pub fn look_through(rows: &[ShareholderRow], holder: &str) -> Option<Position> {
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let unique: Vec<&ShareholderRow> = rows.iter().filter(|r| seen.insert(r.id.as_str())).collect();
    let direct_of = |id: &str| {
        unique
            .iter()
            .copied()
            .find(|r| r.id == id && r.related_id.is_none())
    };
    let mut position = Position {
        common: Decimal::ZERO,
        preferred: Decimal::ZERO,
        via: Vec::new(),
        changed_on: None,
    };
    let mut found = false;
    let mut note = |position: &mut Position, day: Option<Date>| {
        found = true;
        position.changed_on = position.changed_on.max(day);
    };
    for row in unique.iter().filter(|r| r.holder == holder) {
        match &row.related_id {
            None => {
                position.common += row.common;
                position.preferred += row.preferred;
                note(&mut position, row.changed_on);
            }
            Some(parent) => {
                let (Some(middle), Some(percent)) = (direct_of(parent), row.percent_total) else {
                    continue;
                };
                if middle.holder == holder {
                    continue;
                }
                let share = percent / Decimal::ONE_HUNDRED;
                position.common += (middle.common * share).round_dp(0);
                position.preferred += (middle.preferred * share).round_dp(0);
                position.via.push(middle.name.clone());
                note(&mut position, row.changed_on.max(middle.changed_on));
            }
        }
    }
    found.then_some(position)
}

/// Um código de negociação da companhia (Formulário Cadastral).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticker {
    pub code: String,
    pub kind: ShareKind,
    /// PNA, PNB...; vazio na ON, na unit e na PN de classe única.
    pub preferred_class: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareKind {
    Common,
    Preferred,
    Unit,
}

impl ShareKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ShareKind::Common => "common",
            ShareKind::Preferred => "preferred",
            ShareKind::Unit => "unit",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [ShareKind::Common, ShareKind::Preferred, ShareKind::Unit]
            .into_iter()
            .find(|k| k.as_str() == value)
    }
}

/// O capital emitido de uma companhia, por classe, em ações.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareCapital {
    pub common: Decimal,
    pub preferred: Decimal,
}

impl ShareCapital {
    pub fn total(self) -> Decimal {
        self.common + self.preferred
    }
}

/// Por que uma participação fica fora da conta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StakeIssue {
    /// A investida não tem ação negociada em bolsa (Formulário Cadastral).
    NotListed,
    /// A posição acionária da investida não traz a holding (participação
    /// abaixo de 5% de cada classe, ou formulário sem a tabela).
    QuantityNotDeclared,
    /// A soma da posição acionária não fecha com o percentual declarado pela
    /// holding (mais de [`MAX_PERCENT_GAP`]).
    PositionMismatch,
    /// Sem o capital da investida ou sem o percentual declarado: não há como
    /// conferir a quantidade.
    PositionUnverified,
    /// A holding tem ações de uma classe sem código de negociação único (só
    /// em unit, ou PN de mais de uma classe).
    ClassNotTraded,
    /// Sem cotação de um dos códigos.
    NoQuote,
}

/// Uma participação, como a holding declara, com o que se achou para ela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StakeInput {
    pub investee_cnpj: String,
    pub name: String,
    /// O percentual que a holding declara (0 a 100).
    pub declared_percent: Option<Decimal>,
    pub tickers: Vec<Ticker>,
    pub position: Option<Position>,
    pub capital: Option<ShareCapital>,
}

/// Uma participação que entrou na conta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountedStake {
    pub investee_cnpj: String,
    pub name: String,
    pub declared_percent: Option<Decimal>,
    /// A participação pela posição acionária, de 0 a 100.
    pub counted_percent: Decimal,
    pub common: Decimal,
    pub preferred: Decimal,
    pub common_ticker: Option<String>,
    pub preferred_ticker: Option<String>,
    pub common_price: Option<Decimal>,
    pub preferred_price: Option<Decimal>,
    pub value: Decimal,
    /// A parte desta participação no valor das participações contadas (0 a 1).
    pub weight: Decimal,
    pub via: Vec<String>,
    pub changed_on: Option<Date>,
}

/// Uma participação que ficou fora, com o motivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideStake {
    pub investee_cnpj: String,
    pub name: String,
    pub declared_percent: Option<Decimal>,
    pub issue: StakeIssue,
}

/// Por que o desconto não sai.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscountGap {
    /// Nenhuma participação em companhia listada.
    NoListedStakes,
    /// Alguma participação listada ficou fora da conta: a soma seria menor que
    /// a verdadeira.
    IncompleteStakes,
    /// Sem o valor de mercado da holding (capital por classe, código ou
    /// cotação).
    NoHoldingValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoldingDiscount {
    /// O valor de mercado da holding (ações de cada classe × cotação).
    pub holding_value: Option<Decimal>,
    /// A soma das participações contadas.
    pub stakes_value: Option<Decimal>,
    /// `1 − holding ÷ participações`, em fração; `None` com o motivo.
    pub discount: Option<Decimal>,
    pub gap: Option<DiscountGap>,
    pub counted: Vec<CountedStake>,
    pub outside: Vec<OutsideStake>,
}

/// O único código de uma classe: ON, ou a PN de classe única.
fn single(tickers: &[Ticker], kind: ShareKind) -> Option<&Ticker> {
    let mut of_kind = tickers.iter().filter(|t| t.kind == kind);
    let first = of_kind.next()?;
    of_kind.next().is_none().then_some(first)
}

/// O valor de `common` e `preferred` ações pelos códigos e cotações; o motivo
/// quando falta código ou cotação de uma classe que tem ações.
type Valued = (
    Decimal,
    Option<(String, Decimal)>,
    Option<(String, Decimal)>,
);

fn value_of(
    common: Decimal,
    preferred: Decimal,
    tickers: &[Ticker],
    prices: &HashMap<String, Decimal>,
) -> Result<Valued, StakeIssue> {
    let class =
        |amount: Decimal, kind: ShareKind| -> Result<Option<(String, Decimal)>, StakeIssue> {
            if amount.is_zero() {
                return Ok(None);
            }
            let ticker = single(tickers, kind).ok_or(StakeIssue::ClassNotTraded)?;
            let price = prices
                .get(&ticker.code)
                .copied()
                .filter(|p| *p > Decimal::ZERO)
                .ok_or(StakeIssue::NoQuote)?;
            Ok(Some((ticker.code.clone(), price)))
        };
    let on = class(common, ShareKind::Common)?;
    let pn = class(preferred, ShareKind::Preferred)?;
    let value = on.as_ref().map_or(Decimal::ZERO, |(_, p)| common * p)
        + pn.as_ref().map_or(Decimal::ZERO, |(_, p)| preferred * p);
    Ok((value, on, pn))
}

/// O desconto de uma holding: o valor de mercado dela (`capital` por classe ×
/// cotação dos `tickers`) contra a soma das participações listadas
/// contadas. `prices` é a cotação de cada código.
pub fn holding_discount(
    capital: Option<ShareCapital>,
    tickers: &[Ticker],
    stakes: &[StakeInput],
    prices: &HashMap<String, Decimal>,
) -> HoldingDiscount {
    let mut counted: Vec<CountedStake> = Vec::new();
    let mut outside: Vec<OutsideStake> = Vec::new();
    let mut listed = 0usize;
    for stake in stakes {
        let out = |issue: StakeIssue| OutsideStake {
            investee_cnpj: stake.investee_cnpj.clone(),
            name: stake.name.clone(),
            declared_percent: stake.declared_percent,
            issue,
        };
        if stake.tickers.is_empty() {
            outside.push(out(StakeIssue::NotListed));
            continue;
        }
        listed += 1;
        let Some(position) = &stake.position else {
            outside.push(out(StakeIssue::QuantityNotDeclared));
            continue;
        };
        let (Some(capital), Some(declared)) = (stake.capital, stake.declared_percent) else {
            outside.push(out(StakeIssue::PositionUnverified));
            continue;
        };
        if capital.total() <= Decimal::ZERO {
            outside.push(out(StakeIssue::PositionUnverified));
            continue;
        }
        let percent =
            (position.common + position.preferred) / capital.total() * Decimal::ONE_HUNDRED;
        if (percent - declared).abs() > MAX_PERCENT_GAP {
            outside.push(out(StakeIssue::PositionMismatch));
            continue;
        }
        match value_of(position.common, position.preferred, &stake.tickers, prices) {
            Err(issue) => outside.push(out(issue)),
            Ok((value, on, pn)) => counted.push(CountedStake {
                investee_cnpj: stake.investee_cnpj.clone(),
                name: stake.name.clone(),
                declared_percent: stake.declared_percent,
                counted_percent: percent.round_dp(4).normalize(),
                common: position.common,
                preferred: position.preferred,
                common_price: on.as_ref().map(|(_, p)| *p),
                common_ticker: on.map(|(t, _)| t),
                preferred_price: pn.as_ref().map(|(_, p)| *p),
                preferred_ticker: pn.map(|(t, _)| t),
                value: value.round_dp(2).normalize(),
                weight: Decimal::ZERO,
                via: position.via.clone(),
                changed_on: position.changed_on,
            }),
        }
    }
    let total: Decimal = counted.iter().map(|c| c.value).sum();
    for stake in &mut counted {
        if total > Decimal::ZERO {
            stake.weight = (stake.value / total).round_dp(RATIO_DP).normalize();
        }
    }
    counted.sort_by_key(|c| std::cmp::Reverse(c.value));
    let holding_value = capital.and_then(|c| {
        value_of(c.common, c.preferred, tickers, prices)
            .ok()
            .map(|(v, _, _)| v.round_dp(2).normalize())
            .filter(|v| *v > Decimal::ZERO)
    });
    let stakes_value = (!counted.is_empty()).then_some(total);
    let gap = if listed == 0 {
        Some(DiscountGap::NoListedStakes)
    } else if counted.len() < listed {
        Some(DiscountGap::IncompleteStakes)
    } else if holding_value.is_none() {
        Some(DiscountGap::NoHoldingValue)
    } else {
        None
    };
    let discount = match (gap, holding_value, stakes_value) {
        (None, Some(holding), Some(stakes)) if stakes > Decimal::ZERO => Some(
            (Decimal::ONE - holding / stakes)
                .round_dp(RATIO_DP)
                .normalize(),
        ),
        _ => None,
    };
    HoldingDiscount {
        holding_value,
        stakes_value,
        discount,
        gap: if discount.is_none() && gap.is_none() {
            Some(DiscountGap::NoHoldingValue)
        } else {
            gap
        },
        counted,
        outside,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn row(
        id: &str,
        related: Option<&str>,
        holder: &str,
        name: &str,
        on: i64,
        pn: i64,
        pct: &str,
    ) -> ShareholderRow {
        ShareholderRow {
            id: id.into(),
            related_id: related.map(Into::into),
            holder: holder.into(),
            name: name.into(),
            common: Decimal::from(on),
            preferred: Decimal::from(pn),
            percent_total: pct.parse().ok(),
            changed_on: Some(date!(2026 - 05 - 19)),
        }
    }

    const HOLDING: &str = "11111111000111";
    const MIDDLE: &str = "22222222000122";

    /// Uma investida fictícia em que a holding tem 1.000 ON direto e 60% de
    /// uma intermediária que tem 2.000 ON; a intermediária tem acionista de
    /// fora (40%), e a linha direta da holding aparece duas vezes.
    fn rows() -> Vec<ShareholderRow> {
        vec![
            row("1", None, HOLDING, "HOLDING FICTICIA SA", 1000, 10, "10"),
            row("1", None, HOLDING, "HOLDING FICTICIA SA", 1000, 10, "10"),
            row(
                "2",
                None,
                MIDDLE,
                "INTERMEDIARIA FICTICIA SA",
                2000,
                0,
                "20",
            ),
            row(
                "3",
                Some("2"),
                HOLDING,
                "HOLDING FICTICIA SA",
                300,
                300,
                "60",
            ),
            row(
                "4",
                Some("2"),
                "33333333000133",
                "OUTRO SOCIO",
                200,
                200,
                "40",
            ),
            row("5", None, "44444444000144", "FUNDO FICTICIO", 500, 0, "5"),
        ]
    }

    #[test]
    fn direct_plus_the_share_of_the_intermediary() {
        let p = look_through(&rows(), HOLDING).unwrap();
        assert_eq!(p.common, dec!(2200));
        assert_eq!(p.preferred, dec!(10));
        assert_eq!(p.via, vec!["INTERMEDIARIA FICTICIA SA".to_owned()]);
        assert_eq!(p.changed_on, Some(date!(2026 - 05 - 19)));
        assert!(look_through(&rows(), "99999999000199").is_none());
        // Só a intermediária: a holding não aparece direto.
        let only_middle: Vec<ShareholderRow> = rows().into_iter().filter(|r| r.id != "1").collect();
        let p = look_through(&only_middle, HOLDING).unwrap();
        assert_eq!(p.common, dec!(1200));
    }

    fn tickers(list: &[(&str, ShareKind)]) -> Vec<Ticker> {
        list.iter()
            .map(|(code, kind)| Ticker {
                code: (*code).into(),
                kind: *kind,
                preferred_class: String::new(),
            })
            .collect()
    }

    fn prices(list: &[(&str, Decimal)]) -> HashMap<String, Decimal> {
        list.iter().map(|(t, p)| ((*t).to_owned(), *p)).collect()
    }

    fn stake(
        name: &str,
        declared: &str,
        position: Option<(i64, i64)>,
        total: i64,
        list: &[(&str, ShareKind)],
    ) -> StakeInput {
        StakeInput {
            investee_cnpj: format!("{:0>14}", name.len()),
            name: name.into(),
            declared_percent: declared.parse().ok(),
            tickers: tickers(list),
            position: position.map(|(on, pn)| Position {
                common: Decimal::from(on),
                preferred: Decimal::from(pn),
                via: Vec::new(),
                changed_on: None,
            }),
            capital: Some(ShareCapital {
                common: Decimal::from(total),
                preferred: Decimal::ZERO,
            }),
        }
    }

    fn holding_tickers() -> Vec<Ticker> {
        tickers(&[
            ("HOLD3", ShareKind::Common),
            ("HOLD4", ShareKind::Preferred),
        ])
    }

    fn holding_capital() -> Option<ShareCapital> {
        Some(ShareCapital {
            common: dec!(100),
            preferred: dec!(200),
        })
    }

    #[test]
    fn the_discount_of_a_holding() {
        let stakes = vec![
            stake(
                "BANCO",
                "40",
                Some((300, 100)),
                1000,
                &[
                    ("BANC3", ShareKind::Common),
                    ("BANC4", ShareKind::Preferred),
                ],
            ),
            stake(
                "INDUSTRIA",
                "10.2",
                Some((100, 0)),
                1000,
                &[("INDU3", ShareKind::Common)],
            ),
            stake("PRIVADA", "50", None, 0, &[]),
        ];
        let p = prices(&[
            ("BANC3", dec!(10)),
            ("BANC4", dec!(12)),
            ("INDU3", dec!(6)),
            ("HOLD3", dec!(10)),
            ("HOLD4", dec!(11)),
        ]);
        let d = holding_discount(holding_capital(), &holding_tickers(), &stakes, &p);
        // 300 × 10 + 100 × 12 = 4200; 100 × 6 = 600.
        assert_eq!(d.stakes_value, Some(dec!(4800)));
        // 100 × 10 + 200 × 11.
        assert_eq!(d.holding_value, Some(dec!(3200)));
        // 1 − 3200 ÷ 4800.
        assert_eq!(d.discount, Some(dec!(0.333333)));
        assert_eq!(d.gap, None);
        assert_eq!(d.counted[0].name, "BANCO");
        assert_eq!(d.counted[0].weight, dec!(0.875));
        assert_eq!(d.counted[1].counted_percent, dec!(10));
        assert_eq!(d.outside.len(), 1);
        assert_eq!(d.outside[0].issue, StakeIssue::NotListed);
    }

    #[test]
    fn a_holding_worth_more_than_its_stakes_has_a_negative_discount() {
        let stakes = vec![stake(
            "INDUSTRIA",
            "10",
            Some((100, 0)),
            1000,
            &[("INDU3", ShareKind::Common)],
        )];
        let p = prices(&[("INDU3", dec!(6)), ("HOLD3", dec!(3)), ("HOLD4", dec!(3))]);
        let d = holding_discount(holding_capital(), &holding_tickers(), &stakes, &p);
        assert_eq!(d.discount, Some(dec!(-0.5)));
    }

    #[test]
    fn each_reason_to_stay_out() {
        let p = prices(&[("INDU3", dec!(6)), ("HOLD3", dec!(10)), ("HOLD4", dec!(11))]);
        let cases = [
            (
                stake("A", "3.6", None, 1000, &[("INDU3", ShareKind::Common)]),
                StakeIssue::QuantityNotDeclared,
            ),
            (
                stake(
                    "B",
                    "20",
                    Some((100, 0)),
                    1000,
                    &[("INDU3", ShareKind::Common)],
                ),
                StakeIssue::PositionMismatch,
            ),
            (
                stake(
                    "C",
                    "",
                    Some((100, 0)),
                    1000,
                    &[("INDU3", ShareKind::Common)],
                ),
                StakeIssue::PositionUnverified,
            ),
            (
                stake(
                    "D",
                    "10",
                    Some((0, 100)),
                    1000,
                    &[("INDU3", ShareKind::Common), ("INDU11", ShareKind::Unit)],
                ),
                StakeIssue::ClassNotTraded,
            ),
            (
                stake(
                    "E",
                    "10",
                    Some((100, 0)),
                    1000,
                    &[("SEMP3", ShareKind::Common)],
                ),
                StakeIssue::NoQuote,
            ),
        ];
        for (input, issue) in cases {
            let d = holding_discount(
                holding_capital(),
                &holding_tickers(),
                std::slice::from_ref(&input),
                &p,
            );
            assert_eq!(d.outside[0].issue, issue, "{}", input.name);
            assert_eq!(d.gap, Some(DiscountGap::IncompleteStakes));
            assert_eq!(d.discount, None);
        }
        // Duas classes PN: o código não é único.
        let two_pn = stake(
            "F",
            "10",
            Some((0, 100)),
            1000,
            &[
                ("XPTO5", ShareKind::Preferred),
                ("XPTO6", ShareKind::Preferred),
            ],
        );
        let d = holding_discount(holding_capital(), &holding_tickers(), &[two_pn], &p);
        assert_eq!(d.outside[0].issue, StakeIssue::ClassNotTraded);
    }

    #[test]
    fn without_listed_stakes_or_holding_value_there_is_no_discount() {
        let p = prices(&[("INDU3", dec!(6))]);
        let private = vec![stake("PRIVADA", "50", None, 0, &[])];
        let d = holding_discount(holding_capital(), &holding_tickers(), &private, &p);
        assert_eq!(d.gap, Some(DiscountGap::NoListedStakes));
        let listed = vec![stake(
            "INDUSTRIA",
            "10",
            Some((100, 0)),
            1000,
            &[("INDU3", ShareKind::Common)],
        )];
        // Sem cotação da holding.
        let d = holding_discount(holding_capital(), &holding_tickers(), &listed, &p);
        assert_eq!(d.gap, Some(DiscountGap::NoHoldingValue));
        assert_eq!(d.stakes_value, Some(dec!(600)));
        let d = holding_discount(None, &holding_tickers(), &listed, &p);
        assert_eq!(d.gap, Some(DiscountGap::NoHoldingValue));
        assert!(holding_discount(None, &[], &[], &p).counted.is_empty());
    }

    #[test]
    fn share_kind_codes_round_trip() {
        for kind in [ShareKind::Common, ShareKind::Preferred, ShareKind::Unit] {
            assert_eq!(ShareKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(ShareKind::parse("outro"), None);
    }

    proptest! {
        #[test]
        fn the_weights_add_up_to_one(values in proptest::collection::vec(1i64..1_000_000, 1..6)) {
            let mut stakes = Vec::new();
            let mut p = prices(&[("HOLD3", dec!(1)), ("HOLD4", dec!(1))]);
            for (i, v) in values.iter().enumerate() {
                let code = format!("INV{i}3");
                p.insert(code.clone(), Decimal::from(*v));
                stakes.push(StakeInput {
                    investee_cnpj: format!("{i:0>14}"),
                    name: format!("INVESTIDA {i}"),
                    declared_percent: Some(dec!(10)),
                    tickers: vec![Ticker { code, kind: ShareKind::Common, preferred_class: String::new() }],
                    position: Some(Position { common: dec!(10), preferred: Decimal::ZERO, via: Vec::new(), changed_on: None }),
                    capital: Some(ShareCapital { common: dec!(100), preferred: Decimal::ZERO }),
                });
            }
            let d = holding_discount(holding_capital(), &holding_tickers(), &stakes, &p);
            let sum: Decimal = d.counted.iter().map(|c| c.weight).sum();
            prop_assert!((sum - Decimal::ONE).abs() < dec!(0.00001));
            prop_assert!(d.discount.is_some());
        }
    }
}
