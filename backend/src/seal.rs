//! O Selo Prumo (docs/selo.md): a tarefa que mantém os fatos de cada papel em
//! dia com o dado, e a leitura do selo com os limites e as notas da pessoa.
//!
//! **Os fatos** (`seal_facts`) são de todos os papéis do Rastreador, inclusive
//! os que estão em carteira, mais as ações e FIIs de carteiras que ele não
//! tem. Nada vai à rede: tudo sai do que as outras tarefas guardaram (CVM e
//! B3). Nada deles é da pessoa.
//!
//! **Quando roda.** O padrão das respostas do universo
//! (`crate::universe_answers`): a cada [`CHECK_EVERY`] confere a impressão do
//! dado (`Store::seal_fingerprint`); mudou, ou passou [`FULL_EVERY`],
//! recalcula tudo em lotes de [`BATCH`], uma conexão por vez, com uma pausa
//! entre os lotes. Duas réplicas: a rodada é reservada por linha
//! (`seal_runs`).
//!
//! **A nota calculada** (`domain::stability`) sai da bolsa inteira, não de um
//! lote: a conta dos segmentos é feita uma vez por rodada, só com as companhias
//! do Rastreador e as que saíram da bolsa (a carteira de ninguém muda o número),
//! e os números dela ficam nos fatos de cada papel.
//!
//! **A leitura** ([`seals_of`]) calcula o estado e o nível na hora, com as
//! escolhas de quem pede. A regra está em `domain::seal`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use crate::domain::asset_class::AssetClass;
use crate::domain::auto_answers::PropertyReport;
use crate::domain::fundamentals::{
    annual_history, AssetFundamentals, CompanyMetrics, FundMetrics, Gap, Template, Unsupported,
};
use crate::domain::income::today_in_brazil;
use crate::domain::income_auto::parse_ticker;
use crate::domain::market::Kind;
use crate::domain::seal::facts::{
    exercises, governance, listed_since, Classification, CompanyFacts, DebtExemption, Exercise,
    Figures, FundFacts, PaperFacts, Reading, VacancyGap,
};
use crate::domain::seal::tag_along::{
    DeclaredLine, FilesRead, GovernanceReport, IndexPresence, TagAlongReadings,
};
use crate::domain::seal::{seal, NoSeal, Seal, SealKind};
use crate::domain::sector::{reference_key, FundType};
use crate::domain::stability::{last_closed_year, read_in_full, LossRates};
use crate::itag;
use crate::market::income::class_of;
use crate::store::seal::{ListedPaper, SealRun};
use crate::store::tag_along::IndexPortfolioState;
use crate::store::{Store, StoreError};
use uuid::Uuid;

/// De quanto em quanto tempo a tarefa confere se o dado mudou.
pub const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);
/// Recalcula mesmo sem o dado mudar depois disto.
pub const FULL_EVERY: time::Duration = time::Duration::hours(24);
/// Papéis por lote.
pub const BATCH: usize = 25;
/// Pausa entre dois lotes (as requisições da tela passam na frente).
pub const PAUSE: Duration = Duration::from_millis(200);
/// A reserva da rodada vale isto.
pub const CLAIM_FOR: time::Duration = time::Duration::minutes(30);
/// A forma dos fatos: muda quando a conta deles muda, para a versão nova
/// recalcular na subida.
const FACTS_VERSION: &str = "4";
/// O primeiro ano da série histórica da B3.
const FIRST_SERIES_YEAR: i32 = 1995;

// ------------------------------------------------------------- leitura --

/// O selo de um símbolo, para uma pessoa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperSeal {
    pub symbol: String,
    pub seal: Seal,
    /// Quando os fatos dele foram calculados.
    pub computed_at: Option<OffsetDateTime>,
}

/// Os selos de um pedido e a última rodada da tarefa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealsRead {
    pub computed_at: Option<OffsetDateTime>,
    pub seals: Vec<PaperSeal>,
}

/// Os selos de `symbols` (em maiúsculas), na ordem dada, com os limites e as
/// notas da pessoa.
pub async fn seals_of(
    store: &Store,
    user: Uuid,
    symbols: &[String],
    today: Date,
) -> Result<SealsRead, StoreError> {
    let run = store.seal_run().await?;
    let choices = store.seal_choices(user).await?;
    let mut stored = store.seal_facts(symbols).await?;
    let unknown: Vec<String> = symbols
        .iter()
        .filter(|s| !stored.contains_key(*s))
        .cloned()
        .collect();
    let mut reasons = reasons_without_facts(store, user, unknown).await?;
    let seals = symbols
        .iter()
        .map(|symbol| match stored.remove(symbol) {
            Some(found) => PaperSeal {
                symbol: symbol.clone(),
                seal: seal(symbol, &found.facts, &choices, today),
                computed_at: Some(found.computed_at),
            },
            None => PaperSeal {
                symbol: symbol.clone(),
                seal: Seal::none(None, reasons.remove(symbol).unwrap_or(NoSeal::NoData)),
                computed_at: None,
            },
        })
        .collect();
    Ok(SealsRead {
        computed_at: run.computed_at,
        seals,
    })
}

/// Se o texto é um código da B3 (`FORT3`, `FAKE11`).
fn b3_code(symbol: &str) -> bool {
    parse_ticker(symbol).is_some_and(|t| t.code == symbol)
}

/// Por que cada símbolo sem fatos não tem selo.
async fn reasons_without_facts(
    store: &Store,
    user: Uuid,
    symbols: Vec<String>,
) -> Result<HashMap<String, NoSeal>, StoreError> {
    let (codes, outside): (Vec<String>, Vec<String>) =
        symbols.into_iter().partition(|s| b3_code(s));
    let mut out: HashMap<String, NoSeal> =
        outside.into_iter().map(|s| (s, NoSeal::NotB3)).collect();
    if codes.is_empty() {
        return Ok(out);
    }
    let awaited = store.seal_awaited(user, &codes).await?;
    out.extend(awaited.into_iter().map(|s| (s, NoSeal::Pending)));
    let etfs = etf_symbols(store).await?;
    out.extend(
        codes
            .into_iter()
            .filter(|s| etfs.contains(s))
            .map(|s| (s, NoSeal::Etf)),
    );
    Ok(out)
}

async fn etf_symbols(store: &Store) -> Result<HashSet<String>, StoreError> {
    Ok(store
        .b3_etf_papers()
        .await?
        .into_iter()
        .map(|p| p.symbol)
        .collect())
}

// --------------------------------------------------------------- fatos --

/// Um papel que a rodada calcula.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SealSubject {
    symbol: String,
    /// O ISIN no Rastreador; `None` fora dele.
    isin: Option<String>,
    class: AssetClass,
}

impl SealSubject {
    fn kind(&self) -> SealKind {
        match self.class {
            AssetClass::BrReits => SealKind::Fund,
            _ => SealKind::Company,
        }
    }

    fn issuer(&self) -> Option<String> {
        parse_ticker(&self.symbol).map(|t| t.issuer)
    }
}

/// Os papéis do Rastreador e os das carteiras que ele não tem, por símbolo.
async fn seal_subjects(store: &Store) -> Result<Vec<SealSubject>, StoreError> {
    let mut out: BTreeMap<String, SealSubject> = store
        .auto_answer_subjects()
        .await?
        .into_iter()
        .map(|(symbol, class)| {
            let subject = SealSubject {
                symbol: symbol.clone(),
                isin: None,
                class,
            };
            (symbol, subject)
        })
        .collect();
    // O tipo do Rastreador vence a classe em que alguém cadastrou o papel.
    for paper in store.universe_papers().await? {
        if let Some(kind) = Kind::parse(&paper.kind) {
            out.insert(
                paper.symbol.clone(),
                SealSubject {
                    symbol: paper.symbol,
                    isin: Some(paper.isin),
                    class: class_of(kind),
                },
            );
        }
    }
    Ok(out.into_values().collect())
}

/// O que a rodada lê uma vez, para todos os lotes.
struct Reference {
    papers: Vec<ListedPaper>,
    by_isin: HashMap<String, usize>,
    /// O papel mais novo de cada código.
    by_symbol: HashMap<String, usize>,
    /// O primeiro pregão de cada emissor na série da B3.
    first_session: HashMap<String, Date>,
    /// O último ano da série carregada sem buraco desde o começo.
    loaded_through: i32,
    etfs: HashSet<String>,
    /// A última carteira do ITAG lida.
    itag: IndexPortfolioState,
    /// Os arquivos do tag along que já foram lidos.
    read: FilesRead,
    /// A conta da nota calculada; `None`: falta ler a DFP de algum ano, ou o
    /// mercado das companhias no cadastro.
    loss_rates: Option<LossRates>,
}

impl Reference {
    async fn load(
        store: &Store,
        subjects: &[SealSubject],
        today: Date,
    ) -> Result<Self, StoreError> {
        let papers = store.seal_listed_papers().await?;
        let loaded: HashSet<i32> = store
            .b3_history_years()
            .await?
            .into_iter()
            .filter(|y| y.status == "loaded")
            .map(|y| y.year)
            .collect();
        let mut by_isin = HashMap::new();
        let mut by_symbol = HashMap::new();
        let mut first_session: HashMap<String, Date> = HashMap::new();
        // Do pregão mais velho ao mais novo: o último de cada código fica.
        for (at, paper) in papers.iter().enumerate() {
            by_isin.insert(paper.isin.clone(), at);
            by_symbol.insert(paper.symbol.clone(), at);
            first_session
                .entry(paper.issuer.clone())
                .and_modify(|first| *first = (*first).min(paper.first_date))
                .or_insert(paper.first_date);
        }
        Ok(Self {
            loaded_through: (FIRST_SERIES_YEAR..)
                .take_while(|year| loaded.contains(year))
                .last()
                .unwrap_or(FIRST_SERIES_YEAR - 1),
            papers,
            by_isin,
            by_symbol,
            first_session,
            etfs: etf_symbols(store).await?,
            itag: store.index_portfolio(itag::INDEX).await?,
            read: store.tag_along_files_read(first_report_year(today)).await?,
            loss_rates: loss_rates(store, subjects, today).await?,
        })
    }

    /// O papel na série da B3: pelo ISIN do Rastreador, senão pelo código.
    fn paper(&self, subject: &SealSubject) -> Option<&ListedPaper> {
        subject
            .isin
            .as_ref()
            .and_then(|isin| self.by_isin.get(isin))
            .or_else(|| self.by_symbol.get(&subject.symbol))
            .and_then(|at| self.papers.get(*at))
    }

    /// Se o papel está na carteira do ITAG; `None`: ela nunca foi lida.
    fn in_itag(&self, symbol: &str) -> Option<IndexPresence> {
        self.itag.listed_on.map(|on| IndexPresence {
            listed: self.itag.symbols.contains(symbol),
            on,
        })
    }
}

/// A conta da nota calculada, com o resultado da operação da bolsa toda; `None`
/// enquanto a DFP de algum ano fechado, ou o mercado de cada companhia no
/// cadastro, não foi lido (seria a conta de meia bolsa).
async fn loss_rates(
    store: &Store,
    subjects: &[SealSubject],
    today: Date,
) -> Result<Option<LossRates>, StoreError> {
    let last_year = last_closed_year(today);
    let registered = store.registered_companies().await?;
    if !read_in_full(&store.operating_file_years().await?, &registered, last_year) {
        return Ok(None);
    }
    let listed = listed_companies(store, subjects).await?;
    Ok(LossRates::of(
        &store.operating_results().await?,
        &registered,
        &listed,
        last_year,
    ))
}

/// A classificação de cada companhia do Rastreador, pelo código da CVM.
async fn listed_companies(
    store: &Store,
    subjects: &[SealSubject],
) -> Result<BTreeMap<i32, Classification>, StoreError> {
    let companies: Vec<SealSubject> = subjects
        .iter()
        .filter(|s| s.isin.is_some() && s.kind() == SealKind::Company)
        .cloned()
        .collect();
    let mut classes = classes(store, &companies).await?;
    let issuers: Vec<String> = companies.iter().filter_map(SealSubject::issuer).collect();
    let codes = store.issuer_codes(&issuers).await?;
    let mut listed: BTreeMap<i32, Classification> = BTreeMap::new();
    for company in &companies {
        let code = company
            .issuer()
            .and_then(|issuer| codes.get(&issuer)?.cvm_code);
        let Some(code) = code else {
            continue;
        };
        let class = classes.remove(&company.symbol).unwrap_or_default();
        let kept = listed.entry(code).or_default();
        // Dois emissores da mesma companhia: vale o que a B3 classifica.
        if kept.sector.is_none() {
            *kept = class;
        }
    }
    Ok(listed)
}

/// O ano de arquivo mais velho em que um informe de governança ainda vale: o
/// anterior. Em janeiro quase ninguém entregou o do corrente.
fn first_report_year(today: Date) -> i32 {
    today.year() - 1
}

/// O que um lote lê de uma vez.
struct Batch {
    fundamentals: HashMap<String, AssetFundamentals>,
    classes: HashMap<String, Classification>,
    exercises: HashMap<i32, Vec<Exercise>>,
    /// O CNPJ de cada companhia, só com os dígitos.
    cnpjs: HashMap<i32, String>,
    /// Pelo CNPJ: as datas de listagem declaradas, o tag along declarado e o
    /// informe de governança.
    declared: HashMap<String, Vec<Date>>,
    tag_along: HashMap<String, Vec<DeclaredLine>>,
    reports: HashMap<String, GovernanceReport>,
    properties: HashMap<String, PropertyReport>,
}

impl Batch {
    async fn load(
        store: &Store,
        subjects: &[SealSubject],
        today: Date,
    ) -> Result<Self, StoreError> {
        let symbols: Vec<(String, AssetClass)> = subjects
            .iter()
            .map(|s| (s.symbol.clone(), s.class))
            .collect();
        let fundamentals = store.fundamentals_for_symbols(&symbols).await?;
        let mut holdings: HashMap<i32, bool> = HashMap::new();
        let mut funds: Vec<String> = Vec::new();
        for found in fundamentals.values() {
            match found {
                AssetFundamentals::Company(m) => {
                    holdings.insert(m.cvm_code, m.holding);
                }
                AssetFundamentals::Fund(m) => funds.push(m.cnpj.clone()),
                AssetFundamentals::Unsupported(_) => {}
            }
        }
        let codes: Vec<i32> = holdings.keys().copied().collect();
        let exercises = store
            .company_filings(&codes)
            .await?
            .into_iter()
            .map(|(code, filings)| {
                let holding = holdings.get(&code).copied().unwrap_or(false);
                (code, exercises(&annual_history(&filings, holding)))
            })
            .collect();
        let cnpjs = store.holder_cnpjs(&codes).await?;
        let companies: Vec<String> = cnpjs.values().cloned().collect();
        Ok(Self {
            fundamentals,
            classes: classes(store, subjects).await?,
            exercises,
            declared: store.declared_listing_dates(&companies).await?,
            tag_along: store.declared_tag_along(&companies).await?,
            reports: store
                .governance_reports(&companies, first_report_year(today))
                .await?,
            cnpjs,
            properties: store.fund_property_reports(&funds).await?,
        })
    }

    /// Os fatos de um papel.
    fn facts(&self, subject: &SealSubject, reference: &Reference, today: Date) -> PaperFacts {
        if reference.etfs.contains(&subject.symbol) {
            return PaperFacts::none(None, NoSeal::Etf);
        }
        let class = self
            .classes
            .get(&subject.symbol)
            .cloned()
            .unwrap_or_default();
        let kind = subject.kind();
        let off_scope = match kind {
            SealKind::Company => None,
            SealKind::Fund => out_of_scope(&class),
        };
        let reading = match (self.fundamentals.get(&subject.symbol), off_scope) {
            // O tipo que não tem selo responde mesmo sem o informe do mês.
            (_, Some(reason)) if reason != NoSeal::UnknownFundType => Err(reason),
            (Some(AssetFundamentals::Company(m)), _) => {
                Ok(Figures::Company(self.company(subject, m, reference, today)))
            }
            (Some(AssetFundamentals::Fund(m)), None) => Ok(Figures::Fund(self.fund(m))),
            (Some(AssetFundamentals::Fund(_)), Some(reason)) => Err(reason),
            (Some(AssetFundamentals::Unsupported(Unsupported::Pending)), _) => Err(NoSeal::Pending),
            _ => Err(NoSeal::NoData),
        };
        PaperFacts {
            class,
            reading: match reading {
                Ok(figures) => Reading::Sealed(figures),
                Err(reason) => Reading::None {
                    kind: Some(kind),
                    reason,
                },
            },
        }
    }

    fn company(
        &self,
        subject: &SealSubject,
        metrics: &CompanyMetrics,
        reference: &Reference,
        today: Date,
    ) -> CompanyFacts {
        let code = metrics.cvm_code;
        let session = subject
            .issuer()
            .and_then(|issuer| reference.first_session.get(&issuer).copied());
        let cnpj = self.cnpjs.get(&code);
        let declared = cnpj.and_then(|c| self.declared.get(c)).map(Vec::as_slice);
        let paper = reference.paper(subject);
        let governance = paper.and_then(|p| governance(&p.specification, p.last_date));
        let lines = cnpj.and_then(|c| self.tag_along.get(c)).map(Vec::as_slice);
        CompanyFacts {
            exercises: self.exercises.get(&code).cloned().unwrap_or_default(),
            debt_exemption: match metrics.template {
                Template::Bank | Template::Insurer => Some(DebtExemption::Financial),
                _ => metrics.holding.then_some(DebtExemption::Holding),
            },
            listed: listed_since(
                declared.unwrap_or_default(),
                session,
                session.is_some_and(|s| s.year() <= reference.loaded_through),
                today,
            ),
            tag_along: governance
                .zip(paper)
                .map(|(governance, paper)| {
                    TagAlongReadings::of(
                        &governance,
                        &paper.specification,
                        reference.read,
                        lines.unwrap_or_default(),
                        cnpj.and_then(|c| self.reports.get(c)).copied(),
                        reference.in_itag(&subject.symbol),
                    )
                })
                .unwrap_or_default(),
            governance,
            stability: self
                .classes
                .get(&subject.symbol)
                .zip(reference.loss_rates.as_ref())
                .and_then(|(class, rates)| rates.stability(code, class)),
        }
    }

    fn fund(&self, metrics: &FundMetrics) -> FundFacts {
        let properties = self.properties.get(&metrics.cnpj);
        let percent = |share: Decimal| (share * Decimal::ONE_HUNDRED).normalize();
        FundFacts {
            vacancy_percent: metrics.vacancy.value().map(percent),
            vacancy_gap: match metrics.vacancy.gap() {
                Some(Gap::NoRentalProperty) => Some(VacancyGap::NoProperties),
                Some(Gap::Implausible) => Some(VacancyGap::Implausible),
                _ => None,
            },
            vacancy_on: metrics.vacancy_reference_date,
            vacancy_skipped: metrics.vacancy_skipped.is_some(),
            properties: properties.map(|p| p.count),
            properties_on: properties.map(|p| p.reference),
            balance_on: Some(metrics.reference_date),
            net_assets: metrics.net_assets.value(),
            property_acquisition_debt: metrics.debts.property_acquisition,
            securitized_receivables_debt: metrics.debts.securitized_receivables,
            other_payables: metrics.debts.other_payables,
        }
    }
}

/// Por que o tipo do fundo fica sem selo; `None`: tijolo ou híbrido.
fn out_of_scope(class: &Classification) -> Option<NoSeal> {
    match class.sector.as_deref().and_then(FundType::from_label) {
        Some(FundType::Brick | FundType::Hybrid) => None,
        Some(FundType::Paper) => Some(NoSeal::PaperFund),
        Some(FundType::FundOfFunds) => Some(NoSeal::FundOfFunds),
        None => Some(NoSeal::UnknownFundType),
    }
}

/// O setor e o segmento de cada papel do lote.
async fn classes(
    store: &Store,
    subjects: &[SealSubject],
) -> Result<HashMap<String, Classification>, StoreError> {
    let keys: Vec<(&str, _)> = subjects
        .iter()
        .filter_map(|s| Some((s.symbol.as_str(), reference_key(s.class, &s.symbol)?)))
        .collect();
    let wanted: Vec<_> = keys.iter().map(|(_, key)| key.clone()).collect();
    let found = store.sector_reference(&wanted).await?;
    Ok(keys
        .into_iter()
        .filter_map(|(symbol, key)| {
            let info = found.get(&key)?;
            Some((
                symbol.to_owned(),
                Classification {
                    sector: Some(info.sector.clone()),
                    subsector: info.subsector.clone(),
                    segment: info.segment.clone(),
                },
            ))
        })
        .collect())
}

// -------------------------------------------------------------- tarefa --

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SealReport {
    /// Recalculou (o dado mudou ou venceu a conferência).
    pub ran: bool,
    pub symbols: usize,
}

/// A tarefa dos fatos do selo.
pub struct SealService {
    store: Store,
    pause: Duration,
}

impl SealService {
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
    fn fresh(run: &SealRun, print: &str, now: OffsetDateTime) -> bool {
        run.fingerprint.as_deref() == Some(print)
            && run.computed_at.is_some_and(|at| now - at < FULL_EVERY)
    }

    /// Confere o dado e recalcula se ele mudou (ou se venceu a conferência).
    pub async fn refresh(&self, now: OffsetDateTime) -> Result<SealReport, StoreError> {
        let print = format!("{FACTS_VERSION}|{}", self.store.seal_fingerprint().await?);
        if Self::fresh(&self.store.seal_run().await?, &print, now) {
            return Ok(SealReport::default());
        }
        let Some(claimed) = self.store.claim_seal_run(now, CLAIM_FOR).await? else {
            return Ok(SealReport::default());
        };
        // A lida antes pode estar velha: outra réplica pode ter terminado.
        if Self::fresh(&claimed, &print, now) {
            self.store.release_seal_run().await?;
            return Ok(SealReport::default());
        }
        let started = Instant::now();
        let report = match self.recompute(now).await {
            Ok(report) => report,
            Err(error) => {
                self.store.release_seal_run().await?;
                return Err(error);
            }
        };
        self.store
            .finish_seal_run(&SealRun {
                fingerprint: Some(print),
                computed_at: Some(now),
                symbols: i32::try_from(report.symbols).unwrap_or(i32::MAX),
                duration_ms: i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX),
            })
            .await?;
        Ok(report)
    }

    /// Recalcula todos os papéis, em lotes, e tira os que saíram.
    async fn recompute(&self, now: OffsetDateTime) -> Result<SealReport, StoreError> {
        let today = today_in_brazil(now);
        let subjects = seal_subjects(&self.store).await?;
        let reference = Reference::load(&self.store, &subjects, today).await?;
        for (i, subjects) in subjects.chunks(BATCH).enumerate() {
            if i > 0 && !self.pause.is_zero() {
                tokio::time::sleep(self.pause).await;
            }
            let batch = Batch::load(&self.store, subjects, today).await?;
            let papers: BTreeMap<String, PaperFacts> = subjects
                .iter()
                .map(|s| (s.symbol.clone(), batch.facts(s, &reference, today)))
                .collect();
            self.store.save_seal_facts(&papers, now).await?;
        }
        self.store.prune_seal_facts(now).await?;
        Ok(SealReport {
            ran: true,
            symbols: subjects.len(),
        })
    }

    /// A rodada periódica, até o processo encerrar (a primeira na hora).
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.refresh(OffsetDateTime::now_utc()).await {
                    Ok(report) if report.ran => {
                        tracing::info!(symbols = report.symbols, "fatos do selo recalculados");
                    }
                    Ok(_) => {}
                    Err(error) => {
                        tracing::error!(error = %error, "fatos do selo nao recalculados");
                    }
                }
            }
        })
    }
}
