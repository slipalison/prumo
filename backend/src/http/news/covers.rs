//! `GET /api/v1/news/covers/{id}`: a capa de uma notícia, em 640 px ou, com
//! `?size=thumb`, em 240 px de largura no máximo. É a miniatura que o Prumo escreveu
//! (`domain::news_cover`), servida do próprio domínio: nenhum portal vê quem lê. A
//! busca é da tarefa (`crate::news::portals`); aqui só se lê o banco.

use axum::extract::State;
use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use uuid::Uuid;

use crate::error::ApiResult;
use crate::http::icons::{harden, not_found};
use crate::http::{ApiPath, ApiQuery, AppState, CurrentUser};
use crate::store::news_portals::CoverSize;

/// A imagem de um endereço nunca muda: outra foto é outro `id`.
const COVER_CACHE: &str = "private, max-age=2592000, immutable";

/// Montada fora do `/api/v1` comum, pelo `Cache-Control` próprio (ver
/// `public_router`).
pub fn router() -> Router<AppState> {
    Router::new().route("/api/v1/news/covers/{id}", get(show))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeName {
    Thumb,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverQuery {
    pub size: Option<SizeName>,
}

pub async fn show(
    State(state): State<AppState>,
    _user: CurrentUser,
    ApiPath(id): ApiPath<String>,
    ApiQuery(query): ApiQuery<CoverQuery>,
) -> ApiResult<Response> {
    let size = match query.size {
        Some(SizeName::Thumb) => CoverSize::Thumb,
        None => CoverSize::Full,
    };
    let image = match Uuid::try_parse(&id) {
        Ok(id) => state.store.cover_image(id, size).await?,
        Err(_) => None,
    };
    let Some(image) = image else {
        return Ok(not_found());
    };
    let mut response = image.into_response();
    let out = response.headers_mut();
    out.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg"));
    out.insert(header::CACHE_CONTROL, HeaderValue::from_static(COVER_CACHE));
    harden(out);
    Ok(response)
}
