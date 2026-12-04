//! Os dados de ETF contra fontes falsas (wiremock com arquivos no formato real
//! da CVM e da SEC, zip com data descriptor como o da SEC; a lista da B3 e os
//! preços em memória) e um Postgres de verdade: a volta lê a CVM, guarda a carteira, o balancete e a
//! diferença para o índice, calcula a mediana e as regras respondem; a fonte
//! que falha fica registrada sem derrubar as outras; sem `SEC_USER_AGENT` nada
//! vai à SEC e as regras dos EUA dizem por quê; com ele, o N-CEN, o
//! Risk/Return e o N-PORT respondem as regras dos EUA.
//!
//! Fundos, CNPJs, tickers e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use common::*;
use prumo::config::Secret;
use prumo::domain::asset_class::AssetClass;
use prumo::domain::auto_answers::{AutoRule, EvidenceSource, Reason};
use prumo::domain::etf_metrics::{answer, Measure, Venue, RULES};
use prumo::etf_data::b3::{
    detail_query, list_query, B3Etfs, EtfDetail, EtfDirectory, EtfKind, ListPage, ListedEtf,
    EMPTY_DETAIL,
};
use prumo::etf_data::tracking::PriceSources;
use prumo::etf_data::{
    due, nport_due, EtfBases, EtfDataService, B3_LIST_KEY, CLAIM_FOR, CVM_REGISTRY_KEY,
    DETAIL_ATTEMPTS, RETRY_AFTER, REVALIDATE_AFTER,
};
use prumo::history::Series;
use prumo::sec::client::Bases;
use prumo::store::etf_data::SEC_KEY;
use prumo::store::{NewAsset, Store};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::{date, datetime};
use time::{Date, OffsetDateTime};
use uuid::Uuid;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const NOW: OffsetDateTime = datetime!(2026-12-03 12:00 UTC);
const UA: &str = "Pessoa Ficticia contato@exemplo.invalid";
const CNPJ: &str = "11111111000191";

/// O zip como a SEC publica: escrito em fluxo, com o tamanho de cada entrada
/// só no *data descriptor*, depois dos dados (bit 3 das flags; o cabeçalho
/// local leva tamanho zero). A leitura em fluxo do crate `zip` recusa esse
/// arquivo ("The file length is not available in the local header").
fn zip(files: &[(&str, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut writer = zip::ZipWriter::new_stream(&mut out);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, content) in files {
            writer.start_file(*name, options).unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap();
    }
    // A primeira entrada usa data descriptor, como o arquivo real.
    assert_eq!(&out[..4], b"PK");
    assert_ne!(u16::from_le_bytes([out[6], out[7]]) & 0x0008, 0);
    out
}

// -- CVM ----------------------------------------------------------------------

const FUND_HEADER: &str = "ID_Registro_Fundo;CNPJ_Fundo;Codigo_CVM;Data_Registro;Data_Constituicao;Tipo_Fundo;Denominacao_Social;Data_Cancelamento;Situacao;Data_Inicio_Situacao;Data_Adaptacao_RCVM175;Data_Inicio_Exercicio_Social;Data_Fim_Exercicio_Social;Patrimonio_Liquido;Data_Patrimonio_Liquido;Diretor;CNPJ_Administrador;Administrador;Tipo_Pessoa_Gestor;CPF_CNPJ_Gestor;Gestor";
const CLASS_HEADER: &str = "ID_Registro_Fundo;ID_Registro_Classe;CNPJ_Classe;Codigo_CVM;Data_Registro;Data_Constituicao;Data_Inicio;Tipo_Classe;Denominacao_Social;Situacao;Data_Inicio_Situacao;Classificacao;Indicador_Desempenho;Classe_Cotas;Classificacao_Anbima;Tributacao_Longo_Prazo;Entidade_Investimento;Permitido_Aplicacao_CemPorCento_Exterior;Classe_ESG;Forma_Condominio;Exclusivo;Publico_Alvo;Patrimonio_Liquido;Data_Patrimonio_Liquido;CNPJ_Auditor;Auditor;CNPJ_Custodiante;Custodiante;CNPJ_Controlador;Controlador";

fn registry() -> Vec<u8> {
    let classes = format!(
        "{CLASS_HEADER}\n10;20;{CNPJ};27;2025-04-23;2025-04-23;2025-04-23;Classes de Cotas de Fundos FIIM;FUNDO TESTE IBOVESPA;Em Funcionamento Normal;2025-04-23;;;;;;;;N;Aberto;;;500000000.00;2026-11-30;;;;;;\n"
    );
    let funds = format!(
        "{FUND_HEADER}\n10;{CNPJ};27;2010-01-04;2010-01-04;FIIM;FUNDO TESTE IBOVESPA;;Em Funcionamento Normal;2010-01-04;2025-04-23;2026-04-01;2027-03-31;1;2025-04-30;;;;PJ;99999999000191;GESTORA FICTICIA\n"
    );
    zip(&[
        ("registro_classe.csv", classes),
        ("registro_fundo.csv", funds),
    ])
}

const CDA_HEADER: &str = "TP_FUNDO_CLASSE;CNPJ_FUNDO_CLASSE;DENOM_SOCIAL;DT_COMPTC;ID_DOC;VL_PATRIM_LIQ;TP_APLIC;TP_ATIVO;EMISSOR_LIGADO;TP_NEGOC;QT_VENDA_NEGOC;VL_VENDA_NEGOC;QT_AQUIS_NEGOC;VL_AQUIS_NEGOC;QT_POS_FINAL;VL_MERC_POS_FINAL;VL_CUSTO_POS_FINAL;DT_CONFID_APLIC;CD_ATIVO;DS_ATIVO;DT_VENC;PF_PJ_EMISSOR;CPF_CNPJ_EMISSOR;EMISSOR;RISCO_EMISSOR;CD_SELIC;DT_INI_VIGENCIA;CD_PAIS;PAIS;CD_BV_MERC;BV_MERC";

/// Uma carteira de 60 ações (a maior com 5%).
fn cda() -> Vec<u8> {
    let mut lines = vec![CDA_HEADER.to_owned()];
    for i in 0..60 {
        let value = if i == 0 { "25000000.00" } else { "8050847.45" };
        lines.push(format!(
            "CLASSES FIIM;11.111.111/0001-91;FUNDO;2026-10-31;1;500000000.00;Acoes;Acao ordinaria;N;;;;;;;{value};;;AC{i:02}3;;;;;;;;;;;;"
        ));
    }
    let confidential = "TP_FUNDO_CLASSE;CNPJ_FUNDO_CLASSE;DENOM_SOCIAL;DT_COMPTC;ID_DOC;TP_APLIC;VL_VENDA_NEGOC;VL_AQUIS_NEGOC;VL_MERC_POS_FINAL;VL_CUSTO_POS_FINAL;DT_CONFID_APLIC\n".to_owned();
    zip(&[
        ("cda_fie_202610.csv", lines.join("\n")),
        ("cda_fie_CONFID_202610.csv", confidential),
    ])
}

/// O balancete de um mês do exercício abr/2025–mar/2026: patrimônio de 500
/// milhões e 0,10% ao ano de taxa, acumulada desde abril.
fn ledger(year: i32, month: u8) -> Vec<u8> {
    let k = if month >= 4 { month - 3 } else { month + 9 };
    let fee = Decimal::from(500_000) * Decimal::from(k) / Decimal::from(12);
    let day = match month {
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let csv = format!(
        "TP_FUNDO_CLASSE;CNPJ_FUNDO_CLASSE;DT_COMPTC;PLANO_CONTA_BALCTE;CD_CONTA_BALCTE;VL_SALDO_BALCTE\n\
         CLASSES FIIM;11.111.111/0001-91;{year}-{month:02}-{day};COFI;10000007;500000000.00\n\
         CLASSES FIIM;11.111.111/0001-91;{year}-{month:02}-{day};COFI;40000008;0.00\n\
         CLASSES FIIM;11.111.111/0001-91;{year}-{month:02}-{day};COFI;81781001;-{}\n",
        fee.round_dp(2)
    );
    zip(&[(&format!("balancete_fie_{year}{month:02}.csv"), csv)])
}

/// Novembro publicado pela metade: só outro fundo (a carteira de outubro do
/// fundo de teste continua valendo).
fn cda_partial() -> Vec<u8> {
    let line = "CLASSES FIIM;22.222.222/0001-91;OUTRO;2026-11-30;1;1000.00;Titulos Publicos;;N;;;;;;;1000.00;;;;;2030-01-01;;;;;210100;;;;;";
    zip(&[
        (
            "cda_fie_202611.csv",
            format!(
                "{CDA_HEADER}
{line}"
            ),
        ),
        (
            "cda_fie_CONFID_202611.csv",
            "TP_FUNDO_CLASSE;CNPJ_FUNDO_CLASSE
"
            .to_owned(),
        ),
    ])
}

async fn mount_cvm(server: &MockServer, registry_status: u16) {
    let registry_response = if registry_status == 200 {
        ResponseTemplate::new(200)
            .set_body_bytes(registry())
            .insert_header("etag", "\"r1\"")
    } else {
        ResponseTemplate::new(registry_status)
    };
    Mock::given(method("GET"))
        .and(path("/dados/FI/CAD/DADOS/registro_fundo_classe.zip"))
        .respond_with(registry_response)
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/dados/FI/DOC/CDA/DADOS/cda_fi_202611.zip"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(cda_partial()))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/dados/FI/DOC/CDA/DADOS/cda_fi_202610.zip"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(cda()))
        .mount(server)
        .await;
    for (year, month) in (4..=12)
        .map(|m| (2025, m))
        .chain((1..=3).map(|m| (2026, m)))
    {
        Mock::given(method("GET"))
            .and(path(format!(
                "/dados/FIE/DOC/BALANCETE/DADOS/balancete_fie_{year}{month:02}.zip"
            )))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(ledger(year, month)))
            .mount(server)
            .await;
    }
}

// -- B3 e preços em memória --------------------------------------------------

struct FakeB3 {
    fail: bool,
}

#[async_trait]
impl EtfDirectory for FakeB3 {
    async fn list(&self, kind: EtfKind, _page: u32) -> Result<ListPage, String> {
        if self.fail {
            return Err("B3 respondeu 503".to_owned());
        }
        let (acronym, name) = match kind {
            EtfKind::Equity => ("TSTE", "FUNDO TESTE IBOVESPA"),
            EtfKind::FixedIncome => ("TSRF", "FUNDO TESTE IMA-B"),
            EtfKind::Crypto => ("TSCR", "FUNDO TESTE CRIPTO"),
        };
        let items = vec![ListedEtf {
            b3_id: 990,
            acronym: acronym.into(),
            kind,
            name: name.into(),
        }];
        Ok(ListPage {
            total_records: Some(u32::try_from(items.len()).unwrap()),
            items,
            total_pages: 1,
        })
    }

    async fn detail(&self, _: EtfKind, _: i64, acronym: &str) -> Result<EtfDetail, String> {
        Ok(EtfDetail {
            trading_code: Some(format!("{acronym}11")),
            cnpj: Some(
                if acronym == "TSTE" {
                    CNPJ
                } else {
                    "22222222000191"
                }
                .to_owned(),
            ),
        })
    }
}

struct FakePrices(HashMap<String, Series>);

#[async_trait]
impl PriceSources for FakePrices {
    async fn adjusted(&self, symbol: &str, _: Date, _: Date) -> Result<Series, String> {
        self.0
            .get(symbol)
            .cloned()
            .ok_or_else(|| "sem serie".to_owned())
    }

    async fn b3_index(&self, code: &'static str, from: Date, to: Date) -> Result<Series, String> {
        self.adjusted(code, from, to).await
    }
}

fn prices() -> Arc<FakePrices> {
    let year =
        |a: Decimal, b: Decimal| vec![(date!(2025 - 12 - 01), a), (date!(2026 - 12 - 01), b)];
    Arc::new(FakePrices(HashMap::from([
        ("IBOV".to_owned(), year(dec!(100), dec!(110))),
        ("TSTE11.SA".to_owned(), year(dec!(50), dec!(54.9))),
    ])))
}

fn service(
    store: &Store,
    cvm: &MockServer,
    sec: &MockServer,
    b3_fails: bool,
    user_agent: Option<&str>,
) -> EtfDataService {
    EtfDataService::new(
        store.clone(),
        reqwest::Client::new(),
        Arc::new(FakeB3 { fail: b3_fails }),
        prices(),
        user_agent.map(Secret::new),
        true,
        EtfBases {
            cvm: cvm.uri(),
            sec: Bases {
                www: sec.uri(),
                data: sec.uri(),
            },
        },
    )
    .with_pause(Duration::ZERO)
}

async fn asset(store: &Store, user: Uuid, symbol: &str, class: AssetClass, b3: bool) {
    store
        .insert_asset(
            user,
            prumo::domain::portfolio::PortfolioId::first_of(user),
            &NewAsset {
                asset_class: class,
                symbol: Some(symbol.to_owned()),
                display_name: symbol.to_owned(),
                quantity: dec!(10),
                manual_price: None,
                score_override: None,
                listed_on_b3: b3,
                treasury: false,
                ceiling: prumo::domain::ceiling::CeilingChoice::None,
            },
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn the_rounds_read_cvm_b3_and_prices_and_the_b3_rules_answer() {
    let db = database().await;
    let cvm = MockServer::start().await;
    let sec = MockServer::start().await;
    mount_cvm(&cvm, 200).await;
    let user = db.store.ensure_user("etf@teste.local").await.unwrap();
    asset(&db.store, user, "TSTE11", AssetClass::BrStocks, true).await;

    let service = service(&db.store, &cvm, &sec, false, None);
    let mut reads = 0;
    for _ in 0..4 {
        let report = service.round(NOW).await.unwrap();
        reads += report.sources_read;
    }
    // Registro, 2 CDAs, 12 balancetes e a lista da B3.
    assert_eq!(reads, 16);

    let data = db.store.etf_data_for("TSTE11", Venue::B3).await.unwrap();
    assert!(data.identified);
    assert_eq!(data.constituted_on, Some(date!(2010 - 01 - 04)));
    assert_eq!(
        data.portfolio.as_ref().map(|p| p.reference),
        Some(date!(2026 - 10 - 31))
    );

    let fee = answer(AutoRule::EtfFeeMax, &data, NOW.date());
    assert_eq!(fee.answer, Some(true), "{fee:?}");
    assert_eq!(fee.evidence.source, EvidenceSource::CvmExpenseEstimate);
    assert!(
        fee.evidence.facts.iter().any(|f| f.value == "0.001"),
        "{fee:?}"
    );

    let assets = answer(AutoRule::EtfNetAssetsMin, &data, NOW.date());
    assert_eq!(assets.answer, Some(true));
    let holdings = answer(AutoRule::EtfHoldingsMin, &data, NOW.date());
    assert_eq!(holdings.answer, Some(true), "{holdings:?}");
    let top = answer(AutoRule::EtfTopWeightMax, &data, NOW.date());
    assert_eq!(top.answer, Some(true));

    let tracking = answer(AutoRule::EtfTracking12m, &data, NOW.date());
    assert_eq!(tracking.answer, Some(true), "{tracking:?}");
    assert_eq!(tracking.evidence.source, EvidenceSource::B3PriceTracking);

    // Giro: na B3 não há dado aberto.
    let turnover = answer(AutoRule::EtfTurnoverMax, &data, NOW.date());
    assert_eq!(turnover.answer, None);
    assert_eq!(turnover.evidence.reason, Some(Reason::NoOpenData));

    // A mediana do universo (um fundo) vai junto da evidência.
    assert_eq!(data.medians[&Measure::NetAssets].sample, 1);
    assert_eq!(data.medians[&Measure::NetAssets].value, dec!(500000000));
    assert!(data.medians.contains_key(&Measure::FeeEstimate));
    assert!(assets
        .evidence
        .facts
        .iter()
        .any(|f| f.label.contains("mediana dos ETFs da B3")));

    // Papel fora da lista da B3: não é ETF.
    let other = db.store.etf_data_for("XPTO11", Venue::B3).await.unwrap();
    assert_eq!(
        answer(AutoRule::EtfFeeMax, &other, NOW.date())
            .evidence
            .reason,
        Some(Reason::NotAnEtf)
    );

    let before = db.store.etf_data_fingerprint().await.unwrap();

    // No dia seguinte o registro vai com If-None-Match.
    Mock::given(method("GET"))
        .and(path("/dados/FI/CAD/DADOS/registro_fundo_classe.zip"))
        .and(header("if-none-match", "\"r1\""))
        .respond_with(ResponseTemplate::new(304))
        .with_priority(1)
        .mount(&cvm)
        .await;
    service
        .round(NOW + time::Duration::hours(21))
        .await
        .unwrap();
    let state = db.store.etf_source(CVM_REGISTRY_KEY).await.unwrap();
    assert_eq!(state.checked_at, Some(NOW + time::Duration::hours(21)));
    assert_eq!(state.validators.etag.as_deref(), Some("\"r1\""));
    assert_ne!(db.store.etf_data_fingerprint().await.unwrap(), before);
}

#[tokio::test]
async fn a_failing_source_is_recorded_and_the_others_go_on() {
    let db = database().await;
    let cvm = MockServer::start().await;
    let sec = MockServer::start().await;
    mount_cvm(&cvm, 500).await;
    let user = db.store.ensure_user("etffalha@teste.local").await.unwrap();
    asset(&db.store, user, "TSTE11", AssetClass::BrStocks, true).await;

    let report = service(&db.store, &cvm, &sec, false, None)
        .round(NOW)
        .await
        .unwrap();
    assert!(report.failures >= 1);
    let registry = db.store.etf_source(CVM_REGISTRY_KEY).await.unwrap();
    assert!(registry.last_error.unwrap().contains("500"));
    assert_eq!(registry_hits(&cvm).await, 1);
    // Uma hora depois o registro que falhou espera (a reserva da volta nova
    // não conta como tentativa).
    service(&db.store, &cvm, &sec, false, None)
        .round(NOW + time::Duration::hours(1))
        .await
        .unwrap();
    assert_eq!(registry_hits(&cvm).await, 1);
    // A lista da B3 e a carteira foram lidas mesmo assim.
    assert!(db
        .store
        .etf_source(B3_LIST_KEY)
        .await
        .unwrap()
        .checked_at
        .is_some());
    let data = db.store.etf_data_for("TSTE11", Venue::B3).await.unwrap();
    assert!(data.portfolio.is_some());
    assert!(data.net_assets.is_none());
    assert_eq!(
        answer(AutoRule::EtfNetAssetsMin, &data, NOW.date())
            .evidence
            .reason,
        Some(Reason::NoCvmData)
    );

    // A B3 fora do ar: a lista gravada fica.
    let later = NOW + time::Duration::hours(21);
    service(&db.store, &cvm, &sec, true, None)
        .round(later)
        .await
        .unwrap();
    let list = db.store.etf_source(B3_LIST_KEY).await.unwrap();
    assert!(list.last_error.unwrap().contains("503"));
    assert_eq!(db.store.etf_listing().await.unwrap().len(), 3);
    // Passada a espera, o registro que falhou é pedido de novo.
    assert_eq!(registry_hits(&cvm).await, 2);
}

async fn registry_hits(cvm: &MockServer) -> usize {
    cvm.received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|r| r.url.path() == "/dados/FI/CAD/DADOS/registro_fundo_classe.zip")
        .count()
}

/// A lista da B3 falsa cujo primeiro pedido de detalhe faz o papel da outra
/// réplica: grava o detalhe dos outros ETFs agora e solta as reservas.
struct OtherReplicaB3 {
    inner: FakeB3,
    store: Store,
    calls: std::sync::Mutex<Vec<String>>,
}

#[async_trait]
impl EtfDirectory for OtherReplicaB3 {
    async fn list(&self, kind: EtfKind, page: u32) -> Result<ListPage, String> {
        self.inner.list(kind, page).await
    }

    async fn detail(&self, kind: EtfKind, b3_id: i64, acronym: &str) -> Result<EtfDetail, String> {
        let first = {
            let mut calls = self.calls.lock().unwrap();
            calls.push(acronym.to_owned());
            calls.len() == 1
        };
        if first {
            for other in ["TSTE", "TSRF", "TSCR"]
                .into_iter()
                .filter(|a| *a != acronym)
            {
                let detail = self.inner.detail(kind, b3_id, other).await?;
                self.store
                    .save_etf_detail(other, &detail, NOW)
                    .await
                    .unwrap();
            }
        }
        self.inner.detail(kind, b3_id, acronym).await
    }
}

#[tokio::test]
async fn a_detail_another_replica_just_read_is_not_read_again() {
    let db = database().await;
    let cvm = MockServer::start().await;
    let sec = MockServer::start().await;
    let directory = Arc::new(OtherReplicaB3 {
        inner: FakeB3 { fail: false },
        store: db.store.clone(),
        calls: std::sync::Mutex::default(),
    });
    let report = EtfDataService::new(
        db.store.clone(),
        reqwest::Client::new(),
        Arc::clone(&directory) as Arc<dyn EtfDirectory>,
        prices(),
        None,
        true,
        EtfBases {
            cvm: cvm.uri(),
            sec: Bases {
                www: sec.uri(),
                data: sec.uri(),
            },
        },
    )
    .with_pause(Duration::ZERO)
    .round(NOW)
    .await
    .unwrap();
    // A lista lida no começo dizia que os três ETFs não tinham detalhe; a
    // reserva devolve o estado de agora, e o que a outra réplica gravou vale.
    assert_eq!(directory.calls.lock().unwrap().len(), 1, "{report:?}");
    assert_eq!(report.details, 1);
    assert_eq!(db.store.etf_listing().await.unwrap().len(), 3);
}

// -- B3 de verdade (servidor falso no formato da página pública) -------------

/// Uma página da lista no formato da B3 (campos de 04/12/2026).
fn b3_list(items: &[(i64, &str, &str)]) -> String {
    let results: Vec<String> = items
        .iter()
        .map(|(id, acronym, name)| {
            format!(
                r#"{{"id":{id},"typeName":null,"acronym":"{acronym}","fundName":"{name}","tradingName":"TESTE {acronym}"}}"#
            )
        })
        .collect();
    format!(
        r#"{{"page":{{"pageNumber":1,"pageSize":120,"totalRecords":{},"totalPages":1}},"results":[{}]}}"#,
        items.len(),
        results.join(",")
    )
}

/// O detalhe no formato da B3 (os campos que vêm antes e depois do CNPJ).
fn b3_detail(id: i64, acronym: &str, type_name: &str, cnpj: &str) -> String {
    format!(
        r#"{{"idFNET":{id},"typeFNET":"ETF","type":3,"typeName":"{type_name}","acronym":"{acronym}","tradingName":"TESTE {acronym}","tradingCode":"{acronym}11","tradingCodeOthers":"{acronym}11T","cnpj":"{cnpj}","classification":null,"webSite":"","fundAddress":"RUA FICTICIA, 1","positionManager":"ADMINISTRADORA FICTICIA","fundName":"FUNDO TESTE {acronym} FUNDO DE ÍNDICE","quotaCount":"100.000"}}"#
    )
}

fn detail_path(kind: EtfKind, id: i64, acronym: &str) -> String {
    format!(
        "/fundsListedProxy/Search/GetDetailFund/{}",
        detail_query(kind, id, acronym)
    )
}

/// A falha da B3: 200, JSON, sem corpo.
fn b3_empty() -> ResponseTemplate {
    ResponseTemplate::new(200).insert_header("content-type", "application/json")
}

fn b3_json(body: String) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "application/json")
        .set_body_string(body)
}

/// A B3 falsa: o ETF de cripto QBTC (de alguém) responde vazio duas vezes e
/// depois o detalhe com o CNPJ do fundo da CVM falsa; o HASH responde sempre
/// vazio; os outros respondem de primeira.
async fn mount_b3(server: &MockServer) {
    for (kind, items) in [
        (EtfKind::Equity, vec![(990, "TSTE", "FUNDO TESTE IBOVESPA")]),
        (
            EtfKind::FixedIncome,
            vec![(991, "TSRF", "FUNDO TESTE IMA-B")],
        ),
        (
            EtfKind::Crypto,
            vec![
                (5904, "QBTC", "FUNDO TESTE BITCOIN"),
                (5899, "HASH", "FUNDO TESTE CRIPTO"),
            ],
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(format!(
                "/fundsListedProxy/Search/GetListFunds/{}",
                list_query(kind, 1)
            )))
            .respond_with(b3_json(b3_list(&items)))
            .mount(server)
            .await;
    }
    let qbtc = detail_path(EtfKind::Crypto, 5904, "QBTC");
    Mock::given(method("GET"))
        .and(path(qbtc.as_str()))
        .respond_with(b3_empty())
        .up_to_n_times(2)
        .with_priority(1)
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(qbtc.as_str()))
        .respond_with(b3_json(b3_detail(5904, "QBTC", "ETF-CRIPTO", CNPJ)))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(detail_path(EtfKind::Crypto, 5899, "HASH")))
        .respond_with(b3_empty())
        .mount(server)
        .await;
    for (kind, id, acronym, type_name, cnpj) in [
        (EtfKind::Equity, 990, "TSTE", "ETF", "22222222000191"),
        (
            EtfKind::FixedIncome,
            991,
            "TSRF",
            "ETF-RF",
            "44444444000191",
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(detail_path(kind, id, acronym)))
            .respond_with(b3_json(b3_detail(id, acronym, type_name, cnpj)))
            .mount(server)
            .await;
    }
}

async fn hits(server: &MockServer, wanted: &str) -> usize {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|r| r.url.path() == wanted)
        .count()
}

#[tokio::test]
async fn an_empty_b3_detail_is_asked_again_and_the_crypto_etf_gets_its_cvm_data() {
    let db = database().await;
    let cvm = MockServer::start().await;
    let sec = MockServer::start().await;
    let b3 = MockServer::start().await;
    mount_cvm(&cvm, 200).await;
    mount_b3(&b3).await;
    let user = db.store.ensure_user("etfcripto@teste.local").await.unwrap();
    asset(&db.store, user, "QBTC11", AssetClass::BrStocks, true).await;

    let service = EtfDataService::new(
        db.store.clone(),
        reqwest::Client::new(),
        Arc::new(B3Etfs::with_base(reqwest::Client::new(), &b3.uri())),
        prices(),
        None,
        true,
        EtfBases {
            cvm: cvm.uri(),
            sec: Bases {
                www: sec.uri(),
                data: sec.uri(),
            },
        },
    )
    .with_pause(Duration::ZERO);
    let first = service.round(NOW).await.unwrap();

    // QBTC: duas respostas vazias e o detalhe na terceira, na mesma volta.
    let qbtc = detail_path(EtfKind::Crypto, 5904, "QBTC");
    assert_eq!(hits(&b3, &qbtc).await, 3);
    assert_eq!(first.details, 3, "{first:?}");
    // As voltas seguintes leem os arquivos da CVM (8 pedidos por volta).
    for _ in 0..3 {
        service.round(NOW).await.unwrap();
    }
    let listing = db.store.etf_listing().await.unwrap();
    let row = |acronym: &str| {
        listing
            .iter()
            .find(|e| e.acronym == acronym)
            .cloned()
            .unwrap()
    };
    let q = row("QBTC");
    assert_eq!(q.kind, EtfKind::Crypto);
    assert_eq!(q.cnpj.as_deref(), Some(CNPJ));
    assert_eq!(q.trading_code.as_deref(), Some("QBTC11"));
    assert!(q.detail_error.is_none());

    // O CNPJ liga o ETF de cripto à CVM: as regras automáticas recebem os
    // dados (idade, patrimônio, carteira, taxa estimada).
    let data = db.store.etf_data_for("QBTC11", Venue::B3).await.unwrap();
    assert!(data.identified);
    assert_eq!(data.constituted_on, Some(date!(2010 - 01 - 04)));
    let today = NOW.date();
    assert_eq!(
        answer(AutoRule::EtfNetAssetsMin, &data, today).answer,
        Some(true)
    );
    assert_eq!(
        answer(AutoRule::EtfHoldingsMin, &data, today).answer,
        Some(true)
    );
    let fee = answer(AutoRule::EtfFeeMax, &data, today);
    assert_eq!(fee.answer, Some(true), "{fee:?}");
    assert_eq!(fee.evidence.source, EvidenceSource::CvmExpenseEstimate);

    // HASH: vazio em todas as tentativas vira estado conhecido, com motivo.
    let hash = detail_path(EtfKind::Crypto, 5899, "HASH");
    assert_eq!(hits(&b3, &hash).await, DETAIL_ATTEMPTS as usize);
    let h = row("HASH");
    assert!(h.cnpj.is_none());
    assert_eq!(h.detail_error.as_deref(), Some(EMPTY_DETAIL));
    assert_eq!(h.detail_attempted_at, Some(NOW));

    // Na volta seguinte (15 min) e até 20 h depois, a B3 não é pedida de novo.
    service
        .round(NOW + time::Duration::minutes(15))
        .await
        .unwrap();
    service
        .round(NOW + time::Duration::hours(19))
        .await
        .unwrap();
    assert_eq!(hits(&b3, &hash).await, DETAIL_ATTEMPTS as usize);
    assert_eq!(hits(&b3, &qbtc).await, 3);
    // Passada a espera, tenta de novo.
    service
        .round(NOW + RETRY_AFTER + time::Duration::minutes(1))
        .await
        .unwrap();
    assert_eq!(hits(&b3, &hash).await, 2 * DETAIL_ATTEMPTS as usize);
}

/// Uma hora, e o fim da espera depois de falha (com um minuto de folga).
const HOUR: time::Duration = time::Duration::hours(1);

#[tokio::test]
async fn a_file_claim_returns_the_state_it_reserved_and_the_wait_counts_from_the_failure() {
    let db = database().await;
    let store = &db.store;
    // Esta réplica lê o estado: a lista nunca foi lida.
    let stale = store.etf_source(B3_LIST_KEY).await.unwrap();
    assert!(due(&stale, NOW, REVALIDATE_AFTER));
    // A outra reserva, lê e solta a reserva nesse meio-tempo.
    let other = store
        .claim_etf_source(B3_LIST_KEY, NOW, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert!(due(&other, NOW, REVALIDATE_AFTER));
    store
        .record_etf_source_read(B3_LIST_KEY, None, NOW)
        .await
        .unwrap();
    // Esta consegue a reserva (está livre), mas o estado que volta com ela diz
    // que a lista já foi lida: não lê, e solta.
    let fresh = store
        .claim_etf_source(B3_LIST_KEY, NOW, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fresh.checked_at, Some(NOW));
    assert!(!due(&fresh, NOW, REVALIDATE_AFTER));
    store.release_etf_source(B3_LIST_KEY).await.unwrap();
    assert!(store
        .claim_etf_source(B3_LIST_KEY, NOW, CLAIM_FOR)
        .await
        .unwrap()
        .is_some());

    // A reserva não conta como tentativa: a espera depois da falha conta da
    // falha, e o estado devolvido pela reserva diz isso.
    let key = "cvm:ledger:202601";
    store.claim_etf_source(key, NOW, CLAIM_FOR).await.unwrap();
    store
        .record_etf_source_failure(key, NOW, "503")
        .await
        .unwrap();
    let soon = NOW + HOUR;
    let waiting = store
        .claim_etf_source(key, soon, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(waiting.attempted_at, Some(NOW));
    assert!(!due(&waiting, soon, REVALIDATE_AFTER));
    store.release_etf_source(key).await.unwrap();
    let later = NOW + RETRY_AFTER + time::Duration::minutes(1);
    let retry = store
        .claim_etf_source(key, later, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(retry.attempted_at, Some(NOW));
    assert!(due(&retry, later, REVALIDATE_AFTER));
}

#[tokio::test]
async fn an_nport_claim_returns_the_state_it_reserved_and_the_wait_counts_from_the_failure() {
    let db = database().await;
    let store = &db.store;
    // A outra réplica reserva o N-PORT, lê e solta entre a lista desta e a
    // reserva desta.
    store
        .claim_sec_nport("S000000001", NOW, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    store.save_sec_nport("S000000001", None, NOW).await.unwrap();
    let fresh = store
        .claim_sec_nport("S000000001", NOW, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert!(!nport_due(fresh.checked_at, fresh.attempted_at, NOW));
    store.release_sec_nport("S000000001").await.unwrap();

    // Nunca lido, falhou: espera; passada a espera, lê de novo.
    let first = store
        .claim_sec_nport("S000000002", NOW, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert!(nport_due(first.checked_at, first.attempted_at, NOW));
    store
        .record_sec_nport_failure("S000000002", NOW, "feed do N-PORT: 404")
        .await
        .unwrap();
    let soon = NOW + HOUR;
    let waiting = store
        .claim_sec_nport("S000000002", soon, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert!(!nport_due(waiting.checked_at, waiting.attempted_at, soon));
    store.release_sec_nport("S000000002").await.unwrap();
    let later = NOW + RETRY_AFTER + time::Duration::minutes(1);
    let retry = store
        .claim_sec_nport("S000000002", later, CLAIM_FOR)
        .await
        .unwrap()
        .unwrap();
    assert!(nport_due(retry.checked_at, retry.attempted_at, later));
}

// -- SEC ------------------------------------------------------------------------

fn mf_tickers() -> String {
    r#"{"fields":["cik","seriesId","classId","symbol"],"data":[[1234567,"S000000001","C000000011","TSTX"]]}"#.to_owned()
}

fn ncen() -> Vec<u8> {
    let submission = "ACCESSION_NUMBER\tSUBMISSION_TYPE\tCIK\tFILING_DATE\tREPORT_ENDING_PERIOD\n\
        0001234567-26-000100\tN-CEN\t0001234567\t29-SEP-2026\t30-JUN-2026\n";
    let funds = "FUND_ID\tACCESSION_NUMBER\tFUND_NAME\tSERIES_ID\tIS_ETF\tIS_INDEX\tIS_MULTI_INVERSE_INDEX\tDID_LEND_SECURITIES\tRETURN_B4_FEES_AND_EXPENSES\tRETURN_AFTR_FEES_AND_EXPENSES\tSTDV_B4_FEES_AND_EXPENSES\tSTDV_AFTR_FEES_AND_EXPENSES\tMONTHLY_AVG_NET_ASSETS\n\
        1\t0001234567-26-000100\tFundo Teste\tS000000001\tY\tY\tN\tN\t.01\t-.02\t.03\t.03\t900000000\n";
    zip(&[
        ("SUBMISSION.tsv", submission.to_owned()),
        ("FUND_REPORTED_INFO.tsv", funds.to_owned()),
    ])
}

fn rr() -> Vec<u8> {
    let sub =
        "adsh\tcik\tname\tform\tfiled\n0001234567-26-000200\t1234567\tTrust\t485BPOS\t20260801\n";
    let num = "adsh\ttag\tversion\tddate\tqtrs\tuom\tseries\tclass\tmeasure\tdocument\totherdims\tiprx\tvalue\n\
        0001234567-26-000200\tNetExpensesOverAssets\toef/2025\t20260731\t0\tpure\tS000000001\tC000000011\t\tD\t\t0\t0.0003\n\
        0001234567-26-000200\tPortfolioTurnoverRate\toef/2025\t20260331\t4\tpure\tS000000001\t\t\tD\t\t0\t0.03\n";
    zip(&[("sub.tsv", sub.to_owned()), ("num.tsv", num.to_owned())])
}

fn nport() -> String {
    let mut holdings = String::new();
    for i in 0..100 {
        holdings.push_str(&format!(
            "<invstOrSec><name>Empresa {i}</name><cusip>0000000{i:02}</cusip><pctVal>1.0</pctVal><payoffProfile>Long</payoffProfile></invstOrSec>"
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><edgarSubmission xmlns="http://www.sec.gov/edgar/nport"><formData>
        <genInfo><seriesId>S000000001</seriesId><repPdDate>2026-09-30</repPdDate></genInfo>
        <fundInfo><netAssets>950000000.00</netAssets></fundInfo><invstOrSecs>{holdings}</invstOrSecs></formData></edgarSubmission>"#
    )
}

const FEED: &str = r#"<?xml version="1.0" encoding="ISO-8859-1" ?><feed xmlns="http://www.w3.org/2005/Atom"><entry><content type="text/xml"><accession-number>0001234567-26-000300</accession-number><filing-date>2026-11-25</filing-date></content></entry></feed>"#;

async fn mount_sec(server: &MockServer) {
    let ok = |body: Vec<u8>| ResponseTemplate::new(200).set_body_bytes(body);
    for (p, body) in [
        ("/files/company_tickers_mf.json", mf_tickers().into_bytes()),
        (
            "/files/dera/data/form-n-cen-data-sets/2026q3_ncen.zip",
            ncen(),
        ),
        (
            "/files/dera/data/mutual-fund-prospectus-risk/return-summary-data-sets/2026q3_rr1.zip",
            rr(),
        ),
        ("/cgi-bin/browse-edgar", FEED.as_bytes().to_vec()),
        (
            "/Archives/edgar/data/1234567/000123456726000300/primary_doc.xml",
            nport().into_bytes(),
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(p))
            .and(header("user-agent", UA))
            .respond_with(ok(body))
            .mount(server)
            .await;
    }
    // Sem o User-Agent certo a SEC falsa recusa (como a de verdade); o resto é 404.
    Mock::given(method("GET"))
        .and(wiremock::matchers::header_exists("user-agent"))
        .respond_with(ResponseTemplate::new(404))
        .with_priority(10)
        .mount(server)
        .await;
}

#[tokio::test]
async fn without_the_user_agent_nothing_goes_to_the_sec_and_the_rules_say_why() {
    let db = database().await;
    let cvm = MockServer::start().await;
    let sec = MockServer::start().await;
    mount_sec(&sec).await;
    let user = db.store.ensure_user("etfsec@teste.local").await.unwrap();
    asset(&db.store, user, "TSTX", AssetClass::IntlStocks, false).await;

    service(&db.store, &cvm, &sec, false, None)
        .round(NOW)
        .await
        .unwrap();
    assert!(sec.received_requests().await.unwrap_or_default().is_empty());
    assert_eq!(
        db.store
            .etf_source(SEC_KEY)
            .await
            .unwrap()
            .disabled_reason
            .as_deref(),
        Some("sem SEC_USER_AGENT")
    );
    let data = db.store.etf_data_for("TSTX", Venue::Us).await.unwrap();
    for rule in RULES {
        assert_eq!(
            answer(rule, &data, NOW.date()).evidence.reason,
            Some(Reason::SecDisabled)
        );
    }
}

#[tokio::test]
async fn with_the_user_agent_the_sec_files_answer_the_us_rules() {
    let db = database().await;
    let cvm = MockServer::start().await;
    let sec = MockServer::start().await;
    mount_sec(&sec).await;
    let user = db.store.ensure_user("etfsec2@teste.local").await.unwrap();
    asset(&db.store, user, "TSTX", AssetClass::IntlStocks, false).await;

    let report = service(&db.store, &cvm, &sec, false, Some(UA))
        .round(NOW)
        .await
        .unwrap();
    assert_eq!(report.nport, 1, "{report:?}");
    let requests = sec.received_requests().await.unwrap_or_default();
    assert!(requests
        .iter()
        .all(|r| r.headers.get("user-agent").and_then(|v| v.to_str().ok()) == Some(UA)));
    assert!(db
        .store
        .etf_source(SEC_KEY)
        .await
        .unwrap()
        .disabled_reason
        .is_none());

    let data = db.store.etf_data_for("TSTX", Venue::Us).await.unwrap();
    let today = NOW.date();
    let fee = answer(AutoRule::EtfFeeMax, &data, today);
    assert_eq!(fee.answer, Some(true), "{fee:?}");
    assert_eq!(fee.evidence.source, EvidenceSource::SecRiskReturn);
    let tracking = answer(AutoRule::EtfTracking12m, &data, today);
    assert_eq!(tracking.answer, Some(true), "{tracking:?}");
    assert_eq!(tracking.evidence.source, EvidenceSource::SecNcen);
    assert_eq!(
        answer(AutoRule::EtfNetAssetsMin, &data, today).answer,
        Some(true)
    );
    assert_eq!(
        answer(AutoRule::EtfHoldingsMin, &data, today).answer,
        Some(true)
    );
    assert_eq!(
        answer(AutoRule::EtfTopWeightMax, &data, today).answer,
        Some(true)
    );
    assert_eq!(
        answer(AutoRule::EtfTop10Max, &data, today).answer,
        Some(true)
    );
    assert_eq!(
        answer(AutoRule::EtfTurnoverMax, &data, today).answer,
        Some(true)
    );
    assert_eq!(
        answer(AutoRule::EtfGovernmentOnly, &data, today)
            .evidence
            .reason,
        Some(Reason::NoOpenData)
    );
}
