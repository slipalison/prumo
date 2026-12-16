//! Os filtros guardados do Rastreador pelo MCP (docs/mcp.md, "Filtros e
//! perguntas"): guardar e apagar (`manage_saved_screen`). A mesma regra da
//! tela (`http::market::save_screen_in`: o nome de 1 a 60 caracteres, os
//! critérios válidos, o limite de 50 e o nome único), com histórico e
//! Desfazer pelo motor de linhas (`store::assistant_changes::rows`, o filtro
//! guardado é o exemplo inteiro dele).
//!
//! Guardar o mesmo nome com os mesmos critérios não muda nada
//! (`changed: false`, sem linha no histórico); o mesmo nome com outros
//! critérios é recusado (o filtro não se edita: apaga e guarda de novo).

use rmcp::model::{JsonObject, Tool};
use serde::Deserialize;
use serde_json::{json, Value};

use super::changes::action_change;
use super::tools::{args, rfc3339, schema, Ctx, Outcome, Refusal, ToolName};
use super::wallets::{write_hints, UNDO_HINT};
use crate::domain::assistant_changes::ChangeAction;
use crate::error::ApiError;
use crate::http::market::{save_screen_in, SaveScreenRequest};
use crate::store::assistant_changes::NewChange;
use crate::store::market::{SavedScreen, MAX_SAVED_SCREENS};

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![Tool::new(
        ToolName::ManageSavedScreen.as_str(),
        "Guarda ou apaga um filtro do Rastreador (até 50 por pessoa). Guardar: name e \
         criteria (os mesmos campos de critério do screen_assets, sem page, page_size e \
         saved_screen); o mesmo nome com os mesmos critérios não muda nada; outro filtro com o \
         nome é recusado. Apagar: screen, o nome ou o id. Confirme com a pessoa antes. Fica no \
         histórico e se desfaz (undo_last_batch ou o Desfazer no app).",
        schema(json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["save", "delete"] },
                "name": { "type": "string", "minLength": 1, "maxLength": 60,
                          "description": "O nome do filtro (no save)." },
                "criteria": { "type": "object",
                              "description": "Os critérios (no save): universe (stocks ou funds), period, benchmark ou beat, ranges, include_missing, sectors, segments, exclude_judicial_recovery, adherence_min, coverage_min, sort e direction, como no screen_assets." },
                "screen": { "type": "string",
                            "description": "O nome ou o id do filtro (no delete)." }
            },
            "required": ["action"]
        })),
    )
    .with_title("Filtros guardados")
    .with_annotations(write_hints("Filtros guardados", true, false))]
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ScreenAction {
    Save,
    Delete,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManageArgs {
    action: ScreenAction,
    name: Option<String>,
    criteria: Option<Value>,
    screen: Option<String>,
}

/// O filtro na resposta: pequeno, sem a lista inteira.
fn screen_json(screen: &SavedScreen) -> Value {
    json!({
        "id": screen.id,
        "name": screen.name,
        "criteria": screen.criteria,
        "created_at": rfc3339(screen.created_at),
    })
}

/// O antes ou o depois que a tela mostra.
fn shown(screen: &SavedScreen) -> Value {
    json!({ "name": screen.name, "criteria": screen.criteria })
}

pub(super) async fn manage(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: ManageArgs = args(arguments)?;
    match a.action {
        ScreenAction::Save => save(a, ctx).await,
        ScreenAction::Delete => delete(a, ctx).await,
    }
}

async fn save(a: ManageArgs, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    if a.screen.is_some() {
        return Err(Refusal::invalid(
            "screen é só para apagar; para guardar, mande name e criteria.",
        ));
    }
    let (Some(name), Some(criteria)) = (a.name, a.criteria) else {
        return Err(Refusal::invalid("Para guardar, mande name e criteria."));
    };
    let name = name.trim().to_owned();
    let same = ctx
        .store
        .saved_screens(ctx.user)
        .await?
        .into_iter()
        .find(|s| s.name == name && s.criteria == criteria);
    if let Some(same) = same {
        let mut outcome = Outcome::ok(json!({
            "screen": screen_json(&same),
            "changed": false,
            "change_id": null,
            "message": format!("Nada mudou: o filtro {name} já estava guardado assim."),
        }));
        outcome.count = Some(0);
        return Ok(outcome);
    }
    let request = SaveScreenRequest {
        name: name.clone(),
        criteria,
    };
    let change = NewChange {
        after: Some(json!({ "name": name, "criteria": request.criteria })),
        ..action_change(ctx, ChangeAction::SaveScreen)
    };
    let saved = save_screen_in(ctx.store, ctx.user, &request, ctx.now, Some(&change)).await?;
    let mut outcome = Outcome::ok(json!({
        "screen": screen_json(&saved),
        "changed": true,
        "change_id": change.id,
        "message": format!("Filtro {} guardado. {UNDO_HINT}", saved.name),
    }));
    outcome.count = Some(1);
    Ok(outcome)
}

async fn delete(a: ManageArgs, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    if a.name.is_some() || a.criteria.is_some() {
        return Err(Refusal::invalid(
            "Para apagar, mande só screen (o nome ou o id do filtro).",
        ));
    }
    let wanted = a
        .screen
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Refusal::invalid("Diga o filtro a apagar (screen: o nome ou o id)."))?;
    let screens = ctx.store.saved_screens(ctx.user).await?;
    let lower = wanted.to_lowercase();
    let found = screens
        .iter()
        .find(|s| s.id.to_string() == wanted)
        .or_else(|| screens.iter().find(|s| s.name.to_lowercase() == lower))
        .ok_or_else(|| {
            let names: Vec<&str> = screens.iter().map(|s| s.name.as_str()).collect();
            let listed = match names.as_slice() {
                [] => "nenhum".to_owned(),
                _ => names.join(", "),
            };
            Refusal::new(
                "refused_not_found",
                format!("Filtro guardado \"{wanted}\" não encontrado. Os filtros: {listed}."),
            )
        })?;
    let change = NewChange {
        before: Some(shown(found)),
        ..action_change(ctx, ChangeAction::DeleteScreen)
    };
    ctx.store
        .delete_screen(ctx.user, found.id, Some(&change))
        .await
        .map_err(|error| Refusal::from(ApiError::from(error)))?;
    let mut outcome = Outcome::ok(json!({
        "screen": screen_json(found),
        "changed": true,
        "change_id": change.id,
        "message": format!(
            "Filtro {} apagado ({} de {MAX_SAVED_SCREENS} guardados agora). {UNDO_HINT}",
            found.name,
            screens.len() - 1
        ),
    }));
    outcome.count = Some(1);
    Ok(outcome)
}
