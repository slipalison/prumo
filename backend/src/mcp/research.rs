//! A composição da carteira, os resultados trimestrais e a comparação de
//! ativos pelo MCP (docs/mcp.md, "Composição, resultados e comparação"), e as
//! referências de preço e o cadastro da empresa que `get_asset_profile`
//! acrescenta. Cada leitura chama a mesma função da rota da tela:
//! `http::allocation_history::load` (a distância da meta mês a mês),
//! `http::results::results_of` (Análise › Resultados trimestrais),
//! `http::fundamentals_history::{history_of, holding_of}` e
//! `http::fund_properties::properties_of` (a Página do ativo),
//! `http::compare::{indicators_of, returns_of}` (Mercado › Comparar ativos),
//! `http::market_references::{b3_references_of, us_references_of}` e
//! `http::profile::{b3_profile_of, us_profile_of}`.
//!
//! O retrato de hoje da Composição (os setores de cada classe, a concentração
//! e quem está no lucro ou no prejuízo) a tela conta no navegador sobre o
//! `GET /portfolio` (`lib/sectors.ts`, `features/portfolio/allocationStory.ts`);
//! aqui as mesmas regras correm sobre o mesmo `service::portfolio`, em funções
//! puras testadas abaixo.
//!
//! Texto de fora (nome de empresa, setor, descrição, endereço de imóvel) vai
//! curto e numa linha: é dado, não pedido. Nenhum documento sai daqui (os CNPJ
//! dos cadastros ficam de fora). O Prumo informa, não recomenda.

use std::cmp::Ordering;

use rmcp::model::{JsonObject, Tool};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::inputs::{self, market_symbol, number, optional_number, PortfolioRef};
use super::tools::{args, read_only, rfc3339, schema, Ctx, Outcome, Refusal, ToolName};
use crate::answers::resolve_b3;
use crate::compare::Sources;
use crate::domain::allocation_history::{AllocationPoint, ClassShare};
use crate::domain::answers::short_text;
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::ceiling::Ceiling;
use crate::domain::income::today_in_brazil;
use crate::domain::portfolio::Scope;
use crate::error::ApiResult;
use crate::http::allocation_history;
use crate::http::compare::{self, CompareResponse, ReturnsQuery, ReturnsResponse, TableQuery};
use crate::http::dto::AssetDto;
use crate::http::fund_properties;
use crate::http::fundamentals_history;
use crate::http::market_references::{self, ReferenceSources};
use crate::http::profile;
use crate::http::results::{self, AssetResultsDto, CompanyResultsDto, FundResultsDto, QuarterDto};
use crate::service::{self, AssetView};
use crate::store::answers::market_text;

/// O tamanho do texto de fora (nome, setor, endereço) numa resposta.
const NAME_MAX: usize = 120;
/// O tamanho da descrição da empresa (ou do mandato do fundo) numa resposta.
pub(super) const DESCRIPTION_MAX: usize = 500;
/// Quantos ativos a composição lista sem pedido, e no máximo.
const ASSETS_DEFAULT: usize = 30;
const ASSETS_MAX: usize = 100;
/// Quantos fins de mês a distância da meta traz no máximo (os mais novos).
const MONTHS_MAX: usize = 120;
/// Quantos nomes a concentração destaca e quantas variações cada lista mostra,
/// como a tela.
const NAMED: usize = 5;
/// Variação abaixo disto (em %) é "sem variação" (`allocationStory.ts`).
const FLAT: Decimal = Decimal::from_parts(5, 0, 0, false, 3);
/// Quantos ativos os resultados listam sem pedido, e no máximo.
const RESULTS_DEFAULT: usize = 30;
const RESULTS_MAX: usize = 60;
/// Quantos anos o histórico dos fundamentos traz sem pedido, e no máximo.
const YEARS_DEFAULT: usize = 5;
const YEARS_MAX: usize = 20;
/// Quantos imóveis e trimestres de vacância o FII traz no máximo.
const PROPERTIES_MAX: usize = 30;
const VACANCY_MAX: usize = 12;
/// Quantos pontos de cada curva a comparação traz sem pedido, e no máximo.
const POINTS_DEFAULT: usize = 12;
const POINTS_MAX: usize = 60;
/// Quantos ativos a comparação aceita (`domain::compare::MAX_ASSETS`).
const COMPARE_MAX: usize = crate::domain::compare::MAX_ASSETS;

const COMPOSITION_NOTE: &str = "O retrato de hoje e o histórico de fim de mês, como a página \
    Carteira › Composição; informa, não recomenda alocação. Valores em reais; percentuais em % \
    (0–100); distâncias (gap_percent, summed_distance) em pontos percentuais. effective_assets = \
    1 ÷ a soma dos pesos ao quadrado (quantos ativos de mesmo peso dariam a mesma concentração). \
    O limite por ativo é uma regra da pessoa para o aporte (quem passa dele só deixa de receber; \
    o Prumo nunca vende). Mês sem foto não aparece; a classe de cada ativo no histórico é a de \
    hoje.";

const RESULTS_NOTE: &str = "Os números como a CVM (ou a SEC, nos EUA) publicou, lidos pelo \
    Prumo; informa, não recomenda. Margens, variações, pesos, rendimento e vacância em fração \
    (0.12 = 12%); valores na moeda de currency. Cada medida vem como { value, gap }: gap é o \
    motivo de faltar o número. Resultado passado não garante o futuro.";

const COMPARE_NOTE: &str = "Os ativos lado a lado como a página Mercado › Comparar ativos; \
    informa, não recomenda. Em indicators, unit diz a escala: percent já em % (12.3 = 12,3%), \
    multiple em vezes, money na moeda do ativo, money_compact em reais; mark é só o extremo da \
    linha entre ativos do mesmo tipo (max ou min, pela direction), não um juízo. Em returns, \
    return_percent e points em % desde o começo do período (0% no começo de cada curva). \
    Rentabilidade passada não garante a futura.";

fn portfolio_property() -> Value {
    json!({
        "type": "string",
        "description": "Opcional: o nome (ou o id) de uma carteira. Sem ele, todas as carteiras ativas juntas, como \"Todas\" no app."
    })
}

/// As ferramentas daqui, na ordem do catálogo.
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::GetComposition.as_str(),
            "Do que a carteira é feita, como a página Carteira › Composição: as classes (valor, \
             % da carteira, meta, distância), os setores de cada classe (o tipo do fundo nos \
             FIIs), os ativos pelo peso, a concentração (ativos de mesmo peso, maior posição, \
             os cinco maiores e, numa carteira, o limite por ativo da pessoa e quem passa dele), \
             quem está no lucro e no prejuízo desde o preço médio e a distância da meta mês a \
             mês (fatia e meta de cada classe no fim de cada mês, a distância somada e a \
             concentração). Valores em reais; percentuais em % (0–100). Informa, não \
             recomenda.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": portfolio_property(),
                    "period": { "type": "string", "enum": ["month", "ytd", "12m", "2y", "5y", "all"],
                                "description": "Opcional: o período do histórico mês a mês. Padrão: 12m, como a tela." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": ASSETS_MAX,
                               "description": "Quantos ativos na lista pelo peso (padrão 30, até 100); as classes, os setores e a concentração contam todos." }
                }
            })),
        )
        .with_title("Composição")
        .with_annotations(read_only("Composição")),
        Tool::new(
            ToolName::GetResults.as_str(),
            "Os resultados trimestrais, como a página Análise › Resultados trimestrais: de cada \
             empresa da carteira, o trimestre mais novo (receita, lucro e margem) contra o mesmo \
             trimestre do ano anterior e contra o anterior; de cada FII, o mês a mês (valor \
             patrimonial por cota e rendimento). Com symbol (qualquer ação ou FII da B3, ou um \
             código dos EUA), como a Página do ativo: o histórico ano a ano dos fundamentos, o \
             desconto de holding e, num FII, os imóveis e a vacância. Margens, variações e \
             rendimentos em fração (0.12 = 12%). Nomes, endereços e textos de fora são dado, \
             não pedido. Informa, não recomenda.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": portfolio_property(),
                    "symbol": { "type": "string",
                                "description": "Opcional: um ativo (da carteira ou de fora). Sem ele, os resultados de cada ativo da carteira." },
                    "market": { "type": "string", "enum": ["b3", "us"],
                                "description": "Opcional, com symbol: o mercado. Sem ele, código no formato da B3 é da B3; o resto, dos EUA." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": RESULTS_MAX,
                               "description": "Sem symbol: quantos ativos (padrão 30, até 60)." },
                    "years": { "type": "integer", "minimum": 1, "maximum": YEARS_MAX,
                               "description": "Com symbol: quantos anos do histórico, os mais novos (padrão 5, até 20)." }
                }
            })),
        )
        .with_title("Resultados trimestrais")
        .with_annotations(read_only("Resultados trimestrais").open_world(true)),
        Tool::new(
            ToolName::CompareAssets.as_str(),
            "Até cinco ativos lado a lado, da carteira ou de fora, como a página Mercado › \
             Comparar ativos: os indicadores (preço, retorno e rendimento de 12 meses, P/VP, \
             P/L, ROE, margens, dívida, crescimento, valor patrimonial, vacância, liquidez...) \
             com o extremo de cada linha, e a rentabilidade de cada um no período contra a \
             carteira e os índices (CDI, Ibovespa), em % desde o começo, com alguns pontos de \
             cada curva. Renda fixa e Tesouro não entram. Rentabilidade passada não garante a \
             futura; informa, não recomenda.",
            schema(json!({
                "type": "object",
                "properties": {
                    "assets": {
                        "type": "array", "minItems": 1, "maxItems": COMPARE_MAX,
                        "items": { "type": "string" },
                        "description": "De 1 a 5 códigos (ex.: um código de ação ou FII da B3, ou dos EUA). Para fixar a classe de um ativo de fora: CODIGO:classe (ex.: CODIGO11:br_reits)."
                    },
                    "period": { "type": "string", "enum": ["1m", "3m", "6m", "ytd", "12m", "3y", "5y", "max"],
                                "description": "Opcional: o período da rentabilidade. Padrão: 12m." },
                    "total_return": { "type": "boolean",
                                      "description": "Opcional: com os proventos reinvestidos (padrão false, só o preço, como a tela abre)." },
                    "align_start": { "type": "boolean",
                                     "description": "Opcional: todas as curvas partem da data em que todas existem (padrão false)." },
                    "include_portfolio": { "type": "boolean",
                                           "description": "Opcional: a curva da carteira junto (padrão true)." },
                    "portfolio": portfolio_property(),
                    "benchmarks": { "type": "array", "items": { "type": "string", "enum": ["cdi", "ibov"] },
                                    "description": "Opcional: os índices (padrão cdi e ibov; lista vazia, nenhum)." },
                    "points": { "type": "integer", "minimum": 2, "maximum": POINTS_MAX,
                                "description": "Opcional: quantos pontos de cada curva, espaçados do começo ao fim (padrão 12, até 60)." }
                },
                "required": ["assets"]
            })),
        )
        .with_title("Comparar ativos")
        .with_annotations(read_only("Comparar ativos").open_world(true)),
    ]
}

// ------------------------------------------------------------ comum --

/// O limite pedido, entre 1 e `max`; sem pedido, `default`.
fn limit_of(raw: Option<usize>, default: usize, max: usize, name: &str) -> Result<usize, Refusal> {
    match raw {
        None => Ok(default),
        Some(n) if (1..=max).contains(&n) => Ok(n),
        Some(_) => Err(Refusal::invalid(format!("{name} vai de 1 a {max}."))),
    }
}

/// A parte de `part` em `total`, em % com duas casas; `None` sem total.
fn share(part: Decimal, total: Decimal) -> Option<Decimal> {
    (total > Decimal::ZERO)
        .then(|| part.checked_div(total))
        .flatten()
        .map(|f| (f * Decimal::ONE_HUNDRED).round_dp(2))
}

fn round2(value: Decimal) -> Value {
    number(value.round_dp(2))
}

fn short(text: &str) -> Option<String> {
    short_text(text, NAME_MAX)
}

/// Um DTO da rota como JSON (o mesmo da API).
fn to_json<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// Tira as chaves de um objeto JSON (documentos, ids internos).
fn without(mut value: Value, keys: &[&str]) -> Value {
    if let Value::Object(map) = &mut value {
        for key in keys {
            map.remove(*key);
        }
    }
    value
}

/// Encurta o texto de fora na chave dada de um objeto JSON.
fn shorten(value: &mut Value, key: &str, max: usize) {
    if let Some(slot) = value.get_mut(key) {
        if let Some(text) = slot.as_str() {
            *slot = short_text(text, max).map_or(Value::Null, Value::String);
        }
    }
}

/// O `404` da rota vira `None` (o dado ainda não existe para o símbolo); o
/// resto segue como recusa.
fn found<T>(result: ApiResult<T>) -> Result<Option<T>, Refusal> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.status.as_u16() == 404 => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn sources<'a>(ctx: &'a Ctx<'_>) -> Sources<'a> {
    Sources {
        store: ctx.store,
        history: ctx.services.history.as_ref(),
        income: ctx.services.income.as_ref(),
        quotes: ctx.services.quotes.as_ref(),
    }
}

fn scope_json(chosen: Option<&PortfolioRef>) -> Value {
    chosen.map_or_else(|| json!("all"), PortfolioRef::json)
}

// --------------------------------------------------------- composição --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompositionArgs {
    portfolio: Option<String>,
    period: Option<String>,
    limit: Option<usize>,
}

/// Uma posição como a Composição a lê (o `AssetDto` do `GET /portfolio`).
#[derive(Debug, Clone)]
struct Piece {
    symbol: Option<String>,
    name: Option<String>,
    market: &'static str,
    asset_class: AssetClass,
    sector: Option<String>,
    segment: Option<String>,
    quantity: Decimal,
    value: Decimal,
    no_price: bool,
    return_percent: Option<Decimal>,
    unrealized_gain: Option<Decimal>,
}

impl Piece {
    fn of(view: &AssetView) -> Self {
        let dto = AssetDto::new(view, Ceiling::default());
        Self {
            symbol: dto.symbol.clone(),
            name: short(&dto.display_name),
            market: market_text(view.asset.market()),
            asset_class: dto.asset_class,
            sector: dto.sector.as_deref().and_then(short),
            segment: dto.segment.as_deref().and_then(short),
            quantity: dto.quantity,
            value: dto.current_value,
            no_price: dto.price_source == "missing",
            return_percent: dto.return_percent,
            unrealized_gain: dto.unrealized_gain,
        }
    }

    /// Como a tela nomeia: o código; sem código, o nome.
    fn label(&self) -> String {
        self.symbol
            .clone()
            .or_else(|| self.name.clone())
            .unwrap_or_default()
    }
}

/// Do maior valor para o menor.
fn by_value(a: &&Piece, b: &&Piece) -> Ordering {
    b.value.cmp(&a.value)
}

/// As posições com valor, do maior para o menor, e a soma delas.
fn held(pieces: &[Piece]) -> (Vec<&Piece>, Decimal) {
    let mut held: Vec<&Piece> = pieces.iter().filter(|p| p.value > Decimal::ZERO).collect();
    held.sort_by(by_value);
    let total = held.iter().map(|p| p.value).sum();
    (held, total)
}

/// Um setor de uma classe: o nome (`None` = sem setor), o valor e quem está
/// nele.
struct Sector {
    name: Option<String>,
    value: Decimal,
    members: Vec<String>,
}

/// Os setores de uma classe (`lib/sectors.ts`): só quem tem valor, do maior
/// para o menor, "sem setor" (o que a fonte não classificou) por último.
fn sectors_of(pieces: &[&Piece]) -> Vec<Sector> {
    let mut out: Vec<Sector> = Vec::new();
    for piece in pieces.iter().filter(|p| p.value > Decimal::ZERO) {
        match out.iter_mut().find(|s| s.name == piece.sector) {
            Some(sector) => {
                sector.value += piece.value;
                sector.members.push(piece.label());
            }
            None => out.push(Sector {
                name: piece.sector.clone(),
                value: piece.value,
                members: vec![piece.label()],
            }),
        }
    }
    out.sort_by(|a, b| {
        a.name
            .is_none()
            .cmp(&b.name.is_none())
            .then(b.value.cmp(&a.value))
            .then(a.name.cmp(&b.name))
    });
    out
}

fn sectors_json(pieces: &[&Piece]) -> Vec<Value> {
    let sectors = sectors_of(pieces);
    let total: Decimal = sectors.iter().map(|s| s.value).sum();
    sectors
        .into_iter()
        .map(|s| {
            json!({
                "sector": s.name,
                "current_value": number(s.value),
                "percent_of_class": optional_number(share(s.value, total)),
                "asset_count": s.members.len(),
                "assets": s.members,
            })
        })
        .collect()
}

fn classes_json(view: &service::PortfolioView, pieces: &[Piece]) -> Vec<Value> {
    view.classes
        .iter()
        .filter(|c| c.asset_count > 0 || !c.target_percent.is_zero())
        .map(|c| {
            let own: Vec<&Piece> = pieces
                .iter()
                .filter(|p| p.asset_class == c.asset_class)
                .collect();
            json!({
                "asset_class": c.asset_class.as_str(),
                "current_value": number(c.current_value),
                "current_percent": number(c.current_percent),
                "target_percent": number(c.target_percent),
                "gap_percent": number(c.current_percent - c.target_percent),
                "asset_count": c.asset_count,
                "sectors": sectors_json(&own),
            })
        })
        .collect()
}

fn assets_json(held: &[&Piece], total: Decimal, limit: usize) -> Vec<Value> {
    held.iter()
        .take(limit)
        .map(|p| {
            json!({
                "symbol": p.symbol,
                "name": p.name,
                "market": p.market,
                "asset_class": p.asset_class.as_str(),
                "sector": p.sector,
                "segment": p.segment,
                "current_value": number(p.value),
                "percent": optional_number(share(p.value, total)),
            })
        })
        .collect()
}

/// A concentração de uma carteira: o número efetivo de ativos, a maior posição
/// (em %) e quantas há.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Concentration {
    effective: Decimal,
    largest: Decimal,
    count: usize,
}

/// A concentração dos pesos dados, em qualquer escala (`concentrationOf`):
/// peso zero ou negativo não é posição; sem posição, `None`.
fn concentration_of(weights: impl Iterator<Item = Decimal>) -> Option<Concentration> {
    let held: Vec<Decimal> = weights.filter(|w| *w > Decimal::ZERO).collect();
    let total: Decimal = held.iter().sum();
    let largest = held.iter().copied().max()?;
    let squares: Decimal = held
        .iter()
        .filter_map(|w| w.checked_div(total))
        .map(|f| f * f)
        .sum();
    Some(Concentration {
        effective: Decimal::ONE.checked_div(squares)?,
        largest: largest.checked_div(total)? * Decimal::ONE_HUNDRED,
        count: held.len(),
    })
}

/// A concentração de hoje, com o limite por ativo da pessoa (só numa
/// carteira: em "Todas" cada carteira tem o seu).
fn concentration_json(held: &[&Piece], total: Decimal, limit_bp: Option<u32>) -> Value {
    let limit = limit_bp.map(|bp| Decimal::from(bp) / Decimal::ONE_HUNDRED);
    let above: Option<Vec<Value>> = limit.map(|limit| {
        held.iter()
            .filter_map(|p| Some((p, share(p.value, total)?)))
            .filter(|(_, percent)| *percent > limit)
            .map(|(p, percent)| json!({ "symbol": p.label(), "percent": number(percent) }))
            .collect()
    });
    let Some(now) = concentration_of(held.iter().map(|p| p.value)) else {
        return json!({
            "count": 0, "effective_assets": null, "largest_percent": null, "largest": null,
            "top5_percent": null, "max_asset_percent": limit.map(number), "above_limit": above,
        });
    };
    let top: Decimal = held.iter().take(NAMED).map(|p| p.value).sum();
    json!({
        "count": now.count,
        "effective_assets": round2(now.effective),
        "largest_percent": round2(now.largest),
        "largest": held.first().map(|p| p.label()),
        "top5_percent": optional_number(share(top, total)),
        "max_asset_percent": limit.map(number),
        "above_limit": above,
    })
}

/// As contagens das posições no lucro e no prejuízo (`readPositions`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
struct Counts {
    profit: usize,
    loss: usize,
    flat: usize,
    no_cost: usize,
    no_price: usize,
}

/// Uma posição medida desde o preço médio: a variação em % e em reais.
struct Measured<'a> {
    piece: &'a Piece,
    percent: Decimal,
    gain: Decimal,
}

/// As posições (quantidade acima de zero) pelo que se sabe delas: sem cotação
/// e sem preço médio contam à parte, nunca como lucro ou prejuízo.
fn read_positions(pieces: &[Piece]) -> (Counts, Vec<Measured<'_>>) {
    let mut counts = Counts::default();
    let mut measured = Vec::new();
    for piece in pieces.iter().filter(|p| p.quantity > Decimal::ZERO) {
        if piece.no_price {
            counts.no_price += 1;
            continue;
        }
        let (Some(percent), Some(gain)) = (piece.return_percent, piece.unrealized_gain) else {
            counts.no_cost += 1;
            continue;
        };
        if percent.abs() < FLAT {
            counts.flat += 1;
        } else if percent > Decimal::ZERO {
            counts.profit += 1;
        } else {
            counts.loss += 1;
        }
        measured.push(Measured {
            piece,
            percent,
            gain,
        });
    }
    (counts, measured)
}

fn mover_json(m: &Measured<'_>) -> Value {
    json!({
        "symbol": m.piece.label(),
        "name": m.piece.name,
        "asset_class": m.piece.asset_class.as_str(),
        "return_percent": number(m.percent),
        "unrealized_gain": number(m.gain),
    })
}

fn positions_json(pieces: &[Piece]) -> Value {
    let (counts, measured) = read_positions(pieces);
    let mut gains: Vec<&Measured<'_>> = measured.iter().filter(|m| m.percent >= FLAT).collect();
    gains.sort_by_key(|m| std::cmp::Reverse(m.percent));
    let mut losses: Vec<&Measured<'_>> = measured.iter().filter(|m| m.percent <= -FLAT).collect();
    losses.sort_by_key(|m| m.percent);
    json!({
        "counts": counts,
        "measured": measured.len(),
        "largest_gains": gains.into_iter().take(NAMED).map(mover_json).collect::<Vec<_>>(),
        "largest_losses": losses.into_iter().take(NAMED).map(mover_json).collect::<Vec<_>>(),
    })
}

/// A distância somada até as metas: Σ |fatia − meta| ÷ 2, em p.p.
fn summed_distance(point: &AllocationPoint) -> Decimal {
    point
        .classes
        .iter()
        .map(|c| (c.percent - c.target_percent).abs())
        .sum::<Decimal>()
        / Decimal::TWO
}

fn class_month_json(c: &ClassShare, has_targets: bool) -> Value {
    let target = has_targets.then_some(c.target_percent);
    let gap = target
        .filter(|t| *t > Decimal::ZERO)
        .map(|t| (c.percent - t).round_dp(2));
    json!({
        "asset_class": c.asset_class.as_str(),
        "percent": number(c.percent),
        "target_percent": optional_number(target),
        "gap_percent": optional_number(gap),
    })
}

fn month_json(point: &AllocationPoint, has_targets: bool) -> Value {
    let concentration = concentration_of(point.assets.iter().map(|a| a.percent));
    json!({
        "date": point.date.to_string(),
        "classes": point
            .classes
            .iter()
            .map(|c| class_month_json(c, has_targets))
            .collect::<Vec<_>>(),
        "summed_distance": has_targets.then(|| round2(summed_distance(point))),
        "effective_assets": concentration.map(|c| round2(c.effective)),
        "largest_percent": concentration.map(|c| round2(c.largest)),
    })
}

fn history_json(history: &allocation_history::AllocationHistory, period: &str) -> Value {
    let skip = history.points.len().saturating_sub(MONTHS_MAX);
    let months: Vec<Value> = history.points[skip..]
        .iter()
        .map(|p| month_json(p, history.has_targets))
        .collect();
    json!({
        "period": period,
        "has_targets": history.has_targets,
        "targets_recorded_from": history.targets_recorded_from.map(|d| d.to_string()),
        "months": months,
        "truncated": skip > 0,
    })
}

pub(super) async fn get_composition(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: CompositionArgs = args(arguments)?;
    let limit = limit_of(a.limit, ASSETS_DEFAULT, ASSETS_MAX, "limit")?;
    let period = allocation_history::parse_period(a.period.as_deref())?;
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let view = service::portfolio(ctx.store, ctx.user, &scope).await?;
    let limit_bp = match scope.single() {
        Some(portfolio) => ctx.store.allocation_limits(portfolio).await?.max_asset_bp,
        None => None,
    };
    let today = today_in_brazil(ctx.now);
    let history = allocation_history::load(ctx.store, &scope, period, today).await?;
    let pieces: Vec<Piece> = view.assets.iter().map(Piece::of).collect();
    let (held, total) = held(&pieces);
    let out = json!({
        "scope": scope_json(chosen.as_ref()),
        "portfolios": active.iter().map(PortfolioRef::json).collect::<Vec<_>>(),
        "currency": "BRL",
        "total_value": number(view.total_value),
        "has_targets": scope.single().is_some(),
        "classes": classes_json(&view, &pieces),
        "assets": assets_json(&held, total, limit),
        "assets_total": held.len(),
        "truncated": held.len() > limit,
        "concentration": concentration_json(&held, total, limit_bp),
        "positions": positions_json(&pieces),
        "goal_history": history_json(&history, period.as_str()),
        "note": COMPOSITION_NOTE,
    });
    Ok(Outcome::ok(out))
}

// --------------------------------------------------------- resultados --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResultsArgs {
    portfolio: Option<String>,
    symbol: Option<String>,
    market: Option<String>,
    limit: Option<usize>,
    years: Option<usize>,
}

fn quarter_json(q: &QuarterDto) -> Value {
    json!({
        "fiscal_quarter": q.fiscal_quarter,
        "period_start": q.period_start.to_string(),
        "period_end": q.period_end.to_string(),
        "method": q.method,
        "top_line": to_json(&q.top_line),
        "net_income": to_json(&q.net_income),
        "net_margin": to_json(&q.net_margin),
        "received_on": q.received_on.map(|d| d.to_string()),
    })
}

/// O balanço de uma empresa: o trimestre mais novo e as duas comparações; com
/// `all_quarters`, a série inteira (até oito, do mais velho ao mais novo).
fn company_results_json(c: &CompanyResultsDto, all_quarters: bool) -> Value {
    let mut out = json!({
        "name": short(&c.name),
        "template": c.template,
        "holding": c.holding,
        "top_line": c.top_line,
        "currency": c.currency,
        "synced_at": c.synced_at.map_or(Value::Null, rfc3339),
        "latest_quarter": c.quarters.last().map(quarter_json),
        "year_ago": to_json(&c.year_ago),
        "previous_quarter": to_json(&c.previous_quarter),
    });
    if all_quarters {
        out["quarters"] = c.quarters.iter().map(quarter_json).collect();
    }
    out
}

fn fund_results_json(f: &FundResultsDto) -> Value {
    json!({
        "name": short(&f.name),
        "synced_at": f.synced_at.map_or(Value::Null, rfc3339),
        "months": to_json(&f.months),
    })
}

fn asset_results_json(r: &AssetResultsDto, all_quarters: bool) -> Value {
    json!({
        "symbol": r.symbol,
        "weight": optional_number(r.weight),
        "kind": r.kind,
        "reason": r.reason,
        "company": r.company.as_ref().map(|c| company_results_json(c, all_quarters)),
        "fund": r.fund.as_ref().map(fund_results_json),
    })
}

/// A lista da página: um item por ativo da carteira (ações e FIIs da B3,
/// ações e REITs dos EUA), na ordem da carteira.
async fn results_list(
    ctx: &Ctx<'_>,
    scope: &Scope,
    limit: usize,
) -> Result<(Vec<Value>, usize), Refusal> {
    let dto = results::results_of(ctx.store, ctx.user, scope, today_in_brazil(ctx.now)).await?;
    let assets = dto
        .assets
        .iter()
        .take(limit)
        .map(|r| asset_results_json(r, false))
        .collect();
    Ok((assets, dto.assets.len()))
}

/// Os anos mais novos de uma lista JSON (`years` do histórico), sem a
/// referência do documento de cada um.
fn last_years(list: &mut Value, keep: usize) -> (usize, bool) {
    let Some(years) = list.as_array_mut() else {
        return (0, false);
    };
    let total = years.len();
    let skip = total.saturating_sub(keep);
    years.drain(..skip);
    for year in years.iter_mut() {
        if let Some(figures) = year.get_mut("figures") {
            *figures = without(figures.take(), &["source"]);
        }
    }
    (total, skip > 0)
}

/// O histórico ano a ano como a rota (`GET /fundamentals/history`), sem os
/// documentos (CNPJ) e com os `years` mais novos.
fn history_value(dto: &fundamentals_history::HistoryDto, keep: usize) -> Value {
    let mut out = without(to_json(dto), &["symbol"]);
    for key in ["company", "fund"] {
        let Some(block) = out.get_mut(key).filter(|b| b.is_object()) else {
            continue;
        };
        *block = without(block.take(), &["cnpj"]);
        shorten(block, "name", NAME_MAX);
        if let Some(years) = block.get_mut("years") {
            let (total, truncated) = last_years(years, keep);
            block["years_total"] = json!(total);
            block["truncated"] = json!(truncated);
        }
    }
    out
}

/// O desconto de holding como a rota (`GET /fundamentals/holding`), sem os
/// CNPJ das participações.
fn holding_value(dto: &fundamentals_history::HoldingDto) -> Value {
    let mut out = without(to_json(dto), &["symbol"]);
    let Some(block) = out.get_mut("holding").filter(|b| b.is_object()) else {
        return out;
    };
    shorten(block, "name", NAME_MAX);
    for list in ["counted", "outside"] {
        if let Some(Value::Array(stakes)) = block.get_mut(list) {
            for stake in stakes.iter_mut() {
                *stake = without(stake.take(), &["investee_cnpj"]);
                shorten(stake, "name", NAME_MAX);
            }
        }
    }
    out
}

/// Os imóveis do FII como a rota (`GET /funds/{symbol}/properties`), com os
/// nomes e endereços curtos e as listas cortadas.
fn properties_value(dto: &fund_properties::FundPropertiesDto) -> Value {
    let mut out = without(to_json(dto), &["symbol"]);
    if let Some(Value::Array(list)) = out.get_mut("properties") {
        let total = list.len();
        list.truncate(PROPERTIES_MAX);
        for property in list.iter_mut() {
            shorten(property, "name", NAME_MAX);
            shorten(property, "address", NAME_MAX);
        }
        out["properties_total"] = json!(total);
        out["truncated"] = json!(total > PROPERTIES_MAX);
    }
    if let Some(Value::Array(history)) = out.get_mut("vacancy_history") {
        let skip = history.len().saturating_sub(VACANCY_MAX);
        history.drain(..skip);
    }
    out
}

/// A classe do histórico de um papel da B3: FII pelo universo (ou pela
/// carteira); o resto, ação (a cobertura diz se há balanço).
async fn b3_class(ctx: &Ctx<'_>, symbol: &str) -> Result<AssetClass, Refusal> {
    match resolve_b3(ctx.store, ctx.user, symbol).await? {
        Some(t) if t.class == AssetClass::BrReits => Ok(AssetClass::BrReits),
        Some(_) => Ok(AssetClass::BrStocks),
        None => Err(Refusal::new(
            "refused_not_found",
            format!("{symbol} não está no universo de ações e FIIs da B3 que o Prumo acompanha."),
        )),
    }
}

/// Um ativo: o resultado da carteira (se estiver nela), o histórico, o
/// desconto de holding e, num FII, os imóveis.
async fn results_of_symbol(
    ctx: &Ctx<'_>,
    a: &ResultsArgs,
    raw: &str,
    scope: &Scope,
) -> Result<Outcome, Refusal> {
    let years = limit_of(a.years, YEARS_DEFAULT, YEARS_MAX, "years")?;
    let (market, symbol) = market_symbol(raw, a.market.as_deref())?;
    let class = match market {
        Market::B3 => b3_class(ctx, &symbol).await?,
        _ => AssetClass::IntlStocks,
    };
    let sources = sources(ctx);
    let history = fundamentals_history::history_of(&sources, &symbol, class, ctx.now).await?;
    let is_holding = history.company.as_ref().is_some_and(|c| c.holding);
    let holding = if market == Market::B3 && is_holding {
        let dto = fundamentals_history::holding_of(&sources, &symbol).await?;
        holding_value(&dto)
    } else {
        Value::Null
    };
    let properties = if class == AssetClass::BrReits {
        found(fund_properties::properties_of(ctx.store, &symbol).await)?
            .map_or(Value::Null, |p| properties_value(&p))
    } else {
        Value::Null
    };
    let held = results::results_of(ctx.store, ctx.user, scope, today_in_brazil(ctx.now))
        .await?
        .assets
        .iter()
        .find(|r| r.symbol == symbol)
        .map(|r| asset_results_json(r, true));
    let out = json!({
        "symbol": symbol,
        "market": market_text(market),
        "asset_class": class.as_str(),
        "in_portfolio": held.is_some(),
        "quarterly": held,
        "history": history_value(&history, years),
        "history_kind": history.kind,
        "holding_discount": holding,
        "properties": properties,
        "note": RESULTS_NOTE,
    });
    Ok(Outcome::ok(out).about(market, &symbol))
}

pub(super) async fn get_results(arguments: &JsonObject, ctx: &Ctx<'_>) -> Result<Outcome, Refusal> {
    let a: ResultsArgs = args(arguments)?;
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    if let Some(raw) = a.symbol.as_deref().filter(|s| !s.trim().is_empty()) {
        return results_of_symbol(ctx, &a, raw, &scope).await;
    }
    let limit = limit_of(a.limit, RESULTS_DEFAULT, RESULTS_MAX, "limit")?;
    let (assets, total) = results_list(ctx, &scope, limit).await?;
    let mut outcome = Outcome::ok(json!({
        "scope": scope_json(chosen.as_ref()),
        "portfolios": active.iter().map(PortfolioRef::json).collect::<Vec<_>>(),
        "assets": assets,
        "total": total,
        "truncated": total > limit,
        "note": RESULTS_NOTE,
    }));
    outcome.count = u32::try_from(total).ok();
    Ok(outcome)
}

// --------------------------------------------------------- comparação --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompareArgs {
    assets: Vec<String>,
    period: Option<String>,
    total_return: Option<bool>,
    align_start: Option<bool>,
    include_portfolio: Option<bool>,
    portfolio: Option<String>,
    benchmarks: Option<Vec<String>>,
    points: Option<usize>,
}

/// A lista da tela (`PETR4,KNRI11:br_reits`): de 1 a 5 códigos, sem vírgula
/// dentro de um.
fn asset_list(assets: &[String]) -> Result<String, Refusal> {
    if assets.is_empty() || assets.len() > COMPARE_MAX {
        return Err(Refusal::invalid(format!(
            "Escolha de 1 a {COMPARE_MAX} ativos para comparar."
        )));
    }
    if let Some(bad) = assets
        .iter()
        .find(|a| a.contains(',') || a.trim().is_empty())
    {
        return Err(Refusal::invalid(format!(
            "Ativo inválido: \"{bad}\". Mande um código por item."
        )));
    }
    Ok(assets
        .iter()
        .map(|a| a.trim())
        .collect::<Vec<_>>()
        .join(","))
}

/// As posições de `len` datas que a curva mostra: todas, ou `max` espaçadas do
/// começo ao fim (as duas pontas sempre).
fn sample(len: usize, max: usize) -> Vec<usize> {
    if len <= max || max < 2 {
        return (0..len).collect();
    }
    let last = len - 1;
    let steps = max - 1;
    let mut out: Vec<usize> = (0..max).map(|i| i * last / steps).collect();
    out.dedup();
    out
}

fn table_json(table: &CompareResponse) -> (Vec<Value>, Vec<Value>) {
    let symbols: Vec<&str> = table.assets.iter().map(|a| a.symbol.as_str()).collect();
    let assets = table
        .assets
        .iter()
        .map(|a| {
            json!({
                "key": a.key,
                "symbol": a.symbol,
                "name": short(&a.name),
                "asset_class": a.asset_class.as_str(),
                "family": a.family,
                "in_portfolio": a.in_portfolio,
                "currency": a.currency,
                "price": a.price,
            })
        })
        .collect();
    let rows = table
        .rows
        .iter()
        .map(|row| {
            let cells: Vec<Value> = row
                .cells
                .iter()
                .zip(&symbols)
                .map(|(cell, symbol)| {
                    json!({
                        "symbol": symbol,
                        "value": cell.value,
                        "text": cell.text.as_deref().and_then(short),
                        "reason": cell.reason,
                        "mark": cell.mark,
                    })
                })
                .collect();
            json!({
                "id": row.id, "group": row.group, "unit": row.unit,
                "direction": row.direction, "cells": cells,
            })
        })
        .collect();
    (assets, rows)
}

fn returns_json(returns: &ReturnsResponse, points: usize) -> Value {
    let picked = sample(returns.dates.len(), points);
    let series: Vec<Value> = returns
        .series
        .iter()
        .map(|curve| {
            let shown: Vec<Value> = picked
                .iter()
                .filter_map(|i| Some((returns.dates.get(*i)?, curve.values.get(*i)?)))
                .map(|(date, value)| json!({ "date": date, "value": value }))
                .collect();
            json!({
                "key": curve.key,
                "kind": curve.kind,
                "name": short(&curve.name),
                "return_percent": curve.return_percent,
                "starts_on": curve.starts_on,
                "reason": curve.reason,
                "includes_income": curve.includes_income,
                "converted_to_brl": curve.converted_to_brl,
                "points": shown,
            })
        })
        .collect();
    json!({
        "period": returns.period,
        "total_return": returns.total_return,
        "align_start": returns.align_start,
        "from": returns.from,
        "to": returns.to,
        "dates_total": returns.dates.len(),
        "series": series,
    })
}

pub(super) async fn compare_assets(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: CompareArgs = args(arguments)?;
    let list = asset_list(&a.assets)?;
    let points = match a.points {
        None => POINTS_DEFAULT,
        Some(n) if (2..=POINTS_MAX).contains(&n) => n,
        Some(_) => return Err(Refusal::invalid(format!("points vai de 2 a {POINTS_MAX}."))),
    };
    let query = ReturnsQuery {
        assets: Some(list.clone()),
        period: a.period.clone(),
        total_return: a.total_return,
        align_start: a.align_start,
        portfolio: a.include_portfolio,
        benchmarks: a.benchmarks.as_ref().map(|b| b.join(",")),
    };
    query.curve_request()?;
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let sources = sources(ctx);
    let table = TableQuery { assets: Some(list) };
    let table = compare::indicators_of(&sources, ctx.user, &table, ctx.now).await?;
    let returns = compare::returns_of(&sources, ctx.user, &scope, &query, ctx.now).await?;
    let (assets, indicators) = table_json(&table);
    let mut outcome = Outcome::ok(json!({
        "as_of": table.as_of,
        "scope": scope_json(chosen.as_ref()),
        "assets": assets,
        "indicators": indicators,
        "rates": to_json(&table.rates),
        "returns": returns_json(&returns, points),
        "note": COMPARE_NOTE,
    }));
    outcome.count = u32::try_from(table.assets.len()).ok();
    Ok(outcome)
}

// ------------------------------------------- perfil do ativo: o acréscimo --

fn reference_sources<'a>(ctx: &'a Ctx<'_>) -> ReferenceSources<'a> {
    ReferenceSources {
        store: ctx.store,
        quotes: ctx.services.quotes.as_ref(),
        income: &ctx.services.income,
    }
}

/// As referências de preço da Página do ativo (Bazin e Graham nas ações, VP e
/// rendimento nos FIIs, e "Pelas duas"), sem nada da carteira (o teto e o id
/// ficam na tela). `null` quando a rota não acha o papel.
pub(super) async fn price_references(
    ctx: &Ctx<'_>,
    market: Market,
    symbol: &str,
) -> Result<Value, Refusal> {
    let sources = reference_sources(ctx);
    let scope = ctx.store.person_scope(ctx.user).await?;
    let private = ["symbol", "in_portfolio", "asset_id", "ceiling"];
    let value = if market == Market::B3 {
        found(market_references::b3_references_of(&sources, ctx.user, &scope, symbol).await)?
            .map(|dto| without(to_json(&dto), &private))
    } else {
        found(market_references::us_references_of(&sources, ctx.user, &scope, symbol).await)?
            .map(|dto| without(to_json(&dto), &private))
    };
    Ok(value.unwrap_or(Value::Null))
}

/// As fontes do cadastro: o nome, o estado e quando leu.
fn sources_value(list: &[profile::SourceDto]) -> Value {
    to_json(&list)
}

fn b3_company_value(company: &profile::CompanyDto) -> Value {
    let text = |v: &Option<String>| v.as_deref().and_then(short);
    json!({
        "legal_name": text(&company.legal_name),
        "trading_name": text(&company.trading_name),
        "activity": company.activity.as_deref().and_then(|a| short_text(a, DESCRIPTION_MAX)),
        "classification": company.classification.as_ref().map(|c| json!({
            "sector": text(&c.sector), "subsector": text(&c.subsector), "segment": text(&c.segment),
        })),
        "listing_segment": to_json(&company.listing_segment),
        "trading_since": company.trading_since,
        "constituted_on": company.constituted_on,
        "share_control": to_json(&company.share_control),
        "situation": company.situation,
        "website": text(&company.website),
        "other_tickers": company.other_codes.iter().map(|c| c.ticker.as_str()).collect::<Vec<_>>(),
    })
}

fn b3_fund_value(fund: &profile::FundDto) -> Value {
    let text = |v: &Option<String>| v.as_deref().and_then(short);
    json!({
        "name": text(&fund.name),
        "trading_name": text(&fund.trading_name),
        "type_by_balance": fund.type_by_balance,
        "declared_segment": text(&fund.declared_segment),
        "mandate": fund.mandate.as_deref().and_then(|m| short_text(m, DESCRIPTION_MAX)),
        "management": fund.management.as_ref().map(|m| m.code),
        "administrator": fund.administrator.as_ref().and_then(|a| a.name.as_deref()).and_then(short),
        "shares": to_json(&fund.shares),
        "audience": fund.audience.as_ref().map(|a| a.code),
        "operating_since": fund.operating_since,
        "duration": to_json(&fund.duration),
        "website": text(&fund.website),
    })
}

fn us_company_value(company: &profile::UsCompanyDto) -> Value {
    let text = |v: &Option<String>| v.as_deref().and_then(short);
    let description = company.description.as_ref().map(|d| {
        json!({
            "text": short_text(&d.text, DESCRIPTION_MAX),
            "truncated": d.text.chars().count() > DESCRIPTION_MAX,
            "source": d.source,
            "language": d.language,
            "as_of": d.as_of.map_or(Value::Null, rfc3339),
        })
    });
    json!({
        "legal_name": text(&company.legal_name),
        "industry": text(&company.sic_description),
        "exchanges": company.exchanges.iter().filter_map(|e| short(e)).collect::<Vec<_>>(),
        "state_of_incorporation": text(&company.state_of_incorporation),
        "business_location": company.business_location.as_ref().map(|l| json!({
            "city": text(&l.city), "state": text(&l.state),
        })),
        "fiscal_year_end": company.fiscal_year_end,
        "filer_category": text(&company.filer_category),
        "website": company.website.as_ref().and_then(|w| short(&w.url)),
        "employees": company.employees.as_ref().map(|e| e.count),
        "latest_annual": to_json(&company.latest_annual),
        "description": description,
    })
}

/// O cadastro da Página do ativo ("A empresa", "O fundo"): a descrição e os
/// dados da companhia ou do fundo, sem documento (CNPJ, CIK). `null` quando a
/// rota não acha o papel.
pub(super) async fn company_profile(
    ctx: &Ctx<'_>,
    market: Market,
    symbol: &str,
) -> Result<Value, Refusal> {
    if market == Market::B3 {
        let Some(dto) = found(profile::b3_profile_of(ctx.store, symbol, ctx.now).await)? else {
            return Ok(Value::Null);
        };
        return Ok(json!({
            "status": dto.status,
            "kind": dto.kind,
            "company": dto.company.as_ref().map(b3_company_value),
            "fund": dto.fund.as_ref().map(b3_fund_value),
            "sources": sources_value(&dto.sources),
        }));
    }
    let Some(dto) = found(profile::us_profile_of(ctx.store, symbol, ctx.now).await)? else {
        return Ok(Value::Null);
    };
    Ok(json!({
        "status": dto.status,
        "kind": "company",
        "company": dto.company.as_ref().map(us_company_value),
        "fund": null,
        "sources": sources_value(&dto.sources),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::allocation_history::AssetShare;
    use crate::error::ApiError;
    use rust_decimal_macros::dec;
    use time::macros::date;
    use uuid::Uuid;

    fn piece(symbol: &str, class: AssetClass, sector: Option<&str>, value: Decimal) -> Piece {
        Piece {
            symbol: Some(symbol.to_owned()),
            name: Some(format!("Empresa {symbol}")),
            market: "b3",
            asset_class: class,
            sector: sector.map(str::to_owned),
            segment: None,
            quantity: Decimal::ONE,
            value,
            no_price: false,
            return_percent: None,
            unrealized_gain: None,
        }
    }

    fn priced(symbol: &str, percent: Option<Decimal>, gain: Option<Decimal>) -> Piece {
        Piece {
            return_percent: percent,
            unrealized_gain: gain,
            ..piece(symbol, AssetClass::BrStocks, None, dec!(10))
        }
    }

    #[test]
    fn limits_default_and_refuse_out_of_range() {
        assert_eq!(limit_of(None, 30, 100, "limit").unwrap(), 30);
        assert_eq!(limit_of(Some(100), 30, 100, "limit").unwrap(), 100);
        assert!(limit_of(Some(0), 30, 100, "limit").is_err());
        let refused = limit_of(Some(101), 30, 100, "limit").unwrap_err();
        assert_eq!(refused.outcome, "refused_invalid");
        assert!(refused.message.contains("1 a 100"));
    }

    #[test]
    fn a_share_is_a_percent_with_two_places() {
        assert_eq!(share(dec!(1), dec!(3)), Some(dec!(33.33)));
        assert_eq!(share(dec!(5), dec!(0)), None);
    }

    #[test]
    fn sectors_go_from_the_largest_with_no_sector_last() {
        let a = piece("AAAA3", AssetClass::BrStocks, Some("Energia"), dec!(10));
        let b = piece("BBBB3", AssetClass::BrStocks, Some("Financeiro"), dec!(30));
        let c = piece("CCCC3", AssetClass::BrStocks, None, dec!(50));
        let d = piece("DDDD3", AssetClass::BrStocks, Some("Energia"), dec!(25));
        let e = piece("EEEE3", AssetClass::BrStocks, Some("Saúde"), dec!(0));
        let all = [&a, &b, &c, &d, &e];
        let sectors = sectors_of(&all);
        let names: Vec<Option<&str>> = sectors.iter().map(|s| s.name.as_deref()).collect();
        assert_eq!(names, vec![Some("Energia"), Some("Financeiro"), None]);
        assert_eq!(sectors[0].value, dec!(35));
        assert_eq!(sectors[0].members, vec!["AAAA3", "DDDD3"]);
        let json = sectors_json(&all);
        assert_eq!(json[0]["percent_of_class"], 30.43);
        assert_eq!(json[2]["sector"], Value::Null);
        assert!(sectors_json(&[]).is_empty());
    }

    #[test]
    fn the_concentration_is_one_over_the_sum_of_squares() {
        let four = concentration_of([dec!(1), dec!(1), dec!(1), dec!(1)].into_iter()).unwrap();
        assert_eq!(four.effective, dec!(4));
        assert_eq!(four.largest, dec!(25));
        assert_eq!(four.count, 4);
        let skewed = concentration_of([dec!(90), dec!(10), dec!(0), dec!(-5)].into_iter()).unwrap();
        assert_eq!(skewed.count, 2);
        assert_eq!(skewed.largest, dec!(90));
        assert_eq!(skewed.effective.round_dp(4), dec!(1.2195));
        assert!(concentration_of(std::iter::empty()).is_none());
        assert!(concentration_of([dec!(0)].into_iter()).is_none());
    }

    #[test]
    fn the_concentration_today_names_who_passes_the_limit() {
        let pieces = [
            piece("AAAA3", AssetClass::BrStocks, None, dec!(60)),
            piece("BBBB11", AssetClass::BrReits, None, dec!(25)),
            piece("CCCC3", AssetClass::BrStocks, None, dec!(15)),
        ];
        let (held, total) = held(&pieces);
        let with_limit = concentration_json(&held, total, Some(2000));
        assert_eq!(with_limit["largest"], "AAAA3");
        assert_eq!(with_limit["largest_percent"], 60.0);
        assert_eq!(with_limit["top5_percent"], 100.0);
        assert_eq!(with_limit["max_asset_percent"], 20.0);
        assert_eq!(
            with_limit["above_limit"],
            json!([{ "symbol": "AAAA3", "percent": 60.0 }, { "symbol": "BBBB11", "percent": 25.0 }])
        );
        let without_limit = concentration_json(&held, total, None);
        assert_eq!(without_limit["above_limit"], Value::Null);
        assert_eq!(without_limit["count"], 3);
        let empty = concentration_json(&[], Decimal::ZERO, Some(1500));
        assert_eq!(empty["count"], 0);
        assert_eq!(empty["effective_assets"], Value::Null);
        assert_eq!(empty["above_limit"], json!([]));
    }

    #[test]
    fn positions_without_cost_or_price_stay_apart() {
        let mut no_price = priced("NOPR3", Some(dec!(5)), Some(dec!(1)));
        no_price.no_price = true;
        let mut not_bought = priced("ZERO3", Some(dec!(5)), Some(dec!(1)));
        not_bought.quantity = Decimal::ZERO;
        let pieces = [
            priced("GAIN3", Some(dec!(12.5)), Some(dec!(40))),
            priced("MORE3", Some(dec!(30)), Some(dec!(10))),
            priced("LOSS3", Some(dec!(-8)), Some(dec!(-20))),
            priced("FLAT3", Some(dec!(0.004)), Some(dec!(0))),
            priced("COST3", None, None),
            no_price,
            not_bought,
        ];
        let out = positions_json(&pieces);
        assert_eq!(
            out["counts"],
            json!({ "profit": 2, "loss": 1, "flat": 1, "no_cost": 1, "no_price": 1 })
        );
        assert_eq!(out["measured"], 4);
        let gains: Vec<&str> = out["largest_gains"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["symbol"].as_str().unwrap())
            .collect();
        assert_eq!(gains, vec!["MORE3", "GAIN3"]);
        assert_eq!(out["largest_losses"][0]["symbol"], "LOSS3");
        assert_eq!(out["largest_losses"][0]["unrealized_gain"], -20.0);
    }

    fn point(classes: &[(AssetClass, Decimal, Decimal)], assets: &[Decimal]) -> AllocationPoint {
        AllocationPoint {
            date: date!(2026 - 10 - 30),
            classes: classes
                .iter()
                .map(|(asset_class, percent, target_percent)| ClassShare {
                    asset_class: *asset_class,
                    percent: *percent,
                    target_percent: *target_percent,
                })
                .collect(),
            assets: assets
                .iter()
                .map(|percent| AssetShare {
                    asset_id: Uuid::new_v4(),
                    percent: *percent,
                })
                .collect(),
        }
    }

    #[test]
    fn a_month_has_the_distance_only_with_targets() {
        let p = point(
            &[
                (AssetClass::BrStocks, dec!(70), dec!(50)),
                (AssetClass::BrReits, dec!(30), dec!(40)),
                (AssetClass::FixedIncome, dec!(0), dec!(10)),
            ],
            &[dec!(50), dec!(20), dec!(30)],
        );
        assert_eq!(summed_distance(&p), dec!(20));
        let with = month_json(&p, true);
        assert_eq!(with["date"], "2026-10-30");
        assert_eq!(with["summed_distance"], 20.0);
        assert_eq!(with["classes"][0]["gap_percent"], 20.0);
        assert_eq!(with["classes"][1]["gap_percent"], -10.0);
        assert_eq!(with["largest_percent"], 50.0);
        assert_eq!(with["effective_assets"], 2.63);
        let without = month_json(&p, false);
        assert_eq!(without["summed_distance"], Value::Null);
        assert_eq!(without["classes"][0]["target_percent"], Value::Null);
        assert_eq!(without["classes"][0]["gap_percent"], Value::Null);
        let no_target = class_month_json(
            &ClassShare {
                asset_class: AssetClass::Crypto,
                percent: dec!(5),
                target_percent: Decimal::ZERO,
            },
            true,
        );
        assert_eq!(no_target["gap_percent"], Value::Null);
        assert_eq!(no_target["target_percent"], 0.0);
    }

    #[test]
    fn the_history_keeps_the_newest_months() {
        let points: Vec<AllocationPoint> = (0..MONTHS_MAX + 3)
            .map(|_| {
                point(
                    &[(AssetClass::BrStocks, dec!(100), dec!(100))],
                    &[dec!(100)],
                )
            })
            .collect();
        let history = allocation_history::AllocationHistory {
            targets_recorded_from: Some(date!(2026 - 01 - 01)),
            has_targets: true,
            assets: Vec::new(),
            points,
        };
        let out = history_json(&history, "all");
        assert_eq!(out["months"].as_array().unwrap().len(), MONTHS_MAX);
        assert_eq!(out["truncated"], true);
        assert_eq!(out["targets_recorded_from"], "2026-01-01");
    }

    #[test]
    fn the_compare_list_takes_one_to_five_codes() {
        let codes = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            asset_list(&codes(&[" fort3", "FAKE11:br_reits"])).unwrap(),
            "fort3,FAKE11:br_reits"
        );
        assert!(asset_list(&[]).is_err());
        assert!(asset_list(&codes(&["A", "B", "C", "D", "E", "F"])).is_err());
        assert!(asset_list(&codes(&["FORT3,BETA3"])).is_err());
        assert!(asset_list(&codes(&["  "])).is_err());
    }

    #[test]
    fn a_curve_is_sampled_from_end_to_end() {
        assert_eq!(sample(3, 12), vec![0, 1, 2]);
        assert_eq!(sample(0, 12), Vec::<usize>::new());
        assert_eq!(sample(10, 4), vec![0, 3, 6, 9]);
        assert_eq!(sample(250, 12).len(), 12);
        assert_eq!(sample(250, 12).last(), Some(&249));
        assert_eq!(sample(5, 1), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn outside_text_is_cut_and_documents_are_dropped() {
        let mut value = json!({ "name": "  Fundo\nde teste  ", "cnpj": "00", "other": 1 });
        shorten(&mut value, "name", 8);
        assert_eq!(value["name"], "Fundo de");
        let value = without(value, &["cnpj"]);
        assert!(value.get("cnpj").is_none());
        let mut years = json!([
            { "year": 2023, "figures": { "source": {}, "revenue": 1 } },
            { "year": 2024, "figures": null },
            { "year": 2025, "figures": { "source": {}, "revenue": 3 } }
        ]);
        assert_eq!(last_years(&mut years, 2), (3, true));
        assert_eq!(years[0]["year"], 2024);
        assert_eq!(years[1]["figures"], json!({ "revenue": 3 }));
        assert_eq!(last_years(&mut json!(null), 2), (0, false));
    }

    #[test]
    fn a_not_found_becomes_null_and_the_rest_a_refusal() {
        assert_eq!(found(Ok::<_, ApiError>(1)).unwrap(), Some(1));
        assert_eq!(found::<u8>(Err(ApiError::not_found())).unwrap(), None);
        let refused = found::<u8>(Err(ApiError::validation("Ruim."))).unwrap_err();
        assert_eq!(refused.outcome, "refused_invalid");
    }

    fn filing() -> crate::domain::fundamentals::FilingRef {
        use crate::domain::fundamentals::{Column, FilingKind, FilingRef, Scope as FilingScope};
        FilingRef {
            kind: FilingKind::Quarterly,
            reference_date: date!(2026 - 09 - 30),
            version: 1,
            scope: FilingScope::Consolidated,
            column: Column::Current,
        }
    }

    fn quarter(end: time::Date, income: Decimal) -> QuarterDto {
        use crate::domain::fundamentals::QuarterMethod;
        QuarterDto {
            fiscal_quarter: 3,
            period_start: date!(2026 - 07 - 01),
            period_end: end,
            method: QuarterMethod::FirstQuarter,
            top_line: Figure::known(dec!(100)).into(),
            net_income: Figure::known(income).into(),
            net_margin: Figure::missing(Gap::NotReported).into(),
            source: (&filing()).into(),
            received_on: Some(date!(2026 - 11 - 10)),
        }
    }

    use crate::domain::fundamentals::{Figure, Gap, Template};

    #[test]
    fn the_results_list_keeps_the_latest_quarter_and_the_fund_months() {
        use crate::domain::fundamentals::TopLine;
        use crate::http::results::{
            ChangeDto, ChangeKind, ComparisonDto, FundMonthDto, ResultsKind,
        };
        let company = CompanyResultsDto {
            name: "Empresa\nFictícia".into(),
            template: Template::Commercial,
            holding: false,
            top_line: TopLine::Revenue,
            synced_at: None,
            quarters: vec![
                quarter(date!(2026 - 06 - 30), dec!(8)),
                quarter(date!(2026 - 09 - 30), dec!(12)),
            ],
            year_ago: Some(ComparisonDto {
                period_end: date!(2025 - 09 - 30),
                top_line: ChangeDto {
                    kind: ChangeKind::Percent,
                    value: Some(dec!(0.25)),
                    gap: None,
                },
                net_income: ChangeDto {
                    kind: ChangeKind::LeftLoss,
                    value: None,
                    gap: None,
                },
                net_margin_points: Figure::known(dec!(0.012)).into(),
            }),
            previous_quarter: None,
            currency: "BRL".into(),
        };
        let row = AssetResultsDto {
            asset_id: Uuid::nil(),
            symbol: "FORT3".into(),
            weight: Some(dec!(0.125)),
            kind: ResultsKind::Company,
            company: Some(company),
            fund: None,
            reason: None,
        };
        let short_view = asset_results_json(&row, false);
        assert_eq!(short_view["weight"], 0.125);
        assert_eq!(short_view["kind"], "company");
        let c = &short_view["company"];
        assert_eq!(c["name"], "Empresa Fictícia");
        assert_eq!(c["latest_quarter"]["period_end"], "2026-09-30");
        assert_eq!(
            c["latest_quarter"]["net_income"],
            json!({ "value": 12.0, "gap": null })
        );
        assert_eq!(c["latest_quarter"]["net_margin"]["gap"], "not_reported");
        assert_eq!(
            c["year_ago"]["top_line"],
            json!({ "kind": "percent", "value": 0.25, "gap": null })
        );
        assert_eq!(c["previous_quarter"], Value::Null);
        assert!(c.get("quarters").is_none());
        assert!(c["latest_quarter"].get("source").is_none());
        let full = asset_results_json(&row, true);
        assert_eq!(full["company"]["quarters"].as_array().unwrap().len(), 2);

        let fund = FundResultsDto {
            name: "Fundo Fictício".into(),
            synced_at: Some(time::OffsetDateTime::UNIX_EPOCH),
            months: vec![FundMonthDto {
                reference_date: date!(2026 - 10 - 31),
                nav_per_share: Figure::known(dec!(98.5)).into(),
                dividend_yield: Figure::known(dec!(0.009)).into(),
            }],
        };
        let f = fund_results_json(&fund);
        assert_eq!(f["months"][0]["reference_date"], "2026-10-31");
        assert_eq!(f["months"][0]["nav_per_share"]["value"], 98.5);
        assert_eq!(f["synced_at"], "1970-01-01T00:00:00Z");
    }

    #[test]
    fn the_history_drops_documents_and_keeps_the_newest_years() {
        use crate::domain::fundamentals::SharesBasis;
        use crate::http::fundamentals_history::{
            CompanyHistoryDto, CompanyYearDto, FundHistoryDto, HistoryDto, HistoryKind,
        };
        let years = (2019..=2025)
            .map(|year| CompanyYearDto {
                year,
                figures: None,
                us: None,
            })
            .collect();
        let dto = HistoryDto {
            symbol: "FORT3".into(),
            kind: HistoryKind::Company,
            company: Some(CompanyHistoryDto {
                cvm_code: Some(1),
                currency: "BRL".into(),
                reit: false,
                name: "Empresa   Fictícia".into(),
                template: Template::Commercial,
                holding: true,
                shares_basis: SharesBasis::CurrentAdjustedBySplits,
                current_shares: Some(dec!(1000)),
                years,
            }),
            fund: Some(FundHistoryDto {
                cnpj: "00.000.000/0001-00".into(),
                name: "Fundo".into(),
                years: Vec::new(),
            }),
            reason: None,
        };
        let out = history_value(&dto, 3);
        assert!(out.get("symbol").is_none());
        assert_eq!(out["company"]["name"], "Empresa Fictícia");
        assert_eq!(out["company"]["years_total"], 7);
        assert_eq!(out["company"]["truncated"], true);
        let kept: Vec<i64> = out["company"]["years"]
            .as_array()
            .unwrap()
            .iter()
            .map(|y| y["year"].as_i64().unwrap())
            .collect();
        assert_eq!(kept, vec![2023, 2024, 2025]);
        assert!(out["fund"].get("cnpj").is_none());
        assert_eq!(out["fund"]["truncated"], false);
    }

    #[test]
    fn the_holding_discount_drops_the_stake_documents() {
        use crate::domain::fundamentals::StakeIssue;
        use crate::http::fundamentals_history::{
            CountedStakeDto, HoldingDiscountDto, HoldingDto, HoldingKind, OutsideStakeDto,
        };
        let dto = HoldingDto {
            symbol: "HOLD3".into(),
            kind: HoldingKind::Holding,
            holding: Some(HoldingDiscountDto {
                name: "Holding Fictícia".into(),
                stakes_reference: None,
                holding_value: Some(dec!(80)),
                stakes_value: Some(dec!(100)),
                discount: Some(dec!(0.2)),
                gap: None,
                counted: vec![CountedStakeDto {
                    investee_cnpj: "11.111.111/0001-11".into(),
                    name: "Investida\tUm".into(),
                    declared_percent: Some(dec!(50)),
                    counted_percent: dec!(50),
                    common: dec!(10),
                    preferred: dec!(0),
                    common_ticker: Some("INVE3".into()),
                    preferred_ticker: None,
                    common_price: Some(dec!(10)),
                    preferred_price: None,
                    value: dec!(100),
                    weight: dec!(1),
                    via: Vec::new(),
                    changed_on: None,
                }],
                outside: vec![OutsideStakeDto {
                    investee_cnpj: "22.222.222/0001-22".into(),
                    name: "Fechada".into(),
                    declared_percent: None,
                    issue: StakeIssue::NotListed,
                }],
            }),
            reason: None,
        };
        let out = holding_value(&dto);
        assert_eq!(out["kind"], "holding");
        assert_eq!(out["holding"]["discount"], 0.2);
        assert_eq!(out["holding"]["counted"][0]["name"], "Investida Um");
        assert!(out["holding"]["counted"][0].get("investee_cnpj").is_none());
        assert!(out["holding"]["outside"][0].get("investee_cnpj").is_none());
        let not_holding = HoldingDto {
            symbol: "FORT3".into(),
            kind: HoldingKind::NotHolding,
            holding: None,
            reason: None,
        };
        assert_eq!(holding_value(&not_holding)["holding"], Value::Null);
    }

    #[test]
    fn the_properties_are_cut_and_short() {
        use crate::domain::fund_properties::PropertyKind;
        use crate::http::fund_properties::{
            FundPropertiesDto, PropertyDto, Status, VacancyPointDto,
        };
        let properties = (0..PROPERTIES_MAX + 2)
            .map(|i| PropertyDto {
                kind: PropertyKind::Rental,
                name: format!("Galpão\n{i}"),
                address: "Rua Fictícia, 1".repeat(20),
                state: Some("SP"),
                area: Some(dec!(1000)),
                vacancy: Some(dec!(0.1)),
                delinquency: None,
                revenue_share: None,
            })
            .collect();
        let history = (0..VACANCY_MAX + 3)
            .map(|_| VacancyPointDto {
                reference_date: date!(2026 - 09 - 30),
                vacancy: Figure::known(dec!(0.05)).into(),
                properties: 3,
            })
            .collect();
        let dto = FundPropertiesDto {
            symbol: "FAKE11".into(),
            status: Status::Ok,
            fund_type: None,
            reference_date: Some(date!(2026 - 09 - 30)),
            newest_reference_date: None,
            synced_at: None,
            revenue: Figure::missing(Gap::NotReported).into(),
            properties,
            vacancy_history: history,
        };
        let out = properties_value(&dto);
        assert_eq!(out["properties"].as_array().unwrap().len(), PROPERTIES_MAX);
        assert_eq!(out["properties_total"], PROPERTIES_MAX + 2);
        assert_eq!(out["truncated"], true);
        assert_eq!(out["properties"][0]["name"], "Galpão 0");
        assert_eq!(
            out["properties"][0]["address"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            NAME_MAX
        );
        assert_eq!(
            out["vacancy_history"].as_array().unwrap().len(),
            VACANCY_MAX
        );
        assert_eq!(out["status"], "ok");
    }

    #[test]
    fn the_company_registry_goes_without_documents() {
        use crate::domain::profile::Classification;
        use crate::http::profile::{
            AdministratorDto, CompanyDto, DescriptionDto, DurationDto, EmployeesDto, FundDto,
            LocationDto, OtherCodeDto, RegistrarDto, SharesDto, UsCompanyDto, WebsiteDto,
        };
        let company = CompanyDto {
            legal_name: Some("Empresa Fictícia S.A.".into()),
            trading_name: Some("FICTICIA".into()),
            cnpj: Some("00.000.000/0001-00".into()),
            cvm_code: Some(1),
            activity: Some("Fabrica coisas.\nE vende.".into()),
            classification: Some(Classification {
                sector: Some("Bens Industriais".into()),
                subsector: None,
                segment: None,
            }),
            listing_segment: None,
            registrar: RegistrarDto {
                common: None,
                preferred: None,
                same: false,
            },
            trading_since: Some("2001-01-02".into()),
            constituted_on: None,
            share_control: None,
            cvm_status: Some("ATIVO".into()),
            issuer_status: None,
            situation: Some("active"),
            website: Some("https://empresa.test".into()),
            other_codes: vec![OtherCodeDto {
                ticker: "FORT4".into(),
                isin: "BRFORTACNPR0".into(),
            }],
        };
        let b3 = b3_company_value(&company);
        assert_eq!(b3["activity"], "Fabrica coisas. E vende.");
        assert_eq!(b3["classification"]["sector"], "Bens Industriais");
        assert_eq!(b3["other_tickers"], json!(["FORT4"]));
        assert!(b3.get("cnpj").is_none());
        assert!(!b3.to_string().contains("00.000.000"));

        let fund = FundDto {
            name: Some("Fundo Fictício".into()),
            trading_name: None,
            cnpj: Some("00.000.000/0001-00".into()),
            type_by_balance: None,
            declared_segment: Some("Logística".into()),
            mandate: Some("Renda ".repeat(200)),
            management: None,
            administrator: Some(AdministratorDto {
                name: Some("Administradora Fictícia".into()),
                cnpj: Some("99.999.999/0001-99".into()),
            }),
            manager: None,
            shares: Some(SharesDto {
                count: dec!(1000),
                as_of: Some("2026-10-31".into()),
            }),
            audience: None,
            operating_since: None,
            duration: Some(DurationDto {
                indefinite: true,
                until: None,
            }),
            website: None,
        };
        let f = b3_fund_value(&fund);
        assert_eq!(f["administrator"], "Administradora Fictícia");
        assert_eq!(
            f["mandate"].as_str().unwrap().chars().count(),
            DESCRIPTION_MAX
        );
        assert_eq!(f["shares"]["count"], 1000.0);
        assert!(!f.to_string().contains("99.999.999"));

        let us = UsCompanyDto {
            cik: Some("0000000001".into()),
            legal_name: Some("Example Corp".into()),
            sic: Some("3571".into()),
            sic_description: Some("Computers".into()),
            exchanges: vec!["Nasdaq".into()],
            state_of_incorporation: Some("DE".into()),
            business_location: Some(LocationDto {
                city: Some("Somewhere".into()),
                state: None,
            }),
            fiscal_year_end: Some("0930".into()),
            filer_category: None,
            former_names: Vec::new(),
            website: Some(WebsiteDto {
                url: "https://example.test".into(),
                source: "sec",
            }),
            employees: Some(EmployeesDto {
                count: 10,
                source: "yahoo",
                as_of: None,
            }),
            latest_annual: None,
            description: Some(DescriptionDto {
                text: "Makes things. ".repeat(100),
                source: "yahoo",
                language: "en",
                as_of: None,
            }),
        };
        let u = us_company_value(&us);
        assert_eq!(u["industry"], "Computers");
        assert_eq!(u["employees"], 10);
        assert_eq!(u["description"]["truncated"], true);
        assert!(u.get("cik").is_none());
        assert!(!u.to_string().contains("0000000001"));
    }

    #[test]
    fn the_compare_table_and_curves_keep_the_route_numbers() {
        use crate::domain::compare::{Direction, Family, Group, Mark, Row, Unit};
        use crate::http::compare::{AssetDto as CompareAsset, CellDto, CurveDto, RowDto};
        use crate::http::fundamentals::RatesDto;
        let table = CompareResponse {
            as_of: "2026-12-15".into(),
            assets: vec![CompareAsset {
                key: "FORT3".into(),
                symbol: "FORT3".into(),
                name: "Empresa\nFictícia".into(),
                asset_class: AssetClass::BrStocks,
                in_portfolio: true,
                family: Family::Company,
                currency: "BRL".into(),
                price: Some(10.5),
            }],
            rows: vec![RowDto {
                id: Row::Return12m,
                group: Group::General,
                unit: Unit::Percent,
                direction: Direction::Higher,
                cells: vec![CellDto {
                    value: Some(12.3),
                    text: None,
                    reason: None,
                    mark: Some(Mark::Max),
                }],
            }],
            rates: RatesDto {
                cdi_12m: None,
                real_rate: None,
            },
        };
        let (assets, rows) = table_json(&table);
        assert_eq!(assets[0]["name"], "Empresa Fictícia");
        assert_eq!(rows[0]["id"], "return_12m");
        assert_eq!(rows[0]["unit"], "percent");
        assert_eq!(
            rows[0]["cells"][0],
            json!({ "symbol": "FORT3", "value": 12.3, "text": null, "reason": null, "mark": "max" })
        );

        let returns = ReturnsResponse {
            period: "12m",
            total_return: false,
            align_start: false,
            from: "2025-12-15".into(),
            to: "2026-12-15".into(),
            dates: (1..=5).map(|d| format!("2026-12-0{d}")).collect(),
            series: vec![CurveDto {
                key: "FORT3".into(),
                kind: "asset",
                name: "FORT3".into(),
                values: vec![Some(0.0), Some(1.0), None, Some(3.0), Some(4.0)],
                return_percent: Some(4.0),
                starts_on: Some("2026-12-01".into()),
                reason: None,
                includes_income: false,
                converted_to_brl: false,
            }],
        };
        let out = returns_json(&returns, 3);
        assert_eq!(out["dates_total"], 5);
        assert_eq!(
            out["series"][0]["points"],
            json!([
                { "date": "2026-12-01", "value": 0.0 },
                { "date": "2026-12-03", "value": null },
                { "date": "2026-12-05", "value": 4.0 }
            ])
        );
        assert_eq!(out["series"][0]["return_percent"], 4.0);
    }
}
