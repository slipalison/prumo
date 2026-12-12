//! O livro nas ações do assistente (docs/mcp.md, "Desfazer"): lançar, editar
//! e apagar lançamento, o "Registrar comprados" do Aportar e a transferência
//! entre carteiras. Uma conta só para as cinco: o desfazer tira os
//! lançamentos que a ação deixou (`transaction_ids`) e põe de volta as linhas
//! inteiras de antes (`rows_before`, com o mesmo id e a mesma ordem de
//! entrada), apaga o aporte que ela criou e refaz a posição de cada ativo
//! tocado. Só desfaz se cada lançamento ainda está como a ação deixou (o
//! retrato `rows_after`, só colunas nomeadas) e o livro de cada ativo fecha
//! sem eles ([`book_fits`]).
//!
//! As linhas e o retrato são montados e comparados no banco: número não passa
//! por ponto flutuante.

use std::collections::{HashMap, HashSet};

use rust_decimal::Decimal;
use serde_json::{json, Value};
use sqlx::{FromRow, PgConnection, Postgres, Transaction as DbTransaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{AssistantChange, BookUndo};
use crate::domain::assistant_changes::{book_fits, decimal_text, BookLine, BookToday};
use crate::domain::ledger::{Entry, Kind};
use crate::domain::portfolio::PortfolioId;
use crate::store::{decode_error, delete_asset_in, ledger, StoreError, Transaction};

/// O retrato dos lançamentos `$ids` (um `uuid[]` em SQL), na ordem do livro:
/// a identidade e o que uma edição muda. O mesmo na gravação e na conferência.
macro_rules! rows_after {
    ($($ids:tt)+) => {
        concat!(
            "coalesce((select jsonb_agg(jsonb_build_object(
                        'id', st.id, 'portfolio_id', st.portfolio_id, 'asset_id', st.asset_id,
                        'kind', st.kind, 'trade_date', st.trade_date, 'quantity', st.quantity,
                        'unit_price', st.unit_price, 'fees', st.fees, 'currency', st.currency,
                        'fx_rate', st.fx_rate, 'contribution_id', st.contribution_id,
                        'transfer_id', st.transfer_id) order by st.seq)
                 from transactions st where st.id = any(",
            $($ids)+,
            ")), '[]'::jsonb)"
        )
    };
}

/// Os ids dos lançamentos de uma ação `c` do histórico, como `uuid[]`.
macro_rules! change_ids {
    () => {
        "array(select (jsonb_array_elements_text(c.undo_state -> 'transaction_ids'))::uuid)"
    };
}

/// As linhas de antes de uma ação `c`, como registros de `transactions`.
macro_rules! change_rows {
    () => {
        "jsonb_populate_recordset(null::transactions,
                                  coalesce(c.undo_state -> 'rows_before', '[]'::jsonb))"
    };
}

/// Um lançamento como o histórico mostra: os números em texto decimal.
pub(crate) fn transaction_value(t: &Transaction) -> Value {
    let f = &t.fields;
    json!({
        "id": t.id,
        "kind": f.kind.as_str(),
        "trade_date": f.trade_date.to_string(),
        "quantity": decimal_text(f.quantity),
        "unit_price": f.unit_price.map(decimal_text),
        "fees": decimal_text(f.fees),
        "currency": f.currency,
        "fx_rate": f.fx_rate.map(decimal_text),
        "name": t.display_name,
    })
}

/// As linhas inteiras dos lançamentos, como texto JSON do banco (o desfazer
/// as recria iguais).
pub(crate) async fn rows_before(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<String, StoreError> {
    let (rows,): (String,) = sqlx::query_as(
        "select coalesce(jsonb_agg(to_jsonb(t) order by t.seq), '[]'::jsonb)::text
           from transactions t where t.id = any($1)",
    )
    .bind(ids)
    .fetch_one(conn)
    .await?;
    Ok(rows)
}

/// Guarda o que o desfazer de uma ação do livro precisa, com o retrato dos
/// lançamentos como a escrita os deixou.
pub(super) async fn record_book(
    conn: &mut PgConnection,
    change: Uuid,
    undo: &BookUndo,
) -> Result<(), StoreError> {
    sqlx::query(concat!(
        "update assistant_changes set undo_state = jsonb_build_object(
                'transaction_ids', to_jsonb($2::uuid[]),
                'rows_before', $3::jsonb,
                'rows_after', ",
        rows_after!("$2"),
        ",
                'contribution_id', $4::uuid,
                'created_asset_id', $5::uuid)
          where id = $1"
    ))
    .bind(change)
    .bind(&undo.ids)
    .bind(&undo.rows_before)
    .bind(undo.contribution_id)
    .bind(undo.created_asset_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Um lançamento como a conta do livro lê (`owner`: a ação, ou o próprio
/// lançamento no livro de hoje). Também o da importação da B3 ([`super::imports`]).
#[derive(FromRow)]
pub(super) struct LineRow {
    pub(super) owner: Uuid,
    id: Uuid,
    asset_id: Uuid,
    seq: i64,
    kind: String,
    trade_date: Date,
    quantity: Decimal,
    unit_price: Option<Decimal>,
    fees: Decimal,
    fx_rate: Option<Decimal>,
}

impl LineRow {
    pub(super) fn line(&self) -> Result<BookLine, StoreError> {
        Ok(BookLine {
            id: self.id,
            asset_id: self.asset_id,
            entry: Entry {
                kind: Kind::parse(&self.kind).ok_or_else(|| decode_error(&self.kind))?,
                trade_date: self.trade_date,
                seq: self.seq,
                quantity: self.quantity,
                unit_price: self.unit_price,
                fees: self.fees,
                fx_rate: self.fx_rate.unwrap_or(Decimal::ONE),
            },
        })
    }
}

/// Os lançamentos de cada ação do livro `ids`, hoje: se estão como a ação
/// deixou e se o livro de cada ativo fecha com o desfazer. Sem a ação na
/// lista: o histórico dela não é do livro.
pub(super) async fn books_today(
    conn: &mut PgConnection,
    user: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, BookToday>, StoreError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    // Como deixou: o retrato bate; o aporte existe; o ativo de cada linha a
    // recriar existe; nenhuma outra linha usa a referência da importação dela.
    let left: Vec<(Uuid, bool)> = sqlx::query_as(concat!(
        "select c.id,
                ",
        rows_after!(change_ids!()),
        " = coalesce(c.undo_state -> 'rows_after', '[]'::jsonb)
                and (c.undo_state ->> 'contribution_id' is null
                     or (select count(*) from contributions k
                          where k.user_id = c.user_id
                            and k.id = (c.undo_state ->> 'contribution_id')::uuid) = 1)
                and (select count(*) from ",
        change_rows!(),
        " r left join assets a on a.id = r.asset_id
                      where r.asset_id is not null and a.id is null) = 0
                and (select count(*) from ",
        change_rows!(),
        " r join transactions o
                         on o.portfolio_id = r.portfolio_id and o.external_ref = r.external_ref
                      where o.id <> all(",
        change_ids!(),
        ")) = 0
           from assistant_changes c
          where c.user_id = $1 and c.id = any($2)"
    ))
    .bind(user)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let restored: Vec<LineRow> = sqlx::query_as(concat!(
        "select c.id as owner, r.id, r.asset_id, r.seq, r.kind, r.trade_date, r.quantity,
                r.unit_price, r.fees, r.fx_rate
           from assistant_changes c cross join ",
        change_rows!(),
        " r
          where c.user_id = $1 and c.id = any($2) and r.asset_id is not null"
    ))
    .bind(user)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let removed: Vec<(Uuid, Vec<Uuid>)> = sqlx::query_as(concat!(
        "select c.id, ",
        change_ids!(),
        " from assistant_changes c where c.user_id = $1 and c.id = any($2)"
    ))
    .bind(user)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let all_removed: Vec<Uuid> = removed.iter().flat_map(|(_, r)| r.clone()).collect();
    let restored_assets: Vec<Uuid> = restored.iter().map(|r| r.asset_id).collect();
    // O livro inteiro de cada ativo tocado.
    let current: Vec<LineRow> = sqlx::query_as(
        "select t.id as owner, t.id, t.asset_id, t.seq, t.kind, t.trade_date, t.quantity,
                t.unit_price, t.fees, t.fx_rate
           from transactions t
          where t.user_id = $1
            and (t.asset_id in (select x.asset_id from transactions x where x.id = any($2))
                 or t.asset_id = any($3))",
    )
    .bind(user)
    .bind(&all_removed)
    .bind(&restored_assets)
    .fetch_all(&mut *conn)
    .await?;
    let current: Vec<BookLine> = current
        .iter()
        .map(LineRow::line)
        .collect::<Result<_, _>>()?;
    let mut today = HashMap::with_capacity(left.len());
    for (id, as_left) in left {
        let gone: HashSet<Uuid> = removed
            .iter()
            .find(|(owner, _)| *owner == id)
            .map(|(_, r)| r.iter().copied().collect())
            .unwrap_or_default();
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

/// Trava os ativos que o desfazer da ação `id` toca, na ordem de sempre (a
/// mesma das transferências).
pub(super) async fn lock_book(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    id: Uuid,
) -> Result<(), StoreError> {
    sqlx::query(concat!(
        "select a.id from assets a
          where a.user_id = $1
            and a.id in (select t.asset_id from transactions t, assistant_changes c
                          where c.id = $2 and c.user_id = $1 and t.id = any(",
        change_ids!(),
        ")
                         union
                         select r.asset_id from assistant_changes c cross join ",
        change_rows!(),
        " r where c.id = $2 and c.user_id = $1)
          order by a.id for update of a"
    ))
    .bind(user)
    .bind(id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Volta a ação do livro, já conferida com os ativos travados: tira o que ela
/// lançou, recria as linhas de antes, apaga o aporte que ela criou, refaz cada
/// ativo tocado e, na transferência que criou o ativo no destino, tira o
/// ativo que ficou sem registro. `false`: o livro não fechou (nada se faz).
pub(super) async fn revert_book(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
    now: OffsetDateTime,
) -> Result<bool, StoreError> {
    let removed: Vec<(Option<Uuid>,)> = sqlx::query_as(concat!(
        "delete from transactions
          where user_id = $1
            and id = any((select ",
        change_ids!(),
        " from assistant_changes c where c.id = $2 and c.user_id = $1)::uuid[])
         returning asset_id"
    ))
    .bind(user)
    .bind(change.id)
    .fetch_all(&mut **tx)
    .await?;
    // A linha volta inteira, com o id, a ordem de entrada e a data de quando
    // entrou; o aporte dela, se ele ainda existe.
    let restored: Vec<(Option<Uuid>,)> = sqlx::query_as(concat!(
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
        change_rows!(),
        " r
           left join contributions k on k.id = r.contribution_id and k.user_id = r.user_id
          where c.id = $2 and c.user_id = $1 and r.user_id = $1
         returning asset_id"
    ))
    .bind(user)
    .bind(change.id)
    .fetch_all(&mut **tx)
    .await?;
    let undo: (Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "select (undo_state ->> 'contribution_id')::uuid, (undo_state ->> 'created_asset_id')::uuid
           from assistant_changes where id = $1 and user_id = $2",
    )
    .bind(change.id)
    .bind(user)
    .fetch_one(&mut **tx)
    .await?;
    let (contribution, created_asset) = undo;
    if let Some(contribution) = contribution {
        sqlx::query("delete from contributions where id = $1 and user_id = $2")
            .bind(contribution)
            .bind(user)
            .execute(&mut **tx)
            .await?;
    }
    let mut assets: Vec<Uuid> = removed
        .into_iter()
        .chain(restored)
        .filter_map(|(asset,)| asset)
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
    if let Some(asset) = created_asset {
        drop_if_empty(tx, user, asset, now).await?;
    }
    Ok(true)
}

/// O ativo que a transferência criou no destino sai, se não ficou com nada:
/// lançamento, aporte ou provento.
async fn drop_if_empty(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    asset: Uuid,
    now: OffsetDateTime,
) -> Result<(), StoreError> {
    let empty: Option<(Uuid,)> = sqlx::query_as(
        "select a.portfolio_id from assets a
          where a.id = $1 and a.user_id = $2
            and (select count(*) from transactions t where t.asset_id = a.id) = 0
            and (select count(*) from contribution_items i where i.asset_id = a.id) = 0
            and (select count(*) from income_events e where e.asset_id = a.id) = 0",
    )
    .bind(asset)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await?;
    if let Some((portfolio,)) = empty {
        delete_asset_in(tx, PortfolioId(portfolio), asset, now).await?;
    }
    Ok(())
}
