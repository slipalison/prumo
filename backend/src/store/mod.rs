//! Acesso ao Postgres. Toda consulta filtra pelo dono: um id de outra pessoa
//! se comporta como id inexistente.
//!
//! Cada área nova mora num submódulo (`store/<area>.rs`, com o próprio
//! `impl Store`): o submódulo enxerga o `pool` e este arquivo não cresce.

pub mod agenda;
mod alerts;
mod allocation;
mod analysis;
pub mod answers;
pub mod assistant_changes;
pub mod assistants;
pub mod auto_answers;
pub mod b3_history;
pub mod b3_history_yahoo;
mod b3_import;
mod cash;
mod compare;
mod contribution_days;
pub mod etf_data;
pub mod fund_issuer;
pub mod fund_properties;
pub mod fundamentals;
pub mod fundamentals_history;
mod goal_history;
pub mod health;
pub mod history_archive;
pub mod icons;
pub mod market;
pub mod market_income;
pub mod market_returns;
pub mod market_snapshot;
mod news;
pub mod portfolios;
pub mod profiles;
pub mod results;
pub mod seal;
pub mod sectors;
mod stability;
pub mod study_list;
pub mod tag_along;
pub mod tax;
pub mod tax_abroad;
pub mod taxpayers;
pub mod us_fundamentals;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use rust_decimal::Decimal;
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::{FromRow, PgConnection, Postgres, Transaction as DbTransaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::domain::allocation::{round_cents, Targets};
use crate::domain::asset_class::{AssetClass, Checklist, Market, UnitKind};
use crate::domain::assistant_changes::{ceiling_value, decimal_text, targets_code, targets_value};
use crate::domain::auto_answers::{rule_for_prompt, AutoRule};
use crate::domain::ceiling::{CeilingChoice, CeilingMethod};
use crate::domain::defaults;
use crate::domain::ledger::{check_for_unit, Kind, LedgerError};
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::questionnaire::Choice;
use crate::domain::tax_book::TaxInstrument;
use crate::live::{DayVolume, Tick};
use crate::quotes::Quote;

mod job_lease;
mod market_rates;
mod performance;
mod price_check;
mod retro;
mod treasury;
mod us_treasury;

pub use alerts::{AchievedObjective, AlertSettings, AlertsWanted, TypePatch};
pub use analysis::{rules_portfolio, ReferenceSettings, RulePatch, SettingsChange};
pub use b3_import::{Applied, CreatedAsset, InstitutionLink};
pub use job_lease::{JobLock, LEASE, RENEW_EVERY};

use assistant_changes::{record_change, BookUndo, CeilingUndo, NewChange};
pub use performance::{Snapshot, SnapshotPoint};
pub use retro::{DirtySeries, HeldSymbol};
pub use us_treasury::{AssetCoupon, CouponOutcome, DownloadMark, Purchase, UsTreasuryHolding};

pub use cash::{CashReport, RECENT_SHOWN};
pub(crate) use ledger::TRANSFER_ONLY;

mod benchmark_objectives;
mod income;
mod income_auto;
mod income_history;
mod objectives;
mod projection;
mod strategy;
mod strategy_settings;

pub use benchmark_objectives::{
    BenchmarkAchievement, BenchmarkFields, BenchmarkObjective, BenchmarkRule, BenchmarkWindow,
    BENCHMARK_INDEXES,
};
pub use income::{CachedDividends, IncomeEvent, IncomeFields, IncomeFilter, NewIncomeEvent};
pub use income_auto::{AutoOutcome, B3IncomeSource, IncomeAutoState};
pub use news::StoredNews;
pub use objectives::{
    ContributionFlows, NewObjective, Objective, ObjectiveChanges, ObjectiveOwner, ObjectivePremises,
};
pub use strategy::{ContributionStrategy, StoredStrategy, StrategyKind};
pub use strategy_settings::SettingsPatch;

/// Padrão do teto do pool por réplica (ver `Config::database_max_connections`).
pub const DEFAULT_MAX_CONNECTIONS: u32 = 4;
/// Quantos aportes o histórico mostra (os mais novos, ou os primeiros na
/// ordem pedida).
pub const CONTRIBUTIONS_SHOWN: i64 = 200;
/// Quanto uma requisição espera por uma conexão antes de desistir.
const SCREEN_ACQUIRE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
/// Quanto uma tarefa em segundo plano espera pela conexão dela.
const BACKGROUND_ACQUIRE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// As migrações do binário. `ignore_missing`: migração que o banco já tem e
/// este binário não conhece (a versão seguinte já subiu e migrou) não derruba
/// o arranque. É o que deixa a versão anterior voltar a subir no meio de um
/// canário — réplica reiniciada, ou o rollback —, e ela funciona porque toda
/// migração segue expandir → contrair (`docs/carteiras-migracao.md`): o banco
/// de uma versão serve à anterior.
static MIGRATOR: sqlx::migrate::Migrator = {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.ignore_missing = true;
    migrator
};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("registro duplicado")]
    Duplicate,
    #[error("registro inexistente")]
    NotFound,
    #[error("dado invalido: {0}")]
    Invalid(String),
    /// O livro de lançamentos não fecha (venda além da posição, por exemplo).
    #[error("livro: {0}")]
    Ledger(LedgerError),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub id: Uuid,
    pub asset_class: AssetClass,
    pub symbol: Option<String>,
    pub display_name: String,
    pub quantity: Decimal,
    pub manual_price: Option<Decimal>,
    pub score_override: Option<u8>,
    /// Negociado na B3 (ETF, BDR) mesmo numa classe de fora dela. Sempre
    /// verdadeiro em Ações Nacionais e FIIs.
    pub listed_on_b3: bool,
    /// Título do Tesouro Direto: o símbolo é a chave do título e o preço vem da
    /// tabela diária do Tesouro. Só em Renda Fixa.
    pub treasury: bool,
    /// O teto de preço que a pessoa escolheu: nenhum, um método de referência
    /// ou um valor próprio (`domain::ceiling`).
    pub ceiling: CeilingChoice,
    /// O que o ativo é para o IR (`docs/ir.md`, ligação com o livro).
    pub tax_instrument: TaxInstrument,
    /// A pessoa escolheu o instrumento; sem escolha, ele segue o padrão.
    pub tax_instrument_custom: bool,
    /// O questionário que a pessoa escolheu ("Trocar tipo"); `None`: o padrão
    /// do Prumo (`domain::questionnaire::checklist_for`).
    pub checklist_choice: Option<Choice>,
}

impl Asset {
    pub fn market(&self) -> Market {
        self.asset_class.market_of(self.listed_on_b3, self.treasury)
    }

    /// O instrumento fiscal que o Prumo escolheria para o ativo.
    pub fn tax_instrument_default(&self) -> TaxInstrument {
        TaxInstrument::default_for(
            self.asset_class,
            self.listed_on_b3,
            self.symbol.as_deref(),
            &self.display_name,
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewAsset {
    pub asset_class: AssetClass,
    pub symbol: Option<String>,
    pub display_name: String,
    pub quantity: Decimal,
    pub manual_price: Option<Decimal>,
    pub score_override: Option<u8>,
    pub listed_on_b3: bool,
    pub treasury: bool,
    pub ceiling: CeilingChoice,
}

/// Campos ausentes ficam como estão; `Some(None)` limpa.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AssetPatch {
    pub listed_on_b3: Option<bool>,
    pub quantity: Option<Decimal>,
    pub display_name: Option<String>,
    pub manual_price: Option<Option<Decimal>>,
    pub score_override: Option<Option<u8>>,
    /// A escolha nova do teto (`CeilingChoice::None` tira o teto).
    pub ceiling: Option<CeilingChoice>,
    /// `Some(None)` volta ao padrão.
    pub tax_instrument: Option<Option<TaxInstrument>>,
    /// O questionário escolhido; `Some(None)` volta ao padrão do Prumo.
    pub checklist_choice: Option<Option<Choice>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub id: Uuid,
    pub checklist: Checklist,
    pub position: i32,
    pub prompt: String,
    /// A regra que responde a pergunta sozinha (`docs/respostas-automaticas.md`);
    /// `None`: só a pessoa responde.
    pub auto_rule: Option<AutoRule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    pub asset_id: Uuid,
    pub question_id: Uuid,
    pub answer: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredQuote {
    pub symbol: String,
    pub price: Decimal,
    pub currency: String,
    pub name: Option<String>,
    pub fetched_at: OffsetDateTime,
    /// Hora do negócio que formou o preço, quando o provedor diz.
    pub traded_at: Option<OffsetDateTime>,
}

impl StoredQuote {
    /// De quando é o preço: a hora do negócio ou, sem ela, a da busca.
    pub fn as_of(&self) -> OffsetDateTime {
        self.traded_at.unwrap_or(self.fetched_at)
    }
}

/// O que acompanha um aporte registrado, na mesma transação: a estratégia
/// escolhida (a tela) e a ação no histórico (o assistente).
#[derive(Debug, Clone, Copy, Default)]
pub struct ContributionAlong<'a> {
    pub strategy: Option<&'a ContributionStrategy>,
    pub change: Option<&'a NewChange<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewContributionItem {
    pub asset_id: Uuid,
    pub quantity: Decimal,
    pub unit_price: Decimal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContributionItem {
    pub asset_id: Option<Uuid>,
    pub symbol: Option<String>,
    pub display_name: String,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub value: Decimal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Contribution {
    pub id: Uuid,
    /// A carteira do aporte ("Todas" lista os de todas).
    pub portfolio_id: PortfolioId,
    pub created_at: OffsetDateTime,
    pub amount: Decimal,
    /// Quanto do aporte veio do caixa (o resto é dinheiro de fora).
    pub cash_used: Decimal,
    pub items: Vec<ContributionItem>,
    /// A estratégia escolhida no registro, com o antes e o depois; `None` nos
    /// aportes sem estratégia (os de antes da versão das estratégias).
    pub strategy: Option<ContributionStrategy>,
}

#[derive(FromRow)]
struct AssetRow {
    id: Uuid,
    portfolio_id: Uuid,
    asset_class: String,
    symbol: Option<String>,
    display_name: String,
    quantity: Decimal,
    manual_price: Option<Decimal>,
    score_override: Option<i16>,
    listed_on_b3: bool,
    treasury: bool,
    max_price: Option<Decimal>,
    ceiling_method: Option<String>,
    tax_instrument: String,
    tax_instrument_custom: bool,
    checklist_choice: Option<String>,
}

#[derive(FromRow)]
struct QuestionRow {
    id: Uuid,
    checklist: String,
    position: i32,
    prompt: String,
    auto_rule: Option<String>,
}

/// A pergunta antes da ação do assistente: as linhas que o desfazer devolve e
/// o antes que a tela mostra (`None`: não existia).
struct QuestionBefore {
    rows: assistant_changes::rows::RowsBefore,
    shown: Option<serde_json::Value>,
}

/// A pergunta como o histórico do assistente a mostra (docs/mcp.md, "Filtros
/// e perguntas"): o checklist, o texto e a regra; ao apagar a respondida,
/// quantas respostas saíram com ela (`answers`).
fn question_shown(question: &Question, answers: i64) -> serde_json::Value {
    let mut shown = serde_json::json!({
        "checklist": question.checklist.as_str(),
        "prompt": question.prompt,
        "auto_rule": question.auto_rule.map(AutoRule::code),
    });
    if answers > 0 {
        shown["answers"] = serde_json::json!(answers);
    }
    shown
}

#[derive(FromRow)]
struct QuoteRow {
    symbol: String,
    price: Decimal,
    currency: String,
    name: Option<String>,
    fetched_at: OffsetDateTime,
    traded_at: Option<OffsetDateTime>,
}

#[derive(FromRow)]
struct ContributionRow {
    id: Uuid,
    portfolio_id: Uuid,
    created_at: OffsetDateTime,
    amount: Decimal,
    cash_used: Decimal,
    strategy_kind: Option<String>,
    strategy_params: Option<sqlx::types::Json<serde_json::Value>>,
    objective_id: Option<Uuid>,
    goal_distance_before: Option<Decimal>,
    goal_distance_after: Option<Decimal>,
    objective_before: Option<Decimal>,
    objective_after: Option<Decimal>,
}

#[derive(FromRow)]
struct ContributionItemRow {
    contribution_id: Uuid,
    asset_id: Option<Uuid>,
    symbol: Option<String>,
    display_name: String,
    quantity: Decimal,
    unit_price: Decimal,
    value: Decimal,
}

/// As colunas de `assets`, como macro para entrar em `concat!`: o sqlx 0.9 só
/// aceita SQL estático (`&'static str`), e a lista é a única parte repetida.
macro_rules! asset_columns {
    () => {
        "id, portfolio_id, asset_class, symbol, display_name, quantity, manual_price, score_override, listed_on_b3, treasury, max_price, ceiling_method, tax_instrument, tax_instrument_custom, checklist_choice"
    };
}

pub mod etf;
pub mod ledger;

pub use ledger::{
    NewTransaction, NewTransfer, OpeningCost, Source, Transaction, TransactionFields,
    TransactionFilter, Transfer,
};

/// Os checklists que este binário conhece, para o SQL de quem escreve: a
/// pergunta de um checklist desconhecido (de uma versão mais nova) não é
/// editada nem apagada por esta versão, que nem a mostra.
fn known_checklists() -> Vec<&'static str> {
    Checklist::ALL.iter().map(|c| c.as_str()).collect()
}

fn decode_error(what: &str) -> sqlx::Error {
    sqlx::Error::Decode(format!("valor desconhecido no banco: {what}").into())
}

/// O que pôr papel numa lista da pessoa (os seguidos da B3, a lista de estudo
/// dos EUA) fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListAdd {
    /// Entrou.
    Added,
    /// Já estava: não conta no limite (na lista de estudo, a pessoa regrava a
    /// classe).
    Kept,
    /// A lista já está no limite.
    Full,
}

/// Trava a pessoa até o fim da transação: quem confere um limite dela e grava
/// em seguida não corre com outro pedido. `NotFound`: a pessoa não existe.
pub(crate) async fn lock_user(conn: &mut PgConnection, user: Uuid) -> Result<(), StoreError> {
    let person: Option<(i32,)> = sqlx::query_as("select 1 from users where id = $1 for update")
        .bind(user)
        .fetch_optional(conn)
        .await?;
    person.map(|_| ()).ok_or(StoreError::NotFound)
}

/// A escolha do teto pelas duas colunas (`ceiling_method`, `max_price`); o
/// banco garante que as duas não coexistem.
fn ceiling_choice(
    method: Option<&str>,
    max_price: Option<Decimal>,
) -> Result<CeilingChoice, sqlx::Error> {
    match (method, max_price) {
        (None, None) => Ok(CeilingChoice::None),
        (None, Some(value)) => Ok(CeilingChoice::Manual(value.normalize())),
        (Some(method), None) => CeilingMethod::parse(method)
            .map(CeilingChoice::Method)
            .ok_or_else(|| decode_error(method)),
        (Some(method), Some(_)) => Err(decode_error(method)),
    }
}

/// As duas colunas de uma escolha de teto: o método e o valor próprio.
fn ceiling_columns(choice: CeilingChoice) -> (Option<&'static str>, Option<Decimal>) {
    match choice {
        CeilingChoice::None => (None, None),
        CeilingChoice::Method(method) => (Some(method.as_str()), None),
        CeilingChoice::Manual(value) => (None, Some(value)),
    }
}

/// Edita o ativo já travado (`current`, como estava) pelo pedido: a
/// quantidade vira ajuste no livro, o instrumento fiscal segue o padrão sem
/// escolha da pessoa. Devolve o ativo como ficou.
async fn update_locked(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    portfolio: PortfolioId,
    current: &Asset,
    patch: &AssetPatch,
) -> Result<Asset, StoreError> {
    let id = current.id;
    if let Some(quantity) = patch.quantity {
        if ledger::adjust_to(tx, user, portfolio, current, quantity).await? {
            ledger::rebuild(tx, id).await?;
        }
    }
    // Sem escolha da pessoa, o instrumento fiscal segue o padrão, que
    // depende da marca da B3 e do nome.
    let default = Asset {
        listed_on_b3: patch.listed_on_b3.unwrap_or(current.listed_on_b3),
        display_name: patch
            .display_name
            .clone()
            .unwrap_or_else(|| current.display_name.clone()),
        ..current.clone()
    }
    .tax_instrument_default();
    let (tax_instrument, tax_instrument_custom) = match patch.tax_instrument {
        Some(Some(chosen)) => (chosen, chosen != default),
        Some(None) => (default, false),
        None if current.tax_instrument_custom => (current.tax_instrument, true),
        None => (default, false),
    };
    let (ceiling_method, ceiling_value) = ceiling_columns(patch.ceiling.unwrap_or_default());
    let row: AssetRow = sqlx::query_as(concat!(
        "update assets set
            display_name = coalesce($3, display_name),
            manual_price = case when $4 then $5 else manual_price end,
            score_override = case when $6 then $7 else score_override end,
            listed_on_b3 = coalesce($8, listed_on_b3),
            max_price = case when $9 then $10 else max_price end,
            ceiling_method = case when $9 then $13 else ceiling_method end,
            tax_instrument = $11,
            tax_instrument_custom = $12,
            checklist_choice = case when $14 then $15 else checklist_choice end,
            updated_at = now()
         where portfolio_id = $1 and id = $2
         returning ",
        asset_columns!(),
        ""
    ))
    .bind(portfolio.as_uuid())
    .bind(id)
    .bind(&patch.display_name)
    .bind(patch.manual_price.is_some())
    .bind(patch.manual_price.flatten())
    .bind(patch.score_override.is_some())
    .bind(patch.score_override.flatten().map(i16::from))
    .bind(patch.listed_on_b3)
    .bind(patch.ceiling.is_some())
    .bind(ceiling_value)
    .bind(tax_instrument.as_str())
    .bind(tax_instrument_custom)
    .bind(ceiling_method)
    .bind(patch.checklist_choice.is_some())
    .bind(
        patch
            .checklist_choice
            .flatten()
            .map(|choice| choice.code(current.asset_class)),
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(Asset::try_from(row)?)
}

/// Apaga o ativo da carteira na transação; as respostas do questionário dele
/// voltam para as de estudo do símbolo. `false`: não existia.
/// As metas por classe da carteira, na conexão de quem chama.
async fn goals_in(conn: &mut PgConnection, portfolio: PortfolioId) -> Result<Targets, StoreError> {
    let rows: Vec<(String, i32)> =
        sqlx::query_as("select asset_class, target_bp from goals where portfolio_id = $1")
            .bind(portfolio.as_uuid())
            .fetch_all(conn)
            .await?;
    let mut targets = Targets::default();
    for (class, bp) in rows {
        let class = AssetClass::parse(&class).ok_or_else(|| decode_error(&class))?;
        targets.set(class, u32::try_from(bp).unwrap_or(0));
    }
    Ok(targets)
}

/// Grava as metas por classe e a versão do histórico delas, na transação de
/// quem chama (a tela, o assistente e o desfazer dele).
pub(crate) async fn write_goals(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    portfolio: PortfolioId,
    targets: Targets,
    today: Date,
) -> Result<(), StoreError> {
    for class in AssetClass::ALL {
        sqlx::query(
            "insert into goals (user_id, portfolio_id, asset_class, target_bp) values ($1, $2, $3, $4)
             on conflict (portfolio_id, asset_class) do update set target_bp = excluded.target_bp",
        )
        .bind(user)
        .bind(portfolio.as_uuid())
        .bind(class.as_str())
        .bind(i32::try_from(targets.get(class)).unwrap_or(0))
        .execute(&mut **tx)
        .await?;
    }
    goal_history::record_goal_version(tx, user, portfolio, targets, today).await?;
    Ok(())
}

async fn delete_asset_in(
    tx: &mut DbTransaction<'_, Postgres>,
    portfolio: PortfolioId,
    id: Uuid,
    at: OffsetDateTime,
) -> Result<bool, StoreError> {
    answers::return_to_study(tx, portfolio.as_uuid(), id, at).await?;
    let done = sqlx::query("delete from assets where portfolio_id = $1 and id = $2")
        .bind(portfolio.as_uuid())
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(done.rows_affected() == 1)
}

impl TryFrom<AssetRow> for Asset {
    type Error = sqlx::Error;

    fn try_from(row: AssetRow) -> Result<Self, Self::Error> {
        Ok(Asset {
            id: row.id,
            asset_class: AssetClass::parse(&row.asset_class)
                .ok_or_else(|| decode_error(&row.asset_class))?,
            symbol: row.symbol,
            display_name: row.display_name,
            quantity: row.quantity.normalize(),
            manual_price: row.manual_price.map(|p| p.normalize()),
            score_override: row.score_override.and_then(|s| u8::try_from(s).ok()),
            listed_on_b3: row.listed_on_b3,
            treasury: row.treasury,
            ceiling: ceiling_choice(row.ceiling_method.as_deref(), row.max_price)?,
            tax_instrument: TaxInstrument::parse(&row.tax_instrument)
                .ok_or_else(|| decode_error(&row.tax_instrument))?,
            tax_instrument_custom: row.tax_instrument_custom,
            // Escolha que este binário não conhece (de uma versão mais nova):
            // o padrão do Prumo.
            checklist_choice: row.checklist_choice.as_deref().and_then(|code| {
                let choice = Choice::parse(code);
                if choice.is_none() {
                    tracing::warn!(asset = %row.id, choice = %code, "escolha de questionario desconhecida ignorada");
                }
                choice
            }),
        })
    }
}

impl TryFrom<QuestionRow> for Question {
    type Error = sqlx::Error;

    fn try_from(row: QuestionRow) -> Result<Self, Self::Error> {
        Ok(Question {
            id: row.id,
            checklist: Checklist::parse(&row.checklist)
                .ok_or_else(|| decode_error(&row.checklist))?,
            position: row.position,
            prompt: row.prompt,
            // Regra que este binário não conhece (gravada por uma versão mais
            // nova): para ele, a pergunta só tem a resposta da pessoa.
            auto_rule: row.auto_rule.as_deref().and_then(AutoRule::parse),
        })
    }
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}

/// O que um ativo vale em reais: ativos por valor guardam o próprio valor em
/// `quantity`; os outros, quantidade × preço.
pub fn unit_value(unit: UnitKind, quantity: Decimal, unit_price: Decimal) -> Decimal {
    match unit {
        UnitKind::Value => quantity,
        UnitKind::Whole | UnitKind::Fractional | UnitKind::Hundredth => quantity * unit_price,
    }
}

#[derive(Clone)]
pub struct Store {
    pool: PgPool,
    /// Esta réplica para a vez das tarefas em segundo plano
    /// (`job_lease`): um por `Store` criado, compartilhado pelos clones.
    replica: Uuid,
    /// As vezes que esta réplica segura agora.
    leases: Arc<std::sync::Mutex<HashSet<i64>>>,
}

impl Store {
    pub async fn connect(database_url: &str) -> Result<Self, sqlx::Error> {
        Self::connect_with(database_url, DEFAULT_MAX_CONNECTIONS).await
    }

    /// Pool com teto de `max_connections`. Conexão parada por um minuto é
    /// devolvida ao Postgres: o papel do app tem limite de conexões, e num
    /// deploy as réplicas velhas e novas dividem esse limite.
    pub async fn connect_with(
        database_url: &str,
        max_connections: u32,
    ) -> Result<Self, sqlx::Error> {
        Self::open(database_url, max_connections, SCREEN_ACQUIRE_TIMEOUT).await
    }

    /// O pool das tarefas em segundo plano (`Config::pool_split`): separado
    /// do das telas, para nenhuma rodada tirar conexão de uma requisição. A
    /// tarefa espera a vez dela mais que uma tela esperaria.
    pub async fn connect_background(
        database_url: &str,
        max_connections: u32,
    ) -> Result<Self, sqlx::Error> {
        Self::open(database_url, max_connections, BACKGROUND_ACQUIRE_TIMEOUT).await
    }

    async fn open(
        database_url: &str,
        max_connections: u32,
        acquire_timeout: std::time::Duration,
    ) -> Result<Self, sqlx::Error> {
        let pool = PgPoolOptions::new()
            .max_connections(max_connections)
            .min_connections(0)
            .idle_timeout(std::time::Duration::from_secs(60))
            .acquire_timeout(acquire_timeout)
            .connect(database_url)
            .await?;
        Ok(Self::from_pool(pool))
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self {
            pool,
            replica: Uuid::new_v4(),
            leases: Arc::default(),
        }
    }

    /// Quantas conexões do pool estão emprestadas agora (abertas e não
    /// ociosas): a medida de quanto uma rodada segura.
    pub fn connections_in_use(&self) -> u32 {
        let idle = u32::try_from(self.pool.num_idle()).unwrap_or(u32::MAX);
        self.pool.size().saturating_sub(idle)
    }

    /// Aplica as migrations. Duas réplicas subindo juntas não brigam: o sqlx
    /// segura um advisory lock enquanto migra.
    pub async fn migrate(&self) -> Result<(), sqlx::migrate::MigrateError> {
        MIGRATOR.run(&self.pool).await
    }

    pub async fn ping(&self) -> Result<(), sqlx::Error> {
        sqlx::query("select 1")
            .execute(&self.pool)
            .await
            .map(|_| ())
    }

    /// O id da pessoa, criando a carteira (com as perguntas padrão) no primeiro acesso.
    pub async fn ensure_user(&self, email: &str) -> Result<Uuid, StoreError> {
        let mut tx = self.pool.begin().await?;
        let inserted: Option<(Uuid,)> = sqlx::query_as(
            "insert into users (id, email, seeded_checklists) values ($1, $2, $3)
             on conflict (email) do nothing returning id",
        )
        .bind(Uuid::new_v4())
        .bind(email)
        .bind(SEEDED_TAGS)
        .fetch_optional(&mut *tx)
        .await?;
        let id = match inserted {
            Some((id,)) => {
                for checklist in Checklist::ALL {
                    seed_questions(&mut tx, id, checklist).await?;
                }
                id
            }
            None => {
                let (id,): (Uuid,) = sqlx::query_as("select id from users where email = $1")
                    .bind(email)
                    .fetch_one(&mut *tx)
                    .await?;
                seed_etf_checklists(&mut tx, id).await?;
                id
            }
        };
        portfolios::ensure_first_portfolio(&mut tx, id).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// As metas da carteira ("Todas" não tem meta: cada carteira tem as suas).
    pub async fn goals(&self, portfolio: PortfolioId) -> Result<Targets, StoreError> {
        let mut conn = self.pool.acquire().await?;
        goals_in(&mut conn, portfolio).await
    }

    /// Grava as metas de agora da carteira e, se mudaram, a versão que vale
    /// desde `today` (o histórico que a distância da meta no tempo compara com
    /// cada mês). Com `change` (o assistente), a troca que mudou alguma meta
    /// entra no histórico na mesma transação, com as de antes lidas com a
    /// carteira travada. Devolve as metas de antes.
    pub async fn set_goals(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        targets: Targets,
        today: Date,
        change: Option<&NewChange<'_>>,
    ) -> Result<Targets, StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("select 1 from portfolios where user_id = $1 and id = $2 for no key update")
            .bind(user)
            .bind(portfolio.as_uuid())
            .execute(&mut *tx)
            .await?;
        let before = goals_in(&mut tx, portfolio).await?;
        write_goals(&mut tx, user, portfolio, targets, today).await?;
        if let Some(change) = change.filter(|_| before != targets) {
            let change = NewChange {
                portfolio: Some(portfolio),
                before: Some(targets_value(before)),
                after: Some(targets_value(targets)),
                state: Some(serde_json::json!({
                    "targets_before": targets_code(before),
                    "targets_after": targets_code(targets),
                })),
                ..change.clone()
            };
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(before)
    }

    /// Os ativos do alcance (em "Todas", os de cada carteira, sem juntar).
    pub async fn assets(&self, scope: &Scope) -> Result<Vec<Asset>, StoreError> {
        let rows: Vec<AssetRow> = sqlx::query_as(concat!(
            "select ",
            asset_columns!(),
            " from assets where portfolio_id = any($1) order by created_at, id"
        ))
        .bind(scope.ids())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(Asset::try_from)
            .collect::<Result<_, _>>()?)
    }

    /// Os ativos do alcance, cada um com a carteira dele: pela ordem das
    /// carteiras e, dentro de cada uma, pela ordem de cadastro.
    pub async fn portfolio_assets(
        &self,
        scope: &Scope,
    ) -> Result<Vec<(PortfolioId, Asset)>, StoreError> {
        let rows: Vec<AssetRow> = sqlx::query_as(concat!(
            "select ",
            asset_columns!(),
            " from assets where portfolio_id = any($1)
              order by array_position($1, portfolio_id), created_at, id"
        ))
        .bind(scope.ids())
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let portfolio = PortfolioId(row.portfolio_id);
                Ok((portfolio, Asset::try_from(row)?))
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(StoreError::from)
    }

    /// O ativo, se for do alcance (de outra carteira = não existe).
    pub async fn asset(&self, scope: &Scope, id: Uuid) -> Result<Option<Asset>, StoreError> {
        let row: Option<AssetRow> = sqlx::query_as(concat!(
            "select ",
            asset_columns!(),
            " from assets where portfolio_id = any($1) and id = $2"
        ))
        .bind(scope.ids())
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Asset::try_from).transpose()?)
    }

    /// Cadastra o ativo na carteira; com quantidade, ela entra no livro como
    /// saldo inicial de custo desconhecido (ver
    /// [`Store::insert_asset_with_opening`]).
    pub async fn insert_asset(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        new: &NewAsset,
    ) -> Result<Asset, StoreError> {
        self.insert_asset_with_opening(user, portfolio, new, OpeningCost::Unknown, None)
            .await
    }

    /// Edita o ativo da carteira. Quantidade diferente da atual vira um ajuste
    /// no livro, datado hoje, na mesma transação.
    pub async fn update_asset(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        id: Uuid,
        patch: &AssetPatch,
    ) -> Result<Option<Asset>, StoreError> {
        let mut tx = self.pool.begin().await?;
        let Some(current) = ledger::lock_asset(&mut tx, portfolio, id).await? else {
            return Ok(None);
        };
        let asset = update_locked(&mut tx, user, portfolio, &current, patch).await?;
        tx.commit().await?;
        Ok(Some(asset))
    }

    /// Troca o teto do ativo, lido e trocado com o ativo travado; com a mesma
    /// escolha, nada se grava. Com mudança, a ação do assistente (`change`)
    /// entra no histórico na mesma transação, com o antes lido sob a trava.
    /// Devolve o teto de antes (lido sob a trava) e o ativo como ficou;
    /// `None`: o ativo não existe.
    pub async fn set_asset_ceiling(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        id: Uuid,
        choice: CeilingChoice,
        change: &NewChange<'_>,
    ) -> Result<Option<(CeilingChoice, Asset)>, StoreError> {
        let mut tx = self.pool.begin().await?;
        let Some(current) = ledger::lock_asset(&mut tx, portfolio, id).await? else {
            return Ok(None);
        };
        if current.ceiling == choice {
            return Ok(Some((current.ceiling, current)));
        }
        let patch = AssetPatch {
            ceiling: Some(choice),
            ..AssetPatch::default()
        };
        let asset = update_locked(&mut tx, user, portfolio, &current, &patch).await?;
        let change = NewChange {
            asset_class: Some(asset.asset_class),
            portfolio: Some(portfolio),
            asset_id: Some(asset.id),
            before: Some(ceiling_value(current.ceiling)),
            after: Some(ceiling_value(asset.ceiling)),
            ceiling: Some(CeilingUndo {
                before: current.ceiling,
                after: asset.ceiling,
            }),
            ..change.clone()
        };
        record_change(&mut tx, &change).await?;
        tx.commit().await?;
        Ok(Some((current.ceiling, asset)))
    }

    /// Apaga o ativo da carteira; as respostas do questionário dele voltam
    /// para as de estudo do símbolo (`answers::return_to_study`).
    pub async fn delete_asset(&self, portfolio: PortfolioId, id: Uuid) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        let done = delete_asset_in(&mut tx, portfolio, id, OffsetDateTime::now_utc()).await?;
        tx.commit().await?;
        Ok(done)
    }

    /// As respostas dos checklists dos ativos do alcance.
    pub async fn answers(&self, scope: &Scope) -> Result<Vec<Answer>, StoreError> {
        let rows: Vec<(Uuid, Uuid, bool)> = sqlx::query_as(
            "select a.asset_id, a.question_id, a.answer
               from asset_answers a join assets s on s.id = a.asset_id
              where s.portfolio_id = any($1)",
        )
        .bind(scope.ids())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(asset_id, question_id, answer)| Answer {
                asset_id,
                question_id,
                answer,
            })
            .collect())
    }

    /// Grava (`Some`) ou apaga (`None`) respostas, na tela, num lote do
    /// histórico. A pergunta tem de ser da pessoa e de um dos checklists do
    /// questionário do ativo (`checklists`, de
    /// `domain::questionnaire::checklist_for`).
    pub async fn set_answers(
        &self,
        user: Uuid,
        asset: &Asset,
        checklists: &[Checklist],
        answers: &[(Uuid, Option<bool>)],
    ) -> Result<(), StoreError> {
        if checklists.is_empty() {
            return if answers.is_empty() {
                Ok(())
            } else {
                Err(StoreError::Invalid("essa classe nao tem checklist".into()))
            };
        }
        let requested: Vec<answers::Requested> = answers
            .iter()
            .map(|(question_id, answer)| answers::Requested {
                question_id: *question_id,
                answer: *answer,
                note: None,
            })
            .collect();
        self.write_portfolio_answers(
            user,
            asset,
            checklists,
            &requested,
            &answers::EventMeta::app(OffsetDateTime::now_utc()),
            Uuid::new_v4(),
        )
        .await?;
        Ok(())
    }

    pub async fn questions(&self, user: Uuid) -> Result<Vec<Question>, StoreError> {
        let rows: Vec<QuestionRow> = sqlx::query_as(
            "select id, checklist, position, prompt, auto_rule from checklist_questions
              where user_id = $1 order by checklist, position, created_at",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        let mut questions = Vec::with_capacity(rows.len());
        for row in rows {
            // Checklist que este binário não conhece (gravado por uma versão
            // mais nova, durante o canário): fica no banco, intocado, e some
            // só desta leitura.
            if Checklist::parse(&row.checklist).is_none() {
                tracing::warn!(question = %row.id, checklist = %row.checklist,
                    "pergunta de checklist desconhecido ignorada");
                continue;
            }
            questions.push(Question::try_from(row)?);
        }
        Ok(questions)
    }

    /// Cria a pergunta no fim do checklist. Com `change` (o assistente), a
    /// criação entra no histórico na mesma transação, pelo motor de linhas.
    pub async fn add_question(
        &self,
        user: Uuid,
        checklist: Checklist,
        prompt: &str,
        change: Option<&NewChange<'_>>,
    ) -> Result<Question, StoreError> {
        let id = Uuid::new_v4();
        let mut tx = self.pool.begin().await?;
        let before = Self::question_before(&mut tx, user, id, change, false).await?;
        // A pergunta nova com o texto de uma conhecida já nasce com a regra.
        let rule = rule_for_prompt(checklist, prompt);
        let row: QuestionRow = sqlx::query_as(
            "insert into checklist_questions (id, user_id, checklist, position, prompt, auto_rule,
                                              auto_rule_reviewed)
             values ($1, $2, $3,
                     (select coalesce(max(position), 0) + 1 from checklist_questions where user_id = $2 and checklist = $3),
                     $4, $5, true)
             returning id, checklist, position, prompt, auto_rule",
        )
        .bind(id)
        .bind(user)
        .bind(checklist.as_str())
        .bind(prompt)
        .bind(rule.map(AutoRule::code))
        .fetch_one(&mut *tx)
        .await?;
        let question = Question::try_from(row)?;
        Self::record_question(&mut tx, change, before.as_ref(), Some(&question)).await?;
        tx.commit().await?;
        Ok(question)
    }

    /// Troca o texto (`Some`) e/ou a regra (`Some(None)` tira). Editar o texto
    /// não mexe na regra: ela fica até a pessoa trocar. A regra tem de ser do
    /// checklist da pergunta.
    pub async fn update_question(
        &self,
        user: Uuid,
        id: Uuid,
        prompt: Option<&str>,
        rule: Option<Option<AutoRule>>,
    ) -> Result<Option<Question>, StoreError> {
        let updated = self
            .update_question_with(user, id, prompt, rule, None)
            .await?;
        Ok(updated.map(|(question, _)| question))
    }

    /// [`Store::update_question`] com o histórico do assistente (`change`) na
    /// mesma transação, pelo motor de linhas. O `bool`: o texto ou a regra
    /// mudou (só então a ação entra no histórico).
    pub async fn update_question_with(
        &self,
        user: Uuid,
        id: Uuid,
        prompt: Option<&str>,
        rule: Option<Option<AutoRule>>,
        change: Option<&NewChange<'_>>,
    ) -> Result<Option<(Question, bool)>, StoreError> {
        let mut tx = self.pool.begin().await?;
        let before = Self::question_before(&mut tx, user, id, change, false).await?;
        if let Some(Some(rule)) = rule {
            let checklist: Option<(String,)> = sqlx::query_as(
                "select checklist from checklist_questions
                  where user_id = $1 and id = $2 and checklist = any($3)",
            )
            .bind(user)
            .bind(id)
            .bind(known_checklists())
            .fetch_optional(&mut *tx)
            .await?;
            match checklist {
                None => return Ok(None),
                Some((c,)) if Checklist::parse(&c).is_none_or(|c| !rule.applies_to(c)) => {
                    return Err(StoreError::Invalid("a regra e de outro checklist".into()));
                }
                Some(_) => {}
            }
        }
        let row: Option<QuestionRow> = sqlx::query_as(
            "update checklist_questions
                set prompt = coalesce($3, prompt),
                    auto_rule = case when $4 then $5 else auto_rule end,
                    auto_rule_reviewed = auto_rule_reviewed or $4
              where user_id = $1 and id = $2 and checklist = any($6)
             returning id, checklist, position, prompt, auto_rule",
        )
        .bind(user)
        .bind(id)
        .bind(prompt)
        .bind(rule.is_some())
        .bind(rule.flatten().map(AutoRule::code))
        .bind(known_checklists())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let question = Question::try_from(row)?;
        let changed =
            Self::record_question(&mut tx, change, before.as_ref(), Some(&question)).await?;
        tx.commit().await?;
        Ok(Some((question, changed)))
    }

    /// Apaga a pergunta; as respostas dela saem em cascata. Com `change` (o
    /// assistente), a ação entra no histórico na mesma transação, com a
    /// pergunta inteira, as respostas e os eventos do histórico delas, que o
    /// desfazer devolve.
    pub async fn delete_question(
        &self,
        user: Uuid,
        id: Uuid,
        change: Option<&NewChange<'_>>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        let before = Self::question_before(&mut tx, user, id, change, true).await?;
        let done = sqlx::query(
            "delete from checklist_questions where user_id = $1 and id = $2 and checklist = any($3)",
        )
        .bind(user)
        .bind(id)
        .bind(known_checklists())
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() != 1 {
            return Ok(false);
        }
        Self::record_question(&mut tx, change, before.as_ref(), None).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Só com o assistente (`change`): a pessoa travada (a mesma ordem do
    /// desfazer) e a pergunta como está, antes de mexer: as linhas do motor
    /// e o antes que a tela mostra; ao apagar (`removes`), também as
    /// respostas e os eventos que a cascata leva, e quantas respostas saem.
    async fn question_before(
        conn: &mut PgConnection,
        user: Uuid,
        id: Uuid,
        change: Option<&NewChange<'_>>,
        removes: bool,
    ) -> Result<Option<QuestionBefore>, StoreError> {
        use assistant_changes::rows::{rows_before, Effect, Kept, RowKey};
        if change.is_none() {
            return Ok(None);
        }
        lock_user(conn, user).await?;
        let effect = if removes {
            Effect::Removes
        } else {
            Effect::Writes
        };
        let rows = rows_before(conn, user, Kept::Question, &RowKey::Id(id), effect).await?;
        type Row = (Uuid, String, i32, String, Option<String>, i64);
        let row: Option<Row> = sqlx::query_as(
            "select q.id, q.checklist, q.position, q.prompt, q.auto_rule,
                    (select count(*) from asset_answers a where a.question_id = q.id)
                  + (select count(*) from study_answers s
                      where s.user_id = $1 and s.question_id = q.id)
               from checklist_questions q where q.user_id = $1 and q.id = $2",
        )
        .bind(user)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
        let shown = match row {
            Some((id, checklist, position, prompt, auto_rule, answers)) => {
                let row = QuestionRow {
                    id,
                    checklist,
                    position,
                    prompt,
                    auto_rule,
                };
                let answers = if removes { answers } else { 0 };
                Some(question_shown(&Question::try_from(row)?, answers))
            }
            None => None,
        };
        Ok(Some(QuestionBefore { rows, shown }))
    }

    /// Grava a ação do assistente sobre a pergunta, se houver, com o antes e
    /// o depois (`after`: a pergunta como ficou; `None` ao apagar). `false`:
    /// sem assistente, ou o texto e a regra ficaram como estavam.
    async fn record_question(
        conn: &mut PgConnection,
        change: Option<&NewChange<'_>>,
        before: Option<&QuestionBefore>,
        after: Option<&Question>,
    ) -> Result<bool, StoreError> {
        let (Some(change), Some(before)) = (change, before) else {
            return Ok(false);
        };
        let change = NewChange {
            before: before.shown.clone(),
            after: after.map(|question| question_shown(question, 0)),
            ..change.clone()
        };
        assistant_changes::rows::record_rows(conn, &change, &before.rows).await
    }

    /// Volta o checklist ao padrão: apaga as perguntas da pessoa (e as
    /// respostas delas, em cascata) e grava a lista padrão.
    pub async fn reset_checklist(
        &self,
        user: Uuid,
        checklist: Checklist,
    ) -> Result<Vec<Question>, StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("delete from checklist_questions where user_id = $1 and checklist = $2")
            .bind(user)
            .bind(checklist.as_str())
            .execute(&mut *tx)
            .await?;
        seed_questions(&mut tx, user, checklist).await?;
        tx.commit().await?;
        Ok(self
            .questions(user)
            .await?
            .into_iter()
            .filter(|q| q.checklist == checklist)
            .collect())
    }

    pub async fn quotes(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<String, StoredQuote>, StoreError> {
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<QuoteRow> = sqlx::query_as(
            "select symbol, price, currency, name, fetched_at, traded_at from quotes where symbol = any($1)",
        )
        .bind(symbols)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let quote = StoredQuote {
                    symbol: r.symbol.clone(),
                    price: r.price.normalize(),
                    currency: r.currency,
                    name: r.name,
                    fetched_at: r.fetched_at,
                    traded_at: r.traded_at,
                };
                (r.symbol, quote)
            })
            .collect())
    }

    /// Grava a cotação do `chart`. Moeda e nome sempre; o preço só se o
    /// negócio dele não for mais velho que o do preço gravado (o streamer pode
    /// ter trazido um mais novo).
    pub async fn upsert_quote(
        &self,
        quote: &Quote,
        fetched_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into quotes (symbol, price, currency, name, fetched_at, traded_at)
             values ($1, $2, $3, $4, $5, $6)
             on conflict (symbol) do update set
                price = case when excluded.traded_at is null or quotes.traded_at is null
                                  or excluded.traded_at >= quotes.traded_at
                             then excluded.price else quotes.price end,
                traded_at = case when excluded.traded_at is null or quotes.traded_at is null
                                      or excluded.traded_at >= quotes.traded_at
                                 then excluded.traded_at else quotes.traded_at end,
                currency = excluded.currency,
                name = coalesce(excluded.name, quotes.name),
                fetched_at = excluded.fetched_at",
        )
        .bind(&quote.symbol)
        .bind(quote.price)
        .bind(&quote.currency)
        .bind(&quote.name)
        .bind(fetched_at)
        .bind(quote.traded_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Grava um lote de preços do streamer e devolve os símbolos cujo preço
    /// mudou. Só atualiza símbolo que já tem cotação (a moeda vem do `chart`)
    /// e só com negócio mais novo que o gravado. Um símbolo por lote.
    ///
    /// O volume do dia vai na mesma linha e na mesma escrita: vale o do dia mais
    /// novo e, no mesmo dia, o maior ([`DayVolume`]), e ele nunca conta como
    /// mudança de preço. Uma exceção à regra do negócio mais novo: o papel que
    /// ainda não tem o volume daquele dia aceita o da mensagem do mesmo negócio
    /// que o `chart` já gravou (o papel parado mandaria um só até o próximo
    /// negócio), sem tocar no preço. É no máximo uma escrita por papel e por dia.
    pub async fn apply_ticks(
        &self,
        ticks: &[Tick],
        fetched_at: OffsetDateTime,
    ) -> Result<BTreeSet<String>, StoreError> {
        if ticks.is_empty() {
            return Ok(BTreeSet::new());
        }
        let symbols: Vec<&str> = ticks.iter().map(|t| t.symbol.as_str()).collect();
        let prices: Vec<Decimal> = ticks.iter().map(|t| t.price).collect();
        let traded: Vec<OffsetDateTime> = ticks.iter().map(|t| t.traded_at).collect();
        let days: Vec<Option<Date>> = ticks.iter().map(|t| t.volume.map(|v| v.day)).collect();
        let shares: Vec<Option<i64>> = ticks.iter().map(|t| t.volume.map(|v| v.shares)).collect();
        let counted: Vec<Option<OffsetDateTime>> =
            ticks.iter().map(|t| t.volume.map(|v| v.at)).collect();
        // Todos os pedaços de um `with` leem a mesma foto do banco: `before`
        // enxerga o preço de antes do `update`.
        let moved: Vec<(String,)> = sqlx::query_as(
            "with batch as (
                 select * from unnest($1::text[], $2::numeric[], $3::timestamptz[], $5::date[],
                                      $6::bigint[], $7::timestamptz[])
                     as b (symbol, price, traded_at, volume_day, day_volume, volume_at)
             ),
             before as (
                 select q.symbol, q.price from quotes q join batch b on b.symbol = q.symbol
             ),
             updated as (
                 update quotes q
                    set price = case when b.traded_at = q.traded_at then q.price else b.price end,
                        traded_at = b.traded_at, fetched_at = $4,
                        (volume_day, day_volume, volume_at) = (
                            select v.day, v.shares, v.at
                              from (values (q.volume_day, q.day_volume, q.volume_at),
                                           (b.volume_day, b.day_volume, b.volume_at))
                                   as v (day, shares, at)
                             order by v.day desc nulls last, v.shares desc, v.at desc
                             limit 1)
                   from batch b
                  where q.symbol = b.symbol
                    and (q.traded_at is null or b.traded_at > q.traded_at
                         or (b.traded_at = q.traded_at
                             and b.volume_day > coalesce(q.volume_day, '-infinity')))
                 returning q.symbol, q.price
             )
             select updated.symbol from updated
               join before on before.symbol = updated.symbol
              where updated.price <> before.price",
        )
        .bind(&symbols)
        .bind(&prices)
        .bind(&traded)
        .bind(fetched_at)
        .bind(&days)
        .bind(&shares)
        .bind(&counted)
        .fetch_all(&self.pool)
        .await?;
        Ok(moved.into_iter().map(|(symbol,)| symbol).collect())
    }

    /// O volume acumulado do pregão de `day` de cada símbolo do `chart`
    /// (`FAKE3.SA`), com a hora do negócio que o trouxe. Só tem o papel que o
    /// streamer assina (os das carteiras e os seguidos, [`LiveQuotes`]) e que
    /// negociou nesse dia: ausência não é volume zero.
    ///
    /// [`LiveQuotes`]: crate::live::LiveQuotes
    pub async fn day_volumes(
        &self,
        symbols: &[String],
        day: Date,
    ) -> Result<HashMap<String, DayVolume>, StoreError> {
        let rows: Vec<(String, i64, OffsetDateTime)> = sqlx::query_as(
            "select symbol, day_volume, volume_at from quotes
              where symbol = any($1) and volume_day = $2",
        )
        .bind(symbols)
        .bind(day)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(symbol, shares, at)| (symbol, DayVolume { day, shares, at }))
            .collect())
    }

    /// Mercado e símbolo de todos os ativos cotáveis, de todas as carteiras.
    pub async fn tracked_symbols(&self) -> Result<Vec<(Market, String)>, StoreError> {
        let rows: Vec<(String, bool, bool, String)> = sqlx::query_as(
            "select distinct asset_class, listed_on_b3, treasury, symbol from assets where symbol is not null",
        )
        .fetch_all(&self.pool)
        .await?;
        let tracked: BTreeSet<(Market, String)> = rows
            .into_iter()
            .filter_map(|(class, listed_on_b3, treasury, symbol)| {
                AssetClass::parse(&class).map(|c| (c.market_of(listed_on_b3, treasury), symbol))
            })
            .collect();
        Ok(tracked.into_iter().collect())
    }

    /// Registra o aporte e grava cada item como compra no livro (ligada ao
    /// aporte, datada hoje), numa transação.
    ///
    /// `cash_used` é a parte do aporte que veio do caixa (`0` se nenhuma): o
    /// saldo é conferido na mesma transação e baixa por esse valor. O resto
    /// do `amount` é dinheiro de fora e não toca o caixa.
    pub async fn record_contribution(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        amount: Decimal,
        cash_used: Decimal,
        items: &[NewContributionItem],
    ) -> Result<Contribution, StoreError> {
        let along = ContributionAlong::default();
        self.record_contribution_with(user, portfolio, amount, cash_used, items, along)
            .await
    }

    /// [`Store::record_contribution`] com o que acompanha o aporte, gravado
    /// na mesma transação: a estratégia escolhida e, do assistente, a ação no
    /// histórico, com as compras que o desfazer tira.
    pub async fn record_contribution_with(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        amount: Decimal,
        cash_used: Decimal,
        items: &[NewContributionItem],
        along: ContributionAlong<'_>,
    ) -> Result<Contribution, StoreError> {
        let ContributionAlong { strategy, change } = along;
        let mut tx = self.pool.begin().await?;
        let id = Uuid::new_v4();
        let date = ledger::today(&mut tx).await?;
        if cash_used > Decimal::ZERO {
            cash::reserve(&mut tx, portfolio, round_cents(amount), cash_used, date).await?;
        }
        let (created_at,): (OffsetDateTime,) =
            sqlx::query_as("insert into contributions (id, user_id, portfolio_id, amount, cash_used) values ($1, $2, $3, $4, $5) returning created_at")
                .bind(id)
                .bind(user)
                .bind(portfolio.as_uuid())
                .bind(amount)
                .bind(cash_used)
                .fetch_one(&mut *tx)
                .await?;
        let mut stored = Vec::with_capacity(items.len());
        let mut buys = Vec::with_capacity(items.len());
        let mut single: Option<Asset> = None;
        for item in items {
            let asset = ledger::lock_asset(&mut tx, portfolio, item.asset_id)
                .await?
                .ok_or(StoreError::NotFound)?;
            let value = round_cents(item.quantity * item.unit_price);
            if item.quantity <= Decimal::ZERO
                || item.unit_price <= Decimal::ZERO
                || value <= Decimal::ZERO
            {
                return Err(StoreError::Invalid(
                    "quantidade e preco precisam ser positivos".into(),
                ));
            }
            // No livro, a compra de renda fixa por valor é o valor, a preço 1.
            let (quantity, unit_price) = match asset.market().unit_kind() {
                UnitKind::Value => (value, Decimal::ONE),
                UnitKind::Whole | UnitKind::Fractional | UnitKind::Hundredth => {
                    (item.quantity, item.unit_price)
                }
            };
            check_for_unit(
                Kind::Buy,
                quantity,
                Some(unit_price),
                asset.market().unit_kind(),
            )
            .map_err(|message| StoreError::Invalid(message.into()))?;
            let buy = NewTransaction {
                asset_id: asset.id,
                fields: TransactionFields::brl(Kind::Buy, date, quantity, Some(unit_price)),
                source: Source::Plan,
                external_ref: None,
                contribution_id: Some(id),
            };
            buys.push(
                ledger::insert_row(&mut tx, user, portfolio, &asset, &buy)
                    .await?
                    .id,
            );
            ledger::rebuild(&mut tx, asset.id).await?;
            sqlx::query(
                "insert into contribution_items
                    (id, contribution_id, asset_id, symbol, display_name, quantity, unit_price, value)
                 values ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(Uuid::new_v4())
            .bind(id)
            .bind(asset.id)
            .bind(&asset.symbol)
            .bind(&asset.display_name)
            .bind(item.quantity)
            .bind(item.unit_price)
            .bind(value)
            .execute(&mut *tx)
            .await?;
            stored.push(ContributionItem {
                asset_id: Some(asset.id),
                symbol: asset.symbol.clone(),
                display_name: asset.display_name.clone(),
                quantity: item.quantity.normalize(),
                unit_price: item.unit_price.normalize(),
                value,
            });
            single = (items.len() == 1).then_some(asset);
        }
        if let Some(record) = strategy {
            strategy::write_contribution_strategy(&mut tx, id, record).await?;
        }
        if let Some(change) = change {
            let after = serde_json::json!({
                "contribution_id": id,
                "amount": decimal_text(amount),
                "cash_used": decimal_text(cash_used),
                "items": stored.iter().map(|i| serde_json::json!({
                    "symbol": i.symbol,
                    "name": i.display_name,
                    "quantity": decimal_text(i.quantity),
                    "unit_price": decimal_text(i.unit_price),
                    "value": decimal_text(i.value),
                })).collect::<Vec<_>>(),
            });
            let change = NewChange {
                market: single.as_ref().map(Asset::market),
                symbol: single.as_ref().and_then(|a| a.symbol.as_deref()),
                asset_class: single.as_ref().map(|a| a.asset_class),
                portfolio: Some(portfolio),
                asset_id: single.as_ref().map(|a| a.id),
                after: Some(after),
                book: Some(BookUndo {
                    ids: buys,
                    rows_before: "[]".to_owned(),
                    contribution_id: Some(id),
                    created_asset_id: None,
                }),
                ..change.clone()
            };
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(Contribution {
            id,
            portfolio_id: portfolio,
            created_at,
            amount,
            cash_used,
            items: stored,
            strategy: strategy.cloned(),
        })
    }

    /// Os aportes do alcance, do mais novo para o mais velho, até `limit`
    /// (`None`: todos; quem ordena por outra chave corta depois).
    pub async fn contributions(
        &self,
        scope: &Scope,
        limit: Option<i64>,
    ) -> Result<Vec<Contribution>, StoreError> {
        let rows: Vec<ContributionRow> = sqlx::query_as(
            "select id, portfolio_id, created_at, amount, cash_used,
                    strategy_kind, strategy_params, objective_id, goal_distance_before,
                    goal_distance_after, objective_before, objective_after
               from contributions
              where portfolio_id = any($1)
              order by created_at desc, id limit $2",
        )
        .bind(scope.ids())
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        let items: Vec<ContributionItemRow> = sqlx::query_as(
            "select contribution_id, asset_id, symbol, display_name, quantity, unit_price, value
               from contribution_items where contribution_id = any($1) order by value desc, id",
        )
        .bind(&ids)
        .fetch_all(&self.pool)
        .await?;
        let mut by_contribution: HashMap<Uuid, Vec<ContributionItem>> = HashMap::new();
        for item in items {
            by_contribution
                .entry(item.contribution_id)
                .or_default()
                .push(ContributionItem {
                    asset_id: item.asset_id,
                    symbol: item.symbol,
                    display_name: item.display_name,
                    quantity: item.quantity.normalize(),
                    unit_price: item.unit_price.normalize(),
                    value: item.value,
                });
        }
        Ok(rows
            .into_iter()
            .map(|r| Contribution {
                items: by_contribution.remove(&r.id).unwrap_or_default(),
                id: r.id,
                portfolio_id: PortfolioId(r.portfolio_id),
                created_at: r.created_at,
                amount: r.amount,
                cash_used: r.cash_used,
                strategy: strategy::ContributionStrategyColumns {
                    kind: r.strategy_kind,
                    params: r.strategy_params,
                    objective_id: r.objective_id,
                    goal_distance_before: r.goal_distance_before,
                    goal_distance_after: r.goal_distance_after,
                    objective_before: r.objective_before,
                    objective_after: r.objective_after,
                }
                .read(),
            })
            .collect())
    }
}

/// Insere a linha do ativo com quantidade zero: a quantidade vem do livro.
async fn insert_asset_row(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    portfolio: PortfolioId,
    new: &NewAsset,
) -> Result<Asset, StoreError> {
    let result: Result<AssetRow, sqlx::Error> = sqlx::query_as(concat!(
        "insert into assets (id, user_id, portfolio_id, asset_class, symbol, display_name, quantity, manual_price, score_override, listed_on_b3, treasury, max_price, tax_instrument, ceiling_method)
         values ($1, $2, $13, $3, $4, $5, 0, $6, $7, $8, $9, $10, $11, $12) returning ",
        asset_columns!(),
        ""
    ))
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(new.asset_class.as_str())
    .bind(&new.symbol)
    .bind(&new.display_name)
    .bind(new.manual_price)
    .bind(new.score_override.map(i16::from))
    .bind(new.listed_on_b3)
    .bind(new.treasury)
    .bind(ceiling_columns(new.ceiling).1)
    .bind(
        TaxInstrument::default_for(
            new.asset_class,
            new.listed_on_b3,
            new.symbol.as_deref(),
            &new.display_name,
        )
        .as_str(),
    )
    .bind(ceiling_columns(new.ceiling).0)
    .bind(portfolio.as_uuid())
    .fetch_one(&mut **tx)
    .await;
    match result {
        Ok(row) => Ok(Asset::try_from(row)?),
        Err(error) if is_unique_violation(&error) => Err(StoreError::Duplicate),
        Err(error) => Err(error.into()),
    }
}

/// As marcas dos questionários padrão que quem chega já recebe
/// (`users.seeded_checklists`).
const SEEDED_TAGS: &[&str] = &[ETF_SEED_TAG];
/// A marca das perguntas padrão de ETF.
const ETF_SEED_TAG: &str = "etf";

/// As perguntas padrão de ETF para quem já tinha carteira, uma vez só (a
/// marca em `users.seeded_checklists`): quem apagou não as recebe de volta, e
/// as perguntas que a pessoa já tem não são tocadas.
async fn seed_etf_checklists(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
) -> Result<(), sqlx::Error> {
    let marked: Option<(Uuid,)> = sqlx::query_as(
        "update users set seeded_checklists = array_append(seeded_checklists, $2)
          where id = $1 and not ($2 = any(seeded_checklists)) returning id",
    )
    .bind(user)
    .bind(ETF_SEED_TAG)
    .fetch_optional(&mut **tx)
    .await?;
    if marked.is_none() {
        return Ok(());
    }
    for checklist in Checklist::ETF {
        let (has,): (bool,) = sqlx::query_as(
            "select exists (select 1 from checklist_questions where user_id = $1 and checklist = $2)",
        )
        .bind(user)
        .bind(checklist.as_str())
        .fetch_one(&mut **tx)
        .await?;
        if !has {
            seed_questions(tx, user, checklist).await?;
        }
    }
    tracing::info!(user = %user, "perguntas padrao de ETF semeadas");
    Ok(())
}

async fn seed_questions(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    checklist: Checklist,
) -> Result<(), sqlx::Error> {
    for (index, prompt) in defaults::questions(checklist).iter().enumerate() {
        sqlx::query(
            "insert into checklist_questions (id, user_id, checklist, position, prompt, auto_rule,
                                              auto_rule_reviewed)
             values ($1, $2, $3, $4, $5, $6, true)",
        )
        .bind(Uuid::new_v4())
        .bind(user)
        .bind(checklist.as_str())
        .bind(i32::try_from(index + 1).unwrap_or(i32::MAX))
        .bind(*prompt)
        .bind(rule_for_prompt(checklist, prompt).map(AutoRule::code))
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}
