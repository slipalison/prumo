//! A importação da B3 no Postgres: a foto do livro que o plano confronta e a
//! gravação do plano, tudo ou nada.
//!
//! O extrato é do CPF inteiro; cada corretora vai para uma carteira
//! (`domain::b3_institutions`), e cada carteira tem o próprio livro e o
//! próprio plano. A gravação roda numa transação só para todas as carteiras
//! do envio: segura um advisory lock por carteira (`b3_import:{carteira}`; a
//! carteira 1 tem a chave de antes, a da pessoa) — duas importações na mesma
//! carteira entram uma de cada vez —, trava os ativos delas (`for update`, o
//! mesmo lock do livro de lançamentos), lê os livros, refaz os planos **ali
//! dentro** (quem chama confere o `digest`) e grava, com as ligações de
//! corretora que a pessoa pediu para lembrar. Qualquer erro — o livro recusar
//! um lançamento, um ativo repetido, o banco — desfaz tudo.
//!
//! A série de desempenho não é tocada aqui: os gatilhos da migração 0013
//! marcam a série da pessoa como suja desde a data mais antiga que a gravação
//! escreveu ou apagou (lançamento ou provento), e a tarefa em segundo plano
//! refaz a série inteira dali em diante.
//!
//! Pelo assistente (MCP, `commit_b3_import`), a mesma gravação anota cada
//! linha que escreve, apaga ou troca ([`Journal`]) e grava, na mesma
//! transação, a ação no histórico (`assistant_changes::imports`), que o
//! "Desfazer" usa para voltar exatamente ao antes.
//!
//! Nada daqui escreve conteúdo no log.

use std::collections::{BTreeMap, HashSet};

use rust_decimal::Decimal;
use sqlx::{FromRow, PgConnection, Postgres, Transaction as DbTransaction};
use time::Date;
use uuid::Uuid;

use super::assistant_changes::{imports as history, NewChange};
use super::ledger::{self, NewTransaction, Source, TransactionFields};
use super::{decode_error, insert_asset_row, Asset, NewAsset, Store, StoreError};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::b3_plan::{
    AssetAction, AssetPlan, Book, BookAsset, BookEntry, BookIncome, IncomeWrite, Plan,
};
use crate::domain::income::IncomeKind;
use crate::domain::ledger::{Entry, Kind};
use crate::domain::portfolio::PortfolioId;

/// Um ativo que a importação criou: para buscar cotação e histórico de
/// dividendos em segundo plano depois de gravar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedAsset {
    pub id: Uuid,
    pub market: Market,
    pub symbol: Option<String>,
}

/// Os planos gravados, um por carteira.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub plans: Vec<(PortfolioId, Plan)>,
    pub created: Vec<CreatedAsset>,
    /// A ação do histórico (só pelo assistente, e só se a gravação mudou
    /// alguma coisa).
    pub change_id: Option<Uuid>,
}

/// O que a gravação fez, linha a linha, para o histórico do assistente: os
/// ids do que ela criou e trocou e as linhas inteiras do que ela apagou ou
/// trocou, como estavam (`to_jsonb`, texto do banco: número não passa por
/// ponto flutuante). Só se anota com histórico.
#[derive(Debug, Default)]
pub(crate) struct Journal {
    /// Os lançamentos novos.
    pub inserted: Vec<Uuid>,
    /// Os lançamentos digitados que ganharam o `external_ref`.
    pub adopted: Vec<Uuid>,
    /// Os saldos iniciais e ajustes apagados (o saldo inicial novo os substitui).
    pub deleted: Vec<Uuid>,
    pub deleted_rows: Vec<String>,
    /// Os proventos novos.
    pub income_inserted: Vec<Uuid>,
    /// Os proventos trocados (provisionado ou automático virou o do extrato).
    pub income_replaced: Vec<Uuid>,
    pub income_rows: Vec<String>,
}

impl Journal {
    /// Nada escrito, apagado nem trocado.
    pub fn is_empty(&self) -> bool {
        self.inserted.is_empty()
            && self.adopted.is_empty()
            && self.deleted.is_empty()
            && self.income_inserted.is_empty()
            && self.income_replaced.is_empty()
    }
}

/// Uma corretora ligada a uma carteira (`portfolio_b3_institutions`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstitutionLink {
    /// A chave da corretora (`domain::b3_institutions::institution_key`).
    pub institution: String,
    pub portfolio_id: PortfolioId,
}

#[derive(FromRow)]
struct AssetRow {
    id: Uuid,
    asset_class: String,
    symbol: Option<String>,
    display_name: String,
    quantity: Decimal,
    listed_on_b3: bool,
    treasury: bool,
}

#[derive(FromRow)]
struct EntryRow {
    id: Uuid,
    asset_id: Uuid,
    seq: i64,
    kind: String,
    trade_date: Date,
    quantity: Decimal,
    unit_price: Option<Decimal>,
    fees: Decimal,
    fx_rate: Option<Decimal>,
    external_ref: Option<String>,
}

#[derive(FromRow)]
struct IncomeRow {
    id: Uuid,
    symbol: Option<String>,
    kind: String,
    pay_date: Date,
    amount_per_unit: Decimal,
    gross: Decimal,
    net: Decimal,
    source: String,
    provisional: bool,
    external_ref: Option<String>,
}

const ASSETS: &str =
    "select id, asset_class, symbol, display_name, quantity, listed_on_b3, treasury
                        from assets where portfolio_id = $1 order by created_at, id";
const ASSETS_LOCKED: &str =
    "select id, asset_class, symbol, display_name, quantity, listed_on_b3, treasury
                               from assets where portfolio_id = $1 order by created_at, id for update";

/// A foto do livro da carteira (os `external_ref` são os da pessoa, de todas
/// as carteiras). Com `lock`, os ativos ficam travados até o fim da transação.
async fn load_book(
    conn: &mut PgConnection,
    user: Uuid,
    portfolio: PortfolioId,
    lock: bool,
) -> Result<Book, StoreError> {
    let assets: Vec<AssetRow> = sqlx::query_as(if lock { ASSETS_LOCKED } else { ASSETS })
        .bind(portfolio.as_uuid())
        .fetch_all(&mut *conn)
        .await?;
    let entries: Vec<EntryRow> = sqlx::query_as(
        "select id, asset_id, seq, kind, trade_date, quantity, unit_price, fees, fx_rate, external_ref
           from transactions where portfolio_id = $1 and asset_id is not null
          order by trade_date, seq",
    )
    .bind(portfolio.as_uuid())
    .fetch_all(&mut *conn)
    .await?;
    let refs: Vec<(String,)> = sqlx::query_as(
        "select external_ref from transactions where user_id = $1 and external_ref is not null",
    )
    .bind(user)
    .fetch_all(&mut *conn)
    .await?;
    let income: Vec<IncomeRow> = sqlx::query_as(
        "select id, symbol, kind, pay_date, amount_per_unit, gross, net, source, provisional, external_ref
           from income_events where portfolio_id = $1 order by pay_date, id",
    )
    .bind(portfolio.as_uuid())
    .fetch_all(&mut *conn)
    .await?;
    let foreign_income: Vec<(String,)> = sqlx::query_as(
        "select external_ref from income_events
          where user_id = $1 and portfolio_id <> $2 and external_ref is not null",
    )
    .bind(user)
    .bind(portfolio.as_uuid())
    .fetch_all(&mut *conn)
    .await?;
    let treasury: Vec<(String,)> =
        sqlx::query_as("select symbol from quotes where symbol like 'TD-%' order by symbol")
            .fetch_all(&mut *conn)
            .await?;
    let (today,): (Date,) = sqlx::query_as("select (now() at time zone 'America/Sao_Paulo')::date")
        .fetch_one(&mut *conn)
        .await?;
    Ok(Book {
        assets: assets
            .into_iter()
            .map(|r| {
                Ok(BookAsset {
                    id: r.id,
                    asset_class: AssetClass::parse(&r.asset_class)
                        .ok_or_else(|| decode_error(&r.asset_class))?,
                    symbol: r.symbol,
                    display_name: r.display_name,
                    quantity: r.quantity.normalize(),
                    listed_on_b3: r.listed_on_b3,
                    treasury: r.treasury,
                })
            })
            .collect::<Result<_, sqlx::Error>>()?,
        entries: entries
            .into_iter()
            .map(|r| {
                Ok(BookEntry {
                    id: r.id,
                    asset_id: r.asset_id,
                    entry: Entry {
                        kind: Kind::parse(&r.kind).ok_or_else(|| decode_error(&r.kind))?,
                        trade_date: r.trade_date,
                        seq: r.seq,
                        quantity: r.quantity.normalize(),
                        unit_price: r.unit_price.map(|p| p.normalize()),
                        fees: r.fees,
                        fx_rate: r.fx_rate.unwrap_or(Decimal::ONE),
                    },
                    external_ref: r.external_ref,
                })
            })
            .collect::<Result<_, sqlx::Error>>()?,
        transaction_refs: refs.into_iter().map(|(r,)| r).collect::<HashSet<_>>(),
        income: income
            .into_iter()
            .map(|r| {
                Ok(BookIncome {
                    id: r.id,
                    symbol: r.symbol,
                    kind: IncomeKind::parse(&r.kind).ok_or_else(|| decode_error(&r.kind))?,
                    pay_date: r.pay_date,
                    amount_per_unit: r.amount_per_unit.normalize(),
                    gross: r.gross,
                    net: r.net,
                    imported: r.source == "b3_import",
                    automatic: r.source == "b3_announcement",
                    provisional: r.provisional,
                    external_ref: r.external_ref,
                })
            })
            .collect::<Result<_, sqlx::Error>>()?,
        foreign_income_refs: foreign_income.into_iter().map(|(r,)| r).collect(),
        treasury_symbols: treasury.into_iter().map(|(s,)| s).collect(),
        today,
    })
}

impl Store {
    /// A foto do livro da carteira para a prévia. Só lê.
    pub async fn b3_book(&self, user: Uuid, portfolio: PortfolioId) -> Result<Book, StoreError> {
        let mut conn = self.pool.acquire().await?;
        load_book(&mut conn, user, portfolio, false).await
    }

    /// Grava a importação nas carteiras `portfolios`. `check` recebe os livros
    /// já travados e devolve os planos a gravar, ou a recusa (`Ok(Err(..))`):
    /// prévia vencida, conflito, classe ou carteira por escolher. `remember`
    /// são as corretoras que viram ligação. Com `history` (o assistente, pelo
    /// MCP), a ação entra no histórico na mesma transação, com o que o
    /// desfazer precisa. Recusa e erro não gravam nada.
    pub async fn commit_b3_import<R>(
        &self,
        user: Uuid,
        portfolios: &[PortfolioId],
        remember: &[InstitutionLink],
        history: Option<&NewChange<'_>>,
        check: impl FnOnce(&BTreeMap<PortfolioId, Book>) -> Result<Vec<(PortfolioId, Plan)>, R>,
    ) -> Result<Result<Applied, R>, StoreError> {
        let mut tx = self.pool.begin().await?;
        let mut targets: Vec<PortfolioId> = portfolios.to_vec();
        targets.sort();
        targets.dedup();
        lock_portfolios(&mut tx, user, &targets).await?;
        let mut books = BTreeMap::new();
        for portfolio in &targets {
            books.insert(
                *portfolio,
                load_book(&mut tx, user, *portfolio, true).await?,
            );
        }
        let plans = match check(&books) {
            Ok(plans) => plans,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let mut journal = history.map(|_| Journal::default());
        let mut created = Vec::new();
        for (portfolio, plan) in &plans {
            if !targets.contains(portfolio) {
                return Err(StoreError::Invalid("carteira fora da importacao".into()));
            }
            for asset in &plan.assets {
                let made = apply_asset(&mut tx, user, *portfolio, asset, journal.as_mut()).await?;
                if let Some(made) = made {
                    created.push(made);
                }
            }
        }
        let links_before = match history {
            Some(_) => Some(history::links_before(&mut tx, user, remember).await?),
            None => None,
        };
        for link in remember {
            upsert_link(&mut tx, user, link).await?;
        }
        let mut change_id = None;
        if let (Some(change), Some(journal), Some(links_before)) = (history, &journal, links_before)
        {
            // Nada mudou (tudo já estava lá): nada a desfazer, nada no histórico.
            if !journal.is_empty() || !created.is_empty() || !remember.is_empty() {
                let written = history::Written {
                    plans: &plans,
                    created: &created,
                    journal,
                    targets: &targets,
                    remember,
                    links_before,
                };
                history::record_import(&mut tx, change, &written).await?;
                change_id = Some(change.id);
            }
        }
        tx.commit().await?;
        Ok(Ok(Applied {
            plans,
            created,
            change_id,
        }))
    }

    /// As corretoras ligadas a uma carteira, pela chave.
    pub async fn b3_institutions(&self, user: Uuid) -> Result<Vec<InstitutionLink>, StoreError> {
        let rows: Vec<(String, Uuid)> = sqlx::query_as(
            "select institution, portfolio_id from portfolio_b3_institutions
              where user_id = $1 order by institution",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(institution, portfolio)| InstitutionLink {
                institution,
                portfolio_id: PortfolioId(portfolio),
            })
            .collect())
    }

    /// Liga (`Some`) ou desliga (`None`) a corretora. Carteira que não é da
    /// pessoa: [`StoreError::Invalid`].
    pub async fn set_b3_institution(
        &self,
        user: Uuid,
        institution: &str,
        portfolio: Option<PortfolioId>,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        match portfolio {
            Some(portfolio_id) => {
                let link = InstitutionLink {
                    institution: institution.to_owned(),
                    portfolio_id,
                };
                upsert_link(&mut tx, user, &link).await?;
            }
            None => {
                sqlx::query(
                    "delete from portfolio_b3_institutions where user_id = $1 and institution = $2",
                )
                .bind(user)
                .bind(institution)
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }
}

/// As travas da importação nas carteiras `targets` (já em ordem, sem
/// repetição): um advisory lock por carteira (`b3_import:{carteira}`) — duas
/// importações, ou a importação e o desfazer dela, entram uma de cada vez — e
/// a rodada dos proventos automáticos espera (a importação pode trocar um
/// automático pelo provento do extrato): a chave da pessoa (a de sempre) e a
/// de cada carteira, em ordem.
pub(super) async fn lock_portfolios(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    targets: &[PortfolioId],
) -> Result<(), StoreError> {
    for portfolio in targets {
        sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(format!("b3_import:{}", portfolio.as_uuid()))
            .execute(&mut **tx)
            .await?;
    }
    let mut income_locks: Vec<String> = targets
        .iter()
        .map(|p| super::income_auto::income_auto_lock(p.as_uuid()))
        .chain([super::income_auto::income_auto_lock(user)])
        .collect();
    income_locks.sort();
    income_locks.dedup();
    for lock in income_locks {
        sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(lock)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

async fn upsert_link(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    link: &InstitutionLink,
) -> Result<(), StoreError> {
    let result = sqlx::query(
        "insert into portfolio_b3_institutions (user_id, institution, portfolio_id)
         values ($1, $2, $3)
         on conflict (user_id, institution) do update set portfolio_id = excluded.portfolio_id",
    )
    .bind(user)
    .bind(&link.institution)
    .bind(link.portfolio_id.as_uuid())
    .execute(&mut **tx)
    .await;
    match result {
        Ok(_) => Ok(()),
        // A chave composta recusa carteira de outra pessoa; o `check`, a chave vazia.
        Err(sqlx::Error::Database(db))
            if matches!(db.code().as_deref(), Some("23503" | "23514")) =>
        {
            Err(StoreError::Invalid(
                "A carteira ou a corretora da ligacao nao vale.".into(),
            ))
        }
        Err(error) => Err(error.into()),
    }
}

/// Grava o plano de um ativo. Devolve o ativo criado, se criou. Com
/// `journal`, anota o que escreveu, apagou e trocou.
async fn apply_asset(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    portfolio: PortfolioId,
    plan: &AssetPlan,
    mut journal: Option<&mut Journal>,
) -> Result<Option<CreatedAsset>, StoreError> {
    let writes = &plan.writes;
    let (asset, created): (Option<Asset>, bool) = match plan.action {
        AssetAction::Skip => return Ok(None),
        AssetAction::Nothing => (None, false),
        AssetAction::Create => {
            let symbol = plan
                .symbol
                .clone()
                .ok_or_else(|| StoreError::Invalid("ativo sem simbolo".into()))?;
            let new = NewAsset {
                asset_class: plan.asset_class,
                symbol: Some(symbol),
                display_name: plan.display_name.chars().take(120).collect(),
                quantity: Decimal::ZERO,
                manual_price: None,
                score_override: None,
                listed_on_b3: plan.listed_on_b3,
                treasury: plan.treasury,
                ceiling: crate::domain::ceiling::CeilingChoice::None,
            };
            (
                Some(insert_asset_row(tx, user, portfolio, &new).await?),
                true,
            )
        }
        AssetAction::Update => {
            let id = plan.asset_id.ok_or(StoreError::NotFound)?;
            (
                Some(
                    ledger::lock_asset(tx, portfolio, id)
                        .await?
                        .ok_or(StoreError::NotFound)?,
                ),
                false,
            )
        }
    };
    if let Some(asset) = &asset {
        if !writes.delete_entries.is_empty() {
            // A linha inteira volta para quem anota (o desfazer a recria igual).
            let deleted: Vec<(Uuid, String)> = sqlx::query_as(
                "delete from transactions t where t.portfolio_id = $1 and t.id = any($2)
                 returning t.id, to_jsonb(t)::text",
            )
            .bind(portfolio.as_uuid())
            .bind(&writes.delete_entries)
            .fetch_all(&mut **tx)
            .await?;
            if let Some(journal) = journal.as_deref_mut() {
                for (id, row) in deleted {
                    journal.deleted.push(id);
                    journal.deleted_rows.push(row);
                }
            }
        }
        for (id, external_ref) in &writes.adopt {
            let done = sqlx::query(
                "update transactions set external_ref = $3
                  where portfolio_id = $1 and id = $2 and external_ref is null",
            )
            .bind(portfolio.as_uuid())
            .bind(id)
            .bind(external_ref)
            .execute(&mut **tx)
            .await?;
            if let Some(journal) = journal.as_deref_mut() {
                if done.rows_affected() == 1 {
                    journal.adopted.push(*id);
                }
            }
        }
        for entry in &writes.entries {
            let new = NewTransaction {
                asset_id: asset.id,
                fields: TransactionFields::brl(
                    entry.kind,
                    entry.trade_date,
                    entry.quantity,
                    entry.unit_price,
                ),
                source: Source::B3Import,
                external_ref: entry.external_ref.clone(),
                contribution_id: None,
            };
            let written = ledger::insert_row(tx, user, portfolio, asset, &new).await?;
            if let Some(journal) = journal.as_deref_mut() {
                journal.inserted.push(written.id);
            }
        }
        if !writes.entries.is_empty() || !writes.delete_entries.is_empty() {
            ledger::rebuild(tx, asset.id).await?;
        }
    }
    let asset_id = asset.as_ref().map(|a| a.id);
    let symbol = asset
        .as_ref()
        .and_then(|a| a.symbol.clone())
        .or_else(|| plan.symbol.clone());
    let display_name = asset
        .as_ref()
        .map_or_else(|| plan.display_name.clone(), |a| a.display_name.clone());
    for income in &writes.income {
        let target = IncomeTarget {
            user,
            portfolio,
            asset_id,
            symbol: symbol.as_deref(),
            display_name: &display_name,
        };
        write_income(tx, &target, income, journal.as_deref_mut()).await?;
    }
    Ok(asset.filter(|_| created).map(|a| CreatedAsset {
        id: a.id,
        market: a.market(),
        symbol: a.symbol,
    }))
}

/// De quem é o provento que a importação grava.
struct IncomeTarget<'a> {
    user: Uuid,
    portfolio: PortfolioId,
    asset_id: Option<Uuid>,
    symbol: Option<&'a str>,
    display_name: &'a str,
}

/// Grava um provento do plano (novo, ou por cima do provisionado ou do
/// automático que ele troca). Com `journal`, anota o novo e, do trocado, a
/// linha inteira como estava.
async fn write_income(
    tx: &mut DbTransaction<'_, Postgres>,
    target: &IncomeTarget<'_>,
    income: &IncomeWrite,
    journal: Option<&mut Journal>,
) -> Result<(), StoreError> {
    let IncomeTarget {
        user,
        portfolio,
        asset_id,
        symbol,
        display_name,
    } = *target;
    let name: String = display_name.chars().take(120).collect();
    let new_id = Uuid::new_v4();
    if let Some(journal) = journal {
        match income.replace {
            // A primeira troca guarda o antes; outra na mesma linha, não.
            Some(id) if journal.income_replaced.contains(&id) => {}
            Some(id) => {
                let (row,): (String,) = sqlx::query_as(
                    "select to_jsonb(e)::text from income_events e
                      where e.portfolio_id = $1 and e.id = $2",
                )
                .bind(portfolio.as_uuid())
                .bind(id)
                .fetch_one(&mut **tx)
                .await?;
                journal.income_replaced.push(id);
                journal.income_rows.push(row);
            }
            None => journal.income_inserted.push(new_id),
        }
    }
    let result = match income.replace {
        Some(id) => {
            sqlx::query(
                "update income_events set
                    asset_id = coalesce($3, asset_id), kind = $4, pay_date = $5,
                    amount_per_unit = $6, quantity = $7, gross = $8, withholding = $9, net = $10,
                    provisional = $11, external_ref = $12, source = 'b3_import',
                    ex_date = case when ex_date <= $5 then ex_date end
                  where portfolio_id = $1 and id = $2",
            )
            .bind(portfolio.as_uuid())
            .bind(id)
            .bind(asset_id)
            .bind(income.kind.as_str())
            .bind(income.pay_date)
            .bind(income.amount_per_unit)
            .bind(income.quantity)
            .bind(income.gross)
            .bind(income.withholding)
            .bind(income.net)
            .bind(income.provisional)
            .bind(&income.external_ref)
            .execute(&mut **tx)
            .await
        }
        None => {
            sqlx::query(
                "insert into income_events
                    (id, user_id, portfolio_id, asset_id, symbol, display_name, kind, ex_date, pay_date,
                     amount_per_unit, quantity, gross, withholding, net, source, external_ref, provisional)
                 values ($1, $2, $15, $3, $4, $5, $6, null, $7, $8, $9, $10, $11, $12, 'b3_import', $13, $14)",
            )
            .bind(new_id)
            .bind(user)
            .bind(asset_id)
            .bind(symbol)
            .bind(name)
            .bind(income.kind.as_str())
            .bind(income.pay_date)
            .bind(income.amount_per_unit)
            .bind(income.quantity)
            .bind(income.gross)
            .bind(income.withholding)
            .bind(income.net)
            .bind(&income.external_ref)
            .bind(income.provisional)
            .bind(portfolio.as_uuid())
            .execute(&mut **tx)
            .await
        }
    };
    match result {
        Ok(_) => Ok(()),
        Err(error) if super::is_unique_violation(&error) => Err(StoreError::Duplicate),
        Err(error) => Err(error.into()),
    }
}
