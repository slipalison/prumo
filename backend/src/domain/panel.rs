//! Painel da Carteira: a faixa de indicadores do mês e a referência do dia.
//! Regra pura, sem banco nem rede; método e limites em `docs/painel.md`.
//!
//! - **Mês**: tudo sai da série diária da carteira (`portfolio_snapshots`).
//!   A rentabilidade é a variação da cota (TWR, `domain::performance`), então
//!   aporte não vira rendimento; ao lado, o CDI acumulado na mesma janela.
//!   Proventos e aportes são a soma dos dias do mês.
//! - **Dia**: o fechamento anterior de um ativo é o preço guardado na última
//!   foto diária anterior à data da cotação dele. O painel compara a cotação ao
//!   vivo com esse número. Para o resultado em reais, vai junto o que os
//!   lançamentos depois desse fechamento mudaram: a quantidade que já havia
//!   nele e o dinheiro das compras e vendas. Assim a compra do dia não vira
//!   ganho (ela entra pelo que se pagou, não pelo fechamento de ontem). O dia
//!   mostrado sai das cotações dos papéis da B3, e quem não teve negócio nele
//!   conta como parado.

use std::cmp::Ordering;

use rust_decimal::Decimal;
use time::{Date, Duration, Weekday};

use super::allocation::round_cents;
use super::asset_class::Market;
use super::cash::sale_proceeds;
use super::income_auto::trading_session;
use super::ledger::{Entry, Kind};
use super::performance::{daily_rate_accrued, period_return, Accrued, Position, QuotaPoint};
use super::tax::calendar::is_business_day;

/// Quantos dias a foto de referência pode ficar atrás da data da cotação: além
/// disso a "variação do dia" mediria outra coisa (série com buraco).
pub const MAX_REFERENCE_GAP_DAYS: i64 = 7;
/// Cotação mais velha que isto não é "de hoje": o ativo fica fora do painel do dia.
pub const MAX_STALE_PRICE_DAYS: i64 = 5;

/// Um dia da série da carteira, no que o painel usa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayPoint {
    pub date: Date,
    pub market_value: Decimal,
    /// Aporte (positivo) ou retirada (negativo) do dia.
    pub net_flow: Decimal,
    /// Proventos líquidos recebidos no dia.
    pub income: Decimal,
    pub quota_value: Decimal,
}

/// O patrimônio no último dia de um mês.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthEnd {
    pub date: Date,
    pub value: Decimal,
}

/// A rentabilidade (TWR) de um mês.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthReturn {
    /// Fechamento de onde se mediu.
    pub from: Date,
    pub to: Date,
    /// Fração (0,02 = 2%).
    pub ret: Decimal,
    /// `false`: a série começou no meio do mês e a janela ficou mais curta.
    pub full: bool,
    /// O CDI acumulado na mesma janela, de `from` até o último dia com taxa
    /// publicada (`as_of`; o CDI de hoje só sai amanhã). `as_of: None`: nenhuma
    /// taxa publicada na janela.
    pub cdi: Accrued,
}

/// O que entrou num mês.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MonthTotals {
    /// Proventos líquidos recebidos.
    pub income: Decimal,
    /// Aportes menos retiradas.
    pub contribution: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthSummary {
    /// O último dia da série (hoje, com a foto parcial).
    pub as_of: Date,
    pub patrimony: Decimal,
    /// O patrimônio no fim do mês anterior; `None` se a série começou depois.
    pub previous_month_end: Option<MonthEnd>,
    pub current_return: Option<MonthReturn>,
    pub previous_return: Option<MonthReturn>,
    pub current: MonthTotals,
    pub previous: MonthTotals,
}

fn first_of_month(date: Date) -> Date {
    date.replace_day(1).unwrap_or(date)
}

fn totals(points: &[DayPoint], from: Date, to: Date) -> MonthTotals {
    points
        .iter()
        .filter(|p| p.date >= from && p.date <= to)
        .fold(MonthTotals::default(), |acc, p| MonthTotals {
            income: acc.income + p.income,
            contribution: acc.contribution + p.net_flow,
        })
}

fn month_return(
    quotas: &[QuotaPoint],
    cdi: &[(Date, Decimal)],
    from: Date,
    to: Date,
) -> Option<MonthReturn> {
    period_return(quotas, from, to)
        .filter(|w| w.to > w.from)
        .map(|w| MonthReturn {
            from: w.from,
            to: w.to,
            ret: w.ret,
            full: w.from <= from,
            cdi: daily_rate_accrued(cdi, w.from, w.to),
        })
}

fn quotas(points: &[DayPoint]) -> Vec<QuotaPoint> {
    points
        .iter()
        .map(|p| QuotaPoint {
            date: p.date,
            value: p.quota_value,
        })
        .collect()
}

/// O fim do mês anterior ao de `today` e o do mês antes dele: os fechamentos
/// de onde o mês corrente e o anterior são medidos.
fn month_ends(today: Date) -> (Date, Date) {
    let previous_end = first_of_month(today) - Duration::days(1);
    (
        previous_end,
        first_of_month(previous_end) - Duration::days(1),
    )
}

/// Desde quando o CDI precisa estar à mão para [`month_summary`]: a base da
/// janela do mês anterior (o último fechamento do mês retrasado ou, na série
/// mais nova, a primeira foto), a mais antiga das duas. `None` sem série.
pub fn cdi_from(points: &[DayPoint], today: Date) -> Option<Date> {
    let (_, before_previous_end) = month_ends(today);
    period_return(&quotas(points), before_previous_end, today).map(|w| w.from)
}

/// O resumo do mês de `today` contra o mês anterior, com o CDI (`cdi`, taxa
/// diária em %, desde [`cdi_from`]) nas mesmas janelas. `None` sem série.
/// `points` vem em ordem de data.
pub fn month_summary(
    points: &[DayPoint],
    cdi: &[(Date, Decimal)],
    today: Date,
) -> Option<MonthSummary> {
    let last = points.iter().rev().find(|p| p.date <= today)?;
    let month_start = first_of_month(today);
    let (previous_end, before_previous_end) = month_ends(today);
    let previous_start = first_of_month(previous_end);
    let quotas = quotas(points);
    Some(MonthSummary {
        as_of: last.date,
        patrimony: last.market_value,
        previous_month_end: points
            .iter()
            .rev()
            .find(|p| p.date <= previous_end)
            .map(|p| MonthEnd {
                date: p.date,
                value: p.market_value,
            }),
        current_return: month_return(&quotas, cdi, previous_end, today),
        previous_return: month_return(&quotas, cdi, before_previous_end, previous_end),
        current: totals(points, month_start, today),
        previous: totals(points, previous_start, previous_end),
    })
}

/// O que os lançamentos de um ativo depois do fechamento de referência mudaram.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DayTrades {
    /// Cotas que entraram (positivo) ou saíram (negativo) por compra, venda,
    /// resgate, desdobramento, grupamento ou bonificação. Saldo inicial e
    /// ajuste não contam: dizem a quantidade que a pessoa já tinha, então ela
    /// já estava lá no fechamento.
    pub quantity: Decimal,
    /// O que as compras custaram, com as taxas, em reais.
    pub bought: Decimal,
    /// O líquido das vendas e resgates (preço × quantidade − taxas), em reais.
    pub sold: Decimal,
}

/// Soma os lançamentos com data depois de `after`. Desdobramento, grupamento e
/// bonificação mudam a quantidade sem dinheiro (o preço se ajusta); amortização
/// fica de fora, como provento: devolve capital sem mudar as cotas.
pub fn day_trades<'a>(entries: impl IntoIterator<Item = &'a Entry>, after: Date) -> DayTrades {
    let mut trades = DayTrades::default();
    for entry in entries.into_iter().filter(|e| e.trade_date > after) {
        match entry.kind {
            Kind::Buy => {
                trades.quantity += entry.quantity;
                let price = entry.unit_price.unwrap_or(Decimal::ZERO);
                trades.bought += (entry.quantity * price + entry.fees) * entry.fx_rate;
            }
            Kind::Sell | Kind::Redemption => {
                trades.quantity -= entry.quantity;
                trades.sold += sale_proceeds(entry).unwrap_or(Decimal::ZERO);
            }
            Kind::Split | Kind::Bonus => trades.quantity += entry.quantity,
            Kind::ReverseSplit => trades.quantity -= entry.quantity,
            // A transferência entre carteiras leva junto a variação do dia: as
            // cotas contam como se já estivessem na carteira que as recebeu
            // no fechamento (e não na que as mandou). Somadas as carteiras, a
            // variação do dia é a mesma.
            Kind::Opening
            | Kind::Adjustment
            | Kind::Amortization
            | Kind::TransferOut
            | Kind::TransferIn => {}
        }
    }
    trades.bought = round_cents(trades.bought);
    trades.sold = round_cents(trades.sold);
    trades
}

/// A referência do dia de um ativo: o fechamento anterior, de que dia ele é, e
/// o que mudou desde então.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayReference {
    /// O preço na foto. `None` só para o ativo que não estava nela (ou estava
    /// sem preço) e teve compra ou venda depois: o dia dele é só o negócio.
    pub previous_close: Option<Decimal>,
    pub date: Date,
    /// As cotas que já havia no fechamento: a quantidade de agora menos o que
    /// os negócios depois dele trouxeram ou levaram.
    pub previous_quantity: Decimal,
    pub bought: Decimal,
    pub sold: Decimal,
}

/// A referência do dia de um ativo: o preço dele na foto de `snapshot_date`
/// (a última anterior à data da cotação, `price_date`), a quantidade que havia
/// nela e o dinheiro dos negócios depois dela (`trades`). `quantity` é a
/// quantidade de agora.
///
/// `None` quando a foto não é anterior à cotação, quando está longe demais
/// dela, quando a própria cotação é velha (`today` − `price_date`), quando o
/// ativo era por valor na foto, e quando não há preço de mercado na foto nem
/// negócio depois dela (nada a medir).
pub fn day_reference(
    position: Option<&Position>,
    snapshot_date: Date,
    price_date: Date,
    today: Date,
    quantity: Decimal,
    trades: DayTrades,
) -> Option<DayReference> {
    let gap = (price_date - snapshot_date).whole_days();
    let stale = (today - price_date).whole_days();
    if !(1..=MAX_REFERENCE_GAP_DAYS).contains(&gap) || stale > MAX_STALE_PRICE_DAYS {
        return None;
    }
    if position.is_some_and(|p| p.by_value) {
        return None;
    }
    let close = position.and_then(|p| p.unit_price.filter(|price| *price > Decimal::ZERO));
    if close.is_none() && trades.bought.is_zero() && trades.sold.is_zero() {
        return None;
    }
    Some(DayReference {
        previous_close: close,
        date: snapshot_date,
        previous_quantity: (quantity - trades.quantity).max(Decimal::ZERO),
        bought: trades.bought,
        sold: trades.sold,
    })
}

/// Em que dias o preço de um ativo muda. A foto da carteira é gravada todo dia
/// corrido e repete o último preço: a de domingo guarda o fechamento de sexta, e
/// é este o dia que a tela escreve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PriceDays {
    /// Os pregões da B3.
    Sessions,
    /// Os dias de banco: a tabela do Tesouro Direto sai também em 24/12.
    BankDays,
    /// De segunda a sexta: o calendário de feriados dos EUA não está aqui.
    Weekdays,
    /// Todo dia: cripto.
    Every,
}

impl PriceDays {
    fn of(market: Market) -> Self {
        match market {
            Market::B3 => Self::Sessions,
            Market::Treasury => Self::BankDays,
            Market::Us | Market::UsTreasury => Self::Weekdays,
            Market::Crypto | Market::Manual => Self::Every,
        }
    }

    fn has(self, day: Date) -> bool {
        let weekday = !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday);
        match self {
            Self::Sessions => trading_session(day),
            Self::BankDays => is_business_day(day).unwrap_or(weekday),
            Self::Weekdays => weekday,
            Self::Every => true,
        }
    }
}

/// O dia do fechamento que a foto de `snapshot` guardou de um ativo de
/// `market`: ela mesma ou, se nesse dia não houve preço novo, o último antes.
pub fn closing_day(snapshot: Date, market: Market) -> Date {
    let days = PriceDays::of(market);
    let mut day = snapshot;
    for _ in 0..MAX_REFERENCE_GAP_DAYS {
        if days.has(day) {
            return day;
        }
        let Some(before) = day.previous_day() else {
            return snapshot;
        };
        day = before;
    }
    snapshot
}

/// A cotação de um ativo da carteira, para dizer de que dia é a variação dela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuoteDay {
    /// O dia de Brasília da cotação.
    pub day: Date,
    pub market: Market,
    /// A pessoa tem cotas agora.
    pub held: bool,
}

impl QuoteDay {
    /// O preço do título público sai com um dia de atraso, e entra uma vez só,
    /// no dia em que chega.
    fn is_title(self) -> bool {
        matches!(self.market, Market::Treasury | Market::UsTreasury)
    }
}

/// O dia que o painel mostra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownDay {
    pub day: Date,
    /// Nenhum papel da B3 tem cotação: o dia é o de quem negocia em horário
    /// próprio, e não um pregão.
    pub own_hours: bool,
}

/// De que dia é a variação da carteira: o mais novo entre as cotações dos
/// papéis da B3 (a regra da tela, `shownDay` em `frontend/src/lib/panel.ts`).
/// Cripto negocia no sábado e o papel dos EUA, no feriado daqui: eles só decidem
/// na carteira sem papel da B3 com cotação. O papel cadastrado e ainda sem cotas
/// não decide, a menos que a carteira inteira esteja assim. `None` sem cotação.
pub fn shown_day(quotes: &[QuoteDay]) -> Option<ShownDay> {
    let any_held = quotes.iter().any(|quote| quote.held);
    let counted = || quotes.iter().filter(|quote| quote.held || !any_held);
    let newest = |only_b3: bool| {
        counted()
            .filter(|quote| !only_b3 || quote.market == Market::B3)
            .map(|quote| quote.day)
            .max()
    };
    let shown = |own_hours: bool| move |day| ShownDay { day, own_hours };
    newest(true)
        .map(shown(false))
        .or_else(|| newest(false).map(shown(true)))
}

/// De quando é a cotação de um ativo contra o dia mostrado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timing {
    /// É desse dia.
    Day,
    /// É de outro, por seguir um calendário próprio: cripto e papel dos EUA que
    /// já andaram depois dele, ou título público, que chega atrasado.
    Own,
    /// É de um dia anterior: o ativo não teve negócio no dia mostrado.
    Stale,
}

fn timing_of(quote: QuoteDay, shown: Date) -> Timing {
    match quote.day.cmp(&shown) {
        Ordering::Equal => Timing::Day,
        Ordering::Greater => Timing::Own,
        Ordering::Less if quote.is_title() => Timing::Own,
        Ordering::Less => Timing::Stale,
    }
}

/// O dia de um ativo cotado contra a referência dele: a regra da tela
/// (`frontend/src/lib/panel.ts`, `dayMovers`), aqui para o assistente pelo
/// MCP ler o mesmo número.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayMove {
    pub timing: Timing,
    pub market: Market,
    /// A variação do preço contra o fechamento anterior, em fração. `None` para
    /// o ativo comprado pela primeira vez depois do fechamento (não tinha
    /// fechamento), para o vendido inteiro e para o parado: não há preço a
    /// comparar.
    pub change: Option<Decimal>,
    /// O resultado do dia em reais: o valor de agora menos o do fechamento, sem
    /// o dinheiro das compras e vendas depois dele.
    pub delta: Decimal,
    /// A base do percentual: a posição no fechamento mais o comprado depois.
    pub base: Decimal,
    /// O dia do fechamento anterior; `None` no parado.
    pub since: Option<Date>,
}

/// O dia de um ativo com `quantity` cotas a `price` (em reais, a cotação de
/// agora), no dia mostrado. Sem negócio nele, o ativo ficou parado: nenhum real,
/// e a posição inteira na base, porque a variação que o preço guarda é a de
/// outro dia. O título público sem referência (preço velho demais) conta igual.
/// `None` quando não há nada a medir.
pub fn day_move(
    quote: QuoteDay,
    shown: ShownDay,
    quantity: Decimal,
    price: Decimal,
    reference: Option<&DayReference>,
) -> Option<DayMove> {
    match (timing_of(quote, shown.day), reference) {
        (Timing::Stale, _) => stopped(quote.market, quantity, price),
        (Timing::Own, None) if quote.day < shown.day => stopped(quote.market, quantity, price),
        (timing, Some(reference)) => measured((timing, quote.market), quantity, price, reference),
        (_, None) => None,
    }
}

fn stopped(market: Market, quantity: Decimal, price: Decimal) -> Option<DayMove> {
    let base = quantity * price;
    (base > Decimal::ZERO).then_some(DayMove {
        timing: Timing::Stale,
        market,
        change: None,
        delta: Decimal::ZERO,
        base,
        since: None,
    })
}

/// Sem fechamento anterior, as cotas que já havia entram pelo preço de agora
/// (não há o que medir nelas) e só o negócio conta. `None` com nada no
/// fechamento e nada comprado.
fn measured(
    (timing, market): (Timing, Market),
    quantity: Decimal,
    price: Decimal,
    reference: &DayReference,
) -> Option<DayMove> {
    let close = reference.previous_close.filter(|c| *c > Decimal::ZERO);
    let previous_value = reference.previous_quantity * close.unwrap_or(price);
    let base = previous_value + reference.bought;
    if base <= Decimal::ZERO {
        return None;
    }
    let change = close
        .filter(|_| quantity > Decimal::ZERO)
        .and_then(|c| price.checked_div(c))
        .map(|ratio| ratio - Decimal::ONE);
    Some(DayMove {
        timing,
        market,
        change,
        delta: quantity * price - previous_value - reference.bought + reference.sold,
        base,
        since: Some(reference.date),
    })
}

/// O dia de um conjunto de ativos (a carteira ou uma classe): a soma dos
/// resultados sobre a soma das bases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayTotal {
    pub delta: Decimal,
    pub base: Decimal,
    /// Quantos ativos foram medidos (o parado não conta).
    pub count: usize,
    /// O fechamento contra o qual o dia mostrado se mediu (`day_total`).
    pub since: Date,
}

impl DayTotal {
    /// O resultado sobre a base, em fração (zero sem base).
    pub fn change(&self) -> Decimal {
        self.delta.checked_div(self.base).unwrap_or(Decimal::ZERO)
    }
}

/// De quem é o fechamento que se escreve, do último ao primeiro da fila: quem tem
/// preço de outro dia, quem tem o do dia mostrado e, entre estes, o papel da B3.
fn rank(m: &DayMove) -> u8 {
    match (m.timing, m.market) {
        (Timing::Day, Market::B3) => 2,
        (Timing::Day, _) => 1,
        _ => 0,
    }
}

/// A soma do dia. O parado não soma reais, mas pesa na base: a carteira é ele
/// também. O fechamento é o mais novo dos papéis da B3 que negociaram no dia
/// mostrado: na segunda, a cripto já se mede contra o domingo, e no sábado, contra
/// a sexta. `None` sem nenhum ativo medido.
pub fn day_total<'a>(moves: impl IntoIterator<Item = &'a DayMove>) -> Option<DayTotal> {
    let (mut delta, mut base, mut count) = (Decimal::ZERO, Decimal::ZERO, 0);
    let mut close: Option<(u8, Date)> = None;
    for m in moves {
        delta += m.delta;
        base += m.base;
        if let Some(since) = m.since {
            count += 1;
            close = close.max(Some((rank(m), since)));
        }
    }
    close.map(|(_, since)| DayTotal {
        delta,
        base,
        count,
        since,
    })
}

/// A variação como a tela mostra nas altas e baixas, em décimos de ponto
/// percentual arredondados como o `Math.round` da tela (meio para cima):
/// "0,0%" não é alta nem baixa.
fn shown_tenths(change: Decimal) -> Decimal {
    (change * Decimal::ONE_THOUSAND + Decimal::new(5, 1)).floor()
}

/// As maiores altas e baixas do dia.
#[derive(Debug, PartialEq, Eq)]
pub struct TopMoves<'a, K> {
    /// Da maior alta para a menor.
    pub gainers: Vec<&'a (K, DayMove)>,
    /// Da pior baixa para a menos pior.
    pub losers: Vec<&'a (K, DayMove)>,
}

/// As `limit` maiores altas e baixas pela variação do preço, só entre os que têm
/// preço do dia mostrado: ranking compara, e só vale entre números do mesmo dia.
/// Quem não tem variação, ou mostra "0,0%", fica fora.
pub fn top_moves<K>(moves: &[(K, DayMove)], limit: usize) -> TopMoves<'_, K> {
    let priced: Vec<(Decimal, &(K, DayMove))> = moves
        .iter()
        .filter(|m| m.1.timing == Timing::Day)
        .filter_map(|m| m.1.change.map(|c| (c, m)))
        .collect();
    let mut up: Vec<(Decimal, &(K, DayMove))> = priced
        .iter()
        .copied()
        .filter(|(c, _)| shown_tenths(*c) > Decimal::ZERO)
        .collect();
    let mut down: Vec<(Decimal, &(K, DayMove))> = priced
        .iter()
        .copied()
        .filter(|(c, _)| shown_tenths(*c) < Decimal::ZERO)
        .collect();
    up.sort_by_key(|m| std::cmp::Reverse(m.0));
    down.sort_by_key(|m| m.0);
    TopMoves {
        gainers: up.into_iter().take(limit).map(|(_, m)| m).collect(),
        losers: down.into_iter().take(limit).map(|(_, m)| m).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use rust_decimal_macros::dec;
    use time::macros::date;
    use uuid::Uuid;

    fn point(
        date: Date,
        value: Decimal,
        flow: Decimal,
        income: Decimal,
        quota: Decimal,
    ) -> DayPoint {
        DayPoint {
            date,
            market_value: value,
            net_flow: flow,
            income,
            quota_value: quota,
        }
    }

    /// Outubro e novembro de uma carteira fictícia.
    fn series() -> Vec<DayPoint> {
        vec![
            point(
                date!(2026 - 09 - 30),
                dec!(1000),
                dec!(1000),
                dec!(0),
                dec!(1),
            ),
            point(
                date!(2026 - 10 - 15),
                dec!(1250),
                dec!(100),
                dec!(5),
                dec!(1.10),
            ),
            point(
                date!(2026 - 10 - 31),
                dec!(1300),
                dec!(0),
                dec!(7),
                dec!(1.15),
            ),
            point(
                date!(2026 - 11 - 10),
                dec!(1500),
                dec!(200),
                dec!(4),
                dec!(1.20),
            ),
            point(
                date!(2026 - 11 - 25),
                dec!(1450),
                dec!(0),
                dec!(0),
                dec!(1.265),
            ),
        ]
    }

    #[test]
    fn summarizes_the_month_against_the_previous() {
        let s = month_summary(&series(), &[], date!(2026 - 11 - 25)).unwrap();
        assert_eq!(s.as_of, date!(2026 - 11 - 25));
        assert_eq!(s.patrimony, dec!(1450));
        assert_eq!(
            s.previous_month_end,
            Some(MonthEnd {
                date: date!(2026 - 10 - 31),
                value: dec!(1300)
            })
        );
        // Novembro: cota de 1,15 (31/10) a 1,265.
        let current = s.current_return.unwrap();
        assert_eq!(current.ret, dec!(0.10));
        assert!(current.full);
        // Outubro: cota de 1,00 (30/09) a 1,15.
        let previous = s.previous_return.unwrap();
        assert_eq!(previous.ret, dec!(0.15));
        assert!(previous.full);
        assert_eq!(s.current.income, dec!(4));
        assert_eq!(s.current.contribution, dec!(200));
        assert_eq!(s.previous.income, dec!(12));
        assert_eq!(s.previous.contribution, dec!(100));
    }

    #[test]
    fn the_cdi_runs_in_the_same_window_up_to_the_last_published_rate() {
        // Taxas fictícias, em % ao dia. A de cada data rende dela para o dia
        // útil seguinte: a de 25/11 (hoje) ainda não conta.
        let cdi = [
            (date!(2026 - 09 - 29), dec!(0.06)),
            (date!(2026 - 10 - 15), dec!(0.05)),
            (date!(2026 - 10 - 30), dec!(0.05)),
            (date!(2026 - 11 - 03), dec!(0.05)),
            (date!(2026 - 11 - 04), dec!(0.04)),
            (date!(2026 - 11 - 24), dec!(0.05)),
            (date!(2026 - 11 - 25), dec!(0.05)),
        ];
        let today = date!(2026 - 11 - 25);
        assert_eq!(cdi_from(&series(), today), Some(date!(2026 - 09 - 30)));
        let s = month_summary(&series(), &cdi, today).unwrap();
        let current = s.current_return.unwrap();
        assert_eq!(
            current.cdi.ret,
            dec!(1.0005) * dec!(1.0004) * dec!(1.0005) - Decimal::ONE
        );
        assert_eq!(current.cdi.as_of, Some(date!(2026 - 11 - 25)));
        // Outubro: de 30/09 a 31/10, a taxa de 29/09 fica de fora.
        let previous = s.previous_return.unwrap();
        assert_eq!(previous.cdi.ret, dec!(1.0005) * dec!(1.0005) - Decimal::ONE);
        assert_eq!(previous.cdi.as_of, Some(date!(2026 - 10 - 31)));

        // CDI ainda sem nenhuma taxa no mês: sem data, para a tela não comparar.
        let late = month_summary(&series(), &cdi[..3], today).unwrap();
        assert_eq!(late.current_return.unwrap().cdi.as_of, None);
        assert_eq!(cdi_from(&[], today), None);
    }

    #[test]
    fn a_series_that_starts_mid_month_has_a_shorter_window() {
        let points = vec![
            point(
                date!(2026 - 10 - 20),
                dec!(1000),
                dec!(1000),
                dec!(0),
                dec!(1),
            ),
            point(
                date!(2026 - 10 - 31),
                dec!(1100),
                dec!(0),
                dec!(0),
                dec!(1.1),
            ),
            point(
                date!(2026 - 11 - 02),
                dec!(1100),
                dec!(0),
                dec!(0),
                dec!(1.1),
            ),
        ];
        let s = month_summary(&points, &[], date!(2026 - 11 - 02)).unwrap();
        let previous = s.previous_return.unwrap();
        assert!(!previous.full);
        assert_eq!(previous.from, date!(2026 - 10 - 20));
        assert_eq!(previous.ret, dec!(0.1));
        assert_eq!(s.current_return.unwrap().ret, dec!(0));
    }

    #[test]
    fn a_series_born_this_month_has_no_previous_month() {
        let points = vec![
            point(
                date!(2026 - 11 - 03),
                dec!(1000),
                dec!(1000),
                dec!(0),
                dec!(1),
            ),
            point(
                date!(2026 - 11 - 25),
                dec!(1050),
                dec!(0),
                dec!(2),
                dec!(1.05),
            ),
        ];
        assert_eq!(
            cdi_from(&points, date!(2026 - 11 - 25)),
            Some(date!(2026 - 11 - 03))
        );
        let s = month_summary(&points, &[], date!(2026 - 11 - 25)).unwrap();
        assert_eq!(s.previous_month_end, None);
        assert_eq!(s.previous_return, None);
        assert_eq!(s.previous, MonthTotals::default());
        let current = s.current_return.unwrap();
        assert!(!current.full);
        assert_eq!(current.ret, dec!(0.05));
    }

    #[test]
    fn a_single_day_has_no_return_to_measure() {
        let points = vec![point(
            date!(2026 - 11 - 25),
            dec!(1000),
            dec!(1000),
            dec!(0),
            dec!(1),
        )];
        let s = month_summary(&points, &[], date!(2026 - 11 - 25)).unwrap();
        assert_eq!(s.current_return, None);
        assert_eq!(s.current.contribution, dec!(1000));
        assert_eq!(month_summary(&[], &[], date!(2026 - 11 - 25)), None);
    }

    #[test]
    fn january_looks_back_to_december_and_november() {
        let points = vec![
            point(
                date!(2026 - 11 - 28),
                dec!(1000),
                dec!(1000),
                dec!(0),
                dec!(1),
            ),
            point(
                date!(2026 - 12 - 30),
                dec!(1020),
                dec!(0),
                dec!(3),
                dec!(1.02),
            ),
            point(
                date!(2027 - 01 - 15),
                dec!(1071),
                dec!(0),
                dec!(1),
                dec!(1.071),
            ),
        ];
        let s = month_summary(&points, &[], date!(2027 - 01 - 15)).unwrap();
        assert_eq!(s.previous_month_end.unwrap().date, date!(2026 - 12 - 30));
        assert_eq!(s.current_return.unwrap().ret, dec!(0.05));
        assert_eq!(s.previous_return.unwrap().ret, dec!(0.02));
        assert_eq!(s.previous.income, dec!(3));
    }

    fn position(by_value: bool, price: Option<Decimal>) -> Position {
        Position {
            asset_id: Uuid::nil(),
            by_value,
            quantity: dec!(10),
            unit_price: price,
        }
    }

    /// A referência sem negócio depois da foto, com a quantidade de agora.
    fn reference(
        position: Option<&Position>,
        snapshot_date: Date,
        price_date: Date,
        today: Date,
    ) -> Option<DayReference> {
        day_reference(
            position,
            snapshot_date,
            price_date,
            today,
            dec!(10),
            DayTrades::default(),
        )
    }

    fn entry(kind: Kind, day: Date, quantity: Decimal, price: Option<Decimal>) -> Entry {
        Entry {
            kind,
            trade_date: day,
            seq: 1,
            quantity,
            unit_price: price,
            fees: Decimal::ZERO,
            fx_rate: Decimal::ONE,
        }
    }

    #[test]
    fn day_reference_is_the_price_of_the_previous_snapshot() {
        let p = position(false, Some(dec!(10.5)));
        let r = reference(
            Some(&p),
            date!(2026 - 11 - 24),
            date!(2026 - 11 - 25),
            date!(2026 - 11 - 25),
        )
        .unwrap();
        assert_eq!(r.previous_close, Some(dec!(10.5)));
        assert_eq!(r.date, date!(2026 - 11 - 24));
        assert_eq!(r.previous_quantity, dec!(10));
        assert_eq!((r.bought, r.sold), (dec!(0), dec!(0)));
        // Fim de semana: a cotação é de sexta, a referência é a quinta.
        assert!(reference(
            Some(&p),
            date!(2026 - 11 - 19),
            date!(2026 - 11 - 20),
            date!(2026 - 11 - 22)
        )
        .is_some());
    }

    #[test]
    fn day_reference_refuses_what_would_measure_something_else() {
        let today = date!(2026 - 11 - 25);
        let ok = position(false, Some(dec!(10)));
        // Sem posição na foto, por valor, sem preço, preço zero (e sem negócio).
        assert!(reference(None, date!(2026 - 11 - 24), today, today).is_none());
        assert!(reference(
            Some(&position(true, Some(dec!(10)))),
            date!(2026 - 11 - 24),
            today,
            today
        )
        .is_none());
        assert!(reference(
            Some(&position(false, None)),
            date!(2026 - 11 - 24),
            today,
            today
        )
        .is_none());
        assert!(reference(
            Some(&position(false, Some(dec!(0)))),
            date!(2026 - 11 - 24),
            today,
            today
        )
        .is_none());
        // A foto não é anterior à cotação.
        assert!(reference(Some(&ok), today, today, today).is_none());
        // Foto longe demais; cotação velha.
        assert!(reference(Some(&ok), date!(2026 - 11 - 10), today, today).is_none());
        assert!(reference(
            Some(&ok),
            date!(2026 - 11 - 14),
            date!(2026 - 11 - 15),
            today
        )
        .is_none());
        // Por valor na foto continua de fora, mesmo com negócio depois.
        let bought = DayTrades {
            quantity: dec!(1),
            bought: dec!(10),
            sold: dec!(0),
        };
        assert!(day_reference(
            Some(&position(true, Some(dec!(10)))),
            date!(2026 - 11 - 24),
            today,
            today,
            dec!(11),
            bought
        )
        .is_none());
    }

    #[test]
    fn trades_after_the_close_split_quantity_from_money() {
        let close = date!(2026 - 11 - 24);
        let today = date!(2026 - 11 - 25);
        let mut buy = entry(Kind::Buy, today, dec!(5), Some(dec!(10.4)));
        buy.fees = dec!(1.2);
        let mut sell = entry(Kind::Sell, today, dec!(2), Some(dec!(11)));
        sell.fees = dec!(0.5);
        let entries = [
            // Antes ou no dia da foto: já está nela.
            entry(Kind::Buy, close, dec!(100), Some(dec!(9))),
            buy,
            sell,
            entry(Kind::Bonus, today, dec!(1), Some(dec!(3))),
            entry(Kind::Split, today, dec!(4), None),
            entry(Kind::ReverseSplit, today, dec!(3), None),
            // Saldo inicial, ajuste e amortização: nem quantidade nem dinheiro.
            entry(Kind::Opening, today, dec!(7), Some(dec!(8))),
            entry(Kind::Adjustment, today, dec!(-1), None),
            entry(Kind::Amortization, today, dec!(10), Some(dec!(0.3))),
        ];
        let trades = day_trades(&entries, close);
        // +5 −2 +1 +4 −3
        assert_eq!(trades.quantity, dec!(5));
        assert_eq!(trades.bought, dec!(53.20));
        assert_eq!(trades.sold, dec!(21.50));
        assert_eq!(day_trades(&entries, today), DayTrades::default());
    }

    #[test]
    fn foreign_trades_are_in_reais() {
        let close = date!(2026 - 11 - 24);
        let mut buy = entry(Kind::Buy, date!(2026 - 11 - 25), dec!(2), Some(dec!(100)));
        buy.fees = dec!(1);
        buy.fx_rate = dec!(5.5);
        let mut sell = entry(Kind::Sell, date!(2026 - 11 - 25), dec!(1), Some(dec!(101)));
        sell.fx_rate = dec!(5.5);
        let trades = day_trades(&[buy, sell], close);
        assert_eq!(trades.bought, dec!(1105.50));
        assert_eq!(trades.sold, dec!(555.50));
    }

    #[test]
    fn day_reference_carries_what_the_trades_changed() {
        let close = date!(2026 - 11 - 24);
        let today = date!(2026 - 11 - 25);
        let p = position(false, Some(dec!(10)));
        // Tinha 10, comprou 5 hoje: no fechamento eram 10.
        let trades = DayTrades {
            quantity: dec!(5),
            bought: dec!(52),
            sold: dec!(0),
        };
        let r = day_reference(Some(&p), close, today, today, dec!(15), trades).unwrap();
        assert_eq!(r.previous_close, Some(dec!(10)));
        assert_eq!(r.previous_quantity, dec!(10));
        assert_eq!(r.bought, dec!(52));
        // Ativo que não estava na foto e foi comprado hoje: entra sem fechamento.
        let new = day_reference(None, close, today, today, dec!(5), trades).unwrap();
        assert_eq!(new.previous_close, None);
        assert_eq!(new.previous_quantity, dec!(0));
        // Na foto sem preço, com venda depois: entra, também sem fechamento.
        let sold = DayTrades {
            quantity: dec!(-2),
            bought: dec!(0),
            sold: dec!(20),
        };
        let unpriced = position(false, None);
        let r = day_reference(Some(&unpriced), close, today, today, dec!(8), sold).unwrap();
        assert_eq!(r.previous_close, None);
        assert_eq!(r.previous_quantity, dec!(10));
    }

    const CLOSE: Date = date!(2026 - 11 - 24);
    const TODAY: Date = date!(2026 - 11 - 25);

    fn quote(day: Date, market: Market) -> QuoteDay {
        QuoteDay {
            day,
            market,
            held: true,
        }
    }

    fn session(day: Date) -> ShownDay {
        ShownDay {
            day,
            own_hours: false,
        }
    }

    /// O dia de um papel da B3 com preço de hoje.
    fn move_of(quantity: Decimal, price: Decimal, reference: &DayReference) -> Option<DayMove> {
        day_move(
            quote(TODAY, Market::B3),
            session(TODAY),
            quantity,
            price,
            Some(reference),
        )
    }

    fn reference_of(
        close: Option<Decimal>,
        held: Decimal,
        bought: Decimal,
        sold: Decimal,
    ) -> DayReference {
        DayReference {
            previous_close: close,
            date: CLOSE,
            previous_quantity: held,
            bought,
            sold,
        }
    }

    #[test]
    fn the_day_move_follows_the_screen() {
        // Tinha 10 a 10,00; agora 11,00: +10% e R$ 10.
        let up = move_of(
            dec!(10),
            dec!(11),
            &reference_of(Some(dec!(10)), dec!(10), dec!(0), dec!(0)),
        )
        .unwrap();
        assert_eq!(up.change, Some(dec!(0.1)));
        assert_eq!((up.delta, up.base), (dec!(10), dec!(100)));
        assert_eq!((up.since, up.timing), (Some(CLOSE), Timing::Day));
        // Comprou 5 hoje a 10,80 (+ R$ 1 de taxa): ganha a partir do preço pago.
        let bought = move_of(
            dec!(15),
            dec!(11),
            &reference_of(Some(dec!(10)), dec!(10), dec!(55), dec!(0)),
        )
        .unwrap();
        assert_eq!((bought.delta, bought.base), (dec!(10), dec!(155)));
        assert_eq!(bought.change, Some(dec!(0.1)));
        // Vendeu tudo por R$ 104: realiza até o preço de venda, sem variação.
        let sold = move_of(
            dec!(0),
            dec!(11),
            &reference_of(Some(dec!(10)), dec!(10), dec!(0), dec!(104)),
        )
        .unwrap();
        assert_eq!(sold.delta, dec!(4));
        assert_eq!(sold.change, None);
        // Primeira compra hoje: só o negócio; o saldo de hoje vale o preço de agora.
        let first = move_of(
            dec!(2),
            dec!(11),
            &reference_of(None, dec!(0), dec!(21), dec!(0)),
        )
        .unwrap();
        assert_eq!(
            (first.delta, first.base, first.change),
            (dec!(1), dec!(21), None)
        );
        let opening = move_of(
            dec!(7),
            dec!(11),
            &reference_of(None, dec!(5), dec!(21), dec!(0)),
        )
        .unwrap();
        assert_eq!((opening.delta, opening.base), (dec!(1), dec!(76)));
        // Nada no fechamento e nada comprado: nada a medir.
        assert_eq!(
            move_of(
                dec!(0),
                dec!(11),
                &reference_of(None, dec!(0), dec!(0), dec!(5))
            ),
            None
        );
    }

    #[test]
    fn the_day_total_sums_and_takes_the_newest_close() {
        assert_eq!(day_total(&[]), None);
        let a = move_of(
            dec!(10),
            dec!(11),
            &reference_of(Some(dec!(10)), dec!(10), dec!(0), dec!(0)),
        )
        .unwrap();
        let mut b_ref = reference_of(Some(dec!(20)), dec!(5), dec!(0), dec!(0));
        b_ref.date = date!(2026 - 11 - 23);
        let b = move_of(dec!(5), dec!(19), &b_ref).unwrap();
        let total = day_total(&[a, b]).unwrap();
        assert_eq!(
            (total.delta, total.base, total.count),
            (dec!(5), dec!(200), 2)
        );
        assert_eq!(total.since, date!(2026 - 11 - 24));
        assert_eq!(total.change(), dec!(0.025));
        let empty = DayTotal {
            delta: dec!(1),
            base: dec!(0),
            count: 1,
            since: total.since,
        };
        assert_eq!(empty.change(), Decimal::ZERO);
    }

    #[test]
    fn the_close_of_a_snapshot_is_the_last_day_with_a_new_price() {
        let sunday = date!(2026 - 12 - 20);
        let friday = date!(2026 - 12 - 18);
        for market in [Market::B3, Market::Treasury, Market::Us, Market::UsTreasury] {
            assert_eq!(closing_day(sunday, market), friday, "{market:?}");
            assert_eq!(closing_day(friday, market), friday, "{market:?}");
        }
        // Cripto negocia todo dia: o fechamento de domingo é de domingo.
        assert_eq!(closing_day(sunday, Market::Crypto), sunday);
        // Domingo depois do Natal: a B3 não abriu em 24 nem em 25/12; o Tesouro
        // publica no dia 24, que é dia de banco.
        let after_christmas = date!(2026 - 12 - 27);
        assert_eq!(
            closing_day(after_christmas, Market::B3),
            date!(2026 - 12 - 23)
        );
        assert_eq!(
            closing_day(after_christmas, Market::Treasury),
            date!(2026 - 12 - 24)
        );
        // Terça de Carnaval: a foto dela guarda o fechamento de sexta.
        assert_eq!(
            closing_day(date!(2026 - 02 - 17), Market::B3),
            date!(2026 - 02 - 13)
        );
    }

    #[test]
    fn the_shown_day_comes_from_the_b3_quotes() {
        let friday = date!(2026 - 12 - 18);
        let saturday = date!(2026 - 12 - 19);
        assert_eq!(shown_day(&[]), None);
        // Sábado: a cripto já andou, e o dia continua sendo o do pregão.
        assert_eq!(
            shown_day(&[
                quote(saturday, Market::Crypto),
                quote(friday, Market::B3),
                quote(friday - Duration::days(3), Market::B3),
            ]),
            Some(session(friday))
        );
        // Sem papel da B3, vale a cotação mais nova que houver.
        let own_hours = Some(ShownDay {
            day: saturday,
            own_hours: true,
        });
        assert_eq!(
            shown_day(&[quote(saturday, Market::Crypto), quote(friday, Market::Us)]),
            own_hours
        );
        // O papel da B3 cadastrado e ainda sem cotas não decide.
        let unheld = QuoteDay {
            held: false,
            ..quote(friday, Market::B3)
        };
        assert_eq!(
            shown_day(&[quote(saturday, Market::Crypto), unheld]),
            own_hours
        );
        // Vendeu tudo: vale o que houver.
        assert_eq!(shown_day(&[unheld]), Some(session(friday)));
    }

    #[test]
    fn who_did_not_trade_on_the_day_stands_still() {
        let reference = reference_of(Some(dec!(10)), dec!(10), dec!(0), dec!(0));
        let on = |quote: QuoteDay, reference: Option<&DayReference>| {
            day_move(quote, session(TODAY), dec!(10), dec!(11), reference)
        };
        // A cotação é de ontem: a variação que ela guarda não é a de hoje.
        let still = on(quote(CLOSE, Market::B3), Some(&reference)).unwrap();
        assert_eq!(
            still,
            DayMove {
                timing: Timing::Stale,
                market: Market::B3,
                change: None,
                delta: dec!(0),
                base: dec!(110),
                since: None,
            }
        );
        // Papel dos EUA com preço de ontem também está parado.
        let abroad = on(quote(CLOSE, Market::Us), Some(&reference)).unwrap();
        assert_eq!(abroad.timing, Timing::Stale);
        // O título público chega um dia depois: entra, com o dia dele.
        let title = on(quote(CLOSE, Market::Treasury), Some(&reference)).unwrap();
        assert_eq!((title.timing, title.delta), (Timing::Own, dec!(10)));
        // Com o preço velho demais (sem referência), o título fica parado.
        let late = on(quote(CLOSE, Market::Treasury), None).unwrap();
        assert_eq!((late.timing, late.base), (Timing::Stale, dec!(110)));
        // Sem referência, o papel com preço do dia fica fora da conta.
        assert_eq!(on(quote(TODAY, Market::B3), None), None);
        // Sem cotas, o parado não pesa.
        assert_eq!(
            day_move(
                quote(CLOSE, Market::B3),
                session(TODAY),
                dec!(0),
                dec!(11),
                None
            ),
            None
        );
        // A soma: R$ 10 do título sobre 100 dele e 110 do parado.
        let total = day_total(&[still, title]).unwrap();
        assert_eq!(
            (total.delta, total.base, total.count, total.since),
            (dec!(10), dec!(210), 1, CLOSE)
        );
        assert_eq!(day_total(&[still]), None);
    }

    #[test]
    fn a_later_price_counts_in_the_sum_and_not_in_the_ranking() {
        let friday = date!(2026 - 12 - 18);
        let thursday = date!(2026 - 12 - 17);
        let since = |date: Date| DayReference {
            date,
            ..reference_of(Some(dec!(10)), dec!(10), dec!(0), dec!(0))
        };
        let on = |quote: QuoteDay, reference: DayReference| {
            day_move(quote, session(friday), dec!(10), dec!(11), Some(&reference)).unwrap()
        };
        let paper = on(quote(friday, Market::B3), since(thursday));
        let crypto = on(quote(date!(2026 - 12 - 19), Market::Crypto), since(friday));
        assert_eq!((paper.timing, crypto.timing), (Timing::Day, Timing::Own));
        // O pregão de sexta se mede contra quinta, e não contra a sexta da cripto.
        let total = day_total(&[crypto, paper]).unwrap();
        assert_eq!((total.delta, total.since), (dec!(20), thursday));
        assert_eq!(day_total(&[crypto]).unwrap().since, friday);
        // Com a cripto no mesmo dia do pregão, ela se mede contra a véspera, e o papel,
        // contra o pregão anterior, dias antes: o que se escreve é o do papel.
        let same_day = on(quote(friday, Market::Crypto), since(thursday));
        let earlier = friday - Duration::days(3);
        let paper = on(quote(friday, Market::B3), since(earlier));
        assert_eq!(same_day.timing, Timing::Day);
        assert_eq!(day_total(&[same_day, paper]).unwrap().since, earlier);
        let moves = [("BTC", crypto), ("UP3", paper)];
        let top = top_moves(&moves, 5);
        assert_eq!(top.gainers.len(), 1);
        assert_eq!(top.gainers[0].0, "UP3");
    }

    #[test]
    fn top_moves_order_and_drop_what_shows_as_zero() {
        let at = |close: Decimal, now: Decimal| {
            move_of(
                dec!(10),
                now,
                &reference_of(Some(close), dec!(10), dec!(0), dec!(0)),
            )
            .unwrap()
        };
        let moves = vec![
            ("UP3", at(dec!(10), dec!(11))),
            ("DN3", at(dec!(20), dec!(19))),
            // +0,04% aparece como 0,0%; +0,05% já é 0,1%; −0,05% ainda é 0,0%.
            ("FL3", at(dec!(100), dec!(100.04))),
            ("HF3", at(dec!(100), dec!(100.05))),
            ("NH3", at(dec!(100), dec!(99.95))),
            ("BG3", at(dec!(10), dec!(13))),
            (
                "SD3",
                move_of(
                    dec!(0),
                    dec!(11),
                    &reference_of(Some(dec!(10)), dec!(10), dec!(0), dec!(104)),
                )
                .unwrap(),
            ),
        ];
        fn names(list: Vec<&(&'static str, DayMove)>) -> Vec<&'static str> {
            list.into_iter().map(|m| m.0).collect()
        }
        let top = top_moves(&moves, 5);
        assert_eq!(names(top.gainers), vec!["BG3", "UP3", "HF3"]);
        assert_eq!(names(top.losers), vec!["DN3"]);
        let top = top_moves(&moves, 1);
        assert_eq!(names(top.gainers), vec!["BG3"]);
        assert_eq!(names(top.losers), vec!["DN3"]);
        let top = top_moves(&moves, 0);
        assert!(top.gainers.is_empty() && top.losers.is_empty());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(200))]

        /// O total de cada mês é a soma dos dias daquele mês (nada some nem conta
        /// em dobro), venha a data de onde vier.
        #[test]
        fn month_totals_partition_the_series(
            flows in proptest::collection::vec((-500i64..2000, 0i64..100), 1..60),
        ) {
            let start = date!(2026 - 09 - 20);
            let mut quota = dec!(1);
            let points: Vec<DayPoint> = flows
                .iter()
                .enumerate()
                .map(|(i, (flow, income))| {
                    quota += dec!(0.001);
                    point(start + Duration::days(i as i64), dec!(1000), Decimal::from(*flow), Decimal::from(*income), quota)
                })
                .collect();
            let today = points.last().unwrap().date;
            let s = month_summary(&points, &[], today).unwrap();
            let (year, month) = (today.year(), u8::from(today.month()));
            let key = |p: &DayPoint| (p.date.year(), u8::from(p.date.month()));
            let previous_key = if month == 1 { (year - 1, 12) } else { (year, month - 1) };
            let sum = |wanted: (i32, u8), pick: fn(&DayPoint) -> Decimal| -> Decimal {
                points.iter().filter(|p| key(p) == wanted).map(pick).sum()
            };
            prop_assert_eq!(s.current.income, sum((year, month), |p| p.income));
            prop_assert_eq!(s.current.contribution, sum((year, month), |p| p.net_flow));
            prop_assert_eq!(s.previous.income, sum(previous_key, |p| p.income));
            prop_assert_eq!(s.previous.contribution, sum(previous_key, |p| p.net_flow));
            if let Some(r) = s.current_return {
                prop_assert!(r.from < r.to);
            }
            if let Some(r) = s.previous_return {
                prop_assert!(r.from < r.to);
            }
        }

        /// A conta que a tela faz com a referência (valor de agora − valor no
        /// fechamento − comprado + vendido) é a variação do preço nas cotas que
        /// já havia mais o ganho de cada negócio contra o próprio preço, menos
        /// as taxas: a compra do dia não ganha o pulo desde o fechamento.
        #[test]
        fn the_day_result_charges_each_trade_its_own_price(
            held in 0i64..500,
            close in 1i64..10_000,
            now in 1i64..10_000,
            trades in proptest::collection::vec((any::<bool>(), 1i64..50, 1i64..10_000, 0i64..500), 0..8),
        ) {
            let day = date!(2026 - 11 - 25);
            let cents = |v: i64| Decimal::new(v, 2);
            let (close, now) = (cents(close), cents(now));
            let mut quantity = Decimal::from(held);
            let mut entries = Vec::new();
            let mut expected = Decimal::from(held) * (now - close);
            for (buy, q, price, fees) in trades {
                let (q, price, fees) = (Decimal::from(q), cents(price), cents(fees));
                // Venda só do que há.
                if !buy && q > quantity {
                    continue;
                }
                let mut e = entry(if buy { Kind::Buy } else { Kind::Sell }, day, q, Some(price));
                e.fees = fees;
                if buy {
                    quantity += q;
                    expected += q * (now - price) - fees;
                } else {
                    quantity -= q;
                    // Venda com taxa maior que o valor rende zero, nunca negativo.
                    expected += (q * price - fees).max(Decimal::ZERO) - q * now;
                }
                entries.push(e);
            }
            let p = Position { asset_id: Uuid::nil(), by_value: false, quantity: Decimal::from(held), unit_price: Some(close) };
            let t = day_trades(&entries, day - Duration::days(1));
            if let Some(r) = day_reference(Some(&p), day - Duration::days(1), day, day, quantity, t) {
                prop_assert_eq!(r.previous_quantity, Decimal::from(held));
                let result = quantity * now - r.previous_quantity * r.previous_close.unwrap_or(now) - r.bought + r.sold;
                prop_assert_eq!(result, expected);
            } else {
                prop_assert!(false, "com preço na foto há referência");
            }
        }

        /// Sem foto anterior à cotação, nunca há referência.
        #[test]
        fn no_reference_unless_the_snapshot_precedes_the_price(gap in -10i64..15, stale in 0i64..10) {
            let price_date = date!(2026 - 11 - 20);
            let snapshot_date = price_date - Duration::days(gap);
            let today = price_date + Duration::days(stale);
            let p = position(false, Some(dec!(10)));
            let r = reference(Some(&p), snapshot_date, price_date, today);
            if !(1..=MAX_REFERENCE_GAP_DAYS).contains(&gap) || stale > MAX_STALE_PRICE_DAYS {
                prop_assert!(r.is_none());
            } else {
                prop_assert!(r.is_some());
            }
        }
    }
}
