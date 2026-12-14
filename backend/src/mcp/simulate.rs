//! A simulação de aportes pelo MCP (`simulate`, docs/mcp.md, "Histórico e
//! simulação"): quanto teria rendido aportar num ativo, num índice, num título
//! do Tesouro ou numa renda fixa pelo indexador, de uma data até hoje (ou até
//! outra), com o inicial e o mensal pedidos, e os mesmos aportes, nas mesmas
//! datas, em até 4 outros para comparar. As contas são de
//! `domain::simulation`; a leitura, de `crate::price_history`. Só leitura.

use rmcp::model::{JsonObject, Tool};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use time::Date;

use super::history::{
    before_coverage, conversion_json, day, instrument, load, needs_conversion, no_coverage,
    no_ptax, percent, percent_f, ptax, window_warnings, AssetArg, ASSET_HELP,
};
use super::inputs::{number, optional_decimal};
use super::portfolio::date_arg;
use super::tools::{args, read_only, schema, Ctx, Outcome, Refusal, ToolName};
use crate::domain::history_archive::Coverage;
use crate::domain::income::today_in_brazil;
use crate::domain::price_history::{
    check_window, gaps, month_start, pays_before_maturity, rate_at, reliability, starts_within,
    treasury_payment_in, Adjustment, Known, STALE_DAYS,
};
use crate::domain::simulation::fixed_income::{factors, levels, Indexer};
use crate::domain::simulation::{schedule, simulate, Holding, Plan, Simulated, Step};
use crate::history::IndexCode;
use crate::price_history::{self, AssetData, Instrument};

/// Quantos outros ativos a comparação aceita.
pub const MAX_COMPARE: usize = 4;
/// O teto de cada aporte (R$ 1 bilhão): acima disso, é engano de digitação.
const MAX_AMOUNT: Decimal = Decimal::from_parts(1_000_000_000, 0, 0, false, 0);

/// As premissas, na resposta e na descrição da ferramenta.
const PREMISES: [&str; 9] = [
    "Preço de fechamento do dia (o Tesouro: compra pelo PU de compra, valor pelo PU de venda, o que o Tesouro paga no resgate).",
    "Aporte no dia do mês pedido; sem pregão nele, no pregão seguinte. O mesmo aporte, nas mesmas datas, em cada ativo comparado.",
    "whole_units: cota inteira na B3 e nos EUA, título em centésimos, cripto em fração; a sobra fica em caixa e entra na compra seguinte, como a fração que um grupamento ou uma bonificação deixa (o leilão de frações da B3, pelo fechamento do dia). Sem whole_units, fração (8 casas).",
    "Proventos líquidos do IR retido na fonte pela regra da Renda do Prumo: JCP com 15% (17,5% desde 2026); dividendo da B3 inteiro; dos EUA, 30% retidos lá. Pelo Yahoo, o JCP da B3 vem somado ao dividendo, sem o IR.",
    "Provento entra na data ex (nenhuma fonte de hoje traz a data de pagamento do histórico) e, com reinvest_dividends, compra no mesmo pregão; sem reinvestir, fica em caixa parado.",
    "Ativo em dólar: compra e valor em reais pela PTAX de venda do dia (sem PTAX no dia, a do último dia útil antes).",
    "Sem corretagem, custódia, emolumentos, IR sobre o ganho, come-cotas nem câmbio além da PTAX.",
    "Renda fixa pelo indexador: só a conta da taxa (CDI e Selic de cada dia útil, IPCA do mês espalhado pelos dias úteis dele, prefixado em 252 dias úteis), sem IR, IOF, FGC, carência nem marcação a mercado.",
    "Rentabilidade passada não garante a futura. O Prumo informa, não recomenda.",
];

// --------------------------------------------------------------- entrada --

/// Renda fixa pelo indexador.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct FixedIncomeArg {
    indexer: String,
    #[serde(default, deserialize_with = "optional_decimal")]
    rate_percent: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    spread: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    rate: Option<Decimal>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum SimAsset {
    FixedIncome(FixedIncomeArg),
    Listed(AssetArg),
}

impl SimAsset {
    fn id(&self) -> String {
        match self {
            SimAsset::FixedIncome(f) => f.indexer.trim().to_ascii_uppercase(),
            SimAsset::Listed(a) => a.id().to_owned(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SimulateArgs {
    asset: SimAsset,
    from: String,
    to: Option<String>,
    #[serde(default, deserialize_with = "optional_decimal")]
    initial: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    monthly: Option<Decimal>,
    day_of_month: Option<u8>,
    reinvest_dividends: Option<bool>,
    whole_units: Option<bool>,
    #[serde(default)]
    compare_with: Vec<SimAsset>,
}

/// O que simular.
#[derive(Debug, Clone, PartialEq)]
enum Target {
    Listed(Instrument),
    FixedIncome(Indexer),
}

fn indexer(arg: &FixedIncomeArg) -> Result<Indexer, Refusal> {
    let positive = |name: &str, value: Option<Decimal>| -> Result<Decimal, Refusal> {
        value
            .filter(|v| *v >= Decimal::ZERO && *v <= Decimal::ONE_THOUSAND)
            .ok_or_else(|| Refusal::invalid(format!("{name} vai de 0 a 1000 (em %).")))
    };
    match arg.indexer.trim().to_ascii_uppercase().as_str() {
        "CDI" => Ok(Indexer::Cdi {
            percent: positive(
                "rate_percent",
                arg.rate_percent.or(Some(Decimal::ONE_HUNDRED)),
            )?,
        }),
        "SELIC" => Ok(Indexer::Selic),
        "IPCA" => Ok(Indexer::Ipca {
            spread: positive("spread", arg.spread.or(Some(Decimal::ZERO)))?,
        }),
        "PRE" | "PREFIXADO" => Ok(Indexer::Pre {
            rate: positive("rate", arg.rate)?,
        }),
        other => Err(Refusal::invalid(format!(
            "indexer {other} não existe: CDI (com rate_percent, % do CDI), SELIC, IPCA (com \
             spread, % ao ano) ou PRE (com rate, % ao ano)."
        ))),
    }
}

async fn target(ctx: &Ctx<'_>, asset: &SimAsset) -> Result<Target, Refusal> {
    match asset {
        SimAsset::FixedIncome(arg) => Ok(Target::FixedIncome(indexer(arg)?)),
        SimAsset::Listed(arg) => match instrument(ctx, arg).await? {
            // A taxa sozinha é a renda fixa que rende 100% dela.
            Instrument::Index(IndexCode::Cdi) => Ok(Target::FixedIncome(Indexer::Cdi {
                percent: Decimal::ONE_HUNDRED,
            })),
            Instrument::Index(IndexCode::Selic) => Ok(Target::FixedIncome(Indexer::Selic)),
            Instrument::Index(IndexCode::Ipca) => Ok(Target::FixedIncome(Indexer::Ipca {
                spread: Decimal::ZERO,
            })),
            other => Ok(Target::Listed(other)),
        },
    }
}

/// O pedido conferido.
#[derive(Debug, Clone, Copy)]
struct Request {
    plan: Plan,
    whole_units: bool,
}

fn request(a: &SimulateArgs, today: Date) -> Result<Request, Refusal> {
    let from = date_arg("from", Some(&a.from))?
        .ok_or_else(|| Refusal::invalid("from (AAAA-MM-DD) é obrigatório."))?;
    let to = date_arg("to", a.to.as_deref())?.unwrap_or(today);
    check_window(from, to, today).map_err(|e| Refusal::invalid(e.message()))?;
    let initial = a.initial.unwrap_or(Decimal::ZERO);
    let monthly = a.monthly.unwrap_or(Decimal::ZERO);
    let valid = |v: Decimal| v >= Decimal::ZERO && v <= MAX_AMOUNT;
    if !valid(initial) || !valid(monthly) {
        return Err(Refusal::invalid(
            "initial e monthly vão de 0 a 1.000.000.000 (reais).",
        ));
    }
    if initial.is_zero() && monthly.is_zero() {
        return Err(Refusal::invalid(
            "Mande initial (o aporte inicial) ou monthly (o aporte mensal), em reais.",
        ));
    }
    let day_of_month = a.day_of_month.unwrap_or(1);
    if !(1..=31).contains(&day_of_month) {
        return Err(Refusal::invalid("day_of_month vai de 1 a 31."));
    }
    Ok(Request {
        plan: Plan {
            from,
            to,
            initial: initial.round_dp(2),
            monthly: monthly.round_dp(2),
            day_of_month,
            reinvest: a.reinvest_dividends.unwrap_or(true),
        },
        whole_units: a.whole_units.unwrap_or(true),
    })
}

// -------------------------------------------------------------- catálogo --

fn asset_schema(description: &str) -> Value {
    json!({
        "description": description,
        "anyOf": [
            { "type": "string" },
            {
                "type": "object",
                "properties": {
                    "symbol": { "type": "string" },
                    "market": { "type": "string", "enum": ["b3", "us", "crypto", "treasury", "index"] }
                },
                "required": ["symbol"]
            },
            {
                "type": "object",
                "properties": {
                    "indexer": { "type": "string", "enum": ["CDI", "SELIC", "IPCA", "PRE"] },
                    "rate_percent": { "type": "number", "description": "CDI: o percentual do CDI (110 = 110% do CDI; padrão 100)." },
                    "spread": { "type": "number", "description": "IPCA: a taxa real, % ao ano (6 = IPCA + 6%; padrão 0)." },
                    "rate": { "type": "number", "description": "PRE: a taxa, % ao ano (obrigatória)." }
                },
                "required": ["indexer"]
            }
        ]
    })
}

fn simulate_schema() -> Value {
    let asset_help = format!(
        "{ASSET_HELP} CDI, SELIC e IPCA sozinhos são a renda fixa a 100% do CDI, a Selic e o \
         IPCA + 0%. Renda fixa com taxa: {{indexer: \"CDI\", rate_percent: 110}}, \
         {{indexer: \"IPCA\", spread: 6}}, {{indexer: \"PRE\", rate: 12}} ou {{indexer: \"SELIC\"}}."
    );
    json!({
        "type": "object",
        "properties": {
            "asset": asset_schema(&asset_help),
            "from": { "type": "string", "description": "O primeiro dia (AAAA-MM-DD), o do aporte inicial. Até 35 anos antes do fim." },
            "to": { "type": "string", "description": "O último dia (AAAA-MM-DD), até hoje. Padrão: hoje." },
            "initial": { "type": "number", "description": "O aporte inicial em reais, em from (padrão 0)." },
            "monthly": { "type": "number", "description": "O aporte mensal em reais (padrão 0), todo mês no day_of_month, de from a to." },
            "day_of_month": { "type": "integer", "minimum": 1, "maximum": 31, "description": "O dia do aporte mensal (padrão 1; 31 em fevereiro é o último dia). Sem pregão, o pregão seguinte." },
            "reinvest_dividends": { "type": "boolean", "description": "Reinvestir os proventos líquidos (padrão true); false: ficam em caixa, somados ao valor." },
            "whole_units": { "type": "boolean", "description": "Comprar na unidade do mercado (padrão true: cota inteira na B3 e nos EUA, título em centésimos, cripto em fração), com a sobra indo para a compra seguinte; false: fração." },
            "compare_with": { "type": "array", "maxItems": MAX_COMPARE, "items": asset_schema("Outro ativo, índice, título ou renda fixa, no mesmo formato de asset."),
                              "description": "Até 4 outros, com os mesmos aportes nas mesmas datas." }
        },
        "required": ["asset", "from"]
    })
}

pub(super) fn tools() -> Vec<Tool> {
    let premises = PREMISES.join(" ");
    vec![Tool::new(
        ToolName::Simulate.as_str(),
        format!(
            "Quanto teria rendido aportar num ativo da B3 ou dos EUA, cripto, título do Tesouro \
             Direto, índice (Ibovespa, IFIX, dólar) ou renda fixa pelo indexador (CDI, Selic, \
             IPCA + taxa, prefixado), de from até to (padrão hoje), com o aporte inicial e o \
             mensal pedidos, e os mesmos aportes, nas mesmas datas, em até 4 outros para \
             comparar (compare_with). Devolve, de cada um: o total investido, o valor final, o \
             ganho em reais, o retorno total, a TIR ao ano (pelo dinheiro), o retorno pelo \
             tempo (da cota) e ao ano, a maior queda com as datas, os proventos recebidos, a \
             sobra em caixa, quantas compras, o ano a ano (valor no fim do ano, investido e \
             proventos no ano) e a cobertura (ajuste incerto, dias sem preço). Premissas: \
             {premises} Até 35 anos; antes do primeiro dado guardado, recusa com a cobertura. \
             Só leitura."
        ),
        schema(simulate_schema()),
    )
    .with_title("Simular aportes")
    .with_annotations(read_only("Simular aportes").open_world(true))]
}

// ------------------------------------------------------------- execução --

/// Um resultado pronto.
struct Run {
    head: Map<String, Value>,
    result: Simulated,
    coverage: Value,
    warnings: Vec<String>,
}

pub(super) async fn simulate_tool(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: SimulateArgs = args(arguments)?;
    if a.compare_with.len() > MAX_COMPARE {
        return Err(Refusal::invalid(format!(
            "compare_with aceita até {MAX_COMPARE} outros."
        )));
    }
    let today = today_in_brazil(ctx.now);
    let req = request(&a, today)?;
    let scheduled = schedule(&req.plan);
    let assets: Vec<&SimAsset> = std::iter::once(&a.asset).chain(&a.compare_with).collect();
    let mut targets: Vec<Target> = Vec::with_capacity(assets.len());
    for asset in &assets {
        targets.push(target(ctx, asset).await?);
    }
    let mut results: Vec<Value> = Vec::with_capacity(targets.len());
    for (asset, target) in assets.iter().zip(&targets) {
        let run = match target {
            Target::Listed(instrument) => {
                listed(ctx, &req, &scheduled, &asset.id(), instrument).await?
            }
            Target::FixedIncome(indexer) => {
                fixed_income(ctx, &req, &scheduled, &asset.id(), *indexer).await?
            }
        };
        results.push(run_json(run));
    }
    let mut outcome = Outcome::ok(json!({
        "request": request_json(&req),
        "contributions_scheduled": scheduled.len(),
        "results": results,
        "premises": PREMISES,
    }));
    if let [Target::Listed(only)] = targets.as_slice() {
        outcome.market = Some(only.market_text().to_owned());
        outcome.symbol = Some(only.symbol());
    }
    outcome.count = u32::try_from(targets.len()).ok();
    Ok(outcome)
}

async fn listed(
    ctx: &Ctx<'_>,
    req: &Request,
    scheduled: &[(Date, Decimal)],
    id: &str,
    instrument: &Instrument,
) -> Result<Run, Refusal> {
    let (from, to) = (req.plan.from, req.plan.to);
    let data = load(ctx, instrument, from, to).await?;
    let Some(coverage) = data.coverage else {
        return Err(no_coverage(&data));
    };
    if !starts_within(from, coverage.first) {
        return Err(before_coverage(&data, &coverage));
    }
    refuse_treasury_payments(instrument, from, to)?;
    let fx = if needs_conversion(&data)? {
        Some(ptax(ctx, from, to).await?)
    } else {
        None
    };
    let prices = data.trading_points();
    if let (Some(fx), Some((first, _))) = (&fx, prices.first()) {
        rate_at(fx, *first).ok_or_else(|| no_ptax(*first))?;
    }
    let buys: Option<Vec<(Date, Option<Decimal>)>> = matches!(instrument, Instrument::Treasury(_))
        .then(|| {
            data.treasury
                .iter()
                .filter(|d| d.sell_price.is_some())
                .map(|d| (d.date, d.buy_price))
                .collect()
        });
    let holding = Holding {
        prices: &prices,
        buy_prices: buys.as_deref(),
        splits: &data.splits,
        payments: &data.payments,
        fx: fx.as_deref(),
        step: if req.whole_units {
            instrument.step()
        } else {
            Step::Fractional
        },
    };
    let result = simulate(&holding, &req.plan, scheduled).ok_or_else(|| no_session(id))?;
    let mut warnings = window_warnings(&data, &coverage, (from, to, true));
    warnings.extend(run_warnings(&result));
    let known = in_window(&data.known, result.first_date, result.last_date);
    let checked = if instrument.pays_dividends() {
        Adjustment::TotalReturn
    } else {
        Adjustment::Splits
    };
    let r = reliability(checked, result.first_date, result.last_date, &known);
    let mut head = head_json(id, &data, fx.is_some());
    head.insert("unit".into(), json!(unit_text(holding.step)));
    Ok(Run {
        head,
        coverage: json!({
            "first": day(coverage.first),
            "last": day(coverage.last),
            "simulated_from": day(result.first_date),
            "simulated_to": day(result.last_date),
            "reliable_from": r.reliable_from.map_or(Value::Null, day),
            "uncertain": uncertain_json(&r.uncertain),
        }),
        result,
        warnings,
    })
}

/// Título que paga antes do vencimento dentro do período: o histórico do
/// Tesouro não traz o que foi pago, e o valor sairia errado.
fn refuse_treasury_payments(instrument: &Instrument, from: Date, to: Date) -> Result<(), Refusal> {
    let Instrument::Treasury(bond) = instrument else {
        return Ok(());
    };
    let paid = pays_before_maturity(bond.kind)
        .then(|| treasury_payment_in(bond, from, to))
        .flatten();
    match paid {
        None => Ok(()),
        Some(paid) => Err(Refusal::invalid(format!(
            "{} paga antes do vencimento (o primeiro pagamento no período em {paid}), e o \
             histórico do Tesouro não traz o que foi pago: a simulação sairia errada. Simule o \
             título sem pagamentos do mesmo indexador (o Tesouro IPCA+ ou o Prefixado), ou a \
             renda fixa pelo indexador ({{indexer: \"IPCA\", spread: …}}).",
            bond.name_with_date()
        ))),
    }
}

/// Os períodos incertos que importam para a simulação: o salto ou evento
/// dentro do período simulado (o que vem depois não mexe no preço real).
fn in_window(known: &Known, first: Date, last: Date) -> Known {
    Known {
        uncertain: known
            .uncertain
            .iter()
            .filter(|u| u.to >= first && u.to < last)
            .map(|u| crate::domain::price_history::Uncertain {
                from: u.from.max(first),
                ..u.clone()
            })
            .collect(),
        ..known.clone()
    }
}

fn no_session(id: &str) -> Refusal {
    Refusal::invalid(format!(
        "Nenhum aporte cai num dia com preço de {id} no período: confira from e to."
    ))
}

fn unit_text(step: Step) -> &'static str {
    match step {
        Step::Whole => "inteira",
        Step::Hundredth => "centésimo",
        Step::Fractional => "fração (8 casas)",
    }
}

/// Os avisos do que a simulação não pôde fazer.
fn run_warnings(result: &Simulated) -> Vec<String> {
    let mut warnings = Vec::new();
    if !result.skipped.is_empty() {
        let dates: Vec<String> = result.skipped.iter().map(Date::to_string).collect();
        warnings.push(format!(
            "Aportes sem pregão até o fim do período não entraram ({}): {}.",
            dates.len(),
            dates.join(", ")
        ));
    }
    if !result.not_for_sale.is_empty() {
        warnings.push(format!(
            "Em {} dia(s) de compra o título estava fora de venda (sem PU de compra): o dinheiro \
             ficou em caixa até o dia em que voltou à venda. O primeiro: {}.",
            result.not_for_sale.len(),
            result.not_for_sale[0]
        ));
    }
    if result.receivable > Decimal::ZERO {
        warnings.push(format!(
            "Proventos a receber no fim (data ex no período, pagamento depois): {} somados ao \
             valor final.",
            result.receivable.round_dp(2)
        ));
    }
    warnings
}

async fn fixed_income(
    ctx: &Ctx<'_>,
    req: &Request,
    scheduled: &[(Date, Decimal)],
    id: &str,
    indexer: Indexer,
) -> Result<Run, Refusal> {
    let (from, to) = (req.plan.from, req.plan.to);
    let code = match indexer {
        Indexer::Selic => IndexCode::Selic,
        Indexer::Cdi { .. } | Indexer::Ipca { .. } | Indexer::Pre { .. } => IndexCode::Cdi,
    };
    let (rates, coverage) = price_history::rates(ctx.store, code, from, to).await?;
    let Some(coverage) = coverage else {
        return Err(Refusal::new(
            "refused_not_found",
            format!("O Prumo não tem o {} guardado.", code.label()),
        ));
    };
    if !starts_within(from, coverage.first) {
        return Err(Refusal::invalid(format!(
            "O {} guardado (o calendário da renda fixa) vai de {} a {}: peça a partir de {}.",
            code.label(),
            coverage.first,
            coverage.last,
            coverage.first
        )));
    }
    let ipca = match indexer {
        Indexer::Ipca { .. } => {
            price_history::rates(ctx.store, IndexCode::Ipca, month_start(from), to)
                .await?
                .0
        }
        _ => Vec::new(),
    };
    let (daily, missing) = factors(indexer, &rates, &ipca);
    let prices = levels(&daily, to);
    let holding = Holding {
        prices: &prices,
        buy_prices: None,
        splits: &[],
        payments: &[],
        fx: None,
        step: Step::Fractional,
    };
    let result = simulate(&holding, &req.plan, scheduled).ok_or_else(|| no_session(id))?;
    let mut warnings = fixed_income_warnings(&rates, &missing, &coverage, to);
    warnings.extend(run_warnings(&result));
    let mut head = Map::new();
    head.insert("id".into(), json!(id));
    head.insert("market".into(), json!("fixed_income"));
    head.insert("name".into(), json!(indexer.label()));
    head.insert("currency".into(), json!("BRL"));
    head.insert(
        "source".into(),
        json!(format!(
            "A conta do indexador com o {} do Banco Central{}",
            code.label(),
            if matches!(indexer, Indexer::Ipca { .. }) {
                " e o IPCA (SGS 433)"
            } else {
                ""
            }
        )),
    );
    head.insert("unit".into(), json!(unit_text(Step::Fractional)));
    Ok(Run {
        head,
        coverage: json!({
            "first": day(coverage.first),
            "last": day(coverage.last),
            "simulated_from": day(result.first_date),
            "simulated_to": day(result.last_date),
            "reliable_from": day(result.first_date),
            "uncertain": [],
        }),
        result,
        warnings,
    })
}

fn fixed_income_warnings(
    rates: &[(Date, Decimal)],
    missing: &[Date],
    coverage: &Coverage,
    to: Date,
) -> Vec<String> {
    let mut warnings = Vec::new();
    if !missing.is_empty() {
        let months: Vec<String> = missing
            .iter()
            .map(|d| format!("{:04}-{:02}", d.year(), u8::from(d.month())))
            .collect();
        warnings.push(format!(
            "IPCA ainda não publicado (ou não guardado) para {}: nesses meses rende só a taxa \
             real.",
            months.join(", ")
        ));
    }
    if let Some((last, _)) = rates
        .last()
        .filter(|(l, _)| (to - *l).whole_days() > STALE_DAYS)
    {
        warnings.push(format!(
            "Taxa guardada só até {last} (o guardado vai até {}): o valor para aí.",
            coverage.last
        ));
    }
    let dates: Vec<Date> = rates.iter().map(|(d, _)| *d).collect();
    for (gap_from, gap_to) in gaps(&dates, STALE_DAYS) {
        warnings.push(format!("Sem taxa de {gap_from} a {gap_to}."));
    }
    warnings
}

// ------------------------------------------------------------ resposta --

fn head_json(id: &str, data: &AssetData, converted: bool) -> Map<String, Value> {
    let mut head = Map::new();
    head.insert("id".into(), json!(id));
    head.insert("symbol".into(), json!(data.instrument.symbol()));
    head.insert("market".into(), json!(data.instrument.market_text()));
    head.insert("name".into(), json!(data.name));
    if let Some(listing) = &data.listing {
        head.insert("isin".into(), json!(listing.isin));
        head.insert("kind".into(), json!(listing.kind));
    }
    head.insert("currency".into(), json!(data.currency));
    head.insert("source".into(), json!(data.source));
    head.insert(
        "conversion".into(),
        if converted {
            conversion_json()
        } else {
            Value::Null
        },
    );
    head.insert("notes".into(), json!(data.notes));
    head
}

fn money(value: Decimal) -> Value {
    number(value.round_dp(2))
}

fn uncertain_json(list: &[crate::domain::price_history::Uncertain]) -> Vec<Value> {
    list.iter()
        .map(|u| json!({ "from": day(u.from), "to": day(u.to), "reason": u.reason }))
        .collect()
}

fn run_json(run: Run) -> Value {
    let r = &run.result;
    let drawdown = r.max_drawdown().map_or(Value::Null, |d| {
        json!({
            "peak_date": day(d.peak.date),
            "trough_date": day(d.trough.date),
            "percent": percent(d.fraction),
            "recovered_on": d.recovered_on.map_or(Value::Null, day),
            "basis": "a cota (o retorno pelo tempo), sem o efeito dos aportes",
        })
    });
    let years: Vec<Value> = r
        .years
        .iter()
        .map(|y| {
            json!({
                "year": y.year,
                "end_value": money(y.end_value),
                "invested": money(y.invested),
                "dividends": money(y.dividends),
                "return_percent": percent(y.return_fraction),
            })
        })
        .collect();
    let mut out = run.head;
    let fields = json!({
        "first_session": day(r.first_date),
        "last_session": day(r.last_date),
        "invested": money(r.invested),
        "final_value": money(r.final_value),
        "gain": money(r.gain()),
        "total_return_percent": r.total_return().map_or(Value::Null, percent),
        "xirr_annual_percent": percent_f(r.xirr()),
        "time_weighted_percent": r.time_weighted().map_or(Value::Null, percent),
        "time_weighted_annual_percent": percent_f(r.time_weighted_annualized()),
        "time_weighted_annual_note": r.time_weighted_annualized().is_none().then_some("menos de um ano: não se anualiza"),
        "max_drawdown": drawdown,
        "dividends_received": money(r.dividends),
        "leftover_cash": money(r.cash),
        "purchases": r.purchases,
        "units": number(r.units.normalize()),
        "years": years,
        "coverage": run.coverage,
        "warnings": run.warnings,
    });
    if let Value::Object(fields) = fields {
        out.extend(fields);
    }
    Value::Object(out)
}

fn request_json(req: &Request) -> Value {
    let p = &req.plan;
    json!({
        "from": day(p.from),
        "to": day(p.to),
        "initial": money(p.initial),
        "monthly": money(p.monthly),
        "day_of_month": p.day_of_month,
        "reinvest_dividends": p.reinvest,
        "whole_units": req.whole_units,
        "currency": "BRL",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn fixed(indexer: &str) -> FixedIncomeArg {
        FixedIncomeArg {
            indexer: indexer.to_owned(),
            rate_percent: None,
            spread: None,
            rate: None,
        }
    }

    #[test]
    fn indexers_take_their_rate() {
        assert_eq!(
            indexer(&fixed("cdi")).unwrap(),
            Indexer::Cdi { percent: dec!(100) }
        );
        let cdi = FixedIncomeArg {
            rate_percent: Some(dec!(110)),
            ..fixed("CDI")
        };
        assert_eq!(indexer(&cdi).unwrap(), Indexer::Cdi { percent: dec!(110) });
        assert_eq!(indexer(&fixed("selic")).unwrap(), Indexer::Selic);
        let ipca = FixedIncomeArg {
            spread: Some(dec!(6)),
            ..fixed("IPCA")
        };
        assert_eq!(indexer(&ipca).unwrap(), Indexer::Ipca { spread: dec!(6) });
        assert!(indexer(&fixed("PRE")).is_err());
        let pre = FixedIncomeArg {
            rate: Some(dec!(12)),
            ..fixed("prefixado")
        };
        assert_eq!(indexer(&pre).unwrap(), Indexer::Pre { rate: dec!(12) });
        assert!(indexer(&fixed("IGPM")).is_err());
        let negative = FixedIncomeArg {
            rate_percent: Some(dec!(-1)),
            ..fixed("CDI")
        };
        assert!(indexer(&negative).is_err());
    }

    fn sim_args(value: Value) -> SimulateArgs {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn the_request_is_checked() {
        let today = date!(2026 - 12 - 14);
        let ok = request(
            &sim_args(json!({ "asset": "PETR4", "from": "2020-01-02", "monthly": 100 })),
            today,
        )
        .unwrap();
        assert_eq!(ok.plan.to, today);
        assert_eq!(ok.plan.day_of_month, 1);
        assert!(ok.plan.reinvest && ok.whole_units);
        let refused = |value: Value| request(&sim_args(value), today).is_err();
        assert!(refused(json!({ "asset": "PETR4", "from": "2020-01-02" })));
        assert!(refused(
            json!({ "asset": "PETR4", "from": "2027-01-02", "initial": 1 })
        ));
        assert!(refused(
            json!({ "asset": "PETR4", "from": "1980-01-02", "initial": 1 })
        ));
        assert!(refused(
            json!({ "asset": "PETR4", "from": "2020-01-02", "initial": -1 })
        ));
        assert!(refused(
            json!({ "asset": "PETR4", "from": "2020-01-02", "initial": 1, "day_of_month": 0 })
        ));
        assert!(refused(
            json!({ "asset": "PETR4", "from": "ontem", "initial": 1 })
        ));
        // A renda fixa e o ativo com mercado são os outros formatos de asset.
        let fixed = sim_args(
            json!({ "asset": { "indexer": "CDI", "rate_percent": 110 }, "from": "2020-01-02", "initial": 1 }),
        );
        assert!(matches!(fixed.asset, SimAsset::FixedIncome(_)));
        assert_eq!(fixed.asset.id(), "CDI");
        let tagged = sim_args(
            json!({ "asset": { "symbol": "BTC", "market": "crypto" }, "from": "2020-01-02", "initial": 1 }),
        );
        assert_eq!(tagged.asset.id(), "BTC");
    }

    #[test]
    fn the_description_carries_the_premises() {
        let tools = tools();
        let description = tools[0].description.as_deref().unwrap_or_default();
        assert!(description.contains("Rentabilidade passada não garante a futura"));
        assert!(description.contains("come-cotas"));
        let schema = simulate_schema();
        assert_eq!(
            schema["properties"]["compare_with"]["maxItems"],
            MAX_COMPARE
        );
    }

    /// O salto dentro do período simulado importa; o de depois, não.
    #[test]
    fn only_the_uncertainty_inside_the_run_counts() {
        let period = |to: Date| crate::domain::price_history::Uncertain {
            from: date!(2001 - 01 - 02),
            to,
            reason: "salto".to_owned(),
        };
        let known = Known {
            splits_since: Some(date!(2001 - 01 - 02)),
            dividends_since: None,
            dividends_until: None,
            uncertain: vec![period(date!(2010 - 05 - 05)), period(date!(2020 - 05 - 05))],
        };
        let inside = in_window(&known, date!(2009 - 01 - 02), date!(2015 - 12 - 30));
        assert_eq!(inside.uncertain.len(), 1);
        assert_eq!(inside.uncertain[0].from, date!(2009 - 01 - 02));
        assert_eq!(unit_text(Step::Hundredth), "centésimo");
    }
}
