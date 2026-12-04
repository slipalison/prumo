//! A lista de ETFs da B3 pela página pública de fundos listados (a que o site
//! da B3 usa, sem login nem chave; medido em 02/12/2026):
//!
//! - `fundsListedProxy/Search/GetListFunds/{base64}` com
//!   `{"language":"pt-br","typeFund":"ETF","pageNumber":1,"pageSize":120,"keyword":""}`:
//!   `ETF` (renda variável, 138 fundos), `ETF-RF` (renda fixa, 78) e
//!   `ETF-CRIPTO` (27): 243 ETFs listados, todos `FIIM` no registro da CVM;
//! - `GetDetailFund/{base64}` com `{"idFNET":990,"idCEM":"BOVA","typeFund":"ETF"}`
//!   (o `idFNET` **numérico**: como texto volta vazio) dá o `tradingCode`
//!   (`BOVA11`) e o `cnpj` (14 dígitos). O mesmo caminho serve aos 3 tipos (o
//!   `typeFund` só ecoa em `typeName`; medido em 04/12/2026 com os ETFs de
//!   cripto e de renda fixa). A B3 às vezes responde **200 com corpo vazio**
//!   (`Content-Length: 0`, em ~0,1 s), ao acaso: o mesmo pedido, repetido,
//!   volta com o detalhe. É [`EMPTY_DETAIL`], e a volta tenta de novo.

use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;

const B3_BASE: &str = "https://sistemaswebb3-listados.b3.com.br";
/// O maior número de itens por página que a B3 aceita.
pub const PAGE_SIZE: u32 = 120;
/// O erro do detalhe que a B3 respondeu sem corpo (falha passageira dela).
pub const EMPTY_DETAIL: &str = "B3 respondeu o detalhe vazio";

/// O tipo de ETF na lista da B3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EtfKind {
    Equity,
    FixedIncome,
    Crypto,
}

impl EtfKind {
    pub const ALL: [EtfKind; 3] = [EtfKind::Equity, EtfKind::FixedIncome, EtfKind::Crypto];

    /// O `typeFund` da B3.
    pub fn type_fund(self) -> &'static str {
        match self {
            EtfKind::Equity => "ETF",
            EtfKind::FixedIncome => "ETF-RF",
            EtfKind::Crypto => "ETF-CRIPTO",
        }
    }

    /// O valor em `etf_b3_listing.kind`.
    pub fn code(self) -> &'static str {
        match self {
            EtfKind::Equity => "etf",
            EtfKind::FixedIncome => "etf_rf",
            EtfKind::Crypto => "etf_crypto",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        EtfKind::ALL.into_iter().find(|k| k.code() == code)
    }
}

/// Um ETF da lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedEtf {
    pub b3_id: i64,
    pub acronym: String,
    pub kind: EtfKind,
    pub name: String,
}

/// Uma página da lista e quantas páginas há.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListPage {
    pub items: Vec<ListedEtf>,
    pub total_pages: u32,
    /// Quantos ETFs a B3 diz que o tipo tem (para conferir a lista inteira).
    pub total_records: Option<u32>,
}

/// O detalhe de um ETF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EtfDetail {
    pub trading_code: Option<String>,
    pub cnpj: Option<String>,
}

fn valid_acronym(acronym: &str) -> bool {
    acronym.len() == 4
        && acronym
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// O parâmetro do caminho: o JSON da consulta em base64.
pub fn list_query(kind: EtfKind, page: u32) -> String {
    base64::engine::general_purpose::STANDARD.encode(format!(
        r#"{{"language":"pt-br","typeFund":"{}","pageNumber":{page},"pageSize":{PAGE_SIZE},"keyword":""}}"#,
        kind.type_fund()
    ))
}

pub fn detail_query(kind: EtfKind, b3_id: i64, acronym: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(format!(
        r#"{{"language":"pt-br","idFNET":{b3_id},"idCEM":"{acronym}","typeFund":"{}"}}"#,
        kind.type_fund()
    ))
}

/// Uma página da lista. Resposta sem `results` é erro (formato mudou), não
/// lista vazia.
pub fn parse_list(kind: EtfKind, body: &str) -> Result<ListPage, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("lista de ETFs da B3 ilegivel: {e}"))?;
    let results = value
        .get("results")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "lista de ETFs da B3 sem results".to_owned())?;
    let total_pages = value
        .get("page")
        .and_then(|p| p.get("totalPages"))
        .and_then(serde_json::Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(1);
    let total_records = value
        .get("page")
        .and_then(|p| p.get("totalRecords"))
        .and_then(serde_json::Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    let items = results
        .iter()
        .filter_map(|item| {
            let acronym = item.get("acronym")?.as_str()?.trim().to_ascii_uppercase();
            if !valid_acronym(&acronym) {
                return None;
            }
            Some(ListedEtf {
                b3_id: item.get("id")?.as_i64()?,
                acronym,
                kind,
                name: item
                    .get("fundName")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .chars()
                    .take(300)
                    .collect(),
            })
        })
        .collect();
    Ok(ListPage {
        items,
        total_pages,
        total_records,
    })
}

/// O detalhe: o código de negociação e o CNPJ, quando vêm bem formados.
/// Corpo vazio é [`EMPTY_DETAIL`] (a B3 falhou), não detalhe sem dado.
pub fn parse_detail(body: &str) -> Result<EtfDetail, String> {
    if body.trim().is_empty() {
        return Err(EMPTY_DETAIL.to_owned());
    }
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("detalhe do ETF ilegivel: {e}"))?;
    let text = |name: &str| {
        value
            .get(name)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
    };
    let trading_code = text("tradingCode")
        .map(str::to_ascii_uppercase)
        .filter(|c| (4..=12).contains(&c.len()) && c.chars().all(|ch| ch.is_ascii_alphanumeric()));
    let cnpj = text("cnpj")
        .map(|c| c.chars().filter(char::is_ascii_digit).collect::<String>())
        .filter(|c| c.len() == 14);
    Ok(EtfDetail { trading_code, cnpj })
}

/// A lista e o detalhe dos ETFs da B3 (trocados por um falso nos testes).
#[async_trait]
pub trait EtfDirectory: Send + Sync {
    async fn list(&self, kind: EtfKind, page: u32) -> Result<ListPage, String>;
    async fn detail(&self, kind: EtfKind, b3_id: i64, acronym: &str) -> Result<EtfDetail, String>;
}

/// As páginas públicas da B3.
pub struct B3Etfs {
    http: reqwest::Client,
    base: String,
}

impl B3Etfs {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_base(http, B3_BASE)
    }

    pub fn with_base(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
        }
    }

    async fn get(&self, url: String) -> Result<String, String> {
        let response = self
            .http
            .get(url)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| format!("B3 indisponivel: {}", e.without_url()))?;
        if !response.status().is_success() {
            return Err(format!("B3 respondeu {}", response.status()));
        }
        response
            .text()
            .await
            .map_err(|e| format!("B3 cortou a resposta: {}", e.without_url()))
    }
}

#[async_trait]
impl EtfDirectory for B3Etfs {
    async fn list(&self, kind: EtfKind, page: u32) -> Result<ListPage, String> {
        let url = format!(
            "{}/fundsListedProxy/Search/GetListFunds/{}",
            self.base,
            list_query(kind, page)
        );
        parse_list(kind, &self.get(url).await?)
    }

    async fn detail(&self, kind: EtfKind, b3_id: i64, acronym: &str) -> Result<EtfDetail, String> {
        if !valid_acronym(acronym) {
            return Err("sigla invalida".to_owned());
        }
        let url = format!(
            "{}/fundsListedProxy/Search/GetDetailFund/{}",
            self.base,
            detail_query(kind, b3_id, acronym)
        );
        parse_detail(&self.get(url).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_queries_are_the_json_the_site_sends() {
        let decode = |q: String| {
            String::from_utf8(base64::engine::general_purpose::STANDARD.decode(q).unwrap()).unwrap()
        };
        assert_eq!(
            decode(list_query(EtfKind::FixedIncome, 2)),
            r#"{"language":"pt-br","typeFund":"ETF-RF","pageNumber":2,"pageSize":120,"keyword":""}"#
        );
        assert_eq!(
            decode(detail_query(EtfKind::Equity, 990, "BOVA")),
            r#"{"language":"pt-br","idFNET":990,"idCEM":"BOVA","typeFund":"ETF"}"#
        );
        for kind in EtfKind::ALL {
            assert_eq!(EtfKind::parse(kind.code()), Some(kind));
        }
    }

    #[test]
    fn the_list_keeps_valid_acronyms_and_knows_the_pages() {
        let body = r#"{"page":{"pageNumber":1,"pageSize":120,"totalRecords":138,"totalPages":2},"results":[
            {"id":990,"typeName":null,"acronym":"BOVA","fundName":"FUNDO TESTE IBOVESPA CLASSE DE ÍNDICE","tradingName":"TESTE BOVA"},
            {"id":1,"acronym":"X","fundName":"sigla curta"},
            {"acronym":"SEMI","fundName":"sem id"}
        ]}"#;
        let page = parse_list(EtfKind::Equity, body).unwrap();
        assert_eq!(page.total_pages, 2);
        assert_eq!(page.total_records, Some(138));
        assert_eq!(
            page.items,
            vec![ListedEtf {
                b3_id: 990,
                acronym: "BOVA".into(),
                kind: EtfKind::Equity,
                name: "FUNDO TESTE IBOVESPA CLASSE DE ÍNDICE".into(),
            }]
        );
        assert!(parse_list(EtfKind::Equity, r#"{"page":null}"#).is_err());
        assert!(parse_list(EtfKind::Equity, "<html>").is_err());
    }

    #[test]
    fn the_detail_gives_the_trading_code_and_cnpj() {
        let detail = parse_detail(
            r#"{"idFNET":990,"tradingCode":"BOVA11","cnpj":"10406511000161","fundName":"X"}"#,
        )
        .unwrap();
        assert_eq!(detail.trading_code.as_deref(), Some("BOVA11"));
        assert_eq!(detail.cnpj.as_deref(), Some("10406511000161"));
        let empty = parse_detail(r#"{"tradingCode":null,"cnpj":"123"}"#).unwrap();
        assert_eq!(
            empty,
            EtfDetail {
                trading_code: None,
                cnpj: None
            }
        );
        assert_eq!(parse_detail("").unwrap_err(), EMPTY_DETAIL);
        assert_eq!(parse_detail(" \n").unwrap_err(), EMPTY_DETAIL);
        assert!(parse_detail("<html>").unwrap_err().contains("ilegivel"));
    }

    /// O detalhe de um ETF de cripto no formato que a B3 devolve (campos e
    /// ordem de 04/12/2026; fundo, CNPJ e números inventados).
    const CRYPTO_DETAIL: &str = r#"{"idFNET":5904,"typeFNET":"ETF","type":3,"typeName":"ETF-CRIPTO","acronym":"QBTC","tradingName":"TESTE QBTC","tradingCode":"QBTC11","tradingCodeOthers":"QBTC11T","cnpj":"33333333000191","classification":null,"webSite":"","fundAddress":"RUA FICTICIA, 1","fundPhoneNumberDDD":"11 ","fundPhoneNumber":"00000000","fundPhoneNumberFax":null,"positionManager":"ADMINISTRADORA FICTICIA","managerName":"PESSOA FICTICIA","fundName":"FUNDO TESTE BITCOIN FUNDO DE ÍNDICE","quotaCount":"100.000","quotaDateApproved":"17/09/2025"}"#;

    #[tokio::test]
    async fn the_crypto_detail_comes_from_the_same_path_and_an_empty_body_is_an_error() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let detail_path = format!(
            "/fundsListedProxy/Search/GetDetailFund/{}",
            detail_query(EtfKind::Crypto, 5904, "QBTC")
        );
        // A primeira resposta vem como a B3 falha: 200, JSON, sem corpo.
        Mock::given(method("GET"))
            .and(path(detail_path.as_str()))
            .respond_with(
                ResponseTemplate::new(200).insert_header("content-type", "application/json"),
            )
            .up_to_n_times(1)
            .with_priority(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(detail_path.as_str()))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/json")
                    .set_body_string(CRYPTO_DETAIL),
            )
            .mount(&server)
            .await;
        let b3 = B3Etfs::with_base(reqwest::Client::new(), &server.uri());
        assert_eq!(
            b3.detail(EtfKind::Crypto, 5904, "QBTC").await.unwrap_err(),
            EMPTY_DETAIL
        );
        assert_eq!(
            b3.detail(EtfKind::Crypto, 5904, "QBTC").await.unwrap(),
            EtfDetail {
                trading_code: Some("QBTC11".into()),
                cnpj: Some("33333333000191".into()),
            }
        );
    }
}
