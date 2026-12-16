//! Os proventos lançados à mão e o IR que gravam pelo MCP (docs/mcp.md,
//! "Renda e impostos"; frente B do PR 2): lançar, editar e apagar provento
//! manual (`manage_income`); marcar DARF como pago, informar o IR retido e o
//! saldo de antes do Prumo (`update_taxes`); criar e renomear titular do IR,
//! só com o nome (`manage_taxpayer`: nenhum documento entra nem sai). A mesma
//! regra da tela (`http::income::{create_in, update_in, delete_in}`,
//! `http::tax::*_in`, `http::taxpayers::{create_in, rename_in}`), com
//! histórico e Desfazer pelo motor de linhas
//! (`store::assistant_changes::rows`).
//!
//! O assistente só mexe no provento lançado à mão (decisão 6): o automático e
//! o importado se mexem pelo app. O titular não se apaga pelo assistente. No
//! saldo de antes do Prumo, o campo omitido fica com o valor de hoje
//! (decisão 7), ao contrário do PUT da tela, que troca tudo.

use rmcp::model::{JsonObject, Tool};
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use time::Date;
use uuid::Uuid;

use super::changes::action_change;
use super::inputs::{self, dto_json, number, optional_decimal, PortfolioRef};
use super::portfolio::date_arg;
use super::tools::{args, schema, Ctx, Outcome, Refusal, ToolName};
use super::wallets::{recorded, taxpayer_choice, write_hints, UNDO_HINT};
use crate::domain::answers::short_text;
use crate::domain::asset_class::Market;
use crate::domain::assistant_changes::ChangeAction;
use crate::domain::income::{IncomeKind, IncomeSource};
use crate::domain::portfolio::Scope;
use crate::error::ApiError;
use crate::http::dto::patch_decimal;
use crate::http::income::{
    create_in, delete_in, update_in, withholding_by_rule, CreateIncomeRequest, UpdateIncomeRequest,
};
use crate::http::tax::{
    carryforward_now, delete_withholding_in, mark_paid_in, put_carryforward_in, put_withholding_in,
    unmark_paid_in, CarryforwardRequest,
};
use crate::http::taxpayers::{self, TaxScope};
use crate::store::assistant_changes::NewChange;
use crate::store::taxpayers::Taxpayer;
use crate::store::{Asset, IncomeEvent};

/// Tamanho do nome (texto de fora) na resposta.
const NAME_MAX: usize = 120;

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::ManageIncome.as_str(),
            "Lança, edita ou apaga um provento lançado à mão (source manual). O automático e o \
             importado só se mexem no app. Lançar: symbol (o ativo da carteira), kind, \
             pay_date, amount_per_unit (R$ por cota; na renda fixa por valor, o valor \
             recebido); sem quantity, vale a quantidade do livro na data com, como no app; sem \
             withholding, o IR retido da regra do tipo. Editar: income (o id, de get_income) e \
             só os campos a mudar: o omitido fica como está; sem withholding, o IR retido \
             mantém o modo (pela regra, recalcula sobre o bruto novo; informado, fica o \
             valor); withholding null volta à regra. Apagar: income. Confirme com a pessoa antes. Fica no histórico e se desfaz \
             (undo_last_batch ou o Desfazer no app).",
            schema(income_schema()),
        )
        .with_title("Gerir provento")
        .with_annotations(write_hints("Gerir provento", true, false)),
        Tool::new(
            ToolName::UpdateTaxes.as_str(),
            "Muda dados do IR de um titular: marca ou desmarca DARF como pago (o valor marcado \
             é o calculado agora, como no app; só um DARF a pagar se marca), informa ou limpa \
             o IR retido de um mês (R$, da nota) e muda o saldo de antes do Prumo (R$ em 1º de \
             janeiro do ano; o campo omitido fica como está). Confirme com a pessoa antes. \
             Fica no histórico e se desfaz (undo_last_batch ou o Desfazer no app).",
            schema(taxes_schema()),
        )
        .with_title("Dados do IR")
        .with_annotations(write_hints("Dados do IR", true, false)),
        Tool::new(
            ToolName::ManageTaxpayer.as_str(),
            "Cria ou renomeia um titular do IR, só com o nome (1 a 60 caracteres, único): \
             nenhum documento entra (o CPF fica fora). O titular não se apaga pelo assistente. \
             Para ligar uma carteira ao titular, update_portfolio com taxpayer. Confirme com a \
             pessoa antes. Fica no histórico e se desfaz (undo_last_batch ou o Desfazer no app).",
            schema(json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["create", "rename"] },
                    "name": { "type": "string", "minLength": 1, "maxLength": 60,
                              "description": "O nome do titular (o novo, no rename)." },
                    "taxpayer": { "type": "string",
                                  "description": "O titular a renomear: o nome ou o id." }
                },
                "required": ["action", "name"]
            })),
        )
        .with_title("Gerir titular do IR")
        .with_annotations(write_hints("Gerir titular do IR", true, false)),
    ]
}

fn money_property(description: &str) -> Value {
    json!({ "type": ["number", "string"], "description": description })
}

fn income_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "action": { "type": "string", "enum": ["add", "update", "delete"] },
            "portfolio": { "type": "string",
                           "description": "A carteira (o nome ou o id; uma só). Sem ela: no add, a única ativa; no update e no delete, a do provento." },
            "symbol": { "type": "string",
                        "description": "O ativo da carteira (no add): o código ou, na renda fixa sem código, o nome." },
            "income": { "type": "string",
                        "description": "O id do provento (no update e no delete), de get_income." },
            "kind": { "type": "string",
                      "enum": ["dividend", "jcp", "reit_income", "amortization", "other", "interest"] },
            "ex_date": { "type": ["string", "null"], "format": "date",
                         "description": "A data com (AAAA-MM-DD), opcional; no update, null a tira." },
            "pay_date": { "type": "string", "format": "date",
                          "description": "O dia do pagamento (AAAA-MM-DD)." },
            "amount_per_unit": money_property("O valor bruto por cota, em R$ (maior que zero)."),
            "quantity": money_property("A quantidade de cotas. Sem ela no add, a do livro na data com."),
            "withholding": { "type": ["number", "string", "null"],
                             "description": "O IR retido, em R$ (de 0 ao bruto). No add, sem ele, o da regra do tipo. No update, sem ele mantém o modo (pela regra recalcula, informado fica); null volta à regra." }
        },
        "required": ["action"]
    })
}

fn taxes_schema() -> Value {
    let loss = |what: &str| money_property(&format!("{what}, em R$ (saldo de antes do Prumo)."));
    json!({
        "type": "object",
        "properties": {
            "action": { "type": "string",
                        "enum": ["mark_darf_paid", "unmark_darf_paid", "set_withholding",
                                 "clear_withholding", "set_carryforward"] },
            "taxpayer": { "type": "string",
                          "description": "O titular: o nome ou o id. Sem ele (nem portfolio), Eu." },
            "portfolio": { "type": "string",
                           "description": "Ou a carteira, que dá o titular dela." },
            "year": { "type": "integer",
                      "description": "O ano do mês (DARF e IR retido); no saldo de antes do Prumo, o ano em cujo 1º de janeiro o saldo vale." },
            "month": { "type": "integer", "minimum": 1, "maximum": 12 },
            "code": { "type": "string", "enum": ["6015", "4600"],
                      "description": "O código do DARF: 6015 (bolsa) ou 4600 (cripto)." },
            "amount": money_property("O IR retido do mês, em R$, como na nota (set_withholding)."),
            "common_loss": loss("O prejuízo em operações comuns"),
            "day_trade_loss": loss("O prejuízo em day trade"),
            "real_estate_fund_loss": loss("O prejuízo em FII"),
            "agribusiness_fund_loss": loss("O prejuízo em Fiagro"),
            "pending_exchange_darf": loss("O DARF 6015 abaixo do mínimo acumulado"),
            "pending_capital_gain_darf": loss("O DARF 4600 abaixo do mínimo acumulado"),
            "abroad_loss": loss("O prejuízo das aplicações no exterior")
        },
        "required": ["action"]
    })
}

/// O resultado de uma escrita: o objeto, se mudou, o id da ação e a frase.
fn written(body: Value, changed: bool, change: Uuid, message: String) -> Outcome {
    let mut out = body;
    out["changed"] = json!(changed);
    out["change_id"] = json!(changed.then_some(change));
    out["message"] = json!(message);
    let mut outcome = Outcome::ok(out);
    outcome.count = Some(u32::from(changed));
    outcome
}

/// "03/2026".
fn month_label(year: i32, month: u8) -> String {
    format!("{month:02}/{year}")
}

/// Três estados de um campo: ausente (`None`), `null` (`Some(None)`) e valor.
fn patch_text<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(deserializer).map(Some)
}

// ------------------------------------------------------------- proventos --

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum IncomeAction {
    Add,
    Update,
    Delete,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IncomeArgs {
    action: IncomeAction,
    portfolio: Option<String>,
    symbol: Option<String>,
    income: Option<String>,
    kind: Option<IncomeKind>,
    #[serde(default, deserialize_with = "patch_text")]
    ex_date: Option<Option<String>>,
    pay_date: Option<String>,
    #[serde(default, deserialize_with = "optional_decimal")]
    amount_per_unit: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    quantity: Option<Decimal>,
    /// Ausente, `null` (a regra) ou o valor informado.
    #[serde(default, deserialize_with = "patch_decimal")]
    withholding: Option<Option<Decimal>>,
}

impl IncomeArgs {
    /// Algum campo do provento veio (no apagar, nenhum vem).
    fn has_fields(&self) -> bool {
        self.kind.is_some()
            || self.ex_date.is_some()
            || self.pay_date.is_some()
            || self.amount_per_unit.is_some()
            || self.quantity.is_some()
            || self.withholding.is_some()
    }

    /// O IR retido do editar (decisão 7): ausente, o modo de hoje — pela
    /// regra (`by_rule`) recalcula sobre o bruto novo (`None`), informado fica
    /// o valor; `null`, a regra; número, o informado.
    fn withholding_after(&self, current: &IncomeEvent, by_rule: bool) -> Option<Decimal> {
        match self.withholding {
            None if by_rule => None,
            None => Some(current.withholding),
            Some(chosen) => chosen,
        }
    }

    /// A data com pedida: `Some(None)` tira (só no editar).
    fn ex_date(&self) -> Result<Option<Option<Date>>, Refusal> {
        match &self.ex_date {
            None => Ok(None),
            Some(None) => Ok(Some(None)),
            Some(Some(text)) => Ok(Some(date_arg("ex_date", Some(text))?)),
        }
    }
}

/// O provento como o assistente lê.
fn income_json(event: &IncomeEvent, portfolio: &PortfolioRef) -> Value {
    json!({
        "id": event.id,
        "portfolio": portfolio.json(),
        "symbol": event.symbol,
        "name": short_text(&event.display_name, NAME_MAX),
        "kind": event.kind,
        "ex_date": event.ex_date.map(|d| d.to_string()),
        "pay_date": event.pay_date.to_string(),
        "amount_per_unit": number(event.amount_per_unit),
        "quantity": number(event.quantity),
        "gross": number(event.gross),
        "withholding": number(event.withholding),
        "net": number(event.net),
        "source": event.source.as_str(),
    })
}

/// O papel do provento na frase: o código ou o nome.
fn income_label(event: &IncomeEvent) -> String {
    event
        .symbol
        .clone()
        .or_else(|| short_text(&event.display_name, NAME_MAX))
        .unwrap_or_default()
}

/// A ação de provento, com a carteira, o ativo, o mercado e o papel.
fn income_change<'a>(
    ctx: &'a Ctx<'_>,
    action: ChangeAction,
    portfolio: &PortfolioRef,
    asset: Option<(Uuid, Market)>,
    symbol: Option<&'a str>,
) -> NewChange<'a> {
    NewChange {
        portfolio: Some(portfolio.id),
        asset_id: asset.map(|(id, _)| id),
        market: asset.map(|(_, market)| market),
        symbol,
        ..action_change(ctx, action)
    }
}

/// O resultado com o ativo do provento no registro de acessos.
fn about(outcome: Outcome, market: Option<Market>, symbol: Option<&str>) -> Outcome {
    match (market, symbol) {
        (Some(market), Some(symbol)) => outcome.about(market, symbol),
        _ => outcome,
    }
}

pub(super) async fn manage_income(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: IncomeArgs = args(arguments)?;
    match a.action {
        IncomeAction::Add => add_income(a, ctx).await,
        IncomeAction::Update => update_income(a, ctx).await,
        IncomeAction::Delete => delete_income(a, ctx).await,
    }
}

/// O ativo da carteira pelo código (sem diferença de maiúsculas) ou, na renda
/// fixa sem código, pelo nome.
async fn held_asset(ctx: &Ctx<'_>, portfolio: &PortfolioRef, raw: &str) -> Result<Asset, Refusal> {
    let wanted = raw.trim();
    let lower = wanted.to_lowercase();
    let mut found: Vec<Asset> = ctx
        .store
        .portfolio_assets(&Scope::One(portfolio.id))
        .await?
        .into_iter()
        .map(|(_, asset)| asset)
        .filter(|asset| match &asset.symbol {
            Some(symbol) => symbol.eq_ignore_ascii_case(wanted),
            None => asset.display_name.trim().to_lowercase() == lower,
        })
        .collect();
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(Refusal::new(
            "refused_not_held",
            format!(
                "{wanted} não está na carteira {}. Provento só se lança em ativo da carteira.",
                portfolio.name
            ),
        )),
        _ => Err(Refusal::new(
            "refused_ambiguous",
            format!(
                "{wanted} aparece mais de uma vez na carteira {}: lance pelo app.",
                portfolio.name
            ),
        )),
    }
}

async fn add_income(a: IncomeArgs, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    if a.income.is_some() {
        return Err(Refusal::invalid(
            "income é para editar ou apagar; para lançar, mande symbol e os campos.",
        ));
    }
    let (Some(symbol), Some(kind), Some(pay_date), Some(amount_per_unit)) = (
        a.symbol.as_deref(),
        a.kind,
        date_arg("pay_date", a.pay_date.as_deref())?,
        a.amount_per_unit,
    ) else {
        return Err(Refusal::invalid(
            "Para lançar, mande symbol, kind, pay_date e amount_per_unit.",
        ));
    };
    let active = inputs::active_portfolios(ctx).await?;
    let portfolio = inputs::writable(&active, a.portfolio.as_deref())?;
    let asset = held_asset(ctx, &portfolio, symbol).await?;
    let body = CreateIncomeRequest {
        asset_id: asset.id,
        kind,
        ex_date: a.ex_date()?.flatten(),
        pay_date,
        amount_per_unit,
        quantity: a.quantity,
        withholding: a.withholding.flatten(),
    };
    let market = asset.market();
    let change = income_change(
        ctx,
        ChangeAction::AddIncome,
        &portfolio,
        Some((asset.id, market)),
        asset.symbol.as_deref(),
    );
    let event = create_in(ctx.store, ctx.user, portfolio.id, &body, Some(&change)).await?;
    let message = format!(
        "Provento de {} lançado na carteira {}. {UNDO_HINT}",
        income_label(&event),
        portfolio.name
    );
    let outcome = written(
        json!({ "income": income_json(&event, &portfolio) }),
        true,
        change.id,
        message,
    );
    Ok(about(outcome, Some(market), asset.symbol.as_deref()))
}

/// O provento pedido entre as carteiras ativas (na pedida, se veio), só o
/// lançado à mão.
async fn manual_event(
    ctx: &Ctx<'_>,
    a: &IncomeArgs,
) -> Result<(PortfolioRef, IncomeEvent), Refusal> {
    if a.symbol.is_some() {
        return Err(Refusal::invalid(
            "O ativo de um provento não muda: apague e lance de novo.",
        ));
    }
    let raw = a
        .income
        .as_deref()
        .map(str::trim)
        .ok_or_else(|| Refusal::invalid("Diga o provento (income: o id, de get_income)."))?;
    let id: Uuid = raw
        .parse()
        .map_err(|_| Refusal::invalid("income é o id do provento, de get_income."))?;
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let event = ctx.store.income_event(&scope, id).await?;
    let found = event.and_then(|event| {
        let portfolio = chosen
            .clone()
            .or_else(|| active.iter().find(|p| p.id == event.portfolio_id).cloned())?;
        Some((portfolio, event))
    });
    let (portfolio, event) = found.ok_or_else(|| {
        Refusal::new(
            "refused_not_found",
            format!("Provento {id} não encontrado nas carteiras ativas."),
        )
    })?;
    if event.source != IncomeSource::Manual {
        return Err(Refusal::invalid(format!(
            "Esse provento de {} não foi lançado à mão ({}): o automático e o importado se \
             mexem só pelo app.",
            income_label(&event),
            event.source.as_str()
        )));
    }
    Ok((portfolio, event))
}

/// O mercado do ativo do provento, se ele ainda está na carteira.
async fn event_market(
    ctx: &Ctx<'_>,
    portfolio: &PortfolioRef,
    event: &IncomeEvent,
) -> Result<Option<(Uuid, Market)>, Refusal> {
    let Some(asset) = event.asset_id else {
        return Ok(None);
    };
    Ok(ctx
        .store
        .asset(&Scope::One(portfolio.id), asset)
        .await?
        .map(|found| (found.id, found.market())))
}

async fn update_income(a: IncomeArgs, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    if !a.has_fields() {
        return Err(Refusal::invalid(
            "Nada a mudar: mande ao menos um campo do provento.",
        ));
    }
    let (portfolio, current) = manual_event(ctx, &a).await?;
    let by_rule =
        a.withholding.is_none() && withholding_by_rule(ctx.store, portfolio.id, &current).await?;
    let body = UpdateIncomeRequest {
        kind: a.kind,
        ex_date: a.ex_date()?,
        pay_date: date_arg("pay_date", a.pay_date.as_deref())?,
        amount_per_unit: a.amount_per_unit,
        quantity: a.quantity,
        withholding: a.withholding_after(&current, by_rule),
    };
    let asset = event_market(ctx, &portfolio, &current).await?;
    let change = income_change(
        ctx,
        ChangeAction::UpdateIncome,
        &portfolio,
        asset,
        current.symbol.as_deref(),
    );
    let event = update_in(ctx.store, portfolio.id, current.id, &body, Some(&change)).await?;
    let changed = recorded(ctx, change.id).await?;
    let label = income_label(&event);
    let message = if changed {
        format!("O provento de {label} mudou. {UNDO_HINT}")
    } else {
        format!("Nada mudou: o provento de {label} já estava assim.")
    };
    let body = json!({
        "before": income_json(&current, &portfolio),
        "income": income_json(&event, &portfolio),
    });
    let outcome = written(body, changed, change.id, message);
    Ok(about(
        outcome,
        asset.map(|(_, market)| market),
        current.symbol.as_deref(),
    ))
}

async fn delete_income(a: IncomeArgs, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    if a.has_fields() {
        return Err(Refusal::invalid(
            "Para apagar, mande só income (o id do provento).",
        ));
    }
    let (portfolio, current) = manual_event(ctx, &a).await?;
    let asset = event_market(ctx, &portfolio, &current).await?;
    let change = income_change(
        ctx,
        ChangeAction::DeleteIncome,
        &portfolio,
        asset,
        current.symbol.as_deref(),
    );
    delete_in(ctx.store, portfolio.id, current.id, Some(&change)).await?;
    let message = format!(
        "O provento de {} foi apagado da carteira {}. {UNDO_HINT}",
        income_label(&current),
        portfolio.name
    );
    let outcome = written(
        json!({ "deleted": income_json(&current, &portfolio) }),
        true,
        change.id,
        message,
    );
    Ok(about(
        outcome,
        asset.map(|(_, market)| market),
        current.symbol.as_deref(),
    ))
}

// ------------------------------------------------------------------- IR --

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TaxAction {
    MarkDarfPaid,
    UnmarkDarfPaid,
    SetWithholding,
    ClearWithholding,
    SetCarryforward,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaxArgs {
    action: TaxAction,
    taxpayer: Option<String>,
    portfolio: Option<String>,
    year: Option<i32>,
    month: Option<u8>,
    code: Option<String>,
    #[serde(default, deserialize_with = "optional_decimal")]
    amount: Option<Decimal>,
    // O saldo de antes do Prumo: só os campos que vieram.
    #[serde(default, deserialize_with = "optional_decimal")]
    common_loss: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    day_trade_loss: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    real_estate_fund_loss: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    agribusiness_fund_loss: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pending_exchange_darf: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    pending_capital_gain_darf: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    abroad_loss: Option<Decimal>,
}

impl TaxArgs {
    /// Algum campo do saldo de antes do Prumo veio.
    fn carry_any(&self) -> bool {
        [
            self.common_loss,
            self.day_trade_loss,
            self.real_estate_fund_loss,
            self.agribusiness_fund_loss,
            self.pending_exchange_darf,
            self.pending_capital_gain_darf,
            self.abroad_loss,
        ]
        .iter()
        .any(Option::is_some)
    }

    /// O mês pedido (DARF e IR retido), com o que não cabe na ação recusado.
    fn month(&self, with_code: bool, with_amount: bool) -> Result<(i32, u8), Refusal> {
        if self.carry_any() {
            return Err(Refusal::invalid(
                "Os campos do saldo de antes do Prumo são só para set_carryforward.",
            ));
        }
        if self.code.is_some() && !with_code {
            return Err(Refusal::invalid("code é só para o DARF."));
        }
        if self.amount.is_some() && !with_amount {
            return Err(Refusal::invalid(
                "amount é só para set_withholding: o valor do DARF marcado é o calculado agora.",
            ));
        }
        let (Some(year), Some(month)) = (self.year, self.month) else {
            return Err(Refusal::invalid("Diga o mês: year e month."));
        };
        if !(1..=12).contains(&month) {
            return Err(Refusal::invalid("month vai de 1 a 12."));
        }
        Ok((year, month))
    }

    /// O DARF pedido: o mês e o código.
    fn darf(&self) -> Result<(i32, u8, &str), Refusal> {
        let (year, month) = self.month(true, false)?;
        let code = self
            .code
            .as_deref()
            .map(str::trim)
            .ok_or_else(|| Refusal::invalid("Diga o código do DARF (code: 6015 ou 4600)."))?;
        Ok((year, month, code))
    }
}

/// O titular do IR pedido: pelo nome ou id; ou o da carteira; sem nenhum dos
/// dois, o "Eu".
async fn tax_scope(ctx: &Ctx<'_>, a: &TaxArgs) -> Result<TaxScope, Refusal> {
    match (a.taxpayer.as_deref(), a.portfolio.as_deref()) {
        (Some(_), Some(_)) => Err(Refusal::invalid(
            "Mande taxpayer ou portfolio, não os dois.",
        )),
        (Some(raw), None) => {
            let id = chosen_taxpayer(ctx, raw).await?;
            Ok(TaxScope::of_taxpayer(ctx.store, ctx.user, id).await?)
        }
        (None, raw) => {
            let active = inputs::active_portfolios(ctx).await?;
            let (scope, _) = inputs::scope_of(ctx, &active, raw).await?;
            Ok(TaxScope::resolve(ctx.store, ctx.user, &scope).await?)
        }
    }
}

/// Os titulares da pessoa.
async fn all_taxpayers(ctx: &Ctx<'_>) -> Result<Vec<Taxpayer>, Refusal> {
    Ok(ctx
        .store
        .taxpayers(ctx.user)
        .await?
        .into_iter()
        .map(|t| t.taxpayer)
        .collect())
}

/// Um titular pelo nome ou pelo id (`none` não vale aqui).
async fn chosen_taxpayer(ctx: &Ctx<'_>, raw: &str) -> Result<Uuid, Refusal> {
    let all = all_taxpayers(ctx).await?;
    match taxpayer_choice(&all, Some(raw))? {
        Some(Some(id)) => Ok(id),
        _ => Err(Refusal::invalid("Diga o titular pelo nome ou pelo id.")),
    }
}

fn taxpayer_json(taxpayer: &Taxpayer) -> Value {
    json!({ "id": taxpayer.id, "name": taxpayer.name, "is_self": taxpayer.is_self })
}

/// A rota respondeu 404 (nada a tirar): nada mudou.
fn nothing_there(result: Result<(), ApiError>) -> Result<bool, Refusal> {
    match result {
        Ok(()) => Ok(true),
        Err(error) if error.status.as_u16() == 404 => Ok(false),
        Err(error) => Err(error.into()),
    }
}

pub(super) async fn update_taxes(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: TaxArgs = args(arguments)?;
    if a.action != TaxAction::SetCarryforward {
        // O mês e os campos que cabem na ação, antes de qualquer leitura.
        let darf = matches!(
            a.action,
            TaxAction::MarkDarfPaid | TaxAction::UnmarkDarfPaid
        );
        a.month(darf, a.action == TaxAction::SetWithholding)?;
    }
    let scope = tax_scope(ctx, &a).await?;
    match a.action {
        TaxAction::MarkDarfPaid => mark_darf(&a, &scope, ctx).await,
        TaxAction::UnmarkDarfPaid => unmark_darf(&a, &scope, ctx).await,
        TaxAction::SetWithholding => set_withholding(&a, &scope, ctx).await,
        TaxAction::ClearWithholding => clear_withholding(&a, &scope, ctx).await,
        TaxAction::SetCarryforward => set_carryforward(&a, &scope, ctx).await,
    }
}

async fn mark_darf(a: &TaxArgs, scope: &TaxScope, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let (year, month, code) = a.darf()?;
    let change = action_change(ctx, ChangeAction::SetDarfPaid);
    let darf = mark_paid_in(ctx.store, scope, year, month, code, Some(&change)).await?;
    let changed = recorded(ctx, change.id).await?;
    let what = format!("o DARF {} de {}", darf.code, month_label(year, month));
    let message = if changed {
        format!("Marcado como pago {what}, com o valor de agora. {UNDO_HINT}")
    } else {
        format!("Nada mudou: {what} já estava marcado como pago com esse valor.")
    };
    let body = json!({
        "taxpayer": taxpayer_json(&scope.taxpayer),
        "year": year,
        "month": month,
        "darf": dto_json(&darf)?,
    });
    Ok(written(body, changed, change.id, message))
}

async fn unmark_darf(a: &TaxArgs, scope: &TaxScope, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let (year, month, code) = a.darf()?;
    let change = action_change(ctx, ChangeAction::SetDarfPaid);
    let done = unmark_paid_in(ctx.store, scope, year, month, code, Some(&change)).await;
    let changed = nothing_there(done)?;
    let what = format!("o DARF {code} de {}", month_label(year, month));
    let message = if changed {
        format!("Desmarcado como pago {what}. {UNDO_HINT}")
    } else {
        format!("Nada mudou: {what} não estava marcado como pago.")
    };
    let body = json!({
        "taxpayer": taxpayer_json(&scope.taxpayer),
        "darf": { "year": year, "month": month, "code": code, "paid": false },
    });
    Ok(written(body, changed, change.id, message))
}

async fn set_withholding(a: &TaxArgs, scope: &TaxScope, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let (year, month) = a.month(false, true)?;
    let amount = a
        .amount
        .ok_or_else(|| Refusal::invalid("Diga o IR retido do mês (amount, em R$)."))?;
    let change = action_change(ctx, ChangeAction::SetWithholding);
    let informed = put_withholding_in(ctx.store, scope, year, month, amount, Some(&change)).await?;
    let changed = recorded(ctx, change.id).await?;
    let when = month_label(year, month);
    let message = if changed {
        format!("O IR retido de {when} agora é o informado. {UNDO_HINT}")
    } else {
        format!("Nada mudou: o IR retido de {when} já era esse.")
    };
    let body = json!({
        "taxpayer": taxpayer_json(&scope.taxpayer),
        "withholding": dto_json(&informed)?,
    });
    Ok(written(body, changed, change.id, message))
}

async fn clear_withholding(
    a: &TaxArgs,
    scope: &TaxScope,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let (year, month) = a.month(false, false)?;
    let change = action_change(ctx, ChangeAction::SetWithholding);
    let done = delete_withholding_in(ctx.store, scope, year, month, Some(&change)).await;
    let changed = nothing_there(done)?;
    let when = month_label(year, month);
    let message = if changed {
        format!("O IR retido de {when} voltou à regra. {UNDO_HINT}")
    } else {
        format!("Nada mudou: o IR retido de {when} já seguia a regra.")
    };
    let body = json!({
        "taxpayer": taxpayer_json(&scope.taxpayer),
        "withholding": { "year": year, "month": month, "amount": null, "by_rule": true },
    });
    Ok(written(body, changed, change.id, message))
}

async fn set_carryforward(
    a: &TaxArgs,
    scope: &TaxScope,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    if a.month.is_some() || a.code.is_some() || a.amount.is_some() {
        return Err(Refusal::invalid(
            "O saldo de antes do Prumo leva year e os campos do saldo; month, code e amount \
             não entram.",
        ));
    }
    if a.year.is_none() && !a.carry_any() {
        return Err(Refusal::invalid(
            "Nada a mudar: mande year ou ao menos um campo do saldo.",
        ));
    }
    // Campo omitido fica com o valor de hoje (decisão 7).
    let (now, _) = carryforward_now(ctx.store, scope.taxpayer.id).await?;
    let c = a;
    let body = CarryforwardRequest {
        year: a.year.unwrap_or(now.year),
        common_loss: c.common_loss.unwrap_or(now.common_loss),
        day_trade_loss: c.day_trade_loss.unwrap_or(now.day_trade_loss),
        real_estate_fund_loss: c.real_estate_fund_loss.unwrap_or(now.real_estate_fund_loss),
        agribusiness_fund_loss: c
            .agribusiness_fund_loss
            .unwrap_or(now.agribusiness_fund_loss),
        pending_exchange_darf: c.pending_exchange_darf.unwrap_or(now.pending_exchange_darf),
        pending_capital_gain_darf: c
            .pending_capital_gain_darf
            .unwrap_or(now.pending_capital_gain_darf),
        abroad_loss: c.abroad_loss.unwrap_or(now.abroad_loss),
    };
    let change = action_change(ctx, ChangeAction::SetCarryforward);
    let saved = put_carryforward_in(ctx.store, scope, &body, Some(&change)).await?;
    let changed = recorded(ctx, change.id).await?;
    let name = &scope.taxpayer.name;
    let message = if changed {
        format!("O saldo de antes do Prumo de {name} mudou. {UNDO_HINT}")
    } else {
        format!("Nada mudou: o saldo de antes do Prumo de {name} já era esse.")
    };
    let mut carry = dto_json(&saved)?;
    if let Some(object) = carry.as_object_mut() {
        object.remove("taxpayer");
    }
    let body = json!({
        "taxpayer": taxpayer_json(&scope.taxpayer),
        "carryforward": carry,
    });
    Ok(written(body, changed, change.id, message))
}

// -------------------------------------------------------------- titulares --

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TaxpayerAction {
    Create,
    Rename,
    /// Outra (apagar, por exemplo): o titular não se apaga pelo assistente.
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaxpayerArgs {
    action: TaxpayerAction,
    name: Option<String>,
    taxpayer: Option<String>,
}

impl TaxpayerArgs {
    fn name(&self) -> Result<&str, Refusal> {
        self.name
            .as_deref()
            .ok_or_else(|| Refusal::invalid("Diga o nome do titular (name)."))
    }
}

pub(super) async fn manage_taxpayer(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: TaxpayerArgs = args(arguments)?;
    match a.action {
        TaxpayerAction::Create => create_taxpayer(a, ctx).await,
        TaxpayerAction::Rename => rename_taxpayer(a, ctx).await,
        TaxpayerAction::Other => Err(Refusal::invalid(
            "As ações são create e rename. O titular não se apaga pelo assistente: só no app.",
        )),
    }
}

async fn create_taxpayer(a: TaxpayerArgs, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    if a.taxpayer.is_some() {
        return Err(Refusal::invalid(
            "taxpayer é para renomear; para criar, mande só name.",
        ));
    }
    let change = action_change(ctx, ChangeAction::CreateTaxpayer);
    let created = taxpayers::create_in(ctx.store, ctx.user, a.name()?, Some(&change)).await?;
    let message = format!(
        "O titular {} foi criado, sem carteira. Para ligar uma carteira a ele: \
         update_portfolio com taxpayer. {UNDO_HINT}",
        created.name
    );
    Ok(written(
        json!({ "taxpayer": taxpayer_json(&created) }),
        true,
        change.id,
        message,
    ))
}

async fn rename_taxpayer(a: TaxpayerArgs, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let raw = a
        .taxpayer
        .as_deref()
        .ok_or_else(|| Refusal::invalid("Diga o titular a renomear (taxpayer)."))?;
    let id = chosen_taxpayer(ctx, raw).await?;
    let change = action_change(ctx, ChangeAction::RenameTaxpayer);
    let renamed = taxpayers::rename_in(ctx.store, ctx.user, id, a.name()?, Some(&change)).await?;
    let changed = recorded(ctx, change.id).await?;
    let message = if changed {
        format!("O titular agora se chama {}. {UNDO_HINT}", renamed.name)
    } else {
        format!("Nada mudou: o titular já se chamava {}.", renamed.name)
    };
    Ok(written(
        json!({ "taxpayer": taxpayer_json(&renamed) }),
        changed,
        change.id,
        message,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tax(value: Value) -> TaxArgs {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn the_month_and_the_fields_fit_the_action() {
        let ok =
            tax(json!({ "action": "mark_darf_paid", "year": 2025, "month": 5, "code": "6015" }));
        assert_eq!(ok.darf().unwrap(), (2025, 5, "6015"));
        let no_code = tax(json!({ "action": "mark_darf_paid", "year": 2025, "month": 5 }));
        assert!(no_code.darf().unwrap_err().message.contains("código"));
        let amount = tax(
            json!({ "action": "mark_darf_paid", "year": 2025, "month": 5,
                                 "code": "6015", "amount": 10 }),
        );
        assert!(amount
            .darf()
            .unwrap_err()
            .message
            .contains("calculado agora"));
        let month = tax(json!({ "action": "set_withholding", "year": 2025, "month": 13 }));
        assert!(month
            .month(false, true)
            .unwrap_err()
            .message
            .contains("1 a 12"));
        let no_month = tax(json!({ "action": "clear_withholding", "year": 2025 }));
        assert!(no_month.month(false, false).is_err());
        let code = tax(
            json!({ "action": "clear_withholding", "year": 2025, "month": 1,
                               "code": "6015" }),
        );
        assert!(code.month(false, false).is_err());
        let carry = tax(
            json!({ "action": "set_withholding", "year": 2025, "month": 1,
                                "common_loss": 1 }),
        );
        assert!(carry.month(false, true).is_err());
        assert!(carry.carry_any());
        assert!(!month.carry_any());
    }

    #[test]
    fn no_document_goes_in() {
        for (value, what) in [
            (json!({ "action": "set_carryforward", "cpf": "1" }), "taxes"),
            (
                json!({ "action": "create", "name": "Ana", "document": "1" }),
                "taxpayer",
            ),
            (json!({ "action": "add", "cpf": "1" }), "income"),
        ] {
            let object = value.as_object().unwrap().clone();
            let refused = match what {
                "taxes" => args::<TaxArgs>(&object).err(),
                "taxpayer" => args::<TaxpayerArgs>(&object).err(),
                _ => args::<IncomeArgs>(&object).err(),
            };
            assert_eq!(refused.unwrap().outcome, "refused_invalid", "{what}");
        }
    }

    #[test]
    fn the_income_patch_tells_null_from_absent() {
        let parse = |value: Value| -> IncomeArgs { serde_json::from_value(value).unwrap() };
        let absent = parse(json!({ "action": "update", "income": "x" }));
        assert_eq!(absent.ex_date().unwrap(), None);
        assert!(!absent.has_fields());
        let cleared = parse(json!({ "action": "update", "income": "x", "ex_date": null }));
        assert_eq!(cleared.ex_date().unwrap(), Some(None));
        assert!(cleared.has_fields());
        let set = parse(json!({ "action": "update", "ex_date": "2026-03-02" }));
        assert!(set.ex_date().unwrap().unwrap().is_some());
        let rule = parse(json!({ "action": "update", "withholding": null }));
        assert_eq!(rule.withholding, Some(None));
        assert!(rule.has_fields());
        let bad = parse(json!({ "action": "update", "ex_date": "02/03/2026" }));
        assert!(bad.ex_date().is_err());
        assert_eq!(month_label(2026, 3), "03/2026");
    }
}
