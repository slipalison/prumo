//! O histórico de preços lido pelo assistente (`get_price_history`) e pela
//! simulação (`simulate`): a regra pura, sem banco e sem rede. O método e os
//! limites estão em `docs/mcp.md` ("Histórico e simulação").
//!
//! - **Janela.** Nunca no futuro; no máximo [`MAX_YEARS`] anos de dado diário
//!   por série (o pod tem 192 MiB); o começo pedido pode cair até
//!   [`START_SLACK_DAYS`] dias antes do primeiro dado guardado (fim de semana,
//!   feriado), mais que isso é antes da cobertura.
//! - **Intervalo.** `day` (cada pregão ou divulgação), `week` (o último de
//!   cada semana, de segunda a domingo) e `month` (o último de cada mês):
//!   sempre um dado publicado, nunca média.
//! - **Dia exato.** O dado do dia ou, sem pregão ou divulgação nele, o último
//!   antes, até [`STALE_DAYS`] dias.
//! - **Ajuste.** O fechamento guardado é o real do dia; `splits` o divide
//!   pelos desdobramentos e grupamentos depois dele (a base de cotas de hoje,
//!   [`adjust_for_splits`]); o retorno total sai da mesma conta da simulação
//!   (`domain::simulation`).
//! - **Moeda.** Em reais, cada ponto vezes o câmbio do dia (a PTAX de venda),
//!   ou do último dia antes com câmbio.
//! - **Taxa.** CDI e Selic (% ao dia) e IPCA (% no mês) viram um índice
//!   acumulado com base 1 no primeiro dado: a taxa de um dia (ou mês) rende até
//!   o seguinte, como um depósito feito no primeiro dia ([`rate_index`]).

pub mod stats;

use rust_decimal::Decimal;
use time::{Date, Duration, Month};

pub use super::compare::adjust_for_splits;
use super::retro::Series;
use super::treasury::{Bond, BondKind};

/// Quantos anos de dado diário, no máximo, cabem numa série pedida.
pub const MAX_YEARS: i32 = 35;

/// Quantos dias antes do primeiro dado guardado o começo pedido ainda vale
/// (o pedido "desde 1º de janeiro" num ano que abriu no dia 3).
pub const START_SLACK_DAYS: i64 = 7;

/// Até quantos dias depois do último dado o dia exato pedido ainda vale o
/// anterior (feriados longos, a defasagem do Tesouro); depois disso o ativo
/// não tem dado naquele dia.
pub const STALE_DAYS: i64 = 10;

/// De quanto em quanto a série sai.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interval {
    Day,
    Week,
    Month,
}

impl Interval {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "day" => Some(Interval::Day),
            "week" => Some(Interval::Week),
            "month" => Some(Interval::Month),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Interval::Day => "day",
            Interval::Week => "week",
            Interval::Month => "month",
        }
    }

    /// O que cada ponto é, para a resposta dizer.
    pub fn rule(self) -> &'static str {
        match self {
            Interval::Day => "cada pregão ou divulgação, como publicado",
            Interval::Week => {
                "o último pregão (ou divulgação) de cada semana, de segunda a domingo; nunca média"
            }
            Interval::Month => "o último pregão (ou divulgação) de cada mês; nunca média",
        }
    }

    /// O período de uma data: o próprio dia, a semana ISO ou o mês.
    fn bucket(self, date: Date) -> i64 {
        match self {
            Interval::Day => i64::from(date.to_julian_day()),
            Interval::Week => {
                let (year, week, _) = date.to_iso_week_date();
                i64::from(year) * 100 + i64::from(week)
            }
            Interval::Month => i64::from(date.year()) * 100 + i64::from(u8::from(date.month())),
        }
    }
}

/// O último item de cada período, em ordem. `items` em ordem de data.
pub fn last_per_period<T>(
    items: Vec<T>,
    interval: Interval,
    date_of: impl Fn(&T) -> Date,
) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    let mut last_bucket: Option<i64> = None;
    for item in items {
        let bucket = interval.bucket(date_of(&item));
        if last_bucket == Some(bucket) {
            out.pop();
        }
        last_bucket = Some(bucket);
        out.push(item);
    }
    out
}

/// O item da data, ou o último antes dela. `items` em ordem de data.
pub fn on_or_before<T>(items: &[T], date: Date, date_of: impl Fn(&T) -> Date) -> Option<&T> {
    let after = items.partition_point(|item| date_of(item) <= date);
    after.checked_sub(1).and_then(|i| items.get(i))
}

/// O primeiro item na data ou depois dela. `items` em ordem de data.
pub fn on_or_after<T>(items: &[T], date: Date, date_of: impl Fn(&T) -> Date) -> Option<&T> {
    let at = items.partition_point(|item| date_of(item) < date);
    items.get(at)
}

// ------------------------------------------------------------------ ajuste --

/// O ajuste pedido para um preço.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adjustment {
    /// O fechamento real do dia, como foi negociado.
    None,
    /// Dividido pelos desdobramentos e grupamentos depois dele: a base de
    /// cotas de hoje.
    Splits,
    /// Com os proventos líquidos reinvestidos (e os desdobramentos).
    TotalReturn,
}

impl Adjustment {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Adjustment::None),
            "splits" => Some(Adjustment::Splits),
            "total_return" => Some(Adjustment::TotalReturn),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Adjustment::None => "none",
            Adjustment::Splits => "splits",
            Adjustment::TotalReturn => "total_return",
        }
    }
}

/// Um período em que o ajuste pode estar errado, e o porquê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uncertain {
    pub from: Date,
    pub to: Date,
    pub reason: String,
}

/// O que se sabe dos eventos de um ativo: desde quando os desdobramentos e
/// os proventos foram conferidos na fonte (`None`: nunca) e os períodos que a
/// própria fonte marca como de ajuste incerto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    pub splits_since: Option<Date>,
    pub dividends_since: Option<Date>,
    /// Até quando os proventos são conhecidos, quando a lista para antes do
    /// último dado.
    pub dividends_until: Option<Date>,
    pub uncertain: Vec<Uncertain>,
}

/// Onde o ajuste é confiável dentro do guardado (`first` a `last`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reliability {
    /// O primeiro dia confiável; `None`: em nenhum.
    pub reliable_from: Option<Date>,
    pub uncertain: Vec<Uncertain>,
}

/// O ajuste `adjustment` é confiável desde quando os eventos que ele usa
/// foram conferidos e depois do último período incerto da fonte; antes
/// disso, cada lacuna vira um período incerto com o motivo. O preço real
/// (`none`) vale sempre.
pub fn reliability(adjustment: Adjustment, first: Date, last: Date, known: &Known) -> Reliability {
    let mut uncertain: Vec<Uncertain> = Vec::new();
    let mut reliable = Some(first);
    let mut need = |since: Option<Date>, what: &str| match since {
        Some(since) if since <= first => {}
        Some(since) => {
            uncertain.push(Uncertain {
                from: first,
                to: since.previous_day().unwrap_or(since).min(last),
                reason: format!("{what} conferidos na fonte só desde {since}"),
            });
            reliable = reliable.map(|r| r.max(since));
        }
        None => {
            uncertain.push(Uncertain {
                from: first,
                to: last,
                reason: format!("{what} nunca conferidos na fonte"),
            });
            reliable = None;
        }
    };
    match adjustment {
        Adjustment::None => {
            return Reliability {
                reliable_from: Some(first),
                uncertain,
            }
        }
        Adjustment::Splits => need(known.splits_since, "desdobramentos e grupamentos"),
        Adjustment::TotalReturn => {
            need(known.splits_since, "desdobramentos e grupamentos");
            need(known.dividends_since, "proventos");
            if let Some(until) = known.dividends_until.filter(|u| *u < last) {
                uncertain.push(Uncertain {
                    from: until.next_day().unwrap_or(until).max(first),
                    to: last,
                    reason: format!("proventos conhecidos só até {until}"),
                });
                reliable = None;
            }
        }
    }
    for period in known
        .uncertain
        .iter()
        .filter(|u| u.to >= first && u.from <= last)
    {
        reliable = reliable.map(|r| r.max(period.to.next_day().unwrap_or(period.to)));
        uncertain.push(Uncertain {
            from: period.from.max(first),
            to: period.to.min(last),
            reason: period.reason.clone(),
        });
    }
    Reliability {
        reliable_from: reliable.filter(|r| *r <= last),
        uncertain,
    }
}

/// Os buracos de mais de `days` dias corridos entre dois dados seguidos: o
/// dia seguinte ao último dado e o dia antes do próximo.
pub fn gaps(dates: &[Date], days: i64) -> Vec<(Date, Date)> {
    dates
        .windows(2)
        .filter(|w| (w[1] - w[0]).whole_days() > days)
        .filter_map(|w| Some((w[0].next_day()?, w[1].previous_day()?)))
        .collect()
}

// ------------------------------------------------------------------ janela --

/// Por que uma janela pedida não serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowError {
    /// O fim (ou o dia) está no futuro.
    Future { today: Date },
    /// O começo depois do fim.
    Reversed,
    /// Mais de [`MAX_YEARS`] anos.
    TooLong,
}

impl WindowError {
    pub fn message(self) -> String {
        match self {
            WindowError::Future { today } => {
                format!("A data pedida está no futuro: o último dia possível é hoje, {today}.")
            }
            WindowError::Reversed => "O começo (from) vem depois do fim (to).".to_owned(),
            WindowError::TooLong => format!(
                "O período passa de {MAX_YEARS} anos de dado diário, o máximo por série. Peça um \
                 período menor (vários pedidos, se precisar)."
            ),
        }
    }
}

/// `from` mais `years` anos (29 de fevereiro vira 28).
pub fn add_years(from: Date, years: i32) -> Date {
    let year = from.year() + years;
    let last = time::util::days_in_month(from.month(), year);
    Date::from_calendar_date(year, from.month(), from.day().min(last)).unwrap_or(from)
}

/// Confere a janela `[from, to]` contra hoje e o limite de anos.
pub fn check_window(from: Date, to: Date, today: Date) -> Result<(), WindowError> {
    if to > today || from > today {
        return Err(WindowError::Future { today });
    }
    if from > to {
        return Err(WindowError::Reversed);
    }
    if to > add_years(from, MAX_YEARS) {
        return Err(WindowError::TooLong);
    }
    Ok(())
}

/// O começo pedido cabe na cobertura: no máximo [`START_SLACK_DAYS`] antes do
/// primeiro dado guardado.
pub fn starts_within(from: Date, first: Date) -> bool {
    from >= first - Duration::days(START_SLACK_DAYS)
}

/// O primeiro dia do mês de `date`.
pub fn month_start(date: Date) -> Date {
    date.replace_day(1).unwrap_or(date)
}

/// O último dia do mês de `date`.
pub fn month_end(date: Date) -> Date {
    let last = time::util::days_in_month(date.month(), date.year());
    date.replace_day(last).unwrap_or(date)
}

/// A data `months` meses antes (o dia limitado ao fim do mês).
pub fn months_before(date: Date, months: u32) -> Date {
    super::performance::months_before(date, months)
}

// ------------------------------------------------------------------- moeda --

/// O câmbio que vale numa data: o do dia ou o do último dia antes com câmbio.
pub fn rate_at(fx: &[(Date, Decimal)], date: Date) -> Option<Decimal> {
    on_or_before(fx, date, |(d, _)| *d).map(|(_, rate)| *rate)
}

/// Cada ponto em reais: vezes o câmbio da data (ou do último dia antes com
/// câmbio). Sem câmbio antes de um ponto, a data dele vem no erro.
pub fn to_reais(points: &[(Date, Decimal)], fx: &[(Date, Decimal)]) -> Result<Series, Date> {
    points
        .iter()
        .map(|(date, value)| {
            rate_at(fx, *date)
                .map(|rate| (*date, (value * rate).round_dp(8)))
                .ok_or(*date)
        })
        .collect()
}

// ------------------------------------------------------------------- taxas --

/// O índice acumulado de uma taxa (em % no período de cada data): base 1 na
/// primeira data; em cada data seguinte, o produto de `1 + taxa` das datas
/// anteriores (a taxa de um dia rende até o dia seguinte com taxa). É o valor
/// de 1 depositado no primeiro dia, como a simulação o conta.
pub fn rate_index(rates: &[(Date, Decimal)]) -> Series {
    let mut out: Series = Vec::with_capacity(rates.len());
    let mut level = Decimal::ONE;
    for (date, rate) in rates {
        out.push((*date, level.round_dp(12)));
        level *= Decimal::ONE + rate / Decimal::ONE_HUNDRED;
    }
    out
}

/// A taxa acumulada de todas as taxas, em fração: o produto de `1 + taxa`
/// menos 1 (a "taxa do período", com a do último dia).
pub fn accumulated(rates: &[(Date, Decimal)]) -> Decimal {
    rates.iter().fold(Decimal::ONE, |acc, (_, rate)| {
        acc * (Decimal::ONE + rate / Decimal::ONE_HUNDRED)
    }) - Decimal::ONE
}

/// Uma taxa diária (% ao dia) em % ao ano de 252 dias úteis.
pub fn daily_to_yearly(rate_percent: Decimal) -> Option<f64> {
    let daily = to_f64(rate_percent)? / 100.0;
    Some(((1.0 + daily).powf(252.0) - 1.0) * 100.0)
}

/// Um decimal como `f64` (as contas de potência e raiz).
pub fn to_f64(value: Decimal) -> Option<f64> {
    rust_decimal::prelude::ToPrimitive::to_f64(&value)
}

// ----------------------------------------------------------------- Tesouro --

/// Se o título paga alguma coisa antes do vencimento (cupom semestral ou
/// parcela mensal): o preço dele cai em cada pagamento, e o histórico do
/// Tesouro Transparente não traz o que foi pago.
pub fn pays_before_maturity(kind: BondKind) -> bool {
    match kind {
        BondKind::PrefixedWithCoupons
        | BondKind::IpcaPlusWithCoupons
        | BondKind::IgpmPlusWithCoupons
        | BondKind::RendaPlus
        | BondKind::EducaPlus => true,
        BondKind::Selic | BondKind::Prefixed | BondKind::IpcaPlus => false,
    }
}

/// O primeiro pagamento do título (cupom ou parcela) depois de `from` e até
/// `to`, se houver: o cupom semestral cai no dia e no mês do vencimento e seis
/// meses antes (o Prefixado com Juros em 1º de janeiro e julho, o IPCA+ com
/// Juros em 15 de maio e novembro ou de fevereiro e agosto); o Renda+ paga 240
/// parcelas mensais no dia 15 a partir de janeiro, 19 anos antes do
/// vencimento, e o Educa+ 60, a partir de janeiro, 4 anos antes.
pub fn treasury_payment_in(bond: &Bond, from: Date, to: Date) -> Option<Date> {
    let end = to.min(bond.maturity);
    let mut month = month_start(from);
    while month <= end {
        if let Some(day) = payment_in_month(bond, month).filter(|d| *d > from && *d <= end) {
            return Some(day);
        }
        month = month_end(month).next_day()?;
    }
    None
}

/// O pagamento do título no mês que começa em `month`, se houver.
fn payment_in_month(bond: &Bond, month: Date) -> Option<Date> {
    let maturity = bond.maturity;
    match bond.kind {
        BondKind::PrefixedWithCoupons
        | BondKind::IpcaPlusWithCoupons
        | BondKind::IgpmPlusWithCoupons => {
            let wanted = u8::from(maturity.month());
            let this = u8::from(month.month());
            (this == wanted || (this + 6 - 1) % 12 + 1 == wanted)
                .then(|| month.replace_day(maturity.day()).ok())
                .flatten()
        }
        BondKind::RendaPlus => monthly_payment(month, maturity, 19),
        BondKind::EducaPlus => monthly_payment(month, maturity, 4),
        BondKind::Selic | BondKind::Prefixed | BondKind::IpcaPlus => None,
    }
}

/// A parcela do dia 15 do mês, se o mês está entre janeiro de
/// `maturity.year() - years_before` e o vencimento.
fn monthly_payment(month: Date, maturity: Date, years_before: i32) -> Option<Date> {
    let start =
        Date::from_calendar_date(maturity.year() - years_before, Month::January, 15).ok()?;
    let day = month.replace_day(15).ok()?;
    (day >= start && day <= maturity).then_some(day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    #[test]
    fn intervals_parse_and_say_what_each_point_is() {
        for interval in [Interval::Day, Interval::Week, Interval::Month] {
            assert_eq!(Interval::parse(interval.as_str()), Some(interval));
            assert!(!interval.rule().is_empty());
        }
        assert_eq!(Interval::parse(" WEEK "), Some(Interval::Week));
        assert_eq!(Interval::parse("year"), None);
        assert!(Interval::Week.rule().contains("segunda a domingo"));
    }

    /// Sexta 2026-01-02, segunda 05 a sexta 09 (sem o feriado de quarta 07),
    /// segunda 12; e o último de janeiro, 30, e o de fevereiro, 27.
    #[test]
    fn week_and_month_keep_the_last_session_of_each_period() {
        let days = [
            date!(2026 - 01 - 02),
            date!(2026 - 01 - 05),
            date!(2026 - 01 - 06),
            date!(2026 - 01 - 08),
            date!(2026 - 01 - 09),
            date!(2026 - 01 - 12),
            date!(2026 - 01 - 30),
            date!(2026 - 02 - 02),
            date!(2026 - 02 - 27),
        ];
        let points: Vec<(Date, Decimal)> = days
            .iter()
            .enumerate()
            .map(|(i, d)| (*d, Decimal::from(i)))
            .collect();
        let weekly = last_per_period(points.clone(), Interval::Week, |(d, _)| *d);
        let weeks: Vec<Date> = weekly.iter().map(|(d, _)| *d).collect();
        assert_eq!(
            weeks,
            [
                date!(2026 - 01 - 02),
                date!(2026 - 01 - 09),
                date!(2026 - 01 - 12),
                date!(2026 - 01 - 30),
                date!(2026 - 02 - 02),
                date!(2026 - 02 - 27),
            ]
        );
        let monthly = last_per_period(points.clone(), Interval::Month, |(d, _)| *d);
        assert_eq!(
            monthly,
            [
                (date!(2026 - 01 - 30), dec!(6)),
                (date!(2026 - 02 - 27), dec!(8))
            ]
        );
        assert_eq!(
            last_per_period(points.clone(), Interval::Day, |(d, _)| *d),
            points
        );
        // A semana ISO que atravessa o ano (29/12/2025 a 04/01/2026) é uma só.
        let across = vec![
            (date!(2025 - 12 - 30), dec!(1)),
            (date!(2026 - 01 - 02), dec!(2)),
        ];
        assert_eq!(
            last_per_period(across, Interval::Week, |(d, _)| *d),
            [(date!(2026 - 01 - 02), dec!(2))]
        );
    }

    /// Sábado 2026-01-03 vale a sexta 02; antes do primeiro dado, nada.
    #[test]
    fn an_exact_day_without_session_takes_the_one_before() {
        let points = [
            (date!(2026 - 01 - 02), dec!(10)),
            (date!(2026 - 01 - 05), dec!(11)),
        ];
        let at = |d: Date| on_or_before(&points, d, |(day, _)| *day).copied();
        assert_eq!(at(date!(2026 - 01 - 03)), Some(points[0]));
        assert_eq!(at(date!(2026 - 01 - 05)), Some(points[1]));
        assert_eq!(at(date!(2026 - 01 - 01)), None);
        let next = |d: Date| on_or_after(&points, d, |(day, _)| *day).copied();
        assert_eq!(next(date!(2026 - 01 - 03)), Some(points[1]));
        assert_eq!(next(date!(2026 - 01 - 06)), None);
    }

    #[test]
    fn adjustments_parse() {
        for a in [
            Adjustment::None,
            Adjustment::Splits,
            Adjustment::TotalReturn,
        ] {
            assert_eq!(Adjustment::parse(a.as_str()), Some(a));
        }
        assert_eq!(Adjustment::parse("dividends"), None);
    }

    /// Guardado de 2000 a 2026; desdobramentos conferidos desde 2000 (antes
    /// do primeiro dado), proventos só desde 2016: o retorno total é confiável
    /// desde 2016, e 2000 a 2015 fica incerto, com o motivo. A fonte que marca
    /// 1995–1999 como incerto empurra o confiável para 2000.
    #[test]
    fn the_adjustment_is_reliable_once_its_events_are_known() {
        let first = date!(2000 - 01 - 03);
        let last = date!(2026 - 12 - 11);
        let known = Known {
            splits_since: Some(date!(1990 - 01 - 01)),
            dividends_since: Some(date!(2016 - 12 - 14)),
            dividends_until: None,
            uncertain: Vec::new(),
        };
        let none = reliability(Adjustment::None, first, last, &known);
        assert_eq!(none.reliable_from, Some(first));
        assert!(none.uncertain.is_empty());
        let splits = reliability(Adjustment::Splits, first, last, &known);
        assert_eq!(splits.reliable_from, Some(first));
        let total = reliability(Adjustment::TotalReturn, first, last, &known);
        assert_eq!(total.reliable_from, Some(date!(2016 - 12 - 14)));
        assert_eq!(
            total.uncertain,
            vec![Uncertain {
                from: first,
                to: date!(2016 - 12 - 13),
                reason: "proventos conferidos na fonte só desde 2016-12-14".to_owned(),
            }]
        );
        let until = Known {
            dividends_until: Some(date!(2026 - 06 - 30)),
            ..known.clone()
        };
        let total = reliability(Adjustment::TotalReturn, first, last, &until);
        assert_eq!(total.reliable_from, None);
        assert_eq!(
            total.uncertain.last().unwrap(),
            &Uncertain {
                from: date!(2026 - 07 - 01),
                to: last,
                reason: "proventos conhecidos só até 2026-06-30".to_owned(),
            }
        );
        let never = Known {
            dividends_since: None,
            ..known.clone()
        };
        let total = reliability(Adjustment::TotalReturn, first, last, &never);
        assert_eq!(total.reliable_from, None);
        assert_eq!(total.uncertain[0].to, last);
        assert!(total.uncertain[0].reason.contains("nunca"));
        let marked = Known {
            uncertain: vec![Uncertain {
                from: date!(1995 - 01 - 02),
                to: date!(1999 - 12 - 30),
                reason: "ajuste incerto na fonte".to_owned(),
            }],
            ..known
        };
        let early = reliability(Adjustment::Splits, date!(1995 - 01 - 02), last, &marked);
        assert_eq!(early.reliable_from, Some(date!(1999 - 12 - 31)));
        assert_eq!(early.uncertain.len(), 1);
        // Fora do guardado, o período da fonte não conta.
        let later = reliability(Adjustment::Splits, date!(2001 - 01 - 02), last, &marked);
        assert!(later.uncertain.is_empty());
    }

    #[test]
    fn long_holes_between_data_are_gaps() {
        let dates = [
            date!(2026 - 01 - 02),
            date!(2026 - 01 - 05),
            date!(2026 - 02 - 02),
        ];
        assert_eq!(
            gaps(&dates, STALE_DAYS),
            vec![(date!(2026 - 01 - 06), date!(2026 - 02 - 01))]
        );
        assert!(gaps(&dates[..2], STALE_DAYS).is_empty());
    }

    #[test]
    fn a_window_is_never_future_reversed_or_longer_than_35_years() {
        let today = date!(2026 - 12 - 14);
        assert_eq!(check_window(date!(2026 - 01 - 01), today, today), Ok(()));
        assert_eq!(
            check_window(date!(2026 - 01 - 01), date!(2026 - 12 - 15), today),
            Err(WindowError::Future { today })
        );
        assert_eq!(
            check_window(date!(2026 - 02 - 01), date!(2026 - 01 - 01), today),
            Err(WindowError::Reversed)
        );
        assert_eq!(
            check_window(date!(1991 - 12 - 14), today, today),
            Ok(()),
            "35 anos exatos cabem"
        );
        assert_eq!(
            check_window(date!(1991 - 12 - 13), today, today),
            Err(WindowError::TooLong)
        );
        for error in [
            WindowError::Future { today },
            WindowError::Reversed,
            WindowError::TooLong,
        ] {
            assert!(error.message().ends_with('.'));
        }
        assert!(WindowError::Future { today }
            .message()
            .contains("2026-12-14"));
        assert_eq!(add_years(date!(2024 - 02 - 29), 1), date!(2025 - 02 - 28));
    }

    #[test]
    fn the_start_may_fall_a_week_before_the_first_data() {
        let first = date!(2000 - 01 - 03);
        assert!(starts_within(date!(2000 - 01 - 01), first));
        assert!(starts_within(date!(1999 - 12 - 27), first));
        assert!(!starts_within(date!(1999 - 12 - 26), first));
        assert_eq!(month_start(date!(2026 - 02 - 17)), date!(2026 - 02 - 01));
        assert_eq!(month_end(date!(2024 - 02 - 10)), date!(2024 - 02 - 29));
        assert_eq!(
            months_before(date!(2026 - 03 - 31), 1),
            date!(2026 - 02 - 28)
        );
    }

    /// Sábado sem PTAX usa a de sexta; antes da primeira PTAX, erro com a data.
    #[test]
    fn prices_in_reais_use_the_ptax_of_the_day_or_the_day_before() {
        let fx = [
            (date!(2026 - 01 - 02), dec!(5.50)),
            (date!(2026 - 01 - 05), dec!(5.40)),
        ];
        let points = [
            (date!(2026 - 01 - 02), dec!(100)),
            (date!(2026 - 01 - 03), dec!(101)),
            (date!(2026 - 01 - 05), dec!(102)),
        ];
        assert_eq!(
            to_reais(&points, &fx),
            Ok(vec![
                (date!(2026 - 01 - 02), dec!(550.00)),
                (date!(2026 - 01 - 03), dec!(555.50)),
                (date!(2026 - 01 - 05), dec!(550.80)),
            ])
        );
        assert_eq!(
            to_reais(&[(date!(2026 - 01 - 01), dec!(1))], &fx),
            Err(date!(2026 - 01 - 01))
        );
    }

    /// 1% e 2% ao dia: o índice vale 1, 1,01 e 1,0302 (a taxa de cada dia
    /// rende até o seguinte); a taxa do período, com a do último dia,
    /// 1,01 × 1,02 × 1,005 − 1 = 3,5351%.
    #[test]
    fn a_rate_becomes_an_index_with_base_one() {
        let rates = [
            (date!(2026 - 01 - 02), dec!(1)),
            (date!(2026 - 01 - 05), dec!(2)),
            (date!(2026 - 01 - 06), dec!(0.5)),
        ];
        assert_eq!(
            rate_index(&rates),
            vec![
                (date!(2026 - 01 - 02), dec!(1)),
                (date!(2026 - 01 - 05), dec!(1.01)),
                (date!(2026 - 01 - 06), dec!(1.0302)),
            ]
        );
        assert_eq!(accumulated(&rates), dec!(0.035351));
        assert_eq!(accumulated(&[]), Decimal::ZERO);
        // 0,05% ao dia: 1,0005^252 − 1 = 13,4246%.
        let yearly = daily_to_yearly(dec!(0.05)).unwrap();
        assert!((yearly - 13.4246).abs() < 0.0001, "{yearly}");
    }

    #[test]
    fn coupon_titles_pay_on_their_dates() {
        let ntnf = Bond::new(BondKind::PrefixedWithCoupons, date!(2031 - 01 - 01));
        assert_eq!(
            treasury_payment_in(&ntnf, date!(2026 - 01 - 01), date!(2026 - 12 - 31)),
            Some(date!(2026 - 07 - 01)),
            "1º de janeiro é o próprio começo: conta o seguinte"
        );
        assert_eq!(
            treasury_payment_in(&ntnf, date!(2026 - 01 - 02), date!(2026 - 06 - 30)),
            None
        );
        let ntnb = Bond::new(BondKind::IpcaPlusWithCoupons, date!(2035 - 05 - 15));
        assert_eq!(
            treasury_payment_in(&ntnb, date!(2026 - 01 - 01), date!(2026 - 12 - 31)),
            Some(date!(2026 - 05 - 15))
        );
        let august = Bond::new(BondKind::IpcaPlusWithCoupons, date!(2050 - 08 - 15));
        assert_eq!(
            treasury_payment_in(&august, date!(2026 - 01 - 01), date!(2026 - 12 - 31)),
            Some(date!(2026 - 02 - 15))
        );
        // Depois do vencimento não há cupom.
        let old = Bond::new(BondKind::PrefixedWithCoupons, date!(2008 - 01 - 01));
        assert_eq!(
            treasury_payment_in(&old, date!(2008 - 01 - 02), date!(2010 - 01 - 01)),
            None
        );
        for plain in [BondKind::Selic, BondKind::Prefixed, BondKind::IpcaPlus] {
            let bond = Bond::new(plain, date!(2030 - 01 - 01));
            assert!(!pays_before_maturity(plain));
            assert_eq!(
                treasury_payment_in(&bond, date!(2020 - 01 - 01), date!(2030 - 12 - 31)),
                None
            );
        }
    }

    /// O Renda+ que vence em 15/12/2049 paga desde 15/01/2030; o Educa+ que
    /// vence em 15/12/2030, desde 15/01/2026.
    #[test]
    fn renda_and_educa_pay_monthly_only_in_the_payout_years() {
        let renda = Bond::new(BondKind::RendaPlus, date!(2049 - 12 - 15));
        assert!(pays_before_maturity(BondKind::RendaPlus));
        assert_eq!(
            treasury_payment_in(&renda, date!(2023 - 01 - 01), date!(2029 - 12 - 31)),
            None
        );
        assert_eq!(
            treasury_payment_in(&renda, date!(2023 - 01 - 01), date!(2030 - 02 - 01)),
            Some(date!(2030 - 01 - 15))
        );
        let educa = Bond::new(BondKind::EducaPlus, date!(2030 - 12 - 15));
        assert_eq!(
            treasury_payment_in(&educa, date!(2024 - 01 - 01), date!(2025 - 12 - 31)),
            None
        );
        assert_eq!(
            treasury_payment_in(&educa, date!(2025 - 06 - 01), date!(2026 - 12 - 14)),
            Some(date!(2026 - 01 - 15))
        );
    }
}
