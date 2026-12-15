//! `GET /api/v1/funds/{symbol}/properties`: os imóveis que um FII declara no
//! informe trimestral da CVM (nome, endereço, estado, área, vacância,
//! inadimplência e a parte da receita do fundo), com a vacância física do fundo
//! trimestre a trimestre. Serve a seção "Imóveis" da folha do ativo e de
//! qualquer página de FII, pelo símbolo (`KNRI11`), não por um ativo da carteira.
//! A regra está em `domain::fund_properties`; a leitura, em
//! `store::fund_properties`; o contrato, em `docs/api.md`.
//!
//! O dado vai como o fundo declarou: o que não é número possível (vacância
//! negativa, área zero) vai `null`, e a parte da receita só vale quando a soma
//! dos imóveis faz sentido (`revenue`).

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::Serialize;
use time::{Date, OffsetDateTime};

use super::dto::decimal_out;
use super::fundamentals::FigureDto;
use super::{ApiPath, AppState, CurrentUser};
use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::fund_properties::location::state_of;
use crate::domain::fund_properties::{
    area, fraction, revenue_coverage, vacancy_history, FundProperty, PropertyKind, VacancyPoint,
};
use crate::domain::fundamentals::{coverage, Coverage};
use crate::domain::sector::{FundType, SectorSource};
use crate::error::{ApiError, ApiResult};
use crate::store::fund_properties::FundProperties;
use crate::store::Store;

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

mod iso_date_option {
    use serde::Serializer;
    use time::Date;

    pub fn serialize<S: Serializer>(
        value: &Option<Date>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(date) => super::iso_date::serialize(date, serializer),
            None => serializer.serialize_none(),
        }
    }
}

/// O que se sabe dos imóveis do fundo.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// O informe mais novo lista imóveis.
    Ok,
    /// O informe mais novo existe e não lista nenhum imóvel.
    NoProperties,
    /// Achei o fundo, e ele não está nos informes trimestrais lidos.
    NoQuarterlyReport,
    /// Nem a B3 nem o informe mensal dizem qual é o fundo desse código.
    UnknownFund,
}

#[derive(Debug, Serialize)]
pub struct PropertyDto {
    pub kind: PropertyKind,
    /// Como o fundo escreveu (a tela deixa legível, sem mudar o dado).
    pub name: String,
    pub address: String,
    /// A sigla do estado lida do endereço; `null` quando o endereço não diz.
    pub state: Option<&'static str>,
    /// m², quando o fundo informa um valor positivo.
    #[serde(with = "decimal_out::option")]
    pub area: Option<Decimal>,
    /// Fração de 0 a 1; só nos imóveis para renda acabados.
    #[serde(with = "decimal_out::option")]
    pub vacancy: Option<Decimal>,
    #[serde(with = "decimal_out::option")]
    pub delinquency: Option<Decimal>,
    /// A parte da receita do fundo que vem do imóvel (fração de 0 a 1).
    #[serde(with = "decimal_out::option")]
    pub revenue_share: Option<Decimal>,
}

impl From<&FundProperty> for PropertyDto {
    fn from(p: &FundProperty) -> Self {
        // Vacância, inadimplência e receita só existem para imóvel de renda
        // acabado; nos outros tipos o que o arquivo traz nessas colunas é
        // outra coisa (percentual vendido, obra).
        let rental = p.kind == PropertyKind::Rental;
        Self {
            kind: p.kind,
            name: p.name.clone(),
            address: p.address.clone(),
            state: state_of(&p.address, &p.name),
            area: area(p.area),
            vacancy: fraction(p.vacancy).filter(|_| rental),
            delinquency: fraction(p.delinquency).filter(|_| rental),
            revenue_share: fraction(p.revenue_share).filter(|_| rental),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct VacancyPointDto {
    #[serde(with = "iso_date")]
    pub reference_date: Date,
    pub vacancy: FigureDto,
    /// Imóveis que entraram na média.
    pub properties: u32,
}

impl From<&VacancyPoint> for VacancyPointDto {
    fn from(p: &VacancyPoint) -> Self {
        Self {
            reference_date: p.reference_date,
            vacancy: p.value.into(),
            properties: p.properties,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct FundPropertiesDto {
    pub symbol: String,
    pub status: Status,
    /// O tipo do fundo pelo balanço do informe mensal; `null` se ainda não foi
    /// classificado.
    pub fund_type: Option<FundType>,
    /// A data do informe trimestral que as listas mostram (o mais novo do fundo).
    #[serde(with = "iso_date_option")]
    pub reference_date: Option<Date>,
    /// O trimestre mais novo que algum fundo entregou: se for depois de
    /// `reference_date`, o informe mais novo deste fundo ainda não chegou.
    #[serde(with = "iso_date_option")]
    pub newest_reference_date: Option<Date>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub synced_at: Option<OffsetDateTime>,
    /// A soma das partes da receita dos imóveis (0 a 1), ou o porquê de não dar
    /// para usá-las: `not_reported` (o fundo não preenche) ou `implausible`.
    pub revenue: FigureDto,
    pub properties: Vec<PropertyDto>,
    /// A vacância física do fundo em cada trimestre guardado, do mais velho ao
    /// mais novo.
    pub vacancy_history: Vec<VacancyPointDto>,
}

impl FundPropertiesDto {
    fn without_data(symbol: &str, status: Status, fund_type: Option<FundType>) -> Self {
        Self {
            symbol: symbol.to_owned(),
            status,
            fund_type,
            reference_date: None,
            newest_reference_date: None,
            synced_at: None,
            revenue: revenue_coverage(&[]).into(),
            properties: Vec::new(),
            vacancy_history: Vec::new(),
        }
    }

    fn of(symbol: &str, fund_type: Option<FundType>, stored: &FundProperties) -> Self {
        let Some(latest) = stored.quarters.last() else {
            return Self {
                newest_reference_date: stored.newest_reference_date,
                synced_at: stored.synced_at,
                ..Self::without_data(symbol, Status::NoQuarterlyReport, fund_type)
            };
        };
        let status = if latest.properties.is_empty() {
            Status::NoProperties
        } else {
            Status::Ok
        };
        Self {
            symbol: symbol.to_owned(),
            status,
            fund_type,
            reference_date: Some(latest.reference_date),
            newest_reference_date: stored.newest_reference_date,
            synced_at: stored.synced_at,
            revenue: revenue_coverage(&latest.properties).into(),
            properties: latest.properties.iter().map(PropertyDto::from).collect(),
            vacancy_history: vacancy_history(&stored.quarters)
                .iter()
                .map(VacancyPointDto::from)
                .collect(),
        }
    }
}

pub async fn show(
    State(state): State<AppState>,
    _user: CurrentUser,
    ApiPath(symbol): ApiPath<String>,
) -> ApiResult<Json<FundPropertiesDto>> {
    Ok(Json(properties_of(&state.store, &symbol).await?))
}

/// Os imóveis de um FII pelo símbolo, como a rota os monta (a página do ativo
/// e o MCP, `get_results` com `symbol`, leem o mesmo). Fora dos FIIs: `404`.
pub async fn properties_of(store: &Store, raw: &str) -> ApiResult<FundPropertiesDto> {
    let symbol = raw.trim().to_uppercase();
    let Coverage::Fund { issuer } = coverage(AssetClass::BrReits, Market::B3, Some(&symbol)) else {
        return Err(ApiError::not_found());
    };
    let reference = store
        .sector_reference(&[(SectorSource::CvmReits, issuer.clone())])
        .await?;
    let fund_type = reference
        .get(&(SectorSource::CvmReits, issuer.clone()))
        .and_then(|info| FundType::from_label(&info.sector));
    let chosen = store.fund_cnpjs(std::slice::from_ref(&issuer)).await?;
    let Some(choice) = chosen.get(&issuer) else {
        return Ok(FundPropertiesDto::without_data(
            &symbol,
            Status::UnknownFund,
            fund_type,
        ));
    };
    let stored = store.fund_properties(&choice.cnpj).await?;
    Ok(FundPropertiesDto::of(&symbol, fund_type, &stored))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::fund_properties::Quarter;
    use rust_decimal_macros::dec;
    use serde_json::json;
    use time::macros::date;

    fn property(kind: PropertyKind, address: &str) -> FundProperty {
        FundProperty {
            kind,
            name: "TORRE SUL".to_owned(),
            address: address.to_owned(),
            area: Some(dec!(1000)),
            vacancy: Some(dec!(0.1)),
            delinquency: Some(dec!(0.02)),
            revenue_share: Some(dec!(0.6)),
        }
    }

    fn quarter(reference_date: Date, properties: Vec<FundProperty>) -> Quarter {
        Quarter {
            reference_date,
            version: 1,
            properties,
        }
    }

    fn stored(quarters: Vec<Quarter>) -> FundProperties {
        FundProperties {
            quarters,
            newest_reference_date: Some(date!(2026 - 09 - 30)),
            synced_at: None,
        }
    }

    #[test]
    fn a_rental_property_carries_its_numbers_and_state() {
        let dto = PropertyDto::from(&property(
            PropertyKind::Rental,
            "Av. Paulista, 1000 - São Paulo - SP",
        ));
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(
            json,
            json!({
                "kind": "rental",
                "name": "TORRE SUL",
                "address": "Av. Paulista, 1000 - São Paulo - SP",
                "state": "SP",
                "area": 1000.0,
                "vacancy": 0.1,
                "delinquency": 0.02,
                "revenue_share": 0.6,
            })
        );
    }

    #[test]
    fn numbers_that_cannot_be_right_go_out_as_null_and_other_kinds_have_no_vacancy() {
        let mut odd = property(PropertyKind::Rental, "Rua A, 1");
        odd.area = Some(dec!(0));
        odd.vacancy = Some(dec!(-0.2));
        odd.revenue_share = Some(dec!(6));
        let dto = PropertyDto::from(&odd);
        assert_eq!(
            (dto.area, dto.vacancy, dto.revenue_share),
            (None, None, None)
        );
        assert_eq!(dto.state, None);
        assert_eq!(dto.delinquency, Some(dec!(0.02)));
        let land = PropertyDto::from(&property(PropertyKind::Land, "Rua B, 2 - Campinas - SP"));
        assert_eq!(
            (land.vacancy, land.delinquency, land.revenue_share),
            (None, None, None)
        );
        assert_eq!(land.area, Some(dec!(1000)));
    }

    #[test]
    fn the_latest_quarter_is_the_list_and_every_quarter_is_a_point_of_the_line() {
        let old = quarter(
            date!(2026 - 06 - 30),
            vec![property(PropertyKind::Rental, "Rua A, 1 - Curitiba - PR")],
        );
        let newest = quarter(
            date!(2026 - 09 - 30),
            vec![
                property(PropertyKind::Rental, "Rua A, 1 - Curitiba - PR"),
                property(PropertyKind::Land, "Rua T, 3"),
            ],
        );
        let dto =
            FundPropertiesDto::of("KNRI11", Some(FundType::Brick), &stored(vec![old, newest]));
        assert_eq!(dto.status, Status::Ok);
        assert_eq!(dto.reference_date, Some(date!(2026 - 09 - 30)));
        assert_eq!(dto.properties.len(), 2);
        assert_eq!(dto.vacancy_history.len(), 2);
        assert_eq!(dto.revenue.value, Some(dec!(0.6)));
        assert_eq!(dto.vacancy_history[1].vacancy.value, Some(dec!(0.1)));
        assert_eq!(dto.vacancy_history[1].properties, 1);
    }

    #[test]
    fn a_fund_without_properties_or_without_a_report_says_so() {
        let none = FundPropertiesDto::of(
            "MXRF11",
            Some(FundType::Paper),
            &stored(vec![quarter(date!(2026 - 09 - 30), vec![])]),
        );
        assert_eq!(none.status, Status::NoProperties);
        assert_eq!(none.reference_date, Some(date!(2026 - 09 - 30)));
        assert!(none.properties.is_empty());
        let missing = FundPropertiesDto::of("MXRF11", None, &stored(vec![]));
        assert_eq!(missing.status, Status::NoQuarterlyReport);
        assert_eq!(missing.reference_date, None);
        assert_eq!(missing.newest_reference_date, Some(date!(2026 - 09 - 30)));
        let unknown = FundPropertiesDto::without_data("ZZZZ11", Status::UnknownFund, None);
        let json = serde_json::to_value(&unknown).unwrap();
        assert_eq!(json["status"], "unknown_fund");
        assert_eq!(
            json["revenue"],
            json!({"value": null, "gap": "not_reported"})
        );
    }
}
