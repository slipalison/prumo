//! A conta do Prumo contra as classes da pesquisa.

use std::collections::BTreeMap;

use prumo::domain::movement::{Class, CrowdDay, PaperDay, Reason, TradedDay, LOOKBACK_SESSIONS};

use super::files::{Expected, Files};
use super::Inputs;

#[derive(Default)]
pub struct Outcome {
    pub rows: usize,
    pub rows_from: usize,
    pub wrong: usize,
    pub wrong_from: usize,
    /// "a deles -> a nossa", desde o começo do período cobrado.
    pub pairs: BTreeMap<String, usize>,
    /// As colunas de número fora do arredondamento do arquivo.
    pub columns: BTreeMap<String, usize>,
    pub causes: BTreeMap<String, usize>,
    pub places: Vec<String>,
}

const UNKNOWN: &str = "sem causa";

impl Outcome {
    pub fn unexplained(&self) -> usize {
        self.causes.get(UNKNOWN).copied().unwrap_or_default()
    }
}

/// O nome que a pesquisa dá à classe, com o lado contra o mercado.
fn class_name(day: &PaperDay) -> String {
    let up = day.beyond_market.unwrap_or_default() > 0.0;
    let sided = |name: &str| format!("{name}_{}", if up { "alta" } else { "queda" });
    match day.class {
        Class::NoBase => "sem_base".to_owned(),
        Class::Common => "comum".to_owned(),
        Class::Fragile => sided("fragil"),
        Class::FewTrades => sided("poucos_negocios"),
        Class::Backed => sided("com_lastro"),
        Class::Euphoria => "euforia".to_owned(),
        Class::Panic => "panico".to_owned(),
    }
}

fn reason_name(day: &PaperDay) -> &'static str {
    match day.reasons {
        [None, None] => "",
        [Some(Reason::NoPriorTrade), _] => "sem_negocio_na_vespera",
        [Some(Reason::CorporateEvent), _] => "evento_societario_ou_salto",
        [Some(Reason::ShortHistory | Reason::ZeroNormalVolume), _] => "historico_curto",
        [Some(_), None] => "menos_de_20_negocios",
        [None, Some(_)] => "fechamento_longe_do_preco_medio",
        [Some(_), Some(_)] => "menos_de_20_negocios_e_fechamento_longe",
    }
}

/// As colunas de número, com as casas do arquivo. Fica de fora o volume do
/// mercado: a pesquisa o dava pela soma em reais, em que um bloco só manda, e
/// a regra usa a mediana dos papéis.
fn numbers(day: &PaperDay, market: &CrowdDay) -> Vec<(&'static str, i32, Option<f64>)> {
    let based = |value: f64| day.z.map(|_| value);
    let (week, month) = (day.short_period.moved, day.long_period.moved);
    vec![
        ("var_mercado", 5, based(day.market)),
        ("var_anormal", 5, day.z.and(day.beyond_market)),
        ("oscilacao_normal", 5, day.z.and(day.usual_move)),
        ("z", 3, day.z),
        ("negocios_normal", 1, day.usual_trades),
        ("volume_normal", 2, day.usual_value),
        ("rv", 3, day.value_ratio),
        ("confirmacao", 3, day.follow_through),
        ("giro", 7, day.turnover),
        ("per5_var", 5, week.map(|p| p.beyond_market)),
        ("per5_z", 3, week.map(|p| p.z)),
        ("per5_rv", 3, week.map(|p| p.value_ratio)),
        ("per20_var", 5, month.map(|p| p.beyond_market)),
        ("per20_z", 3, month.map(|p| p.z)),
        ("per20_rv", 3, month.map(|p| p.value_ratio)),
        ("merc_z", 3, market.z),
        ("merc_altas", 4, share(market.counts.strong_up, market)),
        ("merc_quedas", 4, share(market.counts.strong_down, market)),
    ]
}

/// A parte dos papéis, como a pesquisa a dá: vazia com menos de 20.
fn share(count: usize, market: &CrowdDay) -> Option<f64> {
    let base = market.counts.strong_base;
    (base >= 20).then(|| count as f64 / base as f64)
}

/// Se o número da conta é o do arquivo, a menos do arredondamento dele.
fn agrees(cell: &str, places: i32, value: Option<f64>) -> bool {
    match (cell.parse::<f64>().ok(), value) {
        (None, None) => true,
        // A folga relativa é a do quociente por um número quase zero.
        (Some(a), Some(b)) => (a - b).abs() <= 0.5 * 10_f64.powi(-places) + 1e-7 * a.abs(),
        _ => false,
    }
}

pub fn same_step(a: &TradedDay, b: &TradedDay) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() <= 1e-9 * x.abs().max(1.0);
    near(a.multiplier, b.multiplier) && near(a.cash, b.cash) && a.broken == b.broken
}

/// Por que a classe mudou: o que, no próprio papel e no alcance da leitura
/// dele, é diferente da base (a mais perto do dia), ou o mercado do dia.
fn cause(inputs: &Inputs, base: &Inputs, row: &Expected) -> String {
    let near =
        |d: &TradedDay| d.session <= row.session && d.session + LOOKBACK_SESSIONS >= row.session;
    let pairs = inputs.days[row.paper]
        .iter()
        .zip(&base.days[row.paper])
        .rev()
        .filter(|(ours, _)| near(ours));
    let (mut step, mut trades) = (None, None);
    for (ours, theirs) in pairs {
        if step.is_none() && !same_step(theirs, ours) {
            step = Some(row.session - ours.session);
        }
        if trades.is_none() && ours.trades != theirs.trades {
            trades = Some(row.session - ours.session);
        }
    }
    let (ours, theirs) = (day_of(inputs, row), day_of(base, row));
    match (step, trades) {
        (Some(0), _) => "passo do próprio dia".to_owned(),
        (_, Some(0)) => "negócios do próprio dia".to_owned(),
        (Some(_), _) => "passo de um dia da janela".to_owned(),
        (None, Some(_)) => "negócios de um dia da janela".to_owned(),
        (None, None) if ours.market != theirs.market || ours.usual_move != theirs.usual_move => {
            "mediana do mercado, por outros papéis".to_owned()
        }
        (None, None) => UNKNOWN.to_owned(),
    }
}

fn day_of<'a>(inputs: &'a Inputs, row: &Expected) -> &'a PaperDay {
    &inputs.market[row.paper][row.session]
}

/// O papel-dia de uma diferença, para quem for conferir.
fn place(files: &Files, row: &Expected, pair: &str) -> String {
    format!(
        "{} {}: {pair}",
        files.papers[row.paper].symbol, files.dates[row.session]
    )
}

/// Compara linha a linha. `base`: a conta com o ajuste da pesquisa, para
/// dizer a causa de cada diferença.
pub fn compare(files: &Files, inputs: &Inputs, base: Option<&Inputs>) -> Outcome {
    let crowds = inputs.panel.crowds();
    let mut out = Outcome::default();
    for row in &files.expected {
        let day = day_of(inputs, row);
        let counts = row.session >= files.from;
        out.rows += 1;
        out.rows_from += usize::from(counts);
        let cell = |name: &str| row.cells[files.columns[name]].as_str();
        let (class, reason) = (class_name(day), reason_name(day));
        if class != cell("classe") || reason != cell("motivo") {
            let class_changed = class != cell("classe");
            out.wrong += usize::from(class_changed);
            out.wrong_from += usize::from(class_changed && counts);
            let pair = format!("{} {} -> {class} {reason}", cell("classe"), cell("motivo"));
            if let (true, true, Some(base)) = (class_changed, counts, base) {
                let cause = cause(inputs, base, row);
                out.places
                    .push(format!("{} ({cause})", place(files, row, &pair)));
                *out.causes.entry(cause).or_default() += 1;
            }
            if counts {
                *out.pairs.entry(pair).or_default() += 1;
            }
        }
        let group = files.papers[row.paper].group;
        let market = crowds.iter().find(|c| c.group == group).unwrap();
        for (name, places, value) in numbers(day, &market.days[row.session]) {
            if counts && !agrees(cell(name), places, value) {
                *out.columns.entry(name.to_owned()).or_default() += 1;
            }
        }
    }
    out
}
