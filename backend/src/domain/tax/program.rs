//! O que se digita no programa IRPF, ficha a ficha.
//!
//! A Receita não publica um formato para outro programa entregar bens e
//! rendimentos para importação (`docs/ir.md` § 9): o Prumo entrega os campos
//! na ordem do programa, para a pessoa digitar ou colar. Este módulo junta os
//! números de cada ficha a partir da apuração de sempre ([`assess`]):
//!
//! - **Bens e Direitos**: a situação em 31/12 do ano anterior **e** do ano,
//!   pelo custo de aquisição. O ativo vendido inteiro no ano entra com a
//!   situação do ano anterior e zero no ano (ele ainda vai na ficha); o
//!   comprado no ano, com zero no anterior.
//! - **Renda variável**, mês a mês, nos campos do demonstrativo (leiaute da
//!   DIRPF, registros 40 e 42): o resultado de cada grupo, o prejuízo até o mês
//!   anterior, a base, o prejuízo a compensar, a alíquota, o imposto devido e o
//!   IR retido na fonte de cada ficha.
//! - Os **DARFs** a pagar do mês (para o campo "Imposto pago" e a lista dos
//!   pagos).
//!
//! O IR retido em bolsa é um número só por mês na apuração; o programa o pede
//! por ficha (operações comuns e day trade de um lado, FII do outro). Pela
//! regra, a separação sai das próprias vendas: 0,005% das vendas comuns de
//! cada ficha, com o centavo do arredondamento no maior pedaço, para a soma
//! fechar com o retido do mês. O valor que a pessoa leu na nota é um total: só
//! dá para pôr numa ficha quando o mês tem vendas de um grupo só; senão a
//! ficha fica sem valor, e a tela pede o valor de cada ficha na nota.

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use serde::Serialize;
use time::{Date, Month};

use super::monthly::{assess, DarfAssessment, MonthReport, PoolAssessment, TaxInput};
use super::positions::{self, Holding};
use super::rules::{rules_for, IrpfCode, Pool, YearRules};
use super::{cents, Instrument, TaxError};

/// Uma posição em 31/12, pelo custo de aquisição.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Position {
    pub quantity: Decimal,
    pub total_cost: Decimal,
    pub average_price: Decimal,
}

impl From<&Holding> for Position {
    fn from(holding: &Holding) -> Self {
        Self {
            quantity: holding.quantity,
            total_cost: cents(holding.total_cost),
            average_price: holding.average_price(),
        }
    }
}

/// Um item da ficha Bens e Direitos, com as duas situações.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProgramAsset {
    pub symbol: String,
    pub instrument: Instrument,
    pub code: IrpfCode,
    pub code_source: &'static str,
    /// Situação em 31/12 do ano anterior; `None` sem posição.
    pub previous: Option<Position>,
    /// Situação em 31/12 do ano; `None` sem posição (vendido no ano).
    pub current: Option<Position>,
}

/// Os campos de resultado de um grupo de compensação no mês.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PoolSheet {
    /// Resultado líquido do mês (no grupo comum, sem o lucro isento das ações).
    pub result: Decimal,
    /// Resultado negativo até o mês anterior.
    pub loss_before: Decimal,
    pub base: Decimal,
    /// Prejuízo a compensar no fim do mês.
    pub loss_after: Decimal,
    pub rate: Decimal,
    /// Imposto devido.
    pub tax: Decimal,
}

impl From<&PoolAssessment> for PoolSheet {
    fn from(pool: &PoolAssessment) -> Self {
        Self {
            result: pool.result,
            loss_before: pool.loss_before,
            base: pool.base,
            loss_after: pool.loss_after,
            rate: pool.rate,
            tax: pool.tax,
        }
    }
}

/// De onde veio o IR retido do mês.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WithholdingOrigin {
    /// O que a regra manda a corretora reter (a pessoa não informou a nota).
    Rule,
    /// O total que a pessoa leu na nota.
    Informed,
}

/// O IR retido na fonte do mês, separado nos campos de cada ficha. `None`:
/// o total informado não dá para separar (vendas de mais de um grupo no mês).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WithholdingSheet {
    pub origin: WithholdingOrigin,
    /// O total informado da nota, quando há.
    pub informed: Option<Decimal>,
    /// 0,005% das vendas comuns de ações, ETF e BDR (Lei 11.033/2004).
    pub common: Option<Decimal>,
    /// 1% do day trade.
    pub day_trade: Option<Decimal>,
    /// 0,005% das vendas de FII.
    pub real_estate_fund: Option<Decimal>,
    /// 0,005% das vendas de Fiagro.
    pub agribusiness_fund: Option<Decimal>,
}

/// Um mês do demonstrativo de renda variável.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProgramMonth {
    pub month: u8,
    pub common: PoolSheet,
    pub day_trade: PoolSheet,
    pub real_estate_fund: PoolSheet,
    pub agribusiness_fund: PoolSheet,
    pub withholding: WithholdingSheet,
    /// Houve venda de ETF ou BDR (entram no grupo das ações).
    pub etf_or_bdr: bool,
    /// Houve day trade de FII ou Fiagro (o 1% retido entra no campo do day
    /// trade das ações, porque a ficha de FII não tem esse campo).
    pub fund_day_trade: bool,
    /// Os DARFs a pagar do mês (6015 e 4600), já com o acúmulo.
    pub darfs: Vec<DarfAssessment>,
}

impl ProgramMonth {
    /// Se o mês tem algo a digitar ou conferir no programa.
    pub fn has_entries(&self) -> bool {
        let pool_moves = [
            &self.common,
            &self.day_trade,
            &self.real_estate_fund,
            &self.agribusiness_fund,
        ]
        .iter()
        .any(|p| !p.result.is_zero() || !p.loss_before.is_zero() || !p.loss_after.is_zero());
        let w = &self.withholding;
        let withheld = w.informed.is_some()
            || [
                w.common,
                w.day_trade,
                w.real_estate_fund,
                w.agribusiness_fund,
            ]
            .iter()
            .any(|v| v.is_some_and(|v| !v.is_zero()));
        pool_moves || withheld || !self.darfs.is_empty()
    }
}

/// As fichas do ano.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProgramSheets {
    pub year: i32,
    pub assets: Vec<ProgramAsset>,
    /// Os 12 meses do ano.
    pub months: Vec<ProgramMonth>,
}

const STOCK_GROUP: [Instrument; 3] = [Instrument::Stock, Instrument::Etf, Instrument::Bdr];

/// As fichas do ano-calendário `year`, apurando desde `input.since_year`.
pub fn program_sheets(input: &TaxInput<'_>, year: i32) -> Result<ProgramSheets, TaxError> {
    let rules = rules_for(year)?;
    let assessment = assess(input, year)?;
    let previous_end = Date::from_calendar_date(year - 1, Month::December, 31)
        .map_err(|_| TaxError::NoRulesForYear(year))?;
    let previous = positions::replay(input.openings, input.operations, previous_end)?.holdings;

    let assets = assets_of(&rules, &previous, &assessment.holdings)?;
    let months = assessment
        .months
        .iter()
        .filter(|report| report.period.year == year)
        .map(|report| month_of(&rules, report))
        .collect();
    Ok(ProgramSheets {
        year,
        assets,
        months,
    })
}

/// Os ativos com posição em uma das duas datas, em ordem de ticker.
fn assets_of(
    rules: &YearRules,
    previous: &BTreeMap<String, Holding>,
    current: &BTreeMap<String, Holding>,
) -> Result<Vec<ProgramAsset>, TaxError> {
    let mut symbols: Vec<&String> = previous.keys().chain(current.keys()).collect();
    symbols.sort();
    symbols.dedup();
    let mut assets = Vec::new();
    for symbol in symbols {
        let before = previous.get(symbol);
        let after = current.get(symbol);
        let Some(instrument) = after.or(before).map(|h| h.instrument) else {
            continue;
        };
        let (code, code_source) = if instrument == Instrument::Crypto {
            (rules.crypto_asset_code(symbol), rules.crypto_codes.source)
        } else {
            let rule = rules.instrument(instrument)?;
            (rule.asset_code.value, rule.asset_code.source)
        };
        assets.push(ProgramAsset {
            symbol: symbol.clone(),
            instrument,
            code,
            code_source,
            previous: before.map(Position::from),
            current: after.map(Position::from),
        });
    }
    Ok(assets)
}

fn month_of(rules: &YearRules, report: &MonthReport) -> ProgramMonth {
    let pool = |wanted: Pool| {
        report
            .pools
            .iter()
            .find(|p| p.pool == wanted)
            .map_or_else(empty_pool, PoolSheet::from)
    };
    let sold = |set: &[Instrument], day_trade: bool| -> Decimal {
        report
            .sales
            .iter()
            .filter(|s| set.contains(&s.instrument))
            .map(|s| {
                if day_trade {
                    s.day_trade_sales
                } else {
                    s.common_sales
                }
            })
            .sum()
    };
    let common_sales = [
        sold(&STOCK_GROUP, false),
        sold(&[Instrument::RealEstateFund], false),
        sold(&[Instrument::AgribusinessFund], false),
    ];
    let funds = [Instrument::RealEstateFund, Instrument::AgribusinessFund];
    let withholding = withholding_of(rules, report, common_sales);
    ProgramMonth {
        month: report.period.month,
        common: pool(Pool::Common),
        day_trade: pool(Pool::DayTrade),
        real_estate_fund: pool(Pool::RealEstateFund),
        agribusiness_fund: pool(Pool::AgribusinessFund),
        withholding,
        etf_or_bdr: sold(&[Instrument::Etf, Instrument::Bdr], false) > Decimal::ZERO
            || sold(&[Instrument::Etf, Instrument::Bdr], true) > Decimal::ZERO,
        fund_day_trade: sold(&funds, true) > Decimal::ZERO,
        darfs: report.darfs.iter().filter(|d| d.payable).cloned().collect(),
    }
}

fn empty_pool() -> PoolSheet {
    PoolSheet {
        result: Decimal::ZERO,
        loss_before: Decimal::ZERO,
        base: Decimal::ZERO,
        loss_after: Decimal::ZERO,
        rate: Decimal::ZERO,
        tax: Decimal::ZERO,
    }
}

/// O IR retido do mês nos campos de cada ficha. `common_sales`: vendas comuns
/// de ações/ETF/BDR, de FII e de Fiagro, nessa ordem.
fn withholding_of(
    rules: &YearRules,
    report: &MonthReport,
    common_sales: [Decimal; 3],
) -> WithholdingSheet {
    let w = &report.withholding;
    if let Some(informed) = w.informed {
        // Os grupos que tiveram base de retenção no mês.
        let bases = [
            common_sales[0] > Decimal::ZERO,
            w.day_trade_gains > Decimal::ZERO,
            common_sales[1] > Decimal::ZERO,
            common_sales[2] > Decimal::ZERO,
        ];
        let only = (bases.iter().filter(|b| **b).count() == 1)
            .then(|| bases.iter().position(|b| *b))
            .flatten();
        let slot = |index: usize| {
            only.map(|chosen| {
                if chosen == index {
                    informed
                } else {
                    Decimal::ZERO
                }
            })
        };
        return WithholdingSheet {
            origin: WithholdingOrigin::Informed,
            informed: Some(informed),
            common: slot(0),
            day_trade: slot(1),
            real_estate_fund: slot(2),
            agribusiness_fund: slot(3),
        };
    }
    let [common, real_estate_fund, agribusiness_fund] = split_common(
        rules.withholding.common_rate.value,
        common_sales,
        w.common_rule,
    );
    WithholdingSheet {
        origin: WithholdingOrigin::Rule,
        informed: None,
        common: Some(common),
        day_trade: Some(w.day_trade_rule),
        real_estate_fund: Some(real_estate_fund),
        agribusiness_fund: Some(agribusiness_fund),
    }
}

/// Separa o 0,005% do mês (`total`, já com a dispensa de R$ 1,00 aplicada)
/// entre as vendas de cada ficha: a taxa sobre cada pedaço, em centavos, e a
/// diferença do arredondamento no maior pedaço, para a soma ser `total`.
fn split_common(rate: Decimal, sales: [Decimal; 3], total: Decimal) -> [Decimal; 3] {
    if total.is_zero() {
        return [Decimal::ZERO; 3];
    }
    let mut parts = sales.map(|value| cents(value * rate));
    let difference = total - parts.iter().copied().sum::<Decimal>();
    if !difference.is_zero() {
        let largest = (0..parts.len())
            .max_by(|a, b| parts[*a].cmp(&parts[*b]).then(b.cmp(a)))
            .unwrap_or(0);
        parts[largest] += difference;
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::tax::monthly::Carryforward;
    use crate::domain::tax::positions::tests::{buy, sell};
    use crate::domain::tax::positions::{OpeningPosition, Operation};
    use crate::domain::tax::YearMonth;
    use proptest::prelude::*;
    use rust_decimal_macros::dec;
    use time::macros::date;
    use Instrument::{AgribusinessFund, Crypto, Etf, RealEstateFund, Stock};

    fn input<'a>(
        openings: &'a [OpeningPosition],
        operations: &'a [Operation],
        informed: BTreeMap<YearMonth, Decimal>,
    ) -> TaxInput<'a> {
        TaxInput {
            openings,
            operations,
            since_year: 2025,
            carryforward: Carryforward::default(),
            informed_withholding: informed,
        }
    }

    fn month(sheets: &ProgramSheets, month: u8) -> &ProgramMonth {
        sheets.months.iter().find(|m| m.month == month).unwrap()
    }

    #[test]
    fn assets_carry_both_year_ends_including_the_sold_and_the_new() {
        // Carteira fictícia: AAAA3 vem de antes e fica; BBBB3 é vendida
        // inteira em 2026; CCCC11 é comprado em 2026.
        let openings = [OpeningPosition {
            symbol: "AAAA3".to_owned(),
            instrument: Stock,
            quantity: dec!(100),
            total_cost: dec!(1000),
        }];
        let operations = [
            buy(date!(2025 - 03 - 03), "BBBB3", Stock, dec!(10), dec!(20)),
            buy(
                date!(2025 - 04 - 01),
                "BTC",
                Crypto,
                dec!(0.01),
                dec!(300000),
            ),
            buy(date!(2026 - 02 - 02), "AAAA3", Stock, dec!(100), dec!(12)),
            sell(date!(2026 - 03 - 03), "BBBB3", Stock, dec!(10), dec!(25)),
            buy(
                date!(2026 - 05 - 05),
                "CCCC11",
                RealEstateFund,
                dec!(5),
                dec!(100),
            ),
        ];
        let sheets = program_sheets(&input(&openings, &operations, BTreeMap::new()), 2026).unwrap();
        let asset = |symbol: &str| sheets.assets.iter().find(|a| a.symbol == symbol).unwrap();
        let symbols: Vec<&str> = sheets.assets.iter().map(|a| a.symbol.as_str()).collect();
        assert_eq!(symbols, vec!["AAAA3", "BBBB3", "BTC", "CCCC11"]);

        let kept = asset("AAAA3");
        assert_eq!(kept.previous.as_ref().unwrap().total_cost, dec!(1000));
        assert_eq!(kept.current.as_ref().unwrap().total_cost, dec!(2200));
        assert_eq!(kept.current.as_ref().unwrap().average_price, dec!(11));
        assert_eq!((kept.code.group, kept.code.code), ("03", "01"));

        let sold = asset("BBBB3");
        assert_eq!(sold.previous.as_ref().unwrap().quantity, dec!(10));
        assert_eq!(sold.current, None);

        let new = asset("CCCC11");
        assert_eq!(new.previous, None);
        assert_eq!((new.code.group, new.code.code), ("07", "03"));
        assert_eq!(asset("BTC").code.code, "01");
    }

    #[test]
    fn pools_give_the_monthly_fields_and_january_brings_the_old_loss() {
        let operations = [
            buy(date!(2025 - 01 - 06), "EEEE11", Etf, dec!(100), dec!(100)),
            sell(date!(2025 - 12 - 03), "EEEE11", Etf, dec!(50), dec!(90)),
            sell(date!(2026 - 03 - 03), "EEEE11", Etf, dec!(50), dec!(130)),
        ];
        let sheets = program_sheets(&input(&[], &operations, BTreeMap::new()), 2026).unwrap();
        assert_eq!(sheets.months.len(), 12);
        // O prejuízo de dezembro de 2025 chega em janeiro como "resultado
        // negativo até o mês anterior".
        assert_eq!(month(&sheets, 1).common.loss_before, dec!(500));
        let march = month(&sheets, 3);
        assert_eq!(march.common.result, dec!(1500));
        assert_eq!(march.common.loss_before, dec!(500));
        assert_eq!(march.common.base, dec!(1000));
        assert_eq!(march.common.loss_after, dec!(0));
        assert_eq!(march.common.rate, dec!(0.15));
        assert_eq!(march.common.tax, dec!(150));
        assert!(march.etf_or_bdr);
        assert!(!march.fund_day_trade);
        assert!(march.has_entries());
        assert!(month(&sheets, 1).has_entries());
        assert!(!month(&sheets, 6).has_entries());
        assert_eq!(march.darfs.len(), 1);
        assert_eq!(march.darfs[0].code, "6015");
    }

    #[test]
    fn rule_withholding_is_split_by_the_sales_of_each_sheet() {
        // R$ 100.000 de ações e R$ 40.000 de FII vendidos no mês: 0,005% é
        // R$ 5,00 na ficha das ações e R$ 2,00 na de FII, somando os R$ 7,00
        // do mês.
        let operations = [
            buy(date!(2025 - 01 - 06), "AAAA3", Stock, dec!(1000), dec!(90)),
            buy(
                date!(2025 - 01 - 06),
                "FFFF11",
                RealEstateFund,
                dec!(400),
                dec!(90),
            ),
            sell(date!(2025 - 02 - 03), "AAAA3", Stock, dec!(1000), dec!(100)),
            sell(
                date!(2025 - 02 - 03),
                "FFFF11",
                RealEstateFund,
                dec!(400),
                dec!(100),
            ),
        ];
        let sheets = program_sheets(&input(&[], &operations, BTreeMap::new()), 2025).unwrap();
        let w = &month(&sheets, 2).withholding;
        assert_eq!(w.origin, WithholdingOrigin::Rule);
        assert_eq!(w.common, Some(dec!(5.00)));
        assert_eq!(w.real_estate_fund, Some(dec!(2.00)));
        assert_eq!(w.agribusiness_fund, Some(dec!(0)));
        assert_eq!(w.day_trade, Some(dec!(0)));
    }

    #[test]
    fn rounding_cent_goes_to_the_largest_piece() {
        // 10.100 + 10.100 a 0,005% dá 0,505 + 0,505, que viram 0,51 + 0,51; o
        // mês retém 1,01 (20.200 × 0,005%): o centavo a mais sai do maior.
        let parts = split_common(
            dec!(0.00005),
            [dec!(10100), dec!(10100), dec!(0)],
            dec!(1.01),
        );
        assert_eq!(parts, [dec!(0.50), dec!(0.51), dec!(0)]);
        assert_eq!(
            split_common(dec!(0.00005), [dec!(15000), dec!(0), dec!(0)], dec!(0)),
            [dec!(0); 3]
        );
    }

    #[test]
    fn informed_total_goes_to_a_sheet_only_with_one_group_sold() {
        let operations = [
            buy(date!(2025 - 01 - 06), "AAAA3", Stock, dec!(1000), dec!(90)),
            buy(
                date!(2025 - 01 - 06),
                "GGGG11",
                AgribusinessFund,
                dec!(100),
                dec!(10),
            ),
            sell(date!(2025 - 02 - 03), "AAAA3", Stock, dec!(500), dec!(100)),
            sell(date!(2025 - 03 - 03), "AAAA3", Stock, dec!(500), dec!(100)),
            sell(
                date!(2025 - 03 - 03),
                "GGGG11",
                AgribusinessFund,
                dec!(100),
                dec!(12),
            ),
        ];
        let informed = BTreeMap::from([
            (
                YearMonth {
                    year: 2025,
                    month: 2,
                },
                dec!(2.50),
            ),
            (
                YearMonth {
                    year: 2025,
                    month: 3,
                },
                dec!(2.56),
            ),
        ]);
        let sheets = program_sheets(&input(&[], &operations, informed), 2025).unwrap();
        let february = &month(&sheets, 2).withholding;
        assert_eq!(february.origin, WithholdingOrigin::Informed);
        assert_eq!(february.informed, Some(dec!(2.50)));
        assert_eq!(february.common, Some(dec!(2.50)));
        assert_eq!(february.real_estate_fund, Some(dec!(0)));
        // Março vendeu ações e Fiagro: o total da nota não se separa sozinho.
        let march = &month(&sheets, 3).withholding;
        assert_eq!(march.informed, Some(dec!(2.56)));
        assert_eq!(march.common, None);
        assert_eq!(march.agribusiness_fund, None);
        assert!(month(&sheets, 3).has_entries());
    }

    #[test]
    fn fund_day_trade_is_flagged() {
        let operations = [
            buy(
                date!(2025 - 05 - 05),
                "FFFF11",
                RealEstateFund,
                dec!(10),
                dec!(100),
            ),
            sell(
                date!(2025 - 05 - 05),
                "FFFF11",
                RealEstateFund,
                dec!(10),
                dec!(110),
            ),
        ];
        let sheets = program_sheets(&input(&[], &operations, BTreeMap::new()), 2025).unwrap();
        let may = month(&sheets, 5);
        assert!(may.fund_day_trade);
        assert_eq!(may.real_estate_fund.result, dec!(100));
        assert_eq!(may.withholding.day_trade, Some(dec!(1.00)));
    }

    #[test]
    fn missing_rules_are_an_error() {
        assert_eq!(
            program_sheets(&input(&[], &[], BTreeMap::new()), 2027),
            Err(TaxError::NoRulesForYear(2027))
        );
    }

    fn money() -> impl Strategy<Value = Decimal> {
        (0i64..50_000_000).prop_map(|cents| Decimal::new(cents, 2))
    }

    proptest! {
        #[test]
        fn split_always_sums_to_the_month_and_is_never_negative(
            stock in money(), fii in money(), agro in money()
        ) {
            let rate = dec!(0.00005);
            let total = cents((stock + fii + agro) * rate);
            let total = if total <= dec!(1) { Decimal::ZERO } else { total };
            let parts = split_common(rate, [stock, fii, agro], total);
            prop_assert_eq!(parts.iter().copied().sum::<Decimal>(), total);
            prop_assert!(parts.iter().all(|p| *p >= Decimal::ZERO));
            if fii.is_zero() && agro.is_zero() {
                prop_assert_eq!(parts[0], total);
            }
        }
    }
}
