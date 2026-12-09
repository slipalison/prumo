//! Os exemplos do § 4.3.1 da proposta e as propriedades do § 4.3.2 e do
//! § 6.3 (fictícios).

use super::*;
use proptest::prelude::*;
use rust_decimal_macros::dec;

const ALL_REASONS: [Reason; 36] = [
    Reason::NotListedOnB3,
    Reason::NoCvmData,
    Reason::Pending,
    Reason::InsufficientHistory,
    Reason::StaleData,
    Reason::NotApplicable,
    Reason::MissingFigure,
    Reason::YoungRegistration,
    Reason::NoRegistrationDate,
    Reason::PrivateControl,
    Reason::NoControlData,
    Reason::MixedDividends,
    Reason::NoDividendData,
    Reason::NoQuote,
    Reason::NoTradedValue,
    Reason::WrongKind,
    Reason::NoFundType,
    Reason::SmallGroup,
    Reason::NoTenantData,
    Reason::SecDisabled,
    Reason::NoSecData,
    Reason::NoFoundingDataUs,
    Reason::NoControlDataUs,
    Reason::NoOccupancyData,
    Reason::GaapBookValue,
    Reason::NoUsUniverse,
    Reason::EtfDataPending,
    Reason::NotAnEtf,
    Reason::IndexNotOpen,
    Reason::ConfidentialPortfolio,
    Reason::NoLedgerData,
    Reason::EstimateNearThreshold,
    Reason::NotAnIndexFund,
    Reason::NoOpenData,
    Reason::FeederFund,
    Reason::UnadjustedPrice,
];

/// As 9 regras de ações: 8 podem dizer Sim (todas menos `state_control`) e 8
/// podem dizer Não (todas menos `founded_30_years`).
const STOCK_RULES: [AutoRule; 9] = [
    AutoRule::RoeAbove5History,
    AutoRule::Growth5yAbove5,
    AutoRule::NetDebtEbitdaBelow2For5y,
    AutoRule::Founded30Years,
    AutoRule::DividendHistory5y,
    AutoRule::StateControl,
    AutoRule::ProfitIn4Of5Years,
    AutoRule::RoeAverage5yAbove10,
    AutoRule::NetDebtEbitdaBelow2,
];

#[test]
fn the_seventeen_structural_reasons_leave_the_scale() {
    let out: Vec<Reason> = ALL_REASONS.into_iter().filter(|r| structural(*r)).collect();
    assert_eq!(out.len(), 17);
    assert!(structural(Reason::NotApplicable));
    assert!(structural(Reason::SecDisabled));
    assert!(!structural(Reason::Pending));
    assert!(!structural(Reason::NoCvmData));
}

#[test]
fn only_three_rules_answer_one_side() {
    let one_sided: Vec<AutoRule> = AutoRule::ALL
        .into_iter()
        .filter(|r| {
            let p = polarity(*r);
            !(p.can_yes && p.can_no)
        })
        .collect();
    assert_eq!(
        one_sided,
        vec![
            AutoRule::Founded30Years,
            AutoRule::StateControl,
            AutoRule::SinglePropertyDependence
        ]
    );
}

/// Ação: 6 Sim, 1 Não, 2 sem dado → S = +5, aderência 13/16 = 81,25%,
/// cobertura 7/9; com 20 perguntas, a nota completa vai de −8 a +18.
#[test]
fn the_stock_example() {
    let answers: [(Option<bool>, Option<Reason>); 9] = [
        (Some(true), None),
        (Some(true), None),
        (Some(true), None),
        (Some(true), None),
        (Some(true), None),
        (None, Some(Reason::NoControlData)),
        (Some(true), None),
        (Some(false), None),
        (None, Some(Reason::MissingFigure)),
    ];
    let score = PartialScore::measure(
        STOCK_RULES
            .into_iter()
            .zip(answers)
            .map(|(rule, (a, r))| (rule, a, r)),
    );
    assert_eq!(score.net(), 5);
    assert_eq!((score.can_yes, score.can_no), (8, 8));
    assert_eq!(score.adherence(), Some(dec!(0.8125)));
    assert_eq!(score.coverage().map(|c| c.round_dp(4)), Some(dec!(0.7778)));
    assert_eq!(score.full_range(20 - score.answered()), (-8, 18));
    assert!(score.sufficient());
}

/// FII com 6 e 7: 5 Sim, 1 Não, 1 sem dado → (4 + 7)/13 = 84,6%.
#[test]
fn the_fund_example() {
    let rules = [
        AutoRule::VacancyBelow10,
        AutoRule::PriceToBookBelow1,
        AutoRule::LiquidityAbove1m,
        AutoRule::MoreThan5Properties,
        AutoRule::ConsistentIncome4y,
        AutoRule::YieldVsTypeMedian,
        AutoRule::SinglePropertyDependence,
    ];
    let answers = [
        Some(true),
        Some(true),
        Some(true),
        Some(true),
        Some(true),
        Some(false),
        None,
    ];
    let score = PartialScore::measure(
        rules
            .into_iter()
            .zip(answers)
            .map(|(rule, a)| (rule, a, a.is_none().then_some(Reason::NoTenantData))),
    );
    // Sem inquilino: fora da régua (estrutural), não sem dado.
    assert_eq!(score.out_of_scale, 1);
    assert_eq!((score.can_yes, score.can_no), (6, 6));
    let score = PartialScore::measure(
        rules
            .into_iter()
            .zip(answers)
            .map(|(rule, a)| (rule, a, a.is_none().then_some(Reason::Pending))),
    );
    assert_eq!((score.can_yes, score.can_no), (6, 7));
    assert_eq!(score.net(), 4);
    assert_eq!(score.adherence().map(|a| a.round_dp(4)), Some(dec!(0.8462)));
}

/// Banco: as duas regras de dívida saem da régua, sem punir.
#[test]
fn a_bank_is_measured_without_the_debt_rules() {
    let with_debt = PartialScore::measure([
        (AutoRule::RoeAbove5History, Some(true), None),
        (AutoRule::ProfitIn4Of5Years, Some(true), None),
        (AutoRule::RoeAverage5yAbove10, Some(true), None),
    ]);
    let bank = PartialScore::measure([
        (AutoRule::RoeAbove5History, Some(true), None),
        (AutoRule::ProfitIn4Of5Years, Some(true), None),
        (AutoRule::RoeAverage5yAbove10, Some(true), None),
        (
            AutoRule::NetDebtEbitdaBelow2,
            None,
            Some(Reason::NotApplicable),
        ),
        (
            AutoRule::NetDebtEbitdaBelow2For5y,
            None,
            Some(Reason::NotApplicable),
        ),
    ]);
    assert_eq!(bank.adherence(), with_debt.adherence());
    assert_eq!(bank.adherence(), Some(Decimal::ONE));
    assert_eq!(bank.out_of_scale, 2);
}

#[test]
fn nothing_in_scale_has_no_adherence() {
    let score = PartialScore::measure([(
        AutoRule::RoeAbove5History,
        None,
        Some(Reason::NotListedOnB3),
    )]);
    assert_eq!(score.adherence(), None);
    assert_eq!(score.coverage(), None);
    assert!(!score.sufficient());
}

#[test]
fn all_without_data_is_the_neutral_point() {
    let score = PartialScore::measure(
        STOCK_RULES
            .into_iter()
            .map(|r| (r, None, Some(Reason::Pending))),
    );
    assert_eq!(score.adherence(), Some(dec!(0.5)));
}

fn candidate(symbol: &str, yes: u32, no: u32, no_data: u32) -> Candidate {
    Candidate {
        symbol: symbol.to_owned(),
        in_portfolio: false,
        score: PartialScore {
            yes,
            no,
            no_data,
            out_of_scale: 0,
            can_yes: yes + no + no_data,
            can_no: yes + no + no_data,
        },
        full_score: None,
        ceiling: CeilingCheck::Clear,
        has_price: true,
        liquidity: Some(dec!(5000000)),
        judicial_recovery: false,
        payer: Payer::Pays,
        issuer: b3_issuer(symbol),
        index: None,
        segment: None,
    }
}

#[test]
fn each_exclusion_has_its_reason() {
    let s = Settings::default();
    let base = candidate("AAAA3", 5, 1, 1);
    assert_eq!(eligibility(&base, &s, true), Ok(()));
    let cases: Vec<(Candidate, Excluded)> = vec![
        (
            Candidate {
                score: PartialScore {
                    out_of_scale: 3,
                    ..PartialScore::default()
                },
                ..base.clone()
            },
            Excluded::NoCalculableScore,
        ),
        (candidate("AAAA3", 1, 1, 6), Excluded::InsufficientData),
        (candidate("AAAA3", 1, 1, 0), Excluded::InsufficientData),
        (
            candidate("AAAA3", 1, 3, 0),
            Excluded::NegativeCalculableScore,
        ),
        (
            Candidate {
                in_portfolio: true,
                full_score: Some(-1),
                ..base.clone()
            },
            Excluded::NegativeFullScore,
        ),
        (
            Candidate {
                in_portfolio: true,
                ceiling: CeilingCheck::Above,
                ..base.clone()
            },
            Excluded::AboveCeiling,
        ),
        (
            Candidate {
                in_portfolio: true,
                ceiling: CeilingCheck::Unavailable,
                ..base.clone()
            },
            Excluded::CeilingUnavailable,
        ),
        (
            Candidate {
                has_price: false,
                ..base.clone()
            },
            Excluded::NoPrice,
        ),
        (
            Candidate {
                liquidity: Some(dec!(999999.99)),
                ..base.clone()
            },
            Excluded::LowLiquidity,
        ),
        (
            Candidate {
                judicial_recovery: true,
                ..base.clone()
            },
            Excluded::JudicialRecovery,
        ),
        (
            Candidate {
                payer: Payer::Stopped,
                ..base.clone()
            },
            Excluded::Stopped,
        ),
        (
            Candidate {
                payer: Payer::NeverPaid,
                ..base.clone()
            },
            Excluded::Stopped,
        ),
        (
            Candidate {
                payer: Payer::Young,
                ..base.clone()
            },
            Excluded::InsufficientHistory,
        ),
        // Sem dado de provento (não lido, sem fonte, C-6): fora da cesta de
        // renda, com o motivo dito.
        (
            Candidate {
                payer: Payer::Unknown,
                ..base.clone()
            },
            Excluded::NoIncomeData,
        ),
    ];
    for (c, reason) in cases {
        assert_eq!(eligibility(&c, &s, true), Err(reason), "{c:?}");
    }
    // O teto de quem está fora não existe; a renda só pesa em objetivo de
    // renda; liquidez mínima zero desliga; sem o dado de liquidez não tira.
    let outside = Candidate {
        ceiling: CeilingCheck::Above,
        payer: Payer::Unknown,
        liquidity: None,
        ..base.clone()
    };
    assert_eq!(eligibility(&outside, &s, false), Ok(()));
    let thin = Candidate {
        liquidity: Some(dec!(10)),
        ..base
    };
    let off = Settings {
        min_liquidity: Decimal::ZERO,
        ..s
    };
    assert_eq!(eligibility(&thin, &off, true), Ok(()));
}

#[test]
fn the_walk_keeps_one_per_issuer_and_caps_segments() {
    let mut list = vec![
        candidate("ITUB4", 7, 0, 0),
        candidate("ITUB3", 7, 0, 0),
        candidate("BBAS3", 6, 0, 1),
        candidate("BBDC4", 6, 0, 1),
        candidate("WEGE3", 5, 0, 2),
        candidate("TAEE11", 4, 1, 2),
        candidate("EGIE3", 4, 1, 2),
        candidate("VALE3", 3, 1, 3),
    ];
    for c in list.iter_mut().take(4) {
        c.segment = Some("Bancos".into());
    }
    let basket = select(&list, &Settings::default(), false);
    let names: Vec<&str> = basket
        .members
        .iter()
        .map(|i| list[*i].symbol.as_str())
        .collect();
    // ITUB3 antes de ITUB4 (ticker); ITUB4 pulado pelo emissor; BBDC4 pelo
    // teto de 2 bancos; para em 5.
    assert_eq!(names, vec!["ITUB3", "BBAS3", "WEGE3", "EGIE3", "TAEE11"]);
    assert_eq!(
        basket.statuses[0],
        Status::Skipped(Skipped::SameIssuer {
            same_issuer_as: "ITUB3".into()
        })
    );
    assert_eq!(
        basket.statuses[3],
        Status::Skipped(Skipped::SegmentFull {
            segment: "Bancos".into()
        })
    );
    assert_eq!(basket.statuses[7], Status::Beyond);
    assert_eq!(basket.statuses[1], Status::Selected { rank: 1 });
    assert!(!basket.incomplete);
}

#[test]
fn one_etf_per_index_even_from_different_managers() {
    let etf = |symbol: &str, manager: &str, index: Option<&str>, yes: u32| Candidate {
        issuer: index.map_or_else(|| format!("manager:{manager}"), |i| format!("index:{i}")),
        index: index.map(str::to_owned),
        ..candidate(symbol, yes, 0, 1)
    };
    let list = vec![
        etf("BOVA11", "GESTORA A", Some("IBOV"), 6),
        etf("BOVV11", "GESTORA B", Some("IBOV"), 5),
        etf("IMAB11", "GESTORA A", None, 4),
        etf("FIXA11", "GESTORA A", None, 3),
    ];
    let basket = select(&list, &Settings::default(), false);
    assert_eq!(basket.statuses[0], Status::Selected { rank: 1 });
    assert_eq!(
        basket.statuses[1],
        Status::Skipped(Skipped::SameIndex {
            same_index_as: "BOVA11".into()
        })
    );
    assert_eq!(basket.statuses[2], Status::Selected { rank: 2 });
    // Sem índice reconhecido, um por gestora.
    assert_eq!(
        basket.statuses[3],
        Status::Skipped(Skipped::SameIssuer {
            same_issuer_as: "IMAB11".into()
        })
    );
    let skipped = Skipped::SameIndex {
        same_index_as: "BOVA11".into(),
    };
    assert_eq!(
        serde_json::to_value(&skipped).ok(),
        Some(serde_json::json!({"code": "same_index", "same_index_as": "BOVA11"}))
    );
}

#[test]
fn the_tie_break_is_fixed_and_visible() {
    let mut held = candidate("ZZZZ3", 5, 1, 1);
    held.in_portfolio = true;
    let rich = Candidate {
        liquidity: Some(dec!(9000000)),
        ..candidate("YYYY3", 5, 1, 1)
    };
    let thin = candidate("XXXX3", 5, 1, 1);
    let unknown = Candidate {
        liquidity: None,
        ..candidate("AAAA3", 5, 1, 1)
    };
    let more_covered = candidate("WWWW3", 5, 1, 0);
    let list = vec![
        thin.clone(),
        unknown.clone(),
        held.clone(),
        rich.clone(),
        more_covered.clone(),
    ];
    let mut sorted = list.clone();
    sorted.sort_by(order);
    let names: Vec<&str> = sorted.iter().map(|c| c.symbol.as_str()).collect();
    // O mais coberto tem aderência maior: (4 + 6)/12 > (4 + 7)/14. Entre os
    // outros, iguais: a carteira antes, depois a liquidez, sem dado no fim.
    assert_eq!(names, vec!["WWWW3", "ZZZZ3", "YYYY3", "XXXX3", "AAAA3"]);
}

/// Os símbolos na ordem da regra.
fn by_rule(list: &[Candidate], settings: &Settings) -> Vec<String> {
    let basket = select(list, settings, false);
    let mut shown: Vec<(usize, &str)> = rule_positions(list, &basket)
        .into_iter()
        .zip(list.iter().map(|c| c.symbol.as_str()))
        .collect();
    shown.sort_unstable();
    shown.into_iter().map(|(_, s)| s.to_owned()).collect()
}

#[test]
fn the_rule_order_shows_members_then_beyond_skipped_and_excluded() {
    let list = vec![
        candidate("AAAA3", 1, 3, 0),
        candidate("BBBB3", 4, 1, 2),
        candidate("CCCC3", 6, 0, 1),
        candidate("CCCC4", 7, 0, 0),
        candidate("DDDD3", 7, 0, 0),
        candidate("EEEE3", 6, 0, 1),
        candidate("YYYY3", 5, 0, 2),
        Candidate {
            has_price: false,
            ..candidate("ZZZZ3", 7, 0, 0)
        },
    ];
    let settings = Settings {
        basket_size: 3,
        ..Settings::default()
    };
    let basket = select(&list, &settings, false);
    assert!(matches!(
        basket.statuses[2],
        Status::Skipped(Skipped::SameIssuer { .. })
    ));
    assert_eq!(basket.statuses[1], Status::Beyond);
    assert_eq!(basket.statuses[6], Status::Beyond);
    assert_eq!(basket.statuses[7], Status::Excluded(Excluded::NoPrice));
    // Os membros pela posição; depois os elegíveis que sobraram (YYYY3, com
    // aderência maior, antes de BBBB3), o pulado e os de fora (ZZZZ3, com
    // aderência cheia, ainda depois do pulado; AAAA3 por último).
    let expected = [
        "CCCC4", "DDDD3", "EEEE3", "YYYY3", "BBBB3", "CCCC3", "ZZZZ3", "AAAA3",
    ];
    assert_eq!(by_rule(&list, &settings), expected);
    // Não depende da ordem de entrada.
    let mut reversed = list.clone();
    reversed.reverse();
    assert_eq!(by_rule(&reversed, &settings), expected);
}

#[test]
fn fewer_than_three_members_is_incomplete() {
    let list = vec![candidate("AAAA3", 5, 0, 0), candidate("BBBB3", 1, 2, 0)];
    let basket = select(&list, &Settings::default(), false);
    assert_eq!(basket.members, vec![0]);
    assert!(basket.incomplete);
}

// ------------------------------------------------------------ propriedades --

fn arb_reason() -> impl Strategy<Value = Reason> {
    (0..ALL_REASONS.len()).prop_map(|i| ALL_REASONS[i])
}

fn arb_rule() -> impl Strategy<Value = AutoRule> {
    (0..AutoRule::ALL.len()).prop_map(|i| AutoRule::ALL[i])
}

fn arb_answer() -> impl Strategy<Value = (Option<bool>, Option<Reason>)> {
    prop_oneof![
        Just((Some(true), None)),
        Just((Some(false), None)),
        arb_reason().prop_map(|r| (None, Some(r))),
        Just((None, None)),
    ]
}

fn arb_items() -> impl Strategy<Value = Vec<(AutoRule, Option<bool>, Option<Reason>)>> {
    prop::collection::vec(
        (arb_rule(), arb_answer()).prop_map(|(rule, (a, r))| (rule, a, r)),
        0..20,
    )
}

/// Uma resposta em escala crescente: Não < sem dado < Sim.
fn rank(answer: Option<bool>) -> u8 {
    match answer {
        Some(false) => 0,
        None => 1,
        Some(true) => 2,
    }
}

fn arb_candidates() -> impl Strategy<Value = Vec<Candidate>> {
    prop::collection::vec(
        (
            0u32..6,
            0u32..4,
            0u32..4,
            any::<bool>(),
            prop::option::of(0i64..3_000_000),
            0usize..6,
            prop::option::of(0usize..3),
            prop::option::of(-3i32..5),
            any::<bool>(),
        ),
        0..25,
    )
    .prop_map(|rows| {
        rows.into_iter()
            .enumerate()
            .map(
                |(i, (yes, no, no_data, held, liquidity, issuer, segment, full, priced))| {
                    let symbol = format!(
                        "{}{i:02}",
                        ["AAAA", "BBBB", "CCCC", "DDDD", "EEEE", "FFFF"][issuer]
                    );
                    Candidate {
                        symbol: symbol.clone(),
                        in_portfolio: held,
                        score: PartialScore {
                            yes,
                            no,
                            no_data,
                            out_of_scale: 0,
                            can_yes: yes + no + no_data,
                            can_no: yes + no + no_data,
                        },
                        full_score: full.filter(|_| held),
                        ceiling: CeilingCheck::Clear,
                        has_price: priced || i % 7 != 0,
                        liquidity: liquidity.map(Decimal::from),
                        judicial_recovery: false,
                        payer: Payer::Pays,
                        issuer: b3_issuer(&symbol),
                        index: (issuer == 5).then(|| format!("I{}", i % 2)),
                        segment: segment.map(|s| format!("S{s}")),
                    }
                },
            )
            .collect()
    })
}

fn arb_settings() -> impl Strategy<Value = Settings> {
    (3u8..=10, 0i64..2_000_000, 1u8..=4).prop_map(|(k, l, m)| Settings {
        basket_size: k,
        min_liquidity: Decimal::from(l),
        max_per_segment: m,
    })
}

/// O status de cada símbolo, para comparar duas entradas em ordens diferentes.
fn by_symbol(list: &[Candidate], basket: &Basket) -> Vec<(String, Status)> {
    let mut out: Vec<(String, Status)> = list
        .iter()
        .zip(&basket.statuses)
        .map(|(c, s)| (c.symbol.clone(), s.clone()))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// 1. Limites: `0 ≤ aderência ≤ 1`, e a cobertura também.
    #[test]
    fn adherence_is_between_zero_and_one(items in arb_items()) {
        let score = PartialScore::measure(items);
        if let Some(a) = score.adherence() {
            prop_assert!(a >= Decimal::ZERO && a <= Decimal::ONE, "{a} {score:?}");
        }
        if let Some(c) = score.coverage() {
            prop_assert!(c >= Decimal::ZERO && c <= Decimal::ONE);
        }
        let (low, high) = score.full_range(3);
        prop_assert_eq!(high - low, 6);
    }

    /// 2. Monotonia: Não → sem dado → Sim nunca diminui `S` nem a aderência.
    #[test]
    fn a_better_answer_never_lowers_the_measure(
        items in arb_items(),
        at in any::<prop::sample::Index>(),
        better in arb_answer(),
    ) {
        prop_assume!(!items.is_empty());
        let i = at.index(items.len());
        let (rule, answer, reason) = items[i];
        prop_assume!(placement(answer, reason) != Placement::OutOfScale);
        prop_assume!(placement(better.0, better.1) != Placement::OutOfScale);
        prop_assume!(rank(better.0) >= rank(answer));
        let before = PartialScore::measure(items.clone());
        let mut changed = items.clone();
        changed[i] = (rule, better.0, better.1);
        let after = PartialScore::measure(changed);
        prop_assert!(after.net() >= before.net());
        prop_assert!(after.adherence() >= before.adherence(), "{before:?} {after:?}");
    }

    /// 3. Não depende de estar na carteira: a medida é das respostas; o mesmo
    /// ativo, dentro ou fora, fica no mesmo lugar da ordem contra os outros.
    #[test]
    fn the_measure_does_not_depend_on_the_portfolio(items in arb_items(), others in arb_candidates()) {
        let score = PartialScore::measure(items);
        let out = Candidate { score, ..candidate("ZZZZ3", 0, 0, 0) };
        let held = Candidate { in_portfolio: true, ..out.clone() };
        prop_assert_eq!(out.score.adherence(), held.score.adherence());
        for other in &others {
            let a = other.score.adherence().cmp(&out.score.adherence());
            let b = other.score.adherence().cmp(&held.score.adherence());
            prop_assert_eq!(a, b);
        }
    }

    /// 4. Regra que não se aplica não muda nada.
    #[test]
    fn an_out_of_scale_rule_changes_nothing(items in arb_items(), rule in arb_rule(), reason in arb_reason()) {
        prop_assume!(structural(reason));
        let before = PartialScore::measure(items.clone());
        let mut more = items;
        more.push((rule, None, Some(reason)));
        let after = PartialScore::measure(more);
        prop_assert_eq!(after.adherence(), before.adherence());
        prop_assert_eq!(after.coverage(), before.coverage());
        prop_assert_eq!(after.net(), before.net());
    }

    /// 5. Dentro da mesma régua, é a nota: com os mesmos `P⁺` e `P⁻`, ordenar
    /// por aderência é ordenar por `S`.
    #[test]
    fn within_one_scale_adherence_orders_like_the_score(
        p in 1u32..12,
        a in (0u32..12, 0u32..12),
        b in (0u32..12, 0u32..12),
    ) {
        let make = |(yes, no): (u32, u32)| {
            let yes = yes.min(p);
            let no = no.min(p - yes);
            PartialScore { yes, no, no_data: p - yes - no, out_of_scale: 0, can_yes: p, can_no: p }
        };
        let (x, y) = (make(a), make(b));
        prop_assert_eq!(x.adherence().cmp(&y.adherence()), x.net().cmp(&y.net()));
    }

    /// A seleção: determinística, não depende da ordem de entrada, um por
    /// emissor, no máximo `max_per_segment` por segmento, até `K` membros,
    /// todo membro elegível e todo excluído com o motivo.
    #[test]
    fn the_selection_is_fair(list in arb_candidates(), settings in arb_settings(), income in any::<bool>(), seed in any::<u64>()) {
        let basket = select(&list, &settings, income);
        prop_assert_eq!(&basket, &select(&list, &settings, income));
        let mut shuffled = list.clone();
        // Embaralha com um gerador simples, pela semente.
        let mut state = seed | 1;
        for i in (1..shuffled.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let j = usize::try_from(state % (i as u64 + 1)).unwrap();
            shuffled.swap(i, j);
        }
        let other = select(&shuffled, &settings, income);
        prop_assert_eq!(by_symbol(&list, &basket), by_symbol(&shuffled, &other));

        prop_assert!(basket.members.len() <= usize::from(settings.basket_size));
        prop_assert_eq!(basket.incomplete, basket.members.len() < MIN_MEMBERS);
        let mut issuers = std::collections::HashSet::new();
        let mut indexes = std::collections::HashSet::new();
        let mut segments: HashMap<String, u8> = HashMap::new();
        for i in &basket.members {
            let c = &list[*i];
            prop_assert!(eligibility(c, &settings, income).is_ok());
            prop_assert!(issuers.insert(c.issuer.clone()), "dois de {}", c.issuer);
            if let Some(index) = &c.index {
                prop_assert!(indexes.insert(index.clone()), "dois do índice {}", index);
            }
            if let Some(s) = &c.segment {
                *segments.entry(s.clone()).or_default() += 1;
            }
        }
        prop_assert!(segments.values().all(|n| *n <= settings.max_per_segment));
        // A caminhada segue a ordem: cada membro vem antes do seguinte.
        for pair in basket.members.windows(2) {
            prop_assert_eq!(order(&list[pair[0]], &list[pair[1]]), Ordering::Less);
        }
        for (c, status) in list.iter().zip(&basket.statuses) {
            match status {
                Status::Excluded(reason) => {
                    prop_assert_eq!(eligibility(c, &settings, income), Err(*reason));
                }
                Status::Beyond => {
                    prop_assert!(eligibility(c, &settings, income).is_ok());
                    prop_assert_eq!(basket.members.len(), usize::from(settings.basket_size));
                }
                Status::Skipped(_) | Status::Selected { .. } => {
                    prop_assert!(eligibility(c, &settings, income).is_ok());
                }
            }
        }
    }
}
