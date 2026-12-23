//! Fundamentos: a tarefa que mantém em dia os dados da CVM das empresas e dos
//! FIIs da carteira. A conta está em `domain::fundamentals`; o porquê de cada
//! escolha, em `docs/fundamentos.md`.
//!
//! **Fontes.** Os dados abertos da CVM (`dados.cvm.gov.br`, ver [`cvm`]) e,
//! para ligar o ticker à companhia, o código CVM da página pública do emissor
//! e o número de ações, da página pública do emissor na B3 (ver [`b3`]).
//!
//! **Uma vez por dia, sem baixar à toa.** Cada arquivo é conferido com GET
//! condicional (a CVM responde 304 quando nada mudou). Só um arquivo novo, ou
//! uma companhia que entrou na carteira e ainda não foi lida naquela versão,
//! faz baixar de novo. Os arquivos de companhia vão para um arquivo temporário
//! e são lidos linha a linha; só as companhias da carteira (de todas as
//! pessoas) ficam.
//! O formulário de um ano encerrado de que só se lê o que não muda mais
//! ([`tag_along`]) é lido uma vez. O resultado da operação ([`operating`]) sai da
//! DFP de cada ano para **todas** as companhias do arquivo, um número por
//! exercício, numa leitura à parte.
//!
//! **Duas réplicas, quatro conexões.** Cada arquivo e cada emissor é
//! *reservado* no banco (quem marca primeiro lê; a outra réplica pula) e cada
//! gravação é uma transação curta com `pg_advisory_xact_lock`. Nenhuma conexão
//! fica presa durante o download. Quem reserva decide de novo com o estado
//! devolvido pela reserva, não com a lista lida no começo da rodada.
//!
//! **Fonte fora do ar não quebra nada.** A falha fica registrada, o que já
//! estava gravado continua valendo e a próxima tentativa vem em 6 h.

pub mod b3;
pub mod cvm;
pub mod download;
pub mod operating;
pub mod reference;
pub mod tag_along;
pub mod views;

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;
use std::time::Duration;

use time::OffsetDateTime;
use tokio::sync::Notify;

use self::b3::IssuerDirectory;
use self::download::{FetchError, Opened, Validators};
use crate::domain::asset_class::Market;
use crate::domain::fund_issuer::ChosenBy;
use crate::domain::fundamentals::{physical_vacancy, FilingKind, Vacancy};
use crate::domain::income::today_in_brazil;
use crate::store::fund_issuer::B3Fund;
use crate::store::fundamentals::{FundVacancy, IssuerCode, SourceState};
use crate::store::Store;

/// De quanto em quanto tempo a tarefa confere o que venceu.
pub const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);
/// Cada arquivo é conferido uma vez por dia (a CVM regera os arquivos de
/// madrugada).
pub const REVALIDATE_AFTER: time::Duration = time::Duration::hours(20);
/// Depois de uma falha, espera isto antes de tentar o mesmo arquivo.
pub const RETRY_AFTER: time::Duration = time::Duration::hours(6);
/// A vez de uma réplica num arquivo ou emissor; passou disso, a reserva é de
/// um processo que caiu.
pub const CLAIM_FOR: time::Duration = time::Duration::minutes(30);
/// O emissor achado é conferido de novo uma vez por dia (o número de ações
/// muda com desdobramento, grupamento e recompra cancelada); "a B3 não tem
/// código" espera uma semana.
pub const CODE_FOUND_TTL: time::Duration = time::Duration::hours(20);
pub const CODE_MISSING_TTL: time::Duration = time::Duration::days(7);
/// A primeira DFP dos dados abertos da CVM (a de 2010 traz também 2009, na
/// coluna de comparação): o histórico ano a ano lê todas, do ano corrente
/// até esta.
pub const FIRST_ANNUAL_YEAR: i32 = 2010;
/// O primeiro informe mensal e trimestral de FII dos dados abertos.
pub const FIRST_FUND_YEAR: i32 = 2016;
/// A versão do leitor de DFP: a 1 guarda também os proventos da DVA (o
/// payout); a 2 não lê a consolidada em branco como zero. Arquivo lido por
/// versão menor é lido de novo, inteiro.
pub const ANNUAL_READER_VERSION: i32 = 2;
/// A versão do leitor do Formulário de Referência.
pub const REFERENCE_READER_VERSION: i32 = 1;
/// A versão do leitor do cadastro: a 1 guarda a data de constituição e a
/// espécie de controle (as respostas automáticas); a 2, a categoria do registro e
/// o mercado (a nota de estabilidade).
pub const REGISTRY_READER_VERSION: i32 = 2;
/// A versão do leitor do resultado da operação.
pub const OPERATING_READER_VERSION: i32 = 1;
/// Pausa entre duas requisições à B3.
pub const PAUSE: Duration = Duration::from_millis(800);
/// Espera depois de um ativo novo, para juntar vários (importação da B3).
pub const DEBOUNCE: Duration = Duration::from_secs(30);

const CVM_BASE: &str = "https://dados.cvm.gov.br";

/// Um arquivo da CVM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Registry,
    Annual(i32),
    Quarterly(i32),
    FundMonthly(i32),
    FundQuarterly(i32),
    /// Formulário de Referência (participações, posição acionária, capital).
    ReferenceForm(i32),
    /// Formulário Cadastral (códigos de negociação).
    RegistrationForm(i32),
    /// O tag along declarado no último Formulário de Referência que o trazia
    /// ([`tag_along::DECLARED_YEAR`]).
    DeclaredTagAlong,
    /// Informe do Código de Governança.
    GovernanceReport(i32),
    /// O resultado da operação de todas as companhias, da mesma DFP de
    /// [`Source::Annual`] ([`operating`]).
    OperatingResults(i32),
}

impl Source {
    /// A chave em `cvm_sources`.
    pub fn key(self) -> String {
        match self {
            Source::Registry => "registry".to_owned(),
            Source::Annual(year) => format!("annual:{year}"),
            Source::Quarterly(year) => format!("quarterly:{year}"),
            Source::FundMonthly(year) => format!("fund_monthly:{year}"),
            Source::FundQuarterly(year) => format!("fund_quarterly:{year}"),
            Source::ReferenceForm(year) => format!("reference_form:{year}"),
            Source::RegistrationForm(year) => format!("registration_form:{year}"),
            Source::DeclaredTagAlong => format!("declared_tag_along:{}", tag_along::DECLARED_YEAR),
            Source::GovernanceReport(year) => format!("governance_report:{year}"),
            Source::OperatingResults(year) => format!("operating:{year}"),
        }
    }

    pub fn path(self) -> String {
        match self {
            Source::Registry => cvm::REGISTRY_PATH.to_owned(),
            Source::Annual(year) | Source::OperatingResults(year) => {
                cvm::path(FilingKind::Annual, year)
            }
            Source::Quarterly(year) => cvm::path(FilingKind::Quarterly, year),
            Source::FundMonthly(year) => cvm::fund_monthly_path(year),
            Source::FundQuarterly(year) => cvm::fund_quarterly_path(year),
            Source::ReferenceForm(year) => reference::reference_path(year),
            Source::RegistrationForm(year) => reference::registration_path(year),
            Source::DeclaredTagAlong => reference::reference_path(tag_along::DECLARED_YEAR),
            Source::GovernanceReport(year) => tag_along::governance_path(year),
        }
    }

    fn company_file(self) -> bool {
        matches!(
            self,
            Source::Annual(_) | Source::Quarterly(_) | Source::ReferenceForm(_)
        )
    }

    /// Um arquivo de um ano encerrado de que só se lê o que não muda mais: lido
    /// uma vez, não é conferido de novo. A CVM regera os últimos anos toda semana,
    /// com o mesmo conteúdo e outro ETag, e o GET condicional baixaria 10 MB à
    /// toa. Só um leitor de versão nova o relê.
    fn settled(self) -> bool {
        matches!(self, Source::DeclaredTagAlong)
    }

    /// A versão do leitor deste arquivo (`cvm_sources.reader_version`).
    pub fn reader_version(self) -> i32 {
        match self {
            Source::Annual(_) => ANNUAL_READER_VERSION,
            Source::ReferenceForm(_) => REFERENCE_READER_VERSION,
            Source::Registry => REGISTRY_READER_VERSION,
            Source::OperatingResults(_) => OPERATING_READER_VERSION,
            _ => 0,
        }
    }
}

/// Como ler um arquivo agora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// GET condicional: só baixa se a CVM publicou versão nova.
    Revalidate,
    /// Nunca lido: baixa e lê para todas as companhias.
    Full,
    /// A versão lida não teve estas companhias (entraram na carteira depois).
    Extend(BTreeSet<i32>),
}

/// Se o arquivo precisa ser lido agora, e como. Arquivo lido por um leitor de
/// versão menor que a deste código é lido de novo, inteiro (sem o GET
/// condicional: a CVM responderia 304).
pub fn due(
    source: Source,
    state: Option<&SourceState>,
    wanted: &BTreeSet<i32>,
    now: OffsetDateTime,
) -> Option<Mode> {
    if outdated(source.reader_version(), state, now) {
        return Some(Mode::Full);
    }
    let mode = due_with(source.company_file(), state, wanted, now);
    match state {
        // Lido (o 404 não deixa validador, e o arquivo ausente se confere).
        Some(state) if source.settled() && !state.validators.is_empty() => {
            mode.filter(|m| *m != Mode::Revalidate)
        }
        _ => mode,
    }
}

/// Se o arquivo já foi lido, mas por um leitor de versão menor que
/// `reader_version`: é hora de ler de novo, inteiro. Depois de uma falha, espera
/// [`RETRY_AFTER`] como sempre.
pub fn outdated(reader_version: i32, state: Option<&SourceState>, now: OffsetDateTime) -> bool {
    state.is_some_and(|state| {
        state.checked_at.is_some()
            && state.reader_version < reader_version
            && !failed_recently(state, now)
    })
}

/// A mesma regra para qualquer arquivo da CVM (a Agenda lê outros):
/// `company_file` diz se o arquivo é lido só para as companhias `wanted`.
pub fn due_with(
    company_file: bool,
    state: Option<&SourceState>,
    wanted: &BTreeSet<i32>,
    now: OffsetDateTime,
) -> Option<Mode> {
    let Some(state) = state else {
        return Some(Mode::Full);
    };
    if failed_recently(state, now) {
        return None;
    }
    let Some(checked) = state.checked_at else {
        return Some(Mode::Full);
    };
    if company_file {
        let missing: BTreeSet<i32> = wanted.difference(&state.scanned).copied().collect();
        if !missing.is_empty() {
            return Some(Mode::Extend(missing));
        }
    }
    (now - checked >= REVALIDATE_AFTER).then_some(Mode::Revalidate)
}

fn failed_recently(state: &SourceState, now: OffsetDateTime) -> bool {
    state.last_error.is_some() && state.attempted_at.is_some_and(|at| now - at < RETRY_AFTER)
}

/// O modo de leitura quando o que está gravado ainda não tem tudo que este
/// código lê do arquivo (`incomplete`: o informe mensal de FII sem o ativo
/// total, o caixa ou as dívidas, `Store::fund_balance_missing`; o Formulário
/// Cadastral sem as datas, `Store::ticker_dates_missing`): o arquivo inteiro, sem o
/// GET condicional (a CVM responderia 304), mesmo que ele esteja em dia. Depois
/// de uma falha, espera [`RETRY_AFTER`] como sempre.
pub fn with_backfill(
    mode: Option<Mode>,
    incomplete: bool,
    state: Option<&SourceState>,
    now: OffsetDateTime,
) -> Option<Mode> {
    if !incomplete {
        return mode;
    }
    match state {
        Some(state) if failed_recently(state, now) => None,
        _ => Some(Mode::Full),
    }
}

/// Se o emissor (código CVM e ações) precisa ser buscado na B3.
pub fn code_due(known: Option<&IssuerCode>, now: OffsetDateTime) -> bool {
    match known {
        None
        | Some(IssuerCode {
            fetched_at: None, ..
        }) => true,
        Some(IssuerCode {
            cvm_code,
            fetched_at: Some(at),
            ..
        }) => {
            let ttl = if cvm_code.is_some() {
                CODE_FOUND_TTL
            } else {
                CODE_MISSING_TTL
            };
            now - *at >= ttl
        }
    }
}

/// Se o fundo de uma sigla de FII precisa ser buscado na B3: nunca buscado,
/// achado há mais de [`CODE_FOUND_TTL`] ou não achado há mais de
/// [`CODE_MISSING_TTL`] (as mesmas idades do código CVM das companhias).
pub fn fund_due(known: Option<&B3Fund>, now: OffsetDateTime) -> bool {
    match known {
        None
        | Some(B3Fund {
            fetched_at: None, ..
        }) => true,
        Some(B3Fund {
            cnpj,
            fetched_at: Some(at),
            ..
        }) => {
            let ttl = if cnpj.is_some() {
                CODE_FOUND_TTL
            } else {
                CODE_MISSING_TTL
            };
            now - *at >= ttl
        }
    }
}

/// Companhias lidas por passada num arquivo de DFP ou ITR: medido no ITR de
/// 2026 (651 companhias, 194 mil linhas guardáveis), 150 companhias deixam a
/// passada abaixo de ~12 MB.
pub const CODES_PER_PASS: usize = 150;

/// As companhias de uma leitura, em passadas.
pub fn passes(codes: &BTreeSet<i32>) -> Vec<HashSet<i32>> {
    let list: Vec<i32> = codes.iter().copied().collect();
    if list.is_empty() {
        return vec![HashSet::new()];
    }
    list.chunks(CODES_PER_PASS)
        .map(|chunk| chunk.iter().copied().collect())
        .collect()
}

/// A mesma versão do arquivo entre duas passadas. Sem validador nenhum (o
/// servidor não diz), não há como saber: vale como a mesma.
fn same_file(a: &Validators, b: &Validators) -> bool {
    (a.is_empty() && b.is_empty()) || a.same_version(b)
}

/// Os anos de DFP, do corrente até o primeiro arquivo aberto.
fn annual_years(year: i32) -> impl Iterator<Item = i32> {
    (FIRST_ANNUAL_YEAR.min(year)..=year).rev()
}

/// Os arquivos de uma rodada: os de companhia só com companhia na carteira,
/// os de FII só com FII. Os anos mais novos primeiro (a tela de hoje usa
/// eles); depois o histórico, até o primeiro arquivo aberto. O resultado da
/// operação vai por último: baixa as DFP de novo, e nenhuma tela espera por ele.
pub fn sources(year: i32, companies: bool, funds: bool) -> Vec<Source> {
    let mut list = Vec::new();
    if companies {
        list.push(Source::Registry);
        list.extend(annual_years(year).map(Source::Annual));
        list.extend([Source::Quarterly(year), Source::Quarterly(year - 1)]);
        list.extend([Source::ReferenceForm(year), Source::ReferenceForm(year - 1)]);
        list.extend([
            Source::RegistrationForm(year),
            Source::RegistrationForm(year - 1),
        ]);
        list.extend([
            Source::DeclaredTagAlong,
            Source::GovernanceReport(year),
            Source::GovernanceReport(year - 1),
        ]);
    }
    if funds {
        list.extend([
            Source::FundMonthly(year),
            Source::FundMonthly(year - 1),
            Source::FundQuarterly(year),
            Source::FundQuarterly(year - 1),
        ]);
        let older = FIRST_FUND_YEAR.min(year - 1)..=year - 2;
        for old in older.rev() {
            list.extend([Source::FundMonthly(old), Source::FundQuarterly(old)]);
        }
    }
    if companies {
        list.extend(annual_years(year).map(Source::OperatingResults));
    }
    list
}

/// Os informes de FII que a tela de hoje usa (o ano corrente e o anterior):
/// os outros só alimentam o histórico ano a ano.
pub fn recent_fund_year(file_year: i32, year: i32) -> bool {
    file_year >= year - 1
}

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoundReport {
    pub codes_fetched: usize,
    pub codes_failed: usize,
    /// FIIs cujo CNPJ a B3 respondeu (achando o fundo ou não) e os que falharam.
    pub funds_fetched: usize,
    pub funds_failed: usize,
    /// Arquivos lidos (baixados) e gravados.
    pub updated: usize,
    /// Arquivos que a CVM disse não terem mudado (304) ou que ainda não existem.
    pub unchanged: usize,
    pub failed: usize,
}

pub struct FundamentalsService {
    store: Store,
    /// `None`: fontes externas desligadas; a tela mostra o que já está gravado.
    http: Option<reqwest::Client>,
    codes: Option<Arc<dyn IssuerDirectory>>,
    base: String,
    pause: Duration,
    debounce: Duration,
    wake: Notify,
}

impl FundamentalsService {
    pub fn new(store: Store, http: reqwest::Client, codes: Arc<dyn IssuerDirectory>) -> Self {
        Self {
            store,
            http: Some(http),
            codes: Some(codes),
            base: CVM_BASE.to_owned(),
            pause: PAUSE,
            debounce: DEBOUNCE,
            wake: Notify::new(),
        }
    }

    /// Sem fonte: nada é buscado, só o gravado é servido.
    pub fn disabled(store: Store) -> Self {
        Self {
            store,
            http: None,
            codes: None,
            base: CVM_BASE.to_owned(),
            pause: PAUSE,
            debounce: DEBOUNCE,
            wake: Notify::new(),
        }
    }

    /// Para os testes apontarem a CVM para um servidor falso.
    pub fn with_base(mut self, base: &str) -> Self {
        base.trim_end_matches('/').clone_into(&mut self.base);
        self
    }

    /// Pausa entre requisições à B3 e espera depois de ativo novo (os testes
    /// usam zero).
    pub fn with_timing(mut self, pause: Duration, debounce: Duration) -> Self {
        self.pause = pause;
        self.debounce = debounce;
        self
    }

    pub fn enabled(&self) -> bool {
        self.http.is_some()
    }

    /// Um ativo da B3 entrou na carteira (ou mudou de símbolo): a próxima
    /// rodada vem já, sem esperar a hora.
    pub fn prefetch(&self, market: Market, symbol: Option<&str>) {
        if market == Market::B3 && symbol.is_some() {
            self.wake();
        }
    }

    /// Adianta a próxima rodada (o universo do mercado ganhou companhia com
    /// código CVM, `crate::market`).
    pub fn wake(&self) {
        if self.enabled() {
            self.wake.notify_one();
        }
    }

    /// Busca na B3 o código CVM dos emissores que ainda não têm (ou venceram).
    async fn resolve_codes(
        &self,
        issuers: &[String],
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) {
        let Some(codes) = &self.codes else {
            return;
        };
        let known = match self.store.issuer_codes(issuers).await {
            Ok(known) => known,
            Err(error) => {
                tracing::error!(error = %error, "codigos CVM ilegiveis");
                return;
            }
        };
        let mut first = true;
        for issuer in issuers {
            if !code_due(known.get(issuer), now) {
                continue;
            }
            let fresh = match self.store.claim_issuer_code(issuer, now, CLAIM_FOR).await {
                Ok(Some(fresh)) => fresh,
                Ok(None) => continue,
                Err(error) => {
                    tracing::error!(error = %error, "reserva do emissor falhou");
                    continue;
                }
            };
            // A lista lida no começo pode estar velha: outra réplica pode ter
            // buscado este emissor e soltado a reserva nesse meio-tempo.
            if !code_due(Some(&fresh), now) {
                if let Err(error) = self.store.release_issuer_code(issuer).await {
                    tracing::error!(error = %error, "reserva do emissor nao liberada");
                }
                continue;
            }
            if !first {
                tokio::time::sleep(self.pause).await;
            }
            first = false;
            match codes.issuer(issuer).await {
                Ok(info) => {
                    if let Err(error) = self.store.save_issuer_code(issuer, &info, now).await {
                        tracing::error!(issuer = %issuer, error = %error, "codigo CVM nao gravado");
                        report.codes_failed += 1;
                    } else {
                        report.codes_fetched += 1;
                    }
                }
                Err(reason) => {
                    report.codes_failed += 1;
                    tracing::warn!(issuer = %issuer, reason = %reason, "codigo CVM indisponivel na B3");
                    if let Err(error) = self.store.release_issuer_code(issuer).await {
                        tracing::error!(error = %error, "reserva do emissor nao liberada");
                    }
                }
            }
        }
    }

    /// O CNPJ que a B3 lista para cada sigla de FII das carteiras (a fonte do
    /// ticker: `domain::fund_issuer`), e o aviso no log de cada emissor que
    /// mais de um fundo declara sem a B3 para decidir.
    async fn resolve_funds(&self, funds: &[String], now: OffsetDateTime, report: &mut RoundReport) {
        let Some(directory) = &self.codes else {
            return;
        };
        let known = match self.store.b3_funds(funds).await {
            Ok(known) => known,
            Err(error) => {
                tracing::error!(error = %error, "fundos da B3 ilegiveis");
                return;
            }
        };
        let mut first = true;
        for issuer in funds {
            if !fund_due(known.get(issuer), now) {
                continue;
            }
            let fresh = match self.store.claim_b3_fund(issuer, now, CLAIM_FOR).await {
                Ok(Some(fresh)) => fresh,
                Ok(None) => continue,
                Err(error) => {
                    tracing::error!(error = %error, "reserva do fundo falhou");
                    continue;
                }
            };
            // A decisão que vale é a tomada com o estado lido ao reservar.
            if !fund_due(Some(&fresh), now) {
                if let Err(error) = self.store.release_b3_fund(issuer).await {
                    tracing::error!(error = %error, "reserva do fundo nao liberada");
                }
                continue;
            }
            if !first {
                tokio::time::sleep(self.pause).await;
            }
            first = false;
            match directory.fund(issuer).await {
                Ok(fund) => {
                    if let Err(error) = self.store.save_b3_fund(issuer, fund.as_ref(), now).await {
                        tracing::error!(issuer = %issuer, error = %error, "fundo da B3 nao gravado");
                        report.funds_failed += 1;
                    } else {
                        report.funds_fetched += 1;
                    }
                }
                Err(reason) => {
                    report.funds_failed += 1;
                    tracing::warn!(issuer = %issuer, reason = %reason, "fundo indisponivel na B3");
                    if let Err(error) = self.store.release_b3_fund(issuer).await {
                        tracing::error!(error = %error, "reserva do fundo nao liberada");
                    }
                }
            }
        }
        match self.store.fund_cnpjs(funds).await {
            Ok(chosen) => {
                for (issuer, choice) in chosen {
                    if !choice.rivals.is_empty() && choice.by != ChosenBy::B3 {
                        tracing::warn!(
                            issuer = %issuer,
                            chosen = %choice.cnpj,
                            rivals = ?choice.rivals,
                            "mais de um fundo declara o ISIN da cota; vale o que declara ha mais tempo"
                        );
                    }
                }
            }
            Err(error) => tracing::error!(error = %error, "fundos dos emissores ilegiveis"),
        }
    }

    /// Uma rodada: os códigos que faltam e os arquivos vencidos.
    pub async fn round(&self, now: OffsetDateTime) -> RoundReport {
        let mut report = RoundReport::default();
        let Some(http) = &self.http else {
            return report;
        };
        let wanted = match self.store.fundamentals_wanted().await {
            Ok(wanted) => wanted,
            Err(error) => {
                tracing::error!(error = %error, "carteiras ilegiveis para os fundamentos");
                return report;
            }
        };
        let issuers: Vec<String> = wanted.companies.iter().cloned().collect();
        self.resolve_codes(&issuers, now, &mut report).await;
        let funds: Vec<String> = wanted.funds.iter().cloned().collect();
        self.resolve_funds(&funds, now, &mut report).await;
        let mut codes: BTreeSet<i32> = match self.store.issuer_codes(&issuers).await {
            Ok(known) => known.values().filter_map(|c| c.cvm_code).collect(),
            Err(error) => {
                tracing::error!(error = %error, "codigos CVM ilegiveis");
                return report;
            }
        };
        // As companhias do universo do mercado (o rastreador e a página de
        // qualquer ativo, `crate::market`) também têm os balanços lidos.
        match self.store.market_company_codes().await {
            Ok(universe) => codes.extend(universe),
            Err(error) => tracing::error!(error = %error, "companhias do mercado ilegiveis"),
        }
        let states = match self.store.cvm_source_states().await {
            Ok(states) => states,
            Err(error) => {
                tracing::error!(error = %error, "estado dos arquivos da CVM ilegivel");
                return report;
            }
        };
        let year = today_in_brazil(now).year();
        for source in sources(year, !codes.is_empty(), !wanted.funds.is_empty()) {
            let key = source.key();
            let incomplete = self.incomplete(source, year).await;
            if with_backfill(
                due(source, states.get(&key), &codes, now),
                incomplete,
                states.get(&key),
                now,
            )
            .is_none()
            {
                continue;
            }
            let fresh = match self.store.claim_cvm_source(&key, now, CLAIM_FOR).await {
                Ok(Some(fresh)) => fresh,
                Ok(None) => continue,
                Err(error) => {
                    tracing::error!(source = %key, error = %error, "reserva do arquivo falhou");
                    continue;
                }
            };
            // A lista lida no começo da rodada pode estar velha: outra réplica
            // pode ter lido este arquivo e soltado a reserva nesse meio-tempo.
            // A decisão que vale é a tomada com o estado lido ao reservar.
            let state = Some(&fresh);
            let Some(mode) = with_backfill(due(source, state, &codes, now), incomplete, state, now)
            else {
                if let Err(error) = self.store.release_cvm_source(&key).await {
                    tracing::error!(source = %key, error = %error, "reserva nao solta");
                }
                continue;
            };
            match self.read(http, source, &mode, state, &codes, now).await {
                Ok(true) => {
                    report.updated += 1;
                    tracing::info!(source = %key, "arquivo da CVM lido");
                }
                Ok(false) => report.unchanged += 1,
                Err(reason) => {
                    report.failed += 1;
                    tracing::warn!(source = %key, reason = %reason, "arquivo da CVM nao lido");
                    if let Err(error) = self
                        .store
                        .record_cvm_source_failure(&key, now, &reason)
                        .await
                    {
                        tracing::error!(source = %key, error = %error, "falha nao registrada");
                    }
                }
            }
        }
        report
    }

    /// Se o gravado a partir de `source` ainda não tem tudo que este código lê
    /// dele ([`with_backfill`]): o informe mensal de FII dos dois anos recentes
    /// (os que gravam `cvm_funds`), enquanto houver fundo do ano sem o ativo
    /// total, o caixa ou as dívidas; e o Formulário Cadastral, enquanto houver
    /// código do ano sem o começo da negociação e da listagem.
    async fn incomplete(&self, source: Source, current: i32) -> bool {
        let missing = match source {
            Source::FundMonthly(year) if recent_fund_year(year, current) => {
                self.store.fund_balance_missing(year).await
            }
            Source::RegistrationForm(year) => self.store.ticker_dates_missing(year).await,
            _ => return false,
        };
        match missing {
            Ok(missing) => missing,
            Err(error) => {
                tracing::error!(
                    source = %source.key(),
                    error = %error,
                    "colunas novas do arquivo da CVM ilegiveis"
                );
                false
            }
        }
    }

    /// Lê um arquivo e grava. `Ok(false)`: nada mudou (304, ou o arquivo do
    /// ano ainda não existe).
    async fn read(
        &self,
        http: &reqwest::Client,
        source: Source,
        mode: &Mode,
        state: Option<&SourceState>,
        wanted: &BTreeSet<i32>,
        now: OffsetDateTime,
    ) -> Result<bool, String> {
        let current = today_in_brazil(now).year();
        let key = source.key();
        let url = format!("{}{}", self.base, source.path());
        let known = match mode {
            Mode::Revalidate => state.map(|s| &s.validators).filter(|v| !v.is_empty()),
            Mode::Full | Mode::Extend(_) => None,
        };
        let download = match download::open(http, &url, known).await {
            Ok(Opened::NotModified) => {
                self.store
                    .record_cvm_source_unchanged(&key, now)
                    .await
                    .map_err(|e| e.to_string())?;
                return Ok(false);
            }
            Ok(Opened::Body(download)) => download,
            Err(FetchError::NotFound) => {
                self.store
                    .record_cvm_source_absent_read(&key, wanted, source.reader_version(), now)
                    .await
                    .map_err(|e| e.to_string())?;
                return Ok(false);
            }
            Err(error) => return Err(error.to_string()),
        };
        let validators: Validators = download.validators.clone();
        let store = &self.store;
        let saved = match source {
            Source::Annual(year) | Source::Quarterly(year) => {
                let kind = if matches!(source, Source::Annual(_)) {
                    FilingKind::Annual
                } else {
                    FilingKind::Quarterly
                };
                // A mesma versão já lida, com companhias novas: lê só as novas.
                let same_version = state.is_some_and(|s| {
                    s.checked_at.is_some() && s.validators.same_version(&validators)
                });
                let (read, scanned) = match mode {
                    Mode::Extend(missing) if same_version => (
                        missing.clone(),
                        state
                            .map(|s| s.scanned.union(missing).copied().collect())
                            .unwrap_or_else(|| missing.clone()),
                    ),
                    _ => (wanted.clone(), wanted.clone()),
                };
                // Em passadas de até [`CODES_PER_PASS`] companhias: o que fica
                // em memória é o de uma passada (o universo do mercado tem
                // ~400 companhias; o ITR aberto, 780 MB). Cada passada baixa o
                // arquivo de novo e grava o que leu. A versão do leitor só é
                // gravada com a última passada lida por inteiro, da mesma versão
                // do arquivo: leitura pela metade (falha, arquivo trocado no
                // meio) deixa a versão de antes, e a próxima rodada relê.
                let base: BTreeSet<i32> = scanned.difference(&read).copied().collect();
                let passes = passes(&read);
                let last = passes.len();
                let mut done = base;
                let mut body = Some(download);
                for (index, codes) in passes.into_iter().enumerate() {
                    let download = match body.take() {
                        Some(download) => download,
                        None => match download::open(http, &url, None).await {
                            Ok(Opened::Body(download)) => download,
                            Ok(Opened::NotModified) => break,
                            Err(error) => return Err(error.to_string()),
                        },
                    };
                    // O arquivo mudou no meio: o que já foi gravado vale para a
                    // versão anterior, e a próxima rodada lê de novo o resto.
                    if !same_file(&download.validators, &validators) {
                        break;
                    }
                    let filings = download
                        .parse({
                            let codes = codes.clone();
                            move |reader| cvm::parse_company_archive(reader, kind, year, &codes)
                        })
                        .await
                        .map_err(|e| e.to_string())?;
                    done.extend(codes);
                    let whole = (index + 1 == last).then_some(source.reader_version());
                    store
                        .save_company_filings_read(&key, &filings, &validators, &done, whole, now)
                        .await
                        .map_err(|e| e.to_string())?;
                }
                Ok(())
            }
            Source::Registry => {
                let list = download
                    .parse(cvm::parse_registry)
                    .await
                    .map_err(|e| e.to_string())?;
                store.save_registry(&key, &list, &validators, now).await
            }
            Source::FundMonthly(year) => {
                let monthly = download
                    .parse(move |reader| cvm::parse_fund_monthly(reader, year))
                    .await
                    .map_err(|e| e.to_string())?;
                store
                    .save_fund_monthly_years(
                        &key,
                        &monthly,
                        recent_fund_year(year, current),
                        &validators,
                        now,
                    )
                    .await
            }
            Source::FundQuarterly(year) => {
                let quarters = download
                    .parse(move |reader| cvm::parse_fund_quarterly(reader, year))
                    .await
                    .map_err(|e| e.to_string())?;
                let rows: Vec<FundVacancy> = quarters
                    .into_iter()
                    .map(|q| {
                        let (value, properties) = physical_vacancy(&q.properties);
                        FundVacancy {
                            cnpj: q.cnpj,
                            vacancy: Vacancy {
                                reference_date: q.reference_date,
                                value,
                                properties,
                            },
                        }
                    })
                    .collect();
                store
                    .save_fund_quarterly_years(
                        &key,
                        &rows,
                        recent_fund_year(year, current),
                        &validators,
                        now,
                    )
                    .await
            }
            Source::ReferenceForm(year) => {
                let codes: Vec<i32> = wanted.iter().copied().collect();
                let holders: HashSet<String> = store
                    .holder_cnpjs(&codes)
                    .await
                    .map_err(|e| e.to_string())?
                    .into_values()
                    .collect();
                let list: Vec<String> = holders.iter().cloned().collect();
                let known = store
                    .known_investees(&list)
                    .await
                    .map_err(|e| e.to_string())?;
                let form = download
                    .parse(move |reader| {
                        reference::parse_reference_form(reader, year, &holders, &known)
                    })
                    .await
                    .map_err(|e| e.to_string())?;
                store
                    .save_reference_form(
                        &key,
                        &form,
                        &validators,
                        wanted,
                        source.reader_version(),
                        now,
                    )
                    .await
            }
            Source::RegistrationForm(year) => {
                let rows = download
                    .parse(move |reader| reference::parse_registration_form(reader, year))
                    .await
                    .map_err(|e| e.to_string())?;
                store
                    .save_registration_form(&key, &rows, &validators, now)
                    .await
            }
            Source::DeclaredTagAlong => {
                let rows = download
                    .parse(|reader| tag_along::parse_declared(reader, tag_along::DECLARED_YEAR))
                    .await
                    .map_err(|e| e.to_string())?;
                store
                    .save_declared_tag_along(&key, &rows, &validators, now)
                    .await
            }
            Source::GovernanceReport(year) => {
                let rows = download
                    .parse(move |reader| tag_along::parse_reports(reader, year))
                    .await
                    .map_err(|e| e.to_string())?;
                store
                    .save_governance_answers(&key, year, &rows, &validators, now)
                    .await
            }
            Source::OperatingResults(year) => {
                let rows = download
                    .parse(move |reader| operating::parse_operating_results(reader, year))
                    .await
                    .map_err(|e| e.to_string())?;
                store
                    .save_operating_results(&key, year, &rows, &validators, now)
                    .await
            }
        };
        saved.map(|()| true).map_err(|e| e.to_string())
    }

    /// A rodada periódica, até o processo encerrar: a primeira na hora; ativo
    /// novo adianta a próxima.
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    _ = ticker.tick() => {}
                    () = self.wake.notified() => tokio::time::sleep(self.debounce).await,
                }
                let report = self.round(OffsetDateTime::now_utc()).await;
                tracing::info!(
                    codes_fetched = report.codes_fetched,
                    codes_failed = report.codes_failed,
                    updated = report.updated,
                    unchanged = report.unchanged,
                    failed = report.failed,
                    "fundamentos conferidos"
                );
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    fn state(
        checked: Option<time::Duration>,
        failed: Option<time::Duration>,
        scanned: &[i32],
        now: OffsetDateTime,
    ) -> SourceState {
        SourceState {
            validators: Validators::default(),
            scanned: scanned.iter().copied().collect(),
            attempted_at: failed.or(checked).map(|ago| now - ago),
            checked_at: checked.map(|ago| now - ago),
            last_error: failed.map(|_| "fora".to_owned()),
            reader_version: ANNUAL_READER_VERSION,
        }
    }

    fn set(codes: &[i32]) -> BTreeSet<i32> {
        codes.iter().copied().collect()
    }

    #[test]
    fn a_file_is_read_once_a_day_and_again_for_new_companies() {
        let now = datetime!(2026-11-26 12:00 UTC);
        let annual = Source::Annual(2025);
        assert_eq!(due(annual, None, &set(&[1]), now), Some(Mode::Full));
        let fresh = state(Some(time::Duration::hours(2)), None, &[1, 2], now);
        assert_eq!(due(annual, Some(&fresh), &set(&[1, 2]), now), None);
        assert_eq!(due(annual, Some(&fresh), &set(&[1]), now), None);
        // Companhia nova: lê de novo só ela.
        assert_eq!(
            due(annual, Some(&fresh), &set(&[1, 3]), now),
            Some(Mode::Extend(set(&[3])))
        );
        // Arquivo de FII não tem lista de companhias.
        assert_eq!(
            due(Source::FundMonthly(2026), Some(&fresh), &set(&[3]), now),
            None
        );
        let old = state(Some(time::Duration::hours(21)), None, &[1], now);
        assert_eq!(
            due(annual, Some(&old), &set(&[1]), now),
            Some(Mode::Revalidate)
        );
    }

    #[test]
    fn an_incomplete_fund_report_is_read_again_in_full() {
        let now = datetime!(2026-11-26 12:00 UTC);
        let monthly = Source::FundMonthly(2026);
        let fresh = state(Some(time::Duration::hours(2)), None, &[], now);
        // Em dia: nada a ler; incompleto, o arquivo inteiro (sem 304).
        assert_eq!(due(monthly, Some(&fresh), &set(&[]), now), None);
        assert_eq!(
            with_backfill(None, true, Some(&fresh), now),
            Some(Mode::Full)
        );
        assert_eq!(
            with_backfill(Some(Mode::Revalidate), true, Some(&fresh), now),
            Some(Mode::Full)
        );
        assert_eq!(with_backfill(None, true, None, now), Some(Mode::Full));
        // Completo, vale a regra de sempre.
        assert_eq!(with_backfill(None, false, Some(&fresh), now), None);
        assert_eq!(
            with_backfill(Some(Mode::Revalidate), false, Some(&fresh), now),
            Some(Mode::Revalidate)
        );
        // Falhou há pouco: espera, mesmo incompleto.
        let failed = state(
            Some(time::Duration::days(3)),
            Some(time::Duration::hours(1)),
            &[],
            now,
        );
        assert_eq!(with_backfill(None, true, Some(&failed), now), None);
    }

    #[test]
    fn a_failure_waits_before_trying_again() {
        let now = datetime!(2026-11-26 12:00 UTC);
        let annual = Source::Annual(2025);
        let failed = state(
            Some(time::Duration::days(3)),
            Some(time::Duration::hours(1)),
            &[1],
            now,
        );
        assert_eq!(due(annual, Some(&failed), &set(&[1, 2]), now), None);
        let later = state(
            Some(time::Duration::days(3)),
            Some(time::Duration::hours(7)),
            &[1],
            now,
        );
        assert_eq!(
            due(annual, Some(&later), &set(&[1]), now),
            Some(Mode::Revalidate)
        );
        // Nunca deu certo: lê inteiro quando a espera passa.
        let never = state(None, Some(time::Duration::hours(7)), &[], now);
        assert_eq!(due(annual, Some(&never), &set(&[1]), now), Some(Mode::Full));
    }

    #[test]
    fn issuer_codes_are_kept_for_a_while() {
        let now = datetime!(2026-11-26 12:00 UTC);
        assert!(code_due(None, now));
        let found = |ago: time::Duration| IssuerCode {
            cvm_code: Some(5410),
            total_shares: None,
            fetched_at: Some(now - ago),
        };
        assert!(!code_due(Some(&found(time::Duration::hours(2))), now));
        assert!(code_due(Some(&found(time::Duration::hours(21))), now));
        let missing = |ago: time::Duration| IssuerCode {
            cvm_code: None,
            total_shares: None,
            fetched_at: Some(now - ago),
        };
        assert!(!code_due(Some(&missing(time::Duration::days(2))), now));
        assert!(code_due(Some(&missing(time::Duration::days(8))), now));
        let claimed_only = IssuerCode {
            cvm_code: None,
            total_shares: None,
            fetched_at: None,
        };
        assert!(code_due(Some(&claimed_only), now));
    }

    #[test]
    fn a_big_read_is_split_in_passes() {
        assert_eq!(passes(&set(&[])), vec![HashSet::new()]);
        let many: BTreeSet<i32> = (1..=320).collect();
        let split = passes(&many);
        assert_eq!(split.len(), 3);
        assert_eq!(split.iter().map(HashSet::len).sum::<usize>(), 320);
        assert!(split.iter().all(|p| p.len() <= CODES_PER_PASS));
        let v = |etag: &str| Validators {
            etag: Some(etag.to_owned()),
            last_modified: None,
        };
        assert!(same_file(&v("a"), &v("a")));
        assert!(!same_file(&v("a"), &v("b")));
        assert!(same_file(&Validators::default(), &Validators::default()));
    }

    #[test]
    fn a_file_read_by_an_older_reader_is_read_again_in_full() {
        let now = datetime!(2026-11-26 12:00 UTC);
        let annual = Source::Annual(2015);
        let mut old = state(Some(time::Duration::hours(2)), None, &[1], now);
        old.reader_version = 0;
        assert_eq!(due(annual, Some(&old), &set(&[1]), now), Some(Mode::Full));
        // O ITR não tem versão de leitor: segue a regra de sempre.
        assert_eq!(
            due(Source::Quarterly(2026), Some(&old), &set(&[1]), now),
            None
        );
        // Falhou há pouco: espera.
        let mut failed = state(
            Some(time::Duration::days(3)),
            Some(time::Duration::hours(1)),
            &[1],
            now,
        );
        failed.reader_version = 0;
        assert_eq!(due(annual, Some(&failed), &set(&[1]), now), None);
        let fresh = state(Some(time::Duration::hours(2)), None, &[1], now);
        assert_eq!(due(annual, Some(&fresh), &set(&[1]), now), None);
    }

    #[test]
    fn the_registry_read_by_an_older_reader_is_read_again_in_full() {
        let now = datetime!(2026-12-01 12:00 UTC);
        let mut old = state(Some(time::Duration::hours(1)), None, &[], now);
        // A 0 não tem a constituição; a 1, a categoria e o mercado.
        for version in [0, 1] {
            old.reader_version = version;
            assert_eq!(
                due(Source::Registry, Some(&old), &BTreeSet::new(), now),
                Some(Mode::Full)
            );
        }
        old.reader_version = REGISTRY_READER_VERSION;
        assert_eq!(
            due(Source::Registry, Some(&old), &BTreeSet::new(), now),
            None
        );
    }

    #[test]
    fn the_settled_file_is_read_once_and_again_only_by_a_newer_reader() {
        let now = datetime!(2026-12-22 12:00 UTC);
        let source = Source::DeclaredTagAlong;
        let none = BTreeSet::new();
        assert_eq!(due(source, None, &none, now), Some(Mode::Full));
        let mut read = state(Some(time::Duration::days(90)), None, &[], now);
        read.validators.etag = Some("\"v1\"".to_owned());
        assert_eq!(due(source, Some(&read), &none, now), None);
        // O mesmo estado num arquivo do ano se confere.
        assert_eq!(
            due(Source::GovernanceReport(2026), Some(&read), &none, now),
            Some(Mode::Revalidate)
        );
        // Um leitor novo o relê (aqui, o que leu é de uma versão de antes).
        read.reader_version = source.reader_version() - 1;
        assert_eq!(due(source, Some(&read), &none, now), Some(Mode::Full));
        // O 404 não deixa validador: o arquivo se confere de novo.
        let absent = state(Some(time::Duration::hours(21)), None, &[], now);
        assert_eq!(
            due(source, Some(&absent), &none, now),
            Some(Mode::Revalidate)
        );
        // Falhou sem nunca ter lido: tenta de novo depois da espera.
        let failed = |hours| state(None, Some(time::Duration::hours(hours)), &[], now);
        assert_eq!(due(source, Some(&failed(1)), &none, now), None);
        assert_eq!(due(source, Some(&failed(7)), &none, now), Some(Mode::Full));
    }

    /// O arquivo é o mesmo da DFP, mas lido para todas: companhia nova na carteira
    /// não o relê, e a versão do leitor é outra.
    #[test]
    fn the_operating_results_do_not_depend_on_the_portfolio() {
        let now = datetime!(2026-12-23 12:00 UTC);
        let source = Source::OperatingResults(2025);
        assert_eq!(due(source, None, &set(&[1]), now), Some(Mode::Full));
        let mut read = state(Some(time::Duration::hours(2)), None, &[], now);
        read.reader_version = OPERATING_READER_VERSION;
        assert_eq!(due(source, Some(&read), &set(&[1, 2]), now), None);
        read.checked_at = Some(now - time::Duration::hours(21));
        assert_eq!(
            due(source, Some(&read), &set(&[1, 2]), now),
            Some(Mode::Revalidate)
        );
        read.reader_version = OPERATING_READER_VERSION - 1;
        assert_eq!(due(source, Some(&read), &set(&[]), now), Some(Mode::Full));
        // Falhou há pouco: espera, como os outros.
        let failed = state(None, Some(time::Duration::hours(1)), &[], now);
        assert_eq!(due(source, Some(&failed), &set(&[]), now), None);
        // A mesma DFP, com outro estado.
        assert_eq!(source.key(), "operating:2025");
        assert_eq!(source.path(), Source::Annual(2025).path());
    }

    #[test]
    fn the_files_of_a_round() {
        let all = sources(2026, true, true);
        // Cadastro, 17 DFP (2010 a 2026), 2 ITR, 2 FRE, 2 FCA, o tag along
        // declarado e 2 informes de governança; 11 anos de informe mensal e
        // trimestral de FII (2016 a 2026); e as 17 DFP pelo resultado da operação.
        assert_eq!(all.len(), 1 + 17 + 2 + 2 + 2 + 3 + 22 + 17);
        assert!(all.contains(&Source::DeclaredTagAlong));
        assert!(all.contains(&Source::GovernanceReport(2025)));
        assert!(all.contains(&Source::Annual(2010)));
        assert!(!all.contains(&Source::Annual(2009)));
        assert!(all.contains(&Source::Quarterly(2025)));
        assert!(all.contains(&Source::ReferenceForm(2025)));
        assert!(all.contains(&Source::FundQuarterly(2016)));
        assert!(!all.contains(&Source::FundMonthly(2015)));
        // Os anos mais novos primeiro.
        assert_eq!(all[1], Source::Annual(2026));
        // O resultado da operação depois de tudo, também do mais novo ao mais velho.
        let last: Vec<Source> = (2010..=2026).rev().map(Source::OperatingResults).collect();
        assert_eq!(all[all.len() - 17..], last);
        assert_eq!(
            sources(2026, true, false).len(),
            1 + 17 + 2 + 2 + 2 + 3 + 17
        );
        assert!(sources(2026, false, false).is_empty());
        assert_eq!(sources(2026, false, true).len(), 22);
        assert!(recent_fund_year(2025, 2026));
        assert!(!recent_fund_year(2024, 2026));
        assert_eq!(Source::ReferenceForm(2026).key(), "reference_form:2026");
        assert_eq!(
            Source::RegistrationForm(2026).path(),
            "/dados/CIA_ABERTA/DOC/FCA/DADOS/fca_cia_aberta_2026.zip"
        );
        assert_eq!(Source::DeclaredTagAlong.key(), "declared_tag_along:2022");
        assert_eq!(
            Source::DeclaredTagAlong.path(),
            "/dados/CIA_ABERTA/DOC/FRE/DADOS/fre_cia_aberta_2022.zip"
        );
        assert_eq!(
            Source::GovernanceReport(2026).key(),
            "governance_report:2026"
        );
        assert_eq!(
            Source::GovernanceReport(2026).path(),
            "/dados/CIA_ABERTA/DOC/CGVN/DADOS/cgvn_cia_aberta_2026.zip"
        );
        assert_eq!(Source::Annual(2025).key(), "annual:2025");
        assert_eq!(Source::FundQuarterly(2026).key(), "fund_quarterly:2026");
        assert_eq!(
            Source::Annual(2025).path(),
            "/dados/CIA_ABERTA/DOC/DFP/DADOS/dfp_cia_aberta_2025.zip"
        );
        assert_eq!(
            Source::FundQuarterly(2026).path(),
            "/dados/FII/DOC/INF_TRIMESTRAL/DADOS/inf_trimestral_fii_2026.zip"
        );
        assert_eq!(
            Source::Registry.path(),
            "/dados/CIA_ABERTA/CAD/DADOS/cad_cia_aberta.csv"
        );
    }
}
