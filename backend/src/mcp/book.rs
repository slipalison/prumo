//! O livro pelo MCP (docs/mcp.md, "Ferramentas"): listar, lançar, editar e
//! apagar lançamento (`list_transactions`, `add_transaction`,
//! `update_transaction`, `delete_transaction`), o "Registrar comprados" do
//! Aportar (`register_contribution`) e a transferência entre carteiras
//! (`transfer_position`). A validação e a escrita são as da tela —
//! `http::ledger::{create_in, update_in, delete_in, transfer_in}`,
//! `http::handlers::contribution_parts` e `Store::record_contribution_with` —,
//! com a posição refeita na mesma transação. Cada escrita fica no histórico e
//! se desfaz enquanto o livro estiver como ela deixou.

use std::collections::HashMap;

use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use time::Date;
use uuid::Uuid;

use super::changes::action_change;
use super::inputs::{self, number, optional_decimal, optional_number, PortfolioRef};
use super::tools::{args, read_only, schema, Ctx, Outcome, Refusal, ToolName};
use crate::domain::allocation::round_cents;
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::assistant_changes::ChangeAction;
use crate::domain::income::today_in_brazil;
use crate::domain::ledger::Kind;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::error::ApiError;
use crate::http::dto::{decimal, patch_decimal, ContributionItemRequest};
use crate::http::handlers::contribution_parts;
use crate::http::ledger::{
    create_in, delete_in, parse_date, transfer_in, update_in, CreateTransactionRequest,
    CreateTransferRequest, UpdateTransactionRequest,
};
use crate::store::assistant_changes::market_of;
use crate::store::{Asset, ContributionAlong, Transaction, TransactionFilter};

/// Quantos lançamentos `list_transactions` devolve no máximo.
pub const MAX_LISTED: usize = 200;
/// Sem `limit`, quantos.
const DEFAULT_LISTED: usize = 50;
/// A frase do desfazer, igual em toda escrita daqui.
const UNDO_HINT: &str = "Para desfazer: undo_last_batch, ou o Desfazer no app.";

/// Os tipos que `add_transaction` lança (a transferência é `transfer_position`).
const KINDS: [&str; 9] = [
    "opening",
    "buy",
    "sell",
    "split",
    "reverse_split",
    "bonus",
    "amortization",
    "redemption",
    "adjustment",
];

fn asset_properties() -> Value {
    json!({
        "symbol": { "type": "string",
                    "description": "O código do ativo na carteira (renda fixa sem código: o nome dela, como na carteira)." },
        "market": { "type": "string", "enum": ["b3", "us", "crypto", "treasury", "us_treasury", "manual"],
                    "description": "Opcional: o mercado, quando o mesmo código existe em mais de um." },
        "asset_class": { "type": "string",
                         "enum": ["br_stocks", "br_reits", "intl_stocks", "us_reits", "crypto", "fixed_income", "intl_fixed_income"],
                         "description": "Opcional: a classe, quando o mesmo código está em duas classes da carteira." }
    })
}

fn kind_property(description: &str) -> Value {
    json!({ "type": "string", "enum": KINDS, "description": description })
}

fn fields_properties() -> serde_json::Map<String, Value> {
    let value = json!({
        "trade_date": { "type": "string", "format": "date",
                        "description": "A data do negócio, AAAA-MM-DD (não pode ser no futuro)." },
        "quantity": { "type": "number",
                      "description": "Cotas (renda fixa por valor: o valor em reais). Só o ajuste tem sinal." },
        "unit_price": { "type": ["number", "null"], "minimum": 0,
                        "description": "O preço por unidade, na moeda do lançamento: obrigatório em compra, venda, resgate e amortização; proibido em desdobramento, grupamento e ajuste." },
        "fees": { "type": "number", "minimum": 0,
                  "description": "Taxas, em centavos de precisão: só no saldo inicial, compra, venda e resgate." },
        "currency": { "type": "string", "description": "A moeda, três letras (padrão BRL)." },
        "fx_rate": { "type": ["number", "null"], "exclusiveMinimum": 0,
                     "description": "Fora do real: quantos reais valia 1 unidade da moeda no dia." }
    });
    match value {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    }
}

fn write_hints(title: &str, destructive: bool, idempotent: bool) -> ToolAnnotations {
    ToolAnnotations::with_title(title)
        .read_only(false)
        .destructive(destructive)
        .idempotent(idempotent)
        .open_world(false)
}

fn add_schema() -> Value {
    let mut properties = fields_properties();
    for (key, value) in asset_properties().as_object().into_iter().flatten() {
        properties.insert(key.clone(), value.clone());
    }
    properties.insert(
        "portfolio".to_owned(),
        json!({ "type": "string",
                "description": "O nome (ou o id) da carteira. Obrigatório quando o ativo está em mais de uma." }),
    );
    properties.insert("kind".to_owned(), kind_property("O tipo do lançamento."));
    properties["trade_date"]["description"] =
        json!("A data do negócio, AAAA-MM-DD (padrão: hoje; não pode ser no futuro).");
    json!({
        "type": "object",
        "properties": properties,
        "required": ["symbol", "kind", "quantity"]
    })
}

fn update_schema() -> Value {
    let mut properties = fields_properties();
    properties.insert(
        "transaction_id".to_owned(),
        json!({ "type": "string", "format": "uuid", "description": "O id do lançamento, de list_transactions." }),
    );
    properties.insert("kind".to_owned(), kind_property("O tipo novo."));
    json!({
        "type": "object",
        "properties": properties,
        "required": ["transaction_id"]
    })
}

fn contribution_schema() -> Value {
    let mut item = asset_properties();
    item["quantity"] = json!({ "type": "number", "exclusiveMinimum": 0,
                               "description": "A quantidade comprada (renda fixa por valor: o valor)." });
    item["unit_price"] = json!({ "type": "number", "exclusiveMinimum": 0,
                                 "description": "O preço pago por unidade, em reais." });
    json!({
        "type": "object",
        "properties": {
            "portfolio": { "type": "string",
                           "description": "O nome (ou o id) da carteira. Obrigatório quando a pessoa tem mais de uma carteira ativa." },
            "items": {
                "type": "array", "minItems": 1,
                "items": { "type": "object", "properties": item, "required": ["symbol", "quantity", "unit_price"] },
                "description": "O que foi comprado: cada ativo uma vez, já na carteira."
            },
            "amount": { "type": "number", "minimum": 0,
                        "description": "O valor do aporte, em reais (padrão: a soma das compras)." },
            "cash_used": { "type": "number", "minimum": 0,
                           "description": "Quanto do aporte veio do caixa (get_cash), em reais (padrão: 0)." }
        },
        "required": ["items"]
    })
}

fn transfer_schema() -> Value {
    let mut properties = asset_properties();
    properties["from_portfolio"] = json!({ "type": "string",
        "description": "O nome (ou o id) da carteira de origem. Obrigatório quando o ativo está em mais de uma." });
    properties["to_portfolio"] = json!({ "type": "string",
        "description": "O nome (ou o id) da carteira de destino, ativa." });
    properties["quantity"] = json!({ "type": "number", "exclusiveMinimum": 0,
        "description": "As cotas transferidas (renda fixa por valor: o valor)." });
    properties["trade_date"] = json!({ "type": "string", "format": "date",
        "description": "A data, AAAA-MM-DD (padrão: hoje)." });
    json!({
        "type": "object",
        "properties": properties,
        "required": ["symbol", "to_portfolio", "quantity"]
    })
}

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::ListTransactions.as_str(),
            "Os lançamentos do livro (compra, venda, saldo inicial, desdobramento, \
             transferência…), com o id de cada um para editar ou apagar. Filtra por carteira, \
             ativo, tipo e período; ordena pela data (desc, o padrão, ou asc) e corta em \
             limit (até 200), dizendo quantos havia.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": { "type": "string", "description": "O nome (ou o id) da carteira. Sem ele: todas as ativas." },
                    "symbol": { "type": "string", "description": "Só os lançamentos desse código (renda fixa sem código: o nome)." },
                    "kind": { "type": "string",
                              "enum": ["opening", "buy", "sell", "split", "reverse_split", "bonus", "amortization", "redemption", "adjustment", "transfer_out", "transfer_in"],
                              "description": "Só os desse tipo." },
                    "from": { "type": "string", "format": "date", "description": "Desde, AAAA-MM-DD." },
                    "to": { "type": "string", "format": "date", "description": "Até, AAAA-MM-DD." },
                    "direction": { "type": "string", "enum": ["desc", "asc"], "description": "A ordem pela data: desc (padrão, o mais novo primeiro) ou asc." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": MAX_LISTED, "description": "Quantos (padrão 50, até 200)." }
                }
            })),
        )
        .with_title("Lançamentos")
        .with_annotations(read_only("Lançamentos")),
        Tool::new(
            ToolName::AddTransaction.as_str(),
            "Lança no livro de um ativo que já está na carteira: compra, venda, saldo inicial, \
             desdobramento, grupamento, bonificação, amortização, resgate ou ajuste, com a \
             regra do formulário do app (preço, taxa, moeda, câmbio; venda que passa da \
             posição é recusada). A posição se refaz. Ativo fora da carteira: recusa \
             (add_to_portfolio adiciona). Compra de aporte planejado é register_contribution; \
             transferência é transfer_position. Confirme com a pessoa antes. Fica no histórico \
             e se desfaz enquanto o lançamento estiver como foi lançado.",
            schema(add_schema()),
        )
        .with_title("Lançar")
        .with_annotations(write_hints("Lançar", false, false)),
        Tool::new(
            ToolName::UpdateTransaction.as_str(),
            "Edita um lançamento pelo id (list_transactions): só os campos mandados mudam; \
             null em unit_price ou fx_rate limpa. Na perna de uma transferência, só a data e \
             a quantidade, que mudam nas duas pernas. A posição se refaz desde o começo. \
             Confirme com a pessoa antes. Fica no histórico e se desfaz enquanto o lançamento \
             estiver como o assistente deixou.",
            schema(update_schema()),
        )
        .with_title("Editar lançamento")
        .with_annotations(write_hints("Editar lançamento", true, true)),
        Tool::new(
            ToolName::DeleteTransaction.as_str(),
            "Apaga um lançamento pelo id (list_transactions); a perna de uma transferência \
             leva a outra junto. A posição se refaz; apagar a compra que sustenta uma venda \
             depois é recusado. Confirme com a pessoa antes. Fica no histórico e se desfaz: o \
             lançamento volta igual, com o mesmo id e a mesma ordem.",
            schema(json!({
                "type": "object",
                "properties": {
                    "transaction_id": { "type": "string", "format": "uuid", "description": "O id do lançamento, de list_transactions." }
                },
                "required": ["transaction_id"]
            })),
        )
        .with_title("Apagar lançamento")
        .with_annotations(write_hints("Apagar lançamento", true, false)),
        Tool::new(
            ToolName::RegisterContribution.as_str(),
            "Registra um aporte feito, como o \"Registrar comprados\" do Aportar: as compras \
             (quantidade e preço de cada ativo da carteira), datadas hoje, e quanto veio do \
             caixa (cash_used, conferido contra o saldo de get_cash). Cada compra entra no \
             livro. Confirme com a pessoa antes. Fica no histórico e se desfaz (o aporte e as \
             compras saem) enquanto as compras estiverem como foram registradas.",
            schema(contribution_schema()),
        )
        .with_title("Registrar aporte")
        .with_annotations(write_hints("Registrar aporte", false, false)),
        Tool::new(
            ToolName::TransferPosition.as_str(),
            "Transfere cotas de um ativo de uma carteira para outra da pessoa, pelo custo \
             médio (não é venda nem aporte). O ativo entra no destino se ainda não estava lá. \
             Confirme com a pessoa antes. Fica no histórico e se desfaz (as duas pernas saem) \
             enquanto a transferência estiver como foi feita.",
            schema(transfer_schema()),
        )
        .with_title("Transferir entre carteiras")
        .with_annotations(write_hints("Transferir entre carteiras", false, false)),
    ]
}

// ------------------------------------------------------------- comuns --

/// O ativo pedido pelo símbolo (ou nome), com o mercado e a classe opcionais.
struct AssetQuery<'a> {
    symbol: &'a str,
    market: Option<Market>,
    class: Option<AssetClass>,
}

impl<'a> AssetQuery<'a> {
    fn new(symbol: &'a str, market: Option<&str>, class: Option<&str>) -> Result<Self, Refusal> {
        let symbol = symbol.trim();
        if symbol.is_empty() {
            return Err(Refusal::invalid("Diga o ativo (symbol)."));
        }
        let market = match market.map(str::trim).filter(|m| !m.is_empty()) {
            None => None,
            Some(text) => Some(market_of(text).ok_or_else(|| {
                Refusal::invalid("O mercado é b3, us, crypto, treasury, us_treasury ou manual.")
            })?),
        };
        let class = match class.map(str::trim).filter(|c| !c.is_empty()) {
            None => None,
            Some(text) => Some(
                AssetClass::parse(text)
                    .ok_or_else(|| Refusal::invalid(format!("Classe desconhecida: {text}.")))?,
            ),
        };
        Ok(Self {
            symbol,
            market,
            class,
        })
    }

    fn matches(&self, asset: &Asset) -> bool {
        let named = match &asset.symbol {
            Some(symbol) => symbol.eq_ignore_ascii_case(self.symbol),
            None => asset.display_name.trim().to_lowercase() == self.symbol.to_lowercase(),
        };
        named
            && self.market.is_none_or(|m| asset.market() == m)
            && self.class.is_none_or(|c| asset.asset_class == c)
    }
}

/// O ativo das carteiras ativas: na pedida; sem pedido, o único. Fora da
/// carteira recusa (add_to_portfolio adiciona); em mais de uma, pergunta.
async fn held(
    ctx: &Ctx<'_>,
    active: &[PortfolioRef],
    chosen: Option<&PortfolioRef>,
    query: &AssetQuery<'_>,
) -> Result<(PortfolioRef, Asset), Refusal> {
    let scope = match chosen {
        Some(p) => Scope::One(p.id),
        None => ctx.store.person_scope(ctx.user).await?,
    };
    let mut found: Vec<(PortfolioRef, Asset)> = ctx
        .store
        .portfolio_assets(&scope)
        .await?
        .into_iter()
        .filter(|(_, asset)| query.matches(asset))
        .filter_map(|(id, asset)| Some((active.iter().find(|p| p.id == id)?.clone(), asset)))
        .collect();
    let symbol = query.symbol;
    match found.len() {
        0 => Err(Refusal::new(
            "refused_not_held",
            match chosen {
                Some(p) => format!(
                    "{symbol} não está na carteira {}. add_to_portfolio adiciona o ativo, com a \
                     confirmação da pessoa.",
                    p.name
                ),
                None => format!(
                    "{symbol} não está em nenhuma carteira ativa. add_to_portfolio adiciona o \
                     ativo, com a confirmação da pessoa."
                ),
            },
        )),
        1 => Ok(found.remove(0)),
        _ => {
            let mut portfolios: Vec<PortfolioRef> = Vec::new();
            for (p, _) in found {
                if !portfolios.contains(&p) {
                    portfolios.push(p);
                }
            }
            match portfolios.as_slice() {
                [only] => Err(Refusal::new(
                    "refused_ambiguous",
                    format!(
                        "{symbol} aparece mais de uma vez na carteira {}: diga asset_class ou \
                         market.",
                        only.name
                    ),
                )),
                _ => Err(inputs::ambiguous(&portfolios)),
            }
        }
    }
}

/// Uma data do pedido; sem ela, hoje (Brasília).
fn date_or_today(ctx: &Ctx<'_>, name: &str, raw: Option<&str>) -> Result<Date, Refusal> {
    match raw.map(str::trim).filter(|r| !r.is_empty()) {
        None => Ok(today_in_brazil(ctx.now)),
        Some(text) => {
            parse_date(text).map_err(|_| Refusal::invalid(format!("{name} vai como AAAA-MM-DD.")))
        }
    }
}

fn optional_date(name: &str, raw: Option<&str>) -> Result<Option<Date>, Refusal> {
    raw.map(str::trim)
        .filter(|r| !r.is_empty())
        .map(|text| {
            parse_date(text).map_err(|_| Refusal::invalid(format!("{name} vai como AAAA-MM-DD.")))
        })
        .transpose()
}

/// O tipo pedido para lançar: a transferência tem a ferramenta dela.
fn kind_arg(raw: &str) -> Result<Kind, Refusal> {
    match Kind::parse(raw.trim()) {
        Some(kind) if kind.is_transfer() => Err(Refusal::invalid(
            "Transferência entre carteiras é transfer_position.",
        )),
        Some(kind) => Ok(kind),
        None => Err(Refusal::invalid(format!(
            "Tipo desconhecido: {raw}. Os tipos: {}.",
            KINDS.join(", ")
        ))),
    }
}

/// Um lançamento como o assistente lê.
fn transaction_json(t: &Transaction, names: &HashMap<PortfolioId, String>) -> Value {
    let f = &t.fields;
    json!({
        "id": t.id,
        "portfolio": { "id": t.portfolio_id, "name": names.get(&t.portfolio_id) },
        "symbol": t.symbol,
        "name": t.display_name,
        "asset_class": t.asset_class.as_str(),
        "kind": f.kind.as_str(),
        "trade_date": f.trade_date.to_string(),
        "quantity": number(f.quantity),
        "unit_price": optional_number(f.unit_price),
        "fees": number(f.fees),
        "currency": f.currency,
        "fx_rate": optional_number(f.fx_rate),
        "source": t.source.as_str(),
        "contribution_id": t.contribution_id,
        "transfer_id": t.transfer_id,
    })
}

fn names_of(active: &[PortfolioRef]) -> HashMap<PortfolioId, String> {
    active.iter().map(|p| (p.id, p.name.clone())).collect()
}

/// A posição do ativo depois da escrita: a quantidade e o preço médio.
async fn position_json(
    ctx: &Ctx<'_>,
    portfolio: PortfolioId,
    asset: Uuid,
) -> Result<Value, Refusal> {
    let positions = ctx.store.positions(&Scope::One(portfolio)).await?;
    Ok(positions.get(&asset).map_or(Value::Null, |p| {
        json!({
            "quantity": number(p.quantity),
            "average_price": optional_number(p.average_price()),
        })
    }))
}

/// O registro diz o ativo de que a chamada tratou.
fn about(outcome: Outcome, asset: &Asset) -> Outcome {
    match &asset.symbol {
        Some(symbol) => outcome.about(asset.market(), symbol),
        None => outcome,
    }
}

/// O lançamento pelo id, entre as carteiras ativas.
async fn find_transaction(
    ctx: &Ctx<'_>,
    active: &[PortfolioRef],
    id: Uuid,
) -> Result<(PortfolioRef, Transaction), Refusal> {
    for portfolio in active {
        if let Some(found) = ctx.store.transaction(portfolio.id, id).await? {
            return Ok((portfolio.clone(), found));
        }
    }
    Err(Refusal::new(
        "refused_not_found",
        format!(
            "Lançamento {id} não encontrado nas carteiras ativas. list_transactions mostra os ids."
        ),
    ))
}

fn label(t: &Transaction) -> &str {
    t.symbol.as_deref().unwrap_or(&t.display_name)
}

// -------------------------------------------------------------- listar --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    portfolio: Option<String>,
    symbol: Option<String>,
    kind: Option<String>,
    from: Option<String>,
    to: Option<String>,
    direction: Option<String>,
    limit: Option<usize>,
}

pub(super) async fn list(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: ListArgs = args(arguments)?;
    let kind = match a.kind.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        None => None,
        Some(text) => Some(
            Kind::parse(text)
                .ok_or_else(|| Refusal::invalid(format!("Tipo desconhecido: {text}.")))?,
        ),
    };
    let ascending = match a.direction.as_deref().map(str::trim) {
        None | Some("" | "desc") => false,
        Some("asc") => true,
        Some(other) => {
            return Err(Refusal::invalid(format!(
                "Valor desconhecido em direction: {other}."
            )))
        }
    };
    let limit = a.limit.unwrap_or(DEFAULT_LISTED);
    if limit == 0 || limit > MAX_LISTED {
        return Err(Refusal::invalid(format!("limit vai de 1 a {MAX_LISTED}.")));
    }
    let from = optional_date("from", a.from.as_deref())?;
    let to = optional_date("to", a.to.as_deref())?;
    if let (Some(from), Some(to)) = (from, to) {
        if from > to {
            return Err(Refusal::invalid(
                "A data inicial não pode ser depois da final.",
            ));
        }
    }
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let symbol = a.symbol.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let filter = TransactionFilter {
        asset_id: None,
        from,
        to,
    };
    // O livro vem do mais novo (data, depois ordem de entrada); o filtro e a
    // ordem pedida vêm antes do corte.
    let mut found: Vec<Transaction> = ctx
        .store
        .transactions(&scope, filter)
        .await?
        .into_iter()
        .filter(|t| kind.is_none_or(|k| t.fields.kind == k))
        .filter(|t| symbol.is_none_or(|s| label(t).eq_ignore_ascii_case(s)))
        .collect();
    if ascending {
        found.reverse();
    }
    let total = found.len();
    let names = names_of(&active);
    let shown: Vec<Value> = found
        .iter()
        .take(limit)
        .map(|t| transaction_json(t, &names))
        .collect();
    let mut outcome = Outcome::ok(json!({
        "portfolio": chosen.as_ref().map(PortfolioRef::json),
        "direction": if ascending { "asc" } else { "desc" },
        "total": total,
        "shown": shown.len(),
        "truncated": total > shown.len(),
        "transactions": shown,
    }));
    outcome.count = Some(u32::try_from(total).unwrap_or(u32::MAX));
    Ok(outcome)
}

// --------------------------------------------------------------- lançar --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AddArgs {
    symbol: String,
    market: Option<String>,
    asset_class: Option<String>,
    portfolio: Option<String>,
    kind: String,
    trade_date: Option<String>,
    #[serde(deserialize_with = "decimal")]
    quantity: Decimal,
    #[serde(default, deserialize_with = "optional_decimal")]
    unit_price: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    fees: Option<Decimal>,
    currency: Option<String>,
    #[serde(default, deserialize_with = "optional_decimal")]
    fx_rate: Option<Decimal>,
}

pub(super) async fn add(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: AddArgs = args(arguments)?;
    let kind = kind_arg(&a.kind)?;
    let query = AssetQuery::new(&a.symbol, a.market.as_deref(), a.asset_class.as_deref())?;
    let trade_date = date_or_today(ctx, "trade_date", a.trade_date.as_deref())?;
    let active = inputs::active_portfolios(ctx).await?;
    let chosen = inputs::pick_portfolio(&active, a.portfolio.as_deref())?;
    let (portfolio, asset) = held(ctx, &active, chosen.as_ref(), &query).await?;
    let body = CreateTransactionRequest {
        asset_id: asset.id,
        kind,
        trade_date,
        quantity: a.quantity,
        unit_price: a.unit_price,
        fees: a.fees,
        currency: a.currency,
        fx_rate: a.fx_rate,
    };
    let change = action_change(ctx, ChangeAction::AddTransaction);
    let stored = create_in(ctx.store, ctx.user, portfolio.id, &body, Some(&change)).await?;
    let names = names_of(&active);
    let outcome = Outcome::ok(json!({
        "transaction": transaction_json(&stored, &names),
        "position": position_json(ctx, portfolio.id, asset.id).await?,
        "changed": true,
        "change_id": change.id,
        "message": format!(
            "Lançado em {} na carteira {}. {UNDO_HINT}",
            label(&stored),
            portfolio.name
        ),
    }));
    let mut outcome = about(outcome, &asset);
    outcome.count = Some(1);
    Ok(outcome)
}

// --------------------------------------------------------------- editar --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    transaction_id: Uuid,
    kind: Option<String>,
    trade_date: Option<String>,
    #[serde(default, deserialize_with = "optional_decimal")]
    quantity: Option<Decimal>,
    #[serde(default, deserialize_with = "patch_decimal")]
    unit_price: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "optional_decimal")]
    fees: Option<Decimal>,
    currency: Option<String>,
    #[serde(default, deserialize_with = "patch_decimal")]
    fx_rate: Option<Option<Decimal>>,
}

pub(super) async fn update(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: UpdateArgs = args(arguments)?;
    let body = UpdateTransactionRequest {
        kind: a.kind.as_deref().map(kind_arg).transpose()?,
        trade_date: optional_date("trade_date", a.trade_date.as_deref())?,
        quantity: a.quantity,
        unit_price: a.unit_price,
        fees: a.fees,
        currency: a.currency,
        fx_rate: a.fx_rate,
    };
    let asks_nothing = body.kind.is_none()
        && body.trade_date.is_none()
        && body.quantity.is_none()
        && body.unit_price.is_none()
        && body.fees.is_none()
        && body.currency.is_none()
        && body.fx_rate.is_none();
    if asks_nothing {
        return Err(Refusal::invalid(
            "Nada a mudar: mande ao menos um campo do lançamento.",
        ));
    }
    let active = inputs::active_portfolios(ctx).await?;
    let (portfolio, before) = find_transaction(ctx, &active, a.transaction_id).await?;
    let change = action_change(ctx, ChangeAction::UpdateTransaction);
    let stored = update_in(ctx.store, portfolio.id, before.id, &body, Some(&change)).await?;
    let changed = super::wallets::recorded(ctx, change.id).await?;
    let names = names_of(&active);
    let message = if changed {
        format!("O lançamento de {} mudou. {UNDO_HINT}", label(&stored))
    } else {
        format!(
            "Nada mudou: o lançamento de {} já estava assim.",
            label(&stored)
        )
    };
    let position = match stored.asset_id {
        Some(asset) => position_json(ctx, portfolio.id, asset).await?,
        None => Value::Null,
    };
    let mut outcome = Outcome::ok(json!({
        "before": transaction_json(&before, &names),
        "transaction": transaction_json(&stored, &names),
        "position": position,
        "changed": changed,
        "change_id": changed.then_some(change.id),
        "message": message,
    }));
    if let Some(symbol) = &stored.symbol {
        if let Some(asset) = stored.asset_id {
            if let Some(found) = ctx.store.asset(&Scope::One(portfolio.id), asset).await? {
                outcome = outcome.about(found.market(), symbol);
            }
        }
    }
    outcome.count = Some(u32::from(changed));
    Ok(outcome)
}

// --------------------------------------------------------------- apagar --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteArgs {
    transaction_id: Uuid,
}

pub(super) async fn delete(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: DeleteArgs = args(arguments)?;
    let active = inputs::active_portfolios(ctx).await?;
    let (portfolio, current) = find_transaction(ctx, &active, a.transaction_id).await?;
    let market = match current.asset_id {
        Some(asset) => ctx
            .store
            .asset(&Scope::One(portfolio.id), asset)
            .await?
            .map(|a| a.market()),
        None => None,
    };
    let change = action_change(ctx, ChangeAction::DeleteTransaction);
    delete_in(ctx.store, portfolio.id, current.id, Some(&change)).await?;
    let names = names_of(&active);
    let both = current.transfer_id.is_some();
    let message = if both {
        format!(
            "As duas pernas da transferência de {} foram apagadas. {UNDO_HINT}",
            label(&current)
        )
    } else {
        format!(
            "O lançamento de {} foi apagado. {UNDO_HINT}",
            label(&current)
        )
    };
    let mut outcome = Outcome::ok(json!({
        "deleted": transaction_json(&current, &names),
        "both_transfer_legs": both,
        "changed": true,
        "change_id": change.id,
        "message": message,
    }));
    if let (Some(market), Some(symbol)) = (market, &current.symbol) {
        outcome = outcome.about(market, symbol);
    }
    outcome.count = Some(1);
    Ok(outcome)
}

// ---------------------------------------------------------------- aporte --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemArgs {
    symbol: String,
    market: Option<String>,
    asset_class: Option<String>,
    #[serde(deserialize_with = "decimal")]
    quantity: Decimal,
    #[serde(deserialize_with = "decimal")]
    unit_price: Decimal,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ContributionArgs {
    portfolio: Option<String>,
    items: Vec<ItemArgs>,
    #[serde(default, deserialize_with = "optional_decimal")]
    amount: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    cash_used: Option<Decimal>,
}

pub(super) async fn register_contribution(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: ContributionArgs = args(arguments)?;
    let active = inputs::active_portfolios(ctx).await?;
    let portfolio = inputs::writable(&active, a.portfolio.as_deref())?;
    let mut items = Vec::with_capacity(a.items.len());
    for item in &a.items {
        let query = AssetQuery::new(
            &item.symbol,
            item.market.as_deref(),
            item.asset_class.as_deref(),
        )?;
        let (_, asset) = held(ctx, &active, Some(&portfolio), &query).await?;
        items.push(ContributionItemRequest {
            asset_id: asset.id,
            quantity: item.quantity,
            unit_price: item.unit_price,
        });
    }
    let amount = a.amount.unwrap_or_else(|| {
        items
            .iter()
            .map(|i| round_cents(i.quantity * i.unit_price))
            .sum()
    });
    let (amount, cash_used, items) = contribution_parts(amount, a.cash_used, &items)?;
    let change = action_change(ctx, ChangeAction::RegisterContribution);
    let along = ContributionAlong {
        strategy: None,
        change: Some(&change),
    };
    let contribution = ctx
        .store
        .record_contribution_with(ctx.user, portfolio.id, amount, cash_used, &items, along)
        .await
        .map_err(ApiError::from)?;
    let bought: Vec<Value> = contribution
        .items
        .iter()
        .map(|i| {
            json!({
                "symbol": i.symbol, "name": i.display_name, "quantity": number(i.quantity),
                "unit_price": number(i.unit_price), "value": number(i.value),
            })
        })
        .collect();
    let mut outcome = Outcome::ok(json!({
        "portfolio": portfolio.json(),
        "contribution": {
            "id": contribution.id,
            "amount": number(contribution.amount),
            "cash_used": number(contribution.cash_used),
            "items": bought,
        },
        "changed": true,
        "change_id": change.id,
        "message": format!(
            "O aporte foi registrado na carteira {}, com {} compra(s) no livro. {UNDO_HINT}",
            portfolio.name,
            contribution.items.len()
        ),
    }));
    outcome.count = Some(1);
    Ok(outcome)
}

// ---------------------------------------------------------- transferir --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TransferArgs {
    symbol: String,
    market: Option<String>,
    asset_class: Option<String>,
    from_portfolio: Option<String>,
    to_portfolio: String,
    #[serde(deserialize_with = "decimal")]
    quantity: Decimal,
    trade_date: Option<String>,
}

pub(super) async fn transfer(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: TransferArgs = args(arguments)?;
    let query = AssetQuery::new(&a.symbol, a.market.as_deref(), a.asset_class.as_deref())?;
    let trade_date = date_or_today(ctx, "trade_date", a.trade_date.as_deref())?;
    let active = inputs::active_portfolios(ctx).await?;
    let to = inputs::pick_portfolio(&active, Some(&a.to_portfolio))?
        .ok_or_else(|| Refusal::invalid("Diga a carteira de destino (to_portfolio)."))?;
    let from = inputs::pick_portfolio(&active, a.from_portfolio.as_deref())?;
    let (from, asset) = held(ctx, &active, from.as_ref(), &query).await?;
    let body = CreateTransferRequest {
        asset_id: asset.id,
        to_portfolio_id: to.id.as_uuid(),
        trade_date,
        quantity: a.quantity,
    };
    let change = action_change(ctx, ChangeAction::TransferPosition);
    let done = transfer_in(ctx.store, ctx.user, from.id, &body, Some(&change)).await?;
    if done.created_asset {
        // O papel novo no destino: o streamer já o tem (mesmo símbolo).
        ctx.services.quotes.live().resync();
    }
    let names = names_of(&active);
    let outcome = Outcome::ok(json!({
        "transfer_id": done.id,
        "from": from.json(),
        "to": to.json(),
        "out": transaction_json(&done.out, &names),
        "in": transaction_json(&done.into, &names),
        "created_asset": done.created_asset,
        "changed": true,
        "change_id": change.id,
        "message": format!(
            "{} cota(s) de {} foram da carteira {} para a {}, pelo custo médio. {UNDO_HINT}",
            done.out.fields.quantity.normalize(),
            label(&done.out),
            from.name,
            to.name
        ),
    }));
    let mut outcome = about(outcome, &asset);
    outcome.count = Some(1);
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_to_launch_leave_the_transfer_out() {
        assert_eq!(kind_arg(" buy ").unwrap(), Kind::Buy);
        let transfer = kind_arg("transfer_out").unwrap_err();
        assert!(transfer.message.contains("transfer_position"));
        let unknown = kind_arg("gift").unwrap_err();
        assert_eq!(unknown.outcome, "refused_invalid");
        assert!(unknown.message.contains("reverse_split"));
        for kind in KINDS {
            assert!(
                Kind::parse(kind).is_some_and(|k| !k.is_transfer()),
                "{kind}"
            );
        }
    }

    #[test]
    fn the_asset_query_reads_market_and_class() {
        let query = AssetQuery::new(" qbtc11 ", Some("b3"), None).unwrap();
        assert_eq!(query.symbol, "qbtc11");
        assert_eq!(query.market, Some(Market::B3));
        assert!(AssetQuery::new("X", Some("mars"), None).is_err());
        assert!(AssetQuery::new("X", None, Some("gold")).is_err());
        assert!(AssetQuery::new("  ", None, None).is_err());
    }
}
