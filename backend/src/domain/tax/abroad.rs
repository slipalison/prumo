//! IR das aplicações financeiras no exterior da pessoa física residente: a
//! Lei 14.754/2023 (arts. 2º a 4º, 9º e 15), regulamentada pela IN RFB
//! 2.180/2024 (arts. 8º a 12 e 57), desde 1/1/2024. Regra pura: sem banco,
//! sem rede, sem relógio. As fontes e o que fica de fora estão em
//! `docs/ir.md` § 10.
//!
//! - **Anual**, na declaração de ajuste, separado dos demais rendimentos:
//!   15% sobre a parcela anual dos rendimentos, sem dedução da base (Lei,
//!   art. 2º, § 1º; IN, art. 10). Rendimento é o dividendo, o juro e o ganho
//!   na venda, no resgate, na amortização ou no vencimento, inclusive a
//!   variação cambial do principal (Lei, art. 3º, § 1º, II, e § 2º), pelo
//!   regime de caixa (IN, art. 10, parágrafo único). Sem isenção de pequeno
//!   valor (P&R 640 e 641).
//! - **Perda** compensa com os rendimentos do exterior do mesmo ano e, o que
//!   sobrar, nos anos seguintes, uma vez só, pelo valor nominal (Lei, art.
//!   9º; IN, art. 11; P&R 476).
//! - **Imposto pago no exterior** deduz do imposto daquele rendimento, até a
//!   diferença entre o imposto com e sem ele (Lei, art. 4º, § 1º); o de uma
//!   aplicação não deduz o de outra (IN, art. 12, § 2º) nem passa para outro
//!   ano (art. 4º, § 4º). EUA: reciprocidade (P&R 142).
//! - **Câmbio**: a PTAX de fechamento de venda do dia do fato gerador para o
//!   custo, a venda e o rendimento (Lei, art. 15; IN, art. 57; P&R 171 e
//!   474), e a de compra do dia do pagamento para o imposto pago lá fora
//!   (Lei, art. 4º, § 2º; IN, art. 12, § 3º). A lei não separa o que foi
//!   investido "originalmente em moeda estrangeira": a variação cambial é
//!   rendimento, e a IN 2.180 revogou a IN SRF 118/2000 (art. 58).
//!
//! O custo é o **médio ponderado em reais**, pelo livro (`domain::ledger`)
//! com o câmbio de cada compra trocado pela PTAX de venda do dia; o saldo
//! inicial fica com o câmbio que ele gravou (a data dele é a do cadastro, não
//! a da compra). O que a lei deixa em aberto vira [`AbroadDoubt`] (e, quando
//! não há leitura segura, o número fica **pendente**, sem conta).

use std::collections::{BTreeMap, BTreeSet};

use rust_decimal::Decimal;
use serde::Serialize;
use time::{Date, Duration, Month};

use super::rules::Sourced;
use super::{cents, TaxError};
use crate::domain::income::withholding::UsIncome;
use crate::domain::ledger::{self, Entry, Kind, Position, Step};

/// O primeiro ano da lei (efeitos a partir de 1/1/2024: Lei 14.754/2023, art.
/// 47, II).
pub const FIRST_YEAR: i32 = 2024;

/// A alíquota do IR sobre o rendimento do exterior na declaração anual: 15%
/// (Lei 14.754/2023, art. 2º, § 1º; IN RFB 2.180/2024, art. 10).
pub const ANNUAL_RATE: Decimal = Decimal::from_parts(15, 0, 0, false, 2);

/// Quantos dias, no máximo, a busca da PTAX volta quando a data não tem
/// cotação (fim de semana, feriado): cobre o Carnaval com o fim de semana.
pub const PTAX_LOOKBACK_DAYS: i64 = 7;

/// O código do país na ficha de Bens e Direitos: 249, Estados Unidos.
pub const US_COUNTRY: &str = "249";

// ------------------------------------------------------------------ regra --

/// A regra do exterior de um ano, com a fonte de cada ponto (a tela "O que o
/// Prumo cobre" mostra).
#[derive(Debug, Clone, Serialize)]
pub struct AbroadRules {
    pub year: i32,
    pub rate: Sourced<Decimal>,
    pub annual: Sourced<&'static str>,
    pub losses: Sourced<&'static str>,
    pub foreign_tax: Sourced<&'static str>,
    pub conversion: Sourced<&'static str>,
    pub foreign_tax_conversion: Sourced<&'static str>,
    pub us_reciprocity: Sourced<&'static str>,
}

/// A regra de `year`. Antes de 2024 vale o regime antigo (ganho de capital
/// em moeda estrangeira, MP 2.158-35/2001, art. 24), que o Prumo não calcula;
/// depois de 2026, o ano ainda não foi revisado.
pub fn abroad_rules(year: i32) -> Result<AbroadRules, TaxError> {
    if !(FIRST_YEAR..=2026).contains(&year) {
        return Err(TaxError::NoRulesForYear(year));
    }
    Ok(AbroadRules {
        year,
        rate: Sourced {
            value: ANNUAL_RATE,
            source: "Lei 14.754/2023, art. 2º, § 1º; IN RFB 2.180/2024, art. 10",
        },
        annual: Sourced {
            value: "Na declaração anual, separado dos demais rendimentos, pelo regime de caixa; sem isenção de pequeno valor",
            source: "Lei 14.754/2023, arts. 2º e 3º, § 2º; IN RFB 2.180/2024, art. 10, parágrafo único; P&R 640 e 641",
        },
        losses: Sourced {
            value: "Perda compensa com rendimentos do exterior do mesmo ano e, o que sobrar, dos anos seguintes, uma vez só, sem correção",
            source: "Lei 14.754/2023, art. 9º; IN RFB 2.180/2024, art. 11; P&R 476",
        },
        foreign_tax: Sourced {
            value: "O imposto pago no exterior deduz até o imposto brasileiro sobre aquele rendimento; não passa para outro ano nem para outra aplicação",
            source: "Lei 14.754/2023, art. 4º; IN RFB 2.180/2024, art. 12",
        },
        conversion: Sourced {
            value: "PTAX de fechamento de venda do dia do fato gerador (compra, venda, recebimento)",
            source: "Lei 14.754/2023, art. 15; IN RFB 2.180/2024, art. 57; P&R 171 e 474",
        },
        foreign_tax_conversion: Sourced {
            value: "PTAX de fechamento de compra do dia do pagamento do imposto no exterior",
            source: "Lei 14.754/2023, art. 4º, § 2º; IN RFB 2.180/2024, art. 12, § 3º",
        },
        us_reciprocity: Sourced {
            value: "EUA: reciprocidade de tratamento, o imposto pago lá deduz aqui",
            source: "P&R 142; Ato Declaratório SRF 28/2000",
        },
    })
}

// ------------------------------------------------------------------ PTAX --

/// A PTAX de fechamento de um dia, de compra e de venda (reais por dólar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Ptax {
    pub buy: Decimal,
    pub sell: Decimal,
}

/// A PTAX usada para uma data: a do próprio dia ou, sem cotação nele, a do
/// último dia antes com cotação (`day` diz qual; dúvida § 5.17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Quote {
    pub day: Date,
    pub ptax: Ptax,
}

impl Quote {
    /// A cotação é de outro dia (a data do fato não teve PTAX).
    pub fn shifted(&self, date: Date) -> bool {
        self.day != date
    }
}

/// A PTAX da data, ou a do último dia antes dela com cotação, até
/// [`PTAX_LOOKBACK_DAYS`] dias. `None`: falta a cotação (a série ainda não
/// chegou ao dia, ou a data é anterior a ela).
pub fn ptax_on(table: &BTreeMap<Date, Ptax>, date: Date) -> Option<Quote> {
    let floor = date.saturating_sub(Duration::days(PTAX_LOOKBACK_DAYS));
    table
        .range(floor..=date)
        .next_back()
        .map(|(day, ptax)| Quote {
            day: *day,
            ptax: *ptax,
        })
}

// ---------------------------------------------------------------- entrada --

/// O que a aplicação é, para a ficha de Bens e Direitos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AbroadKind {
    /// Ação de empresa estrangeira (cotada nos EUA).
    Stock,
    /// Cota de ETF cotado nos EUA.
    Etf,
    /// Cota de REIT.
    Reit,
    /// Título do Tesouro americano (ou renda fixa no exterior cotada).
    Treasury,
}

impl AbroadKind {
    /// Grupo e código de Bens e Direitos (dúvida § 5.16: vieram de guias de
    /// corretoras, não da Receita).
    pub fn group_code(self) -> (&'static str, &'static str) {
        match self {
            AbroadKind::Stock | AbroadKind::Reit => ("03", "01"),
            AbroadKind::Etf => ("07", "09"),
            AbroadKind::Treasury => ("04", "02"),
        }
    }
}

/// Um lançamento do livro de um ativo no exterior.
#[derive(Debug, Clone, PartialEq)]
pub struct AbroadLine {
    /// O ticker (o custo médio é por ativo, juntando as carteiras do titular).
    pub key: String,
    pub name: String,
    pub kind: AbroadKind,
    /// A moeda do preço do lançamento (`USD`; `BRL` converte por 1).
    pub currency: String,
    /// O câmbio gravado vale só no saldo inicial; o resto vai pela PTAX.
    pub entry: Entry,
}

/// Um provento recebido de um ativo no exterior, em reais como foi lançado.
#[derive(Debug, Clone, PartialEq)]
pub struct AbroadPayment {
    pub key: String,
    pub name: String,
    pub kind: AbroadKind,
    /// O tipo de rendimento americano; `None`: devolução de capital ou
    /// "outro" de ação e REIT, que o Prumo não sabe classificar.
    pub income: Option<UsIncome>,
    pub pay_date: Date,
    /// Bruto e retido lá fora, em reais (o Prumo guarda o provento em reais).
    pub gross: Decimal,
    pub withheld: Decimal,
}

/// De onde a conta parte: o prejuízo do exterior em 1º de janeiro de `year`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbroadStart {
    pub year: i32,
    pub loss: Decimal,
}

impl Default for AbroadStart {
    fn default() -> Self {
        Self {
            year: FIRST_YEAR,
            loss: Decimal::ZERO,
        }
    }
}

pub struct AbroadInput<'a> {
    pub lines: &'a [AbroadLine],
    pub payments: &'a [AbroadPayment],
    pub ptax: &'a BTreeMap<Date, Ptax>,
    pub start: AbroadStart,
}

// ------------------------------------------------------------------ saída --

/// Por que algo do exterior ficou fora da conta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AbroadSkipReason {
    /// Falta a PTAX do dia de um negócio (`date`): sem ela não há custo em
    /// reais. O ativo sai até a série chegar.
    MissingPtax,
    /// Saldo inicial sem preço: sem custo não há ganho. O ativo sai.
    UnknownCost,
    /// O livro do ativo não fecha (venda maior que a posição). O ativo sai.
    LedgerInconsistent,
    /// Transferência com outro titular: pendente, como no IR da B3 (§ 5.15).
    TransferBetweenTaxpayers,
    /// Renda fixa internacional lançada por valor: o Prumo não tem o valor
    /// em dólar de cada aplicação e resgate.
    ValueOnly,
    /// Provento de amortização (devolução de capital) ou "outro" de ação e
    /// REIT: o Prumo não sabe se é rendimento.
    UnclassifiedPayment,
}

/// Uma linha de "não calculado" do exterior.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AbroadSkipped {
    pub subject: String,
    pub date: Option<Date>,
    pub reason: AbroadSkipReason,
    pub amount: Option<Decimal>,
}

/// O que a lei deixa em aberto (`docs/ir.md` § 5, 16 a 21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AbroadDoubt {
    /// § 5.16: grupo e código de Bens e Direitos e o país 249.
    AbroadCodes,
    /// § 5.17: dia sem PTAX (fim de semana, feriado): a do dia útil antes.
    AbroadPtaxPreviousDay,
    /// § 5.18: custo pela PTAX de venda (IN e P&R) ou de compra (Perguntas e
    /// Respostas da Fazenda, item 21).
    AbroadCostQuote,
    /// § 5.19: custo médio ponderado (a lei não diz para aplicação
    /// financeira).
    AbroadAverageCost,
    /// § 5.20: perda que come parte dos rendimentos com imposto pago lá fora:
    /// o limite da dedução por rendimento não sai sem escolher a ordem. A
    /// dedução e o imposto ficam pendentes.
    AbroadCreditWithLoss,
    /// § 5.21: o campo "Imposto pago no exterior" leva o que reteve ou só o
    /// que deduz?
    AbroadForeignTaxField,
    /// § 5.22: os juros acumulados pagos na compra de um Treasury (o preço
    /// sujo) entram no custo de aquisição, e o cupom inteiro é rendimento; a
    /// lei não diz se essa parte abate o primeiro cupom.
    AbroadAccruedInterest,
}

/// Avisos do exterior (não são dúvida jurídica: são limites do dado).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AbroadNotice {
    /// O provento está em reais como a pessoa lançou: a lei converte o valor
    /// em dólar pela PTAX de venda do dia do pagamento (e o imposto, pela de
    /// compra). A PTAX do dia vai ao lado para conferir.
    PaymentInReais,
    /// O saldo inicial entrou com o câmbio gravado nele (a data dele é a do
    /// cadastro, não a da compra): confira com a declaração do ano anterior.
    OpeningAtRecordedRate,
    /// Um ajuste manual mudou a quantidade sem mexer no custo.
    AdjustmentKeepsCost,
    /// Imposto retido sobre juro de Treasury, que é isento lá: seria
    /// restituível nos EUA e não deduz aqui (Lei 14.754/2023, art. 4º, § 3º);
    /// a dedução fica pendente.
    RefundableWithholding,
}

/// Como o ativo saiu (o fato gerador do ganho).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RealizationKind {
    Sale,
    Redemption,
    Amortization,
}

/// Uma venda, resgate ou amortização no ano, com o ganho (ou a perda) em
/// reais.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Realization {
    pub key: String,
    pub date: Date,
    pub kind: RealizationKind,
    pub quantity: Decimal,
    /// O valor na moeda do negócio, líquido das taxas.
    pub foreign_proceeds: Decimal,
    pub currency: String,
    /// A PTAX usada (venda); `None` em reais.
    pub quote: Option<Quote>,
    pub proceeds: Decimal,
    pub cost: Decimal,
    pub result: Decimal,
}

/// Um dividendo ou juro recebido no ano.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IncomeLine {
    pub key: String,
    pub name: String,
    pub income: UsIncome,
    pub pay_date: Date,
    pub gross: Decimal,
    pub foreign_tax: Decimal,
    /// 15% do bruto: o teto da dedução quando o rendimento entra inteiro na
    /// base.
    pub credit_limit: Decimal,
    /// A PTAX do dia do pagamento, para conferir a conversão.
    pub quote: Option<Quote>,
}

/// A apuração do ano.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AbroadSummary {
    /// Soma dos ganhos e das perdas nas vendas, resgates e amortizações.
    pub gains: Decimal,
    pub losses: Decimal,
    /// Dividendos e juros.
    pub income: Decimal,
    /// Prejuízo de anos anteriores que entrou no ano.
    pub carried_in: Decimal,
    /// Base: rendimentos − perdas, sem ficar negativa.
    pub base: Decimal,
    pub rate: Decimal,
    pub tax_before_credit: Decimal,
    /// O imposto pago lá fora sobre os rendimentos do ano.
    pub foreign_tax_paid: Decimal,
    /// A dedução; `None` quando fica pendente (§ 5.20 ou retenção
    /// restituível).
    pub credit: Option<Decimal>,
    /// O imposto que vai na declaração; `None` com a dedução pendente.
    pub tax_due: Option<Decimal>,
    /// Prejuízo que passa para o ano seguinte.
    pub carried_out: Decimal,
}

/// Um bem no exterior para a ficha de Bens e Direitos, com o quadro
/// "Aplicação Financeira" do ano.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AbroadAsset {
    pub key: String,
    pub name: String,
    pub kind: AbroadKind,
    pub group: &'static str,
    pub code: &'static str,
    pub country: &'static str,
    pub currency: String,
    /// A posição em 31/12 do ano anterior e do ano (zero sem posição).
    pub previous: Holding,
    pub current: Holding,
    /// "Rendimento ou Perda": ganho ou perda nas vendas mais os proventos do
    /// ano, deste bem.
    pub result: Decimal,
    /// O imposto que reteve lá fora no ano e o que dele deduz (até 15% de
    /// cada rendimento: § 5.21).
    pub foreign_tax: Decimal,
    pub foreign_tax_deductible: Decimal,
}

/// A posição em 31/12: quantidade, custo em reais (o valor da ficha) e o
/// custo na moeda estrangeira (para a discriminação; `None` com moedas
/// misturadas).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Holding {
    pub quantity: Decimal,
    pub cost: Decimal,
    pub foreign_cost: Option<Decimal>,
}

impl Holding {
    const EMPTY: Holding = Holding {
        quantity: Decimal::ZERO,
        cost: Decimal::ZERO,
        foreign_cost: Some(Decimal::ZERO),
    };
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AbroadReport {
    pub year: i32,
    pub realizations: Vec<Realization>,
    pub incomes: Vec<IncomeLine>,
    pub summary: AbroadSummary,
    pub assets: Vec<AbroadAsset>,
    pub skipped: Vec<AbroadSkipped>,
    pub notices: Vec<AbroadNotice>,
    pub doubts: Vec<AbroadDoubt>,
}

// ------------------------------------------------------------------ conta --

/// O livro de um ativo, convertido: os passos em reais (PTAX de venda de
/// cada negócio) e em moeda estrangeira.
struct Converted {
    key: String,
    name: String,
    kind: AbroadKind,
    currency: String,
    brl: Vec<Step>,
    foreign: Option<Vec<Step>>,
    quotes: BTreeMap<(Date, i64), Quote>,
    opening: bool,
    adjustment: bool,
    shifted: bool,
}

fn needs_quote(entry: &Entry) -> bool {
    matches!(
        entry.kind,
        Kind::Buy | Kind::Sell | Kind::Redemption | Kind::Amortization | Kind::Bonus
    ) && entry.unit_price.is_some()
}

fn convert(group: &[&AbroadLine], ptax: &BTreeMap<Date, Ptax>) -> Result<Converted, AbroadSkipped> {
    let first = group[0];
    let skip = |date: Option<Date>, reason| AbroadSkipped {
        subject: first.key.clone(),
        date,
        reason,
        amount: None,
    };
    let mut brl = Vec::with_capacity(group.len());
    let mut foreign = Vec::with_capacity(group.len());
    let mut quotes = BTreeMap::new();
    let mut shifted = false;
    let same_currency = group.iter().all(|l| l.currency == first.currency);
    for line in group {
        let mut entry = line.entry.clone();
        if line.currency != "BRL" && needs_quote(&entry) {
            let quote = ptax_on(ptax, entry.trade_date)
                .ok_or_else(|| skip(Some(entry.trade_date), AbroadSkipReason::MissingPtax))?;
            shifted |= quote.shifted(entry.trade_date);
            quotes.insert((entry.trade_date, entry.seq), quote);
            entry.fx_rate = quote.ptax.sell;
        } else if line.currency == "BRL" {
            entry.fx_rate = Decimal::ONE;
        }
        let mut native = line.entry.clone();
        native.fx_rate = Decimal::ONE;
        brl.push(entry);
        foreign.push(native);
    }
    let brl = ledger::replay(&brl).map_err(|_| skip(None, AbroadSkipReason::LedgerInconsistent))?;
    if brl.iter().any(|s| s.position.cost_basis.is_none()) {
        return Err(skip(None, AbroadSkipReason::UnknownCost));
    }
    let foreign = if same_currency && first.currency != "BRL" {
        ledger::replay(&foreign).ok()
    } else {
        None
    };
    Ok(Converted {
        key: first.key.clone(),
        name: first.name.clone(),
        kind: first.kind,
        currency: first.currency.clone(),
        opening: group
            .iter()
            .any(|l| l.entry.kind == Kind::Opening && l.currency != "BRL"),
        adjustment: group.iter().any(|l| l.entry.kind == Kind::Adjustment),
        brl,
        foreign,
        quotes,
        shifted,
    })
}

fn year_end(year: i32) -> Date {
    Date::from_calendar_date(year, Month::December, 31).unwrap_or(Date::MAX)
}

fn position_at(steps: &[Step], day: Date) -> Position {
    steps
        .iter()
        .take_while(|s| s.entry.trade_date <= day)
        .last()
        .map_or(Position::EMPTY, |s| s.position)
}

fn holding(converted: &Converted, day: Date) -> Holding {
    let brl = position_at(&converted.brl, day);
    let foreign = converted
        .foreign
        .as_ref()
        .map(|steps| position_at(steps, day));
    if brl.quantity.is_zero() {
        return Holding::EMPTY;
    }
    Holding {
        quantity: brl.quantity,
        cost: cents(brl.cost_basis.unwrap_or_default()),
        foreign_cost: foreign.and_then(|p| p.cost_basis).map(cents),
    }
}

fn realizations(converted: &Converted) -> Vec<Realization> {
    converted
        .brl
        .iter()
        .filter_map(|step| {
            let kind = match step.entry.kind {
                Kind::Sell => RealizationKind::Sale,
                Kind::Redemption => RealizationKind::Redemption,
                Kind::Amortization => RealizationKind::Amortization,
                _ => return None,
            };
            if step.entry.trade_date.year() < FIRST_YEAR {
                return None;
            }
            let result = step.realized?;
            let price = step.entry.unit_price.unwrap_or_default();
            let native_fees = if kind == RealizationKind::Amortization {
                Decimal::ZERO
            } else {
                step.entry.fees
            };
            let foreign_proceeds = step.entry.quantity * price - native_fees;
            let proceeds = foreign_proceeds * step.entry.fx_rate;
            Some(Realization {
                key: converted.key.clone(),
                date: step.entry.trade_date,
                kind,
                quantity: step.entry.quantity,
                foreign_proceeds: cents(foreign_proceeds),
                currency: converted.currency.clone(),
                quote: converted
                    .quotes
                    .get(&(step.entry.trade_date, step.entry.seq))
                    .copied(),
                proceeds: cents(proceeds),
                cost: cents(proceeds - result),
                result: cents(result),
            })
        })
        .collect()
}

/// Ganhos, perdas e rendimentos de um ano.
#[derive(Debug, Default, Clone, Copy)]
struct YearTotals {
    gains: Decimal,
    losses: Decimal,
    income: Decimal,
}

/// O ano: base, imposto, dedução e prejuízo que passa adiante.
fn summarize(
    totals: YearTotals,
    carried_in: Decimal,
    rate: Decimal,
    incomes: &[IncomeLine],
    refundable: bool,
) -> (AbroadSummary, bool) {
    let positive = totals.gains + totals.income;
    let negative = totals.losses + carried_in;
    let base = (positive - negative).max(Decimal::ZERO);
    let carried_out = (negative - positive).max(Decimal::ZERO);
    let tax = cents(base * rate);
    let taxed: Vec<&IncomeLine> = incomes
        .iter()
        .filter(|l| l.foreign_tax > Decimal::ZERO)
        .collect();
    let foreign_tax_paid: Decimal = taxed.iter().map(|l| l.foreign_tax).sum();
    let taxed_gross: Decimal = taxed.iter().map(|l| l.gross).sum();
    // Cada rendimento com imposto lá fora entra inteiro na base quando a base
    // cobre todos eles: o teto de cada um é 15% dele (Lei, art. 4º, § 1º).
    // Com a perda comendo parte deles, o teto depende da ordem (§ 5.20). Sem
    // base, não há imposto a deduzir: a dedução é zero, sem dúvida.
    let ambiguous = base > Decimal::ZERO && base < taxed_gross;
    let credit = (!ambiguous && !refundable).then(|| {
        taxed
            .iter()
            .map(|l| l.foreign_tax.min(l.credit_limit))
            .sum::<Decimal>()
            .min(tax)
    });
    (
        AbroadSummary {
            gains: cents(totals.gains),
            losses: cents(totals.losses),
            income: cents(totals.income),
            carried_in: cents(carried_in),
            base: cents(base),
            rate,
            tax_before_credit: tax,
            foreign_tax_paid,
            credit,
            tax_due: credit.map(|c| (tax - c).max(Decimal::ZERO)),
            carried_out: cents(carried_out),
        },
        ambiguous && foreign_tax_paid > Decimal::ZERO,
    )
}

/// A apuração do exterior de `year` para um titular.
pub fn assess(input: &AbroadInput<'_>, year: i32) -> Result<AbroadReport, TaxError> {
    let rules = abroad_rules(year)?;
    let start = AbroadStart {
        year: input.start.year.max(FIRST_YEAR),
        loss: input.start.loss,
    };
    if year < start.year {
        return Err(TaxError::InvalidYearRange {
            first: start.year,
            last: year,
        });
    }
    let rate = rules.rate.value;
    let mut groups: BTreeMap<&str, Vec<&AbroadLine>> = BTreeMap::new();
    for line in input.lines {
        groups.entry(line.key.as_str()).or_default().push(line);
    }
    let mut skipped = Vec::new();
    let mut notices = BTreeSet::new();
    let mut doubts = BTreeSet::new();
    let mut converted = Vec::new();
    for group in groups.values_mut() {
        group.sort_by(|a, b| ledger::ledger_order(&a.entry, &b.entry));
        match convert(group, input.ptax) {
            Ok(c) => converted.push(c),
            Err(s) => skipped.push(s),
        }
    }
    let out: BTreeSet<String> = skipped.iter().map(|s| s.subject.clone()).collect();

    let all_realizations: Vec<Realization> = converted.iter().flat_map(realizations).collect();
    let mut all_incomes = Vec::new();
    for payment in input.payments {
        if out.contains(&payment.key) {
            continue;
        }
        let Some(income) = payment.income else {
            if payment.pay_date.year() == year {
                skipped.push(AbroadSkipped {
                    subject: payment.key.clone(),
                    date: Some(payment.pay_date),
                    reason: AbroadSkipReason::UnclassifiedPayment,
                    amount: Some(payment.gross),
                });
            }
            continue;
        };
        if payment.pay_date.year() < FIRST_YEAR {
            continue;
        }
        all_incomes.push(IncomeLine {
            key: payment.key.clone(),
            name: payment.name.clone(),
            income,
            pay_date: payment.pay_date,
            gross: payment.gross,
            foreign_tax: payment.withheld,
            credit_limit: cents(payment.gross * rate),
            quote: ptax_on(input.ptax, payment.pay_date),
        });
    }

    // O prejuízo atravessa os anos desde o saldo de partida.
    let mut totals: BTreeMap<i32, YearTotals> = BTreeMap::new();
    for r in &all_realizations {
        let t = totals.entry(r.date.year()).or_default();
        if r.result >= Decimal::ZERO {
            t.gains += r.result;
        } else {
            t.losses -= r.result;
        }
    }
    for line in &all_incomes {
        totals.entry(line.pay_date.year()).or_default().income += line.gross;
    }
    let mut carried = start.loss;
    for y in start.year..year {
        let t = totals.get(&y).copied().unwrap_or_default();
        carried = (t.losses + carried - t.gains - t.income).max(Decimal::ZERO);
    }

    let realizations: Vec<Realization> = all_realizations
        .into_iter()
        .filter(|r| r.date.year() == year)
        .collect();
    let incomes: Vec<IncomeLine> = all_incomes
        .into_iter()
        .filter(|l| l.pay_date.year() == year)
        .collect();
    let refundable = incomes
        .iter()
        .any(|l| l.income == UsIncome::TreasuryInterest && l.foreign_tax > Decimal::ZERO);
    let (summary, credit_doubt) = summarize(
        totals.get(&year).copied().unwrap_or_default(),
        carried,
        rate,
        &incomes,
        refundable,
    );

    let assets = assets_of(&converted, &realizations, &incomes, year);

    if !incomes.is_empty() {
        notices.insert(AbroadNotice::PaymentInReais);
    }
    if refundable {
        notices.insert(AbroadNotice::RefundableWithholding);
    }
    for c in &converted {
        if c.opening {
            notices.insert(AbroadNotice::OpeningAtRecordedRate);
        }
        if c.adjustment {
            notices.insert(AbroadNotice::AdjustmentKeepsCost);
        }
    }
    if !assets.is_empty() {
        doubts.insert(AbroadDoubt::AbroadCodes);
        doubts.insert(AbroadDoubt::AbroadCostQuote);
        doubts.insert(AbroadDoubt::AbroadAverageCost);
    }
    if converted.iter().any(|c| c.shifted)
        || incomes
            .iter()
            .any(|l| l.quote.is_some_and(|q| q.shifted(l.pay_date)))
    {
        doubts.insert(AbroadDoubt::AbroadPtaxPreviousDay);
    }
    if credit_doubt {
        doubts.insert(AbroadDoubt::AbroadCreditWithLoss);
    }
    if summary.foreign_tax_paid > Decimal::ZERO {
        doubts.insert(AbroadDoubt::AbroadForeignTaxField);
    }
    if assets.iter().any(|a| a.kind == AbroadKind::Treasury) {
        doubts.insert(AbroadDoubt::AbroadAccruedInterest);
    }

    Ok(AbroadReport {
        year,
        realizations,
        incomes,
        summary,
        assets,
        skipped,
        notices: notices.into_iter().collect(),
        doubts: doubts.into_iter().collect(),
    })
}

/// Os bens com posição em 31/12 do ano anterior ou do ano, ou com rendimento
/// no ano (um provento que caiu depois da venda ainda vai num bem).
fn assets_of(
    converted: &[Converted],
    realizations: &[Realization],
    incomes: &[IncomeLine],
    year: i32,
) -> Vec<AbroadAsset> {
    converted
        .iter()
        .filter_map(|c| {
            let previous = holding(c, year_end(year - 1));
            let current = holding(c, year_end(year));
            let sold: Decimal = realizations
                .iter()
                .filter(|r| r.key == c.key)
                .map(|r| r.result)
                .sum();
            let paid: Vec<&IncomeLine> = incomes.iter().filter(|l| l.key == c.key).collect();
            let touched = !paid.is_empty() || realizations.iter().any(|r| r.key == c.key);
            if previous.quantity.is_zero() && current.quantity.is_zero() && !touched {
                return None;
            }
            let (group, code) = c.kind.group_code();
            Some(AbroadAsset {
                key: c.key.clone(),
                name: c.name.clone(),
                kind: c.kind,
                group,
                code,
                country: US_COUNTRY,
                currency: c.currency.clone(),
                previous,
                current,
                result: cents(sold + paid.iter().map(|l| l.gross).sum::<Decimal>()),
                foreign_tax: paid.iter().map(|l| l.foreign_tax).sum(),
                foreign_tax_deductible: paid
                    .iter()
                    .map(|l| l.foreign_tax.min(l.credit_limit))
                    .sum(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
