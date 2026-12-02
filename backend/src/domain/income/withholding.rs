//! O imposto retido **lá fora** sobre o provento, por tipo de rendimento.
//!
//! Hoje só os EUA (o único mercado estrangeiro do Prumo). O Brasil não tem
//! tratado contra a bitributação com os EUA, então vale a regra geral do
//! não residente (Internal Revenue Code, §§ 871 e 1441; IRS, Publication 515,
//! "Withholding of Tax on Nonresident Aliens and Foreign Entities", edição
//! de 2026, consultada em 02/12/2026):
//!
//! - **Dividendo de ação** de empresa americana: 30% do bruto (Pub. 515,
//!   "Dividends paid by U.S. corporations—general (income code 6)": a
//!   retenção é sobre a distribuição inteira).
//! - **Distribuição de REIT**: 30% também. A parte que o REIT chama de ganho
//!   de capital, para quem tem até 10% de um REIT negociado em bolsa nos EUA,
//!   é tratada como dividendo (Pub. 515, "Qualified investment entities
//!   (QIEs)", IRC § 897(h)); e a devolução de capital entra na retenção
//!   quando o pagador não separa (Pub. 515, "apply chapter 3 withholding on
//!   the full amount of the distribution"). O Prumo não tem a separação do
//!   REIT (o Yahoo e o lançamento dão um valor só): fica nos 30%, e a pessoa
//!   digita o que o extrato mostrar.
//! - **Juro de título do Tesouro americano** (Treasury): isento pela
//!   "portfolio interest exemption" (IRC § 871(h); Pub. 515, "Portfolio
//!   interest exempt from chapter 3 withholding": título registrado emitido
//!   depois de 18/07/1984; o T-Bill de até 183 dias também, em "Short-term
//!   obligations"). A classe Renda Fixa Internacional fica sem retenção.
//! - **Ganho de capital** na venda: não é renda FDAP e não tem retenção
//!   (Pub. 515, "Gains"). Não passa por aqui: não é provento.
//!
//! O ETF domiciliado fora dos EUA (Irlanda, por exemplo) não tem retenção
//! americana na distribuição, mas o Prumo não sabe o domicílio do fundo: um
//! ativo cotado nos EUA conta como americano. O ETF de renda fixa americano
//! distribui dividendo (30%), salvo a parte que o fundo declara como
//! "interest-related dividend" (Pub. 515, "Interest-related dividends and
//! short-term capital gain dividends received from mutual funds"): na
//! dúvida, vale o que o extrato da corretora mostrar.

use rust_decimal::Decimal;

use super::IncomeKind;
use crate::domain::asset_class::{AssetClass, Market};

/// IR retido na fonte nos EUA sobre o dividendo pago a residente no Brasil:
/// 30%, porque não há tratado contra a bitributação entre os dois países
/// (Internal Revenue Code, §§ 871(a) e 1441; Pub. 515). Vale para ação e
/// REIT cotados lá. O BDR não: o valor que a B3 e o Yahoo dão para ele já é
/// o repassado pela depositária, depois do imposto lá fora.
pub const US_DIVIDEND_WITHHOLDING_RATE: Decimal = Decimal::from_parts(30, 0, 0, false, 2);

/// Juro de Treasury pago a não residente: isento ("portfolio interest
/// exemption", IRC § 871(h); Pub. 515).
pub const US_PORTFOLIO_INTEREST_RATE: Decimal = Decimal::ZERO;

/// Onde o provento nasce, para saber quem retém o quê.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Ativo da B3 (ação, FII, ETF, BDR) ou do Tesouro Direto: só o IR do
    /// JCP, pelo rótulo.
    Brazil,
    /// Cotado nos EUA, com a classe dele (ação, REIT, renda fixa).
    Us(AssetClass),
    /// Cripto ou renda fixa por valor: o Prumo não modela retenção.
    Elsewhere,
}

impl Origin {
    /// A origem de um ativo pela classe e pelo mercado dele.
    pub fn of(class: AssetClass, market: Market) -> Self {
        match market {
            Market::B3 | Market::Treasury => Origin::Brazil,
            // O Treasury americano (Renda Fixa Internacional): juro isento.
            Market::Us | Market::UsTreasury => Origin::Us(class),
            Market::Crypto | Market::Manual => Origin::Elsewhere,
        }
    }
}

/// O tipo de rendimento americano, como a retenção lá o vê.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UsIncome {
    /// Dividendo de ação de empresa americana.
    StockDividend,
    /// Distribuição de REIT.
    ReitDistribution,
    /// Juro de título do Tesouro americano (ou distribuição de renda fixa).
    TreasuryInterest,
}

impl UsIncome {
    /// A alíquota retida nos EUA.
    pub fn withholding_rate(self) -> Decimal {
        match self {
            UsIncome::StockDividend | UsIncome::ReitDistribution => US_DIVIDEND_WITHHOLDING_RATE,
            UsIncome::TreasuryInterest => US_PORTFOLIO_INTEREST_RATE,
        }
    }
}

/// O tipo de rendimento americano de um provento; `None` fora dos EUA e na
/// amortização ou "outro" de ação e REIT (devolução de capital: sem
/// retenção modelada).
pub fn us_income(origin: Origin, kind: IncomeKind) -> Option<UsIncome> {
    let Origin::Us(class) = origin else {
        return None;
    };
    match (class, kind) {
        (AssetClass::IntlFixedIncome, _) => Some(UsIncome::TreasuryInterest),
        (_, IncomeKind::Amortization | IncomeKind::Other | IncomeKind::Jcp) => None,
        (AssetClass::UsReits, _) => Some(UsIncome::ReitDistribution),
        // Ação internacional; as classes da B3, a cripto e a renda fixa do
        // Brasil nunca são cotadas nos EUA (`AssetClass::native_market`), e
        // um ativo delas com mercado americano seria ação.
        (
            AssetClass::IntlStocks
            | AssetClass::BrStocks
            | AssetClass::BrReits
            | AssetClass::Crypto
            | AssetClass::FixedIncome,
            _,
        ) => Some(UsIncome::StockDividend),
    }
}

/// O imposto retido lá fora sobre um provento do tipo `kind`.
pub fn foreign_rate(origin: Origin, kind: IncomeKind) -> Decimal {
    us_income(origin, kind).map_or(Decimal::ZERO, UsIncome::withholding_rate)
}

/// O imposto retido lá fora sobre o dividendo do histórico do Yahoo (que só
/// traz dividendos): 30% na ação e no REIT dos EUA, nada no Treasury e fora
/// dos EUA (o IR brasileiro do JCP vem do rótulo da B3).
pub fn foreign_withholding_rate(origin: Origin) -> Decimal {
    foreign_rate(origin, IncomeKind::Dividend)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn each_us_income_type_has_its_own_rate() {
        let stock = Origin::of(AssetClass::IntlStocks, Market::Us);
        let reit = Origin::of(AssetClass::UsReits, Market::Us);
        let treasury = Origin::Us(AssetClass::IntlFixedIncome);
        assert_eq!(
            us_income(stock, IncomeKind::Dividend),
            Some(UsIncome::StockDividend)
        );
        assert_eq!(
            us_income(reit, IncomeKind::ReitIncome),
            Some(UsIncome::ReitDistribution)
        );
        assert_eq!(
            us_income(treasury, IncomeKind::Other),
            Some(UsIncome::TreasuryInterest)
        );
        assert_eq!(foreign_rate(stock, IncomeKind::Dividend), dec!(0.30));
        assert_eq!(foreign_rate(reit, IncomeKind::Dividend), dec!(0.30));
        assert_eq!(foreign_rate(reit, IncomeKind::ReitIncome), dec!(0.30));
        assert_eq!(foreign_rate(treasury, IncomeKind::Other), Decimal::ZERO);
        assert_eq!(foreign_rate(treasury, IncomeKind::Dividend), Decimal::ZERO);
        assert_eq!(foreign_withholding_rate(treasury), Decimal::ZERO);
        assert_eq!(foreign_withholding_rate(stock), dec!(0.30));
    }

    #[test]
    fn return_of_capital_and_brazil_keep_no_foreign_withholding() {
        let stock = Origin::of(AssetClass::IntlStocks, Market::Us);
        for kind in [IncomeKind::Amortization, IncomeKind::Other] {
            assert_eq!(foreign_rate(stock, kind), Decimal::ZERO);
        }
        // BDR (Ações Internacionais negociadas na B3), FII, cripto e renda
        // fixa por valor: nada retido lá fora.
        for origin in [
            Origin::of(AssetClass::IntlStocks, Market::B3),
            Origin::of(AssetClass::BrReits, Market::B3),
            Origin::of(AssetClass::Crypto, Market::Crypto),
            Origin::of(AssetClass::IntlFixedIncome, Market::Manual),
            Origin::of(AssetClass::FixedIncome, Market::Treasury),
        ] {
            assert_eq!(
                foreign_withholding_rate(origin),
                Decimal::ZERO,
                "{origin:?}"
            );
        }
        assert_eq!(
            Origin::of(AssetClass::FixedIncome, Market::Treasury),
            Origin::Brazil
        );
    }
}
