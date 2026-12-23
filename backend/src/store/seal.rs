//! O banco do Selo Prumo (docs/selo.md, migração 0090): os fatos por papel
//! (dado de mercado, sem nada da pessoa), a rodada que os calcula, e os
//! limites e as notas de estabilidade da pessoa.
//!
//! Os fatos ficam em JSON (`domain::seal::facts`), com o setor e o segmento em
//! colunas: o catálogo das notas lê só elas. Fato que não se lê (de uma versão
//! com outra forma) conta como ainda não calculado: a rodada o refaz.

use std::collections::{BTreeMap, HashMap};

use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::{Map, Value};
use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::assistant_changes::{settings::record_values, NewChange};
use super::{lock_user, Store, StoreError};
use crate::domain::assistant_changes::decimal_text;
use crate::domain::market::Universe;
use crate::domain::seal::catalog::CatalogPaper;
use crate::domain::seal::facts::{Classification, Figures, PaperFacts, Reading};
use crate::domain::seal::grades::{Grade, GradeScope, Grades};
use crate::domain::seal::limits::{LimitError, LimitKey, Limits};
use crate::domain::seal::{Choices, NoSeal, SealKind};

/// Os fatos de um papel e quando foram calculados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFacts {
    pub facts: PaperFacts,
    pub computed_at: OffsetDateTime,
}

/// A última rodada dos fatos (`seal_runs`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SealRun {
    /// A impressão do dado com que ela rodou.
    pub fingerprint: Option<String>,
    pub computed_at: Option<OffsetDateTime>,
    pub symbols: i32,
    pub duration_ms: i64,
}

type SealRunRow = (Option<String>, Option<OffsetDateTime>, i32, i64);

fn seal_run(row: Option<SealRunRow>) -> SealRun {
    row.map(|(fingerprint, computed_at, symbols, duration_ms)| SealRun {
        fingerprint,
        computed_at,
        symbols,
        duration_ms,
    })
    .unwrap_or_default()
}

#[derive(sqlx::FromRow)]
struct FactsRow {
    symbol: String,
    kind: Option<String>,
    reason: Option<String>,
    sector: Option<String>,
    subsector: Option<String>,
    segment: Option<String>,
    facts: String,
    computed_at: OffsetDateTime,
}

/// Os fatos, com o apelido `f` (o resto da consulta vem de quem chama).
macro_rules! facts_select {
    () => {
        "select f.symbol, f.kind, f.reason, f.sector, f.subsector, f.segment,
                f.facts::text as facts, f.computed_at
           from seal_facts f "
    };
}

impl FactsRow {
    fn stored(self) -> (String, StoredFacts) {
        let kind = self.kind.as_deref().and_then(SealKind::parse);
        let figures = match kind {
            Some(SealKind::Company) => serde_json::from_str(&self.facts).ok().map(Figures::Company),
            Some(SealKind::Fund) => serde_json::from_str(&self.facts).ok().map(Figures::Fund),
            None => None,
        };
        let reading = match (self.reason.as_deref(), figures) {
            (None, Some(figures)) => Reading::Sealed(figures),
            (None, None) => Reading::None {
                kind,
                reason: NoSeal::Pending,
            },
            (Some(reason), _) => Reading::None {
                kind,
                reason: NoSeal::parse(reason).unwrap_or(NoSeal::Pending),
            },
        };
        let facts = PaperFacts {
            class: Classification {
                sector: self.sector,
                subsector: self.subsector,
                segment: self.segment,
            },
            reading,
        };
        (
            self.symbol,
            StoredFacts {
                facts,
                computed_at: self.computed_at,
            },
        )
    }
}

/// Os números em JSON, para a coluna.
fn figures_json(facts: &PaperFacts) -> String {
    fn text(value: &impl Serialize) -> String {
        serde_json::to_string(value).unwrap_or_else(|_| "{}".to_owned())
    }
    match &facts.reading {
        Reading::Sealed(Figures::Company(company)) => text(company),
        Reading::Sealed(Figures::Fund(fund)) => text(fund),
        Reading::None { .. } => "{}".to_owned(),
    }
}

fn reason(facts: &PaperFacts) -> Option<&'static str> {
    match &facts.reading {
        Reading::Sealed(_) => None,
        Reading::None { reason, .. } => Some(reason.as_str()),
    }
}

/// Os fatos dos papéis de um universo do Rastreador, na conexão dada (a da
/// leitura de uma vez só, `MarketSnapshot`).
pub(super) async fn universe_facts(
    conn: impl PgExecutor<'_>,
    universe: Universe,
) -> Result<HashMap<String, PaperFacts>, StoreError> {
    let rows: Vec<FactsRow> = sqlx::query_as(concat!(
        facts_select!(),
        "join market_screen m on m.symbol = f.symbol where m.kind = any($1)"
    ))
    .bind(universe.kinds())
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let (symbol, stored) = row.stored();
            (symbol, stored.facts)
        })
        .collect())
}

/// Os papéis da B3 na série histórica, uma vez por rodada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedPaper {
    pub isin: String,
    pub issuer: String,
    pub symbol: String,
    pub specification: String,
    pub first_date: Date,
    pub last_date: Date,
}

/// O que mudar no selo da pessoa: um limite (`None` volta ao padrão) ou uma
/// nota (`None` tira).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SealPatch {
    pub limits: Vec<(LimitKey, Option<Decimal>)>,
    pub grades: Vec<(GradeScope, String, Option<Grade>)>,
}

impl SealPatch {
    /// As escolhas de hoje com o pedido por cima.
    fn over(&self, current: &Choices) -> Result<Choices, LimitError> {
        let limits = current.limits.changed(&self.limits)?;
        let mut grades = current.grades.clone();
        for (scope, key, grade) in &self.grades {
            grades.set(*scope, key, *grade);
        }
        Ok(Choices { limits, grades })
    }

    /// As chaves que o pedido toca, com o nome que têm no histórico.
    fn keys(&self) -> Vec<SealKey> {
        let mut keys: Vec<SealKey> = self
            .limits
            .iter()
            .map(|(key, _)| SealKey::Limit(*key))
            .chain(
                self.grades
                    .iter()
                    .map(|(scope, key, _)| SealKey::Grade(*scope, key.clone())),
            )
            .collect();
        keys.sort();
        keys.dedup();
        keys
    }
}

/// Uma escolha da pessoa, como o histórico do assistente a chama:
/// `limit:<chave>` ou `grade:<escopo>:<chave>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum SealKey {
    Limit(LimitKey),
    Grade(GradeScope, String),
}

impl SealKey {
    fn text(&self) -> String {
        match self {
            SealKey::Limit(key) => format!("limit:{}", key.as_str()),
            SealKey::Grade(scope, key) => format!("grade:{}:{key}", scope.as_str()),
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text.split_once(':')? {
            ("limit", key) => LimitKey::parse(key).map(SealKey::Limit),
            ("grade", rest) => {
                let (scope, key) = rest.split_once(':')?;
                Some(SealKey::Grade(GradeScope::parse(scope)?, key.to_owned()))
            }
            _ => None,
        }
    }

    /// O valor de hoje, em texto exato; `null`: sem linha (o padrão, ou sem
    /// nota).
    fn value(&self, choices: &Choices) -> Value {
        let text = match self {
            SealKey::Limit(key) => choices.limits.custom(*key).map(decimal_text),
            SealKey::Grade(scope, key) => choices
                .grades
                .get(*scope, key)
                .map(|grade| grade.as_str().to_owned()),
        };
        text.map_or(Value::Null, Value::String)
    }
}

/// Os valores de `keys`, no formato do histórico.
fn picked(choices: &Choices, keys: &[SealKey]) -> Value {
    Value::Object(
        keys.iter()
            .map(|key| (key.text(), key.value(choices)))
            .collect::<Map<_, _>>(),
    )
}

/// Os limites e as notas da pessoa, na conexão dada (uma consulta).
async fn choices_in(conn: impl PgExecutor<'_>, user: Uuid) -> Result<Choices, StoreError> {
    // O primeiro campo diz o que a linha é; a nota leva o escopo.
    let rows: Vec<(Option<String>, String, String)> = sqlx::query_as(
        "select null as scope, key, value::text as value from seal_limits where user_id = $1
         union all
         select scope, key, grade from seal_grades where user_id = $1",
    )
    .bind(user)
    .fetch_all(conn)
    .await?;
    let mut limits: Vec<(LimitKey, Decimal)> = Vec::new();
    let mut grades: Vec<(GradeScope, String, Grade)> = Vec::new();
    // Limite, escopo ou nota que este binário não conhece (de uma versão mais
    // nova) fica de fora: vale o padrão dele.
    for (scope, key, value) in rows {
        match scope {
            None => limits.extend(LimitKey::parse(&key).zip(value.parse().ok())),
            Some(scope) => {
                if let Some((scope, grade)) = GradeScope::parse(&scope).zip(Grade::parse(&value)) {
                    grades.push((scope, key, grade));
                }
            }
        }
    }
    Ok(Choices {
        limits: Limits::stored(limits),
        grades: Grades::stored(grades),
    })
}

/// Grava as chaves de `keys` como estão em `choices`: a que tem valor vira
/// linha, a que não tem perde a dela.
async fn write_choices(
    conn: &mut PgConnection,
    user: Uuid,
    choices: &Choices,
    keys: &[SealKey],
) -> Result<(), StoreError> {
    let limits: Vec<LimitKey> = keys
        .iter()
        .filter_map(|key| match key {
            SealKey::Limit(key) => Some(*key),
            SealKey::Grade(..) => None,
        })
        .collect();
    let names: Vec<&str> = limits.iter().map(|k| k.as_str()).collect();
    let values: Vec<Option<Decimal>> = limits.iter().map(|k| choices.limits.custom(*k)).collect();
    let grades: Vec<(&'static str, &str, Option<&'static str>)> = keys
        .iter()
        .filter_map(|key| match key {
            SealKey::Limit(_) => None,
            SealKey::Grade(scope, key) => Some((
                scope.as_str(),
                key.as_str(),
                choices.grades.get(*scope, key).map(Grade::as_str),
            )),
        })
        .collect();
    let scopes: Vec<&str> = grades.iter().map(|g| g.0).collect();
    let grade_keys: Vec<&str> = grades.iter().map(|g| g.1).collect();
    let grade_values: Vec<Option<&str>> = grades.iter().map(|g| g.2).collect();
    sqlx::query("delete from seal_limits where user_id = $1 and key = any($2)")
        .bind(user)
        .bind(&names)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "insert into seal_limits (user_id, key, value)
         select $1, key, value from unnest($2::text[], $3::numeric[]) as l (key, value)
          where value is not null",
    )
    .bind(user)
    .bind(&names)
    .bind(&values)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "delete from seal_grades g using unnest($2::text[], $3::text[]) as k (scope, key)
          where g.user_id = $1 and g.scope = k.scope and g.key = k.key",
    )
    .bind(user)
    .bind(&scopes)
    .bind(&grade_keys)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "insert into seal_grades (user_id, scope, key, grade)
         select $1, scope, key, grade
           from unnest($2::text[], $3::text[], $4::text[]) as g (scope, key, grade)
          where grade is not null",
    )
    .bind(user)
    .bind(&scopes)
    .bind(&grade_keys)
    .bind(&grade_values)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Os valores de hoje das chaves de `shape`, no formato do desfazer. `None`: há
/// chave que este binário não conhece.
pub(super) async fn seal_values_in(
    conn: &mut PgConnection,
    user: Uuid,
    shape: &Value,
) -> Result<Option<Value>, StoreError> {
    let Some(keys) = shape.as_object().and_then(|o| {
        o.keys()
            .map(|k| SealKey::parse(k))
            .collect::<Option<Vec<_>>>()
    }) else {
        return Ok(None);
    };
    let choices = choices_in(conn, user).await?;
    Ok(Some(picked(&choices, &keys)))
}

/// O pedido que volta aos `values` guardados. `None`: não se leem.
fn restoring(values: &Value) -> Option<SealPatch> {
    let mut patch = SealPatch::default();
    for (key, value) in values.as_object()? {
        let text = match value {
            Value::Null => None,
            Value::String(text) => Some(text.as_str()),
            _ => return None,
        };
        match SealKey::parse(key)? {
            SealKey::Limit(key) => {
                let value = text.map(str::parse::<Decimal>).transpose().ok()?;
                patch.limits.push((key, value));
            }
            SealKey::Grade(scope, key) => {
                let grade = match text {
                    None => None,
                    Some(text) => Some(Grade::parse(text)?),
                };
                patch.grades.push((scope, key, grade));
            }
        }
    }
    Some(patch)
}

/// Grava de volta os limites e as notas de `values`, sem conferir o catálogo (o
/// segmento pode ter saído dele). `false`: os valores não se leem, ou o limite
/// de antes ficaria invertido com o outro do critério, mudado depois.
pub(super) async fn restore_seal_in(
    conn: &mut PgConnection,
    user: Uuid,
    values: &Value,
) -> Result<bool, StoreError> {
    let Some(patch) = restoring(values) else {
        return Ok(false);
    };
    let Ok(after) = patch.over(&choices_in(&mut *conn, user).await?) else {
        return Ok(false);
    };
    write_choices(conn, user, &after, &patch.keys()).await?;
    Ok(true)
}

impl Store {
    /// Os limites e as notas da pessoa.
    pub async fn seal_choices(&self, user: Uuid) -> Result<Choices, StoreError> {
        choices_in(&self.pool, user).await
    }

    /// Muda os limites e as notas de `patch` (as chaves das notas já conferidas
    /// na API) e, com `change` (a ação de um assistente), grava o histórico na
    /// mesma transação, só das chaves que mudaram. Devolve as escolhas de agora
    /// e se algo mudou (`false`: nada se gravou), ou o limite que não vale. O
    /// pedido vale inteiro ou não vale.
    pub async fn change_seal(
        &self,
        user: Uuid,
        patch: &SealPatch,
        change: Option<&NewChange<'_>>,
    ) -> Result<Result<(Choices, bool), LimitError>, StoreError> {
        let mut tx = self.pool.begin().await?;
        lock_user(&mut tx, user).await?;
        let before = choices_in(&mut *tx, user).await?;
        let after = match patch.over(&before) {
            Ok(after) => after,
            Err(error) => return Ok(Err(error)),
        };
        let moved: Vec<SealKey> = patch
            .keys()
            .into_iter()
            .filter(|key| key.value(&before) != key.value(&after))
            .collect();
        if moved.is_empty() {
            return Ok(Ok((after, false)));
        }
        write_choices(&mut tx, user, &after, &moved).await?;
        if let Some(change) = change {
            let (was, now) = (picked(&before, &moved), picked(&after, &moved));
            record_values(&mut tx, change, was, now).await?;
        }
        tx.commit().await?;
        Ok(Ok((after, true)))
    }

    /// Os fatos dos símbolos dados; quem não foi calculado fica de fora.
    pub async fn seal_facts(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<String, StoredFacts>, StoreError> {
        let rows: Vec<FactsRow> =
            sqlx::query_as(concat!(facts_select!(), "where f.symbol = any($1)"))
                .bind(symbols)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(FactsRow::stored).collect())
    }

    /// Dos símbolos dados, os que a próxima rodada vai calcular: os do
    /// Rastreador e as ações e FIIs das carteiras de `user`.
    pub async fn seal_awaited(
        &self,
        user: Uuid,
        symbols: &[String],
    ) -> Result<Vec<String>, StoreError> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "select symbol from market_screen where symbol = any($2)
             union
             select symbol from assets
              where user_id = $1 and asset_class in ('br_stocks', 'br_reits')
                and symbol = any($2)",
        )
        .bind(user)
        .bind(symbols)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(symbol,)| symbol).collect())
    }

    /// Os papéis que têm selo, com o setor, o segmento, a liquidez e a conta da
    /// nota calculada: o catálogo das notas.
    pub async fn seal_catalog_papers(&self) -> Result<Vec<CatalogPaper>, StoreError> {
        type Row = (
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<Decimal>,
            Option<String>,
        );
        let rows: Vec<Row> = sqlx::query_as(
            "select f.symbol, f.kind, f.sector, f.subsector, f.segment, m.liquidity,
                    (f.facts->'stability')::text
               from seal_facts f
               left join market_screen m on m.symbol = f.symbol
              where f.reason is null and f.kind is not null
              order by f.symbol",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(
                |(symbol, kind, sector, subsector, segment, liquidity, stability)| {
                    Some(CatalogPaper {
                        symbol,
                        kind: SealKind::parse(&kind)?,
                        class: Classification {
                            sector,
                            subsector,
                            segment,
                        },
                        liquidity,
                        stability: stability.and_then(|text| serde_json::from_str(&text).ok()),
                    })
                },
            )
            .collect())
    }

    /// Grava os fatos de um lote, com a hora da rodada.
    pub async fn save_seal_facts(
        &self,
        papers: &BTreeMap<String, PaperFacts>,
        at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let symbols: Vec<&str> = papers.keys().map(String::as_str).collect();
        let column = |pick: fn(&PaperFacts) -> Option<&str>| -> Vec<Option<&str>> {
            papers.values().map(pick).collect()
        };
        let kinds = column(|f| f.kind().map(SealKind::as_str));
        let reasons = column(reason);
        let sectors = column(|f| f.class.sector.as_deref());
        let subsectors = column(|f| f.class.subsector.as_deref());
        let segments = column(|f| f.class.segment.as_deref());
        let facts: Vec<String> = papers.values().map(figures_json).collect();
        sqlx::query(
            "insert into seal_facts
                    (symbol, kind, reason, sector, subsector, segment, facts, computed_at)
             select symbol, kind, reason, sector, subsector, segment, facts::jsonb, $8
               from unnest($1::text[], $2::text[], $3::text[], $4::text[], $5::text[],
                           $6::text[], $7::text[])
                    as f (symbol, kind, reason, sector, subsector, segment, facts)
             on conflict (symbol) do update set
                kind = excluded.kind, reason = excluded.reason, sector = excluded.sector,
                subsector = excluded.subsector, segment = excluded.segment,
                facts = excluded.facts, computed_at = excluded.computed_at",
        )
        .bind(&symbols)
        .bind(&kinds)
        .bind(&reasons)
        .bind(&sectors)
        .bind(&subsectors)
        .bind(&segments)
        .bind(&facts)
        .bind(at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Tira os fatos que a rodada de `at` não regravou: papéis que saíram do
    /// Rastreador e das carteiras.
    pub async fn prune_seal_facts(&self, at: OffsetDateTime) -> Result<u64, StoreError> {
        let done = sqlx::query("delete from seal_facts where computed_at < $1")
            .bind(at)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected())
    }

    /// As ações e units da série histórica da B3: o nível de governança e o
    /// primeiro pregão.
    pub async fn seal_listed_papers(&self) -> Result<Vec<ListedPaper>, StoreError> {
        type Row = (String, String, String, String, Date, Date);
        let rows: Vec<Row> = sqlx::query_as(
            "select isin, issuer, symbol, specification, first_date, last_date
               from b3_history_assets where kind in ('stock', 'unit')
              order by last_date, isin",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(isin, issuer, symbol, specification, first_date, last_date)| ListedPaper {
                    isin,
                    issuer,
                    symbol,
                    specification,
                    first_date,
                    last_date,
                },
            )
            .collect())
    }

    /// As datas de início que cada companhia (CNPJ só com os dígitos) declara no
    /// Formulário Cadastral.
    pub async fn declared_listing_dates(
        &self,
        cnpjs: &[String],
    ) -> Result<HashMap<String, Vec<Date>>, StoreError> {
        let rows: Vec<(String, Option<Date>, Option<Date>)> = sqlx::query_as(
            "select cnpj, trading_since, listed_since from cvm_tickers
              where cnpj = any($1) and (trading_since is not null or listed_since is not null)",
        )
        .bind(cnpjs)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, Vec<Date>> = HashMap::new();
        for (cnpj, trading, listed) in rows {
            out.entry(cnpj)
                .or_default()
                .extend([trading, listed].into_iter().flatten());
        }
        Ok(out)
    }

    /// Uma impressão do dado que os fatos leem: o pregão da tabela do
    /// Rastreador, os balanços, o cadastro, o formulário cadastral, os informes
    /// dos fundos, a classificação setorial, o nível de governança e o primeiro
    /// pregão da série da B3, os papéis das carteiras, as leituras do tag along
    /// (o declarado, o informe de governança e a carteira do ITAG) e o resultado da
    /// operação de todas as companhias (só anda quando uma linha muda).
    pub async fn seal_fingerprint(&self) -> Result<String, StoreError> {
        let (print,): (Option<String>,) = sqlx::query_as(
            "select concat_ws('|',
                (select session::text from market_screen_runs),
                (select concat_ws('/', max(fetched_at), count(*)) from cvm_filings),
                (select max(updated_at)::text from cvm_companies),
                (select concat_ws('/', max(updated_at), count(*), count(trading_since),
                                  count(listed_since)) from cvm_tickers),
                (select concat_ws('/', max(updated_at), count(debt_reference_date))
                   from cvm_funds),
                (select max(updated_at)::text from cvm_fund_vacancy),
                (select max(updated_at)::text from cvm_fund_quarters),
                (select concat_ws('/', max(updated_at), count(*)) from sector_reference),
                (select md5(string_agg(concat_ws(',', isin, symbol, first_date,
                            coalesce(substring(specification from '\\m(NM|N1|N2)\\M'), '-')),
                            ';' order by isin))
                   from b3_history_assets where kind in ('stock', 'unit')),
                (select count(*)::text from b3_history_years where status = 'loaded'),
                (select md5(string_agg(distinct symbol, ',' order by symbol)) from assets
                  where asset_class in ('br_stocks', 'br_reits')),
                (select count(*)::text from etf_b3_listing),
                (select concat_ws('/', max(updated_at), count(*)) from cvm_declared_tag_along),
                (select concat_ws('/', max(updated_at), count(*)) from cvm_governance_answers),
                (select concat_ws('/', max(updated_at), count(*)) from cvm_operating_results),
                (select string_agg(concat_ws('/', index_code, listed_on,
                                             md5(array_to_string(symbols, ','))),
                                   ',' order by index_code)
                   from b3_index_portfolios where listed_on is not null))",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(print.unwrap_or_default())
    }

    /// A última rodada dos fatos.
    pub async fn seal_run(&self) -> Result<SealRun, StoreError> {
        let row: Option<SealRunRow> =
            sqlx::query_as("select fingerprint, computed_at, symbols, duration_ms from seal_runs")
                .fetch_optional(&self.pool)
                .await?;
        Ok(seal_run(row))
    }

    /// Reserva a rodada para esta réplica até `now + claim_for`, e devolve a
    /// última como estava ao reservar. `None`: outra réplica está com ela.
    /// Reserva por linha, não advisory lock de sessão: nenhuma conexão fica
    /// presa durante a rodada.
    pub async fn claim_seal_run(
        &self,
        now: OffsetDateTime,
        claim_for: time::Duration,
    ) -> Result<Option<SealRun>, StoreError> {
        let row: Option<SealRunRow> = sqlx::query_as(
            "insert into seal_runs (id, claimed_until) values (true, $2)
             on conflict (id) do update set claimed_until = excluded.claimed_until
              where seal_runs.claimed_until is null or seal_runs.claimed_until <= $1
             returning fingerprint, computed_at, symbols, duration_ms",
        )
        .bind(now)
        .bind(now + claim_for)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| seal_run(Some(r))))
    }

    /// Grava a rodada que terminou e solta a reserva.
    pub async fn finish_seal_run(&self, run: &SealRun) -> Result<(), StoreError> {
        sqlx::query(
            "update seal_runs
                set fingerprint = $1, computed_at = $2, symbols = $3, duration_ms = $4,
                    claimed_until = null",
        )
        .bind(&run.fingerprint)
        .bind(run.computed_at)
        .bind(run.symbols)
        .bind(run.duration_ms)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Solta a reserva sem gravar a rodada (não precisou, ou falhou).
    pub async fn release_seal_run(&self) -> Result<(), StoreError> {
        sqlx::query("update seal_runs set claimed_until = null")
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
