//! O que a Análise guarda: as regras que a pessoa mexeu em cada carteira (a
//! mesma tabela `health_rules` da Saúde, agora com as regras de dividendos e
//! de rentabilidade) e, da pessoa (valem em todas as carteiras), o
//! rendimento-alvo da referência de Bazin (o da B3 e o dos EUA) e os prêmios
//! do rendimento-alvo dos FIIs. "Todas" não tem regra própria: avalia com as da carteira 1
//! ([`rules_portfolio`]).

use rust_decimal::Decimal;
use serde_json::{json, Map, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use super::assistant_changes::{settings::record_values, NewChange};
use super::{decode_error, lock_user, Store, StoreError};
use crate::domain::analysis::fund_references::Premiums;
use crate::domain::analysis::references::{DEFAULT_BAZIN_YIELD, DEFAULT_BAZIN_YIELD_US};
use crate::domain::analysis::{AnalysisConfig, RuleId};
use crate::domain::assistant_changes::decimal_text;
use crate::domain::health::RuleSetting;
use crate::domain::portfolio::{PortfolioId, Scope};

/// A carteira cujas regras valem no alcance: a própria, ou, em "Todas", a
/// carteira 1 (com uma carteira só, "Todas" responde o mesmo que ela).
pub fn rules_portfolio(scope: &Scope) -> PortfolioId {
    match scope {
        Scope::One(portfolio) => *portfolio,
        Scope::All { user, .. } => PortfolioId::first_of(*user),
    }
}

/// As regras da carteira na conexão dada: o que a pessoa salvou por cima do
/// padrão.
pub(crate) async fn analysis_config_in(
    conn: &mut PgConnection,
    portfolio: PortfolioId,
) -> Result<AnalysisConfig, StoreError> {
    let rows: Vec<(String, bool, Option<Decimal>)> =
        sqlx::query_as("select rule, enabled, threshold from health_rules where portfolio_id = $1")
            .bind(portfolio.as_uuid())
            .fetch_all(conn)
            .await?;
    let mut config = AnalysisConfig::default();
    for (rule, enabled, threshold) in rows {
        let rule = RuleId::parse(&rule).ok_or_else(|| decode_error(&rule))?;
        config.set(
            rule,
            RuleSetting {
                enabled,
                // Sem limite salvo (regra que não tem, ou linha sem ele), vale o padrão.
                threshold: threshold
                    .map(|t| t.normalize())
                    .or_else(|| rule.default_threshold()),
            },
        );
    }
    Ok(config)
}

/// O rendimento-alvo do Bazin e os prêmios dos FIIs da pessoa, na conexão
/// dada; o que ela não mexeu vale o padrão do código.
pub(crate) async fn reference_settings_in(
    conn: &mut PgConnection,
    user: Uuid,
) -> Result<ReferenceSettings, StoreError> {
    type Row = (
        Option<Decimal>,
        Option<Decimal>,
        Option<Decimal>,
        Option<Decimal>,
    );
    let row: Option<Row> = sqlx::query_as(
        "select bazin_yield, brick_premium, paper_premium, bazin_yield_us
           from analysis_settings where user_id = $1",
    )
    .bind(user)
    .fetch_optional(conn)
    .await?;
    let (bazin_yield, brick, paper, bazin_yield_us) = row.unwrap_or_default();
    let defaults = Premiums::default();
    Ok(ReferenceSettings {
        bazin_yield: bazin_yield.map_or(DEFAULT_BAZIN_YIELD, |v| v.normalize()),
        bazin_yield_us: bazin_yield_us.map_or(DEFAULT_BAZIN_YIELD_US, |v| v.normalize()),
        premiums: Premiums {
            brick: brick.map_or(defaults.brick, |v| v.normalize()),
            paper: paper.map_or(defaults.paper, |v| v.normalize()),
        },
    })
}

/// Grava as regras dadas na carteira (as outras ficam como estão) e, do que
/// vier, o rendimento-alvo do Bazin e os prêmios dos FIIs da pessoa, na
/// conexão dada (os setters da tela).
pub(crate) async fn save_analysis_in(
    conn: &mut PgConnection,
    user: Uuid,
    portfolio: PortfolioId,
    rules: &[(RuleId, RuleSetting)],
    settings: SettingsChange,
) -> Result<(), StoreError> {
    for (rule, setting) in rules {
        sqlx::query(
            "insert into health_rules (user_id, portfolio_id, rule, enabled, threshold)
             values ($1, $2, $3, $4, $5)
             on conflict (portfolio_id, rule) do update set
                enabled = excluded.enabled, threshold = excluded.threshold",
        )
        .bind(user)
        .bind(portfolio.as_uuid())
        .bind(rule.as_str())
        .bind(setting.enabled)
        .bind(setting.threshold)
        .execute(&mut *conn)
        .await?;
    }
    if settings != SettingsChange::default() {
        sqlx::query(
            "insert into analysis_settings
                (user_id, bazin_yield, brick_premium, paper_premium, bazin_yield_us)
             values ($1, $2, $3, $4, $5)
             on conflict (user_id) do update set
                bazin_yield = coalesce(excluded.bazin_yield, analysis_settings.bazin_yield),
                bazin_yield_us = coalesce(excluded.bazin_yield_us, analysis_settings.bazin_yield_us),
                brick_premium = coalesce(excluded.brick_premium, analysis_settings.brick_premium),
                paper_premium = coalesce(excluded.paper_premium, analysis_settings.paper_premium)",
        )
        .bind(user)
        .bind(settings.bazin_yield)
        .bind(settings.brick_premium)
        .bind(settings.paper_premium)
        .bind(settings.bazin_yield_us)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// O que mudar numa regra; `None` fica como está.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RulePatch {
    pub enabled: Option<bool>,
    pub threshold: Option<Decimal>,
}

impl RulePatch {
    fn over(&self, current: RuleSetting) -> RuleSetting {
        RuleSetting {
            enabled: self.enabled.unwrap_or(current.enabled),
            threshold: self.threshold.map(|t| t.normalize()).or(current.threshold),
        }
    }
}

/// As referências de preço, pelo nome que o histórico dá.
fn reference_values(refs: &ReferenceSettings) -> [(&'static str, Decimal); 4] {
    [
        ("bazin_yield", refs.bazin_yield),
        ("bazin_yield_us", refs.bazin_yield_us),
        ("brick_premium", refs.premiums.brick),
        ("paper_premium", refs.premiums.paper),
    ]
}

/// O que um pedido mudaria, só nas chaves que diferem de hoje: o antes e o
/// depois no formato do desfazer, e o que gravar.
struct Moves {
    before: Map<String, Value>,
    after: Map<String, Value>,
    rules: Vec<(RuleId, RuleSetting)>,
    references: SettingsChange,
}

impl Moves {
    fn is_empty(&self) -> bool {
        self.rules.is_empty() && self.references == SettingsChange::default()
    }
}

/// As subchaves de uma regra que o pedido muda: o antes e o depois.
fn rule_move(current: RuleSetting, next: RuleSetting) -> (Map<String, Value>, Map<String, Value>) {
    let (mut was, mut now) = (Map::new(), Map::new());
    if current.enabled != next.enabled {
        was.insert("enabled".to_owned(), json!(current.enabled));
        now.insert("enabled".to_owned(), json!(next.enabled));
    }
    if current.threshold != next.threshold {
        was.insert(
            "threshold".to_owned(),
            json!(current.threshold.map(decimal_text)),
        );
        now.insert(
            "threshold".to_owned(),
            json!(next.threshold.map(decimal_text)),
        );
    }
    (was, now)
}

fn moves(
    config: &AnalysisConfig,
    refs: &ReferenceSettings,
    patches: &[(RuleId, RulePatch)],
    wanted: SettingsChange,
) -> Moves {
    let mut moves = Moves {
        before: Map::new(),
        after: Map::new(),
        rules: Vec::new(),
        references: SettingsChange::default(),
    };
    let (mut rules_before, mut rules_after) = (Map::new(), Map::new());
    for (rule, patch) in patches {
        let next = patch.over(config.get(*rule));
        let (was, now) = rule_move(config.get(*rule), next);
        if !now.is_empty() {
            rules_before.insert(rule.as_str().to_owned(), Value::Object(was));
            rules_after.insert(rule.as_str().to_owned(), Value::Object(now));
            moves.rules.push((*rule, next));
        }
    }
    if !moves.rules.is_empty() {
        moves
            .before
            .insert("rules".to_owned(), Value::Object(rules_before));
        moves
            .after
            .insert("rules".to_owned(), Value::Object(rules_after));
    }
    let asked = [
        wanted.bazin_yield,
        wanted.bazin_yield_us,
        wanted.brick_premium,
        wanted.paper_premium,
    ];
    let mut kept = [None; 4];
    for (((name, current), asked), kept) in
        reference_values(refs).into_iter().zip(asked).zip(&mut kept)
    {
        if let Some(value) = asked.filter(|v| *v != current) {
            moves
                .before
                .insert(name.to_owned(), json!(decimal_text(current)));
            moves
                .after
                .insert(name.to_owned(), json!(decimal_text(value)));
            *kept = Some(value);
        }
    }
    let [bazin_yield, bazin_yield_us, brick_premium, paper_premium] = kept;
    moves.references = SettingsChange {
        bazin_yield,
        bazin_yield_us,
        brick_premium,
        paper_premium,
    };
    moves
}

/// Os valores de hoje das subchaves de uma regra de `keys`.
fn rule_now(current: RuleSetting, keys: &Value) -> Value {
    let mut now = Map::new();
    for key in keys.as_object().map(Map::keys).into_iter().flatten() {
        let value = match key.as_str() {
            "enabled" => json!(current.enabled),
            _ => json!(current.threshold.map(decimal_text)),
        };
        now.insert(key.clone(), value);
    }
    Value::Object(now)
}

/// Os valores de hoje das chaves de `shape` (as regras com as subchaves e as
/// referências), no formato do desfazer. `portfolio`: a das regras; sem ela,
/// as regras de `shape` não se leem (`None`).
pub(crate) async fn rule_values_in(
    conn: &mut PgConnection,
    user: Uuid,
    portfolio: Option<PortfolioId>,
    shape: &Value,
) -> Result<Option<Value>, StoreError> {
    let Some(shape) = shape.as_object() else {
        return Ok(None);
    };
    let mut out = Map::new();
    if let Some(rules) = shape.get("rules").and_then(Value::as_object) {
        let Some(portfolio) = portfolio else {
            return Ok(None);
        };
        let config = analysis_config_in(conn, portfolio).await?;
        let mut read = Map::new();
        for (code, keys) in rules {
            let Some(rule) = RuleId::parse(code) else {
                return Ok(None);
            };
            read.insert(code.clone(), rule_now(config.get(rule), keys));
        }
        out.insert("rules".to_owned(), Value::Object(read));
    }
    let refs = reference_settings_in(conn, user).await?;
    for (name, current) in reference_values(&refs) {
        if shape.contains_key(name) {
            out.insert(name.to_owned(), json!(decimal_text(current)));
        }
    }
    Ok(Some(Value::Object(out)))
}

/// As regras guardadas em `saved` (`{código: {enabled, threshold}}`), cada
/// uma sobre o que vale hoje; `None`: não se lê.
fn saved_rules(
    config: &AnalysisConfig,
    saved: &Map<String, Value>,
) -> Option<Vec<(RuleId, RuleSetting)>> {
    saved
        .iter()
        .map(|(code, keys)| {
            let rule = RuleId::parse(code)?;
            let patch = RulePatch {
                enabled: keys.get("enabled").and_then(Value::as_bool),
                threshold: keys
                    .get("threshold")
                    .and_then(Value::as_str)
                    .and_then(|text| text.parse().ok()),
            };
            Some((rule, patch.over(config.get(rule))))
        })
        .collect()
}

/// Grava de volta as regras e as referências de `values`, só as chaves que ele
/// traz. `false`: o valor guardado não se lê.
pub(crate) async fn restore_rules_in(
    conn: &mut PgConnection,
    user: Uuid,
    portfolio: Option<PortfolioId>,
    values: &Value,
) -> Result<bool, StoreError> {
    let Some(shape) = values.as_object() else {
        return Ok(false);
    };
    let mut rules = Vec::new();
    if let Some(saved) = shape.get("rules").and_then(Value::as_object) {
        let Some(portfolio) = portfolio else {
            return Ok(false);
        };
        let config = analysis_config_in(conn, portfolio).await?;
        let Some(read) = saved_rules(&config, saved) else {
            return Ok(false);
        };
        rules = read;
    }
    let references = [
        "bazin_yield",
        "bazin_yield_us",
        "brick_premium",
        "paper_premium",
    ]
    .map(|key| {
        shape
            .get(key)
            .map(|v| v.as_str().and_then(|text| text.parse::<Decimal>().ok()))
    });
    if references.contains(&Some(None)) {
        return Ok(false);
    }
    let [bazin_yield, bazin_yield_us, brick_premium, paper_premium] =
        references.map(Option::flatten);
    let settings = SettingsChange {
        bazin_yield,
        bazin_yield_us,
        brick_premium,
        paper_premium,
    };
    // As regras sem linha antes voltam como o padrão, gravado explicitamente.
    let portfolio = portfolio.unwrap_or_else(|| PortfolioId::first_of(user));
    save_analysis_in(conn, user, portfolio, &rules, settings).await?;
    Ok(true)
}

impl Store {
    /// As regras da carteira: o que a pessoa salvou por cima do padrão.
    pub async fn analysis_config(
        &self,
        portfolio: PortfolioId,
    ) -> Result<AnalysisConfig, StoreError> {
        let mut conn = self.pool.acquire().await?;
        analysis_config_in(&mut conn, portfolio).await
    }

    /// Grava as regras dadas na carteira (as outras ficam como estão) e, do que
    /// vier, o rendimento-alvo do Bazin e os prêmios dos FIIs da pessoa, tudo
    /// ou nada.
    pub async fn save_analysis(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        rules: &[(RuleId, RuleSetting)],
        settings: SettingsChange,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        save_analysis_in(&mut tx, user, portfolio, rules, settings).await?;
        tx.commit().await?;
        Ok(())
    }

    /// A mesma gravação do `PUT`, com os pedidos de regra parciais (o que não
    /// vem fica como está) e, com `change` (a ação de um assistente), o
    /// histórico na mesma transação, só das chaves que mudaram. `false`: nada
    /// mudou, nada se gravou.
    pub async fn change_analysis(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        patches: &[(RuleId, RulePatch)],
        wanted: SettingsChange,
        change: Option<&NewChange<'_>>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        lock_user(&mut tx, user).await?;
        let config = analysis_config_in(&mut tx, portfolio).await?;
        let refs = reference_settings_in(&mut tx, user).await?;
        let moved = moves(&config, &refs, patches, wanted);
        if moved.is_empty() {
            return Ok(false);
        }
        save_analysis_in(&mut tx, user, portfolio, &moved.rules, moved.references).await?;
        if let Some(change) = change {
            record_values(
                &mut tx,
                change,
                Value::Object(moved.before),
                Value::Object(moved.after),
            )
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    /// O rendimento-alvo do Bazin e os prêmios dos FIIs da pessoa; o que ela
    /// não mexeu vale o padrão do código.
    pub async fn reference_settings(&self, user: Uuid) -> Result<ReferenceSettings, StoreError> {
        let mut conn = self.pool.acquire().await?;
        reference_settings_in(&mut conn, user).await
    }
}

/// O que as referências de preço pedem da pessoa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReferenceSettings {
    /// O rendimento-alvo do Bazin, em % ao ano.
    pub bazin_yield: Decimal,
    /// O dos papéis dos EUA, em dólar, em % ao ano.
    pub bazin_yield_us: Decimal,
    pub premiums: Premiums,
}

/// O que mudar nas configurações das referências; `None` fica como está.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettingsChange {
    pub bazin_yield: Option<Decimal>,
    pub bazin_yield_us: Option<Decimal>,
    pub brick_premium: Option<Decimal>,
    pub paper_premium: Option<Decimal>,
}
