//! Titulares do IR: de quem é o IR que uma rota `/tax/*` apura ([`TaxScope`])
//! e o cadastro mínimo `/taxpayers` (rota da pessoa: listar, criar, renomear,
//! tirar; o "Eu" não sai). Contrato em `docs/api.md`, "Carteiras" e
//! "Impostos", e a regra em `docs/ir.md` § 7.5.
//!
//! O IR é por CPF: `/portfolios/{pid}/tax/*` apura o titular da carteira, com
//! o livro de **todas** as carteiras dele; `all` (e a rota sem prefixo da
//! carteira 1, quando ela é do "Eu") apura o "Eu". Carteira sem titular fica
//! fora do IR: 404 `not_taxed`.

use axum::extract::{FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::portfolios::WritablePortfolio;
use super::{ApiJson, ApiPath, AppState, CurrentUser};
use crate::domain::portfolio::Scope;
use crate::error::{ApiError, ApiResult};
use crate::store::taxpayers::{Taxpayer, TaxpayerPortfolios, TaxpayerRemoval};
use crate::store::StoreError;

/// Tamanho do nome do titular (o mesmo da tabela).
const NAME_LIMIT: usize = 60;

/// De quem é o IR de uma rota `/tax/*`: o titular e as carteiras dele (todas,
/// arquivadas inclusive), não só a do prefixo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxScope {
    pub user: Uuid,
    pub taxpayer: Taxpayer,
    pub portfolios: Vec<Uuid>,
}

/// A carteira não tem titular no IR.
pub fn not_taxed() -> ApiError {
    ApiError {
        status: StatusCode::NOT_FOUND,
        code: "not_taxed",
        title: "Carteira fora do IR",
        detail:
            "Esta carteira nao tem titular no IR. Escolha um titular para ela para ver o imposto."
                .to_owned(),
    }
}

impl FromRequestParts<AppState> for TaxScope {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let user = CurrentUser::from_request_parts(parts, state).await?;
        let scope = Scope::from_request_parts(parts, state).await?;
        let taxpayer = match scope {
            Scope::All { .. } => state.store.self_taxpayer(user.id).await?.ok_or_else(|| {
                tracing::error!("pessoa sem o titular Eu");
                ApiError::internal()
            })?,
            Scope::One(portfolio) => {
                let portfolio = state
                    .store
                    .portfolio(user.id, portfolio)
                    .await?
                    .ok_or_else(ApiError::not_found)?;
                let id = portfolio.taxpayer_id.ok_or_else(not_taxed)?;
                state
                    .store
                    .taxpayer(user.id, id)
                    .await?
                    .ok_or_else(ApiError::not_found)?
            }
        };
        let portfolios = state.store.taxpayer_portfolios(taxpayer.id).await?;
        Ok(TaxScope {
            user: user.id,
            taxpayer,
            portfolios,
        })
    }
}

// ----------------------------------------------------------------- DTOs --

/// O titular, como as rotas do IR e `/taxpayers` o mostram.
#[derive(Debug, Clone, Serialize)]
pub struct TaxpayerDto {
    pub id: Uuid,
    pub name: String,
    pub is_self: bool,
}

impl From<&Taxpayer> for TaxpayerDto {
    fn from(t: &Taxpayer) -> Self {
        Self {
            id: t.id,
            name: t.name.clone(),
            is_self: t.is_self,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TaxpayerListItem {
    #[serde(flatten)]
    pub taxpayer: TaxpayerDto,
    /// As carteiras dele (arquivadas inclusive), na ordem da pessoa.
    pub portfolio_ids: Vec<Uuid>,
}

impl From<&TaxpayerPortfolios> for TaxpayerListItem {
    fn from(t: &TaxpayerPortfolios) -> Self {
        Self {
            taxpayer: TaxpayerDto::from(&t.taxpayer),
            portfolio_ids: t.portfolios.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TaxpayersResponse {
    pub taxpayers: Vec<TaxpayerListItem>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaxpayerRequest {
    pub name: String,
}

/// `PUT /tax/taxpayer`: o titular da carteira (`null` = fora do IR).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortfolioTaxpayerRequest {
    pub taxpayer_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct PortfolioTaxpayerDto {
    pub portfolio_id: Uuid,
    pub taxpayer: Option<TaxpayerDto>,
}

// ---------------------------------------------------------------- apoio --

fn clean_name(name: &str) -> ApiResult<String> {
    let name = name.trim();
    let length = name.chars().count();
    if length == 0 {
        return Err(ApiError::validation(
            "O nome do titular nao pode ficar vazio.",
        ));
    }
    if length > NAME_LIMIT {
        return Err(ApiError::validation(format!(
            "O nome do titular vai ate {NAME_LIMIT} caracteres."
        )));
    }
    Ok(name.to_owned())
}

fn name_taken() -> ApiError {
    ApiError {
        status: StatusCode::CONFLICT,
        code: "taxpayer_name_taken",
        title: "Titular com esse nome ja existe",
        detail: "Ja ha um titular com esse nome. Escolha outro.".to_owned(),
    }
}

// ---------------------------------------------------------------- rotas --

/// `GET /taxpayers`: os titulares da pessoa, "Eu" primeiro.
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<TaxpayersResponse>> {
    let taxpayers = state.store.taxpayers(user.id).await?;
    Ok(Json(TaxpayersResponse {
        taxpayers: taxpayers.iter().map(TaxpayerListItem::from).collect(),
    }))
}

/// `POST /taxpayers`: um titular novo (outro CPF), sem carteira ainda.
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<TaxpayerRequest>,
) -> ApiResult<(StatusCode, Json<TaxpayerDto>)> {
    let name = clean_name(&body.name)?;
    let taxpayer = match state.store.create_taxpayer(user.id, &name).await {
        Ok(taxpayer) => taxpayer,
        Err(StoreError::Duplicate) => return Err(name_taken()),
        Err(error) => return Err(error.into()),
    };
    Ok((StatusCode::CREATED, Json(TaxpayerDto::from(&taxpayer))))
}

/// `PATCH /taxpayers/{id}`: troca o nome (o "Eu" também pode).
pub async fn rename(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<TaxpayerRequest>,
) -> ApiResult<Json<TaxpayerDto>> {
    let name = clean_name(&body.name)?;
    let renamed = match state.store.rename_taxpayer(user.id, id, &name).await {
        Ok(found) => found.ok_or_else(ApiError::not_found)?,
        Err(StoreError::Duplicate) => return Err(name_taken()),
        Err(error) => return Err(error.into()),
    };
    Ok(Json(TaxpayerDto::from(&renamed)))
}

/// `DELETE /taxpayers/{id}`: tira um titular sem carteira. O "Eu" não sai.
pub async fn remove(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
) -> ApiResult<StatusCode> {
    match state.store.delete_taxpayer(user.id, id).await? {
        TaxpayerRemoval::Removed => Ok(StatusCode::NO_CONTENT),
        TaxpayerRemoval::NotFound => Err(ApiError::not_found()),
        TaxpayerRemoval::IsSelf => Err(ApiError {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "taxpayer_is_self",
            title: "O titular Eu nao sai",
            detail: "O titular da propria pessoa nao pode ser removido; o nome dele pode mudar."
                .to_owned(),
        }),
        TaxpayerRemoval::InUse => Err(ApiError {
            status: StatusCode::CONFLICT,
            code: "taxpayer_in_use",
            title: "Titular com carteira",
            detail: "Ainda ha carteira com este titular. Troque o titular dela antes de remover."
                .to_owned(),
        }),
    }
}

/// `PUT /tax/taxpayer` (na carteira do prefixo; `all` é 422): de quem é o IR
/// desta carteira. `null` tira a carteira do IR.
pub async fn set_portfolio_taxpayer(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiJson(body): ApiJson<PortfolioTaxpayerRequest>,
) -> ApiResult<Json<PortfolioTaxpayerDto>> {
    let taxpayer = match body.taxpayer_id {
        None => None,
        Some(id) => Some(
            state
                .store
                .taxpayer(user.id, id)
                .await?
                .ok_or_else(|| ApiError::validation("Esse titular nao existe."))?,
        ),
    };
    if taxpayer.as_ref().is_some_and(|t| !t.is_self)
        && !state.store.person_tax_keys_released().await?
    {
        // Até a 0046, as chaves do IR por pessoa (0015/0029) seguem de pé para
        // o pod velho do canário: o saldo, o DARF pago e o IR retido de um
        // segundo titular bateriam nas do "Eu".
        return Err(ApiError {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "taxpayer_unavailable",
            title: "Outro titular ainda indisponivel",
            detail: "Carteira de outro titular entra com a proxima versao do banco.".to_owned(),
        });
    }
    let id = portfolio.as_uuid();
    if !state
        .store
        .set_portfolio_taxpayer(user.id, id, taxpayer.as_ref().map(|t| t.id))
        .await?
    {
        return Err(ApiError::not_found());
    }
    Ok(Json(PortfolioTaxpayerDto {
        portfolio_id: id,
        taxpayer: taxpayer.as_ref().map(TaxpayerDto::from),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_bounded() {
        assert_eq!(clean_name("  Ana  ").unwrap(), "Ana");
        assert!(clean_name("   ").is_err());
        assert!(clean_name(&"a".repeat(61)).is_err());
        assert_eq!(clean_name(&"é".repeat(60)).unwrap().chars().count(), 60);
    }

    #[test]
    fn out_of_the_tax_is_404() {
        let error = not_taxed();
        assert_eq!(error.status, StatusCode::NOT_FOUND);
        assert_eq!(error.code, "not_taxed");
        assert_eq!(name_taken().status, StatusCode::CONFLICT);
    }
}
