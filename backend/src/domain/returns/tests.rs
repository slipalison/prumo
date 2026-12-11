//! O retorno no período com papéis e números inventados (datas reais do
//! calendário da B3).

use super::*;
use rust_decimal_macros::dec;
use time::macros::date;

/// Quinta, 10/12/2026: o pregão da tabela.
const END: Date = date!(2026 - 12 - 10);

fn twelve_months() -> Window {
    ReturnPeriod::TwelveMonths.window(END)
}

/// Todo pregão do calendário de `from` a `to` lido.
fn read(from: Date, to: Date) -> Sessions {
    let mut states = Vec::new();
    let mut day = from;
    while day <= to {
        if trading_session(day) {
            states.push((day, SessionStatus::Read));
        }
        day = day.next_day().unwrap();
    }
    Sessions::new(states)
}

fn all_read() -> Sessions {
    read(date!(2025 - 09 - 01), END)
}

fn trades(closes: &[(Date, Decimal)]) -> Vec<Trade> {
    closes.iter().map(|(d, c)| (*d, Some(*c))).collect()
}

fn event(label: &str, record: Date, factor: Decimal) -> StockAnnouncement {
    StockAnnouncement {
        issuer: "FICT".into(),
        isin: "BRFICTACNOR1".into(),
        label: label.into(),
        record_date: record,
        factor,
        approved_on: None,
    }
}

/// Uma linha de provento da B3: dividendo, sem data de pagamento.
fn dividend(record: Date, rate: Decimal) -> CashDividend {
    line(record, "DIVIDENDO", rate, None)
}

/// Uma linha de provento como a B3 publica (uma por parcela).
fn line(record: Date, label: &str, rate: Decimal, pay: Option<Date>) -> CashDividend {
    CashDividend {
        record_date: record,
        label: label.into(),
        rate,
        pay_date: pay,
    }
}

/// A B3 cobre tudo desde antes da janela; nenhum provento.
fn input<'a>(
    trades: &'a [Trade],
    stock: &'a [StockAnnouncement],
    dividends: &'a [CashDividend],
) -> AssetInput<'a> {
    AssetInput {
        trades,
        stock,
        dividends: Some(dividends),
        b3_since: Some(date!(2025 - 06 - 02)),
        yahoo: None,
    }
}

// ------------------------------------------------------------------ datas --

#[test]
fn the_windows_are_the_ones_of_the_comparator() {
    for end in [
        date!(2026 - 12 - 10),
        date!(2027 - 01 - 04),
        date!(2028 - 02 - 29),
        date!(2027 - 03 - 31),
    ] {
        for (period, comparator) in [
            (ReturnPeriod::YearToDate, compare::Period::YearToDate),
            (ReturnPeriod::TwelveMonths, compare::Period::TwelveMonths),
        ] {
            let window = period.window(end);
            assert_eq!(window.base_date, comparator.start(end), "{period:?} {end}");
            assert_eq!(window.end_date, end);
        }
    }
    // Janeiro: o "no ano" parte de 31/12 do ano anterior (sem pregão; o
    // fechamento-base é o de 30/12).
    let january = ReturnPeriod::YearToDate.window(date!(2027 - 01 - 04));
    assert_eq!(january.base_date, date!(2026 - 12 - 31));
    assert_eq!(
        session_on_or_before(january.base_date),
        date!(2026 - 12 - 30)
    );
    // 29/02: 12 meses antes é 28/02 do ano anterior.
    let leap = ReturnPeriod::TwelveMonths.window(date!(2028 - 02 - 29));
    assert_eq!(leap.base_date, date!(2027 - 02 - 28));
    assert_eq!(ReturnPeriod::parse("12m"), Some(ReturnPeriod::TwelveMonths));
    assert_eq!(ReturnPeriod::parse("ytd"), Some(ReturnPeriod::YearToDate));
    assert_eq!(ReturnPeriod::parse("2025"), None);
    assert_eq!(ReturnPeriod::DEFAULT, ReturnPeriod::TwelveMonths);
    for gap in Gap::ALL {
        assert_eq!(Gap::parse(gap.as_str()), Some(gap));
        assert_eq!(
            serde_json::to_value(gap).unwrap(),
            serde_json::Value::String(gap.as_str().into())
        );
    }
    for measure in Measure::ALL {
        assert_eq!(Measure::parse(measure.column()), Some(measure));
    }
}

// --------------------------------------------------------- fechamento-base --

#[test]
fn the_base_close_may_be_up_to_ten_sessions_before_the_base_date() {
    let window = twelve_months();
    // 10/12/2025 é quarta; o 10º pregão em ou antes dela é 27/11/2025 (o 11º,
    // 26/11; 20/11 é feriado).
    assert_eq!(
        nth_session_back(window.base_date, 10),
        date!(2025 - 11 - 27)
    );
    assert_eq!(
        nth_session_back(window.base_date, 11),
        date!(2025 - 11 - 26)
    );
    let end = (END, dec!(22));
    let tenth = trades(&[(date!(2025 - 11 - 27), dec!(20)), end]);
    let found = asset_return(&input(&tenth, &[], &[]), window, &all_read());
    assert_eq!(found.base_price_date, Some(date!(2025 - 11 - 27)));
    assert_eq!(found.price_return, Some(dec!(0.1)));
    assert!(found.gaps.is_empty(), "{:?}", found.gaps);

    let eleventh = trades(&[(date!(2025 - 11 - 26), dec!(20)), end]);
    let missing = asset_return(&input(&eleventh, &[], &[]), window, &all_read());
    assert_eq!(missing.price_return, None);
    assert_eq!(missing.total_return, None);
    assert_eq!(
        missing.gaps.get(&Measure::PriceReturn),
        Some(&Gap::NoTradeNearBaseDate)
    );
    assert_eq!(
        missing.gaps.get(&Measure::TotalReturn),
        Some(&Gap::NoTradeNearBaseDate)
    );

    // Só o fracionário no dia: negociou, mas sem fechamento.
    let odd_lot = vec![(date!(2025 - 12 - 10), None), (END, Some(dec!(22)))];
    let odd = asset_return(&input(&odd_lot, &[], &[]), window, &all_read());
    assert_eq!(
        odd.gaps.get(&Measure::PriceReturn),
        Some(&Gap::NoTradeNearBaseDate)
    );
}

#[test]
fn a_paper_listed_after_the_base_date_has_no_return() {
    // Estreou em março de 2026: nenhum pregão guardado até a data-base.
    let ipo = trades(&[(date!(2026 - 03 - 02), dec!(10)), (END, dec!(12))]);
    let out = asset_return(&input(&ipo, &[], &[]), twelve_months(), &all_read());
    assert_eq!(out.price_return, None);
    assert_eq!(
        out.gaps.get(&Measure::PriceReturn),
        Some(&Gap::ListedAfterBaseDate)
    );
    assert_eq!(
        out.gaps.get(&Measure::TotalReturn),
        Some(&Gap::ListedAfterBaseDate)
    );
    // No ano (desde 31/12/2025) também: estreou depois.
    let ytd = asset_return(
        &input(&ipo, &[], &[]),
        ReturnPeriod::YearToDate.window(END),
        &all_read(),
    );
    assert_eq!(
        ytd.gaps.get(&Measure::PriceReturn),
        Some(&Gap::ListedAfterBaseDate)
    );
}

#[test]
fn a_session_not_read_yet_leaves_the_history_pending() {
    let paper = trades(&[(date!(2025 - 12 - 05), dec!(20)), (END, dec!(22))]);
    // Os pregões só foram lidos desde 08/12/2025: o papel pode ter negociado
    // antes, e a busca para no primeiro dia não lido.
    let partial = read(date!(2025 - 12 - 08), END);
    let out = asset_return(&input(&paper, &[], &[]), twelve_months(), &partial);
    assert_eq!(
        out.gaps.get(&Measure::PriceReturn),
        Some(&Gap::HistoryPending)
    );
    // Um dia sem arquivo na B3 (feriado fora do calendário) não é pregão:
    // a busca passa por ele e os 10 pregões continuam valendo.
    let mut states: Vec<(Date, SessionStatus)> = Vec::new();
    let mut day = date!(2025 - 11 - 01);
    while day <= END {
        if trading_session(day) {
            let status = if day == date!(2025 - 12 - 09) {
                SessionStatus::Absent
            } else {
                SessionStatus::Read
            };
            states.push((day, status));
        }
        day = day.next_day().unwrap();
    }
    let with_absent = Sessions::new(states);
    let eleventh = trades(&[(date!(2025 - 11 - 26), dec!(20)), (END, dec!(22))]);
    let out = asset_return(&input(&eleventh, &[], &[]), twelve_months(), &with_absent);
    assert_eq!(out.base_price_date, Some(date!(2025 - 11 - 26)));
}

#[test]
fn a_session_missing_in_the_middle_holds_only_the_total_return() {
    // O preenchimento ainda não leu junho: o preço sai (só precisa da base e
    // do fim), o total espera (o provento seria reinvestido no fechamento
    // errado).
    let paper = trades(&[(date!(2025 - 12 - 10), dec!(20)), (END, dec!(22))]);
    let states: Vec<(Date, SessionStatus)> = {
        let mut states = Vec::new();
        let mut day = date!(2025 - 09 - 01);
        while day <= END {
            if trading_session(day) && day.month() != time::Month::June {
                states.push((day, SessionStatus::Read));
            }
            day = day.next_day().unwrap();
        }
        states
    };
    let out = asset_return(
        &input(&paper, &[], &[]),
        twelve_months(),
        &Sessions::new(states),
    );
    assert_eq!(out.price_return, Some(dec!(0.1)));
    assert_eq!(out.total_return, None);
    assert_eq!(
        out.gaps.get(&Measure::TotalReturn),
        Some(&Gap::HistoryPending)
    );
    assert!(!out.gaps.contains_key(&Measure::PriceReturn));
    // Um dia sem pregão na B3 (ausente) no meio não segura nada.
    assert_eq!(all_read().missing_in(date!(2025 - 12 - 10), END), None);
    assert_eq!(
        Sessions::default().missing_in(date!(2026 - 12 - 04), END),
        Some(Gap::HistoryPending)
    );
    assert_eq!(Sessions::default().missing_in(END, END), None);
}

#[test]
fn a_stale_end_close_is_used_with_its_date() {
    // Sem negócio desde 03/12/2026: o fim é o fechamento de 03/12.
    let paper = trades(&[
        (date!(2025 - 12 - 10), dec!(50)),
        (date!(2026 - 12 - 03), dec!(55)),
    ]);
    let out = asset_return(&input(&paper, &[], &[]), twelve_months(), &all_read());
    assert_eq!(out.price_date, Some(date!(2026 - 12 - 03)));
    assert_eq!(out.close, Some(dec!(55)));
    assert_eq!(out.price_return, Some(dec!(0.1)));
    assert_eq!(out.total_return, Some(dec!(0.1)));
    assert_eq!(out.dividends, Some(dec!(0)));
}

// ---------------------------------------------------------------- eventos --

#[test]
fn splits_and_reverse_splits_adjust_the_base() {
    // Desdobramento 1:2 (fator 100%) com data com 15/06/2026: a base de R$ 40
    // vale R$ 20 na cota de hoje; o fim de R$ 21 é 5% acima.
    let paper = trades(&[
        (date!(2025 - 12 - 10), dec!(40)),
        (date!(2026 - 06 - 15), dec!(40)),
        (date!(2026 - 06 - 16), dec!(20)),
        (END, dec!(21)),
    ]);
    let split = [event("DESDOBRAMENTO", date!(2026 - 06 - 15), dec!(100))];
    let out = asset_return(&input(&paper, &split, &[]), twelve_months(), &all_read());
    assert_eq!(out.split_factor, Some(dec!(2)));
    assert_eq!(out.base_close, Some(dec!(40)));
    assert_eq!(out.price_return, Some(dec!(0.05)));
    assert_eq!(out.total_return, Some(dec!(0.05)));

    // Grupamento de 10 para 1 (fator 0,1): a base de R$ 1,00 vale R$ 10,00.
    let paper = trades(&[
        (date!(2025 - 12 - 10), dec!(1)),
        (date!(2026 - 08 - 03), dec!(10.2)),
        (END, dec!(10.5)),
    ]);
    let reverse = [event("GRUPAMENTO", date!(2026 - 07 - 31), dec!(0.1))];
    let out = asset_return(&input(&paper, &reverse, &[]), twelve_months(), &all_read());
    assert_eq!(out.split_factor, Some(dec!(0.1)));
    assert_eq!(out.price_return, Some(dec!(0.05)));

    // Evento com data ex antes da base (ou depois do fim) não entra.
    let early = [event("DESDOBRAMENTO", date!(2025 - 12 - 01), dec!(100))];
    let flat = trades(&[(date!(2025 - 12 - 10), dec!(20)), (END, dec!(21))]);
    let out = asset_return(&input(&flat, &early, &[]), twelve_months(), &all_read());
    assert_eq!(out.split_factor, Some(dec!(1)));
    assert_eq!(out.price_return, Some(dec!(0.05)));
}

#[test]
fn a_bonus_and_a_dividend_on_the_same_record_date() {
    // Bonificação de 10% e R$ 1,10 por ação velha com a mesma data com
    // (22/06/2026): quem tinha 1 ação na base tem 1,1 no fim e recebeu R$ 1,10
    // = R$ 1,00 por ação de hoje (a regra da estimativa de renda).
    let record = date!(2026 - 06 - 22);
    let paper = trades(&[
        (date!(2025 - 12 - 10), dec!(22)),
        (record, dec!(22)),
        (date!(2026 - 06 - 23), dec!(19)),
        (END, dec!(19)),
    ]);
    let bonus = [event("BONIFICACAO", record, dec!(10))];
    let paid = [dividend(record, dec!(1.10))];
    let out = asset_return(&input(&paper, &bonus, &paid), twelve_months(), &all_read());
    assert_eq!(out.split_factor, Some(dec!(1.1)));
    assert_eq!(out.dividends, Some(dec!(1)));
    // Preço: 19 × 1,1 ÷ 22 − 1 = −5%.
    assert_eq!(out.price_return, Some(dec!(-0.05)));
    // Total: base ajustada 20; no dia ex, (19 + 1) ÷ 20 = 1, e o fim é 19:
    // o nível vai a 20 e fica; 0%.
    assert_eq!(out.total_return, Some(dec!(0)));
}

#[test]
fn a_spin_off_in_the_window_leaves_the_paper_without_a_number() {
    let paper = trades(&[(date!(2025 - 12 - 10), dec!(30)), (END, dec!(25))]);
    let spin = [event("CIS RED CAP", date!(2026 - 04 - 30), dec!(12.5))];
    let out = asset_return(&input(&paper, &spin, &[]), twelve_months(), &all_read());
    assert_eq!(out.price_return, None);
    assert_eq!(
        out.gaps.get(&Measure::PriceReturn),
        Some(&Gap::UnadjustedCorporateEvent)
    );
    assert_eq!(
        out.gaps.get(&Measure::TotalReturn),
        Some(&Gap::UnadjustedCorporateEvent)
    );
    // Fora da janela, não atrapalha.
    let before = [event("CIS RED CAP", date!(2025 - 10 - 01), dec!(12.5))];
    let out = asset_return(&input(&paper, &before, &[]), twelve_months(), &all_read());
    assert!(out.price_return.is_some());
}

// -------------------------------------------------------------- proventos --

#[test]
fn a_dividend_with_record_date_on_the_base_counts_and_one_before_does_not() {
    let base = date!(2025 - 12 - 10);
    let paper = trades(&[
        (base, dec!(10)),
        (date!(2025 - 12 - 11), dec!(9.5)),
        (END, dec!(10)),
    ]);
    // Data com no pregão da base: a data ex (11/12) é depois do fechamento
    // de onde se mede, então quem comprou na base recebe.
    let on_base = [dividend(base, dec!(0.50))];
    let out = asset_return(&input(&paper, &[], &on_base), twelve_months(), &all_read());
    assert_eq!(out.dividends, Some(dec!(0.5)));
    // (9,5 + 0,5) ÷ 10 = 1 no dia ex; depois 10 ÷ 9,5.
    assert_eq!(out.price_return, Some(dec!(0)));
    let expected = (dec!(10) / dec!(9.5) - dec!(1)).round_dp(8);
    assert_eq!(out.total_return, Some(expected));
    // Data com no pregão anterior: a data ex é a própria base, já no preço.
    let before = [dividend(date!(2025 - 12 - 09), dec!(0.50))];
    let out = asset_return(&input(&paper, &[], &before), twelve_months(), &all_read());
    assert_eq!(out.dividends, Some(dec!(0)));
    assert_eq!(out.total_return, Some(dec!(0)));
}

/// O que a conta do total usou, em ordem: data ex, data com, pagamento.
fn used(out: &AssetReturn) -> Vec<(Option<Date>, Date, Decimal, Option<Date>)> {
    out.dividend_items
        .as_ref()
        .expect("a lista vem com a soma")
        .iter()
        .map(|d| (d.record_date, d.ex_date, d.amount, d.pay_date))
        .collect()
}

/// A janela dos proventos é a da data ex (o pregão seguinte à data com):
/// depois do pregão do fechamento-base, até o fim. A data com antes da base
/// já saiu do preço da base; a data com na base conta (a data ex é a seguinte);
/// a data com no fim não conta (a data ex passa do fim). O provento declarado
/// num ano e pago no outro conta pela data ex: em 12 meses o de 15/12/2025
/// entra; no ano (base 30/12/2025), não, mesmo pago em 2026.
#[test]
fn the_dividends_used_follow_the_ex_date_from_the_base_session_to_the_end() {
    let paper = trades(&[
        (date!(2025 - 12 - 10), dec!(10)),
        (date!(2025 - 12 - 30), dec!(10)),
        (END, dec!(10)),
    ]);
    let declared = date!(2025 - 12 - 15);
    let next_year = date!(2026 - 03 - 31);
    let lines = [
        line(END, "DIVIDENDO", dec!(0.60), Some(date!(2027 - 01 - 15))),
        dividend(date!(2025 - 12 - 09), dec!(0.50)),
        dividend(date!(2025 - 12 - 10), dec!(0.50)),
        line(declared, "DIVIDENDO", dec!(0.40), Some(next_year)),
        line(
            date!(2025 - 12 - 30),
            "JRS CAP PROPRIO",
            dec!(0.10),
            Some(date!(2026 - 02 - 27)),
        ),
    ];
    let twelve = asset_return(&input(&paper, &[], &lines), twelve_months(), &all_read());
    assert_eq!(twelve.base_price_date, Some(date!(2025 - 12 - 10)));
    assert_eq!(
        used(&twelve),
        vec![
            (
                Some(date!(2025 - 12 - 10)),
                date!(2025 - 12 - 11),
                dec!(0.50),
                None
            ),
            (
                Some(declared),
                date!(2025 - 12 - 16),
                dec!(0.40),
                Some(next_year)
            ),
            (
                Some(date!(2025 - 12 - 30)),
                date!(2026 - 01 - 02),
                dec!(0.10),
                Some(date!(2026 - 02 - 27))
            ),
        ]
    );
    assert_eq!(twelve.dividends, Some(dec!(1)));
    let ytd = asset_return(
        &input(&paper, &[], &lines),
        ReturnPeriod::YearToDate.window(END),
        &all_read(),
    );
    assert_eq!(ytd.base_price_date, Some(date!(2025 - 12 - 30)));
    assert_eq!(
        used(&ytd),
        vec![(
            Some(date!(2025 - 12 - 30)),
            date!(2026 - 01 - 02),
            dec!(0.10),
            Some(date!(2026 - 02 - 27))
        )]
    );
    assert_eq!(ytd.dividends, Some(dec!(0.1)));
    // O tipo e o valor publicado vão junto; a fonte é a B3.
    let first = &ytd.dividend_items.as_ref().unwrap()[0];
    assert_eq!(first.label.as_deref(), Some("JRS CAP PROPRIO"));
    assert_eq!(first.rate, dec!(0.10));
    assert_eq!(first.source, DividendSource::B3);
}

/// A B3 publica o provento pago em parcelas em uma linha por parcela (mesma
/// data com e valor, pagamentos diferentes): cada parcela conta. A linha
/// idêntica (mesma data com, tipo, valor e pagamento) conta uma vez só.
#[test]
fn each_installment_counts_and_an_identical_line_counts_once() {
    let paper = trades(&[(date!(2025 - 12 - 10), dec!(10)), (END, dec!(10))]);
    let record = date!(2026 - 06 - 10);
    let jcp = line(
        date!(2026 - 03 - 10),
        "JRS CAP PROPRIO",
        dec!(0.30),
        Some(date!(2026 - 04 - 15)),
    );
    let lines = [
        line(record, "DIVIDENDO", dec!(0.25), Some(date!(2026 - 12 - 30))),
        jcp.clone(),
        line(record, "DIVIDENDO", dec!(0.25), Some(date!(2026 - 06 - 30))),
        CashDividend {
            rate: dec!(0.300),
            ..jcp
        },
    ];
    let out = asset_return(&input(&paper, &[], &lines), twelve_months(), &all_read());
    assert_eq!(
        used(&out),
        vec![
            (
                Some(date!(2026 - 03 - 10)),
                date!(2026 - 03 - 11),
                dec!(0.30),
                Some(date!(2026 - 04 - 15))
            ),
            (
                Some(record),
                date!(2026 - 06 - 11),
                dec!(0.25),
                Some(date!(2026 - 06 - 30))
            ),
            (
                Some(record),
                date!(2026 - 06 - 11),
                dec!(0.25),
                Some(date!(2026 - 12 - 30))
            ),
        ]
    );
    // 0,30 + 2 × 0,25: a parcela não é repetição; a linha idêntica é.
    assert_eq!(out.dividends, Some(dec!(0.8)));
    // Com o mesmo preço na base e no fim, o total é a soma sobre a base.
    assert_eq!(out.total_return, Some(dec!(0.08)));
}

/// O provento do Yahoo (antes da cobertura da B3) entra na lista sem o tipo,
/// a data com e o pagamento, que ele não dá.
#[test]
fn a_yahoo_dividend_is_listed_without_what_the_yahoo_does_not_say() {
    let paper = trades(&[(date!(2025 - 12 - 10), dec!(10)), (END, dec!(10))]);
    let events = [(date!(2026 - 01 - 15), dec!(0.10))];
    let only_yahoo = AssetInput {
        b3_since: None,
        yahoo: Some(YahooDividends {
            fetched_on: date!(2026 - 12 - 01),
            events: &events,
        }),
        ..input(&paper, &[], &[])
    };
    let out = asset_return(&only_yahoo, twelve_months(), &all_read());
    let items = out.dividend_items.expect("a lista vem com a soma");
    assert_eq!(
        items,
        vec![PaidDividend {
            source: DividendSource::Yahoo,
            label: None,
            record_date: None,
            ex_date: date!(2026 - 01 - 15),
            rate: dec!(0.10),
            amount: dec!(0.10),
            pay_date: None,
        }]
    );
    // Sem a soma (o emissor não lido), sem a lista.
    let unread = AssetInput {
        dividends: None,
        ..input(&paper, &[], &[])
    };
    let out = asset_return(&unread, twelve_months(), &all_read());
    assert_eq!((out.dividends, out.dividend_items), (None, None));
}

#[test]
fn dividends_are_reinvested_not_summed() {
    // R$ 1,00 em junho com a ação a R$ 20 (5% reinvestido), e a ação dobra até
    // o fim: o provento reinvestido dobra junto.
    let paper = trades(&[
        (date!(2025 - 12 - 10), dec!(20)),
        (date!(2026 - 06 - 10), dec!(21)),
        (date!(2026 - 06 - 11), dec!(20)),
        (END, dec!(40)),
    ]);
    let paid = [dividend(date!(2026 - 06 - 10), dec!(1))];
    let out = asset_return(&input(&paper, &[], &paid), twelve_months(), &all_read());
    assert_eq!(out.price_return, Some(dec!(1)));
    // Reinvestido: 20 → (20 + 1) ÷ 21 × 21 = 21 no dia ex... o nível é
    // 20 × 21 ÷ 20 = 21 em 10/06, 21 × 21 ÷ 21 = 21 em 11/06 e 21 × 40 ÷ 20 =
    // 42 no fim: 110%.
    assert_eq!(out.total_return, Some(dec!(1.1)));
    // A soma simples daria (40 + 1) ÷ 20 − 1 = 105%.
    let simple = (dec!(40) + dec!(1)) / dec!(20) - dec!(1);
    assert!(out.total_return.unwrap() > simple);
}

#[test]
fn without_the_issuer_read_the_total_return_has_no_number() {
    let paper = trades(&[(date!(2025 - 12 - 10), dec!(10)), (END, dec!(11))]);
    let unread = AssetInput {
        dividends: None,
        ..input(&paper, &[], &[])
    };
    let out = asset_return(&unread, twelve_months(), &all_read());
    assert_eq!(out.price_return, Some(dec!(0.1)));
    assert_eq!(out.total_return, None);
    assert_eq!(
        out.gaps.get(&Measure::TotalReturn),
        Some(&Gap::NoDividendData)
    );
    assert!(!out.gaps.contains_key(&Measure::PriceReturn));
}

#[test]
fn the_yahoo_fills_only_before_what_the_b3_lists() {
    let paper = trades(&[
        (date!(2025 - 12 - 10), dec!(10)),
        (date!(2025 - 12 - 30), dec!(10)),
        (date!(2026 - 01 - 15), dec!(10)),
        (date!(2026 - 07 - 15), dec!(10)),
        (END, dec!(10)),
    ]);
    // A B3 lista desde a data com de 10/03/2026; o Yahoo tem um provento
    // antes (data ex 15/01) e o mesmo de julho que a B3 já tem.
    let b3 = [
        dividend(date!(2026 - 03 - 10), dec!(0.20)),
        dividend(date!(2026 - 07 - 14), dec!(0.30)),
    ];
    let events = [
        (date!(2026 - 01 - 15), dec!(0.10)),
        (date!(2026 - 07 - 15), dec!(0.30)),
    ];
    let yahoo = YahooDividends {
        fetched_on: date!(2026 - 12 - 01),
        events: &events,
    };
    let both = AssetInput {
        b3_since: Some(date!(2026 - 03 - 10)),
        yahoo: Some(yahoo),
        ..input(&paper, &[], &b3)
    };
    let out = asset_return(&both, twelve_months(), &all_read());
    // 0,10 do Yahoo + 0,20 + 0,30 da B3; o de julho do Yahoo não conta de novo.
    assert_eq!(out.dividends, Some(dec!(0.6)));
    // Sem o Yahoo, o começo da janela (antes de 11/03) é desconhecido.
    let no_yahoo = AssetInput {
        yahoo: None,
        ..both
    };
    let out = asset_return(&no_yahoo, twelve_months(), &all_read());
    assert_eq!(
        out.gaps.get(&Measure::TotalReturn),
        Some(&Gap::NoDividendData)
    );
    // No ano (desde 31/12/2025) a B3 também não cobre janeiro: o Yahoo entra.
    let ytd = asset_return(&both, ReturnPeriod::YearToDate.window(END), &all_read());
    assert_eq!(ytd.dividends, Some(dec!(0.6)));
    // Cobertura desconhecida: o Yahoo diz a janela inteira.
    let none = AssetInput {
        b3_since: None,
        ..input(&paper, &[], &[])
    };
    let out = asset_return(&none, twelve_months(), &all_read());
    assert_eq!(
        out.gaps.get(&Measure::TotalReturn),
        Some(&Gap::NoDividendData)
    );
    let only_yahoo = AssetInput {
        yahoo: Some(yahoo),
        ..none
    };
    let out = asset_return(&only_yahoo, twelve_months(), &all_read());
    assert_eq!(out.dividends, Some(dec!(0.4)));
    // Reinvestidos: 10 × 10,10 ÷ 10 × 10,30 ÷ 10 = 10,403.
    assert_eq!(out.total_return, Some(dec!(0.0403)));
}

#[test]
fn the_yahoo_amounts_follow_the_splits_after_they_were_fetched() {
    // Baixado em 01/02/2026; desdobramento 1:2 com data com 15/06/2026: o
    // R$ 0,20 de janeiro vira R$ 0,10 por cota do fim.
    let paper = trades(&[
        (date!(2025 - 12 - 10), dec!(20)),
        (date!(2026 - 01 - 15), dec!(20)),
        (date!(2026 - 06 - 16), dec!(10)),
        (END, dec!(10)),
    ]);
    let split = [event("DESDOBRAMENTO", date!(2026 - 06 - 15), dec!(100))];
    let events = [(date!(2026 - 01 - 15), dec!(0.20))];
    let only_yahoo = AssetInput {
        b3_since: Some(date!(2026 - 03 - 01)),
        yahoo: Some(YahooDividends {
            fetched_on: date!(2026 - 02 - 01),
            events: &events,
        }),
        ..input(&paper, &split, &[])
    };
    let out = asset_return(&only_yahoo, twelve_months(), &all_read());
    assert_eq!(out.dividends, Some(dec!(0.1)));
    assert_eq!(out.price_return, Some(dec!(0)));
    assert_eq!(out.total_return, Some(dec!(0.01)));
}

#[test]
fn the_yahoo_dated_on_the_record_day_at_the_b3_border_counts_once() {
    let paper = trades(&[
        (date!(2025 - 12 - 10), dec!(10)),
        (date!(2026 - 01 - 15), dec!(10)),
        (END, dec!(10)),
    ]);
    // A B3 cobre desde a data com de 10/03/2026 (data ex 11/03) e lista ali
    // R$ 0,20; o Yahoo data o mesmo provento pela data com (10/03), um pregão
    // antes da cobertura.
    let b3 = [dividend(date!(2026 - 03 - 10), dec!(0.20))];
    let by_record_day = [
        (date!(2026 - 01 - 15), dec!(0.10)),
        (date!(2026 - 03 - 10), dec!(0.20)),
    ];
    let border = AssetInput {
        b3_since: Some(date!(2026 - 03 - 10)),
        yahoo: Some(YahooDividends {
            fetched_on: date!(2026 - 12 - 01),
            events: &by_record_day,
        }),
        ..input(&paper, &[], &b3)
    };
    let out = asset_return(&border, twelve_months(), &all_read());
    // 0,10 de janeiro (Yahoo) + 0,20 (B3), uma vez só.
    assert_eq!(out.dividends, Some(dec!(0.3)));
    // Com o Yahoo trazendo também a data ex do registro (11/03), o de 10/03 é
    // outro provento (data com 09/03, antes da B3): os dois contam.
    let two_payments = [
        (date!(2026 - 01 - 15), dec!(0.10)),
        (date!(2026 - 03 - 10), dec!(0.05)),
        (date!(2026 - 03 - 11), dec!(0.20)),
    ];
    let distinct = AssetInput {
        yahoo: Some(YahooDividends {
            fetched_on: date!(2026 - 12 - 01),
            events: &two_payments,
        }),
        ..border
    };
    let out = asset_return(&distinct, twelve_months(), &all_read());
    assert_eq!(out.dividends, Some(dec!(0.35)));
    // Sem a cobertura, tudo pelo Yahoo: a lista da B3 não soma por cima.
    let unknown = AssetInput {
        b3_since: None,
        yahoo: Some(YahooDividends {
            fetched_on: date!(2026 - 12 - 01),
            events: &[
                (date!(2026 - 01 - 15), dec!(0.10)),
                (date!(2026 - 03 - 11), dec!(0.20)),
            ],
        }),
        ..border
    };
    let out = asset_return(&unknown, twelve_months(), &all_read());
    assert_eq!(out.dividends, Some(dec!(0.3)));
}

#[test]
fn the_yahoo_amounts_fetched_after_the_end_undo_the_splits_after_the_end() {
    // Baixado em 15/12/2026, depois do fim (10/12); desdobramento 1:2 com data
    // com 11/12 (data ex 14/12, fora da janela): o Yahoo já dá o R$ 0,20 de
    // janeiro como R$ 0,10, mas na cota do fim (antes do desdobramento) ele
    // ainda é R$ 0,20.
    let paper = trades(&[
        (date!(2025 - 12 - 10), dec!(20)),
        (date!(2026 - 01 - 15), dec!(20)),
        (END, dec!(20)),
    ]);
    let split = [event("DESDOBRAMENTO", date!(2026 - 12 - 11), dec!(100))];
    let events = [(date!(2026 - 01 - 15), dec!(0.10))];
    let fetched_later = AssetInput {
        b3_since: Some(date!(2026 - 03 - 01)),
        yahoo: Some(YahooDividends {
            fetched_on: date!(2026 - 12 - 15),
            events: &events,
        }),
        ..input(&paper, &split, &[])
    };
    let out = asset_return(&fetched_later, twelve_months(), &all_read());
    assert_eq!(out.split_factor, Some(dec!(1)));
    assert_eq!(out.dividends, Some(dec!(0.2)));
    assert_eq!(out.total_return, Some(dec!(0.01)));
}

#[test]
fn the_b3_covers_the_year_before_each_read_or_its_oldest_record() {
    let read = date!(2026 - 11 - 28);
    assert_eq!(b3_coverage(None, read), date!(2025 - 11 - 28));
    assert_eq!(
        b3_coverage(Some(date!(2025 - 06 - 10)), read),
        date!(2025 - 06 - 10)
    );
    assert_eq!(
        b3_coverage(Some(date!(2026 - 03 - 10)), read),
        date!(2025 - 11 - 28)
    );
    // Emissor que nunca pagou, lido há dois dias: os 12 meses estão cobertos e
    // o retorno total é o do preço.
    let paper = trades(&[(date!(2025 - 12 - 10), dec!(10)), (END, dec!(11))]);
    let never_paid = AssetInput {
        b3_since: Some(b3_coverage(None, date!(2026 - 12 - 08))),
        ..input(&paper, &[], &[])
    };
    let out = asset_return(&never_paid, twelve_months(), &all_read());
    assert_eq!(out.total_return, Some(dec!(0.1)));
}

#[test]
fn the_b3_coverage_adds_up_the_reads_in_a_row() {
    let first = extend_b3_coverage(None, date!(2026 - 11 - 27), None);
    assert_eq!(first, date!(2025 - 11 - 27));
    // A releitura de 01/12 lista desde 01/12/2025, mas a anterior (27/11)
    // já cobria desde 27/11/2025: a cobertura não anda para a frente.
    let second = extend_b3_coverage(
        Some((first, date!(2026 - 11 - 27))),
        date!(2026 - 12 - 01),
        None,
    );
    assert_eq!(second, date!(2025 - 11 - 27));
    // E segue somando: dois anos de releituras de 3 em 3 dias cobrem tudo.
    let mut since = first;
    let mut read = date!(2026 - 11 - 27);
    while read < date!(2028 - 11 - 27) {
        let next = read + time::Duration::days(3);
        since = extend_b3_coverage(Some((since, read)), next, None);
        read = next;
    }
    assert_eq!(since, date!(2025 - 11 - 27));
    // A data com mais antiga da página, se for mais velha, também.
    assert_eq!(
        extend_b3_coverage(
            Some((first, date!(2026 - 11 - 27))),
            date!(2026 - 12 - 01),
            Some(date!(2025 - 06 - 10))
        ),
        date!(2025 - 06 - 10)
    );
    // Um buraco maior que a página (366 dias sem leitura): recomeça.
    assert_eq!(
        extend_b3_coverage(
            Some((first, date!(2026 - 11 - 27))),
            date!(2027 - 11 - 29),
            None
        ),
        date!(2026 - 11 - 29)
    );
    // A página nova que alcança exatamente o dia da anterior ainda soma.
    assert_eq!(
        extend_b3_coverage(
            Some((first, date!(2026 - 11 - 27))),
            date!(2027 - 11 - 27),
            None
        ),
        date!(2025 - 11 - 27)
    );
}

#[test]
fn a_session_the_b3_no_longer_has_is_a_reason_of_its_own() {
    // O estado guardado: o 404 só vale depois de três tentativas; com o
    // Ibovespa fechando no dia, houve pregão e a B3 não tem o arquivo.
    assert_eq!(
        SessionStatus::of_stored("read", true, 0, true),
        SessionStatus::Read
    );
    assert_eq!(
        SessionStatus::of_stored("read", false, 0, true),
        SessionStatus::Pending
    );
    assert_eq!(
        SessionStatus::of_stored("absent", true, 1, false),
        SessionStatus::Pending
    );
    assert_eq!(
        SessionStatus::of_stored("absent", true, 2, true),
        SessionStatus::Pending
    );
    assert_eq!(
        SessionStatus::of_stored("absent", true, 3, false),
        SessionStatus::Absent
    );
    assert_eq!(
        SessionStatus::of_stored("absent", true, 3, true),
        SessionStatus::Unavailable
    );
    assert_eq!(
        SessionStatus::of_stored("failed", true, 0, true),
        SessionStatus::Pending
    );

    let paper = trades(&[
        (date!(2025 - 12 - 09), dec!(10)),
        (date!(2026 - 06 - 01), dec!(10)),
        (END, dec!(11)),
    ]);
    let with = |day: Date, status: SessionStatus| {
        let mut states: Vec<(Date, SessionStatus)> = Vec::new();
        let mut d = date!(2025 - 11 - 01);
        while d <= END {
            if trading_session(d) {
                states.push((
                    d,
                    if d == day {
                        status
                    } else {
                        SessionStatus::Read
                    },
                ));
            }
            d = d.next_day().unwrap();
        }
        Sessions::new(states)
    };
    // Na data-base: as duas medidas sem número, com o motivo próprio (não o
    // "ainda em leitura", que nunca termina).
    let base = with(date!(2025 - 12 - 10), SessionStatus::Unavailable);
    let out = asset_return(&input(&paper, &[], &[]), twelve_months(), &base);
    assert_eq!(
        out.gaps.get(&Measure::PriceReturn),
        Some(&Gap::SessionUnavailable)
    );
    assert_eq!(
        out.gaps.get(&Measure::TotalReturn),
        Some(&Gap::SessionUnavailable)
    );
    // No meio da janela: o preço sai (só precisa da base e do fim); o total,
    // não, com o motivo.
    let middle = with(date!(2026 - 03 - 10), SessionStatus::Unavailable);
    let out = asset_return(&input(&paper, &[], &[]), twelve_months(), &middle);
    assert_eq!(out.price_return, Some(dec!(0.1)));
    assert_eq!(
        out.gaps.get(&Measure::TotalReturn),
        Some(&Gap::SessionUnavailable)
    );
    // O ausente que já valeu (feriado) não segura nada.
    let holiday = with(date!(2026 - 03 - 10), SessionStatus::Absent);
    let out = asset_return(&input(&paper, &[], &[]), twelve_months(), &holiday);
    assert_eq!(out.total_return, Some(dec!(0.1)));
}

// ----------------------------------------------------------------- índices --

#[test]
fn a_level_index_is_the_end_close_over_the_base_close() {
    let window = twelve_months();
    let levels = vec![
        (date!(2025 - 12 - 09), dec!(990)),
        (date!(2025 - 12 - 10), dec!(1000)),
        (date!(2026 - 06 - 01), dec!(1500)),
        (date!(2026 - 12 - 09), dec!(1150)),
    ];
    // O índice do dia 10/12/2026 ainda não saiu: vale até 09/12, com a data.
    let out = level_return(&levels, window);
    assert_eq!(out.total_return, Some(dec!(0.15)));
    assert_eq!(out.value_as_of, Some(date!(2026 - 12 - 09)));
    assert_eq!(out.gap, None);
    // Sem nada até 10 pregões antes da data-base: a série ainda não chega lá.
    let late = vec![
        (date!(2025 - 12 - 11), dec!(1000)),
        (date!(2026 - 12 - 10), dec!(1100)),
    ];
    let out = level_return(&late, window);
    assert_eq!(out.total_return, None);
    assert_eq!(out.gap, Some(Gap::HistoryPending));
    assert_eq!(out.value_as_of, Some(END));
    assert_eq!(level_return(&[], window).value_as_of, None);
}

#[test]
fn the_cdi_accrues_from_the_base_session_up_to_the_day_before_the_end() {
    // No ano: a base é 30/12/2025 (31/12 sem pregão). A taxa de 30/12 rende
    // até 02/01 e entra; a de 10/12/2026 rende depois do fim e fica de fora.
    let window = ReturnPeriod::YearToDate.window(END);
    let rates = vec![
        (date!(2025 - 12 - 29), dec!(1)),
        (date!(2025 - 12 - 30), dec!(0.05)),
        (date!(2026 - 06 - 01), dec!(0.05)),
        (date!(2026 - 12 - 09), dec!(0.05)),
        (END, dec!(1)),
    ];
    let out = rate_return(&rates, window);
    let expected = (dec!(1.0005) * dec!(1.0005) * dec!(1.0005) - dec!(1)).round_dp(8);
    assert_eq!(out.total_return, Some(expected));
    // A última taxa (09/12) rende até o pregão de 10/12: em dia.
    assert_eq!(out.value_as_of, Some(END));
    // A fonte atrasada: a última taxa é de 07/12 (segunda), vale até 08/12.
    let behind = &rates[..3];
    let behind: Vec<(Date, Decimal)> = behind
        .iter()
        .copied()
        .chain([(date!(2026 - 12 - 07), dec!(0.05))])
        .collect();
    let out = rate_return(&behind, window);
    assert_eq!(out.value_as_of, Some(date!(2026 - 12 - 08)));
    // A série começa mais de uma semana depois da base: não cobre a janela.
    let short = vec![
        (date!(2026 - 01 - 12), dec!(0.05)),
        (date!(2026 - 12 - 09), dec!(0.05)),
    ];
    let out = rate_return(&short, window);
    assert_eq!(out.total_return, None);
    assert_eq!(out.gap, Some(Gap::HistoryPending));
    assert_eq!(out.value_as_of, Some(END));
}

#[test]
fn a_benchmark_is_an_index_by_code_or_name_or_a_b3_ticker() {
    for (text, index) in [
        ("IBOV", ReferenceIndex::Ibov),
        ("ibovespa", ReferenceIndex::Ibov),
        (" Ibov ", ReferenceIndex::Ibov),
        ("IFIX", ReferenceIndex::Ifix),
        ("smll", ReferenceIndex::Smll),
        ("Small Caps", ReferenceIndex::Smll),
        ("IDIV", ReferenceIndex::Idiv),
        ("IBrX-100", ReferenceIndex::Ibxx),
        ("IBrX 100", ReferenceIndex::Ibxx),
        ("ibxx", ReferenceIndex::Ibxx),
        ("cdi", ReferenceIndex::Cdi),
    ] {
        assert_eq!(
            Benchmark::parse(text),
            Some(Benchmark::Index(index)),
            "{text}"
        );
    }
    assert_eq!(
        Benchmark::parse("fict4"),
        Some(Benchmark::Asset("FICT4".into()))
    );
    assert_eq!(
        Benchmark::parse("FAKE11"),
        Some(Benchmark::Asset("FAKE11".into()))
    );
    // Nem índice nem ticker: o fracionário, o `.SA`, texto solto.
    for text in ["FICT4F", "FICT4.SA", "selic", "", "melhor", "IPCA"] {
        assert_eq!(Benchmark::parse(text), None, "{text}");
    }
    for index in ReferenceIndex::ALL {
        assert_eq!(ReferenceIndex::from_code(index.code()), Some(index));
        assert_eq!(
            Benchmark::parse(index.symbol()),
            Some(Benchmark::Index(index))
        );
        assert_eq!(Benchmark::Index(index).code(), index.symbol());
    }
    assert!(ReferenceIndex::Cdi.is_rate());
    assert!(!ReferenceIndex::Ibov.is_rate());
}

#[test]
fn without_a_choice_the_benchmark_is_the_class_one() {
    assert_eq!(
        Benchmark::default_for(Universe::Stocks),
        Benchmark::Index(ReferenceIndex::Ibov)
    );
    assert_eq!(
        Benchmark::default_for(Universe::Funds),
        Benchmark::Index(ReferenceIndex::Ifix)
    );
}

/// A base efetiva comum: o último pregão em ou antes da data-base. O 31/12
/// não tem pregão na B3; dia que a B3 disse sem pregão também não conta.
#[test]
fn the_common_base_session_is_the_last_session_up_to_the_base_date() {
    let ytd = ReturnPeriod::YearToDate.window(END);
    assert_eq!(ytd.base_date, date!(2025 - 12 - 31));
    assert_eq!(
        all_read().last_on_or_before(ytd.base_date),
        Some(date!(2025 - 12 - 30))
    );
    // Sábado: a sexta. Ainda não lido conta como pregão.
    assert_eq!(
        Sessions::default().last_on_or_before(date!(2025 - 11 - 29)),
        Some(date!(2025 - 11 - 28))
    );
    let absent = Sessions::new([(date!(2025 - 11 - 28), SessionStatus::Absent)]);
    assert_eq!(
        absent.last_on_or_before(date!(2025 - 11 - 29)),
        Some(date!(2025 - 11 - 27))
    );
}

/// O ETF pelo ticker: proventos só do Yahoo (o que acumula não paga nada);
/// sem o histórico do Yahoo, só a valorização; um salto de desdobramento que
/// ninguém ajustou deixa a janela sem número.
#[test]
fn an_etf_return_takes_the_yahoo_dividends_and_refuses_an_unadjusted_jump() {
    let window = twelve_months();
    let calm = trades(&[
        (date!(2025 - 12 - 10), dec!(100)),
        (date!(2026 - 06 - 01), dec!(105)),
        (date!(2026 - 12 - 10), dec!(110)),
    ]);
    let nothing_paid = YahooDividends {
        fetched_on: date!(2026 - 12 - 06),
        events: &[],
    };
    let etf = |trades: &[Trade], yahoo: Option<YahooDividends<'static>>| {
        etf_return(
            &AssetInput {
                trades,
                stock: &[],
                dividends: Some(&[]),
                b3_since: None,
                yahoo,
            },
            window,
            &all_read(),
        )
    };
    let out = etf(&calm, Some(nothing_paid));
    assert_eq!(out.price_return, Some(dec!(0.1)));
    assert_eq!(out.total_return, Some(dec!(0.1)));
    assert_eq!(out.base_price_date, Some(date!(2025 - 12 - 10)));
    let out = etf(&calm, None);
    assert_eq!(out.price_return, Some(dec!(0.1)));
    assert_eq!(
        out.gaps.get(&Measure::TotalReturn),
        Some(&Gap::NoDividendData)
    );
    // Desdobramento de 1 para 10 em junho: de 105 para 10,6.
    let split = trades(&[
        (date!(2025 - 12 - 10), dec!(100)),
        (date!(2026 - 06 - 01), dec!(105)),
        (date!(2026 - 06 - 02), dec!(10.6)),
        (date!(2026 - 12 - 10), dec!(11)),
    ]);
    let out = etf(&split, Some(nothing_paid));
    assert_eq!(out.price_return, None);
    assert_eq!(out.total_return, None);
    assert_eq!(
        out.gaps.get(&Measure::PriceReturn),
        Some(&Gap::UnadjustedCorporateEvent)
    );
}
