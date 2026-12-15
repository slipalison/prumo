//! `GET /tax/irpf/{year}/program`: o que se digita no programa IRPF, ficha a
//! ficha (Bens e Direitos com as duas situações e o CNPJ, a renda variável mês
//! a mês nos campos do demonstrativo, o IR retido de cada ficha e os DARFs do
//! mês com a marca de pago).
//!
//! Não existe arquivo de importação: a Receita não publica formato para outro
//! programa entregar bens e rendimentos (`docs/ir.md` § 9). A tela mostra os
//! campos para a pessoa digitar ou colar; o texto da discriminação é montado
//! no navegador, com acento.

use std::collections::{HashMap, HashSet};

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::Serialize;
use time::Date;

use super::dto::decimal_out;
use super::tax::{
    check_year, load, pending_of, tax_error, today, Loaded, PaidDto, PendingTransferDto,
};
use super::taxpayers::{TaxScope, TaxpayerDto};
use super::{ApiPath, AppState};
use crate::domain::income_auto::parse_ticker;
use crate::domain::tax::irpf::{Payer, PayerSource};
use crate::domain::tax::program::{
    program_sheets, PoolSheet, Position, ProgramAsset, ProgramMonth, WithholdingOrigin,
    WithholdingSheet,
};
use crate::domain::tax::rules::Regime;
use crate::domain::tax::Instrument;
use crate::domain::tax_book::{program_doubts, Doubt};
use crate::error::ApiResult;
use crate::store::tax::DarfPayment;
use crate::store::Store;

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// O código do Brasil na lista de países do programa IRPF (leiaute da DIRPF,
/// registro 27, `CD_PAIS`: "Padrão (105) Brasil").
const BRAZIL: &str = "105";

#[derive(Debug, Serialize)]
pub struct PositionDto {
    #[serde(with = "decimal_out")]
    pub quantity: Decimal,
    #[serde(with = "decimal_out")]
    pub total_cost: Decimal,
    #[serde(with = "decimal_out")]
    pub average_price: Decimal,
}

impl From<&Position> for PositionDto {
    fn from(p: &Position) -> Self {
        Self {
            quantity: p.quantity,
            total_cost: p.total_cost,
            average_price: p.average_price,
        }
    }
}

/// Um item de Bens e Direitos, com os campos da ficha.
#[derive(Debug, Serialize)]
pub struct ProgramAssetDto {
    pub symbol: String,
    pub instrument: Instrument,
    pub group: &'static str,
    pub code: &'static str,
    pub label: &'static str,
    pub code_source: &'static str,
    /// Localização (país): 105, Brasil.
    pub country_code: &'static str,
    /// "Negociados em bolsa?": sim para o que é da B3; cripto não tem bolsa.
    pub listed: bool,
    /// CNPJ do emissor (companhia ou fundo), do cadastro da CVM; `null` sem
    /// cadastro (ETF, cripto, emissor fora da CVM).
    pub cnpj: Option<String>,
    pub name: Option<String>,
    pub payer_source: Option<PayerSource>,
    /// Situação em 31/12 do ano anterior.
    pub previous: Option<PositionDto>,
    /// Situação em 31/12 do ano.
    pub current: Option<PositionDto>,
}

impl ProgramAssetDto {
    fn new(asset: &ProgramAsset, issuer: Option<&Payer>) -> Self {
        Self {
            symbol: asset.symbol.clone(),
            instrument: asset.instrument,
            group: asset.code.group,
            code: asset.code.code,
            label: asset.code.label,
            code_source: asset.code_source,
            country_code: BRAZIL,
            listed: asset.instrument != Instrument::Crypto,
            cnpj: issuer.map(|p| p.cnpj.clone()),
            name: issuer.map(|p| p.name.clone()),
            payer_source: issuer.map(|p| p.source),
            previous: asset.previous.as_ref().map(PositionDto::from),
            current: asset.current.as_ref().map(PositionDto::from),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PoolSheetDto {
    #[serde(with = "decimal_out")]
    pub result: Decimal,
    #[serde(with = "decimal_out")]
    pub loss_before: Decimal,
    #[serde(with = "decimal_out")]
    pub base: Decimal,
    #[serde(with = "decimal_out")]
    pub loss_after: Decimal,
    #[serde(with = "decimal_out")]
    pub rate: Decimal,
    #[serde(with = "decimal_out")]
    pub tax: Decimal,
}

impl From<&PoolSheet> for PoolSheetDto {
    fn from(p: &PoolSheet) -> Self {
        Self {
            result: p.result,
            loss_before: p.loss_before,
            base: p.base,
            loss_after: p.loss_after,
            rate: p.rate,
            tax: p.tax,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct WithholdingSheetDto {
    pub origin: WithholdingOrigin,
    #[serde(with = "decimal_out::option")]
    pub informed: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub common: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub day_trade: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub real_estate_fund: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub agribusiness_fund: Option<Decimal>,
}

impl From<&WithholdingSheet> for WithholdingSheetDto {
    fn from(w: &WithholdingSheet) -> Self {
        Self {
            origin: w.origin,
            informed: w.informed,
            common: w.common,
            day_trade: w.day_trade,
            real_estate_fund: w.real_estate_fund,
            agribusiness_fund: w.agribusiness_fund,
        }
    }
}

/// Um DARF a pagar do mês, com a marca de pago.
#[derive(Debug, Serialize)]
pub struct ProgramDarfDto {
    pub code: &'static str,
    pub regime: Regime,
    #[serde(with = "decimal_out")]
    pub amount: Decimal,
    #[serde(with = "iso_date")]
    pub due_date: Date,
    pub paid: Option<PaidDto>,
}

#[derive(Debug, Serialize)]
pub struct ProgramMonthDto {
    pub month: u8,
    /// Há algo a digitar ou conferir neste mês.
    pub has_entries: bool,
    pub common: PoolSheetDto,
    pub day_trade: PoolSheetDto,
    pub real_estate_fund: PoolSheetDto,
    pub agribusiness_fund: PoolSheetDto,
    pub withholding: WithholdingSheetDto,
    pub fund_day_trade: bool,
    pub darfs: Vec<ProgramDarfDto>,
}

impl ProgramMonthDto {
    fn new(year: i32, month: &ProgramMonth, payments: &[DarfPayment]) -> Self {
        Self {
            month: month.month,
            has_entries: month.has_entries(),
            common: PoolSheetDto::from(&month.common),
            day_trade: PoolSheetDto::from(&month.day_trade),
            real_estate_fund: PoolSheetDto::from(&month.real_estate_fund),
            agribusiness_fund: PoolSheetDto::from(&month.agribusiness_fund),
            withholding: WithholdingSheetDto::from(&month.withholding),
            fund_day_trade: month.fund_day_trade,
            darfs: month
                .darfs
                .iter()
                .map(|darf| ProgramDarfDto {
                    code: darf.code,
                    regime: darf.regime,
                    amount: darf.amount,
                    due_date: darf.due_date,
                    paid: payments
                        .iter()
                        .find(|p| p.year == year && p.month == month.month && p.code == darf.code)
                        .map(|p| PaidDto {
                            amount: p.amount,
                            paid_at: p.paid_at,
                            same_amount: p.amount == darf.amount,
                        }),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ProgramDto {
    /// O titular (o CPF) da declaração.
    pub taxpayer: TaxpayerDto,
    pub year: i32,
    /// O exercício: a declaração do ano vai no programa IRPF do ano seguinte.
    pub exercise: i32,
    pub since_year: i32,
    pub assets: Vec<ProgramAssetDto>,
    pub months: Vec<ProgramMonthDto>,
    /// Pontos de `docs/ir.md` § 5 que mexem num campo das fichas.
    pub doubts: Vec<Doubt>,
    /// Transferências com outro titular: pendentes, sem imposto; o ticker
    /// não entra nas fichas.
    pub pending_transfers: Vec<PendingTransferDto>,
}

/// De que cadastro sai o CNPJ do emissor do bem: companhia (ação, BDR) ou
/// fundo (FII, Fiagro). ETF e cripto não têm cadastro no Prumo.
enum Registry {
    Company,
    Fund,
}

fn registry(instrument: Instrument) -> Option<Registry> {
    match instrument {
        Instrument::Stock | Instrument::Bdr => Some(Registry::Company),
        Instrument::RealEstateFund | Instrument::AgribusinessFund => Some(Registry::Fund),
        Instrument::Etf | Instrument::Crypto => None,
    }
}

/// `GET /tax/irpf/{year}/program`: as fichas do programa IRPF do ano.
pub async fn program(
    State(state): State<AppState>,
    scope: TaxScope,
    ApiPath(year): ApiPath<i32>,
) -> ApiResult<Json<ProgramDto>> {
    let year = check_year(year)?;
    let loaded = load(&state.store, &scope, today()).await?;
    Ok(Json(
        program_dto(&state.store, &scope, &loaded, year).await?,
    ))
}

/// As fichas do programa IRPF do titular já carregado (`year` já conferido):
/// as de `GET /tax/irpf/{year}/program`, que o assistente também lê pelo MCP
/// (`get_tax_return`).
pub(crate) async fn program_dto(
    store: &Store,
    scope: &TaxScope,
    loaded: &Loaded,
    year: i32,
) -> ApiResult<ProgramDto> {
    let sheets = program_sheets(&loaded.input(), year).map_err(tax_error)?;

    let mut companies: HashSet<String> = HashSet::new();
    let mut funds: HashSet<String> = HashSet::new();
    let issuers: Vec<Option<(Registry, String)>> = sheets
        .assets
        .iter()
        .map(|asset| {
            let issuer = parse_ticker(&asset.symbol)?.issuer;
            let kind = registry(asset.instrument)?;
            match kind {
                Registry::Company => companies.insert(issuer.clone()),
                Registry::Fund => funds.insert(issuer.clone()),
            };
            Some((kind, issuer))
        })
        .collect();
    let companies: Vec<String> = companies.into_iter().collect();
    let funds: Vec<String> = funds.into_iter().collect();
    let (by_company, by_fund): (HashMap<String, Payer>, HashMap<String, Payer>) =
        store.tax_payers(&companies, &funds).await?;
    let payments = store.darf_payments(scope.taxpayer.id, year).await?;

    let assets = sheets
        .assets
        .iter()
        .zip(&issuers)
        .map(|(asset, issuer)| {
            let payer = issuer.as_ref().and_then(|(kind, issuer)| match kind {
                Registry::Company => by_company.get(issuer),
                Registry::Fund => by_fund.get(issuer),
            });
            ProgramAssetDto::new(asset, payer)
        })
        .collect();
    let mut doubts = program_doubts(&sheets);
    doubts.extend(loaded.doubts());
    Ok(ProgramDto {
        taxpayer: TaxpayerDto::from(&scope.taxpayer),
        year,
        exercise: year + 1,
        since_year: loaded.since_year,
        assets,
        months: sheets
            .months
            .iter()
            .map(|month| ProgramMonthDto::new(year, month, &payments))
            .collect(),
        doubts,
        pending_transfers: pending_of(loaded),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issuer_registry_follows_the_instrument() {
        assert!(matches!(
            registry(Instrument::Stock),
            Some(Registry::Company)
        ));
        assert!(matches!(registry(Instrument::Bdr), Some(Registry::Company)));
        assert!(matches!(
            registry(Instrument::RealEstateFund),
            Some(Registry::Fund)
        ));
        assert!(matches!(
            registry(Instrument::AgribusinessFund),
            Some(Registry::Fund)
        ));
        assert!(registry(Instrument::Etf).is_none());
        assert!(registry(Instrument::Crypto).is_none());
    }
}
