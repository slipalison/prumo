//! O movimento de cada papel (docs/movimento.md): a tarefa que lê o histórico
//! da B3 e escreve, dos últimos 60 pregões, de quanta gente saiu o preço de
//! cada ação, unit e FII, e o dia de cada grupo e setor. A conta é
//! `domain::movement`.
//!
//! **Quando roda** ([`due`]). A cada [`CHECK_EVERY`] confere a impressão do
//! dado (`Store::movement_fingerprint`: os pregões da janela e os eventos e
//! proventos com data neles). Pregão novo: refaz na volta seguinte. Evento
//! descoberto ou corrigido no período: refaz também, no máximo uma vez a cada
//! [`EVENTS_EVERY`], porque os emissores são relidos o dia inteiro, uns
//! poucos por vez. Conta de versão nova: refaz na subida. No canário, a
//! versão anterior não desfaz a conta da nova. Duas réplicas: a vez é de quem
//! pega `job_leases` ([`LOCK_KEY`]).
//!
//! **Refaz tudo, grava só o que mudou.** O mercado do dia é a mediana de
//! todos: um evento num papel pode mudar a leitura dos outros. A janela de
//! entrada tem [`INPUT_SESSIONS`] pregões, o bastante para o dia mais velho
//! dos 60 sair igual ao que sairia do histórico inteiro; a rodada que falta
//! dias, por isso, os completa sozinha.
//!
//! **Pouca memória, uma conexão.** Os pregões e os eventos são lidos em lotes
//! de [`READ_BATCH`] papéis, e de cada um só fica a série da janela; os dias
//! prontos saem em lotes de [`WRITE_BATCH`]. Nada vai à rede. As telas leem a
//! rodada anterior até a nova fechar.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use time::{Date, OffsetDateTime};

use crate::b3_history::read::events_of;
use crate::domain::b3_history::{HistoryKind, PriceEvent, YahooSplit};
use crate::domain::movement::adjusted::{traded_days, RawDay};
use crate::domain::movement::issued::{issued, share_class};
use crate::domain::movement::{
    Capital, Group, IssuedGap, Outlook, Panel, PanelPaper, Series, INPUT_SESSIONS, KEPT_SESSIONS,
    RULE_VERSION, WINDOW,
};
use crate::domain::sector::{SectorInfo, SectorSource};
use crate::store::b3_history::HistoryAsset;
use crate::store::movement::{MovementPaper, MovementRun, MovementTotals};
use crate::store::{Store, StoreError};

/// De quanto em quanto tempo a tarefa confere se o dado mudou.
pub const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);
/// O intervalo mínimo entre duas rodadas do mesmo pregão.
pub const EVENTS_EVERY: time::Duration = time::Duration::hours(1);
/// A vez da tarefa entre as réplicas (`job_leases`).
pub const LOCK_KEY: i64 = 0x50_52_55_4d_4f_4d;
/// Papéis por lote de leitura e por lote de gravação.
pub const READ_BATCH: usize = 50;
pub const WRITE_BATCH: usize = 10;

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovementReport {
    pub session: Date,
    pub papers: usize,
    /// Quantos dias de papel foram escritos: os novos e os que mudaram.
    pub changed: u64,
}

/// Se é hora de refazer. `session`: o último pregão do histórico.
fn due(last: Option<&MovementRun>, session: Date, fingerprint: &str, now: OffsetDateTime) -> bool {
    let Some(last) = last else {
        return true;
    };
    match last.rule_version.cmp(&RULE_VERSION) {
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Equal => {
            last.fingerprint != fingerprint
                && (last.session != session || now - last.computed_at >= EVENTS_EVERY)
        }
    }
}

/// Um papel lido, pronto para a conta.
struct Loaded {
    asset: HistoryAsset,
    share_class: Option<String>,
    issued: Result<f64, IssuedGap>,
    paper: PanelPaper,
    /// O volume nos pregões guardados: diz qual é o outro papel do emissor.
    recent_value: f64,
}

impl Loaded {
    fn group(&self) -> Group {
        self.paper.series.group()
    }

    fn row(&self, outlook: Outlook, siblings: &Siblings, names: &Names) -> MovementPaper {
        let asset = &self.asset;
        MovementPaper {
            isin: asset.isin.clone(),
            symbol: asset.symbol.clone(),
            issuer: asset.issuer.clone(),
            name: names
                .get(&asset.symbol)
                .unwrap_or(&asset.short_name)
                .clone(),
            kind: asset.kind,
            group: self.group(),
            share_class: self.share_class.clone(),
            sector: self.paper.sector.clone(),
            sibling: siblings.of(self),
            issued: self.issued,
            last_trade: asset.last_date,
            outlook,
        }
    }
}

/// O que todos os papéis da rodada consultam: a janela, o setor e os títulos
/// de cada emissor.
struct Reference<'a> {
    sessions: &'a [Date],
    /// Onde começam os pregões guardados.
    from: usize,
    sectors: HashMap<(SectorSource, String), SectorInfo>,
    capital: HashMap<String, Capital>,
}

/// De onde vem o setor do papel, o mesmo do Rastreador: a classificação da B3
/// na ação, o tipo pelo balanço no FII.
fn sector_key(asset: &HistoryAsset) -> (SectorSource, String) {
    let source = match asset.kind {
        HistoryKind::Fii => SectorSource::CvmReits,
        _ => SectorSource::B3Stocks,
    };
    (source, asset.issuer.clone())
}

impl Reference<'_> {
    /// `None`: tipo sem leitura.
    fn load(
        &self,
        asset: &HistoryAsset,
        days: &[RawDay],
        events: &[PriceEvent],
        splits: &[YahooSplit],
    ) -> Option<Loaded> {
        let series = Series::new(Group::of(asset.kind)?, traded_days(days, events, splits));
        let recent = series.days().iter().filter(|d| d.session >= self.from);
        let share_class = share_class(asset.kind, &asset.specification);
        let capital = self.capital.get(&asset.issuer).copied();
        let issued = issued(
            asset.kind,
            share_class.as_deref(),
            &capital.unwrap_or_default(),
        );
        Some(Loaded {
            asset: asset.clone(),
            share_class,
            issued,
            recent_value: recent.map(|d| d.value).sum(),
            paper: PanelPaper {
                series,
                sector: self
                    .sectors
                    .get(&sector_key(asset))
                    .map(|info| info.sector.clone()),
                shares: issued.ok(),
                listed: self.sessions.partition_point(|day| *day < asset.first_date),
            },
        })
    }
}

type Names = HashMap<String, String>;

/// As ações e units de cada emissor, da mais negociada para a menos.
struct Siblings(HashMap<String, Vec<(String, String)>>);

impl Siblings {
    fn new(papers: &[Loaded]) -> Self {
        let mut ranked: Vec<&Loaded> = papers
            .iter()
            .filter(|p| p.group() == Group::Stocks && p.recent_value > 0.0)
            .collect();
        ranked.sort_by(|a, b| b.recent_value.total_cmp(&a.recent_value));
        let mut out: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for paper in ranked {
            out.entry(paper.asset.issuer.clone())
                .or_default()
                .push((paper.asset.symbol.clone(), paper.asset.isin.clone()));
        }
        Self(out)
    }

    /// O ISIN do outro papel mais negociado do emissor de `paper`.
    fn of(&self, paper: &Loaded) -> Option<String> {
        self.0
            .get(&paper.asset.issuer)
            .filter(|_| paper.group() == Group::Stocks)?
            .iter()
            .find(|(symbol, _)| *symbol != paper.asset.symbol)
            .map(|(_, isin)| isin.clone())
    }
}

/// A tarefa (só o banco, nenhuma rede).
pub struct MovementService {
    store: Store,
}

impl MovementService {
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    /// Uma volta: com a vez, confere e, se venceu, refaz. `None` quando não
    /// refez (outra réplica com a vez, nada mudou, ou o histórico ainda não
    /// tem os 61 pregões da primeira leitura).
    pub async fn round(&self, now: OffsetDateTime) -> Result<Option<MovementReport>, StoreError> {
        let Some(lock) = self.store.try_job_lock(LOCK_KEY).await? else {
            return Ok(None);
        };
        let result = self.round_locked(now).await;
        lock.release().await;
        result
    }

    async fn round_locked(
        &self,
        now: OffsetDateTime,
    ) -> Result<Option<MovementReport>, StoreError> {
        let sessions = self.store.movement_sessions(INPUT_SESSIONS).await?;
        let (Some(&first), Some(&last)) = (sessions.first(), sessions.last()) else {
            return Ok(None);
        };
        if sessions.len() <= WINDOW {
            return Ok(None);
        }
        // A impressão antes da conta: o que mudar durante ela muda a
        // impressão de novo, e uma volta seguinte refaz.
        let fingerprint = self.store.movement_fingerprint(first, last).await?;
        let run = self.store.movement_run().await?;
        if !due(run.as_ref(), last, &fingerprint, now) {
            return Ok(None);
        }
        self.refresh(&sessions, fingerprint, now).await.map(Some)
    }

    async fn refresh(
        &self,
        sessions: &[Date],
        fingerprint: String,
        now: OffsetDateTime,
    ) -> Result<MovementReport, StoreError> {
        let started = Instant::now();
        let from = sessions.len().saturating_sub(KEPT_SESSIONS);
        let (session, kept) = (
            sessions.last().copied().unwrap_or(Date::MIN),
            sessions.get(from).copied().unwrap_or(Date::MIN),
        );
        let papers = self.load(sessions, from).await?;
        let symbols: Vec<String> = papers.iter().map(|p| p.asset.symbol.clone()).collect();
        let names = self.store.market_names(&symbols).await?;
        let siblings = Siblings::new(&papers);
        let isins: Vec<String> = papers.iter().map(|p| p.asset.isin.clone()).collect();
        let mut panel = Panel::new(sessions.len(), from, papers.iter().map(|p| &p.paper));
        let mut writer = self.store.movement_writer().await?;
        for batch in papers.chunks(WRITE_BATCH) {
            let rows: Vec<_> = batch
                .iter()
                .map(|loaded| {
                    let (days, outlook) = panel.read(&loaded.paper);
                    (loaded.row(outlook, &siblings, &names), days)
                })
                .collect();
            writer.save(&rows, sessions).await?;
        }
        let typical_unusual_days = Group::ALL
            .into_iter()
            .filter_map(|group| Some((group, panel.typical_unusual_days(group)?)))
            .collect();
        let totals = MovementTotals {
            session,
            fingerprint,
            computed_at: now,
            duration_ms: i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX),
            typical_unusual_days,
        };
        let changed = writer
            .finish(&isins, &panel.crowds(), sessions, kept, &totals)
            .await?;
        Ok(MovementReport {
            session,
            papers: papers.len(),
            changed,
        })
    }

    /// Cada papel com negócio na janela, com a série ajustada dele.
    async fn load(&self, sessions: &[Date], from: usize) -> Result<Vec<Loaded>, StoreError> {
        let first = sessions.first().copied().unwrap_or(Date::MIN);
        let assets = self.store.movement_universe(first).await?;
        let keys: BTreeSet<(SectorSource, String)> = assets.iter().map(sector_key).collect();
        let keys: Vec<(SectorSource, String)> = keys.into_iter().collect();
        let issuers: Vec<String> = keys.iter().map(|(_, issuer)| issuer.clone()).collect();
        let reference = Reference {
            sessions,
            from,
            sectors: self.store.sector_reference(&keys).await?,
            capital: self.store.movement_capital(&issuers).await?,
        };
        let mut out = Vec::with_capacity(assets.len());
        for batch in assets.chunks(READ_BATCH) {
            self.load_batch(batch, &reference, &mut out).await?;
        }
        Ok(out)
    }

    async fn load_batch(
        &self,
        batch: &[HistoryAsset],
        reference: &Reference<'_>,
        out: &mut Vec<Loaded>,
    ) -> Result<(), StoreError> {
        let isins: Vec<String> = batch.iter().map(|a| a.isin.clone()).collect();
        let quotes = self
            .store
            .movement_quotes(&isins, reference.sessions)
            .await?;
        let yahoo = self.store.b3_history_yahoo_splits_of(&isins).await?;
        let splits: HashMap<&str, &[YahooSplit]> = yahoo
            .iter()
            .map(|(isin, (_, splits))| (isin.as_str(), splits.as_slice()))
            .collect();
        let known = events_of(&self.store, batch, &splits).await?;
        out.extend(batch.iter().filter_map(|asset| {
            let isin = asset.isin.as_str();
            let events = known.get(isin).map_or(&[][..], |k| &k.events);
            let splits = splits.get(isin).copied().unwrap_or_default();
            reference.load(asset, quotes.get(isin)?, events, splits)
        }));
        Ok(())
    }

    /// A volta periódica, até o processo encerrar (a primeira na subida).
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.round(OffsetDateTime::now_utc()).await {
                    Ok(Some(report)) => tracing::info!(
                        session = %report.session,
                        papers = report.papers,
                        changed = report.changed,
                        "movimento dos papeis refeito"
                    ),
                    Ok(None) => {}
                    Err(error) => {
                        tracing::error!(error = %error, "movimento dos papeis nao refeito");
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::{date, datetime};

    const NOW: OffsetDateTime = datetime!(2026-12-22 23:40 UTC);
    const SESSION: Date = date!(2026 - 12 - 22);

    fn run(change: impl FnOnce(&mut MovementRun)) -> MovementRun {
        let mut run = MovementRun {
            session: SESSION,
            fingerprint: "a".into(),
            rule_version: RULE_VERSION,
            computed_at: NOW - time::Duration::minutes(10),
            duration_ms: 1,
        };
        change(&mut run);
        run
    }

    fn is_due(change: impl FnOnce(&mut MovementRun)) -> bool {
        due(Some(&run(change)), SESSION, "a", NOW)
    }

    #[test]
    fn the_round_waits_for_something_to_change() {
        assert!(due(None, SESSION, "a", NOW));
        assert!(!is_due(|_| ()));
        assert!(!is_due(|r| r.computed_at = NOW - time::Duration::days(3)));
        // Pregão novo: na volta seguinte.
        assert!(is_due(|r| {
            r.session = date!(2026 - 12 - 21);
            r.fingerprint = "b".into();
        }));
        // Evento descoberto no período: uma vez por hora.
        assert!(!is_due(|r| r.fingerprint = "b".into()));
        assert!(is_due(|r| {
            r.fingerprint = "b".into();
            r.computed_at = NOW - EVENTS_EVERY;
        }));
    }

    #[test]
    fn a_newer_rule_redoes_and_an_older_one_keeps_away() {
        assert!(is_due(|r| r.rule_version = RULE_VERSION - 1));
        assert!(!is_due(|r| {
            r.rule_version = RULE_VERSION + 1;
            r.fingerprint = "b".into();
            r.session = date!(2026 - 12 - 18);
        }));
    }
}
