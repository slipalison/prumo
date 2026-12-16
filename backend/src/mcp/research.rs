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
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::inputs::{
    self, bounded, dto_json, market_symbol, number, optional_number, reading_portfolio_property,
    sample, scope_json, PortfolioRef,
};
use super::tools::{args, read_only, rfc3339, schema, Ctx, Outcome, Refusal, ToolName};
use crate::answers::{resolve_b3, resolve_us, same_symbol};
use crate::compare::Sources;
use crate::domain::allocation_history::{AllocationPoint, ClassShare};
use crate::domain::answers::short_text;
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::ceiling::Ceiling;
use crate::domain::fundamentals::fold;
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
/// Quantos setores cada classe mostra, e quantos ativos cada setor nomeia.
const SECTORS_MAX: usize = 20;
const SECTOR_ASSETS_MAX: usize = 10;
/// Quantos imóveis e trimestres de vacância o FII traz no máximo.
const PROPERTIES_MAX: usize = 30;
const VACANCY_MAX: usize = 12;
/// Quantas participações de cada lista o desconto de holding traz, e quantas
/// empresas do caminho de cada uma.
const STAKES_MAX: usize = 20;
const VIA_MAX: usize = 5;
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

/// O aviso das leituras que pedem à fonte o que falta, como a tela.
const PENDING_NOTE: &str = "Se a fonte (CVM, B3, SEC) ainda não respondeu, o Prumo pede a \
    leitura e a resposta diz pending (no status, no reason ou no gap): o número chega numa \
    próxima consulta.";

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
                    "portfolio": reading_portfolio_property(),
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
             não pedido. Se a CVM ou a SEC ainda não foi lida para o ativo, o Prumo pede a \
             leitura e a resposta diz pending: o número chega numa próxima consulta. Informa, \
             não recomenda.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": reading_portfolio_property(),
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
             cada curva. Renda fixa e Tesouro não entram. Um indicador que a fonte ainda não \
             trouxe vem sem número, com o motivo (pending enquanto a leitura não chega). \
             Rentabilidade passada não garante a futura; informa, não recomenda.",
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
                    "portfolio": reading_portfolio_property(),
                    "benchmarks": { "type": "array", "items": { "type": "string", "enum": ["cdi", "ibov"] },
                                    "description": "Opcional: os índices (padrão cdi e ibov; lista vazia, nenhum)." },
                    "points": { "type": "integer", "minimum": 1, "maximum": POINTS_MAX,
                                "description": "Opcional: quantos pontos de cada curva, espaçados do começo ao fim, com as duas pontas (padrão 12, até 60; menos de 2 vale 2)." }
                },
                "required": ["assets"]
            })),
        )
        .with_title("Comparar ativos")
        .with_annotations(read_only("Comparar ativos").open_world(true)),
    ]
}

// ------------------------------------------------------------ comum --

/// Duas casas com o meio para longe do zero (12,345 → 12,35), como a tela
/// arredonda (`toFixed`/`Intl`), nunca o arredondamento bancário.
fn two_places(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// A parte de `part` em `total`, em % com duas casas; `None` sem total.
fn share(part: Decimal, total: Decimal) -> Option<Decimal> {
    (total > Decimal::ZERO)
        .then(|| part.checked_div(total))
        .flatten()
        .map(|f| two_places(f * Decimal::ONE_HUNDRED))
}

fn round2(value: Decimal) -> Value {
    number(two_places(value))
}

fn short(text: &str) -> Option<String> {
    short_text(text, NAME_MAX)
}

/// Um texto longo de fora (descrição, atividade, mandato): numa linha,
/// cortado em `max`, e se cortou, contado sobre o texto já limpo.
fn long_text(raw: &str, max: usize) -> (Option<String>, bool) {
    let Some(clean) = short_text(raw, usize::MAX) else {
        return (None, false);
    };
    let truncated = clean.chars().count() > max;
    (short_text(&clean, max), truncated)
}

/// Corta a lista na chave `key` em `max` itens e diz ao lado quantos havia
/// (`{key}_total`) e se cortou (`{key}_truncated`).
fn cut_list(block: &mut Value, key: &str, max: usize) {
    let Some(Value::Array(items)) = block.get_mut(key) else {
        return;
    };
    let total = items.len();
    items.truncate(max);
    block[format!("{key}_total").as_str()] = json!(total);
    block[format!("{key}_truncated").as_str()] = json!(total > max);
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
            .then_with(|| by_name(a.name.as_deref(), b.name.as_deref()))
    });
    out
}

/// A ordem dos nomes como a tela (`localeCompare("pt-BR")`): sem acento e sem
/// caixa; só no empate exato, o texto como veio.
fn by_name(a: Option<&str>, b: Option<&str>) -> Ordering {
    a.map(fold).cmp(&b.map(fold)).then(a.cmp(&b))
}

/// Os setores de uma classe, cada um com até [`SECTOR_ASSETS_MAX`] nomes; a
/// classe mostra até [`SECTORS_MAX`] setores.
fn sectors_json(pieces: &[&Piece]) -> Value {
    let sectors = sectors_of(pieces);
    let total: Decimal = sectors.iter().map(|s| s.value).sum();
    let list: Vec<Value> = sectors
        .into_iter()
        .map(|s| {
            let mut sector = json!({
                "sector": s.name,
                "current_value": number(s.value),
                "percent_of_class": optional_number(share(s.value, total)),
                "assets": s.members,
            });
            cut_list(&mut sector, "assets", SECTOR_ASSETS_MAX);
            sector
        })
        .collect();
    let mut out = json!({ "sectors": list });
    cut_list(&mut out, "sectors", SECTORS_MAX);
    out
}

/// A meta e a distância de uma classe (em % e em p.p.): a meta só numa
/// carteira (em "Todas" cada carteira tem a sua) e a distância só numa classe
/// com meta; senão `None`, hoje e no histórico.
fn target_and_gap(
    percent: Decimal,
    target: Decimal,
    has_targets: bool,
) -> (Option<Decimal>, Option<Decimal>) {
    let target = has_targets.then_some(target);
    let gap = target
        .filter(|t| *t > Decimal::ZERO)
        .map(|t| two_places(percent - t));
    (target, gap)
}

/// As classes de hoje, com os setores de cada uma.
fn classes_json(view: &service::PortfolioView, pieces: &[Piece], has_targets: bool) -> Vec<Value> {
    view.classes
        .iter()
        .filter(|c| c.asset_count > 0 || !c.target_percent.is_zero())
        .map(|c| {
            let own: Vec<&Piece> = pieces
                .iter()
                .filter(|p| p.asset_class == c.asset_class)
                .collect();
            let (target, gap) = target_and_gap(c.current_percent, c.target_percent, has_targets);
            let mut class = json!({
                "asset_class": c.asset_class.as_str(),
                "current_value": number(c.current_value),
                "current_percent": number(c.current_percent),
                "target_percent": optional_number(target),
                "gap_percent": optional_number(gap),
                // Só quem tem quantidade, como os setores e a lista: o papel
                // cadastrado sem quantidade abre a classe na tela, mas não é
                // um ativo que a pessoa tem.
                "asset_count": own.iter().filter(|p| p.quantity > Decimal::ZERO).count(),
            });
            if let (Value::Object(class), Value::Object(sectors)) = (&mut class, sectors_json(&own))
            {
                class.extend(sectors);
            }
            class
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
    let (target, gap) = target_and_gap(c.percent, c.target_percent, has_targets);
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
    let limit = bounded("limit", a.limit, ASSETS_DEFAULT, ASSETS_MAX)?;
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
    let has_targets = scope.single().is_some();
    let out = json!({
        "scope": scope_json(chosen.as_ref()),
        "portfolios": active.iter().map(PortfolioRef::json).collect::<Vec<_>>(),
        "currency": "BRL",
        "total_value": number(view.total_value),
        "has_targets": has_targets,
        "classes": classes_json(&view, &pieces, has_targets),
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

fn quarter_json(q: &QuarterDto) -> Result<Value, Refusal> {
    Ok(json!({
        "fiscal_quarter": q.fiscal_quarter,
        "period_start": q.period_start.to_string(),
        "period_end": q.period_end.to_string(),
        "method": q.method,
        "top_line": dto_json(&q.top_line)?,
        "net_income": dto_json(&q.net_income)?,
        "net_margin": dto_json(&q.net_margin)?,
        "received_on": q.received_on.map(|d| d.to_string()),
    }))
}

/// O balanço de uma empresa: o trimestre mais novo e as duas comparações; com
/// `all_quarters`, a série inteira (até oito, do mais velho ao mais novo).
fn company_results_json(c: &CompanyResultsDto, all_quarters: bool) -> Result<Value, Refusal> {
    let mut out = json!({
        "name": short(&c.name),
        "template": c.template,
        "holding": c.holding,
        "top_line": c.top_line,
        "currency": c.currency,
        "synced_at": c.synced_at.map_or(Value::Null, rfc3339),
        "latest_quarter": c.quarters.last().map(quarter_json).transpose()?,
        "year_ago": dto_json(&c.year_ago)?,
        "previous_quarter": dto_json(&c.previous_quarter)?,
    });
    if all_quarters {
        let quarters: Result<Vec<Value>, Refusal> = c.quarters.iter().map(quarter_json).collect();
        out["quarters"] = Value::Array(quarters?);
    }
    Ok(out)
}

fn fund_results_json(f: &FundResultsDto) -> Result<Value, Refusal> {
    Ok(json!({
        "name": short(&f.name),
        "synced_at": f.synced_at.map_or(Value::Null, rfc3339),
        "months": dto_json(&f.months)?,
    }))
}

fn asset_results_json(r: &AssetResultsDto, all_quarters: bool) -> Result<Value, Refusal> {
    Ok(json!({
        "symbol": r.symbol,
        "weight": optional_number(r.weight),
        "kind": r.kind,
        "reason": r.reason,
        "company": r
            .company
            .as_ref()
            .map(|c| company_results_json(c, all_quarters))
            .transpose()?,
        "fund": r.fund.as_ref().map(fund_results_json).transpose()?,
    }))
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
        .collect::<Result<Vec<_>, _>>()?;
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
fn history_value(dto: &fundamentals_history::HistoryDto, keep: usize) -> Result<Value, Refusal> {
    let mut out = without(dto_json(dto)?, &["symbol"]);
    for key in ["company", "fund"] {
        let Some(block) = out.get_mut(key).filter(|b| b.is_object()) else {
            continue;
        };
        *block = without(block.take(), &["cnpj"]);
        shorten(block, "name", NAME_MAX);
        if let Some(years) = block.get_mut("years") {
            let (total, truncated) = last_years(years, keep);
            block["years_total"] = json!(total);
            block["years_truncated"] = json!(truncated);
        }
    }
    Ok(out)
}

/// Uma participação do desconto de holding: sem o CNPJ da investida, com o
/// nome e o caminho (`via`) curtos.
fn stake_value(stake: &mut Value) {
    *stake = without(stake.take(), &["investee_cnpj"]);
    shorten(stake, "name", NAME_MAX);
    if let Some(Value::Array(via)) = stake.get_mut("via") {
        for step in via.iter_mut() {
            *step = step
                .as_str()
                .and_then(short)
                .map_or(Value::Null, Value::String);
        }
    }
    cut_list(stake, "via", VIA_MAX);
}

/// O desconto de holding como a rota (`GET /fundamentals/holding`), sem os
/// CNPJ das participações e com as listas cortadas.
fn holding_value(dto: &fundamentals_history::HoldingDto) -> Result<Value, Refusal> {
    let mut out = without(dto_json(dto)?, &["symbol"]);
    let Some(block) = out.get_mut("holding").filter(|b| b.is_object()) else {
        return Ok(out);
    };
    shorten(block, "name", NAME_MAX);
    for list in ["counted", "outside"] {
        if let Some(Value::Array(stakes)) = block.get_mut(list) {
            stakes.iter_mut().for_each(stake_value);
        }
        cut_list(block, list, STAKES_MAX);
    }
    Ok(out)
}

/// Os imóveis do FII como a rota (`GET /funds/{symbol}/properties`), com os
/// nomes e endereços curtos e as listas cortadas.
fn properties_value(dto: &fund_properties::FundPropertiesDto) -> Result<Value, Refusal> {
    let mut out = without(dto_json(dto)?, &["symbol"]);
    if let Some(Value::Array(list)) = out.get_mut("properties") {
        for property in list.iter_mut() {
            shorten(property, "name", NAME_MAX);
            shorten(property, "address", NAME_MAX);
        }
    }
    cut_list(&mut out, "properties", PROPERTIES_MAX);
    if let Some(Value::Array(history)) = out.get_mut("vacancy_history") {
        let skip = history.len().saturating_sub(VACANCY_MAX);
        history.drain(..skip);
    }
    Ok(out)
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

/// A classe de um papel: na B3, pelo universo; nos EUA, a da carteira ou da
/// lista de estudo (`resolve_us`), e REIT quando a leitura da SEC diz que é.
async fn paper_class(ctx: &Ctx<'_>, market: Market, symbol: &str) -> Result<AssetClass, Refusal> {
    match market {
        Market::B3 => b3_class(ctx, symbol).await,
        _ => Ok(resolve_us(ctx.store, ctx.user, symbol, None).await?.class),
    }
}

/// A classe depois do histórico: o REIT que a SEC já leu é `us_reits`, mesmo
/// fora da carteira e da lista de estudo.
fn class_after(class: AssetClass, history: &fundamentals_history::HistoryDto) -> AssetClass {
    let reit = history.company.as_ref().is_some_and(|c| c.reit);
    if class == AssetClass::IntlStocks && reit {
        AssetClass::UsReits
    } else {
        class
    }
}

/// O item da lista da carteira com o símbolo: nos EUA, `BRK.B` e `BRK-B` são
/// o mesmo papel (`answers::same_symbol`).
fn held_result<'a>(
    list: &'a [AssetResultsDto],
    market: Market,
    symbol: &str,
) -> Option<&'a AssetResultsDto> {
    list.iter().find(|r| same_symbol(market, &r.symbol, symbol))
}

/// Um ativo: o resultado da carteira (se estiver nela), o histórico, o
/// desconto de holding e, num FII, os imóveis.
async fn results_of_symbol(
    ctx: &Ctx<'_>,
    a: &ResultsArgs,
    raw: &str,
    scope: &Scope,
) -> Result<Outcome, Refusal> {
    let years = bounded("years", a.years, YEARS_DEFAULT, YEARS_MAX)?;
    let (market, symbol) = market_symbol(raw, a.market.as_deref())?;
    let class = paper_class(ctx, market, &symbol).await?;
    let sources = sources(ctx);
    let history = fundamentals_history::history_of(&sources, &symbol, class, ctx.now).await?;
    let class = class_after(class, &history);
    let is_holding = history.company.as_ref().is_some_and(|c| c.holding);
    let holding = if market == Market::B3 && is_holding {
        holding_value(&fundamentals_history::holding_of(&sources, &symbol).await?)?
    } else {
        Value::Null
    };
    let properties = match class {
        AssetClass::BrReits => {
            match found(fund_properties::properties_of(ctx.store, &symbol).await)? {
                Some(p) => properties_value(&p)?,
                None => Value::Null,
            }
        }
        _ => Value::Null,
    };
    let list = results::results_of(ctx.store, ctx.user, scope, today_in_brazil(ctx.now)).await?;
    let held = held_result(&list.assets, market, &symbol)
        .map(|r| asset_results_json(r, true))
        .transpose()?;
    let out = json!({
        "symbol": symbol,
        "market": market_text(market),
        "asset_class": class.as_str(),
        "in_portfolio": held.is_some(),
        "quarterly": held,
        "history": history_value(&history, years)?,
        "history_kind": history.kind,
        "holding_discount": holding,
        "properties": properties,
        "note": RESULTS_NOTE,
        "pending_note": PENDING_NOTE,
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
    let limit = bounded("limit", a.limit, RESULTS_DEFAULT, RESULTS_MAX)?;
    let (assets, total) = results_list(ctx, &scope, limit).await?;
    let mut outcome = Outcome::ok(json!({
        "scope": scope_json(chosen.as_ref()),
        "portfolios": active.iter().map(PortfolioRef::json).collect::<Vec<_>>(),
        "assets": assets,
        "total": total,
        "truncated": total > limit,
        "note": RESULTS_NOTE,
        "pending_note": PENDING_NOTE,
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

/// As curvas com `points` pontos cada, espaçados com as duas pontas
/// (`inputs::sample`).
fn returns_json(returns: &ReturnsResponse, points: usize) -> Value {
    let series: Vec<Value> = returns
        .series
        .iter()
        .map(|curve| {
            let all: Vec<Value> = returns
                .dates
                .iter()
                .zip(&curve.values)
                .map(|(date, value)| json!({ "date": date, "value": value }))
                .collect();
            let (shown, _) = sample(all, points);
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
    let points = bounded("points", a.points, POINTS_DEFAULT, POINTS_MAX)?;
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
        "rates": dto_json(&table.rates)?,
        "returns": returns_json(&returns, points),
        "note": COMPARE_NOTE,
        "pending_note": PENDING_NOTE,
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
/// ficam na tela). `None` quando a rota não acha o papel.
async fn price_references(
    ctx: &Ctx<'_>,
    market: Market,
    symbol: &str,
) -> Result<Option<Value>, Refusal> {
    let sources = reference_sources(ctx);
    let scope = ctx.store.person_scope(ctx.user).await?;
    let private = ["symbol", "in_portfolio", "asset_id", "ceiling"];
    let value = if market == Market::B3 {
        match found(market_references::b3_references_of(&sources, ctx.user, &scope, symbol).await)?
        {
            Some(dto) => Some(dto_json(&dto)?),
            None => None,
        }
    } else {
        match found(market_references::us_references_of(&sources, ctx.user, &scope, symbol).await)?
        {
            Some(dto) => Some(dto_json(&dto)?),
            None => None,
        }
    };
    Ok(value.map(|v| without(v, &private)))
}

/// Um texto curto de fora, ou `null`.
fn text(value: Option<&str>) -> Value {
    value.and_then(short).map_or(Value::Null, Value::String)
}

fn b3_company_value(company: &profile::CompanyDto) -> Value {
    let (activity, activity_truncated) = company
        .activity
        .as_deref()
        .map_or((None, false), |a| long_text(a, DESCRIPTION_MAX));
    json!({
        "legal_name": text(company.legal_name.as_deref()),
        "trading_name": text(company.trading_name.as_deref()),
        "activity": activity,
        "activity_truncated": activity_truncated,
        "classification": company.classification.as_ref().map(|c| json!({
            "sector": text(c.sector.as_deref()),
            "subsector": text(c.subsector.as_deref()),
            "segment": text(c.segment.as_deref()),
        })),
        "listing_segment": company.listing_segment.as_ref().map(|l| json!({
            "code": l.code, "label": text(Some(&l.label)), "source_text": text(Some(&l.source_text)),
        })),
        "trading_since": text(company.trading_since.as_deref()),
        "constituted_on": text(company.constituted_on.as_deref()),
        "share_control": company.share_control.as_ref().map(|c| json!({
            "kind": c.kind, "holding": c.holding, "source_text": text(Some(&c.source_text)),
        })),
        "situation": company.situation,
        "website": text(company.website.as_deref()),
        "other_tickers": company.other_codes.iter().map(|c| text(Some(&c.ticker))).collect::<Vec<_>>(),
    })
}

fn b3_fund_value(fund: &profile::FundDto) -> Value {
    let (mandate, mandate_truncated) = fund
        .mandate
        .as_deref()
        .map_or((None, false), |m| long_text(m, DESCRIPTION_MAX));
    json!({
        "name": text(fund.name.as_deref()),
        "trading_name": text(fund.trading_name.as_deref()),
        "type_by_balance": fund.type_by_balance,
        "declared_segment": text(fund.declared_segment.as_deref()),
        "mandate": mandate,
        "mandate_truncated": mandate_truncated,
        "management": fund.management.as_ref().map(|m| m.code),
        "administrator": text(fund.administrator.as_ref().and_then(|a| a.name.as_deref())),
        "shares": fund.shares.as_ref().map(|s| json!({
            "count": number(s.count), "as_of": text(s.as_of.as_deref()),
        })),
        "audience": fund.audience.as_ref().map(|a| a.code),
        "operating_since": text(fund.operating_since.as_deref()),
        "duration": fund.duration.as_ref().map(|d| json!({
            "indefinite": d.indefinite, "until": text(d.until.as_deref()),
        })),
        "website": text(fund.website.as_deref()),
    })
}

fn us_company_value(company: &profile::UsCompanyDto) -> Value {
    let description = company.description.as_ref().map(|d| {
        let (body, truncated) = long_text(&d.text, DESCRIPTION_MAX);
        json!({
            "text": body,
            "truncated": truncated,
            "source": d.source,
            "language": d.language,
            "as_of": d.as_of.map_or(Value::Null, rfc3339),
        })
    });
    json!({
        "legal_name": text(company.legal_name.as_deref()),
        "industry": text(company.sic_description.as_deref()),
        "exchanges": company.exchanges.iter().filter_map(|e| short(e)).collect::<Vec<_>>(),
        "state_of_incorporation": text(company.state_of_incorporation.as_deref()),
        "business_location": company.business_location.as_ref().map(|l| json!({
            "city": text(l.city.as_deref()), "state": text(l.state.as_deref()),
        })),
        "fiscal_year_end": text(company.fiscal_year_end.as_deref()),
        "filer_category": text(company.filer_category.as_deref()),
        "website": text(company.website.as_ref().map(|w| w.url.as_str())),
        "employees": company.employees.as_ref().map(|e| e.count),
        "latest_annual": company.latest_annual.as_ref().map(|a| json!({
            "form": text(Some(&a.form)), "filed": text(Some(&a.filed)),
        })),
        "description": description,
    })
}

/// O cadastro da Página do ativo ("A empresa", "O fundo"): a descrição e os
/// dados da companhia ou do fundo, sem documento (CNPJ, CIK). `None` quando a
/// rota não acha o papel.
async fn company_profile(
    ctx: &Ctx<'_>,
    market: Market,
    symbol: &str,
) -> Result<Option<Value>, Refusal> {
    if market == Market::B3 {
        let Some(dto) = found(profile::b3_profile_of(ctx.store, symbol, ctx.now).await)? else {
            return Ok(None);
        };
        return Ok(Some(json!({
            "status": dto.status,
            "kind": dto.kind,
            "company": dto.company.as_ref().map(b3_company_value),
            "fund": dto.fund.as_ref().map(b3_fund_value),
            "sources": dto_json(&dto.sources)?,
        })));
    }
    let Some(dto) = found(profile::us_profile_of(ctx.store, symbol, ctx.now).await)? else {
        return Ok(None);
    };
    Ok(Some(json!({
        "status": dto.status,
        "kind": "company",
        "company": dto.company.as_ref().map(us_company_value),
        "fund": null,
        "sources": dto_json(&dto.sources)?,
    })))
}

/// Um bloco a mais do perfil e o motivo de faltar: `not_found` (a rota não
/// tem o papel) ou `unavailable` (a leitura falhou; o erro vai para o log e
/// o resto do perfil sai).
fn block(name: &str, result: Result<Option<Value>, Refusal>) -> (Value, Value) {
    match result {
        Ok(Some(value)) => (value, Value::Null),
        Ok(None) => (Value::Null, json!("not_found")),
        Err(refusal) => {
            tracing::warn!(
                block = name,
                outcome = refusal.outcome,
                detail = %refusal.message,
                "bloco do perfil do ativo indisponivel"
            );
            (Value::Null, json!("unavailable"))
        }
    }
}

/// O acréscimo de `get_asset_profile`: as referências de preço e o cadastro,
/// cada um com o motivo quando falta (`*_reason`). Um bloco que falha não
/// derruba o perfil.
pub(super) async fn add_to_profile(out: &mut Value, ctx: &Ctx<'_>, market: Market, symbol: &str) {
    let (references, why) = block(
        "price_references",
        price_references(ctx, market, symbol).await,
    );
    out["price_references"] = references;
    out["price_references_reason"] = why;
    let (registry, why) = block(
        "company_profile",
        company_profile(ctx, market, symbol).await,
    );
    out["company_profile"] = registry;
    out["company_profile_reason"] = why;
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
    fn a_share_is_a_percent_with_two_places_rounded_like_the_screen() {
        assert_eq!(share(dec!(1), dec!(3)), Some(dec!(33.33)));
        assert_eq!(share(dec!(5), dec!(0)), None);
        // O meio vai para longe do zero, nunca para o par.
        assert_eq!(share(dec!(12.345), dec!(100)), Some(dec!(12.35)));
        assert_eq!(two_places(dec!(-0.125)), dec!(-0.13));
        assert_eq!(round2(dec!(2.625)), json!(2.63));
    }

    #[test]
    fn a_target_and_a_gap_only_in_one_portfolio_and_with_a_target() {
        assert_eq!(
            target_and_gap(dec!(70), dec!(60), true),
            (Some(dec!(60)), Some(dec!(10)))
        );
        assert_eq!(
            target_and_gap(dec!(70), dec!(0), true),
            (Some(dec!(0)), None)
        );
        assert_eq!(target_and_gap(dec!(60), dec!(0), false), (None, None));
        assert_eq!(target_and_gap(dec!(60), dec!(40), false), (None, None));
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
        assert_eq!(json["sectors"][0]["percent_of_class"], 30.43);
        assert_eq!(json["sectors"][0]["assets_total"], 2);
        assert_eq!(json["sectors"][2]["sector"], Value::Null);
        assert_eq!(json["sectors_total"], 3);
        assert_eq!(json["sectors_truncated"], false);
        assert_eq!(sectors_json(&[])["sectors"], json!([]));
    }

    #[test]
    fn a_tie_between_sectors_goes_by_name_without_accent_or_case() {
        let a = piece("AAAA3", AssetClass::BrStocks, Some("papel"), dec!(10));
        let b = piece("BBBB3", AssetClass::BrStocks, Some("Óleo"), dec!(10));
        let c = piece("CCCC3", AssetClass::BrStocks, Some("Agro"), dec!(10));
        let names: Vec<Option<String>> = sectors_of(&[&a, &b, &c])
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(
            names,
            vec![
                Some("Agro".into()),
                Some("Óleo".into()),
                Some("papel".into())
            ]
        );
        assert_eq!(by_name(Some("Energia"), Some("energia")), Ordering::Less);
        assert_eq!(by_name(None, None), Ordering::Equal);
    }

    #[test]
    fn long_lists_of_sectors_and_names_are_cut() {
        let many: Vec<Piece> = (0..SECTOR_ASSETS_MAX + 2)
            .map(|i| {
                piece(
                    &format!("RF{i:02}"),
                    AssetClass::FixedIncome,
                    None,
                    dec!(10),
                )
            })
            .collect();
        let refs: Vec<&Piece> = many.iter().collect();
        let one = sectors_json(&refs);
        let sector = &one["sectors"][0];
        assert_eq!(
            sector["assets"].as_array().unwrap().len(),
            SECTOR_ASSETS_MAX
        );
        assert_eq!(sector["assets_total"], SECTOR_ASSETS_MAX + 2);
        assert_eq!(sector["assets_truncated"], true);

        let spread: Vec<Piece> = (0..SECTORS_MAX + 5)
            .map(|i| {
                let name = format!("Setor {i:02}");
                piece(
                    &format!("S{i:02}3"),
                    AssetClass::BrStocks,
                    Some(&name),
                    dec!(10),
                )
            })
            .collect();
        let refs: Vec<&Piece> = spread.iter().collect();
        let all = sectors_json(&refs);
        assert_eq!(all["sectors"].as_array().unwrap().len(), SECTORS_MAX);
        assert_eq!(all["sectors_total"], SECTORS_MAX + 5);
        assert_eq!(all["sectors_truncated"], true);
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
    fn a_long_text_says_if_it_was_cut_after_cleaning() {
        assert_eq!(long_text(" a \n\n   b ", 3), (Some("a b".into()), false));
        assert_eq!(long_text("abcdef", 3), (Some("abc".into()), true));
        assert_eq!(long_text(" \n ", 3), (None, false));
        let mut block = json!({ "list": [1, 2, 3] });
        cut_list(&mut block, "list", 2);
        assert_eq!(
            block,
            json!({ "list": [1, 2], "list_total": 3, "list_truncated": true })
        );
        let mut nothing = json!({ "other": 1 });
        cut_list(&mut nothing, "list", 2);
        assert_eq!(nothing, json!({ "other": 1 }));
    }

    #[test]
    fn a_profile_block_that_fails_becomes_null_with_the_reason() {
        assert_eq!(block("x", Ok(Some(json!(1)))), (json!(1), Value::Null));
        assert_eq!(block("x", Ok(None)), (Value::Null, json!("not_found")));
        assert_eq!(
            block("x", Err(Refusal::failed())),
            (Value::Null, json!("unavailable"))
        );
    }

    #[test]
    fn a_us_reit_read_by_the_sec_is_a_reit() {
        use crate::domain::fundamentals::SharesBasis;
        use crate::http::fundamentals_history::{CompanyHistoryDto, HistoryDto, HistoryKind};
        let history = |reit: bool| HistoryDto {
            symbol: "XREIT".into(),
            kind: HistoryKind::Company,
            company: Some(CompanyHistoryDto {
                cvm_code: None,
                currency: "USD".into(),
                reit,
                name: "Exemplo".into(),
                template: Template::Commercial,
                holding: false,
                shares_basis: SharesBasis::CoverOfEachYear,
                current_shares: None,
                years: Vec::new(),
            }),
            fund: None,
            reason: None,
        };
        assert_eq!(
            class_after(AssetClass::IntlStocks, &history(true)),
            AssetClass::UsReits
        );
        assert_eq!(
            class_after(AssetClass::IntlStocks, &history(false)),
            AssetClass::IntlStocks
        );
        assert_eq!(
            class_after(AssetClass::UsReits, &history(false)),
            AssetClass::UsReits
        );
        assert_eq!(
            class_after(AssetClass::BrStocks, &history(true)),
            AssetClass::BrStocks
        );
    }

    #[test]
    fn the_held_result_matches_the_sec_spelling() {
        use crate::http::results::ResultsKind;
        let row = |symbol: &str| AssetResultsDto {
            asset_id: Uuid::nil(),
            symbol: symbol.into(),
            weight: None,
            kind: ResultsKind::Unsupported,
            company: None,
            fund: None,
            reason: None,
        };
        let list = [row("FORT3"), row("BRK.B")];
        assert_eq!(
            held_result(&list, Market::Us, "BRK-B").unwrap().symbol,
            "BRK.B"
        );
        assert_eq!(
            held_result(&list, Market::B3, "fort3").unwrap().symbol,
            "FORT3"
        );
        assert!(held_result(&list, Market::Us, "BRK-A").is_none());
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
        let short_view = asset_results_json(&row, false).unwrap();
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
        let full = asset_results_json(&row, true).unwrap();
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
        let f = fund_results_json(&fund).unwrap();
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
        let out = history_value(&dto, 3).unwrap();
        assert!(out.get("symbol").is_none());
        assert_eq!(out["company"]["name"], "Empresa Fictícia");
        assert_eq!(out["company"]["years_total"], 7);
        assert_eq!(out["company"]["years_truncated"], true);
        let kept: Vec<i64> = out["company"]["years"]
            .as_array()
            .unwrap()
            .iter()
            .map(|y| y["year"].as_i64().unwrap())
            .collect();
        assert_eq!(kept, vec![2023, 2024, 2025]);
        assert!(out["fund"].get("cnpj").is_none());
        assert_eq!(out["fund"]["years_truncated"], false);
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
                    via: vec!["Intermediária\nFictícia".into(); VIA_MAX + 1],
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
        let out = holding_value(&dto).unwrap();
        assert_eq!(out["kind"], "holding");
        let stake = &out["holding"]["counted"][0];
        assert_eq!(stake["via"].as_array().unwrap().len(), VIA_MAX);
        assert_eq!(stake["via"][0], "Intermediária Fictícia");
        assert_eq!(stake["via_total"], VIA_MAX + 1);
        assert_eq!(stake["via_truncated"], true);
        assert_eq!(out["holding"]["counted_total"], 1);
        assert_eq!(out["holding"]["counted_truncated"], false);
        assert_eq!(out["holding"]["outside_total"], 1);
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
        assert_eq!(holding_value(&not_holding).unwrap()["holding"], Value::Null);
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
        let out = properties_value(&dto).unwrap();
        assert_eq!(out["properties"].as_array().unwrap().len(), PROPERTIES_MAX);
        assert_eq!(out["properties_total"], PROPERTIES_MAX + 2);
        assert_eq!(out["properties_truncated"], true);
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
        use crate::domain::profile::{Classification, ListingSegment, ShareControl};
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
            listing_segment: Some(ListingSegment {
                code: "novo_mercado",
                label: "Novo Mercado".into(),
                source_text: "NOVO\nMERCADO ".repeat(40),
            }),
            registrar: RegistrarDto {
                common: None,
                preferred: None,
                same: false,
            },
            trading_since: Some("2001-01-02".into()),
            constituted_on: None,
            share_control: Some(ShareControl {
                kind: Some("private"),
                holding: false,
                source_text: "PRIVADO\t".repeat(40),
            }),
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
        assert_eq!(b3["activity_truncated"], false);
        for (block, key) in [
            ("listing_segment", "source_text"),
            ("share_control", "source_text"),
        ] {
            let cut = b3[block][key].as_str().unwrap();
            assert!(cut.chars().count() <= NAME_MAX, "{block}");
            assert!(!cut.contains('\n') && !cut.contains('\t'), "{block}");
        }
        assert_eq!(b3["listing_segment"]["code"], "novo_mercado");
        assert_eq!(b3["share_control"]["kind"], "private");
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
        assert_eq!(f["mandate_truncated"], true);
        assert_eq!(f["shares"]["count"], 1000.0);
        assert_eq!(f["duration"]["indefinite"], true);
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
        // Espaço e quebra de linha não contam: o texto limpo cabe, não cortou.
        let spaced_out = UsCompanyDto {
            description: Some(DescriptionDto {
                text: "a\n\n\n\n\n".repeat(150),
                source: "yahoo",
                language: "en",
                as_of: None,
            }),
            ..us
        };
        let u = us_company_value(&spaced_out);
        assert_eq!(u["description"]["truncated"], false);
        assert_eq!(
            u["description"]["text"].as_str().unwrap().chars().count(),
            299
        );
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
