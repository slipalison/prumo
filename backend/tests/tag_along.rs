//! As leituras do tag along de PN e unit contra um Postgres de verdade: o
//! Formulário de Referência e o informe de governança por uma CVM falsa, e a
//! carteira do dia do ITAG por uma B3 falsa (wiremock). Companhias, CNPJs,
//! códigos e percentuais são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use async_trait::async_trait;
use common::*;
use prumo::domain::asset_class::AssetClass;
use prumo::domain::portfolio::PortfolioId;
use prumo::domain::seal::facts::ShareType;
use prumo::domain::seal::tag_along::{DeclaredLine, FilesRead, GovernanceReport, PracticeAnswer};
use prumo::fundamentals::b3::{IssuerDirectory, IssuerInfo};
use prumo::fundamentals::FundamentalsService;
use prumo::itag::{
    B3Portfolio, IndexPortfolio, ItagService, PortfolioSource, Round, CLAIM_FOR, INDEX,
};
use prumo::store::{NewAsset, Store};
use rust_decimal_macros::dec;
use serde_json::json;
use time::macros::{date, datetime};
use time::{Date, Duration, OffsetDateTime};
use wiremock::matchers::{header_exists, method, path, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

const NOW: OffsetDateTime = datetime!(2026-12-22 15:00 UTC);
const FORTE: &str = "11111111000111";
const BETA: &str = "22222222000122";

const FORM: &str = "/dados/CIA_ABERTA/DOC/FRE/DADOS/fre_cia_aberta_2022.zip";
const REPORT_2025: &str = "/dados/CIA_ABERTA/DOC/CGVN/DADOS/cgvn_cia_aberta_2025.zip";
const REPORT_2026: &str = "/dados/CIA_ABERTA/DOC/CGVN/DADOS/cgvn_cia_aberta_2026.zip";

// ------------------------------------------------------------ a CVM --

fn latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .collect()
}

fn zip(files: &[(&str, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut writer = zip::ZipWriter::new_stream(&mut out);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, content) in files {
            writer.start_file(*name, options).unwrap();
            writer.write_all(&latin1(content)).unwrap();
        }
        writer.finish().unwrap();
    }
    out
}

/// O formulário de 2022: a `FORT` com duas versões e duas classes de PN.
fn form() -> Vec<u8> {
    let forte = "11.111.111/0001-11";
    zip(&[
        (
            "fre_cia_aberta_2022.csv",
            [
                "CNPJ_CIA;DT_REFER;VERSAO;DENOM_CIA;CD_CVM;CATEG_DOC;ID_DOC;DT_RECEB;LINK_DOC"
                    .to_owned(),
                format!("{forte};2022-01-01;1;FORTE;099901;FRE;101;2022-05-31;http://x.test"),
                format!("{forte};2022-01-01;2;FORTE;099901;FRE;102;2022-11-10;http://x.test"),
            ]
            .join("\r\n"),
        ),
        (
            "fre_cia_aberta_direito_acao_2022.csv",
            [
                "CNPJ_Companhia;Data_Referencia;Versao;ID_Documento;Nome_Companhia;Especie_Acao;Classe_Acao_Preferencial;Percentual_Tag_Along"
                    .to_owned(),
                format!("{forte};2022-01-01;1;101;FORTE;Preferencial;;0.000000"),
                format!("{forte};2022-01-01;2;102;FORTE;Ordinária;;80.000000"),
                format!("{forte};2022-01-01;2;102;FORTE;Preferencial;Preferencial Classe A;100.000000"),
                format!("{forte};2022-01-01;2;102;FORTE;Preferencial;Preferencial Classe B;300.000000"),
            ]
            .join("\r\n"),
        ),
    ])
}

/// O informe de governança de `year`: `(cnpj, versão, resposta)`.
fn report(year: i32, rows: &[(&str, u32, &str)]) -> Vec<u8> {
    let mut documents = vec![
        "CNPJ_Companhia;Data_Referencia;Versao;Nome_Empresarial;ID_Documento;Codigo_CVM;Categoria;Data_Entrega"
            .to_owned(),
    ];
    let mut practices = vec![
        "CNPJ_Companhia;Data_Referencia;Versao;Nome_Empresarial;ID_Documento;ID_Item;Pratica_Adotada"
            .to_owned(),
    ];
    for (n, (cnpj, version, answer)) in rows.iter().enumerate() {
        documents.push(format!(
            "{cnpj};{year}-12-31;{version};CIA;{n};099901;Código;{year}-07-29"
        ));
        practices.push(format!(
            "{cnpj};{year}-12-31;{version};CIA;{n};1.5.1;{answer}"
        ));
    }
    zip(&[
        (
            &format!("cgvn_cia_aberta_{year}.csv"),
            documents.join("\r\n"),
        ),
        (
            &format!("cgvn_cia_aberta_praticas_{year}.csv"),
            practices.join("\r\n"),
        ),
    ])
}

async fn serve(cvm: &MockServer, route: &str, body: Vec<u8>, etag: &str) {
    Mock::given(method("GET"))
        .and(path(route))
        .and(header_exists("if-none-match"))
        .respond_with(ResponseTemplate::new(304))
        .with_priority(1)
        .mount(cvm)
        .await;
    Mock::given(method("GET"))
        .and(path(route))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("etag", etag)
                .set_body_bytes(body),
        )
        .with_priority(2)
        .mount(cvm)
        .await;
}

/// O arquivo fora do ar (o que ninguém serve responde 404, "ainda não existe").
async fn down(cvm: &MockServer, route: &str) {
    Mock::given(method("GET"))
        .and(path(route))
        .respond_with(ResponseTemplate::new(503))
        .with_priority(1)
        .mount(cvm)
        .await;
}

async fn requests(cvm: &MockServer, route: &str) -> usize {
    let all = cvm.received_requests().await.unwrap();
    all.iter().filter(|r| r.url.path() == route).count()
}

struct Codes;

#[async_trait]
impl IssuerDirectory for Codes {
    async fn issuer(&self, _issuer: &str) -> Result<IssuerInfo, String> {
        Ok(IssuerInfo {
            cvm_code: Some(99901),
            total_shares: Some(dec!(1000)),
        })
    }
}

fn cvm_task(store: &Store, cvm: &MockServer) -> FundamentalsService {
    FundamentalsService::new(store.clone(), reqwest::Client::new(), Arc::new(Codes))
        .with_base(&cvm.uri())
        .with_timing(StdDuration::ZERO, StdDuration::ZERO)
}

/// Alguém com `FORT5` na carteira: é o que faz a rodada ler os arquivos de
/// companhia.
async fn holder(store: &Store) {
    let user = store.ensure_user("tag-along@teste.local").await.unwrap();
    let asset = NewAsset {
        asset_class: AssetClass::BrStocks,
        symbol: Some("FORT5".into()),
        display_name: "FORT5".into(),
        quantity: dec!(10),
        manual_price: None,
        score_override: None,
        listed_on_b3: true,
        treasury: false,
        ceiling: prumo::domain::ceiling::CeilingChoice::None,
    };
    store
        .insert_asset(user, PortfolioId::first_of(user), &asset)
        .await
        .unwrap();
}

async fn read(store: &Store) -> (bool, bool) {
    let FilesRead { declared, reports } = store.tag_along_files_read(2025).await.unwrap();
    (declared, reports)
}

async fn answers(store: &Store) -> Vec<(String, Option<PracticeAnswer>, Option<Date>)> {
    let cnpjs = [FORTE.to_owned(), BETA.to_owned()];
    let found = store.governance_reports(&cnpjs, 2025).await.unwrap();
    let mut out: Vec<_> = found
        .into_iter()
        .map(|(cnpj, r)| (cnpj, r.answer, r.delivered_on))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[tokio::test]
async fn a_round_reads_the_form_once_and_the_reports_of_two_years() {
    use PracticeAnswer::{No, Partially, Yes};
    let db = database().await;
    let store = &db.store;
    holder(store).await;
    let cvm = MockServer::start().await;
    serve(&cvm, FORM, form(), "\"form-1\"").await;
    serve(
        &cvm,
        REPORT_2025,
        report(2025, &[(FORTE, 1, "Sim"), (BETA, 1, "Parcialmente")]),
        "\"r-2025\"",
    )
    .await;
    // O do ano corrente só tem uma das duas, e em duas versões.
    serve(
        &cvm,
        REPORT_2026,
        report(2026, &[(FORTE, 1, "Sim"), (FORTE, 2, "Não")]),
        "\"r-2026\"",
    )
    .await;
    assert_eq!(read(store).await, (false, false));
    let first = cvm_task(store, &cvm).round(NOW).await;
    assert_eq!((first.updated, first.failed), (3, 0), "{first:?}");
    assert_eq!(read(store).await, (true, true));

    let declared = store
        .declared_tag_along(&[FORTE.to_owned(), BETA.to_owned()])
        .await
        .unwrap();
    let line = |share, class: Option<&str>, percent| DeclaredLine {
        share,
        class: class.map(str::to_owned),
        percent: Some(percent),
        delivered_on: Some(date!(2022 - 11 - 10)),
    };
    assert_eq!(declared.len(), 1);
    assert_eq!(
        declared[FORTE],
        vec![
            line(ShareType::Common, None, dec!(80)),
            line(ShareType::Preferred, Some("A"), dec!(100)),
            line(ShareType::Preferred, Some("B"), dec!(300)),
        ]
    );
    // De cada uma, o informe mais novo entre os dois anos.
    let expected = vec![
        (FORTE.to_owned(), Some(No), Some(date!(2026 - 07 - 29))),
        (
            BETA.to_owned(),
            Some(Partially),
            Some(date!(2025 - 07 - 29)),
        ),
    ];
    assert_eq!(answers(store).await, expected);

    // No dia seguinte os informes se conferem (304); o formulário não é pedido.
    let next = cvm_task(store, &cvm).round(NOW + Duration::hours(24)).await;
    assert_eq!((next.updated, next.failed), (0, 0), "{next:?}");
    assert_eq!(requests(&cvm, FORM).await, 1);
    assert_eq!(requests(&cvm, REPORT_2026).await, 2);

    // Um informe novo do ano corrente troca a resposta; o do ano anterior não
    // apaga a de ninguém.
    cvm.reset().await;
    serve_changed(
        &cvm,
        REPORT_2026,
        report(2026, &[(FORTE, 3, "Sim"), (BETA, 1, "")]),
    )
    .await;
    cvm_task(store, &cvm).round(NOW + Duration::hours(48)).await;
    assert_eq!(
        answers(store).await,
        vec![
            (FORTE.to_owned(), Some(Yes), Some(date!(2026 - 07 - 29))),
            (BETA.to_owned(), None, Some(date!(2026 - 07 - 29))),
        ]
    );
    assert_eq!(read(store).await, (true, true));
}

/// O arquivo mudou na CVM: 200 mesmo com o ETag de antes.
async fn serve_changed(cvm: &MockServer, route: &str, body: Vec<u8>) {
    Mock::given(method("GET"))
        .and(path(route))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("etag", "\"changed\"")
                .set_body_bytes(body),
        )
        .mount(cvm)
        .await;
}

#[tokio::test]
async fn a_file_never_read_is_not_an_empty_file_and_a_failure_keeps_what_was_read() {
    let db = database().await;
    let store = &db.store;
    holder(store).await;
    let cvm = MockServer::start().await;
    for route in [FORM, REPORT_2025, REPORT_2026] {
        down(&cvm, route).await;
    }
    // Nada lido.
    let round = cvm_task(store, &cvm).round(NOW).await;
    assert_eq!(round.failed, 3, "{round:?}");
    assert_eq!(read(store).await, (false, false));

    // Só o informe do ano anterior: o do corrente continua fora do ar, e não faz
    // falta.
    cvm.reset().await;
    down(&cvm, FORM).await;
    down(&cvm, REPORT_2026).await;
    serve(
        &cvm,
        REPORT_2025,
        report(2025, &[(FORTE, 1, "Sim")]),
        "\"r\"",
    )
    .await;
    let later = NOW + Duration::hours(7);
    cvm_task(store, &cvm).round(later).await;
    assert_eq!(read(store).await, (false, true));
    let before = answers(store).await;
    assert_eq!(before.len(), 1);

    // O formulário volta.
    cvm.reset().await;
    serve(&cvm, FORM, form(), "\"form\"").await;
    let later = later + Duration::hours(7);
    cvm_task(store, &cvm).round(later).await;
    assert_eq!(read(store).await, (true, true));

    // Tudo cai depois de lido, e depois some (404): fica o que se leu.
    for status in [503, 404] {
        cvm.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(status))
            .mount(&cvm)
            .await;
        let later = later + Duration::days(i64::from(status));
        cvm_task(store, &cvm).round(later).await;
        assert_eq!(read(store).await, (true, true), "{status}");
        assert_eq!(answers(store).await, before, "{status}");
        let lines = store.declared_tag_along(&[FORTE.to_owned()]).await.unwrap();
        assert_eq!(lines[FORTE].len(), 3, "{status}");
    }
}

/// Só o formulário lido: os informes são outro arquivo, com a falta deles.
#[tokio::test]
async fn the_form_alone_does_not_count_for_the_reports() {
    let db = database().await;
    holder(&db.store).await;
    let cvm = MockServer::start().await;
    serve(&cvm, FORM, form(), "\"form\"").await;
    // O do ano corrente sem ninguém, como em janeiro; o do anterior não veio.
    serve(&cvm, REPORT_2026, report(2026, &[]), "\"r\"").await;
    let round = cvm_task(&db.store, &cvm).round(NOW).await;
    assert_eq!((round.updated, round.failed), (2, 0), "{round:?}");
    assert_eq!(read(&db.store).await, (true, false));
    assert_eq!(answers(&db.store).await, vec![]);
}

// ------------------------------------------------------------- a B3 --

fn portfolio_body(codes: &[&str], total: usize) -> serde_json::Value {
    let results: Vec<_> = codes
        .iter()
        .map(|cod| json!({ "cod": cod, "asset": "FICTICIA", "type": "PN      N1" }))
        .collect();
    json!({
        "page": { "pageNumber": 1, "pageSize": 400, "totalRecords": total, "totalPages": 1 },
        "header": { "date": "22/12/26" },
        "results": results
    })
}

#[tokio::test]
async fn the_b3_client_reads_the_whole_portfolio_or_nothing() {
    let b3 = MockServer::start().await;
    let client = B3Portfolio::with_base(reqwest::Client::new(), &b3.uri());
    let answer = |response: ResponseTemplate| async {
        b3.reset().await;
        Mock::given(method("GET"))
            .and(path_regex(
                "^/indexProxy/indexCall/GetPortfolioDay/[A-Za-z0-9=]+$",
            ))
            .respond_with(response)
            .mount(&b3)
            .await;
        client.portfolio().await
    };
    let ok = ResponseTemplate::new(200);
    assert_eq!(
        answer(
            ok.clone()
                .set_body_json(portfolio_body(&["FORT5", "HOLD4"], 2))
        )
        .await,
        Ok(IndexPortfolio {
            date: date!(2026 - 12 - 22),
            symbols: BTreeSet::from(["FORT5".to_owned(), "HOLD4".to_owned()]),
        })
    );
    assert_eq!(
        answer(ok.clone().set_body_json(portfolio_body(&["FORT5"], 196))).await,
        Err("carteira truncada: 1 de 196 papeis".to_owned())
    );
    assert_eq!(
        answer(ok.clone().set_body_json(portfolio_body(&[], 0))).await,
        Err("carteira vazia".to_owned())
    );
    assert_eq!(
        answer(ResponseTemplate::new(520)).await,
        Err("status 520".to_owned())
    );
    assert_eq!(
        answer(ok.set_body_bytes(vec![b' '; 1024 * 1024 + 1])).await,
        Err("resposta grande demais".to_owned())
    );
}

/// Uma B3 de mentira: responde o que está guardado e conta as leituras.
struct FakeB3 {
    answer: Mutex<Result<IndexPortfolio, String>>,
    calls: Mutex<usize>,
}

impl FakeB3 {
    fn with(answer: Result<IndexPortfolio, String>) -> Arc<Self> {
        Arc::new(Self {
            answer: Mutex::new(answer),
            calls: Mutex::new(0),
        })
    }

    fn now_answers(&self, answer: Result<IndexPortfolio, String>) {
        *self.answer.lock().unwrap() = answer;
    }
}

#[async_trait]
impl PortfolioSource for FakeB3 {
    async fn portfolio(&self) -> Result<IndexPortfolio, String> {
        *self.calls.lock().unwrap() += 1;
        self.answer.lock().unwrap().clone()
    }
}

fn list(date: Date, codes: &[&str]) -> IndexPortfolio {
    IndexPortfolio {
        date,
        symbols: codes.iter().map(|c| (*c).to_owned()).collect(),
    }
}

#[tokio::test]
async fn the_list_is_read_once_a_day_and_a_failure_keeps_the_last_good_one() {
    let db = database().await;
    let today = date!(2026 - 12 - 22);
    let b3 = FakeB3::with(Err("carteira vazia".into()));
    let task = ItagService::new(db.store.clone(), b3.clone());
    let refresh = |at: OffsetDateTime| {
        let task = &task;
        async move { task.refresh(at).await.unwrap() }
    };
    // A primeira falha: nunca lida, e a nova tentativa espera uma hora.
    assert_eq!(refresh(NOW).await, Round::Failed("carteira vazia".into()));
    let state = db.store.index_portfolio(INDEX).await.unwrap();
    assert_eq!((state.listed_on, state.symbols.len()), (None, 0));
    b3.now_answers(Ok(list(today, &["FORT5", "HOLD4"])));
    assert_eq!(refresh(NOW + Duration::minutes(59)).await, Round::Skipped);
    let read_at = NOW + Duration::hours(1);
    assert_eq!(refresh(read_at).await, Round::Read(2));
    let good = db.store.index_portfolio(INDEX).await.unwrap();
    assert_eq!(good.listed_on, Some(today));
    assert_eq!(good.last_error, None);
    assert_eq!(refresh(read_at + Duration::hours(19)).await, Round::Skipped);
    assert_eq!(*b3.calls.lock().unwrap(), 2);

    // No dia seguinte a B3 responde pela metade; depois, com uma data que não
    // pode ser: a lista boa fica, com a data dela.
    let mut at = read_at + Duration::hours(20);
    for wrong in [
        Err("carteira truncada: 1 de 196 papeis".to_owned()),
        Ok(list(date!(2062 - 12 - 22), &["FORT5"])),
    ] {
        b3.now_answers(wrong);
        assert!(matches!(refresh(at).await, Round::Failed(_)));
        let kept = db.store.index_portfolio(INDEX).await.unwrap();
        assert_eq!(
            (&kept.listed_on, &kept.symbols, kept.fetched_at),
            (&good.listed_on, &good.symbols, good.fetched_at)
        );
        assert!(kept.last_error.is_some());
        at += Duration::hours(1);
    }
    // A lista nova troca a antiga inteira.
    b3.now_answers(Ok(list(date!(2026 - 12 - 23), &["HOLD4"])));
    assert_eq!(refresh(at).await, Round::Read(1));
    let new = db.store.index_portfolio(INDEX).await.unwrap();
    assert_eq!(new.symbols, BTreeSet::from(["HOLD4".to_owned()]));
}

#[tokio::test]
async fn one_replica_reads_the_list_at_a_time() {
    let db = database().await;
    let b3 = FakeB3::with(Ok(list(date!(2026 - 12 - 22), &["FORT5"])));
    let task = ItagService::new(db.store.clone(), b3.clone());
    let claimed = db
        .store
        .claim_index_portfolio(INDEX, NOW, CLAIM_FOR)
        .await
        .unwrap();
    assert!(claimed.is_some());
    assert_eq!(task.refresh(NOW).await.unwrap(), Round::Skipped);
    assert_eq!(*b3.calls.lock().unwrap(), 0);
    // A reserva de quem caiu vence.
    let later = NOW + CLAIM_FOR;
    assert_eq!(task.refresh(later).await.unwrap(), Round::Read(1));
    // Lida, a reserva está solta para a próxima.
    db.store.release_index_portfolio(INDEX).await.unwrap();
    assert_eq!(
        task.refresh(later + Duration::days(1)).await.unwrap(),
        Round::Read(1)
    );
}

/// O informe sem companhia nenhuma não quebra a leitura do banco.
#[tokio::test]
async fn an_unknown_company_has_no_reading() {
    let db = database().await;
    let nobody = ["99999999000199".to_owned()];
    assert!(db
        .store
        .declared_tag_along(&nobody)
        .await
        .unwrap()
        .is_empty());
    let none: std::collections::HashMap<String, GovernanceReport> =
        db.store.governance_reports(&nobody, 2025).await.unwrap();
    assert!(none.is_empty());
}
