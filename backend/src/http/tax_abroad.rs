//! `GET /tax/abroad/{year}`: o IR das aplicações financeiras no exterior do
//! titular (Lei 14.754/2023): a apuração anual, as vendas e os proventos do
//! ano, os bens do exterior para Bens e Direitos (com o quadro "Aplicação
//! Financeira"), o que ficou fora e as dúvidas. A regra mora em
//! `domain::tax::abroad`; aqui só a ponte com o livro e os proventos.
//!
//! Por titular, como o resto do IR (`TaxScope`): o livro de todas as carteiras
//! dele, o custo médio por ticker juntando as carteiras, e o prejuízo dele.

use std::collections::{BTreeMap, BTreeSet};

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::Serialize;
use time::{Date, Duration};

use super::dto::decimal_out;
use super::tax::{tax_error, today};
use super::taxpayers::{TaxScope, TaxpayerDto};
use super::{ApiPath, AppState};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::income::withholding::{us_income, Origin, UsIncome};
use crate::domain::tax::abroad::{
    abroad_rules, assess, AbroadAsset, AbroadDoubt, AbroadInput, AbroadKind, AbroadLine,
    AbroadNotice, AbroadPayment, AbroadRules, AbroadSkipReason, AbroadSkipped, AbroadStart,
    AbroadSummary, Holding, IncomeLine, Quote, Realization, RealizationKind, FIRST_YEAR,
    PTAX_LOOKBACK_DAYS,
};
use crate::domain::tax::rules::Sourced;
use crate::error::ApiResult;
use crate::store::tax_abroad::{AbroadIncomeRow, AbroadLedgerRow};
use crate::store::Store;

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// O último ano com a regra do exterior revisada.
pub const LAST_YEAR: i32 = 2026;

// ----------------------------------------------------------------- ponte --

/// O que a aplicação é, pela classe e pelo nome: a ação com "ETF" no nome é
/// ETF (o Yahoo põe no nome: "SPDR S&P 500 ETF Trust").
pub fn abroad_kind(class: AssetClass, name: &str) -> AbroadKind {
    match class {
        AssetClass::UsReits => AbroadKind::Reit,
        AssetClass::IntlFixedIncome => AbroadKind::Treasury,
        _ if name
            .to_uppercase()
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word == "ETF") =>
        {
            AbroadKind::Etf
        }
        _ => AbroadKind::Stock,
    }
}

/// Se o lançamento é de ativo do exterior: o mercado americano; sem o ativo
/// (removido), a moeda (dólar é do exterior; real é BDR ou ETF da B3). `None`
/// fora do exterior; `Some(false)`: do exterior mas lançado por valor (renda
/// fixa sem cotação).
fn abroad_market(row: &AbroadLedgerRow) -> Option<bool> {
    match row.market {
        // O Treasury pelo CUSIP: comprado em dólar, como a ação americana.
        Some(Market::Us | Market::UsTreasury) => Some(true),
        Some(Market::Manual) if row.class == AssetClass::IntlFixedIncome => Some(false),
        Some(Market::B3 | Market::Treasury | Market::Crypto | Market::Manual) => None,
        None => (row.currency != "BRL").then_some(true),
    }
}

/// O livro do exterior do titular, do jeito que o domínio recebe.
#[derive(Debug, Default)]
pub struct AbroadBook {
    pub lines: Vec<AbroadLine>,
    pub skipped: Vec<AbroadSkipped>,
    /// A classe de cada ticker do exterior (casa o provento de ativo
    /// removido).
    pub classes: BTreeMap<String, AssetClass>,
}

impl AbroadBook {
    /// Os tickers que a conta do exterior cobre (inclusive os pendentes):
    /// saem do "não calculado" do IR da B3.
    pub fn keys(&self) -> BTreeSet<String> {
        self.classes.keys().cloned().collect()
    }
}

/// Separa o livro do exterior: o ticker com transferência para outro titular
/// fica pendente (`pending`), e a renda fixa por valor também.
pub fn book(rows: &[AbroadLedgerRow], pending: &BTreeSet<String>) -> AbroadBook {
    let mut out = AbroadBook::default();
    let mut value_only = BTreeSet::new();
    for row in rows {
        let Some(priced) = abroad_market(row) else {
            continue;
        };
        out.classes.insert(row.key.clone(), row.class);
        if !priced {
            value_only.insert(row.key.clone());
            continue;
        }
        if pending.contains(&row.key) {
            continue;
        }
        out.lines.push(AbroadLine {
            key: row.key.clone(),
            name: row.name.clone(),
            kind: abroad_kind(row.class, &row.name),
            currency: row.currency.clone(),
            entry: row.entry.clone(),
        });
    }
    out.skipped.extend(
        pending
            .iter()
            .filter(|key| out.classes.contains_key(*key))
            .map(|key| AbroadSkipped {
                subject: key.clone(),
                date: None,
                reason: AbroadSkipReason::TransferBetweenTaxpayers,
                amount: None,
            }),
    );
    out.skipped
        .extend(value_only.into_iter().map(|key| AbroadSkipped {
            subject: key,
            date: None,
            reason: AbroadSkipReason::ValueOnly,
            amount: None,
        }));
    out
}

/// Os proventos do exterior: de ativo cotado nos EUA, ou de ativo removido
/// cujo ticker está no livro do exterior.
pub fn payments(rows: &[AbroadIncomeRow], book: &AbroadBook) -> Vec<AbroadPayment> {
    rows.iter()
        .filter_map(|row| {
            let class = match row.asset {
                Some((class, Market::Us | Market::UsTreasury)) => class,
                Some(_) => return None,
                None => *book.classes.get(&row.key)?,
            };
            Some(AbroadPayment {
                key: row.key.clone(),
                name: row.name.clone(),
                kind: abroad_kind(class, &row.name),
                income: us_income(Origin::Us(class), row.kind),
                pay_date: row.pay_date,
                gross: row.gross,
                withheld: row.withholding,
            })
        })
        .collect()
}

/// Os tickers do exterior do titular (para o IR da B3 não os listar como
/// "não calculado" nem pôr o provento de ativo removido como dividendo
/// brasileiro).
pub(crate) async fn abroad_keys(store: &Store, scope: &TaxScope) -> ApiResult<BTreeSet<String>> {
    let rows = store.abroad_ledger(&scope.portfolios).await?;
    Ok(book(&rows, &BTreeSet::new()).keys())
}

// ------------------------------------------------------------------ saída --

#[derive(Debug, Serialize)]
pub struct QuoteDto {
    #[serde(with = "iso_date")]
    pub day: Date,
    #[serde(with = "decimal_out")]
    pub buy: Decimal,
    #[serde(with = "decimal_out")]
    pub sell: Decimal,
}

impl From<&Quote> for QuoteDto {
    fn from(q: &Quote) -> Self {
        Self {
            day: q.day,
            buy: q.ptax.buy,
            sell: q.ptax.sell,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct RealizationDto {
    pub symbol: String,
    #[serde(with = "iso_date")]
    pub date: Date,
    pub kind: RealizationKind,
    #[serde(with = "decimal_out")]
    pub quantity: Decimal,
    #[serde(with = "decimal_out")]
    pub foreign_proceeds: Decimal,
    pub currency: String,
    pub ptax: Option<QuoteDto>,
    #[serde(with = "decimal_out")]
    pub proceeds: Decimal,
    #[serde(with = "decimal_out")]
    pub cost: Decimal,
    #[serde(with = "decimal_out")]
    pub result: Decimal,
}

impl From<&Realization> for RealizationDto {
    fn from(r: &Realization) -> Self {
        Self {
            symbol: r.key.clone(),
            date: r.date,
            kind: r.kind,
            quantity: r.quantity,
            foreign_proceeds: r.foreign_proceeds,
            currency: r.currency.clone(),
            ptax: r.quote.as_ref().map(QuoteDto::from),
            proceeds: r.proceeds,
            cost: r.cost,
            result: r.result,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct IncomeLineDto {
    pub symbol: String,
    pub name: String,
    pub income: UsIncome,
    #[serde(with = "iso_date")]
    pub pay_date: Date,
    #[serde(with = "decimal_out")]
    pub gross: Decimal,
    #[serde(with = "decimal_out")]
    pub foreign_tax: Decimal,
    #[serde(with = "decimal_out")]
    pub credit_limit: Decimal,
    pub ptax: Option<QuoteDto>,
}

impl From<&IncomeLine> for IncomeLineDto {
    fn from(l: &IncomeLine) -> Self {
        Self {
            symbol: l.key.clone(),
            name: l.name.clone(),
            income: l.income,
            pay_date: l.pay_date,
            gross: l.gross,
            foreign_tax: l.foreign_tax,
            credit_limit: l.credit_limit,
            ptax: l.quote.as_ref().map(QuoteDto::from),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SummaryDto {
    #[serde(with = "decimal_out")]
    pub gains: Decimal,
    #[serde(with = "decimal_out")]
    pub losses: Decimal,
    #[serde(with = "decimal_out")]
    pub income: Decimal,
    #[serde(with = "decimal_out")]
    pub carried_in: Decimal,
    #[serde(with = "decimal_out")]
    pub base: Decimal,
    #[serde(with = "decimal_out")]
    pub rate: Decimal,
    #[serde(with = "decimal_out")]
    pub tax_before_credit: Decimal,
    #[serde(with = "decimal_out")]
    pub foreign_tax_paid: Decimal,
    #[serde(with = "decimal_out::option")]
    pub credit: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub tax_due: Option<Decimal>,
    #[serde(with = "decimal_out")]
    pub carried_out: Decimal,
}

impl From<&AbroadSummary> for SummaryDto {
    fn from(s: &AbroadSummary) -> Self {
        Self {
            gains: s.gains,
            losses: s.losses,
            income: s.income,
            carried_in: s.carried_in,
            base: s.base,
            rate: s.rate,
            tax_before_credit: s.tax_before_credit,
            foreign_tax_paid: s.foreign_tax_paid,
            credit: s.credit,
            tax_due: s.tax_due,
            carried_out: s.carried_out,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct HoldingDto {
    #[serde(with = "decimal_out")]
    pub quantity: Decimal,
    #[serde(with = "decimal_out")]
    pub cost: Decimal,
    #[serde(with = "decimal_out::option")]
    pub foreign_cost: Option<Decimal>,
}

impl From<&Holding> for HoldingDto {
    fn from(h: &Holding) -> Self {
        Self {
            quantity: h.quantity,
            cost: h.cost,
            foreign_cost: h.foreign_cost,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AbroadAssetDto {
    pub symbol: String,
    pub name: String,
    pub kind: AbroadKind,
    pub group: &'static str,
    pub code: &'static str,
    /// Localização (país): 249, Estados Unidos.
    pub country_code: &'static str,
    pub currency: String,
    /// Situação em 31/12 do ano anterior e do ano (custo em reais).
    pub previous: HoldingDto,
    pub current: HoldingDto,
    /// "Rendimento ou Perda" do quadro Aplicação Financeira.
    #[serde(with = "decimal_out")]
    pub result: Decimal,
    /// "Imposto pago no exterior": o retido e o que dele deduz (§ 5.21).
    #[serde(with = "decimal_out")]
    pub foreign_tax: Decimal,
    #[serde(with = "decimal_out")]
    pub foreign_tax_deductible: Decimal,
}

impl From<&AbroadAsset> for AbroadAssetDto {
    fn from(a: &AbroadAsset) -> Self {
        Self {
            symbol: a.key.clone(),
            name: a.name.clone(),
            kind: a.kind,
            group: a.group,
            code: a.code,
            country_code: a.country,
            currency: a.currency.clone(),
            previous: HoldingDto::from(&a.previous),
            current: HoldingDto::from(&a.current),
            result: a.result,
            foreign_tax: a.foreign_tax,
            foreign_tax_deductible: a.foreign_tax_deductible,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AbroadSkippedDto {
    pub subject: String,
    #[serde(with = "iso_date::option")]
    pub date: Option<Date>,
    pub reason: AbroadSkipReason,
    #[serde(with = "decimal_out::option")]
    pub amount: Option<Decimal>,
}

impl From<&AbroadSkipped> for AbroadSkippedDto {
    fn from(s: &AbroadSkipped) -> Self {
        Self {
            subject: s.subject.clone(),
            date: s.date,
            reason: s.reason,
            amount: s.amount,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct RuleDto {
    pub text: &'static str,
    pub source: &'static str,
}

impl From<&Sourced<&'static str>> for RuleDto {
    fn from(s: &Sourced<&'static str>) -> Self {
        Self {
            text: s.value,
            source: s.source,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AbroadRulesDto {
    #[serde(with = "decimal_out")]
    pub rate: Decimal,
    pub rate_source: &'static str,
    pub items: Vec<RuleDto>,
}

impl From<&AbroadRules> for AbroadRulesDto {
    fn from(r: &AbroadRules) -> Self {
        Self {
            rate: r.rate.value,
            rate_source: r.rate.source,
            items: [
                &r.annual,
                &r.losses,
                &r.foreign_tax,
                &r.conversion,
                &r.foreign_tax_conversion,
                &r.us_reciprocity,
            ]
            .into_iter()
            .map(RuleDto::from)
            .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AbroadDto {
    pub taxpayer: TaxpayerDto,
    pub year: i32,
    /// Os anos com a regra do exterior (a lei vale desde 2024).
    pub covered_years: Vec<i32>,
    /// O ano de partida da conta (o saldo de antes do Prumo, ou 2024).
    pub since_year: i32,
    pub rules: AbroadRulesDto,
    pub summary: SummaryDto,
    pub realizations: Vec<RealizationDto>,
    pub incomes: Vec<IncomeLineDto>,
    pub assets: Vec<AbroadAssetDto>,
    pub skipped: Vec<AbroadSkippedDto>,
    pub notices: Vec<AbroadNotice>,
    pub doubts: Vec<AbroadDoubt>,
    /// O último dia com PTAX guardada (`null`: a série ainda não chegou).
    #[serde(with = "iso_date::option")]
    pub ptax_through: Option<Date>,
}

// ----------------------------------------------------------------- rota --

fn covered_years() -> Vec<i32> {
    (FIRST_YEAR..=LAST_YEAR).collect()
}

/// A janela de PTAX que a conta pede: do primeiro negócio (ou provento) a
/// 31/12 do ano, com a semana anterior para o dia sem cotação.
fn ptax_window(
    lines: &[AbroadLine],
    payments: &[AbroadPayment],
    year: i32,
) -> Option<(Date, Date)> {
    let first = lines
        .iter()
        .map(|l| l.entry.trade_date)
        .chain(payments.iter().map(|p| p.pay_date))
        .min()?;
    let last = Date::from_calendar_date(year, time::Month::December, 31).ok()?;
    Some((
        first.saturating_sub(Duration::days(PTAX_LOOKBACK_DAYS)),
        last,
    ))
}

/// `GET /tax/abroad/{year}`: a apuração do exterior do titular no ano.
pub async fn abroad(
    State(state): State<AppState>,
    scope: TaxScope,
    ApiPath(year): ApiPath<i32>,
) -> ApiResult<Json<AbroadDto>> {
    Ok(Json(abroad_dto(&state.store, &scope, year).await?))
}

/// A apuração do exterior do titular no ano: a de `GET /tax/abroad/{year}`,
/// que o assistente também lê pelo MCP (`get_taxes`).
pub(crate) async fn abroad_dto(store: &Store, scope: &TaxScope, year: i32) -> ApiResult<AbroadDto> {
    let rules = abroad_rules(year).map_err(tax_error)?;
    let ledger = store.tax_ledger(&scope.portfolios).await?;
    let pending: BTreeSet<String> = ledger
        .pending
        .iter()
        .map(|p| p.transfer.key.clone())
        .collect();
    let rows = store.abroad_ledger(&scope.portfolios).await?;
    let book = book(&rows, &pending);
    let incomes = store.abroad_incomes(&scope.portfolios, today()).await?;
    let payments = payments(&incomes, &book);
    let ptax = match ptax_window(&book.lines, &payments, year) {
        Some((from, to)) => store.tax_ptax(from, to).await?,
        None => BTreeMap::new(),
    };
    let start = match store.tax_carryforward(scope.taxpayer.id).await? {
        Some(stored) => AbroadStart {
            year: stored.year,
            loss: stored.abroad_loss,
        },
        None => AbroadStart::default(),
    };
    let report = assess(
        &AbroadInput {
            lines: &book.lines,
            payments: &payments,
            ptax: &ptax,
            start,
        },
        year,
    )
    .map_err(tax_error)?;
    let mut skipped: Vec<AbroadSkippedDto> =
        book.skipped.iter().map(AbroadSkippedDto::from).collect();
    skipped.extend(report.skipped.iter().map(AbroadSkippedDto::from));
    Ok(AbroadDto {
        taxpayer: TaxpayerDto::from(&scope.taxpayer),
        year,
        covered_years: covered_years(),
        since_year: start.year.max(FIRST_YEAR),
        rules: AbroadRulesDto::from(&rules),
        summary: SummaryDto::from(&report.summary),
        realizations: report
            .realizations
            .iter()
            .map(RealizationDto::from)
            .collect(),
        incomes: report.incomes.iter().map(IncomeLineDto::from).collect(),
        assets: report.assets.iter().map(AbroadAssetDto::from).collect(),
        skipped,
        notices: report.notices,
        doubts: report.doubts,
        ptax_through: store.tax_ptax_span().await?.map(|(_, last)| last),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::income::IncomeKind;
    use crate::domain::ledger::{Entry, Kind};
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn row(
        key: &str,
        class: AssetClass,
        market: Option<Market>,
        currency: &str,
    ) -> AbroadLedgerRow {
        AbroadLedgerRow {
            key: key.to_owned(),
            name: format!("{key} Corp"),
            class,
            market,
            currency: currency.to_owned(),
            entry: Entry {
                kind: Kind::Buy,
                trade_date: date!(2025 - 03 - 10),
                seq: 1,
                quantity: dec!(1),
                unit_price: Some(dec!(10)),
                fees: Decimal::ZERO,
                fx_rate: dec!(5),
            },
        }
    }

    #[test]
    fn only_us_quoted_assets_enter_the_abroad_book() {
        let rows = [
            row("XMPL", AssetClass::IntlStocks, Some(Market::Us), "USD"),
            row("RLTY", AssetClass::UsReits, Some(Market::Us), "USD"),
            // BDR na B3: IR da B3.
            row("XMPL34", AssetClass::IntlStocks, Some(Market::B3), "BRL"),
            // Renda fixa internacional por valor: pendente.
            row(
                "Bond",
                AssetClass::IntlFixedIncome,
                Some(Market::Manual),
                "BRL",
            ),
            // Ativo removido: a moeda decide.
            row("GONE", AssetClass::IntlStocks, None, "USD"),
            row("GONE34", AssetClass::IntlStocks, None, "BRL"),
            // Transferido para outro titular: pendente.
            row("MOVE", AssetClass::IntlStocks, Some(Market::Us), "USD"),
        ];
        let pending: BTreeSet<String> = ["MOVE".to_owned(), "PETR4".to_owned()].into();
        let out = book(&rows, &pending);
        let keys: Vec<&str> = out.lines.iter().map(|l| l.key.as_str()).collect();
        assert_eq!(keys, vec!["XMPL", "RLTY", "GONE"]);
        assert_eq!(out.lines[1].kind, AbroadKind::Reit);
        let skipped: Vec<(&str, AbroadSkipReason)> = out
            .skipped
            .iter()
            .map(|s| (s.subject.as_str(), s.reason))
            .collect();
        assert_eq!(
            skipped,
            vec![
                ("MOVE", AbroadSkipReason::TransferBetweenTaxpayers),
                ("Bond", AbroadSkipReason::ValueOnly)
            ]
        );
        assert_eq!(
            out.keys(),
            ["Bond", "GONE", "MOVE", "RLTY", "XMPL"]
                .into_iter()
                .map(str::to_owned)
                .collect()
        );
    }

    #[test]
    fn payments_follow_the_asset_or_the_ticker_of_a_removed_one() {
        let rows = [row("XMPL", AssetClass::IntlStocks, Some(Market::Us), "USD")];
        let out = book(&rows, &BTreeSet::new());
        let income = |key: &str, asset: Option<(AssetClass, Market)>, kind| AbroadIncomeRow {
            key: key.to_owned(),
            name: key.to_owned(),
            asset,
            kind,
            pay_date: date!(2025 - 06 - 16),
            gross: dec!(100),
            withholding: dec!(30),
        };
        let found = payments(
            &[
                income("XMPL", None, IncomeKind::Dividend),
                income(
                    "RLTY",
                    Some((AssetClass::UsReits, Market::Us)),
                    IncomeKind::ReitIncome,
                ),
                income(
                    "TBOND",
                    Some((AssetClass::IntlFixedIncome, Market::Us)),
                    IncomeKind::Other,
                ),
                income("PETR4", None, IncomeKind::Dividend),
                income(
                    "XMPL34",
                    Some((AssetClass::IntlStocks, Market::B3)),
                    IncomeKind::Dividend,
                ),
            ],
            &out,
        );
        let kinds: Vec<(&str, Option<UsIncome>)> =
            found.iter().map(|p| (p.key.as_str(), p.income)).collect();
        assert_eq!(
            kinds,
            vec![
                ("XMPL", Some(UsIncome::StockDividend)),
                ("RLTY", Some(UsIncome::ReitDistribution)),
                ("TBOND", Some(UsIncome::TreasuryInterest)),
            ]
        );
    }

    #[test]
    fn an_etf_is_told_apart_by_its_name() {
        assert_eq!(
            abroad_kind(AssetClass::IntlStocks, "SPDR S&P 500 ETF Trust"),
            AbroadKind::Etf
        );
        assert_eq!(
            abroad_kind(AssetClass::IntlStocks, "Netflix, Inc."),
            AbroadKind::Stock
        );
        assert_eq!(
            abroad_kind(AssetClass::IntlFixedIncome, "US Treasury 2030"),
            AbroadKind::Treasury
        );
    }
}
