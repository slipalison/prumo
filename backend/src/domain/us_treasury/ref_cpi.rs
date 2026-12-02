//! O CPI de referência diário dos TIPS pela regra do Tesouro americano, para
//! o dia que o Fiscal Data ainda não publicou. Regra pura; quem busca o CPI-U
//! no BLS e grava é `crate::us_treasury`.
//!
//! **31 CFR Part 356, Appendix B, I.B.3 ("Reference CPI")**: o Ref CPI do
//! primeiro dia de um mês é o CPI-U (all items, U.S. city average, **não
//! dessazonalizado**) do terceiro mês anterior; nos outros dias, a
//! interpolação linear até o do primeiro dia do mês seguinte:
//!
//! `Ref CPI(dia t do mês M) = CPI-U(M−3) + (t − 1) ÷ D × [CPI-U(M−2) − CPI-U(M−3)]`,
//! `D` = dias do mês `M`.
//!
//! "We truncate calculations with regard to the Ref CPI and the Index Ratio
//! for a specific date to six decimal places", e arredonda em cinco: o Ref
//! CPI sai com cinco casas, como o publicado.
//!
//! O valor oficial do Fiscal Data vence o calculado: o calculado só tapa o
//! começo de cada mês, entre a virada e a incorporação da tabela do mês pelo
//! Fiscal Data, e é trocado pelo oficial assim que ele chega.

use std::collections::BTreeMap;

use rust_decimal::{Decimal, RoundingStrategy};
use serde::Serialize;
use time::{Date, Month};

/// De onde veio o CPI de referência de um dia. O nome vai para o banco e
/// para o JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefCpiOrigin {
    /// Publicado pelo Tesouro (Fiscal Data, "TIPS and CPI Data").
    Official,
    /// Calculado pelo Prumo com a regra do Appendix B e o CPI-U do BLS.
    Computed,
}

impl RefCpiOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            RefCpiOrigin::Official => "official",
            RefCpiOrigin::Computed => "computed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [RefCpiOrigin::Official, RefCpiOrigin::Computed]
            .into_iter()
            .find(|o| o.as_str() == value)
    }
}

/// O primeiro dia do mês de `day` (a chave do CPI-U mensal).
pub fn month_of(day: Date) -> Date {
    day.replace_day(1).unwrap_or(day)
}

/// O primeiro dia do mês `months` meses antes (ou depois, com positivo) do
/// mês de `day`.
pub fn month_shift(day: Date, months: i32) -> Option<Date> {
    let index = day.year() * 12 + i32::from(u8::from(day.month())) - 1 + months;
    let month = Month::try_from(u8::try_from(index.rem_euclid(12) + 1).ok()?).ok()?;
    Date::from_calendar_date(index.div_euclid(12), month, 1).ok()
}

/// Os dois meses de CPI-U de que sai o Ref CPI de `day`: `M−3` e `M−2`.
pub fn cpi_months_for(day: Date) -> Option<(Date, Date)> {
    Some((month_shift(day, -3)?, month_shift(day, -2)?))
}

/// O Ref CPI de `day` pelos CPI-U de `M−3` e `M−2`, truncado em seis casas e
/// arredondado em cinco (Appendix B, I.B.3). `None` com CPI-U não positivo.
pub fn reference_cpi(day: Date, cpi_m3: Decimal, cpi_m2: Decimal) -> Option<Decimal> {
    if cpi_m3 <= Decimal::ZERO || cpi_m2 <= Decimal::ZERO {
        return None;
    }
    let days_in_month = Decimal::from(time::util::days_in_month(day.month(), day.year()));
    let elapsed = Decimal::from(day.day() - 1);
    let step = (cpi_m2 - cpi_m3)
        .checked_mul(elapsed)?
        .checked_div(days_in_month)?;
    let raw = cpi_m3.checked_add(step)?;
    Some(
        raw.trunc_with_scale(6)
            .round_dp_with_strategy(5, RoundingStrategy::MidpointAwayFromZero)
            .normalize(),
    )
}

/// O Ref CPI de `day` pelo CPI-U mensal guardado (a chave é o primeiro dia
/// do mês). `None` quando falta `M−3` ou `M−2` (o CPI-U de `M−2` ainda não
/// saiu): sem ele não há índice.
pub fn reference_cpi_from(day: Date, cpi_u: &BTreeMap<Date, Decimal>) -> Option<Decimal> {
    let (m3, m2) = cpi_months_for(day)?;
    reference_cpi(day, *cpi_u.get(&m3)?, *cpi_u.get(&m2)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    /// CPI-U NSA publicado pelo BLS (série CUUR0000SA0): agosto/2026 =
    /// 334,980 e setembro/2026 = 336,940. O Fiscal Data publicou o Ref CPI de
    /// 01/11/2026 = 334,98000 e de 30/11/2026 = 336,87467.
    #[test]
    fn the_formula_matches_the_published_reference_cpi() {
        let (aug, sep) = (dec!(334.980), dec!(336.940));
        assert_eq!(
            reference_cpi(date!(2026 - 11 - 01), aug, sep),
            Some(dec!(334.98))
        );
        // 334,980 + 29/30 × 1,960 = 336,874666… → 336,874666 → 336,87467.
        assert_eq!(
            reference_cpi(date!(2026 - 11 - 30), aug, sep),
            Some(dec!(336.87467))
        );
        let cpi_u = BTreeMap::from([(date!(2026 - 08 - 01), aug), (date!(2026 - 09 - 01), sep)]);
        assert_eq!(
            reference_cpi_from(date!(2026 - 11 - 30), &cpi_u),
            Some(dec!(336.87467))
        );
    }

    #[test]
    fn the_months_turn_over_the_year() {
        // Janeiro usa outubro e novembro do ano anterior; março, dezembro e
        // janeiro.
        assert_eq!(
            cpi_months_for(date!(2027 - 01 - 15)),
            Some((date!(2026 - 10 - 01), date!(2026 - 11 - 01)))
        );
        assert_eq!(
            cpi_months_for(date!(2027 - 03 - 01)),
            Some((date!(2026 - 12 - 01), date!(2027 - 01 - 01)))
        );
        assert_eq!(
            cpi_months_for(date!(2026 - 12 - 31)),
            Some((date!(2026 - 09 - 01), date!(2026 - 10 - 01)))
        );
        assert_eq!(month_of(date!(2026 - 12 - 02)), date!(2026 - 12 - 01));
    }

    #[test]
    fn february_and_long_months_divide_by_their_own_days() {
        // Valores fictícios: 300 e 302,8 (2,8 de diferença).
        let (m3, m2) = (dec!(300), dec!(302.8));
        // Fevereiro de 2027 (28 dias), dia 28: 300 + 27/28 × 2,8 = 302,7.
        assert_eq!(
            reference_cpi(date!(2027 - 02 - 28), m3, m2),
            Some(dec!(302.7))
        );
        // Fevereiro de 2028 (bissexto, 29 dias), dia 29: 300 + 28/29 × 2,8 =
        // 302,703448275… → 302,70345.
        assert_eq!(
            reference_cpi(date!(2028 - 02 - 29), m3, m2),
            Some(dec!(302.70345))
        );
        // Dezembro (31 dias), dia 31: 300 + 30/31 × 2,8 = 302,709677419… →
        // 302,709677 → 302,70968.
        assert_eq!(
            reference_cpi(date!(2026 - 12 - 31), m3, m2),
            Some(dec!(302.70968))
        );
        // Dia 16 de dezembro: 300 + 15/31 × 2,8 = 301,354838709… → 301,35484.
        assert_eq!(
            reference_cpi(date!(2026 - 12 - 16), m3, m2),
            Some(dec!(301.35484))
        );
    }

    #[test]
    fn truncation_comes_before_rounding() {
        // Dia 2 de um mês de 30 dias: passo = (M−2 − M−3) ÷ 30 (fictício).
        let m3 = dec!(300);
        // 0,000149999 ÷ 30 = 0,00000499996… → trunca em 300,000004 → 300,00000.
        // Arredondar em seis casas antes (300,000005) subiria para 300,00001.
        assert_eq!(
            reference_cpi(date!(2026 - 11 - 02), m3, m3 + dec!(0.000149999)),
            Some(dec!(300))
        );
        // 0,00015 ÷ 30 = 0,000005 → 300,000005 → meio para cima: 300,00001.
        assert_eq!(
            reference_cpi(date!(2026 - 11 - 02), m3, m3 + dec!(0.00015)),
            Some(dec!(300.00001))
        );
    }

    #[test]
    fn deflation_and_missing_months() {
        // CPI-U caindo (fictício): 301 → 300, dia 11 de um mês de 30 dias:
        // 301 − 10/30 = 300,666666… → 300,666666 → 300,66667.
        assert_eq!(
            reference_cpi(date!(2026 - 11 - 11), dec!(301), dec!(300)),
            Some(dec!(300.66667))
        );
        assert_eq!(
            reference_cpi(date!(2026 - 11 - 11), dec!(0), dec!(300)),
            None
        );
        // Sem o CPI-U de M−2 (outubro, para dezembro): sem índice.
        let only_september = BTreeMap::from([(date!(2026 - 09 - 01), dec!(336.94))]);
        assert_eq!(
            reference_cpi_from(date!(2026 - 12 - 01), &only_september),
            None
        );
    }

    #[test]
    fn origins_read_back() {
        for origin in [RefCpiOrigin::Official, RefCpiOrigin::Computed] {
            assert_eq!(RefCpiOrigin::parse(origin.as_str()), Some(origin));
        }
        assert_eq!(RefCpiOrigin::parse("x"), None);
    }
}
