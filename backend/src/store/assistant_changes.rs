//! O histórico das ações de um assistente pelo MCP (migrações 0073, 0081,
//! 0082 e 0089; docs/mcp.md, "Desfazer"): seguir, deixar de seguir, adicionar
//! à carteira, escolher teto, a gestão da carteira — a carteira e as metas
//! dela ([`wallets`]) e o livro: lançamentos, aporte e transferência
//! ([`book`]) —, a importação da B3 ([`imports`]) e, desde a 0089, as ações
//! sobre linhas com id ou chave — objetivo, estratégia, provento, dado do IR,
//! titular, filtro guardado, pergunta ([`rows`]) — e os ajustes por valor
//! ([`settings`]). Uma linha por ação aceita que mudou alguma coisa, gravada
//! na mesma transação da ação ([`record_change`]), com o antes e o depois
//! (`domain::assistant_changes`), o alvo (`target`: o que a ação mudou) e,
//! quando desfeita, quando e por onde. As respostas do questionário continuam
//! em `answer_events`.
//!
//! O desfazer ([`Store::undo_assistant_change`]) é uma transação só: trava o
//! que a ação mudou, confere a regra com o estado travado, volta e marca
//! desfeita. A tela e o assistente leem o estado de hoje pela mesma conta
//! ([`Store::assistant_changes_blocked`]).
//!
//! A leitura aceita as linhas de uma versão mais nova (depois de uma volta de
//! versão): ação que esta não conhece ([`ChangeAction::Unknown`], com o código
//! guardado) e mercado ou símbolo nulos ou de outro mercado. Elas aparecem e
//! nunca se desfazem aqui.

mod book;
pub(crate) mod imports;
pub mod rows;
pub(crate) mod settings;
mod wallets;

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};
use sqlx::types::Json;
use sqlx::{FromRow, PgConnection, Postgres, Transaction as DbTransaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::market::{delete_follow, followed_since, in_universe, insert_follow};
use super::study_list::{delete_study, insert_study, study_since, STUDY_LIST_LIMIT};
use super::{
    ceiling_choice, delete_asset_in, ledger, lock_user, update_locked, AssetPatch, Store,
    StoreError,
};
use crate::domain::answers::{Client, Origin};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::assistant_changes::{
    blocked, ceiling_code, ceiling_from_code, AssetToday, Blocked, BookToday, ChangeAction,
    FieldsToday, FollowToday, PortfolioToday, Records, RowsToday, Today, UndoSkip, ValuesToday,
};

use crate::domain::ceiling::CeilingChoice;
use crate::domain::portfolio::PortfolioId;
use crate::follows::MAX_FOLLOWS;
use crate::store::answers::market_text;
pub(crate) use book::{rows_before, transaction_value};

/// O retrato de um ativo e do livro dele, para o desfazer da adição conferir
/// que nada mudou desde ela. Só colunas nomeadas — a identidade e o que a
/// pessoa edita —, as mesmas na gravação e na conferência: uma coluna nova
/// numa migração futura não faz toda adição antiga parecer mudada. Do ativo,
/// a identidade, o nome, o preço manual, a nota, a marca da B3, o teto, o
/// instrumento fiscal e o questionário (a quantidade e o custo saem do livro);
/// de cada lançamento, a identidade, o tipo, a data, a quantidade, o preço, a
/// taxa, a moeda e o câmbio, na ordem do livro. Montado e comparado só no
/// banco, para os números não passarem por ponto flutuante.
macro_rules! asset_snapshot {
    ($id:literal) => {
        concat!(
            "(select jsonb_build_object(
                    'asset', jsonb_build_object(
                        'id', sa.id, 'portfolio_id', sa.portfolio_id,
                        'asset_class', sa.asset_class, 'symbol', sa.symbol,
                        'treasury', sa.treasury, 'display_name', sa.display_name,
                        'manual_price', sa.manual_price, 'score_override', sa.score_override,
                        'listed_on_b3', sa.listed_on_b3, 'max_price', sa.max_price,
                        'ceiling_method', sa.ceiling_method,
                        'tax_instrument', sa.tax_instrument,
                        'tax_instrument_custom', sa.tax_instrument_custom,
                        'checklist_choice', sa.checklist_choice),
                    'book', coalesce((select jsonb_agg(jsonb_build_object(
                                                'id', st.id, 'kind', st.kind,
                                                'trade_date', st.trade_date,
                                                'quantity', st.quantity,
                                                'unit_price', st.unit_price, 'fees', st.fees,
                                                'currency', st.currency, 'fx_rate', st.fx_rate)
                                            order by st.seq)
                                        from transactions st where st.asset_id = sa.id),
                                     '[]'::jsonb))
                from assets sa where sa.id = ",
            $id,
            ")"
        )
    };
}

/// O teto de antes e o de depois, exatos, que o desfazer confere e restaura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CeilingUndo {
    pub before: CeilingChoice,
    pub after: CeilingChoice,
}

/// O que o desfazer de uma ação do livro precisa, lido na transação dela: os
/// lançamentos tocados, as linhas inteiras de antes (texto JSON do banco, sem
/// passar número por ponto flutuante; `[]` quando nada existia), o aporte e o
/// ativo que a transferência criou no destino.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BookUndo {
    pub ids: Vec<Uuid>,
    pub rows_before: String,
    pub contribution_id: Option<Uuid>,
    pub created_asset_id: Option<Uuid>,
}

/// Uma ação a registrar. O `id` vem de quem chama, que o devolve ao
/// assistente; o ativo, a carteira, o antes, o depois e o alvo a escrita
/// completa com o que gravou. Sem mercado e símbolo: a ação na carteira
/// (criar, editar, metas), o aporte de mais de um ativo e as ações da 0089
/// fora de um ativo (objetivo, IR, ajustes, filtros, perguntas).
#[derive(Debug, Clone)]
pub struct NewChange<'a> {
    pub id: Uuid,
    pub user: Uuid,
    pub client: &'a Client,
    pub action: ChangeAction,
    pub market: Option<Market>,
    pub symbol: Option<&'a str>,
    pub asset_class: Option<AssetClass>,
    pub portfolio: Option<PortfolioId>,
    pub asset_id: Option<Uuid>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    /// Só no teto.
    pub ceiling: Option<CeilingUndo>,
    /// O estado exato do desfazer, pequeno (as metas em pontos-base).
    pub state: Option<Value>,
    /// Só nas ações do livro.
    pub book: Option<BookUndo>,
    /// O que a ação mudou (`objective:<id>`, `darf:<titular>:<aaaa-mm>:<código>`,
    /// `alerts`…; migração 0089): a mais velha espera a mais nova no mesmo alvo
    /// ser desfeita ([`newer_on_target`]). Nas ações sobre linhas, o motor
    /// preenche pela tabela e pela chave ([`rows::record_rows`]).
    pub target: Option<String>,
    pub at: OffsetDateTime,
}

impl<'a> NewChange<'a> {
    /// A ação de um assistente, ainda sem o que a escrita completa.
    pub fn new(user: Uuid, client: &'a Client, action: ChangeAction, at: OffsetDateTime) -> Self {
        Self {
            id: Uuid::new_v4(),
            user,
            client,
            action,
            market: None,
            symbol: None,
            asset_class: None,
            portfolio: None,
            asset_id: None,
            before: None,
            after: None,
            ceiling: None,
            state: None,
            book: None,
            target: None,
            at,
        }
    }
}

/// Uma ação registrada, com o nome da carteira (se ela ainda existe).
#[derive(Debug, Clone, PartialEq)]
pub struct AssistantChange {
    pub id: Uuid,
    pub at: OffsetDateTime,
    pub client_name: Option<String>,
    pub action: ChangeAction,
    /// O código como está no banco: o de `action` ou, numa ação de versão
    /// mais nova, o que ela gravou.
    pub code: String,
    /// `b3`, `us`, `crypto`, `treasury`, `us_treasury` ou `manual`; nulo na
    /// ação da carteira e no aporte de mais de um ativo. Numa ação de versão
    /// mais nova, outro mercado ou nulo.
    pub market: Option<String>,
    /// Nulo na ação da carteira, no aporte de mais de um ativo, na renda fixa
    /// sem código e, talvez, numa ação de versão mais nova.
    pub symbol: Option<String>,
    pub asset_class: Option<AssetClass>,
    pub portfolio: Option<(PortfolioId, String)>,
    pub asset_id: Option<Uuid>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    /// O teto exato de antes e de depois (só no teto; a tela lê `before` e
    /// `after`).
    pub ceiling: Option<CeilingUndo>,
    /// O estado exato pequeno do desfazer (só nas metas).
    pub state: Option<Value>,
    pub undone: Option<(OffsetDateTime, Origin)>,
}

/// O mercado de [`market_text`], de volta.
pub fn market_of(text: &str) -> Option<Market> {
    [
        Market::B3,
        Market::Us,
        Market::Crypto,
        Market::Treasury,
        Market::UsTreasury,
        Market::Manual,
    ]
    .into_iter()
    .find(|m| market_text(*m) == text)
}

impl AssistantChange {
    /// O mercado gravado; `None` sem mercado ou com um que esta versão não
    /// conhece.
    pub fn market(&self) -> Option<Market> {
        self.market.as_deref().and_then(market_of)
    }

    fn follows(&self) -> bool {
        matches!(self.action, ChangeAction::Follow | ChangeAction::Unfollow)
    }
}

#[derive(FromRow)]
struct ChangeRow {
    id: Uuid,
    at: OffsetDateTime,
    client_name: Option<String>,
    action: String,
    market: Option<String>,
    symbol: Option<String>,
    asset_class: Option<String>,
    portfolio_id: Option<Uuid>,
    portfolio_name: Option<String>,
    asset_id: Option<Uuid>,
    before: Option<Json<Value>>,
    after: Option<Json<Value>>,
    ceiling_before: Option<String>,
    ceiling_after: Option<String>,
    state: Option<Json<Value>>,
    undone_at: Option<OffsetDateTime>,
    undone_origin: Option<String>,
}

impl TryFrom<ChangeRow> for AssistantChange {
    type Error = StoreError;

    fn try_from(r: ChangeRow) -> Result<Self, Self::Error> {
        let action = ChangeAction::read(&r.action);
        let undone = match (
            r.undone_at,
            r.undone_origin.as_deref().and_then(Origin::parse),
        ) {
            (Some(at), Some(origin)) => Some((at, origin)),
            _ => None,
        };
        let ceiling = match (
            r.ceiling_before.as_deref().and_then(ceiling_from_code),
            r.ceiling_after.as_deref().and_then(ceiling_from_code),
        ) {
            (Some(before), Some(after)) => Some(CeilingUndo { before, after }),
            _ => None,
        };
        Ok(AssistantChange {
            id: r.id,
            at: r.at,
            client_name: r.client_name,
            action,
            code: r.action,
            market: r.market,
            symbol: r.symbol,
            asset_class: r.asset_class.as_deref().and_then(AssetClass::parse),
            portfolio: r
                .portfolio_id
                .zip(r.portfolio_name)
                .map(|(id, name)| (PortfolioId(id), name)),
            asset_id: r.asset_id,
            before: r.before.map(|j| j.0),
            after: r.after.map(|j| j.0),
            ceiling,
            state: r.state.map(|j| j.0),
            undone,
        })
    }
}

/// As colunas de uma ação, com o nome da carteira.
macro_rules! change_select {
    () => {
        "select c.id, c.at, c.client_name, c.action, c.market, c.symbol, c.asset_class,
                c.portfolio_id, p.name as portfolio_name, c.asset_id, c.before, c.after,
                c.undo_state ->> 'ceiling_before' as ceiling_before,
                c.undo_state ->> 'ceiling_after' as ceiling_after,
                case when c.action = 'set_class_targets' then c.undo_state end as state,
                c.undone_at, c.undone_origin
           from assistant_changes c
           left join portfolios p on p.id = c.portfolio_id"
    };
}

fn changes(rows: Vec<ChangeRow>) -> Result<Vec<AssistantChange>, StoreError> {
    rows.into_iter().map(AssistantChange::try_from).collect()
}

fn count(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// Registra a ação na transação que a fez, com o alvo. Na adição, guarda junto
/// o retrato do ativo como ficou ([`asset_snapshot`]); no teto, as duas
/// escolhas exatas; nas metas, o estado pequeno; no livro, os lançamentos
/// ([`book`]). As ações sobre linhas gravam o desfazer delas depois
/// ([`rows::record_rows`]).
pub(crate) async fn record_change(
    conn: &mut PgConnection,
    change: &NewChange<'_>,
) -> Result<(), StoreError> {
    let state = change
        .ceiling
        .map(|c| {
            json!({
                "ceiling_before": ceiling_code(c.before),
                "ceiling_after": ceiling_code(c.after),
            })
        })
        .or_else(|| change.state.clone());
    sqlx::query(concat!(
        "insert into assistant_changes (id, user_id, client_key, client_name, action, market,
                                        symbol, asset_class, portfolio_id, asset_id, before,
                                        after, undo_state, at, target)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12,
                 case when $5 = 'add_asset' then ",
        asset_snapshot!("$10"),
        " else $14 end, $13, $15)"
    ))
    .bind(change.id)
    .bind(change.user)
    .bind(&change.client.key)
    .bind(&change.client.name)
    .bind(change.action.as_str())
    .bind(change.market.map(market_text))
    .bind(change.symbol)
    .bind(change.asset_class.map(AssetClass::as_str))
    .bind(change.portfolio.map(PortfolioId::as_uuid))
    .bind(change.asset_id)
    .bind(change.before.as_ref().map(Json))
    .bind(change.after.as_ref().map(Json))
    .bind(change.at)
    .bind(state.map(Json))
    .bind(change.target.as_deref())
    .execute(&mut *conn)
    .await?;
    if let Some(undo) = &change.book {
        book::record_book(conn, change.id, undo).await?;
    }
    Ok(())
}

// ------------------------------------------------------- estado de hoje --

/// O que a conta do estado de hoje lê dos seguidos e da lista de estudo.
#[derive(Debug, Default)]
struct Lists {
    b3: HashMap<String, OffsetDateTime>,
    us: HashMap<String, OffsetDateTime>,
    universe: HashSet<String>,
}

impl Lists {
    async fn load(
        conn: &mut PgConnection,
        user: Uuid,
        pending: &[&AssistantChange],
    ) -> Result<Self, StoreError> {
        let mut lists = Lists::default();
        let follows: Vec<&&AssistantChange> = pending.iter().filter(|c| c.follows()).collect();
        if follows.is_empty() {
            return Ok(lists);
        }
        if follows.iter().any(|c| c.market() == Some(Market::B3)) {
            lists.b3 = followed_since(conn, user).await?;
            let symbols: Vec<String> = follows
                .iter()
                .filter(|c| c.market() == Some(Market::B3))
                .filter_map(|c| c.symbol.clone())
                .collect();
            lists.universe = in_universe(conn, &symbols).await?;
        }
        if follows.iter().any(|c| c.market() == Some(Market::Us)) {
            lists.us = study_since(conn, user).await?;
        }
        Ok(lists)
    }

    fn today(&self, change: &AssistantChange) -> FollowToday {
        // Sem símbolo não há papel a conferir: nem seguido, nem disponível.
        let Some(symbol) = change.symbol.as_ref() else {
            return FollowToday {
                since: None,
                full: false,
                available: false,
            };
        };
        let (list, limit, available) = match change.market() {
            Some(Market::B3) => (&self.b3, MAX_FOLLOWS, self.universe.contains(symbol)),
            _ => (&self.us, STUDY_LIST_LIMIT, true),
        };
        FollowToday {
            since: list.get(symbol).copied(),
            full: list.len() >= limit,
            available,
        }
    }
}

/// Das ações `ids`, as que têm uma ação do assistente mais nova, ainda não
/// desfeita, no mesmo alvo: o mesmo papel, em seguir e deixar de seguir; o
/// mesmo ativo, em adicionar e teto; um lançamento em comum, no livro e na
/// importação da B3; a mesma carteira, na edição dela e nas metas (na
/// criação, qualquer ação nela); o mesmo `target`, nas ações da 0089 (o
/// mesmo objetivo, provento, mês do IR, ajuste, filtro, pergunta). Uma ação
/// de versão mais nova no mesmo ativo também segura: esta versão não sabe o
/// que ela mudou.
async fn newer_on_target(
    conn: &mut PgConnection,
    user: Uuid,
    ids: &[Uuid],
) -> Result<HashSet<Uuid>, StoreError> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    let known: Vec<&str> = ChangeAction::ALL.iter().map(|a| a.as_str()).collect();
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "select c.id from assistant_changes c
          where c.user_id = $1 and c.id = any($2)
            and exists (select 1 from assistant_changes n
                         where n.user_id = c.user_id and n.undone_at is null and n.at > c.at
                           and ((c.action in ('follow', 'unfollow')
                                 and n.action in ('follow', 'unfollow')
                                 and n.market = c.market and n.symbol = c.symbol)
                             or (c.action in ('add_asset', 'set_ceiling')
                                 and n.action in ('add_asset', 'set_ceiling')
                                 and n.asset_id = c.asset_id)
                             or (c.action in ('add_transaction', 'update_transaction',
                                              'delete_transaction', 'register_contribution',
                                              'transfer_position', 'b3_import')
                                 and (n.undo_state -> 'transaction_ids') ?| array(
                                     select jsonb_array_elements_text(
                                         c.undo_state -> 'transaction_ids')))
                             or (c.action = 'create_portfolio'
                                 and n.portfolio_id = c.portfolio_id)
                             or (c.action in ('update_portfolio', 'set_class_targets')
                                 and n.action = c.action
                                 and n.portfolio_id = c.portfolio_id)
                             or (c.target is not null and n.target = c.target)
                             or (n.action <> all($3) and n.asset_id = c.asset_id)))",
    )
    .bind(user)
    .bind(ids)
    .bind(&known)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// Os ativos adicionados, como estão hoje, pela ação. Os lançamentos que a
/// própria adição gravou (o livro do retrato: o ajuste da renda fixa por
/// valor, a compra do Treasury) não contam como registro da pessoa, nem os
/// cupons que o Prumo gera sozinho para o Treasury (`us_treasury`).
async fn assets_today(
    conn: &mut PgConnection,
    user: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, AssetToday>, StoreError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, i64, i64, i64, i64, bool)> = sqlx::query_as(concat!(
        "select c.id,
                (select count(*) from transactions t
                  where t.asset_id = a.id and t.kind = 'opening'),
                (select count(*) from transactions t
                  where t.asset_id = a.id and t.kind <> 'opening'
                    and t.id not in (
                        select (b ->> 'id')::uuid
                          from jsonb_array_elements(
                                   coalesce(c.undo_state -> 'book', '[]'::jsonb)) b)),
                (select count(*) from contribution_items i where i.asset_id = a.id),
                (select count(*) from income_events e
                  where e.asset_id = a.id and e.source <> 'us_treasury'),
                coalesce(c.undo_state = ",
        asset_snapshot!("a.id"),
        ", false)
           from assistant_changes c
           join assets a on a.id = c.asset_id and a.user_id = c.user_id
          where c.user_id = $1 and c.id = any($2)"
    ))
    .bind(user)
    .bind(ids)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, openings, others, contributions, income, as_added)| {
            let records = Records {
                openings: count(openings),
                others: count(others),
                contributions: count(contributions),
                income: count(income),
            };
            (id, AssetToday { records, as_added })
        })
        .collect())
}

/// O teto de hoje dos ativos das ações de teto, pela ação.
async fn ceilings_today(
    conn: &mut PgConnection,
    user: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, CeilingChoice>, StoreError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, Option<String>, Option<rust_decimal::Decimal>)> = sqlx::query_as(
        "select c.id, a.ceiling_method, a.max_price
           from assistant_changes c
           join assets a on a.id = c.asset_id and a.user_id = c.user_id
          where c.user_id = $1 and c.id = any($2)",
    )
    .bind(user)
    .bind(ids)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|(id, method, value)| Ok((id, ceiling_choice(method.as_deref(), value)?)))
        .collect()
}

/// O estado de hoje das ações pendentes, lido de uma vez por motor.
struct States {
    lists: Lists,
    assets: HashMap<Uuid, AssetToday>,
    ceilings: HashMap<Uuid, CeilingChoice>,
    created: HashMap<Uuid, PortfolioToday>,
    fields: HashMap<Uuid, FieldsToday>,
    books: HashMap<Uuid, BookToday>,
    imports: HashMap<Uuid, BookToday>,
    rows: HashMap<Uuid, RowsToday>,
    values: HashMap<Uuid, ValuesToday>,
}

impl States {
    async fn load(
        conn: &mut PgConnection,
        user: Uuid,
        pending: &[&AssistantChange],
    ) -> Result<Self, StoreError> {
        let of = |action: ChangeAction| -> Vec<Uuid> {
            pending
                .iter()
                .filter(|c| c.action == action)
                .map(|c| c.id)
                .collect()
        };
        let book_ids: Vec<Uuid> = pending
            .iter()
            .filter(|c| c.action.writes_book())
            .map(|c| c.id)
            .collect();
        Ok(Self {
            lists: Lists::load(conn, user, pending).await?,
            assets: assets_today(conn, user, &of(ChangeAction::AddAsset)).await?,
            ceilings: ceilings_today(conn, user, &of(ChangeAction::SetCeiling)).await?,
            created: wallets::created_today(conn, user, &of(ChangeAction::CreatePortfolio)).await?,
            fields: wallets::fields_today(conn, user, pending).await?,
            books: book::books_today(conn, user, &book_ids).await?,
            imports: imports::imports_today(conn, user, &of(ChangeAction::B3Import)).await?,
            rows: rows::rows_today(conn, user, pending).await?,
            values: settings::values_today(conn, user, pending).await?,
        })
    }

    /// Como a ação está hoje, pelo motor dela.
    fn today(&self, change: &AssistantChange) -> Today {
        let id = &change.id;
        match change.action {
            ChangeAction::Follow | ChangeAction::Unfollow => {
                Today::Follow(self.lists.today(change))
            }
            ChangeAction::AddAsset => Today::Asset(self.assets.get(id).copied()),
            ChangeAction::SetCeiling => Today::Ceiling(self.ceilings.get(id).copied()),
            ChangeAction::CreatePortfolio => Today::Portfolio(self.created.get(id).copied()),
            ChangeAction::UpdatePortfolio | ChangeAction::SetClassTargets => {
                Today::Fields(self.fields.get(id).copied())
            }
            ChangeAction::AddTransaction
            | ChangeAction::UpdateTransaction
            | ChangeAction::DeleteTransaction
            | ChangeAction::RegisterContribution
            | ChangeAction::TransferPosition => Today::Book(self.books.get(id).copied()),
            ChangeAction::B3Import => Today::Book(self.imports.get(id).copied()),
            ChangeAction::CreateObjective
            | ChangeAction::UpdateObjective
            | ChangeAction::DeleteObjective
            | ChangeAction::SetObjectiveStrategy
            | ChangeAction::AddIncome
            | ChangeAction::UpdateIncome
            | ChangeAction::DeleteIncome
            | ChangeAction::SetDarfPaid
            | ChangeAction::SetWithholding
            | ChangeAction::SetCarryforward
            | ChangeAction::CreateTaxpayer
            | ChangeAction::RenameTaxpayer
            | ChangeAction::SaveScreen
            | ChangeAction::DeleteScreen
            | ChangeAction::AddQuestion
            | ChangeAction::UpdateQuestion
            | ChangeAction::DeleteQuestion => Today::Rows(self.rows.get(id).copied()),
            ChangeAction::SetAssetLimit
            | ChangeAction::SetAnalysisRules
            | ChangeAction::SetIncomeAuto
            | ChangeAction::SetAlerts
            | ChangeAction::SetBasketSettings
            | ChangeAction::SetSeal => Today::Values(self.values.get(id).copied()),
            ChangeAction::Unknown => Today::Unknown,
        }
    }
}

/// Por que cada ação não se desfaz hoje, na ordem dada (`None` também na já
/// desfeita). A mesma conta da tela, do assistente e do desfazer, que a faz
/// com o estado travado.
async fn blocked_on(
    conn: &mut PgConnection,
    user: Uuid,
    changes: &[AssistantChange],
) -> Result<Vec<Option<Blocked>>, StoreError> {
    let pending: Vec<&AssistantChange> = changes.iter().filter(|c| c.undone.is_none()).collect();
    let ids: Vec<Uuid> = pending.iter().map(|c| c.id).collect();
    let newer = newer_on_target(conn, user, &ids).await?;
    let states = States::load(conn, user, &pending).await?;
    Ok(changes
        .iter()
        .map(|change| {
            if change.undone.is_some() {
                return None;
            }
            let today = states.today(change);
            let after = change.ceiling.map(|c| c.after);
            let newer = newer.contains(&change.id);
            blocked(change.action, change.at, after, newer, &today)
        })
        .collect())
}

// ------------------------------------------------------------- desfazer --

/// Trava o que a ação mudou: a pessoa (os limites e as listas dela), a lista
/// de carteiras, a carteira (metas), os ativos do livro, o ativo, se ainda
/// existe, as linhas da chave com o pai delas ([`rows::lock_rows`]) ou o que
/// um ajuste grava ([`settings::lock_values`]). Antes da própria ação, na
/// mesma ordem de quem apaga um ativo (o ativo, depois o histórico que aponta
/// para ele).
async fn lock_target(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
) -> Result<(), StoreError> {
    // A de versão mais nova não se desfaz aqui: nada a travar além dela.
    if change.action == ChangeAction::Unknown {
        return Ok(());
    }
    if change.follows() {
        return lock_user(tx, user).await;
    }
    if change.action.restores_rows() {
        return rows::lock_rows(tx, user, change).await;
    }
    if change.action.restores_values() {
        return settings::lock_values(tx, user, change).await;
    }
    match change.action {
        ChangeAction::CreatePortfolio | ChangeAction::UpdatePortfolio => {
            return super::portfolios::lock_person(tx, user).await;
        }
        ChangeAction::SetClassTargets => {
            return wallets::lock_portfolio(tx, user, change).await;
        }
        ChangeAction::B3Import => return imports::lock_import(tx, user, change.id).await,
        action if action.writes_book() => return book::lock_book(tx, user, change.id).await,
        // O Treasury tem cupons gerados: a trava dos automáticos da carteira
        // vem antes do ativo, na ordem da rodada que os regrava.
        ChangeAction::AddAsset if change.market() == Some(Market::UsTreasury) => {
            if let Some((portfolio, _)) = &change.portfolio {
                sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
                    .bind(super::income_auto::income_auto_lock(portfolio.as_uuid()))
                    .execute(&mut **tx)
                    .await?;
            }
        }
        _ => {}
    }
    if let Some(asset) = change.asset_id {
        sqlx::query("select 1 from assets where id = $1 and user_id = $2 for update")
            .bind(asset)
            .bind(user)
            .fetch_optional(&mut **tx)
            .await?;
    }
    Ok(())
}

/// Volta a ação, já conferida com o estado travado. `false`: o que ela mudou
/// não estava mais lá (nada se faz).
async fn revert(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
    now: OffsetDateTime,
) -> Result<bool, StoreError> {
    let portfolio = change.portfolio.as_ref().map(|(id, _)| *id);
    match (change.action, change.market()) {
        (ChangeAction::Follow | ChangeAction::Unfollow, market) => {
            let Some(symbol) = change.symbol.as_deref() else {
                return Ok(false);
            };
            revert_follow(tx, user, change, market, symbol, now).await
        }
        (ChangeAction::AddAsset, _) => {
            let (Some(portfolio), Some(asset)) = (portfolio, change.asset_id) else {
                return Ok(false);
            };
            // Os cupons que o Prumo gerou para o Treasury saem antes do ativo
            // (a ligação é `on delete set null`: ficariam órfãos), sob a trava
            // dos automáticos da carteira, tomada em `lock_target`.
            sqlx::query(
                "delete from income_events
                  where asset_id = $1 and portfolio_id = $2 and source = 'us_treasury'",
            )
            .bind(asset)
            .bind(portfolio.as_uuid())
            .execute(&mut **tx)
            .await?;
            // O livro do ativo é só o que a adição gravou (o retrato confere):
            // sai junto, para não ficar posição fantasma no IR.
            sqlx::query("delete from transactions where asset_id = $1 and portfolio_id = $2")
                .bind(asset)
                .bind(portfolio.as_uuid())
                .execute(&mut **tx)
                .await?;
            delete_asset_in(tx, portfolio, asset, now).await
        }
        (ChangeAction::SetCeiling, _) => {
            let (Some(portfolio), Some(asset), Some(ceiling)) =
                (portfolio, change.asset_id, change.ceiling)
            else {
                return Ok(false);
            };
            let Some(current) = ledger::lock_asset(tx, portfolio, asset).await? else {
                return Ok(false);
            };
            let patch = AssetPatch {
                ceiling: Some(ceiling.before),
                ..AssetPatch::default()
            };
            update_locked(tx, user, portfolio, &current, &patch).await?;
            Ok(true)
        }
        (ChangeAction::CreatePortfolio, _) => wallets::revert_created(tx, user, change).await,
        (ChangeAction::UpdatePortfolio, _) => wallets::revert_update(tx, user, change).await,
        (ChangeAction::SetClassTargets, _) => wallets::revert_targets(tx, user, change).await,
        (
            ChangeAction::AddTransaction
            | ChangeAction::UpdateTransaction
            | ChangeAction::DeleteTransaction
            | ChangeAction::RegisterContribution
            | ChangeAction::TransferPosition,
            _,
        ) => book::revert_book(tx, user, change, now).await,
        (ChangeAction::B3Import, _) => imports::revert_import(tx, user, change, now).await,
        (
            ChangeAction::CreateObjective
            | ChangeAction::UpdateObjective
            | ChangeAction::DeleteObjective
            | ChangeAction::SetObjectiveStrategy
            | ChangeAction::AddIncome
            | ChangeAction::UpdateIncome
            | ChangeAction::DeleteIncome
            | ChangeAction::SetDarfPaid
            | ChangeAction::SetWithholding
            | ChangeAction::SetCarryforward
            | ChangeAction::CreateTaxpayer
            | ChangeAction::RenameTaxpayer
            | ChangeAction::SaveScreen
            | ChangeAction::DeleteScreen
            | ChangeAction::AddQuestion
            | ChangeAction::UpdateQuestion
            | ChangeAction::DeleteQuestion,
            _,
        ) => rows::revert_rows(tx, user, change).await,
        (
            ChangeAction::SetAssetLimit
            | ChangeAction::SetAnalysisRules
            | ChangeAction::SetIncomeAuto
            | ChangeAction::SetAlerts
            | ChangeAction::SetBasketSettings
            | ChangeAction::SetSeal,
            _,
        ) => settings::revert_values(tx, user, change).await,
        // A regra já pula a de versão mais nova; aqui, nada se faz.
        (ChangeAction::Unknown, _) => Ok(false),
    }
}

/// Volta o seguir ou o deixar de seguir: na B3, os seguidos; fora, a lista de
/// estudo (com a classe que o deixar de seguir guardou).
async fn revert_follow(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    change: &AssistantChange,
    market: Option<Market>,
    symbol: &str,
    now: OffsetDateTime,
) -> Result<bool, StoreError> {
    let b3 = market == Some(Market::B3);
    match change.action {
        ChangeAction::Follow if b3 => delete_follow(tx, user, symbol).await,
        ChangeAction::Follow => Ok(delete_study(tx, user, symbol).await?.is_some()),
        _ if b3 => insert_follow(tx, user, symbol, now).await,
        _ => {
            let class = change.asset_class.unwrap_or(AssetClass::IntlStocks);
            insert_study(tx, user, symbol, class, now).await
        }
    }
}

/// Uma regra do banco recusou a volta (a linha de antes não cabe mais: a
/// referência já é de outra, o ativo dela saiu, o nome já é de outra):
/// `None`, e o desfazer pula sem nada gravado (quem chama descarta a
/// transação). Vale para a importação da B3 ([`imports`]) e para as linhas
/// ([`rows`]).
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

/// Uma ação travada até o fim da transação.
async fn lock_change(
    tx: &mut DbTransaction<'_, Postgres>,
    user: Uuid,
    id: Uuid,
) -> Result<Option<AssistantChange>, StoreError> {
    let row: Option<ChangeRow> = sqlx::query_as(concat!(
        change_select!(),
        " where c.user_id = $1 and c.id = $2 for update of c"
    ))
    .bind(user)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;
    row.map(AssistantChange::try_from).transpose()
}

impl Store {
    /// As ações desde `since` (todas com `None`), da mais nova (`c.at desc,
    /// c.id`), até `limit` (`None`: todas).
    pub async fn assistant_changes(
        &self,
        user: Uuid,
        since: Option<OffsetDateTime>,
        limit: Option<i64>,
    ) -> Result<Vec<AssistantChange>, StoreError> {
        let rows: Vec<ChangeRow> = sqlx::query_as(concat!(
            change_select!(),
            " where c.user_id = $1 and ($2::timestamptz is null or c.at >= $2)
              order by c.at desc, c.id limit $3"
        ))
        .bind(user)
        .bind(since)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        changes(rows)
    }

    /// As ações num ativo (mercado e símbolo), da mais nova.
    pub async fn assistant_changes_on(
        &self,
        user: Uuid,
        market: Market,
        symbol: &str,
        limit: i64,
    ) -> Result<Vec<AssistantChange>, StoreError> {
        let rows: Vec<ChangeRow> = sqlx::query_as(concat!(
            change_select!(),
            " where c.user_id = $1 and c.market = $2 and c.symbol = $3
              order by c.at desc, c.id limit $4"
        ))
        .bind(user)
        .bind(market_text(market))
        .bind(symbol)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        changes(rows)
    }

    /// Uma ação da pessoa (de outra pessoa = não existe).
    pub async fn assistant_change(
        &self,
        user: Uuid,
        id: Uuid,
    ) -> Result<Option<AssistantChange>, StoreError> {
        let row: Option<ChangeRow> = sqlx::query_as(concat!(
            change_select!(),
            " where c.user_id = $1 and c.id = $2"
        ))
        .bind(user)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(AssistantChange::try_from).transpose()
    }

    /// As ações ainda não desfeitas, da mais nova, até `limit`.
    pub async fn open_assistant_changes(
        &self,
        user: Uuid,
        limit: i64,
    ) -> Result<Vec<AssistantChange>, StoreError> {
        let rows: Vec<ChangeRow> = sqlx::query_as(concat!(
            change_select!(),
            " where c.user_id = $1 and c.undone_at is null
              order by c.at desc, c.id limit $2"
        ))
        .bind(user)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        changes(rows)
    }

    /// Quantas ações desde `since` (todas com `None`).
    pub async fn assistant_change_count(
        &self,
        user: Uuid,
        since: Option<OffsetDateTime>,
    ) -> Result<u32, StoreError> {
        let (total,): (i64,) = sqlx::query_as(
            "select count(*) from assistant_changes
              where user_id = $1 and ($2::timestamptz is null or at >= $2)",
        )
        .bind(user)
        .bind(since)
        .fetch_one(&self.pool)
        .await?;
        Ok(count(total))
    }

    /// Por que cada ação não se desfaz hoje, na ordem dada (`None` também na
    /// já desfeita).
    pub async fn assistant_changes_blocked(
        &self,
        user: Uuid,
        changes: &[AssistantChange],
    ) -> Result<Vec<Option<Blocked>>, StoreError> {
        let mut conn = self.pool.acquire().await?;
        blocked_on(&mut conn, user, changes).await
    }

    /// Desfaz a ação `id` da pessoa, se a regra deixa, numa transação só:
    /// trava o que ela mudou e a própria ação, confere a regra com o estado
    /// travado, volta e marca desfeita. Pulada, nada muda. Devolve a ação como
    /// ficou e, se não desfez, por quê; `None`: a ação não existe.
    pub async fn undo_assistant_change(
        &self,
        user: Uuid,
        id: Uuid,
        origin: Origin,
        now: OffsetDateTime,
    ) -> Result<Option<(AssistantChange, Option<UndoSkip>)>, StoreError> {
        let Some(seen) = self.assistant_change(user, id).await? else {
            return Ok(None);
        };
        let mut tx = self.pool.begin().await?;
        lock_target(&mut tx, user, &seen).await?;
        let Some(mut change) = lock_change(&mut tx, user, id).await? else {
            return Ok(None);
        };
        if change.undone.is_some() {
            return Ok(Some((change, Some(UndoSkip::AlreadyUndone))));
        }
        let reason = blocked_on(&mut tx, user, std::slice::from_ref(&change))
            .await?
            .pop()
            .flatten();
        if let Some(reason) = reason {
            return Ok(Some((change, Some(UndoSkip::Blocked(reason)))));
        }
        if !revert(&mut tx, user, &change, now).await? {
            // A conta acima já o teria visto; sob a trava, não acontece.
            return Ok(Some((
                change,
                Some(UndoSkip::Blocked(Blocked::ChangedLater)),
            )));
        }
        sqlx::query(
            "update assistant_changes set undone_at = $3, undone_origin = $4
              where user_id = $1 and id = $2",
        )
        .bind(user)
        .bind(id)
        .bind(now)
        .bind(origin.as_str())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        change.undone = Some((now, origin));
        Ok(Some((change, None)))
    }
}
