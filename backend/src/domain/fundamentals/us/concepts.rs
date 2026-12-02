//! Os conceitos XBRL de onde sai cada conta, em ordem de preferência: o
//! primeiro que a empresa declara no período vale. `us-gaap` para quem entrega
//! 10-K/10-Q; `ifrs-full` para o emissor estrangeiro que entrega 20-F em IFRS.
//!
//! Os nomes foram conferidos na API `companyconcept` da SEC (Apple, Realty
//! Income) e na taxonomia US GAAP; ver `docs/fundamentos.md`, seção EUA.

use std::collections::HashMap;

use rust_decimal::Decimal;

use super::UsFact;

/// A unidade da medida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    /// A moeda do balanço (`USD`, ou a do emissor estrangeiro).
    Money,
    /// `shares`.
    Shares,
    /// `<moeda>/shares` (LPA).
    PerShare,
    /// Qualquer unidade (contagem de imóveis: `property`, `Property`...).
    Count,
}

/// Uma conta e os conceitos que a dão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measure {
    pub concepts: &'static [&'static str],
    pub unit: UnitKind,
    /// `-1` quando o sinal da SEC é o contrário do da CVM (o imposto: despesa
    /// positiva na SEC, negativa na DRE).
    pub sign: Decimal,
}

const fn money(concepts: &'static [&'static str]) -> Measure {
    Measure {
        concepts,
        unit: UnitKind::Money,
        sign: Decimal::ONE,
    }
}

pub const REVENUE: Measure = money(&[
    "us-gaap:Revenues",
    "us-gaap:RevenueFromContractWithCustomerExcludingAssessedTax",
    "us-gaap:RevenueFromContractWithCustomerIncludingAssessedTax",
    "us-gaap:SalesRevenueNet",
    "us-gaap:SalesRevenueGoodsNet",
    "us-gaap:SalesRevenueServicesNet",
    "us-gaap:RealEstateRevenueNet",
    "us-gaap:OperatingLeasesIncomeStatementLeaseRevenue",
    "ifrs-full:Revenue",
    "ifrs-full:RevenueFromContractsWithCustomers",
]);
pub const GROSS_PROFIT: Measure = money(&["us-gaap:GrossProfit", "ifrs-full:GrossProfit"]);
pub const OPERATING_INCOME: Measure = money(&[
    "us-gaap:OperatingIncomeLoss",
    "ifrs-full:ProfitLossFromOperatingActivities",
]);
pub const PRETAX_INCOME: Measure = money(&[
    "us-gaap:IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest",
    "us-gaap:IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
    "us-gaap:IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic",
    "ifrs-full:ProfitLossBeforeTax",
]);
/// O imposto sobre o lucro, com o sinal da DRE da CVM (despesa negativa).
pub const INCOME_TAX: Measure = Measure {
    concepts: &[
        "us-gaap:IncomeTaxExpenseBenefit",
        "ifrs-full:IncomeTaxExpenseContinuingOperations",
    ],
    unit: UnitKind::Money,
    sign: Decimal::NEGATIVE_ONE,
};
/// O lucro dos controladores: `NetIncomeLoss` já é o atribuído à
/// controladora no US GAAP; no IFRS, a parte dos donos da controladora.
pub const NET_INCOME: Measure = money(&[
    "us-gaap:NetIncomeLoss",
    "us-gaap:ProfitLoss",
    "ifrs-full:ProfitLossAttributableToOwnersOfParent",
    "ifrs-full:ProfitLoss",
]);
/// O lucro dos acionistas ordinários (depois dos preferenciais): a base do FFO.
pub const NET_INCOME_COMMON: Measure =
    money(&["us-gaap:NetIncomeLossAvailableToCommonStockholdersBasic"]);
pub const DEPRECIATION: Measure = money(&[
    "us-gaap:DepreciationDepletionAndAmortization",
    "us-gaap:DepreciationAmortizationAndAccretionNet",
    "us-gaap:DepreciationAndAmortization",
    "ifrs-full:DepreciationAndAmortisationExpense",
    "ifrs-full:AdjustmentsForDepreciationAndAmortisationExpense",
]);
pub const OPERATING_CASH: Measure = money(&[
    "us-gaap:NetCashProvidedByUsedInOperatingActivities",
    "us-gaap:NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
    "ifrs-full:CashFlowsFromUsedInOperatingActivities",
]);
pub const CAPEX: Measure = money(&[
    "us-gaap:PaymentsToAcquirePropertyPlantAndEquipment",
    "us-gaap:PaymentsToAcquireProductiveAssets",
    "ifrs-full:PurchaseOfPropertyPlantAndEquipmentClassifiedAsInvestingActivities",
]);
/// Dividendos pagos às ordinárias (fluxo de caixa); sem a separação, o total.
pub const DIVIDENDS_PAID: Measure = money(&[
    "us-gaap:PaymentsOfDividendsCommonStock",
    "us-gaap:PaymentsOfDividends",
    "ifrs-full:DividendsPaidClassifiedAsFinancingActivities",
    "ifrs-full:DividendsPaid",
]);
pub const BUYBACKS: Measure = money(&[
    "us-gaap:PaymentsForRepurchaseOfCommonStock",
    "ifrs-full:PaymentsToAcquireOrRedeemEntitysShares",
]);
pub const STOCK_ISSUED: Measure = money(&[
    "us-gaap:ProceedsFromIssuanceOfCommonStock",
    "ifrs-full:ProceedsFromIssuingShares",
]);
pub const REAL_ESTATE_IMPAIRMENT: Measure = money(&["us-gaap:ImpairmentOfRealEstate"]);
pub const REAL_ESTATE_GAINS: Measure = money(&[
    "us-gaap:GainLossOnSaleOfProperties",
    "us-gaap:GainsLossesOnSalesOfInvestmentRealEstate",
]);
pub const NET_INTEREST_INCOME: Measure = money(&[
    "us-gaap:InterestIncomeExpenseNet",
    "us-gaap:InterestIncomeExpenseAfterProvisionForLoanLoss",
]);
pub const DILUTED_SHARES: Measure = Measure {
    concepts: &[
        "us-gaap:WeightedAverageNumberOfDilutedSharesOutstanding",
        "ifrs-full:AdjustedWeightedAverageShares",
    ],
    unit: UnitKind::Shares,
    sign: Decimal::ONE,
};
pub const DILUTED_EPS: Measure = Measure {
    concepts: &[
        "us-gaap:EarningsPerShareDiluted",
        "ifrs-full:DilutedEarningsLossPerShare",
    ],
    unit: UnitKind::PerShare,
    sign: Decimal::ONE,
};
/// Patrimônio dos controladores.
pub const EQUITY: Measure = money(&[
    "us-gaap:StockholdersEquity",
    "ifrs-full:EquityAttributableToOwnersOfParent",
]);
/// Patrimônio total (com os não controladores).
pub const EQUITY_TOTAL: Measure = money(&[
    "us-gaap:StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest",
    "ifrs-full:Equity",
]);
pub const CASH: Measure = money(&[
    "us-gaap:CashAndCashEquivalentsAtCarryingValue",
    "us-gaap:CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
    "ifrs-full:CashAndCashEquivalents",
]);
pub const SHORT_TERM_INVESTMENTS: Measure = money(&[
    "us-gaap:ShortTermInvestments",
    "us-gaap:MarketableSecuritiesCurrent",
    "us-gaap:AvailableForSaleSecuritiesDebtSecuritiesCurrent",
]);
pub const LONG_TERM_DEBT_NONCURRENT: Measure = money(&[
    "us-gaap:LongTermDebtNoncurrent",
    "us-gaap:LongTermDebtAndCapitalLeaseObligations",
    "ifrs-full:NoncurrentPortionOfNoncurrentBorrowings",
    "ifrs-full:LongtermBorrowings",
]);
/// A dívida corrente inteira, quando a empresa a declara numa conta só.
pub const DEBT_CURRENT: Measure = money(&[
    "us-gaap:DebtCurrent",
    "us-gaap:LongTermDebtAndCapitalLeaseObligationsCurrent",
    "ifrs-full:CurrentBorrowingsAndCurrentPortionOfNoncurrentBorrowings",
]);
pub const LONG_TERM_DEBT_CURRENT: Measure = money(&[
    "us-gaap:LongTermDebtCurrent",
    "ifrs-full:CurrentPortionOfLongtermBorrowings",
]);
pub const COMMERCIAL_PAPER: Measure = money(&["us-gaap:CommercialPaper"]);
pub const SHORT_TERM_BORROWINGS: Measure = money(&[
    "us-gaap:ShortTermBorrowings",
    "ifrs-full:ShorttermBorrowings",
]);
/// A dívida de longo prazo com a parcela corrente, quando não vem separada.
pub const LONG_TERM_DEBT_TOTAL: Measure = money(&["us-gaap:LongTermDebt", "ifrs-full:Borrowings"]);
/// A contagem de ações da capa do documento.
pub const COVER_SHARES: Measure = Measure {
    concepts: &["dei:EntityCommonStockSharesOutstanding"],
    unit: UnitKind::Shares,
    sign: Decimal::ONE,
};
pub const BALANCE_SHARES: Measure = Measure {
    concepts: &["us-gaap:CommonStockSharesOutstanding"],
    unit: UnitKind::Shares,
    sign: Decimal::ONE,
};
/// Quantos imóveis o REIT declara.
pub const PROPERTIES: Measure = Measure {
    concepts: &[
        "us-gaap:NumberOfRealEstateProperties",
        "srt:NumberOfRealEstateProperties",
    ],
    unit: UnitKind::Count,
    sign: Decimal::ONE,
};

/// Todas as medidas (para a leitura saber o que guardar).
pub const ALL: [&Measure; 31] = [
    &REVENUE,
    &GROSS_PROFIT,
    &OPERATING_INCOME,
    &PRETAX_INCOME,
    &INCOME_TAX,
    &NET_INCOME,
    &NET_INCOME_COMMON,
    &DEPRECIATION,
    &OPERATING_CASH,
    &CAPEX,
    &DIVIDENDS_PAID,
    &BUYBACKS,
    &STOCK_ISSUED,
    &REAL_ESTATE_IMPAIRMENT,
    &REAL_ESTATE_GAINS,
    &NET_INTEREST_INCOME,
    &DILUTED_SHARES,
    &DILUTED_EPS,
    &EQUITY,
    &EQUITY_TOTAL,
    &CASH,
    &SHORT_TERM_INVESTMENTS,
    &LONG_TERM_DEBT_NONCURRENT,
    &DEBT_CURRENT,
    &LONG_TERM_DEBT_CURRENT,
    &COMMERCIAL_PAPER,
    &SHORT_TERM_BORROWINGS,
    &LONG_TERM_DEBT_TOTAL,
    &COVER_SHARES,
    &BALANCE_SHARES,
    &PROPERTIES,
];

/// As taxonomias padrão da SEC: o resto é extensão própria da empresa.
const STANDARD: [&str; 5] = ["us-gaap", "ifrs-full", "dei", "srt", "invest"];

/// Se a leitura guarda o conceito (`taxonomia`, `nome`): os da lista, e o FFO
/// que a empresa declara numa extensão própria.
pub fn wanted(taxonomy: &str, name: &str) -> bool {
    let full = format!("{taxonomy}:{name}");
    ALL.iter().any(|m| m.concepts.contains(&full.as_str())) || is_reported_ffo(taxonomy, name)
}

fn is_reported_ffo(taxonomy: &str, name: &str) -> bool {
    !STANDARD.contains(&taxonomy)
        && name.contains("FundsFromOperations")
        && !name.contains("PerShare")
}

/// Os conceitos de FFO declarados em extensão própria, em ordem estável.
pub fn reported_ffo(by_concept: &HashMap<String, Vec<UsFact>>) -> Vec<&str> {
    let mut found: Vec<&str> = by_concept
        .keys()
        .filter(|c| {
            c.split_once(':')
                .is_some_and(|(taxonomy, name)| is_reported_ffo(taxonomy, name))
        })
        .map(String::as_str)
        .collect();
    found.sort_unstable();
    found
}
