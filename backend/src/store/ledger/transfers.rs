//! Transferência entre carteiras da mesma pessoa (resposta 1 do dono): as
//! cotas saem de um ativo de uma carteira e entram no ativo do mesmo papel
//! noutra, com o custo médio da origem. Não é venda (nada é realizado, o IR
//! não vê evento) nem aporte em "Todas" (a saída e a entrada se anulam no
//! fluxo). Método em `docs/alocacao.md`, "Transferência entre carteiras".
//!
//! Duas linhas em `transactions` com o mesmo `transfer_id`: `transfer_out` na
//! origem e `transfer_in` no destino, mesma data e quantidade. O preço das
//! duas (o custo médio por unidade da origem na data) quem escreve é o
//! [`super::rebuild`] da origem, e ele o mantém em dia quando o livro da
//! origem muda. Toda escrita aqui trava os dois ativos (na ordem do id, para
//! duas transferências opostas não se travarem uma à outra) e refaz os dois.

use rust_decimal::Decimal;
use sqlx::{Postgres, Transaction as DbTransaction};
use time::Date;
use uuid::Uuid;

use serde_json::json;

use super::super::assistant_changes::{
    record_change, rows_before, transaction_value, BookUndo, NewChange,
};
use super::super::{insert_asset_row, Asset, AssetRow, NewAsset, Store, StoreError};
use super::{
    book_change, check_date, insert_entry, rebuild, NewTransaction, Transaction, TransactionFields,
    TransactionRow,
};
use crate::domain::assistant_changes::decimal_text;
use crate::domain::ledger::{check_for_unit, Kind};
use crate::domain::portfolio::PortfolioId;

/// A recusa de mexer numa perna como se fosse um lançamento comum (sem
/// acento: atravessa log).
pub(crate) const TRANSFER_ONLY: &str =
    "Transferencia entre carteiras se lanca e se edita pela transferencia: so a data e a quantidade mudam, nas duas pernas.";

/// O pedido de transferência: o ativo da carteira de origem, a carteira de
/// destino, a data e a quantidade (o saldo em reais, na renda fixa por valor).
#[derive(Debug, Clone, PartialEq)]
pub struct NewTransfer {
    pub asset_id: Uuid,
    pub to: PortfolioId,
    pub trade_date: Date,
    pub quantity: Decimal,
}

/// Uma transferência gravada: as duas pernas e o ativo do destino.
#[derive(Debug, Clone, PartialEq)]
pub struct Transfer {
    pub id: Uuid,
    pub out: Transaction,
    pub into: Transaction,
    /// O ativo do destino recebeu as cotas agora mesmo (não existia).
    pub created_asset: bool,
}

/// Trava os ativos (na ordem do id) até o fim da transação.
pub(super) async fn lock_all(
    tx: &mut DbTransaction<'_, Postgres>,
    ids: &[Option<Uuid>],
) -> Result<(), StoreError> {
    let mut ids: Vec<Uuid> = ids.iter().flatten().copied().collect();
    ids.sort();
    ids.dedup();
    sqlx::query("select id from assets where id = any($1) order by id for update")
        .bind(&ids)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// As duas pernas de uma transferência: (origem, destino).
async fn legs(
    tx: &mut DbTransaction<'_, Postgres>,
    transfer: Uuid,
) -> Result<(Transaction, Transaction), StoreError> {
    let rows: Vec<TransactionRow> = sqlx::query_as(concat!(
        "select ",
        transaction_columns!(),
        " from transactions where transfer_id = $1 order by kind desc"
    ))
    .bind(transfer)
    .fetch_all(&mut **tx)
    .await?;
    let mut legs = rows
        .into_iter()
        .map(Transaction::try_from)
        .collect::<Result<Vec<_>, _>>()?;
    // `transfer_out` > `transfer_in` na ordem do texto: a origem vem primeiro.
    match (legs.pop(), legs.pop()) {
        (Some(into), Some(out))
            if out.fields.kind == Kind::TransferOut && into.fields.kind == Kind::TransferIn =>
        {
            Ok((out, into))
        }
        _ => Err(StoreError::NotFound),
    }
}

/// O ativo do mesmo papel na carteira de destino: mesma classe e símbolo (sem
/// símbolo, a renda fixa por valor, o mesmo nome).
async fn destination_of(
    tx: &mut DbTransaction<'_, Postgres>,
    to: PortfolioId,
    source: &Asset,
) -> Result<Option<Asset>, StoreError> {
    let row: Option<AssetRow> = sqlx::query_as(concat!(
        "select ",
        asset_columns!(),
        " from assets
          where portfolio_id = $1 and asset_class = $2
            and (symbol = $3 or (symbol is null and $3::text is null and display_name = $4))
          order by created_at, id limit 1"
    ))
    .bind(to.as_uuid())
    .bind(source.asset_class.as_str())
    .bind(&source.symbol)
    .bind(&source.display_name)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(Asset::try_from).transpose()?)
}

/// Cria no destino o ativo do mesmo papel, com o cadastro da origem: nome,
/// marca da B3, Tesouro, preço manual, nota, teto, instrumento do IR e as
/// respostas dos checklists (as perguntas são da pessoa).
async fn copy_asset(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    to: PortfolioId,
    source: &Asset,
) -> Result<Asset, StoreError> {
    let created = insert_asset_row(
        tx,
        user,
        to,
        &NewAsset {
            asset_class: source.asset_class,
            symbol: source.symbol.clone(),
            display_name: source.display_name.clone(),
            quantity: Decimal::ZERO,
            manual_price: source.manual_price,
            score_override: source.score_override,
            listed_on_b3: source.listed_on_b3,
            treasury: source.treasury,
            ceiling: source.ceiling,
        },
    )
    .await?;
    sqlx::query(
        "update assets set tax_instrument = s.tax_instrument, tax_instrument_custom = s.tax_instrument_custom,
                checklist_choice = s.checklist_choice
           from assets s where assets.id = $1 and s.id = $2",
    )
    .bind(created.id)
    .bind(source.id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "insert into asset_answers (asset_id, question_id, answer, origin, client_key,
                                    client_name, note, updated_at)
         select $1, question_id, answer, origin, client_key, client_name, note, updated_at
           from asset_answers where asset_id = $2",
    )
    .bind(created.id)
    .bind(source.id)
    .execute(&mut **tx)
    .await?;
    Ok(created)
}

fn leg(asset: &Asset, kind: Kind, date: Date, quantity: Decimal) -> NewTransaction {
    NewTransaction::manual(asset.id, TransactionFields::brl(kind, date, quantity, None))
}

/// Confere a quantidade contra a unidade do ativo (inteira na B3, centésimos
/// no Tesouro…).
fn check_unit(asset: &Asset, quantity: Decimal) -> Result<(), StoreError> {
    check_for_unit(
        Kind::TransferOut,
        quantity,
        None,
        asset.market().unit_kind(),
    )
    .map_err(|message| StoreError::Invalid(message.into()))
}

/// Apaga as duas pernas e refaz os dois ativos. O destino que já vendeu as
/// cotas recebidas recusa (o livro dele não fecha) e nada muda.
pub(crate) async fn delete_transfer(
    tx: &mut DbTransaction<'_, Postgres>,
    transfer: Uuid,
) -> Result<(), StoreError> {
    let assets: Vec<(Option<Uuid>, String)> = sqlx::query_as(
        "select asset_id, kind from transactions where transfer_id = $1 order by kind desc",
    )
    .bind(transfer)
    .fetch_all(&mut **tx)
    .await?;
    let ids: Vec<Option<Uuid>> = assets.iter().map(|(id, _)| *id).collect();
    lock_all(tx, &ids).await?;
    sqlx::query("delete from transactions where transfer_id = $1")
        .bind(transfer)
        .execute(&mut **tx)
        .await?;
    // Origem primeiro (`transfer_out` vem antes na ordem do texto, decrescente).
    for id in ids.into_iter().flatten() {
        rebuild(tx, id).await?;
    }
    Ok(())
}

impl Store {
    /// Transfere `new.quantity` do ativo da carteira `from` para a carteira
    /// `new.to`, da mesma pessoa. Sem o papel no destino, o ativo é criado com
    /// o cadastro da origem. Quantidade além da posição na data:
    /// [`StoreError::Ledger`]; carteira de destino que não é da pessoa, é a
    /// mesma ou está arquivada: [`StoreError::Invalid`].
    pub async fn transfer(
        &self,
        user: Uuid,
        from: PortfolioId,
        new: &NewTransfer,
        change: Option<&NewChange<'_>>,
    ) -> Result<Transfer, StoreError> {
        if new.to == from {
            return Err(StoreError::Invalid(
                "A carteira de destino e a mesma de origem.".into(),
            ));
        }
        let mut tx = self.pool.begin().await?;
        let destination: Option<(bool, String)> = sqlx::query_as(
            "select archived_at is not null, name from portfolios where id = $1 and user_id = $2",
        )
        .bind(new.to.as_uuid())
        .bind(user)
        .fetch_optional(&mut *tx)
        .await?;
        let destination_name = match destination {
            None => {
                return Err(StoreError::Invalid(
                    "A carteira de destino nao existe.".into(),
                ))
            }
            Some((true, _)) => {
                return Err(StoreError::Invalid(
                    "A carteira de destino esta arquivada.".into(),
                ))
            }
            Some((false, name)) => name,
        };
        let source = self
            .asset(&crate::domain::portfolio::Scope::One(from), new.asset_id)
            .await?
            .ok_or(StoreError::NotFound)?;
        check_unit(&source, new.quantity)?;
        check_date(&mut tx, new.trade_date).await?;
        let (target, created_asset) = match destination_of(&mut tx, new.to, &source).await? {
            Some(found) if found.market() != source.market() => {
                return Err(StoreError::Invalid(
                    "O mesmo papel na carteira de destino esta cadastrado em outro mercado; acerte o cadastro antes de transferir.".into(),
                ));
            }
            Some(found) => (found, false),
            None => (copy_asset(&mut tx, user, new.to, &source).await?, true),
        };
        lock_all(&mut tx, &[Some(source.id), Some(target.id)]).await?;
        let id = Uuid::new_v4();
        let out = leg(&source, Kind::TransferOut, new.trade_date, new.quantity);
        insert_entry(&mut tx, user, from, &source, &out, Some(id)).await?;
        let into = leg(&target, Kind::TransferIn, new.trade_date, new.quantity);
        insert_entry(&mut tx, user, new.to, &target, &into, Some(id)).await?;
        // A origem escreve o preço nas duas pernas; o destino é refeito com ele.
        rebuild(&mut tx, source.id).await?;
        rebuild(&mut tx, target.id).await?;
        let (out, into) = legs(&mut tx, id).await?;
        if let Some(change) = change {
            let book = BookUndo {
                ids: vec![out.id, into.id],
                rows_before: "[]".to_owned(),
                contribution_id: None,
                created_asset_id: created_asset.then_some(target.id),
            };
            let after = json!({
                "transfer_id": id,
                "to_portfolio_id": new.to.as_uuid(),
                "to_portfolio": destination_name,
                "trade_date": transaction_value(&out)["trade_date"],
                "quantity": decimal_text(new.quantity),
                "created_asset": created_asset,
            });
            let change = book_change(change, from, Some(&source), &out, (None, Some(after)), book);
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(Transfer {
            id,
            out,
            into,
            created_asset,
        })
    }

    /// Muda a data e/ou a quantidade de uma transferência pela perna `leg` da
    /// carteira: as duas pernas mudam juntas e os dois ativos são refeitos.
    /// `None` se a perna não é da carteira ou não é de transferência.
    pub async fn update_transfer(
        &self,
        portfolio: PortfolioId,
        leg_id: Uuid,
        trade_date: Option<Date>,
        quantity: Option<Decimal>,
        change: Option<&NewChange<'_>>,
    ) -> Result<Option<Transfer>, StoreError> {
        let mut tx = self.pool.begin().await?;
        let found: Option<(Option<Uuid>,)> = sqlx::query_as(
            "select transfer_id from transactions where portfolio_id = $1 and id = $2",
        )
        .bind(portfolio.as_uuid())
        .bind(leg_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((Some(id),)) = found else {
            return Ok(None);
        };
        let (out, into) = legs(&mut tx, id).await?;
        lock_all(&mut tx, &[out.asset_id, into.asset_id]).await?;
        let date = trade_date.unwrap_or(out.fields.trade_date);
        let quantity = quantity.unwrap_or(out.fields.quantity);
        check_date(&mut tx, date).await?;
        if let Some(source) = out.asset_id {
            let asset: AssetRow = sqlx::query_as(concat!(
                "select ",
                asset_columns!(),
                " from assets where id = $1"
            ))
            .bind(source)
            .fetch_one(&mut *tx)
            .await?;
            check_unit(&Asset::try_from(asset)?, quantity)?;
        }
        let rows = rows_before(&mut tx, &[out.id, into.id]).await?;
        let before = if out.id == leg_id {
            out.clone()
        } else {
            into.clone()
        };
        sqlx::query(
            "update transactions set trade_date = $2, quantity = $3 where transfer_id = $1",
        )
        .bind(id)
        .bind(date)
        .bind(quantity)
        .execute(&mut *tx)
        .await?;
        for asset in [out.asset_id, into.asset_id].into_iter().flatten() {
            rebuild(&mut tx, asset).await?;
        }
        let (out, into) = legs(&mut tx, id).await?;
        let changed = (date, quantity) != (before.fields.trade_date, before.fields.quantity);
        if let Some(change) = change.filter(|_| changed) {
            let shown = if out.id == leg_id { &out } else { &into };
            let asset = match shown.asset_id {
                Some(asset_id) => super::lock_asset(&mut tx, portfolio, asset_id).await?,
                None => None,
            };
            let book = BookUndo {
                ids: vec![out.id, into.id],
                rows_before: rows,
                ..BookUndo::default()
            };
            let values = (
                Some(transaction_value(&before)),
                Some(transaction_value(shown)),
            );
            let change = book_change(change, portfolio, asset.as_ref(), shown, values, book);
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(Some(Transfer {
            id,
            out,
            into,
            created_asset: false,
        }))
    }
}
