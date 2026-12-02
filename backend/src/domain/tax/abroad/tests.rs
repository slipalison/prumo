//! A apuração do exterior com uma carteira fictícia (PTAX inventada, só para
//! a conta).

use super::*;
use proptest::prelude::*;
use rust_decimal_macros::dec;
use time::macros::date;

fn ptax(rows: &[(Date, Decimal, Decimal)]) -> BTreeMap<Date, Ptax> {
    rows.iter()
        .map(|(day, buy, sell)| {
            (
                *day,
                Ptax {
                    buy: *buy,
                    sell: *sell,
                },
            )
        })
        .collect()
}

fn line(
    key: &str,
    kind: Kind,
    day: Date,
    seq: i64,
    qty: Decimal,
    price: Option<Decimal>,
) -> AbroadLine {
    AbroadLine {
        key: key.to_owned(),
        name: format!("{key} Inc."),
        kind: AbroadKind::Stock,
        currency: "USD".to_owned(),
        entry: Entry {
            kind,
            trade_date: day,
            seq,
            quantity: qty,
            unit_price: price,
            fees: Decimal::ZERO,
            // O câmbio gravado no livro (o do Yahoo): a conta do exterior troca
            // pela PTAX, e um valor absurdo aqui prova que ele não é usado.
            fx_rate: dec!(99),
        },
    }
}

fn dividend(key: &str, day: Date, gross: Decimal, withheld: Decimal) -> AbroadPayment {
    AbroadPayment {
        key: key.to_owned(),
        name: format!("{key} Inc."),
        kind: AbroadKind::Stock,
        income: Some(UsIncome::StockDividend),
        pay_date: day,
        gross,
        withheld,
    }
}

fn run(
    lines: &[AbroadLine],
    payments: &[AbroadPayment],
    table: &BTreeMap<Date, Ptax>,
    year: i32,
) -> AbroadReport {
    assess(
        &AbroadInput {
            lines,
            payments,
            ptax: table,
            start: AbroadStart::default(),
        },
        year,
    )
    .unwrap()
}

/// Compra de 10 XMPL a US$ 100 em 10/03/2025 (PTAX de venda 5,00) e venda
/// de 10 a US$ 120 em 15/09/2025 (PTAX de venda 5,50).
fn gain_case() -> (Vec<AbroadLine>, BTreeMap<Date, Ptax>) {
    let table = ptax(&[
        (date!(2025 - 03 - 10), dec!(4.99), dec!(5.00)),
        (date!(2025 - 09 - 15), dec!(5.49), dec!(5.50)),
    ]);
    let lines = vec![
        line(
            "XMPL",
            Kind::Buy,
            date!(2025 - 03 - 10),
            1,
            dec!(10),
            Some(dec!(100)),
        ),
        line(
            "XMPL",
            Kind::Sell,
            date!(2025 - 09 - 15),
            2,
            dec!(10),
            Some(dec!(120)),
        ),
    ];
    (lines, table)
}

#[test]
fn a_sale_is_converted_by_the_sell_ptax_of_each_date() {
    let (lines, table) = gain_case();
    let report = run(&lines, &[], &table, 2025);
    let sale = &report.realizations[0];
    // Custo: US$ 1.000 × 5,00 = R$ 5.000; venda: US$ 1.200 × 5,50 = R$ 6.600.
    // A variação cambial entra no ganho (Lei 14.754, art. 3º, § 1º, II).
    assert_eq!(sale.cost, dec!(5000.00));
    assert_eq!(sale.proceeds, dec!(6600.00));
    assert_eq!(sale.result, dec!(1600.00));
    assert_eq!(sale.foreign_proceeds, dec!(1200.00));
    assert_eq!(sale.quote.unwrap().day, date!(2025 - 09 - 15));
    let s = &report.summary;
    assert_eq!(
        (s.gains, s.losses, s.base),
        (dec!(1600.00), dec!(0.00), dec!(1600.00))
    );
    // 15% na declaração anual.
    assert_eq!(s.tax_before_credit, dec!(240.00));
    assert_eq!(s.tax_due, Some(dec!(240.00)));
    assert_eq!(s.carried_out, dec!(0.00));
    assert!(report.doubts.contains(&AbroadDoubt::AbroadCostQuote));
    assert!(report.doubts.contains(&AbroadDoubt::AbroadAverageCost));
    assert!(!report.doubts.contains(&AbroadDoubt::AbroadPtaxPreviousDay));
}

#[test]
fn a_date_without_ptax_takes_the_previous_quote_and_says_so() {
    // Compra num sábado: vale a PTAX de sexta (dúvida § 5.17).
    let table = ptax(&[
        (date!(2025 - 03 - 07), dec!(4.79), dec!(4.80)),
        (date!(2025 - 03 - 10), dec!(4.99), dec!(5.00)),
    ]);
    let lines = vec![line(
        "XMPL",
        Kind::Buy,
        date!(2025 - 03 - 08),
        1,
        dec!(1),
        Some(dec!(100)),
    )];
    let report = run(&lines, &[], &table, 2025);
    assert_eq!(report.assets[0].current.cost, dec!(480.00));
    assert!(report.doubts.contains(&AbroadDoubt::AbroadPtaxPreviousDay));
    // Sem PTAX nenhuma na semana anterior, o ativo sai, com a data.
    let far = run(
        &[line(
            "ZZZZ",
            Kind::Buy,
            date!(2025 - 05 - 20),
            1,
            dec!(1),
            Some(dec!(1)),
        )],
        &[],
        &table,
        2025,
    );
    assert!(far.assets.is_empty());
    assert_eq!(far.skipped[0].reason, AbroadSkipReason::MissingPtax);
    assert_eq!(far.skipped[0].date, Some(date!(2025 - 05 - 20)));
}

#[test]
fn a_loss_offsets_gains_and_dividends_and_carries_to_next_year() {
    let table = ptax(&[
        (date!(2025 - 02 - 03), dec!(5.99), dec!(6.00)),
        (date!(2025 - 08 - 01), dec!(5.49), dec!(5.50)),
        (date!(2026 - 04 - 01), dec!(5.19), dec!(5.20)),
        (date!(2026 - 06 - 01), dec!(5.19), dec!(5.20)),
    ]);
    // 2025: compra 10 LOSS a US$ 100 (R$ 6.000) e vende a US$ 80 (R$ 4.400):
    // perda de R$ 1.600; um dividendo sem retenção de R$ 100 come parte dela.
    let mut lines = vec![
        line(
            "LOSS",
            Kind::Buy,
            date!(2025 - 02 - 03),
            1,
            dec!(10),
            Some(dec!(100)),
        ),
        line(
            "LOSS",
            Kind::Sell,
            date!(2025 - 08 - 01),
            2,
            dec!(10),
            Some(dec!(80)),
        ),
    ];
    let payments = vec![dividend(
        "LOSS",
        date!(2025 - 05 - 02),
        dec!(100),
        Decimal::ZERO,
    )];
    let y2025 = run(&lines, &payments, &table, 2025);
    assert_eq!(y2025.summary.losses, dec!(1600.00));
    assert_eq!(y2025.summary.income, dec!(100));
    assert_eq!(y2025.summary.base, dec!(0.00));
    assert_eq!(y2025.summary.tax_due, Some(dec!(0.00)));
    assert_eq!(y2025.summary.carried_out, dec!(1500.00));
    // 2026: ganho de R$ 2.080 − R$ 1.500 de prejuízo de 2025 = base R$ 580.
    lines.push(line(
        "GAIN",
        Kind::Buy,
        date!(2026 - 04 - 01),
        3,
        dec!(10),
        Some(dec!(100)),
    ));
    lines.push(line(
        "GAIN",
        Kind::Sell,
        date!(2026 - 06 - 01),
        4,
        dec!(10),
        Some(dec!(140)),
    ));
    let y2026 = run(&lines, &payments, &table, 2026);
    assert_eq!(y2026.summary.gains, dec!(2080.00));
    assert_eq!(y2026.summary.carried_in, dec!(1500.00));
    assert_eq!(y2026.summary.base, dec!(580.00));
    assert_eq!(y2026.summary.tax_due, Some(dec!(87.00)));
    assert_eq!(y2026.summary.carried_out, dec!(0.00));
}

#[test]
fn the_balance_from_before_prumo_starts_the_carry() {
    let (lines, table) = gain_case();
    let report = assess(
        &AbroadInput {
            lines: &lines,
            payments: &[],
            ptax: &table,
            start: AbroadStart {
                year: 2025,
                loss: dec!(1000),
            },
        },
        2025,
    )
    .unwrap();
    assert_eq!(report.summary.carried_in, dec!(1000.00));
    assert_eq!(report.summary.base, dec!(600.00));
    let before = assess(
        &AbroadInput {
            lines: &lines,
            payments: &[],
            ptax: &table,
            start: AbroadStart {
                year: 2026,
                loss: Decimal::ZERO,
            },
        },
        2025,
    );
    assert_eq!(
        before.unwrap_err(),
        TaxError::InvalidYearRange {
            first: 2026,
            last: 2025
        }
    );
}

#[test]
fn the_thirty_percent_withheld_deducts_only_up_to_fifteen() {
    let table = ptax(&[(date!(2025 - 06 - 16), dec!(5.39), dec!(5.40))]);
    // Dividendo de R$ 540 com R$ 162 retidos nos EUA (30%).
    let payments = vec![dividend(
        "XMPL",
        date!(2025 - 06 - 16),
        dec!(540),
        dec!(162),
    )];
    let report = run(&[], &payments, &table, 2025);
    let line = &report.incomes[0];
    assert_eq!(line.credit_limit, dec!(81.00));
    assert_eq!(line.quote.unwrap().ptax.sell, dec!(5.40));
    let s = &report.summary;
    assert_eq!(s.tax_before_credit, dec!(81.00));
    assert_eq!(s.foreign_tax_paid, dec!(162));
    // Deduz R$ 81 (o imposto brasileiro sobre o dividendo), e os R$ 81 a mais
    // não passam para outro ano (Lei 14.754, art. 4º, §§ 1º e 4º).
    assert_eq!(s.credit, Some(dec!(81.00)));
    assert_eq!(s.tax_due, Some(dec!(0.00)));
    assert!(report.notices.contains(&AbroadNotice::PaymentInReais));
    assert!(report.doubts.contains(&AbroadDoubt::AbroadForeignTaxField));
}

#[test]
fn a_loss_that_eats_taxed_dividends_leaves_the_credit_pending() {
    let table = ptax(&[
        (date!(2025 - 02 - 03), dec!(5.99), dec!(6.00)),
        (date!(2025 - 08 - 01), dec!(5.49), dec!(5.50)),
    ]);
    let lines = vec![
        line(
            "LOSS",
            Kind::Buy,
            date!(2025 - 02 - 03),
            1,
            dec!(10),
            Some(dec!(100)),
        ),
        line(
            "LOSS",
            Kind::Sell,
            date!(2025 - 08 - 01),
            2,
            dec!(10),
            Some(dec!(95)),
        ),
    ];
    // Perda de R$ 775; dividendo de R$ 1.000 com R$ 300 retidos: base R$ 225,
    // menor que o dividendo. O teto da dedução depende da ordem (§ 5.20).
    let payments = vec![dividend(
        "XMPL",
        date!(2025 - 05 - 02),
        dec!(1000),
        dec!(300),
    )];
    let report = run(&lines, &payments, &table, 2025);
    assert_eq!(report.summary.base, dec!(225.00));
    assert_eq!(report.summary.tax_before_credit, dec!(33.75));
    assert_eq!(report.summary.credit, None);
    assert_eq!(report.summary.tax_due, None);
    assert!(report.doubts.contains(&AbroadDoubt::AbroadCreditWithLoss));
}

#[test]
fn without_a_base_there_is_nothing_to_deduct() {
    let table = ptax(&[
        (date!(2025 - 02 - 03), dec!(5.99), dec!(6.00)),
        (date!(2025 - 08 - 01), dec!(5.49), dec!(5.50)),
    ]);
    let lines = vec![
        line(
            "LOSS",
            Kind::Buy,
            date!(2025 - 02 - 03),
            1,
            dec!(10),
            Some(dec!(100)),
        ),
        line(
            "LOSS",
            Kind::Sell,
            date!(2025 - 08 - 01),
            2,
            dec!(10),
            Some(dec!(80)),
        ),
    ];
    // Perda de R$ 1.600 maior que o dividendo de R$ 1.000: base zero, imposto
    // zero, e o retido lá fora não tem o que deduzir.
    let payments = vec![dividend(
        "XMPL",
        date!(2025 - 05 - 02),
        dec!(1000),
        dec!(300),
    )];
    let report = run(&lines, &payments, &table, 2025);
    assert_eq!(report.summary.base, dec!(0.00));
    assert_eq!(report.summary.credit, Some(dec!(0.00)));
    assert_eq!(report.summary.tax_due, Some(dec!(0.00)));
    assert_eq!(report.summary.carried_out, dec!(600.00));
    assert!(!report.doubts.contains(&AbroadDoubt::AbroadCreditWithLoss));
}

#[test]
fn treasury_interest_is_not_withheld_and_a_withholding_would_be_refundable() {
    let table = ptax(&[(date!(2025 - 05 - 15), dec!(5.69), dec!(5.70))]);
    let mut interest = dividend("T-NOTE", date!(2025 - 05 - 15), dec!(285), Decimal::ZERO);
    interest.kind = AbroadKind::Treasury;
    interest.income = Some(UsIncome::TreasuryInterest);
    let clean = run(&[], &[interest.clone()], &table, 2025);
    assert_eq!(clean.summary.tax_due, Some(dec!(42.75)));
    interest.withheld = dec!(85.50);
    let refundable = run(&[], &[interest], &table, 2025);
    assert_eq!(refundable.summary.credit, None);
    assert!(refundable
        .notices
        .contains(&AbroadNotice::RefundableWithholding));
}

#[test]
fn bens_e_direitos_carry_both_year_ends_at_cost_in_reais() {
    let table = ptax(&[
        (date!(2024 - 11 - 04), dec!(5.79), dec!(5.80)),
        (date!(2025 - 03 - 10), dec!(4.99), dec!(5.00)),
        (date!(2025 - 09 - 15), dec!(5.49), dec!(5.50)),
    ]);
    let lines = vec![
        line(
            "XMPL",
            Kind::Buy,
            date!(2024 - 11 - 04),
            1,
            dec!(10),
            Some(dec!(50)),
        ),
        line(
            "XMPL",
            Kind::Buy,
            date!(2025 - 03 - 10),
            2,
            dec!(10),
            Some(dec!(70)),
        ),
        line(
            "XMPL",
            Kind::Sell,
            date!(2025 - 09 - 15),
            3,
            dec!(5),
            Some(dec!(80)),
        ),
    ];
    let report = run(&lines, &[], &table, 2025);
    let asset = &report.assets[0];
    assert_eq!(
        (asset.group, asset.code, asset.country),
        ("03", "01", "249")
    );
    // 31/12/2024: 10 × US$ 50 × 5,80 = R$ 2.900.
    assert_eq!(asset.previous.quantity, dec!(10));
    assert_eq!(asset.previous.cost, dec!(2900.00));
    assert_eq!(asset.previous.foreign_cost, Some(dec!(500.00)));
    // 31/12/2025: custo total R$ 6.400 por 20; vendeu 5: fica R$ 4.800 em 15.
    assert_eq!(asset.current.quantity, dec!(15));
    assert_eq!(asset.current.cost, dec!(4800.00));
    assert_eq!(asset.current.foreign_cost, Some(dec!(900.00)));
    // Venda: 5 × 80 × 5,50 = R$ 2.200 − R$ 1.600 de custo.
    assert_eq!(asset.result, dec!(600.00));
    assert!(report.doubts.contains(&AbroadDoubt::AbroadCodes));
}

#[test]
fn the_opening_keeps_its_recorded_rate_and_the_law_starts_in_2024() {
    let table = ptax(&[(date!(2025 - 09 - 15), dec!(5.49), dec!(5.50))]);
    let mut opening = line(
        "XMPL",
        Kind::Opening,
        date!(2023 - 05 - 02),
        1,
        dec!(10),
        Some(dec!(100)),
    );
    opening.entry.fx_rate = dec!(5);
    let lines = vec![
        opening,
        // Venda de 2023: regime antigo, fora daqui; só mexe na posição.
        line(
            "XMPL",
            Kind::Sell,
            date!(2023 - 08 - 01),
            2,
            dec!(2),
            Some(dec!(100)),
        ),
        line(
            "XMPL",
            Kind::Sell,
            date!(2025 - 09 - 15),
            3,
            dec!(8),
            Some(dec!(110)),
        ),
    ];
    let mut with_2023 = table.clone();
    with_2023.insert(
        date!(2023 - 08 - 01),
        Ptax {
            buy: dec!(4.79),
            sell: dec!(4.80),
        },
    );
    let report = run(&lines, &[], &with_2023, 2025);
    assert_eq!(report.realizations.len(), 1);
    // Custo de 8 a R$ 500 cada (US$ 100 × 5); venda 8 × 110 × 5,50 = R$ 4.840.
    assert_eq!(report.realizations[0].cost, dec!(4000.00));
    assert_eq!(report.realizations[0].result, dec!(840.00));
    assert!(report
        .notices
        .contains(&AbroadNotice::OpeningAtRecordedRate));
    assert_eq!(
        assess(
            &AbroadInput {
                lines: &lines,
                payments: &[],
                ptax: &with_2023,
                start: AbroadStart::default(),
            },
            2023
        )
        .unwrap_err(),
        TaxError::NoRulesForYear(2023)
    );
}

#[test]
fn unknown_cost_and_unclassified_payments_stay_out() {
    let table = ptax(&[(date!(2025 - 09 - 15), dec!(5.49), dec!(5.50))]);
    let lines = vec![
        line(
            "NOCO",
            Kind::Opening,
            date!(2025 - 01 - 02),
            1,
            dec!(10),
            None,
        ),
        line(
            "NOCO",
            Kind::Sell,
            date!(2025 - 09 - 15),
            2,
            dec!(10),
            Some(dec!(10)),
        ),
    ];
    let mut other = dividend("XMPL", date!(2025 - 09 - 15), dec!(50), Decimal::ZERO);
    other.income = None;
    let report = run(&lines, &[other], &table, 2025);
    let reasons: Vec<AbroadSkipReason> = report.skipped.iter().map(|s| s.reason).collect();
    assert_eq!(
        reasons,
        vec![
            AbroadSkipReason::UnknownCost,
            AbroadSkipReason::UnclassifiedPayment
        ]
    );
    assert_eq!(report.summary.base, dec!(0.00));
}

proptest! {
    /// A base e o prejuízo que passa adiante fecham com o resultado do ano:
    /// base − prejuízo que sai = ganhos + rendimentos − perdas − prejuízo que
    /// entrou; e um dos dois é sempre zero.
    #[test]
    fn base_and_carry_close_the_year(
        gains in 0i64..1_000_000,
        losses in 0i64..1_000_000,
        income in 0i64..1_000_000,
        carried in 0i64..1_000_000,
    ) {
        let totals = YearTotals {
            gains: Decimal::new(gains, 2),
            losses: Decimal::new(losses, 2),
            income: Decimal::new(income, 2),
        };
        let (s, _) = summarize(totals, Decimal::new(carried, 2), dec!(0.15), &[], false);
        prop_assert_eq!(
            s.base - s.carried_out,
            totals.gains + totals.income - totals.losses - Decimal::new(carried, 2)
        );
        prop_assert!(s.base.is_zero() || s.carried_out.is_zero());
        prop_assert!(s.tax_due.unwrap() >= Decimal::ZERO);
    }
}

/// Um Treasury fictício pelo CUSIP: 50 lotes de US$ 100 de face comprados
/// pelo preço sujo de US$ 101,50 o lote em 10/03/2025 (PTAX de venda 5,00),
/// um cupom de R$ 600 em 15/06/2025 (juro, sem retenção lá) e o vencimento em
/// 15/12/2025 a US$ 100 o lote (PTAX de venda 5,40).
#[test]
fn a_treasury_coupon_is_taxed_interest_and_its_maturity_is_a_gain_in_reais() {
    let table = ptax(&[
        (date!(2025 - 03 - 10), dec!(4.99), dec!(5.00)),
        (date!(2025 - 06 - 13), dec!(5.19), dec!(5.20)),
        (date!(2025 - 12 - 15), dec!(5.39), dec!(5.40)),
    ]);
    let treasury = |kind, day, seq, price| AbroadLine {
        kind: AbroadKind::Treasury,
        name: "Treasury Note 4% 15/12/2025".into(),
        ..line("91282CZZ7", kind, day, seq, dec!(50), Some(price))
    };
    let lines = vec![
        treasury(Kind::Buy, date!(2025 - 03 - 10), 1, dec!(101.5)),
        treasury(Kind::Redemption, date!(2025 - 12 - 15), 2, dec!(100)),
    ];
    let coupon = AbroadPayment {
        key: "91282CZZ7".into(),
        name: "Treasury Note 4% 15/12/2025".into(),
        kind: AbroadKind::Treasury,
        income: Some(UsIncome::TreasuryInterest),
        pay_date: date!(2025 - 06 - 15),
        gross: dec!(600),
        withheld: Decimal::ZERO,
    };
    let report = run(&lines, &[coupon], &table, 2025);

    // Custo 50 × 101,50 × 5,00 = 25.375; resgate 50 × 100 × 5,40 = 27.000:
    // a variação cambial do principal é rendimento (Lei 14.754, art. 3º).
    let redemption = &report.realizations[0];
    assert_eq!(redemption.kind, RealizationKind::Redemption);
    assert_eq!(redemption.cost, dec!(25375));
    assert_eq!(redemption.proceeds, dec!(27000));
    assert_eq!(redemption.result, dec!(1625));
    // O cupom é juro: 15% sem nada a deduzir.
    assert_eq!(report.incomes[0].income, UsIncome::TreasuryInterest);
    assert_eq!(report.incomes[0].foreign_tax, Decimal::ZERO);
    assert_eq!(report.summary.base, dec!(2225));
    assert_eq!(report.summary.tax_due, Some(dec!(333.75)));
    // Bens e Direitos: título público e privado sujeito à tributação (04/02).
    let asset = &report.assets[0];
    assert_eq!((asset.group, asset.code), ("04", "02"));
    assert_eq!(asset.previous.quantity, Decimal::ZERO);
    assert_eq!(asset.current.quantity, Decimal::ZERO);
    assert_eq!(asset.result, dec!(2225));
    // Os juros acumulados pagos na compra ficaram no custo: dúvida § 5.22.
    assert!(report.doubts.contains(&AbroadDoubt::AbroadAccruedInterest));
    assert!(!report
        .notices
        .contains(&AbroadNotice::RefundableWithholding));
    // Sem Treasury, a dúvida não aparece.
    let (stock, table) = gain_case();
    assert!(!run(&stock, &[], &table, 2025)
        .doubts
        .contains(&AbroadDoubt::AbroadAccruedInterest));
}
