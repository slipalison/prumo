//! Conferência das fórmulas contra resultados publicados pelo Tesouro
//! americano (leilões no "Treasury Securities Auctions Data" do Fiscal Data,
//! que traz o preço que o próprio Tesouro calculou pela fórmula do 31 CFR 356,
//! Appendix B) e casos montados à mão.

use super::*;
use proptest::prelude::*;
use rust_decimal_macros::dec;
use time::macros::date;

/// Treasury Note de 5 anos, CUSIP 91282CJN2, leilão de 27/11/2023: cupom
/// 4,375%, emitida em 30/11/2023, vence em 30/11/2028, taxa de corte 4,420% e
/// preço 99,800095 (Fiscal Data, `auctions_query`).
fn five_year_note() -> Security {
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

/// TIPS de 10 anos, CUSIP 91282CRE3, reabertura de 17/09/2026: cupom 2,375%,
/// dated date 15/07/2026, liquidação 30/09/2026, taxa real de corte 2,653%,
/// preço real 97,612784, juros acumulados reais 4,969430 por 1.000, CPI de
/// referência 333,96974 na dated date e 333,91913 na liquidação (index ratio
/// 0,99985), preço corrigido 97,598142 (Fiscal Data, `auctions_query`).
fn ten_year_tips() -> Security {
    Security {
        cusip: "91282CRE3".into(),
        kind: SecurityKind::Tips,
        coupon_rate: dec!(2.375),
        issue_date: date!(2026 - 07 - 31),
        dated_date: date!(2026 - 07 - 15),
        first_coupon: Some(date!(2027 - 01 - 15)),
        maturity: date!(2036 - 07 - 15),
        ref_cpi_base: Some(dec!(333.96974)),
        term: "10-Year".into(),
    }
}

fn bill(issue: Date, maturity: Date) -> Security {
    Security {
        cusip: "912797WJ2".into(),
        kind: SecurityKind::Bill,
        coupon_rate: Decimal::ZERO,
        issue_date: issue,
        dated_date: issue,
        first_coupon: None,
        maturity,
        ref_cpi_base: None,
        term: "52-Week".into(),
    }
}

fn close(actual: f64, expected: f64, tolerance: f64) -> bool {
    (actual - expected).abs() <= tolerance
}

// ------------------------------------------------------------------ CUSIP --

#[test]
fn cusip_check_digits_match_published_cusips() {
    for cusip in [
        "91282CJN2",
        "91282CRE3",
        "912797WJ2",
        "912810FD5",
        "037833100",
    ] {
        assert!(is_valid_cusip(cusip), "{cusip}");
    }
    assert_eq!(cusip_check_digit("91282CJN"), Some(2));
    assert_eq!(cusip_check_digit("03783310"), Some(0));
}

#[test]
fn a_wrong_digit_or_shape_is_not_a_cusip() {
    for text in [
        "91282CJN3",
        "91282CJN",
        "91282CJN22",
        "91282cjn2",
        "91282CJ-2",
        "",
        "ÁÁÁÁÁÁÁÁ2",
        "91282CJNX",
    ] {
        assert!(!is_valid_cusip(text), "{text}");
    }
    assert_eq!(normalize_cusip(" 91282cjn2 ").as_deref(), Some("91282CJN2"));
    assert_eq!(normalize_cusip("9128 2CJN2").as_deref(), Some("91282CJN2"));
    assert_eq!(normalize_cusip("91282CJN3"), None);
}

#[test]
fn quote_symbols_carry_the_prefix() {
    assert_eq!(quote_symbol("91282CJN2"), "UST-91282CJN2");
    assert_eq!(cusip_of_quote("UST-91282CJN2"), Some("91282CJN2"));
    assert_eq!(cusip_of_quote("UST-91282CJN3"), None);
    assert_eq!(cusip_of_quote("AAPL"), None);
}

proptest! {
    /// Todo prefixo de 8 caracteres tem um e só um dígito que fecha o CUSIP.
    #[test]
    fn exactly_one_check_digit_closes_a_prefix(prefix in "[0-9A-Z]{8}") {
        let valid: Vec<u32> = (0..10)
            .filter(|d| is_valid_cusip(&format!("{prefix}{d}")))
            .collect();
        prop_assert_eq!(valid.len(), 1);
        prop_assert_eq!(Some(valid[0]), cusip_check_digit(&prefix));
    }
}

// ----------------------------------------------------------------- datas --

#[test]
fn coupon_dates_follow_the_end_of_month_rule() {
    assert_eq!(
        shift_months(date!(2028 - 11 - 30), -6),
        Some(date!(2028 - 05 - 31))
    );
    assert_eq!(
        shift_months(date!(2028 - 08 - 15), -6),
        Some(date!(2028 - 02 - 15))
    );
    assert_eq!(
        shift_months(date!(2026 - 08 - 31), -6),
        Some(date!(2026 - 02 - 28))
    );
    assert_eq!(
        shift_months(date!(2027 - 02 - 28), 6),
        Some(date!(2027 - 08 - 31))
    );
    let note = five_year_note();
    let coupons = note.coupon_dates();
    assert_eq!(coupons.len(), 10);
    assert_eq!(coupons.first(), Some(&date!(2024 - 05 - 31)));
    assert_eq!(coupons.get(1), Some(&date!(2024 - 11 - 30)));
    assert_eq!(coupons.last(), Some(&date!(2028 - 11 - 30)));
    assert!(bill(date!(2026 - 10 - 01), date!(2027 - 09 - 30))
        .coupon_dates()
        .is_empty());
}

#[test]
fn the_name_says_kind_coupon_and_maturity() {
    assert_eq!(five_year_note().name(), "Treasury Note 4,375% 30/11/2028");
    assert_eq!(ten_year_tips().name(), "TIPS 2,375% 15/07/2036");
    assert_eq!(
        bill(date!(2026 - 10 - 01), date!(2027 - 09 - 30)).name(),
        "Treasury Bill 30/09/2027"
    );
}

// --------------------------------------------------------- juros acumulados --

#[test]
fn accrued_interest_is_actual_over_actual_between_coupons() {
    let note = five_year_note();
    // 91 dos 183 dias do período 30/11/2023 → 31/05/2024.
    assert_eq!(
        note.accrued_interest(date!(2024 - 02 - 29)).round_dp(6),
        dec!(1.087773)
    );
    // No dia do cupom, recomeça do zero; na emissão e no vencimento, zero.
    assert_eq!(note.accrued_interest(date!(2024 - 05 - 31)), Decimal::ZERO);
    assert_eq!(note.accrued_interest(date!(2023 - 11 - 30)), Decimal::ZERO);
    assert_eq!(note.accrued_interest(date!(2028 - 11 - 30)), Decimal::ZERO);
    // Um dia depois do cupom: 1/183 do meio cupom.
    assert_eq!(
        note.accrued_interest(date!(2024 - 06 - 01)).round_dp(6),
        (dec!(2.1875) / dec!(183)).round_dp(6)
    );
    // O TIPS da reabertura: 77 dos 184 dias, 4,969430 por 1.000 no leilão.
    assert_eq!(
        ten_year_tips()
            .accrued_interest(date!(2026 - 09 - 30))
            .round_dp(6),
        dec!(0.496943)
    );
}

#[test]
fn irregular_first_coupons_pay_what_accrued() {
    let short = Security {
        dated_date: date!(2026 - 01 - 15),
        issue_date: date!(2026 - 01 - 15),
        first_coupon: Some(date!(2026 - 05 - 15)),
        maturity: date!(2030 - 11 - 15),
        coupon_rate: dec!(4),
        ..five_year_note()
    };
    // Curto: 120 dos 181 dias de 15/11/2025 a 15/05/2026.
    assert_eq!(
        short.coupon_amount(date!(2026 - 05 - 15)).round_dp(6),
        (dec!(2) * dec!(120) / dec!(181)).round_dp(6)
    );
    assert_eq!(short.coupon_amount(date!(2026 - 11 - 15)), dec!(2));
    // Longo: o primeiro cupom pula 15/05/2026 e paga o período e mais um.
    let long = Security {
        first_coupon: Some(date!(2026 - 11 - 15)),
        ..short.clone()
    };
    assert_eq!(long.coupon_dates().first(), Some(&date!(2026 - 11 - 15)));
    assert_eq!(
        long.coupon_amount(date!(2026 - 11 - 15)).round_dp(6),
        (dec!(2) * dec!(120) / dec!(181) + dec!(2)).round_dp(6)
    );
    // Em agosto o cupom longo já acumulou o pedaço de antes de maio.
    assert!(long.accrued_interest(date!(2026 - 08 - 15)) > dec!(2));
}

// ------------------------------------------------------------- preço e taxa --

#[test]
fn the_auction_price_comes_back_from_the_auction_yield() {
    let note = five_year_note();
    let settle = date!(2023 - 11 - 30);
    let price = dirty_price(&note, settle, 0.0442).unwrap();
    assert!(close(price, 99.800095, 0.000001), "{price}");
    let y = yield_from_dirty(&note, settle, 99.800095).unwrap();
    assert!(close(y * 100.0, 4.420, 0.0005), "{y}");
}

#[test]
fn the_tips_reopening_matches_the_treasury_convention() {
    let tips = ten_year_tips();
    let settle = date!(2026 - 09 - 30);
    let accrued = tips.accrued_interest(settle).to_f64().unwrap();
    let clean = dirty_price(&tips, settle, 0.02653).unwrap() - accrued;
    // O Tesouro publicou 97,612784; a convenção "de rua" (composta na fração)
    // daria 97,6149: é a fórmula do Tesouro, com juro simples na fração.
    assert!(close(clean, 97.612784, 0.000001), "{clean}");
    let ratio = index_ratio(dec!(333.91913), dec!(333.96974)).unwrap();
    assert_eq!(ratio, dec!(0.99985));
    let valued = value_from_clean(&tips, settle, dec!(97.612784), Some(ratio)).unwrap();
    assert_eq!(valued.yield_percent, dec!(2.653));
    assert_eq!(
        (valued.clean * ratio).round_dp(6),
        dec!(97.598142),
        "preço corrigido do leilão"
    );
    assert_eq!(
        valued.value_per_lot,
        ((dec!(97.612784) + dec!(0.496943)) * ratio).round_dp(6)
    );
}

#[test]
fn bills_convert_discount_price_and_investment_rate() {
    // 52 semanas, 912797WJ2: desconto 4,400% → 95,551111 → investimento
    // 4,616% (mais de meio ano: a fórmula com um semestre composto).
    let t = 364;
    let price = bill_price_from_discount(0.044, t);
    assert!(close(price, 95.551111, 0.000001), "{price}");
    let year = bill_year_basis(date!(2026 - 10 - 01));
    assert!(close(year, 365.0, 0.0));
    let rate = bill_investment_rate(95.551111, t, year).unwrap();
    assert!(close(rate * 100.0, 4.616, 0.0005), "{rate}");
    assert!(close(
        bill_discount_rate(95.551111, t).unwrap() * 100.0,
        4.4,
        0.00001
    ));
    // 26 semanas, 912797UE5: desconto 4,200% → 97,876667 → 4,351% (até meio
    // ano: juro simples).
    let price = bill_price_from_discount(0.042, 182);
    assert!(close(price, 97.876667, 0.000001), "{price}");
    let rate = bill_investment_rate(97.876667, 182, 365.0).unwrap();
    assert!(close(rate * 100.0, 4.351, 0.0005), "{rate}");
    // O preço pela taxa de investimento é o inverso das duas fórmulas.
    for (rate, days) in [(0.04616, 364), (0.04351, 182)] {
        let back = bill_price_from_investment_rate(rate, days, 365.0);
        let again = bill_investment_rate(back, days, 365.0).unwrap();
        assert!(close(again, rate, 1e-12));
    }
}

#[test]
fn the_year_basis_is_366_when_a_leap_day_follows() {
    assert!(close(bill_year_basis(date!(2027 - 06 - 01)), 366.0, 0.0));
    assert!(close(bill_year_basis(date!(2028 - 03 - 01)), 365.0, 0.0));
    assert!(close(bill_year_basis(date!(2028 - 02 - 28)), 366.0, 0.0));
}

#[test]
fn a_bill_valued_from_its_price_reports_both_rates() {
    let security = bill(date!(2026 - 10 - 01), date!(2027 - 09 - 30));
    let valued = value_from_clean(&security, date!(2026 - 10 - 01), dec!(95.551111), None).unwrap();
    assert_eq!(valued.accrued, Decimal::ZERO);
    assert_eq!(valued.dirty, dec!(95.551111));
    assert_eq!(valued.yield_percent, dec!(4.616));
    assert_eq!(valued.discount_rate, Some(dec!(4.4)));
    assert_eq!(valued.current_yield, None);
    assert_eq!(valued.value_per_lot, dec!(95.551111));
    // Um único fluxo no vencimento: a duration fica perto do prazo em anos.
    let duration = valued.modified_duration.unwrap().to_f64().unwrap();
    assert!(close(duration, 364.0 / 365.0 / 1.023, 0.01), "{duration}");
}

#[test]
fn current_yield_and_duration_of_the_five_year_note() {
    let note = five_year_note();
    assert_eq!(current_yield(&note, dec!(99.800095)), Some(dec!(4.384)));
    let duration = modified_duration(&note, date!(2023 - 11 - 30), 0.0442).unwrap();
    assert!(close(duration, 4.446, 0.001), "{duration}");
    // ΔP/P ≈ −D × Δy para um passo pequeno.
    let p0 = dirty_price(&note, date!(2023 - 11 - 30), 0.0442).unwrap();
    let p1 = dirty_price(&note, date!(2023 - 11 - 30), 0.0452).unwrap();
    assert!(close((p1 - p0) / p0, -duration * 0.001, 0.0002));
}

#[test]
fn nothing_is_valued_on_or_after_maturity() {
    let note = five_year_note();
    assert_eq!(dirty_price(&note, date!(2028 - 11 - 30), 0.04), None);
    assert_eq!(
        value_from_clean(&note, date!(2029 - 01 - 01), dec!(100), None),
        Err(ValuationError::Matured)
    );
}

proptest! {
    /// Preço e taxa são inversos em qualquer dia da vida da Note.
    #[test]
    fn price_and_yield_round_trip(offset in 0i64..1800, y in 0.001f64..0.15) {
        let note = five_year_note();
        let settle = note.dated_date + Duration::days(offset);
        let dirty = dirty_price(&note, settle, y).unwrap();
        let back = yield_from_dirty(&note, settle, dirty).unwrap();
        prop_assert!((back - y).abs() < 1e-9);
    }

    /// O preço cai quando a taxa sobe.
    #[test]
    fn price_falls_as_yield_rises(offset in 0i64..1800, y in 0.0f64..0.14) {
        let note = five_year_note();
        let settle = note.dated_date + Duration::days(offset);
        prop_assert!(dirty_price(&note, settle, y).unwrap() > dirty_price(&note, settle, y + 0.01).unwrap());
    }
}

// ------------------------------------------------------------------- TIPS --

#[test]
fn index_ratio_rounds_to_five_places_and_floors_the_principal() {
    assert_eq!(
        index_ratio(dec!(336.87467), dec!(161.74000)),
        Some(dec!(2.08282))
    );
    assert_eq!(index_ratio(dec!(1), dec!(0)), None);
    // Inflação acumulada negativa: o principal no vencimento não fica abaixo
    // da face.
    assert_eq!(maturity_principal(Some(dec!(0.98213))), dec!(100));
    assert_eq!(maturity_principal(Some(dec!(1.05))), dec!(105));
    assert_eq!(maturity_principal(None), dec!(100));
}

#[test]
fn a_tips_needs_the_index_ratio() {
    let tips = ten_year_tips();
    assert_eq!(
        value_from_clean(&tips, date!(2026 - 09 - 30), dec!(97.6), None),
        Err(ValuationError::MissingIndexRatio)
    );
}

// ------------------------------------------------------------------ curva --

fn curve() -> Curve {
    Curve {
        kind: CurveKind::Nominal,
        date: date!(2026 - 12 - 01),
        points: [
            ("1 Mo", 4.30),
            ("1.5 Month", 4.32),
            ("3 Mo", 4.32),
            ("6 Mo", 4.52),
            ("1 Yr", 4.69),
            ("2 Yr", 4.84),
            ("5 Yr", 4.89),
            ("10 Yr", 5.06),
            ("30 Yr", 5.41),
        ]
        .into_iter()
        .map(|(label, rate)| (tenor_years(label).unwrap(), rate))
        .collect(),
    }
}

#[test]
fn tenors_parse_from_the_treasury_headers() {
    assert!(close(tenor_years("1 Mo").unwrap(), 1.0 / 12.0, 1e-12));
    assert!(close(tenor_years("\"1.5 Month\"").unwrap(), 0.125, 1e-12));
    assert!(close(tenor_years("5 YR").unwrap(), 5.0, 0.0));
    assert_eq!(tenor_years("Date"), None);
    assert_eq!(tenor_years("10 Light Yr"), None);
}

#[test]
fn the_curve_interpolates_and_flags_its_ends() {
    let curve = curve();
    let mid = curve.rate_at(1.5).unwrap();
    assert!(close(mid.percent, 4.765, 1e-9) && !mid.extrapolated);
    let short = curve.rate_at(0.01).unwrap();
    assert!(close(short.percent, 4.30, 0.0) && short.extrapolated);
    let long = curve.rate_at(31.0).unwrap();
    assert!(close(long.percent, 5.41, 0.0) && long.extrapolated);
    let empty = Curve {
        points: Vec::new(),
        ..curve
    };
    assert_eq!(empty.rate_at(1.0), None);
}

#[test]
fn valuing_from_the_curve_prices_at_the_interpolated_yield() {
    let note = five_year_note();
    let valued = value_from_curve(&note, &curve(), None).unwrap();
    // 30/11/2028 está a pouco menos de 2 anos de 01/12/2026.
    let RateSource::Curve(rate) = valued.source else {
        panic!("a avaliação veio da curva");
    };
    assert!(rate.percent > 4.69 && rate.percent < 4.84);
    assert_eq!(valued.dirty, valued.clean + valued.accrued);
    assert_eq!(valued.value_per_lot, valued.dirty);
    assert_eq!(valued.index_ratio, None);
    assert!(valued.modified_duration.is_some());
    // TIPS: a curva real e o index ratio do dia.
    let real = Curve {
        kind: CurveKind::Real,
        points: vec![(5.0, 2.69), (10.0, 2.88)],
        ..curve()
    };
    let tips = ten_year_tips();
    let valued = value_from_curve(&tips, &real, Some(dec!(1.00870))).unwrap();
    assert_eq!(
        valued.value_per_lot,
        (valued.dirty * dec!(1.00870)).round_dp(6)
    );
    assert_eq!(
        value_from_curve(&tips, &real, None),
        Err(ValuationError::MissingIndexRatio)
    );
    let matured = Curve {
        date: date!(2037 - 01 - 01),
        ..real
    };
    assert_eq!(
        value_from_curve(&tips, &matured, Some(dec!(1))),
        Err(ValuationError::Matured)
    );
}

#[test]
fn coupons_between_two_days_list_payment_and_amount() {
    let note = five_year_note();
    let coupons = note.coupons_between(date!(2026 - 01 - 01), date!(2026 - 12 - 31));
    assert_eq!(
        coupons,
        vec![
            (date!(2026 - 05 - 31), dec!(2.1875)),
            (date!(2026 - 11 - 30), dec!(2.1875)),
        ]
    );
    assert!(bill(date!(2026 - 10 - 01), date!(2027 - 09 - 30))
        .coupons_between(date!(2026 - 01 - 01), date!(2028 - 01 - 01))
        .is_empty());
}

#[test]
fn the_next_twelve_months_hold_two_semiannual_coupons_even_on_the_eve_of_one() {
    let note = five_year_note();
    // Véspera do cupom de 30/11/2026: os de 30/11/2026 e 31/05/2027, sem o de
    // 30/11/2027, que é 12 meses e um dia à frente.
    let eve = note.coupons_ahead(date!(2026 - 11 - 29));
    assert_eq!(
        eve.iter().map(|(day, _)| *day).collect::<Vec<_>>(),
        vec![date!(2026 - 11 - 30), date!(2027 - 05 - 31)]
    );
    // No dia do cupom, ele já passou: os dois seguintes.
    let paid = note.coupons_ahead(date!(2026 - 11 - 30));
    assert_eq!(
        paid.iter().map(|(day, _)| *day).collect::<Vec<_>>(),
        vec![date!(2027 - 05 - 31), date!(2027 - 11 - 30)]
    );
}

#[test]
fn kinds_and_curves_round_trip() {
    for kind in SecurityKind::ALL {
        assert_eq!(SecurityKind::parse(kind.as_str()), Some(kind));
    }
    assert_eq!(SecurityKind::parse("frn"), None);
    assert_eq!(CurveKind::for_security(SecurityKind::Tips), CurveKind::Real);
    assert_eq!(
        CurveKind::for_security(SecurityKind::Bill),
        CurveKind::Nominal
    );
    for kind in [CurveKind::Nominal, CurveKind::Real] {
        assert_eq!(CurveKind::parse(kind.as_str()), Some(kind));
    }
}
