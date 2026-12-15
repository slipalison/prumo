//! O cadastro de qualquer papel para a página do ativo ("A empresa", "O
//! fundo"): `GET /market/assets/{symbol}/profile` (B3) e
//! `GET /market/us/{symbol}/profile` (EUA). Só lê o banco: o que ainda não foi
//! lido vem `pending` e a leitura fica pedida (`crate::profiles` atende em até
//! um minuto). Contrato em `docs/api.md` ("Página do ativo: cadastro e
//! referências de preço").

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;

use super::dto::decimal_out;
use super::market::valid_symbol;
use super::references::day;
use super::us_fundamentals::valid_us_symbol;
use super::{ApiPath, AppState, CurrentUser};
use crate::domain::asset_class::Market;
use crate::domain::fundamentals::{AssetFundamentals, Unsupported};
use crate::domain::market::Kind;
use crate::domain::profile::{self, Classification, Coded, ListingSegment, ShareControl};
use crate::domain::sector::{FundType, SectorSource};
use crate::error::{ApiError, ApiResult};
use crate::market::probe_asset;
use crate::profiles::b3::B3Company;
use crate::profiles::cvm_funds::FundRegistry;
use crate::profiles::due;
use crate::profiles::yahoo::YahooProfile;
use crate::sec::profile::{key as sec_key, SecProfile};
use crate::store::profiles::{FetchStatus, ProfileFetch, ProfileSource};
use crate::store::us_fundamentals::UsStored;
use crate::store::{Store, StoreError};

/// O estado de uma fonte para a página.
#[derive(Debug, Serialize, PartialEq)]
pub struct SourceDto {
    pub name: &'static str,
    pub status: &'static str,
    #[serde(with = "time::serde::rfc3339::option")]
    pub as_of: Option<OffsetDateTime>,
}

impl SourceDto {
    fn new(name: &'static str, status: &'static str, as_of: Option<OffsetDateTime>) -> Self {
        Self {
            name,
            status,
            as_of,
        }
    }

    /// O estado pela última leitura guardada (`None`: nunca lida).
    fn of_fetch(name: &'static str, fetch: Option<&ProfileFetch>, disabled: bool) -> Self {
        match fetch {
            Some(f) if f.status == FetchStatus::Found => Self::new(name, "found", f.fetched_at),
            Some(f) if f.status == FetchStatus::Missing => Self::new(name, "missing", None),
            _ if disabled => Self::new(name, "disabled", None),
            Some(_) => Self::new(name, "failed", None),
            None => Self::new(name, "pending", None),
        }
    }

    fn found(&self) -> bool {
        self.status == "found"
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct RegistrarDto {
    pub common: Option<String>,
    pub preferred: Option<String>,
    pub same: bool,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct OtherCodeDto {
    pub ticker: String,
    pub isin: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct CompanyDto {
    pub legal_name: Option<String>,
    pub trading_name: Option<String>,
    pub cnpj: Option<String>,
    pub cvm_code: Option<i32>,
    pub activity: Option<String>,
    pub classification: Option<Classification>,
    pub listing_segment: Option<ListingSegment>,
    pub registrar: RegistrarDto,
    pub trading_since: Option<String>,
    pub constituted_on: Option<String>,
    pub share_control: Option<ShareControl>,
    pub cvm_status: Option<String>,
    pub issuer_status: Option<String>,
    pub situation: Option<&'static str>,
    pub website: Option<String>,
    pub other_codes: Vec<OtherCodeDto>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct AdministratorDto {
    pub name: Option<String>,
    pub cnpj: Option<String>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct SharesDto {
    #[serde(with = "decimal_out")]
    pub count: Decimal,
    pub as_of: Option<String>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct DurationDto {
    pub indefinite: bool,
    pub until: Option<String>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct FundDto {
    pub name: Option<String>,
    pub trading_name: Option<String>,
    pub cnpj: Option<String>,
    pub type_by_balance: Option<FundType>,
    pub declared_segment: Option<String>,
    pub mandate: Option<String>,
    pub management: Option<Coded>,
    pub administrator: Option<AdministratorDto>,
    /// O informe mensal não traz o gestor: sempre `null` nesta versão.
    pub manager: Option<String>,
    pub shares: Option<SharesDto>,
    pub audience: Option<Coded>,
    pub operating_since: Option<String>,
    pub duration: Option<DurationDto>,
    pub website: Option<String>,
}

/// `GET /market/assets/{symbol}/profile`.
#[derive(Debug, Serialize)]
pub struct B3ProfileDto {
    pub symbol: String,
    pub kind: &'static str,
    pub status: &'static str,
    pub company: Option<CompanyDto>,
    pub fund: Option<FundDto>,
    pub sources: Vec<SourceDto>,
}

fn decode<T: serde::de::DeserializeOwned>(fetch: Option<&ProfileFetch>) -> Option<T> {
    fetch
        .filter(|f| f.status == FetchStatus::Found)
        .and_then(|f| f.profile.clone())
        .and_then(|p: Value| serde_json::from_value(p).ok())
}

fn page_status(sources: &[SourceDto], pending: bool) -> &'static str {
    if sources.iter().any(SourceDto::found) {
        "ready"
    } else if pending {
        "pending"
    } else {
        "unavailable"
    }
}

async fn sources_state(
    store: &Store,
) -> Result<std::collections::HashMap<String, ProfileSource>, StoreError> {
    store.profile_sources().await
}

/// A companhia: a B3 (`GetDetail`) por cima do cadastro da CVM.
async fn company_profile(
    store: &Store,
    symbol: &str,
    issuer: &str,
    now: OffsetDateTime,
) -> ApiResult<(Option<CompanyDto>, Vec<SourceDto>, bool)> {
    let sources = sources_state(store).await?;
    let b3_disabled = sources.get("b3").is_some_and(|s| s.disabled);
    let fetch = store
        .profile_fetches("b3", &[issuer.to_owned()])
        .await?
        .remove(issuer);
    let b3_source = SourceDto::of_fetch("b3", fetch.as_ref(), b3_disabled);
    let pending = !b3_disabled && fetch.is_none();
    if !b3_disabled && due(fetch.as_ref(), now) {
        store.request_profile("b3", symbol, now).await?;
    }
    let detail: Option<B3Company> = decode(fetch.as_ref());
    let code = store
        .issuer_codes(&[issuer.to_owned()])
        .await?
        .remove(issuer)
        .and_then(|c| c.cvm_code)
        .or_else(|| detail.as_ref().and_then(|d| d.cvm_code));
    let cvm = match code {
        Some(code) => store.cvm_company(code).await?,
        None => None,
    };
    let registry_read = store.cvm_registry_read_at().await?;
    let cvm_source = match (&cvm, registry_read) {
        (Some(_), at) => SourceDto::new("cvm", "found", at),
        (None, Some(_)) => SourceDto::new("cvm", "missing", None),
        (None, None) if b3_disabled => SourceDto::new("cvm", "disabled", None),
        (None, None) => SourceDto::new("cvm", "pending", None),
    };
    let key = (SectorSource::B3Stocks, issuer.to_owned());
    let classification = store
        .sector_reference(std::slice::from_ref(&key))
        .await?
        .remove(&key)
        .map(|s| Classification {
            sector: Some(s.sector),
            subsector: s.subsector,
            segment: s.segment,
        });
    let trading_name = store
        .market_issuer_records(&[issuer.to_owned()])
        .await?
        .remove(issuer)
        .and_then(|r| r.trading_name);
    let company = (detail.is_some() || cvm.is_some()).then(|| {
        let d = detail.as_ref();
        let common = d.and_then(|d| d.registrar_common.clone());
        let preferred = d.and_then(|d| d.registrar_preferred.clone());
        CompanyDto {
            legal_name: d
                .and_then(|d| d.legal_name.clone())
                .or_else(|| cvm.as_ref().map(|c| c.name.clone())),
            trading_name: d.and_then(|d| d.trading_name.clone()).or(trading_name),
            cnpj: d
                .and_then(|d| d.cnpj.clone())
                .or_else(|| cvm.as_ref().and_then(|c| profile::cnpj(&c.cnpj))),
            cvm_code: code,
            activity: d.and_then(|d| d.activity.clone()),
            classification: classification.or_else(|| d.and_then(|d| d.classification.clone())),
            listing_segment: d
                .and_then(|d| d.listing.as_deref())
                .and_then(profile::listing_segment),
            registrar: RegistrarDto {
                same: common.is_some() && common == preferred,
                common,
                preferred,
            },
            trading_since: d.and_then(|d| d.trading_since).map(day),
            constituted_on: cvm.as_ref().and_then(|c| c.constituted_on).map(day),
            share_control: cvm
                .as_ref()
                .and_then(|c| c.share_control.as_deref())
                .and_then(profile::share_control),
            cvm_status: cvm.as_ref().map(|c| c.status.clone()),
            issuer_status: cvm.as_ref().and_then(|c| c.issuer_status.clone()),
            situation: cvm
                .as_ref()
                .and_then(|c| profile::situation(Some(&c.status), c.issuer_status.as_deref())),
            website: d.and_then(|d| d.website.clone()),
            other_codes: d
                .map(|d| {
                    d.other_codes
                        .iter()
                        .filter(|(ticker, _)| ticker != symbol)
                        .map(|(ticker, isin)| OtherCodeDto {
                            ticker: ticker.clone(),
                            isin: isin.clone(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        }
    });
    Ok((company, vec![b3_source, cvm_source], pending))
}

/// O FII: o que a CVM (informe) e a B3 (lista de fundos) já guardaram.
async fn fund_profile(
    store: &Store,
    symbol: &str,
    issuer: &str,
) -> ApiResult<(Option<FundDto>, Vec<SourceDto>)> {
    let sources = sources_state(store).await?;
    let issuers = [issuer.to_owned()];
    let trading_name = store
        .market_issuer_records(&issuers)
        .await?
        .remove(issuer)
        .and_then(|r| r.trading_name);
    let b3_read = store.market_issuer_fetches(&issuers).await?.remove(issuer);
    let b3_source = match (&trading_name, b3_read) {
        (Some(_), at) => SourceDto::new("b3", "found", at),
        (None, Some(_)) => SourceDto::new("b3", "missing", None),
        (None, None) => SourceDto::new("b3", "pending", None),
    };
    let probe = probe_asset(symbol, Kind::Fund);
    let metrics = match store
        .fundamentals_for_assets(&[&probe])
        .await?
        .remove(symbol)
    {
        Some(AssetFundamentals::Fund(m)) => Ok(m),
        Some(AssetFundamentals::Unsupported(Unsupported::Pending)) | None => Err("pending"),
        Some(_) => Err("missing"),
    };
    let cvm_source = match &metrics {
        Ok(m) => SourceDto::new("cvm", "found", m.synced_at),
        Err(status) => SourceDto::new("cvm", status, None),
    };
    let metrics = metrics.ok();
    let cnpj = metrics.as_ref().map(|m| m.cnpj.clone());
    let fetch = match &cnpj {
        Some(cnpj) => store
            .profile_fetches("cvm_fund", std::slice::from_ref(cnpj))
            .await?
            .remove(cnpj),
        None => None,
    };
    let cvm_fund_state = sources.get("cvm_fund").cloned().unwrap_or_default();
    let cvm_fund_source = match (&fetch, cvm_fund_state.read_at) {
        (Some(_), _) => SourceDto::of_fetch("cvm_fund", fetch.as_ref(), false),
        (None, Some(_)) if cnpj.is_some() => SourceDto::new("cvm_fund", "missing", None),
        _ if cvm_fund_state.disabled => SourceDto::new("cvm_fund", "disabled", None),
        _ => SourceDto::new("cvm_fund", "pending", None),
    };
    let registry: Option<FundRegistry> = decode(fetch.as_ref());
    let key = (SectorSource::CvmReits, issuer.to_owned());
    let sector = store
        .sector_reference(std::slice::from_ref(&key))
        .await?
        .remove(&key);
    let r = registry.as_ref();
    let fund = (metrics.is_some() || registry.is_some() || trading_name.is_some()).then(|| {
        let shares = metrics
            .as_ref()
            .and_then(|m| m.shares.value().map(|n| (n, Some(m.reference_date))))
            .or_else(|| r.and_then(|r| r.shares.map(|n| (n, r.reference_date))));
        FundDto {
            name: metrics
                .as_ref()
                .map(|m| m.name.clone())
                .or_else(|| r.and_then(|r| r.name.clone())),
            trading_name: trading_name.clone(),
            cnpj: cnpj.as_deref().and_then(profile::cnpj),
            type_by_balance: sector
                .as_ref()
                .and_then(|s| FundType::from_label(&s.sector)),
            declared_segment: r
                .and_then(|r| r.declared_segment.clone())
                .or_else(|| sector.as_ref().and_then(|s| s.segment.clone())),
            mandate: r.and_then(|r| r.mandate.clone()),
            management: r
                .and_then(|r| r.management.as_deref())
                .and_then(profile::management),
            administrator: r
                .filter(|r| r.administrator_name.is_some() || r.administrator_cnpj.is_some())
                .map(|r| AdministratorDto {
                    name: r.administrator_name.clone(),
                    cnpj: r.administrator_cnpj.clone(),
                }),
            manager: None,
            shares: shares.map(|(count, at)| SharesDto {
                count: count.normalize(),
                as_of: at.map(day),
            }),
            audience: r
                .and_then(|r| r.audience.as_deref())
                .and_then(profile::audience),
            operating_since: r.and_then(|r| r.operating_since).map(day),
            duration: r
                .and_then(|r| r.duration.as_deref())
                .map(|text| DurationDto {
                    indefinite: text.to_lowercase().starts_with("indeterminad"),
                    until: r.and_then(|r| r.duration_until).map(day),
                }),
            website: r.and_then(|r| r.website.clone()),
        }
    });
    Ok((fund, vec![b3_source, cvm_source, cvm_fund_source]))
}

/// `GET /market/assets/{symbol}/profile`: o cadastro de um papel do universo
/// (`404` fora dele).
pub async fn b3_profile(
    State(state): State<AppState>,
    _user: CurrentUser,
    ApiPath(raw): ApiPath<String>,
) -> ApiResult<Json<B3ProfileDto>> {
    let now = OffsetDateTime::now_utc();
    Ok(Json(b3_profile_of(&state.store, &raw, now).await?))
}

/// O cadastro de um papel do universo da B3, como a rota o monta (a página do
/// ativo e o MCP, `get_asset_profile`, leem o mesmo). Pede a leitura que
/// falta.
pub async fn b3_profile_of(
    store: &Store,
    raw: &str,
    now: OffsetDateTime,
) -> ApiResult<B3ProfileDto> {
    let symbol = valid_symbol(raw)?;
    let row = store
        .market_screen_rows(std::slice::from_ref(&symbol))
        .await?
        .remove(&symbol)
        .ok_or_else(ApiError::not_found)?;
    let issuer = row.issuer.clone();
    if row.kind == Kind::Fund {
        let (fund, sources) = fund_profile(store, &symbol, &issuer).await?;
        return Ok(B3ProfileDto {
            status: page_status(&sources, false),
            symbol,
            kind: "fund",
            company: None,
            fund,
            sources,
        });
    }
    let (company, sources, pending) = company_profile(store, &symbol, &issuer, now).await?;
    Ok(B3ProfileDto {
        status: if pending {
            "pending"
        } else {
            page_status(&sources, false)
        },
        symbol,
        kind: "company",
        company,
        fund: None,
        sources,
    })
}

#[derive(Debug, Serialize, PartialEq)]
pub struct LocationDto {
    pub city: Option<String>,
    pub state: Option<String>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct FormerNameDto {
    pub name: String,
    pub until: Option<String>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct WebsiteDto {
    pub url: String,
    pub source: &'static str,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct EmployeesDto {
    pub count: i64,
    pub source: &'static str,
    #[serde(with = "time::serde::rfc3339::option")]
    pub as_of: Option<OffsetDateTime>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct AnnualDto {
    pub form: String,
    pub filed: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct DescriptionDto {
    pub text: String,
    pub source: &'static str,
    pub language: &'static str,
    #[serde(with = "time::serde::rfc3339::option")]
    pub as_of: Option<OffsetDateTime>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct UsCompanyDto {
    pub cik: Option<String>,
    pub legal_name: Option<String>,
    pub sic: Option<String>,
    pub sic_description: Option<String>,
    pub exchanges: Vec<String>,
    pub state_of_incorporation: Option<String>,
    pub business_location: Option<LocationDto>,
    pub fiscal_year_end: Option<String>,
    pub filer_category: Option<String>,
    pub former_names: Vec<FormerNameDto>,
    pub website: Option<WebsiteDto>,
    pub employees: Option<EmployeesDto>,
    pub latest_annual: Option<AnnualDto>,
    pub description: Option<DescriptionDto>,
}

/// `GET /market/us/{symbol}/profile`.
#[derive(Debug, Serialize)]
pub struct UsProfileDto {
    pub symbol: String,
    pub status: &'static str,
    pub sec_disabled: bool,
    pub company: Option<UsCompanyDto>,
    pub sources: Vec<SourceDto>,
}

fn us_company(
    sec: Option<&SecProfile>,
    sec_at: Option<OffsetDateTime>,
    yahoo: Option<&YahooProfile>,
    yahoo_at: Option<OffsetDateTime>,
) -> Option<UsCompanyDto> {
    if sec.is_none() && yahoo.is_none() {
        return None;
    }
    let website = sec
        .and_then(|s| s.website.clone())
        .map(|url| WebsiteDto { url, source: "sec" })
        .or_else(|| {
            yahoo.and_then(|y| y.website.clone()).map(|url| WebsiteDto {
                url,
                source: "yahoo",
            })
        });
    let description = sec
        .and_then(|s| s.description.clone())
        .map(|text| DescriptionDto {
            text,
            source: "sec",
            language: "en",
            as_of: sec_at,
        })
        .or_else(|| {
            yahoo
                .and_then(|y| y.description.clone())
                .map(|text| DescriptionDto {
                    text,
                    source: "yahoo",
                    language: "en",
                    as_of: yahoo_at,
                })
        });
    Some(UsCompanyDto {
        cik: sec.map(|s| s.cik.clone()),
        legal_name: sec.and_then(|s| s.legal_name.clone()),
        sic: sec.and_then(|s| s.sic.clone()),
        sic_description: sec.and_then(|s| s.sic_description.clone()),
        exchanges: sec.map(|s| s.exchanges.clone()).unwrap_or_default(),
        state_of_incorporation: sec.and_then(|s| s.state_of_incorporation.clone()),
        business_location: sec
            .filter(|s| s.city.is_some() || s.state.is_some())
            .map(|s| LocationDto {
                city: s.city.clone(),
                state: s.state.clone(),
            }),
        fiscal_year_end: sec.and_then(|s| s.fiscal_year_end.clone()),
        filer_category: sec.and_then(|s| s.filer_category.clone()),
        former_names: sec
            .map(|s| {
                s.former_names
                    .iter()
                    .map(|f| FormerNameDto {
                        name: f.name.clone(),
                        until: f.until.map(day),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        website,
        employees: yahoo.and_then(|y| y.employees).map(|count| EmployeesDto {
            count,
            source: "yahoo",
            as_of: yahoo_at,
        }),
        latest_annual: sec
            .and_then(|s| s.latest_annual.as_ref())
            .map(|a| AnnualDto {
                form: a.form.clone(),
                filed: day(a.filed),
            }),
        description,
    })
}

/// `GET /market/us/{symbol}/profile`: o cadastro de um papel dos EUA. Pede a
/// leitura da SEC e a do Yahoo (reserva).
pub async fn us_profile(
    State(state): State<AppState>,
    _user: CurrentUser,
    ApiPath(raw): ApiPath<String>,
) -> ApiResult<Json<UsProfileDto>> {
    let now = OffsetDateTime::now_utc();
    Ok(Json(us_profile_of(&state.store, &raw, now).await?))
}

/// O cadastro de um papel dos EUA, como a rota o monta (a página do ativo e o
/// MCP, `get_asset_profile`, leem o mesmo). Pede a leitura da SEC e a do
/// Yahoo.
pub async fn us_profile_of(
    store: &Store,
    raw: &str,
    now: OffsetDateTime,
) -> ApiResult<UsProfileDto> {
    let symbol = valid_us_symbol(raw).ok_or_else(ApiError::not_found)?;
    store.request_sec_symbol(&symbol, now).await?;
    let stored = store
        .us_stored(std::slice::from_ref(&symbol))
        .await?
        .remove(&symbol)
        .unwrap_or(UsStored::Pending);
    let sec_disabled = match &stored {
        UsStored::Disabled(_) => true,
        UsStored::Ready(record) => record.disabled_reason.is_some(),
        _ => false,
    };
    let cik = store
        .sec_ciks(std::slice::from_ref(&symbol))
        .await?
        .into_values()
        .next();
    let sec_fetch = match cik {
        Some(cik) => store
            .profile_fetches("sec", &[sec_key(cik)])
            .await?
            .remove(&sec_key(cik)),
        None => None,
    };
    let sec_source = match (&sec_fetch, &stored) {
        (Some(_), _) => SourceDto::of_fetch("sec", sec_fetch.as_ref(), false),
        (None, UsStored::Disabled(_)) => SourceDto::new("sec", "disabled", None),
        (None, UsStored::NotInSec) => SourceDto::new("sec", "missing", None),
        (None, _) => SourceDto::new("sec", "pending", None),
    };
    let yahoo_disabled = store
        .profile_sources()
        .await?
        .get("yahoo")
        .is_some_and(|s| s.disabled);
    let quote = Market::Us.quote_symbol(&symbol).unwrap_or_default();
    let yahoo_fetch = store
        .profile_fetches("yahoo", std::slice::from_ref(&quote))
        .await?
        .remove(&quote);
    if !yahoo_disabled && due(yahoo_fetch.as_ref(), now) {
        store.request_profile("us", &symbol, now).await?;
    }
    let yahoo_source = SourceDto::of_fetch("yahoo", yahoo_fetch.as_ref(), yahoo_disabled);
    let sec: Option<SecProfile> = decode(sec_fetch.as_ref());
    let yahoo: Option<YahooProfile> = decode(yahoo_fetch.as_ref());
    let company = us_company(
        sec.as_ref(),
        sec_fetch.as_ref().and_then(|f| f.fetched_at),
        yahoo.as_ref(),
        yahoo_fetch.as_ref().and_then(|f| f.fetched_at),
    );
    let sources = vec![sec_source, yahoo_source];
    let pending = sources.iter().any(|s| s.status == "pending");
    Ok(UsProfileDto {
        status: page_status(&sources, pending),
        symbol,
        sec_disabled,
        company,
        sources,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetch(status: FetchStatus) -> ProfileFetch {
        ProfileFetch {
            status,
            profile: None,
            fetched_at: Some(OffsetDateTime::UNIX_EPOCH),
            attempted_at: OffsetDateTime::UNIX_EPOCH,
            last_error: None,
        }
    }

    #[test]
    fn a_source_says_what_its_last_reading_left() {
        let of = |f: Option<&ProfileFetch>, disabled| SourceDto::of_fetch("b3", f, disabled).status;
        assert_eq!(of(Some(&fetch(FetchStatus::Found)), false), "found");
        assert_eq!(of(Some(&fetch(FetchStatus::Missing)), false), "missing");
        assert_eq!(of(Some(&fetch(FetchStatus::Failed)), false), "failed");
        assert_eq!(of(None, false), "pending");
        // Desligada: o que já foi lido ainda vale; sem leitura, "disabled".
        assert_eq!(of(None, true), "disabled");
        assert_eq!(of(Some(&fetch(FetchStatus::Found)), true), "found");
    }

    #[test]
    fn the_sec_comes_first_and_yahoo_fills_the_gaps() {
        let sec = SecProfile {
            cik: "0000000001".into(),
            legal_name: Some("Exemplo Corp".into()),
            sic: None,
            sic_description: None,
            exchanges: vec![],
            state_of_incorporation: None,
            city: None,
            state: None,
            fiscal_year_end: None,
            filer_category: None,
            former_names: vec![],
            website: Some("https://exemplo.test".into()),
            description: None,
            latest_annual: None,
        };
        let yahoo = YahooProfile {
            website: Some("https://outro.test".into()),
            employees: Some(10),
            description: Some("Makes things.".into()),
        };
        let company = us_company(Some(&sec), None, Some(&yahoo), None).unwrap();
        assert_eq!(company.website.unwrap().source, "sec");
        assert_eq!(company.description.unwrap().source, "yahoo");
        assert_eq!(company.employees.unwrap().count, 10);
        assert_eq!(company.business_location, None);
        assert!(us_company(None, None, None, None).is_none());
    }
}
