//! A importação do extrato da B3 pelo assistente (docs/mcp.md, "Importação
//! da B3"; docs/importacao-b3.md, "Pelo assistente"): `preview_b3_import`
//! mostra o plano e o `digest`; `commit_b3_import` grava, tudo ou nada, só
//! com o `digest` da prévia que a pessoa conferiu.
//!
//! O assistente manda as planilhas de dois jeitos, que podem vir juntos: os
//! `.xlsx` da Área do Investidor em base64 (`files`) ou as linhas transcritas
//! de uma planilha (`sheets`: os mesmos cabeçalhos e as linhas). As duas
//! formas viram as mesmas abas e passam pela mesma leitura, a mesma detecção
//! do tipo pelos cabeçalhos e o mesmo plano da tela (`http::b3_import`), com
//! os mesmos tetos (até 10 planilhas, 10 MiB juntas). Aqui, planilha que não
//! foi lida — base64 inválido, arquivo que não é `.xlsx`, cabeçalho que não é
//! de nenhuma planilha da B3 — recusa o envio inteiro, com o motivo.
//!
//! A gravação entra no histórico na mesma transação e se desfaz inteira
//! (`store::assistant_changes::imports`). Como na tela, o conteúdo das
//! planilhas nunca vai para o log nem para mensagem de erro.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Number, Value};
use uuid::Uuid;

use super::changes::action_change;
use super::inputs::{self, PortfolioRef};
use super::tools::{read_only, schema, Ctx, Outcome, Refusal, ToolName};
use crate::b3_xlsx::{float_cell, text_cell, MAX_CELLS, MAX_COLUMNS, MAX_ROWS};
use crate::domain::asset_class::Market;
use crate::domain::assistant_changes::ChangeAction;
use crate::domain::b3_import::{RawCell, RawRow, RawSheet};
use crate::domain::b3_plan::{AssetAction, AssetPlan};
use crate::error::ApiError;
use crate::http::b3_import::{
    after_commit, commit_import, display_name, preview_import, summary_sum, CommitResponse,
    DecisionsRequest, ImportFeeds, ImportRequest, PortfolioPlanDto, PreviewResponse, Source,
    MAX_BODY, MAX_DECISIONS_BYTES, MAX_FILES,
};
use crate::store::assistant_changes::NewChange;

/// Quantos ativos sem pendência cada plano da prévia lista; os com conflito
/// ou com a classe por confirmar vêm sempre, e a contagem vem inteira.
const LISTED_ASSETS: usize = 100;
/// Quantas linhas não entendidas a prévia lista (a contagem vem inteira).
const LISTED_UNRECOGNIZED: usize = 20;
/// Quantas linhas que ficaram de fora a gravação lista (a contagem vem inteira).
const LISTED_NOT_IMPORTED: usize = 100;

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::PreviewB3Import.as_str(),
            "A prévia da importação do extrato da B3 (Área do Investidor: Negociação, \
             Movimentação, Proventos recebidos e a receber): o que é novo, o que já existe, o \
             que conflita, a classe de cada ativo novo, a carteira de cada corretora e o digest \
             que a gravação confere. Mande os .xlsx em base64 (files) ou as linhas transcritas \
             de cada planilha com os mesmos cabeçalhos (sheets), até 10 planilhas e 10 MiB \
             juntas; o tipo de cada uma sai dos cabeçalhos, como no app. Planilha que não é \
             lida recusa o envio, com o motivo. Só lê: nada é gravado.",
            schema(input_schema(false)),
        )
        .with_title("Prévia da importação da B3")
        .with_annotations(read_only("Prévia da importação da B3")),
        Tool::new(
            ToolName::CommitB3Import.as_str(),
            "Grava a importação do extrato da B3, tudo ou nada: o mesmo envio da prévia (as \
             mesmas planilhas, decisões e carteira) com o digest dela. Recusa se a carteira ou \
             as planilhas mudaram desde a prévia (chame a prévia de novo), se ainda há \
             conflito, classe por confirmar ou corretora sem carteira, ou se um ativo já \
             existe. Pode criar ativos, lançar, trocar saldos iniciais e proventos \
             provisionados e ligar corretoras: mostre a prévia à pessoa e espere a \
             confirmação dela. Fica no histórico e se desfaz inteira (undo_last_batch, ou o \
             Desfazer no app) enquanto nada do que ela gravou mudar.",
            schema(input_schema(true)),
        )
        .with_title("Importar da B3")
        .with_annotations(
            ToolAnnotations::with_title("Importar da B3")
                .read_only(false)
                .destructive(true)
                .idempotent(false)
                .open_world(false),
        ),
    ]
}

fn input_schema(commit: bool) -> Value {
    let cell = json!({ "type": ["string", "number", "null"] });
    let mut schema = json!({
        "type": "object",
        "properties": {
            "files": {
                "type": "array", "maxItems": MAX_FILES,
                "description": "Os .xlsx da Área do Investidor, como ela exporta, sem converter.",
                "items": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "O nome do arquivo." },
                        "content_base64": { "type": "string", "description": "O arquivo inteiro em base64." }
                    },
                    "required": ["name", "content_base64"]
                }
            },
            "sheets": {
                "type": "array", "maxItems": MAX_FILES,
                "description": "As linhas transcritas de uma planilha: os cabeçalhos como estão nela e cada linha na ordem das colunas, com o texto como a planilha mostra (data dd/mm/aaaa, número com vírgula ou número JSON).",
                "items": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "Opcional: um nome para a planilha." },
                        "headers": { "type": "array", "items": cell },
                        "rows": { "type": "array", "items": { "type": "array", "items": cell } }
                    },
                    "required": ["headers", "rows"]
                }
            },
            "decisions": {
                "type": "object",
                "description": "As escolhas da pessoa, as mesmas do app: assets (pela chave do ativo na prévia: asset_class, skip, opening com quantity e unit_price), portfolios (pelo id da carteira: assets só dela) e institutions (pela chave da corretora: portfolio_id e remember)."
            },
            "portfolio": {
                "type": "string",
                "description": "A carteira da importação (nome ou id): leva as corretoras sem outra escolha. Obrigatória com mais de uma carteira ativa."
            }
        }
    });
    if commit {
        schema["properties"]["digest"] = json!({
            "type": "string",
            "description": "O digest da prévia que a pessoa conferiu."
        });
        schema["required"] = json!(["digest"]);
    }
    schema
}

// ------------------------------------------------------------ entrada --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportArgs {
    #[serde(default)]
    files: Vec<FileArg>,
    #[serde(default)]
    sheets: Vec<SheetArg>,
    #[serde(default)]
    decisions: Option<Value>,
    #[serde(default)]
    portfolio: Option<String>,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileArg {
    name: String,
    content_base64: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SheetArg {
    #[serde(default)]
    name: Option<String>,
    headers: Vec<Value>,
    rows: Vec<Vec<Value>>,
}

/// O envio lido: o pedido da importação, a carteira pedida e o `digest`.
struct Input {
    request: ImportRequest,
    portfolio: Option<String>,
    digest: Option<String>,
}

/// Os argumentos, sem ecoar o conteúdo: o erro do `serde` cita o valor que
/// não serviu (o base64, uma célula), então só o campo que falta ou sobra vai
/// para a resposta.
fn arguments_of(arguments: &JsonObject) -> Result<ImportArgs, Refusal> {
    serde_json::from_value(Value::Object(arguments.clone())).map_err(|error| {
        let detail = error.to_string();
        let field = (detail.starts_with("unknown field") || detail.starts_with("missing field"))
            .then(|| format!(" ({})", detail.split(" at line").next().unwrap_or_default()));
        Refusal::invalid(format!(
            "Argumentos inválidos{}. O formato: files [{{name, content_base64}}], sheets \
             [{{name?, headers, rows}}], decisions, portfolio e, na gravação, digest.",
            field.unwrap_or_default()
        ))
    })
}

fn too_large() -> Refusal {
    Refusal::invalid(format!(
        "As planilhas juntas passam de {} MiB. Mande menos planilhas ou um período menor. \
         Nada foi gravado.",
        MAX_BODY / (1024 * 1024)
    ))
}

impl Input {
    fn parse(arguments: &JsonObject) -> Result<Self, Refusal> {
        let args = arguments_of(arguments)?;
        let count = args.files.len() + args.sheets.len();
        if count == 0 {
            return Err(Refusal::invalid(
                "Mande ao menos uma planilha: files (os .xlsx em base64) ou sheets (as linhas \
                 transcritas, com os cabeçalhos).",
            ));
        }
        if count > MAX_FILES {
            return Err(Refusal::invalid(format!(
                "Mande no máximo {MAX_FILES} planilhas por vez (files e sheets juntos)."
            )));
        }
        let mut files = Vec::with_capacity(count);
        let mut total = 0usize;
        for file in &args.files {
            let name = display_name(&file.name);
            let bytes = decode(&name, &file.content_base64, MAX_BODY.saturating_sub(total))?;
            total += bytes.len();
            files.push((name, Source::Xlsx(bytes)));
        }
        for (index, sheet) in args.sheets.into_iter().enumerate() {
            let (name, sheet) = sheet_of(index, sheet)?;
            files.push((name, Source::Sheets(vec![sheet])));
        }
        Ok(Input {
            request: ImportRequest {
                files,
                decisions: decisions_of(args.decisions)?,
                strict: true,
            },
            portfolio: args.portfolio,
            digest: args.digest,
        })
    }
}

/// O `.xlsx` em base64 (o padrão, com `=`; quebras de linha e o prefixo
/// `data:...;base64,` não atrapalham), até `room` bytes.
fn decode(name: &str, content: &str, room: usize) -> Result<Vec<u8>, Refusal> {
    let content = content.trim();
    let body = match content.split_once(";base64,") {
        Some((prefix, body)) if prefix.starts_with("data:") => body,
        _ => content,
    };
    let clean: Vec<u8> = body.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    // O tamanho decodificado sai do tamanho do texto: nem decodifica o que
    // já passa do teto.
    if clean.len() / 4 * 3 > room.saturating_add(3) {
        return Err(too_large());
    }
    let bytes = STANDARD.decode(&clean).map_err(|_| {
        Refusal::invalid(format!(
            "O conteúdo de {name} não é base64 válido: mande o .xlsx inteiro em base64 (o \
             padrão, com =). Nada foi gravado."
        ))
    })?;
    if bytes.len() > room {
        return Err(too_large());
    }
    Ok(bytes)
}

/// As decisões, as mesmas da tela, até o mesmo tamanho.
fn decisions_of(decisions: Option<Value>) -> Result<DecisionsRequest, Refusal> {
    let Some(decisions) = decisions else {
        return Ok(DecisionsRequest::default());
    };
    let size = serde_json::to_vec(&decisions).map_or(usize::MAX, |bytes| bytes.len());
    if size > MAX_DECISIONS_BYTES {
        return Err(Refusal::invalid(
            "As decisões passam do tamanho aceito (256 KiB).",
        ));
    }
    serde_json::from_value(decisions).map_err(|error| {
        Refusal::invalid(format!(
            "As decisões não estão no formato da prévia ({error})."
        ))
    })
}

/// Uma célula transcrita como a leitura do `.xlsx` a entregaria: texto sem as
/// pontas em branco (cortado), número com o mesmo corte de casas, `null` e
/// verdadeiro/falso vazios. `None`: lista ou objeto, que planilha não tem.
fn cell_of(value: &Value) -> Option<RawCell> {
    match value {
        Value::Null | Value::Bool(_) => Some(RawCell::Empty),
        Value::String(text) => Some(text_cell(text)),
        Value::Number(number) => Some(number_cell(number)),
        Value::Array(_) | Value::Object(_) => None,
    }
}

fn number_cell(number: &Number) -> RawCell {
    if let Some(whole) = number.as_i64() {
        return RawCell::Number(Decimal::from(whole));
    }
    if let Some(whole) = number.as_u64() {
        return RawCell::Number(Decimal::from(whole));
    }
    number.as_f64().map_or(RawCell::Empty, float_cell)
}

/// Uma linha transcrita, como a do `.xlsx`: as colunas além do teto ficam de
/// fora e as vazias do fim também. `cells_left`: o teto de células da aba.
fn row_of(
    name: &str,
    line: u32,
    values: &[Value],
    cells_left: &mut usize,
) -> Result<Vec<RawCell>, Refusal> {
    let mut cells = Vec::with_capacity(values.len());
    for (column, value) in values.iter().take(MAX_COLUMNS as usize).enumerate() {
        let cell = cell_of(value).ok_or_else(|| {
            Refusal::invalid(format!(
                "{name}, linha {line}, coluna {}: a célula é texto, número ou null. Nada foi \
                 gravado.",
                column + 1
            ))
        })?;
        if cell != RawCell::Empty {
            *cells_left = cells_left.checked_sub(1).ok_or_else(too_large)?;
        }
        cells.push(cell);
    }
    while cells.last() == Some(&RawCell::Empty) {
        cells.pop();
    }
    Ok(cells)
}

/// As linhas transcritas de uma planilha como a aba do `.xlsx`: os
/// cabeçalhos na linha 1, as de dados da 2 em diante; a linha toda vazia fica
/// de fora, com os mesmos tetos de linhas e células da leitura do arquivo.
fn sheet_of(index: usize, sheet: SheetArg) -> Result<(String, RawSheet), Refusal> {
    let name = match sheet.name.as_deref().map(str::trim) {
        Some(given) if !given.is_empty() => display_name(given),
        _ => format!("linhas {}", index + 1),
    };
    if sheet.rows.len() >= MAX_ROWS as usize {
        return Err(Refusal::invalid(format!(
            "{name} passa de {MAX_ROWS} linhas. Mande um período menor. Nada foi gravado."
        )));
    }
    let mut cells_left = MAX_CELLS;
    let mut rows = Vec::with_capacity(sheet.rows.len() + 1);
    let lines = std::iter::once(&sheet.headers).chain(&sheet.rows);
    for (line, values) in (1u32..).zip(lines) {
        let cells = row_of(&name, line, values, &mut cells_left)?;
        if !cells.is_empty() {
            rows.push(RawRow { line, cells });
        }
    }
    Ok((name.clone(), RawSheet { name, rows }))
}

// ------------------------------------------------------------- saída --

/// A recusa da regra da importação, para o assistente: o código da tela
/// entre parênteses e o que fazer.
fn refusal_of(error: ApiError) -> Refusal {
    match error.code {
        "preview_stale" => Refusal::invalid(
            "A prévia mudou (preview_stale): a carteira ou as planilhas não são mais as da \
             prévia conferida. Chame preview_b3_import de novo, mostre à pessoa e grave com o \
             digest novo. Nada foi gravado.",
        ),
        "import_blocked" => Refusal::invalid(format!(
            "Ainda não dá para gravar (import_blocked): {}. Resolva com a pessoa em decisions — \
             a classe, o saldo inicial ou a carteira de cada corretora — e chame a prévia de \
             novo. Nada foi gravado.",
            error.detail.trim().trim_end_matches('.')
        )),
        "asset_already_exists" => Refusal::new(
            "refused_duplicate",
            "Um ativo que a importação criaria já existe nessa carteira (asset_already_exists): \
             chame a prévia de novo. Nada foi gravado.",
        ),
        "unread_sheets" => Refusal::invalid(error.detail),
        _ => Refusal::from(error),
    }
}

fn needs_attention(asset: &AssetPlan) -> bool {
    asset.action != AssetAction::Skip
        && (asset.conflict.is_some() || asset.class_needs_confirmation)
}

/// O plano de uma carteira, resumido: os ativos com pendência, todos; os
/// outros até [`LISTED_ASSETS`], com quantos ficaram de fora da lista.
fn plan_json(dto: &PortfolioPlanDto) -> Value {
    let plan = &dto.plan;
    let others = plan.assets.iter().filter(|a| !needs_attention(a)).count();
    let assets: Vec<&AssetPlan> = plan
        .assets
        .iter()
        .filter(|a| needs_attention(a))
        .chain(
            plan.assets
                .iter()
                .filter(|a| !needs_attention(a))
                .take(LISTED_ASSETS),
        )
        .collect();
    json!({
        "portfolio_id": dto.portfolio_id,
        "name": dto.name,
        "ready": plan.ready,
        "summary": plan.summary,
        "assets": assets,
        "omitted_assets": others.saturating_sub(LISTED_ASSETS),
    })
}

fn preview_sentence(response: &PreviewResponse) -> String {
    let total = summary_sum(response.plans.iter().map(|p| &p.plan.summary));
    if response.ready {
        format!(
            "Prévia pronta: {} ativo(s) novo(s), {} lançamento(s) novo(s), {} provento(s) \
             novo(s) e {} trocado(s); {} linha(s) já estavam na carteira. Mostre à pessoa o que \
             vai mudar e, com a confirmação dela, chame commit_b3_import com o mesmo envio (as \
             mesmas planilhas, decisões e carteira) e este digest.",
            total.assets_created,
            total.transactions_new,
            total.income_new,
            total.income_replaced,
            total.transactions_existing + total.income_existing,
        )
    } else {
        format!(
            "Ainda não grava: {} ativo(s) com conflito, {} com a classe por confirmar e {} \
             corretora(s) sem carteira. Resolva com a pessoa em decisions e chame a prévia de \
             novo.",
            total.conflicts, total.needs_confirmation, response.needs_portfolio
        )
    }
}

/// A prévia, resumida para o assistente sem perder o que trava a gravação:
/// cada arquivo, cada corretora (e a carteira dela), cada ativo com conflito
/// ou com a classe por confirmar, os resumos e o `digest`.
fn preview_json(response: &PreviewResponse, home: &PortfolioRef) -> Value {
    let preview = &response.preview;
    let unrecognized: Vec<_> = preview
        .unrecognized
        .iter()
        .take(LISTED_UNRECOGNIZED)
        .collect();
    json!({
        "digest": response.digest,
        "ready": response.ready,
        "portfolio": home.json(),
        "message": preview_sentence(response),
        "files": preview.files,
        "read": preview.summary,
        "institutions": response.institutions,
        "needs_portfolio": response.needs_portfolio,
        "plans": response.plans.iter().map(plan_json).collect::<Vec<_>>(),
        "unrecognized": { "count": preview.unrecognized.len(), "rows": unrecognized },
        "ignored": preview.ignored,
    })
}

fn commit_sentence(response: &CommitResponse, change_id: Option<Uuid>) -> String {
    let s = &response.summary;
    if change_id.is_none() {
        return "Nada a gravar: tudo o que as planilhas trazem já estava na carteira.".to_owned();
    }
    format!(
        "Importado da B3: {} ativo(s) novo(s), {} lançamento(s) novo(s), {} provento(s) \
         novo(s) e {} trocado(s). Fica no histórico do Prumo e se desfaz inteira \
         (undo_last_batch, ou o Desfazer no app) enquanto nada do que ela gravou mudar.",
        s.assets_created, s.transactions_new, s.income_new, s.income_replaced
    )
}

fn commit_json(response: &CommitResponse, change_id: Option<Uuid>, home: &PortfolioRef) -> Value {
    let not_imported: Vec<_> = response
        .not_imported
        .iter()
        .take(LISTED_NOT_IMPORTED)
        .collect();
    json!({
        "change_id": change_id,
        "portfolio": home.json(),
        "message": commit_sentence(response, change_id),
        "summary": response.summary,
        "portfolios": response.portfolios,
        "not_imported": { "count": response.not_imported.len(), "rows": not_imported },
        "skipped_assets": response.skipped_assets,
        "unrecognized": response.unrecognized,
        "ignored": response.ignored,
        "linked_institutions": response.linked_institutions,
    })
}

// --------------------------------------------------------- ferramentas --

/// `preview_b3_import`: a prévia, sem gravar nada.
pub(super) async fn preview(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let input = Input::parse(arguments)?;
    let active = inputs::active_portfolios(ctx).await?;
    let home = inputs::writable(&active, input.portfolio.as_deref())?;
    let response = preview_import(ctx.store, ctx.user, home.id, input.request)
        .await
        .map_err(refusal_of)?;
    Ok(Outcome::ok(preview_json(&response, &home)))
}

/// `commit_b3_import`: a gravação, com o `digest` da prévia conferida, e a
/// ação no histórico.
pub(super) async fn commit(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let mut input = Input::parse(arguments)?;
    let digest = input
        .digest
        .take()
        .map(|d| d.trim().to_owned())
        .filter(|d| !d.is_empty())
        .ok_or_else(|| {
            Refusal::invalid(
                "Mande o digest da prévia que a pessoa conferiu (preview_b3_import), com o mesmo \
                 envio.",
            )
        })?;
    if let Some(other) = &input.request.decisions.digest {
        if other.trim() != digest {
            return Err(Refusal::invalid(
                "O digest das decisões não é o mesmo do envio: mande um só, o da prévia \
                 conferida.",
            ));
        }
    }
    input.request.decisions.digest = Some(digest);
    let active = inputs::active_portfolios(ctx).await?;
    let home = inputs::writable(&active, input.portfolio.as_deref())?;
    let change = NewChange {
        market: Some(Market::B3),
        portfolio: Some(home.id),
        ..action_change(ctx, ChangeAction::B3Import)
    };
    let committed = commit_import(ctx.store, ctx.user, home.id, input.request, Some(&change))
        .await
        .map_err(refusal_of)?;
    let feeds = ImportFeeds {
        quotes: &ctx.services.quotes,
        income: &ctx.services.income,
        icons: &ctx.services.icons,
        fundamentals: &ctx.services.fundamentals,
    };
    after_commit(&feeds, &committed.applied);
    let change_id = committed.applied.change_id;
    let summary = &committed.response.summary;
    let written = summary.transactions_new + summary.income_new + summary.income_replaced;
    let mut outcome = Outcome::ok(commit_json(&committed.response, change_id, &home));
    outcome.count = Some(u32::try_from(written).unwrap_or(u32::MAX));
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(value: Value) -> JsonObject {
        match value {
            Value::Object(map) => map,
            _ => JsonObject::new(),
        }
    }

    #[test]
    fn transcribed_cells_read_like_the_spreadsheet() {
        assert_eq!(cell_of(&json!(null)), Some(RawCell::Empty));
        assert_eq!(cell_of(&json!(true)), Some(RawCell::Empty));
        assert_eq!(cell_of(&json!("  ")), Some(RawCell::Empty));
        assert_eq!(
            cell_of(&json!(" Compra ")),
            Some(RawCell::Text("Compra".to_owned()))
        );
        assert_eq!(
            cell_of(&json!(100)),
            Some(RawCell::Number(Decimal::from(100)))
        );
        assert_eq!(
            cell_of(&json!(10.120000000000001)),
            Some(RawCell::Number(Decimal::new(1012, 2)))
        );
        assert_eq!(cell_of(&json!([1])), None);
        assert_eq!(cell_of(&json!({ "a": 1 })), None);
    }

    #[test]
    fn a_transcribed_sheet_puts_the_headers_on_line_one_and_skips_empty_rows() {
        let sheet = SheetArg {
            name: None,
            headers: vec![json!("Data do Negócio"), json!("Código"), json!(null)],
            rows: vec![
                vec![json!("02/01/2024"), json!("QBTC11")],
                vec![json!(null), json!("")],
                vec![json!("03/01/2024"), json!("HASH11"), json!(null)],
            ],
        };
        let (name, sheet) = sheet_of(2, sheet).unwrap();
        assert_eq!(name, "linhas 3");
        let lines: Vec<u32> = sheet.rows.iter().map(|r| r.line).collect();
        assert_eq!(lines, vec![1, 2, 4]);
        assert_eq!(sheet.rows[0].cells.len(), 2);
        assert_eq!(sheet.rows[2].cells.len(), 2);
        let bad = SheetArg {
            name: Some("negociacao".to_owned()),
            headers: vec![json!("Código")],
            rows: vec![vec![json!({ "x": 1 })]],
        };
        let refused = sheet_of(0, bad).unwrap_err();
        assert!(
            refused.message.contains("negociacao, linha 2, coluna 1"),
            "{}",
            refused.message
        );
    }

    #[test]
    fn base64_is_decoded_or_refused_without_echoing_it() {
        let encoded = STANDARD.encode(b"PK\x03\x04conteudo");
        assert_eq!(
            decode(
                "a.xlsx",
                &format!("data:application/zip;base64,{encoded}\n"),
                MAX_BODY
            )
            .unwrap(),
            b"PK\x03\x04conteudo"
        );
        let refused = decode("a.xlsx", "não-é-base64!", MAX_BODY).unwrap_err();
        assert_eq!(refused.outcome, "refused_invalid");
        assert!(refused.message.contains("a.xlsx"));
        assert!(!refused.message.contains("não-é-base64"));
        let big = decode("a.xlsx", &encoded, 4).unwrap_err();
        assert!(big.message.contains("MiB"), "{}", big.message);
    }

    #[test]
    fn arguments_never_echo_the_content() {
        let refused = arguments_of(&object(json!({ "files": "UEsDBBQSEGREDO" })))
            .err()
            .unwrap();
        assert!(
            !refused.message.contains("UEsDBBQSEGREDO"),
            "{}",
            refused.message
        );
        let unknown = arguments_of(&object(json!({ "arquivos": [] })))
            .err()
            .unwrap();
        assert!(
            unknown.message.contains("unknown field `arquivos`"),
            "{}",
            unknown.message
        );
        let empty = Input::parse(&object(json!({}))).err().unwrap();
        assert!(empty.message.contains("ao menos uma planilha"));
        let many: Vec<Value> = (0..=MAX_FILES)
            .map(|_| json!({ "headers": ["Código"], "rows": [] }))
            .collect();
        let refused = Input::parse(&object(json!({ "sheets": many })))
            .err()
            .unwrap();
        assert!(
            refused.message.contains("no máximo 10"),
            "{}",
            refused.message
        );
    }

    #[test]
    fn the_rules_refusals_say_the_code_and_what_to_do() {
        let stale = refusal_of(ApiError {
            status: axum::http::StatusCode::CONFLICT,
            code: "preview_stale",
            title: "",
            detail: String::new(),
            extensions: Vec::new(),
        });
        assert_eq!(stale.outcome, "refused_invalid");
        assert!(stale.message.contains("preview_stale"));
        assert!(stale.message.contains("Nada foi gravado"));
        let duplicate = refusal_of(ApiError::asset_already_exists("x"));
        assert_eq!(duplicate.outcome, "refused_duplicate");
        assert!(duplicate.message.contains("asset_already_exists"));
    }
}
