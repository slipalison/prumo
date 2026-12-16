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
use serde_json::json;
use uuid::Uuid;

use super::portfolios::WritablePortfolio;
use super::{ApiJson, ApiPath, AppState, CurrentUser};
use crate::domain::portfolio::Scope;
use crate::error::{ApiError, ApiResult};
use crate::store::assistant_changes::NewChange;
use crate::store::taxpayers::{Taxpayer, TaxpayerPortfolios, TaxpayerRemoval};
use crate::store::{Store, StoreError};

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
        extensions: Vec::new(),
    }
}

impl TaxScope {
    /// O titular do alcance: o da carteira (sem titular, `not_taxed`), ou o
    /// "Eu" em "Todas". As rotas `/tax/*` e o assistente pelo MCP
    /// (`get_taxes`) leem o IR por aqui.
    pub async fn resolve(store: &Store, user: Uuid, scope: &Scope) -> ApiResult<Self> {
        let taxpayer = match scope {
            Scope::All { .. } => store.self_taxpayer(user).await?.ok_or_else(|| {
                tracing::error!("pessoa sem o titular Eu");
                ApiError::internal()
            })?,
            Scope::One(portfolio) => {
                let portfolio = store
                    .portfolio(user, *portfolio)
                    .await?
                    .ok_or_else(ApiError::not_found)?;
                let id = portfolio.taxpayer_id.ok_or_else(not_taxed)?;
                store
                    .taxpayer(user, id)
                    .await?
                    .ok_or_else(ApiError::not_found)?
            }
        };
        let portfolios = store.taxpayer_portfolios(taxpayer.id).await?;
        Ok(TaxScope {
            user,
            taxpayer,
            portfolios,
        })
    }

    /// O IR de um titular escolhido pelo id (o assistente aponta o titular
    /// pelo nome ou pelo id, `update_taxes`), com as carteiras dele. Titular
    /// de outra pessoa ou que não existe: 404.
    pub async fn of_taxpayer(store: &Store, user: Uuid, id: Uuid) -> ApiResult<Self> {
        let taxpayer = store
            .taxpayer(user, id)
            .await?
            .ok_or_else(ApiError::not_found)?;
        let portfolios = store.taxpayer_portfolios(taxpayer.id).await?;
        Ok(TaxScope {
            user,
            taxpayer,
            portfolios,
        })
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
        TaxScope::resolve(&state.store, user.id, &scope).await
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
        extensions: Vec::new(),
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
    let taxpayer = create_in(&state.store, user.id, &body.name, None).await?;
    Ok((StatusCode::CREATED, Json(TaxpayerDto::from(&taxpayer))))
}

/// Criar um titular, a mesma regra da tela e do assistente (`change`: a ação
/// do assistente, no histórico na mesma transação, com o depois `{ name }`):
/// o nome aparado, de 1 a 60 caracteres, único na pessoa. Só o nome: nenhum
/// documento.
pub(crate) async fn create_in(
    store: &Store,
    user: Uuid,
    name: &str,
    change: Option<&NewChange<'_>>,
) -> ApiResult<Taxpayer> {
    let name = clean_name(name)?;
    let change = change.map(|change| NewChange {
        before: None,
        after: Some(json!({ "name": name })),
        ..change.clone()
    });
    match store.create_taxpayer(user, &name, change.as_ref()).await {
        Ok(taxpayer) => Ok(taxpayer),
        Err(StoreError::Duplicate) => Err(name_taken()),
        Err(error) => Err(error.into()),
    }
}

/// `PATCH /taxpayers/{id}`: troca o nome (o "Eu" também pode).
pub async fn rename(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<TaxpayerRequest>,
) -> ApiResult<Json<TaxpayerDto>> {
    let renamed = rename_in(&state.store, user.id, id, &body.name, None).await?;
    Ok(Json(TaxpayerDto::from(&renamed)))
}

/// Renomear um titular, a mesma regra da tela e do assistente (`change`, com
/// o antes e o depois `{ name }`): o nome como na criação; o "Eu" também
/// pode. Titular de outra pessoa: 404.
pub(crate) async fn rename_in(
    store: &Store,
    user: Uuid,
    id: Uuid,
    name: &str,
    change: Option<&NewChange<'_>>,
) -> ApiResult<Taxpayer> {
    let name = clean_name(name)?;
    let change = match change {
        None => None,
        Some(change) => {
            let current = store
                .taxpayer(user, id)
                .await?
                .ok_or_else(ApiError::not_found)?;
            Some(NewChange {
                before: Some(json!({ "name": current.name })),
                after: Some(json!({ "name": name })),
                ..change.clone()
            })
        }
    };
    match store
        .rename_taxpayer(user, id, &name, change.as_ref())
        .await
    {
        Ok(found) => found.ok_or_else(ApiError::not_found),
        Err(StoreError::Duplicate) => Err(name_taken()),
        Err(error) => Err(error.into()),
    }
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
            extensions: Vec::new(),
        }),
        TaxpayerRemoval::InUse => Err(ApiError {
            status: StatusCode::CONFLICT,
            code: "taxpayer_in_use",
            title: "Titular com carteira",
            detail: "Ainda ha carteira com este titular. Troque o titular dela antes de remover."
                .to_owned(),
            extensions: Vec::new(),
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
