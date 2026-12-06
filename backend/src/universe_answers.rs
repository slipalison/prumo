//! Respostas automáticas do universo (proposta de Metas § 4.3 e § 6.4): o
//! cache `auto_answers` (por símbolo, igual para todo mundo) passa a ter os
//! papéis de fora da carteira, para a régua "Seus critérios" e a cesta.
//!
//! **À parte da tarefa de 10 minutos da carteira** (`crate::auto_answers`): os
//! sujeitos dela não mudam, e ela não fica mais lenta. Esta rodada pula os
//! símbolos que a da carteira já calcula e reusa as mesmas peças
//! (`auto_answers::subject_for`, `domain::auto_answers::answers`,
//! `Store::save_auto_answers`): o mesmo papel responde igual dentro e fora da
//! carteira.
//!
//! **Os sujeitos** são um `enum` ([`UniverseSubject`]): a frente D põe as
//! ações, units e FIIs da B3 (a tabela do rastreador); a frente F acrescenta
//! uma variante para os ETFs da B3 (`etf_b3_listing`), a fonte dela em
//! [`universe_subjects`] e o braço dela em [`answer`]. Os EUA (frente G)
//! entram pela lista de estudo na tarefa da carteira
//! (`us_auto_answer_subjects`), não aqui.
//!
//! **Quando roda.** A cada [`CHECK_EVERY`] confere a impressão do dado
//! (`Store::universe_answer_fingerprint`: o pregão da tabela do rastreador e o
//! que chega da CVM); mudou, ou passou [`FULL_EVERY`], recalcula todos os
//! sujeitos em lotes de [`BATCH`], uma conexão por vez, com uma pausa entre os
//! lotes. Duas réplicas: a rodada é reservada por linha
//! (`universe_answer_runs`), sem advisory lock de sessão, para nenhuma das
//! quatro conexões do pool ficar presa.

use std::sync::Arc;
use std::time::{Duration, Instant};

use time::OffsetDateTime;

use crate::auto_answers::subject_for;
use crate::domain::asset_class::AssetClass;
use crate::domain::auto_answers::{self, AutoRule, Outcome};
use crate::domain::income::today_in_brazil;
use crate::domain::market::Kind;
use crate::market::income::class_of;
use crate::store::auto_answers::UniverseRun;
use crate::store::{Store, StoreError};

/// De quanto em quanto tempo a tarefa confere se o dado mudou.
pub const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);
/// Recalcula mesmo sem o dado mudar depois disto.
pub const FULL_EVERY: time::Duration = time::Duration::hours(24);
/// Símbolos por lote.
pub const BATCH: usize = 25;
/// Pausa entre dois lotes (as requisições da tela passam na frente).
pub const PAUSE: Duration = Duration::from_millis(200);
/// A reserva da rodada vale isto (uma rodada leva segundos; medido no
/// relatório da frente D).
pub const CLAIM_FOR: time::Duration = time::Duration::minutes(30);

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UniverseReport {
    /// Recalculou (o dado mudou ou venceu a conferência).
    pub ran: bool,
    pub symbols: usize,
    /// Respostas que mudaram (foram para o histórico).
    pub changed: usize,
}

/// Um papel de fora da carteira que ganha respostas automáticas.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum UniverseSubject {
    /// Ação, unit ou FII do universo da B3 (frente D): o questionário da
    /// classe (empresas ou imóveis).
    B3 { symbol: String, class: AssetClass },
    // Frente F: `Etf { symbol: String }`, com `etf_subject(.., EtfVenue::B3, ..)`.
}

impl UniverseSubject {
    /// A chave do cache (`auto_answers.symbol`).
    pub fn symbol(&self) -> &str {
        match self {
            UniverseSubject::B3 { symbol, .. } => symbol,
        }
    }
}

/// Os papéis do universo que a tarefa da carteira **não** calcula, pelo
/// símbolo. A frente F acrescenta os ETFs da B3 aqui.
pub async fn universe_subjects(store: &Store) -> Result<Vec<UniverseSubject>, StoreError> {
    let portfolio: std::collections::BTreeSet<String> = store
        .auto_answer_subjects()
        .await?
        .into_iter()
        .map(|(symbol, _)| symbol)
        .collect();
    let mut out: Vec<UniverseSubject> = store
        .universe_papers()
        .await?
        .into_iter()
        .filter(|p| !portfolio.contains(&p.symbol))
        .filter_map(|p| {
            let kind = Kind::parse(&p.kind)?;
            Some(UniverseSubject::B3 {
                symbol: p.symbol,
                class: class_of(kind),
            })
        })
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// As respostas de um sujeito, do que está guardado (nada vai à rede).
pub async fn answer(
    store: &Store,
    subject: &UniverseSubject,
    today: time::Date,
) -> Result<Vec<(AutoRule, Outcome)>, StoreError> {
    match subject {
        UniverseSubject::B3 { symbol, class } => {
            let Some(checklist) = class.checklist() else {
                return Ok(Vec::new());
            };
            let data = subject_for(store, symbol, *class, today).await?;
            Ok(auto_answers::answers(checklist, &data, today))
        }
    }
}

/// A tarefa das respostas do universo.
pub struct UniverseAnswerService {
    store: Store,
    pause: Duration,
}

impl UniverseAnswerService {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            pause: PAUSE,
        }
    }

    /// Pausa entre lotes (os testes usam zero).
    pub fn with_pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }

    /// Se a rodada `run` ainda vale para a impressão `print`.
    fn fresh(run: &UniverseRun, print: &str, now: OffsetDateTime) -> bool {
        run.fingerprint.as_deref() == Some(print)
            && run.computed_at.is_some_and(|at| now - at < FULL_EVERY)
    }

    /// Confere o dado e recalcula se ele mudou (ou se venceu a conferência).
    pub async fn refresh(&self, now: OffsetDateTime) -> Result<UniverseReport, StoreError> {
        let print = self.store.universe_answer_fingerprint().await?;
        if Self::fresh(&self.store.universe_answer_run().await?, &print, now) {
            return Ok(UniverseReport::default());
        }
        let Some(claimed) = self.store.claim_universe_answers(now, CLAIM_FOR).await? else {
            return Ok(UniverseReport::default());
        };
        // A lida antes pode estar velha: outra réplica pode ter terminado.
        if Self::fresh(&claimed, &print, now) {
            self.store.release_universe_answers().await?;
            return Ok(UniverseReport::default());
        }
        let started = Instant::now();
        let report = match self.recompute(now).await {
            Ok(report) => report,
            Err(error) => {
                self.store.release_universe_answers().await?;
                return Err(error);
            }
        };
        self.store
            .finish_universe_answers(&UniverseRun {
                fingerprint: Some(print),
                computed_at: Some(now),
                symbols: i32::try_from(report.symbols).unwrap_or(i32::MAX),
                changed: i32::try_from(report.changed).unwrap_or(i32::MAX),
                duration_ms: i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX),
            })
            .await?;
        Ok(report)
    }

    /// Recalcula todos os sujeitos, em lotes.
    async fn recompute(&self, now: OffsetDateTime) -> Result<UniverseReport, StoreError> {
        let today = today_in_brazil(now);
        let subjects = universe_subjects(&self.store).await?;
        let mut report = UniverseReport {
            ran: true,
            ..UniverseReport::default()
        };
        for (i, batch) in subjects.chunks(BATCH).enumerate() {
            if i > 0 && !self.pause.is_zero() {
                tokio::time::sleep(self.pause).await;
            }
            for subject in batch {
                let outcomes = answer(&self.store, subject, today).await?;
                report.changed += self
                    .store
                    .save_auto_answers(subject.symbol(), &outcomes, now)
                    .await?;
                report.symbols += 1;
            }
        }
        Ok(report)
    }

    /// A rodada periódica, até o processo encerrar (a primeira na hora).
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.refresh(OffsetDateTime::now_utc()).await {
                    Ok(report) if report.ran => tracing::info!(
                        symbols = report.symbols,
                        changed = report.changed,
                        "respostas automaticas do universo recalculadas"
                    ),
                    Ok(_) => {}
                    Err(error) => {
                        tracing::error!(error = %error, "respostas automaticas do universo nao recalculadas");
                    }
                }
            }
        })
    }
}
