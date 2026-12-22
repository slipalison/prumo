//! As ações do assistente com histórico e "Desfazer" (docs/mcp.md,
//! "Desfazer"): a ação nova que cada escrita grava junto com o que mudou, o
//! estado de hoje de cada uma (se desfaz, ou por que pula) e o desfazer, que
//! a tela (`POST /assistants/changes/{id}/undo`) e o próprio assistente
//! (`undo_last_batch`) usam. A regra pura mora em `domain::assistant_changes`;
//! a transação do desfazer, em `store::assistant_changes`.
//!
//! O antes e o depois das ações da 0089, que a tela e as frases daqui leem
//! (frontend/src/api/assistantsTypes.ts tem os mesmos formatos):
//! - objetivo: `{name, kind, …}` (o nome como o app mostra; na edição, só os
//!   campos mudados, com o nome sempre);
//! - estratégia: `{objective, kind, params}` ou `null` (sem estratégia);
//! - provento: `{symbol, name, kind, ex_date, pay_date, gross, withholding,
//!   net}`, valores em texto exato;
//! - DARF: `{taxpayer, year, month, code, paid, amount}`;
//! - IR retido: `{taxpayer, year, month, amount}` (`amount` nulo: pela regra);
//! - saldo de antes do Prumo: `{taxpayer, year, …}` com os números;
//! - titular: `{name}`;
//! - limite por ativo: `{max_asset_percent}` (nulo: desligado);
//! - proventos automáticos: `{enabled}` e, ao desligar, `after.deleted`;
//! - regras da análise, alertas e ajustes da cesta: só as chaves mexidas;
//! - filtro guardado: `{name, criteria}`;
//! - pergunta: `{checklist, prompt, auto_rule}` e, ao apagar a respondida,
//!   `before.answers` (quantas respostas saíram com ela).

use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::{json, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use super::tools::{args, batch_outcome, rfc3339, Ctx, Outcome, Refusal};
use crate::domain::answers::Origin;
use crate::domain::asset_class::Market;
use crate::domain::assistant_changes::{Blocked, ChangeAction, UndoSkip};
use crate::http::assistants::ChangeDto;
use crate::service::QuoteService;
use crate::store::answers::{BatchSummary, UndoTarget};
use crate::store::assistant_changes::{AssistantChange, NewChange};
use crate::store::{Store, StoreError};

/// Quantas mudanças abertas de cada tipo o `undo_last_batch` olha, da mais
/// nova (a que outro pedido acabou de desfazer fica para trás).
const OPEN_LOOKED: i64 = 100;

/// Uma ação nova do assistente da chamada num ativo, com id novo e sem
/// carteira, antes nem depois (a escrita completa com o que gravou).
pub(super) fn new_change<'a>(
    ctx: &'a Ctx<'_>,
    action: ChangeAction,
    market: Market,
    symbol: &'a str,
) -> NewChange<'a> {
    NewChange {
        market: Some(market),
        symbol: Some(symbol),
        ..action_change(ctx, action)
    }
}

/// Uma ação nova do assistente da chamada, com id novo e nada mais: a escrita
/// completa com o ativo, a carteira, o antes e o depois que gravou.
pub(super) fn action_change<'a>(ctx: &'a Ctx<'_>, action: ChangeAction) -> NewChange<'a> {
    NewChange::new(ctx.user, ctx.client, action, ctx.now)
}

/// A frase de um motivo de não desfazer, para o assistente repassar.
fn skip_sentence(action: ChangeAction, skip: UndoSkip) -> &'static str {
    match skip {
        UndoSkip::Blocked(Blocked::HasRecords) => match action {
            ChangeAction::CreatePortfolio => {
                "a carteira já tem ativo, lançamento, meta ou outro registro"
            }
            action if action.writes_book() => {
                "um lançamento depois deste depende dele (a posição ficaria negativa)"
            }
            ChangeAction::B3Import => {
                "um lançamento depois da importação depende dela (a posição ficaria negativa)"
            }
            ChangeAction::CreateObjective => {
                "o objetivo já tem estratégia escolhida ou aporte ligado"
            }
            ChangeAction::CreateTaxpayer => "o titular já tem carteira ou dado de IR",
            ChangeAction::AddQuestion => "a pergunta já tem resposta",
            _ => "o ativo já tem lançamento, aporte ou provento depois da adição",
        },
        UndoSkip::Blocked(Blocked::ChangedLater) => "a pessoa mudou isso depois",
        UndoSkip::Blocked(Blocked::Limit) => match action {
            ChangeAction::SaveScreen | ChangeAction::DeleteScreen => {
                "voltar o filtro passaria do limite de 50"
            }
            _ => "voltar a seguir passaria do limite",
        },
        UndoSkip::Blocked(Blocked::NewerVersion) => {
            "foi feita por uma versão mais nova do Prumo e só se desfaz nela"
        }
        UndoSkip::AlreadyUndone => "essa mudança já tinha sido desfeita",
    }
}

/// O nome da carteira da ação: a de hoje ou, se ela saiu, a do depois. Na de
/// uma versão mais nova, só a de hoje: o depois dela é de outra versão.
fn portfolio_name(change: &AssistantChange) -> Option<&str> {
    let today = change.portfolio.as_ref().map(|(_, name)| name.as_str());
    if change.action == ChangeAction::Unknown {
        return today;
    }
    today.or_else(|| change.after.as_ref()?.get("name")?.as_str())
}

/// A ação desligou os proventos automáticos (`after.enabled` falso): o
/// desfazer os religa.
fn turned_off(change: &AssistantChange) -> bool {
    change
        .after
        .as_ref()
        .and_then(|after| after.get("enabled")?.as_bool())
        == Some(false)
}

/// Um texto do depois ou, sem ele (a ação apagou), do antes.
fn told<'a>(change: &'a AssistantChange, key: &str) -> Option<&'a str> {
    [change.after.as_ref(), change.before.as_ref()]
        .into_iter()
        .flatten()
        .find_map(|value| value.get(key)?.as_str())
}

/// Um texto do antes ou, sem ele (a ação criou), do depois.
fn told_before<'a>(change: &'a AssistantChange, key: &str) -> Option<&'a str> {
    [change.before.as_ref(), change.after.as_ref()]
        .into_iter()
        .flatten()
        .find_map(|value| value.get(key)?.as_str())
}

/// O mês do IR da ação, como a tela escreve: "03/2026".
fn tax_month(change: &AssistantChange) -> String {
    let value = change.after.as_ref().or(change.before.as_ref());
    let number = |key: &str| value.and_then(|v| v.get(key)?.as_u64());
    match (number("month"), number("year")) {
        (Some(month), Some(year)) => format!("{month:02}/{year}"),
        _ => "o mês".to_owned(),
    }
}

/// Do que trata uma ação da 0089 fora de um ativo e de uma carteira, para a
/// frase; `None` nas outras.
fn own_subject(change: &AssistantChange) -> Option<String> {
    let name = || told(change, "name").unwrap_or_default();
    let subject = match change.action {
        ChangeAction::CreateObjective
        | ChangeAction::UpdateObjective
        | ChangeAction::DeleteObjective => format!("objetivo {}", name()),
        ChangeAction::SetObjectiveStrategy => {
            format!("objetivo {}", told(change, "objective").unwrap_or_default())
        }
        ChangeAction::AddIncome | ChangeAction::UpdateIncome | ChangeAction::DeleteIncome => {
            "provento".to_owned()
        }
        ChangeAction::SetDarfPaid => format!(
            "DARF {} de {}",
            told(change, "code").unwrap_or_default(),
            tax_month(change)
        ),
        ChangeAction::SetWithholding => format!("IR retido de {}", tax_month(change)),
        ChangeAction::SetCarryforward => "saldo de antes do Prumo".to_owned(),
        ChangeAction::CreateTaxpayer | ChangeAction::RenameTaxpayer => {
            format!("titular {}", name())
        }
        ChangeAction::SetAnalysisRules => "regras da análise".to_owned(),
        ChangeAction::SetIncomeAuto => "proventos automáticos".to_owned(),
        ChangeAction::SetAlerts => "alertas".to_owned(),
        ChangeAction::SetBasketSettings => "ajustes da cesta".to_owned(),
        ChangeAction::SetSeal => "limites e notas do selo".to_owned(),
        ChangeAction::AddAsset => told(change, "name")?.to_owned(),
        ChangeAction::SaveScreen | ChangeAction::DeleteScreen => format!("filtro {}", name()),
        ChangeAction::AddQuestion | ChangeAction::UpdateQuestion | ChangeAction::DeleteQuestion => {
            format!(
                "pergunta \"{}\"",
                told(change, "prompt").unwrap_or_default()
            )
        }
        _ => return None,
    };
    Some(subject)
}

/// Do que a ação trata, para a frase: o ativo; sem ele, o que a ação da 0089
/// mexeu (objetivo, DARF, filtro…) ou a carteira. A de uma versão mais nova
/// sem nenhum: "sem ativo".
fn subject(change: &AssistantChange) -> String {
    if let Some(symbol) = change.symbol.as_deref() {
        return symbol.to_owned();
    }
    if let Some(own) = own_subject(change) {
        return own;
    }
    match portfolio_name(change) {
        Some(name) => format!("carteira {name}"),
        None if change.action == ChangeAction::Unknown => "sem ativo".to_owned(),
        None => "carteira".to_owned(),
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
    if skip.is_none() {
        after_undo(store, quotes, user, &change).await;
    }
    Ok(Some(UndoReport {
        undone: skip.is_none(),
        skip,
        blocked: skip.and_then(UndoSkip::blocked),
        change,
    }))
}

/// Depois de gravado o desfazer: o que mora fora da transação. Falha aqui não
/// é erro (o desfazer já valeu).
async fn after_undo(store: &Store, quotes: &QuoteService, user: Uuid, change: &AssistantChange) {
    match (change.action, change.market()) {
        // Voltou a seguir: cotação agora (o streamer refaz a assinatura);
        // falha não é erro.
        (ChangeAction::Unfollow, Some(Market::B3)) => {
            if let Some(symbol) = change.symbol.as_deref() {
                let _ = quotes.quote_now(Market::B3, symbol).await;
            }
        }
        // Deixou de seguir, ou o ativo saiu (a adição, o que a
        // transferência criou no destino ou a importação da B3 criou): o
        // streamer deixa de acompanhar o símbolo, se ninguém mais o tem.
        (ChangeAction::Follow | ChangeAction::AddAsset, Some(Market::B3))
        | (ChangeAction::TransferPosition | ChangeAction::B3Import, _) => quotes.live().resync(),
        // Os proventos automáticos voltaram a ficar ligados: refaz os
        // automáticos, como a tela faz ao ligar.
        (ChangeAction::SetIncomeAuto, _) if turned_off(change) => {
            if let Err(error) = store.regenerate_income_auto(user).await {
                tracing::warn!(detail = %error, "os automáticos não se refizeram depois do desfazer");
            }
        }
        _ => {}
    }
}

// ------------------------------------------------------ undo_last_batch --

/// Onde nada foi desfeito: "em FORT3", "em carteira Renda", "em pergunta
/// \"…\""; sem ativo, assunto da 0089 nem carteira (ação de versão mais
/// nova), "nessa mudança".
fn skipped_where(change: &AssistantChange) -> String {
    let nothing_to_name = change.symbol.is_none()
        && own_subject(change).is_none()
        && portfolio_name(change).is_none();
    if nothing_to_name {
        return "nessa mudança".to_owned();
    }
    format!("em {}", subject(change))
}

/// O ativo da ação: o código ou, na renda fixa por valor (sem código), o nome.
fn asset_label(change: &AssistantChange) -> Option<&str> {
    change.symbol.as_deref().or_else(|| told(change, "name"))
}

/// A frase de uma ação desfeita.
fn undone_sentence(change: &AssistantChange) -> String {
    let symbol = asset_label(change).unwrap_or("o ativo");
    let portfolio = portfolio_name(change).unwrap_or_default();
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
        ChangeAction::CreatePortfolio => format!("Desfeito: a carteira {portfolio} saiu."),
        ChangeAction::UpdatePortfolio => {
            format!("Desfeito: a carteira {portfolio} voltou ao que era antes.")
        }
        ChangeAction::SetClassTargets => {
            format!("Desfeito: as metas por classe da carteira {portfolio} voltaram às de antes.")
        }
        ChangeAction::AddTransaction => {
            format!("Desfeito: o lançamento de {symbol} saiu do livro.")
        }
        ChangeAction::UpdateTransaction => {
            format!("Desfeito: o lançamento de {symbol} voltou ao que era antes.")
        }
        ChangeAction::DeleteTransaction => {
            format!("Desfeito: o lançamento apagado de {symbol} voltou ao livro.")
        }
        ChangeAction::RegisterContribution => format!(
            "Desfeito: o aporte registrado na carteira {portfolio} saiu, com as compras dele."
        ),
        ChangeAction::TransferPosition => {
            format!("Desfeito: a transferência de {symbol} saiu das duas carteiras.")
        }
        ChangeAction::B3Import => {
            let place = match portfolio {
                "" => String::new(),
                name => format!(" na carteira {name}"),
            };
            format!(
                "Desfeito: a importação da B3{place} saiu, com os ativos, lançamentos e \
                 proventos que ela gravou; o que ela trocou voltou ao que era."
            )
        }
        action if action.restores_rows() || action.restores_values() => own_undone(change),
        // A regra nunca deixa desfazer a de versão mais nova aqui.
        _ => "Desfeito.".to_owned(),
    }
}

/// A frase de uma ação da 0089 desfeita.
fn own_undone(change: &AssistantChange) -> String {
    let name = told(change, "name").unwrap_or_default();
    // " de FORT3", " de CDB Fictício 2030" ou nada, se o provento não diz.
    let of_asset = asset_label(change)
        .map(|label| format!(" de {label}"))
        .unwrap_or_default();
    let prompt = told_before(change, "prompt").unwrap_or_default();
    match change.action {
        ChangeAction::CreateObjective => format!("Desfeito: o objetivo {name} saiu."),
        ChangeAction::UpdateObjective => {
            format!("Desfeito: o objetivo {name} voltou ao que era antes.")
        }
        ChangeAction::DeleteObjective => format!(
            "Desfeito: o objetivo {name} voltou, com a estratégia e os aportes ligados a ele."
        ),
        ChangeAction::SetObjectiveStrategy => format!(
            "Desfeito: a estratégia do objetivo {} voltou à de antes.",
            told(change, "objective").unwrap_or_default()
        ),
        ChangeAction::AddIncome => format!("Desfeito: o provento lançado{of_asset} saiu."),
        ChangeAction::UpdateIncome => {
            format!("Desfeito: o provento{of_asset} voltou ao que era antes.")
        }
        ChangeAction::DeleteIncome => format!("Desfeito: o provento apagado{of_asset} voltou."),
        ChangeAction::SetDarfPaid => format!(
            "Desfeito: a marca de pago do DARF {} de {} voltou ao que era antes.",
            told(change, "code").unwrap_or_default(),
            tax_month(change)
        ),
        ChangeAction::SetWithholding => format!(
            "Desfeito: o IR retido de {} voltou ao que era antes.",
            tax_month(change)
        ),
        ChangeAction::SetCarryforward => format!(
            "Desfeito: o saldo de antes do Prumo de {} voltou ao que era antes.",
            told(change, "taxpayer").unwrap_or("o titular")
        ),
        ChangeAction::CreateTaxpayer => format!("Desfeito: o titular {name} saiu."),
        ChangeAction::RenameTaxpayer => format!(
            "Desfeito: o titular voltou a se chamar {}.",
            told_before(change, "name").unwrap_or_default()
        ),
        ChangeAction::SetAssetLimit => match portfolio_name(change) {
            Some(portfolio) => {
                format!("Desfeito: o limite por ativo da carteira {portfolio} voltou ao de antes.")
            }
            None => "Desfeito: o limite por ativo voltou ao de antes.".to_owned(),
        },
        ChangeAction::SetAnalysisRules => {
            "Desfeito: as regras da análise voltaram às de antes.".to_owned()
        }
        ChangeAction::SetIncomeAuto if turned_off(change) => {
            "Desfeito: os proventos automáticos voltaram a ficar ligados.".to_owned()
        }
        ChangeAction::SetIncomeAuto => {
            "Desfeito: os proventos automáticos voltaram a ficar desligados.".to_owned()
        }
        ChangeAction::SetAlerts => "Desfeito: os alertas voltaram ao que eram antes.".to_owned(),
        ChangeAction::SetBasketSettings => {
            "Desfeito: os ajustes da cesta voltaram aos de antes.".to_owned()
        }
        ChangeAction::SetSeal => {
            "Desfeito: os limites e as notas do selo voltaram aos de antes.".to_owned()
        }
        ChangeAction::SaveScreen => format!("Desfeito: o filtro {name} saiu."),
        ChangeAction::DeleteScreen => format!("Desfeito: o filtro apagado {name} voltou."),
        ChangeAction::AddQuestion => format!("Desfeito: a pergunta \"{prompt}\" saiu."),
        ChangeAction::UpdateQuestion => {
            format!("Desfeito: a pergunta \"{prompt}\" voltou ao que era antes.")
        }
        ChangeAction::DeleteQuestion => {
            format!("Desfeito: a pergunta \"{prompt}\" voltou, com as respostas dela.")
        }
        _ => "Desfeito.".to_owned(),
    }
}

/// A frase da ação que nada desfez: onde, o quê e por quê — "Nada foi
/// desfeito em carteira Reserva (criar carteira): a carteira já tem …". A de
/// uma versão mais nova não tem nome aqui: o motivo já diz o que é.
fn kept_sentence(change: &AssistantChange, skip: UndoSkip) -> String {
    let place = skipped_where(change);
    let why = skip_sentence(change.action, skip);
    match change.action {
        ChangeAction::Unknown => format!("Nada foi desfeito {place}: {why}."),
        action => format!(
            "Nada foi desfeito {place} ({}): {why}.",
            action_words(action)
        ),
    }
}

/// O nome de uma ação na frase do que nada desfez.
fn action_words(action: ChangeAction) -> &'static str {
    match action {
        ChangeAction::Follow => "seguir",
        ChangeAction::Unfollow => "deixar de seguir",
        ChangeAction::AddAsset => "adicionar à carteira",
        ChangeAction::SetCeiling => "teto",
        ChangeAction::CreatePortfolio => "criar carteira",
        ChangeAction::UpdatePortfolio => "editar carteira",
        ChangeAction::SetClassTargets => "metas por classe",
        ChangeAction::AddTransaction => "lançar",
        ChangeAction::UpdateTransaction => "editar lançamento",
        ChangeAction::DeleteTransaction => "apagar lançamento",
        ChangeAction::RegisterContribution => "registrar aporte",
        ChangeAction::TransferPosition => "transferir",
        ChangeAction::B3Import => "importar da B3",
        ChangeAction::CreateObjective => "a criação do objetivo",
        ChangeAction::UpdateObjective => "a mudança do objetivo",
        ChangeAction::DeleteObjective => "a exclusão do objetivo",
        ChangeAction::SetObjectiveStrategy => "a estratégia do objetivo",
        ChangeAction::AddIncome => "o provento lançado",
        ChangeAction::UpdateIncome => "a edição do provento",
        ChangeAction::DeleteIncome => "a exclusão do provento",
        ChangeAction::SetDarfPaid => "a marca do DARF",
        ChangeAction::SetWithholding => "o IR retido",
        ChangeAction::SetCarryforward => "o saldo de antes do Prumo",
        ChangeAction::CreateTaxpayer => "a criação do titular",
        ChangeAction::RenameTaxpayer => "o nome do titular",
        ChangeAction::SetAssetLimit => "o limite por ativo",
        ChangeAction::SetAnalysisRules => "as regras da análise",
        ChangeAction::SetIncomeAuto => "a chave dos proventos automáticos",
        ChangeAction::SetAlerts => "os alertas",
        ChangeAction::SetBasketSettings => "os ajustes da cesta",
        ChangeAction::SetSeal => "os limites e as notas do selo",
        ChangeAction::SaveScreen => "o filtro guardado",
        ChangeAction::DeleteScreen => "a exclusão do filtro",
        ChangeAction::AddQuestion => "a pergunta nova",
        ChangeAction::UpdateQuestion => "a edição da pergunta",
        ChangeAction::DeleteQuestion => "a exclusão da pergunta",
        ChangeAction::Unknown => "mudança de uma versão mais nova do Prumo",
    }
}

/// O resultado de um desfazer, como o assistente lê.
pub(super) fn report_json(report: &UndoReport) -> Value {
    let message = match report.skip {
        None => undone_sentence(&report.change),
        Some(skip) => kept_sentence(&report.change, skip),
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

/// Uma mudança de assistente ainda aberta: um lote de respostas ou uma ação
/// (numa caixa: a ação é bem maior que o resumo do lote).
enum Open {
    Batch(BatchSummary),
    Change(Box<AssistantChange>),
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
        .chain(changes.into_iter().map(|c| Open::Change(Box::new(c))))
        .collect();
    // Estável: no mesmo instante, o lote (que veio antes) fica antes.
    open.sort_by_key(|o| std::cmp::Reverse(o.at()));
    Ok(open)
}

/// O que o assistente manda ao `undo_last_batch`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UndoArgs {
    /// O `change_id` de uma escrita ou o `batch_id` de um lote de respostas.
    change: Option<Uuid>,
}

/// O que a frase de uma mudança que não se desfaz acrescenta quando o
/// assistente pediu a mais nova: a mais antiga só pelo id, de propósito.
const OLDER_BY_ID: &str = "Ela fica como está, e nenhuma mais antiga foi desfeita no lugar \
                           dela; para desfazer outra, passe change com o id dela.";

/// `undo_last_batch`: desfaz a mudança de assistente mais nova — um lote de
/// respostas ou uma ação — ou, com `change`, a desse id. A que não se desfaz
/// mais (a pessoa mudou depois, ou a regra não deixa) fica como está e nada
/// se desfaz: a resposta diz qual é e por quê. Nunca passa por cima dela para
/// desfazer uma mais antiga (decisão da pessoa, 2026-12-16): a mais antiga, só
/// pedida pelo id.
pub(super) async fn undo_last(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: UndoArgs = args(arguments)?;
    match a.change {
        Some(id) => undo_chosen(ctx, id).await,
        None => undo_newest(ctx).await,
    }
}

/// A mais nova aberta. A que outro pedido acabou de desfazer já não está
/// aberta: segue para a próxima.
async fn undo_newest(ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    for item in open_changes(ctx).await? {
        match item {
            Open::Change(change) => {
                let Some(report) = undo_report(ctx, change.id).await? else {
                    continue;
                };
                match report.skip {
                    Some(UndoSkip::AlreadyUndone) => {}
                    Some(_) => return Ok(with_hint(change_outcome(&report), OLDER_BY_ID)),
                    None => return Ok(change_outcome(&report)),
                }
            }
            Open::Batch(batch) => {
                let outcome = undo_batch(ctx, &batch).await?;
                return Ok(if outcome.count == Some(0) {
                    with_hint(outcome, OLDER_BY_ID)
                } else {
                    outcome
                });
            }
        }
    }
    let mut outcome = Outcome::ok(json!({
        "kind": null, "undone": 0, "skipped": 0, "reason": null,
        "message": "Não há mudança de assistente para desfazer.",
    }));
    outcome.count = Some(0);
    Ok(outcome)
}

/// A mudança do id: uma ação ou, sem ação com ele, um lote de respostas do
/// assistente. Nenhum dos dois: recusa.
async fn undo_chosen(ctx: &Ctx<'_>, id: Uuid) -> Result<Outcome, Refusal> {
    if let Some(report) = undo_report(ctx, id).await? {
        return Ok(change_outcome(&report));
    }
    match ctx.store.mcp_batch(ctx.user, id).await? {
        Some(batch) if batch.undone => Ok(batch_kept(&batch, UndoSkip::AlreadyUndone)),
        Some(batch) => undo_batch(ctx, &batch).await,
        None => Err(Refusal::new(
            "refused_not_found",
            "O Prumo não tem mudança de assistente com esse id: mande o change_id de uma \
             escrita ou o batch_id de um lote de respostas.",
        )),
    }
}

/// Desfaz a ação `id`, se a regra deixa; `None`: não há ação com ele.
async fn undo_report(ctx: &Ctx<'_>, id: Uuid) -> Result<Option<UndoReport>, StoreError> {
    let quotes = &ctx.services.quotes;
    undo(ctx.store, quotes, ctx.user, id, Origin::Mcp, ctx.now).await
}

/// O resultado de uma ação, desfeita ou não. No registro dos acessos, a
/// contagem é de respostas: a ação desfeita vai sem ela ("Desfez uma
/// mudança"), e a que nada desfez, com zero.
fn change_outcome(report: &UndoReport) -> Outcome {
    let mut outcome = Outcome::ok(report_json(report));
    if let (Some(market), Some(symbol)) = (report.change.market(), &report.change.symbol) {
        outcome = outcome.about(market, symbol);
    }
    outcome.count = (!report.undone).then_some(0);
    outcome
}

/// Desfaz o lote; nenhuma resposta como ele deixou: nada se desfaz.
async fn undo_batch(ctx: &Ctx<'_>, batch: &BatchSummary) -> Result<Outcome, Refusal> {
    let target = UndoTarget::Batch(batch.batch_id);
    let done = ctx
        .store
        .undo_answers(ctx.user, target, &ctx.meta())
        .await?;
    if done.undone > 0 {
        return Ok(batch_outcome(ctx, batch, done));
    }
    Ok(batch_kept(batch, UndoSkip::Blocked(Blocked::ChangedLater)))
}

/// O lote que nada desfez, e por quê.
fn batch_kept(batch: &BatchSummary, skip: UndoSkip) -> Outcome {
    let why = match skip {
        UndoSkip::AlreadyUndone => "já tinham sido desfeitas",
        // Pela pessoa ou por um lote mais novo do assistente, ainda aberto.
        _ => "mudaram depois, e as de agora ficam",
    };
    let mut outcome = Outcome::ok(json!({
        "kind": "answers",
        "undone": 0, "skipped": batch.count,
        "reason": skip.as_str(),
        "undo_batch_id": batch.undo_batch_id,
        "batch": {
            "batch_id": batch.batch_id, "symbol": batch.symbol, "market": batch.market,
            "at": rfc3339(batch.at), "count": batch.count,
        },
        "message": format!("Nada foi desfeito: as respostas de {} {why}.", batch.symbol),
    }));
    outcome.market = Some(batch.market.clone());
    outcome.symbol = Some(batch.symbol.clone());
    outcome.count = Some(0);
    outcome
}

/// Junta uma frase ao fim da mensagem do resultado.
fn with_hint(mut outcome: Outcome, hint: &str) -> Outcome {
    if let Ok(Value::Object(object)) = &mut outcome.result {
        let message = object
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let message = format!("{message} {hint}");
        object.insert("message".to_owned(), Value::String(message));
    }
    outcome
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
            state: None,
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
            assert!(
                skip_sentence(ChangeAction::AddAsset, skip).contains(words),
                "{skip:?}"
            );
        }
        let has_records = UndoSkip::Blocked(Blocked::HasRecords);
        assert!(skip_sentence(ChangeAction::CreatePortfolio, has_records).contains("carteira"));
        assert!(skip_sentence(ChangeAction::AddTransaction, has_records).contains("depende"));
        assert!(skip_sentence(ChangeAction::B3Import, has_records).contains("importação"));
    }

    #[test]
    fn the_hint_goes_at_the_end_of_the_message() {
        let outcome = with_hint(
            Outcome::ok(json!({ "message": "Nada foi desfeito." })),
            OLDER_BY_ID,
        );
        let value = outcome.result.unwrap();
        let text = value["message"].as_str().unwrap();
        assert!(
            text.starts_with("Nada foi desfeito. Ela fica como está"),
            "{text}"
        );
        assert!(text.ends_with("passe change com o id dela."), "{text}");
    }

    fn batch(undone: bool) -> BatchSummary {
        BatchSummary {
            batch_id: Uuid::from_u128(7),
            at: OffsetDateTime::UNIX_EPOCH,
            client_name: None,
            market: "b3".to_owned(),
            symbol: "FORT3".to_owned(),
            count: 2,
            undone,
            undo_batch_id: undone.then(|| Uuid::from_u128(8)),
        }
    }

    #[test]
    fn a_batch_that_undoes_nothing_says_why() {
        let changed = batch_kept(&batch(false), UndoSkip::Blocked(Blocked::ChangedLater));
        assert_eq!(changed.count, Some(0));
        let value = changed.result.unwrap();
        assert_eq!(value["kind"], "answers");
        assert_eq!(value["undone"], 0);
        assert_eq!(value["skipped"], 2);
        assert_eq!(value["reason"], "changed_later");
        assert_eq!(value["batch"]["symbol"], "FORT3");
        assert_eq!(
            value["message"],
            "Nada foi desfeito: as respostas de FORT3 mudaram depois, e as de agora ficam."
        );
        let done = batch_kept(&batch(true), UndoSkip::AlreadyUndone)
            .result
            .unwrap();
        assert_eq!(done["reason"], "already_undone");
        assert_eq!(done["undo_batch_id"], Uuid::from_u128(8).to_string());
        assert!(done["message"]
            .as_str()
            .unwrap()
            .contains("já tinham sido desfeitas"));
    }

    #[test]
    fn the_income_of_a_fixed_income_by_value_is_said_by_its_name() {
        let mut by_value = change(ChangeAction::AddIncome);
        by_value.symbol = None;
        by_value.market = Some("manual".to_owned());
        by_value.after = Some(json!({ "name": "CDB Fictício 2030", "gross": "10" }));
        assert_eq!(
            undone_sentence(&by_value),
            "Desfeito: o provento lançado de CDB Fictício 2030 saiu."
        );
        by_value.action = ChangeAction::UpdateIncome;
        by_value.before = by_value.after.clone();
        assert_eq!(
            undone_sentence(&by_value),
            "Desfeito: o provento de CDB Fictício 2030 voltou ao que era antes."
        );
        by_value.after = None;
        by_value.before = None;
        by_value.action = ChangeAction::DeleteIncome;
        assert_eq!(
            undone_sentence(&by_value),
            "Desfeito: o provento apagado voltou."
        );
    }

    #[test]
    fn a_change_of_a_newer_version_is_never_undone_and_says_so() {
        let mut newer = change(ChangeAction::Unknown);
        newer.code = "future_wallet_action".to_owned();
        newer.market = None;
        newer.symbol = None;
        newer.portfolio = None;
        let skip = UndoSkip::Blocked(Blocked::NewerVersion);
        let report = UndoReport {
            undone: false,
            skip: Some(skip),
            change: newer,
            blocked: Some(Blocked::NewerVersion),
        };
        let outcome = change_outcome(&report);
        assert_eq!(outcome.count, Some(0));
        let json = outcome.result.unwrap();
        assert_eq!(json["reason"], "newer_version");
        assert_eq!(json["change"]["action"], "future_wallet_action");
        assert!(json["message"]
            .as_str()
            .unwrap()
            .starts_with("Nada foi desfeito nessa mudança: foi feita por uma versão mais nova"));
    }

    #[test]
    fn a_change_of_a_newer_version_names_only_the_portfolio_of_today() {
        let mut newer = change(ChangeAction::Unknown);
        newer.code = "future_wallet_action".to_owned();
        newer.market = None;
        newer.symbol = None;
        newer.portfolio = None;
        // O depois é de outra versão: o "name" dele não é, por certo, carteira.
        newer.after = Some(json!({ "name": "Reserva" }));
        let skip = UndoSkip::Blocked(Blocked::NewerVersion);
        assert_eq!(subject(&newer), "sem ativo");
        let report = UndoReport {
            undone: false,
            skip: Some(skip),
            change: newer.clone(),
            blocked: Some(Blocked::NewerVersion),
        };
        let message = report_json(&report)["message"].as_str().unwrap().to_owned();
        assert!(
            message.starts_with("Nada foi desfeito nessa mudança: "),
            "{message}"
        );
        // Com a carteira de hoje, ela é o assunto.
        newer.portfolio = Some((PortfolioId(Uuid::from_u128(1)), "Renda".to_owned()));
        let sentence = kept_sentence(&newer, skip);
        assert!(
            sentence.starts_with("Nada foi desfeito em carteira Renda: foi feita"),
            "{sentence}"
        );
        // Numa ação conhecida, a carteira que saiu vem do depois, como antes.
        let mut created = change(ChangeAction::CreatePortfolio);
        created.symbol = None;
        created.portfolio = None;
        created.after = Some(json!({ "name": "Reserva" }));
        assert_eq!(subject(&created), "carteira Reserva");
    }

    #[test]
    fn an_undone_change_reads_as_a_sentence() {
        assert_eq!(
            undone_sentence(&change(ChangeAction::AddAsset)),
            "Desfeito: FORT3 saiu da carteira Renda."
        );
        assert!(undone_sentence(&change(ChangeAction::Unfollow)).contains("voltou a seguir"));
        let mut by_value = change(ChangeAction::AddAsset);
        by_value.symbol = None;
        by_value.after = Some(json!({ "name": "CDB Banco Fictício 2030" }));
        assert_eq!(
            undone_sentence(&by_value),
            "Desfeito: CDB Banco Fictício 2030 saiu da carteira Renda."
        );
        assert_eq!(subject(&by_value), "CDB Banco Fictício 2030");
        let mut created = change(ChangeAction::CreatePortfolio);
        created.symbol = None;
        created.market = None;
        created.portfolio = None;
        created.after = Some(json!({ "name": "Reserva", "taxpayer_id": null }));
        assert_eq!(
            undone_sentence(&created),
            "Desfeito: a carteira Reserva saiu."
        );
        assert_eq!(subject(&created), "carteira Reserva");
        let sentence = kept_sentence(&created, UndoSkip::Blocked(Blocked::HasRecords));
        assert!(
            sentence
                .starts_with("Nada foi desfeito em carteira Reserva (criar carteira): a carteira"),
            "{sentence}"
        );
        for action in ChangeAction::ALL {
            assert!(!action_words(action).is_empty());
            assert!(undone_sentence(&change(action)).starts_with("Desfeito:"));
        }
    }

    /// Uma ação da 0089, sem ativo nem carteira, com o antes e o depois.
    fn own(action: ChangeAction, before: Option<Value>, after: Option<Value>) -> AssistantChange {
        AssistantChange {
            market: None,
            symbol: None,
            portfolio: None,
            before,
            after,
            ..change(action)
        }
    }

    #[test]
    fn the_new_actions_name_what_they_touched() {
        let screen = own(
            ChangeAction::DeleteScreen,
            Some(json!({ "name": "Bancos baratos", "criteria": {} })),
            None,
        );
        assert_eq!(subject(&screen), "filtro Bancos baratos");
        assert_eq!(
            undone_sentence(&screen),
            "Desfeito: o filtro apagado Bancos baratos voltou."
        );
        let saved = own(
            ChangeAction::SaveScreen,
            None,
            Some(json!({ "name": "FIIs de papel", "criteria": {} })),
        );
        assert_eq!(
            undone_sentence(&saved),
            "Desfeito: o filtro FIIs de papel saiu."
        );
        let darf = own(
            ChangeAction::SetDarfPaid,
            Some(json!({ "year": 2026, "month": 3, "code": "6015", "paid": false })),
            Some(json!({ "year": 2026, "month": 3, "code": "6015", "paid": true })),
        );
        assert_eq!(subject(&darf), "DARF 6015 de 03/2026");
        let renamed = own(
            ChangeAction::RenameTaxpayer,
            Some(json!({ "name": "Ana" })),
            Some(json!({ "name": "Ana Lima" })),
        );
        assert_eq!(subject(&renamed), "titular Ana Lima");
        assert_eq!(
            undone_sentence(&renamed),
            "Desfeito: o titular voltou a se chamar Ana."
        );
        let question = own(
            ChangeAction::UpdateQuestion,
            Some(json!({ "prompt": "Paga dividendos?" })),
            Some(json!({ "prompt": "Paga bons dividendos?" })),
        );
        assert_eq!(
            undone_sentence(&question),
            "Desfeito: a pergunta \"Paga dividendos?\" voltou ao que era antes."
        );
        let off = own(
            ChangeAction::SetIncomeAuto,
            Some(json!({ "enabled": true })),
            Some(json!({ "enabled": false, "deleted": 4 })),
        );
        assert!(turned_off(&off));
        assert!(undone_sentence(&off).contains("ligados"));
        let on = own(
            ChangeAction::SetIncomeAuto,
            Some(json!({ "enabled": false })),
            Some(json!({ "enabled": true })),
        );
        assert!(!turned_off(&on));
        assert!(undone_sentence(&on).contains("desligados"));
        // O limite por ativo é de uma carteira.
        let limit = AssistantChange {
            symbol: None,
            market: None,
            ..change(ChangeAction::SetAssetLimit)
        };
        assert_eq!(subject(&limit), "carteira Renda");
        assert!(undone_sentence(&limit).contains("carteira Renda"));
        // Sem o mês, a frase não quebra.
        let bare = own(ChangeAction::SetWithholding, None, None);
        assert_eq!(subject(&bare), "IR retido de o mês");
    }

    #[test]
    fn the_new_reasons_say_what_depends_on_it() {
        let has_records = UndoSkip::Blocked(Blocked::HasRecords);
        assert!(skip_sentence(ChangeAction::CreateObjective, has_records).contains("estratégia"));
        assert!(skip_sentence(ChangeAction::CreateTaxpayer, has_records).contains("titular"));
        assert_eq!(
            skip_sentence(ChangeAction::AddQuestion, has_records),
            "a pergunta já tem resposta"
        );
        let limit = UndoSkip::Blocked(Blocked::Limit);
        assert_eq!(
            skip_sentence(ChangeAction::DeleteScreen, limit),
            "voltar o filtro passaria do limite de 50"
        );
        assert_eq!(
            skip_sentence(ChangeAction::Follow, limit),
            "voltar a seguir passaria do limite"
        );
        let sentence = kept_sentence(
            &own(
                ChangeAction::AddQuestion,
                None,
                Some(json!({ "prompt": "Tem dívida baixa?" })),
            ),
            has_records,
        );
        assert_eq!(
            sentence,
            "Nada foi desfeito em pergunta \"Tem dívida baixa?\" (a pergunta nova): a pergunta \
             já tem resposta."
        );
    }
}
