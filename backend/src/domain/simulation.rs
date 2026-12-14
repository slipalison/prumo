//! A simulação de aportes no passado ("quanto teria rendido"): a regra pura,
//! sem banco e sem rede. O Prumo informa, não recomenda: é a conta do que
//! teria acontecido com aquele preço, não previsão. Método e premissas em
//! `docs/mcp.md` ("Histórico e simulação").
//!
//! - **Datas.** O aporte inicial no começo e o mensal no dia `day_of_month` de
//!   cada mês dentro do período (dia que o mês não tem vira o último);
//!   [`schedule`]. Dia sem pregão: o pregão seguinte, dentro do período.
//! - **Preço.** Compra e avaliação pelo fechamento real do dia (sem ajuste:
//!   o desdobramento muda a quantidade, como na vida); no Tesouro Direto,
//!   compra pelo PU de compra e avalia pelo PU de venda (o resgate).
//!   Ativo em dólar: compra e valor pela PTAX de venda do dia.
//! - **Unidade.** Inteira (ação, cota), centésimo (título do Tesouro) ou
//!   fração de 8 casas ([`Step`]). O que não cabe numa unidade fica em caixa
//!   e entra na compra seguinte (o próximo aporte ou provento reinvestido).
//! - **Provento.** Quem tinha a cota no pregão antes da data ex recebe (o
//!   líquido do IR retido na fonte, a regra da Renda); o dinheiro entra na data
//!   de pagamento quando a fonte a dá, senão na data ex, e até lá conta no
//!   valor como a receber. Reinvestido (padrão), compra no fechamento do dia
//!   em que entra; sem reinvestir, fica em caixa.
//! - **Resultado.** Investido, valor final, ganho, retorno simples, a TIR
//!   pelo dinheiro ([`xirr`]), o retorno pelo tempo (a cota: cada dia
//!   descontado o aporte do dia) anualizado, a maior queda da cota, os
//!   proventos, o caixa, as compras e o ano a ano.

pub mod fixed_income;
pub mod xirr;

use rust_decimal::Decimal;
use time::{Date, Month};

use super::price_history::stats::{annualized, max_drawdown, Drawdown};
use super::price_history::{on_or_after, rate_at};
use super::retro::Series;

/// A menor fração comprada fora das unidades inteiras e de centésimos.
pub const FRACTION_PLACES: u32 = 8;

/// Até que pedaço uma compra vai.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Unidade inteira (ação, cota, ETF).
    Whole,
    /// Centésimo de título (o Tesouro Direto vende a partir de 0,01).
    Hundredth,
    /// Fração com [`FRACTION_PLACES`] casas.
    Fractional,
}

impl Step {
    fn places(self) -> u32 {
        match self {
            Step::Whole => 0,
            Step::Hundredth => 2,
            Step::Fractional => FRACTION_PLACES,
        }
    }

    /// Quantas unidades `cash` compra a `price`, para baixo.
    fn units(self, cash: Decimal, price: Decimal) -> Decimal {
        if price <= Decimal::ZERO || cash <= Decimal::ZERO {
            return Decimal::ZERO;
        }
        (cash / price).trunc_with_scale(self.places())
    }
}

/// Um provento por unidade (na base de unidades da data ex), na moeda do
/// ativo: o bruto e o líquido do IR retido na fonte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Payment {
    pub ex_date: Date,
    /// `None` quando a fonte não diz: entra na data ex.
    pub pay_date: Option<Date>,
    pub gross: Decimal,
    pub net: Decimal,
}

impl Payment {
    fn arrives(&self) -> Date {
        self.pay_date.unwrap_or(self.ex_date).max(self.ex_date)
    }
}

/// O ativo da simulação, na moeda dele.
#[derive(Debug, Clone, Copy)]
pub struct Holding<'a> {
    /// O preço que avalia a posição em cada pregão (o fechamento real; no
    /// Tesouro, o PU de venda). Em ordem de data: os pregões.
    pub prices: &'a [(Date, Decimal)],
    /// O preço de compra quando é outro (o PU de compra do Tesouro; `None`
    /// no dia: fora de venda). Sem a lista, compra pelo de `prices`.
    pub buy_prices: Option<&'a [(Date, Option<Decimal>)]>,
    /// Desdobramentos e grupamentos: data do evento e cotas novas por cota.
    pub splits: &'a [(Date, Decimal)],
    pub payments: &'a [Payment],
    /// Reais por unidade da moeda do ativo (a PTAX de venda); `None`: em reais.
    pub fx: Option<&'a [(Date, Decimal)]>,
    pub step: Step,
}

/// O plano de aportes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub from: Date,
    pub to: Date,
    /// Reais no começo.
    pub initial: Decimal,
    /// Reais por mês.
    pub monthly: Decimal,
    /// De 1 a 31; o mês sem esse dia usa o último.
    pub day_of_month: u8,
    pub reinvest: bool,
}

/// As datas e os valores dos aportes (no calendário, antes de ir ao pregão):
/// o inicial em `from` e o mensal em cada `day_of_month` de `from` a `to`. Dois
/// no mesmo dia somam.
pub fn schedule(plan: &Plan) -> Vec<(Date, Decimal)> {
    let mut out: Vec<(Date, Decimal)> = Vec::new();
    if plan.initial > Decimal::ZERO {
        out.push((plan.from, plan.initial));
    }
    if plan.monthly > Decimal::ZERO {
        let mut month = super::price_history::month_start(plan.from);
        while month <= plan.to {
            let last = time::util::days_in_month(month.month(), month.year());
            let day = month
                .replace_day(plan.day_of_month.clamp(1, last))
                .unwrap_or(month);
            if day >= plan.from && day <= plan.to {
                add(&mut out, day, plan.monthly);
            }
            month = next_month(month);
        }
    }
    out
}

fn add(list: &mut Vec<(Date, Decimal)>, date: Date, amount: Decimal) {
    match list.iter_mut().find(|(d, _)| *d == date) {
        Some((_, total)) => *total += amount,
        None => list.push((date, amount)),
    }
}

fn next_month(month: Date) -> Date {
    let (year, next) = match month.month() {
        Month::December => (month.year() + 1, Month::January),
        other => (month.year(), other.next()),
    };
    Date::from_calendar_date(year, next, 1).unwrap_or(Date::MAX)
}

/// Um ano do resultado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Year {
    pub year: i32,
    /// O valor no último pregão do ano (ou do período).
    pub end_value: Decimal,
    pub invested: Decimal,
    pub dividends: Decimal,
    /// O retorno da cota no ano, em fração.
    pub return_fraction: Decimal,
}

/// O resultado, em reais.
#[derive(Debug, Clone, PartialEq)]
pub struct Simulated {
    pub first_date: Date,
    pub last_date: Date,
    pub invested: Decimal,
    pub final_value: Decimal,
    /// As unidades no fim.
    pub units: Decimal,
    /// O caixa no fim: a sobra das compras e os proventos não reinvestidos.
    pub cash: Decimal,
    /// Proventos que entraram (líquidos).
    pub dividends: Decimal,
    /// Proventos com data ex no período e pagamento depois do fim: contam no
    /// valor final como a receber.
    pub receivable: Decimal,
    /// Pregões em que houve compra.
    pub purchases: u32,
    /// Cada aporte, no pregão em que entrou.
    pub contributions: Vec<(Date, Decimal)>,
    /// O valor em cada pregão.
    pub values: Series,
    /// A cota (o retorno pelo tempo), base 1 antes do primeiro aporte.
    pub quota: Series,
    pub years: Vec<Year>,
    /// Aportes marcados sem pregão até o fim do período (não entraram).
    pub skipped: Vec<Date>,
    /// Dias em que a compra não aconteceu porque o ativo estava fora de venda
    /// (Tesouro): o dinheiro ficou em caixa.
    pub not_for_sale: Vec<Date>,
}

impl Simulated {
    /// O ganho em reais.
    pub fn gain(&self) -> Decimal {
        self.final_value - self.invested
    }

    /// O retorno sobre o investido, em fração.
    pub fn total_return(&self) -> Option<Decimal> {
        (self.invested > Decimal::ZERO)
            .then(|| (self.final_value / self.invested - Decimal::ONE).round_dp(8))
    }

    /// O retorno da cota no período, em fração.
    pub fn time_weighted(&self) -> Option<Decimal> {
        self.quota
            .last()
            .map(|(_, q)| (*q - Decimal::ONE).round_dp(8))
    }

    /// O retorno da cota ao ano (só com um ano ou mais).
    pub fn time_weighted_annualized(&self) -> Option<f64> {
        let (_, last) = self.quota.last()?;
        annualized(
            Decimal::ONE,
            *last,
            (self.last_date - self.first_date).whole_days(),
        )
    }

    /// A maior queda da cota.
    pub fn max_drawdown(&self) -> Option<Drawdown> {
        max_drawdown(&self.quota)
    }

    /// A TIR pelo dinheiro, ao ano: os aportes saem, o valor final entra.
    pub fn xirr(&self) -> Option<f64> {
        let mut flows: Vec<(Date, f64)> = self
            .contributions
            .iter()
            .filter_map(|(d, a)| Some((*d, -super::price_history::to_f64(*a)?)))
            .collect();
        flows.push((
            self.last_date,
            super::price_history::to_f64(self.final_value)?,
        ));
        xirr::xirr(&flows)
    }
}

/// O estado da carteira simulada ao longo dos pregões.
#[derive(Default)]
struct Book {
    units: Decimal,
    cash: Decimal,
    invested: Decimal,
    dividends: Decimal,
    /// Proventos a receber: quando entram e quanto (na moeda do ativo).
    receivable: Vec<(Date, Decimal)>,
    /// Proventos que entraram sem reinvestir: caixa parado.
    held: Decimal,
    purchases: u32,
    quota: Decimal,
    last_value: Decimal,
}

/// Os eventos de um pregão.
struct Day {
    date: Date,
    price: Decimal,
    buy: Option<Decimal>,
    fx: Decimal,
    contribution: Decimal,
}

/// Simula `plan` em `holding`, com os aportes `scheduled` ([`schedule`]).
/// `None`: nenhum aporte cai num pregão do período.
pub fn simulate(
    holding: &Holding<'_>,
    plan: &Plan,
    scheduled: &[(Date, Decimal)],
) -> Option<Simulated> {
    let sessions: Vec<(Date, Decimal)> = holding
        .prices
        .iter()
        .copied()
        .filter(|(d, _)| *d <= plan.to)
        .collect();
    let (contributions, skipped) = place(&sessions, scheduled);
    let start = contributions.first()?.0;
    let mut book = Book {
        quota: Decimal::ONE,
        ..Book::default()
    };
    let mut out = Outcome::default();
    let mut previous: Option<Date> = None;
    for &(date, price) in sessions.iter().filter(|(d, _)| *d >= start) {
        let day = Day {
            date,
            price,
            buy: buy_price(holding, date, price),
            fx: fx_at(holding, date),
            contribution: contributions
                .iter()
                .filter(|(d, _)| *d == date)
                .map(|(_, a)| *a)
                .sum(),
        };
        book.step(holding, plan, &day, previous, &mut out);
        previous = Some(date);
    }
    let (last_date, final_value) = *out.values.last()?;
    Some(Simulated {
        first_date: start,
        last_date,
        invested: book.invested,
        final_value,
        units: book.units,
        cash: book.cash + book.held,
        dividends: book.dividends,
        receivable: receivable_value(&book, out.last_fx),
        purchases: book.purchases,
        contributions,
        values: out.values,
        quota: out.quota,
        years: out.years,
        skipped,
        not_for_sale: out.not_for_sale,
    })
}

/// O que o laço junta, pregão a pregão.
#[derive(Default)]
struct Outcome {
    values: Series,
    quota: Series,
    years: Vec<Year>,
    not_for_sale: Vec<Date>,
    last_fx: Decimal,
    /// A cota no fim do ano anterior (a base do retorno do ano).
    year_base: Decimal,
}

/// Os aportes no pregão em que entram (o primeiro na data marcada ou depois)
/// e os que não acham pregão até o fim.
fn place(
    sessions: &[(Date, Decimal)],
    scheduled: &[(Date, Decimal)],
) -> (Vec<(Date, Decimal)>, Vec<Date>) {
    let mut placed: Vec<(Date, Decimal)> = Vec::new();
    let mut skipped: Vec<Date> = Vec::new();
    for (date, amount) in scheduled {
        match on_or_after(sessions, *date, |(d, _)| *d) {
            Some((session, _)) => add(&mut placed, *session, *amount),
            None => skipped.push(*date),
        }
    }
    placed.sort_by_key(|(d, _)| *d);
    (placed, skipped)
}

fn buy_price(holding: &Holding<'_>, date: Date, price: Decimal) -> Option<Decimal> {
    match holding.buy_prices {
        None => Some(price),
        Some(list) => list
            .binary_search_by_key(&date, |(d, _)| *d)
            .ok()
            .and_then(|i| list[i].1),
    }
}

fn fx_at(holding: &Holding<'_>, date: Date) -> Decimal {
    holding
        .fx
        .and_then(|fx| rate_at(fx, date))
        .unwrap_or(Decimal::ONE)
}

fn receivable_value(book: &Book, fx: Decimal) -> Decimal {
    let native: Decimal = book.receivable.iter().map(|(_, a)| *a).sum();
    native * fx
}

impl Book {
    /// Um pregão: desdobramentos, proventos com data ex desde o pregão
    /// anterior, proventos que entram, o aporte, a compra e o valor.
    fn step(
        &mut self,
        holding: &Holding<'_>,
        plan: &Plan,
        day: &Day,
        previous: Option<Date>,
        out: &mut Outcome,
    ) {
        let since = |d: Date| previous.is_none_or(|p| d > p) && d <= day.date;
        // Na ordem das datas: o provento depois de um desdobramento no mesmo
        // intervalo é por cota nova; o de antes, pela cota de antes. Na mesma
        // data, o desdobramento primeiro (a data ex dos dois é a mesma).
        let mut events: Vec<(Date, Option<&Payment>, Decimal)> = holding
            .splits
            .iter()
            .filter(|(d, f)| since(*d) && *f > Decimal::ZERO)
            .map(|(d, f)| (*d, None, *f))
            .chain(
                holding
                    .payments
                    .iter()
                    .filter(|p| since(p.ex_date))
                    .map(|p| (p.ex_date, Some(p), Decimal::ONE)),
            )
            .collect();
        events.sort_by_key(|(d, payment, _)| (*d, payment.is_some()));
        for (_, payment, factor) in events {
            match payment {
                None => self.split(holding.step, factor, day),
                Some(payment) => {
                    let amount = self.units * payment.net;
                    if amount > Decimal::ZERO {
                        self.receivable.push((payment.arrives(), amount));
                    }
                }
            }
        }
        let received = self.receive(day, plan.reinvest);
        let mut buy = received > Decimal::ZERO && plan.reinvest;
        if day.contribution > Decimal::ZERO {
            self.cash += day.contribution;
            self.invested += day.contribution;
            buy = true;
        }
        if buy {
            self.buy(holding, day, out);
        }
        self.value(day, out, received);
    }

    /// Um desdobramento, grupamento ou bonificação: as cotas vezes o fator,
    /// cortadas na unidade do mercado. A fração que sobra (o grupamento de 100
    /// para 1 sobre 150 cotas, a bonificação de 1 para 3 sobre 10) a B3 vende
    /// no leilão de frações e paga em dinheiro: entra no caixa pelo fechamento
    /// do pregão, na base nova, e vai para a compra seguinte.
    fn split(&mut self, step: Step, factor: Decimal, day: &Day) {
        let units = self.units * factor;
        self.units = units.trunc_with_scale(step.places());
        let fraction = units - self.units;
        if fraction > Decimal::ZERO {
            self.cash = (self.cash + fraction * day.price * day.fx).round_dp(10);
        }
    }

    /// Os proventos que entram no dia, em reais: para a compra (reinvestidos)
    /// ou para o caixa parado.
    fn receive(&mut self, day: &Day, reinvest: bool) -> Decimal {
        let arrived: Decimal = self
            .receivable
            .iter()
            .filter(|(d, _)| *d <= day.date)
            .map(|(_, a)| *a)
            .sum();
        self.receivable.retain(|(d, _)| *d > day.date);
        let received = arrived * day.fx;
        self.dividends += received;
        if reinvest {
            self.cash += received;
        } else {
            self.held += received;
        }
        received
    }

    fn buy(&mut self, holding: &Holding<'_>, day: &Day, out: &mut Outcome) {
        let Some(price) = day.buy.map(|p| p * day.fx) else {
            out.not_for_sale.push(day.date);
            return;
        };
        let units = holding.step.units(self.cash, price);
        if units > Decimal::ZERO {
            self.units += units;
            self.cash = (self.cash - units * price).round_dp(10);
            self.purchases += 1;
        }
    }

    /// O valor do dia (a posição, o a receber e o caixa), a cota e o ano.
    fn value(&mut self, day: &Day, out: &mut Outcome, received: Decimal) {
        let receivable: Decimal = self.receivable.iter().map(|(_, a)| *a).sum();
        let value = (self.units * day.price + receivable) * day.fx + self.cash + self.held;
        let before = self.quota;
        if self.last_value > Decimal::ZERO {
            self.quota *= (value - day.contribution) / self.last_value;
        } else if day.contribution > Decimal::ZERO {
            self.quota *= value / day.contribution;
        }
        self.quota = self.quota.round_dp(16);
        self.last_value = value;
        out.values.push((day.date, value));
        out.quota.push((day.date, self.quota));
        out.last_fx = day.fx;
        let year = day.date.year();
        if out.years.last().map(|y| y.year) != Some(year) {
            out.year_base = before;
            out.years.push(Year {
                year,
                end_value: value,
                invested: Decimal::ZERO,
                dividends: Decimal::ZERO,
                return_fraction: Decimal::ZERO,
            });
        }
        if let Some(entry) = out.years.last_mut() {
            entry.end_value = value;
            entry.invested += day.contribution;
            entry.dividends += received;
            if out.year_base > Decimal::ZERO {
                entry.return_fraction = (self.quota / out.year_base - Decimal::ONE).round_dp(8);
            }
        }
    }
}

/// O nível de retorno total de um preço: o valor de uma unidade comprada no
/// primeiro pregão, com os proventos de `payments` (o valor em `net`)
/// reinvestidos em fração na data em que entram, como na simulação, escalado
/// para terminar em `last` (o último preço ajustado: a âncora, como o
/// `adjclose` do Yahoo). `prices` é o fechamento real.
pub fn total_return_levels(
    prices: &[(Date, Decimal)],
    splits: &[(Date, Decimal)],
    payments: &[Payment],
    last: Decimal,
) -> Series {
    let Some(&(first, price)) = prices.first() else {
        return Vec::new();
    };
    let Some(&(final_day, _)) = prices.last() else {
        return Vec::new();
    };
    let holding = Holding {
        prices,
        buy_prices: None,
        splits,
        payments,
        fx: None,
        step: Step::Fractional,
    };
    let plan = Plan {
        from: first,
        to: final_day,
        initial: price,
        monthly: Decimal::ZERO,
        day_of_month: 1,
        reinvest: true,
    };
    let Some(run) = simulate(&holding, &plan, &[(first, price)]) else {
        return Vec::new();
    };
    let Some(&(_, end)) = run.values.last().filter(|(_, v)| *v > Decimal::ZERO) else {
        return Vec::new();
    };
    run.values
        .iter()
        .map(|(d, v)| (*d, (last * v / end).round_dp(8)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn plan(from: Date, to: Date, initial: Decimal, monthly: Decimal) -> Plan {
        Plan {
            from,
            to,
            initial,
            monthly,
            day_of_month: 1,
            reinvest: true,
        }
    }

    fn holding<'a>(prices: &'a [(Date, Decimal)], step: Step) -> Holding<'a> {
        Holding {
            prices,
            buy_prices: None,
            splits: &[],
            payments: &[],
            fx: None,
            step,
        }
    }

    /// O inicial em 15/01, os mensais no dia 31 (fevereiro no 28) de 15/01 a
    /// 31/03: 31/01, 28/02 e 31/03. No mesmo dia, somam.
    #[test]
    fn the_schedule_follows_the_day_of_the_month() {
        let mut p = plan(
            date!(2026 - 01 - 15),
            date!(2026 - 03 - 31),
            dec!(1000),
            dec!(100),
        );
        p.day_of_month = 31;
        assert_eq!(
            schedule(&p),
            vec![
                (date!(2026 - 01 - 15), dec!(1000)),
                (date!(2026 - 01 - 31), dec!(100)),
                (date!(2026 - 02 - 28), dec!(100)),
                (date!(2026 - 03 - 31), dec!(100)),
            ]
        );
        p.day_of_month = 15;
        assert_eq!(schedule(&p)[0], (date!(2026 - 01 - 15), dec!(1100)));
        let none = plan(
            date!(2026 - 01 - 15),
            date!(2026 - 03 - 31),
            dec!(0),
            dec!(0),
        );
        assert!(schedule(&none).is_empty());
        assert_eq!(next_month(date!(2026 - 12 - 01)), date!(2027 - 01 - 01));
    }

    /// R$ 100 por mês a R$ 30 a cota inteira: compra 3 (sobram 10), depois
    /// 110 compra 3 (sobram 20), depois 120 compra 4 (sobra 0). 10 cotas,
    /// R$ 300 investidos, valor 300; a sobra entrou na compra seguinte. O
    /// aporte de 1º de fevereiro (domingo) vai ao pregão de 2 de fevereiro.
    #[test]
    fn whole_units_leave_the_rest_in_cash_for_the_next_purchase() {
        let prices = [
            (date!(2026 - 01 - 02), dec!(30)),
            (date!(2026 - 02 - 02), dec!(30)),
            (date!(2026 - 03 - 02), dec!(30)),
        ];
        let p = plan(
            date!(2026 - 01 - 01),
            date!(2026 - 03 - 31),
            dec!(0),
            dec!(100),
        );
        let run = simulate(&holding(&prices, Step::Whole), &p, &schedule(&p)).unwrap();
        assert_eq!(run.units, dec!(10));
        assert_eq!(run.cash, dec!(0));
        assert_eq!(run.invested, dec!(300));
        assert_eq!(run.final_value, dec!(300));
        assert_eq!(run.purchases, 3);
        assert_eq!(
            run.contributions,
            vec![
                (date!(2026 - 01 - 02), dec!(100)),
                (date!(2026 - 02 - 02), dec!(100)),
                (date!(2026 - 03 - 02), dec!(100)),
            ]
        );
        assert_eq!(run.values[0], (date!(2026 - 01 - 02), dec!(100)));
        assert_eq!(run.time_weighted(), Some(dec!(0)));
        // Fracionado: 100/30 = 3,33333333 (sobra R$ 0,0000001) por mês; no
        // terceiro, as sobras somadas compram 3,33333334.
        let run = simulate(&holding(&prices, Step::Fractional), &p, &schedule(&p)).unwrap();
        assert_eq!(run.units, dec!(10));
        assert_eq!(Step::Hundredth.units(dec!(100), dec!(30)), dec!(3.33));
    }

    /// Compra 10 a R$ 20; o desdobramento de 2 para 1 em 05/01 deixa 20 a
    /// R$ 10: o valor não muda. O provento de R$ 1 por cota (data ex 06/01,
    /// pago 08/01) é de quem tinha as 20 cotas na véspera: R$ 20, a receber
    /// no dia 06 e 07 (no valor), e reinvestido a R$ 10 no dia 08: 2 cotas.
    #[test]
    fn splits_change_the_quantity_and_dividends_buy_on_the_pay_date() {
        let prices = [
            (date!(2026 - 01 - 02), dec!(20)),
            (date!(2026 - 01 - 05), dec!(10)),
            (date!(2026 - 01 - 06), dec!(9)),
            (date!(2026 - 01 - 07), dec!(9)),
            (date!(2026 - 01 - 08), dec!(10)),
        ];
        let splits = [(date!(2026 - 01 - 05), dec!(2))];
        let payments = [Payment {
            ex_date: date!(2026 - 01 - 06),
            pay_date: Some(date!(2026 - 01 - 08)),
            gross: dec!(1),
            net: dec!(1),
        }];
        let h = Holding {
            splits: &splits,
            payments: &payments,
            ..holding(&prices, Step::Whole)
        };
        let p = plan(
            date!(2026 - 01 - 02),
            date!(2026 - 01 - 08),
            dec!(200),
            dec!(0),
        );
        let run = simulate(&h, &p, &schedule(&p)).unwrap();
        assert_eq!(run.units, dec!(22));
        assert_eq!(run.dividends, dec!(20));
        assert_eq!(run.cash, dec!(0));
        assert_eq!(run.final_value, dec!(220));
        let values: Vec<Decimal> = run.values.iter().map(|(_, v)| *v).collect();
        assert_eq!(
            values,
            [dec!(200), dec!(200), dec!(200), dec!(200), dec!(220)]
        );
        // Sem reinvestir: os R$ 20 ficam em caixa, 20 cotas.
        let still = Plan {
            reinvest: false,
            ..p
        };
        let run = simulate(&h, &still, &schedule(&still)).unwrap();
        assert_eq!(
            (run.units, run.cash, run.final_value),
            (dec!(20), dec!(20), dec!(220))
        );
        // O provento sem data de pagamento entra na data ex.
        let at_ex = [Payment {
            pay_date: None,
            ..payments[0]
        }];
        let h = Holding {
            payments: &at_ex,
            ..h
        };
        let run = simulate(&h, &p, &schedule(&p)).unwrap();
        // R$ 20 a R$ 9 no dia 06: 2 cotas (sobram 2), 22 cotas a R$ 10 + 2.
        assert_eq!(
            (run.units, run.cash, run.final_value),
            (dec!(22), dec!(2), dec!(222))
        );
    }

    /// O grupamento de 100 para 1 sobre 150 cotas dá 1,5: em cota inteira,
    /// fica 1 e a meia cota vira R$ 50 (o leilão de frações, pelo fechamento
    /// de R$ 100 na base nova), que entra na compra seguinte. A bonificação
    /// de 10% sobre 15 cotas dá 16,5: 16 e meia cota em dinheiro. Em fração,
    /// nada sobra.
    #[test]
    fn whole_units_turn_the_fraction_of_a_reverse_split_into_cash() {
        let prices = [
            (date!(2026 - 01 - 02), dec!(1)),
            (date!(2026 - 01 - 05), dec!(100)),
            (date!(2026 - 02 - 02), dec!(100)),
        ];
        let splits = [(date!(2026 - 01 - 05), dec!(0.01))];
        let h = Holding {
            splits: &splits,
            ..holding(&prices, Step::Whole)
        };
        let p = plan(
            date!(2026 - 01 - 02),
            date!(2026 - 02 - 28),
            dec!(150),
            dec!(0),
        );
        let run = simulate(&h, &p, &schedule(&p)).unwrap();
        assert_eq!((run.units, run.cash), (dec!(1), dec!(50)));
        assert_eq!(run.final_value, dec!(150));
        let mut monthly = p;
        monthly.monthly = dec!(50);
        let run = simulate(&h, &monthly, &schedule(&monthly)).unwrap();
        // O mensal de 01/01 fica fora (antes de from); o de 01/02 vai ao pregão
        // de 02/02: R$ 50 mais os R$ 50 da fração compram 1 cota de R$ 100.
        assert_eq!((run.units, run.cash), (dec!(2), dec!(0)));
        let fractional = Holding {
            step: Step::Fractional,
            ..h
        };
        let run = simulate(&fractional, &p, &schedule(&p)).unwrap();
        assert_eq!((run.units, run.cash), (dec!(1.5), dec!(0)));

        let prices = [
            (date!(2026 - 01 - 02), dec!(11)),
            (date!(2026 - 01 - 05), dec!(10)),
        ];
        let bonus = [(date!(2026 - 01 - 05), dec!(1.1))];
        let h = Holding {
            splits: &bonus,
            ..holding(&prices, Step::Whole)
        };
        let p = plan(
            date!(2026 - 01 - 02),
            date!(2026 - 01 - 05),
            dec!(165),
            dec!(0),
        );
        let run = simulate(&h, &p, &schedule(&p)).unwrap();
        assert_eq!((run.units, run.cash), (dec!(16), dec!(5)));
        assert_eq!(run.final_value, dec!(165));
    }

    /// Sem pregão entre eles, um provento de R$ 1 (data ex 05/01) antes do
    /// desdobramento de 2 para 1 (06/01) é pela cota de antes: 10 cotas levam
    /// R$ 10; o de R$ 0,50 (07/01), depois dele, pela cota nova: 20 × 0,50.
    #[test]
    fn events_between_two_sessions_follow_their_dates() {
        let prices = [
            (date!(2026 - 01 - 02), dec!(10)),
            (date!(2026 - 01 - 09), dec!(5)),
        ];
        let splits = [(date!(2026 - 01 - 06), dec!(2))];
        let payments = [
            Payment {
                ex_date: date!(2026 - 01 - 05),
                pay_date: None,
                gross: dec!(1),
                net: dec!(1),
            },
            Payment {
                ex_date: date!(2026 - 01 - 07),
                pay_date: None,
                gross: dec!(0.5),
                net: dec!(0.5),
            },
        ];
        let h = Holding {
            splits: &splits,
            payments: &payments,
            ..holding(&prices, Step::Whole)
        };
        let p = Plan {
            reinvest: false,
            ..plan(
                date!(2026 - 01 - 02),
                date!(2026 - 01 - 09),
                dec!(100),
                dec!(0),
            )
        };
        let run = simulate(&h, &p, &schedule(&p)).unwrap();
        assert_eq!((run.units, run.dividends), (dec!(20), dec!(20)));
    }

    /// Ativo em dólar: R$ 1.000 com PTAX 5 e preço US$ 10 compram 20 (inteiras);
    /// no fim, US$ 11 com PTAX 5,50: 20 × 11 × 5,5 = R$ 1.210. O sábado sem
    /// PTAX usa a de sexta.
    #[test]
    fn a_dollar_asset_buys_and_is_valued_by_the_ptax_of_the_day() {
        let prices = [
            (date!(2026 - 01 - 02), dec!(10)),
            (date!(2026 - 01 - 05), dec!(11)),
        ];
        let fx = [
            (date!(2026 - 01 - 02), dec!(5)),
            (date!(2026 - 01 - 03), dec!(5.5)),
        ];
        let h = Holding {
            fx: Some(&fx),
            ..holding(&prices, Step::Whole)
        };
        let p = plan(
            date!(2026 - 01 - 02),
            date!(2026 - 01 - 05),
            dec!(1000),
            dec!(0),
        );
        let run = simulate(&h, &p, &schedule(&p)).unwrap();
        assert_eq!(run.units, dec!(20));
        assert_eq!(run.final_value, dec!(1210.0));
        assert_eq!(run.total_return(), Some(dec!(0.21)));
        assert_eq!(run.gain(), dec!(210.0));
    }

    /// Tesouro: compra pelo PU de compra (R$ 101) e avalia pelo de venda
    /// (R$ 100); em centésimos, R$ 1.000 compram 9,90 títulos (R$ 999,90) e
    /// sobram R$ 0,10. No dia fora de venda o aporte fica em caixa.
    #[test]
    fn treasury_buys_at_the_buy_price_in_hundredths_and_waits_when_off_sale() {
        let prices = [
            (date!(2026 - 01 - 02), dec!(100)),
            (date!(2026 - 02 - 02), dec!(100)),
        ];
        let buys = [
            (date!(2026 - 01 - 02), Some(dec!(101))),
            (date!(2026 - 02 - 02), None),
        ];
        let h = Holding {
            buy_prices: Some(&buys),
            ..holding(&prices, Step::Hundredth)
        };
        let p = plan(
            date!(2026 - 01 - 01),
            date!(2026 - 02 - 28),
            dec!(0),
            dec!(1000),
        );
        let run = simulate(&h, &p, &schedule(&p)).unwrap();
        assert_eq!(run.units, dec!(9.90));
        assert_eq!(run.cash, dec!(1000.10));
        assert_eq!(run.final_value, dec!(1990.10));
        assert_eq!(run.not_for_sale, vec![date!(2026 - 02 - 02)]);
    }

    /// Aporte marcado depois do último pregão não entra; sem pregão nenhum,
    /// nada a simular.
    #[test]
    fn contributions_without_a_session_are_skipped() {
        let prices = [(date!(2026 - 01 - 02), dec!(10))];
        let p = plan(
            date!(2026 - 01 - 01),
            date!(2026 - 02 - 10),
            dec!(0),
            dec!(100),
        );
        let run = simulate(&holding(&prices, Step::Whole), &p, &schedule(&p)).unwrap();
        assert_eq!(run.skipped, vec![date!(2026 - 02 - 01)]);
        assert_eq!(run.invested, dec!(100));
        assert!(simulate(&holding(&[], Step::Whole), &p, &schedule(&p)).is_none());
    }

    /// R$ 1.000 no começo de 2025 a R$ 10, R$ 1.000 no começo de 2026 a R$ 11,
    /// e R$ 12,10 no fim: 100 + 90,909… cotas. A cota sobe 10% em cada ano:
    /// o retorno pelo tempo é 21% e, por ser o mesmo ritmo, a TIR também é
    /// ~10% ao ano. O ano a ano traz o valor, o investido e o retorno.
    #[test]
    fn money_and_time_weighted_returns_and_the_year_table() {
        let prices = [
            (date!(2025 - 01 - 01), dec!(10)),
            (date!(2026 - 01 - 01), dec!(11)),
            (date!(2027 - 01 - 01), dec!(12.1)),
        ];
        let p = Plan {
            day_of_month: 1,
            ..plan(
                date!(2025 - 01 - 01),
                date!(2027 - 01 - 01),
                dec!(0),
                dec!(0),
            )
        };
        let scheduled = [
            (date!(2025 - 01 - 01), dec!(1000)),
            (date!(2026 - 01 - 01), dec!(1000)),
        ];
        let run = simulate(&holding(&prices, Step::Fractional), &p, &scheduled).unwrap();
        assert_eq!(run.time_weighted(), Some(dec!(0.21)));
        let twr = run.time_weighted_annualized().unwrap();
        assert!((twr - 0.0999).abs() < 0.001, "{twr}");
        let irr = run.xirr().unwrap();
        assert!((irr - 0.10).abs() < 0.001, "{irr}");
        let years: Vec<(i32, Decimal, Decimal)> = run
            .years
            .iter()
            .map(|y| (y.year, y.invested, y.return_fraction))
            .collect();
        assert_eq!(
            years,
            vec![
                (2025, dec!(1000), dec!(0)),
                (2026, dec!(1000), dec!(0.1)),
                (2027, dec!(0), dec!(0.1)),
            ]
        );
        assert_eq!(run.max_drawdown(), None);
    }

    /// Uma cota a R$ 10 que paga R$ 1 (ex no 2º pregão, sem data de
    /// pagamento) e cai para R$ 9: o valor fica em 10 (o provento reinvestido
    /// compensa a queda) e sobe 10% com o preço depois (11). Ancorado no
    /// último preço (9,90): 9, 9 e 9,90.
    #[test]
    fn the_total_return_level_reinvests_like_the_simulation() {
        let prices = [
            (date!(2026 - 01 - 02), dec!(10)),
            (date!(2026 - 01 - 05), dec!(9)),
            (date!(2026 - 01 - 06), dec!(9.9)),
        ];
        let payments = [Payment {
            ex_date: date!(2026 - 01 - 05),
            pay_date: None,
            gross: dec!(1),
            net: dec!(1),
        }];
        let levels = total_return_levels(&prices, &[], &payments, dec!(9.9));
        assert_eq!(
            levels,
            vec![
                (date!(2026 - 01 - 02), dec!(9)),
                (date!(2026 - 01 - 05), dec!(9)),
                (date!(2026 - 01 - 06), dec!(9.9)),
            ]
        );
        assert!(total_return_levels(&[], &[], &[], dec!(1)).is_empty());
    }
}
