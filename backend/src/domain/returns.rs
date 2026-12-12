//! Retorno no período do Rastreador: a regra pura (docs/mercado.md § Retorno
//! no período). Sem banco, sem rede: a tarefa do mercado lê o que está
//! guardado (a COTAHIST, os anúncios da B3, o histórico do Yahoo e os índices)
//! e grava o resultado junto com a tabela do Rastreador.
//!
//! - **A janela** é nominal e a mesma para todos os papéis: termina no pregão
//!   da tabela (`as_of`) e começa na data-base do período, a mesma do
//!   comparador (`compare::Period::start`): 31/12 do ano anterior no "no ano",
//!   o mesmo dia de 12 meses antes no "12 meses".
//! - **O fechamento-base** é o último em ou antes da data-base, até
//!   [`BASE_SESSIONS`] pregões antes dela; a data efetiva fica guardada. O do
//!   fim é o último até `as_of`.
//! - **Eventos em ações** (bonificação, desdobramento, grupamento) com data ex
//!   dentro da janela ajustam os fechamentos para a base do fim, como a
//!   estimativa de renda (`shares_after`). Evento que o Prumo não sabe ajustar
//!   (cisão, resgate) deixa o papel sem número.
//! - **Os proventos** entram na data ex, brutos (o JCP com o IR, como no DY),
//!   na cota do fim, e são reinvestidos no fechamento da data ex
//!   (`compare::total_return_levels`, a mesma conta do comparador e dos
//!   índices de retorno total).
//! - **Os índices** de nível (Ibovespa, IFIX, SMLL, IDIV, IBrX 100) pelo
//!   fechamento do fim sobre o da base; o CDI pela taxa diária acumulada de
//!   `[base, fim)`.
//!
//! Sem número, sempre com o motivo ([`Gap`]), nunca zero no lugar.
//!
//! **O benchmark** do Rastreador ([`Benchmark`]) é um índice de referência,
//! o CDI ou um papel do universo; sem escolha, o padrão da classe
//! ([`Benchmark::default_for`]). O `excess_return` (a diferença em pontos
//! percentuais, `total_return` do papel menos o do benchmark) é feito na
//! consulta, com o período e o benchmark do pedido.

use std::collections::{BTreeMap, HashMap};

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, Duration};

use super::compare::{self, adjust_for_splits, total_return_levels};
use super::etf_metrics::price_jump;
use super::income::estimate::{shares_after, stock_multiplier};
use super::income_auto::{ex_date_after, parse_ticker, trading_session, StockAnnouncement};
use super::market::{distinct_dividends, CashDividend, Universe, DIVIDEND_WINDOW_DAYS};
use super::market_rates::CDI_START_SLACK_DAYS;
use super::performance::daily_rate_accrued;

/// Até quantos pregões antes da data-base o fechamento-base pode estar.
pub const BASE_SESSIONS: usize = 10;
/// Casas do retorno guardado (fração).
const RETURN_DP: u32 = 8;
/// Casas do fator de eventos e da soma dos proventos.
const FACTOR_DP: u32 = 12;
/// O máximo de dias de calendário que a busca de um pregão anda para trás.
pub const WALK_DAYS: i64 = 45;

// ---------------------------------------------------------------- períodos --

/// Os períodos guardados. Um ano fechado (`"2025"`) cabe no mesmo lugar (a
/// coluna aceita o ano e a janela seria de 31/12 a 31/12), mas não é
/// calculado: precisaria da COTAHIST do ano inteiro anterior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ReturnPeriod {
    /// Desde o último pregão do ano anterior.
    #[serde(rename = "ytd")]
    YearToDate,
    /// Desde o mesmo dia de 12 meses antes.
    #[serde(rename = "12m")]
    TwelveMonths,
}

impl ReturnPeriod {
    pub const ALL: [ReturnPeriod; 2] = [ReturnPeriod::YearToDate, ReturnPeriod::TwelveMonths];
    /// Sem período escolhido, 12 meses (decisão de 11/12/2026).
    pub const DEFAULT: ReturnPeriod = ReturnPeriod::TwelveMonths;

    pub fn as_str(self) -> &'static str {
        match self {
            ReturnPeriod::YearToDate => "ytd",
            ReturnPeriod::TwelveMonths => "12m",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        ReturnPeriod::ALL.into_iter().find(|p| p.as_str() == value)
    }

    /// O período do comparador com a mesma data-base.
    fn comparator(self) -> compare::Period {
        match self {
            ReturnPeriod::YearToDate => compare::Period::YearToDate,
            ReturnPeriod::TwelveMonths => compare::Period::TwelveMonths,
        }
    }

    /// A janela nominal que termina no pregão `end`.
    pub fn window(self, end: Date) -> Window {
        Window {
            period: self,
            base_date: self.comparator().start(end),
            end_date: end,
        }
    }
}

/// A janela nominal de um período: a mesma para todos os papéis e índices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub period: ReturnPeriod,
    /// A data-base (31/12 do ano anterior; o dia de 12 meses antes).
    pub base_date: Date,
    /// O pregão da tabela.
    pub end_date: Date,
}

// ----------------------------------------------------------------- motivos --

/// Por que um retorno não tem número.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gap {
    /// O papel não negociou em nenhum pregão guardado até a data-base (estreou
    /// depois dela, ou trocou de ISIN).
    ListedAfterBaseDate,
    /// O papel já negociava, mas sem fechamento nos [`BASE_SESSIONS`] pregões
    /// até a data-base.
    NoTradeNearBaseDate,
    /// A série guardada ainda não chega à data-base (o preenchimento dos
    /// pregões antigos, ou o índice, ainda não terminou). No retorno total,
    /// também um pregão ainda não lido no meio da janela: o provento seria
    /// reinvestido no fechamento errado.
    HistoryPending,
    /// Só no retorno total: os proventos da janela não são conhecidos (o
    /// emissor ainda não foi lido na B3, ou o começo da janela é anterior ao
    /// que a B3 lista e o Yahoo não tem o papel).
    NoDividendData,
    /// Evento em ações que o Prumo não ajusta (cisão, resgate) com data ex na
    /// janela.
    UnadjustedCorporateEvent,
    /// Um pregão do período que houve (o Ibovespa fechou no dia) e cujo
    /// arquivo a B3 não tem mais, nem depois de [`ABSENT_TRIES`] tentativas:
    /// o fechamento-base dele (ou, no retorno total, o reinvestimento) não dá
    /// para saber.
    SessionUnavailable,
}

impl Gap {
    pub const ALL: [Gap; 6] = [
        Gap::ListedAfterBaseDate,
        Gap::NoTradeNearBaseDate,
        Gap::HistoryPending,
        Gap::NoDividendData,
        Gap::UnadjustedCorporateEvent,
        Gap::SessionUnavailable,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Gap::ListedAfterBaseDate => "listed_after_base_date",
            Gap::NoTradeNearBaseDate => "no_trade_near_base_date",
            Gap::HistoryPending => "history_pending",
            Gap::NoDividendData => "no_dividend_data",
            Gap::UnadjustedCorporateEvent => "unadjusted_corporate_event",
            Gap::SessionUnavailable => "session_unavailable",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Gap::ALL.into_iter().find(|g| g.as_str() == value)
    }

    /// O motivo numa frase (sem acento: vai também ao log, como o detalhe
    /// dos erros da API).
    pub fn describe(self) -> &'static str {
        match self {
            Gap::ListedAfterBaseDate => "estreou na bolsa depois da data-base",
            Gap::NoTradeNearBaseDate => "sem negocio nos 10 pregoes ate a data-base",
            Gap::HistoryPending => "a serie guardada ainda nao cobre o periodo",
            Gap::NoDividendData => "os proventos do periodo ainda nao sao conhecidos",
            Gap::UnadjustedCorporateEvent => {
                "evento em acoes que o Prumo nao ajusta (cisao, resgate) no periodo"
            }
            Gap::SessionUnavailable => "a B3 nao tem o arquivo de um pregao do periodo",
        }
    }
}

/// O motivo do `excess_return` de quem tem retorno total quando o benchmark
/// (o padrão da classe, sem escolha) ainda não tem número no período.
pub const BENCHMARK_UNAVAILABLE: &str = "benchmark_unavailable";

/// As duas medidas de um papel. O nome é a chave em `gaps` e a coluna de
/// `market_returns`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Measure {
    /// Só o preço, ajustado pelos eventos em ações.
    PriceReturn,
    /// Preço e proventos reinvestidos na data ex.
    TotalReturn,
}

impl Measure {
    pub const ALL: [Measure; 2] = [Measure::PriceReturn, Measure::TotalReturn];

    pub fn column(self) -> &'static str {
        match self {
            Measure::PriceReturn => "price_return",
            Measure::TotalReturn => "total_return",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Measure::ALL.into_iter().find(|m| m.column() == value)
    }
}

// ---------------------------------------------------------------- pregões --

/// Quantas vezes a B3 responde que não há arquivo de um dia do calendário
/// antes de a resposta valer: um arquivo que ela não serviu numa hora pode
/// voltar noutra.
pub const ABSENT_TRIES: i32 = 3;

/// O que se sabe de um dia de pregão do calendário.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    /// O arquivo da COTAHIST foi lido.
    Read,
    /// A B3 respondeu [`ABSENT_TRIES`] vezes que não há arquivo e o Ibovespa
    /// não fechou no dia (um feriado que o calendário não conhece): não é
    /// pregão.
    Absent,
    /// A B3 respondeu [`ABSENT_TRIES`] vezes que não há arquivo, mas o
    /// Ibovespa fechou no dia: houve pregão e a B3 não tem mais o arquivo
    /// ([`Gap::SessionUnavailable`]).
    Unavailable,
    /// Ainda não lido (ou falhou, ou a B3 ainda não respondeu
    /// [`ABSENT_TRIES`] vezes que não há arquivo, ou já saiu da janela
    /// guardada).
    Pending,
}

impl SessionStatus {
    /// O estado de um pregão guardado (`market_sessions`): `status` como
    /// gravado, `read_whole` se o que a conta precisa do arquivo está guardado
    /// (os ETFs, na conta deles), `absent_tries` quantas vezes a B3 respondeu
    /// que não há arquivo e `index_closed` se o Ibovespa fechou no dia.
    pub fn of_stored(
        status: &str,
        read_whole: bool,
        absent_tries: i32,
        index_closed: bool,
    ) -> Self {
        let settled = absent_tries >= ABSENT_TRIES;
        match status {
            "read" if read_whole => SessionStatus::Read,
            "absent" if settled && index_closed => SessionStatus::Unavailable,
            "absent" if settled => SessionStatus::Absent,
            _ => SessionStatus::Pending,
        }
    }
}

/// Os pregões guardados, por data. Dia que não está aqui é
/// [`SessionStatus::Pending`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sessions {
    states: HashMap<Date, SessionStatus>,
}

impl Sessions {
    pub fn new(states: impl IntoIterator<Item = (Date, SessionStatus)>) -> Self {
        Self {
            states: states.into_iter().collect(),
        }
    }

    pub fn status(&self, date: Date) -> SessionStatus {
        self.states
            .get(&date)
            .copied()
            .unwrap_or(SessionStatus::Pending)
    }

    /// O último pregão em ou antes de `date`: dia de pregão no calendário que
    /// a B3 não disse que ficou sem pregão (ainda não lido conta como pregão),
    /// até [`WALK_DAYS`] para trás. Na data-base do período, a base efetiva
    /// comum: a de todo papel que negociou nesse pregão.
    pub fn last_on_or_before(&self, date: Date) -> Option<Date> {
        let mut day = date;
        for _ in 0..WALK_DAYS {
            if trading_session(day) && self.status(day) != SessionStatus::Absent {
                return Some(day);
            }
            day = day.previous_day()?;
        }
        None
    }

    /// O motivo de faltar um pregão do calendário em `(after, until]`: o
    /// arquivo que a B3 não tem mais ([`Gap::SessionUnavailable`], que não
    /// passa) antes do ainda não lido ([`Gap::HistoryPending`]).
    pub fn missing_in(&self, after: Date, until: Date) -> Option<Gap> {
        let mut day = after;
        let mut found = None;
        while let Some(next) = day.next_day().filter(|d| *d <= until) {
            day = next;
            if !trading_session(day) {
                continue;
            }
            match self.status(day) {
                SessionStatus::Unavailable => return Some(Gap::SessionUnavailable),
                SessionStatus::Pending => found = Some(Gap::HistoryPending),
                SessionStatus::Read | SessionStatus::Absent => {}
            }
        }
        found
    }
}

/// O último pregão do calendário em ou antes de `date`.
pub fn session_on_or_before(date: Date) -> Date {
    nth_session_back(date, 1)
}

/// O `n`-ésimo pregão do calendário em ou antes de `date` (o primeiro é o
/// próprio dia, se for pregão).
fn nth_session_back(date: Date, n: usize) -> Date {
    let mut day = date;
    let mut seen = 0;
    for _ in 0..WALK_DAYS {
        if trading_session(day) {
            seen += 1;
            if seen == n {
                return day;
            }
        }
        match day.previous_day() {
            Some(previous) => day = previous,
            None => break,
        }
    }
    day
}

// ------------------------------------------------------------------- papel --

/// Um pregão guardado do papel: a data e o fechamento do lote padrão
/// (`None`: só o fracionário negociou).
pub type Trade = (Date, Option<Decimal>);

/// O histórico de proventos do Yahoo de um papel: valor por cota na base do
/// dia em que foi baixado (o Yahoo ajusta pelos desdobramentos até ali).
#[derive(Debug, Clone, Copy)]
pub struct YahooDividends<'a> {
    pub fetched_on: Date,
    /// (data ex, valor por cota).
    pub events: &'a [(Date, Decimal)],
}

/// Desde quando os proventos do emissor guardados da B3 cobrem tudo, por uma
/// leitura só: a página lista os ~12 meses antes da leitura (a mesma premissa
/// do DY, [`DIVIDEND_WINDOW_DAYS`]); a data com mais antiga, se for mais
/// velha, também (a página que a listou cobria dali em diante). `last_read`:
/// o dia da leitura. A cobertura que soma as leituras seguidas é
/// [`extend_b3_coverage`]; esta conta sozinha vale para o emissor que uma
/// versão anterior gravou sem ela.
pub fn b3_coverage(oldest_record: Option<Date>, last_read: Date) -> Date {
    let listed = last_read - Duration::days(DIVIDEND_WINDOW_DAYS);
    oldest_record.map_or(listed, |oldest| oldest.min(listed))
}

/// Desde quando os proventos da B3 cobrem tudo depois de mais uma leitura do
/// emissor em `read_on` (que lista os ~12 meses antes dela e, se for mais
/// velha, a data com mais antiga da página, `oldest_listed`). `previous`: a
/// cobertura guardada e o dia da leitura anterior. As leituras somam enquanto
/// forem seguidas (a página nova alcança o dia da anterior); com um buraco
/// maior que a página, a cobertura recomeça na leitura nova.
pub fn extend_b3_coverage(
    previous: Option<(Date, Date)>,
    read_on: Date,
    oldest_listed: Option<Date>,
) -> Date {
    let listed = b3_coverage(oldest_listed, read_on);
    match previous {
        Some((since, last_read)) if listed <= last_read => since.min(listed),
        _ => listed,
    }
}

/// O que a conta de um papel lê.
#[derive(Debug, Clone, Copy)]
pub struct AssetInput<'a> {
    /// Os pregões guardados do ISIN, em ordem de data.
    pub trades: &'a [Trade],
    /// Os eventos em ações do ISIN (bonificação, desdobramento, grupamento,
    /// cisão...), pela data com.
    pub stock: &'a [StockAnnouncement],
    /// Os proventos em dinheiro que a B3 listou para o ISIN, uma linha por
    /// parcela (data com, tipo, valor bruto por cota da época, pagamento).
    /// `None`: o emissor ainda não foi lido.
    pub dividends: Option<&'a [CashDividend]>,
    /// Desde que data com os proventos da B3 cobrem tudo (a guardada por
    /// emissor, [`extend_b3_coverage`]; sem ela, [`b3_coverage`]): dela em
    /// diante (pela data ex) valem os da B3. `None` com `dividends`:
    /// a cobertura é desconhecida (tudo pelo Yahoo, nenhum da B3).
    pub b3_since: Option<Date>,
    /// O histórico do Yahoo, usado só antes do que a B3 cobre. `None`: nunca
    /// baixado, ou o Yahoo não tem o papel.
    pub yahoo: Option<YahooDividends<'a>>,
}

/// De onde veio um provento que a conta usou: a lista da B3 (desde a
/// cobertura) ou o histórico do Yahoo (antes dela).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DividendSource {
    B3,
    Yahoo,
}

impl DividendSource {
    pub fn as_str(self) -> &'static str {
        match self {
            DividendSource::B3 => "b3",
            DividendSource::Yahoo => "yahoo",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "b3" => Some(DividendSource::B3),
            "yahoo" => Some(DividendSource::Yahoo),
            _ => None,
        }
    }
}

/// Um provento que entrou no retorno total da janela ([`dividends_in`]):
/// cada parcela da B3 é um; a linha idêntica, um só.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaidDividend {
    pub source: DividendSource,
    /// O tipo como a B3 escreve; `None` no Yahoo (ele não diz).
    pub label: Option<String>,
    /// A data com; `None` no Yahoo (ele dá a data ex).
    pub record_date: Option<Date>,
    /// O pregão em que o provento sai do preço: o seguinte à data com
    /// (`ex_date_after`); no Yahoo, a dele.
    pub ex_date: Date,
    /// O valor por cota como publicado: da época na B3; no Yahoo, na cota do
    /// dia em que foi baixado.
    pub rate: Decimal,
    /// O valor por cota do fim, o que a conta soma e reinveste.
    pub amount: Decimal,
    /// A data de pagamento; `None` no Yahoo e quando a B3 não diz.
    pub pay_date: Option<Date>,
}

/// O retorno de um papel num período.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetReturn {
    pub window: Window,
    /// O pregão efetivo do fechamento-base.
    pub base_price_date: Option<Date>,
    /// O fechamento-base como negociado (sem ajuste).
    pub base_close: Option<Decimal>,
    /// O pregão do fechamento do fim.
    pub price_date: Option<Date>,
    pub close: Option<Decimal>,
    /// Quantas cotas do fim uma cota da base virou (produto dos eventos em
    /// ações com data ex na janela; 1 sem evento).
    pub split_factor: Option<Decimal>,
    /// A soma dos proventos da janela, por cota do fim.
    pub dividends: Option<Decimal>,
    /// Os proventos que deram a soma, em ordem ([`dividends_in`]); `None`
    /// sem a soma (ou guardada por uma versão anterior, sem a lista).
    pub dividend_items: Option<Vec<PaidDividend>>,
    /// Fração (0,12 = 12%).
    pub price_return: Option<Decimal>,
    pub total_return: Option<Decimal>,
    /// O motivo de cada medida sem número.
    pub gaps: BTreeMap<Measure, Gap>,
}

impl AssetReturn {
    fn empty(window: Window) -> Self {
        Self {
            window,
            base_price_date: None,
            base_close: None,
            price_date: None,
            close: None,
            split_factor: None,
            dividends: None,
            dividend_items: None,
            price_return: None,
            total_return: None,
            gaps: BTreeMap::new(),
        }
    }

    /// As duas medidas sem número, pelo mesmo motivo.
    fn missing(mut self, gap: Gap) -> Self {
        for measure in Measure::ALL {
            self.gaps.insert(measure, gap);
        }
        self
    }

    pub fn value(&self, measure: Measure) -> Option<Decimal> {
        match measure {
            Measure::PriceReturn => self.price_return,
            Measure::TotalReturn => self.total_return,
        }
    }
}

fn close_on(trades: &[Trade], day: Date) -> Option<Decimal> {
    trades
        .binary_search_by_key(&day, |(d, _)| *d)
        .ok()
        .and_then(|i| trades[i].1)
        .filter(|c| *c > Decimal::ZERO)
}

/// O fechamento-base: o último em ou antes de `base_date`, andando para trás
/// pelos pregões do calendário até [`BASE_SESSIONS`] pregões lidos. Dia que a
/// B3 disse que não teve pregão não conta; dia ainda não lido para a busca
/// (não dá para saber se o papel negociou nele), e o pregão cujo arquivo a B3
/// não tem mais também, com o motivo dele.
fn base_close(
    trades: &[Trade],
    base_date: Date,
    sessions: &Sessions,
) -> Result<(Date, Decimal), Gap> {
    let mut counted = 0;
    let mut day = base_date;
    for _ in 0..WALK_DAYS {
        if trading_session(day) {
            match sessions.status(day) {
                SessionStatus::Pending => return Err(Gap::HistoryPending),
                SessionStatus::Unavailable => return Err(Gap::SessionUnavailable),
                SessionStatus::Absent => {}
                SessionStatus::Read => {
                    if let Some(close) = close_on(trades, day) {
                        return Ok((day, close));
                    }
                    counted += 1;
                    if counted == BASE_SESSIONS {
                        break;
                    }
                }
            }
        }
        match day.previous_day() {
            Some(previous) => day = previous,
            None => break,
        }
    }
    if counted < BASE_SESSIONS {
        return Err(Gap::HistoryPending);
    }
    if trades.iter().any(|(d, _)| *d <= base_date) {
        Err(Gap::NoTradeNearBaseDate)
    } else {
        Err(Gap::ListedAfterBaseDate)
    }
}

/// O produto dos eventos em ações com data ex em `(after, until]` (quantas
/// cotas uma cota de `after` vira em `until`; 1 sem evento).
fn stock_factor(stock: &[StockAnnouncement], after: Date, until: Date) -> Decimal {
    stock
        .iter()
        .filter(|e| {
            let ex = ex_date_after(e.record_date);
            ex > after && ex <= until
        })
        .filter_map(stock_multiplier)
        .product()
}

/// Um valor do Yahoo (na cota do dia em que foi baixado: o Yahoo ajusta pelos
/// eventos até ali) na cota do fim `end`: dividido pelos eventos com data ex
/// entre o dia baixado e o fim; baixado depois do fim, multiplicado pelos
/// eventos entre o fim e o dia baixado (que o Yahoo já descontou e a cota do
/// fim ainda não viu).
fn yahoo_on_end(
    stock: &[StockAnnouncement],
    fetched_on: Date,
    end: Date,
    amount: Decimal,
) -> Decimal {
    if fetched_on <= end {
        amount / stock_factor(stock, fetched_on, end)
    } else {
        amount * stock_factor(stock, end, fetched_on)
    }
}

/// O provento do Yahoo datado em `day` é um que a B3 já lista (`records`: as
/// datas com que a B3 cobre)? O Yahoo às vezes data o provento pela data com
/// (o pregão antes da data ex), e na borda da cobertura esse dia cai antes
/// dela: sem evento do Yahoo na data ex do registro, o do dia `day` é o mesmo
/// provento, e contar os dois o dobraria.
fn listed_by_b3(day: Date, records: &[Date], yahoo: &[(Date, Decimal)]) -> bool {
    records.iter().any(|record| {
        let ex = ex_date_after(*record);
        *record <= day && day < ex && yahoo.iter().all(|(other, _)| *other != ex)
    })
}

/// Os proventos com data ex em `(base, end]`, por cota do fim, em ordem (da
/// data ex, depois da data com, do pagamento e do tipo). `base` é o pregão do
/// fechamento-base: o provento com data com nele tem a data ex depois e
/// conta; o com data com antes dele já saiu do preço da base e não conta.
/// Os da B3 desde a cobertura ([`b3_coverage`]), uma vez cada linha
/// ([`distinct_dividends`]: a parcela conta, a linha idêntica não), divididos
/// pelos eventos em ações com data com no mesmo dia ou depois
/// ([`shares_after`]); antes dela, os do Yahoo (sem os que a B3 já lista,
/// [`listed_by_b3`]), levados da cota do dia em que foram baixados para a do
/// fim ([`yahoo_on_end`]). Sem a cobertura, tudo pelo Yahoo. A data de
/// pagamento não decide: o provento declarado num ano e pago no outro conta
/// na janela da data ex dele.
fn dividends_in(input: &AssetInput<'_>, base: Date, end: Date) -> Result<Vec<PaidDividend>, Gap> {
    let b3 = input.dividends.ok_or(Gap::NoDividendData)?;
    // A B3 cobre as datas ex desde a da cobertura; a janela que começa antes
    // precisa do Yahoo para o começo.
    let covered_from = input.b3_since.map(ex_date_after);
    let covered: Vec<&CashDividend> = distinct_dividends(b3)
        .into_iter()
        .filter(|d| covered_from.is_some_and(|from| ex_date_after(d.record_date) >= from))
        .collect();
    let mut paid: Vec<PaidDividend> = covered
        .iter()
        .filter_map(|d| {
            let ex = ex_date_after(d.record_date);
            if ex <= base || ex > end {
                return None;
            }
            let amount = d
                .rate
                .checked_div(shares_after(d.record_date, input.stock, end))?;
            Some(PaidDividend {
                source: DividendSource::B3,
                label: Some(d.label.clone()),
                record_date: Some(d.record_date),
                ex_date: ex,
                rate: d.rate,
                amount,
                pay_date: d.pay_date,
            })
        })
        .collect();
    if covered_from.is_none_or(|from| ex_date_after(base) < from) {
        let yahoo = input.yahoo.ok_or(Gap::NoDividendData)?;
        let records: Vec<Date> = covered.iter().map(|d| d.record_date).collect();
        paid.extend(yahoo.events.iter().filter_map(|(ex, rate)| {
            let inside = *ex > base
                && *ex <= end
                && covered_from.is_none_or(|from| *ex < from)
                && !listed_by_b3(*ex, &records, yahoo.events);
            inside.then(|| PaidDividend {
                source: DividendSource::Yahoo,
                label: None,
                record_date: None,
                ex_date: *ex,
                rate: *rate,
                amount: yahoo_on_end(input.stock, yahoo.fetched_on, end, *rate),
                pay_date: None,
            })
        }));
    }
    paid.sort_by(|a, b| {
        a.ex_date
            .cmp(&b.ex_date)
            .then_with(|| a.record_date.cmp(&b.record_date))
            .then_with(|| a.pay_date.cmp(&b.pay_date))
            .then_with(|| a.label.cmp(&b.label))
    });
    Ok(paid)
}

/// O retorno de um papel na janela.
pub fn asset_return(input: &AssetInput<'_>, window: Window, sessions: &Sessions) -> AssetReturn {
    let out = AssetReturn::empty(window);
    let (base_day, base) = match base_close(input.trades, window.base_date, sessions) {
        Ok(found) => found,
        Err(gap) => return out.missing(gap),
    };
    let Some((end_day, end)) = input
        .trades
        .iter()
        .rev()
        .filter(|(d, _)| *d <= window.end_date && *d >= base_day)
        .find_map(|(d, c)| c.filter(|c| *c > Decimal::ZERO).map(|c| (*d, c)))
    else {
        return out.missing(Gap::HistoryPending);
    };
    let mut out = AssetReturn {
        base_price_date: Some(base_day),
        base_close: Some(base),
        price_date: Some(end_day),
        close: Some(end),
        ..out
    };
    let mut splits: Vec<(Date, Decimal)> = Vec::new();
    for event in input.stock {
        let ex = ex_date_after(event.record_date);
        if ex <= base_day || ex > end_day {
            continue;
        }
        match stock_multiplier(event) {
            Some(m) => splits.push((ex, m)),
            None => return out.missing(Gap::UnadjustedCorporateEvent),
        }
    }
    let factor: Decimal = splits.iter().map(|(_, m)| *m).product();
    out.split_factor = Some(factor.round_dp(FACTOR_DP));
    out.price_return = Some((end * factor / base - Decimal::ONE).round_dp(RETURN_DP));
    // O preço só precisa da base e do fim; o total reinveste em cada data ex
    // e precisa da série inteira.
    if let Some(gap) = sessions.missing_in(base_day, end_day) {
        out.gaps.insert(Measure::TotalReturn, gap);
        return out;
    }
    match dividends_in(input, base_day, end_day) {
        Ok(items) => {
            let paid: Vec<(Date, Decimal)> = items.iter().map(|d| (d.ex_date, d.amount)).collect();
            let closes: Vec<(Date, Decimal)> = input
                .trades
                .iter()
                .filter(|(d, _)| *d >= base_day && *d <= end_day)
                .filter_map(|(d, c)| c.filter(|c| *c > Decimal::ZERO).map(|c| (*d, c)))
                .collect();
            let levels = total_return_levels(&adjust_for_splits(&closes, &splits), &paid);
            let total = match (levels.first(), levels.last()) {
                (Some((_, first)), Some((_, last))) if *first > Decimal::ZERO => {
                    Some((last / first - Decimal::ONE).round_dp(RETURN_DP))
                }
                _ => None,
            };
            match total {
                Some(total) => {
                    let sum: Decimal = paid.iter().map(|(_, amount)| *amount).sum();
                    out.dividends = Some(sum.round_dp(FACTOR_DP));
                    out.dividend_items = Some(items);
                    out.total_return = Some(total);
                }
                None => {
                    out.gaps.insert(Measure::TotalReturn, Gap::HistoryPending);
                }
            }
        }
        Err(gap) => {
            out.gaps.insert(Measure::TotalReturn, gap);
        }
    }
    out
}

/// O retorno de um ETF da B3 na janela ([`asset_return`], pelo ticker). Sem
/// fonte de eventos em ações para o ETF: um salto entre dois fechamentos
/// seguidos maior que [`MAX_DAILY_MOVE`](super::etf_metrics::MAX_DAILY_MOVE)
/// (o desdobramento ou o grupamento que
/// ninguém ajustou; fundo de índice não se move 25% num dia) deixa a janela
/// sem número (`unadjusted_corporate_event`), nunca um número errado. Os
/// proventos vêm todos do Yahoo (`input.dividends` vazio, sem cobertura da
/// B3): sem o histórico baixado, o total fica sem número.
pub fn etf_return(input: &AssetInput<'_>, window: Window, sessions: &Sessions) -> AssetReturn {
    let out = asset_return(input, window, sessions);
    let (Some(from), Some(to)) = (out.base_price_date, out.price_date) else {
        return out;
    };
    let closes: Vec<(Date, Decimal)> = input
        .trades
        .iter()
        .filter_map(|(d, c)| c.map(|c| (*d, c)))
        .collect();
    if price_jump(&closes, from, to) {
        return AssetReturn::empty(window).missing(Gap::UnadjustedCorporateEvent);
    }
    out
}

// ----------------------------------------------------------------- índices --

/// O retorno de um índice de referência na janela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchmarkReturn {
    pub window: Window,
    /// Até quando o dado do índice vai dentro da janela (o fechamento do fim;
    /// no CDI, o pregão até onde as taxas rendem). Pode ser antes do fim da
    /// janela quando a fonte ainda não publicou.
    pub value_as_of: Option<Date>,
    /// Fração: o retorno total do índice (os da B3 reinvestem os proventos);
    /// o CDI acumulado.
    pub total_return: Option<Decimal>,
    pub gap: Option<Gap>,
}

impl BenchmarkReturn {
    fn of(window: Window, value_as_of: Option<Date>, total: Option<Decimal>) -> Self {
        Self {
            window,
            value_as_of,
            total_return: total.map(|t| t.round_dp(RETURN_DP)),
            gap: total.is_none().then_some(Gap::HistoryPending),
        }
    }
}

/// Índice de nível (pontos): o fechamento do fim sobre o da data-base (o
/// último em ou antes dela, até [`BASE_SESSIONS`] pregões antes).
pub fn level_return(levels: &[(Date, Decimal)], window: Window) -> BenchmarkReturn {
    let end = levels
        .iter()
        .rev()
        .find(|(d, _)| *d <= window.end_date)
        .copied();
    let oldest_base = nth_session_back(window.base_date, BASE_SESSIONS);
    let base = levels
        .iter()
        .rev()
        .find(|(d, _)| *d <= window.base_date)
        .filter(|(d, v)| *d >= oldest_base && *v > Decimal::ZERO)
        .copied();
    let total = match (base, end) {
        (Some((base_day, base)), Some((end_day, end))) if end_day >= base_day => {
            Some(end / base - Decimal::ONE)
        }
        _ => None,
    };
    BenchmarkReturn::of(window, end.map(|(d, _)| d), total)
}

/// Taxa diária (CDI, % ao dia): o acumulado das taxas de `[base, fim)`, com a
/// base no último pregão em ou antes da data-base (a taxa de um dia rende até
/// o pregão seguinte). Sem taxa até [`CDI_START_SLACK_DAYS`] depois da base, a
/// série não cobre a janela.
pub fn rate_return(rates: &[(Date, Decimal)], window: Window) -> BenchmarkReturn {
    let from = session_on_or_before(window.base_date);
    let to = window.end_date;
    let inside = |(d, _): &&(Date, Decimal)| *d >= from && *d < to;
    let first = rates.iter().find(inside).map(|(d, _)| *d);
    let last = rates.iter().rev().find(inside).map(|(d, _)| *d);
    let value_as_of = last.map(|d| ex_date_after(d).min(to));
    let covered = first.is_some_and(|d| d <= from + Duration::days(CDI_START_SLACK_DAYS));
    let total = covered.then(|| daily_rate_accrued(rates, from, to).ret);
    BenchmarkReturn::of(window, value_as_of, total)
}

// --------------------------------------------------------------- benchmark --

/// Os índices de referência do retorno no período, os que a tarefa grava em
/// `market_benchmark_returns` (os mesmos códigos de `index_history`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ReferenceIndex {
    Ibov,
    Ifix,
    Smll,
    Idiv,
    Ibxx,
    Cdi,
}

impl ReferenceIndex {
    pub const ALL: [ReferenceIndex; 6] = [
        ReferenceIndex::Ibov,
        ReferenceIndex::Ifix,
        ReferenceIndex::Smll,
        ReferenceIndex::Idiv,
        ReferenceIndex::Ibxx,
        ReferenceIndex::Cdi,
    ];

    /// O código guardado.
    pub fn code(self) -> &'static str {
        match self {
            ReferenceIndex::Ibov => "ibov",
            ReferenceIndex::Ifix => "ifix",
            ReferenceIndex::Smll => "smll",
            ReferenceIndex::Idiv => "idiv",
            ReferenceIndex::Ibxx => "ibxx",
            ReferenceIndex::Cdi => "cdi",
        }
    }

    /// O código da resposta: o da B3, em maiúsculas.
    pub fn symbol(self) -> &'static str {
        match self {
            ReferenceIndex::Ibov => "IBOV",
            ReferenceIndex::Ifix => "IFIX",
            ReferenceIndex::Smll => "SMLL",
            ReferenceIndex::Idiv => "IDIV",
            ReferenceIndex::Ibxx => "IBXX",
            ReferenceIndex::Cdi => "CDI",
        }
    }

    /// O nome que a pessoa lê.
    pub fn label(self) -> &'static str {
        match self {
            ReferenceIndex::Ibov => "Ibovespa",
            ReferenceIndex::Ifix => "IFIX",
            ReferenceIndex::Smll => "SMLL",
            ReferenceIndex::Idiv => "IDIV",
            ReferenceIndex::Ibxx => "IBrX 100",
            ReferenceIndex::Cdi => "CDI",
        }
    }

    /// O CDI é taxa acumulada; os outros, índices da B3 por nível.
    pub fn is_rate(self) -> bool {
        self == ReferenceIndex::Cdi
    }

    pub fn from_code(code: &str) -> Option<Self> {
        ReferenceIndex::ALL.into_iter().find(|i| i.code() == code)
    }

    /// O da classe: o Ibovespa nas ações e units, o IFIX nos FIIs.
    pub fn default_for(universe: Universe) -> Self {
        match universe {
            Universe::Stocks => ReferenceIndex::Ibov,
            Universe::Funds => ReferenceIndex::Ifix,
        }
    }

    /// O índice pelo código ou por uma grafia comum do nome, sem diferença
    /// de maiúsculas, espaço, hífen, ponto ou sublinhado (`IBrX-100`,
    /// `ibovespa`, `Small Caps`).
    fn from_name(text: &str) -> Option<Self> {
        let folded: String = text
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '_' | '.'))
            .collect::<String>()
            .to_lowercase();
        match folded.as_str() {
            "ibov" | "ibovespa" => Some(ReferenceIndex::Ibov),
            "ifix" => Some(ReferenceIndex::Ifix),
            "smll" | "small" | "smallcap" | "smallcaps" => Some(ReferenceIndex::Smll),
            "idiv" => Some(ReferenceIndex::Idiv),
            "ibxx" | "ibrx" | "ibrx100" => Some(ReferenceIndex::Ibxx),
            "cdi" => Some(ReferenceIndex::Cdi),
            _ => None,
        }
    }
}

/// Contra o que o `excess_return` mede: um índice de referência (ou o CDI),
/// ou um papel do universo do Rastreador (o retorno total dele no mesmo
/// período).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Benchmark {
    Index(ReferenceIndex),
    /// O ticker, em maiúsculas.
    Asset(String),
}

impl Benchmark {
    /// O que a pessoa escreveu: primeiro o índice ([`ReferenceIndex`], pelo
    /// código ou pelo nome), senão um ticker da B3 (`ITUB4`, `KNRI11`; sem o
    /// `.SA` e sem o `F` do fracionário). `None`: nenhum dos dois.
    pub fn parse(text: &str) -> Option<Self> {
        if let Some(index) = ReferenceIndex::from_name(text) {
            return Some(Benchmark::Index(index));
        }
        let upper = text.trim().to_ascii_uppercase();
        match parse_ticker(&upper) {
            Some(ticker) if ticker.code == upper => Some(Benchmark::Asset(upper)),
            _ => None,
        }
    }

    /// Sem escolha: o índice da classe ([`ReferenceIndex::default_for`]).
    pub fn default_for(universe: Universe) -> Self {
        Benchmark::Index(ReferenceIndex::default_for(universe))
    }

    /// O código da resposta: `IBOV`, `CDI`, o ticker.
    pub fn code(&self) -> &str {
        match self {
            Benchmark::Index(index) => index.symbol(),
            Benchmark::Asset(symbol) => symbol,
        }
    }
}

#[cfg(test)]
mod tests;
