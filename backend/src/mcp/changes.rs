//! As ações do assistente com histórico e "Desfazer" (docs/mcp.md,
//! "Desfazer"): a ação nova que cada escrita grava junto com o que mudou, o
//! estado de hoje de cada uma (se desfaz, ou por que pula) e o desfazer, que
//! a tela (`POST /assistants/changes/{id}/undo`) e o próprio assistente
//! (`undo_last_batch`) usam. A regra pura mora em `domain::assistant_changes`;
//! a transação do desfazer, em `store::assistant_changes`.

use serde_json::{json, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use super::tools::{batch_outcome, Ctx, Outcome, Refusal};
use crate::domain::answers::Origin;
use crate::domain::asset_class::Market;
use crate::domain::assistant_changes::{Blocked, ChangeAction, UndoSkip};
use crate::http::assistants::ChangeDto;
use crate::service::QuoteService;
use crate::store::answers::{BatchSummary, UndoTarget};
use crate::store::assistant_changes::{AssistantChange, NewChange};
use crate::store::{Store, StoreError};

/// Quantas mudanças abertas de cada tipo o `undo_last_batch` olha, da mais
/// nova, atrás de uma que se desfaça.
const OPEN_LOOKED: i64 = 100;

/// Uma ação nova do assistente da chamada, com id novo e sem carteira, ativo,
/// antes nem depois (a escrita completa com o que gravou).
pub(super) fn new_change<'a>(
    ctx: &'a Ctx<'_>,
    action: ChangeAction,
    market: Market,
    symbol: &'a str,
) -> NewChange<'a> {
    NewChange {
        id: Uuid::new_v4(),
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
        ceiling: None,
        at: ctx.now,
    }
}

/// A frase de um motivo de não desfazer, para o assistente repassar.
fn skip_sentence(skip: UndoSkip) -> &'static str {
    match skip {
        UndoSkip::Blocked(Blocked::HasRecords) => {
            "o ativo já tem lançamento, aporte ou provento depois da adição"
        }
        UndoSkip::Blocked(Blocked::ChangedLater) => "a pessoa mudou isso depois",
        UndoSkip::Blocked(Blocked::Limit) => "voltar a seguir passaria do limite",
        UndoSkip::Blocked(Blocked::NewerVersion) => {
            "foi feita por uma versão mais nova do Prumo e só se desfaz nela"
        }
        UndoSkip::AlreadyUndone => "essa mudança já tinha sido desfeita",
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

/// As ações com o estado de hoje, como a tela e o assistente leem.
pub async fn change_dtos(
    store: &Store,
    user: Uuid,
    changes: &[AssistantChange],
) -> Result<Vec<ChangeDto>, StoreError> {
    let blocked = store.assistant_changes_blocked(user, changes).await?;
    Ok(changes
        .iter()
        .zip(blocked)
        .map(|(change, blocked)| ChangeDto::new(change, blocked))
        .collect())
}

/// Desfaz a ação `id` da pessoa, se a regra deixa (numa transação só, no
/// banco); `None`: não existe. A cotação e o streamer vêm depois de gravado.
pub async fn undo(
    store: &Store,
    quotes: &QuoteService,
    user: Uuid,
    id: Uuid,
    origin: Origin,
    now: OffsetDateTime,
) -> Result<Option<UndoReport>, StoreError> {
    let Some((change, skip)) = store.undo_assistant_change(user, id, origin, now).await? else {
        return Ok(None);
    };
    if skip.is_none() && change.market() == Some(Market::B3) {
        match change.action {
            // Voltou a seguir: cotação agora (o streamer refaz a assinatura);
            // falha não é erro.
            ChangeAction::Unfollow => {
                if let Some(symbol) = change.symbol.as_deref() {
                    let _ = quotes.quote_now(Market::B3, symbol).await;
                }
            }
            // Deixou de seguir, ou o ativo saiu: o streamer deixa de
            // acompanhar o símbolo, se ninguém mais o tem.
            ChangeAction::Follow | ChangeAction::AddAsset => quotes.live().resync(),
            ChangeAction::SetCeiling | ChangeAction::Unknown => {}
        }
    }
    Ok(Some(UndoReport {
        undone: skip.is_none(),
        skip,
        blocked: skip.and_then(UndoSkip::blocked),
        change,
    }))
}

// ------------------------------------------------------ undo_last_batch --

/// Onde nada foi desfeito: "em FORT3"; sem símbolo (ação de versão mais
/// nova), "nessa mudança".
fn skipped_where(change: &AssistantChange) -> String {
    match change.symbol.as_deref() {
        Some(symbol) => format!("em {symbol}"),
        None => "nessa mudança".to_owned(),
    }
}

/// A frase de uma ação desfeita.
fn undone_sentence(change: &AssistantChange) -> String {
    let symbol = change.symbol.as_deref().unwrap_or("o ativo");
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
        // A regra nunca deixa desfazer a de versão mais nova aqui.
        ChangeAction::Unknown => "Desfeito.".to_owned(),
    }
}

/// O nome de uma ação na frase do que ficou como está.
fn action_words(action: ChangeAction) -> &'static str {
    match action {
        ChangeAction::Follow => "seguir",
        ChangeAction::Unfollow => "deixar de seguir",
        ChangeAction::AddAsset => "adicionar à carteira",
        ChangeAction::SetCeiling => "teto",
        ChangeAction::Unknown => "mudança de uma versão mais nova do Prumo",
    }
}

/// O resultado de um desfazer, como o assistente lê.
pub(super) fn report_json(report: &UndoReport) -> Value {
    let message = match report.skip {
        None => undone_sentence(&report.change),
        Some(skip) => format!(
            "Nada foi desfeito {}: {}.",
            skipped_where(&report.change),
            skip_sentence(skip)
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

/// Uma mudança mais nova que o `undo_last_batch` deixou como está.
#[derive(Debug, Clone, PartialEq)]
struct PassedOver {
    json: Value,
    sentence: String,
}

impl PassedOver {
    fn change(change: &AssistantChange, skip: UndoSkip) -> Self {
        Self {
            json: json!({
                "kind": "change", "id": change.id, "action": change.code,
                "market": change.market, "symbol": change.symbol, "reason": skip.as_str(),
            }),
            sentence: format!(
                "{} ({}: {})",
                change.symbol.as_deref().unwrap_or("sem ativo"),
                action_words(change.action),
                skip_sentence(skip)
            ),
        }
    }

    fn batch(batch: &BatchSummary) -> Self {
        Self {
            json: json!({
                "kind": "answers", "batch_id": batch.batch_id, "market": batch.market,
                "symbol": batch.symbol, "reason": Blocked::ChangedLater.as_str(),
            }),
            sentence: format!("{} (respostas: a pessoa mudou todas depois)", batch.symbol),
        }
    }
}

/// Uma mudança de assistente ainda aberta: um lote de respostas ou uma ação.
enum Open {
    Batch(BatchSummary),
    Change(AssistantChange),
}

impl Open {
    fn at(&self) -> OffsetDateTime {
        match self {
            Open::Batch(batch) => batch.at,
            Open::Change(change) => change.at,
        }
    }
}

/// As mudanças abertas, da mais nova; no empate, o lote antes da ação.
async fn open_changes(ctx: &Ctx<'_>) -> Result<Vec<Open>, StoreError> {
    let batches = ctx.store.open_mcp_batches(ctx.user, OPEN_LOOKED).await?;
    let changes = ctx
        .store
        .open_assistant_changes(ctx.user, OPEN_LOOKED)
        .await?;
    let mut open: Vec<Open> = batches
        .into_iter()
        .map(Open::Batch)
        .chain(changes.into_iter().map(Open::Change))
        .collect();
    // Estável: no mesmo instante, o lote (que veio antes) fica antes.
    open.sort_by_key(|o| std::cmp::Reverse(o.at()));
    Ok(open)
}

/// Junta ao resultado o que ficou como está, na resposta e na frase.
fn with_passed_over(mut outcome: Outcome, passed: &[PassedOver]) -> Outcome {
    let Ok(Value::Object(object)) = &mut outcome.result else {
        return outcome;
    };
    object.insert(
        "passed_over".to_owned(),
        Value::Array(passed.iter().map(|p| p.json.clone()).collect()),
    );
    if !passed.is_empty() {
        let sentences: Vec<&str> = passed.iter().map(|p| p.sentence.as_str()).collect();
        let message = object
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        object.insert(
            "message".to_owned(),
            Value::String(format!(
                "{message} Mudanças mais novas ficaram como estão, porque não se desfazem mais: \
                 {}.",
                sentences.join("; ")
            )),
        );
    }
    outcome
}

/// `undo_last_batch`: desfaz a mudança de assistente mais nova que ainda se
/// desfaz — um lote de respostas ou uma ação. As mais novas que não se
/// desfazem (a regra pula, ou o lote mudou inteiro depois) ficam como estão e
/// voltam em `passed_over`, para o assistente contar à pessoa.
pub(super) async fn undo_last(ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let open = open_changes(ctx).await?;
    let mut passed: Vec<PassedOver> = Vec::new();
    for item in open {
        match item {
            Open::Change(change) => {
                let quotes = &ctx.services.quotes;
                let now = ctx.now;
                let Some(report) =
                    undo(ctx.store, quotes, ctx.user, change.id, Origin::Mcp, now).await?
                else {
                    continue;
                };
                match report.skip {
                    None => {
                        let mut outcome = Outcome::ok(report_json(&report));
                        if let (Some(market), Some(symbol)) = (change.market(), &change.symbol) {
                            outcome = outcome.about(market, symbol);
                        }
                        outcome.count = Some(1);
                        return Ok(with_passed_over(outcome, &passed));
                    }
                    // Outro pedido desfez agora: já não está aberta.
                    Some(UndoSkip::AlreadyUndone) => {}
                    Some(skip) => passed.push(PassedOver::change(&report.change, skip)),
                }
            }
            Open::Batch(batch) => {
                let target = UndoTarget::Batch(batch.batch_id);
                let done = ctx
                    .store
                    .undo_answers(ctx.user, target, &ctx.meta())
                    .await?;
                if done.undone > 0 {
                    return Ok(with_passed_over(batch_outcome(ctx, &batch, done), &passed));
                }
                passed.push(PassedOver::batch(&batch));
            }
        }
    }
    let message = if passed.is_empty() {
        "Não há mudança de assistente para desfazer.".to_owned()
    } else {
        "Nada foi desfeito: nenhuma mudança de assistente ainda se desfaz.".to_owned()
    };
    let mut outcome = Outcome::ok(json!({
        "kind": null, "undone": 0, "skipped": passed.len(), "undo_batch_id": null,
        "message": message,
    }));
    outcome.count = Some(0);
    Ok(with_passed_over(outcome, &passed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::portfolio::PortfolioId;

    fn change(action: ChangeAction) -> AssistantChange {
        AssistantChange {
            id: Uuid::from_u128(9),
            at: OffsetDateTime::UNIX_EPOCH,
            client_name: None,
            action,
            code: action.as_str().to_owned(),
            market: Some("b3".to_owned()),
            symbol: Some("FORT3".to_owned()),
            asset_class: None,
            portfolio: Some((PortfolioId(Uuid::from_u128(1)), "Renda".to_owned())),
            asset_id: None,
            before: None,
            after: None,
            ceiling: None,
            undone: None,
        }
    }

    #[test]
    fn skip_reasons_read_as_sentences() {
        for (skip, words) in [
            (UndoSkip::Blocked(Blocked::HasRecords), "lançamento"),
            (UndoSkip::Blocked(Blocked::ChangedLater), "mudou"),
            (UndoSkip::Blocked(Blocked::Limit), "limite"),
            (UndoSkip::Blocked(Blocked::NewerVersion), "versão mais nova"),
            (UndoSkip::AlreadyUndone, "já tinha"),
        ] {
            assert!(skip_sentence(skip).contains(words), "{skip:?}");
        }
    }

    #[test]
    fn what_was_passed_over_says_what_and_why() {
        let passed = PassedOver::change(
            &change(ChangeAction::Unfollow),
            UndoSkip::Blocked(Blocked::Limit),
        );
        assert_eq!(passed.json["kind"], "change");
        assert_eq!(passed.json["action"], "unfollow");
        assert_eq!(passed.json["symbol"], "FORT3");
        assert_eq!(passed.json["reason"], "limit");
        assert!(passed.sentence.starts_with("FORT3 (deixar de seguir"));
        let outcome = with_passed_over(
            Outcome::ok(json!({ "message": "Desfeito." })),
            std::slice::from_ref(&passed),
        );
        let value = outcome.result.unwrap();
        let text = value["message"].as_str().unwrap();
        assert!(text.starts_with("Desfeito. Mudanças mais novas"), "{text}");
        assert_eq!(value["passed_over"][0], passed.json);
        let none = with_passed_over(Outcome::ok(json!({ "message": "Desfeito." })), &[]);
        let value = none.result.unwrap();
        assert_eq!(value["message"], "Desfeito.");
        assert_eq!(value["passed_over"], json!([]));
    }

    #[test]
    fn a_change_of_a_newer_version_is_passed_over_with_its_code() {
        let mut newer = change(ChangeAction::Unknown);
        newer.code = "future_wallet_action".to_owned();
        newer.market = None;
        newer.symbol = None;
        newer.portfolio = None;
        let skip = UndoSkip::Blocked(Blocked::NewerVersion);
        let passed = PassedOver::change(&newer, skip);
        assert_eq!(passed.json["action"], "future_wallet_action");
        assert_eq!(passed.json["market"], Value::Null);
        assert_eq!(passed.json["symbol"], Value::Null);
        assert_eq!(passed.json["reason"], "newer_version");
        assert!(
            passed.sentence.contains("versão mais nova do Prumo"),
            "{}",
            passed.sentence
        );
        let report = UndoReport {
            undone: false,
            skip: Some(skip),
            change: newer,
            blocked: Some(Blocked::NewerVersion),
        };
        let json = report_json(&report);
        assert_eq!(json["reason"], "newer_version");
        assert!(json["message"]
            .as_str()
            .unwrap()
            .starts_with("Nada foi desfeito nessa mudança: foi feita por uma versão mais nova"));
    }

    #[test]
    fn an_undone_change_reads_as_a_sentence() {
        assert_eq!(
            undone_sentence(&change(ChangeAction::AddAsset)),
            "Desfeito: FORT3 saiu da carteira Renda."
        );
        assert!(undone_sentence(&change(ChangeAction::Unfollow)).contains("voltou a seguir"));
    }
}
