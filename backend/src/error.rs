//! Erros da API no formato RFC 9457 (`application/problem+json`).

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use std::collections::BTreeMap;

use serde::Serialize;

/// Um erro que a API devolve. `title` e `detail` são lidos pela pessoa; vão
/// sem acento porque também atravessam o log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub title: &'static str,
    pub detail: String,
    /// Membros de extensão do problema (RFC 9457 § 3.2), ao lado de `code`:
    /// o que a tela precisa para montar a frase sem ler o `detail` (o
    /// benchmark que falhou, o motivo). Nunca os nomes do problema
    /// (`type`, `title`, `status`, `detail`, `code`).
    pub extensions: Vec<(&'static str, String)>,
}

#[derive(Serialize)]
struct Problem<'a> {
    #[serde(rename = "type")]
    kind: String,
    title: &'a str,
    status: u16,
    detail: &'a str,
    code: &'a str,
    #[serde(flatten)]
    extensions: BTreeMap<&'a str, &'a str>,
}

impl ApiError {
    pub fn unauthenticated(detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code: "unauthenticated",
            title: "Acesso nao autorizado",
            detail: detail.into(),
            extensions: Vec::new(),
        }
    }

    pub fn validation(detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "validation_failed",
            title: "Dados invalidos",
            detail: detail.into(),
            extensions: Vec::new(),
        }
    }

    pub fn targets_must_sum_100(detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "targets_must_sum_100",
            title: "As metas precisam somar 100%",
            detail: detail.into(),
            extensions: Vec::new(),
        }
    }

    pub fn asset_already_exists(detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::CONFLICT,
            code: "asset_already_exists",
            title: "Esse ativo ja esta na carteira",
            detail: detail.into(),
            extensions: Vec::new(),
        }
    }

    /// O livro de lançamentos não fecha: venda (ou resgate, grupamento,
    /// ajuste) maior que a posição naquela data.
    pub fn exceeds_position(detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "exceeds_position",
            title: "O lancamento passa da posicao",
            detail: detail.into(),
            extensions: Vec::new(),
        }
    }

    /// O prazo de um objetivo no mês de hoje ou antes: não há aporte que
    /// chegue a tempo.
    pub fn deadline_in_the_past(detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "deadline_in_the_past",
            title: "O prazo precisa ser depois do mes de hoje",
            detail: detail.into(),
            extensions: Vec::new(),
        }
    }

    /// O benchmark do Rastreador não é índice, CDI nem papel da B3.
    /// `benchmark`: o que o pedido mandou (encurtado).
    pub fn benchmark_unknown(benchmark: &str, detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "benchmark_unknown",
            title: "Benchmark desconhecido",
            detail: detail.into(),
            extensions: vec![("benchmark", benchmark.to_owned())],
        }
    }

    /// O papel escolhido como benchmark não tem retorno total no período.
    /// `benchmark`: o ticker; `gap`: o motivo (`listed_after_base_date`...).
    pub fn benchmark_without_return(benchmark: &str, gap: &str, detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "benchmark_without_return",
            title: "O benchmark nao tem retorno no periodo",
            detail: detail.into(),
            extensions: vec![("benchmark", benchmark.to_owned()), ("gap", gap.to_owned())],
        }
    }

    /// O índice (ou o CDI) escolhido como benchmark ainda não tem número no
    /// período. `benchmark`: o código (`SMLL`); `gap`: o motivo.
    pub fn benchmark_unavailable(benchmark: &str, gap: &str, detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "benchmark_unavailable",
            title: "O indice ainda nao tem dado no periodo",
            detail: detail.into(),
            extensions: vec![("benchmark", benchmark.to_owned()), ("gap", gap.to_owned())],
        }
    }

    pub fn not_found() -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            code: "not_found",
            title: "Nao encontrado",
            detail: "O recurso pedido nao existe.".to_owned(),
            extensions: Vec::new(),
        }
    }

    pub fn quote_provider_unavailable() -> Self {
        Self {
            status: StatusCode::BAD_GATEWAY,
            code: "quote_provider_unavailable",
            title: "Provedor de cotacoes indisponivel",
            detail: "Nao foi possivel consultar as cotacoes agora. Tente de novo em instantes."
                .to_owned(),
            extensions: Vec::new(),
        }
    }

    pub fn internal() -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "internal",
            title: "Erro interno",
            detail: "Algo deu errado do nosso lado.".to_owned(),
            extensions: Vec::new(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = Problem {
            kind: format!("urn:prumo:error:{}", self.code),
            title: self.title,
            status: self.status.as_u16(),
            detail: &self.detail,
            code: self.code,
            extensions: self
                .extensions
                .iter()
                .map(|(key, value)| (*key, value.as_str()))
                .collect(),
        };
        let mut response = (self.status, axum::Json(body)).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        response
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        tracing::error!(error = %error, "falha no banco");
        ApiError::internal()
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    #[tokio::test]
    async fn renders_problem_json() {
        let response = ApiError::targets_must_sum_100("A soma enviada foi 95%.").into_response();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("application/problem+json")
        );
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["type"], "urn:prumo:error:targets_must_sum_100");
        assert_eq!(json["code"], "targets_must_sum_100");
        assert_eq!(json["status"], 422);
        assert_eq!(json["detail"], "A soma enviada foi 95%.");
        assert_eq!(json.as_object().map(|o| o.len()), Some(5));
    }

    /// Os membros de extensão vão ao lado de `code`, cada um no seu campo.
    #[tokio::test]
    async fn the_extensions_are_fields_of_the_problem() {
        let response = ApiError::benchmark_without_return(
            "NOVO3",
            "listed_after_base_date",
            "NOVO3 sem retorno.",
        )
        .into_response();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["code"], "benchmark_without_return");
        assert_eq!(json["benchmark"], "NOVO3");
        assert_eq!(json["gap"], "listed_after_base_date");
        assert_eq!(json["detail"], "NOVO3 sem retorno.");
    }

    #[test]
    fn every_constructor_has_its_status() {
        assert_eq!(
            ApiError::unauthenticated("x").status,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            ApiError::validation("x").status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(
            ApiError::asset_already_exists("x").status,
            StatusCode::CONFLICT
        );
        assert_eq!(ApiError::not_found().status, StatusCode::NOT_FOUND);
        assert_eq!(
            ApiError::deadline_in_the_past("x").status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(
            ApiError::exceeds_position("x").status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(
            ApiError::quote_provider_unavailable().status,
            StatusCode::BAD_GATEWAY
        );
        assert_eq!(
            ApiError::internal().status,
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(ApiError::from(sqlx::Error::RowNotFound).code, "internal");
    }
}
