//! As escritas da carteira pelo MCP (docs/mcp.md, "Ferramentas" e "Renda
//! fixa e Tesouro"): adicionar um ativo com o saldo inicial
//! (`add_to_portfolio`: da B3 ou dos EUA, renda fixa por valor, título do
//! Tesouro Direto ou Treasury americano) e escolher o teto (`set_ceiling`).
//! A validação é a da tela — `handlers::create_asset_in`,
//! `us_treasury::create_in` e `references::ceiling_choice` —, e nada aqui
//! registra aporte; só o Treasury registra a compra, como na tela. Cada ação
//! que muda alguma coisa fica no histórico e se desfaz.

use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};

use super::changes::{action_change, new_change};
use super::inputs::{self, market_symbol, number, optional_decimal, PortfolioRef};
use super::portfolio::{ceiling_json, date_arg};
use super::tools::{args, page_url, schema, Ctx, Outcome, Refusal, ToolName};
use super::wallets::UNDO_HINT;
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::assistant_changes::{ceiling_value, ChangeAction};
use crate::domain::market::Kind;
use crate::domain::portfolio::Scope;
use crate::domain::us_treasury::normalize_cusip;
use crate::error::ApiError;
use crate::http::dto::CreateAssetRequest;
use crate::http::handlers::{asset_response, create_asset_in, AssetFeeds};
use crate::http::references::{ceiling_choice, CeilingRequest};
use crate::http::us_treasury::{create_in as create_us_treasury_in, CreateRequest};
use crate::store::answers::market_text;
use crate::store::assistant_changes::NewChange;
use crate::store::Asset;

fn ceiling_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "method": { "type": "string",
                        "enum": ["none", "manual", "bazin", "graham", "combined", "nav", "fund_yield"],
                        "description": "none tira o teto; manual usa value; os outros acompanham a referência de hoje (bazin, graham e combined em ação da B3; nav, fund_yield e combined em FII)." },
            "value": { "type": "number", "exclusiveMinimum": 0,
                       "description": "Só com manual: o teto em reais por unidade." }
        },
        "required": ["method"]
    })
}

fn portfolio_property() -> Value {
    json!({
        "type": "string",
        "description": "O nome (ou o id) da carteira. Obrigatório quando a pessoa tem mais de uma carteira ativa."
    })
}

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::AddToPortfolio.as_str(),
            "Adiciona um ativo à carteira, como o formulário do app. Da B3 ou dos EUA: \
             symbol, com o saldo inicial opcional (quantity e average_price) e o teto \
             opcional. Renda fixa por valor (CDB, LCI, fundo): sem symbol, com asset_class \
             (fixed_income ou intl_fixed_income), name e amount (o valor de hoje, em reais), \
             e invested opcional (quanto foi aplicado). Tesouro Direto: symbol com a chave do \
             título (TD-IPCA-20350515), quantity em títulos com até duas casas (0,01 é um \
             centésimo; 1 é um título inteiro) e average_price opcional. \
             Treasury americano: symbol com o CUSIP e market us_treasury, face_value em \
             múltiplos de US$ 100, e purchase_date, purchase_price (o preço limpo por US$ 100) \
             e fx_rate opcionais; o Prumo busca o título no Tesouro americano e registra a \
             compra. Os outros não registram compra nem aporte. Já na carteira: recusa. \
             Confirme com a pessoa antes. Fica no histórico e se desfaz enquanto o ativo não \
             tiver lançamento, aporte ou provento da pessoa.",
            schema(json!({
                "type": "object",
                "properties": {
                    "symbol": { "type": "string",
                                "description": "O código do ativo, a chave do título do Tesouro Direto (TD-…) ou o CUSIP do Treasury. Sem ele, renda fixa por valor." },
                    "market": { "type": "string", "enum": ["b3", "us", "treasury", "us_treasury"],
                                "description": "O mercado. Sem ele, TD-… é do Tesouro Direto, CUSIP é Treasury, código no formato da B3 é da B3 e o resto, dos EUA." },
                    "asset_class": { "type": "string",
                                     "enum": ["br_stocks", "br_reits", "intl_stocks", "us_reits", "crypto", "fixed_income", "intl_fixed_income"],
                                     "description": "A classe. Na B3, sem ela vale a do rastreador (ação ou FII); BDR e ETF pedem a classe. Nos EUA: intl_stocks (padrão) ou us_reits. Renda fixa por valor: obrigatória." },
                    "portfolio": portfolio_property(),
                    "quantity": { "type": "number", "minimum": 0,
                                  "description": "Opcional: a quantidade que a pessoa já tem (cota inteira; no Tesouro Direto, títulos com até duas casas: 0,01 é um centésimo, 1 é um título)." },
                    "average_price": { "type": "number", "exclusiveMinimum": 0,
                                       "description": "Opcional: o preço médio dessa quantidade." },
                    "ceiling": ceiling_schema(),
                    "bring_study_answers": { "type": "boolean",
                                             "description": "Levar as respostas de estudo do símbolo para o ativo (padrão: sim; só B3 e EUA)." },
                    "name": { "type": "string", "minLength": 1, "maxLength": 120,
                              "description": "O nome: obrigatório na renda fixa por valor; opcional no Tesouro (sem ele, o do título)." },
                    "amount": { "type": "number", "minimum": 0,
                                "description": "Renda fixa por valor: o valor de hoje, em reais." },
                    "invested": { "type": "number", "exclusiveMinimum": 0,
                                  "description": "Renda fixa por valor, opcional: quanto foi aplicado, em reais." },
                    "face_value": { "type": "number", "minimum": 0,
                                    "description": "Treasury: o valor de face comprado, em dólares, múltiplo de 100." },
                    "purchase_date": { "type": "string",
                                       "description": "Treasury, opcional: a data da compra (AAAA-MM-DD; padrão: hoje)." },
                    "purchase_price": { "type": "number", "exclusiveMinimum": 0,
                                        "description": "Treasury, opcional: o preço limpo pago por US$ 100 de face (ex.: 99.5)." },
                    "fx_rate": { "type": "number", "exclusiveMinimum": 0,
                                 "description": "Treasury, opcional: reais por dólar no dia da compra (padrão: o dólar guardado do dia)." }
                }
            })),
        )
        .with_title("Adicionar à carteira")
        .with_annotations(
            ToolAnnotations::with_title("Adicionar à carteira")
                .read_only(false)
                .destructive(false)
                .idempotent(false)
                .open_world(false),
        ),
        Tool::new(
            ToolName::SetCeiling.as_str(),
            "Escolhe o teto de preço de um ativo da carteira: nenhum, um valor próprio ou um \
             método que acompanha a referência (Bazin, Graham, os dois; FII: VP ou \
             rendimento). Confirme com a pessoa antes. Fica no histórico e se desfaz enquanto \
             a pessoa não mudar o teto de novo.",
            schema(json!({
                "type": "object",
                "properties": {
                    "symbol": { "type": "string", "description": "O código do ativo da carteira." },
                    "market": { "type": "string", "enum": ["b3", "us"] },
                    "portfolio": { "type": "string",
                                   "description": "O nome (ou o id) da carteira. Obrigatório quando o ativo está em mais de uma." },
                    "ceiling": ceiling_schema()
                },
                "required": ["symbol", "ceiling"]
            })),
        )
        .with_title("Escolher teto")
        .with_annotations(
            ToolAnnotations::with_title("Escolher teto")
                .read_only(false)
                .destructive(true)
                .idempotent(true)
                .open_world(false),
        ),
    ]
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CeilingArgs {
    method: String,
    #[serde(default, deserialize_with = "optional_decimal")]
    value: Option<Decimal>,
}

/// A escolha do teto como a tela a pede: `none` é "sem teto".
fn ceiling_request(ceiling: Option<&CeilingArgs>) -> Result<Option<CeilingRequest>, Refusal> {
    match ceiling {
        None => Ok(None),
        Some(c) if c.method.trim() == "none" => match c.value {
            Some(_) => Err(Refusal::invalid("O teto none não leva value.")),
            None => Ok(None),
        },
        Some(c) => Ok(Some(CeilingRequest {
            method: c.method.trim().to_owned(),
            value: c.value,
        })),
    }
}

/// O mesmo símbolo no mesmo mercado.
fn same(asset: &Asset, market: Market, symbol: &str) -> bool {
    asset.market() == market
        && asset
            .symbol
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(symbol))
}

// ----------------------------------------------------------- adicionar --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AddArgs {
    symbol: Option<String>,
    market: Option<String>,
    asset_class: Option<String>,
    portfolio: Option<String>,
    #[serde(default, deserialize_with = "optional_decimal")]
    quantity: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    average_price: Option<Decimal>,
    ceiling: Option<CeilingArgs>,
    bring_study_answers: Option<bool>,
    name: Option<String>,
    #[serde(default, deserialize_with = "optional_decimal")]
    amount: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    invested: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    face_value: Option<Decimal>,
    purchase_date: Option<String>,
    #[serde(default, deserialize_with = "optional_decimal")]
    purchase_price: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    fx_rate: Option<Decimal>,
}

impl AddArgs {
    /// O saldo inicial, o teto e as respostas de estudo: de quem tem cotação.
    fn listed_only(&self) -> [(&'static str, bool); 4] {
        [
            ("quantity", self.quantity.is_some()),
            ("average_price", self.average_price.is_some()),
            ("ceiling", self.ceiling.is_some()),
            ("bring_study_answers", self.bring_study_answers.is_some()),
        ]
    }

    /// O valor de hoje e o aplicado: da renda fixa por valor.
    fn value_only(&self) -> [(&'static str, bool); 2] {
        [
            ("amount", self.amount.is_some()),
            ("invested", self.invested.is_some()),
        ]
    }

    /// A compra pelo valor de face: do Treasury americano.
    fn us_treasury_only(&self) -> [(&'static str, bool); 4] {
        [
            ("face_value", self.face_value.is_some()),
            ("purchase_date", self.purchase_date.is_some()),
            ("purchase_price", self.purchase_price.is_some()),
            ("fx_rate", self.fx_rate.is_some()),
        ]
    }
}

/// Recusa os argumentos que não valem para o tipo de ativo (`what`).
fn refuse_extra(present: &[(&'static str, bool)], what: &str) -> Result<(), Refusal> {
    let extra: Vec<&str> = present
        .iter()
        .filter(|(_, given)| *given)
        .map(|(name, _)| *name)
        .collect();
    if extra.is_empty() {
        return Ok(());
    }
    Err(Refusal::invalid(format!(
        "{} não vale para {what}.",
        extra.join(", ")
    )))
}

/// O que o pedido adiciona, pelo símbolo e pelo mercado.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Wanted {
    /// Da B3 ou dos EUA, com cotação.
    Listed(Market, String),
    /// Um título do Tesouro Direto, pela chave (`TD-IPCA-20350515`).
    Treasury(String),
    /// Um Treasury americano, pelo CUSIP como veio.
    UsTreasury(String),
    /// Renda fixa por valor, sem código.
    ByValue,
}

/// Um CUSIP do Tesouro americano: nove caracteres com o dígito verificador,
/// começando por dígito (nenhum código da B3 ou dos EUA começa assim).
fn looks_like_cusip(symbol: &str) -> bool {
    symbol.starts_with(|c: char| c.is_ascii_digit()) && normalize_cusip(symbol).is_some()
}

/// O que adicionar: o mercado pedido ou, sem ele, o formato do símbolo.
fn wanted(symbol: Option<&str>, market: Option<&str>) -> Result<Wanted, Refusal> {
    let symbol = symbol.map(str::trim).filter(|s| !s.is_empty());
    let market = market.map(str::trim).filter(|m| !m.is_empty());
    match (symbol, market) {
        (None, None) => Ok(Wanted::ByValue),
        (None, Some(_)) => Err(Refusal::invalid(
            "Mande o código em symbol; sem symbol (e sem market), o ativo é renda fixa por \
             valor.",
        )),
        (Some(s), Some("treasury")) => Ok(Wanted::Treasury(s.to_ascii_uppercase())),
        (Some(s), Some("us_treasury")) => Ok(Wanted::UsTreasury(s.to_owned())),
        (Some(s), None) if s.to_ascii_uppercase().starts_with("TD-") => {
            Ok(Wanted::Treasury(s.to_ascii_uppercase()))
        }
        (Some(s), None) if looks_like_cusip(s) => Ok(Wanted::UsTreasury(s.to_owned())),
        (Some(s), market) => {
            let (market, symbol) = market_symbol(s, market)?;
            Ok(Wanted::Listed(market, symbol))
        }
    }
}

/// A classe pedida, conferida para o mercado: nos EUA, ações ou REITs (o
/// Treasury vai com `market: us_treasury`); na B3, qualquer uma (ETF de renda
/// fixa inclusive).
fn requested_class(raw: Option<&str>, market: Market) -> Result<Option<AssetClass>, Refusal> {
    let Some(class) = parsed_class(raw)? else {
        return Ok(None);
    };
    match (market, class) {
        (Market::Us, AssetClass::IntlStocks | AssetClass::UsReits) | (Market::B3, _) => {
            Ok(Some(class))
        }
        _ => Err(Refusal::invalid(
            "Nos EUA, asset_class é intl_stocks ou us_reits. Treasury: market us_treasury, com \
             o CUSIP.",
        )),
    }
}

/// A classe pelo código, se veio.
fn parsed_class(raw: Option<&str>) -> Result<Option<AssetClass>, Refusal> {
    let Some(text) = raw.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    AssetClass::parse(text)
        .map(Some)
        .ok_or_else(|| Refusal::invalid(format!("Classe desconhecida: {text}.")))
}

/// A classe de um título, que só cabe numa: a pedida tem de ser ela.
fn only_class(raw: Option<&str>, class: AssetClass, what: &str) -> Result<(), Refusal> {
    match parsed_class(raw)? {
        None => Ok(()),
        Some(asked) if asked == class => Ok(()),
        Some(_) => Err(Refusal::invalid(format!(
            "{what} é da classe {}.",
            class.as_str()
        ))),
    }
}

/// A classe da renda fixa por valor: obrigatória, de renda fixa.
fn value_class(raw: Option<&str>) -> Result<AssetClass, Refusal> {
    match parsed_class(raw)? {
        Some(class @ (AssetClass::FixedIncome | AssetClass::IntlFixedIncome)) => Ok(class),
        _ => Err(Refusal::invalid(
            "Sem symbol, o ativo é renda fixa por valor: asset_class é fixed_income ou \
             intl_fixed_income.",
        )),
    }
}

/// A classe do ativo novo: a pedida; sem ela, a do rastreador (B3) ou a da
/// lista de estudo (EUA).
async fn class_of(
    ctx: &Ctx<'_>,
    market: Market,
    symbol: &str,
    requested: Option<AssetClass>,
) -> Result<AssetClass, Refusal> {
    if let Some(class) = requested {
        return Ok(class);
    }
    if market == Market::Us {
        let entry = ctx
            .store
            .study_list(ctx.user)
            .await?
            .into_iter()
            .find(|e| e.symbol == symbol);
        return Ok(entry.map_or(AssetClass::IntlStocks, |e| e.asset_class));
    }
    let row = ctx
        .store
        .market_screen_rows(&[symbol.to_owned()])
        .await?
        .remove(symbol);
    match row.map(|r| r.kind) {
        Some(Kind::Fund) => Ok(AssetClass::BrReits),
        Some(Kind::Stock | Kind::Unit) => Ok(AssetClass::BrStocks),
        None => Err(Refusal::invalid(format!(
            "{symbol} não está no rastreador da B3: diga a classe (asset_class), como \
             intl_stocks para BDR ou crypto para ETF de cripto."
        ))),
    }
}

/// As buscas do cadastro (cotação, proventos, logo, fundamentos).
fn feeds<'a>(ctx: &'a Ctx<'_>) -> AssetFeeds<'a> {
    AssetFeeds {
        quotes: &ctx.services.quotes,
        income: &ctx.services.income,
        icons: &ctx.services.icons,
        fundamentals: &ctx.services.fundamentals,
    }
}

/// A carteira da escrita e, com o símbolo dado, a recusa de quem já o tem.
async fn target_portfolio(
    ctx: &Ctx<'_>,
    raw: Option<&str>,
    held: Option<(Market, &str)>,
) -> Result<PortfolioRef, Refusal> {
    let active = inputs::active_portfolios(ctx).await?;
    let portfolio = inputs::writable(&active, raw)?;
    let Some((market, symbol)) = held else {
        return Ok(portfolio);
    };
    let assets = ctx.store.assets(&Scope::One(portfolio.id)).await?;
    if assets.iter().any(|h| same(h, market, symbol)) {
        return Err(Refusal::new(
            "refused_duplicate",
            format!(
                "{symbol} já está na carteira {}. Compras, vendas e ajustes de quantidade se \
                 lançam com add_transaction; o teto muda com set_ceiling.",
                portfolio.name
            ),
        ));
    }
    Ok(portfolio)
}

/// O que a resposta diz do ativo adicionado: a classe, a carteira, a
/// quantidade, o preço médio, o custo, o teto de hoje e a mudança.
async fn added_json(
    ctx: &Ctx<'_>,
    portfolio: &PortfolioRef,
    asset: &Asset,
    change: &NewChange<'_>,
) -> Result<Value, Refusal> {
    let dto = asset_response(ctx.store, ctx.user, portfolio.id, asset.id).await?;
    Ok(json!({
        "asset_id": asset.id,
        "name": asset.display_name,
        "asset_class": asset.asset_class.as_str(),
        "portfolio": portfolio.json(),
        "quantity": number(asset.quantity),
        "average_price": inputs::optional_number(dto.average_price),
        "cost_basis": inputs::optional_number(dto.cost_basis),
        "currency": dto.currency,
        "ceiling": dto.ceiling.as_ref().map(ceiling_json),
        "changed": true,
        "change_id": change.id,
    }))
}

/// A resposta de uma adição: o JSON com `symbol`, `market` e a frase.
fn added_outcome(
    mut value: Value,
    market: Market,
    symbol: Option<&str>,
    message: String,
) -> Outcome {
    value["market"] = json!(market_text(market));
    value["symbol"] = json!(symbol);
    value["message"] = json!(message);
    let mut outcome = Outcome::ok(value);
    if let Some(symbol) = symbol {
        outcome = outcome.about(market, symbol);
    } else {
        outcome.market = Some(market_text(market).to_owned());
    }
    outcome.count = Some(1);
    outcome
}

pub(super) async fn add(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: AddArgs = args(arguments)?;
    match wanted(a.symbol.as_deref(), a.market.as_deref())? {
        Wanted::Listed(market, symbol) => add_listed(a, ctx, market, symbol).await,
        Wanted::Treasury(symbol) => add_treasury(a, ctx, symbol).await,
        Wanted::UsTreasury(raw) => add_us_treasury(a, ctx, &raw).await,
        Wanted::ByValue => add_by_value(a, ctx).await,
    }
}

/// Da B3 ou dos EUA: o saldo inicial, o teto e as respostas de estudo.
async fn add_listed(
    a: AddArgs,
    ctx: &Ctx<'_>,
    market: Market,
    symbol: String,
) -> Result<Outcome, Refusal> {
    refuse_extra(&a.value_only(), "ativo com cotação")?;
    refuse_extra(&a.us_treasury_only(), "ativo com cotação")?;
    refuse_extra(&[("name", a.name.is_some())], "ativo com cotação")?;
    let requested = requested_class(a.asset_class.as_deref(), market)?;
    let ceiling = ceiling_request(a.ceiling.as_ref())?;
    let portfolio =
        target_portfolio(ctx, a.portfolio.as_deref(), Some((market, symbol.as_str()))).await?;
    let class = class_of(ctx, market, &symbol, requested).await?;
    let body = CreateAssetRequest {
        asset_class: class,
        symbol: Some(symbol.clone()),
        display_name: None,
        quantity: a.quantity,
        amount: None,
        manual_price: None,
        score_override: None,
        listed_on_b3: Some(market == Market::B3),
        treasury: Some(false),
        ceiling,
        average_price: a.average_price,
        invested: None,
        bring_study_answers: Some(a.bring_study_answers.unwrap_or(true)),
    };
    let change = new_change(ctx, ChangeAction::AddAsset, market, &symbol);
    let created = create_asset_in(
        ctx.store,
        &feeds(ctx),
        ctx.user,
        portfolio.id,
        &body,
        &ctx.meta(),
        Some(&change),
    )
    .await?;
    let mut value = added_json(ctx, &portfolio, &created.asset, &change).await?;
    value["answers_copied"] = json!(created.answers_copied);
    value["page_url"] = page_url(ctx, &symbol);
    let message = format!(
        "{symbol} entrou na carteira {}. Nenhuma compra foi registrada. {UNDO_HINT}",
        portfolio.name
    );
    Ok(added_outcome(value, market, Some(&symbol), message))
}

/// Um título do Tesouro Direto: a quantidade em títulos, com até duas casas
/// (o centésimo), e o preço médio, como no formulário do app.
async fn add_treasury(a: AddArgs, ctx: &Ctx<'_>, symbol: String) -> Result<Outcome, Refusal> {
    let what = "título do Tesouro Direto";
    refuse_extra(&a.value_only(), what)?;
    refuse_extra(&a.us_treasury_only(), what)?;
    refuse_extra(
        &[("bring_study_answers", a.bring_study_answers.is_some())],
        what,
    )?;
    only_class(
        a.asset_class.as_deref(),
        AssetClass::FixedIncome,
        "Título do Tesouro",
    )?;
    let ceiling = ceiling_request(a.ceiling.as_ref())?;
    let portfolio = target_portfolio(
        ctx,
        a.portfolio.as_deref(),
        Some((Market::Treasury, symbol.as_str())),
    )
    .await?;
    let body = CreateAssetRequest {
        asset_class: AssetClass::FixedIncome,
        symbol: Some(symbol.clone()),
        display_name: a.name,
        quantity: a.quantity,
        amount: None,
        manual_price: None,
        score_override: None,
        listed_on_b3: Some(false),
        treasury: Some(true),
        ceiling,
        average_price: a.average_price,
        invested: None,
        bring_study_answers: None,
    };
    let change = new_change(ctx, ChangeAction::AddAsset, Market::Treasury, &symbol);
    let created = create_asset_in(
        ctx.store,
        &feeds(ctx),
        ctx.user,
        portfolio.id,
        &body,
        &ctx.meta(),
        Some(&change),
    )
    .await?;
    let value = added_json(ctx, &portfolio, &created.asset, &change).await?;
    let message = format!(
        "{symbol} entrou na carteira {}. Nenhuma compra foi registrada. {UNDO_HINT}",
        portfolio.name
    );
    Ok(added_outcome(
        value,
        Market::Treasury,
        Some(&symbol),
        message,
    ))
}

/// A recusa do cadastro do Treasury, com a fonte fora do ar dita como é.
fn us_treasury_refusal(error: ApiError) -> Refusal {
    if error.code == "source_unavailable" {
        return Refusal::new(
            "failed",
            "O Tesouro americano não respondeu agora. Tente de novo em instantes.",
        );
    }
    Refusal::from(error)
}

/// Um Treasury americano: o título pelo CUSIP, a compra pelo valor de face, o
/// preço limpo e o câmbio, como no app. A busca do preço e dos cupons vem
/// depois de gravado (decisão 14).
async fn add_us_treasury(a: AddArgs, ctx: &Ctx<'_>, raw: &str) -> Result<Outcome, Refusal> {
    let what = "Treasury";
    refuse_extra(&a.listed_only(), what)?;
    refuse_extra(&a.value_only(), what)?;
    only_class(a.asset_class.as_deref(), AssetClass::IntlFixedIncome, what)?;
    let cusip = normalize_cusip(raw);
    let held = cusip.as_deref().map(|c| (Market::UsTreasury, c));
    let portfolio = target_portfolio(ctx, a.portfolio.as_deref(), held).await?;
    let request = CreateRequest {
        cusip: raw.to_owned(),
        face_value: a.face_value,
        purchase_date: date_arg("purchase_date", a.purchase_date.as_deref())?,
        purchase_price: a.purchase_price,
        fx_rate: a.fx_rate,
        score_override: None,
        display_name: a.name,
    };
    let symbol = cusip.unwrap_or_else(|| raw.trim().to_ascii_uppercase());
    let change = new_change(ctx, ChangeAction::AddAsset, Market::UsTreasury, &symbol);
    let asset = create_us_treasury_in(
        ctx.store,
        &ctx.services.us_treasury,
        ctx.user,
        portfolio.id,
        &request,
        ctx.now,
        Some(&change),
    )
    .await
    .map_err(us_treasury_refusal)?;
    let value = added_json(ctx, &portfolio, &asset, &change).await?;
    let bought = if asset.quantity.is_zero() {
        "Nenhuma compra foi registrada."
    } else {
        "A compra foi registrada no livro."
    };
    let message = format!(
        "{} entrou na carteira {}. {bought} {UNDO_HINT}",
        asset.display_name, portfolio.name
    );
    Ok(added_outcome(
        value,
        Market::UsTreasury,
        Some(&symbol),
        message,
    ))
}

/// Renda fixa por valor: o nome, o valor de hoje e o aplicado, sem cotação.
async fn add_by_value(a: AddArgs, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let what = "renda fixa por valor";
    refuse_extra(&a.listed_only(), what)?;
    refuse_extra(&a.us_treasury_only(), what)?;
    let class = value_class(a.asset_class.as_deref())?;
    let portfolio = target_portfolio(ctx, a.portfolio.as_deref(), None).await?;
    let body = CreateAssetRequest {
        asset_class: class,
        symbol: None,
        display_name: a.name,
        quantity: None,
        amount: a.amount,
        manual_price: None,
        score_override: None,
        listed_on_b3: Some(false),
        treasury: Some(false),
        ceiling: None,
        average_price: None,
        invested: a.invested,
        bring_study_answers: None,
    };
    let change = NewChange {
        market: Some(Market::Manual),
        ..action_change(ctx, ChangeAction::AddAsset)
    };
    let created = create_asset_in(
        ctx.store,
        &feeds(ctx),
        ctx.user,
        portfolio.id,
        &body,
        &ctx.meta(),
        Some(&change),
    )
    .await?;
    let value = added_json(ctx, &portfolio, &created.asset, &change).await?;
    let message = format!(
        "{} entrou na carteira {}. Nenhum aporte foi registrado. {UNDO_HINT}",
        created.asset.display_name, portfolio.name
    );
    Ok(added_outcome(value, Market::Manual, None, message))
}

// ---------------------------------------------------------------- teto --

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SetCeilingArgs {
    symbol: String,
    market: Option<String>,
    portfolio: Option<String>,
    ceiling: CeilingArgs,
}

/// O ativo da carteira com o símbolo: o da carteira pedida; sem pedido, o
/// único. Em mais de uma carteira sem pedido, recusa com a lista.
fn held_asset(
    held: Vec<(PortfolioRef, Asset)>,
    chosen: Option<&PortfolioRef>,
    symbol: &str,
) -> Result<(PortfolioRef, Asset), Refusal> {
    let mut found: Vec<(PortfolioRef, Asset)> = held
        .into_iter()
        .filter(|(p, _)| chosen.is_none_or(|c| c.id == p.id))
        .collect();
    match found.len() {
        0 => Err(Refusal::new(
            "refused_not_held",
            match chosen {
                Some(p) => format!("{symbol} não está na carteira {}.", p.name),
                None => format!(
                    "{symbol} não está na carteira. O teto é de ativo da carteira \
                     (add_to_portfolio adiciona, com a confirmação da pessoa)."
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
            if portfolios.len() == 1 {
                return Err(Refusal::new(
                    "refused_ambiguous",
                    format!(
                        "{symbol} aparece em mais de uma classe na carteira {}: escolha o teto \
                         pelo app.",
                        portfolios[0].name
                    ),
                ));
            }
            Err(inputs::ambiguous(&portfolios))
        }
    }
}

pub(super) async fn set_ceiling(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: SetCeilingArgs = args(arguments)?;
    let (market, symbol) = market_symbol(&a.symbol, a.market.as_deref())?;
    let request = ceiling_request(Some(&a.ceiling))?;
    let active = inputs::active_portfolios(ctx).await?;
    let chosen = inputs::pick_portfolio(&active, a.portfolio.as_deref())?;
    let scope = ctx.store.person_scope(ctx.user).await?;
    let held: Vec<(PortfolioRef, Asset)> = ctx
        .store
        .portfolio_assets(&scope)
        .await?
        .into_iter()
        .filter(|(_, asset)| same(asset, market, &symbol))
        .filter_map(|(id, asset)| {
            let portfolio = active.iter().find(|p| p.id == id)?.clone();
            Some((portfolio, asset))
        })
        .collect();
    let (portfolio, asset) = held_asset(held, chosen.as_ref(), &symbol)?;
    let choice = ceiling_choice(request.as_ref(), asset.asset_class, asset.market())?;
    let change = new_change(ctx, ChangeAction::SetCeiling, market, &symbol);
    // O antes é lido com o ativo travado, na transação que troca e registra.
    let (before, after) = ctx
        .store
        .set_asset_ceiling(ctx.user, portfolio.id, asset.id, choice, &change)
        .await?
        .ok_or_else(|| Refusal::new("refused_not_held", format!("{symbol} saiu da carteira.")))?;
    let changed = before != after.ceiling;
    let change_id = changed.then_some(change.id);
    let dto = asset_response(ctx.store, ctx.user, portfolio.id, asset.id).await?;
    let message = if changed {
        format!(
            "O teto de {symbol} na carteira {} mudou. Para desfazer: undo_last_batch, ou o \
             Desfazer no app.",
            portfolio.name
        )
    } else {
        format!("Nada mudou: o teto de {symbol} já era esse.")
    };
    let mut outcome = Outcome::ok(json!({
        "symbol": symbol,
        "market": market_text(market),
        "portfolio": portfolio.json(),
        "before": ceiling_value(before),
        "after": ceiling_value(after.ceiling),
        "today": dto.ceiling.as_ref().map(ceiling_json),
        "changed": changed,
        "change_id": change_id,
        "message": message,
        "page_url": page_url(ctx, &symbol),
    }))
    .about(market, &symbol);
    outcome.count = Some(u32::from(changed));
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use uuid::Uuid;

    fn args_of(method: &str, value: Option<Decimal>) -> CeilingArgs {
        CeilingArgs {
            method: method.to_owned(),
            value,
        }
    }

    #[test]
    fn none_is_no_ceiling_and_takes_no_value() {
        assert_eq!(ceiling_request(None).unwrap(), None);
        assert_eq!(ceiling_request(Some(&args_of("none", None))).unwrap(), None);
        assert!(ceiling_request(Some(&args_of("none", Some(dec!(1))))).is_err());
        assert_eq!(
            ceiling_request(Some(&args_of(" manual ", Some(dec!(30))))).unwrap(),
            Some(CeilingRequest {
                method: "manual".to_owned(),
                value: Some(dec!(30)),
            })
        );
    }

    #[test]
    fn the_class_fits_the_market() {
        assert_eq!(requested_class(None, Market::B3).unwrap(), None);
        assert_eq!(
            requested_class(Some("crypto"), Market::B3).unwrap(),
            Some(AssetClass::Crypto)
        );
        assert_eq!(
            requested_class(Some("us_reits"), Market::Us).unwrap(),
            Some(AssetClass::UsReits)
        );
        assert!(requested_class(Some("br_stocks"), Market::Us).is_err());
        assert!(requested_class(Some("fixed_income"), Market::Us)
            .unwrap_err()
            .message
            .contains("us_treasury"));
        assert_eq!(
            requested_class(Some("fixed_income"), Market::B3).unwrap(),
            Some(AssetClass::FixedIncome),
            "ETF de renda fixa na B3"
        );
        assert!(requested_class(Some("ouro"), Market::B3).is_err());
        assert_eq!(
            value_class(Some("intl_fixed_income")).unwrap(),
            AssetClass::IntlFixedIncome
        );
        assert!(value_class(None).is_err());
        assert!(value_class(Some("br_stocks")).is_err());
        assert!(only_class(None, AssetClass::FixedIncome, "Título").is_ok());
        assert!(only_class(Some("fixed_income"), AssetClass::FixedIncome, "Título").is_ok());
        assert!(
            only_class(Some("br_stocks"), AssetClass::FixedIncome, "Título")
                .unwrap_err()
                .message
                .contains("fixed_income")
        );
    }

    #[test]
    fn the_symbol_says_what_is_added() {
        assert_eq!(wanted(None, None).unwrap(), Wanted::ByValue);
        assert_eq!(wanted(Some("  "), None).unwrap(), Wanted::ByValue);
        assert!(wanted(None, Some("b3")).is_err());
        assert_eq!(
            wanted(Some("td-ipca-20350515"), None).unwrap(),
            Wanted::Treasury("TD-IPCA-20350515".to_owned())
        );
        assert_eq!(
            wanted(Some("FORT3"), Some("treasury")).unwrap(),
            Wanted::Treasury("FORT3".to_owned())
        );
        assert_eq!(
            wanted(Some("91282CZZ7"), None).unwrap(),
            Wanted::UsTreasury("91282CZZ7".to_owned())
        );
        assert_eq!(
            wanted(Some("FORT3"), Some("us_treasury")).unwrap(),
            Wanted::UsTreasury("FORT3".to_owned())
        );
        assert_eq!(
            wanted(Some("FORT3"), None).unwrap(),
            Wanted::Listed(Market::B3, "FORT3".to_owned())
        );
        assert_eq!(
            wanted(Some("VOO"), None).unwrap(),
            Wanted::Listed(Market::Us, "VOO".to_owned())
        );
    }

    #[test]
    fn the_extra_arguments_are_named() {
        assert!(refuse_extra(&[("amount", false)], "x").is_ok());
        let refusal = refuse_extra(&[("amount", true), ("invested", true)], "ativo").unwrap_err();
        assert_eq!(refusal.outcome, "refused_invalid");
        assert!(refusal
            .message
            .contains("amount, invested não vale para ativo"));
    }

    fn portfolio(n: u128, name: &str) -> PortfolioRef {
        PortfolioRef {
            id: crate::domain::portfolio::PortfolioId(Uuid::from_u128(n)),
            name: name.to_owned(),
        }
    }

    fn asset(n: u128) -> Asset {
        Asset {
            id: Uuid::from_u128(n),
            asset_class: AssetClass::BrStocks,
            symbol: Some("FORT3".to_owned()),
            display_name: "Fortaleza".to_owned(),
            quantity: dec!(10),
            manual_price: None,
            score_override: None,
            listed_on_b3: true,
            treasury: false,
            ceiling: crate::domain::ceiling::CeilingChoice::None,
            tax_instrument: crate::domain::tax_book::TaxInstrument::default_for(
                AssetClass::BrStocks,
                true,
                Some("FORT3"),
                "Fortaleza",
            ),
            tax_instrument_custom: false,
            checklist_choice: None,
        }
    }

    #[test]
    fn several_portfolios_need_a_choice() {
        let (a, b) = (portfolio(1, "A"), portfolio(2, "B"));
        assert_eq!(
            held_asset(Vec::new(), None, "FORT3").unwrap_err().outcome,
            "refused_not_held"
        );
        let both = || vec![(a.clone(), asset(10)), (b.clone(), asset(20))];
        let ambiguous = held_asset(both(), None, "FORT3").unwrap_err();
        assert_eq!(ambiguous.outcome, "refused_ambiguous");
        assert!(ambiguous.message.contains("A, B"));
        let (picked, held) = held_asset(both(), Some(&b), "FORT3").unwrap();
        assert_eq!((picked, held.id), (b.clone(), Uuid::from_u128(20)));
        let outside = held_asset(both(), Some(&portfolio(3, "C")), "FORT3").unwrap_err();
        assert_eq!(outside.outcome, "refused_not_held");
    }
}
