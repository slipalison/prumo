//! O histórico de preços pelo MCP (`get_price_history`, docs/mcp.md,
//! "Histórico e simulação"): até 10 ativos, índices ou títulos, num dia exato
//! ou num período, por dia, semana ou mês, com o ajuste e a moeda pedidos,
//! as estatísticas do período e a cobertura (desde quando o ajuste é
//! confiável). A leitura é a de `crate::price_history`; as contas, do domínio
//! (`domain::price_history`, `domain::simulation`). Só leitura: nada é
//! gravado (a busca sob demanda dos EUA e da cripto guarda a série pública).

use rmcp::model::{JsonObject, Tool};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use time::{Date, Duration};

use super::inputs::number;
use super::portfolio::date_arg;
use super::tools::{args, read_only, schema, Ctx, Outcome, Refusal, ToolName};
use crate::domain::history_archive::{Coverage, TreasuryDay};
use crate::domain::income::today_in_brazil;
use crate::domain::price_history::stats::{price_stats, rate_stats, Drawdown, Extreme};
use crate::domain::price_history::{
    adjust_for_splits, check_window, daily_to_yearly, gaps, last_per_period, months_before,
    on_or_before, pays_before_maturity, rate_at, rate_index, reliability, starts_within, to_reais,
    treasury_payment_in, Adjustment, Interval, Reliability, STALE_DAYS,
};
use crate::domain::retro::Series;
use crate::domain::simulation::{total_return_levels, Payment};
use crate::price_history::{
    self, AssetData, Instrument, LoadError, ResolveError, ResolveFailure, SeriesKind,
};

/// Quantos ativos um pedido lê.
pub const MAX_ASSETS: usize = 10;
/// Pontos por ativo: o padrão e o teto.
pub const DEFAULT_POINTS: u32 = 400;
pub const MAX_POINTS: u32 = 2_000;
/// Quantos dias para trás o dia exato procura numa série mensal (o IPCA sai
/// datado no dia 1º, e o do mês só no mês seguinte).
const MONTHLY_LOOKBACK: i64 = 45;

/// O que o assistente precisa saber para ler o histórico.
pub(super) const HISTORY_NOTE: &str = "Dados guardados pelo Prumo, de fontes públicas; o Prumo \
    informa, não recomenda. Rentabilidade passada não garante a futura. As estatísticas saem \
    dos pontos diários do período (com o ajuste e a moeda pedidos), não dos pontos agregados: \
    média simples e mediana dos valores; variação anualizada só com um ano ou mais; volatilidade \
    = desvio-padrão amostral dos retornos logarítmicos entre pontos seguidos, vezes a raiz de \
    quantos pontos a série tem por ano; maior queda = do pico ao vale seguinte. Percentuais em \
    %.";

// --------------------------------------------------------------- entrada --

/// Um ativo pedido: o identificador, ou ele com o mercado.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(super) enum AssetArg {
    Text(String),
    Tagged(TaggedAsset),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TaggedAsset {
    symbol: String,
    market: Option<String>,
}

impl AssetArg {
    pub(super) fn id(&self) -> &str {
        match self {
            AssetArg::Text(id) => id,
            AssetArg::Tagged(t) => &t.symbol,
        }
    }

    pub(super) fn market(&self) -> Option<&str> {
        match self {
            AssetArg::Text(_) => None,
            AssetArg::Tagged(t) => t.market.as_deref(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryArgs {
    assets: Vec<AssetArg>,
    date: Option<String>,
    from: Option<String>,
    to: Option<String>,
    interval: Option<String>,
    max_points: Option<u32>,
    adjustment: Option<String>,
    currency: Option<String>,
}

/// A moeda pedida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Currency {
    Native,
    Brl,
}

impl Currency {
    fn parse(raw: Option<&str>) -> Result<Self, Refusal> {
        match raw.map(|r| r.trim().to_ascii_lowercase()).as_deref() {
            None | Some("" | "native") => Ok(Currency::Native),
            Some("brl") => Ok(Currency::Brl),
            Some(_) => Err(Refusal::invalid("currency é native ou BRL.")),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Currency::Native => "native",
            Currency::Brl => "BRL",
        }
    }
}

/// O dia exato ou o período.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    Day(Date),
    Window {
        from: Date,
        to: Date,
        /// O `from` veio no pedido (antes da cobertura recusa); sem ele, o
        /// período começa no primeiro dado.
        explicit_from: bool,
    },
}

/// O pedido conferido.
#[derive(Debug, Clone, Copy)]
struct Request {
    when: When,
    interval: Interval,
    max_points: u32,
    adjustment: Adjustment,
    currency: Currency,
}

fn request(a: &HistoryArgs, today: Date) -> Result<Request, Refusal> {
    let interval = match a.interval.as_deref() {
        None => Interval::Day,
        Some(raw) => Interval::parse(raw)
            .ok_or_else(|| Refusal::invalid("interval é day, week ou month."))?,
    };
    let adjustment = match a.adjustment.as_deref() {
        None => Adjustment::Splits,
        Some(raw) => Adjustment::parse(raw)
            .ok_or_else(|| Refusal::invalid("adjustment é none, splits ou total_return."))?,
    };
    let max_points = a.max_points.unwrap_or(DEFAULT_POINTS);
    if !(1..=MAX_POINTS).contains(&max_points) {
        return Err(Refusal::invalid(format!(
            "max_points vai de 1 a {MAX_POINTS}."
        )));
    }
    Ok(Request {
        when: when(a, today)?,
        interval,
        max_points,
        adjustment,
        currency: Currency::parse(a.currency.as_deref())?,
    })
}

fn when(a: &HistoryArgs, today: Date) -> Result<When, Refusal> {
    let date = date_arg("date", a.date.as_deref())?;
    let from = date_arg("from", a.from.as_deref())?;
    let to = date_arg("to", a.to.as_deref())?;
    if let Some(date) = date {
        if from.is_some() || to.is_some() {
            return Err(Refusal::invalid(
                "Mande date (um dia) ou from/to (um período), não os dois.",
            ));
        }
        check_window(date, date, today).map_err(|e| Refusal::invalid(e.message()))?;
        return Ok(When::Day(date));
    }
    let to_day = to.unwrap_or(today);
    let from_day = from.unwrap_or_else(|| months_before(to_day, 12));
    check_window(from_day, to_day, today).map_err(|e| Refusal::invalid(e.message()))?;
    Ok(When::Window {
        from: from_day,
        to: to_day,
        explicit_from: from.is_some(),
    })
}

// -------------------------------------------------------------- catálogo --

fn asset_items() -> Value {
    json!({
        "anyOf": [
            { "type": "string" },
            {
                "type": "object",
                "properties": {
                    "symbol": { "type": "string" },
                    "market": { "type": "string", "enum": ["b3", "us", "crypto", "treasury", "index"] }
                },
                "required": ["symbol"]
            }
        ]
    })
}

pub(super) const ASSET_HELP: &str = "Um identificador: código da B3 (PETR4, HGLG11, BOVA11), dos \
    EUA (MSFT), cripto com -USD (BTC-USD), a chave do título do Tesouro (TD-PRE-20320101) ou o \
    nome dele (\"Tesouro IPCA+ 2035\"), um índice (CDI, SELIC, IPCA, IBOV, IFIX, SMLL, IDIV, IBXX) \
    ou o dólar (USDBRL). Para escolher o mercado, um objeto {symbol, market} com market b3, us, \
    crypto, treasury ou index ({symbol:\"BTC\", market:\"crypto\"}: BTC sozinho é o código dos \
    EUA).";

fn history_schema() -> Value {
    let mut items = asset_items();
    items["description"] = json!(ASSET_HELP);
    json!({
        "type": "object",
        "properties": {
            "assets": { "type": "array", "minItems": 1, "maxItems": MAX_ASSETS, "items": items,
                        "description": "De 1 a 10 ativos, índices ou títulos." },
            "date": { "type": "string", "description": "Um dia exato (AAAA-MM-DD). Sem pregão ou divulgação nele, vale o anterior (price_date diz qual). Não vai com from/to." },
            "from": { "type": "string", "description": "O começo do período (AAAA-MM-DD). Padrão: 12 meses antes do fim. Antes do primeiro dado guardado (mais de 7 dias), recusa com a cobertura." },
            "to": { "type": "string", "description": "O fim do período (AAAA-MM-DD), até hoje. Padrão: hoje." },
            "interval": { "type": "string", "enum": ["day", "week", "month"],
                          "description": "day (padrão): cada pregão; week e month: o último pregão de cada semana (segunda a domingo) ou mês, nunca média." },
            "max_points": { "type": "integer", "minimum": 1, "maximum": MAX_POINTS,
                            "description": "Pontos por ativo (padrão 400, até 2000). Passou: recusa dizendo quantos pontos dariam week e month." },
            "adjustment": { "type": "string", "enum": ["none", "splits", "total_return"],
                            "description": "none: o fechamento real do dia; splits (padrão): dividido pelos desdobramentos e grupamentos depois dele (a base de cotas de hoje); total_return: índice de retorno com os proventos brutos reinvestidos na data ex, terminando no ajustado do último dia (a simulação usa o líquido). Índice, taxa, Tesouro e dólar: não se aplica (a resposta diz)." },
            "currency": { "type": "string", "enum": ["native", "BRL"],
                          "description": "native (padrão): a moeda do ativo; BRL: o preço em dólar vezes a PTAX de venda do dia." }
        },
        "required": ["assets"]
    })
}

pub(super) fn tools() -> Vec<Tool> {
    vec![Tool::new(
        ToolName::GetPriceHistory.as_str(),
        "O histórico de preços guardado no Prumo, de até 10 ativos, índices ou títulos: ação, \
         FII e ETF da B3, ação e ETF dos EUA, cripto, título do Tesouro Direto (os dois preços: \
         sell_price, o PU de venda, é o que o Tesouro paga no resgate; buy_price, o de compra), \
         CDI, Selic e IPCA (a taxa publicada e o índice acumulado, base 1 no começo), Ibovespa, \
         IFIX e o dólar (PTAX). Um dia exato (date; sem pregão, o anterior, com price_date) ou \
         um período (from/to, padrão os últimos 12 meses), por dia, semana ou mês (o último \
         pregão do período, nunca média), com ajuste por desdobramento (padrão), retorno total \
         ou nenhum, e em reais pela PTAX do dia se pedido. Sempre junto: as estatísticas do \
         período pelos pontos diários (primeiro, último, mínimo e máximo com as datas, média, \
         mediana, variação, variação anualizada, volatilidade anualizada, maior queda com as \
         datas) e a cobertura (de quando a quando, desde quando o ajuste é confiável e os \
         períodos de ajuste incerto). Data futura, antes da cobertura ou pontos demais: recusa \
         com o motivo. Só leitura. O Prumo informa, não recomenda; rentabilidade passada não \
         garante a futura.",
        schema(history_schema()),
    )
    .with_title("Histórico de preços")
    .with_annotations(read_only("Histórico de preços").open_world(true))]
}

// ------------------------------------------------------------ leitura --

/// O ativo de um identificador, ou a recusa com o motivo.
pub(super) async fn instrument(ctx: &Ctx<'_>, asset: &AssetArg) -> Result<Instrument, Refusal> {
    match price_history::resolve(ctx.store, asset.id(), asset.market()).await {
        Ok(found) => Ok(found),
        Err(ResolveFailure::Resolve(ResolveError::Invalid(m))) => Err(Refusal::invalid(m)),
        Err(ResolveFailure::Resolve(ResolveError::NotFound(m))) => {
            Err(Refusal::new("refused_not_found", m))
        }
        Err(ResolveFailure::Resolve(ResolveError::Ambiguous(m))) => {
            Err(Refusal::new("refused_ambiguous", m))
        }
        Err(ResolveFailure::Store(error)) => Err(error.into()),
    }
}

/// A série guardada, ou a recusa com o motivo.
pub(super) async fn load(
    ctx: &Ctx<'_>,
    instrument: &Instrument,
    from: Date,
    to: Date,
) -> Result<AssetData, Refusal> {
    price_history::load(ctx.store, &ctx.services.on_demand, instrument, from, to)
        .await
        .map_err(|error| match error {
            LoadError::NotFound(m) => Refusal::new("refused_not_found", m),
            LoadError::Unavailable(m) => Refusal::new("failed", m),
            LoadError::Store(error) => error.into(),
        })
}

/// A recusa de quem pede antes do que está guardado.
pub(super) fn before_coverage(data: &AssetData, coverage: &Coverage) -> Refusal {
    let why = data
        .boundary
        .as_deref()
        .map(|b| format!(" {b}"))
        .unwrap_or_default();
    Refusal::invalid(format!(
        "{} tem dado guardado de {} a {}: peça a partir de {}.{why}",
        data.instrument.symbol(),
        coverage.first,
        coverage.last,
        coverage.first
    ))
}

/// A cobertura de quem não tem nada guardado.
pub(super) fn no_coverage(data: &AssetData) -> Refusal {
    Refusal::new(
        "refused_not_found",
        format!(
            "O Prumo não tem dado guardado de {}.",
            data.instrument.symbol()
        ),
    )
}

/// Quanto o histórico de proventos e PTAX precisa voltar além do começo.
fn lookback(kind: SeriesKind) -> i64 {
    match kind {
        SeriesKind::MonthlyRate => MONTHLY_LOOKBACK,
        SeriesKind::Price | SeriesKind::Points | SeriesKind::DailyRate => STALE_DAYS,
    }
}

/// Converte para reais o que é cotado fora: o dólar pela PTAX do dia.
/// `None`: já em reais (ou não é preço).
pub(super) fn needs_conversion(data: &AssetData) -> Result<bool, Refusal> {
    match data.currency.as_deref() {
        None | Some("BRL") => Ok(false),
        Some("USD") => Ok(true),
        Some(other) => Err(Refusal::invalid(format!(
            "{} é cotado em {other}: o Prumo só converte dólar.",
            data.instrument.symbol()
        ))),
    }
}

/// A PTAX de `from` (com folga para trás) a `to`.
pub(super) async fn ptax(ctx: &Ctx<'_>, from: Date, to: Date) -> Result<Series, Refusal> {
    Ok(price_history::ptax(ctx.store, from - Duration::days(STALE_DAYS), to).await?)
}

pub(super) fn conversion_json() -> Value {
    json!({
        "from": "USD", "to": "BRL",
        "rate": "PTAX de venda do Banco Central",
        "rule": "a PTAX do dia do preço; sem PTAX no dia (feriado no Brasil), a do último dia útil antes",
    })
}

/// Sem PTAX antes de uma data.
pub(super) fn no_ptax(day: Date) -> Refusal {
    Refusal::invalid(format!(
        "Não há PTAX guardada até {day}: o dólar em reais começa em 1995. Peça a partir daí, ou \
         currency native."
    ))
}

// ------------------------------------------------------------- pontos --

/// Um ponto da resposta.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    date: Date,
    value: Decimal,
    extra: Extra,
}

#[derive(Debug, Clone, PartialEq)]
enum Extra {
    None,
    Treasury(TreasuryDay),
    Rate(Decimal),
}

/// O que o ajuste fez.
struct Applied {
    applied: &'static str,
    note: Option<&'static str>,
}

/// Os pontos diários com o ajuste pedido (o que não se aplica, diz).
fn rows_of(data: &AssetData, adjustment: Adjustment) -> (Vec<Row>, Applied) {
    let plain = |points: &Series| -> Vec<Row> {
        points
            .iter()
            .map(|(date, value)| Row {
                date: *date,
                value: *value,
                extra: Extra::None,
            })
            .collect()
    };
    match (&data.instrument, data.instrument.kind()) {
        (Instrument::Treasury(_), _) => (
            data.treasury
                .iter()
                .filter_map(|d| {
                    d.sell_price.map(|p| Row {
                        date: d.date,
                        value: p,
                        extra: Extra::Treasury(*d),
                    })
                })
                .collect(),
            not_applicable(
                "Título do Tesouro não tem desdobramento nem provento: o preço é o do dia. O \
                 título com juros semestrais (ou o Renda+ e o Educa+ na fase de pagamentos) cai \
                 em cada pagamento, que o histórico do Tesouro não traz.",
            ),
        ),
        (_, SeriesKind::DailyRate | SeriesKind::MonthlyRate) => (
            rate_index(&data.points)
                .into_iter()
                .zip(&data.points)
                .map(|((date, level), (_, rate))| Row {
                    date,
                    value: level,
                    extra: Extra::Rate(*rate),
                })
                .collect(),
            not_applicable("Taxa não tem ajuste: o índice acumulado já é o retorno."),
        ),
        (Instrument::UsdBrl, _) => (
            plain(&data.points),
            not_applicable("Câmbio não tem ajuste."),
        ),
        (_, SeriesKind::Points) => (
            plain(&data.points),
            not_applicable(
                "O índice da B3 já é de retorno total (reinveste os proventos): o ajuste não se \
                 aplica.",
            ),
        ),
        (_, SeriesKind::Price) => price_rows(data, adjustment, plain),
    }
}

fn not_applicable(note: &'static str) -> Applied {
    Applied {
        applied: "not_applicable",
        note: Some(note),
    }
}

fn price_rows(
    data: &AssetData,
    adjustment: Adjustment,
    plain: impl Fn(&Series) -> Vec<Row>,
) -> (Vec<Row>, Applied) {
    let applied = |note: Option<&'static str>| Applied {
        applied: adjustment.as_str(),
        note,
    };
    if adjustment == Adjustment::None {
        return (plain(&data.points), applied(None));
    }
    let note = (adjustment == Adjustment::TotalReturn && !data.instrument.pays_dividends())
        .then_some("Não paga provento: o retorno total é o preço ajustado.");
    (plain(&adjusted_prices(data, adjustment)), applied(note))
}

/// O preço ajustado, sempre na base de cotas de hoje: o ajustado de um dia é
/// o fechamento real dividido pelos desdobramentos e grupamentos depois
/// dele; o retorno total termina no ajustado do último dia e, para trás,
/// desconta os proventos brutos reinvestidos.
fn adjusted_prices(data: &AssetData, adjustment: Adjustment) -> Series {
    let last_day = data.points.last().map(|(d, _)| *d);
    if let (Some(source), Some(last_day)) = (&data.adjusted, last_day) {
        // A fonte (o histórico da B3) ancora no último pregão do período:
        // leva à base de hoje pelos desdobramentos depois dele.
        let later: Decimal = data
            .splits
            .iter()
            .filter(|(d, f)| *d > last_day && *f > Decimal::ZERO)
            .map(|(_, f)| *f)
            .product();
        let series = match adjustment {
            Adjustment::TotalReturn => &source.total_return,
            Adjustment::None | Adjustment::Splits => &source.splits,
        };
        return series
            .iter()
            .map(|(d, v)| (*d, (v / later).round_dp(8)))
            .collect();
    }
    let points = data.trading_points();
    let splits_only = adjust_for_splits(&points, &data.splits);
    if adjustment != Adjustment::TotalReturn {
        return splits_only;
    }
    let Some(&(_, last)) = splits_only.last() else {
        return Vec::new();
    };
    let gross: Vec<Payment> = data
        .payments
        .iter()
        .map(|p| Payment { net: p.gross, ..*p })
        .collect();
    total_return_levels(&points, &data.splits, &gross, last)
}

/// O valor (e o PU, no Tesouro) em reais.
fn rows_in_reais(rows: Vec<Row>, fx: &Series) -> Result<Vec<Row>, Date> {
    let values: Series = rows.iter().map(|r| (r.date, r.value)).collect();
    let converted = to_reais(&values, fx)?;
    Ok(rows
        .into_iter()
        .zip(converted)
        .map(|(row, (_, value))| Row { value, ..row })
        .collect())
}

// ------------------------------------------------------------ resposta --

pub(super) fn day(date: Date) -> Value {
    json!(date.to_string())
}

/// Uma fração em % (4 casas).
pub(super) fn percent(fraction: Decimal) -> Value {
    number((fraction * Decimal::ONE_HUNDRED).round_dp(4))
}

/// Uma fração `f64` em % (4 casas); `None` vira `null`.
pub(super) fn percent_f(fraction: Option<f64>) -> Value {
    fraction
        .filter(|f| f.is_finite())
        .map_or(Value::Null, |f| json!((f * 1_000_000.0).round() / 10_000.0))
}

fn extreme(e: &Extreme) -> Value {
    json!({ "date": day(e.date), "value": number(e.value.round_dp(8)) })
}

pub(super) fn drawdown(d: Option<Drawdown>) -> Value {
    d.map_or(Value::Null, |d| {
        json!({
            "peak": extreme(&d.peak),
            "trough": extreme(&d.trough),
            "percent": percent(d.fraction),
            "recovered_on": d.recovered_on.map_or(Value::Null, day),
        })
    })
}

/// As estatísticas da série diária da resposta.
fn stats_json(data: &AssetData, rows: &[Row]) -> Value {
    let per_year = match data.instrument.kind() {
        SeriesKind::DailyRate => Some((252.0, "252 dias úteis")),
        SeriesKind::MonthlyRate => Some((12.0, "12 meses")),
        SeriesKind::Price | SeriesKind::Points => None,
    };
    if let Some((per_year, basis)) = per_year {
        let Some(s) = rate_stats(&data.points, per_year) else {
            return Value::Null;
        };
        return json!({
            "basis": "as taxas publicadas no período, em %",
            "first": extreme(&s.first), "last": extreme(&s.last),
            "min": extreme(&s.min), "max": extreme(&s.max),
            "mean": number(s.mean), "median": number(s.median),
            "period_rate_percent": percent(s.accumulated),
            "annualized_rate_percent": percent_f(s.annualized),
            "annualized_basis": basis,
            "observations": s.observations,
            "index_last": rows.last().map_or(Value::Null, |r| number(r.value)),
        });
    }
    let values: Series = rows.iter().map(|r| (r.date, r.value)).collect();
    let Some(s) = price_stats(&values) else {
        return Value::Null;
    };
    json!({
        "basis": "os valores diários do período, com o ajuste e a moeda da resposta",
        "first": extreme(&s.first), "last": extreme(&s.last),
        "min": extreme(&s.min), "max": extreme(&s.max),
        "mean": number(s.mean), "median": number(s.median),
        "change_percent": percent(s.change),
        "annualized_percent": percent_f(s.annualized),
        "annualized_note": s.annualized.is_none().then_some("menos de um ano: não se anualiza"),
        "volatility_annual_percent": percent_f(s.volatility),
        "max_drawdown": drawdown(s.max_drawdown),
        "points": s.points,
    })
}

pub(super) fn coverage_json(coverage: &Coverage, adjustment: &str, r: &Reliability) -> Value {
    let uncertain: Vec<Value> = r
        .uncertain
        .iter()
        .map(|u| json!({ "from": day(u.from), "to": day(u.to), "reason": u.reason }))
        .collect();
    json!({
        "first": day(coverage.first),
        "last": day(coverage.last),
        "days": coverage.days,
        "adjustment": adjustment,
        "reliable_from": r.reliable_from.map_or(Value::Null, day),
        "uncertain": uncertain,
    })
}

/// A confiabilidade do ajuste aplicado.
pub(super) fn reliability_of(data: &AssetData, coverage: &Coverage, applied: &str) -> Reliability {
    let adjustment = Adjustment::parse(applied).unwrap_or(Adjustment::None);
    reliability(adjustment, coverage.first, coverage.last, &data.known)
}

fn point_json(row: &Row) -> Value {
    let mut point = json!({ "date": day(row.date), "value": number(row.value) });
    match &row.extra {
        Extra::None => {}
        Extra::Treasury(d) => {
            point["sell_price"] = number_or_null(d.sell_price);
            point["buy_price"] = number_or_null(d.buy_price);
            point["sell_rate"] = number_or_null(d.sell_rate);
            point["buy_rate"] = number_or_null(d.buy_rate);
        }
        Extra::Rate(rate) => point["rate"] = number(*rate),
    }
    point
}

fn number_or_null(value: Option<Decimal>) -> Value {
    value.map_or(Value::Null, number)
}

fn fields_json(data: &AssetData) -> Value {
    match (&data.instrument, data.instrument.kind()) {
        (Instrument::Treasury(_), _) => json!({
            "value": "o PU de venda do dia (sell_price)",
            "sell_price": "PU de venda: o que o Tesouro paga no resgate (o valor do título na carteira)",
            "buy_price": "PU de compra: o que se paga para comprar o título (null: fora de venda no dia)",
            "sell_rate": "a taxa de venda da manhã, % ao ano",
            "buy_rate": "a taxa de compra da manhã, % ao ano",
        }),
        (_, SeriesKind::DailyRate | SeriesKind::MonthlyRate) => json!({
            "value": "o índice acumulado, base 1 no primeiro dado do período: a taxa de cada data rende até a seguinte (como 1 aplicado no primeiro dia)",
            "rate": "a taxa publicada da data (CDI e Selic: % ao dia; IPCA: % no mês, datado no dia 1º)",
            "period_change_percent": "week e month: a variação do índice desde o ponto anterior (no primeiro, desde a base 1)",
        }),
        (_, SeriesKind::Points) => json!({ "value": "o fechamento do índice, em pontos" }),
        (_, SeriesKind::Price) => {
            json!({ "value": "o fechamento do dia, com o ajuste e a moeda da resposta" })
        }
    }
}

fn series_text(kind: SeriesKind) -> &'static str {
    match kind {
        SeriesKind::Price => "price",
        SeriesKind::Points => "points",
        SeriesKind::DailyRate | SeriesKind::MonthlyRate => "rate_index",
    }
}

fn head(id: &str, data: &AssetData, currency: Option<&str>) -> Map<String, Value> {
    let mut head = Map::new();
    head.insert("id".into(), json!(id));
    head.insert("symbol".into(), json!(data.instrument.symbol()));
    head.insert("market".into(), json!(data.instrument.market_text()));
    head.insert("name".into(), json!(data.name));
    if let Some(listing) = &data.listing {
        head.insert("isin".into(), json!(listing.isin));
        head.insert("kind".into(), json!(listing.kind));
    }
    head.insert("series".into(), json!(series_text(data.instrument.kind())));
    head.insert("currency".into(), json!(currency));
    head.insert("source".into(), json!(data.source));
    head
}

fn adjustment_json(requested: Adjustment, applied: &Applied) -> Value {
    json!({
        "requested": requested.as_str(),
        "applied": applied.applied,
        "note": applied.note,
    })
}

// ----------------------------------------------------------- dia exato --

async fn day_asset(
    ctx: &Ctx<'_>,
    req: &Request,
    asset: &AssetArg,
    instrument: &Instrument,
    date: Date,
) -> Result<Value, Refusal> {
    let data = load(
        ctx,
        instrument,
        date - Duration::days(lookback(instrument.kind())),
        date,
    )
    .await?;
    let symbol = instrument.symbol();
    let Some(coverage) = data.coverage else {
        return Err(no_coverage(&data));
    };
    if date < coverage.first {
        return Err(before_coverage(&data, &coverage));
    }
    let (rows, applied) = rows_of(&data, single_day(req.adjustment));
    let Some(row) = on_or_before(&rows, date, |r| r.date).cloned() else {
        return Err(Refusal::invalid(format!(
            "{symbol} não tem dado perto de {date}: o guardado vai de {} a {}.",
            coverage.first, coverage.last
        )));
    };
    let mut warnings: Vec<String> = Vec::new();
    if row.date != date {
        warnings.push(format!(
            "Sem pregão ou divulgação em {date}: vale o de {} (price_date).",
            row.date
        ));
    }
    if req.adjustment == Adjustment::TotalReturn && applied.applied == "splits" {
        warnings.push(
            "Retorno total precisa de um período: no dia exato vale o ajuste por desdobramento."
                .to_owned(),
        );
    }
    let (row, currency, conversion) = day_currency(ctx, req, &data, row).await?;
    let mut out = head(asset.id(), &data, currency.as_deref());
    out.insert("date".into(), day(date));
    out.insert("price_date".into(), day(row.date));
    let point = point_json(&row);
    if let Some(fields) = point.as_object() {
        for (key, value) in fields.iter().filter(|(k, _)| k.as_str() != "date") {
            out.insert(key.clone(), value.clone());
        }
    }
    if let (Extra::Rate(rate), SeriesKind::DailyRate) = (&row.extra, instrument.kind()) {
        let yearly = daily_to_yearly(*rate).map(|p| (p * 10_000.0).round() / 10_000.0);
        out.insert("rate_per_year_percent".into(), json!(yearly));
    }
    out.insert("fields".into(), fields_json(&data));
    out.insert(
        "adjustment".into(),
        adjustment_json(req.adjustment, &applied),
    );
    out.insert("conversion".into(), conversion);
    let r = reliability_of(&data, &coverage, applied.applied);
    out.insert(
        "coverage".into(),
        coverage_json(&coverage, applied.applied, &r),
    );
    out.insert("warnings".into(), json!(warnings));
    out.insert("notes".into(), json!(data.notes));
    Ok(Value::Object(out))
}

/// No dia exato, o retorno total vira o ajuste por desdobramento.
fn single_day(adjustment: Adjustment) -> Adjustment {
    match adjustment {
        Adjustment::TotalReturn => Adjustment::Splits,
        other => other,
    }
}

async fn day_currency(
    ctx: &Ctx<'_>,
    req: &Request,
    data: &AssetData,
    row: Row,
) -> Result<(Row, Option<String>, Value), Refusal> {
    if req.currency == Currency::Native || !needs_conversion(data)? {
        return Ok((row, data.currency.clone(), Value::Null));
    }
    let fx = ptax(ctx, row.date, row.date).await?;
    let rate = rate_at(&fx, row.date).ok_or_else(|| no_ptax(row.date))?;
    let value = (row.value * rate).round_dp(8);
    Ok((
        Row { value, ..row },
        Some("BRL".to_owned()),
        conversion_json(),
    ))
}

// ------------------------------------------------------------- período --

/// Um ativo do período pronto para a resposta.
struct Prepared {
    head: Map<String, Value>,
    daily: Vec<Row>,
    points: Vec<Row>,
    stats: Value,
}

async fn window_asset(
    ctx: &Ctx<'_>,
    req: &Request,
    asset: &AssetArg,
    instrument: &Instrument,
    (from, to, explicit_from): (Date, Date, bool),
) -> Result<Prepared, Refusal> {
    let data = load(ctx, instrument, from, to).await?;
    let Some(coverage) = data.coverage else {
        return Err(no_coverage(&data));
    };
    let symbol = instrument.symbol();
    if explicit_from && !starts_within(from, coverage.first) {
        return Err(before_coverage(&data, &coverage));
    }
    if data.points.is_empty() {
        return Err(Refusal::invalid(format!(
            "{symbol} não tem dado de {from} a {to}: o guardado vai de {} a {}.",
            coverage.first, coverage.last
        )));
    }
    let (rows, applied) = rows_of(&data, req.adjustment);
    let (daily, currency, conversion) = window_currency(ctx, req, &data, rows).await?;
    let warnings = window_warnings(&data, &coverage, (from, to, explicit_from));
    let points = last_per_period(daily.clone(), req.interval, |r| r.date);
    let stats = stats_json(&data, &daily);
    let mut head = head(asset.id(), &data, currency.as_deref());
    head.insert("fields".into(), fields_json(&data));
    head.insert(
        "adjustment".into(),
        adjustment_json(req.adjustment, &applied),
    );
    head.insert("conversion".into(), conversion);
    let r = reliability_of(&data, &coverage, applied.applied);
    head.insert(
        "coverage".into(),
        coverage_json(&coverage, applied.applied, &r),
    );
    head.insert("warnings".into(), json!(warnings));
    head.insert("notes".into(), json!(data.notes));
    Ok(Prepared {
        head,
        daily,
        points,
        stats,
    })
}

async fn window_currency(
    ctx: &Ctx<'_>,
    req: &Request,
    data: &AssetData,
    rows: Vec<Row>,
) -> Result<(Vec<Row>, Option<String>, Value), Refusal> {
    if req.currency == Currency::Native || !needs_conversion(data)? {
        return Ok((rows, data.currency.clone(), Value::Null));
    }
    let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
        return Ok((rows, Some("BRL".to_owned()), conversion_json()));
    };
    let fx = ptax(ctx, first.date, last.date).await?;
    let rows = rows_in_reais(rows, &fx).map_err(no_ptax)?;
    Ok((rows, Some("BRL".to_owned()), conversion_json()))
}

/// Os avisos do período: começo cortado no primeiro dado, fim antes do
/// pedido, buracos, e o título que paga antes do vencimento.
pub(super) fn window_warnings(
    data: &AssetData,
    coverage: &Coverage,
    (from, to, explicit_from): (Date, Date, bool),
) -> Vec<String> {
    let mut warnings: Vec<String> = Vec::new();
    if let Some(boundary) = &data.boundary {
        warnings.push(boundary.clone());
    }
    let suspect: Vec<String> = data
        .suspect
        .iter()
        .filter(|d| **d >= from && **d <= to)
        .map(Date::to_string)
        .collect();
    if !suspect.is_empty() {
        warnings.push(format!(
            "Fechamento suspeito (salta e volta) em {}: fica fora dos preços ajustados e da \
             simulação; o preço real (adjustment none) o mostra como a B3 publicou.",
            suspect.join(", ")
        ));
    }
    let first = data.points.first().map(|(d, _)| *d);
    let last = data.points.last().map(|(d, _)| *d);
    if let Some(first) = first.filter(|f| !explicit_from && !starts_within(from, *f)) {
        warnings.push(format!(
            "O período pedido começa em {from}, antes do primeiro dado guardado: começa em {first}."
        ));
    }
    let slack = lookback(data.instrument.kind());
    if let Some(last) = last.filter(|l| *l + Duration::days(slack) < to) {
        warnings.push(format!(
            "Dado só até {last} (o guardado vai até {}).",
            coverage.last
        ));
    }
    let dates: Vec<Date> = data.points.iter().map(|(d, _)| *d).collect();
    for (gap_from, gap_to) in gaps(&dates, slack) {
        warnings.push(format!("Sem dado de {gap_from} a {gap_to}."));
    }
    if let Instrument::Treasury(bond) = &data.instrument {
        if let Some(paid) = pays_before_maturity(bond.kind)
            .then(|| treasury_payment_in(bond, from, to))
            .flatten()
        {
            warnings.push(format!(
                "{} paga antes do vencimento (o primeiro pagamento no período em {paid}): o PU \
                 cai em cada pagamento, e o histórico do Tesouro não traz o que foi pago. A \
                 variação pelo preço não conta esses pagamentos.",
                bond.name()
            ));
        }
    }
    warnings
}

/// Os pontos da resposta; nas taxas agregadas por semana ou mês, com a
/// variação do índice desde o ponto anterior.
fn points_json(kind: SeriesKind, points: &[Row], interval: Interval) -> Vec<Value> {
    let rate = matches!(kind, SeriesKind::DailyRate | SeriesKind::MonthlyRate);
    let mut previous = Decimal::ONE;
    points
        .iter()
        .map(|row| {
            let mut point = point_json(row);
            if rate && interval != Interval::Day && previous > Decimal::ZERO {
                // O nível de um dia ainda não tem a taxa dele: a variação até
                // o fim do período soma a do último dia.
                let end = match row.extra {
                    Extra::Rate(r) => row.value * (Decimal::ONE + r / Decimal::ONE_HUNDRED),
                    _ => row.value,
                };
                point["period_change_percent"] = percent(end / previous - Decimal::ONE);
                previous = end;
            }
            point
        })
        .collect()
}

/// Passou do teto: quantos pontos cada intervalo daria.
fn too_many(name: &str, daily: &[Row], count: usize) -> String {
    let weeks = last_per_period(daily.to_vec(), Interval::Week, |r| r.date).len();
    let months = last_per_period(daily.to_vec(), Interval::Month, |r| r.date).len();
    format!("{name} daria {count} pontos (semanal: {weeks}; mensal: {months})")
}

// ------------------------------------------------------------- a ferramenta --

pub(super) async fn get_price_history(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: HistoryArgs = args(arguments)?;
    if a.assets.is_empty() || a.assets.len() > MAX_ASSETS {
        return Err(Refusal::invalid(format!(
            "Mande de 1 a {MAX_ASSETS} ativos em assets."
        )));
    }
    let today = today_in_brazil(ctx.now);
    let req = request(&a, today)?;
    let mut instruments: Vec<Instrument> = Vec::with_capacity(a.assets.len());
    for asset in &a.assets {
        instruments.push(instrument(ctx, asset).await?);
    }
    let assets = match req.when {
        When::Day(date) => {
            let mut out: Vec<Value> = Vec::new();
            for (asset, instrument) in a.assets.iter().zip(&instruments) {
                out.push(day_asset(ctx, &req, asset, instrument, date).await?);
            }
            out
        }
        When::Window {
            from,
            to,
            explicit_from,
        } => {
            window(
                ctx,
                &req,
                &a.assets,
                &instruments,
                (from, to, explicit_from),
            )
            .await?
        }
    };
    let mut outcome = Outcome::ok(json!({
        "request": request_json(&req),
        "assets": assets,
        "note": HISTORY_NOTE,
    }));
    if let [only] = instruments.as_slice() {
        outcome.market = Some(only.market_text().to_owned());
        outcome.symbol = Some(only.symbol());
    }
    outcome.count = u32::try_from(instruments.len()).ok();
    Ok(outcome)
}

async fn window(
    ctx: &Ctx<'_>,
    req: &Request,
    assets: &[AssetArg],
    instruments: &[Instrument],
    span: (Date, Date, bool),
) -> Result<Vec<Value>, Refusal> {
    let mut prepared: Vec<Prepared> = Vec::with_capacity(assets.len());
    for (asset, instrument) in assets.iter().zip(instruments) {
        prepared.push(window_asset(ctx, req, asset, instrument, span).await?);
    }
    let over: Vec<String> = prepared
        .iter()
        .zip(instruments)
        .filter(|(p, _)| p.points.len() > req.max_points as usize)
        .map(|(p, i)| too_many(&i.symbol(), &p.daily, p.points.len()))
        .collect();
    if !over.is_empty() {
        return Err(Refusal::invalid(format!(
            "Pontos demais para max_points {}: {}. Peça interval week ou month, um período \
             menor, ou max_points maior (até {MAX_POINTS}).",
            req.max_points,
            over.join("; ")
        )));
    }
    Ok(prepared
        .into_iter()
        .zip(instruments)
        .map(|(p, instrument)| {
            let mut head = p.head;
            head.insert(
                "points".into(),
                json!(points_json(instrument.kind(), &p.points, req.interval)),
            );
            head.insert("stats".into(), p.stats);
            Value::Object(head)
        })
        .collect())
}

fn request_json(req: &Request) -> Value {
    let (date, from, to) = match req.when {
        When::Day(date) => (Some(date), None, None),
        When::Window { from, to, .. } => (None, Some(from), Some(to)),
    };
    json!({
        "date": date.map(|d| d.to_string()),
        "from": from.map(|d| d.to_string()),
        "to": to.map(|d| d.to_string()),
        "interval": req.interval.as_str(),
        "interval_rule": req.interval.rule(),
        "max_points": req.max_points,
        "adjustment": req.adjustment.as_str(),
        "currency": req.currency.as_str(),
    })
}
