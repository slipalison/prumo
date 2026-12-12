//! A importação da B3 pelo assistente no histórico (docs/mcp.md, "Desfazer
//! da importação"; migração 0082): o `commit_b3_import` anota cada linha que
//! a gravação escreve, apaga ou troca ([`Journal`]) e grava aqui, na mesma
//! transação, a ação `b3_import` com o que o desfazer precisa para voltar
//! exatamente ao antes:
//!
//! - os ids do que ela criou: ativos, lançamentos e proventos;
//! - os lançamentos digitados que ganharam o `external_ref`;
//! - as linhas inteiras do que ela apagou ou trocou, como estavam (os saldos
//!   iniciais e ajustes substituídos, os proventos provisionados ou
//!   automáticos trocados pelo do extrato) e as ligações de corretora de antes;
//! - o resumo (SHA-256) de como ela deixou tudo isso (só colunas nomeadas).
//!
//! O desfazer só volta se o resumo de hoje é o mesmo (nada do que ela tocou
//! mudou depois), se nenhum ativo que ela criou ganhou registro de outra
//! origem (lançamento, provento, aporte; o provento automático, derivado do
//! livro, sai junto) e se o livro de cada ativo fecha sem o que ela lançou.
//! Aí, numa transação só, com as carteiras travadas como na gravação: tira os
//! proventos novos e devolve os trocados, tira os lançamentos novos, devolve
//! os apagados (com o mesmo id e a mesma ordem de entrada), tira o
//! `external_ref` dos adotados, refaz a posição de cada ativo tocado, apaga os
//! ativos criados e devolve as ligações de corretora. Os gatilhos da 0013
//! marcam o desempenho para refazer, como na gravação.
//!
//! As linhas e o resumo são montados e comparados no banco: número não passa
//! por ponto flutuante. Nada daqui escreve conteúdo no log.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};
use sqlx::{FromRow, PgConnection, Postgres, Transaction as DbTransaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::book::LineRow;
use super::{record_change, AssistantChange, NewChange};
use crate::domain::assistant_changes::{book_fits, BookLine, BookToday};
use crate::domain::b3_plan::{AssetAction, Plan};
use crate::domain::portfolio::PortfolioId;
use crate::store::b3_import::{lock_portfolios, CreatedAsset, InstitutionLink, Journal};
use crate::store::{delete_asset_in, ledger, StoreError};

/// Quantos códigos de ativo criado o `after` lista (a contagem vem inteira).
const LISTED_SYMBOLS: usize = 20;

/// Os ids de `key` no histórico da ação `c`, como `uuid[]`.
macro_rules! ids_of {
    ($key:literal) => {
        concat!(
            "array(select (jsonb_array_elements_text(c.undo_state -> '",
            $key,
            "'))::uuid)"
        )
    };
}

/// As linhas de `key` (`rows_before` ou `income_before`) da ação `c`, como
/// registros da tabela `table`.
macro_rules! rows_of {
    ($table:literal, $key:literal) => {
        concat!(
            "jsonb_populate_recordset(null::",
            $table,
            ", coalesce(c.undo_state -> '",
            $key,
            "', '[]'::jsonb))"
        )
    };
}

/// O resumo de como está hoje o que a importação `c` deixou: os lançamentos
/// que ela gravou ou adotou, os proventos que ela gravou ou trocou, os ativos
/// que ela criou e as ligações das corretoras que ela gravou. Só colunas
/// nomeadas (a identidade e o que uma edição muda), as mesmas na gravação e
/// na conferência: uma coluna nova numa migração futura não faz toda
/// importação antiga parecer mudada.
macro_rules! import_digest {
    () => {
        concat!(
            "encode(sha256(convert_to(jsonb_build_object(
                'transactions', coalesce((select jsonb_agg(jsonb_build_object(
                        'id', t.id, 'portfolio_id', t.portfolio_id, 'asset_id', t.asset_id,
                        'symbol', t.symbol, 'asset_class', t.asset_class,
                        'display_name', t.display_name, 'kind', t.kind,
                        'trade_date', t.trade_date, 'quantity', t.quantity,
                        'unit_price', t.unit_price, 'fees', t.fees, 'currency', t.currency,
                        'fx_rate', t.fx_rate, 'source', t.source,
                        'external_ref', t.external_ref, 'contribution_id', t.contribution_id,
                        'transfer_id', t.transfer_id) order by t.id)
                    from transactions t where t.id = any(",
            ids_of!("inserted_ids"),
            " || ",
            ids_of!("adopted_ids"),
            ")), '[]'::jsonb),
                'income', coalesce((select jsonb_agg(jsonb_build_object(
                        'id', e.id, 'portfolio_id', e.portfolio_id, 'asset_id', e.asset_id,
                        'symbol', e.symbol, 'display_name', e.display_name, 'kind', e.kind,
                        'ex_date', e.ex_date, 'pay_date', e.pay_date,
                        'amount_per_unit', e.amount_per_unit, 'quantity', e.quantity,
                        'gross', e.gross, 'withholding', e.withholding, 'net', e.net,
                        'source', e.source, 'external_ref', e.external_ref,
                        'provisional', e.provisional) order by e.id)
                    from income_events e where e.id = any(",
            ids_of!("income_ids"),
            " || ",
            ids_of!("income_replaced_ids"),
            ")), '[]'::jsonb),
                'assets', coalesce((select jsonb_agg(jsonb_build_object(
                        'id', a.id, 'portfolio_id', a.portfolio_id,
                        'asset_class', a.asset_class, 'symbol', a.symbol,
                        'treasury', a.treasury, 'display_name', a.display_name,
                        'manual_price', a.manual_price, 'score_override', a.score_override,
                        'listed_on_b3', a.listed_on_b3, 'max_price', a.max_price,
                        'ceiling_method', a.ceiling_method,
                        'tax_instrument', a.tax_instrument,
                        'tax_instrument_custom', a.tax_instrument_custom,
                        'checklist_choice', a.checklist_choice) order by a.id)
                    from assets a where a.id = any(",
            ids_of!("created_asset_ids"),
            ")), '[]'::jsonb),
                'links', coalesce((select jsonb_agg(jsonb_build_object(
                        'institution', l.institution, 'portfolio_id', l.portfolio_id)
                        order by l.institution)
                    from portfolio_b3_institutions l
                   where l.user_id = c.user_id
                     and l.institution = any(array(select jsonb_array_elements_text(
                                                 c.undo_state -> 'institutions')))),
                         '[]'::jsonb))::text, 'UTF8')), 'hex')"
        )
    };
}

/// O que a gravação fez, para o histórico.
pub(crate) struct Written<'a> {
    pub plans: &'a [(PortfolioId, Plan)],
    pub created: &'a [CreatedAsset],
    pub journal: &'a Journal,
    /// As carteiras da gravação (as travadas).
    pub targets: &'a [PortfolioId],
    /// As corretoras que viraram ligação.
    pub remember: &'a [InstitutionLink],
    /// As ligações dessas corretoras antes da gravação ([`links_before`]).
    pub links_before: String,
}

fn institutions(remember: &[InstitutionLink]) -> Vec<String> {
    remember.iter().map(|l| l.institution.clone()).collect()
}

/// As ligações das corretoras de `remember` antes de a gravação mexer nelas:
/// as linhas inteiras, como texto JSON do banco (`[]` sem nenhuma).
pub(crate) async fn links_before(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    remember: &[InstitutionLink],
) -> Result<String, StoreError> {
    let (rows,): (String,) = sqlx::query_as(
        "select coalesce(jsonb_agg(to_jsonb(l) order by l.institution), '[]'::jsonb)::text
           from portfolio_b3_institutions l
          where l.user_id = $1 and l.institution = any($2)",
    )
    .bind(user)
    .bind(institutions(remember))
    .fetch_one(&mut **tx)
    .await?;
    Ok(rows)
}

/// O depois que a tela e o assistente leem: o que a gravação fez, em
/// contagens, e os códigos dos ativos criados (os primeiros, em ordem).
fn after_of(written: &Written<'_>) -> Value {
    let journal = written.journal;
    let assets = || written.plans.iter().flat_map(|(_, plan)| &plan.assets);
    let updated = assets().filter(|a| a.action == AssetAction::Update).count();
    let portfolios = written
        .plans
        .iter()
        .filter(|(_, plan)| {
            plan.assets
                .iter()
                .any(|a| matches!(a.action, AssetAction::Create | AssetAction::Update))
        })
        .count();
    let mut symbols: Vec<&str> = written
        .created
        .iter()
        .filter_map(|a| a.symbol.as_deref())
        .collect();
    symbols.sort_unstable();
    symbols.truncate(LISTED_SYMBOLS);
    json!({
        "portfolios": portfolios,
        "assets_created": written.created.len(),
        "assets_updated": updated,
        "transactions": journal.inserted.len(),
        "adopted": journal.adopted.len(),
        "replaced_entries": journal.deleted.len(),
        "income": journal.income_inserted.len(),
        "income_replaced": journal.income_replaced.len(),
        "linked_institutions": written.remember.len(),
        "created_symbols": symbols,
    })
}

/// As linhas anotadas como um array JSON (texto do banco).
fn rows_array(rows: &[String]) -> String {
    format!("[{}]", rows.join(","))
}

/// Registra a importação no histórico, na transação que a gravou: a ação
/// (`after` com o resumo do que entrou), o que o desfazer precisa e o resumo
/// de como ela deixou tudo, calculado depois de tudo gravado.
pub(crate) async fn record_import(
    tx: &mut DbTransaction<'_, Postgres>,
    change: &NewChange<'_>,
    written: &Written<'_>,
) -> Result<(), StoreError> {
    let journal = written.journal;
    let change = NewChange {
        after: Some(after_of(written)),
        state: None,
        book: None,
        ceiling: None,
        ..change.clone()
    };
    record_change(tx, &change).await?;
    let touched: Vec<Uuid> = journal
        .inserted
        .iter()
        .chain(&journal.adopted)
        .chain(&journal.deleted)
        .copied()
        .collect();
    let portfolios: Vec<Uuid> = written.targets.iter().map(|p| p.as_uuid()).collect();
    sqlx::query(
        "update assistant_changes set undo_state = jsonb_build_object(
                'transaction_ids', to_jsonb($2::uuid[]),
                'inserted_ids', to_jsonb($3::uuid[]),
                'adopted_ids', to_jsonb($4::uuid[]),
                'rows_before', $5::jsonb,
                'income_ids', to_jsonb($6::uuid[]),
                'income_replaced_ids', to_jsonb($7::uuid[]),
                'income_before', $8::jsonb,
                'created_asset_ids', to_jsonb($9::uuid[]),
                'portfolio_ids', to_jsonb($10::uuid[]),
                'institutions', to_jsonb($11::text[]),
                'links_before', $12::jsonb)
          where id = $1",
    )
    .bind(change.id)
    .bind(&touched)
    .bind(&journal.inserted)
    .bind(&journal.adopted)
    .bind(rows_array(&journal.deleted_rows))
    .bind(&journal.income_inserted)
    .bind(&journal.income_replaced)
    .bind(rows_array(&journal.income_rows))
    .bind(written.created.iter().map(|a| a.id).collect::<Vec<Uuid>>())
    .bind(&portfolios)
    .bind(institutions(written.remember))
    .bind(&written.links_before)
    .execute(&mut **tx)
    .await?;
    sqlx::query(concat!(
        "update assistant_changes c
            set undo_state = c.undo_state || jsonb_build_object('after_digest', ",
        import_digest!(),
        ") where c.id = $1"
    ))
    .bind(change.id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

// ------------------------------------------------------- estado de hoje --

/// As importações `ids`, hoje: se tudo está como cada uma deixou e se o livro
/// de cada ativo fecha com o desfazer. Sem a ação na lista: o histórico dela
/// não é de importação.
pub(super) async fn imports_today(
    conn: &mut PgConnection,
    user: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, BookToday>, StoreError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    // Como deixou: o resumo bate; os ativos criados não ganharam registro de
    // outra origem (o automático, derivado do livro, não conta); o ativo de
    // cada linha a recriar existe; nenhuma outra linha usa a referência de
    // um lançamento ou provento a devolver.
    let left: Vec<(Uuid, bool)> = sqlx::query_as(concat!(
        "select c.id,
                coalesce(",
        import_digest!(),
        " = c.undo_state ->> 'after_digest', false)
                and (select count(*) from transactions t
                      where t.asset_id = any(",
        ids_of!("created_asset_ids"),
        ") and t.id <> all(",
        ids_of!("inserted_ids"),
        ")) = 0
                and (select count(*) from income_events e
                      where e.asset_id = any(",
        ids_of!("created_asset_ids"),
        ") and e.id <> all(",
        ids_of!("income_ids"),
        " || ",
        ids_of!("income_replaced_ids"),
        ") and e.source not in ('b3_announcement', 'us_treasury')) = 0
                and (select count(*) from contribution_items i
                      where i.asset_id = any(",
        ids_of!("created_asset_ids"),
        ")) = 0
                and (select count(*) from ",
        rows_of!("transactions", "rows_before"),
        " r left join assets a on a.id = r.asset_id
                      where r.asset_id is not null and a.id is null) = 0
                and (select count(*) from ",
        rows_of!("transactions", "rows_before"),
        " r join transactions o
                         on o.portfolio_id = r.portfolio_id and o.external_ref = r.external_ref
                      where o.id <> all(",
        ids_of!("inserted_ids"),
        " || ",
        ids_of!("adopted_ids"),
        ")) = 0
                and (select count(*) from ",
        rows_of!("income_events", "income_before"),
        " r join income_events o
                         on o.portfolio_id = r.portfolio_id and o.external_ref = r.external_ref
                      where o.id <> all(",
        ids_of!("income_ids"),
        " || ",
        ids_of!("income_replaced_ids"),
        ")) = 0
           from assistant_changes c
          where c.user_id = $1 and c.id = any($2) and c.action = 'b3_import'"
    ))
    .bind(user)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let restored: Vec<LineRow> = sqlx::query_as(concat!(
        "select c.id as owner, r.id, r.asset_id, r.seq, r.kind, r.trade_date, r.quantity,
                r.unit_price, r.fees, r.fx_rate
           from assistant_changes c cross join ",
        rows_of!("transactions", "rows_before"),
        " r
          where c.user_id = $1 and c.id = any($2) and r.asset_id is not null"
    ))
    .bind(user)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let removed: Vec<(Uuid, Vec<Uuid>)> = sqlx::query_as(concat!(
        "select c.id, ",
        ids_of!("inserted_ids"),
        " from assistant_changes c where c.user_id = $1 and c.id = any($2)"
    ))
    .bind(user)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let current = current_books(conn, user, ids, &removed).await?;
    let mut today = HashMap::with_capacity(left.len());
    for (id, as_left) in left {
        let gone: HashSet<Uuid> = removed
            .iter()
            .filter(|(owner, _)| *owner == id)
            .flat_map(|(_, r)| r.iter().copied())
            .collect();
        let back: Vec<BookLine> = restored
            .iter()
            .filter(|r| r.owner == id)
            .map(LineRow::line)
            .collect::<Result<_, _>>()?;
        let fits = as_left && book_fits(&current, &gone, &back);
        today.insert(id, BookToday { as_left, fits });
    }
    Ok(today)
}

/// O livro inteiro, hoje, de cada ativo que os desfazeres das importações
/// `ids` tocam: o dos lançamentos a tirar e o das linhas a devolver.
async fn current_books(
    conn: &mut PgConnection,
    user: Uuid,
    ids: &[Uuid],
    removed: &[(Uuid, Vec<Uuid>)],
) -> Result<Vec<BookLine>, StoreError> {
    let all_removed: Vec<Uuid> = removed.iter().flat_map(|(_, r)| r.clone()).collect();
    let rows: Vec<LineRow> = sqlx::query_as(concat!(
        "select t.id as owner, t.id, t.asset_id, t.seq, t.kind, t.trade_date, t.quantity,
                t.unit_price, t.fees, t.fx_rate
           from transactions t
          where t.user_id = $1
            and (t.asset_id in (select x.asset_id from transactions x where x.id = any($2))
                 or t.asset_id in (select r.asset_id
                                     from assistant_changes c cross join ",
        rows_of!("transactions", "rows_before"),
        " r where c.user_id = $1 and c.id = any($3)))"
    ))
    .bind(user)
    .bind(&all_removed)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter().map(LineRow::line).collect()
}

// ------------------------------------------------------------- desfazer --

/// Trava o que o desfazer da importação `id` toca, na ordem da gravação: as
/// carteiras (o advisory lock da importação e o da rodada dos proventos
/// automáticos), depois os ativos tocados, os proventos e as ligações.
pub(super) async fn lock_import(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    id: Uuid,
) -> Result<(), StoreError> {
    let row: Option<(Vec<Uuid>,)> = sqlx::query_as(concat!(
        "select ",
        ids_of!("portfolio_ids"),
        " from assistant_changes c where c.id = $2 and c.user_id = $1"
    ))
    .bind(user)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((portfolios,)) = row else {
        return Ok(());
    };
    let mut targets: Vec<PortfolioId> = portfolios.into_iter().map(PortfolioId).collect();
    targets.sort();
    targets.dedup();
    lock_portfolios(tx, user, &targets).await?;
    sqlx::query(concat!(
        "select a.id from assets a
          where a.user_id = $1
            and a.id in (select t.asset_id from transactions t, assistant_changes c
                          where c.id = $2 and c.user_id = $1 and t.id = any(",
        ids_of!("transaction_ids"),
        ")
                         union
                         select r.asset_id from assistant_changes c cross join ",
        rows_of!("transactions", "rows_before"),
        " r where c.id = $2 and c.user_id = $1
                         union
                         select unnest(",
        ids_of!("created_asset_ids"),
        ") from assistant_changes c where c.id = $2 and c.user_id = $1)
          order by a.id for update of a"
    ))
    .bind(user)
    .bind(id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(concat!(
        "select e.id from income_events e, assistant_changes c
          where c.id = $2 and c.user_id = $1 and e.user_id = $1
            and e.id = any(",
        ids_of!("income_ids"),
        " || ",
        ids_of!("income_replaced_ids"),
        ")
          order by e.id for update of e"
    ))
    .bind(user)
    .bind(id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "select l.institution from portfolio_b3_institutions l, assistant_changes c
          where c.id = $2 and c.user_id = $1 and l.user_id = $1
            and l.institution = any(array(select jsonb_array_elements_text(
                                        c.undo_state -> 'institutions')))
          order by l.institution for update of l",
    )
    .bind(user)
    .bind(id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Os ids que o desfazer usa, lidos do histórico.
#[derive(FromRow)]
struct UndoIds {
    inserted_ids: Vec<Uuid>,
    adopted_ids: Vec<Uuid>,
    income_ids: Vec<Uuid>,
    created_asset_ids: Vec<Uuid>,
    institutions: Vec<String>,
}

/// Uma regra do banco recusou a volta (a linha de antes não cabe mais: a
/// referência já é de outra, o ativo dela saiu): `None`, e o desfazer pula
/// sem nada gravado (quem chama descarta a transação).
fn unless_refused<T>(result: Result<T, sqlx::Error>) -> Result<Option<T>, StoreError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(sqlx::Error::Database(db))
            if matches!(db.code().as_deref(), Some("23503" | "23505" | "23514")) =>
        {
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

/// Volta a importação, já conferida com tudo travado. `false`: o que ela
/// mudou não cabe mais de volta (nada se faz: quem chama descarta a
/// transação).
pub(super) async fn revert_import(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
    now: OffsetDateTime,
) -> Result<bool, StoreError> {
    let ids: UndoIds = sqlx::query_as(concat!(
        "select ",
        ids_of!("inserted_ids"),
        " as inserted_ids, ",
        ids_of!("adopted_ids"),
        " as adopted_ids, ",
        ids_of!("income_ids"),
        " as income_ids, ",
        ids_of!("created_asset_ids"),
        " as created_asset_ids,
                array(select jsonb_array_elements_text(c.undo_state -> 'institutions'))
                    as institutions
           from assistant_changes c where c.id = $2 and c.user_id = $1"
    ))
    .bind(user)
    .bind(change.id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(revert_income(tx, user, change.id, &ids).await?
        && revert_book(tx, user, change.id, &ids).await?
        && drop_created(tx, user, &ids, now).await?
        && restore_links(tx, user, change.id, &ids).await?)
}

/// Os proventos: os novos saem; os trocados voltam ao que eram.
async fn revert_income(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: Uuid,
    ids: &UndoIds,
) -> Result<bool, StoreError> {
    sqlx::query("delete from income_events where user_id = $1 and id = any($2)")
        .bind(user)
        .bind(&ids.income_ids)
        .execute(&mut **tx)
        .await?;
    // As colunas que a troca muda, como estavam.
    let restored = sqlx::query(concat!(
        "update income_events e
            set asset_id = r.asset_id, kind = r.kind, ex_date = r.ex_date,
                pay_date = r.pay_date, amount_per_unit = r.amount_per_unit,
                quantity = r.quantity, gross = r.gross, withholding = r.withholding,
                net = r.net, provisional = r.provisional, external_ref = r.external_ref,
                source = r.source
           from assistant_changes c cross join ",
        rows_of!("income_events", "income_before"),
        " r
          where c.id = $2 and c.user_id = $1 and e.id = r.id and e.user_id = $1"
    ))
    .bind(user)
    .bind(change)
    .execute(&mut **tx)
    .await;
    Ok(unless_refused(restored)?.is_some())
}

/// O livro: os lançamentos novos saem, os adotados perdem a referência, os
/// apagados voltam inteiros (o mesmo id, a mesma ordem de entrada, a data de
/// quando entraram; o aporte deles, se ainda existe) e cada ativo que fica é
/// refeito. `false`: uma linha não cabe ou o livro não fecha.
async fn revert_book(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: Uuid,
    ids: &UndoIds,
) -> Result<bool, StoreError> {
    let removed: Vec<(Option<Uuid>,)> = sqlx::query_as(
        "delete from transactions where user_id = $1 and id = any($2) returning asset_id",
    )
    .bind(user)
    .bind(&ids.inserted_ids)
    .fetch_all(&mut **tx)
    .await?;
    let adopted: Vec<(Option<Uuid>,)> = sqlx::query_as(
        "update transactions set external_ref = null
          where user_id = $1 and id = any($2) returning asset_id",
    )
    .bind(user)
    .bind(&ids.adopted_ids)
    .fetch_all(&mut **tx)
    .await?;
    let restored = sqlx::query_as::<_, (Option<Uuid>,)>(concat!(
        "insert into transactions
            (id, user_id, portfolio_id, seq, asset_id, symbol, asset_class, display_name, kind,
             trade_date, quantity, unit_price, fees, currency, fx_rate, source, external_ref,
             contribution_id, transfer_id, created_at)
         overriding system value
         select r.id, r.user_id, r.portfolio_id, r.seq, r.asset_id, r.symbol, r.asset_class,
                r.display_name, r.kind, r.trade_date, r.quantity, r.unit_price, r.fees,
                r.currency, r.fx_rate, r.source, r.external_ref, k.id, r.transfer_id,
                r.created_at
           from assistant_changes c
          cross join ",
        rows_of!("transactions", "rows_before"),
        " r
           left join contributions k on k.id = r.contribution_id and k.user_id = r.user_id
          where c.id = $2 and c.user_id = $1 and r.user_id = $1
         returning asset_id"
    ))
    .bind(user)
    .bind(change)
    .fetch_all(&mut **tx)
    .await;
    let Some(restored) = unless_refused(restored)? else {
        return Ok(false);
    };
    let created: HashSet<Uuid> = ids.created_asset_ids.iter().copied().collect();
    let mut assets: Vec<Uuid> = removed
        .into_iter()
        .chain(adopted)
        .chain(restored)
        .filter_map(|(asset,)| asset)
        .filter(|asset| !created.contains(asset))
        .collect();
    assets.sort();
    assets.dedup();
    for asset in assets {
        match ledger::rebuild(tx, asset).await {
            Ok(_) => {}
            Err(StoreError::Ledger(_)) => return Ok(false),
            Err(other) => return Err(other),
        }
    }
    Ok(true)
}

/// Os ativos que a importação criou saem (os lançamentos deles já saíram),
/// com o provento automático que a rodada derivou do livro deles.
async fn drop_created(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    ids: &UndoIds,
    now: OffsetDateTime,
) -> Result<bool, StoreError> {
    if ids.created_asset_ids.is_empty() {
        return Ok(true);
    }
    sqlx::query(
        "delete from income_events
          where user_id = $1 and asset_id = any($2)
            and source in ('b3_announcement', 'us_treasury')",
    )
    .bind(user)
    .bind(&ids.created_asset_ids)
    .execute(&mut **tx)
    .await?;
    let assets: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "select id, portfolio_id from assets where user_id = $1 and id = any($2) order by id",
    )
    .bind(user)
    .bind(&ids.created_asset_ids)
    .fetch_all(&mut **tx)
    .await?;
    if assets.len() != ids.created_asset_ids.len() {
        return Ok(false);
    }
    for (asset, portfolio) in assets {
        if !delete_asset_in(tx, PortfolioId(portfolio), asset, now).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// As ligações das corretoras que a importação gravou voltam às de antes
/// (sem ligação, se não havia).
async fn restore_links(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: Uuid,
    ids: &UndoIds,
) -> Result<bool, StoreError> {
    if ids.institutions.is_empty() {
        return Ok(true);
    }
    sqlx::query(
        "delete from portfolio_b3_institutions where user_id = $1 and institution = any($2)",
    )
    .bind(user)
    .bind(&ids.institutions)
    .execute(&mut **tx)
    .await?;
    let restored = sqlx::query(concat!(
        "insert into portfolio_b3_institutions (user_id, institution, portfolio_id, created_at)
         select r.user_id, r.institution, r.portfolio_id, r.created_at
           from assistant_changes c cross join ",
        rows_of!("portfolio_b3_institutions", "links_before"),
        " r
          where c.id = $2 and c.user_id = $1 and r.user_id = $1"
    ))
    .bind(user)
    .bind(change)
    .execute(&mut **tx)
    .await;
    Ok(unless_refused(restored)?.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::asset_class::Market;

    #[test]
    fn the_after_counts_what_was_written_and_lists_the_first_symbols() {
        let journal = Journal {
            inserted: vec![Uuid::from_u128(1), Uuid::from_u128(2)],
            adopted: vec![Uuid::from_u128(3)],
            deleted: vec![Uuid::from_u128(4)],
            deleted_rows: vec!["{}".to_owned()],
            income_inserted: vec![Uuid::from_u128(5)],
            income_replaced: Vec::new(),
            income_rows: Vec::new(),
        };
        let created: Vec<CreatedAsset> = (0..25)
            .map(|n| CreatedAsset {
                id: Uuid::from_u128(100 + n),
                market: Market::B3,
                symbol: Some(format!("QBTC{:02}", 99 - n)),
            })
            .collect();
        let written = Written {
            plans: &[],
            created: &created,
            journal: &journal,
            targets: &[],
            remember: &[],
            links_before: "[]".to_owned(),
        };
        let after = after_of(&written);
        assert_eq!(after["assets_created"], 25);
        assert_eq!(after["transactions"], 2);
        assert_eq!(after["adopted"], 1);
        assert_eq!(after["replaced_entries"], 1);
        assert_eq!(after["income"], 1);
        assert_eq!(after["income_replaced"], 0);
        let symbols = after["created_symbols"].as_array().unwrap();
        assert_eq!(symbols.len(), LISTED_SYMBOLS);
        assert_eq!(symbols[0], "QBTC75");
        assert_eq!(rows_array(&journal.deleted_rows), "[{}]");
        assert_eq!(rows_array(&[]), "[]");
    }
}
