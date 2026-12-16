//! O livro de lançamentos no Postgres.
//!
//! Toda escrita segue o mesmo caminho, numa transação só: trava o ativo
//! (`for update`), grava/edita/apaga o lançamento, refaz a posição a partir do
//! livro inteiro daquele ativo (`domain::ledger`) e grava o resultado no cache
//! de `assets` (`quantity`, `cost_basis`, `realized_gain`). Se o livro recusar
//! — uma venda que passa da posição em alguma data, inclusive por causa de um
//! lançamento antigo editado ou apagado — a transação volta e nada muda.
//!
//! A leitura da carteira (e o stream ao vivo, que a recalcula a cada preço)
//! só lê o cache: o livro não é refeito na leitura.
//!
//! **Transferência entre carteiras** (resposta 1 do dono): duas pernas com o
//! mesmo `transfer_id`, `transfer_out` no ativo da origem e `transfer_in` no
//! ativo do destino, mesma data e quantidade. As duas levam o custo médio por
//! unidade da origem na data (`domain::ledger::transfer_price`). Quem mantém
//! esse preço em dia é o [`rebuild`]: ao refazer o ativo da origem, ele confere
//! o preço de cada `transfer_out` contra a posição de antes dela e, se mudou
//! (um lançamento antigo editado, por exemplo), troca o preço das duas pernas
//! e refaz também o ativo do destino — na mesma transação.

use std::collections::{HashMap, VecDeque};

use rust_decimal::Decimal;
use sqlx::{FromRow, Postgres, Transaction as DbTransaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::assistant_changes::{
    record_change, rows_before, transaction_value, BookUndo, NewChange,
};
use super::{decode_error, Asset, AssetRow, NewAsset, Store, StoreError};
use crate::domain::asset_class::AssetClass;
use crate::domain::assistant_changes::added_value;
use crate::domain::ledger::{self, Entry, Kind, Position};
use crate::domain::portfolio::{PortfolioId, Scope};

/// De onde veio o lançamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// Digitado pela pessoa (folha do ativo, cadastro, edição da quantidade).
    Manual,
    /// O "Já comprei" do plano.
    Plan,
    /// Importação do extrato da B3.
    B3Import,
    /// Criado pela migração 0010 a partir dos dados de antes do livro.
    Migration,
}

impl Source {
    pub const ALL: [Source; 4] = [
        Source::Manual,
        Source::Plan,
        Source::B3Import,
        Source::Migration,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Source::Manual => "manual",
            Source::Plan => "plan",
            Source::B3Import => "b3_import",
            Source::Migration => "migration",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Source::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

/// Um lançamento gravado.
#[derive(Debug, Clone, PartialEq)]
pub struct Transaction {
    pub id: Uuid,
    /// A carteira do lançamento ("Todas" lista os de todas).
    pub portfolio_id: PortfolioId,
    /// Ordem de entrada no livro.
    pub seq: i64,
    /// `None` depois que o ativo foi removido (o lançamento fica de histórico).
    pub asset_id: Option<Uuid>,
    pub symbol: Option<String>,
    pub asset_class: AssetClass,
    pub display_name: String,
    pub fields: TransactionFields,
    pub source: Source,
    pub external_ref: Option<String>,
    pub contribution_id: Option<Uuid>,
    /// As duas pernas de uma transferência entre carteiras têm o mesmo.
    pub transfer_id: Option<Uuid>,
    pub created_at: OffsetDateTime,
}

impl Transaction {
    /// O lançamento como o domínio o vê.
    pub fn entry(&self) -> Entry {
        self.fields.entry(self.seq)
    }
}

/// O que se escreve num lançamento (e o que o `PATCH` troca).
#[derive(Debug, Clone, PartialEq)]
pub struct TransactionFields {
    pub kind: Kind,
    pub trade_date: Date,
    pub quantity: Decimal,
    pub unit_price: Option<Decimal>,
    pub fees: Decimal,
    /// Moeda do preço e das taxas (`BRL`, `USD`…).
    pub currency: String,
    /// Reais por unidade de `currency`; `None` em reais.
    pub fx_rate: Option<Decimal>,
}

impl TransactionFields {
    /// Lançamento em reais, sem taxa.
    pub fn brl(
        kind: Kind,
        trade_date: Date,
        quantity: Decimal,
        unit_price: Option<Decimal>,
    ) -> Self {
        Self {
            kind,
            trade_date,
            quantity,
            unit_price,
            fees: Decimal::ZERO,
            currency: "BRL".into(),
            fx_rate: None,
        }
    }

    pub fn entry(&self, seq: i64) -> Entry {
        Entry {
            kind: self.kind,
            trade_date: self.trade_date,
            seq,
            quantity: self.quantity,
            unit_price: self.unit_price,
            fees: self.fees,
            fx_rate: self.fx_rate.unwrap_or(Decimal::ONE),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewTransaction {
    pub asset_id: Uuid,
    pub fields: TransactionFields,
    pub source: Source,
    pub external_ref: Option<String>,
    pub contribution_id: Option<Uuid>,
}

impl NewTransaction {
    pub fn manual(asset_id: Uuid, fields: TransactionFields) -> Self {
        Self {
            asset_id,
            fields,
            source: Source::Manual,
            external_ref: None,
            contribution_id: None,
        }
    }
}

/// Filtro da listagem; campos ausentes não filtram. As datas incluem as pontas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TransactionFilter {
    pub asset_id: Option<Uuid>,
    pub from: Option<Date>,
    pub to: Option<Date>,
}

/// O custo do saldo inicial de um ativo novo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpeningCost {
    /// A pessoa não disse: custo desconhecido.
    #[default]
    Unknown,
    /// Preço médio em reais, por unidade.
    AveragePrice(Decimal),
    /// Renda fixa por valor: quanto foi aplicado. O saldo inicial é o
    /// aplicado (preço 1) e a diferença até o valor de hoje é um ajuste —
    /// o rendimento, que não é custo.
    Invested(Decimal),
}

/// Teto da listagem: o livro de anos de B3 cabe; mais que isso, filtre por período.
pub const LIST_LIMIT: i64 = 5000;

macro_rules! transaction_columns {
    () => {
        "id, portfolio_id, seq, asset_id, symbol, asset_class, display_name, kind, trade_date, quantity, \
         unit_price, fees, currency, fx_rate, source, external_ref, contribution_id, transfer_id, created_at"
    };
}

#[derive(FromRow)]
struct TransactionRow {
    id: Uuid,
    portfolio_id: Uuid,
    seq: i64,
    asset_id: Option<Uuid>,
    symbol: Option<String>,
    asset_class: String,
    display_name: String,
    kind: String,
    trade_date: Date,
    quantity: Decimal,
    unit_price: Option<Decimal>,
    fees: Decimal,
    currency: String,
    fx_rate: Option<Decimal>,
    source: String,
    external_ref: Option<String>,
    contribution_id: Option<Uuid>,
    transfer_id: Option<Uuid>,
    created_at: OffsetDateTime,
}

impl TryFrom<TransactionRow> for Transaction {
    type Error = sqlx::Error;

    fn try_from(row: TransactionRow) -> Result<Self, Self::Error> {
        Ok(Transaction {
            id: row.id,
            portfolio_id: PortfolioId(row.portfolio_id),
            seq: row.seq,
            asset_id: row.asset_id,
            symbol: row.symbol,
            asset_class: AssetClass::parse(&row.asset_class)
                .ok_or_else(|| decode_error(&row.asset_class))?,
            display_name: row.display_name,
            fields: TransactionFields {
                kind: Kind::parse(&row.kind).ok_or_else(|| decode_error(&row.kind))?,
                trade_date: row.trade_date,
                quantity: row.quantity.normalize(),
                unit_price: row.unit_price.map(|p| p.normalize()),
                fees: row.fees,
                currency: row.currency,
                fx_rate: row.fx_rate.map(|r| r.normalize()),
            },
            source: Source::parse(&row.source).ok_or_else(|| decode_error(&row.source))?,
            external_ref: row.external_ref,
            contribution_id: row.contribution_id,
            transfer_id: row.transfer_id,
            created_at: row.created_at,
        })
    }
}

#[derive(FromRow)]
struct EntryRow {
    seq: i64,
    kind: String,
    trade_date: Date,
    quantity: Decimal,
    unit_price: Option<Decimal>,
    fees: Decimal,
    fx_rate: Option<Decimal>,
    transfer_id: Option<Uuid>,
}

/// Quantos ativos uma escrita refaz, no máximo, seguindo transferências
/// encadeadas (A → B → C…). Passar disso é um ciclo que não fecha.
const MAX_TRANSFER_HOPS: usize = 64;

mod transfers;

use transfers::delete_transfer;
pub(crate) use transfers::TRANSFER_ONLY;
pub use transfers::{NewTransfer, Transfer};

/// Hoje, no horário de Brasília — a data do negócio do que o Prumo grava
/// sozinho (cadastro, ajuste, "Já comprei"). A mesma conta da migração.
pub(crate) async fn today(tx: &mut DbTransaction<'_, Postgres>) -> Result<Date, StoreError> {
    let (today,): (Date,) = sqlx::query_as("select (now() at time zone 'America/Sao_Paulo')::date")
        .fetch_one(&mut **tx)
        .await?;
    Ok(today)
}

/// Grava o saldo inicial do ativo recém-cadastrado, datado hoje, pelo custo
/// de entrada; devolve o preço médio gravado, quando há. Não refaz a posição:
/// quem chama termina com [`rebuild`].
async fn insert_opening(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    portfolio: PortfolioId,
    asset: &Asset,
    quantity: Decimal,
    cost: OpeningCost,
) -> Result<Option<Decimal>, StoreError> {
    let date = today(tx).await?;
    let opening = |quantity, price| {
        NewTransaction::manual(
            asset.id,
            TransactionFields::brl(Kind::Opening, date, quantity, price),
        )
    };
    match cost {
        OpeningCost::Unknown => {
            insert_row(tx, user, portfolio, asset, &opening(quantity, None)).await?;
            Ok(None)
        }
        OpeningCost::AveragePrice(price) => {
            let row =
                insert_row(tx, user, portfolio, asset, &opening(quantity, Some(price))).await?;
            Ok(row.fields.unit_price)
        }
        OpeningCost::Invested(invested) => {
            insert_row(
                tx,
                user,
                portfolio,
                asset,
                &opening(invested, Some(Decimal::ONE)),
            )
            .await?;
            let growth = quantity - invested;
            if !growth.is_zero() {
                let adjustment = NewTransaction::manual(
                    asset.id,
                    TransactionFields::brl(Kind::Adjustment, date, growth, None),
                );
                insert_row(tx, user, portfolio, asset, &adjustment).await?;
            }
            Ok(None)
        }
    }
}

/// O ativo da carteira, travado até o fim da transação.
pub(crate) async fn lock_asset(
    tx: &mut DbTransaction<'_, Postgres>,
    portfolio: PortfolioId,
    id: Uuid,
) -> Result<Option<Asset>, StoreError> {
    let row: Option<AssetRow> = sqlx::query_as(concat!(
        "select ",
        asset_columns!(),
        " from assets where portfolio_id = $1 and id = $2 for update"
    ))
    .bind(portfolio.as_uuid())
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(Asset::try_from).transpose()?)
}

/// Grava um lançamento do ativo (já travado) na carteira dele. Não refaz a
/// posição: quem chama termina com [`rebuild`].
pub(crate) async fn insert_row(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    portfolio: PortfolioId,
    asset: &Asset,
    new: &NewTransaction,
) -> Result<Transaction, StoreError> {
    insert_entry(tx, user, portfolio, asset, new, None).await
}

async fn insert_entry(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    portfolio: PortfolioId,
    asset: &Asset,
    new: &NewTransaction,
    transfer_id: Option<Uuid>,
) -> Result<Transaction, StoreError> {
    let f = &new.fields;
    let result: Result<TransactionRow, sqlx::Error> = sqlx::query_as(concat!(
        "insert into transactions
            (id, user_id, portfolio_id, asset_id, symbol, asset_class, display_name, kind, trade_date,
             quantity, unit_price, fees, currency, fx_rate, source, external_ref, contribution_id,
             transfer_id)
         values ($1, $2, $17, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $18)
         returning ",
        transaction_columns!()
    ))
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(asset.id)
    .bind(&asset.symbol)
    .bind(asset.asset_class.as_str())
    .bind(&asset.display_name)
    .bind(f.kind.as_str())
    .bind(f.trade_date)
    .bind(f.quantity)
    .bind(f.unit_price)
    .bind(f.fees)
    .bind(&f.currency)
    .bind(f.fx_rate)
    .bind(new.source.as_str())
    .bind(&new.external_ref)
    .bind(new.contribution_id)
    .bind(portfolio.as_uuid())
    .bind(transfer_id)
    .fetch_one(&mut **tx)
    .await;
    match result {
        Ok(row) => Ok(Transaction::try_from(row)?),
        Err(error) if super::is_unique_violation(&error) => Err(StoreError::Duplicate),
        Err(error) => Err(error.into()),
    }
}

/// Refaz a posição do ativo a partir do livro inteiro e grava o cache; segue
/// as transferências cujo preço mudou e refaz o ativo do destino delas. Erro
/// do livro (em qualquer um dos ativos) desfaz a transação de quem chamou.
pub(crate) async fn rebuild(
    tx: &mut DbTransaction<'_, Postgres>,
    asset_id: Uuid,
) -> Result<Position, StoreError> {
    let mut pending = VecDeque::new();
    let position = rebuild_one(tx, asset_id, &mut pending).await?;
    let mut hops = 0;
    while let Some(next) = pending.pop_front() {
        hops += 1;
        if hops > MAX_TRANSFER_HOPS {
            return Err(StoreError::Invalid(
                "Transferencias encadeadas demais para refazer.".into(),
            ));
        }
        sqlx::query("select id from assets where id = $1 for update")
            .bind(next)
            .execute(&mut **tx)
            .await?;
        rebuild_one(tx, next, &mut pending).await?;
    }
    Ok(position)
}

/// Refaz um ativo. Cada `transfer_out` cujo preço não é o custo médio de antes
/// dela ganha o preço certo (nas duas pernas), e o ativo do destino entra em
/// `pending`.
async fn rebuild_one(
    tx: &mut DbTransaction<'_, Postgres>,
    asset_id: Uuid,
    pending: &mut VecDeque<Uuid>,
) -> Result<Position, StoreError> {
    let rows: Vec<EntryRow> = sqlx::query_as(
        "select seq, kind, trade_date, quantity, unit_price, fees, fx_rate, transfer_id
           from transactions where asset_id = $1 order by trade_date, seq",
    )
    .bind(asset_id)
    .fetch_all(&mut **tx)
    .await?;
    let entries = rows
        .iter()
        .map(|r| {
            Ok(Entry {
                kind: Kind::parse(&r.kind).ok_or_else(|| decode_error(&r.kind))?,
                trade_date: r.trade_date,
                seq: r.seq,
                quantity: r.quantity,
                unit_price: r.unit_price,
                fees: r.fees,
                fx_rate: r.fx_rate.unwrap_or(Decimal::ONE),
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;
    let steps = ledger::replay(&entries).map_err(StoreError::Ledger)?;
    let mut before = Position::EMPTY;
    for step in &steps {
        if step.entry.kind == Kind::TransferOut {
            let price = ledger::transfer_price(&before);
            if price != step.entry.unit_price {
                let row = rows.iter().find(|r| r.seq == step.entry.seq);
                if let Some(transfer) = row.and_then(|r| r.transfer_id) {
                    let destinations: Vec<(Option<Uuid>,)> = sqlx::query_as(
                        "update transactions set unit_price = $2
                          where transfer_id = $1
                         returning case when kind = 'transfer_in' then asset_id end",
                    )
                    .bind(transfer)
                    .bind(price)
                    .fetch_all(&mut **tx)
                    .await?;
                    for (destination,) in destinations {
                        match destination {
                            Some(id) if id != asset_id && !pending.contains(&id) => {
                                pending.push_back(id);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        before = step.position;
    }
    let position = steps.last().map_or(Position::EMPTY, |s| s.position);
    sqlx::query(
        "update assets set quantity = $2, cost_basis = $3, realized_gain = $4, updated_at = now()
          where id = $1",
    )
    .bind(asset_id)
    .bind(position.quantity)
    .bind(position.cost_basis)
    .bind(position.realized_gain)
    .execute(&mut **tx)
    .await?;
    Ok(position)
}

/// Um lançamento, lido na transação de quem escreve.
async fn transaction_in(
    tx: &mut DbTransaction<'_, Postgres>,
    portfolio: PortfolioId,
    id: Uuid,
) -> Result<Option<Transaction>, StoreError> {
    let row: Option<TransactionRow> = sqlx::query_as(concat!(
        "select ",
        transaction_columns!(),
        " from transactions where portfolio_id = $1 and id = $2"
    ))
    .bind(portfolio.as_uuid())
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(Transaction::try_from).transpose()?)
}

/// A ação do assistente num lançamento do ativo, completa com o que a escrita
/// gravou: o ativo (se ainda existe; sem ele, o símbolo da foto do
/// lançamento), a carteira, o antes, o depois e o livro do desfazer.
pub(crate) fn book_change<'a>(
    change: &NewChange<'a>,
    portfolio: PortfolioId,
    asset: Option<&'a Asset>,
    shown: &'a Transaction,
    values: (Option<serde_json::Value>, Option<serde_json::Value>),
    book: BookUndo,
) -> NewChange<'a> {
    let (before, after) = values;
    NewChange {
        market: asset.map(Asset::market),
        symbol: asset.map_or(shown.symbol.as_deref(), |a| a.symbol.as_deref()),
        asset_class: Some(shown.asset_class),
        portfolio: Some(portfolio),
        asset_id: asset.map(|a| a.id),
        before,
        after,
        book: Some(book),
        ..change.clone()
    }
}

/// Data no futuro não é negócio que aconteceu.
async fn check_date(tx: &mut DbTransaction<'_, Postgres>, date: Date) -> Result<(), StoreError> {
    if date > today(tx).await? {
        return Err(StoreError::Invalid(
            "A data do lancamento nao pode ser no futuro.".into(),
        ));
    }
    Ok(())
}

/// O ajuste que leva a quantidade do ativo (travado) a `quantity`, datado
/// hoje. Nada se a quantidade já é essa.
pub(crate) async fn adjust_to(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    portfolio: PortfolioId,
    asset: &Asset,
    quantity: Decimal,
) -> Result<bool, StoreError> {
    let delta = quantity - asset.quantity;
    if delta.is_zero() {
        return Ok(false);
    }
    let date = today(tx).await?;
    insert_row(
        tx,
        user,
        portfolio,
        asset,
        &NewTransaction::manual(
            asset.id,
            TransactionFields::brl(Kind::Adjustment, date, delta, None),
        ),
    )
    .await?;
    Ok(true)
}

impl Store {
    /// Lançamentos do alcance, do mais novo para o mais antigo (data, depois
    /// ordem de entrada), até [`LIST_LIMIT`].
    pub async fn transactions(
        &self,
        scope: &Scope,
        filter: TransactionFilter,
    ) -> Result<Vec<Transaction>, StoreError> {
        let rows: Vec<TransactionRow> = sqlx::query_as(concat!(
            "select ",
            transaction_columns!(),
            " from transactions
              where portfolio_id = any($1)
                and ($2::uuid is null or asset_id = $2)
                and ($3::date is null or trade_date >= $3)
                and ($4::date is null or trade_date <= $4)
              order by trade_date desc, seq desc
              limit $5"
        ))
        .bind(scope.ids())
        .bind(filter.asset_id)
        .bind(filter.from)
        .bind(filter.to)
        .bind(LIST_LIMIT)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(Transaction::try_from)
            .collect::<Result<_, _>>()?)
    }

    /// Um lançamento da carteira (de outra carteira = não existe).
    pub async fn transaction(
        &self,
        portfolio: PortfolioId,
        id: Uuid,
    ) -> Result<Option<Transaction>, StoreError> {
        let row: Option<TransactionRow> = sqlx::query_as(concat!(
            "select ",
            transaction_columns!(),
            " from transactions where portfolio_id = $1 and id = $2"
        ))
        .bind(portfolio.as_uuid())
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Transaction::try_from).transpose()?)
    }

    /// A posição em cache de cada ativo do alcance. Uma leitura indexada de
    /// `assets`, sem tocar no livro: é o que a carteira (e o stream) usa.
    pub async fn positions(&self, scope: &Scope) -> Result<HashMap<Uuid, Position>, StoreError> {
        let rows: Vec<(Uuid, Decimal, Option<Decimal>, Option<Decimal>)> = sqlx::query_as(
            "select id, quantity, cost_basis, realized_gain from assets where portfolio_id = any($1)",
        )
        .bind(scope.ids())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, quantity, cost_basis, realized_gain)| {
                (
                    id,
                    Position {
                        quantity: quantity.normalize(),
                        cost_basis: cost_basis.map(|c| c.normalize()),
                        realized_gain: realized_gain.map(|r| r.normalize()),
                    },
                )
            })
            .collect())
    }

    /// Grava um lançamento e refaz a posição. `NotFound` se o ativo não é da
    /// carteira; [`StoreError::Ledger`] se o livro não fecha. Com `change` (o
    /// assistente), a ação entra no histórico na mesma transação.
    pub async fn insert_transaction(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        new: &NewTransaction,
        change: Option<&NewChange<'_>>,
    ) -> Result<Transaction, StoreError> {
        let mut tx = self.pool.begin().await?;
        let asset = lock_asset(&mut tx, portfolio, new.asset_id)
            .await?
            .ok_or(StoreError::NotFound)?;
        check_date(&mut tx, new.fields.trade_date).await?;
        let stored = insert_row(&mut tx, user, portfolio, &asset, new).await?;
        rebuild(&mut tx, asset.id).await?;
        if let Some(change) = change {
            let book = BookUndo {
                ids: vec![stored.id],
                rows_before: "[]".to_owned(),
                ..BookUndo::default()
            };
            let values = (None, Some(transaction_value(&stored)));
            let change = book_change(change, portfolio, Some(&asset), &stored, values, book);
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(stored)
    }

    /// Troca os campos de um lançamento e refaz a posição desde o começo:
    /// mexer num lançamento antigo muda tudo o que vem depois dele. A perna de
    /// uma transferência não passa por aqui ([`Store::update_transfer`]).
    ///
    /// Com `change` (o assistente), a edição que mudou alguma coisa entra no
    /// histórico na mesma transação, com a linha inteira de antes.
    pub async fn update_transaction(
        &self,
        portfolio: PortfolioId,
        id: Uuid,
        fields: &TransactionFields,
        change: Option<&NewChange<'_>>,
    ) -> Result<Option<Transaction>, StoreError> {
        let mut tx = self.pool.begin().await?;
        let owner: Option<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "select asset_id, transfer_id from transactions where portfolio_id = $1 and id = $2",
        )
        .bind(portfolio.as_uuid())
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((asset_id, transfer_id)) = owner else {
            return Ok(None);
        };
        if transfer_id.is_some() || fields.kind.is_transfer() {
            return Err(StoreError::Invalid(TRANSFER_ONLY.into()));
        }
        let asset_id = asset_id.ok_or_else(|| {
            StoreError::Invalid("O ativo deste lancamento foi removido; so da para apagar.".into())
        })?;
        // Trava o ativo antes de tocar no lançamento: duas edições do mesmo
        // ativo entram uma de cada vez.
        let asset = lock_asset(&mut tx, portfolio, asset_id)
            .await?
            .ok_or(StoreError::NotFound)?;
        check_date(&mut tx, fields.trade_date).await?;
        let before = transaction_in(&mut tx, portfolio, id)
            .await?
            .ok_or(StoreError::NotFound)?;
        let rows = rows_before(&mut tx, &[id]).await?;
        let row: TransactionRow = sqlx::query_as(concat!(
            "update transactions set
                kind = $3, trade_date = $4, quantity = $5, unit_price = $6, fees = $7,
                currency = $8, fx_rate = $9
              where portfolio_id = $1 and id = $2
              returning ",
            transaction_columns!()
        ))
        .bind(portfolio.as_uuid())
        .bind(id)
        .bind(fields.kind.as_str())
        .bind(fields.trade_date)
        .bind(fields.quantity)
        .bind(fields.unit_price)
        .bind(fields.fees)
        .bind(&fields.currency)
        .bind(fields.fx_rate)
        .fetch_one(&mut *tx)
        .await?;
        rebuild(&mut tx, asset_id).await?;
        let stored = Transaction::try_from(row)?;
        if let Some(change) = change.filter(|_| before.fields != stored.fields) {
            let book = BookUndo {
                ids: vec![id],
                rows_before: rows,
                ..BookUndo::default()
            };
            let values = (
                Some(transaction_value(&before)),
                Some(transaction_value(&stored)),
            );
            let change = book_change(change, portfolio, Some(&asset), &stored, values, book);
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(Some(stored))
    }

    /// Apaga um lançamento e refaz a posição. Apagar a compra que sustenta
    /// uma venda posterior é recusado. Apagar uma perna de transferência apaga
    /// as duas (e refaz os dois ativos). Com `change` (o assistente), entra no
    /// histórico na mesma transação, com as linhas inteiras que o desfazer
    /// recria.
    pub async fn delete_transaction(
        &self,
        portfolio: PortfolioId,
        id: Uuid,
        change: Option<&NewChange<'_>>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin().await?;
        let Some(current) = transaction_in(&mut tx, portfolio, id).await? else {
            return Ok(false);
        };
        let ids: Vec<Uuid> = match current.transfer_id {
            Some(transfer) => {
                // As duas pernas: os dois ativos travados na ordem de sempre,
                // antes de ler o que o desfazer recria.
                let legs: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
                    "select id, asset_id from transactions where transfer_id = $1 order by seq",
                )
                .bind(transfer)
                .fetch_all(&mut *tx)
                .await?;
                let assets: Vec<Option<Uuid>> = legs.iter().map(|(_, asset)| *asset).collect();
                transfers::lock_all(&mut tx, &assets).await?;
                legs.into_iter().map(|(leg, _)| leg).collect()
            }
            None => vec![id],
        };
        let asset = match current.asset_id {
            Some(asset_id) => lock_asset(&mut tx, portfolio, asset_id).await?,
            None => None,
        };
        let rows = match change {
            Some(_) => rows_before(&mut tx, &ids).await?,
            None => String::new(),
        };
        if let Some(transfer) = current.transfer_id {
            delete_transfer(&mut tx, transfer).await?;
        } else {
            sqlx::query("delete from transactions where portfolio_id = $1 and id = $2")
                .bind(portfolio.as_uuid())
                .bind(id)
                .execute(&mut *tx)
                .await?;
            if let Some(asset) = &asset {
                rebuild(&mut tx, asset.id).await?;
            }
        }
        if let Some(change) = change {
            let book = BookUndo {
                ids,
                rows_before: rows,
                ..BookUndo::default()
            };
            let values = (Some(transaction_value(&current)), None);
            let change = book_change(change, portfolio, asset.as_ref(), &current, values, book);
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    /// Cadastra o ativo e, com quantidade, o saldo inicial dele no livro. Com
    /// `change` (o assistente), a adição entra no histórico na mesma
    /// transação, com o depois lido do que foi gravado e o retrato do ativo e
    /// do livro que o desfazer confere.
    pub async fn insert_asset_with_opening(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        new: &NewAsset,
        cost: OpeningCost,
        change: Option<&NewChange<'_>>,
    ) -> Result<Asset, StoreError> {
        let mut tx = self.pool.begin().await?;
        let asset = super::insert_asset_row(&mut tx, user, portfolio, new).await?;
        let (quantity, average_price) = if new.quantity.is_zero() {
            (asset.quantity, None)
        } else {
            let price =
                insert_opening(&mut tx, user, portfolio, &asset, new.quantity, cost).await?;
            (rebuild(&mut tx, asset.id).await?.quantity, price)
        };
        if let Some(change) = change {
            let change = NewChange {
                asset_class: Some(asset.asset_class),
                portfolio: Some(portfolio),
                asset_id: Some(asset.id),
                after: Some(added_value(
                    quantity,
                    average_price,
                    asset.ceiling,
                    asset
                        .symbol
                        .is_none()
                        .then_some(asset.display_name.as_str()),
                )),
                ..change.clone()
            };
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(Asset { quantity, ..asset })
    }
}
