//! O logo dos papéis dos EUA: a imagem pública da Financial Modeling Prep
//! (`images.financialmodelingprep.com/symbol/<TICKER>.png`), sem chave nem
//! conta. A brapi só cobre a B3.
//!
//! **Por que ela** (a escolha e as outras opções estão em `docs/icones.md`):
//! não pede conta nem chave (nada de segredo novo no servidor), atende pelo
//! ticker do jeito que o Prumo guarda (`BRK-B`), responde 404 quando não tem o
//! logo e os termos dela permitem o uso pessoal. O servidor busca **uma vez**
//! por símbolo, confere e reescreve o PNG (`domain::icon_png`), guarda no banco
//! e serve do próprio domínio; o navegador nunca fala com ela, e a revalidação
//! é a mesma da brapi (30 dias).
//!
//! O cliente HTTP é o que não segue redirecionamento (o mesmo dos logos da
//! brapi): uma resposta da fonte não leva o servidor para outro host. Nenhum
//! erro daqui cita URL, cabeçalho ou corpo.

use std::time::Duration;

use async_trait::async_trait;

use crate::brapi::{network, read_limited, FetchedLogo, LogoError, LogoSource};
use crate::domain::icon::icon_symbol;
use crate::domain::icon_png::MAX_PNG_BYTES;

/// De onde vêm os logos dos EUA.
pub const FMP_ORIGIN: &str = "https://images.financialmodelingprep.com";
const TIMEOUT: Duration = Duration::from_secs(15);
/// Quanto esperar quando a fonte manda parar sem dizer por quanto tempo.
const DEFAULT_WAIT: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone)]
pub struct FmpLogos {
    http: reqwest::Client,
    origin: String,
}

impl FmpLogos {
    /// `http` não deve seguir redirecionamento (ver o módulo).
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_origin(http, FMP_ORIGIN)
    }

    /// Com outra origem: os testes apontam para um servidor falso.
    pub fn with_origin(http: reqwest::Client, origin: &str) -> Self {
        Self {
            http,
            origin: origin.trim_end_matches('/').to_owned(),
        }
    }
}

#[async_trait]
impl LogoSource for FmpLogos {
    async fn fetch(&self, symbol: &str) -> Result<FetchedLogo, LogoError> {
        // O símbolo vai no caminho: só o formato do cache de logos passa.
        let symbol = icon_symbol(symbol).ok_or(LogoError::NotFound)?;
        let url = format!("{}/symbol/{symbol}.png", self.origin);
        let response = self
            .http
            .get(&url)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(network)?;
        match response.status().as_u16() {
            200 => {}
            404 => return Err(LogoError::NotFound),
            401 => return Err(LogoError::Unauthorized),
            403 => return Err(LogoError::Forbidden),
            429 => {
                let wait = response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .map_or(DEFAULT_WAIT, Duration::from_secs);
                return Err(LogoError::RateLimited(wait));
            }
            other => return Err(LogoError::Unavailable(format!("logo: status {other}"))),
        }
        let png = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.trim().to_ascii_lowercase().starts_with("image/png"));
        if !png {
            return Err(LogoError::Rejected("o logo nao veio como png".to_owned()));
        }
        let bytes = read_limited(response, MAX_PNG_BYTES)
            .await
            .map_err(|e| match e {
                LogoError::Rejected(_) => LogoError::Rejected("logo grande demais".to_owned()),
                other => other,
            })?;
        Ok(FetchedLogo { url, bytes })
    }
}
