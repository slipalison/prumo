//! Títulos públicos americanos — Treasury Bills, Notes, Bonds e TIPS —
//! na classe Renda Fixa Internacional. Regra pura, sem banco e sem rede; quem
//! busca as fontes e grava é `crate::us_treasury`. O porquê de cada escolha, as
//! fontes e os limites estão em `docs/treasuries.md`.
//!
//! - **Identidade.** O título é o CUSIP (9 caracteres, o último é o dígito
//!   verificador, [`is_valid_cusip`]). A cotação mora em `quotes` com o símbolo
//!   `UST-<CUSIP>` ([`quote_symbol`]), para nunca colidir com um ticker.
//! - **Unidade.** Uma unidade do Prumo é um lote de **US$ 100 de valor de
//!   face** ([`LOT_FACE`]): é o mínimo e o múltiplo que o Tesouro americano
//!   emite (`minimumToIssueAmount = multipleToIssueAmount = 100`) e é a base em
//!   que o mercado cota o preço ("por 100 de face"). O motor do aporte compra
//!   lotes inteiros, o livro conta lotes, a tela mostra o valor de face.
//! - **Convenções** (31 CFR Part 356, Appendix B, do Tesouro americano):
//!   juros acumulados em actual/actual por período de cupom, preço pela
//!   fórmula do Tesouro (juro simples na fração do período corrente e composto
//!   semestral no resto), Bill a desconto em actual/360 com a taxa de
//!   investimento em base de 365 ou 366 dias, TIPS com o index ratio de cinco
//!   casas e o piso do principal no vencimento.
//!
//! Os cálculos de taxa usam `f64` (potências fracionárias e a busca da taxa) e
//! entregam `Decimal` arredondado; juros acumulados e o index ratio são
//! `Decimal` exatos.

pub mod income;
pub mod ref_cpi;

use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use rust_decimal::Decimal;
use serde::Serialize;
use time::{Date, Duration, Month};

/// O prefixo do símbolo da cotação de um Treasury em `quotes`.
pub const SYMBOL_PREFIX: &str = "UST-";

/// O valor de face de uma unidade do Prumo, em dólares.
pub const LOT_FACE: Decimal = Decimal::from_parts(100, 0, 0, false, 0);

/// O símbolo da cotação de um CUSIP (`91282CJN2` → `UST-91282CJN2`).
pub fn quote_symbol(cusip: &str) -> String {
    format!("{SYMBOL_PREFIX}{cusip}")
}

/// O CUSIP de um símbolo de cotação, se for um.
pub fn cusip_of_quote(symbol: &str) -> Option<&str> {
    symbol
        .strip_prefix(SYMBOL_PREFIX)
        .filter(|c| is_valid_cusip(c))
}

// ---------------------------------------------------------------------------
// CUSIP
// ---------------------------------------------------------------------------

/// O valor de um caractere do CUSIP: dígito é ele mesmo, letra é 10 a 35
/// (`A` = 10), e `*`, `@`, `#` são 36, 37, 38.
fn cusip_value(c: char) -> Option<u32> {
    match c {
        '0'..='9' => c.to_digit(10),
        'A'..='Z' => Some(u32::from(c) - u32::from('A') + 10),
        '*' => Some(36),
        '@' => Some(37),
        '#' => Some(38),
        _ => None,
    }
}

/// O dígito verificador dos 8 primeiros caracteres (o "Modulus 10 Double Add
/// Double" da CUSIP Global Services): o valor de cada caractere, dobrado nas
/// posições pares (2ª, 4ª…); soma dos algarismos de cada parcela; o dígito é
/// o que falta para o próximo múltiplo de 10.
pub fn cusip_check_digit(first8: &str) -> Option<u32> {
    if first8.chars().count() != 8 {
        return None;
    }
    let mut sum = 0;
    for (i, c) in first8.chars().enumerate() {
        let mut value = cusip_value(c)?;
        if i % 2 == 1 {
            value *= 2;
        }
        sum += value / 10 + value % 10;
    }
    Some((10 - sum % 10) % 10)
}

/// Se o texto é um CUSIP: 9 caracteres válidos, em maiúsculas, com o dígito
/// verificador certo.
pub fn is_valid_cusip(text: &str) -> bool {
    if text.len() != 9 || !text.is_ascii() {
        return false;
    }
    let check = text[8..].chars().next().and_then(|c| c.to_digit(10));
    check.is_some() && cusip_check_digit(&text[..8]) == check
}

/// O que a pessoa digitou, sem espaços e em maiúsculas, se for um CUSIP.
pub fn normalize_cusip(raw: &str) -> Option<String> {
    let text: String = raw
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    is_valid_cusip(&text).then_some(text)
}

// ---------------------------------------------------------------------------
// O título
// ---------------------------------------------------------------------------

/// O tipo do título. O nome vai para o banco e para o JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SecurityKind {
    /// Até 52 semanas, sem cupom: vendido com desconto e pago a 100.
    Bill,
    /// 2 a 10 anos, cupom semestral.
    Note,
    /// 20 e 30 anos, cupom semestral.
    Bond,
    /// Protegido da inflação (CPI-U): principal corrigido pelo index ratio e
    /// cupom semestral sobre o principal corrigido.
    Tips,
}

impl SecurityKind {
    pub const ALL: [SecurityKind; 4] = [
        SecurityKind::Bill,
        SecurityKind::Note,
        SecurityKind::Bond,
        SecurityKind::Tips,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            SecurityKind::Bill => "bill",
            SecurityKind::Note => "note",
            SecurityKind::Bond => "bond",
            SecurityKind::Tips => "tips",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        SecurityKind::ALL.into_iter().find(|k| k.as_str() == value)
    }

    /// O nome que a pessoa lê (sem acento: o nome do ativo atravessa log).
    pub fn label(self) -> &'static str {
        match self {
            SecurityKind::Bill => "Treasury Bill",
            SecurityKind::Note => "Treasury Note",
            SecurityKind::Bond => "Treasury Bond",
            SecurityKind::Tips => "TIPS",
        }
    }
}

/// Os dados de um título, como o Tesouro americano os publica (Fiscal Data,
/// "Treasury Securities Auctions Data").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Security {
    pub cusip: String,
    pub kind: SecurityKind,
    /// Cupom em % ao ano (zero no Bill). No TIPS, sobre o principal corrigido.
    pub coupon_rate: Decimal,
    /// A emissão original.
    pub issue_date: Date,
    /// De quando os juros correm (a "dated date" da primeira emissão; no Bill,
    /// a emissão).
    pub dated_date: Date,
    /// O primeiro pagamento de cupom, quando o Tesouro informa.
    pub first_coupon: Option<Date>,
    pub maturity: Date,
    /// TIPS: o CPI de referência da dated date (a base do index ratio).
    pub ref_cpi_base: Option<Decimal>,
    /// O prazo como o Tesouro escreve ("10-Year", "52-Week").
    pub term: String,
}

/// O último dia do mês.
fn last_day(year: i32, month: Month) -> u8 {
    time::util::days_in_month(month, year)
}

/// `date` deslocada `months` meses (para trás com negativo), na regra de fim
/// de mês do Tesouro: se a âncora é o último dia do mês, o resultado também é
/// (30/11 → 31/05); senão, o mesmo dia, limitado ao fim do mês.
pub fn shift_months(anchor: Date, months: i32) -> Option<Date> {
    let index = anchor.year() * 12 + i32::from(u8::from(anchor.month())) - 1 + months;
    let year = index.div_euclid(12);
    let month = Month::try_from(u8::try_from(index.rem_euclid(12) + 1).ok()?).ok()?;
    let end_of_month = anchor.day() == last_day(anchor.year(), anchor.month());
    let day = if end_of_month {
        last_day(year, month)
    } else {
        anchor.day().min(last_day(year, month))
    };
    Date::from_calendar_date(year, month, day).ok()
}

/// Quantos dias de `from` a `to` (negativo se `to` vem antes).
fn days(from: Date, to: Date) -> i64 {
    (to - from).whole_days()
}

impl Security {
    pub fn pays_coupon(&self) -> bool {
        self.kind != SecurityKind::Bill
    }

    /// O nome do ativo: tipo, cupom e vencimento (`Treasury Note 4,375%
    /// 30/11/2028`, `Treasury Bill 30/09/2027`). Sem acento: atravessa log.
    pub fn name(&self) -> String {
        let maturity = format!(
            "{:02}/{:02}/{}",
            self.maturity.day(),
            u8::from(self.maturity.month()),
            self.maturity.year()
        );
        if self.pays_coupon() {
            let rate = self.coupon_rate.normalize().to_string().replace('.', ",");
            format!("{} {rate}% {maturity}", self.kind.label())
        } else {
            format!("{} {maturity}", self.kind.label())
        }
    }

    /// A grade semestral do título: as datas de cupom de trás para a frente a
    /// partir do vencimento, até a primeira que não passa da dated date (o
    /// começo do primeiro período, mesmo quando não é pagamento). Em ordem
    /// crescente. Vazia no Bill.
    pub fn quasi_coupon_dates(&self) -> Vec<Date> {
        if !self.pays_coupon() {
            return Vec::new();
        }
        let mut dates = Vec::new();
        for k in 0..=400 {
            let Some(date) = shift_months(self.maturity, -6 * k) else {
                break;
            };
            dates.push(date);
            if date <= self.dated_date {
                break;
            }
        }
        dates.reverse();
        dates
    }

    /// As datas em que o cupom é pago, em ordem: as da grade depois da dated
    /// date e a partir do primeiro cupom informado (o cupom longo pula uma
    /// data da grade).
    pub fn coupon_dates(&self) -> Vec<Date> {
        self.quasi_coupon_dates()
            .into_iter()
            .filter(|d| *d > self.dated_date)
            .filter(|d| self.first_coupon.is_none_or(|first| *d >= first))
            .collect()
    }

    /// Os juros que correm de `start` a `end` por 100 de face (real no TIPS),
    /// período a período da grade: em cada um, `cupom/2 × dias corridos ÷
    /// dias do período` (actual/actual). É a fórmula do Tesouro para os juros
    /// acumulados e também a do valor de um cupom irregular (curto ou longo).
    fn accrual_between(&self, start: Date, end: Date) -> Decimal {
        if end <= start {
            return Decimal::ZERO;
        }
        let half = self.coupon_rate / Decimal::TWO;
        let grid = self.quasi_coupon_dates();
        grid.windows(2)
            .filter_map(|w| {
                let (q0, q1) = (w[0], w[1]);
                let from = start.max(q0);
                let to = end.min(q1);
                let length = days(q0, q1);
                (to > from && length > 0)
                    .then(|| half * Decimal::from(days(from, to)) / Decimal::from(length))
            })
            .sum()
    }

    /// O último pagamento até `day` (inclusive), ou a dated date antes do
    /// primeiro.
    fn accrual_start(&self, day: Date) -> Date {
        self.coupon_dates()
            .into_iter()
            .rfind(|d| *d <= day)
            .unwrap_or(self.dated_date)
            .max(self.dated_date)
    }

    /// Juros acumulados por 100 de face na liquidação em `settle`: o que
    /// correu desde o último cupom (actual/actual). Zero no Bill, antes da
    /// dated date e a partir do vencimento. No TIPS, por 100 de face
    /// **original** (multiplique pelo index ratio).
    pub fn accrued_interest(&self, settle: Date) -> Decimal {
        if !self.pays_coupon() || settle >= self.maturity || settle <= self.dated_date {
            return Decimal::ZERO;
        }
        self.accrual_between(self.accrual_start(settle), settle)
    }

    /// O cupom pago em `pay_date` por 100 de face (real no TIPS): metade da
    /// taxa no período normal; o que correu no período no cupom irregular.
    pub fn coupon_amount(&self, pay_date: Date) -> Decimal {
        let start = self
            .coupon_dates()
            .into_iter()
            .rfind(|d| *d < pay_date)
            .unwrap_or(self.dated_date)
            .max(self.dated_date);
        self.accrual_between(start, pay_date)
    }

    /// Os cupons com pagamento em `[from, to]`: data e valor por 100 de face
    /// (real no TIPS).
    pub fn coupons_between(&self, from: Date, to: Date) -> Vec<(Date, Decimal)> {
        self.coupon_dates()
            .into_iter()
            .filter(|d| *d >= from && *d <= to)
            .map(|d| (d, self.coupon_amount(d)))
            .collect()
    }

    /// Os cupons dos próximos 12 meses: pagamento de amanhã até 365 dias à
    /// frente. A ficha do título lista estes, e a estimativa de renda
    /// (`per_unit_12m`) soma estes: os dois contam os mesmos cupons.
    pub fn coupons_ahead(&self, today: Date) -> Vec<(Date, Decimal)> {
        self.coupons_between(
            today + time::Duration::days(1),
            today + time::Duration::days(365),
        )
    }

    /// As datas da grade depois da liquidação (`q1 … qn`, `qn` = vencimento),
    /// com o valor que cada uma paga por 100 de face (zero na data da grade
    /// que não é pagamento, como a primeira do cupom longo), e o começo do
    /// período corrente (`q0`).
    fn flows_after(&self, settle: Date) -> Option<(Date, Vec<(Date, f64)>)> {
        let grid = self.quasi_coupon_dates();
        let next = grid.iter().position(|d| *d > settle)?;
        let previous = if next == 0 {
            shift_months(grid[0], -6)?
        } else {
            grid[next - 1]
        };
        let payments = self.coupon_dates();
        let flows = grid[next..]
            .iter()
            .map(|d| {
                let coupon = if payments.contains(d) {
                    self.coupon_amount(*d).to_f64().unwrap_or(0.0)
                } else {
                    0.0
                };
                let principal = if *d == self.maturity { 100.0 } else { 0.0 };
                (*d, coupon + principal)
            })
            .collect();
        Some((previous, flows))
    }
}

// ---------------------------------------------------------------------------
// Preço e taxa
// ---------------------------------------------------------------------------

/// A base do ano da taxa de investimento do Bill: 366 se um 29 de fevereiro
/// cai no ano que segue a liquidação, 365 no resto (31 CFR 356, Appendix B,
/// II).
pub fn bill_year_basis(settle: Date) -> f64 {
    let next = settle.year() + 1;
    let later = Date::from_calendar_date(
        next,
        settle.month(),
        settle.day().min(last_day(next, settle.month())),
    )
    .unwrap_or(settle + Duration::days(365));
    let leap_day_inside = [settle.year(), next].into_iter().any(|year| {
        Date::from_calendar_date(year, Month::February, 29).is_ok_and(|d| d > settle && d <= later)
    });
    if leap_day_inside {
        366.0
    } else {
        365.0
    }
}

/// Preço do Bill pela taxa de desconto (actual/360): `100 × (1 − d × t ÷
/// 360)`, `t` = dias até o vencimento.
pub fn bill_price_from_discount(discount: f64, days_to_maturity: i64) -> f64 {
    100.0 * (1.0 - discount * days_to_maturity as f64 / 360.0)
}

/// Taxa de desconto do Bill pelo preço: `(100 − P) ÷ 100 × 360 ÷ t`.
pub fn bill_discount_rate(price: f64, days_to_maturity: i64) -> Option<f64> {
    (days_to_maturity > 0).then(|| (100.0 - price) / 100.0 * 360.0 / days_to_maturity as f64)
}

/// Taxa de investimento (equivalente ao cupom, "coupon equivalent") do Bill
/// pelo preço, a fórmula do Tesouro (31 CFR 356, Appendix B, II):
///
/// - até meio ano (`t ≤ y/2`): `i = (100 − P) ÷ P × y ÷ t`;
/// - acima: a raiz da equação com um semestre composto,
///   `i = [−2t/y + 2 √((t/y)² − (2t/y − 1)(1 − 100/P))] ÷ (2t/y − 1)`.
pub fn bill_investment_rate(price: f64, days_to_maturity: i64, year: f64) -> Option<f64> {
    if days_to_maturity <= 0 || price <= 0.0 {
        return None;
    }
    let t = days_to_maturity as f64;
    if t <= year / 2.0 {
        return Some((100.0 - price) / price * year / t);
    }
    let ratio = t / year;
    let a = 2.0 * ratio - 1.0;
    let inside = ratio * ratio - a * (1.0 - 100.0 / price);
    (inside >= 0.0 && a != 0.0).then(|| (-2.0 * ratio + 2.0 * inside.sqrt()) / a)
}

/// O inverso da taxa de investimento: o preço do Bill por ela.
pub fn bill_price_from_investment_rate(rate: f64, days_to_maturity: i64, year: f64) -> f64 {
    let t = days_to_maturity as f64;
    if t <= year / 2.0 {
        100.0 / (1.0 + rate * t / year)
    } else {
        100.0 / ((1.0 + rate / 2.0) * (1.0 + (t - year / 2.0) * rate / year))
    }
}

/// Preço sujo por 100 de face (real no TIPS) pela taxa `y` (ao ano,
/// semestral, fração), na liquidação `settle`. Note, Bond e TIPS pela fórmula
/// do Tesouro (31 CFR 356, Appendix B, I):
///
/// `P + AI = [1 ÷ (1 + (r/s)(y/2))] × Σₖ CFₖ × vᵏ⁻¹`, `v = 1 ÷ (1 + y/2)`,
///
/// com `r` = dias da liquidação ao próximo cupom, `s` = dias do período
/// corrente e `CFₖ` o que a k-ésima data da grade paga (cupom e, no
/// vencimento, os 100). A fração do período corrente é juro simples; o resto,
/// composto. Bill pela taxa de investimento ([`bill_price_from_investment_rate`]).
/// `None` a partir do vencimento.
pub fn dirty_price(security: &Security, settle: Date, y: f64) -> Option<f64> {
    let to_maturity = days(settle, security.maturity);
    if to_maturity <= 0 {
        return None;
    }
    if !security.pays_coupon() {
        return Some(bill_price_from_investment_rate(
            y,
            to_maturity,
            bill_year_basis(settle),
        ));
    }
    let (previous, flows) = security.flows_after(settle)?;
    let first = flows.first()?.0;
    let s = days(previous, first) as f64;
    let r = days(settle, first) as f64;
    if s <= 0.0 {
        return None;
    }
    let v = 1.0 / (1.0 + y / 2.0);
    let sum: f64 = flows
        .iter()
        .enumerate()
        .map(|(k, (_, cash))| cash * v.powi(i32::try_from(k).unwrap_or(i32::MAX)))
        .sum();
    Some(sum / (1.0 + (r / s) * (y / 2.0)))
}

/// A taxa (ao ano, semestral, fração) que leva o preço sujo a `dirty`: a
/// rentabilidade até o vencimento. Bissecção entre −50% e 200% ao ano (o
/// preço cai com a taxa). `None` fora disso ou a partir do vencimento.
pub fn yield_from_dirty(security: &Security, settle: Date, dirty: f64) -> Option<f64> {
    let (mut low, mut high) = (-0.5f64, 2.0f64);
    let price_low = dirty_price(security, settle, low)?;
    let price_high = dirty_price(security, settle, high)?;
    if !(price_high..=price_low).contains(&dirty) {
        return None;
    }
    for _ in 0..200 {
        let mid = (low + high) / 2.0;
        if dirty_price(security, settle, mid)? > dirty {
            low = mid;
        } else {
            high = mid;
        }
    }
    Some((low + high) / 2.0)
}

/// Duration modificada, em anos: `−(1/P) × dP/dy`, a variação percentual do
/// preço sujo para cada ponto de taxa, tirada da própria fórmula de preço
/// (diferença central de 0,01 ponto). Com ela, `ΔP/P ≈ −D × Δy`.
pub fn modified_duration(security: &Security, settle: Date, y: f64) -> Option<f64> {
    const STEP: f64 = 0.0001;
    let price = dirty_price(security, settle, y)?;
    let down = dirty_price(security, settle, y - STEP)?;
    let up = dirty_price(security, settle, y + STEP)?;
    (price > 0.0).then(|| (down - up) / (2.0 * STEP * price))
}

/// Current yield, em %: o cupom anual sobre o preço limpo. `None` no Bill.
pub fn current_yield(security: &Security, clean: Decimal) -> Option<Decimal> {
    (security.pays_coupon() && clean > Decimal::ZERO)
        .then(|| (security.coupon_rate * Decimal::ONE_HUNDRED / clean).round_dp(3))
}

// ---------------------------------------------------------------------------
// TIPS
// ---------------------------------------------------------------------------

/// Index ratio do TIPS num dia: o CPI de referência do dia sobre o da dated
/// date, truncado em seis casas e arredondado em cinco (31 CFR 356, Appendix
/// B, III). `None` sem base.
pub fn index_ratio(ref_cpi: Decimal, base: Decimal) -> Option<Decimal> {
    if base <= Decimal::ZERO || ref_cpi <= Decimal::ZERO {
        return None;
    }
    let raw = ref_cpi.checked_div(base)?;
    Some(
        raw.trunc_with_scale(6)
            .round_dp_with_strategy(5, rust_decimal::RoundingStrategy::MidpointAwayFromZero),
    )
}

/// O principal pago no vencimento por 100 de face original: `100 × index
/// ratio`, com o piso de 100 do TIPS (se a inflação acumulada desde a emissão
/// ficar negativa, o Tesouro devolve a face original). Nos outros, 100.
pub fn maturity_principal(index_ratio: Option<Decimal>) -> Decimal {
    let ratio = index_ratio.unwrap_or(Decimal::ONE);
    LOT_FACE * ratio.max(Decimal::ONE)
}

// ---------------------------------------------------------------------------
// A curva
// ---------------------------------------------------------------------------

/// Qual curva do Tesouro americano.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveKind {
    /// "Daily Treasury Par Yield Curve Rates": 1 mês a 30 anos, taxa nominal.
    Nominal,
    /// "Daily Treasury Par Real Yield Curve Rates": 5 a 30 anos, taxa real
    /// (a dos TIPS).
    Real,
}

impl CurveKind {
    pub fn as_str(self) -> &'static str {
        match self {
            CurveKind::Nominal => "nominal",
            CurveKind::Real => "real",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [CurveKind::Nominal, CurveKind::Real]
            .into_iter()
            .find(|k| k.as_str() == value)
    }

    /// A curva que precifica o título.
    pub fn for_security(kind: SecurityKind) -> Self {
        if kind == SecurityKind::Tips {
            CurveKind::Real
        } else {
            CurveKind::Nominal
        }
    }
}

/// A curva de um dia: prazo em anos e taxa par em % ao ano, do prazo mais
/// curto ao mais longo.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    pub kind: CurveKind,
    pub date: Date,
    pub points: Vec<(f64, f64)>,
}

/// `"1 Mo"`, `"1.5 Month"`, `"10 Yr"`, `"5 YR"` → prazo em anos.
pub fn tenor_years(label: &str) -> Option<f64> {
    let text = label.trim().trim_matches('"').to_lowercase();
    let mut parts = text.split_whitespace();
    let number: f64 = parts.next()?.parse().ok()?;
    let unit = parts.next()?;
    if parts.next().is_some() || !number.is_finite() || number <= 0.0 {
        return None;
    }
    match unit {
        "mo" | "month" | "months" => Some(number / 12.0),
        "wk" | "week" | "weeks" => Some(number * 7.0 / 365.0),
        "yr" | "year" | "years" => Some(number),
        _ => None,
    }
}

/// Uma taxa da curva no prazo pedido e se ela foi estendida além das pontas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveRate {
    /// Em % ao ano.
    pub percent: f64,
    /// O prazo ficou fora da curva (antes do primeiro ou depois do último
    /// vértice) e a taxa é a da ponta.
    pub extrapolated: bool,
}

impl Curve {
    /// A taxa no prazo `years`: interpolação linear entre os dois vértices
    /// vizinhos; fora da curva, a taxa da ponta (marcada). `None` sem vértice.
    pub fn rate_at(&self, years: f64) -> Option<CurveRate> {
        let (first, last) = (self.points.first()?, self.points.last()?);
        if years <= first.0 {
            return Some(CurveRate {
                percent: first.1,
                extrapolated: years < first.0,
            });
        }
        if years >= last.0 {
            return Some(CurveRate {
                percent: last.1,
                extrapolated: years > last.0,
            });
        }
        self.points.windows(2).find_map(|w| {
            let ((t0, y0), (t1, y1)) = (w[0], w[1]);
            (years >= t0 && years <= t1 && t1 > t0).then(|| CurveRate {
                percent: y0 + (y1 - y0) * (years - t0) / (t1 - t0),
                extrapolated: false,
            })
        })
    }
}

// ---------------------------------------------------------------------------
// A avaliação
// ---------------------------------------------------------------------------

/// De onde veio a taxa da avaliação.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RateSource {
    /// A curva par do Tesouro no prazo que falta, interpolada.
    Curve(CurveRate),
    /// O preço que a pessoa pagou (a taxa da compra).
    Price,
}

/// O título num dia: preço limpo e sujo, juros acumulados, taxas e duration.
/// Valores por 100 de face; no TIPS, `clean`, `accrued` e `dirty` são os
/// reais (sem a correção) e `adjusted_*` multiplicam pelo index ratio.
#[derive(Debug, Clone, PartialEq)]
pub struct Valuation {
    /// A liquidação: o dia da curva (ou da compra).
    pub settle: Date,
    pub source: RateSource,
    /// Rentabilidade até o vencimento, em % ao ano (semestral, "bond
    /// equivalent"; no Bill, a taxa de investimento; no TIPS, real).
    pub yield_percent: Decimal,
    pub clean: Decimal,
    pub accrued: Decimal,
    pub dirty: Decimal,
    pub index_ratio: Option<Decimal>,
    /// Preço sujo × index ratio (o próprio sujo fora do TIPS): o que um lote
    /// de US$ 100 de face vale, em dólares.
    pub value_per_lot: Decimal,
    /// Current yield, em % (cupom anual ÷ preço limpo); `None` no Bill.
    pub current_yield: Option<Decimal>,
    /// Duration modificada, em anos.
    pub modified_duration: Option<Decimal>,
    /// Bill: a taxa de desconto (actual/360), em %.
    pub discount_rate: Option<Decimal>,
}

fn decimal(value: f64, places: u32) -> Option<Decimal> {
    Decimal::from_f64(value).map(|d| d.round_dp(places))
}

/// Por que o título não tem avaliação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValuationError {
    /// Venceu (ou vence no dia).
    Matured,
    /// TIPS sem CPI de referência para o dia.
    MissingIndexRatio,
    /// A curva não tem vértice.
    EmptyCurve,
    /// A conta não fechou (preço ou taxa fora do intervalo razoável).
    OutOfRange,
}

fn assemble(
    security: &Security,
    settle: Date,
    source: RateSource,
    y: f64,
    clean: Decimal,
    accrued: Decimal,
    index_ratio: Option<Decimal>,
) -> Result<Valuation, ValuationError> {
    let dirty = clean + accrued;
    let ratio = match (security.kind, index_ratio) {
        (SecurityKind::Tips, Some(r)) => Some(r),
        (SecurityKind::Tips, None) => return Err(ValuationError::MissingIndexRatio),
        _ => None,
    };
    let to_maturity = days(settle, security.maturity);
    Ok(Valuation {
        settle,
        source,
        yield_percent: decimal(y * 100.0, 3).ok_or(ValuationError::OutOfRange)?,
        clean,
        accrued,
        dirty,
        index_ratio: ratio,
        value_per_lot: (dirty * ratio.unwrap_or(Decimal::ONE)).round_dp(6),
        current_yield: current_yield(security, clean),
        modified_duration: modified_duration(security, settle, y).and_then(|d| decimal(d, 2)),
        discount_rate: (!security.pays_coupon())
            .then(|| {
                bill_discount_rate(clean.to_f64()?, to_maturity).and_then(|d| decimal(d * 100.0, 3))
            })
            .flatten(),
    })
}

/// A avaliação pela curva par do dia: a taxa da curva no prazo que falta vira
/// a taxa do título, e dela saem o preço e o resto. TIPS pela curva real e o
/// index ratio do dia.
pub fn value_from_curve(
    security: &Security,
    curve: &Curve,
    index_ratio: Option<Decimal>,
) -> Result<Valuation, ValuationError> {
    let settle = curve.date;
    let to_maturity = days(settle, security.maturity);
    if to_maturity <= 0 {
        return Err(ValuationError::Matured);
    }
    let rate = curve
        .rate_at(to_maturity as f64 / 365.25)
        .ok_or(ValuationError::EmptyCurve)?;
    let y = rate.percent / 100.0;
    let dirty = dirty_price(security, settle, y).ok_or(ValuationError::OutOfRange)?;
    let accrued = security.accrued_interest(settle).round_dp(6);
    let clean = decimal(dirty, 6).ok_or(ValuationError::OutOfRange)? - accrued;
    assemble(
        security,
        settle,
        RateSource::Curve(rate),
        y,
        clean,
        accrued,
        index_ratio,
    )
}

/// A avaliação pelo preço limpo (o da compra): a taxa sai do preço.
pub fn value_from_clean(
    security: &Security,
    settle: Date,
    clean: Decimal,
    index_ratio: Option<Decimal>,
) -> Result<Valuation, ValuationError> {
    if days(settle, security.maturity) <= 0 {
        return Err(ValuationError::Matured);
    }
    let accrued = security.accrued_interest(settle).round_dp(6);
    let dirty = (clean + accrued)
        .to_f64()
        .ok_or(ValuationError::OutOfRange)?;
    let y = yield_from_dirty(security, settle, dirty).ok_or(ValuationError::OutOfRange)?;
    assemble(
        security,
        settle,
        RateSource::Price,
        y,
        clean,
        accrued,
        index_ratio,
    )
}

#[cfg(test)]
mod tests;
