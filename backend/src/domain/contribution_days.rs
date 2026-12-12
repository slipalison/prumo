//! Carteira › Aportes: os aportes lidos do livro de lançamentos. Regra pura,
//! sem banco; o contrato está em `docs/api.md` ("Aportes do livro").
//!
//! - **Aporte** = as compras (`buy`, com as taxas, no câmbio do lançamento) de
//!   **um dia numa carteira**. Em "Todas", cada dia em cada carteira conta
//!   separado: a contagem de "Todas" é a soma das contagens das carteiras.
//! - **Retirada** = venda, resgate e amortização: entram no aporte líquido,
//!   nunca na média. A venda no mesmo dia de uma compra não desconta o aporte
//!   (o aporte leva a marca "com venda no dia"); o dia só com retirada é uma
//!   retirada, não um aporte.
//! - **Fora das contas**: saldo inicial (`opening`), transferência entre
//!   carteiras, desdobramento, grupamento, bonificação, ajuste e o livro de
//!   ativo removido (`asset_id` nulo), como no Desempenho.
//! - Os filtros de classe, ativo (pelo símbolo ou pelo id) e origem valem
//!   para os **lançamentos**; o aporte é o que sobra do dia. O filtro de
//!   valor vale para o **aporte** (o dia), depois dos outros, e com ele o dia
//!   só com retirada sai.
//! - Os períodos contam **meses de calendário**: "12 meses" é o mês de hoje e
//!   os 11 antes, como a Renda.

use std::collections::{BTreeMap, BTreeSet};

use rust_decimal::Decimal;
use time::{Date, Duration, Month};
use uuid::Uuid;

use super::allocation::round_cents;
use super::asset_class::{AssetClass, UnitKind};
use super::income::YearMonth;
use super::ledger::Kind;
use super::portfolio::PortfolioId;

/// De onde veio o lançamento, como a página o mostra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    /// Importação das negociações da B3.
    B3,
    /// Lançado à mão (e o que a migração 0010 trouxe de antes do livro).
    Manual,
    /// Registrado no Aportar.
    Aportar,
}

impl Origin {
    pub const ALL: [Origin; 3] = [Origin::B3, Origin::Manual, Origin::Aportar];

    pub fn as_str(self) -> &'static str {
        match self {
            Origin::B3 => "b3",
            Origin::Manual => "manual",
            Origin::Aportar => "aportar",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Origin::ALL.into_iter().find(|o| o.as_str() == text)
    }
}

/// O papel do lançamento nesta página.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Compra: é o aporte.
    Buy,
    /// Venda ou resgate: retirada.
    Withdrawal,
    /// Amortização: retirada (devolução de capital).
    Amortization,
    /// Saldo inicial: fora das contas, num bloco próprio.
    Opening,
    /// Uma perna de transferência entre carteiras: fora das contas.
    Transfer,
    /// Desdobramento, grupamento, bonificação e ajuste: fora, e fora da lista.
    Outside,
}

impl Role {
    pub fn of(kind: Kind) -> Self {
        match kind {
            Kind::Buy => Role::Buy,
            Kind::Sell | Kind::Redemption => Role::Withdrawal,
            Kind::Amortization => Role::Amortization,
            Kind::Opening => Role::Opening,
            Kind::TransferIn | Kind::TransferOut => Role::Transfer,
            Kind::Split | Kind::ReverseSplit | Kind::Bonus | Kind::Adjustment => Role::Outside,
        }
    }

    /// Dinheiro que entrou ou saiu: compra e retiradas.
    pub fn is_flow(self) -> bool {
        matches!(self, Role::Buy | Role::Withdrawal | Role::Amortization)
    }
}

/// Um lançamento do livro, com o que a página precisa do ativo.
#[derive(Debug, Clone, PartialEq)]
pub struct BookEntry {
    pub id: Uuid,
    pub portfolio_id: PortfolioId,
    /// Ordem de entrada no livro.
    pub seq: i64,
    /// `None`: o ativo foi removido (o livro dele fica fora, como no Desempenho).
    pub asset_id: Option<Uuid>,
    pub symbol: Option<String>,
    pub display_name: String,
    pub asset_class: AssetClass,
    pub listed_on_b3: bool,
    pub treasury: bool,
    pub kind: Kind,
    pub trade_date: Date,
    pub quantity: Decimal,
    /// Na moeda original.
    pub unit_price: Option<Decimal>,
    /// Na moeda original.
    pub fees: Decimal,
    pub currency: String,
    /// Reais por unidade da moeda; `None` em reais.
    pub fx_rate: Option<Decimal>,
    pub origin: Origin,
    /// Lançado à mão ou pelo Aportar e depois casado com a linha da B3.
    pub matched_b3: bool,
    /// O registro do Aportar que gravou a compra.
    pub contribution_id: Option<Uuid>,
    pub transfer_id: Option<Uuid>,
}

/// Como juntar o mesmo ativo: pelo símbolo (o mesmo papel em duas carteiras
/// conta junto, em "Todas") ou, sem símbolo, pelo id do ativo.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AssetKey {
    Symbol(AssetClass, String),
    Id(Uuid),
}

impl BookEntry {
    pub fn role(&self) -> Role {
        Role::of(self.kind)
    }

    /// O livro de um ativo removido.
    pub fn removed(&self) -> bool {
        self.asset_id.is_none()
    }

    pub fn unit(&self) -> UnitKind {
        self.asset_class
            .market_of(self.listed_on_b3, self.treasury)
            .unit_kind()
    }

    fn fx(&self) -> Decimal {
        self.fx_rate.unwrap_or(Decimal::ONE)
    }

    /// As taxas em reais.
    pub fn fees_brl(&self) -> Decimal {
        self.fees * self.fx()
    }

    /// O dinheiro do lançamento em reais, com o sinal do caminho: a compra
    /// (`(quantidade × preço + taxas) × câmbio`), o saldo inicial e a perna
    /// que entra são positivos; a venda e o resgate
    /// (`(quantidade × preço − taxas) × câmbio`), a amortização
    /// (`quantidade × preço × câmbio`) e a perna que sai, negativos. `None`
    /// sem dinheiro (evento societário, ajuste) ou sem preço (saldo inicial e
    /// transferência de custo desconhecido).
    pub fn value(&self) -> Option<Decimal> {
        let price = self.unit_price?;
        let gross = self.quantity * price * self.fx();
        match self.kind {
            Kind::Buy => Some(gross + self.fees_brl()),
            Kind::Sell | Kind::Redemption => Some(-(gross - self.fees_brl())),
            Kind::Amortization | Kind::TransferOut => Some(-gross),
            Kind::Opening | Kind::TransferIn => Some(gross),
            Kind::Split | Kind::ReverseSplit | Kind::Bonus | Kind::Adjustment => None,
        }
    }

    /// O mesmo ativo, para juntar.
    pub fn asset_key(&self) -> AssetKey {
        match (&self.symbol, self.asset_id) {
            (Some(symbol), _) => AssetKey::Symbol(self.asset_class, symbol.clone()),
            (None, Some(id)) => AssetKey::Id(id),
            (None, None) => AssetKey::Id(self.id),
        }
    }
}

// ------------------------------------------------------------- filtros --

/// Os filtros que valem para os lançamentos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemFilter {
    pub asset_class: Option<AssetClass>,
    /// Em maiúsculas. Em "Todas", junta o mesmo símbolo das carteiras.
    pub symbol: Option<String>,
    /// Um ativo pelo id: o caminho do ativo sem símbolo (CDB, título por
    /// valor), que o filtro de símbolo não alcança.
    pub asset_id: Option<Uuid>,
    /// `None`: todas as origens.
    pub origins: Option<BTreeSet<Origin>>,
}

impl ItemFilter {
    pub fn keeps(&self, entry: &BookEntry) -> bool {
        self.asset_class.is_none_or(|c| c == entry.asset_class)
            && self
                .symbol
                .as_deref()
                .is_none_or(|s| entry.symbol.as_deref() == Some(s))
            && self.asset_id.is_none_or(|id| entry.asset_id == Some(id))
            && self
                .origins
                .as_ref()
                .is_none_or(|o| o.contains(&entry.origin))
    }

    pub fn is_empty(&self) -> bool {
        self.asset_class.is_none()
            && self.symbol.is_none()
            && self.asset_id.is_none()
            && self.origins.is_none()
    }

    /// Sem classe nem ativo: a base do explorador ("Para onde foi"), de onde
    /// esses filtros saem.
    pub fn without_asset(&self) -> Self {
        Self {
            asset_class: None,
            symbol: None,
            asset_id: None,
            origins: self.origins.clone(),
        }
    }

    /// Sem origem: a base da contagem dos chips de origem.
    pub fn without_origin(&self) -> Self {
        Self {
            origins: None,
            ..self.clone()
        }
    }
}

/// O filtro de valor do aporte (as pontas entram).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ValueRange {
    pub min: Option<Decimal>,
    pub max: Option<Decimal>,
}

impl ValueRange {
    pub fn is_empty(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }

    /// O dia passa: sem filtro, qualquer um; com filtro, só o aporte (dia com
    /// compra) cujo valor cabe na faixa.
    pub fn keeps(&self, day: &FlowDay<'_>) -> bool {
        if self.is_empty() {
            return true;
        }
        let value = round_cents(day.bought);
        day.is_contribution()
            && self.min.is_none_or(|m| value >= m)
            && self.max.is_none_or(|m| value <= m)
    }
}

/// Os filtros da página.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    pub items: ItemFilter,
    pub value: ValueRange,
}

impl Filters {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.value.is_empty()
    }

    /// Os mesmos filtros, sem classe e ativo.
    pub fn without_asset(&self) -> Self {
        Self {
            items: self.items.without_asset(),
            value: self.value,
        }
    }
}

// ---------------------------------------------------------- os aportes --

/// O dinheiro de um dia numa carteira, depois dos filtros de lançamento.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowDay<'a> {
    pub date: Date,
    pub portfolio_id: PortfolioId,
    /// Compras, depois as retiradas, cada grupo do maior valor para o menor.
    pub items: Vec<&'a BookEntry>,
    /// As compras, com as taxas.
    pub bought: Decimal,
    /// Vendas, resgates e amortizações, positivo.
    pub withdrawn: Decimal,
    /// As taxas das compras.
    pub fees: Decimal,
}

impl FlowDay<'_> {
    /// Teve compra: é um aporte.
    pub fn is_contribution(&self) -> bool {
        self.items.iter().any(|e| e.role() == Role::Buy)
    }

    /// Aporte com venda ou resgate no mesmo dia.
    pub fn sold_same_day(&self) -> bool {
        self.is_contribution() && self.items.iter().any(|e| e.role() == Role::Withdrawal)
    }

    pub fn net(&self) -> Decimal {
        self.bought - self.withdrawn
    }

    pub fn month(&self) -> YearMonth {
        YearMonth::of(self.date)
    }

    fn buys(&self) -> impl Iterator<Item = &&BookEntry> {
        self.items.iter().filter(|e| e.role() == Role::Buy)
    }
}

/// Compras primeiro, cada grupo do maior valor para o menor; o empate na
/// ordem do livro.
fn item_order(a: &BookEntry, b: &BookEntry) -> std::cmp::Ordering {
    let group = |e: &BookEntry| u8::from(e.role() != Role::Buy);
    let size = |e: &BookEntry| e.value().map_or(Decimal::ZERO, |v| v.abs());
    group(a)
        .cmp(&group(b))
        .then_with(|| size(b).cmp(&size(a)))
        .then_with(|| a.seq.cmp(&b.seq))
}

/// Os dias com dinheiro (compra ou retirada) do livro, um por dia × carteira,
/// depois dos filtros, do mais velho para o mais novo. Ativo removido fica
/// fora.
pub fn flow_days<'a>(book: &'a [BookEntry], filters: &Filters) -> Vec<FlowDay<'a>> {
    let mut by_day: BTreeMap<(Date, PortfolioId), Vec<&'a BookEntry>> = BTreeMap::new();
    for entry in book {
        if entry.role().is_flow() && !entry.removed() && filters.items.keeps(entry) {
            by_day
                .entry((entry.trade_date, entry.portfolio_id))
                .or_default()
                .push(entry);
        }
    }
    by_day
        .into_iter()
        .map(|((date, portfolio_id), mut items)| {
            items.sort_by(|a, b| item_order(a, b));
            let mut day = FlowDay {
                date,
                portfolio_id,
                items,
                bought: Decimal::ZERO,
                withdrawn: Decimal::ZERO,
                fees: Decimal::ZERO,
            };
            for entry in &day.items {
                let value = entry.value().unwrap_or_default();
                if entry.role() == Role::Buy {
                    day.bought += value;
                    day.fees += entry.fees_brl();
                } else {
                    day.withdrawn -= value;
                }
            }
            day
        })
        .filter(|day| filters.value.keeps(day))
        .collect()
}

// ------------------------------------------------------------ períodos --

/// O período da página.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    /// O mês de hoje.
    Month,
    /// De 1º de janeiro até hoje.
    YearToDate,
    /// O mês de hoje e os 11 antes.
    TwelveMonths,
    TwoYears,
    FiveYears,
    /// Desde o mês da primeira compra ou retirada.
    All,
    /// As datas pedidas (`from`, `to`).
    Custom,
}

impl Period {
    pub const ALL: [Period; 7] = [
        Period::Month,
        Period::YearToDate,
        Period::TwelveMonths,
        Period::TwoYears,
        Period::FiveYears,
        Period::All,
        Period::Custom,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Period::Month => "month",
            Period::YearToDate => "ytd",
            Period::TwelveMonths => "12m",
            Period::TwoYears => "2y",
            Period::FiveYears => "5y",
            Period::All => "all",
            Period::Custom => "custom",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Period::ALL.into_iter().find(|p| p.as_str() == text)
    }

    /// Quantos meses de calendário o período fixo conta.
    fn span(self) -> Option<i32> {
        match self {
            Period::TwelveMonths => Some(12),
            Period::TwoYears => Some(24),
            Period::FiveYears => Some(60),
            _ => None,
        }
    }
}

/// Um trecho de datas, as duas pontas incluídas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub from: Date,
    pub to: Date,
}

impl Window {
    pub fn contains(self, date: Date) -> bool {
        date >= self.from && date <= self.to
    }

    pub fn first_month(self) -> YearMonth {
        YearMonth::of(self.from)
    }

    pub fn last_month(self) -> YearMonth {
        YearMonth::of(self.to)
    }

    /// Os meses de calendário que o trecho toca (o parcial conta inteiro).
    pub fn months(self) -> u32 {
        months_between(self.first_month(), self.last_month())
    }
}

/// Os meses de `first` a `last`, as pontas incluídas (zero se `last` vem antes).
pub fn months_between(first: YearMonth, last: YearMonth) -> u32 {
    let index = |m: YearMonth| m.year * 12 + i32::from(m.month);
    u32::try_from(index(last) - index(first) + 1).unwrap_or(0)
}

fn month_of(month: YearMonth) -> Month {
    Month::try_from(month.month).unwrap_or(Month::January)
}

/// O dia 1 do mês.
pub fn month_start(month: YearMonth) -> Date {
    Date::from_calendar_date(month.year, month_of(month), 1).unwrap_or(Date::MIN)
}

/// O último dia do mês.
pub fn month_end(month: YearMonth) -> Date {
    let last = time::util::days_in_month(month_of(month), month.year);
    Date::from_calendar_date(month.year, month_of(month), last).unwrap_or(Date::MAX)
}

/// A data com o dia limitado ao tamanho do mês (31 → 30, 29/02 → 28/02).
fn clamped(year: i32, month: YearMonth, day: u8) -> Date {
    let month = YearMonth {
        year,
        month: month.month,
    };
    let last = time::util::days_in_month(month_of(month), year);
    Date::from_calendar_date(year, month_of(month), day.min(last)).unwrap_or(Date::MIN)
}

/// O trecho do período que termina hoje. `first_flow` (a primeira compra ou
/// retirada do livro) dá o começo de "Tudo"; sem ela, o mês de hoje.
/// `custom` só vale em [`Period::Custom`].
pub fn window(period: Period, today: Date, custom: Window, first_flow: Option<Date>) -> Window {
    let this_month = YearMonth::of(today);
    let from = match period {
        Period::Month => month_start(this_month),
        Period::YearToDate => month_start(YearMonth {
            year: today.year(),
            month: 1,
        }),
        Period::TwelveMonths | Period::TwoYears | Period::FiveYears => {
            month_start(this_month.shift(1 - period.span().unwrap_or(12)))
        }
        Period::All => month_start(first_flow.map_or(this_month, YearMonth::of)),
        Period::Custom => return custom,
    };
    Window { from, to: today }
}

/// O trecho de comparação: o mesmo trecho logo antes. "Tudo" não tem.
///
/// - 12 meses, 2 e 5 anos: os mesmos meses de calendário antes deles;
/// - Ano atual: o mesmo trecho do ano passado (1º/01 até o mesmo dia);
/// - Mês: os mesmos dias do mês passado;
/// - Datas: o mesmo número de dias logo antes.
pub fn previous(period: Period, window: Window) -> Option<Window> {
    let to_month = window.last_month();
    match period {
        Period::All => None,
        Period::Month => {
            let month = to_month.shift(-1);
            Some(Window {
                from: month_start(month),
                to: clamped(month.year, month, window.to.day()),
            })
        }
        Period::YearToDate => Some(Window {
            from: month_start(YearMonth {
                year: window.from.year() - 1,
                month: 1,
            }),
            to: clamped(window.to.year() - 1, to_month, window.to.day()),
        }),
        Period::TwelveMonths | Period::TwoYears | Period::FiveYears => {
            let span = period.span().unwrap_or(12);
            let first = window.first_month();
            Some(Window {
                from: month_start(first.shift(-span)),
                to: month_end(first.shift(-1)),
            })
        }
        Period::Custom => {
            let days = (window.to - window.from).whole_days() + 1;
            Some(Window {
                from: window.from - Duration::days(days),
                to: window.from - Duration::days(1),
            })
        }
    }
}

/// O livro chega ao começo do trecho de comparação: o mês do primeiro
/// lançamento é o do começo dele ou antes (a mesma regra da Renda).
pub fn covers(first_entry: Option<Date>, previous: Window) -> bool {
    first_entry.is_some_and(|first| YearMonth::of(first) <= previous.first_month())
}

// ------------------------------------------------------------- números --

/// Um aporte num ponto do tempo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub date: Date,
    pub portfolio_id: PortfolioId,
    /// O valor do aporte (as compras do dia), em centavos.
    pub value: Decimal,
}

/// Os números de um trecho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Totals {
    /// Quantos aportes (dias × carteira com compra).
    pub contributions: usize,
    /// Quantas compras (lançamentos).
    pub buys: usize,
    /// Quantos ativos diferentes foram comprados.
    pub assets: usize,
    /// Σ compras com taxas.
    pub bought: Decimal,
    /// Σ taxas das compras.
    pub fees: Decimal,
    /// Σ vendas, resgates e amortizações (positivo).
    pub withdrawn: Decimal,
    /// `bought − withdrawn`: o aporte líquido.
    pub net: Decimal,
    /// Aportado ÷ aportes; `None` sem aporte.
    pub mean: Option<Decimal>,
    pub median: Option<Decimal>,
    /// Aportado ÷ meses do trecho, com os meses sem aporte.
    pub monthly_mean: Decimal,
    pub largest: Option<Point>,
    /// Meses do trecho com pelo menos um aporte.
    pub months_with: u32,
    pub months_total: u32,
}

/// A mediana; a de um número par de valores é a média dos dois do meio.
pub fn median(values: &[Decimal]) -> Option<Decimal> {
    let mut sorted = values.to_vec();
    sorted.sort();
    let n = sorted.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(sorted[n / 2]),
        _ => Some(round_cents(
            (sorted[n / 2 - 1] + sorted[n / 2]) / Decimal::TWO,
        )),
    }
}

fn divide(total: Decimal, count: usize) -> Option<Decimal> {
    (count > 0).then(|| round_cents(total / Decimal::from(count)))
}

/// Os aportes (dias com compra), como pontos.
pub fn points(days: &[&FlowDay<'_>]) -> Vec<Point> {
    days.iter()
        .filter(|d| d.is_contribution())
        .map(|d| Point {
            date: d.date,
            portfolio_id: d.portfolio_id,
            value: round_cents(d.bought),
        })
        .collect()
}

/// Os números de `days` (os dias que já caíram no trecho), no trecho de
/// `months_total` meses.
pub fn totals(days: &[&FlowDay<'_>], months_total: u32) -> Totals {
    let points = points(days);
    let values: Vec<Decimal> = points.iter().map(|p| p.value).collect();
    let bought: Decimal = days.iter().map(|d| d.bought).sum();
    let withdrawn: Decimal = days.iter().map(|d| d.withdrawn).sum();
    let buys: Vec<&&BookEntry> = days.iter().flat_map(|d| d.buys()).collect();
    let assets: BTreeSet<AssetKey> = buys.iter().map(|e| e.asset_key()).collect();
    let months: BTreeSet<YearMonth> = points.iter().map(|p| YearMonth::of(p.date)).collect();
    // O maior; no empate, o mais novo.
    let largest = points.iter().fold(None::<Point>, |best, p| match best {
        Some(b) if b.value > p.value => Some(b),
        _ => Some(*p),
    });
    Totals {
        contributions: points.len(),
        buys: buys.len(),
        assets: assets.len(),
        bought: round_cents(bought),
        fees: round_cents(days.iter().map(|d| d.fees).sum()),
        withdrawn: round_cents(withdrawn),
        net: round_cents(bought - withdrawn),
        mean: divide(bought, points.len()),
        median: median(&values),
        monthly_mean: divide(bought, months_total as usize).unwrap_or_default(),
        largest,
        months_with: u32::try_from(months.len()).unwrap_or(u32::MAX),
        months_total,
    }
}

/// Os meses seguidos com aporte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Streak {
    pub months: u32,
    /// O último mês da sequência; `None` sem sequência.
    pub until: Option<YearMonth>,
}

/// A sequência de meses seguidos com aporte que termina no mês de `end` (o
/// fim do período). Quando esse mês é o de hoje e ainda não teve aporte, ela
/// termina no mês fechado antes dele.
pub fn streak(months_with: &BTreeSet<YearMonth>, end: Date, today: Date) -> Streak {
    let mut last = YearMonth::of(end);
    if !months_with.contains(&last) && last == YearMonth::of(today) {
        last = last.shift(-1);
    }
    let mut count = 0;
    let mut month = last;
    while months_with.contains(&month) {
        count += 1;
        month = month.shift(-1);
    }
    Streak {
        months: count,
        until: (count > 0).then_some(last),
    }
}

/// Um mês da série.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthRow {
    pub month: YearMonth,
    pub bought: Decimal,
    pub withdrawn: Decimal,
    pub net: Decimal,
    /// Quantos aportes no mês.
    pub contributions: usize,
    /// O último dia contado quando o mês não termina dentro da série (o mês
    /// de hoje, ou o fim de um período de datas).
    pub until: Option<Date>,
    /// O aportado de cada classe no mês.
    pub by_class: BTreeMap<AssetClass, Decimal>,
    /// O aportado de cada carteira no mês.
    pub by_portfolio: BTreeMap<PortfolioId, Decimal>,
}

/// Um mês por mês de `first` a `last` (os sem aporte ficam, zerados). `end`
/// é o último dia contado.
pub fn month_rows(
    days: &[&FlowDay<'_>],
    first: YearMonth,
    last: YearMonth,
    end: Date,
) -> Vec<MonthRow> {
    let count = months_between(first, last);
    let mut rows: Vec<MonthRow> = (0..count)
        .map(|i| {
            let month = first.shift(i32::try_from(i).unwrap_or(0));
            MonthRow {
                month,
                bought: Decimal::ZERO,
                withdrawn: Decimal::ZERO,
                net: Decimal::ZERO,
                contributions: 0,
                until: (month == last && end < month_end(month)).then_some(end),
                by_class: BTreeMap::new(),
                by_portfolio: BTreeMap::new(),
            }
        })
        .collect();
    for day in days {
        let at = months_between(first, day.month());
        let Some(row) = at
            .checked_sub(1)
            .and_then(|i| rows.get_mut(usize::try_from(i).ok()?))
        else {
            continue;
        };
        row.bought += day.bought;
        row.withdrawn += day.withdrawn;
        row.contributions += usize::from(day.is_contribution());
        for buy in day.buys() {
            let value = buy.value().unwrap_or_default();
            *row.by_class.entry(buy.asset_class).or_default() += value;
            *row.by_portfolio.entry(day.portfolio_id).or_default() += value;
        }
    }
    for row in &mut rows {
        row.net = round_cents(row.bought - row.withdrawn);
        row.bought = round_cents(row.bought);
        row.withdrawn = round_cents(row.withdrawn);
        row.by_class.values_mut().for_each(|v| *v = round_cents(*v));
        row.by_portfolio
            .values_mut()
            .for_each(|v| *v = round_cents(*v));
    }
    rows
}

/// O aportado nos 12 meses que terminam num mês.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rolling {
    pub month: YearMonth,
    pub bought: Decimal,
    pub net: Decimal,
}

/// Os 12 meses móveis de uma série mensal sem buraco: o primeiro ponto é o
/// 12º mês dela (antes disso não há 12 meses de livro).
pub fn rolling_12m(history: &[MonthRow]) -> Vec<Rolling> {
    history
        .windows(12)
        .filter_map(|w| {
            let last = w.last()?;
            Some(Rolling {
                month: last.month,
                bought: w.iter().map(|r| r.bought).sum(),
                net: w.iter().map(|r| r.net).sum(),
            })
        })
        .collect()
}

// --------------------------------------------------------- para onde foi --

/// Um grupo do explorador (classe, ativo ou carteira).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub bought: Decimal,
    pub withdrawn: Decimal,
    /// Em quantos aportes o grupo entrou com compra.
    pub contributions: usize,
    /// A última compra.
    pub last: Option<Date>,
    /// A quantidade comprada (na renda fixa por valor, os reais).
    pub quantity: Decimal,
    /// Do lançamento mais novo do grupo.
    pub asset_class: AssetClass,
    pub symbol: Option<String>,
    pub display_name: String,
    pub listed_on_b3: bool,
    pub treasury: bool,
    pub unit: UnitKind,
}

impl Group {
    pub(crate) fn of(entry: &BookEntry) -> Self {
        Self {
            bought: Decimal::ZERO,
            withdrawn: Decimal::ZERO,
            contributions: 0,
            last: None,
            quantity: Decimal::ZERO,
            asset_class: entry.asset_class,
            symbol: entry.symbol.clone(),
            display_name: entry.display_name.clone(),
            listed_on_b3: entry.listed_on_b3,
            treasury: entry.treasury,
            unit: entry.unit(),
        }
    }

    /// Por aporte, em média.
    pub fn mean(&self) -> Option<Decimal> {
        divide(self.bought, self.contributions)
    }

    /// A parte do aportado do recorte, de 0 a 100, com duas casas.
    pub fn share(&self, total: Decimal) -> Decimal {
        if total.is_zero() {
            return Decimal::ZERO;
        }
        (self.bought / total * Decimal::ONE_HUNDRED).round_dp(2)
    }

    /// O preço médio das compras (com taxas, em reais, com o câmbio de cada
    /// compra). `None` na renda fixa por valor e sem compra.
    pub fn purchase_average_price(&self) -> Option<Decimal> {
        if self.unit == UnitKind::Value || self.quantity.is_zero() {
            return None;
        }
        Some((self.bought / self.quantity).round_dp(8).normalize())
    }
}

/// O explorador: o dinheiro de cada grupo nos dias dados. `key` diz o grupo
/// de cada lançamento (o dia vem junto para o grupo por carteira).
pub fn groups<K: Ord + Clone>(
    days: &[&FlowDay<'_>],
    key: impl Fn(&FlowDay<'_>, &BookEntry) -> K,
) -> BTreeMap<K, Group> {
    let mut out: BTreeMap<K, Group> = BTreeMap::new();
    for day in days {
        let mut in_day: BTreeSet<K> = BTreeSet::new();
        for entry in &day.items {
            let k = key(day, entry);
            let group = out.entry(k.clone()).or_insert_with(|| Group::of(entry));
            let value = entry.value().unwrap_or_default();
            if entry.role() == Role::Buy {
                group.bought += value;
                group.quantity += entry.quantity;
                group.last = group.last.max(Some(day.date));
                in_day.insert(k);
            } else {
                group.withdrawn -= value;
            }
            if group.last.is_none_or(|last| day.date >= last) {
                group.display_name.clone_from(&entry.display_name);
            }
        }
        for k in in_day {
            if let Some(group) = out.get_mut(&k) {
                group.contributions += 1;
            }
        }
    }
    for group in out.values_mut() {
        group.bought = round_cents(group.bought);
        group.withdrawn = round_cents(group.withdrawn);
    }
    out
}

/// Quantas compras de cada origem.
pub fn origin_counts(days: &[&FlowDay<'_>]) -> BTreeMap<Origin, usize> {
    let mut out: BTreeMap<Origin, usize> = Origin::ALL.into_iter().map(|o| (o, 0)).collect();
    for day in days {
        for buy in day.buys() {
            *out.entry(buy.origin).or_default() += 1;
        }
    }
    out
}

// ---------------------------------------------------- o que fica fora --

/// O saldo inicial do livro inteiro (o que existia antes do livro).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningSummary {
    pub entries: usize,
    pub assets: usize,
    pub first: Date,
    pub last: Date,
    /// Ativos com saldo inicial sem preço médio (custo desconhecido).
    pub unknown_cost_assets: usize,
}

/// Os saldos iniciais do livro (ativo removido fora). `None` sem nenhum.
pub fn opening(book: &[BookEntry]) -> Option<OpeningSummary> {
    let openings: Vec<&BookEntry> = book
        .iter()
        .filter(|e| e.role() == Role::Opening && !e.removed())
        .collect();
    let first = openings.iter().map(|e| e.trade_date).min()?;
    let last = openings.iter().map(|e| e.trade_date).max()?;
    let assets: BTreeSet<Option<Uuid>> = openings.iter().map(|e| e.asset_id).collect();
    let unknown: BTreeSet<Option<Uuid>> = openings
        .iter()
        .filter(|e| e.unit_price.is_none())
        .map(|e| e.asset_id)
        .collect();
    Some(OpeningSummary {
        entries: openings.len(),
        assets: assets.len(),
        first,
        last,
        unknown_cost_assets: unknown.len(),
    })
}

/// O que ficou fora das contas no trecho.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Excluded {
    /// Desdobramentos, grupamentos e bonificações.
    pub corporate_events: usize,
    /// Ajustes de quantidade (e o rendimento da renda fixa por valor).
    pub adjustments: usize,
    /// Transferências entre carteiras (cada uma conta uma vez).
    pub transfers: usize,
    /// Ativos removidos com compra ou retirada no trecho.
    pub removed_assets: usize,
}

pub fn excluded(book: &[BookEntry], window: Window) -> Excluded {
    let mut out = Excluded::default();
    let mut transfers: BTreeSet<Uuid> = BTreeSet::new();
    let mut removed: BTreeSet<(AssetClass, String)> = BTreeSet::new();
    for entry in book.iter().filter(|e| window.contains(e.trade_date)) {
        if entry.removed() {
            if entry.role().is_flow() {
                let name = entry
                    .symbol
                    .clone()
                    .unwrap_or_else(|| entry.display_name.clone());
                removed.insert((entry.asset_class, name));
            }
            continue;
        }
        match entry.kind {
            Kind::Split | Kind::ReverseSplit | Kind::Bonus => out.corporate_events += 1,
            Kind::Adjustment => out.adjustments += 1,
            Kind::TransferIn | Kind::TransferOut => {
                transfers.insert(entry.transfer_id.unwrap_or(entry.id));
            }
            _ => {}
        }
    }
    out.transfers = transfers.len();
    out.removed_assets = removed.len();
    out
}

/// O que o Desempenho conta como aporte e esta página deixa fora, no trecho,
/// pelo valor que o Desempenho usa (`domain::retro::movement`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OutsideFlows {
    /// Saldos iniciais: pelo preço do dia (na renda fixa por valor, o valor).
    pub opening: Decimal,
    /// Ajustes de quantidade de ativo cotado, pelo preço do dia (o ajuste da
    /// renda fixa por valor é rendimento, não fluxo).
    pub adjustments: Decimal,
    /// Pernas de transferência pelo preço do dia (as duas pernas de dentro
    /// do alcance se anulam).
    pub transfers: Decimal,
    /// Lançamentos sem preço do dia: o Desempenho não os conta pelo preço, e
    /// o que ele fez com eles fica na diferença.
    pub unpriced: usize,
}

/// O valor de um lançamento fora das contas pelo preço do dia, como o
/// Desempenho o conta: renda fixa por valor pelo próprio valor (o ajuste dela
/// é rendimento, zero), o resto pela quantidade que mudou vezes `price` (o
/// preço do dia em reais; `None` sem preço).
pub fn value_at_day(entry: &BookEntry, price: Option<Decimal>) -> Option<Decimal> {
    let delta = entry.kind.quantity_delta(entry.quantity);
    if entry.unit() == UnitKind::Value {
        return Some(if entry.kind == Kind::Adjustment {
            Decimal::ZERO
        } else {
            delta
        });
    }
    price.map(|p| delta * p)
}

/// Saldo inicial, ajustes e transferências do trecho pelo preço do dia.
/// `price` dá o preço do dia em reais do ativo do lançamento.
pub fn outside_flows(
    book: &[BookEntry],
    window: Window,
    price: impl Fn(&BookEntry) -> Option<Decimal>,
) -> OutsideFlows {
    let mut out = OutsideFlows::default();
    for entry in book
        .iter()
        .filter(|e| window.contains(e.trade_date) && !e.removed())
    {
        let slot = match entry.kind {
            Kind::Opening => &mut out.opening,
            Kind::Adjustment => &mut out.adjustments,
            Kind::TransferIn | Kind::TransferOut => &mut out.transfers,
            _ => continue,
        };
        match value_at_day(entry, price(entry)) {
            Some(value) => *slot += value,
            None => out.unpriced += 1,
        }
    }
    out.opening = round_cents(out.opening);
    out.adjustments = round_cents(out.adjustments);
    out.transfers = round_cents(out.transfers);
    out
}

// ------------------------------------------------------------- a lista --

/// O tipo de um bloco da lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BlockKind {
    /// Teve compra: um aporte.
    Contribution,
    /// Só retirada.
    Withdrawal,
    Opening,
    Transfer,
}

impl BlockKind {
    pub fn as_str(self) -> &'static str {
        match self {
            BlockKind::Contribution => "contribution",
            BlockKind::Withdrawal => "withdrawal",
            BlockKind::Opening => "opening",
            BlockKind::Transfer => "transfer",
        }
    }
}

/// O que a lista mostra: os tipos (ligados por padrão) e o que fica fora
/// das contas (desligado por padrão).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub buy: bool,
    pub withdrawal: bool,
    pub amortization: bool,
    pub opening: bool,
    pub transfers: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            buy: true,
            withdrawal: true,
            amortization: true,
            opening: false,
            transfers: false,
        }
    }
}

impl Shown {
    fn shows(self, entry: &BookEntry) -> bool {
        match entry.role() {
            Role::Buy => self.buy,
            Role::Withdrawal => self.withdrawal,
            Role::Amortization => self.amortization,
            Role::Opening => self.opening,
            Role::Transfer => self.transfers,
            Role::Outside => false,
        }
    }
}

/// Um item de um bloco: o lançamento e, numa transferência de "Todas", a
/// outra perna (o item é a perna que sai e `other_leg`, a que entra).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Item<'a> {
    pub entry: &'a BookEntry,
    pub other_leg: Option<&'a BookEntry>,
}

impl Item<'_> {
    /// Uma transferência de "Todas" com as duas pernas juntas.
    pub fn merged(&self) -> bool {
        self.other_leg.is_some()
    }

    /// A carteira de onde e para onde foi, numa transferência.
    pub fn transfer(&self) -> Option<(Option<PortfolioId>, Option<PortfolioId>)> {
        let leg = |kind: Kind| {
            [Some(self.entry), self.other_leg]
                .into_iter()
                .flatten()
                .find(|e| e.kind == kind)
                .map(|e| e.portfolio_id)
        };
        (self.entry.role() == Role::Transfer)
            .then(|| (leg(Kind::TransferOut), leg(Kind::TransferIn)))
    }

    /// O valor do item: o do lançamento; na transferência juntada, o custo
    /// que passou (positivo).
    pub fn value(&self) -> Option<Decimal> {
        let value = self.entry.value()?;
        Some(if self.merged() { value.abs() } else { value })
    }
}

/// Um bloco da lista: um aporte, uma retirada, os saldos iniciais ou as
/// transferências de um dia numa carteira.
#[derive(Debug, Clone, PartialEq)]
pub struct Block<'a> {
    pub date: Date,
    /// `None`: as transferências do dia em "Todas" (um bloco só, com a origem
    /// e o destino em cada item).
    pub portfolio_id: Option<PortfolioId>,
    pub kind: BlockKind,
    /// Só nos blocos de aporte e retirada: o dia inteiro (todos os
    /// lançamentos que passaram nos filtros, mesmo os de tipo escondido).
    pub money: Option<Money>,
    pub items: Vec<Item<'a>>,
}

/// O dinheiro de um dia com compra ou retirada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Money {
    pub bought: Decimal,
    pub withdrawn: Decimal,
    pub net: Decimal,
    pub fees: Decimal,
    pub sold_same_day: bool,
}

impl Block<'_> {
    /// As origens do bloco, na ordem fixa (B3, Manual, Aportar).
    pub fn origins(&self) -> Vec<Origin> {
        let set: BTreeSet<Origin> = self.items.iter().map(|i| i.entry.origin).collect();
        set.into_iter().collect()
    }
}

/// Quantos lançamentos de cada tipo há no recorte (período e filtros),
/// para os chips de tipo dizerem quantos há antes de ligar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KindCounts {
    pub buy: usize,
    pub withdrawal: usize,
    pub amortization: usize,
    pub opening: usize,
    /// Em "Todas", cada transferência de dentro conta uma vez.
    pub transfers: usize,
}

/// Quantos blocos de cada tipo a lista tem (toda ela, antes da página), para
/// a frase "25 aportes e 1 retirada" valer com qualquer recorte.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BlockCounts {
    pub contribution: usize,
    pub withdrawal: usize,
    pub opening: usize,
    pub transfer: usize,
}

impl BlockCounts {
    pub fn of(blocks: &[Block<'_>]) -> Self {
        let mut out = Self::default();
        for block in blocks {
            match block.kind {
                BlockKind::Contribution => out.contribution += 1,
                BlockKind::Withdrawal => out.withdrawal += 1,
                BlockKind::Opening => out.opening += 1,
                BlockKind::Transfer => out.transfer += 1,
            }
        }
        out
    }
}

/// A lista e as contagens dos tipos.
#[derive(Debug, Clone, PartialEq)]
pub struct Listing<'a> {
    /// Na ordem natural: do dia mais novo; no mesmo dia, na ordem das
    /// carteiras e depois aporte/retirada, saldo inicial, transferência.
    pub blocks: Vec<Block<'a>>,
    /// Os lançamentos de cada tipo no recorte (os chips).
    pub counts: KindCounts,
    /// Os blocos de cada tipo da lista (com os tipos ligados e o que mais
    /// foi pedido).
    pub block_counts: BlockCounts,
}

fn flow_block<'a>(day: &FlowDay<'a>, shown: Shown) -> Option<Block<'a>> {
    let items: Vec<Item<'a>> = day
        .items
        .iter()
        .filter(|e| shown.shows(e))
        .map(|entry| Item {
            entry,
            other_leg: None,
        })
        .collect();
    if items.is_empty() {
        return None;
    }
    Some(Block {
        date: day.date,
        portfolio_id: Some(day.portfolio_id),
        kind: if day.is_contribution() {
            BlockKind::Contribution
        } else {
            BlockKind::Withdrawal
        },
        money: Some(Money {
            bought: round_cents(day.bought),
            withdrawn: round_cents(day.withdrawn),
            net: round_cents(day.net()),
            fees: round_cents(day.fees),
            sold_same_day: day.sold_same_day(),
        }),
        items,
    })
}

/// A outra perna da mesma transferência, entre os lançamentos dados.
fn other_leg<'a>(entries: &[&'a BookEntry], entry: &BookEntry) -> Option<&'a BookEntry> {
    let transfer = entry.transfer_id?;
    entries
        .iter()
        .copied()
        .find(|o| o.id != entry.id && o.transfer_id == Some(transfer))
}

/// Os saldos iniciais e as transferências do trecho, depois dos filtros.
/// Em "Todas" (`merge`), as duas pernas de uma transferência viram um item
/// só, num bloco só do dia.
fn outside_blocks<'a>(
    book: &'a [BookEntry],
    filters: &ItemFilter,
    window: Window,
    role: Role,
    merge: bool,
) -> Vec<Block<'a>> {
    let entries: Vec<&'a BookEntry> = book
        .iter()
        .filter(|e| {
            e.role() == role && !e.removed() && window.contains(e.trade_date) && filters.keeps(e)
        })
        .collect();
    let mut by_key: BTreeMap<(Date, Option<PortfolioId>), Vec<Item<'a>>> = BTreeMap::new();
    let mut taken: BTreeSet<Uuid> = BTreeSet::new();
    for entry in &entries {
        if taken.contains(&entry.id) {
            continue;
        }
        let other_leg = merge.then(|| other_leg(&entries, entry)).flatten();
        let item = match other_leg {
            // A perna que sai fica como o item; a que entra vai junto.
            Some(other) if entry.kind == Kind::TransferIn => Item {
                entry: other,
                other_leg: Some(entry),
            },
            _ => Item { entry, other_leg },
        };
        taken.insert(entry.id);
        if let Some(other) = other_leg {
            taken.insert(other.id);
        }
        let portfolio = (!(merge && role == Role::Transfer)).then_some(entry.portfolio_id);
        by_key
            .entry((entry.trade_date, portfolio))
            .or_default()
            .push(item);
    }
    let kind = if role == Role::Opening {
        BlockKind::Opening
    } else {
        BlockKind::Transfer
    };
    by_key
        .into_iter()
        .map(|((date, portfolio_id), mut items)| {
            items.sort_by(|a, b| {
                let size = |i: &Item<'_>| i.value().map(|v| v.abs());
                size(b)
                    .cmp(&size(a))
                    .then_with(|| a.entry.seq.cmp(&b.entry.seq))
            });
            Block {
                date,
                portfolio_id,
                kind,
                money: None,
                items,
            }
        })
        .collect()
}

/// A lista de um trecho: os aportes e as retiradas (com os filtros, o de
/// valor também) e, se pedidos, os saldos iniciais e as transferências.
/// `order` é a ordem das carteiras do alcance; `merge_transfers`, "Todas".
pub fn listing<'a>(
    book: &'a [BookEntry],
    filters: &Filters,
    window: Window,
    shown: Shown,
    merge_transfers: bool,
    order: &[PortfolioId],
) -> Listing<'a> {
    let days: Vec<FlowDay<'a>> = flow_days(book, filters)
        .into_iter()
        .filter(|d| window.contains(d.date))
        .collect();
    let mut counts = KindCounts::default();
    for entry in days.iter().flat_map(|d| d.items.iter()) {
        match entry.role() {
            Role::Buy => counts.buy += 1,
            Role::Withdrawal => counts.withdrawal += 1,
            _ => counts.amortization += 1,
        }
    }
    let openings = outside_blocks(book, &filters.items, window, Role::Opening, false);
    let transfers = outside_blocks(
        book,
        &filters.items,
        window,
        Role::Transfer,
        merge_transfers,
    );
    counts.opening = openings.iter().map(|b| b.items.len()).sum();
    counts.transfers = transfers.iter().map(|b| b.items.len()).sum();
    let mut blocks: Vec<Block<'a>> = days.iter().filter_map(|d| flow_block(d, shown)).collect();
    if shown.opening {
        blocks.extend(openings);
    }
    if shown.transfers {
        blocks.extend(transfers);
    }
    let position = |p: Option<PortfolioId>| {
        p.and_then(|p| order.iter().position(|o| *o == p))
            .unwrap_or(order.len())
    };
    blocks.sort_by(|a, b| {
        b.date
            .cmp(&a.date)
            .then_with(|| position(a.portfolio_id).cmp(&position(b.portfolio_id)))
            .then_with(|| a.kind.cmp(&b.kind))
    });
    Listing {
        block_counts: BlockCounts::of(&blocks),
        blocks,
        counts,
    }
}

#[cfg(test)]
mod tests;
