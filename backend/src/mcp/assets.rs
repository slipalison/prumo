//! As escritas da carteira pelo MCP (docs/mcp.md, "Ferramentas"): adicionar
//! um ativo com o saldo inicial (`add_to_portfolio`) e escolher o teto
//! (`set_ceiling`). A validação é a da tela — `handlers::create_asset_in` e
//! `references::ceiling_choice` —, e nada aqui registra compra, venda ou
//! aporte. Cada ação que muda alguma coisa fica no histórico e se desfaz.

use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};

use super::changes::new_change;
use super::inputs::{self, market_symbol, number, optional_decimal, PortfolioRef};
use super::portfolio::ceiling_json;
use super::tools::{args, page_url, schema, Ctx, Outcome, Refusal, ToolName};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::assistant_changes::{added_value, ceiling_value, ChangeAction};
use crate::domain::market::Kind;
use crate::domain::portfolio::Scope;
use crate::http::dto::CreateAssetRequest;
use crate::http::handlers::{asset_response, create_asset_in, AssetFeeds};
use crate::http::references::{ceiling_choice, CeilingRequest};
use crate::store::answers::market_text;
use crate::store::{Asset, AssetPatch};

/// A frase do que fica fora do assistente.
const OUT_OF_SCOPE: &str = "Renda fixa por valor e título do Tesouro ficam fora do assistente: \
                            adicione pelo app.";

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
            "Adiciona um ativo da B3 ou dos EUA à carteira, com o saldo inicial opcional \
             (quantidade e preço médio, como o formulário do app) e o teto opcional. Não \
             registra compra nem aporte. Já na carteira: recusa. Renda fixa por valor e \
             Tesouro: só pelo app. Confirme com a pessoa antes. Fica no histórico e se desfaz \
             enquanto o ativo não tiver lançamento, aporte ou provento.",
            schema(json!({
                "type": "object",
                "properties": {
                    "symbol": { "type": "string", "description": "O código do ativo." },
                    "market": { "type": "string", "enum": ["b3", "us"],
                                "description": "O mercado. Sem ele, código no formato da B3 é da B3; o resto, dos EUA." },
                    "asset_class": { "type": "string",
                                     "enum": ["br_stocks", "br_reits", "intl_stocks", "us_reits", "crypto", "fixed_income"],
                                     "description": "A classe. Na B3, sem ela vale a do rastreador (ação ou FII); BDR e ETF pedem a classe. Nos EUA: intl_stocks (padrão) ou us_reits." },
                    "portfolio": portfolio_property(),
                    "quantity": { "type": "number", "minimum": 0,
                                  "description": "Opcional: a quantidade que a pessoa já tem (cota inteira)." },
                    "average_price": { "type": "number", "exclusiveMinimum": 0,
                                       "description": "Opcional: o preço médio dessa quantidade." },
                    "ceiling": ceiling_schema(),
                    "bring_study_answers": { "type": "boolean",
                                             "description": "Levar as respostas de estudo do símbolo para o ativo (padrão: sim)." }
                },
                "required": ["symbol"]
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
    symbol: String,
    market: Option<String>,
    asset_class: Option<String>,
    portfolio: Option<String>,
    #[serde(default, deserialize_with = "optional_decimal")]
    quantity: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    average_price: Option<Decimal>,
    ceiling: Option<CeilingArgs>,
    bring_study_answers: Option<bool>,
}

/// A classe pedida, conferida para o mercado: nos EUA, ações ou REITs; renda
/// fixa por valor fica fora.
fn requested_class(raw: Option<&str>, market: Market) -> Result<Option<AssetClass>, Refusal> {
    let Some(text) = raw.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    let class = AssetClass::parse(text)
        .ok_or_else(|| Refusal::invalid(format!("Classe desconhecida: {text}.")))?;
    match (market, class) {
        (_, AssetClass::IntlFixedIncome) | (Market::Us, AssetClass::FixedIncome) => {
            Err(Refusal::new("refused_out_of_scope", OUT_OF_SCOPE))
        }
        (Market::Us, AssetClass::IntlStocks | AssetClass::UsReits) | (Market::B3, _) => {
            Ok(Some(class))
        }
        _ => Err(Refusal::invalid(
            "Nos EUA, asset_class é intl_stocks ou us_reits.",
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

pub(super) async fn add(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: AddArgs = args(arguments)?;
    if a.symbol.trim().to_ascii_uppercase().starts_with("TD-") {
        return Err(Refusal::new("refused_out_of_scope", OUT_OF_SCOPE));
    }
    let (market, symbol) = market_symbol(&a.symbol, a.market.as_deref())?;
    let requested = requested_class(a.asset_class.as_deref(), market)?;
    let ceiling = ceiling_request(a.ceiling.as_ref())?;
    let active = inputs::active_portfolios(ctx).await?;
    let portfolio = inputs::writable(&active, a.portfolio.as_deref())?;
    let held = ctx.store.assets(&Scope::One(portfolio.id)).await?;
    if held.iter().any(|h| same(h, market, &symbol)) {
        return Err(Refusal::new(
            "refused_duplicate",
            format!(
                "{symbol} já está na carteira {}. Quantidade e compras se lançam no app; o teto \
                 muda com set_ceiling.",
                portfolio.name
            ),
        ));
    }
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
    let feeds = AssetFeeds {
        quotes: &ctx.services.quotes,
        income: &ctx.services.income,
        icons: &ctx.services.icons,
        fundamentals: &ctx.services.fundamentals,
    };
    let created = create_asset_in(
        ctx.store,
        &feeds,
        ctx.user,
        portfolio.id,
        &body,
        &ctx.meta(),
    )
    .await?;
    let asset = &created.asset;
    let mut change = new_change(ctx, ChangeAction::AddAsset, market, &symbol);
    change.asset_class = Some(asset.asset_class);
    change.portfolio = Some(portfolio.id);
    change.asset_id = Some(asset.id);
    change.after = Some(added_value(
        asset.quantity,
        a.average_price.filter(|_| !asset.quantity.is_zero()),
        asset.ceiling,
    ));
    let change_id = ctx.store.record_assistant_change(&change).await?;
    let dto = asset_response(ctx.store, ctx.user, portfolio.id, asset.id).await?;
    let mut outcome = Outcome::ok(json!({
        "symbol": symbol,
        "market": market_text(market),
        "asset_class": asset.asset_class.as_str(),
        "portfolio": portfolio.json(),
        "quantity": number(asset.quantity),
        "average_price": inputs::optional_number(dto.average_price),
        "ceiling": dto.ceiling.as_ref().map(ceiling_json),
        "answers_copied": created.answers_copied,
        "changed": true,
        "change_id": change_id,
        "message": format!(
            "{symbol} entrou na carteira {}. Nenhuma compra foi registrada. Para desfazer: \
             undo_last_batch, ou o Desfazer no app.",
            portfolio.name
        ),
        "page_url": page_url(ctx, &symbol),
    }))
    .about(market, &symbol);
    outcome.count = Some(1);
    Ok(outcome)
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
    let changed = choice != asset.ceiling;
    let change_id = if changed {
        let patch = AssetPatch {
            ceiling: Some(choice),
            ..AssetPatch::default()
        };
        ctx.store
            .update_asset(ctx.user, portfolio.id, asset.id, &patch)
            .await?
            .ok_or_else(|| {
                Refusal::new("refused_not_held", format!("{symbol} saiu da carteira."))
            })?;
        let mut change = new_change(ctx, ChangeAction::SetCeiling, market, &symbol);
        change.asset_class = Some(asset.asset_class);
        change.portfolio = Some(portfolio.id);
        change.asset_id = Some(asset.id);
        change.before = Some(ceiling_value(asset.ceiling));
        change.after = Some(ceiling_value(choice));
        Some(ctx.store.record_assistant_change(&change).await?)
    } else {
        None
    };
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
        "before": ceiling_value(asset.ceiling),
        "after": ceiling_value(choice),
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
        assert_eq!(
            requested_class(Some("fixed_income"), Market::Us)
                .unwrap_err()
                .outcome,
            "refused_out_of_scope"
        );
        assert_eq!(
            requested_class(Some("intl_fixed_income"), Market::B3)
                .unwrap_err()
                .outcome,
            "refused_out_of_scope"
        );
        assert!(requested_class(Some("ouro"), Market::B3).is_err());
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
