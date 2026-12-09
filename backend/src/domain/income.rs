//! Proventos e renda: regra pura, sem banco, sem rede e sem HTTP.
//!
//! O dinheiro que a carteira paga — dividendo, JCP, rendimento de FII,
//! amortização — vira um evento com data de pagamento. Daqui saem o valor
//! líquido, o status (recebido ou a receber, só pela data), a janela de 12
//! meses, a média mensal, a distribuição por pagador e a meta. A
//! **estimativa** de renda da carteira de hoje está em [`estimate`]. Ela nunca
//! se mistura com o que a pessoa recebeu: são dois números, e o rótulo diz
//! qual é qual.

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime, UtcOffset};

use super::allocation::{percent, round_cents};
use withholding::foreign_rate;
pub use withholding::Origin;

pub mod estimate;
pub mod withholding;

/// IR retido na fonte sobre o JCP pago até 31/12/2025: 15% do valor bruto
/// (Lei 9.249/1995, art. 9º, § 2º, na redação até 2025).
pub const JCP_WITHHOLDING_RATE: Decimal = Decimal::from_parts(15, 0, 0, false, 2);

/// IR retido na fonte sobre o JCP pago desde 1/1/2026: 17,5% do bruto (Lei
/// 9.249/1995, art. 9º, § 2º, na redação da LC 224/2025, art. 8º). A mesma
/// alíquota da tabela do IR (`domain::tax::rules`), que o teste confere.
pub const JCP_WITHHOLDING_RATE_2026: Decimal = Decimal::from_parts(175, 0, 0, false, 3);

/// A alíquota do JCP pela data do pagamento.
pub fn jcp_withholding_rate(pay_date: Date) -> Decimal {
    if pay_date.year() >= 2026 {
        JCP_WITHHOLDING_RATE_2026
    } else {
        JCP_WITHHOLDING_RATE
    }
}

/// Quantos meses a janela de "renda dos últimos 12 meses" cobre.
pub const WINDOW_MONTHS: usize = 12;

/// Dias do histórico por cota que formam a estimativa de renda anual (a
/// janela por data ex de `estimate::in_window`).
pub const TRAILING_DAYS: i64 = 365;

/// O tipo do provento. O nome vai para o banco e para o JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncomeKind {
    Dividend,
    Jcp,
    ReitIncome,
    Amortization,
    Other,
    /// Juro de título (o cupom do Treasury americano).
    Interest,
}

impl IncomeKind {
    pub const ALL: [IncomeKind; 6] = [
        IncomeKind::Dividend,
        IncomeKind::Jcp,
        IncomeKind::ReitIncome,
        IncomeKind::Amortization,
        IncomeKind::Other,
        IncomeKind::Interest,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            IncomeKind::Dividend => "dividend",
            IncomeKind::Jcp => "jcp",
            IncomeKind::ReitIncome => "reit_income",
            IncomeKind::Amortization => "amortization",
            IncomeKind::Other => "other",
            IncomeKind::Interest => "interest",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        IncomeKind::ALL.into_iter().find(|k| k.as_str() == value)
    }

    /// Se conta como renda. Amortização devolve capital: fica no livro e na
    /// lista de proventos, fora de toda soma de renda recebida (o recebido do
    /// objetivo de renda, o resumo, o histórico, o yield on cost e as regras
    /// de renda da Saúde).
    pub fn is_income(self) -> bool {
        self != IncomeKind::Amortization
    }
}

/// De onde o evento veio. `Estimate` existe no esquema para a projeção ser
/// gravável um dia; hoje a estimativa mora no cache de histórico por cota.
/// `B3Announcement` é o provento automático (`domain::income_auto`): derivado
/// do anúncio da B3 e do livro, refeito a cada rodada. `UsTreasury` é o cupom
/// do Treasury americano (`crate::us_treasury`): derivado do calendário do
/// título e do livro, refeito do mesmo jeito.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncomeSource {
    Manual,
    Estimate,
    B3Import,
    B3Announcement,
    UsTreasury,
}

impl IncomeSource {
    pub const ALL: [IncomeSource; 5] = [
        IncomeSource::Manual,
        IncomeSource::Estimate,
        IncomeSource::B3Import,
        IncomeSource::B3Announcement,
        IncomeSource::UsTreasury,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            IncomeSource::Manual => "manual",
            IncomeSource::Estimate => "estimate",
            IncomeSource::B3Import => "b3_import",
            IncomeSource::B3Announcement => "b3_announcement",
            IncomeSource::UsTreasury => "us_treasury",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        IncomeSource::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

/// O tipo de objetivo da pessoa (tabela `objectives`): patrimônio, a meta de
/// renda mensal (uma por pessoa) e valor numa classe. A projeção de cada um
/// está em `domain::projection::goal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveKind {
    NetWorth,
    MonthlyIncome,
    ClassValue,
}

impl ObjectiveKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ObjectiveKind::NetWorth => "net_worth",
            ObjectiveKind::MonthlyIncome => "monthly_income",
            ObjectiveKind::ClassValue => "class_value",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            ObjectiveKind::NetWorth,
            ObjectiveKind::MonthlyIncome,
            ObjectiveKind::ClassValue,
        ]
        .into_iter()
        .find(|k| k.as_str() == value)
    }
}

/// Recebido (a data de pagamento já chegou) ou a receber.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncomeStatus {
    Received,
    Upcoming,
}

impl IncomeStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            IncomeStatus::Received => "received",
            IncomeStatus::Upcoming => "upcoming",
        }
    }
}

/// O dia de hoje no Brasil (UTC−3, sem horário de verão desde 2019). Os
/// proventos são datados no calendário da B3, não no de Greenwich: às 22h de
/// Brasília ainda é o mesmo dia.
pub fn today_in_brazil(now: OffsetDateTime) -> Date {
    brazil_offset().map_or_else(|| now.date(), |offset| now.to_offset(offset).date())
}

fn brazil_offset() -> Option<UtcOffset> {
    UtcOffset::from_hms(-3, 0, 0).ok()
}

/// Recebido quando a data de pagamento é hoje ou já passou.
pub fn status(pay_date: Date, today: Date) -> IncomeStatus {
    if pay_date <= today {
        IncomeStatus::Received
    } else {
        IncomeStatus::Upcoming
    }
}

/// Os três valores de um provento, sempre coerentes: `net = gross − withholding`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IncomeAmounts {
    pub gross: Decimal,
    pub withholding: Decimal,
    pub net: Decimal,
}

/// O IR retido na fonte que a regra manda para o provento de um ativo do
/// `origin`: no JCP, 15% até 2025 e 17,5% desde 2026 (pela data do
/// pagamento); no dividendo de ação e na distribuição de REIT dos EUA, 30%
/// retidos lá, e nada no juro de Treasury ([`withholding`]); nada no resto
/// (dividendo e rendimento de FII brasileiros são isentos para pessoa física,
/// e o BDR já paga o valor líquido da depositária). Amortização e "outro"
/// não perdem nada.
pub fn default_withholding(
    origin: Origin,
    kind: IncomeKind,
    gross: Decimal,
    pay_date: Date,
) -> Decimal {
    match kind {
        IncomeKind::Jcp => round_cents(gross * jcp_withholding_rate(pay_date)),
        IncomeKind::Dividend
        | IncomeKind::ReitIncome
        | IncomeKind::Amortization
        | IncomeKind::Other
        | IncomeKind::Interest => round_cents(gross * foreign_rate(origin, kind)),
    }
}

/// Por que um valor não vira provento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmountsError {
    /// A retenção é maior que o bruto.
    WithholdingAboveGross,
}

/// Bruto = valor por cota × quantidade (em centavos). A retenção é a pedida
/// ou a da regra do tipo; não passa do bruto.
pub fn amounts(
    origin: Origin,
    kind: IncomeKind,
    pay_date: Date,
    amount_per_unit: Decimal,
    quantity: Decimal,
    withholding: Option<Decimal>,
) -> Result<IncomeAmounts, AmountsError> {
    let gross = round_cents(amount_per_unit * quantity);
    let withholding =
        withholding.unwrap_or_else(|| default_withholding(origin, kind, gross, pay_date));
    if withholding < Decimal::ZERO || withholding > gross {
        return Err(AmountsError::WithholdingAboveGross);
    }
    Ok(IncomeAmounts {
        gross,
        withholding,
        net: gross - withholding,
    })
}

/// Um mês do calendário.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct YearMonth {
    pub year: i32,
    /// De 1 a 12.
    pub month: u8,
}

impl YearMonth {
    pub fn of(date: Date) -> Self {
        Self {
            year: date.year(),
            month: u8::from(date.month()),
        }
    }

    /// `n` meses depois (ou antes, se negativo).
    pub fn shift(self, n: i32) -> Self {
        let index = self.year * 12 + i32::from(self.month) - 1 + n;
        Self {
            year: index.div_euclid(12),
            month: u8::try_from(index.rem_euclid(12) + 1).unwrap_or(1),
        }
    }

    /// `2026-11`.
    pub fn label(self) -> String {
        format!("{:04}-{:02}", self.year, self.month)
    }
}

/// Uma linha do livro de proventos, só com o que a soma precisa.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub pay_date: Date,
    pub net: Decimal,
    /// Quem pagou: a chave agrupa (id do ativo ou o símbolo) e o rótulo é o
    /// que a tela mostra.
    pub payer_key: String,
    pub payer_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthTotals {
    pub month: YearMonth,
    pub received: Decimal,
    pub upcoming: Decimal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PayerShare {
    pub key: String,
    pub label: String,
    pub total: Decimal,
    /// Parte do total recebido nos 12 meses, de 0 a 100.
    pub percent: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YearRow {
    pub year: i32,
    /// Líquido (recebido e a receber) de janeiro a dezembro.
    pub months: [Decimal; 12],
    pub total: Decimal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IncomeSummary {
    /// Os 12 meses terminando no mês de hoje, do mais velho ao atual.
    pub months: Vec<MonthTotals>,
    /// Líquido **recebido** nos 12 meses.
    pub total_12m: Decimal,
    /// Líquido **recebido** nos 12 meses civis imediatamente antes desses
    /// (`previous_window`), pela mesma data de pagamento. `None` quando o livro
    /// não chega ao primeiro deles: janela pela metade não se compara.
    pub total_prev_12m: Option<Decimal>,
    /// `total_12m / 12`, em centavos.
    pub monthly_average: Decimal,
    /// Líquido que ainda vai cair (pagamento depois de hoje), de qualquer mês.
    pub upcoming_total: Decimal,
    pub by_payer: Vec<PayerShare>,
    /// Do ano mais novo para o mais velho.
    pub years: Vec<YearRow>,
}

/// O primeiro mês da janela de 12 meses que termina no mês de `today`.
fn window_start(today: Date) -> YearMonth {
    YearMonth::of(today).shift(1 - i32::try_from(WINDOW_MONTHS).unwrap_or(12))
}

/// Os 12 meses civis imediatamente antes da janela de `total_12m` (primeiro e
/// último): com hoje em novembro de 2026, de dezembro de 2024 a novembro de
/// 2025. São os "12 anteriores" do histórico da tela Renda.
pub fn previous_window(today: Date) -> (YearMonth, YearMonth) {
    let first = window_start(today);
    let span = i32::try_from(WINDOW_MONTHS).unwrap_or(12);
    (first.shift(-span), first.shift(-1))
}

/// O líquido recebido nos 12 meses anteriores (`previous_window`), pela data
/// de pagamento, como `total_12m`. Só quando o livro cobre a janela inteira:
/// o primeiro provento cai no primeiro mês dela ou antes. Com o livro
/// começando no meio da janela, a soma seria de meia janela e a comparação
/// mentiria: `None`.
pub fn previous_12m(entries: &[Entry], today: Date) -> Option<Decimal> {
    let (first, last) = previous_window(today);
    let start = entries.iter().map(|e| YearMonth::of(e.pay_date)).min()?;
    (start <= first).then(|| {
        entries
            .iter()
            .filter(|e| {
                let month = YearMonth::of(e.pay_date);
                month >= first
                    && month <= last
                    && status(e.pay_date, today) == IncomeStatus::Received
            })
            .map(|e| e.net)
            .sum()
    })
}

/// Soma o livro: janela de 12 meses, a dos 12 anteriores, média, pagadores e
/// a tabela ano × mês.
pub fn summarize(entries: &[Entry], today: Date) -> IncomeSummary {
    let first = window_start(today);
    let mut months: Vec<MonthTotals> = (0..WINDOW_MONTHS)
        .map(|i| MonthTotals {
            month: first.shift(i32::try_from(i).unwrap_or(0)),
            received: Decimal::ZERO,
            upcoming: Decimal::ZERO,
        })
        .collect();
    let mut payers: BTreeMap<String, (String, Decimal)> = BTreeMap::new();
    let mut years: BTreeMap<i32, [Decimal; 12]> = BTreeMap::new();
    let mut upcoming_total = Decimal::ZERO;

    for entry in entries {
        let month = YearMonth::of(entry.pay_date);
        let received = status(entry.pay_date, today) == IncomeStatus::Received;
        if !received {
            upcoming_total += entry.net;
        }
        if let Some(slot) = months.iter_mut().find(|m| m.month == month) {
            if received {
                slot.received += entry.net;
            } else {
                slot.upcoming += entry.net;
            }
            if received {
                payers
                    .entry(entry.payer_key.clone())
                    .or_insert_with(|| (entry.payer_label.clone(), Decimal::ZERO))
                    .1 += entry.net;
            }
        }
        let row = years.entry(month.year).or_insert([Decimal::ZERO; 12]);
        row[usize::from(month.month - 1)] += entry.net;
    }

    let total_12m: Decimal = months.iter().map(|m| m.received).sum();
    let mut by_payer: Vec<PayerShare> = payers
        .into_iter()
        .map(|(key, (label, total))| PayerShare {
            key,
            label,
            total,
            percent: percent(total, total_12m),
        })
        .collect();
    by_payer.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.label.cmp(&b.label)));

    IncomeSummary {
        months,
        total_12m,
        total_prev_12m: previous_12m(entries, today),
        monthly_average: round_cents(total_12m / Decimal::from(WINDOW_MONTHS)),
        upcoming_total,
        by_payer,
        years: years
            .into_iter()
            .rev()
            .map(|(year, months)| YearRow {
                year,
                total: months.iter().sum(),
                months,
            })
            .collect(),
    }
}

/// Dividendo por cota num dia, do histórico do provedor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DividendPoint {
    /// Data ex (a data "com" é o dia anterior).
    pub ex_date: Date,
    pub amount: Decimal,
}

/// A renda mensal que `quantity` cotas rendem se pagarem o que a cota pagou em
/// 12 meses, em centavos.
pub fn monthly_estimate(per_unit_12m: Decimal, quantity: Decimal) -> Decimal {
    round_cents(per_unit_12m * quantity / Decimal::from(WINDOW_MONTHS))
}

/// De onde sai o número da meta de renda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressBasis {
    /// A média mensal do que foi recebido e está no livro.
    Received,
    /// A estimativa a partir do histórico por cota: só entra quando o livro
    /// ainda não tem nada recebido nos 12 meses.
    Estimate,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GoalProgress {
    pub current_monthly: Decimal,
    pub basis: ProgressBasis,
    /// De 0 a 100 ou mais: passar da meta não é cortado.
    pub percent: Decimal,
    /// Só o recebido marca a meta como atingida; estimativa não vale.
    pub reached: bool,
}

/// O quanto da meta de renda mensal já está feito. O dado do livro sempre
/// vence a estimativa.
pub fn goal_progress(
    target: Decimal,
    received_average: Decimal,
    estimated: Decimal,
) -> GoalProgress {
    let (current_monthly, basis) = if received_average > Decimal::ZERO {
        (received_average, ProgressBasis::Received)
    } else {
        (estimated, ProgressBasis::Estimate)
    };
    GoalProgress {
        current_monthly,
        basis,
        percent: percent(current_monthly, target),
        reached: basis == ProgressBasis::Received
            && target > Decimal::ZERO
            && current_monthly >= target,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::asset_class::{AssetClass, Market};

    /// Ação cotada nos EUA.
    const US_STOCK: Origin = Origin::Us(AssetClass::IntlStocks);

    /// Um pagamento em 2025 (JCP a 15%).
    const PAID_2025: Date = time::macros::date!(2025 - 06 - 02);
    use proptest::prelude::*;
    use rust_decimal_macros::dec;
    use time::macros::{date, datetime};
    use time::Duration;

    fn entry(pay_date: Date, net: Decimal, payer: &str) -> Entry {
        Entry {
            pay_date,
            net,
            payer_key: payer.to_owned(),
            payer_label: payer.to_owned(),
        }
    }

    #[test]
    fn us_dividend_and_reit_income_are_withheld_thirty_percent() {
        for kind in [IncomeKind::Dividend, IncomeKind::ReitIncome] {
            let a = amounts(US_STOCK, kind, PAID_2025, dec!(2), dec!(10), None).unwrap();
            assert_eq!(a.withholding, dec!(6.00));
            assert_eq!(a.net, dec!(14.00));
        }
        let odd = amounts(
            US_STOCK,
            IncomeKind::Dividend,
            PAID_2025,
            dec!(0.333),
            dec!(7),
            None,
        )
        .unwrap();
        assert_eq!(odd.gross, dec!(2.33));
        assert_eq!(odd.withholding, dec!(0.70));
        assert_eq!(odd.net, dec!(1.63));
    }

    #[test]
    fn bdr_crypto_and_fixed_income_have_no_default_withholding() {
        // O BDR e da B3: o valor ja e o liquido da depositaria.
        for market in [Market::B3, Market::Crypto, Market::Treasury, Market::Manual] {
            let a = amounts(
                Origin::of(AssetClass::IntlStocks, market),
                IncomeKind::Dividend,
                PAID_2025,
                dec!(2),
                dec!(10),
                None,
            )
            .unwrap();
            assert_eq!(a.withholding, Decimal::ZERO, "{market:?}");
        }
    }

    #[test]
    fn us_amortization_and_other_keep_no_default_withholding() {
        for kind in [IncomeKind::Amortization, IncomeKind::Other] {
            let a = amounts(US_STOCK, kind, PAID_2025, dec!(2), dec!(10), None).unwrap();
            assert_eq!(a.withholding, Decimal::ZERO);
        }
    }

    #[test]
    fn jcp_follows_the_date_whatever_the_market() {
        let a = amounts(
            US_STOCK,
            IncomeKind::Jcp,
            date!(2026 - 03 - 02),
            dec!(1),
            dec!(100),
            None,
        )
        .unwrap();
        assert_eq!(a.withholding, dec!(17.50));
    }

    #[test]
    fn typed_withholding_wins_over_the_us_default_including_zero() {
        let typed = amounts(
            US_STOCK,
            IncomeKind::Dividend,
            PAID_2025,
            dec!(2),
            dec!(10),
            Some(dec!(4)),
        )
        .unwrap();
        assert_eq!(typed.withholding, dec!(4));
        let zero = amounts(
            US_STOCK,
            IncomeKind::Dividend,
            PAID_2025,
            dec!(2),
            dec!(10),
            Some(Decimal::ZERO),
        )
        .unwrap();
        assert_eq!(zero.withholding, Decimal::ZERO);
        assert_eq!(zero.net, dec!(20.00));
    }

    #[test]
    fn jcp_is_taxed_fifteen_percent_at_source() {
        let a = amounts(
            Origin::Brazil,
            IncomeKind::Jcp,
            PAID_2025,
            dec!(0.5),
            dec!(1000),
            None,
        )
        .unwrap();
        assert_eq!(a.gross, dec!(500.00));
        assert_eq!(a.withholding, dec!(75.00));
        assert_eq!(a.net, dec!(425.00));
    }

    #[test]
    fn jcp_paid_from_2026_is_taxed_seventeen_and_a_half_percent() {
        let a = amounts(
            Origin::Brazil,
            IncomeKind::Jcp,
            date!(2026 - 01 - 02),
            dec!(0.5),
            dec!(1000),
            None,
        )
        .unwrap();
        assert_eq!(a.withholding, dec!(87.50));
        assert_eq!(a.net, dec!(412.50));
        let last = amounts(
            Origin::Brazil,
            IncomeKind::Jcp,
            date!(2025 - 12 - 31),
            dec!(0.5),
            dec!(1000),
            None,
        )
        .unwrap();
        assert_eq!(last.withholding, dec!(75.00));
        // A mesma alíquota da tabela do IR em cada ano que ela cobre.
        for year in crate::domain::tax::rules::covered_years() {
            let rules = crate::domain::tax::rules::rules_for(year).unwrap();
            let paid = Date::from_calendar_date(year, time::Month::June, 1).unwrap();
            assert_eq!(
                jcp_withholding_rate(paid),
                rules.interest_on_equity_rate.value,
                "{year}"
            );
        }
    }

    #[test]
    fn dividends_and_reit_income_have_no_withholding() {
        for kind in [
            IncomeKind::Dividend,
            IncomeKind::ReitIncome,
            IncomeKind::Amortization,
            IncomeKind::Other,
        ] {
            let a = amounts(Origin::Brazil, kind, PAID_2025, dec!(1.1), dec!(10), None).unwrap();
            assert_eq!(
                (a.gross, a.withholding, a.net),
                (dec!(11.00), dec!(0), dec!(11.00))
            );
        }
    }

    #[test]
    fn explicit_withholding_replaces_the_rule_but_not_past_the_gross() {
        let a = amounts(
            Origin::Brazil,
            IncomeKind::Dividend,
            PAID_2025,
            dec!(2),
            dec!(10),
            Some(dec!(6)),
        )
        .unwrap();
        assert_eq!(
            (a.gross, a.withholding, a.net),
            (dec!(20.00), dec!(6), dec!(14.00))
        );
        assert_eq!(
            amounts(
                Origin::Brazil,
                IncomeKind::Dividend,
                PAID_2025,
                dec!(2),
                dec!(10),
                Some(dec!(20.01))
            ),
            Err(AmountsError::WithholdingAboveGross)
        );
        assert_eq!(
            amounts(
                Origin::Brazil,
                IncomeKind::Dividend,
                PAID_2025,
                dec!(2),
                dec!(10),
                Some(dec!(-1))
            ),
            Err(AmountsError::WithholdingAboveGross)
        );
        let all = amounts(
            Origin::Brazil,
            IncomeKind::Dividend,
            PAID_2025,
            dec!(2),
            dec!(10),
            Some(dec!(20)),
        )
        .unwrap();
        assert_eq!(all.net, dec!(0));
    }

    #[test]
    fn gross_rounds_to_cents() {
        let a = amounts(
            Origin::Brazil,
            IncomeKind::ReitIncome,
            PAID_2025,
            dec!(0.9333),
            dec!(7),
            None,
        )
        .unwrap();
        assert_eq!(a.gross, dec!(6.53));
    }

    #[test]
    fn status_follows_the_pay_date() {
        let today = date!(2026 - 11 - 25);
        assert_eq!(status(date!(2026 - 11 - 24), today), IncomeStatus::Received);
        assert_eq!(status(today, today), IncomeStatus::Received);
        assert_eq!(status(date!(2026 - 11 - 26), today), IncomeStatus::Upcoming);
        assert_eq!(IncomeStatus::Upcoming.as_str(), "upcoming");
        assert_eq!(IncomeStatus::Received.as_str(), "received");
    }

    #[test]
    fn today_uses_the_brazilian_calendar() {
        // 01h UTC de 26/11 ainda é noite de 25/11 em Brasília.
        assert_eq!(
            today_in_brazil(datetime!(2026-11-26 01:00 UTC)),
            date!(2026 - 11 - 25)
        );
        assert_eq!(
            today_in_brazil(datetime!(2026-11-26 03:00 UTC)),
            date!(2026 - 11 - 26)
        );
    }

    #[test]
    fn months_shift_across_years() {
        let november = YearMonth {
            year: 2026,
            month: 11,
        };
        assert_eq!(november.shift(1).label(), "2026-12");
        assert_eq!(november.shift(2).label(), "2027-01");
        assert_eq!(november.shift(-11).label(), "2025-12");
        assert_eq!(november.shift(-12).label(), "2025-11");
        assert_eq!(
            YearMonth {
                year: 2026,
                month: 1
            }
            .shift(-1)
            .label(),
            "2025-12"
        );
    }

    #[test]
    fn kinds_and_sources_round_trip_through_their_wire_names() {
        for kind in IncomeKind::ALL {
            assert_eq!(IncomeKind::parse(kind.as_str()), Some(kind));
            assert_eq!(
                serde_json::to_string(&kind).unwrap(),
                format!("\"{}\"", kind.as_str())
            );
        }
        for source in IncomeSource::ALL {
            assert_eq!(IncomeSource::parse(source.as_str()), Some(source));
        }
        assert_eq!(IncomeKind::parse("juros"), None);
        for kind in [
            ObjectiveKind::NetWorth,
            ObjectiveKind::MonthlyIncome,
            ObjectiveKind::ClassValue,
        ] {
            assert_eq!(ObjectiveKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(ObjectiveKind::parse("goals"), None);
        assert_eq!(IncomeSource::parse("planilha"), None);
    }

    #[test]
    fn summary_covers_twelve_months_ending_today() {
        let today = date!(2026 - 11 - 25);
        let summary = summarize(&[], today);
        assert_eq!(summary.months.len(), 12);
        assert_eq!(summary.months[0].month.label(), "2025-12");
        assert_eq!(summary.months[11].month.label(), "2026-11");
        assert_eq!(summary.total_12m, dec!(0));
        assert_eq!(summary.monthly_average, dec!(0));
        assert!(summary.by_payer.is_empty());
        assert!(summary.years.is_empty());
    }

    #[test]
    fn summary_splits_received_from_upcoming_and_averages_twelve_months() {
        let today = date!(2026 - 11 - 25);
        let entries = [
            entry(date!(2026 - 11 - 14), dec!(100.00), "KNRI11"),
            entry(date!(2026 - 11 - 30), dec!(40.00), "KNRI11"),
            entry(date!(2026 - 12 - 15), dec!(60.00), "HGLG11"),
            entry(date!(2026 - 03 - 10), dec!(200.00), "ITSA4"),
            entry(date!(2025 - 12 - 01), dec!(140.00), "ITSA4"),
            // Fora da janela: novembro de 2025.
            entry(date!(2025 - 11 - 28), dec!(999.00), "ITSA4"),
        ];
        let summary = summarize(&entries, today);
        assert_eq!(summary.total_12m, dec!(440.00));
        assert_eq!(summary.monthly_average, dec!(36.67));
        assert_eq!(summary.upcoming_total, dec!(100.00));
        let november = &summary.months[11];
        assert_eq!(
            (november.received, november.upcoming),
            (dec!(100.00), dec!(40.00))
        );
        // A janela só tem 11/2026 como mês corrente: dezembro à frente não entra.
        assert!(summary
            .months
            .iter()
            .all(|m| m.month <= YearMonth::of(today)));

        let payers: Vec<(&str, Decimal)> = summary
            .by_payer
            .iter()
            .map(|p| (p.label.as_str(), p.total))
            .collect();
        assert_eq!(payers, [("ITSA4", dec!(340.00)), ("KNRI11", dec!(100.00))]);
        assert_eq!(summary.by_payer[0].percent, dec!(77.27));
    }

    #[test]
    fn the_previous_twelve_months_come_right_before_the_window() {
        let today = date!(2026 - 11 - 25);
        let (first, last) = previous_window(today);
        assert_eq!(
            (first.label(), last.label()),
            ("2024-12".into(), "2025-11".into())
        );
        // Janeiro: os 12 anteriores atravessam a virada do ano.
        let (first, last) = previous_window(date!(2027 - 01 - 03));
        assert_eq!(
            (first.label(), last.label()),
            ("2025-02".into(), "2026-01".into())
        );
    }

    #[test]
    fn the_previous_twelve_months_need_the_ledger_to_cover_them() {
        let today = date!(2026 - 11 - 25);
        let window = [
            entry(date!(2026 - 11 - 14), dec!(100.00), "KNRI11"),
            entry(date!(2025 - 11 - 28), dec!(80.00), "KNRI11"),
            entry(date!(2025 - 03 - 10), dec!(50.00), "ITSA4"),
        ];
        // O livro começa em março de 2025, no meio da janela (dez/2024 a
        // nov/2025): meia janela não se compara.
        assert_eq!(summarize(&window, today).total_prev_12m, None);
        assert_eq!(previous_12m(&[], today), None);

        // Com um provento no primeiro mês da janela, ela está coberta: entram
        // os de dez/2024 a nov/2025 (o dia 28 de novembro de 2025 inclusive,
        // que é mês inteiro); o de nov/2026 é da janela de agora.
        let mut covered = window.to_vec();
        covered.push(entry(date!(2024 - 12 - 31), dec!(20.00), "ITSA4"));
        let summary = summarize(&covered, today);
        assert_eq!(summary.total_prev_12m, Some(dec!(150.00)));
        assert_eq!(summary.total_12m, dec!(100.00));

        // Livro mais velho que a janela: o de antes dela não entra na soma.
        let mut older = covered.clone();
        older.push(entry(date!(2024 - 06 - 05), dec!(999.00), "ITSA4"));
        assert_eq!(summarize(&older, today).total_prev_12m, Some(dec!(150.00)));

        // Coberta e sem nada recebido nela: zero é o fato, não falta de dado.
        let quiet = [
            entry(date!(2024 - 10 - 01), dec!(10.00), "ITSA4"),
            entry(date!(2026 - 02 - 01), dec!(10.00), "ITSA4"),
        ];
        assert_eq!(previous_12m(&quiet, today), Some(dec!(0)));
    }

    #[test]
    fn year_table_has_every_event_in_its_month() {
        let today = date!(2026 - 11 - 25);
        let entries = [
            entry(date!(2026 - 01 - 10), dec!(10.00), "A"),
            entry(date!(2026 - 12 - 10), dec!(5.00), "A"),
            entry(date!(2025 - 01 - 10), dec!(7.00), "A"),
        ];
        let summary = summarize(&entries, today);
        let years: Vec<i32> = summary.years.iter().map(|y| y.year).collect();
        assert_eq!(years, [2026, 2025]);
        assert_eq!(summary.years[0].months[0], dec!(10.00));
        assert_eq!(summary.years[0].months[11], dec!(5.00));
        assert_eq!(summary.years[0].total, dec!(15.00));
        assert_eq!(summary.years[1].total, dec!(7.00));
    }

    #[test]
    fn trailing_window_is_a_year_ending_today() {
        let today = date!(2026 - 11 - 25);
        let points = [
            DividendPoint {
                ex_date: date!(2026 - 11 - 25),
                amount: dec!(1.00),
            },
            DividendPoint {
                ex_date: date!(2026 - 06 - 01),
                amount: dec!(0.50),
            },
            // 365 dias antes de hoje: o início da janela é aberto.
            DividendPoint {
                ex_date: date!(2025 - 11 - 25),
                amount: dec!(9.00),
            },
            DividendPoint {
                ex_date: date!(2025 - 11 - 26),
                amount: dec!(0.25),
            },
            // Futuro: ainda não aconteceu.
            DividendPoint {
                ex_date: date!(2026 - 11 - 26),
                amount: dec!(7.00),
            },
        ];
        let payments = estimate::yahoo_unit_payments(&points, Decimal::ONE, Decimal::ZERO);
        assert_eq!(estimate::trailing(&payments, today).gross, dec!(1.75));
        assert_eq!(estimate::trailing(&[], today).gross, dec!(0));
    }

    #[test]
    fn estimate_is_a_twelfth_of_the_year_times_the_quantity() {
        assert_eq!(monthly_estimate(dec!(13.2), dec!(10)), dec!(11.00));
        assert_eq!(monthly_estimate(dec!(1), dec!(100)), dec!(8.33));
        assert_eq!(monthly_estimate(dec!(0), dec!(100)), dec!(0));
        assert_eq!(monthly_estimate(dec!(5), dec!(0)), dec!(0));
    }

    #[test]
    fn goal_progress_prefers_what_was_received() {
        let p = goal_progress(dec!(1000), dec!(250), dec!(900));
        assert_eq!(p.basis, ProgressBasis::Received);
        assert_eq!(
            (p.current_monthly, p.percent, p.reached),
            (dec!(250), dec!(25.00), false)
        );

        let p = goal_progress(dec!(1000), dec!(0), dec!(900));
        assert_eq!(p.basis, ProgressBasis::Estimate);
        assert_eq!((p.current_monthly, p.percent), (dec!(900), dec!(90.00)));
    }

    #[test]
    fn only_received_income_reaches_the_goal() {
        assert!(goal_progress(dec!(1000), dec!(1000), dec!(0)).reached);
        assert!(goal_progress(dec!(1000), dec!(1500), dec!(0)).reached);
        assert_eq!(
            goal_progress(dec!(1000), dec!(1500), dec!(0)).percent,
            dec!(150.00)
        );
        assert!(!goal_progress(dec!(1000), dec!(0), dec!(5000)).reached);
        assert!(!goal_progress(dec!(0), dec!(0), dec!(0)).reached);
    }

    proptest! {
        /// A retenção nunca passa do bruto e líquido + retenção fecha o bruto.
        #[test]
        fn net_plus_withholding_is_the_gross(
            cents in 0i64..10_000_000_000,
            kind in 0usize..5,
        ) {
            let kind = IncomeKind::ALL[kind];
            let per_unit = Decimal::new(cents, 2);
            let a = amounts(Origin::Brazil, kind, PAID_2025, per_unit, Decimal::ONE, None).unwrap();
            prop_assert_eq!(a.net + a.withholding, a.gross);
            prop_assert!(a.withholding <= a.gross);
            prop_assert!(a.net >= Decimal::ZERO);
            if kind == IncomeKind::Jcp {
                prop_assert!(a.withholding * dec!(100) <= a.gross * dec!(15) + dec!(0.5));
            } else {
                prop_assert_eq!(a.withholding, Decimal::ZERO);
            }
        }

        /// A soma dos 12 meses é o total recebido, e cada pagador soma o mesmo.
        #[test]
        fn window_totals_agree(
            offsets in proptest::collection::vec(-900i64..200, 0..40),
            cents in proptest::collection::vec(1i64..1_000_000, 40),
        ) {
            let today = date!(2026 - 11 - 25);
            let entries: Vec<Entry> = offsets
                .iter()
                .zip(&cents)
                .enumerate()
                .map(|(i, (offset, cents))| {
                    entry(
                        today.saturating_add(Duration::days(*offset)),
                        Decimal::new(*cents, 2),
                        &format!("P{}", i % 4),
                    )
                })
                .collect();
            let summary = summarize(&entries, today);
            prop_assert_eq!(summary.months.len(), 12);
            let received: Decimal = summary.months.iter().map(|m| m.received).sum();
            prop_assert_eq!(summary.total_12m, received);
            let by_payer: Decimal = summary.by_payer.iter().map(|p| p.total).sum();
            prop_assert_eq!(by_payer, received);
            let upcoming: Decimal = entries
                .iter()
                .filter(|e| e.pay_date > today)
                .map(|e| e.net)
                .sum();
            prop_assert_eq!(summary.upcoming_total, upcoming);
            let every: Decimal = entries.iter().map(|e| e.net).sum();
            let years: Decimal = summary.years.iter().map(|y| y.total).sum();
            prop_assert_eq!(years, every);
            // Os 12 anteriores são a janela de 12 meses vista do fim de
            // novembro de 2025, quando todos já tinham sido recebidos; sem
            // livro até o começo deles, nada.
            let then = summarize(&entries, date!(2025 - 11 - 30));
            let start = entries.iter().map(|e| YearMonth::of(e.pay_date)).min();
            if start.is_some_and(|s| s <= then.months[0].month) {
                prop_assert_eq!(summary.total_prev_12m, Some(then.total_12m));
            } else {
                prop_assert_eq!(summary.total_prev_12m, None);
            }
        }
    }
}
