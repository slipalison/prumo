//! O rendimento do cenário: a **média de até 5 anos** do que uma cota pagou
//! (decisão 4 do dono, proposta § 3.1, `docs/estrategias.md`). É a definição
//! única: a carteira (aqui) e, depois, o universo (frentes D, F e G) passam
//! por estas funções.
//!
//! ```text
//! janela k (k = 0 … 4) = (hoje − 365·(k+1), hoje − 365·k]      pela data ex
//! a_k = o recorrente BRUTO por cota de hoje na janela k
//!       (dividendo + JCP + rendimento de FII; amortização fora onde a fonte separa)
//! ā   = (a_0 + … + a_{n−1}) ÷ n        a média, com n janelas inteiras seguidas
//! f   = o fator líquido de hoje        (JCP 17,5%, EUA 30%, FII 1)
//! u   = ā × f                          o rendimento por cota do cenário
//! u12 = a_0 × f                        os 12 meses, sempre ao lado
//! ```
//!
//! - **Janela inteira**: a janela k só conta se o primeiro provento conhecido
//!   tem data ex até o começo dela (a regra de `estimate::usual`); janela
//!   inteira sem pagamento conta zero.
//! - **Fontes**: a janela 0 das ações e FIIs da B3 vem dos anúncios da B3, com
//!   o rótulo (o JCP se separa, a amortização sai); as outras janelas, e tudo
//!   de EUA, ETF e BDR, do histórico do Yahoo (cotas de hoje, sem rótulo).
//! - **Guarda-corpos**: os 12 meses ao lado; as marcas `cut`, `grew`,
//!   `falling`, `rising`, `outlier_year`; quem não pagou nada em 12 meses conta
//!   zero (`stopped`); fontes que não fecham ficam só com a janela 0
//!   (`sources_disagree`); histórico curto, ainda não lido ou de menos de um
//!   ano tem marca própria.
//! - **Nunca pagou** (nenhum provento em fonte nenhuma, com o histórico lido):
//!   conta zero, com a marca `never_paid` (a decisão 7 do dono: quem não pagou
//!   nada em 12 meses conta zero).
//! - **Paga há menos de um ano** (o primeiro provento tem menos de 365 dias):
//!   não há janela inteira para a média, e o cenário conta o que a cota pagou
//!   nos 12 meses (`u = u12`), com a marca `insufficient_history`. É a mesma
//!   regra da decisão 7 olhando o outro lado: sem média, valem os 12 meses
//!   (zero se nada, o que pagou se pagou), como a Renda estima.
//! - **Calendário**: o que a cota pagou em cada mês nos 12 meses, escalado
//!   para a média (`v[k] = v12[k] × u ÷ u12`): a média diz quanto, os 12 meses
//!   dizem em que mês.

use rust_decimal::Decimal;
use time::{Date, Duration, OffsetDateTime};

use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::income::estimate::{
    pick_source_within, shares_after, EstimateSource, US_DIVIDEND_WITHHOLDING_RATE,
};
use crate::domain::income::{jcp_withholding_rate, today_in_brazil, IncomeKind, TRAILING_DAYS};
use crate::domain::income_auto::{cash_kind, ex_date_after, CashAnnouncement, StockAnnouncement};
use crate::domain::questionnaire::{EtfEvidence, EtfType, EtfVenue, Resolution};

/// Quantas janelas de 365 dias, no máximo, entram na média.
pub const MAX_WINDOWS: usize = 5;

/// Os 12 meses "cortaram" quando ficam em até 75% da média das janelas
/// anteriores; "cresceram" a partir de 125%.
const CUT_RATIO: Decimal = Decimal::from_parts(75, 0, 0, false, 2);
const GREW_RATIO: Decimal = Decimal::from_parts(125, 0, 0, false, 2);
/// Ano fora do padrão: mais de duas vezes a mediana das outras janelas.
const OUTLIER_RATIO: Decimal = Decimal::TWO;
/// O Yahoo e a B3 "não fecham" na janela 0 quando diferem mais de 25%.
const SOURCES_TOLERANCE: Decimal = Decimal::from_parts(25, 0, 0, false, 2);

/// Gatilho do IR sobre dividendos de ação do Brasil (Lei 9.250/1995, art.
/// 6º-A, pela Lei 15.270/2025, desde 1/1/2026): acima de R$ 50.000 pagos pela
/// mesma empresa à pessoa no mês, 10% sobre o total.
pub const DIVIDEND_MONTHLY_THRESHOLD: Decimal = Decimal::from_parts(50_000, 0, 0, false, 0);
/// A alíquota acima do gatilho.
pub const DIVIDEND_ABOVE_THRESHOLD_RATE: Decimal = Decimal::from_parts(10, 0, 0, false, 2);
/// IR na fonte na distribuição do ETF de renda variável da B3 (Lei
/// 14.754/2023, art. 24): 15%.
pub const ETF_EQUITY_RATE: Decimal = Decimal::from_parts(15, 0, 0, false, 2);
/// A maior alíquota do ETF de renda fixa da B3 (Lei 13.043/2014, art. 2º, I:
/// prazo médio de até 180 dias): 25%.
pub const ETF_FIXED_INCOME_MAX_RATE: Decimal = Decimal::from_parts(25, 0, 0, false, 2);

/// Um provento por cota **de hoje** (o desdobramento já descontado), bruto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Payout {
    pub ex_date: Date,
    /// A data de pagamento, quando a fonte diz (a B3 diz; o Yahoo não).
    pub pay_date: Option<Date>,
    pub gross: Decimal,
    /// O tipo pelo rótulo da B3. O Yahoo não tem rótulo: vai como
    /// [`IncomeKind::Dividend`], e quem chama diz que a composição é
    /// desconhecida passando o histórico como fonte da janela 0.
    pub kind: IncomeKind,
}

/// De onde vêm os proventos de um ativo.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sources<'a> {
    /// A janela 0 com o rótulo (os anúncios da B3), quando ela é a fonte da
    /// estimativa do ativo.
    pub labeled: Option<&'a [Payout]>,
    /// O histórico longo (o Yahoo). `None`: não lido, ou o provedor não tem
    /// o papel (com `history_as_of`).
    pub history: Option<&'a [Payout]>,
    /// O dia em que o histórico foi lido. A comparação das duas fontes na
    /// janela 0 fica no período que as duas cobrem: o provento da B3 com
    /// data ex depois da leitura do Yahoo não conta contra ele. `None`: o
    /// período inteiro. Com `history` em `None`, o dia em que o provedor
    /// respondeu que não tem o papel ([`Mark::NoSourceHistory`]).
    pub history_as_of: Option<Date>,
}

/// Quem retém o quê no provento, para o fator líquido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxOrigin {
    /// Ação e unit da B3: só o JCP perde IR na fonte.
    BrazilStock,
    /// FII e Fiagro: isento para a pessoa física (Lei 11.033/2004, art. 3º).
    BrazilReit,
    /// Ação, REIT e ETF cotados nos EUA: 30% retidos lá.
    UsEquity,
    /// ETF da B3 que distribui. O de renda variável (ações e cripto) tem 15%
    /// retidos na distribuição (Lei 14.754/2023, art. 24); o de renda fixa,
    /// de 15% a 25% pelo prazo médio da carteira (Lei 13.043/2014, art. 2º),
    /// que o Prumo não lê: a conta usa os 25% e marca
    /// [`Mark::EtfTaxByDuration`]. A mesma origem dentro e fora da carteira
    /// ([`TaxOrigin::b3_etf`]).
    B3Etf { fixed_income: bool },
    /// BDR: como recebido; o IR da declaração (15% menos o crédito de fora)
    /// está em aberto e não é descontado.
    B3Other,
}

impl TaxOrigin {
    /// A origem de um ativo que paga provento. `None` para quem não tem
    /// histórico de proventos por cota (cripto, renda fixa, os Treasuries, que
    /// seguem o contrato).
    pub fn of(class: AssetClass, market: Market) -> Option<Self> {
        match (market, class) {
            (Market::B3, AssetClass::BrStocks) => Some(TaxOrigin::BrazilStock),
            (Market::B3, AssetClass::BrReits) => Some(TaxOrigin::BrazilReit),
            (Market::B3, _) => Some(TaxOrigin::B3Other),
            (Market::Us, _) => Some(TaxOrigin::UsEquity),
            _ => None,
        }
    }

    /// A origem de um ETF da B3: renda fixa quando a lista da B3 o põe em
    /// ETF-RF. A rodada dos ETFs de fora e a carteira passam por aqui.
    pub fn b3_etf(fixed_income: bool) -> Self {
        TaxOrigin::B3Etf { fixed_income }
    }

    /// A origem de um ativo da carteira: o ETF da B3 pela identificação do
    /// questionário (a lista da B3; fora dela, o tipo sugerido), o resto
    /// pela classe ([`TaxOrigin::of`]). Assim o mesmo ETF tem o mesmo fator
    /// dentro e fora da carteira, em qualquer classe em que foi cadastrado.
    pub fn of_asset(class: AssetClass, market: Market, resolution: &Resolution) -> Option<Self> {
        let b3_etf = resolution
            .identity
            .as_ref()
            .filter(|id| market == Market::B3 && id.venue == EtfVenue::B3);
        match b3_etf {
            Some(id) => Some(TaxOrigin::b3_etf(match id.evidence {
                EtfEvidence::B3ListFixedIncome => true,
                EtfEvidence::B3List => false,
                _ => resolution.suggested == Some(EtfType::FixedIncome),
            })),
            None => TaxOrigin::of(class, market),
        }
    }
}

/// Uma marca do rendimento: informa, nunca muda a conta da ordem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// A média tem `years` janelas (menos de 5).
    ShortHistory { years: u8 },
    /// O histórico longo ainda não foi lido: o cenário usa os 12 meses.
    HistoryPending,
    /// O provedor do histórico não tem o papel (o Yahoo respondeu 404): o
    /// cenário usa os 12 meses da B3, ou fica sem rendimento quando o
    /// histórico era a única fonte.
    NoSourceHistory,
    /// O primeiro provento tem menos de um ano: sem janela inteira para a
    /// média, o cenário conta os 12 meses (`u = u12`).
    InsufficientHistory,
    /// Nenhum provento conhecido, com o histórico lido: conta zero.
    NeverPaid,
    /// Não pagou nada nos 12 meses: o rendimento do cenário é zero.
    Stopped,
    /// Os 12 meses ficaram `percent`% abaixo da média das janelas anteriores
    /// (negativo).
    Cut { percent: Decimal },
    /// Os 12 meses ficaram `percent`% acima da média das janelas anteriores.
    Grew { percent: Decimal },
    /// Cada janela menor que a anterior, em 3 ou mais.
    Falling,
    /// Cada janela maior que a anterior, em 3 ou mais.
    Rising,
    /// A janela `window` (0 = os 12 meses) passou de 2 × a mediana das outras.
    OutlierYear { window: u8 },
    /// O total do Yahoo na janela 0 difere do da B3 em mais de 25%: o
    /// histórico não está na mesma base de cotas, e o cenário fica com a
    /// janela 0.
    SourcesDisagree { yahoo: Decimal, b3: Decimal },
    /// A amortização da janela 0 (por cota) que ficou fora da renda.
    AmortizationExcluded { amount: Decimal },
    /// Janela 0 de uma ação da B3 pelo Yahoo: sem rótulo, o JCP não se separa
    /// e o fator vai a 0,825 (o conservador).
    TaxCompositionUnknown,
    /// BDR: o IR da declaração não está descontado.
    TaxNotDeducted,
    /// ETF de renda fixa da B3: a alíquota vai de 15% a 25% pelo prazo
    /// médio da carteira; a conta usa a maior.
    EtfTaxByDuration,
}

impl Mark {
    pub fn code(&self) -> &'static str {
        match self {
            Mark::ShortHistory { .. } => "short_history",
            Mark::HistoryPending => "history_pending",
            Mark::NoSourceHistory => "no_source_history",
            Mark::InsufficientHistory => "insufficient_history",
            Mark::NeverPaid => "never_paid",
            Mark::Stopped => "stopped",
            Mark::Cut { .. } => "cut",
            Mark::Grew { .. } => "grew",
            Mark::Falling => "falling",
            Mark::Rising => "rising",
            Mark::OutlierYear { .. } => "outlier_year",
            Mark::SourcesDisagree { .. } => "sources_disagree",
            Mark::AmortizationExcluded { .. } => "amortization_excluded",
            Mark::TaxCompositionUnknown => "tax_composition_unknown",
            Mark::TaxNotDeducted => "tax_not_deducted",
            Mark::EtfTaxByDuration => "etf_tax_by_duration",
        }
    }
}

/// O rendimento por cota de um ativo, nas duas bases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioIncome {
    /// `a_k`, bruto por cota de hoje, da janela mais nova para a mais velha.
    /// `None` = janela sem dado (antes do primeiro provento, ou não lida), que
    /// é diferente de `Some(0)`: janela inteira sem pagamento.
    pub windows: [Option<Decimal>; MAX_WINDOWS],
    /// Quantas janelas entram na média (`n`, de 0 a 5).
    pub count: u8,
    /// `ā`, a média bruta.
    pub average_gross: Decimal,
    /// `a_0`, os 12 meses brutos (sem amortização).
    pub recent_gross: Decimal,
    /// `f`, de 0 a 1.
    pub net_factor: Decimal,
    /// `u`: o líquido por cota por ano pela média (os 12 meses com
    /// `insufficient_history`, zero com `never_paid` e `stopped`). Sempre
    /// presente: `Option` para o rendimento sem preço do resto do domínio.
    pub unit: Option<Decimal>,
    /// `u12`: o líquido por cota pelos 12 meses.
    pub unit_12m: Decimal,
    /// `v[k]`: o líquido por cota pago em cada mês do calendário (janeiro a
    /// dezembro), escalado para a média: `Σ months = u`.
    pub months: [Decimal; 12],
    /// O mesmo pelos 12 meses: `Σ months_12m = u12`.
    pub months_12m: [Decimal; 12],
    /// A parte de JCP nos 12 meses (pelo rótulo da B3).
    pub jcp_share: Decimal,
    pub first_payment: Option<Date>,
    pub marks: Vec<Mark>,
}

impl ScenarioIncome {
    pub fn has(&self, code: &str) -> bool {
        self.marks.iter().any(|m| m.code() == code)
    }

    /// O mesmo cenário noutra moeda (`rate` unidades da nova por unidade da
    /// guardada): os valores por cota vezes o câmbio; contagem, fator, parte
    /// de JCP e marcas não mudam. A renda dos EUA fica guardada em dólar e
    /// vira reais na leitura, pelo mesmo câmbio do preço.
    #[must_use]
    pub fn converted(&self, rate: Decimal) -> Self {
        let times = |v: Decimal| v * rate;
        Self {
            windows: self.windows.map(|w| w.map(times)),
            average_gross: times(self.average_gross),
            recent_gross: times(self.recent_gross),
            unit: self.unit.map(times),
            unit_12m: times(self.unit_12m),
            months: self.months.map(times),
            months_12m: self.months_12m.map(times),
            ..self.clone()
        }
    }
}

/// A janela `k` em datas ex: `(hoje − 365·(k+1), hoje − 365·k]`.
fn window_bounds(today: Date, k: usize) -> (Date, Date) {
    let days = |n: usize| Duration::days(TRAILING_DAYS * n as i64);
    (
        today.saturating_sub(days(k + 1)),
        today.saturating_sub(days(k)),
    )
}

fn in_window(payout: &Payout, today: Date, k: usize) -> bool {
    let (start, end) = window_bounds(today, k);
    payout.ex_date > start && payout.ex_date <= end
}

fn recurring(kind: IncomeKind) -> bool {
    kind != IncomeKind::Amortization
}

/// O fator líquido de hoje (proposta § 3.1). `jcp_share` é a parte de JCP no
/// bruto dos 12 meses pelo rótulo da B3; `None` quando a janela 0 veio sem
/// rótulo. `jcp_rate` é a alíquota do JCP do último ano revisado.
pub fn net_factor(
    origin: TaxOrigin,
    jcp_share: Option<Decimal>,
    jcp_rate: Decimal,
) -> (Decimal, Option<Mark>) {
    match origin {
        TaxOrigin::BrazilStock => match jcp_share {
            Some(share) => (
                Decimal::ONE - share.clamp(Decimal::ZERO, Decimal::ONE) * jcp_rate,
                None,
            ),
            None => (Decimal::ONE - jcp_rate, Some(Mark::TaxCompositionUnknown)),
        },
        TaxOrigin::BrazilReit => (Decimal::ONE, None),
        TaxOrigin::UsEquity => (Decimal::ONE - US_DIVIDEND_WITHHOLDING_RATE, None),
        TaxOrigin::B3Etf {
            fixed_income: false,
        } => (Decimal::ONE - ETF_EQUITY_RATE, None),
        TaxOrigin::B3Etf { fixed_income: true } => (
            Decimal::ONE - ETF_FIXED_INCOME_MAX_RATE,
            Some(Mark::EtfTaxByDuration),
        ),
        TaxOrigin::B3Other => (Decimal::ONE, Some(Mark::TaxNotDeducted)),
    }
}

/// O dividendo de ação do Brasil que a mesma empresa paga à pessoa no mês,
/// líquido: acima de [`DIVIDEND_MONTHLY_THRESHOLD`], 10% sobre o total.
pub fn net_dividend(gross_in_month: Decimal) -> Decimal {
    if gross_in_month > DIVIDEND_MONTHLY_THRESHOLD {
        gross_in_month * (Decimal::ONE - DIVIDEND_ABOVE_THRESHOLD_RATE)
    } else {
        gross_in_month
    }
}

/// A média, os 12 meses e as marcas de divergência de janelas já inteiras
/// (`windows[0]` = os 12 meses). `stopped` quando os 12 meses são zero.
fn summarize(windows: &[Decimal]) -> (Decimal, Vec<Mark>) {
    let mut marks = Vec::new();
    let n = windows.len();
    let Some(&recent) = windows.first() else {
        return (Decimal::ZERO, marks);
    };
    if n < MAX_WINDOWS {
        marks.push(Mark::ShortHistory {
            years: u8::try_from(n).unwrap_or(u8::MAX),
        });
    }
    if recent <= Decimal::ZERO {
        marks.push(Mark::Stopped);
        return (Decimal::ZERO, marks);
    }
    let average = windows.iter().copied().sum::<Decimal>() / Decimal::from(n);
    if n >= 2 {
        let previous = windows[1..].iter().copied().sum::<Decimal>() / Decimal::from(n - 1);
        if previous > Decimal::ZERO {
            let percent = ((recent / previous - Decimal::ONE) * Decimal::ONE_HUNDRED).round_dp(2);
            if recent <= previous * CUT_RATIO {
                marks.push(Mark::Cut { percent });
            } else if recent >= previous * GREW_RATIO {
                marks.push(Mark::Grew { percent });
            }
        }
        if n >= 3 && windows.windows(2).all(|w| w[0] > w[1]) {
            marks.push(Mark::Rising);
        }
        if n >= 3 && windows.windows(2).all(|w| w[0] < w[1]) {
            marks.push(Mark::Falling);
        }
        if let Some(window) = outlier(windows) {
            marks.push(Mark::OutlierYear {
                window: u8::try_from(window).unwrap_or(u8::MAX),
            });
        }
    }
    (average, marks)
}

/// A primeira janela maior que 2 × a mediana das outras.
fn outlier(windows: &[Decimal]) -> Option<usize> {
    (0..windows.len()).find(|&k| {
        let mut others: Vec<Decimal> = windows
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != k)
            .map(|(_, v)| *v)
            .collect();
        others.sort();
        let m = others.len();
        if m == 0 {
            return false;
        }
        let median = if m % 2 == 1 {
            others[m / 2]
        } else {
            (others[m / 2 - 1] + others[m / 2]) / Decimal::TWO
        };
        median > Decimal::ZERO && windows[k] > median * OUTLIER_RATIO
    })
}

/// As duas fontes da janela 0 que não fecham.
struct Disagreement {
    yahoo: Decimal,
    b3: Decimal,
    /// A B3 não tem nada no período e o Yahoo tem.
    b3_silent: bool,
}

/// A guarda das fontes (proposta § 3.1): o total do Yahoo na janela 0
/// contra o da B3, **no período que as duas cobrem** (até o dia em que o
/// Yahoo foi lido: o provento que ficou ex depois disso só a B3 tem). Fecha
/// quando o Yahoo bate com o recorrente da B3 ou com o recorrente mais a
/// amortização (o Yahoo pode trazer a amortização ou não). Sem período em
/// comum, nada a comparar.
fn sources_disagree(
    labeled: &[Payout],
    history: &[Payout],
    as_of: Option<Date>,
    today: Date,
) -> Option<Disagreement> {
    let (start, end) = window_bounds(today, 0);
    let end = as_of.map_or(end, |at| at.min(end));
    if end <= start {
        return None;
    }
    let covered = |p: &&Payout| p.ex_date > start && p.ex_date <= end;
    let yahoo: Decimal = history.iter().filter(covered).map(|p| p.gross).sum();
    let recurring_b3: Decimal = labeled
        .iter()
        .filter(covered)
        .filter(|p| recurring(p.kind))
        .map(|p| p.gross)
        .sum();
    let b3: Decimal = labeled.iter().filter(covered).map(|p| p.gross).sum();
    let off = |reference: Decimal| {
        reference <= Decimal::ZERO || ((yahoo / reference) - Decimal::ONE).abs() > SOURCES_TOLERANCE
    };
    if b3 <= Decimal::ZERO {
        return (yahoo > Decimal::ZERO).then_some(Disagreement {
            yahoo,
            b3,
            b3_silent: true,
        });
    }
    (off(recurring_b3) && off(b3)).then_some(Disagreement {
        yahoo,
        b3,
        b3_silent: false,
    })
}

/// O papel cujo histórico era a única fonte e o provedor não tem: nenhum
/// valor, rendimento sem número (`unit` em `None`) e a marca que diz por quê
/// (não é "nunca pagou" nem "em leitura").
fn without_history(origin: TaxOrigin, jcp_rate: Decimal) -> ScenarioIncome {
    ScenarioIncome {
        windows: [None; MAX_WINDOWS],
        count: 0,
        average_gross: Decimal::ZERO,
        recent_gross: Decimal::ZERO,
        net_factor: net_factor(origin, None, jcp_rate).0,
        unit: None,
        unit_12m: Decimal::ZERO,
        months: [Decimal::ZERO; 12],
        months_12m: [Decimal::ZERO; 12],
        jcp_share: Decimal::ZERO,
        first_payment: None,
        marks: vec![Mark::NoSourceHistory],
    }
}

/// O que se sabe do histórico do Yahoo de um papel.
#[derive(Debug, Clone, Copy)]
pub enum YahooRead<'a> {
    /// Ainda não lido.
    NotYet,
    /// O provedor respondeu, no instante dado, que não tem o papel.
    Missing(OffsetDateTime),
    /// Lido no instante dado (por cota de hoje, na moeda da conta).
    Read(&'a [Payout], OffsetDateTime),
}

/// Por que não há janela inteira para a média.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Short {
    No,
    /// Nenhum provento conhecido.
    NeverPaid,
    /// O primeiro provento tem menos de 365 dias.
    UnderAYear,
}

/// O rendimento do cenário de um ativo, das fontes que há. `None` sem fonte
/// nenhuma (nem a B3 nem o histórico).
pub fn scenario(sources: Sources<'_>, origin: TaxOrigin, today: Date) -> Option<ScenarioIncome> {
    let jcp_rate = jcp_withholding_rate(today);
    // A fonte da janela 0: a B3 com rótulo, senão o histórico.
    let (recent_source, labeled) = match (sources.labeled, sources.history) {
        (Some(labeled), _) => (labeled, true),
        (None, Some(history)) => (history, false),
        (None, None) => {
            return sources
                .history_as_of
                .map(|_| without_history(origin, jcp_rate));
        }
    };
    let window0: Vec<&Payout> = recent_source
        .iter()
        .filter(|p| in_window(p, today, 0))
        .collect();
    let recent_gross: Decimal = window0
        .iter()
        .filter(|p| recurring(p.kind))
        .map(|p| p.gross)
        .sum();
    let amortization: Decimal = window0
        .iter()
        .filter(|p| !recurring(p.kind))
        .map(|p| p.gross)
        .sum();
    let jcp_gross: Decimal = window0
        .iter()
        .filter(|p| p.kind == IncomeKind::Jcp)
        .map(|p| p.gross)
        .sum();
    let jcp_share = if labeled && recent_gross > Decimal::ZERO {
        jcp_gross / recent_gross
    } else {
        Decimal::ZERO
    };
    let (factor, tax_mark) = net_factor(origin, labeled.then_some(jcp_share), jcp_rate);

    let mut marks = Vec::new();
    let first_payment = recent_source
        .iter()
        .chain(sources.history.unwrap_or(&[]))
        .map(|p| p.ex_date)
        .min();
    let mut windows: [Option<Decimal>; MAX_WINDOWS] = [None; MAX_WINDOWS];
    windows[0] = Some(recent_gross);
    let mut whole = vec![recent_gross];
    let mut short = Short::No;
    let mut b3_silent = false;
    match sources.history {
        None if sources.history_as_of.is_some() => marks.push(Mark::NoSourceHistory),
        None => marks.push(Mark::HistoryPending),
        Some(history) => {
            if first_payment.is_none() {
                short = Short::NeverPaid;
            } else if first_payment.is_some_and(|first| first > window_bounds(today, 0).0) {
                // Menos de um ano: nada a comparar com a média (antes da
                // guarda das fontes, que veria o Yahoo vazio contra a B3).
                short = Short::UnderAYear;
            } else if let Some(disagree) = labeled
                .then(|| sources_disagree(recent_source, history, sources.history_as_of, today))
                .flatten()
            {
                b3_silent = disagree.b3_silent;
                marks.push(Mark::SourcesDisagree {
                    yahoo: disagree.yahoo,
                    b3: disagree.b3,
                });
            } else if let Some(first) = first_payment {
                for (k, slot) in windows.iter_mut().enumerate().skip(1) {
                    let (start, _) = window_bounds(today, k);
                    if first > start {
                        break;
                    }
                    let gross: Decimal = history
                        .iter()
                        .filter(|p| in_window(p, today, k))
                        .map(|p| p.gross)
                        .sum();
                    *slot = Some(gross);
                    whole.push(gross);
                }
            }
        }
    }

    let unit_12m = recent_gross * factor;
    let months_12m = calendar(&window0, origin, labeled, jcp_rate, factor);
    let (unit, months, count) = if short == Short::No {
        let (average, found) = summarize(&whole);
        // A B3 sem nada com o Yahoo pagando não é "parou": as fontes não
        // fecham (ISIN que mudou, lista vazia), e a conta fica nos 12 meses.
        marks.extend(
            found
                .into_iter()
                .filter(|m| !(b3_silent && *m == Mark::Stopped)),
        );
        let unit = average * factor;
        let months = if unit_12m > Decimal::ZERO {
            months_12m.map(|v| v * unit / unit_12m)
        } else {
            [Decimal::ZERO; 12]
        };
        (
            Some(unit),
            months,
            u8::try_from(whole.len()).unwrap_or(u8::MAX),
        )
    } else {
        // Sem janela inteira: valem os 12 meses (zero quando nunca pagou).
        marks.push(match short {
            Short::NeverPaid => Mark::NeverPaid,
            _ => Mark::InsufficientHistory,
        });
        (Some(unit_12m), months_12m, 0)
    };
    let average_gross = if count == 0 {
        Decimal::ZERO
    } else {
        whole.iter().copied().sum::<Decimal>() / Decimal::from(whole.len())
    };
    if amortization > Decimal::ZERO {
        marks.push(Mark::AmortizationExcluded {
            amount: amortization,
        });
    }
    // Quem nunca pagou não tem imposto a descontar: a marca do IR seria ruído.
    if short != Short::NeverPaid {
        marks.extend(tax_mark);
    }
    if short != Short::No {
        windows = [None; MAX_WINDOWS];
        windows[0] = Some(recent_gross);
    }
    Some(ScenarioIncome {
        windows,
        count,
        average_gross,
        recent_gross,
        net_factor: factor,
        unit,
        unit_12m,
        months,
        months_12m,
        jcp_share,
        first_payment,
        marks,
    })
}

/// O calendário dos 12 meses: o líquido recorrente por cota no mês do
/// pagamento (a B3 diz) ou da data ex. Cada pagamento perde o que é dele (o
/// JCP pelo rótulo), então `Σ = a_0 × f`.
fn calendar(
    window0: &[&Payout],
    origin: TaxOrigin,
    labeled: bool,
    jcp_rate: Decimal,
    factor: Decimal,
) -> [Decimal; 12] {
    let mut out = [Decimal::ZERO; 12];
    for payout in window0.iter().filter(|p| recurring(p.kind)) {
        let net = match origin {
            TaxOrigin::BrazilStock if labeled => {
                if payout.kind == IncomeKind::Jcp {
                    payout.gross * (Decimal::ONE - jcp_rate)
                } else {
                    payout.gross
                }
            }
            _ => payout.gross * factor,
        };
        let month = payout.pay_date.unwrap_or(payout.ex_date).month();
        out[usize::from(u8::from(month)) - 1] += net;
    }
    out
}

/// De onde veio a janela 0 de um ativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecentSource {
    /// Os anúncios da B3, com rótulo (o JCP se separa, a amortização sai).
    B3,
    /// O histórico do Yahoo, sem rótulo.
    Yahoo,
}

impl RecentSource {
    pub fn as_str(self) -> &'static str {
        match self {
            RecentSource::B3 => "b3",
            RecentSource::Yahoo => "yahoo",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "b3" => Some(RecentSource::B3),
            "yahoo" => Some(RecentSource::Yahoo),
            _ => None,
        }
    }
}

/// Os anúncios em dinheiro da B3 de um papel como proventos por cota **de
/// hoje**: cada valor dividido pelos desdobramentos, bonificações e
/// grupamentos com data com no mesmo dia ou depois (`shares_after`), a data ex
/// no pregão seguinte à data com e o tipo pelo rótulo. É a conversão única: a
/// carteira (`b3_cash_announcements`) e o universo (`market_dividends`) passam
/// por ela.
pub fn labeled_payouts(
    cash: &[CashAnnouncement],
    stock: &[StockAnnouncement],
    class: AssetClass,
    today: Date,
) -> Vec<Payout> {
    cash.iter()
        .filter_map(|c| {
            let gross = c
                .rate
                .checked_div(shares_after(c.record_date, stock, today))?;
            Some(Payout {
                ex_date: ex_date_after(c.record_date),
                pay_date: c.pay_date,
                gross,
                kind: cash_kind(&c.label, class),
            })
        })
        .collect()
}

/// O histórico do Yahoo (data ex, valor na moeda dele) em reais por cota de
/// hoje (o Yahoo já ajusta os desdobramentos), sem rótulo.
pub fn history_payouts(
    events: impl IntoIterator<Item = (Date, Decimal)>,
    rate: Decimal,
) -> Vec<Payout> {
    events
        .into_iter()
        .map(|(ex_date, amount)| Payout {
            ex_date,
            pay_date: None,
            gross: amount * rate,
            kind: IncomeKind::Dividend,
        })
        .collect()
}

/// Os anúncios da B3 de um papel e quando o emissor foi lido.
#[derive(Debug, Clone, Copy)]
pub struct Announced<'a> {
    pub cash: &'a [CashAnnouncement],
    pub stock: &'a [StockAnnouncement],
    pub fetched_at: OffsetDateTime,
    /// Até quando a leitura da B3 vale antes de ceder ao Yahoo: o prazo de
    /// releitura de quem lê mais uma folga, para uma falha de leitura nunca
    /// trocar a fonte. Carteira:
    /// [`crate::domain::income::estimate::B3_FRESH_FOR`] (lida todo dia); universo:
    /// o prazo do emissor do rastreador mais a folga.
    pub fresh_for: Duration,
}

/// O rendimento do cenário de um papel a partir das fontes guardadas, com a
/// escolha da estimativa da Renda (`pick_source`: a B3 fresca vence; velha, o
/// Yahoo; sem Yahoo, a B3 velha). É o caminho único da carteira e do universo:
/// o mesmo papel, com os mesmos anúncios e o mesmo histórico, dá o mesmo
/// número dentro e fora da carteira. `None` sem fonte nenhuma.
pub fn scenario_of(
    announced: Option<Announced<'_>>,
    history: YahooRead<'_>,
    class: AssetClass,
    origin: TaxOrigin,
    today: Date,
    now: OffsetDateTime,
) -> Option<(ScenarioIncome, RecentSource)> {
    let picked = pick_source_within(
        announced.map(|a| (a.fetched_at, a.fresh_for)),
        matches!(history, YahooRead::Read(..)),
        now,
    );
    let labeled = match (picked, announced) {
        (Some(EstimateSource::B3), Some(found)) => {
            Some(labeled_payouts(found.cash, found.stock, class, today))
        }
        _ => None,
    };
    let source = if labeled.is_some() {
        RecentSource::B3
    } else {
        RecentSource::Yahoo
    };
    let sources = Sources {
        labeled: labeled.as_deref(),
        history: match history {
            YahooRead::Read(points, _) => Some(points),
            YahooRead::NotYet | YahooRead::Missing(_) => None,
        },
        history_as_of: match history {
            YahooRead::Read(_, at) | YahooRead::Missing(at) => Some(today_in_brazil(at)),
            YahooRead::NotYet => None,
        },
    };
    scenario(sources, origin, today).map(|income| (income, source))
}

/// O rendimento de quem paga por contrato (o cupom do Treasury americano): os
/// pagamentos líquidos dos próximos 12 meses, sem média nem marca.
pub fn contract(payments: &[(Date, Decimal)]) -> ScenarioIncome {
    let mut months = [Decimal::ZERO; 12];
    for (date, net) in payments {
        months[usize::from(u8::from(date.month())) - 1] += *net;
    }
    let total: Decimal = payments.iter().map(|(_, net)| *net).sum();
    let mut windows = [None; MAX_WINDOWS];
    windows[0] = Some(total);
    ScenarioIncome {
        windows,
        count: 1,
        average_gross: total,
        recent_gross: total,
        net_factor: Decimal::ONE,
        unit: Some(total),
        unit_12m: total,
        months,
        months_12m: months,
        jcp_share: Decimal::ZERO,
        first_payment: payments.iter().map(|(d, _)| *d).min(),
        marks: Vec::new(),
    }
}

#[cfg(test)]
mod tests;
