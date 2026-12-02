//! Respostas automáticas: a tarefa que mantém o cache (`auto_answers`) em dia
//! com o dado e a leitura que a carteira faz dele.
//!
//! **Quando recalcula.** A cada [`CHECK_EVERY`] a tarefa tira uma impressão do
//! dado que as regras leem (`Store::auto_answer_fingerprint`: balanço novo ou
//! reapresentado, cadastro da CVM, provento, informe e imóveis de FII, pregão
//! novo, ativo novo em alguma carteira, o dia). Mudou, recalcula tudo; não
//! mudou, recalcula mesmo assim a cada [`FULL_EVERY`] (a conferência
//! periódica). Só uma réplica por vez, pelo advisory lock [`LOCK_KEY`].
//!
//! **Nada vai à rede.** Tudo sai do que as outras tarefas guardaram (CVM, B3,
//! Yahoo). A carteira lê só o cache.
//!
//! **A pessoa vence.** A automática vale só na pergunta sem resposta dela
//! (`domain::auto_answers::effective_answers`); "usar o dado" apaga a dela.
//!
//! A regra está em `domain::auto_answers`; o método, em
//! `docs/respostas-automaticas.md`.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::auto_answers::{
    self, AutoRule, CompanyData, CompanyYear, FundData, Outcome, Reason, Subject,
};
use crate::domain::fundamentals::{
    annual_history, coverage, AssetFundamentals, Coverage, Figure, Gap, Unsupported,
};
use crate::domain::income::today_in_brazil;
use crate::domain::income_auto::parse_ticker;
use crate::domain::scoring::{self, ScoreSource};
use crate::income::payer_symbol;
use crate::service::{AssetView, PortfolioView};
use crate::store::auto_answers::{AnswerChange, CachedAnswer};
use crate::store::{Asset, Question, Store, StoreError};

/// O advisory lock da tarefa (`PRUMO` + 0x47).
pub const LOCK_KEY: i64 = 0x50_52_55_4d_4f_47;
/// De quanto em quanto tempo a tarefa confere se o dado mudou.
pub const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);
/// Recalcula mesmo sem o dado mudar depois disto.
pub const FULL_EVERY: time::Duration = time::Duration::hours(6);
/// Quanto do histórico das mudanças fica guardado.
pub const KEEP_CHANGES: time::Duration = time::Duration::days(730);
/// Quanto do histórico a folha do ativo mostra.
pub const SHOW_CHANGES: time::Duration = time::Duration::days(365);

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RefreshReport {
    /// Recalculou (o dado mudou ou venceu a conferência periódica).
    pub ran: bool,
    pub symbols: usize,
    /// Respostas que mudaram (foram para o histórico).
    pub changed: usize,
}

/// A tarefa do cache.
pub struct AutoAnswerService {
    store: Store,
    /// A última impressão do dado e quando recalculou por último.
    last: Mutex<Option<(String, OffsetDateTime)>>,
}

impl AutoAnswerService {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            last: Mutex::new(None),
        }
    }

    /// Confere o dado e recalcula se ele mudou (ou se venceu a conferência
    /// periódica).
    pub async fn refresh(&self, now: OffsetDateTime) -> Result<RefreshReport, StoreError> {
        // As perguntas que nunca passaram pela ligação automática (as de antes
        // da 0047) ganham a regra pelo texto, uma vez.
        let linked = self.store.link_unreviewed_questions().await?;
        if linked > 0 {
            tracing::info!(linked, "perguntas ligadas a uma regra pelo texto");
        }
        let mut subjects = self.store.auto_answer_subjects().await?;
        let mut quote_symbols: Vec<String> = subjects
            .iter()
            .filter_map(|(symbol, _)| Market::B3.quote_symbol(symbol))
            .collect();
        // Os papéis dos EUA de alguma carteira (a SEC).
        let us = self.store.us_auto_answer_subjects().await?;
        let us_symbols: Vec<String> = us.iter().map(|(s, _)| s.clone()).collect();
        quote_symbols.extend(us_symbols.iter().filter_map(|s| Market::Us.quote_symbol(s)));
        subjects.extend(us);
        let data = format!(
            "{}|{}",
            self.store.auto_answer_fingerprint(&quote_symbols).await?,
            self.store.sec_fingerprint(&us_symbols).await?
        );
        let listed: Vec<String> = subjects
            .iter()
            .map(|(s, c)| format!("{s}:{}", c.as_str()))
            .collect();
        let print = format!("{}|{}|{data}", today_in_brazil(now), listed.join(","));
        let mut last = self.last.lock().await;
        let fresh = last
            .as_ref()
            .is_some_and(|(seen, at)| *seen == print && now - *at < FULL_EVERY);
        if fresh {
            return Ok(RefreshReport::default());
        }
        let Some(report) = recompute(&self.store, &subjects, now).await? else {
            // Outra réplica está recalculando: confere de novo na próxima volta.
            return Ok(RefreshReport::default());
        };
        *last = Some((print, now));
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
                        "respostas automaticas recalculadas"
                    ),
                    Ok(_) => {}
                    Err(error) => {
                        tracing::error!(error = %error, "respostas automaticas nao recalculadas");
                    }
                }
            }
        })
    }
}

/// Recalcula o cache de todos os `subjects` sob o advisory lock. `None`: outra
/// réplica está com o lock.
pub async fn recompute(
    store: &Store,
    subjects: &[(String, AssetClass)],
    now: OffsetDateTime,
) -> Result<Option<RefreshReport>, StoreError> {
    let Some(lock) = store.try_job_lock(LOCK_KEY).await? else {
        return Ok(None);
    };
    let result = recompute_locked(store, subjects, now).await;
    lock.release().await;
    result.map(Some)
}

async fn recompute_locked(
    store: &Store,
    subjects: &[(String, AssetClass)],
    now: OffsetDateTime,
) -> Result<RefreshReport, StoreError> {
    let today = today_in_brazil(now);
    let mut report = RefreshReport {
        ran: true,
        ..RefreshReport::default()
    };
    for (symbol, class) in subjects {
        let Some(checklist) = class.checklist() else {
            continue;
        };
        let subject = subject_for(store, symbol, *class, today).await?;
        let outcomes = auto_answers::answers(checklist, &subject, today);
        report.changed += store.save_auto_answers(symbol, &outcomes, now).await?;
        report.symbols += 1;
    }
    store.prune_auto_answer_changes(now - KEEP_CHANGES).await?;
    Ok(report)
}

fn unsupported(reason: Unsupported) -> Reason {
    match reason {
        Unsupported::NotListedOnB3 | Unsupported::ExchangeTradedProduct => Reason::NotListedOnB3,
        Unsupported::NoCvmCode | Unsupported::NoFilings | Unsupported::FundNotFound => {
            Reason::NoCvmData
        }
        Unsupported::Pending => Reason::Pending,
        Unsupported::SecDisabled => Reason::SecDisabled,
        Unsupported::NotInSec => Reason::NoSecData,
    }
}

/// O que as regras leem de um símbolo da B3, do que está guardado.
pub async fn subject_for(
    store: &Store,
    symbol: &str,
    class: AssetClass,
    today: Date,
) -> Result<Subject, StoreError> {
    if matches!(class, AssetClass::IntlStocks | AssetClass::UsReits) {
        return crate::sec::answers::us_subject(store, symbol, class, today).await;
    }
    let fundamentals = store
        .fundamentals_for_symbols(&[(symbol.to_owned(), class)])
        .await?
        .remove(symbol);
    match fundamentals {
        None => Ok(Subject::Unsupported(Reason::NoCvmData)),
        Some(AssetFundamentals::Unsupported(reason)) => {
            Ok(Subject::Unsupported(unsupported(reason)))
        }
        Some(AssetFundamentals::Company(metrics)) => {
            company_subject(store, symbol, metrics.template, metrics.holding).await
        }
        Some(AssetFundamentals::Fund(metrics)) => {
            let quote = Market::B3.quote_symbol(symbol).unwrap_or_default();
            let close = store
                .price_series(
                    std::slice::from_ref(&quote),
                    today - time::Duration::days(30),
                    today,
                )
                .await?
                .remove(&quote)
                .and_then(|series| series.into_iter().max_by_key(|(day, _)| *day));
            let liquidity =
                crate::fund_indicators::market_of(store, &[(symbol.to_owned(), None)], today)
                    .await?
                    .remove(symbol)
                    .map_or(Figure::missing(Gap::InsufficientHistory), |m| {
                        m.liquidity_short
                    });
            let properties = store
                .fund_property_reports(std::slice::from_ref(&metrics.cnpj))
                .await?
                .remove(&metrics.cnpj);
            let dividend_dates = dividend_dates(store, symbol).await?;
            let type_yield = store.fund_type_yield(symbol).await?;
            Ok(Subject::Fund(Box::new(FundData {
                vacancy: metrics.vacancy,
                vacancy_reference: metrics.vacancy_reference_date,
                nav_per_share: metrics.nav_per_share,
                nav_reference: Some(metrics.reference_date),
                close,
                liquidity_30: liquidity,
                properties,
                dividend_dates,
                type_yield,
                us: false,
            })))
        }
    }
}

/// As datas ex dos proventos com valor (o cache do Yahoo); `None`: nunca lido.
async fn dividend_dates(store: &Store, symbol: &str) -> Result<Option<Vec<Date>>, StoreError> {
    let Some(payer) = payer_symbol(Market::B3, Some(symbol)) else {
        return Ok(None);
    };
    Ok(store
        .dividend_cache(std::slice::from_ref(&payer))
        .await?
        .remove(&payer)
        .map(|cache| {
            cache
                .events
                .into_iter()
                .filter(|e| e.amount > Decimal::ZERO)
                .map(|e| e.ex_date)
                .collect()
        }))
}

async fn company_subject(
    store: &Store,
    symbol: &str,
    template: crate::domain::fundamentals::Template,
    holding: bool,
) -> Result<Subject, StoreError> {
    let Some(issuer) = parse_ticker(symbol).map(|t| t.issuer) else {
        return Ok(Subject::Unsupported(Reason::NoCvmData));
    };
    let Some(inputs) = store.company_inputs(&issuer).await? else {
        return Ok(Subject::Unsupported(Reason::NoCvmData));
    };
    let years = annual_history(&inputs.filings, holding)
        .into_iter()
        .filter_map(|row| {
            row.figures.map(|f| CompanyYear {
                year: row.year,
                revenue: f.revenue,
                net_income: f.net_income,
                roe: f.roe,
                net_debt_to_ebitda: f.net_debt_to_ebitda,
                distributions: f.distributions,
            })
        })
        .collect();
    let dividend_dates = dividend_dates(store, symbol).await?;
    let registration = inputs.registration;
    Ok(Subject::Company(Box::new(CompanyData {
        years,
        template: Some(template),
        holding,
        constituted_on: registration.as_ref().and_then(|r| r.constituted_on),
        share_control: registration.and_then(|r| r.share_control),
        dividend_dates,
        filer: auto_answers::Filer::Cvm,
        currency: None,
    })))
}

// ---------------------------------------------------------------------------
// A leitura da carteira.

/// A resposta automática de uma pergunta ligada a uma regra, para um ativo.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoAnswerView {
    pub rule: AutoRule,
    pub answer: Option<bool>,
    /// `domain::auto_answers::Evidence` como JSON.
    pub evidence: serde_json::Value,
    /// Quando o cache calculou; `None`: sem cache (fora da B3, ou ainda não
    /// calculado).
    pub computed_at: Option<OffsetDateTime>,
}

/// Uma mudança da resposta automática numa pergunta que conta na nota da
/// pessoa (ligada à regra e sem resposta dela).
#[derive(Debug, Clone, PartialEq)]
pub struct AutoChangeView {
    pub question_id: Uuid,
    pub rule: AutoRule,
    pub previous: Option<bool>,
    pub answer: Option<bool>,
    pub previous_evidence: serde_json::Value,
    pub evidence: serde_json::Value,
    pub changed_at: OffsetDateTime,
}

/// A chave do cache de um ativo (o símbolo da B3), ou por que ele não tem.
fn cache_key(asset: &Asset) -> Result<String, Reason> {
    // Ações Internacionais e REITs negociados nos EUA: a SEC.
    if matches!(
        asset.asset_class,
        AssetClass::IntlStocks | AssetClass::UsReits
    ) && asset.market() == Market::Us
    {
        return asset.symbol.clone().ok_or(Reason::NoSecData);
    }
    match coverage(asset.asset_class, asset.market(), asset.symbol.as_deref()) {
        Coverage::Company { .. } | Coverage::Fund { .. } => {
            asset.symbol.clone().ok_or(Reason::NoCvmData)
        }
        Coverage::Unsupported(reason) => Err(unsupported(reason)),
    }
}

fn blank_evidence(reason: Reason) -> serde_json::Value {
    serde_json::to_value(Outcome::without_data(reason).evidence).unwrap_or(serde_json::Value::Null)
}

/// O cache e o histórico dos ativos de uma leitura da carteira.
#[derive(Debug, Default)]
pub struct AutoData {
    cache: HashMap<(String, AutoRule), CachedAnswer>,
    changes: Vec<AnswerChange>,
}

impl AutoData {
    /// Lê o cache e o histórico dos ativos (uma consulta de cada).
    pub async fn load(
        store: &Store,
        assets: &[&Asset],
        now: OffsetDateTime,
    ) -> Result<Self, StoreError> {
        let symbols: Vec<String> = assets
            .iter()
            .filter_map(|a| cache_key(a).ok())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        Ok(Self {
            cache: store.auto_answers_for(&symbols).await?,
            changes: store
                .auto_answer_changes(&symbols, now - SHOW_CHANGES)
                .await?,
        })
    }

    /// A resposta automática de cada pergunta do checklist do ativo que tem
    /// regra, por id da pergunta.
    pub fn for_asset(
        &self,
        asset: &Asset,
        questions: &[Question],
    ) -> HashMap<Uuid, AutoAnswerView> {
        let Some(checklist) = asset.asset_class.checklist() else {
            return HashMap::new();
        };
        let key = cache_key(asset);
        questions
            .iter()
            .filter(|q| q.checklist == checklist)
            .filter_map(|q| {
                let rule = q.auto_rule.filter(|r| r.checklist() == checklist)?;
                let view = match &key {
                    Err(reason) => AutoAnswerView {
                        rule,
                        answer: None,
                        evidence: blank_evidence(*reason),
                        computed_at: None,
                    },
                    Ok(symbol) => match self.cache.get(&(symbol.clone(), rule)) {
                        Some(cached) => AutoAnswerView {
                            rule,
                            answer: cached.answer,
                            evidence: cached.evidence.clone(),
                            computed_at: Some(cached.computed_at),
                        },
                        None => AutoAnswerView {
                            rule,
                            answer: None,
                            evidence: blank_evidence(Reason::Pending),
                            computed_at: None,
                        },
                    },
                };
                Some((q.id, view))
            })
            .collect()
    }

    /// As mudanças das respostas automáticas que contam na nota do ativo hoje
    /// (pergunta ligada à regra e sem resposta da pessoa), da mais nova para a
    /// mais velha.
    pub fn changes_for(
        &self,
        asset: &Asset,
        questions: &[Question],
        manual: &HashMap<Uuid, bool>,
    ) -> Vec<AutoChangeView> {
        let (Some(checklist), Ok(symbol)) = (asset.asset_class.checklist(), cache_key(asset))
        else {
            return Vec::new();
        };
        self.changes
            .iter()
            .filter(|c| c.symbol == symbol)
            .flat_map(|c| {
                questions
                    .iter()
                    .filter(move |q| {
                        q.checklist == checklist
                            && q.auto_rule == Some(c.rule)
                            && !manual.contains_key(&q.id)
                    })
                    .map(move |q| AutoChangeView {
                        question_id: q.id,
                        rule: c.rule,
                        previous: c.previous,
                        answer: c.answer,
                        previous_evidence: c.previous_evidence.clone(),
                        evidence: c.evidence.clone(),
                        changed_at: c.changed_at,
                    })
            })
            .collect()
    }
}

/// A resposta automática (Sim ou Não) de cada pergunta ligada, para a conta da
/// nota.
pub fn auto_values(auto: &HashMap<Uuid, AutoAnswerView>) -> HashMap<Uuid, Option<bool>> {
    auto.iter().map(|(q, v)| (*q, v.answer)).collect()
}

// ---------------------------------------------------------------------------
// "Usar o dado" em lote.

/// Uma resposta da pessoa que passa a ser a do dado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handover {
    pub question_id: Uuid,
    pub prompt: String,
    /// A resposta dela hoje.
    pub from: bool,
    /// A do dado (que passa a valer e a acompanhar o dado).
    pub to: bool,
}

/// O que o lote faz num ativo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptionPreview {
    pub asset_id: Uuid,
    pub label: String,
    pub score_before: i16,
    pub source_before: ScoreSource,
    pub score_after: i16,
    pub source_after: ScoreSource,
    pub handovers: Vec<Handover>,
}

impl AdoptionPreview {
    /// Quantas respostas mudam de valor (as outras só passam a acompanhar o
    /// dado).
    pub fn changed(&self) -> usize {
        self.handovers.iter().filter(|h| h.from != h.to).count()
    }
}

/// O que "usar o dado em todas as perguntas que ele responde" faz em cada ativo
/// (`only`: só estes; `None`: a carteira inteira): as respostas da pessoa nas
/// perguntas que o dado responde (Sim ou Não) saem, e a nota é refeita com a
/// do dado. Ativo sem nada a entregar fica de fora.
pub fn adoption(view: &PortfolioView, only: Option<&[Uuid]>) -> Vec<AdoptionPreview> {
    view.assets
        .iter()
        .filter(|a| only.is_none_or(|ids| ids.contains(&a.asset.id)))
        .filter_map(|a| preview_of(a, &view.questions))
        .collect()
}

fn preview_of(view: &AssetView, questions: &[Question]) -> Option<AdoptionPreview> {
    let checklist = view.asset.asset_class.checklist()?;
    let handovers: Vec<Handover> = questions
        .iter()
        .filter(|q| q.checklist == checklist)
        .filter_map(|q| {
            let to = view.auto_answers.get(&q.id)?.answer?;
            let from = *view.answers.get(&q.id)?;
            Some(Handover {
                question_id: q.id,
                prompt: q.prompt.clone(),
                from,
                to,
            })
        })
        .collect();
    if handovers.is_empty() {
        return None;
    }
    let mut manual = view.answers.clone();
    for h in &handovers {
        manual.remove(&h.question_id);
    }
    let (score_after, source_after) = score_with(view, questions, &manual);
    Some(AdoptionPreview {
        asset_id: view.asset.id,
        label: view.label(),
        score_before: view.score,
        source_before: view.score_source,
        score_after,
        source_after,
        handovers,
    })
}

/// A nota de um ativo com estas respostas da pessoa e as automáticas no branco.
pub fn score_with(
    view: &AssetView,
    questions: &[Question],
    manual: &HashMap<Uuid, bool>,
) -> (i16, ScoreSource) {
    let checklist = view.asset.asset_class.checklist();
    let relevant: HashMap<Uuid, bool> = manual
        .iter()
        .filter(|(q, _)| {
            questions
                .iter()
                .any(|question| question.id == **q && Some(question.checklist) == checklist)
        })
        .map(|(q, a)| (*q, *a))
        .collect();
    let effective = auto_answers::effective_answers(&relevant, &auto_values(&view.auto_answers));
    scoring::score(
        view.asset.score_override,
        checklist,
        effective.values().map(|(answer, _)| *answer),
    )
}
