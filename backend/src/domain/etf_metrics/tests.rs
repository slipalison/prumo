use std::collections::HashMap;

use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::date;
use time::Date;

use super::*;

const TODAY: Date = date!(2026 - 12 - 02);

fn b3() -> EtfData {
    EtfData {
        identified: true,
        ..EtfData::empty(Venue::B3)
    }
}

fn us() -> EtfData {
    EtfData {
        identified: true,
        ..EtfData::empty(Venue::Us)
    }
}

fn stats(holdings: u32, top: Decimal, top10: Decimal) -> PortfolioStats {
    PortfolioStats {
        reference: date!(2026 - 09 - 30),
        net_assets: dec!(1_000_000_000),
        holdings,
        top_weight: Some(top),
        top10_weight: Some(top10),
        lent_share: dec!(0.2),
        government_share: Decimal::ZERO,
        private_share: dec!(0.95),
        fund_share: Decimal::ZERO,
        confidential: false,
    }
}

fn fact<'a>(o: &'a Outcome, label: &str) -> &'a Fact {
    o.evidence
        .facts
        .iter()
        .find(|f| f.label.starts_with(label))
        .unwrap_or_else(|| panic!("sem o fato {label}: {:?}", o.evidence.facts))
}

fn with_median(mut data: EtfData, measure: Measure, value: Decimal) -> EtfData {
    data.medians.insert(
        measure,
        Median {
            value,
            sample: 240,
            reference: Some(date!(2026 - 10 - 31)),
        },
    );
    data
}

#[test]
fn rule_codes_are_the_contract_ids() {
    let codes: Vec<&str> = RULES.iter().map(|r| r.code()).collect();
    assert_eq!(
        codes,
        [
            "etf_fee_max",
            "etf_tracking_12m",
            "etf_net_assets_min",
            "etf_holdings_min",
            "etf_top_weight_max",
            "etf_top10_max",
            "etf_turnover_max",
            "etf_government_only"
        ]
    );
    for rule in RULES {
        assert_eq!(AutoRule::parse(rule.code()), Some(rule));
        assert!(!rule.label().is_empty());
    }
    assert_eq!(
        answer(AutoRule::EtfAgeMin, &b3(), TODAY).evidence.reason,
        Some(Reason::WrongKind)
    );
    for m in Measure::ALL {
        assert_eq!(Measure::parse(m.code()), Some(m));
    }
}

#[test]
fn without_identification_or_sec_nothing_is_answered() {
    let unknown = EtfData::empty(Venue::B3);
    for (_, o) in answers(&unknown, TODAY) {
        assert_eq!(o.answer, None);
        assert_eq!(o.evidence.reason, Some(Reason::NotAnEtf));
    }
    let off = EtfData {
        sec_disabled: true,
        ..us()
    };
    for (_, o) in answers(&off, TODAY) {
        assert_eq!(o.evidence.reason, Some(Reason::SecDisabled));
    }
}

#[test]
fn a_listed_etf_without_its_cnpj_yet_waits_for_the_cvm_data() {
    // O detalhe da B3 (o CNPJ) ainda não foi lido: as regras da CVM ficam com
    // `etf_data_pending`; a distância (pela sigla) e o giro seguem a regra deles.
    let pending = EtfData {
        cnpj_pending: true,
        ..b3()
    };
    for (rule, o) in answers(&pending, TODAY) {
        assert_eq!(o.answer, None, "{rule:?}");
        let expected = match rule {
            AutoRule::EtfTracking12m => Reason::Pending,
            AutoRule::EtfTurnoverMax => Reason::NoOpenData,
            _ => Reason::EtfDataPending,
        };
        assert_eq!(o.evidence.reason, Some(expected), "{rule:?}");
    }
}

#[test]
fn the_index_key_is_the_recognized_index_only() {
    let key = |name: &str| index_key(name).map(|k| k.code);
    assert_eq!(key("FICTICIO IBOVESPA FUNDO DE INDICE"), Some("IBOV"));
    assert_eq!(key("FICTICIO S&P 500 FUNDO DE INDICE"), Some("SP500"));
    assert_eq!(key("FICTICIO IFIX FUNDO DE INDICE"), Some("IFIX"));
    // IMA-B, IMA-B 5 e IMA-B 5+ são índices diferentes que o nome não separa.
    assert_eq!(key("FICTICIO IMA-B 5 FUNDO DE INDICE"), None);
    assert_eq!(key("FICTICIO BITCOIN FUNDO DE INDICE"), None);
}

#[test]
fn net_assets_answers_with_where_the_etf_stands() {
    let mut data = with_median(b3(), Measure::NetAssets, dec!(150_000_000));
    data.net_assets = Some(NetAssets {
        value: dec!(16_980_000_000),
        on: date!(2026 - 11 - 30),
    });
    let o = answer(AutoRule::EtfNetAssetsMin, &data, TODAY);
    assert_eq!(o.answer, Some(true));
    assert_eq!(o.evidence.source, EvidenceSource::CvmFundRegistry);
    assert_eq!(fact(&o, "patrimônio").unit, Unit::Brl);
    let median = fact(&o, "mediana dos ETFs da B3");
    assert!(median.key);
    assert_eq!(median.value, "150000000");
    assert_eq!(
        o.evidence.period.as_ref().map(|p| p.to.as_str()),
        Some("2026-11-30")
    );

    data.net_assets = Some(NetAssets {
        value: dec!(40_000_000),
        on: date!(2026 - 11 - 30),
    });
    assert_eq!(
        answer(AutoRule::EtfNetAssetsMin, &data, TODAY).answer,
        Some(false)
    );
    data.net_assets = Some(NetAssets {
        value: dec!(400_000_000),
        on: date!(2026 - 05 - 31),
    });
    let stale = answer(AutoRule::EtfNetAssetsMin, &data, TODAY);
    assert_eq!(stale.evidence.reason, Some(Reason::StaleData));
    data.net_assets = None;
    assert_eq!(
        answer(AutoRule::EtfNetAssetsMin, &data, TODAY)
            .evidence
            .reason,
        Some(Reason::NoCvmData)
    );

    let mut usd = us();
    usd.net_assets = Some(NetAssets {
        value: dec!(881_268_883_563.93),
        on: date!(2026 - 09 - 30),
    });
    let o = answer(AutoRule::EtfNetAssetsMin, &usd, TODAY);
    assert_eq!(o.answer, Some(true));
    assert_eq!(o.evidence.source, EvidenceSource::SecNport);
    assert_eq!(fact(&o, "patrimônio").unit, Unit::Usd);
}

#[test]
fn concentration_rules_read_the_portfolio() {
    let mut data = with_median(b3(), Measure::Top10Weight, dec!(0.61));
    data.portfolio = Some(stats(77, dec!(0.0969), dec!(0.5321)));
    assert_eq!(
        answer(AutoRule::EtfHoldingsMin, &data, TODAY).answer,
        Some(true)
    );
    assert_eq!(
        answer(AutoRule::EtfTopWeightMax, &data, TODAY).answer,
        Some(true)
    );
    let top10 = answer(AutoRule::EtfTop10Max, &data, TODAY);
    assert_eq!(top10.answer, Some(false));
    assert_eq!(top10.evidence.source, EvidenceSource::CvmPortfolio);
    assert_eq!(fact(&top10, "10 maiores").value, "0.5321");
    assert!(fact(&top10, "mediana").key);

    data.portfolio = Some(stats(12, dec!(0.25), dec!(0.95)));
    assert_eq!(
        answer(AutoRule::EtfHoldingsMin, &data, TODAY).answer,
        Some(false)
    );
    assert_eq!(
        answer(AutoRule::EtfTopWeightMax, &data, TODAY).answer,
        Some(false)
    );

    let mut confidential = stats(80, dec!(0.1), dec!(0.4));
    confidential.confidential = true;
    data.portfolio = Some(confidential);
    assert_eq!(
        answer(AutoRule::EtfHoldingsMin, &data, TODAY)
            .evidence
            .reason,
        Some(Reason::ConfidentialPortfolio)
    );
    let mut old = stats(80, dec!(0.1), dec!(0.4));
    old.reference = date!(2026 - 05 - 31);
    data.portfolio = Some(old);
    assert_eq!(
        answer(AutoRule::EtfTop10Max, &data, TODAY).evidence.reason,
        Some(Reason::StaleData)
    );
    let mut empty = stats(0, Decimal::ZERO, Decimal::ZERO);
    empty.top_weight = None;
    empty.top10_weight = None;
    data.portfolio = Some(empty);
    assert_eq!(
        answer(AutoRule::EtfTopWeightMax, &data, TODAY)
            .evidence
            .reason,
        Some(Reason::MissingFigure)
    );
    assert_eq!(
        answer(AutoRule::EtfTop10Max, &data, TODAY).evidence.reason,
        Some(Reason::MissingFigure)
    );
    data.portfolio = None;
    assert_eq!(
        answer(AutoRule::EtfHoldingsMin, &data, TODAY)
            .evidence
            .reason,
        Some(Reason::NoCvmData)
    );
}

#[test]
fn government_only_admits_repo_and_cash_but_not_credit() {
    let mut data = b3();
    let mut p = stats(12, dec!(0.3), dec!(1));
    p.government_share = dec!(0.998);
    p.private_share = dec!(0.002);
    data.portfolio = Some(p);
    assert_eq!(
        answer(AutoRule::EtfGovernmentOnly, &data, TODAY).answer,
        Some(true)
    );
    p.government_share = dec!(0.7);
    p.private_share = dec!(0.3);
    data.portfolio = Some(p);
    let o = answer(AutoRule::EtfGovernmentOnly, &data, TODAY);
    assert_eq!(o.answer, Some(false));
    assert!(fact(&o, "crédito privado").key);
    let o = answer(AutoRule::EtfGovernmentOnly, &us(), TODAY);
    assert_eq!(o.evidence.reason, Some(Reason::NoOpenData));
}

fn estimate(rate: Decimal) -> FeeEstimate {
    FeeEstimate {
        rate,
        from: date!(2025 - 04 - 01),
        to: date!(2026 - 03 - 31),
        months: 12,
        expenses: dec!(12_689_000),
        average_net_assets: dec!(6_400_000_000),
        method: FeeMethod::CompleteExercise,
    }
}

#[test]
fn fee_estimate_answers_outside_the_tolerance_band_only() {
    let mut data = with_median(b3(), Measure::FeeEstimate, dec!(0.0045));
    data.fee = Some(Fee::Estimate(estimate(dec!(0.00198))));
    let o = answer(AutoRule::EtfFeeMax, &data, TODAY);
    assert_eq!(o.answer, Some(true));
    assert_eq!(o.evidence.source, EvidenceSource::CvmExpenseEstimate);
    assert_eq!(fact(&o, "taxa estimada").value, "0.00198");
    assert_eq!(fact(&o, "onde confirmar").value, FEE_WHERE_TO_CONFIRM);
    assert!(fact(&o, "mediana").key);
    let period = o.evidence.period.clone().unwrap_or(Period {
        from: String::new(),
        to: String::new(),
    });
    assert_eq!(
        (period.from.as_str(), period.to.as_str()),
        ("2025-04-01", "2026-03-31")
    );

    data.fee = Some(Fee::Estimate(estimate(dec!(0.0060))));
    assert_eq!(
        answer(AutoRule::EtfFeeMax, &data, TODAY).answer,
        Some(false)
    );
    // A até 0,05 p.p. do limiar, para os dois lados: sem resposta.
    for near in [dec!(0.0026), dec!(0.0030), dec!(0.0035)] {
        data.fee = Some(Fee::Estimate(estimate(near)));
        let o = answer(AutoRule::EtfFeeMax, &data, TODAY);
        assert_eq!(o.answer, None, "{near}");
        assert_eq!(o.evidence.reason, Some(Reason::EstimateNearThreshold));
        assert_eq!(
            fact(&o, "taxa estimada").value,
            near.normalize().to_string()
        );
    }
    let mut old = estimate(dec!(0.001));
    old.to = date!(2024 - 03 - 31);
    data.fee = Some(Fee::Estimate(old));
    assert_eq!(
        answer(AutoRule::EtfFeeMax, &data, TODAY).evidence.reason,
        Some(Reason::StaleData)
    );
    data.fee = None;
    let o = answer(AutoRule::EtfFeeMax, &data, TODAY);
    assert_eq!(o.evidence.reason, Some(Reason::NoLedgerData));
    assert_eq!(fact(&o, "onde confirmar").value, FEE_WHERE_TO_CONFIRM);
}

#[test]
fn fee_of_a_fund_of_funds_warns_the_foreign_fee_is_out() {
    let mut data = b3();
    data.fee = Some(Fee::Estimate(estimate(dec!(0.002))));
    let mut p = stats(1, dec!(0.998), dec!(0.998));
    p.fund_share = dec!(0.998);
    data.portfolio = Some(p);
    let o = answer(AutoRule::EtfFeeMax, &data, TODAY);
    let warning = &fact(&o, "atenção").value;
    assert!(
        warning.contains("fundo de fora não está somada"),
        "{warning}"
    );
    assert!(warning.contains("X1"), "{warning}");
}

#[test]
fn us_fee_and_turnover_come_from_the_prospectus() {
    let mut data = us();
    data.fee = Some(Fee::Declared {
        rate: dec!(0.0003),
        net: false,
        period_end: Some(date!(2026 - 03 - 31)),
        filed: date!(2026 - 07 - 27),
    });
    data.turnover = Some(Turnover {
        rate: dec!(0.03),
        period_end: Some(date!(2026 - 03 - 31)),
        filed: date!(2026 - 07 - 27),
    });
    let fee = answer(AutoRule::EtfFeeMax, &data, TODAY);
    assert_eq!(fee.answer, Some(true));
    assert_eq!(fee.evidence.source, EvidenceSource::SecRiskReturn);
    assert_eq!(
        answer(AutoRule::EtfTurnoverMax, &data, TODAY).answer,
        Some(true)
    );
    data.fee = Some(Fee::Declared {
        rate: dec!(0.0095),
        net: true,
        period_end: None,
        filed: date!(2026 - 07 - 27),
    });
    data.turnover = Some(Turnover {
        rate: dec!(1.2),
        period_end: None,
        filed: date!(2026 - 07 - 27),
    });
    let fee = answer(AutoRule::EtfFeeMax, &data, TODAY);
    assert_eq!(fee.answer, Some(false));
    assert!(fact(&fee, "taxa total líquida").key);
    assert_eq!(
        answer(AutoRule::EtfTurnoverMax, &data, TODAY).answer,
        Some(false)
    );
    data.fee = Some(Fee::Declared {
        rate: dec!(0.001),
        net: true,
        period_end: None,
        filed: date!(2024 - 07 - 27),
    });
    data.turnover = Some(Turnover {
        rate: dec!(0.1),
        period_end: None,
        filed: date!(2024 - 07 - 27),
    });
    assert_eq!(
        answer(AutoRule::EtfFeeMax, &data, TODAY).evidence.reason,
        Some(Reason::StaleData)
    );
    assert_eq!(
        answer(AutoRule::EtfTurnoverMax, &data, TODAY)
            .evidence
            .reason,
        Some(Reason::StaleData)
    );
    data.fee = None;
    data.turnover = None;
    assert_eq!(
        answer(AutoRule::EtfFeeMax, &data, TODAY).evidence.reason,
        Some(Reason::NoSecData)
    );
    assert_eq!(
        answer(AutoRule::EtfTurnoverMax, &data, TODAY)
            .evidence
            .reason,
        Some(Reason::NoSecData)
    );
    assert_eq!(
        answer(AutoRule::EtfTurnoverMax, &b3(), TODAY)
            .evidence
            .reason,
        Some(Reason::NoOpenData)
    );
}

#[test]
fn tracking_by_closing_price_says_so() {
    let mut data = with_median(b3(), Measure::Tracking12m, dec!(-0.004));
    data.tracking = Some(Tracking::Price(PriceTracking {
        index_label: "Ibovespa".into(),
        from: date!(2025 - 11 - 28),
        to: date!(2026 - 11 - 30),
        etf_return: dec!(0.3473),
        index_return: dec!(0.3395),
    }));
    let o = answer(AutoRule::EtfTracking12m, &data, TODAY);
    assert_eq!(o.answer, Some(true));
    assert_eq!(o.evidence.source, EvidenceSource::B3PriceTracking);
    assert!(fact(&o, "diferença para o índice (pelo preço de fechamento)").key);
    assert_eq!(fact(&o, "diferença").value, "0.0078");
    assert!(fact(&o, "retorno do índice (Ibovespa)")
        .value
        .starts_with("0.3395"));

    data.tracking = Some(Tracking::Price(PriceTracking {
        index_label: "Small Cap (SMLL)".into(),
        from: date!(2025 - 11 - 28),
        to: date!(2026 - 11 - 30),
        etf_return: dec!(0.10),
        index_return: dec!(0.125),
    }));
    assert_eq!(
        answer(AutoRule::EtfTracking12m, &data, TODAY).answer,
        Some(false)
    );
    data.tracking = Some(Tracking::Price(PriceTracking {
        index_label: "Ibovespa".into(),
        from: date!(2025 - 10 - 01),
        to: date!(2026 - 10 - 01),
        etf_return: dec!(0.1),
        index_return: dec!(0.1),
    }));
    assert_eq!(
        answer(AutoRule::EtfTracking12m, &data, TODAY)
            .evidence
            .reason,
        Some(Reason::StaleData)
    );
    data.tracking = Some(Tracking::Unavailable {
        reason: Reason::IndexNotOpen,
        index_label: Some("IMA-B (ANBIMA)".into()),
    });
    let o = answer(AutoRule::EtfTracking12m, &data, TODAY);
    assert_eq!(o.evidence.reason, Some(Reason::IndexNotOpen));
    assert_eq!(fact(&o, "índice").value, "IMA-B (ANBIMA)");
    data.tracking = None;
    assert_eq!(
        answer(AutoRule::EtfTracking12m, &data, TODAY)
            .evidence
            .reason,
        Some(Reason::Pending)
    );
}

#[test]
fn us_tracking_is_what_the_fund_reports() {
    let mut data = us();
    data.tracking = Some(Tracking::Reported {
        difference: dec!(-0.0002),
        error: Some(dec!(0.0003)),
        report_date: date!(2026 - 03 - 31),
        is_index: Some(true),
    });
    let o = answer(AutoRule::EtfTracking12m, &data, TODAY);
    assert_eq!(o.answer, Some(true));
    assert_eq!(o.evidence.source, EvidenceSource::SecNcen);
    assert_eq!(fact(&o, "erro de aderência").value, "0.0003");
    data.tracking = Some(Tracking::Reported {
        difference: dec!(-0.02),
        error: None,
        report_date: date!(2026 - 03 - 31),
        is_index: Some(true),
    });
    assert_eq!(
        answer(AutoRule::EtfTracking12m, &data, TODAY).answer,
        Some(false)
    );
    data.tracking = Some(Tracking::Reported {
        difference: dec!(0),
        error: None,
        report_date: date!(2026 - 03 - 31),
        is_index: Some(false),
    });
    assert_eq!(
        answer(AutoRule::EtfTracking12m, &data, TODAY)
            .evidence
            .reason,
        Some(Reason::NotAnIndexFund)
    );
    data.tracking = Some(Tracking::Reported {
        difference: dec!(0),
        error: None,
        report_date: date!(2024 - 03 - 31),
        is_index: None,
    });
    assert_eq!(
        answer(AutoRule::EtfTracking12m, &data, TODAY)
            .evidence
            .reason,
        Some(Reason::StaleData)
    );
    data.tracking = None;
    assert_eq!(
        answer(AutoRule::EtfTracking12m, &data, TODAY)
            .evidence
            .reason,
        Some(Reason::NoSecData)
    );
}

fn row(kind: PositionKind, asset: &str, value: Decimal) -> CdaRow {
    CdaRow {
        kind,
        fund_quota: false,
        asset: asset.to_owned(),
        value,
    }
}

#[test]
fn the_lent_share_joins_the_owned_one_in_the_weights() {
    let rows = vec![
        row(PositionKind::Asset, "VALE3", dec!(60)),
        row(PositionKind::Lent, "VALE3", dec!(40)),
        row(PositionKind::Asset, "PETR4", dec!(80)),
        row(PositionKind::Asset, "ITUB4", dec!(50)),
        row(PositionKind::Repo, "compromissada", dec!(30)),
        row(PositionKind::Other, "caixa", dec!(10)),
        row(PositionKind::Other, "valores a pagar", dec!(-20)),
    ];
    let p = aggregate_portfolio(date!(2026 - 09 - 30), dec!(250), &rows, false)
        .unwrap_or_else(|| panic!("sem carteira"));
    assert_eq!(p.holdings, 3);
    assert_eq!(p.top_weight, Some(dec!(0.4)));
    assert_eq!(p.top10_weight, Some(dec!(0.92)));
    assert_eq!(p.lent_share, dec!(0.16));
    assert_eq!(p.government_share, dec!(0.12));
    assert_eq!(p.private_share, dec!(0.92));
    assert!(aggregate_portfolio(date!(2026 - 09 - 30), Decimal::ZERO, &rows, false).is_none());
}

#[test]
fn top10_counts_only_the_ten_largest() {
    let rows: Vec<CdaRow> = (1..=12)
        .map(|i| row(PositionKind::Asset, &format!("A{i}"), Decimal::from(i)))
        .collect();
    let p = aggregate_portfolio(date!(2026 - 09 - 30), dec!(78), &rows, false)
        .unwrap_or_else(|| panic!("sem carteira"));
    assert_eq!(p.holdings, 12);
    // 12 + 11 + ... + 3 = 75.
    assert_eq!(p.top10_weight, Some((dec!(75) / dec!(78)).round_dp(8)));
}

#[test]
fn government_bonds_and_fund_quotas_are_classified() {
    assert_eq!(position_kind("Títulos Públicos"), PositionKind::Government);
    assert_eq!(
        position_kind("Operações Compromissadas"),
        PositionKind::Repo
    );
    assert_eq!(
        position_kind("Ações e outros TVM cedidos em empréstimo"),
        PositionKind::Lent
    );
    for other in [
        "Disponibilidades",
        "Valores a pagar",
        "Valores a receber",
        "Mercado Futuro - Posições compradas",
        "Obrigações por venda a termo a entregar",
        "Compras a termo a receber",
        "Outras operações passivas e exigibilidades",
    ] {
        assert_eq!(position_kind(other), PositionKind::Other, "{other}");
    }
    for asset in [
        "Ações",
        "Debêntures",
        "Investimento no Exterior",
        "Cotas de Fundos",
    ] {
        assert_eq!(position_kind(asset), PositionKind::Asset, "{asset}");
    }
    let mut quota = row(PositionKind::Asset, "IVV", dec!(99));
    quota.fund_quota = true;
    let p = aggregate_portfolio(date!(2026 - 09 - 30), dec!(100), &[quota], false)
        .unwrap_or_else(|| panic!("sem carteira"));
    assert_eq!(p.fund_share, dec!(0.99));
}

#[test]
fn nport_weights_are_summed_by_security() {
    let positions = vec![
        NportPosition {
            asset: "US0378331005".into(),
            weight: dec!(0.07),
        },
        NportPosition {
            asset: "US0378331005".into(),
            weight: dec!(0.0137),
        },
        NportPosition {
            asset: "US5949181045".into(),
            weight: dec!(0.06),
        },
    ];
    let p = aggregate_nport(date!(2026 - 09 - 30), dec!(1000), &positions)
        .unwrap_or_else(|| panic!("sem carteira"));
    assert_eq!(p.holdings, 2);
    assert_eq!(p.top_weight, Some(dec!(0.0837)));
    assert_eq!(p.top10_weight, Some(dec!(0.1437)));
    assert!(aggregate_nport(date!(2026 - 09 - 30), Decimal::ZERO, &positions).is_none());
}

fn ledger(rows: &[(i32, u8, Decimal, Decimal)]) -> Vec<LedgerMonth> {
    rows.iter()
        .map(|(y, m, fee, pl)| LedgerMonth {
            month: Date::from_calendar_date(*y, Month::try_from(*m).unwrap_or(Month::January), 1)
                .unwrap_or(TODAY),
            fee_accumulated: *fee,
            net_assets: *pl,
        })
        .collect()
}

/// O caso do IVVB11 de 2025/26 (em milhões, valores arredondados do
/// balancete): o acumulado corre a ~0,35% até fevereiro e o ajuste de março
/// fecha o exercício em 12,689 milhões, ~0,20% do patrimônio médio.
fn exercise_with_year_end_adjustment() -> Vec<LedgerMonth> {
    let mut rows = Vec::new();
    let fee = [
        1.7, 3.4, 5.1, 6.8, 8.5, 10.2, 11.9, 13.6, 15.3, 17.0, 20.2, 12.689,
    ];
    for (i, f) in fee.iter().enumerate() {
        let n = u8::try_from(i).unwrap_or(0);
        let (y, m) = if n < 9 { (2025, 4 + n) } else { (2026, n - 8) };
        rows.push((
            y,
            m,
            Decimal::try_from(*f).unwrap_or_default() * dec!(1_000_000),
            dec!(6_400_000_000),
        ));
    }
    rows.push((2026, 4, dec!(1_033_000), dec!(6_787_000_000)));
    ledger(&rows)
}

#[test]
fn the_complete_exercise_includes_the_year_end_adjustment() {
    let months = exercise_with_year_end_adjustment();
    let e = estimate_fee(&months, Some(3)).unwrap_or_else(|| panic!("sem estimativa"));
    assert_eq!(e.method, FeeMethod::CompleteExercise);
    assert_eq!(
        (e.from, e.to),
        (date!(2025 - 04 - 01), date!(2026 - 03 - 31))
    );
    assert_eq!(e.months, 12);
    assert_eq!(e.expenses, dec!(12_689_000));
    assert_eq!(e.rate, (dec!(12_689_000) / dec!(6_400_000_000)).round_dp(8));
    // Um mês faltando dentro do exercício: sem estimativa.
    let holed: Vec<LedgerMonth> = months
        .iter()
        .filter(|m| m.month != date!(2025 - 08 - 01))
        .copied()
        .collect();
    assert_eq!(estimate_fee(&holed, Some(3)), None);
}

#[test]
fn trailing_12_months_resets_when_the_accumulated_falls() {
    // Exercício que vira em janeiro (dezembro fecha), 1 milhão por mês sobre
    // 1 bilhão: 1,2% ao ano.
    let mut rows = Vec::new();
    for m in 1..=12u8 {
        rows.push((
            2025,
            m,
            Decimal::from(m) * dec!(1_000_000),
            dec!(1_000_000_000),
        ));
    }
    for m in 1..=10u8 {
        rows.push((
            2026,
            m,
            Decimal::from(m) * dec!(1_000_000),
            dec!(1_000_000_000),
        ));
    }
    let months = ledger(&rows);
    let e = estimate_fee(&months, None).unwrap_or_else(|| panic!("sem estimativa"));
    assert_eq!(e.method, FeeMethod::Trailing12);
    assert_eq!(e.expenses, dec!(12_000_000));
    assert_eq!(e.rate, dec!(0.012));
    assert_eq!(
        (e.from, e.to),
        (date!(2025 - 11 - 01), date!(2026 - 10 - 31))
    );
    // Menos de 13 meses seguidos: sem estimativa.
    assert_eq!(estimate_fee(&months[10..], None), None);
    // Patrimônio zero: sem estimativa.
    let zero: Vec<LedgerMonth> = months
        .iter()
        .map(|m| LedgerMonth {
            net_assets: Decimal::ZERO,
            ..*m
        })
        .collect();
    assert_eq!(estimate_fee(&zero, None), None);
    assert_eq!(estimate_fee(&[], Some(3)), None);
}

/// Um fundo que começou no meio do primeiro exercício (fim em março): de
/// junho de 2025 a outubro de 2026, 1 milhão por mês sobre 1 bilhão, e o
/// ajuste de fim de exercício tira 1,5 milhão em março.
fn young_fund_with_year_end_adjustment() -> Vec<LedgerMonth> {
    let mut rows = Vec::new();
    for (i, m) in (6..=12u8).enumerate() {
        rows.push((
            2025,
            m,
            Decimal::from(i + 1) * dec!(1_000_000),
            dec!(1_000_000_000),
        ));
    }
    // Janeiro e fevereiro seguem o acumulado (8 e 9); março fecha em 8,5.
    rows.push((2026, 1, dec!(8_000_000), dec!(1_000_000_000)));
    rows.push((2026, 2, dec!(9_000_000), dec!(1_000_000_000)));
    rows.push((2026, 3, dec!(8_500_000), dec!(1_000_000_000)));
    for m in 4..=10u8 {
        rows.push((
            2026,
            m,
            Decimal::from(m - 3) * dec!(1_000_000),
            dec!(1_000_000_000),
        ));
    }
    ledger(&rows)
}

#[test]
fn a_fund_without_a_complete_exercise_uses_the_last_12_months() {
    let months = young_fund_with_year_end_adjustment();
    // O primeiro exercício (abril de 2025 a março de 2026) não está inteiro:
    // vale a soma dos últimos 12 meses, com a virada em abril e o ajuste de
    // março entrando negativo (novembro a fevereiro 4, março -0,5, abril a
    // outubro 7).
    let e = estimate_fee(&months, Some(3)).unwrap_or_else(|| panic!("sem estimativa"));
    assert_eq!(e.method, FeeMethod::Trailing12);
    assert_eq!(
        (e.from, e.to),
        (date!(2025 - 11 - 01), date!(2026 - 10 - 31))
    );
    assert_eq!(e.expenses, dec!(10_500_000));
    assert_eq!(e.rate, dec!(0.0105));
    // Sem o mês de fim, a queda de março parece a virada e o ajuste vira
    // despesa: o mês de fim é o que separa os dois.
    let guess = estimate_fee(&months, None).unwrap_or_else(|| panic!("sem estimativa"));
    assert_eq!(guess.expenses, dec!(19_500_000));
}

#[test]
fn price_tracking_compares_the_same_days() {
    let etf = vec![
        (date!(2025 - 11 - 28), dec!(100)),
        (date!(2026 - 06 - 30), dec!(110)),
        (date!(2026 - 11 - 30), dec!(134.73)),
        (date!(2026 - 12 - 01), dec!(135)),
    ];
    let index = vec![
        (date!(2025 - 11 - 28), dec!(1000)),
        (date!(2026 - 11 - 30), dec!(1339.5)),
    ];
    let t = price_tracking("Ibovespa", &etf, &index, TODAY).unwrap_or_else(|| panic!("sem conta"));
    // O último dia com os dois é 30/11; o começo, o fechamento até 30/11/2025.
    assert_eq!(
        (t.from, t.to),
        (date!(2025 - 11 - 28), date!(2026 - 11 - 30))
    );
    assert_eq!(t.etf_return, dec!(0.3473));
    assert_eq!(t.index_return, dec!(0.3395));
    assert_eq!(t.difference(), dec!(0.0078));
    // Menos de um ano de série: sem conta.
    assert_eq!(price_tracking("Ibovespa", &etf[2..], &index, TODAY), None);
    // O começo mais de 7 dias antes de um ano atrás: sem conta.
    let gap = vec![
        (date!(2025 - 11 - 10), dec!(1000)),
        (date!(2026 - 11 - 30), dec!(1339.5)),
    ];
    assert_eq!(price_tracking("Ibovespa", &etf, &gap, TODAY), None);
    assert_eq!(price_tracking("Ibovespa", &[], &index, TODAY), None);
}

#[test]
fn the_index_comes_from_the_name_only_without_ambiguity() {
    let cases = [
        (
            "ISHARES IBOVESPA CLASSE DE ÍNDICE - RESPONSABILIDADE LIMITADA",
            IndexGuess::B3("IBOV", "Ibovespa"),
        ),
        (
            "ISHARES BM&FBOVESPA SMALL CAP CLASSE DE  ÍNDICE",
            IndexGuess::B3("SMLL", "Small Cap (SMLL)"),
        ),
        (
            "IT NOW PIBB IBRX-50 FUNDO DE ÍNDICE",
            IndexGuess::B3("IBXL", "IBrX 50"),
        ),
        (
            "ISHARES IBRX - ÍNDICE  BRASIL (IBRX-100) CLASSE DE ÍNDICE",
            IndexGuess::B3("IBXX", "IBrX 100"),
        ),
        (
            "IT NOW IDIV FUNDO DE ÍNDICE",
            IndexGuess::B3("IDIV", "Dividendos (IDIV)"),
        ),
        (
            "ISHARES INDICE CARBONO EFICIENTE (ICO2)  BRASIL IS",
            IndexGuess::B3("ICO2", "Carbono Eficiente (ICO2)"),
        ),
        (
            "IT NOW ISE FUNDO DE ÍNDICE INVESTIMENTO SUSTENTÁVEL",
            IndexGuess::B3("ISEE", "Sustentabilidade Empresarial (ISE)"),
        ),
        (
            "INVESTO B3 ENERGIA ELÉTRICA FUNDO DE ÍNDICE",
            IndexGuess::B3("IEEX", "Energia Elétrica (IEE)"),
        ),
        (
            "ISHARES S&P 500 CLASSE DE ÍNDICE EM COTAS DE CLASSES DE ÍNDICE IE",
            IndexGuess::Sp500TotalReturn,
        ),
        (
            "IT NOW S&P500® TRN FUNDO DE ÍNDICE",
            IndexGuess::Sp500TotalReturn,
        ),
        (
            "IT NOW ID ETF IMA-B FUNDO DE ÍNDICE",
            IndexGuess::NotOpen("IMA-B (ANBIMA)"),
        ),
        (
            "IT NOW IRF-M P2 FUNDO DE ÍNDICE",
            IndexGuess::NotOpen("IRF-M (ANBIMA)"),
        ),
        (
            "BTG PACTUAL TEVA TESOURO SELIC FUNDO DE ÍNDICE",
            IndexGuess::NotOpen("índice TEVA"),
        ),
        (
            "IT NOW IBOVESPA B3 BR+ FUNDO DE ÍNDICE",
            IndexGuess::Unknown,
        ),
        (
            "TREND ETF S&P 500 QUANTO CLASSE DE ÍNDICE",
            IndexGuess::Unknown,
        ),
        (
            "NU IBOV SMART HIGH BETA B3 CLASSE DE ÍNDICE",
            IndexGuess::Unknown,
        ),
        (
            "IT NOW IDIV RENDA DIVIDENDOS FUNDO DE ÍNDICE",
            IndexGuess::Unknown,
        ),
        (
            "INVESTO MARKETVECTOR BRAZIL SMALL CAP VALUE ETF",
            IndexGuess::Unknown,
        ),
        ("TREND ETF SMALL CAPS SMART REBAL B3", IndexGuess::Unknown),
        (
            "SAFRA ETF IBOVESPA EMPRESAS ESTATAIS FUNDO DE INDICE",
            IndexGuess::Unknown,
        ),
        ("TREND ETF NASDAQ 100 CLASSE DE ÍNDICE", IndexGuess::Unknown),
    ];
    for (name, expected) in cases {
        assert_eq!(index_for_name(name), expected, "{name}");
    }
}

#[test]
fn distribution_has_quartiles_and_median() {
    let values: Vec<Decimal> = [5, 1, 3, 2, 4].into_iter().map(Decimal::from).collect();
    let d = distribution(&values).unwrap_or_else(|| panic!("vazio"));
    assert_eq!(
        (d.n, d.min, d.q1, d.median, d.q3, d.max),
        (5, dec!(1), dec!(2), dec!(3), dec!(4), dec!(5))
    );
    let even: Vec<Decimal> = [1, 2, 3, 4].into_iter().map(Decimal::from).collect();
    let d = distribution(&even).unwrap_or_else(|| panic!("vazio"));
    assert_eq!((d.q1, d.median, d.q3), (dec!(1.75), dec!(2.5), dec!(3.25)));
    let one = distribution(&[dec!(7)]).unwrap_or_else(|| panic!("vazio"));
    assert_eq!(
        (one.min, one.q1, one.median, one.q3, one.max),
        (dec!(7), dec!(7), dec!(7), dec!(7), dec!(7))
    );
    assert_eq!(distribution(&[]), None);
    assert_eq!(median(&[dec!(1), dec!(9)]), Some(dec!(5)));
}

#[test]
fn the_age_median_is_a_fact_for_the_age_rule() {
    let mut data = b3();
    data.medians.clear();
    assert_eq!(data.median_fact(Measure::AgeYears), None);
    data.medians.insert(
        Measure::AgeYears,
        Median {
            value: dec!(1.54),
            sample: 244,
            reference: None,
        },
    );
    let fact = data.median_fact(Measure::AgeYears).unwrap();
    assert_eq!(fact.label, "mediana dos ETFs da B3 (244 ETFs)");
    assert_eq!(fact.value, "1.5");
}

#[test]
fn the_universe_median_skips_stale_and_confidential_data() {
    let today = date!(2026 - 12 - 01);
    let portfolio =
        |holdings: u32, top: Decimal, confidential: bool, reference: Date| PortfolioStats {
            reference,
            net_assets: dec!(1000),
            holdings,
            top_weight: Some(top),
            top10_weight: Some(top * dec!(2)),
            lent_share: Decimal::ZERO,
            government_share: Decimal::ZERO,
            private_share: Decimal::ZERO,
            fund_share: Decimal::ZERO,
            confidential,
        };
    let etfs = vec![
        UniverseEtf {
            constituted_on: Some(date!(2016 - 12 - 01)),
            net_assets: Some(NetAssets {
                value: dec!(100),
                on: date!(2026 - 11 - 28),
            }),
            portfolio: Some(portfolio(10, dec!(0.1), false, date!(2026 - 09 - 30))),
            ..UniverseEtf::default()
        },
        UniverseEtf {
            constituted_on: Some(date!(2024 - 12 - 01)),
            net_assets: Some(NetAssets {
                value: dec!(300),
                on: date!(2026 - 11 - 28),
            }),
            portfolio: Some(portfolio(90, dec!(0.3), false, date!(2026 - 09 - 30))),
            ..UniverseEtf::default()
        },
        UniverseEtf {
            // Patrimônio velho e carteira confidencial ficam de fora.
            net_assets: Some(NetAssets {
                value: dec!(999999),
                on: date!(2025 - 01 - 01),
            }),
            portfolio: Some(portfolio(1, dec!(0.9), true, date!(2026 - 09 - 30))),
            ..UniverseEtf::default()
        },
    ];
    let medians: HashMap<Measure, Median> = universe_medians(&etfs, today).into_iter().collect();
    assert_eq!(medians[&Measure::NetAssets].value, dec!(200));
    assert_eq!(medians[&Measure::NetAssets].sample, 2);
    assert_eq!(
        medians[&Measure::NetAssets].reference,
        Some(date!(2026 - 11 - 28))
    );
    assert_eq!(medians[&Measure::Holdings].value, dec!(50));
    assert_eq!(medians[&Measure::TopWeight].value, dec!(0.2));
    assert_eq!(medians[&Measure::Top10Weight].value, dec!(0.4));
    assert_eq!(medians[&Measure::AgeYears].sample, 2);
    assert!(!medians.contains_key(&Measure::FeeEstimate));
}

#[test]
fn a_feeder_etf_has_no_concentration_answer() {
    let mut data = b3();
    data.portfolio = Some(PortfolioStats {
        reference: date!(2026 - 10 - 31),
        net_assets: dec!(1000),
        holdings: 2,
        top_weight: Some(dec!(0.99)),
        top10_weight: Some(dec!(1)),
        lent_share: Decimal::ZERO,
        government_share: Decimal::ZERO,
        private_share: dec!(0.99),
        fund_share: dec!(0.99),
        confidential: false,
    });
    for rule in [
        AutoRule::EtfHoldingsMin,
        AutoRule::EtfTopWeightMax,
        AutoRule::EtfTop10Max,
        AutoRule::EtfGovernmentOnly,
    ] {
        let out = answer(rule, &data, TODAY);
        assert_eq!(out.answer, None, "{rule:?}");
        assert_eq!(out.evidence.reason, Some(Reason::FeederFund));
        assert_eq!(out.evidence.facts[0].value, "0.99");
    }
    let universe = vec![UniverseEtf {
        portfolio: data.portfolio,
        ..UniverseEtf::default()
    }];
    assert!(universe_medians(&universe, TODAY).is_empty());
}

#[test]
fn the_lent_share_needs_a_whole_and_recent_portfolio() {
    let on = date!(2026 - 10 - 31);
    let l = lending(on, dec!(0.031), false, TODAY).unwrap();
    assert_eq!((l.share, l.reference), (dec!(0.031), on));
    assert_eq!(
        lending(on, dec!(0.031), false, on + time::Duration::days(151)),
        None
    );
    assert_eq!(lending(on, dec!(0.031), true, TODAY), None);
}

#[test]
fn a_jump_of_more_than_a_quarter_in_one_session_is_flagged() {
    let from = date!(2026 - 06 - 01);
    let to = date!(2026 - 06 - 05);
    let calm = [
        (from, dec!(100)),
        (date!(2026 - 06 - 02), dec!(124)),
        (to, dec!(99)),
    ];
    assert!(!price_jump(&calm, from, to));
    let split = [
        (from, dec!(100)),
        (date!(2026 - 06 - 02), dec!(10)),
        (to, dec!(10.2)),
    ];
    assert!(price_jump(&split, from, to));
    // Fora do período não conta.
    assert!(!price_jump(&split, date!(2026 - 06 - 02), to));
}
