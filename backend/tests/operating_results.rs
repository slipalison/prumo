//! O resultado da operação de todas as companhias, para a nota de estabilidade do
//! Selo, contra uma CVM falsa (wiremock, a DFP no formato real) e um Postgres de
//! verdade: a rodada que lê a bolsa inteira, o arquivo regerado sem mudança, a
//! troca das linhas de um arquivo, a fonte fora do ar e o cadastro relido.
//! Companhias, códigos e números são inventados.
//!
//! No fim, a medida com os arquivos de verdade, fora do `cargo test` de sempre.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::sync::Arc;
use std::time::Duration as StdDuration;

use async_trait::async_trait;
use common::*;
use prumo::domain::asset_class::AssetClass;
use prumo::domain::portfolio::PortfolioId;
use prumo::domain::stability::{OperatingYear, RegisteredCompany};
use prumo::fundamentals::b3::{IssuerDirectory, IssuerInfo};
use prumo::fundamentals::download::Validators;
use prumo::fundamentals::operating::parse_operating_results;
use prumo::fundamentals::{FundamentalsService, OPERATING_READER_VERSION, REGISTRY_READER_VERSION};
use prumo::store::{NewAsset, Store};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::datetime;
use time::{Duration, OffsetDateTime};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const NOW: OffsetDateTime = datetime!(2026-12-23 15:00 UTC);
/// A companhia da carteira; as outras do arquivo ninguém tem.
const HELD: i32 = 99901;
const BETA: i32 = 99902;
const NOVA: i32 = 99903;
const GONE: i32 = 99904;

const REGISTRY: &str = "/dados/CIA_ABERTA/CAD/DADOS/cad_cia_aberta.csv";

fn dfp_path(year: i32) -> String {
    format!("/dados/CIA_ABERTA/DOC/DFP/DADOS/dfp_cia_aberta_{year}.zip")
}

// ------------------------------------------------------------ arquivos --

fn latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .collect()
}

fn zip(files: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut writer = zip::ZipWriter::new_stream(&mut out);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, content) in files {
            writer.start_file(name.as_str(), options).unwrap();
            writer.write_all(&latin1(content)).unwrap();
        }
        writer.finish().unwrap();
    }
    out
}

const FLOW: &str = "CNPJ_CIA;DT_REFER;VERSAO;DENOM_CIA;CD_CVM;GRUPO_DFP;MOEDA;ESCALA_MOEDA;ORDEM_EXERC;DT_INI_EXERC;DT_FIM_EXERC;CD_CONTA;DS_CONTA;VL_CONTA;ST_CONTA_FIXA";
const BALANCE: &str = "CNPJ_CIA;DT_REFER;VERSAO;DENOM_CIA;CD_CVM;GRUPO_DFP;MOEDA;ESCALA_MOEDA;ORDEM_EXERC;DT_FIM_EXERC;CD_CONTA;DS_CONTA;VL_CONTA;ST_CONTA_FIXA";

/// A DFP de `year` com `(companhia, resultado da operação em milhares)`.
fn dfp(year: i32, companies: &[(i32, i64)]) -> Vec<u8> {
    let mut income = vec![FLOW.to_owned()];
    for (cvm, operating) in companies {
        for (code, label, value) in [
            ("3.01", "Receita de Venda de Bens e/ou Serviços", 1000),
            (
                "3.05",
                "Resultado Antes do Resultado Financeiro e dos Tributos",
                *operating,
            ),
            ("3.11", "Lucro/Prejuízo do Período", 10),
        ] {
            income.push(format!("00.000.000/0001-00;{year}-12-31;1;CIA FICTICIA;{cvm:06};DF;REAL;MIL;ÚLTIMO;{year}-01-01;{year}-12-31;{code};{label};{value}.0000000000;S"));
        }
    }
    let name = |statement: &str| format!("dfp_cia_aberta_{statement}_{year}.csv");
    zip(&[
        (name("BPA_con"), BALANCE.to_owned()),
        (name("BPP_con"), BALANCE.to_owned()),
        (name("DRE_con"), FLOW.to_owned()),
        (name("DRE_ind"), income.join("\r\n")),
    ])
}

fn registry() -> Vec<u8> {
    let row = |cvm: i32, status: &str, sector: &str, market: &str, category: &str| {
        format!("11.111.111/0001-11;CIA {cvm} S.A.;CIA;{status};2010-01-01;{cvm};{sector};{market};{category};FASE OPERACIONAL")
    };
    let text = [
        "CNPJ_CIA;DENOM_SOCIAL;DENOM_COMERC;SIT;DT_INI_SIT;CD_CVM;SETOR_ATIV;TP_MERC;CATEG_REG;SIT_EMISSOR"
            .to_owned(),
        row(HELD, "ATIVO", "Máquinas", "BALCÃO ORGANIZADO", "Categoria A"),
        row(HELD, "ATIVO", "Máquinas", "BOLSA", "Categoria A"),
        row(GONE, "CANCELADA", "Têxtil e Vestuário", "BOLSA", "Categoria A"),
        row(NOVA, "CANCELADA", "", "", ""),
    ]
    .join("\r\n");
    latin1(&text)
}

// ------------------------------------------------------------ a CVM --

/// O arquivo no ar com este ETag: 304 para quem já o tem.
async fn serve(cvm: &MockServer, route: &str, body: Vec<u8>, etag: &str) {
    Mock::given(method("GET"))
        .and(path(route.to_owned()))
        .and(header("if-none-match", etag))
        .respond_with(ResponseTemplate::new(304))
        .with_priority(1)
        .mount(cvm)
        .await;
    Mock::given(method("GET"))
        .and(path(route.to_owned()))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("etag", etag)
                .set_body_bytes(body),
        )
        .with_priority(2)
        .mount(cvm)
        .await;
}

/// Tudo responde isto (o que ninguém serve responde 404, "ainda não existe").
async fn everything(cvm: &MockServer, response: ResponseTemplate) {
    cvm.reset().await;
    Mock::given(method("GET"))
        .respond_with(response)
        .mount(cvm)
        .await;
}

struct Codes;

#[async_trait]
impl IssuerDirectory for Codes {
    async fn issuer(&self, _issuer: &str) -> Result<IssuerInfo, String> {
        Ok(IssuerInfo {
            cvm_code: Some(HELD),
            total_shares: Some(dec!(1000)),
        })
    }
}

fn task(store: &Store, cvm: &MockServer) -> FundamentalsService {
    FundamentalsService::new(store.clone(), reqwest::Client::new(), Arc::new(Codes))
        .with_base(&cvm.uri())
        .with_timing(StdDuration::ZERO, StdDuration::ZERO)
}

/// Alguém com `FORT3` na carteira: é o que faz a rodada ler os arquivos de
/// companhia.
async fn holder(store: &Store) {
    let user = store.ensure_user("operacao@teste.local").await.unwrap();
    let asset = NewAsset {
        asset_class: AssetClass::BrStocks,
        symbol: Some("FORT3".into()),
        display_name: "FORT3".into(),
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

fn result(cvm_code: i32, year: i32, result: Decimal) -> OperatingYear {
    OperatingYear {
        cvm_code,
        year,
        result,
    }
}

async fn source_error(store: &Store, key: &str) -> Option<String> {
    store.cvm_source_states().await.unwrap()[key]
        .last_error
        .clone()
}

// -------------------------------------------------------------- testes --

#[tokio::test]
async fn a_round_reads_every_company_and_replaces_the_lines_of_a_file() {
    let db = database().await;
    let store = &db.store;
    holder(store).await;
    let cvm = MockServer::start().await;
    serve(&cvm, REGISTRY, registry(), "\"cad-1\"").await;
    serve(&cvm, &dfp_path(2010), dfp(2010, &[(GONE, -5)]), "\"2010\"").await;
    let first_2025 = [(HELD, 40), (BETA, -7), (GONE, 3), (NOVA, 0)];
    serve(&cvm, &dfp_path(2025), dfp(2025, &first_2025), "\"2025-a\"").await;
    assert!(store.operating_file_years().await.unwrap().is_empty());
    let empty = store.seal_fingerprint().await.unwrap();

    let round = task(store, &cvm).round(NOW).await;
    // O cadastro e as duas DFP, cada uma lida duas vezes (o histórico e aqui).
    assert_eq!((round.updated, round.failed), (5, 0), "{round:?}");
    // Todas as do arquivo, também as que ninguém tem; zero não é resultado.
    assert_eq!(
        store.operating_results().await.unwrap(),
        vec![
            result(HELD, 2025, dec!(40_000)),
            result(BETA, 2025, dec!(-7_000)),
            result(GONE, 2010, dec!(-5_000)),
            result(GONE, 2025, dec!(3_000)),
        ]
    );
    assert_eq!(
        store.operating_file_years().await.unwrap(),
        BTreeSet::from([2010, 2025])
    );
    let states = store.cvm_source_states().await.unwrap();
    // O ano sem arquivo (404) também fica conferido por este leitor.
    for key in ["operating:2025", "operating:2010", "operating:2026"] {
        assert_eq!(
            states[key].reader_version, OPERATING_READER_VERSION,
            "{key}"
        );
        assert!(states[key].checked_at.is_some(), "{key}");
    }
    let print = store.seal_fingerprint().await.unwrap();
    assert_ne!(print, empty);

    // No dia seguinte a CVM diz 304: nada muda.
    let next = task(store, &cvm).round(NOW + Duration::hours(24)).await;
    assert_eq!((next.updated, next.failed), (0, 0), "{next:?}");

    // A CVM regera o arquivo com o mesmo conteúdo: lido de novo, e a impressão do
    // selo não anda.
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let stamps = || async {
        let rows: Vec<(i32, i32, OffsetDateTime)> = sqlx::query_as(
            "select cvm_code, file_year, updated_at from cvm_operating_results
              order by cvm_code, file_year",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|(code, year, at)| ((code, year), at))
            .collect::<BTreeMap<_, _>>()
    };
    let before = stamps().await;
    let same = store.operating_results().await.unwrap();
    let of_2025: Vec<OperatingYear> = same.iter().filter(|r| r.year == 2025).copied().collect();
    let later = NOW + Duration::hours(48);
    let version = Validators {
        etag: Some("\"2025-b\"".to_owned()),
        last_modified: None,
    };
    store
        .save_operating_results("operating:2025", 2025, &of_2025, &version, later)
        .await
        .unwrap();
    assert_eq!(stamps().await, before);
    assert_eq!(store.operating_results().await.unwrap(), same);
    assert_eq!(store.seal_fingerprint().await.unwrap(), print);
    let state = &store.cvm_source_states().await.unwrap()["operating:2025"];
    assert_eq!(state.validators, version);
    assert_eq!(state.checked_at, Some(later));

    // Um arquivo novo: a BETA muda de sinal, a GONE sai e a NOVA entra. As linhas
    // do outro arquivo e a que não mudou ficam como estavam.
    cvm.reset().await;
    serve(&cvm, REGISTRY, registry(), "\"cad-1\"").await;
    let second_2025 = [(HELD, 40), (BETA, 8), (NOVA, 2)];
    serve(&cvm, &dfp_path(2025), dfp(2025, &second_2025), "\"2025-c\"").await;
    let changed_at = NOW + Duration::hours(72);
    let round = task(store, &cvm).round(changed_at).await;
    assert_eq!(round.failed, 0, "{round:?}");
    assert_eq!(
        store.operating_results().await.unwrap(),
        vec![
            result(HELD, 2025, dec!(40_000)),
            result(BETA, 2025, dec!(8_000)),
            result(NOVA, 2025, dec!(2_000)),
            result(GONE, 2010, dec!(-5_000)),
        ]
    );
    let after = stamps().await;
    assert_eq!(after[&(HELD, 2025)], before[&(HELD, 2025)]);
    assert_eq!(after[&(GONE, 2010)], before[&(GONE, 2010)]);
    assert_eq!(after[&(BETA, 2025)], changed_at);
    assert_eq!(after[&(NOVA, 2025)], changed_at);
    assert_ne!(store.seal_fingerprint().await.unwrap(), print);
}

#[tokio::test]
async fn a_source_out_of_service_keeps_what_was_read() {
    let db = database().await;
    let store = &db.store;
    holder(store).await;
    let cvm = MockServer::start().await;
    serve(&cvm, &dfp_path(2025), dfp(2025, &[(BETA, -7)]), "\"a\"").await;
    task(store, &cvm).round(NOW).await;
    let kept = vec![result(BETA, 2025, dec!(-7_000))];
    assert_eq!(store.operating_results().await.unwrap(), kept);
    assert_eq!(source_error(store, "operating:2025").await, None);

    // Fora do ar, no lugar do arquivo uma página, e um arquivo sem companhia
    // nenhuma: falha registrada, e o que se leu continua valendo.
    let page = ResponseTemplate::new(200).set_body_bytes(b"<html>manutencao</html>".to_vec());
    let empty = ResponseTemplate::new(200).set_body_bytes(dfp(2025, &[]));
    let failures = [
        (ResponseTemplate::new(503), "503"),
        (page, "formato inesperado"),
        (empty, "nenhuma companhia"),
    ];
    let mut now = NOW;
    for (response, reason) in failures {
        everything(&cvm, response).await;
        now += Duration::hours(24);
        task(store, &cvm).round(now).await;
        let error = source_error(store, "operating:2025").await.unwrap();
        assert!(error.contains(reason), "{error}");
        assert_eq!(store.operating_results().await.unwrap(), kept, "{reason}");
        // A falha espera 6 h antes de tentar de novo.
        let asked = cvm.received_requests().await.unwrap().len();
        task(store, &cvm).round(now + Duration::hours(1)).await;
        let again = cvm.received_requests().await.unwrap().len();
        assert_eq!(again, asked, "{reason}");
    }

    // O arquivo some (404): não é falha, e não apaga nada.
    everything(&cvm, ResponseTemplate::new(404)).await;
    task(store, &cvm).round(now + Duration::hours(24)).await;
    assert_eq!(source_error(store, "operating:2025").await, None);
    assert_eq!(store.operating_results().await.unwrap(), kept);
    assert_eq!(
        store.operating_file_years().await.unwrap(),
        BTreeSet::from([2025])
    );
}

#[tokio::test]
async fn the_registry_is_read_again_for_the_category_and_the_market() {
    let db = database().await;
    let store = &db.store;
    holder(store).await;
    // O cadastro como a versão anterior o grava: sem as colunas novas, e com a
    // versão do leitor dela.
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    sqlx::query(
        "insert into cvm_companies (cvm_code, cnpj, name, status, sector, updated_at)
         values ($1, '11.111.111/0001-11', 'CIA', 'ATIVO', 'Máquinas', $2)",
    )
    .bind(HELD)
    .bind(NOW)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into cvm_sources (source, etag, attempted_at, checked_at, reader_version)
         values ('registry', '\"cad-1\"', $1, $1, 1)",
    )
    .bind(NOW)
    .execute(&pool)
    .await
    .unwrap();
    let company =
        |cvm_code: i32, activity: Option<&str>, category: Option<&str>| RegisteredCompany {
            cvm_code,
            activity: activity.map(str::to_owned),
            category: category.map(str::to_owned),
            market: category.map(|_| "BOLSA".to_owned()),
        };
    assert_eq!(
        store.registered_companies().await.unwrap(),
        vec![company(HELD, Some("Máquinas"), None)]
    );

    // Uma hora depois o arquivo está em dia e é o mesmo (seria 304): relido.
    let cvm = MockServer::start().await;
    serve(&cvm, REGISTRY, registry(), "\"cad-1\"").await;
    task(store, &cvm).round(NOW + Duration::hours(1)).await;
    assert_eq!(
        store.registered_companies().await.unwrap(),
        vec![
            // No balcão e na bolsa: está na bolsa.
            company(HELD, Some("Máquinas"), Some("Categoria A")),
            company(NOVA, None, None),
            company(GONE, Some("Têxtil e Vestuário"), Some("Categoria A")),
        ]
    );
    let state = &store.cvm_source_states().await.unwrap()["registry"];
    assert_eq!(state.reader_version, REGISTRY_READER_VERSION);
    // O cadastro que os fundamentos leem traz as mesmas duas.
    let inputs = store.company_inputs("FORT").await.unwrap().unwrap();
    let registration = inputs.registration.unwrap();
    assert_eq!(registration.category.as_deref(), Some("Categoria A"));
    assert_eq!(registration.market.as_deref(), Some("BOLSA"));
}

#[tokio::test]
async fn the_newest_file_decides_an_exercise_and_zero_is_refused() {
    let db = database().await;
    let store = &db.store;
    let version = Validators::default();
    let save = |file_year: i32, rows: Vec<OperatingYear>| {
        let version = version.clone();
        async move {
            let key = format!("operating:{file_year}");
            store
                .save_operating_results(&key, file_year, &rows, &version, NOW)
                .await
        }
    };
    save(
        2024,
        vec![result(BETA, 2024, dec!(5)), result(HELD, 2024, dec!(1))],
    )
    .await
    .unwrap();
    // O mesmo exercício num arquivo mais novo troca; relido o velho, não volta.
    save(2025, vec![result(BETA, 2024, dec!(-6))])
        .await
        .unwrap();
    save(
        2024,
        vec![result(BETA, 2024, dec!(5)), result(HELD, 2024, dec!(1))],
    )
    .await
    .unwrap();
    assert_eq!(
        store.operating_results().await.unwrap(),
        vec![result(HELD, 2024, dec!(1)), result(BETA, 2024, dec!(-6)),]
    );
    // A tabela não aceita zero: a gravação inteira volta atrás.
    assert!(save(2025, vec![result(NOVA, 2025, Decimal::ZERO)])
        .await
        .is_err());
    assert_eq!(store.operating_results().await.unwrap().len(), 2);
}

// ------------------------------------------- com os arquivos de verdade --

/// Uma linha do painel da pesquisa: o resultado da operação, se a DRE o diz.
fn panel(csv: &str) -> BTreeMap<(i32, i32), Option<Decimal>> {
    csv.lines()
        .skip(1)
        .map(|line| {
            let cells: Vec<&str> = line.trim_end().split(',').collect();
            let value = (!cells[3].is_empty()).then(|| cells[3].parse::<Decimal>().unwrap());
            (
                (cells[0].parse().unwrap(), cells[1].parse().unwrap()),
                value.map(|v| v.normalize()),
            )
        })
        .collect()
}

/// O leitor contra o painel da pesquisa que validou a regra, e o tamanho da
/// tabela. Rodar com `PRUMO_DFP_DIR=<pasta com dfp_AAAA.zip> PRUMO_PANEL=<csv com
/// cvm,ano,lucro,oper,...> cargo test --test operating_results --
/// --ignored --nocapture`. Nada dos arquivos fica no repositório.
#[tokio::test]
#[ignore = "le os arquivos da CVM que nao ficam no repositorio"]
async fn the_real_files_give_the_panel_of_the_research() {
    let env = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("defina {name}"));
    let (folder, csv) = (env("PRUMO_DFP_DIR"), env("PRUMO_PANEL"));
    let panel = panel(&std::fs::read_to_string(csv).unwrap());
    let db = database().await;
    let started = std::time::Instant::now();
    let mut read: BTreeMap<(i32, i32), Decimal> = BTreeMap::new();
    for year in (2010..=2030).filter(|y| panel.keys().any(|(_, year)| year == y)) {
        let file = std::fs::File::open(format!("{folder}/dfp_{year}.zip")).unwrap();
        let rows = parse_operating_results(file, year).unwrap();
        assert!(
            rows.iter().all(|r| r.year == year),
            "exercicio de outro ano"
        );
        println!("{year}: {} companhias", rows.len());
        read.extend(rows.iter().map(|r| ((r.cvm_code, r.year), r.result)));
        db.store
            .save_operating_results("operating", year, &rows, &Validators::default(), NOW)
            .await
            .unwrap();
    }
    println!("lidos e gravados em {:?}", started.elapsed());

    let (mut sign, mut value, mut different) = (0, 0, Vec::new());
    let (mut no_line, mut zero) = (0, 0);
    for (key, expected) in &panel {
        match (expected, read.get(key)) {
            (Some(e), Some(r)) => {
                sign += usize::from(e.is_sign_negative() == r.is_sign_negative());
                value += usize::from(e == r);
                if e != r {
                    different.push(format!("{key:?}: painel {e}, leitor {r}"));
                }
            }
            // As duas ausências que o contrato pede.
            (None, None) => no_line += 1,
            (Some(e), None) if e.is_zero() => zero += 1,
            other => different.push(format!("{key:?}: {other:?}")),
        }
    }
    let extra = read.keys().filter(|k| !panel.contains_key(k)).count();
    println!(
        "{} companhias-ano no painel, {} lidas: {sign} iguais em sinal, {value} em valor, {no_line} sem a linha nos dois, {zero} em zero (fora), {extra} so no leitor",
        panel.len(),
        read.len()
    );
    println!("diferencas: {different:#?}");
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let (rows, bytes): (i64, i64) = sqlx::query_as(
        "select count(*), pg_total_relation_size('cvm_operating_results')
           from cvm_operating_results",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    println!("{rows} linhas, {} KB na tabela com o indice", bytes / 1024);
    assert_eq!((different.len(), extra), (0, 0));
    assert_eq!(value + no_line + zero, panel.len());
}
