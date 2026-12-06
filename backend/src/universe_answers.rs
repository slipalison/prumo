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
//! ações, units e FIIs da B3 (a tabela do rastreador); a frente F, os ETFs da
//! lista da B3 (`etf_b3_listing`, ~244) que nenhuma carteira tem, pela mesma
//! leitura da carteira (`auto_answers::etf_subject` com o mercado B3 e
//! `domain::auto_answers::etf_answers`). Os EUA (frente G) entram pela lista
//! de estudo na tarefa da carteira (`us_auto_answer_subjects`), não aqui.
//!
//! **O ETF de fora como a régua o vê** ([`OutsideEtf`], [`b3_etfs`]): a
//! classe em que entra na cesta, ou por que não entra em nenhuma (ouro,
//! commodity, moeda: `domain::questionnaire::suggested_etf_class`), o
//! questionário do mesmo ETF cadastrado na classe que o nome daria, sem
//! escolha de tipo (o caminho do cadastro, `questionnaire::Identities::resolve`)
//! e o índice da regra "um por índice" da cesta
//! (`domain::etf_metrics::index_key`).
//!
//! **Quando roda.** A cada [`CHECK_EVERY`] confere a impressão do dado
//! (`Store::universe_answer_fingerprint`: o pregão da tabela do rastreador e o
//! que chega da CVM); mudou, ou passou [`FULL_EVERY`], recalcula todos os
//! sujeitos em lotes de [`BATCH`], uma conexão por vez, com uma pausa entre os
//! lotes. Duas réplicas: a rodada é reservada por linha
//! (`universe_answer_runs`), sem advisory lock de sessão, para nenhuma das
//! quatro conexões do pool ficar presa.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rust_decimal::Decimal;
use time::OffsetDateTime;

use crate::auto_answers::{etf_subject, etf_subjects, subject_for};
use crate::domain::asset_class::AssetClass;
use crate::domain::auto_answers::{self, AutoRule, Outcome};
use crate::domain::ceiling::CeilingChoice;
use crate::domain::etf_metrics::{index_key, IndexKey};
use crate::domain::income::today_in_brazil;
use crate::domain::market::Kind;
use crate::domain::questionnaire::{
    listed_etf_class, suggested_etf_class, B3EtfListing, EtfType, EtfVenue, OffClass,
    Questionnaire, Resolution,
};
use crate::domain::tax_book::TaxInstrument;
use crate::etf_data::b3::EtfKind;
use crate::market::income::class_of;
use crate::questionnaire::Identities;
use crate::store::auto_answers::UniverseRun;
use crate::store::etf_data::B3EtfPaper;
use crate::store::{Asset, Store, StoreError};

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
    /// ETF da lista da B3 (frente F): o questionário de ETF, pelo código de
    /// negociação.
    Etf { symbol: String },
}

impl UniverseSubject {
    /// A chave do cache (`auto_answers.symbol`).
    pub fn symbol(&self) -> &str {
        match self {
            UniverseSubject::B3 { symbol, .. } | UniverseSubject::Etf { symbol } => symbol,
        }
    }
}

/// Os papéis do universo que a tarefa da carteira **não** calcula, pelo
/// símbolo: as ações, units e FIIs da tabela do rastreador e os ETFs da lista
/// da B3.
pub async fn universe_subjects(store: &Store) -> Result<Vec<UniverseSubject>, StoreError> {
    let portfolio: BTreeSet<String> = store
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
    // Os ETFs: os de alguma carteira a tarefa dela já calcula (pelo mesmo
    // símbolo, com as mesmas regras).
    let held_etfs: BTreeSet<String> = etf_subjects(store)
        .await?
        .into_iter()
        .map(|(symbol, _)| symbol)
        .collect();
    out.extend(
        store
            .b3_etf_papers()
            .await?
            .into_iter()
            .filter(|p| !held_etfs.contains(&p.symbol))
            .map(|p| UniverseSubject::Etf { symbol: p.symbol }),
    );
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
        // O caminho da carteira para um ETF da B3 (o primeiro pregão do Yahoo
        // só vale nos EUA).
        UniverseSubject::Etf { symbol } => {
            let data = etf_subject(store, symbol, EtfVenue::B3, None, today).await?;
            Ok(auto_answers::etf_answers(&data, today))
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
/// Um ETF da lista da B3 como a régua de quem está fora o vê (proposta de
/// Metas § 4.3.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideEtf {
    pub paper: B3EtfPaper,
    /// A classe em que entra na cesta e na régua (Renda Fixa, Criptomoedas,
    /// Ações Internacionais ou Ações Nacionais), ou por que não entra em
    /// nenhuma (ouro, prata, futuro de commodity ou de moeda).
    pub class: Result<AssetClass, OffClass>,
    /// A classe que o nome daria, sem a regra de fora: a do questionário.
    pub listed_class: AssetClass,
    /// O questionário do mesmo ETF cadastrado na classe que o nome daria, sem
    /// escolha de tipo: o de ETF com o tipo sugerido (o bloco da cesta,
    /// `suggested`).
    pub resolution: Resolution,
    /// O índice da regra "um por índice" (`None`: sem índice reconhecido).
    pub index: Option<IndexKey>,
}

impl OutsideEtf {
    /// Entra na cesta e na régua de `class`.
    pub fn in_class(&self, class: AssetClass) -> bool {
        self.class == Ok(class)
    }

    /// A classe da ficha "Seus critérios": a da cesta, ou a que o nome daria
    /// (a do questionário) quando não cabe em nenhuma.
    pub fn sheet_class(&self) -> AssetClass {
        self.class.unwrap_or(self.listed_class)
    }

    /// O questionário que mede o ETF (núcleo, bloco do tipo e complemento).
    pub fn questionnaire(&self) -> Option<Questionnaire> {
        self.resolution.questionnaire
    }

    /// O tipo de ETF sugerido (amplo, setorial, renda fixa, cripto): o teto
    /// por tipo da cesta.
    pub fn suggested_type(&self) -> Option<EtfType> {
        self.resolution.suggested
    }

    /// Com quem o ETF não entra junto na cesta: o mesmo índice; sem índice
    /// reconhecido, a mesma gestora; sem gestora no registro, só ele.
    pub fn diversification_key(&self) -> String {
        match (&self.index, &self.paper.manager) {
            (Some(index), _) => format!("index:{}", index.code),
            (None, Some(manager)) => format!("manager:{}", manager.trim().to_uppercase()),
            (None, None) => format!("etf:{}", self.paper.acronym),
        }
    }

    /// O detalhe da B3 (o CNPJ) ainda não foi lido: as regras da CVM ficam
    /// em branco com `etf_data_pending`.
    pub fn data_pending(&self) -> bool {
        self.paper.cnpj.is_none()
    }
}

/// O ativo que o cadastro criaria para o ETF na classe, sem escolha de tipo
/// (o molde de `market::probe_asset`).
fn registered_as(paper: &B3EtfPaper, class: AssetClass) -> Asset {
    Asset {
        id: uuid::Uuid::nil(),
        asset_class: class,
        symbol: Some(paper.symbol.clone()),
        display_name: paper.name.clone(),
        quantity: Decimal::ZERO,
        manual_price: None,
        score_override: None,
        listed_on_b3: true,
        treasury: false,
        ceiling: CeilingChoice::None,
        tax_instrument: TaxInstrument::default_for(class, true, Some(&paper.symbol), &paper.name),
        tax_instrument_custom: false,
        checklist_choice: None,
    }
}

/// O ETF de fora a partir do que está guardado dele e da identificação do
/// cadastro (a lista da B3).
pub fn outside_etf(paper: B3EtfPaper, identities: &Identities) -> OutsideEtf {
    let listing = B3EtfListing {
        fixed_income: paper.kind == EtfKind::FixedIncome,
        crypto: paper.kind == EtfKind::Crypto,
        fund_name: paper.name.clone(),
    };
    let listed = listed_etf_class(&listing, paper.feeder);
    let resolution = identities.resolve(&registered_as(&paper, listed), false);
    OutsideEtf {
        index: index_key(&paper.name),
        class: suggested_etf_class(&listing, paper.feeder),
        listed_class: listed,
        resolution,
        paper,
    }
}

/// Todos os ETFs da lista da B3 como a régua de quem está fora os vê (três
/// consultas, nada vai à rede). Quem está numa carteira também vem: a cesta
/// separa pelo `in_portfolio` dela.
pub async fn b3_etfs(store: &Store) -> Result<Vec<OutsideEtf>, StoreError> {
    let identities = Identities::load(store, std::iter::empty()).await?;
    Ok(store
        .b3_etf_papers()
        .await?
        .into_iter()
        .map(|paper| outside_etf(paper, &identities))
        .collect())
}
