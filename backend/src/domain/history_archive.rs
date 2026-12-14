//! O histórico para simulação fora das ações e fundos da B3: as regras puras.
//!
//! - **Desde quando.** Os índices que simulam a renda fixa pelo indexador
//!   (CDI, Selic, IPCA) e o dólar (PTAX) vêm desde [`SIMULATION_START`], o
//!   começo do Plano Real (decisão de 14/12/2026). O Tesouro Direto vem desde a
//!   primeira data do CSV do Tesouro Transparente (31/12/2004).
//! - **Sob demanda.** O símbolo dos EUA ou cripto que ninguém tem é buscado no
//!   Yahoo na hora em que alguém pede ([`plan`]): a primeira vez, tudo desde o
//!   primeiro pregão (a partir de [`FULL_FROM`]); depois, só a ponta, e no
//!   máximo a cada [`TIP_EVERY`]. Símbolo que a fonte não conhece fica
//!   lembrado por [`MISS_TTL`].
//! - **Limite de frequência.** Uma busca por vez em cada réplica, com
//!   [`Gate`]: espaço mínimo entre dois pedidos e um teto por minuto.
//!
//! O método e os limites estão em `docs/tesouro.md` e `docs/mercado.md`.

use std::collections::VecDeque;
use std::time::{Duration as StdDuration, Instant};

use rust_decimal::Decimal;
use time::macros::date;
use time::{Date, Duration, OffsetDateTime};

use super::income::today_in_brazil;
use super::price_check::revise_from;

/// O começo do histórico dos índices da renda fixa e do dólar: o Plano Real.
pub const SIMULATION_START: Date = date!(1995 - 01 - 01);

/// O começo do pedido "desde sempre" ao Yahoo. O `range=max` do Yahoo devolve
/// barras trimestrais; com `interval=1d` e `period1` aqui (antes de qualquer
/// pregão que ele tenha: IBM começa em 1962), vem cada pregão desde o primeiro
/// (medido com `curl` em 14/12/2026).
pub const FULL_FROM: Date = date!(1900 - 01 - 01);

/// Quanto tempo a resposta "símbolo desconhecido" vale antes de perguntar de
/// novo.
pub const MISS_TTL: Duration = Duration::hours(24);

/// Quanto tempo, no mínimo, entre duas idas à fonte pela ponta do mesmo
/// símbolo.
pub const TIP_EVERY: Duration = Duration::hours(6);

/// O que um período guardado cobre: o primeiro e o último dia com valor e
/// quantos dias têm valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coverage {
    pub first: Date,
    pub last: Date,
    pub days: u32,
}

/// Um dia de um título do Tesouro Direto, como o CSV do Tesouro Transparente
/// traz (preços e taxas da manhã). Preço `None`: título fora de venda
/// (compra) ou sem resgate (venda) naquele dia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreasuryDay {
    pub date: Date,
    /// `Taxa Compra Manha`, % ao ano.
    pub buy_rate: Option<Decimal>,
    /// `Taxa Venda Manha`, % ao ano.
    pub sell_rate: Option<Decimal>,
    /// `PU Compra Manha`: quanto custava comprar um título inteiro.
    pub buy_price: Option<Decimal>,
    /// `PU Venda Manha`: quanto o Tesouro pagava no resgate (o valor da
    /// carteira).
    pub sell_price: Option<Decimal>,
    /// `PU Base Manha`.
    pub base_price: Option<Decimal>,
}

/// Um dia de um título para gravar: a chave do título (`TD-PRE-20320101`) e
/// o dia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreasuryRow {
    pub symbol: String,
    pub day: TreasuryDay,
}

/// O que uma leitura completa do CSV do Tesouro viu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveSummary {
    /// A primeira e a última data-base do arquivo.
    pub first: Date,
    pub last: Date,
    /// Títulos diferentes (tipo e vencimento), inclusive os vencidos.
    pub bonds: usize,
    /// Linhas lidas e gravadas.
    pub rows: usize,
    /// Linhas com data ou número que não deu para ler.
    pub unreadable: usize,
}

/// O que já se sabe de um símbolo buscado sob demanda (`price_demands`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandState {
    /// `false`: a fonte respondeu que não conhece o símbolo.
    pub found: bool,
    pub currency: Option<String>,
    /// O primeiro pregão que a fonte deu.
    pub first_date: Option<Date>,
    /// A última ida à fonte (a carga inteira ou a ponta).
    pub fetched_at: OffsetDateTime,
    /// Quando a carga desde o começo terminou.
    pub full_at: Option<OffsetDateTime>,
}

/// O que o banco já tem de um símbolo, por qualquer caminho (a busca sob
/// demanda, a sincronia do Desempenho, o comparador).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cached {
    pub demand: Option<DemandState>,
    /// Até onde, para trás, a fonte já foi consultada (`price_coverage`).
    pub covered_from: Option<Date>,
    /// O último fechamento guardado.
    pub last: Option<Date>,
}

/// O que fazer com um pedido de histórico.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// A fonte disse há pouco que não conhece o símbolo.
    Unknown,
    /// Já está tudo guardado: nada vai à rede.
    Cached,
    /// O passado está guardado; falta a ponta, de `from` até hoje.
    Tip { from: Date },
    /// Nada (ou não o bastante) guardado: tudo desde [`FULL_FROM`].
    Full,
}

/// Decide o pedido de histórico de um símbolo desde `from`, com o relógio em
/// `now`:
///
/// - a fonte disse que não conhece o símbolo há menos de [`MISS_TTL`]:
///   [`Plan::Unknown`];
/// - o passado não está guardado desde `from` (nem a carga inteira terminou),
///   ou a carga inteira não deixou fechamento e tem mais de [`TIP_EVERY`]:
///   [`Plan::Full`];
/// - o último fechamento é de antes de hoje e a última ida à fonte tem mais de
///   [`TIP_EVERY`]: a ponta, desde o dia seguinte ao último guardado ou desde
///   a revisão dos últimos dias ([`revise_from`]), o que vier antes;
/// - senão, [`Plan::Cached`].
pub fn plan(cached: &Cached, from: Date, now: OffsetDateTime) -> Plan {
    let demand = cached.demand.as_ref();
    if demand.is_some_and(|d| !d.found && now - d.fetched_at < MISS_TTL) {
        return Plan::Unknown;
    }
    let full = demand.is_some_and(|d| d.found && d.full_at.is_some());
    let asked_lately = demand.is_some_and(|d| d.found && now - d.fetched_at < TIP_EVERY);
    let covered = full || cached.covered_from.is_some_and(|c| c <= from);
    let Some(last) = cached.last.filter(|_| covered) else {
        // A carga inteira rodou há pouco e não sobrou fechamento (só o pregão
        // aberto, todos ruins): não pede tudo de novo antes de seis horas.
        return if full && asked_lately {
            Plan::Cached
        } else {
            Plan::Full
        };
    };
    let today = today_in_brazil(now);
    if last >= today || asked_lately {
        return Plan::Cached;
    }
    let next = last + Duration::days(1);
    Plan::Tip {
        from: next.min(revise_from(now)),
    }
}

/// A vez de ir à fonte, numa réplica: um pedido a cada `spacing` e no máximo
/// `per_minute` por minuto. Quem chama guarda o `Gate` atrás de um mutex (uma
/// busca por vez).
#[derive(Debug)]
pub struct Gate {
    spacing: StdDuration,
    per_minute: usize,
    last: Option<Instant>,
    recent: VecDeque<Instant>,
}

const MINUTE: StdDuration = StdDuration::from_secs(60);

impl Gate {
    pub fn new(spacing: StdDuration, per_minute: usize) -> Self {
        Self {
            spacing,
            per_minute: per_minute.max(1),
            last: None,
            recent: VecDeque::new(),
        }
    }

    /// Pede a vez em `now`. `Ok`: quanto esperar antes do pedido (a vez fica
    /// reservada para `now` mais a espera). `Err`: o teto do minuto já foi;
    /// quanto falta para abrir uma vaga.
    pub fn admit(&mut self, now: Instant) -> Result<StdDuration, StdDuration> {
        while self
            .recent
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= MINUTE)
        {
            self.recent.pop_front();
        }
        if self.recent.len() >= self.per_minute {
            let oldest = self.recent.front().copied().unwrap_or(now);
            return Err(MINUTE.saturating_sub(now.saturating_duration_since(oldest)));
        }
        let start = self.last.map_or(now, |last| (last + self.spacing).max(now));
        self.last = Some(start);
        self.recent.push_back(start);
        Ok(start.saturating_duration_since(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    const NOW: OffsetDateTime = datetime!(2026-12-14 15:00 UTC);
    const TODAY: Date = date!(2026 - 12 - 14);

    fn demand(found: bool, fetched_at: OffsetDateTime, full: bool) -> DemandState {
        DemandState {
            found,
            currency: found.then(|| "USD".to_owned()),
            first_date: found.then_some(date!(1986 - 03 - 13)),
            fetched_at,
            full_at: full.then_some(fetched_at),
        }
    }

    #[test]
    fn nothing_stored_asks_everything() {
        assert_eq!(
            plan(&Cached::default(), date!(1995 - 01 - 01), NOW),
            Plan::Full
        );
        // Guardado só desde 2020 (o símbolo de uma carteira): pedir 1995 traz tudo.
        let held = Cached {
            demand: None,
            covered_from: Some(date!(2020 - 01 - 01)),
            last: Some(TODAY - Duration::days(1)),
        };
        assert_eq!(plan(&held, date!(1995 - 01 - 01), NOW), Plan::Full);
        // A fonte consultada desde antes, mas nada guardado: tudo de novo.
        let empty = Cached {
            covered_from: Some(date!(1990 - 01 - 01)),
            ..Cached::default()
        };
        assert_eq!(plan(&empty, date!(1995 - 01 - 01), NOW), Plan::Full);
        // A carga inteira de há pouco não deixou fechamento (o símbolo que
        // estreou hoje): espera seis horas para pedir de novo.
        let debut = Cached {
            demand: Some(demand(true, NOW - Duration::hours(1), true)),
            covered_from: Some(FULL_FROM),
            last: None,
        };
        assert_eq!(plan(&debut, FULL_FROM, NOW), Plan::Cached);
        let later = Cached {
            demand: Some(demand(true, NOW - Duration::hours(7), true)),
            ..debut
        };
        assert_eq!(plan(&later, FULL_FROM, NOW), Plan::Full);
    }

    #[test]
    fn an_unknown_symbol_is_remembered_for_a_day() {
        let miss = Cached {
            demand: Some(demand(false, NOW - Duration::hours(23), false)),
            ..Cached::default()
        };
        assert_eq!(plan(&miss, FULL_FROM, NOW), Plan::Unknown);
        let old_miss = Cached {
            demand: Some(demand(false, NOW - Duration::hours(25), false)),
            ..Cached::default()
        };
        assert_eq!(plan(&old_miss, FULL_FROM, NOW), Plan::Full);
    }

    #[test]
    fn a_full_load_serves_any_start_and_only_the_tip_is_asked() {
        let yesterday = TODAY - Duration::days(1);
        let fresh = Cached {
            demand: Some(demand(true, NOW - Duration::hours(1), true)),
            covered_from: Some(FULL_FROM),
            last: Some(yesterday),
        };
        // Pedido há uma hora: nada vai à rede, de qualquer começo.
        assert_eq!(plan(&fresh, date!(1970 - 01 - 01), NOW), Plan::Cached);
        assert_eq!(plan(&fresh, FULL_FROM, NOW), Plan::Cached);
        // Pedido há sete horas: a ponta, desde a revisão dos últimos dias.
        let stale = Cached {
            demand: Some(demand(true, NOW - Duration::hours(7), true)),
            ..fresh.clone()
        };
        assert_eq!(
            plan(&stale, FULL_FROM, NOW),
            Plan::Tip {
                from: revise_from(NOW)
            }
        );
        // Parado há um mês: desde o dia seguinte ao último guardado.
        let behind = Cached {
            last: Some(date!(2026 - 11 - 10)),
            ..stale.clone()
        };
        assert_eq!(
            plan(&behind, FULL_FROM, NOW),
            Plan::Tip {
                from: date!(2026 - 11 - 11)
            }
        );
        // O fechamento de hoje já guardado: nada a pedir.
        let current = Cached {
            last: Some(TODAY),
            ..stale
        };
        assert_eq!(plan(&current, FULL_FROM, NOW), Plan::Cached);
    }

    #[test]
    fn a_held_symbol_covered_from_the_start_only_asks_the_tip() {
        let held = Cached {
            demand: None,
            covered_from: Some(date!(2010 - 01 - 01)),
            last: Some(date!(2026 - 12 - 11)),
        };
        assert_eq!(
            plan(&held, date!(2015 - 06 - 01), NOW),
            Plan::Tip {
                from: revise_from(NOW)
            }
        );
    }

    #[test]
    fn the_gate_spaces_requests_and_caps_the_minute() {
        let start = Instant::now();
        let mut gate = Gate::new(StdDuration::from_secs(1), 3);
        assert_eq!(gate.admit(start), Ok(StdDuration::ZERO));
        // Logo depois: espera o espaço do primeiro.
        assert_eq!(
            gate.admit(start + StdDuration::from_millis(200)),
            Ok(StdDuration::from_millis(800))
        );
        // A terceira vez vai para depois da segunda reservada.
        assert_eq!(
            gate.admit(start + StdDuration::from_millis(300)),
            Ok(StdDuration::from_millis(1_700))
        );
        // A quarta no mesmo minuto passa do teto: a vaga abre quando a
        // primeira fizer um minuto.
        assert_eq!(
            gate.admit(start + StdDuration::from_secs(10)),
            Err(StdDuration::from_secs(50))
        );
        // Um minuto depois da primeira, a vaga dela abriu.
        assert_eq!(
            gate.admit(start + StdDuration::from_secs(60)),
            Ok(StdDuration::ZERO)
        );
        // Teto zero vira um: nunca trava para sempre.
        let mut one = Gate::new(StdDuration::ZERO, 0);
        assert_eq!(one.admit(start), Ok(StdDuration::ZERO));
        assert_eq!(
            one.admit(start + StdDuration::from_secs(30)),
            Err(StdDuration::from_secs(30))
        );
    }
}
