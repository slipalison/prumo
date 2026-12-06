//! O cache das respostas automáticas (`auto_answers`, dado de mercado, igual
//! para todo mundo) e o histórico de cada vez que uma resposta mudou
//! (`auto_answer_changes`). Quem enche é a tarefa de `crate::auto_answers`; a
//! nota só lê. A regra está em `domain::auto_answers`; o método, em
//! `docs/respostas-automaticas.md`.

use std::collections::HashMap;

use time::{Date, OffsetDateTime};
use uuid::Uuid;

use rust_decimal::Decimal;

use super::{Store, StoreError};
use crate::domain::asset_class::{AssetClass, Checklist};
use crate::domain::auto_answers::{rule_for_prompt, AutoRule, Outcome, PropertyReport, TypeYield};

/// Uma resposta guardada.
#[derive(Debug, Clone, PartialEq)]
pub struct CachedAnswer {
    pub rule: AutoRule,
    pub symbol: String,
    pub answer: Option<bool>,
    /// A evidência como a API devolve (`domain::auto_answers::Evidence`).
    pub evidence: serde_json::Value,
    pub computed_at: OffsetDateTime,
    pub answer_since: OffsetDateTime,
}

/// A última rodada das respostas do universo (`universe_answer_runs`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UniverseRun {
    /// A impressão do dado com que ela rodou.
    pub fingerprint: Option<String>,
    pub computed_at: Option<OffsetDateTime>,
    pub symbols: i32,
    pub changed: i32,
    pub duration_ms: i64,
}

type UniverseRunRow = (Option<String>, Option<OffsetDateTime>, i32, i32, i64);

fn universe_run(row: Option<UniverseRunRow>) -> UniverseRun {
    row.map(
        |(fingerprint, computed_at, symbols, changed, duration_ms)| UniverseRun {
            fingerprint,
            computed_at,
            symbols,
            changed,
            duration_ms,
        },
    )
    .unwrap_or_default()
}

/// Uma vez em que a resposta de uma regra para um ativo mudou.
#[derive(Debug, Clone, PartialEq)]
pub struct AnswerChange {
    pub id: Uuid,
    pub rule: AutoRule,
    pub symbol: String,
    pub previous: Option<bool>,
    pub answer: Option<bool>,
    pub previous_evidence: serde_json::Value,
    pub evidence: serde_json::Value,
    pub changed_at: OffsetDateTime,
}

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or(serde_json::Value::Null)
}

type CachedRow = (
    String,
    String,
    Option<bool>,
    String,
    OffsetDateTime,
    OffsetDateTime,
);

type ChangeRow = (
    Uuid,
    String,
    String,
    Option<bool>,
    Option<bool>,
    String,
    String,
    OffsetDateTime,
);

impl Store {
    /// As ações e os FIIs da B3 que estão em alguma carteira, de qualquer
    /// pessoa: quem o cache calcula hoje. (O rastreador pode pôr o universo
    /// inteiro aqui depois: o cache é por símbolo, não por carteira.)
    pub async fn auto_answer_subjects(&self) -> Result<Vec<(String, AssetClass)>, StoreError> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "select distinct symbol, asset_class from assets
              where asset_class in ('br_stocks', 'br_reits')
                and symbol ~ '^[A-Z0-9]{4,12}$'
              order by symbol",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(symbol, class)| AssetClass::parse(&class).map(|c| (symbol, c)))
            .collect())
    }

    /// O fechamento (nulo quando só o fracionário negociou) e o volume em reais
    /// de um papel do universo em cada pregão da COTAHIST de `from` a `to`, do
    /// mais velho para o mais novo.
    pub async fn market_trading(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<(Date, Option<Decimal>, Decimal)>, StoreError> {
        let rows: Vec<(Date, Option<Decimal>, Decimal)> = sqlx::query_as(
            "select trade_date, close, traded_value from market_quotes
              where symbol = $1 and trade_date between $2 and $3
              order by trade_date",
        )
        .bind(symbol)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(d, c, v)| (d, c.map(|c| c.normalize()), v.normalize()))
            .collect())
    }

    /// As respostas guardadas dos símbolos, por (símbolo, regra). Regra que
    /// este binário não conhece fica de fora.
    pub async fn auto_answers_for(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<(String, AutoRule), CachedAnswer>, StoreError> {
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<CachedRow> = sqlx::query_as(
            "select rule, symbol, answer, evidence::text, computed_at, answer_since
               from auto_answers where symbol = any($1)",
        )
        .bind(symbols)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(
                |(rule, symbol, answer, evidence, computed_at, answer_since)| {
                    let rule = AutoRule::parse(&rule)?;
                    Some((
                        (symbol.clone(), rule),
                        CachedAnswer {
                            rule,
                            symbol,
                            answer,
                            evidence: json(&evidence),
                            computed_at,
                            answer_since,
                        },
                    ))
                },
            )
            .collect())
    }

    /// Grava as respostas de um símbolo. A resposta que mudou (Sim → Não,
    /// branco → Sim…) vai para o histórico com o dado de antes e o de agora; a
    /// primeira resposta de uma regra não é mudança. Devolve quantas mudaram.
    pub async fn save_auto_answers(
        &self,
        symbol: &str,
        outcomes: &[(AutoRule, Outcome)],
        now: OffsetDateTime,
    ) -> Result<usize, StoreError> {
        let mut tx = self.pool.begin().await?;
        let existing: Vec<(String, Option<bool>, String)> = sqlx::query_as(
            "select rule, answer, evidence::text from auto_answers
              where symbol = $1 for update",
        )
        .bind(symbol)
        .fetch_all(&mut *tx)
        .await?;
        let existing: HashMap<String, (Option<bool>, String)> = existing
            .into_iter()
            .map(|(rule, answer, evidence)| (rule, (answer, evidence)))
            .collect();
        let mut changed = 0;
        for (rule, outcome) in outcomes {
            let evidence = serde_json::to_string(&outcome.evidence)
                .map_err(|e| StoreError::Invalid(e.to_string()))?;
            let before = existing.get(rule.code());
            let moved = before.is_some_and(|(answer, _)| *answer != outcome.answer);
            if let (true, Some((previous, previous_evidence))) = (moved, before) {
                sqlx::query(
                    "insert into auto_answer_changes
                        (id, rule, symbol, previous, answer, previous_evidence, evidence, changed_at)
                     values ($1, $2, $3, $4, $5, $6::jsonb, $7::jsonb, $8)",
                )
                .bind(Uuid::new_v4())
                .bind(rule.code())
                .bind(symbol)
                .bind(previous)
                .bind(outcome.answer)
                .bind(previous_evidence)
                .bind(&evidence)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                changed += 1;
            }
            sqlx::query(
                "insert into auto_answers (rule, symbol, answer, evidence, computed_at, answer_since)
                 values ($1, $2, $3, $4::jsonb, $5, $5)
                 on conflict (rule, symbol) do update set
                    answer = excluded.answer,
                    evidence = excluded.evidence,
                    computed_at = excluded.computed_at,
                    answer_since = case when auto_answers.answer is not distinct from excluded.answer
                                        then auto_answers.answer_since
                                        else excluded.answer_since end",
            )
            .bind(rule.code())
            .bind(symbol)
            .bind(outcome.answer)
            .bind(&evidence)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(changed)
    }

    /// As mudanças das respostas dos símbolos desde `since`, da mais nova para
    /// a mais velha.
    pub async fn auto_answer_changes(
        &self,
        symbols: &[String],
        since: OffsetDateTime,
    ) -> Result<Vec<AnswerChange>, StoreError> {
        if symbols.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<ChangeRow> = sqlx::query_as(
            "select id, rule, symbol, previous, answer, previous_evidence::text, evidence::text,
                    changed_at
               from auto_answer_changes
              where symbol = any($1) and changed_at >= $2
              order by changed_at desc, id",
        )
        .bind(symbols)
        .bind(since)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(
                |(id, rule, symbol, previous, answer, previous_evidence, evidence, changed_at)| {
                    Some(AnswerChange {
                        id,
                        rule: AutoRule::parse(&rule)?,
                        symbol,
                        previous,
                        answer,
                        previous_evidence: json(&previous_evidence),
                        evidence: json(&evidence),
                        changed_at,
                    })
                },
            )
            .collect())
    }

    /// Apaga o histórico mais velho que `before`.
    pub async fn prune_auto_answer_changes(
        &self,
        before: OffsetDateTime,
    ) -> Result<u64, StoreError> {
        let done = sqlx::query("delete from auto_answer_changes where changed_at < $1")
            .bind(before)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected())
    }

    /// Uma impressão do dado que as regras leem: muda quando chega balanço
    /// novo ou reapresentado, cadastro, provento, informe de FII, imóvel ou
    /// pregão novo. `quote_symbols`: os símbolos do provedor (`KNRI11.SA`) dos
    /// ativos do cache, para o pregão olhar só eles.
    pub async fn auto_answer_fingerprint(
        &self,
        quote_symbols: &[String],
    ) -> Result<String, StoreError> {
        let (print,): (Option<String>,) = sqlx::query_as(
            "select concat_ws('|',
                (select max(fetched_at)::text from cvm_filings),
                (select count(*)::text from cvm_filings),
                (select max(updated_at)::text from cvm_companies),
                (select max(fetched_at)::text from dividend_fetches where symbol = any($1)),
                (select count(*)::text from dividend_history where symbol = any($1)),
                (select max(updated_at)::text from cvm_funds),
                (select max(updated_at)::text from cvm_fund_vacancy),
                (select max(updated_at)::text from cvm_fund_quarters),
                (select max(date)::text from price_history where symbol = any($1)))",
        )
        .bind(quote_symbols)
        .fetch_one(&self.pool)
        .await?;
        Ok(print.unwrap_or_default())
    }

    /// A última rodada das respostas do universo.
    pub async fn universe_answer_run(&self) -> Result<UniverseRun, StoreError> {
        let row: Option<UniverseRunRow> = sqlx::query_as(
            "select fingerprint, computed_at, symbols, changed, duration_ms
               from universe_answer_runs",
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(universe_run(row))
    }

    /// Reserva a rodada das respostas do universo para esta réplica até
    /// `now + claim_for`, e devolve a última rodada como estava ao reservar.
    /// `None`: outra réplica está com ela. Reserva por linha, não advisory
    /// lock de sessão: nenhuma conexão fica presa durante a rodada.
    pub async fn claim_universe_answers(
        &self,
        now: OffsetDateTime,
        claim_for: time::Duration,
    ) -> Result<Option<UniverseRun>, StoreError> {
        let row: Option<UniverseRunRow> = sqlx::query_as(
            "insert into universe_answer_runs (id, claimed_until) values (true, $2)
             on conflict (id) do update set claimed_until = excluded.claimed_until
              where universe_answer_runs.claimed_until is null
                 or universe_answer_runs.claimed_until <= $1
             returning fingerprint, computed_at, symbols, changed, duration_ms",
        )
        .bind(now)
        .bind(now + claim_for)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| universe_run(Some(r))))
    }

    /// Grava a rodada que terminou e solta a reserva.
    pub async fn finish_universe_answers(&self, run: &UniverseRun) -> Result<(), StoreError> {
        sqlx::query(
            "update universe_answer_runs
                set fingerprint = $1, computed_at = $2, symbols = $3, changed = $4,
                    duration_ms = $5, claimed_until = null",
        )
        .bind(&run.fingerprint)
        .bind(run.computed_at)
        .bind(run.symbols)
        .bind(run.changed)
        .bind(run.duration_ms)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Solta a reserva sem gravar a rodada (não precisou, ou falhou).
    pub async fn release_universe_answers(&self) -> Result<(), StoreError> {
        sqlx::query("update universe_answer_runs set claimed_until = null")
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Uma impressão do dado que as respostas do universo leem: o pregão da
    /// tabela do rastreador (uma vez por pregão), os balanços, o cadastro e
    /// os informes da CVM, e o dado dos ETFs da B3 (CNPJ, registro, carteira,
    /// balancete: `Store::etf_universe_fingerprint`), quando chega dado novo.
    /// O histórico de proventos do Yahoo, que muda toda hora na rodada
    /// semanal, entra no pregão seguinte, sem disparar uma rodada a cada
    /// leitura.
    pub async fn universe_answer_fingerprint(&self) -> Result<String, StoreError> {
        let etf = self.etf_universe_fingerprint().await?;
        let (print,): (Option<String>,) = sqlx::query_as(
            "select concat_ws('|',
                (select session::text from market_screen_runs),
                (select max(fetched_at)::text from cvm_filings),
                (select count(*)::text from cvm_filings),
                (select max(updated_at)::text from cvm_companies),
                (select max(updated_at)::text from cvm_funds),
                (select max(updated_at)::text from cvm_fund_vacancy),
                (select max(updated_at)::text from cvm_fund_quarters))",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(format!("{}|{etf}", print.unwrap_or_default()))
    }

    /// Os imóveis do informe trimestral mais novo de cada fundo: quantos (sem
    /// terreno) e a maior parte da receita que um imóvel para renda declara
    /// (só partes de 0 a 1: há preenchimento errado no arquivo).
    pub async fn fund_property_reports(
        &self,
        cnpjs: &[String],
    ) -> Result<HashMap<String, PropertyReport>, StoreError> {
        if cnpjs.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(String, Date, i64, Option<Decimal>)> = sqlx::query_as(
            "select q.cnpj, q.reference_date,
                    (select count(*) from cvm_fund_properties p
                      where p.cnpj = q.cnpj and p.reference_date = q.reference_date
                        and p.kind <> 'land'),
                    (select max(p.revenue_share) from cvm_fund_properties p
                      where p.cnpj = q.cnpj and p.reference_date = q.reference_date
                        and p.kind in ('rental', 'rental_construction')
                        and p.revenue_share between 0 and 1)
               from cvm_fund_quarters q
              where q.cnpj = any($1)
                and q.reference_date = (select max(reference_date) from cvm_fund_quarters o
                                         where o.cnpj = q.cnpj)",
        )
        .bind(cnpjs)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(cnpj, reference, count, share)| {
                (
                    cnpj,
                    PropertyReport {
                        count: u32::try_from(count).unwrap_or(0),
                        top_revenue_share: share.map(|s| s.normalize()),
                        reference,
                    },
                )
            })
            .collect())
    }

    /// O DY de 12 meses de um FII no rastreador (`market_screen`) e o dos
    /// fundos do mesmo tipo pelo balanço (o `sector` do fundo no rastreador:
    /// tijolo, papel, híbrido, fundo de fundos). `None`: o fundo não está no
    /// universo ou não tem tipo.
    pub async fn fund_type_yield(&self, symbol: &str) -> Result<Option<TypeYield>, StoreError> {
        let own: Option<(Option<String>, Option<Decimal>)> = sqlx::query_as(
            "select sector, dividend_yield from market_screen where symbol = $1 and kind = 'fund'",
        )
        .bind(symbol)
        .fetch_optional(&self.pool)
        .await?;
        let Some((Some(fund_type), dividend_yield)) = own else {
            return Ok(None);
        };
        if crate::domain::sector::FundType::from_label(&fund_type).is_none() {
            return Ok(None);
        }
        let group: Vec<(Decimal,)> = sqlx::query_as(
            "select dividend_yield from market_screen
              where kind = 'fund' and sector = $1 and dividend_yield is not null",
        )
        .bind(&fund_type)
        .fetch_all(&self.pool)
        .await?;
        Ok(Some(TypeYield {
            fund_type,
            dividend_yield: dividend_yield.map(|d| d.normalize()),
            group: group.into_iter().map(|(d,)| d.normalize()).collect(),
        }))
    }

    /// Liga, uma vez, as perguntas que ainda não passaram pela ligação
    /// automática (as que já existiam antes da 0047, ou criadas por uma versão
    /// anterior): a regra pelo texto (`rule_for_prompt`), e a pergunta fica
    /// revista. Regra já escolhida não é trocada. A pergunta de um checklist
    /// que este binário não conhece fica para a versão que o conhece. Devolve
    /// quantas ganharam regra.
    pub async fn link_unreviewed_questions(&self) -> Result<usize, StoreError> {
        let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
            "select id, checklist, prompt from checklist_questions
              where not auto_rule_reviewed and checklist = any($1)",
        )
        .bind(Checklist::ALL.map(Checklist::as_str).to_vec())
        .fetch_all(&self.pool)
        .await?;
        let mut linked = 0;
        for (id, checklist, prompt) in rows {
            let rule = Checklist::parse(&checklist).and_then(|c| rule_for_prompt(c, &prompt));
            linked += usize::from(rule.is_some());
            sqlx::query(
                "update checklist_questions
                    set auto_rule = coalesce(auto_rule, $2), auto_rule_reviewed = true
                  where id = $1 and not auto_rule_reviewed",
            )
            .bind(id)
            .bind(rule.map(AutoRule::code))
            .execute(&self.pool)
            .await?;
        }
        Ok(linked)
    }

    /// Apaga as respostas da pessoa nas perguntas dadas (o lote de "usar o
    /// dado": a automática passa a valer). Só ativos e perguntas dela.
    pub async fn clear_answers(
        &self,
        user: Uuid,
        pairs: &[(Uuid, Uuid)],
    ) -> Result<u64, StoreError> {
        if pairs.is_empty() {
            return Ok(0);
        }
        let assets: Vec<Uuid> = pairs.iter().map(|(a, _)| *a).collect();
        let questions: Vec<Uuid> = pairs.iter().map(|(_, q)| *q).collect();
        let done = sqlx::query(
            "delete from asset_answers a
              using unnest($2::uuid[], $3::uuid[]) as p (asset_id, question_id),
                    assets s, checklist_questions q
              where a.asset_id = p.asset_id and a.question_id = p.question_id
                and s.id = a.asset_id and s.user_id = $1
                and q.id = a.question_id and q.user_id = $1",
        )
        .bind(user)
        .bind(&assets)
        .bind(&questions)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected())
    }
}
