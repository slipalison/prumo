//! `calculate`: as quatro calculadoras de Planejar. Juros compostos, reserva
//! e renda com proventos fazem a conta de `domain::calculators` (as fórmulas
//! de `frontend/src/lib/calculators.ts`); o número mágico lê o preço, o último
//! rendimento e as cotas pela mesma função de `GET /fii/magic-number`
//! (`http::news::magic_inputs`). O que não vier usa o que a tela preenche
//! (`CalculatorScreen.tsx`): o patrimônio de hoje, o aporte médio e o
//! rendimento da carteira, por `http::objectives::calculator_prefill`. Sem
//! `portfolio`, a única carteira ativa, como o app; com várias, "Todas".

use rmcp::model::JsonObject;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};

use super::super::inputs;
use super::super::tools::{args, rfc3339, Ctx, Outcome, Refusal};
use super::reach::{self, Reach};
use crate::domain::asset_class::Market;
use crate::domain::calculators::{
    compared_yields, duration_text, future_value, income_by_yield, income_need, magic_number,
    months_to_target, reserve, shown_years, year_by_year, CompoundInput, ReserveInput,
};
use crate::domain::portfolio::Scope;
use crate::http::objectives::{calculator_prefill, CalculatorPrefill};

/// O teto dos valores em reais: o mesmo das rotas.
const MONEY_MAX: f64 = 1e15;
/// A taxa padrão dos juros compostos e o rendimento padrão da renda, em % ao
/// ano, e o horizonte e os meses padrão (os da tela).
const DEFAULT_RATE: f64 = 8.0;
const DEFAULT_YIELD: f64 = 8.0;
const DEFAULT_YEARS: f64 = 20.0;
const DEFAULT_RESERVE_MONTHS: f64 = 6.0;

const NOTE: &str = "Só conta, com as premissas de inputs: não é conselho nem promessa; o Prumo \
    informa, não recomenda. Nada é gravado. prefilled diz o que veio da carteira (o que a tela \
    preenche); o resto foi informado ou é o padrão da tela. Valores em reais; taxas em % ao ano.";

const COMPOUND_HOW: &str = "Saldo = o que a pessoa já tem rendendo à taxa escolhida, mais cada \
    aporte mensal rendendo desde o mês em que entra (no fim do mês). A taxa anual vira uma taxa \
    mensal equivalente. Sem imposto, taxa nem inflação: com uma taxa acima da inflação, o saldo \
    está em reais de hoje.";
const RESERVE_HOW: &str = "Meta = gasto por mês × meses. Falta = meta − o que já guardou. O tempo \
    para completar é o que falta ÷ o que separa por mês, sem rendimento (que só encurtaria).";
const INCOME_HOW: &str = "Patrimônio necessário = renda por mês × 12 ÷ rendimento ao ano. O \
    rendimento é o que o patrimônio paga em proventos. Provento não é garantido: a empresa ou o \
    fundo pode pagar menos, ou mais.";
const MAGIC_HOW: &str = "Número mágico = o preço da cota ÷ o rendimento por cota de um mês, \
    arredondado para cima: com tantas cotas, o rendimento de um mês paga uma cota nova. Usa o \
    último rendimento (bruto) e o preço; os dois mudam todo mês.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Compound,
    EmergencyReserve,
    Income,
    FiiMagicNumber,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Compound => "compound",
            Kind::EmergencyReserve => "emergency_reserve",
            Kind::Income => "income",
            Kind::FiiMagicNumber => "fii_magic_number",
        }
    }

    /// Os argumentos desta calculadora (além de `kind` e `portfolio`).
    fn keys(self) -> &'static [&'static str] {
        match self {
            Kind::Compound => &[
                "initial",
                "monthly",
                "annual_rate_percent",
                "years",
                "target",
            ],
            Kind::EmergencyReserve => &["monthly_expense", "months", "saved", "monthly_saving"],
            Kind::Income => &["monthly_income", "yield_percent", "current"],
            Kind::FiiMagicNumber => &["symbol", "price", "monthly_yield", "owned"],
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    kind: Kind,
    portfolio: Option<String>,
    initial: Option<f64>,
    monthly: Option<f64>,
    annual_rate_percent: Option<f64>,
    years: Option<f64>,
    target: Option<f64>,
    monthly_expense: Option<f64>,
    months: Option<f64>,
    saved: Option<f64>,
    monthly_saving: Option<f64>,
    monthly_income: Option<f64>,
    yield_percent: Option<f64>,
    current: Option<f64>,
    symbol: Option<String>,
    price: Option<f64>,
    monthly_yield: Option<f64>,
    owned: Option<f64>,
}

/// Um argumento de outra calculadora recusa: a conta não o usaria.
fn check_keys(arguments: &JsonObject, kind: Kind) -> Result<(), Refusal> {
    let foreign = arguments.keys().find(|k| {
        !matches!(k.as_str(), "kind" | "portfolio") && !kind.keys().contains(&k.as_str())
    });
    match foreign {
        Some(key) => Err(Refusal::invalid(format!(
            "{key} não é da calculadora {}; os argumentos dela: {}.",
            kind.as_str(),
            kind.keys().join(", ")
        ))),
        None => Ok(()),
    }
}

/// `value` entre `min` e `max`, com o nome do argumento no motivo.
fn within(name: &str, value: f64, min: f64, max: f64) -> Result<f64, Refusal> {
    if value.is_finite() && (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(Refusal::invalid(format!("{name} vai de {min} a {max}.")))
    }
}

/// Um valor em reais (de zero a 10^15).
fn money(name: &str, value: f64) -> Result<f64, Refusal> {
    within(name, value, 0.0, MONEY_MAX)
}

/// Um número inteiro entre `min` e `max`.
fn whole(name: &str, value: f64, min: f64, max: f64) -> Result<f64, Refusal> {
    let value = within(name, value, min, max)?;
    if value.fract() == 0.0 {
        Ok(value)
    } else {
        Err(Refusal::invalid(format!("{name} é um número inteiro.")))
    }
}

fn required(name: &str, value: Option<f64>, kind: Kind) -> Result<f64, Refusal> {
    value.ok_or_else(|| {
        Refusal::invalid(format!(
            "A calculadora {} precisa de {name}.",
            kind.as_str()
        ))
    })
}

/// Em reais, com centavos (como a tela mostra).
fn cents(value: f64) -> Value {
    json!((value * 100.0).round() / 100.0)
}

fn decimal(value: Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

pub(in super::super) async fn run(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: Args = args(arguments)?;
    check_keys(arguments, a.kind)?;
    let active = inputs::active_portfolios(ctx).await?;
    let reach = Reach::of(&active, a.portfolio.as_deref())?;
    let portfolio = reach.single().cloned();
    let scope = reach::scope_of(ctx, portfolio.as_ref()).await?;
    let mut outcome = match a.kind {
        Kind::FiiMagicNumber => magic(&a, ctx, &scope).await?,
        kind => {
            let prefill = if needs_prefill(&a, kind) {
                Some(calculator_prefill(ctx.store, &ctx.services.income, ctx.user, &scope).await?)
            } else {
                None
            };
            let value = match kind {
                Kind::Compound => compound(&a, prefill)?,
                Kind::EmergencyReserve => emergency_reserve(&a)?,
                _ => income(&a, prefill)?,
            };
            Outcome::ok(value)
        }
    };
    if let Ok(value) = outcome.result.as_mut() {
        value["kind"] = json!(a.kind.as_str());
        value["portfolio"] = portfolio.map_or(Value::Null, |p| p.json());
        value["calculation_only"] = json!(true);
        value["note"] = json!(NOTE);
    }
    Ok(outcome)
}

/// Se a conta precisa do que a tela preenche (o que não veio).
fn needs_prefill(a: &Args, kind: Kind) -> bool {
    match kind {
        Kind::Compound => a.initial.is_none() || a.monthly.is_none(),
        Kind::Income => a.current.is_none() || a.yield_percent.is_none(),
        _ => false,
    }
}

/// O valor pedido, ou o da carteira (anotado em `prefilled`).
fn or_prefill(
    asked: Option<f64>,
    from: impl FnOnce() -> Option<f64>,
    name: &'static str,
    prefilled: &mut Vec<&'static str>,
) -> f64 {
    asked.unwrap_or_else(|| {
        prefilled.push(name);
        from().unwrap_or(0.0)
    })
}

fn compound(a: &Args, prefill: Option<CalculatorPrefill>) -> Result<Value, Refusal> {
    let mut prefilled = Vec::new();
    let initial = or_prefill(
        a.initial,
        || prefill.map(|p| decimal(p.total_value)),
        "initial",
        &mut prefilled,
    );
    let monthly = or_prefill(
        a.monthly,
        || prefill.map(|p| decimal(p.monthly_contribution)),
        "monthly",
        &mut prefilled,
    );
    let input = CompoundInput {
        initial: money("initial", initial)?,
        monthly: money("monthly", monthly)?,
        annual_rate: within(
            "annual_rate_percent",
            a.annual_rate_percent.unwrap_or(DEFAULT_RATE),
            -50.0,
            100.0,
        )?,
    };
    let years = whole("years", a.years.unwrap_or(DEFAULT_YEARS), 1.0, 60.0)?;
    let target = money("target", a.target.unwrap_or(0.0))?;
    let horizon = years as u32;
    let balance = future_value(input, horizon * 12);
    let invested = input.initial + input.monthly * f64::from(horizon * 12);
    let months = (target > 0.0)
        .then(|| months_to_target(input, target))
        .flatten();
    let rows: Vec<Value> = shown_years(year_by_year(input, horizon))
        .iter()
        .map(|r| {
            json!({ "year": r.year, "invested": cents(r.invested),
                    "interest": cents(r.interest), "balance": cents(r.balance) })
        })
        .collect();
    Ok(json!({
        "inputs": {
            "initial": cents(input.initial), "monthly": cents(input.monthly),
            "annual_rate_percent": input.annual_rate, "years": horizon,
            "target": (target > 0.0).then(|| cents(target)),
        },
        "prefilled": prefilled,
        "result": {
            "balance": cents(balance), "invested": cents(invested),
            "interest": cents(balance - invested),
            "reaches_target": (target > 0.0).then_some(months.is_some()),
            "months_to_target": months,
            "time_to_target": months.map(duration_text),
        },
        "years_table": rows,
        "how": COMPOUND_HOW,
    }))
}

fn emergency_reserve(a: &Args) -> Result<Value, Refusal> {
    let kind = Kind::EmergencyReserve;
    let input = ReserveInput {
        monthly_expense: money(
            "monthly_expense",
            required("monthly_expense", a.monthly_expense, kind)?,
        )?,
        months: whole(
            "months",
            a.months.unwrap_or(DEFAULT_RESERVE_MONTHS),
            1.0,
            60.0,
        )?,
        saved: money("saved", a.saved.unwrap_or(0.0))?,
        monthly_saving: money("monthly_saving", a.monthly_saving.unwrap_or(0.0))?,
    };
    let r = reserve(input);
    let months = r.months_to_complete.map(|m| m as u32);
    Ok(json!({
        "inputs": {
            "monthly_expense": cents(input.monthly_expense), "months": input.months,
            "saved": cents(input.saved), "monthly_saving": cents(input.monthly_saving),
        },
        "prefilled": [],
        "result": {
            "target": cents(r.target), "saved": cents(input.saved), "missing": cents(r.missing),
            "covered_percent": (r.covered * 10_000.0).round() / 100.0,
            "months_covered": (r.months_covered * 100.0).round() / 100.0,
            "months_to_complete": months,
            "time_to_complete": months.map(duration_text),
        },
        "how": RESERVE_HOW,
    }))
}

/// O rendimento que a tela abre: o da carteira com uma casa, senão 8% ao ano.
fn screen_yield(prefill: Option<CalculatorPrefill>) -> Option<f64> {
    let measured = decimal(prefill?.income_yield_percent);
    Some(if measured > 0.0 {
        (measured * 10.0).round() / 10.0
    } else {
        DEFAULT_YIELD
    })
}

fn income(a: &Args, prefill: Option<CalculatorPrefill>) -> Result<Value, Refusal> {
    let kind = Kind::Income;
    let monthly_income = money(
        "monthly_income",
        required("monthly_income", a.monthly_income, kind)?,
    )?;
    let mut prefilled = Vec::new();
    let yield_percent = or_prefill(
        a.yield_percent,
        || screen_yield(prefill),
        "yield_percent",
        &mut prefilled,
    );
    let yield_percent = within("yield_percent", yield_percent, 0.1, 50.0)?;
    let current = or_prefill(
        a.current,
        || prefill.map(|p| decimal(p.total_value)),
        "current",
        &mut prefilled,
    );
    let current = money("current", current)?;
    let need = income_need(monthly_income, yield_percent, current)
        .ok_or_else(|| Refusal::invalid("yield_percent precisa ser maior que zero."))?;
    let by_yield: Vec<Value> = income_by_yield(monthly_income, &compared_yields(yield_percent))
        .into_iter()
        .map(|(y, required)| {
            json!({ "yield_percent": y, "required": cents(required),
                    "missing": cents((required - current).max(0.0)) })
        })
        .collect();
    Ok(json!({
        "inputs": {
            "monthly_income": cents(monthly_income), "yield_percent": yield_percent,
            "current": cents(current),
        },
        "prefilled": prefilled,
        "result": {
            "required": cents(need.required), "current": cents(current),
            "missing": cents(need.missing), "income_today": cents(need.income_today),
            "covered_percent": (need.covered * 10_000.0).round() / 100.0,
        },
        "by_yield": by_yield,
        "how": INCOME_HOW,
    }))
}

/// O número mágico: o preço, o rendimento e as cotas pedidos, ou os do Prumo
/// (os de `GET /fii/magic-number`).
async fn magic(a: &Args, ctx: &Ctx<'_>, scope: &Scope) -> Result<Outcome, Refusal> {
    let source = match a.symbol.as_deref() {
        Some(symbol) => Some(crate::http::news::magic_inputs(ctx.store, scope, symbol).await?),
        None => None,
    };
    let from = |v: Option<Decimal>| v.map(decimal);
    let price = a
        .price
        .or_else(|| source.as_ref().and_then(|s| from(s.price)));
    let monthly_yield = a
        .monthly_yield
        .or_else(|| source.as_ref().and_then(|s| from(s.last_yield)));
    // Como a tela: sem cotas na carteira, zero.
    let owned = a
        .owned
        .or_else(|| source.as_ref().and_then(|s| from(s.owned)))
        .unwrap_or(0.0);
    let label = source.as_ref().map(|s| s.symbol.clone());
    let lacking = |what: &str| {
        let whose = label
            .as_deref()
            .map_or(String::new(), |s| format!(" de {s} no Prumo"));
        Refusal::invalid(format!(
            "Sem {what}{whose}: mande {what} (maior que zero) ou symbol de um FII com cotação e \
             histórico de proventos."
        ))
    };
    let price = within(
        "price",
        price.ok_or_else(|| lacking("price"))?,
        0.0,
        MONEY_MAX,
    )?;
    let monthly_yield = within(
        "monthly_yield",
        monthly_yield.ok_or_else(|| lacking("monthly_yield"))?,
        0.0,
        1000.0,
    )?;
    let owned = within("owned", owned, 0.0, MONEY_MAX)?;
    let m = magic_number(price, monthly_yield, Some(owned))
        .ok_or_else(|| Refusal::invalid("price e monthly_yield precisam ser maiores que zero."))?;
    let origin = |asked: Option<f64>| if asked.is_some() { "informed" } else { "prumo" };
    let value = json!({
        "inputs": {
            "symbol": label,
            "price": price, "price_source": origin(a.price),
            "price_at": source.as_ref().and_then(|s| s.price_at).map_or(Value::Null, rfc3339),
            "monthly_yield": monthly_yield, "monthly_yield_source": origin(a.monthly_yield),
            "last_yield_ex_date": source.as_ref().and_then(|s| s.last_yield_ex_date).map(|d| d.to_string()),
            "owned": owned, "owned_source": origin(a.owned),
        },
        "prefilled": [],
        "result": {
            "needed": m.needed, "owned": m.owned, "missing": m.missing,
            "cost": m.cost.map(cents),
        },
        "how": MAGIC_HOW,
    });
    let outcome = Outcome::ok(value);
    Ok(match source {
        Some(s) => outcome.about(Market::B3, &s.symbol),
        None => outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn object(value: Value) -> JsonObject {
        match value {
            Value::Object(map) => map,
            _ => JsonObject::new(),
        }
    }

    fn parsed(value: Value) -> Args {
        args(&object(value)).unwrap()
    }

    fn prefill() -> Option<CalculatorPrefill> {
        Some(CalculatorPrefill {
            total_value: dec!(300000),
            monthly_contribution: dec!(1500),
            income_yield_percent: dec!(7.84),
        })
    }

    #[test]
    fn arguments_of_another_calculator_are_refused() {
        let asked = object(json!({ "kind": "compound", "monthly_expense": 10 }));
        let refused = check_keys(&asked, Kind::Compound).unwrap_err();
        assert_eq!(refused.outcome, "refused_invalid");
        assert!(refused
            .message
            .contains("monthly_expense não é da calculadora compound"));
        let ok = object(json!({ "kind": "income", "portfolio": "x", "monthly_income": 1 }));
        assert!(check_keys(&ok, Kind::Income).is_ok());
    }

    #[test]
    fn compound_is_the_screen_account() {
        let out = compound(
            &parsed(json!({ "kind": "compound", "initial": 10000, "monthly": 0,
                            "annual_rate_percent": 12, "years": 2, "target": 12000 })),
            None,
        )
        .unwrap();
        assert_eq!(out["result"]["balance"], 12544.0);
        assert_eq!(out["result"]["invested"], 10000.0);
        assert_eq!(out["result"]["interest"], 2544.0);
        assert_eq!(out["result"]["reaches_target"], true);
        assert_eq!(out["result"]["months_to_target"], 20);
        assert_eq!(out["result"]["time_to_target"], "1 ano e 8 meses");
        assert_eq!(out["years_table"].as_array().unwrap().len(), 2);
        assert_eq!(out["prefilled"], json!([]));
        // Sem o que tem e sem o aporte: os da carteira, como a tela preenche.
        let filled = compound(&parsed(json!({ "kind": "compound" })), prefill()).unwrap();
        assert_eq!(filled["inputs"]["initial"], 300000.0);
        assert_eq!(filled["inputs"]["monthly"], 1500.0);
        assert_eq!(filled["inputs"]["annual_rate_percent"], 8.0);
        assert_eq!(filled["inputs"]["years"], 20);
        assert_eq!(filled["prefilled"], json!(["initial", "monthly"]));
        assert_eq!(filled["result"]["reaches_target"], Value::Null);
        // Sem conta que chegue em 100 anos.
        let never = compound(
            &parsed(json!({ "kind": "compound", "initial": 0, "monthly": 0, "target": 1000 })),
            None,
        )
        .unwrap();
        assert_eq!(never["result"]["reaches_target"], false);
        assert_eq!(never["result"]["months_to_target"], Value::Null);
    }

    #[test]
    fn compound_checks_the_ranges() {
        let bad = |extra: Value| {
            let mut asked = json!({ "kind": "compound", "initial": 1, "monthly": 1 });
            for (k, v) in extra.as_object().unwrap() {
                asked[k] = v.clone();
            }
            compound(&parsed(asked), None).unwrap_err().message
        };
        assert!(bad(json!({ "years": 0 })).contains("years vai de 1 a 60"));
        assert!(bad(json!({ "years": 2.5 })).contains("years é um número inteiro"));
        assert!(bad(json!({ "annual_rate_percent": 101 })).contains("annual_rate_percent"));
        assert!(bad(json!({ "initial": -1 })).contains("initial vai de 0"));
    }

    #[test]
    fn the_reserve_is_the_screen_account() {
        let out = emergency_reserve(&parsed(json!({ "kind": "emergency_reserve",
            "monthly_expense": 4000, "saved": 9000, "monthly_saving": 1000 })))
        .unwrap();
        assert_eq!(out["inputs"]["months"], 6.0);
        assert_eq!(out["result"]["target"], 24000.0);
        assert_eq!(out["result"]["missing"], 15000.0);
        assert_eq!(out["result"]["covered_percent"], 37.5);
        assert_eq!(out["result"]["months_covered"], 2.25);
        assert_eq!(out["result"]["months_to_complete"], 15);
        assert_eq!(out["result"]["time_to_complete"], "1 ano e 3 meses");
        let none = emergency_reserve(&parsed(json!({ "kind": "emergency_reserve",
            "monthly_expense": 1000, "months": 3 })))
        .unwrap();
        assert_eq!(none["result"]["months_to_complete"], Value::Null);
        let missing =
            emergency_reserve(&parsed(json!({ "kind": "emergency_reserve" }))).unwrap_err();
        assert!(missing.message.contains("precisa de monthly_expense"));
    }

    #[test]
    fn income_is_the_screen_account() {
        let out = income(
            &parsed(
                json!({ "kind": "income", "monthly_income": 5000, "yield_percent": 8,
                            "current": 300000 }),
            ),
            None,
        )
        .unwrap();
        assert_eq!(out["result"]["required"], 750000.0);
        assert_eq!(out["result"]["missing"], 450000.0);
        assert_eq!(out["result"]["income_today"], 2000.0);
        assert_eq!(out["result"]["covered_percent"], 40.0);
        let yields: Vec<f64> = items(&out["by_yield"])
            .iter()
            .map(|r| r["yield_percent"].as_f64().unwrap())
            .collect();
        assert_eq!(yields, [4.0, 6.0, 8.0, 10.0, 12.0]);
        assert_eq!(out["by_yield"][4]["required"], 500000.0);
        assert_eq!(out["by_yield"][4]["missing"], 200000.0);
        // O rendimento da carteira com uma casa e o patrimônio de hoje.
        let filled = income(
            &parsed(json!({ "kind": "income", "monthly_income": 1000 })),
            prefill(),
        )
        .unwrap();
        assert_eq!(filled["inputs"]["yield_percent"], 7.8);
        assert_eq!(filled["inputs"]["current"], 300000.0);
        assert_eq!(filled["prefilled"], json!(["yield_percent", "current"]));
        let zero = CalculatorPrefill {
            income_yield_percent: Decimal::ZERO,
            ..prefill().unwrap()
        };
        assert_eq!(screen_yield(Some(zero)), Some(DEFAULT_YIELD));
        assert_eq!(screen_yield(None), None);
        let missing = income(&parsed(json!({ "kind": "income" })), None).unwrap_err();
        assert!(missing.message.contains("precisa de monthly_income"));
        let low = income(
            &parsed(
                json!({ "kind": "income", "monthly_income": 1, "yield_percent": 0.05,
                            "current": 0 }),
            ),
            None,
        )
        .unwrap_err();
        assert!(low.message.contains("yield_percent vai de 0.1 a 50"));
    }

    #[test]
    fn prefill_is_needed_only_for_what_did_not_come() {
        let full = parsed(json!({ "kind": "compound", "initial": 1, "monthly": 1 }));
        assert!(!needs_prefill(&full, Kind::Compound));
        assert!(needs_prefill(
            &parsed(json!({ "kind": "compound", "initial": 1 })),
            Kind::Compound
        ));
        let income = parsed(json!({ "kind": "income", "monthly_income": 1, "yield_percent": 8 }));
        assert!(needs_prefill(&income, Kind::Income));
        assert!(!needs_prefill(&income, Kind::EmergencyReserve));
    }

    fn items(value: &Value) -> &[Value] {
        super::super::items(value)
    }
}
