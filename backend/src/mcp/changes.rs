//! As ações do assistente com histórico e "Desfazer" (docs/mcp.md,
//! "Desfazer"): o registro de cada ação aceita que mudou alguma coisa, o
//! estado de hoje de cada uma (se desfaz, ou por que pula) e o desfazer, que
//! a tela (`POST /assistants/changes/{id}/undo`) e o próprio assistente
//! (`undo_last_batch`) usam. A regra pura mora em `domain::assistant_changes`.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use super::tools::{undo_batch, Ctx, Outcome, Refusal};
use crate::domain::answers::Origin;
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::assistant_changes::{
    blocked, ceiling_from_value, ceiling_value, Blocked, ChangeAction, Records, Today,
};
use crate::domain::ceiling::CeilingChoice;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::follows::{self, Follow, MAX_FOLLOWS};
use crate::http::assistants::ChangeDto;
use crate::service::QuoteService;
use crate::store::assistant_changes::{AssistantChange, NewChange};
use crate::store::study_list::STUDY_LIST_LIMIT;
use crate::store::{AssetPatch, Store, StoreError};

/// Uma ação nova do assistente da chamada, sem carteira, ativo, antes nem
/// depois (quem chama completa).
pub(super) fn new_change<'a>(
    ctx: &'a Ctx<'_>,
    action: ChangeAction,
    market: Market,
    symbol: &'a str,
) -> NewChange<'a> {
    NewChange {
        user: ctx.user,
        client: ctx.client,
        action,
        market,
        symbol,
        asset_class: None,
        portfolio: None,
        asset_id: None,
        before: None,
        after: None,
        at: ctx.now,
    }
}

/// Por que um desfazer não desfez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoSkip {
    Blocked(Blocked),
    AlreadyUndone,
}

impl UndoSkip {
    pub fn as_str(self) -> &'static str {
        match self {
            UndoSkip::Blocked(reason) => reason.as_str(),
            UndoSkip::AlreadyUndone => "already_undone",
        }
    }

    /// A frase para o assistente repassar.
    fn sentence(self) -> &'static str {
        match self {
            UndoSkip::Blocked(Blocked::HasRecords) => {
                "o ativo já tem lançamento, aporte ou provento depois da adição"
            }
            UndoSkip::Blocked(Blocked::ChangedLater) => "a pessoa mudou isso depois",
            UndoSkip::Blocked(Blocked::Limit) => "voltar a seguir passaria do limite",
            UndoSkip::AlreadyUndone => "essa mudança já tinha sido desfeita",
        }
    }
}

/// O que um desfazer fez, com a ação como ficou.
#[derive(Debug, Clone)]
pub struct UndoReport {
    pub undone: bool,
    pub skip: Option<UndoSkip>,
    pub change: AssistantChange,
    /// Por que a ação, como ficou, não se desfaz (para a tela).
    pub blocked: Option<Blocked>,
}

impl UndoReport {
    fn skipped(change: AssistantChange, skip: UndoSkip) -> Self {
        let blocked = match skip {
            UndoSkip::Blocked(reason) => Some(reason),
            UndoSkip::AlreadyUndone => None,
        };
        Self {
            undone: false,
            skip: Some(skip),
            change,
            blocked,
        }
    }
}

/// O que o estado de hoje das ações precisa ler, só do que elas pedem.
#[derive(Debug, Default)]
struct World {
    follows: HashSet<String>,
    study: HashSet<String>,
    ceilings: HashMap<Uuid, CeilingChoice>,
    records: HashMap<Uuid, Records>,
}

impl World {
    async fn load(
        store: &Store,
        user: Uuid,
        changes: &[AssistantChange],
    ) -> Result<Self, StoreError> {
        let mut world = World::default();
        let pending: Vec<&AssistantChange> =
            changes.iter().filter(|c| c.undone.is_none()).collect();
        let follows = pending
            .iter()
            .any(|c| matches!(c.action, ChangeAction::Follow | ChangeAction::Unfollow));
        if follows {
            world.follows = store
                .market_follows(user)
                .await?
                .into_iter()
                .map(|(symbol, _)| symbol)
                .collect();
            world.study = store
                .study_list(user)
                .await?
                .into_iter()
                .map(|entry| entry.symbol)
                .collect();
        }
        if pending.iter().any(|c| c.action == ChangeAction::SetCeiling) {
            // Todas as carteiras, arquivadas inclusive: o ativo não sumiu.
            let ids = store
                .portfolios(user)
                .await?
                .into_iter()
                .map(|p| p.id)
                .collect();
            world.ceilings = store
                .assets(&Scope::All { user, ids })
                .await?
                .into_iter()
                .map(|a| (a.id, a.ceiling))
                .collect();
        }
        let added: Vec<Uuid> = pending
            .iter()
            .filter(|c| c.action == ChangeAction::AddAsset)
            .filter_map(|c| c.asset_id)
            .collect();
        world.records = store.asset_records(user, &added).await?;
        Ok(world)
    }

    fn today(&self, change: &AssistantChange) -> Today {
        match change.action {
            ChangeAction::Follow | ChangeAction::Unfollow => match change.market() {
                Market::B3 => Today::Follow {
                    followed: self.follows.contains(&change.symbol),
                    full: self.follows.len() >= MAX_FOLLOWS,
                },
                _ => Today::Follow {
                    followed: self.study.contains(&change.symbol),
                    full: self.study.len() >= STUDY_LIST_LIMIT,
                },
            },
            ChangeAction::AddAsset => Today::Asset(
                change
                    .asset_id
                    .and_then(|id| self.records.get(&id).copied()),
            ),
            ChangeAction::SetCeiling => Today::Ceiling(
                change
                    .asset_id
                    .and_then(|id| self.ceilings.get(&id))
                    .map(|choice| ceiling_value(*choice)),
            ),
        }
    }

    /// Por que a ação não se desfaz hoje (`None` também na já desfeita).
    fn blocked(&self, change: &AssistantChange) -> Option<Blocked> {
        if change.undone.is_some() {
            return None;
        }
        blocked(change.action, change.after.as_ref(), &self.today(change))
    }
}

/// Por que cada ação não se desfaz hoje, na ordem dada.
pub async fn blocked_now(
    store: &Store,
    user: Uuid,
    changes: &[AssistantChange],
) -> Result<Vec<Option<Blocked>>, StoreError> {
    let world = World::load(store, user, changes).await?;
    Ok(changes.iter().map(|c| world.blocked(c)).collect())
}

/// As ações com o estado de hoje, como a tela e o assistente leem.
pub async fn change_dtos(
    store: &Store,
    user: Uuid,
    changes: &[AssistantChange],
) -> Result<Vec<ChangeDto>, StoreError> {
    let blocked = blocked_now(store, user, changes).await?;
    Ok(changes
        .iter()
        .zip(blocked)
        .map(|(change, blocked)| ChangeDto::new(change, blocked))
        .collect())
}

/// Desfaz a ação `id` da pessoa, se a regra deixa; `None`: não existe.
pub async fn undo(
    store: &Store,
    quotes: &QuoteService,
    user: Uuid,
    id: Uuid,
    origin: Origin,
    now: OffsetDateTime,
) -> Result<Option<UndoReport>, StoreError> {
    let Some(change) = store.assistant_change(user, id).await? else {
        return Ok(None);
    };
    if change.undone.is_some() {
        return Ok(Some(UndoReport::skipped(change, UndoSkip::AlreadyUndone)));
    }
    let world = World::load(store, user, std::slice::from_ref(&change)).await?;
    if let Some(reason) = world.blocked(&change) {
        return Ok(Some(UndoReport::skipped(change, UndoSkip::Blocked(reason))));
    }
    // Marca antes de mexer: dois desfazer ao mesmo tempo não desfazem duas vezes.
    if !store.claim_assistant_undo(user, id, origin, now).await? {
        return Ok(Some(UndoReport::skipped(change, UndoSkip::AlreadyUndone)));
    }
    match apply(store, quotes, user, &change, now).await {
        Ok(None) => {}
        Ok(Some(reason)) => {
            store.release_assistant_undo(user, id).await?;
            return Ok(Some(UndoReport::skipped(change, UndoSkip::Blocked(reason))));
        }
        Err(error) => {
            if let Err(release) = store.release_assistant_undo(user, id).await {
                tracing::error!(error = %release, "marca de desfazer nao voltou");
            }
            return Err(error);
        }
    }
    let change = store.assistant_change(user, id).await?.unwrap_or(change);
    Ok(Some(UndoReport {
        undone: true,
        skip: None,
        change,
        blocked: None,
    }))
}

/// Volta a ação; `Some`: no meio do caminho, a regra pulou.
async fn apply(
    store: &Store,
    quotes: &QuoteService,
    user: Uuid,
    change: &AssistantChange,
    now: OffsetDateTime,
) -> Result<Option<Blocked>, StoreError> {
    let portfolio = change.portfolio.as_ref().map(|(id, _)| *id);
    match change.action {
        ChangeAction::Follow => {
            let removed = match change.market() {
                Market::B3 => follows::unfollow_b3(store, quotes, user, &change.symbol).await?,
                _ => follows::unfollow_us(store, user, &change.symbol).await?,
            };
            Ok((!removed).then_some(Blocked::ChangedLater))
        }
        ChangeAction::Unfollow => {
            let followed = match change.market() {
                Market::B3 => follows::follow_b3(store, quotes, user, &change.symbol, now).await?,
                _ => {
                    let class = change.asset_class.unwrap_or(AssetClass::IntlStocks);
                    Some(follows::follow_us(store, user, &change.symbol, class, now).await?)
                }
            };
            Ok(follow_again(followed))
        }
        ChangeAction::AddAsset => undo_add(store, quotes, portfolio, change.asset_id).await,
        ChangeAction::SetCeiling => {
            undo_ceiling(
                store,
                user,
                portfolio,
                change.asset_id,
                change.before.as_ref(),
            )
            .await
        }
    }
}

/// Voltar a seguir: entrou agora, ou por que não.
fn follow_again(followed: Option<Follow>) -> Option<Blocked> {
    match followed {
        Some(Follow::Added) => None,
        Some(Follow::Full) => Some(Blocked::Limit),
        // Já seguia de novo, ou o papel saiu do universo.
        Some(Follow::Kept) | None => Some(Blocked::ChangedLater),
    }
}

async fn undo_add(
    store: &Store,
    quotes: &QuoteService,
    portfolio: Option<PortfolioId>,
    asset: Option<Uuid>,
) -> Result<Option<Blocked>, StoreError> {
    let (Some(portfolio), Some(asset)) = (portfolio, asset) else {
        return Ok(Some(Blocked::ChangedLater));
    };
    if !store.delete_asset(portfolio, asset).await? {
        return Ok(Some(Blocked::ChangedLater));
    }
    // O streamer deixa de acompanhar o símbolo, se ninguém mais o tem.
    quotes.live().resync();
    Ok(None)
}

async fn undo_ceiling(
    store: &Store,
    user: Uuid,
    portfolio: Option<PortfolioId>,
    asset: Option<Uuid>,
    before: Option<&Value>,
) -> Result<Option<Blocked>, StoreError> {
    let (Some(portfolio), Some(asset), Some(before)) =
        (portfolio, asset, before.and_then(ceiling_from_value))
    else {
        return Ok(Some(Blocked::ChangedLater));
    };
    let patch = AssetPatch {
        ceiling: Some(before),
        ..AssetPatch::default()
    };
    let updated = store.update_asset(user, portfolio, asset, &patch).await?;
    Ok(updated.is_none().then_some(Blocked::ChangedLater))
}

// ------------------------------------------------------ undo_last_batch --

/// A frase de uma ação desfeita.
fn undone_sentence(change: &AssistantChange) -> String {
    let symbol = &change.symbol;
    match change.action {
        ChangeAction::Follow => format!("Desfeito: o Prumo deixou de seguir {symbol}."),
        ChangeAction::Unfollow => format!("Desfeito: o Prumo voltou a seguir {symbol}."),
        ChangeAction::AddAsset => match &change.portfolio {
            Some((_, name)) => format!("Desfeito: {symbol} saiu da carteira {name}."),
            None => format!("Desfeito: {symbol} saiu da carteira."),
        },
        ChangeAction::SetCeiling => {
            format!("Desfeito: o teto de {symbol} voltou ao que era antes.")
        }
    }
}

/// O resultado de um desfazer, como o assistente lê.
pub(super) fn report_json(report: &UndoReport) -> Value {
    let message = match report.skip {
        None => undone_sentence(&report.change),
        Some(skip) => format!(
            "Nada foi desfeito em {}: {}.",
            report.change.symbol,
            skip.sentence()
        ),
    };
    json!({
        "kind": "change",
        "undone": u32::from(report.undone),
        "skipped": u32::from(!report.undone),
        "reason": report.skip.map(UndoSkip::as_str),
        "change": ChangeDto::new(&report.change, report.blocked),
        "message": message,
    })
}

/// `undo_last_batch`: desfaz a mudança mais nova de assistente ainda não
/// desfeita, de qualquer tipo — um lote de respostas ou uma ação.
pub(super) async fn undo_last(ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let batch = ctx.store.latest_open_mcp_batch(ctx.user).await?;
    let change = ctx.store.latest_open_assistant_change(ctx.user).await?;
    let change = match (batch, change) {
        (None, None) => {
            let mut outcome = Outcome::ok(json!({
                "kind": null, "undone": 0, "skipped": 0, "undo_batch_id": null,
                "message": "Não há mudança de assistente para desfazer.",
            }));
            outcome.count = Some(0);
            return Ok(outcome);
        }
        (Some(batch), Some(change)) if batch.at >= change.at => {
            return undo_batch(ctx, batch).await
        }
        (Some(batch), None) => return undo_batch(ctx, batch).await,
        (_, Some(change)) => change,
    };
    let report = undo(
        ctx.store,
        &ctx.services.quotes,
        ctx.user,
        change.id,
        Origin::Mcp,
        ctx.now,
    )
    .await?
    .ok_or_else(|| Refusal::new("refused_not_found", "A mudança não existe mais."))?;
    let mut outcome = Outcome::ok(report_json(&report)).about(change.market(), &change.symbol);
    outcome.count = Some(u32::from(report.undone));
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn following_again_says_why_it_did_not() {
        assert_eq!(follow_again(Some(Follow::Added)), None);
        assert_eq!(follow_again(Some(Follow::Full)), Some(Blocked::Limit));
        assert_eq!(
            follow_again(Some(Follow::Kept)),
            Some(Blocked::ChangedLater)
        );
        assert_eq!(follow_again(None), Some(Blocked::ChangedLater));
    }

    #[test]
    fn skip_reasons_read_as_the_contract() {
        assert_eq!(UndoSkip::AlreadyUndone.as_str(), "already_undone");
        assert_eq!(
            UndoSkip::Blocked(Blocked::HasRecords).as_str(),
            "has_records"
        );
        assert_eq!(UndoSkip::Blocked(Blocked::Limit).as_str(), "limit");
    }
}
