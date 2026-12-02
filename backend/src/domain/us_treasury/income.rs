//! O cupom do Treasury como provento da Renda: o calendário do título vezes o
//! livro. Regra pura; quem lê o banco e grava é `crate::us_treasury`.
//!
//! - **Quem recebe.** O cupom vai para quem tem o título no fim do dia útil
//!   anterior ao pagamento (no sistema de registro do Fed não há "data ex"
//!   como na bolsa): a quantidade do livro na véspera do pagamento.
//! - **Quanto.** O cupom por US$ 100 de face (`Security::coupon_amount`); no
//!   TIPS, vezes o index ratio do dia do pagamento (o cupom é sobre o
//!   principal corrigido). Em reais pelo câmbio do dia do pagamento (o que já
//!   caiu) ou o de hoje (o que vai cair).
//! - **Retenção.** A regra da retenção por tipo de rendimento
//!   (`domain::income::withholding`, por `domain::income::amounts`): o juro de
//!   Treasury é `UsIncome::TreasuryInterest`, zero pela "portfolio interest
//!   exemption".

use rust_decimal::Decimal;
use time::Date;

use super::{Security, SecurityKind};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::entitlement::quantity_on;
use crate::domain::income::{amounts, IncomeAmounts, IncomeKind, Origin};
use crate::domain::ledger::{Entry, LedgerError};

/// O prefixo do `external_ref` do cupom gerado (`ust:<CUSIP>:<pagamento>`).
pub const REF_PREFIX: &str = "ust:";

/// A referência do cupom de um título numa data: a mesma a cada rodada, para a
/// rodada atualizar em vez de duplicar, e para o apagado não voltar.
pub fn external_ref(cusip: &str, pay_date: Date) -> String {
    format!("{REF_PREFIX}{cusip}:{pay_date}")
}

/// Um cupom que a posição recebeu ou vai receber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CouponIncome {
    pub pay_date: Date,
    /// Por lote de US$ 100 de face, em dólares (no TIPS, já corrigido).
    pub per_unit_usd: Decimal,
    /// Por lote, em reais.
    pub per_unit: Decimal,
    /// Lotes na véspera do pagamento.
    pub quantity: Decimal,
    pub amounts: IncomeAmounts,
    pub external_ref: String,
}

/// Os cupons do título com pagamento até `until` (inclusive), desde o
/// primeiro lançamento do livro, para quem tinha o título na véspera.
/// `index_ratio` dá o index ratio do dia (só o TIPS pergunta) e `fx` os reais
/// por dólar do dia; sem um deles, o cupom fica de fora (não vira zero).
pub fn coupon_incomes(
    security: &Security,
    entries: &[Entry],
    until: Date,
    index_ratio: impl Fn(Date) -> Option<Decimal>,
    fx: impl Fn(Date) -> Option<Decimal>,
) -> Result<Vec<CouponIncome>, LedgerError> {
    let Some(first) = entries.iter().map(|e| e.trade_date).min() else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for (pay_date, amount) in security.coupons_between(first, until) {
        let Some(record) = pay_date.previous_day() else {
            continue;
        };
        let quantity = quantity_on(entries, record)?;
        if quantity <= Decimal::ZERO {
            continue;
        }
        let ratio = match security.kind {
            SecurityKind::Tips => match index_ratio(pay_date) {
                Some(ratio) => ratio,
                None => continue,
            },
            _ => Decimal::ONE,
        };
        let Some(rate) = fx(pay_date) else {
            continue;
        };
        let per_unit_usd = (amount * ratio).round_dp(8);
        let per_unit = (per_unit_usd * rate).round_dp(8);
        let Ok(values) = amounts(
            Origin::of(AssetClass::IntlFixedIncome, Market::UsTreasury),
            IncomeKind::Interest,
            pay_date,
            per_unit,
            quantity,
            None,
        ) else {
            continue;
        };
        if values.gross <= Decimal::ZERO {
            continue;
        }
        found.push(CouponIncome {
            pay_date,
            per_unit_usd,
            per_unit,
            quantity: quantity.normalize(),
            amounts: values,
            external_ref: external_ref(&security.cusip, pay_date),
        });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ledger::Kind;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn note() -> Security {
        Security {
            cusip: "91282CJN2".into(),
            kind: SecurityKind::Note,
            coupon_rate: dec!(4.375),
            issue_date: date!(2023 - 11 - 30),
            dated_date: date!(2023 - 11 - 30),
            first_coupon: Some(date!(2024 - 05 - 31)),
            maturity: date!(2028 - 11 - 30),
            ref_cpi_base: None,
            term: "5-Year".into(),
        }
    }

    fn entry(kind: Kind, day: Date, seq: i64, quantity: Decimal) -> Entry {
        Entry {
            kind,
            trade_date: day,
            seq,
            quantity,
            unit_price: Some(dec!(99)),
            fees: Decimal::ZERO,
            fx_rate: dec!(5),
        }
    }

    #[test]
    fn coupons_follow_the_ledger_on_the_eve_of_payment_without_withholding() {
        // Carteira fictícia: 50 lotes (US$ 5.000 de face) comprados em 2026,
        // 20 vendidos na véspera do cupom de novembro.
        let entries = vec![
            entry(Kind::Buy, date!(2026 - 03 - 10), 1, dec!(50)),
            entry(Kind::Sell, date!(2026 - 11 - 29), 2, dec!(20)),
        ];
        let found = coupon_incomes(
            &note(),
            &entries,
            date!(2027 - 06 - 30),
            |_| None,
            |_| Some(dec!(5)),
        )
        .unwrap();
        let summary: Vec<(Date, Decimal, Decimal, Decimal)> = found
            .iter()
            .map(|c| {
                (
                    c.pay_date,
                    c.quantity,
                    c.amounts.gross,
                    c.amounts.withholding,
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                // 50 lotes × US$ 2,1875 × R$ 5 = R$ 546,88, sem retenção.
                (date!(2026 - 05 - 31), dec!(50), dec!(546.88), dec!(0)),
                (date!(2026 - 11 - 30), dec!(30), dec!(328.13), dec!(0)),
                (date!(2027 - 05 - 31), dec!(30), dec!(328.13), dec!(0)),
            ]
        );
        assert!(found.iter().all(|c| c.amounts.net == c.amounts.gross));
        assert_eq!(found[0].external_ref, "ust:91282CJN2:2026-05-31");
        assert_eq!(found[0].per_unit_usd, dec!(2.1875));
    }

    #[test]
    fn a_tips_coupon_is_paid_on_the_adjusted_principal() {
        let tips = Security {
            cusip: "91282CRE3".into(),
            kind: SecurityKind::Tips,
            coupon_rate: dec!(2.375),
            issue_date: date!(2026 - 07 - 31),
            dated_date: date!(2026 - 07 - 15),
            first_coupon: Some(date!(2027 - 01 - 15)),
            maturity: date!(2036 - 07 - 15),
            ref_cpi_base: Some(dec!(333.96974)),
            term: "10-Year".into(),
        };
        let entries = vec![entry(Kind::Buy, date!(2026 - 09 - 30), 1, dec!(10))];
        let found = coupon_incomes(
            &tips,
            &entries,
            date!(2027 - 01 - 31),
            |_| Some(dec!(1.01)),
            |_| Some(dec!(5)),
        )
        .unwrap();
        assert_eq!(found.len(), 1);
        // 1,1875 × 1,01 por lote.
        assert_eq!(found[0].per_unit_usd, dec!(1.199375));
        // Sem index ratio, o cupom do TIPS não sai (não vira zero).
        let missing = coupon_incomes(
            &tips,
            &entries,
            date!(2027 - 01 - 31),
            |_| None,
            |_| Some(dec!(5)),
        )
        .unwrap();
        assert!(missing.is_empty());
    }

    #[test]
    fn without_fx_or_ledger_nothing_is_generated() {
        let entries = vec![entry(Kind::Buy, date!(2026 - 03 - 10), 1, dec!(5))];
        assert!(
            coupon_incomes(&note(), &entries, date!(2026 - 12 - 31), |_| None, |_| None)
                .unwrap()
                .is_empty()
        );
        assert!(coupon_incomes(
            &note(),
            &[],
            date!(2026 - 12 - 31),
            |_| None,
            |_| Some(dec!(5))
        )
        .unwrap()
        .is_empty());
    }
}
