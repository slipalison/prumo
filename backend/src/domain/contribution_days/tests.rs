use super::*;
use proptest::prelude::*;
use rust_decimal_macros::dec;
use time::macros::date;

fn portfolio(n: u128) -> PortfolioId {
    PortfolioId(Uuid::from_u128(n))
}

fn asset_of(symbol: &str) -> Uuid {
    let n = symbol.bytes().fold(7u128, |acc, b| {
        acc.wrapping_mul(131).wrapping_add(u128::from(b))
    });
    Uuid::from_u128(n)
}

fn class_of(symbol: &str) -> AssetClass {
    if symbol.ends_with("11") {
        AssetClass::BrReits
    } else if symbol == "CDB" {
        AssetClass::FixedIncome
    } else {
        AssetClass::BrStocks
    }
}

/// Um lançamento fictício em reais, sem taxa, da B3.
fn entry(p: PortfolioId, kind: Kind, date: Date, symbol: &str, quantity: Decimal) -> BookEntry {
    let seq = i64::from(date.to_julian_day());
    BookEntry {
        id: Uuid::new_v4(),
        portfolio_id: p,
        seq,
        asset_id: Some(asset_of(&format!("{symbol}{}", p.0))),
        symbol: (symbol != "CDB").then(|| symbol.to_owned()),
        display_name: format!("{symbol} fictício"),
        asset_class: class_of(symbol),
        listed_on_b3: symbol != "CDB",
        treasury: false,
        kind,
        trade_date: date,
        quantity,
        unit_price: None,
        fees: Decimal::ZERO,
        currency: "BRL".into(),
        fx_rate: None,
        origin: Origin::B3,
        matched_b3: false,
        contribution_id: None,
        transfer_id: None,
    }
}

fn priced(mut e: BookEntry, price: Decimal) -> BookEntry {
    e.unit_price = Some(price);
    e
}

fn buy(p: PortfolioId, date: Date, symbol: &str, q: Decimal, price: Decimal) -> BookEntry {
    priced(entry(p, Kind::Buy, date, symbol, q), price)
}

fn sell(p: PortfolioId, date: Date, symbol: &str, q: Decimal, price: Decimal) -> BookEntry {
    priced(entry(p, Kind::Sell, date, symbol, q), price)
}

fn all_days<'a>(book: &'a [BookEntry], filters: &Filters) -> Vec<FlowDay<'a>> {
    flow_days(book, filters)
}

fn refs<'a, 'b>(days: &'b [FlowDay<'a>]) -> Vec<&'b FlowDay<'a>> {
    days.iter().collect()
}

const TODAY: Date = date!(2026 - 12 - 11);

#[test]
fn a_day_of_buys_is_one_contribution_with_its_items() {
    let a = portfolio(1);
    let mut itsa = buy(a, date!(2026 - 12 - 04), "ITSA4", dec!(100), dec!(11.50));
    itsa.fees = dec!(0.40);
    let mut dollar = buy(a, date!(2026 - 12 - 04), "IVVB11", dec!(2), dec!(36));
    dollar.currency = "USD".into();
    dollar.fx_rate = Some(dec!(5));
    let book = vec![
        buy(a, date!(2026 - 12 - 04), "KNRI11", dec!(5), dec!(140)),
        itsa,
        dollar,
        buy(a, date!(2026 - 12 - 05), "KNRI11", dec!(1), dec!(140)),
    ];
    let days = all_days(&book, &Filters::default());
    assert_eq!(days.len(), 2);
    let first = &days[0];
    assert!(first.is_contribution());
    assert!(!first.sold_same_day());
    // 700 + 1.150,40 + 360 (US$ 72 a R$ 5): as taxas e o câmbio entram.
    assert_eq!(first.bought, dec!(2210.40));
    assert_eq!(first.fees, dec!(0.40));
    assert_eq!(first.withdrawn, Decimal::ZERO);
    let order: Vec<&str> = first
        .items
        .iter()
        .map(|e| e.symbol.as_deref().unwrap())
        .collect();
    assert_eq!(
        order,
        ["ITSA4", "KNRI11", "IVVB11"],
        "do maior para o menor"
    );
    let t = totals(&refs(&days), 1);
    assert_eq!((t.contributions, t.buys, t.assets), (2, 4, 3));
    assert_eq!(t.bought, dec!(2350.40));
    assert_eq!(t.mean, Some(dec!(1175.20)));
}

#[test]
fn a_swap_on_the_same_day_keeps_the_purchases_as_the_contribution() {
    let a = portfolio(1);
    let mut b3_sell = sell(a, date!(2026 - 09 - 03), "ITSA4", dec!(100), dec!(10));
    b3_sell.fees = dec!(1);
    let book = vec![
        buy(a, date!(2026 - 09 - 03), "KNRI11", dec!(20), dec!(150)),
        b3_sell,
        sell(a, date!(2026 - 09 - 10), "KNRI11", dec!(2), dec!(150)),
    ];
    let days = all_days(&book, &Filters::default());
    let swap = &days[0];
    assert!(swap.is_contribution());
    assert!(swap.sold_same_day());
    assert_eq!(swap.bought, dec!(3000));
    // A venda líquida das taxas.
    assert_eq!(swap.withdrawn, dec!(999));
    assert_eq!(swap.net(), dec!(2001));
    // O dia só com venda é retirada, não aporte.
    assert!(!days[1].is_contribution());
    let t = totals(&refs(&days), 1);
    assert_eq!(t.contributions, 1);
    assert_eq!(t.bought, dec!(3000));
    assert_eq!(t.withdrawn, dec!(1299));
    assert_eq!(t.net, dec!(1701));
    assert_eq!(t.mean, Some(dec!(3000)));
}

#[test]
fn what_is_not_money_stays_out() {
    let a = portfolio(1);
    let day = date!(2026 - 05 - 04);
    let mut removed = buy(a, day, "WEGE3", dec!(10), dec!(40));
    removed.asset_id = None;
    let mut transfer = priced(
        entry(a, Kind::TransferIn, day, "KNRI11", dec!(3)),
        dec!(120),
    );
    transfer.transfer_id = Some(Uuid::new_v4());
    let book = vec![
        priced(entry(a, Kind::Opening, day, "KNRI11", dec!(10)), dec!(100)),
        entry(a, Kind::Split, day, "ITSA4", dec!(10)),
        entry(a, Kind::Bonus, day, "ITSA4", dec!(1)),
        entry(a, Kind::ReverseSplit, day, "ITSA4", dec!(1)),
        entry(a, Kind::Adjustment, day, "ITSA4", dec!(-2)),
        transfer,
        removed,
    ];
    assert!(all_days(&book, &Filters::default()).is_empty());
    let out = excluded(&book, Window { from: day, to: day });
    assert_eq!(
        out,
        Excluded {
            corporate_events: 3,
            adjustments: 1,
            transfers: 1,
            removed_assets: 1,
        }
    );
    let opening = opening(&book).unwrap();
    assert_eq!((opening.entries, opening.assets), (1, 1));
    assert_eq!(opening.unknown_cost_assets, 0);
}

#[test]
fn in_all_each_day_in_each_portfolio_is_a_contribution() {
    let (a, b) = (portfolio(1), portfolio(2));
    let day = date!(2026 - 06 - 10);
    let book = vec![
        buy(a, day, "KNRI11", dec!(10), dec!(100)),
        buy(b, day, "KNRI11", dec!(5), dec!(100)),
        buy(b, day, "ITSA4", dec!(10), dec!(10)),
    ];
    let days = all_days(&book, &Filters::default());
    let t = totals(&refs(&days), 1);
    assert_eq!(t.contributions, 2);
    // O mesmo símbolo nas duas carteiras é um ativo só.
    assert_eq!(t.assets, 2);
    assert_eq!(t.mean, Some(dec!(800)));
    let by_portfolio = groups(&refs(&days), |d, _| d.portfolio_id);
    assert_eq!(by_portfolio[&a].bought, dec!(1000));
    assert_eq!(by_portfolio[&b].bought, dec!(600));
    assert_eq!(by_portfolio[&b].contributions, 1);
}

#[test]
fn filters_apply_to_items_first_and_value_to_the_day() {
    let a = portfolio(1);
    let book = vec![
        buy(a, date!(2026 - 03 - 10), "KNRI11", dec!(10), dec!(100)),
        buy(a, date!(2026 - 03 - 10), "ITSA4", dec!(100), dec!(10)),
        buy(a, date!(2026 - 04 - 10), "KNRI11", dec!(2), dec!(100)),
        sell(a, date!(2026 - 05 - 10), "KNRI11", dec!(1), dec!(100)),
    ];
    let reits = Filters {
        items: ItemFilter {
            asset_class: Some(AssetClass::BrReits),
            ..ItemFilter::default()
        },
        ..Filters::default()
    };
    let days = all_days(&book, &reits);
    // O aporte de março passa a valer só os FIIs dele.
    assert_eq!(days[0].bought, dec!(1000));
    assert_eq!(days.len(), 3);
    let by_symbol = Filters {
        items: ItemFilter {
            symbol: Some("ITSA4".into()),
            ..ItemFilter::default()
        },
        ..Filters::default()
    };
    assert_eq!(all_days(&book, &by_symbol).len(), 1);
    let manual_only = Filters {
        items: ItemFilter {
            origins: Some([Origin::Manual].into()),
            ..ItemFilter::default()
        },
        ..Filters::default()
    };
    assert!(all_days(&book, &manual_only).is_empty());
    // O valor vale para o aporte, depois dos outros filtros; a retirada sai.
    let big = Filters {
        items: ItemFilter::default(),
        value: ValueRange {
            min: Some(dec!(1500)),
            max: None,
        },
    };
    let days = all_days(&book, &big);
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].bought, dec!(2000));
    let small_reits = Filters {
        items: reits.items.clone(),
        value: ValueRange {
            min: None,
            max: Some(dec!(1000)),
        },
    };
    let days = all_days(&book, &small_reits);
    assert_eq!(
        days.iter().map(|d| d.bought).collect::<Vec<_>>(),
        [dec!(1000), dec!(200)]
    );
    // O ativo sem símbolo filtra pelo id; o dia passa a valer só ele.
    let cdb = buy(a, date!(2026 - 03 - 10), "CDB", dec!(500), dec!(1));
    let by_id = Filters {
        items: ItemFilter {
            asset_id: cdb.asset_id,
            ..ItemFilter::default()
        },
        ..Filters::default()
    };
    let with_cdb = [book.clone(), vec![cdb]].concat();
    let days = all_days(&with_cdb, &by_id);
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].bought, dec!(500));
    assert_eq!(days[0].items.len(), 1);
}

#[test]
fn periods_count_calendar_months() {
    let w = |period| {
        window(
            period,
            TODAY,
            Window {
                from: TODAY,
                to: TODAY,
            },
            None,
        )
    };
    let twelve = w(Period::TwelveMonths);
    assert_eq!(twelve.from, date!(2026 - 01 - 01));
    assert_eq!(twelve.to, TODAY);
    assert_eq!(twelve.months(), 12);
    assert_eq!(
        previous(Period::TwelveMonths, twelve),
        Some(Window {
            from: date!(2025 - 01 - 01),
            to: date!(2025 - 12 - 31)
        })
    );
    let two = w(Period::TwoYears);
    assert_eq!((two.from, two.months()), (date!(2025 - 01 - 01), 24));
    assert_eq!(
        previous(Period::TwoYears, two).unwrap().from,
        date!(2023 - 01 - 01)
    );
    assert_eq!(w(Period::FiveYears).months(), 60);
    let ytd = w(Period::YearToDate);
    assert_eq!((ytd.from, ytd.months()), (date!(2026 - 01 - 01), 12));
    assert_eq!(
        previous(Period::YearToDate, ytd),
        Some(Window {
            from: date!(2025 - 01 - 01),
            to: date!(2025 - 12 - 11)
        })
    );
    let month = w(Period::Month);
    assert_eq!((month.from, month.months()), (date!(2026 - 12 - 01), 1));
    assert_eq!(
        previous(Period::Month, month),
        Some(Window {
            from: date!(2026 - 11 - 01),
            to: date!(2026 - 11 - 11)
        })
    );
    // Os mesmos dias do mês passado, no tamanho dele.
    let march = window(
        Period::Month,
        date!(2026 - 03 - 31),
        Window {
            from: TODAY,
            to: TODAY,
        },
        None,
    );
    assert_eq!(
        previous(Period::Month, march).unwrap().to,
        date!(2026 - 02 - 28)
    );
    let leap = window(
        Period::YearToDate,
        date!(2028 - 02 - 29),
        Window {
            from: TODAY,
            to: TODAY,
        },
        None,
    );
    assert_eq!(
        previous(Period::YearToDate, leap).unwrap().to,
        date!(2027 - 02 - 28)
    );
    // Tudo: desde o mês da primeira compra, sem comparação.
    let all = window(
        Period::All,
        TODAY,
        Window {
            from: TODAY,
            to: TODAY,
        },
        Some(date!(2024 - 03 - 04)),
    );
    assert_eq!((all.from, all.months()), (date!(2024 - 03 - 01), 34));
    assert_eq!(previous(Period::All, all), None);
    assert_eq!(w(Period::All).from, date!(2026 - 12 - 01));
    // Datas: o mesmo número de dias logo antes.
    let custom = Window {
        from: date!(2026 - 03 - 01),
        to: date!(2026 - 06 - 30),
    };
    assert_eq!(window(Period::Custom, TODAY, custom, None), custom);
    assert_eq!(custom.months(), 4);
    assert_eq!(
        previous(Period::Custom, custom),
        Some(Window {
            from: date!(2025 - 10 - 30),
            to: date!(2026 - 02 - 28)
        })
    );
    // A comparação só com o livro chegando ao mês do começo dela.
    let before = previous(Period::TwelveMonths, twelve).unwrap();
    assert!(covers(Some(date!(2025 - 01 - 20)), before));
    assert!(!covers(Some(date!(2025 - 02 - 01)), before));
    assert!(!covers(None, before));
    for period in Period::ALL {
        assert_eq!(Period::parse(period.as_str()), Some(period));
    }
    assert_eq!(Period::parse("1y"), None);
}

#[test]
fn numbers_of_a_period() {
    let a = portfolio(1);
    let book = vec![
        buy(a, date!(2026 - 01 - 10), "KNRI11", dec!(10), dec!(100)),
        buy(a, date!(2026 - 03 - 10), "KNRI11", dec!(50), dec!(100)),
        buy(a, date!(2026 - 03 - 20), "ITSA4", dec!(30), dec!(10)),
        buy(a, date!(2026 - 06 - 10), "KNRI11", dec!(10), dec!(120)),
    ];
    let days = all_days(&book, &Filters::default());
    let t = totals(&refs(&days), 12);
    assert_eq!(t.contributions, 4);
    assert_eq!(t.bought, dec!(7500));
    assert_eq!(t.mean, Some(dec!(1875)));
    // A mediana de um número par: a média dos dois do meio.
    assert_eq!(t.median, Some(dec!(1100)));
    assert_eq!(t.monthly_mean, dec!(625));
    assert_eq!(
        t.largest,
        Some(Point {
            date: date!(2026 - 03 - 10),
            portfolio_id: a,
            value: dec!(5000)
        })
    );
    assert_eq!((t.months_with, t.months_total), (3, 12));
    let none = totals(&[], 12);
    assert_eq!((none.mean, none.median, none.largest), (None, None, None));
    assert_eq!(median(&[dec!(3), dec!(1), dec!(2)]), Some(dec!(2)));
}

#[test]
fn the_streak_ends_in_the_last_closed_month_while_today_has_none() {
    let months: BTreeSet<YearMonth> = [(2026, 9), (2026, 10), (2026, 11), (2026, 6)]
        .into_iter()
        .map(|(year, month)| YearMonth { year, month })
        .collect();
    let s = streak(&months, TODAY, TODAY);
    assert_eq!(s.months, 3);
    assert_eq!(
        s.until,
        Some(YearMonth {
            year: 2026,
            month: 11
        })
    );
    let mut with_today = months.clone();
    with_today.insert(YearMonth {
        year: 2026,
        month: 12,
    });
    assert_eq!(streak(&with_today, TODAY, TODAY).months, 4);
    // Um período de datas que termina no passado conta até o mês dele.
    let s = streak(&months, date!(2026 - 07 - 15), TODAY);
    assert_eq!((s.months, s.until), (0, None));
    assert_eq!(streak(&months, date!(2026 - 06 - 30), TODAY).months, 1);
}

#[test]
fn month_rows_keep_empty_months_and_mark_the_partial_one() {
    let a = portfolio(1);
    let book = vec![
        buy(a, date!(2026 - 10 - 10), "KNRI11", dec!(10), dec!(100)),
        buy(a, date!(2026 - 10 - 10), "ITSA4", dec!(10), dec!(10)),
        sell(a, date!(2026 - 12 - 01), "KNRI11", dec!(2), dec!(110)),
    ];
    let days = all_days(&book, &Filters::default());
    let rows = month_rows(
        &refs(&days),
        YearMonth {
            year: 2026,
            month: 10,
        },
        YearMonth {
            year: 2026,
            month: 12,
        },
        TODAY,
    );
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].bought, dec!(1100));
    assert_eq!(rows[0].by_class[&AssetClass::BrReits], dec!(1000));
    assert_eq!(rows[0].by_portfolio[&a], dec!(1100));
    assert_eq!(rows[0].contributions, 1);
    assert_eq!(rows[1].bought, Decimal::ZERO);
    assert_eq!(rows[1].until, None);
    assert_eq!(rows[2].net, dec!(-220));
    assert_eq!(rows[2].contributions, 0);
    assert_eq!(rows[2].until, Some(TODAY));
}

#[test]
fn rolling_twelve_months_start_at_the_twelfth_month() {
    let a = portfolio(1);
    let book: Vec<BookEntry> = (1..=14u8)
        .map(|i| {
            let month = YearMonth {
                year: 2025,
                month: 1,
            }
            .shift(i32::from(i) - 1);
            buy(a, month_start(month), "KNRI11", Decimal::from(i), dec!(100))
        })
        .collect();
    let days = all_days(&book, &Filters::default());
    let history = month_rows(
        &refs(&days),
        YearMonth {
            year: 2025,
            month: 1,
        },
        YearMonth {
            year: 2026,
            month: 2,
        },
        date!(2026 - 02 - 28),
    );
    let rolling = rolling_12m(&history);
    assert_eq!(rolling.len(), 3);
    assert_eq!(
        rolling[0].month,
        YearMonth {
            year: 2025,
            month: 12
        }
    );
    // 1 + 2 + … + 12 cotas a R$ 100.
    assert_eq!(rolling[0].bought, dec!(7800));
    assert_eq!(rolling[2].bought, dec!(10200));
    assert!(rolling_12m(&history[..11]).is_empty());
}

#[test]
fn where_the_money_went() {
    let a = portfolio(1);
    let mut cdb = buy(a, date!(2026 - 02 - 10), "CDB", dec!(5000), dec!(1));
    cdb.origin = Origin::Manual;
    let book = vec![
        buy(a, date!(2026 - 02 - 10), "KNRI11", dec!(10), dec!(100)),
        buy(a, date!(2026 - 03 - 10), "KNRI11", dec!(10), dec!(110)),
        buy(a, date!(2026 - 03 - 10), "ITSA4", dec!(100), dec!(10)),
        sell(a, date!(2026 - 04 - 10), "ITSA4", dec!(10), dec!(12)),
        cdb,
    ];
    let days = all_days(&book, &Filters::default());
    let by_class = groups(&refs(&days), |_, e| e.asset_class);
    let reits = &by_class[&AssetClass::BrReits];
    assert_eq!(reits.bought, dec!(2100));
    assert_eq!(reits.contributions, 2);
    assert_eq!(reits.mean(), Some(dec!(1050)));
    assert_eq!(reits.last, Some(date!(2026 - 03 - 10)));
    assert_eq!(reits.share(dec!(8100)), dec!(25.93));
    let stocks = &by_class[&AssetClass::BrStocks];
    assert_eq!(stocks.withdrawn, dec!(120));
    let by_asset = groups(&refs(&days), |_, e| e.asset_key());
    let knri = &by_asset[&AssetKey::Symbol(AssetClass::BrReits, "KNRI11".into())];
    assert_eq!(knri.quantity, dec!(20));
    assert_eq!(knri.purchase_average_price(), Some(dec!(105)));
    let fixed = by_asset
        .values()
        .find(|g| g.asset_class == AssetClass::FixedIncome)
        .unwrap();
    // Renda fixa por valor não tem preço médio de compra.
    assert_eq!(fixed.purchase_average_price(), None);
    let origins = origin_counts(&refs(&days));
    assert_eq!(origins[&Origin::B3], 3);
    assert_eq!(origins[&Origin::Manual], 1);
    assert_eq!(origins[&Origin::Aportar], 0);
    assert_eq!(Group::of(&book[0]).share(Decimal::ZERO), Decimal::ZERO);
}

#[test]
fn the_list_shows_blocks_in_the_natural_order() {
    let (a, b) = (portfolio(1), portfolio(2));
    let transfer = Uuid::new_v4();
    let mut out_leg = priced(
        entry(
            a,
            Kind::TransferOut,
            date!(2026 - 05 - 02),
            "KNRI11",
            dec!(3),
        ),
        dec!(120),
    );
    out_leg.transfer_id = Some(transfer);
    let mut in_leg = priced(
        entry(
            b,
            Kind::TransferIn,
            date!(2026 - 05 - 02),
            "KNRI11",
            dec!(3),
        ),
        dec!(120),
    );
    in_leg.transfer_id = Some(transfer);
    let book = vec![
        entry(a, Kind::Opening, date!(2026 - 05 - 01), "ITSA4", dec!(100)),
        buy(a, date!(2026 - 05 - 01), "KNRI11", dec!(10), dec!(100)),
        buy(b, date!(2026 - 05 - 01), "ITSA4", dec!(10), dec!(10)),
        sell(a, date!(2026 - 05 - 03), "KNRI11", dec!(1), dec!(100)),
        priced(
            entry(
                a,
                Kind::Amortization,
                date!(2026 - 05 - 03),
                "KNRI11",
                dec!(9),
            ),
            dec!(1),
        ),
        out_leg,
        in_leg,
    ];
    let window = Window {
        from: date!(2026 - 05 - 01),
        to: date!(2026 - 05 - 31),
    };
    let order = [a, b];
    let plain = listing(
        &book,
        &Filters::default(),
        window,
        Shown::default(),
        true,
        &order,
    );
    let kinds: Vec<(Date, BlockKind)> = plain.blocks.iter().map(|b| (b.date, b.kind)).collect();
    assert_eq!(
        kinds,
        [
            (date!(2026 - 05 - 03), BlockKind::Withdrawal),
            (date!(2026 - 05 - 01), BlockKind::Contribution),
            (date!(2026 - 05 - 01), BlockKind::Contribution),
        ]
    );
    assert_eq!(plain.blocks[1].portfolio_id, Some(a));
    assert_eq!(
        plain.counts,
        KindCounts {
            buy: 2,
            withdrawal: 1,
            amortization: 1,
            opening: 1,
            transfers: 1,
        }
    );
    // Também mostrar saldo inicial e transferências; em "Todas", a
    // transferência é um item só, de uma carteira para a outra.
    let everything = Shown {
        opening: true,
        transfers: true,
        ..Shown::default()
    };
    // Os blocos por tipo seguem o que a lista mostra.
    assert_eq!(
        plain.block_counts,
        BlockCounts {
            contribution: 2,
            withdrawal: 1,
            opening: 0,
            transfer: 0,
        }
    );
    let full = listing(&book, &Filters::default(), window, everything, true, &order);
    assert_eq!(full.blocks.len(), 5);
    assert_eq!(
        full.block_counts,
        BlockCounts {
            contribution: 2,
            withdrawal: 1,
            opening: 1,
            transfer: 1,
        }
    );
    let moved = full
        .blocks
        .iter()
        .find(|b| b.kind == BlockKind::Transfer)
        .unwrap();
    assert_eq!(moved.portfolio_id, None);
    assert_eq!(moved.items.len(), 1);
    assert_eq!(moved.items[0].transfer(), Some((Some(a), Some(b))));
    assert_eq!(moved.items[0].value(), Some(dec!(360)));
    let opening = full
        .blocks
        .iter()
        .find(|b| b.kind == BlockKind::Opening)
        .unwrap();
    assert_eq!(opening.items[0].value(), None, "saldo sem preço médio");
    // Numa carteira só, a perna é um item da carteira dela.
    let mine: Vec<BookEntry> = book
        .iter()
        .filter(|e| e.portfolio_id == a)
        .cloned()
        .collect();
    let single = listing(&mine, &Filters::default(), window, everything, false, &[a]);
    let leg = single
        .blocks
        .iter()
        .find(|b| b.kind == BlockKind::Transfer)
        .unwrap();
    assert_eq!(leg.portfolio_id, Some(a));
    assert_eq!(leg.items[0].value(), Some(dec!(-360)));
    // Só as compras: o dia só com retirada some, o número do dia fica.
    let buys_only = Shown {
        withdrawal: false,
        amortization: false,
        ..Shown::default()
    };
    let list = listing(&book, &Filters::default(), window, buys_only, true, &order);
    assert_eq!(list.blocks.len(), 2);
    assert_eq!(list.blocks[0].origins(), [Origin::B3]);
    assert_eq!(list.block_counts.contribution, 2);
    assert_eq!(list.block_counts.withdrawal, 0);
}

#[test]
fn outside_flows_are_valued_at_the_price_of_the_day() {
    let (a, b) = (portfolio(1), portfolio(2));
    let day = date!(2026 - 05 - 02);
    let transfer = Uuid::new_v4();
    let mut out_leg = entry(a, Kind::TransferOut, day, "KNRI11", dec!(3));
    out_leg.transfer_id = Some(transfer);
    let mut in_leg = entry(b, Kind::TransferIn, day, "KNRI11", dec!(3));
    in_leg.transfer_id = Some(transfer);
    let book = vec![
        entry(a, Kind::Opening, day, "KNRI11", dec!(10)),
        entry(a, Kind::Opening, day, "CDB", dec!(2500)),
        entry(a, Kind::Adjustment, day, "KNRI11", dec!(-1)),
        entry(a, Kind::Adjustment, day, "CDB", dec!(37.5)),
        entry(a, Kind::Opening, day, "ITSA4", dec!(100)),
        out_leg,
        in_leg,
        buy(a, day, "KNRI11", dec!(1), dec!(100)),
    ];
    let price = |e: &BookEntry| match e.symbol.as_deref() {
        Some("KNRI11") => Some(dec!(130)),
        _ => None,
    };
    let w = Window { from: day, to: day };
    let flows = outside_flows(&book, w, price);
    // 10 × 130 + o CDB pelo valor.
    assert_eq!(flows.opening, dec!(3800));
    // O ajuste do cotado pelo preço; o da renda fixa por valor é rendimento.
    assert_eq!(flows.adjustments, dec!(-130));
    // As duas pernas de dentro do alcance se anulam.
    assert_eq!(flows.transfers, Decimal::ZERO);
    assert_eq!(flows.unpriced, 1);
    // Numa carteira, a perna que sai é fluxo negativo.
    let mine: Vec<BookEntry> = book
        .iter()
        .filter(|e| e.portfolio_id == a)
        .cloned()
        .collect();
    assert_eq!(outside_flows(&mine, w, price).transfers, dec!(-390));
}

#[test]
fn names_of_the_choices() {
    for origin in Origin::ALL {
        assert_eq!(Origin::parse(origin.as_str()), Some(origin));
    }
    assert_eq!(Origin::parse("plan"), None);
    assert_eq!(BlockKind::Transfer.as_str(), "transfer");
    assert!(Role::of(Kind::Redemption).is_flow());
    assert!(!Role::of(Kind::Opening).is_flow());
    assert_eq!(
        months_between(
            YearMonth {
                year: 2026,
                month: 3
            },
            YearMonth {
                year: 2026,
                month: 1
            }
        ),
        0
    );
}

// ------------------------------------------------------------ propriedades --

fn arb_book() -> impl Strategy<Value = Vec<BookEntry>> {
    let symbols = ["KNRI11", "HGLG11", "ITSA4", "WEGE3", "CDB"];
    prop::collection::vec(
        (
            0u128..3,
            0i64..400,
            0usize..5,
            0u8..3,
            1i64..500,
            1i64..20_000,
        ),
        0..60,
    )
    .prop_map(move |rows| {
        rows.into_iter()
            .map(|(p, offset, symbol, kind, quantity, price)| {
                let date = date!(2025 - 11 - 01) + Duration::days(offset);
                let symbol = symbols[symbol];
                let quantity = Decimal::from(quantity);
                let price = Decimal::new(price, 2);
                let mut e = match kind {
                    0 | 1 => buy(portfolio(p), date, symbol, quantity, price),
                    _ => sell(portfolio(p), date, symbol, quantity, price),
                };
                e.origin = Origin::ALL[usize::try_from(offset % 3).unwrap_or(0)];
                e
            })
            .collect()
    })
}

proptest! {
    /// "Todas" é a soma: a contagem e o aportado de todas as carteiras juntas
    /// são a soma dos de cada carteira.
    #[test]
    fn all_is_the_sum_of_each_portfolio(book in arb_book()) {
        let days = flow_days(&book, &Filters::default());
        let whole = totals(&refs(&days), 12);
        let mut count = 0;
        let mut bought = Decimal::ZERO;
        for p in 0..3 {
            let mine: Vec<BookEntry> = book.iter().filter(|e| e.portfolio_id == portfolio(p)).cloned().collect();
            let days = flow_days(&mine, &Filters::default());
            let t = totals(&refs(&days), 12);
            count += t.contributions;
            bought += t.bought;
        }
        prop_assert_eq!(whole.contributions, count);
        prop_assert_eq!(whole.bought, bought);
        prop_assert_eq!(whole.net, whole.bought - whole.withdrawn);
    }

    /// O filtro de classe reparte o aportado: a soma das classes é o total, e
    /// o explorador por classe dá os mesmos números.
    #[test]
    fn classes_split_the_total(book in arb_book()) {
        let days = flow_days(&book, &Filters::default());
        let whole = totals(&refs(&days), 12);
        let by_class = groups(&refs(&days), |_, e| e.asset_class);
        let mut sum = Decimal::ZERO;
        for class in AssetClass::ALL {
            let filters = Filters {
                items: ItemFilter { asset_class: Some(class), ..ItemFilter::default() },
                ..Filters::default()
            };
            let part_days = flow_days(&book, &filters);
            let part = totals(&refs(&part_days), 12);
            sum += part.bought;
            prop_assert_eq!(by_class.get(&class).map_or(Decimal::ZERO, |g| g.bought), part.bought);
            prop_assert_eq!(by_class.get(&class).map_or(0, |g| g.contributions), part.contributions);
        }
        prop_assert_eq!(sum, whole.bought);
    }

    /// A média e a mediana ficam entre o menor e o maior aporte; os meses
    /// somam o total; o filtro de valor só deixa aportes dentro da faixa.
    #[test]
    fn numbers_stay_inside_what_was_contributed(book in arb_book(), min in 0i64..3_000_000) {
        let days = flow_days(&book, &Filters::default());
        let refs = refs(&days);
        let t = totals(&refs, 12);
        let values: Vec<Decimal> = points(&refs).iter().map(|p| p.value).collect();
        if let (Some(low), Some(high)) = (values.iter().min(), values.iter().max()) {
            let mean = t.mean.unwrap();
            let median = t.median.unwrap();
            prop_assert!(mean >= *low - dec!(0.01) && mean <= *high + dec!(0.01));
            prop_assert!(median >= *low && median <= *high);
            prop_assert_eq!(t.largest.unwrap().value, *high);
        }
        let rows = month_rows(&refs, YearMonth { year: 2025, month: 11 }, YearMonth { year: 2026, month: 12 }, date!(2026 - 12 - 31));
        let month_sum: Decimal = rows.iter().map(|r| r.bought).sum();
        prop_assert!((month_sum - t.bought).abs() <= dec!(0.01) * Decimal::from(rows.len()));
        prop_assert_eq!(rows.iter().map(|r| r.contributions).sum::<usize>(), t.contributions);
        let min = Decimal::new(min, 2);
        let ranged = Filters { value: ValueRange { min: Some(min), max: None }, ..Filters::default() };
        for day in flow_days(&book, &ranged) {
            prop_assert!(day.is_contribution());
            prop_assert!(round_cents(day.bought) >= min);
        }
    }
}
