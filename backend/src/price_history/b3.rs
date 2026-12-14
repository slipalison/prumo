//! O braço da B3 de [`super::load`]: ação, unit, FII, Fiagro, fundo de índice
//! e BDR pelo histórico diário da B3 desde 1995 (`b3_history::read`,
//! docs/mercado.md § Histórico desde 1995). Daqui sai o fechamento cru de
//! cada pregão (o preço da época, por ação), os ajustes que o próprio
//! histórico calcula (por desdobramento e de retorno total, com o JCP bruto),
//! os eventos para a simulação (os proventos líquidos pela regra da Renda) e
//! a cobertura: os saltos sem explicação e os eventos não ajustados viram
//! períodos de ajuste incerto.
//!
//! Enquanto a carga não tem todos os anos do período pedido
//! (`Store::b3_history_status`), vale o que o Prumo guarda do Yahoo em
//! `price_history` (`PETR4.SA`), com a cobertura real dele; sem isso, o que
//! a carga já tem, com o aviso dos anos que faltam.

use rust_decimal::Decimal;
use time::Date;

use super::{stored_symbol, AssetData, Instrument, Listing, LoadError, SourceAdjusted, NAME_MAX};
use crate::b3_history::read::{known_events, resolve, HistoryKey, KnownEvents};
use crate::domain::answers::short_text;
use crate::domain::asset_class::AssetClass;
use crate::domain::b3_history::{
    adjust_series, Adjust, Bar, Coverage as B3Coverage, HistoryKind, Issue, IssueKind,
    PriceEventKind, SeriesInput, YahooSplit, FIRST_YEAR,
};
use crate::domain::history_archive::Coverage;
use crate::domain::income::jcp_withholding_rate;
use crate::domain::income::today_in_brazil;
use crate::domain::income::withholding::Origin;
use crate::domain::income::IncomeKind;
use crate::domain::income_auto::cash_kind;
use crate::domain::price_history::{Known, Uncertain, STALE_DAYS};
use crate::domain::retro::Series;
use crate::domain::simulation::Payment;
use crate::store::b3_history::{HistoryAsset, HistoryYear};
use crate::store::{Store, StoreError};

/// O status do ano carregado inteiro em `b3_history_years`.
const LOADED: &str = "loaded";

/// Os anos de `from` a `to` (desde 1995) que a carga ainda não tem.
pub fn missing_years(years: &[HistoryYear], from: Date, to: Date) -> Vec<i32> {
    (from.year().max(FIRST_YEAR)..=to.year())
        .filter(|y| !years.iter().any(|h| h.year == *y && h.status == LOADED))
        .collect()
}

pub(super) async fn load(
    store: &Store,
    symbol: &str,
    from: Date,
    to: Date,
) -> Result<AssetData, LoadError> {
    let status = store.b3_history_status().await?;
    let missing = missing_years(&status.years, from, to);
    let key = HistoryKey::Symbol(symbol.to_owned());
    let asset = match resolve(store, &key, Some(to)).await? {
        Some(isin) => store.b3_history_asset(&isin).await?,
        None => None,
    };
    if let (Some(asset), true) = (&asset, missing.is_empty()) {
        return Ok(history(store, asset, from, to).await?);
    }
    let fallback = yahoo(store, symbol, from, to, &missing).await?;
    match (fallback, asset) {
        (Some(data), _) => Ok(data),
        (None, Some(asset)) => {
            let mut data = history(store, &asset, from, to).await?;
            data.notes.push(loading_note(&missing));
            Ok(data)
        }
        (None, None) => Err(LoadError::NotFound(not_found(symbol, &missing))),
    }
}

fn loading_note(missing: &[i32]) -> String {
    let years: Vec<String> = missing.iter().map(i32::to_string).collect();
    format!(
        "O histórico da B3 desde 1995 ainda está sendo carregado: faltam os anos {} no \
         período pedido, que pode ter buracos.",
        years.join(", ")
    )
}

fn not_found(symbol: &str, missing: &[i32]) -> String {
    if missing.is_empty() {
        format!("A B3 não tem histórico de {symbol} (nenhum pregão do lote padrão desde 1995).")
    } else {
        format!(
            "O Prumo ainda não tem o histórico de {symbol}: {}",
            loading_note(missing)
        )
    }
}

/// O provisório: o que o Prumo guarda do Yahoo (`PETR4.SA`); `None`: nada.
async fn yahoo(
    store: &Store,
    symbol: &str,
    from: Date,
    to: Date,
    missing: &[i32],
) -> Result<Option<AssetData>, StoreError> {
    let series = format!("{symbol}.SA");
    let mut data = stored_symbol(
        store,
        Instrument::B3(symbol.to_owned()),
        &series,
        Origin::Brazil,
        (from, to),
    )
    .await?;
    if data.coverage.is_none() {
        return Ok(None);
    }
    data.currency = Some("BRL".to_owned());
    data.source = format!(
        "Yahoo ({series}): o fechamento real do dia, em reais, que o Prumo guarda dos ativos da \
         B3 de alguma carteira, dos seguidos e dos índices de referência"
    );
    if !missing.is_empty() {
        data.notes.push(loading_note(missing));
    }
    data.notes.push(
        "Proventos da B3 pelo Yahoo: o JCP vem somado ao dividendo, sem o IR retido (a Renda do \
         Prumo faz igual quando a fonte é o Yahoo)."
            .to_owned(),
    );
    Ok(Some(data))
}

/// O histórico da B3 de um papel na janela.
async fn history(
    store: &Store,
    asset: &HistoryAsset,
    from: Date,
    to: Date,
) -> Result<AssetData, StoreError> {
    let (start, end) = (from.max(asset.first_date), to.min(asset.last_date));
    let bars = if start <= end {
        store.b3_history_bars(&asset.isin, start, end).await?
    } else {
        Vec::new()
    };
    let yahoo = store.b3_history_yahoo_splits(&asset.isin).await?;
    let yahoo_splits: &[YahooSplit] = yahoo.as_ref().map_or(&[], |(_, s)| s.as_slice());
    let known = known_events(store, asset, yahoo.as_ref().map(|(_, s)| s.as_slice())).await?;
    let yahoo_checked_on = yahoo
        .as_ref()
        .and_then(|(check, _)| check.checked_at)
        .map(today_in_brazil);
    let name = store
        .market_screen_rows(std::slice::from_ref(&asset.symbol))
        .await?
        .remove(&asset.symbol)
        .and_then(|row| short_text(&row.name, NAME_MAX));
    let yahoo = YahooInput {
        splits: yahoo_splits,
        checked_on: yahoo_checked_on,
    };
    let mut data = from_history(asset, &bars, &known, yahoo, (from, to));
    data.name = name.or(data.name);
    Ok(data)
}

/// Os desdobramentos do Yahoo do papel e o dia em que foram conferidos
/// (`docs/mercado.md`, "O ajuste"): entram no ajuste só onde o preço confirma.
#[derive(Debug, Clone, Copy, Default)]
pub struct YahooInput<'a> {
    pub splits: &'a [YahooSplit],
    pub checked_on: Option<Date>,
}

/// A série da B3 pronta (puro: testável sem banco).
pub fn from_history(
    asset: &HistoryAsset,
    bars: &[Bar],
    known: &KnownEvents,
    yahoo: YahooInput<'_>,
    (from, to): (Date, Date),
) -> AssetData {
    let input = SeriesInput {
        bars,
        events: &known.events,
        splits_from: known.splits_from,
        dividends_from: known.dividends_from,
        dividends_until: known.dividends_until,
        yahoo_splits: yahoo.splits,
        yahoo_checked_on: yahoo.checked_on,
    };
    let raw = adjust_series(&input, Adjust::None);
    let closes = |adjust: Adjust| -> Series {
        adjust_series(&input, adjust)
            .bars
            .iter()
            .map(|b| (b.date, b.close))
            .collect()
    };
    let mut data = AssetData::plain(
        Instrument::B3(asset.symbol.clone()),
        "B3, série histórica de cotações (COTAHIST): o fechamento de cada pregão do lote \
         padrão, por ação da época, desde 1995",
    );
    data.name = short_text(&asset.short_name, NAME_MAX);
    data.listing = Some(Listing {
        isin: asset.isin.clone(),
        kind: asset.kind.as_str(),
    });
    data.currency = Some("BRL".to_owned());
    data.points = raw.bars.iter().map(|b| (b.date, b.raw_close)).collect();
    data.adjusted = Some(SourceAdjusted {
        splits: closes(Adjust::Splits),
        total_return: closes(Adjust::TotalReturn),
    });
    data.suspect = raw
        .coverage
        .issues
        .iter()
        .filter(|i| i.kind == IssueKind::SuspectClose)
        .map(|i| i.date)
        .collect();
    data.splits = splits(&raw.coverage);
    data.payments = payments(known, asset.kind, from, to);
    data.coverage = Some(Coverage {
        first: asset.first_date,
        last: asset.last_date,
        days: u32::try_from(bars.len()).unwrap_or(u32::MAX),
    });
    data.known = known_of(asset, &raw.coverage);
    data.boundary = boundary(asset, from, to);
    data.notes = notes(&raw.coverage);
    data
}

/// Os eventos em ações que o ajuste aplicou, como (o primeiro pregão depois
/// da data com, quantas cotas uma vira): os da B3 e os do Yahoo que o preço
/// confirmou. A simulação conta as cotas pelos mesmos eventos que ajustam o
/// preço; o do Yahoo sem confirmação fica fora dos dois.
fn splits(coverage: &B3Coverage) -> Vec<(Date, Decimal)> {
    coverage
        .stock_events
        .iter()
        .map(|e| (e.date, e.multiplier))
        .collect()
}

/// Os proventos em dinheiro da janela, com o líquido pela regra da Renda: o
/// JCP perde o IR retido (15% até 2025, 17,5% desde 2026, pela data em que
/// sai do preço, já que o histórico não traz a data de pagamento); o resto
/// (dividendo, rendimento, amortização) entra inteiro.
fn payments(known: &KnownEvents, kind: HistoryKind, from: Date, to: Date) -> Vec<Payment> {
    let class = match kind {
        HistoryKind::Fii | HistoryKind::Fiagro => AssetClass::BrReits,
        HistoryKind::Stock | HistoryKind::Unit | HistoryKind::Etf | HistoryKind::Bdr => {
            AssetClass::BrStocks
        }
    };
    known
        .events
        .iter()
        .filter_map(|e| match e.kind {
            PriceEventKind::Cash { amount, .. } => {
                let ex_date = e.record_date.next_day()?;
                let rate = match cash_kind(&e.label, class) {
                    IncomeKind::Jcp => jcp_withholding_rate(ex_date),
                    _ => Decimal::ZERO,
                };
                Some(Payment {
                    ex_date,
                    pay_date: None,
                    gross: amount,
                    net: (amount * (Decimal::ONE - rate)).round_dp(10),
                })
            }
            _ => None,
        })
        .filter(|p| p.ex_date >= from && p.ex_date <= to.next_day().unwrap_or(to))
        .collect()
}

/// A cobertura da B3 como a do Prumo: os desdobramentos valem desde o
/// primeiro pregão (a lista da B3 e a detecção de saltos), os proventos
/// pela lista, e cada salto sem explicação ou evento não ajustado deixa
/// incerto tudo antes dele (o fator de antes é desconhecido).
fn known_of(asset: &HistoryAsset, coverage: &B3Coverage) -> Known {
    Known {
        splits_since: Some(asset.first_date),
        dividends_since: coverage.dividends_from,
        dividends_until: coverage.dividends_until,
        uncertain: coverage
            .issues
            .iter()
            .filter(|i| i.kind != IssueKind::SuspectClose)
            .map(|i| Uncertain {
                from: asset.first_date,
                to: i.date.previous_day().unwrap_or(i.date),
                reason: issue_reason(i),
            })
            .collect(),
    }
}

fn issue_reason(issue: &Issue) -> String {
    match issue.kind {
        IssueKind::UnexplainedJump => {
            let ratio = issue
                .ratio
                .map(|r| format!(" (o preço vezes {})", r.round_dp(4).normalize()))
                .unwrap_or_default();
            let since = issue
                .previous
                .map(|p| format!("de {p} para {}", issue.date))
                .unwrap_or_else(|| format!("em {}", issue.date));
            format!(
                "salto sem explicação {since}{ratio}: desdobramento ou grupamento que a B3 não \
                 lista, ou movimento de verdade; o ajuste antes dele pode estar errado"
            )
        }
        IssueKind::UnadjustedEvent => format!(
            "evento em ações que o Prumo não ajusta em {} ({}): o ajuste antes dele pode estar \
             errado",
            issue.date,
            issue.label.as_deref().unwrap_or("sem rótulo")
        ),
        IssueKind::SuspectClose => format!("fechamento suspeito em {}", issue.date),
        IssueKind::UnconfirmedEvent => format!(
            "evento em ações que só o Yahoo lista e o preço não confirma em {} ({}): fica fora \
             do ajuste, e o ajuste antes dele pode estar errado",
            issue.date,
            issue.label.as_deref().unwrap_or("sem rótulo")
        ),
    }
}

/// Por que a série começa ou termina dentro do período pedido.
fn boundary(asset: &HistoryAsset, from: Date, to: Date) -> Option<String> {
    let first_day = Date::from_calendar_date(FIRST_YEAR, time::Month::January, 31).ok()?;
    let starts = asset.first_date > from && asset.first_date > first_day;
    let ends = (to - asset.last_date).whole_days() > STALE_DAYS;
    let why = "Quando a companhia troca o código e o ISIN (o ITAU4 virou ITUB4 em 2009), o \
               histórico da B3 tem duas séries, sem emenda: a outra parte, se houver, se lê \
               pelo outro código.";
    match (starts, ends) {
        (false, false) => None,
        (true, false) => Some(format!(
            "A série de {} ({}) começa em {}: listagem nova ou troca de código. {why}",
            asset.symbol, asset.isin, asset.first_date
        )),
        (false, true) => Some(format!(
            "A série de {} ({}) termina em {}: saiu da bolsa ou trocou de código. {why}",
            asset.symbol, asset.isin, asset.last_date
        )),
        (true, true) => Some(format!(
            "A série de {} ({}) vai só de {} a {}: listagem nova, saída da bolsa ou troca de \
             código. {why}",
            asset.symbol, asset.isin, asset.first_date, asset.last_date
        )),
    }
}

fn notes(coverage: &B3Coverage) -> Vec<String> {
    let mut notes = vec![
        "adjustment total_return da B3: os proventos brutos (o JCP sem o IR retido), \
         reinvestidos no fechamento do pregão em que saem do preço, como o retorno no período \
         do Prumo. A simulação (simulate) usa o dinheiro líquido: o JCP menos o IR retido."
            .to_owned(),
    ];
    if coverage.splits_from.is_none() {
        notes.push(
            "Sem lista de eventos em ações da B3 para este papel: desdobramentos e grupamentos \
             só pela detecção de saltos."
                .to_owned(),
        );
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::b3_history::{EventSource, PriceEvent, StockSource};
    use crate::fundamentals::download::Validators;
    use rust_decimal_macros::dec;
    use time::macros::{date, datetime};

    fn year(year: i32, status: &str) -> HistoryYear {
        HistoryYear {
            year,
            status: status.to_owned(),
            rows: None,
            sessions: None,
            first_session: None,
            last_session: None,
            complete: true,
            validators: Validators::default(),
            downloaded_bytes: None,
            loaded_at: None,
            attempted_at: datetime!(2026-12-14 12:00 UTC),
            error: None,
        }
    }

    #[test]
    fn the_years_still_loading_are_the_missing_ones() {
        let years = [
            year(2025, "loaded"),
            year(2026, "failed"),
            year(1995, "loaded"),
        ];
        assert_eq!(
            missing_years(&years, date!(2025 - 01 - 02), date!(2026 - 12 - 11)),
            vec![2026]
        );
        assert!(missing_years(&years, date!(1990 - 01 - 02), date!(1995 - 12 - 29)).is_empty());
        assert_eq!(
            missing_years(&[], date!(2024 - 06 - 03), date!(2025 - 06 - 03)),
            vec![2024, 2025]
        );
    }

    fn bar(date: Date, close: Decimal) -> Bar {
        Bar {
            date,
            symbol: "FICT4".to_owned(),
            open: close,
            high: close,
            low: close,
            average: close,
            close,
            raw_close: close,
            factor: Decimal::ONE,
            trades: 10,
            quantity: 100,
            traded_value: close * dec!(100),
            quote_factor: 1,
        }
    }

    fn asset(first: Date, last: Date) -> HistoryAsset {
        HistoryAsset {
            isin: "BRFICTACNPR1".to_owned(),
            issuer: "FICT".to_owned(),
            kind: HistoryKind::Stock,
            symbol: "FICT4".to_owned(),
            short_name: "FICTICIA".to_owned(),
            specification: "PN".to_owned(),
            first_date: first,
            last_date: last,
        }
    }

    fn cash(record_date: Date, label: &str, amount: Decimal) -> PriceEvent {
        PriceEvent {
            record_date,
            label: label.to_owned(),
            kind: PriceEventKind::Cash {
                amount,
                source: EventSource::B3History,
            },
        }
    }

    /// FICT4 a R$ 20 até o desdobramento de 1 para 2 (data com 06/01) e a
    /// R$ 10 depois; JCP de R$ 1 (data com 07/01/2026: 17,5% retido) e
    /// dividendo de R$ 0,50 (data com 08/01). O cru fica cru; o ajustado da
    /// B3 divide o antes por 2; a simulação recebe os eventos no dia
    /// seguinte à data com, o JCP líquido.
    #[test]
    fn the_b3_series_brings_raw_closes_adjusted_series_and_net_payments() {
        let bars = [
            bar(date!(2026 - 01 - 05), dec!(20)),
            bar(date!(2026 - 01 - 06), dec!(20)),
            bar(date!(2026 - 01 - 07), dec!(10)),
            bar(date!(2026 - 01 - 08), dec!(9)),
            bar(date!(2026 - 01 - 09), dec!(8.5)),
        ];
        let known = KnownEvents {
            events: vec![
                PriceEvent {
                    record_date: date!(2026 - 01 - 06),
                    label: "DESDOBRAMENTO".to_owned(),
                    kind: PriceEventKind::Split {
                        multiplier: dec!(2),
                        source: StockSource::B3,
                    },
                },
                cash(date!(2026 - 01 - 07), "JRS CAP PROPRIO", dec!(1)),
                cash(date!(2026 - 01 - 08), "DIVIDENDO", dec!(0.5)),
            ],
            splits_from: Some(date!(1995 - 01 - 01)),
            dividends_from: Some(date!(1998 - 01 - 02)),
            dividends_until: None,
        };
        let a = asset(date!(2001 - 01 - 02), date!(2026 - 01 - 09));
        let data = from_history(
            &a,
            &bars,
            &known,
            YahooInput::default(),
            (date!(2026 - 01 - 05), date!(2026 - 01 - 09)),
        );
        assert_eq!(data.points[0], (date!(2026 - 01 - 05), dec!(20)));
        let adjusted = data.adjusted.as_ref().unwrap();
        assert_eq!(adjusted.splits[0], (date!(2026 - 01 - 05), dec!(10)));
        assert_eq!(adjusted.splits[4], (date!(2026 - 01 - 09), dec!(8.5)));
        assert_eq!(data.splits, vec![(date!(2026 - 01 - 07), dec!(2))]);
        assert_eq!(
            data.payments,
            vec![
                Payment {
                    ex_date: date!(2026 - 01 - 08),
                    pay_date: None,
                    gross: dec!(1),
                    net: dec!(0.825),
                },
                Payment {
                    ex_date: date!(2026 - 01 - 09),
                    pay_date: None,
                    gross: dec!(0.5),
                    net: dec!(0.5),
                },
            ]
        );
        assert_eq!(
            data.listing,
            Some(Listing {
                isin: "BRFICTACNPR1".to_owned(),
                kind: "stock"
            })
        );
        assert_eq!(data.known.dividends_since, Some(date!(1998 - 01 - 02)));
        assert!(data.known.uncertain.is_empty());
        assert!(data.boundary.is_none());
        assert_eq!(data.coverage.unwrap().days, 5);
        assert_eq!(data.notes.len(), 1);
        // O JCP de 2025 perde 15%.
        let old = KnownEvents {
            events: vec![cash(date!(2025 - 06 - 02), "JRS CAP PROPRIO", dec!(1))],
            ..known
        };
        let paid = payments(
            &old,
            HistoryKind::Stock,
            date!(2025 - 01 - 02),
            date!(2025 - 12 - 30),
        );
        assert_eq!(paid[0].net, dec!(0.85));
    }

    /// O desdobramento de 1 para 8 que só o Yahoo lista (data ex 06/03): com
    /// o preço caindo de 80 para 10,50, ele entra no ajuste E na conta de
    /// cotas da simulação, no mesmo pregão; com o preço parado em 80, fica
    /// fora dos dois e a janela fica incerta. A simulação nunca conta cotas
    /// por um evento que o preço não ajusta, nem o contrário.
    #[test]
    fn the_simulation_counts_shares_by_the_same_events_that_adjust_the_price() {
        let known = KnownEvents {
            splits_from: Some(date!(1995 - 01 - 01)),
            ..KnownEvents::default()
        };
        let split = [YahooSplit {
            ex_date: date!(2024 - 03 - 06),
            factor: dec!(8),
        }];
        let yahoo = YahooInput {
            splits: &split,
            checked_on: Some(date!(2024 - 03 - 10)),
        };
        let a = asset(date!(2024 - 03 - 04), date!(2024 - 03 - 07));
        let window = (date!(2024 - 03 - 04), date!(2024 - 03 - 07));
        let confirmed = [
            bar(date!(2024 - 03 - 04), dec!(80)),
            bar(date!(2024 - 03 - 05), dec!(80)),
            bar(date!(2024 - 03 - 06), dec!(10.5)),
            bar(date!(2024 - 03 - 07), dec!(10.5)),
        ];
        let data = from_history(&a, &confirmed, &known, yahoo, window);
        assert_eq!(data.splits, vec![(date!(2024 - 03 - 06), dec!(8))]);
        let adjusted = data.adjusted.as_ref().unwrap();
        assert_eq!(adjusted.splits[0], (date!(2024 - 03 - 04), dec!(10)));
        assert!(data.known.uncertain.is_empty());

        let flat = [
            bar(date!(2024 - 03 - 04), dec!(80)),
            bar(date!(2024 - 03 - 05), dec!(80)),
            bar(date!(2024 - 03 - 06), dec!(80)),
            bar(date!(2024 - 03 - 07), dec!(80)),
        ];
        let data = from_history(&a, &flat, &known, yahoo, window);
        assert!(data.splits.is_empty());
        assert_eq!(data.known.uncertain.len(), 1);
        assert!(
            data.known.uncertain[0].reason.contains("só o Yahoo lista"),
            "{}",
            data.known.uncertain[0].reason
        );
    }

    /// Um salto sem explicação de 10 para 50 (sem evento) deixa incerto
    /// tudo antes dele; a série que começa em 2009 e termina antes do fim
    /// pedido diz por quê.
    #[test]
    fn jumps_become_uncertain_periods_and_the_series_edges_are_explained() {
        let bars = [
            bar(date!(2009 - 05 - 04), dec!(10)),
            bar(date!(2009 - 05 - 05), dec!(10)),
            bar(date!(2009 - 05 - 06), dec!(50)),
            bar(date!(2009 - 05 - 07), dec!(50)),
        ];
        let known = KnownEvents::default();
        let a = asset(date!(2009 - 05 - 04), date!(2009 - 05 - 07));
        let data = from_history(
            &a,
            &bars,
            &known,
            YahooInput::default(),
            (date!(2008 - 01 - 02), date!(2010 - 01 - 04)),
        );
        assert_eq!(data.known.uncertain.len(), 1);
        let period = &data.known.uncertain[0];
        assert_eq!(
            (period.from, period.to),
            (date!(2009 - 05 - 04), date!(2009 - 05 - 05))
        );
        assert!(period
            .reason
            .contains("salto sem explicação de 2009-05-05 para 2009-05-06"));
        let edge = data.boundary.unwrap();
        assert!(edge.contains("vai só de 2009-05-04 a 2009-05-07"), "{edge}");
        assert!(edge.contains("ITUB4"));
        assert!(data.notes.iter().any(|n| n.contains("detecção de saltos")));
        assert!(boundary(&a, date!(2009 - 05 - 04), date!(2009 - 05 - 07)).is_none());
        let late = asset(date!(2009 - 05 - 04), date!(2026 - 12 - 11));
        assert!(
            boundary(&late, date!(2008 - 01 - 02), date!(2026 - 12 - 11))
                .unwrap()
                .contains("começa em")
        );
        let gone = asset(date!(1995 - 01 - 02), date!(2009 - 05 - 07));
        assert!(
            boundary(&gone, date!(2008 - 01 - 02), date!(2010 - 01 - 04))
                .unwrap()
                .contains("termina em")
        );
        let unadjusted = Issue {
            date: date!(2009 - 05 - 06),
            kind: IssueKind::UnadjustedEvent,
            previous: None,
            ratio: None,
            label: Some("CISAO".to_owned()),
        };
        assert!(issue_reason(&unadjusted).contains("(CISAO)"));
        let suspect = Issue {
            kind: IssueKind::SuspectClose,
            label: None,
            ..unadjusted
        };
        assert!(issue_reason(&suspect).contains("suspeito"));
        assert!(not_found("FICT4", &[]).contains("nenhum pregão"));
        assert!(not_found("FICT4", &[2026]).contains("faltam os anos 2026"));
    }
}
