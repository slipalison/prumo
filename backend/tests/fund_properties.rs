//! Imóveis dos FIIs contra uma CVM falsa (wiremock, `.zip` com CSV em latin1 e
//! ponto e vírgula, no formato real) e um Postgres de verdade: a rodada que lê o
//! informe trimestral em fluxo, o GET condicional (304), a reapresentação que
//! vence, a fonte fora do ar que guarda o último bom, duas réplicas ao mesmo
//! tempo e a rota `GET /api/v1/funds/{symbol}/properties`.
//!
//! Fundos, endereços e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Write;

use axum::http::StatusCode;
use common::*;
use prumo::domain::asset_class::AssetClass;
use prumo::domain::fundamentals::{FundMonth, FundReport};
use prumo::domain::portfolio::{PortfolioId, Scope};
use prumo::domain::sector::{FundComposition, SectorSource};
use prumo::fund_properties::PropertiesService;
use prumo::fundamentals::download::Validators;
use prumo::sectors::SectorEntry;
use prumo::store::{NewAsset, Store};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::json;
use time::macros::{date, datetime};
use time::OffsetDateTime;
use uuid::Uuid;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const NOW: OffsetDateTime = datetime!(2026-11-26 15:00 UTC);

const FUND: &str = "22.222.222/0001-22";
const OTHER: &str = "33.333.333/0001-33";
const ROUTE_2026: &str = "/dados/FII/DOC/INF_TRIMESTRAL/DADOS/inf_trimestral_fii_2026.zip";
const ROUTE_2025: &str = "/dados/FII/DOC/INF_TRIMESTRAL/DADOS/inf_trimestral_fii_2025.zip";

// ------------------------------------------------------------ arquivos --

fn latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .collect()
}

/// Escrito em fluxo: o tamanho de cada entrada só no data descriptor, depois
/// dos dados (o caso que a leitura do zip em fluxo recusava).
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

const GENERAL: &str =
    "Tipo_Fundo_Classe;CNPJ_Fundo_Classe;Data_Referencia;Versao;Data_Entrega;Nome_Fundo_Classe";
const PROPERTY: &str = "CNPJ_Fundo_Classe;Data_Referencia;Versao;Classe;Nome_Imovel;Endereco;Area;Numero_Unidades;Outras_Caracteristicas_Relevantes;Percentual_Vacancia;Percentual_Inadimplencia;Percentual_Receitas_FII";
const LAND: &str = "CNPJ_Fundo_Classe;Data_Referencia;Versao;Endereco;Outras_Caracteristicas_Relevantes;Area;Percentual_Terreno_Total_Investido;Percentual_Terreno_PL";

/// O arquivo do ano: os informes (cnpj, data, versão), os imóveis e os terrenos.
fn quarterly(
    year: i32,
    reports: &[(&str, &str, u32)],
    properties: &[String],
    lands: &[String],
) -> Vec<u8> {
    let mut general = vec![GENERAL.to_owned()];
    general.extend(reports.iter().map(|(cnpj, day, version)| {
        format!("FII;{cnpj};{day};{version};{year}-11-10;FUNDO FICTICIO")
    }));
    let mut property = vec![PROPERTY.to_owned()];
    property.extend(properties.iter().cloned());
    let mut land = vec![LAND.to_owned()];
    land.extend(lands.iter().cloned());
    zip(&[
        (
            format!("inf_trimestral_fii_geral_{year}.csv"),
            general.join("\r\n"),
        ),
        (
            format!("inf_trimestral_fii_imovel_{year}.csv"),
            property.join("\r\n"),
        ),
        (
            format!("inf_trimestral_fii_terreno_{year}.csv"),
            land.join("\r\n"),
        ),
    ])
}

fn rental(cnpj: &str, day: &str, version: u32, rest: &str) -> String {
    format!("{cnpj};{day};{version};Imóveis para renda acabados;{rest}")
}

/// O arquivo de 2026 do fundo fictício: três trimestres (o segundo reapresentado
/// na versão 2) e um terreno; e um segundo fundo, só de papel, sem imóvel.
fn file_2026() -> Vec<u8> {
    quarterly(
        2026,
        &[
            (FUND, "2026-03-31", 1),
            (FUND, "2026-06-30", 1),
            (FUND, "2026-06-30", 2),
            (FUND, "2026-09-30", 1),
            (OTHER, "2026-09-30", 1),
        ],
        &[
            rental(FUND, "2026-03-31", 1, "TORRE ALFA;Av. Exemplo, 1000 - São Paulo - SP;1000;1;-;0.2;0;0.6"),
            rental(FUND, "2026-03-31", 1, "GALPÃO BETA;Rodovia Fictícia km 5 - Campinas/SP;3000;1;-;0.1;0.01;0.3"),
            // A versão 1 do segundo trimestre foi trocada pela 2.
            rental(FUND, "2026-06-30", 1, "TORRE VELHA;Rua Antiga, 1;500;1;-;0.9;0;0.5"),
            rental(FUND, "2026-06-30", 2, "TORRE ALFA;Av. Exemplo, 1000 - São Paulo - SP;1000;1;-;0.1;0;0.6"),
            rental(FUND, "2026-06-30", 2, "GALPÃO BETA;Rodovia Fictícia km 5 - Campinas/SP;3000;1;-;0.1;0.01;0.3"),
            rental(FUND, "2026-09-30", 1, "TORRE ALFA;Av. Exemplo, 1000 - São Paulo - SP;1000;1;-;0;0;0.6"),
            rental(FUND, "2026-09-30", 1, "GALPÃO BETA;Rodovia Fictícia km 5 - Campinas/SP;3000;1;-;0.1;0.01;0.3"),
            rental(FUND, "2026-09-30", 1, "LOJA GAMA;Rua do Teste, 20 - Curitiba - PR;250;1;-;-0.2;0;0"),
            format!("{FUND};2026-09-30;1;Imóveis para renda em construção;Obra Nova;Rua da Obra, 3;800;;-;;;"),
        ],
        &[format!("{FUND};2026-09-30;1;Rua do Terreno, 7 - Sorocaba - SP;Terreno;8000;0.1;0.02")],
    )
}

/// O de 2025: só o último trimestre do ano.
fn file_2025() -> Vec<u8> {
    quarterly(
        2025,
        &[(FUND, "2025-12-31", 1)],
        &[rental(
            FUND,
            "2025-12-31",
            1,
            "TORRE ALFA;Av. Exemplo, 1000 - São Paulo - SP;1000;1;-;0.3;0;0.6",
        )],
        &[],
    )
}

// ------------------------------------------------------------ CVM falsa --

struct FakeCvm {
    server: MockServer,
}

impl FakeCvm {
    async fn start() -> Self {
        Self {
            server: MockServer::start().await,
        }
    }

    /// O arquivo com ETag: 304 quando o pedido traz o ETag atual.
    async fn serve(&self, route: &str, body: Vec<u8>, etag: &str) {
        Mock::given(method("GET"))
            .and(path(route.to_owned()))
            .and(header("if-none-match", etag))
            .respond_with(ResponseTemplate::new(304))
            .with_priority(1)
            .mount(&self.server)
            .await;
        Mock::given(method("GET"))
            .and(path(route.to_owned()))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("etag", etag)
                    .insert_header("last-modified", "Sat, 28 Nov 2026 16:08:00 GMT")
                    .set_body_bytes(body),
            )
            .with_priority(2)
            .mount(&self.server)
            .await;
    }

    async fn standard(&self) {
        self.serve(ROUTE_2026, file_2026(), "\"t-2026\"").await;
        self.serve(ROUTE_2025, file_2025(), "\"t-2025\"").await;
    }

    /// Quantas vezes o arquivo foi baixado (200) e conferido (com ETag).
    async fn hits(&self, route: &str) -> (usize, usize) {
        let requests: Vec<Request> = self.server.received_requests().await.unwrap_or_default();
        let mine: Vec<&Request> = requests.iter().filter(|r| r.url.path() == route).collect();
        let conditional = mine
            .iter()
            .filter(|r| r.headers.contains_key("if-none-match"))
            .count();
        (mine.len() - conditional, conditional)
    }
}

fn service(store: &Store, cvm: &FakeCvm) -> PropertiesService {
    PropertiesService::new(store.clone(), reqwest::Client::new()).with_base(&cvm.server.uri())
}

// ------------------------------------------------------- banco e carteira --

async fn asset(store: &Store, user: Uuid, symbol: &str) {
    store
        .insert_asset(
            user,
            prumo::domain::portfolio::PortfolioId::first_of(user),
            &NewAsset {
                asset_class: AssetClass::BrReits,
                symbol: Some(symbol.to_owned()),
                display_name: symbol.to_owned(),
                quantity: dec!(10),
                manual_price: None,
                score_override: None,
                listed_on_b3: true,
                treasury: false,
                ceiling: prumo::domain::ceiling::CeilingChoice::None,
            },
        )
        .await
        .unwrap();
}

/// O informe mensal que liga o ticker `FICT11` ao fundo, e o tipo dele.
async fn known_fund(store: &Store, fund_type: &str) {
    let report = |cnpj: &str, issuer: &str| FundReport {
        cnpj: cnpj.to_owned(),
        issuer: issuer.to_owned(),
        isin: format!("BR{issuer}CTF000"),
        name: "FUNDO FICTICIO FII".to_owned(),
        reference_date: date!(2026 - 10 - 01),
        version: 1,
        net_assets: Some(dec!(1000000)),
        shares: Some(dec!(10000)),
        total_assets: None,
        liquid_assets: None,
        debts: Default::default(),
    };
    let month = |cnpj: &str| FundMonth {
        cnpj: cnpj.to_owned(),
        reference_date: date!(2026 - 10 - 01),
        version: 1,
        net_assets: Some(dec!(1000000)),
        shares: Some(dec!(10000)),
        dividend_yield: None,
    };
    store
        .save_fund_monthly(
            "fund_monthly:2026",
            &[report(FUND, "FICT"), report(OTHER, "PAPE")],
            &[month(FUND), month(OTHER)],
            &Validators::default(),
            NOW,
        )
        .await
        .unwrap();
    let entry = |code: &str, sector: &str| SectorEntry {
        code: code.to_owned(),
        sector: sector.to_owned(),
        subsector: None,
        segment: None,
        composition: FundComposition::from_amounts(dec!(90), dec!(10), dec!(0)),
        fund: None,
    };
    store
        .replace_sector_reference(
            SectorSource::CvmReits,
            &[entry("FICT", fund_type), entry("PAPE", "Papel")],
            NOW,
        )
        .await
        .unwrap();
}

async fn portfolio(store: &Store, email: &str) -> Uuid {
    let user = store.ensure_user(email).await.unwrap();
    asset(store, user, "FICT11").await;
    user
}

fn api(db: &Database, email: &str) -> TestApp {
    app(&db.store, email, FakeQuotes::with_market(), "/nonexistent")
}

// -------------------------------------------------------------- testes --

#[tokio::test]
async fn a_round_reads_the_quarterly_report_and_the_route_serves_the_latest_quarter() {
    let db = database().await;
    let cvm = FakeCvm::start().await;
    cvm.standard().await;
    portfolio(&db.store, "imoveis@teste.local").await;
    known_fund(&db.store, "Tijolo").await;

    let report = service(&db.store, &cvm).round(NOW).await;
    assert_eq!((report.updated, report.unchanged, report.failed), (2, 0, 0));

    let app = api(&db, "imoveis@teste.local");
    let reply = get(&app.router, "/api/v1/funds/FICT11/properties").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    let body = &reply.body;
    assert_eq!(body["status"], "ok");
    assert_eq!(body["fund_type"], "brick");
    assert_eq!(body["reference_date"], "2026-09-30");
    assert_eq!(body["newest_reference_date"], "2026-09-30");
    // Os imóveis do informe mais novo, na ordem do arquivo; o terreno por último.
    let names: Vec<&str> = body["properties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "TORRE ALFA",
            "GALPÃO BETA",
            "LOJA GAMA",
            "Obra Nova",
            "Terreno"
        ]
    );
    let alpha = &body["properties"][0];
    assert_eq!(alpha["kind"], "rental");
    assert_eq!(alpha["state"], "SP");
    assert_eq!(alpha["area"], 1000.0);
    assert_eq!(alpha["vacancy"], 0.0);
    assert_eq!(alpha["revenue_share"], 0.6);
    // Vacância negativa é erro de preenchimento: sai null, não zero.
    assert_eq!(body["properties"][2]["vacancy"], json!(null));
    assert_eq!(body["properties"][2]["state"], "PR");
    // O imóvel em construção não tem vacância; o terreno tem estado e área.
    assert_eq!(body["properties"][3]["kind"], "rental_construction");
    assert_eq!(body["properties"][3]["vacancy"], json!(null));
    assert_eq!(body["properties"][3]["state"], json!(null));
    assert_eq!(body["properties"][4]["kind"], "land");
    assert_eq!(body["properties"][4]["state"], "SP");
    assert_eq!(body["properties"][4]["area"], 8000.0);
    // A soma das partes da receita (0,6 + 0,3 + 0) é usável.
    assert_eq!(body["revenue"], json!({"value": 0.9, "gap": null}));
    // A vacância do fundo, trimestre a trimestre, do mais velho ao mais novo:
    // a versão 2 do segundo trimestre vale, e a vacância é ponderada pela área.
    let history: Vec<(String, f64)> = body["vacancy_history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["reference_date"].as_str().unwrap().to_owned(),
                p["vacancy"]["value"].as_f64().unwrap(),
            )
        })
        .collect();
    let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert_eq!(
        history.iter().map(|(d, _)| d.as_str()).collect::<Vec<_>>(),
        ["2025-12-31", "2026-03-31", "2026-06-30", "2026-09-30"]
    );
    assert!(close(history[0].1, 0.3));
    // (1000 x 0,2 + 3000 x 0,1) / 4000 = 0,125.
    assert!(close(history[1].1, 0.125));
    // (1000 x 0,1 + 3000 x 0,1) / 4000 = 0,1.
    assert!(close(history[2].1, 0.1));
    // (1000 x 0 + 3000 x 0,1) / 4000 = 0,075; a loja de vacância negativa fica fora.
    assert!(close(history[3].1, 0.075));
    assert_eq!(body["vacancy_history"][3]["properties"], 2);
    assert!(body["synced_at"].is_string());
}

#[tokio::test]
async fn the_second_check_is_a_304_and_a_new_version_of_the_file_is_read_again() {
    let db = database().await;
    let cvm = FakeCvm::start().await;
    cvm.standard().await;
    portfolio(&db.store, "imoveis304@teste.local").await;
    known_fund(&db.store, "Tijolo").await;
    let svc = service(&db.store, &cvm);

    svc.round(NOW).await;
    // No mesmo dia, nada a conferir: nem uma requisição a mais.
    let same_day = svc.round(NOW + time::Duration::hours(2)).await;
    assert_eq!(
        (same_day.updated, same_day.unchanged, same_day.failed),
        (0, 0, 0)
    );
    assert_eq!(cvm.hits(ROUTE_2026).await, (1, 0));
    // No dia seguinte, confere com o ETag e a CVM diz 304: nada é baixado.
    let next = svc.round(NOW + time::Duration::hours(25)).await;
    assert_eq!((next.updated, next.unchanged, next.failed), (0, 2, 0));
    assert_eq!(cvm.hits(ROUTE_2026).await, (1, 1));
    assert_eq!(cvm.hits(ROUTE_2025).await, (1, 1));

    // A CVM publica uma versão nova do arquivo de 2026 (outro ETag, mais um
    // imóvel no último trimestre): só ela é baixada, e o gravado a acompanha.
    cvm.server.reset().await;
    cvm.serve(ROUTE_2025, file_2025(), "\"t-2025\"").await;
    let mut bigger = vec![rental(
        FUND,
        "2026-09-30",
        1,
        "TORRE ALFA;Av. Exemplo, 1000 - São Paulo - SP;1000;1;-;0;0;0.6",
    )];
    bigger.push(rental(
        FUND,
        "2026-09-30",
        1,
        "ANEXO DELTA;Rua Nova, 9 - Recife - PE;700;1;-;0.5;0;0.3",
    ));
    cvm.serve(
        ROUTE_2026,
        quarterly(2026, &[(FUND, "2026-09-30", 1)], &bigger, &[]),
        "\"t-2026b\"",
    )
    .await;
    let after = svc.round(NOW + time::Duration::hours(50)).await;
    assert_eq!((after.updated, after.unchanged, after.failed), (1, 1, 0));
    let app = app(
        &db.store,
        "imoveis304@teste.local",
        FakeQuotes::with_market(),
        "/nonexistent",
    );
    let reply = get(&app.router, "/api/v1/funds/FICT11/properties").await;
    let names: Vec<&str> = reply.body["properties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["TORRE ALFA", "ANEXO DELTA"]);
    // Os trimestres que o arquivo novo não traz continuam guardados: a janela é
    // dos dois anos lidos, e cada arquivo só troca os informes que ele traz.
    assert_eq!(reply.body["vacancy_history"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn a_restated_quarter_replaces_its_properties_and_an_older_file_never_undoes_it() {
    let db = database().await;
    let store = &db.store;
    let old = quarterly_for_store(1, "GALPÃO ANTIGO");
    let restated = quarterly_for_store(2, "GALPÃO NOVO");
    let key = "fund_properties:2026";
    let keep = date!(2025 - 01 - 01);
    let saved = store
        .save_fund_properties(key, &old, &Validators::default(), keep, NOW)
        .await
        .unwrap();
    assert_eq!((saved.quarters, saved.properties), (1, 1));
    store
        .save_fund_properties(key, &restated, &Validators::default(), keep, NOW)
        .await
        .unwrap();
    // O arquivo velho (versão 1) chega depois: não desfaz a reapresentação.
    let again = store
        .save_fund_properties(key, &old, &Validators::default(), keep, NOW)
        .await
        .unwrap();
    assert_eq!((again.quarters, again.properties), (0, 0));
    let stored = store.fund_properties(FUND).await.unwrap();
    assert_eq!(stored.quarters.len(), 1);
    assert_eq!(stored.quarters[0].version, 2);
    let names: Vec<&str> = stored.quarters[0]
        .properties
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, ["GALPÃO NOVO"]);
}

fn quarterly_for_store(version: i32, name: &str) -> Vec<prumo::fund_properties::cvm::QuarterFile> {
    use prumo::domain::fund_properties::{FundProperty, PropertyKind};
    vec![prumo::fund_properties::cvm::QuarterFile {
        cnpj: FUND.to_owned(),
        reference_date: date!(2026 - 03 - 31),
        version,
        properties: vec![FundProperty {
            kind: PropertyKind::Rental,
            name: name.to_owned(),
            address: "Rua A, 1 - Recife - PE".to_owned(),
            area: Some(Decimal::from(100)),
            vacancy: Some(dec!(0.1)),
            delinquency: None,
            revenue_share: None,
        }],
    }]
}

#[tokio::test]
async fn quarters_older_than_the_window_are_dropped() {
    let db = database().await;
    let store = &db.store;
    let mut files = quarterly_for_store(1, "GALPÃO");
    files.push(prumo::fund_properties::cvm::QuarterFile {
        reference_date: date!(2024 - 12 - 31),
        ..files[0].clone()
    });
    // A janela de 2026 começa em 1º de janeiro de 2025: o informe de 2024 não entra.
    store
        .save_fund_properties(
            "fund_properties:2026",
            &files,
            &Validators::default(),
            prumo::fund_properties::keep_from(2026),
            NOW,
        )
        .await
        .unwrap();
    let stored = store.fund_properties(FUND).await.unwrap();
    assert_eq!(
        stored
            .quarters
            .iter()
            .map(|q| q.reference_date)
            .collect::<Vec<_>>(),
        [date!(2026 - 03 - 31)]
    );
}

#[tokio::test]
async fn a_source_out_of_service_keeps_the_last_good_data() {
    let db = database().await;
    let cvm = FakeCvm::start().await;
    cvm.standard().await;
    portfolio(&db.store, "imoveisfora@teste.local").await;
    known_fund(&db.store, "Tijolo").await;
    let svc = service(&db.store, &cvm);
    svc.round(NOW).await;

    // A CVM cai: a próxima conferência falha, e o gravado continua servido.
    cvm.server.reset().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&cvm.server)
        .await;
    let later = NOW + time::Duration::hours(25);
    let failed = svc.round(later).await;
    assert_eq!((failed.updated, failed.failed), (0, 2));
    let app = api(&db, "imoveisfora@teste.local");
    let reply = get(&app.router, "/api/v1/funds/FICT11/properties").await;
    assert_eq!(reply.body["status"], "ok");
    assert_eq!(reply.body["properties"].as_array().unwrap().len(), 5);
    // Depois de uma falha, espera antes de tentar de novo (não martela a CVM).
    let soon = svc.round(later + time::Duration::hours(1)).await;
    assert_eq!((soon.updated, soon.unchanged, soon.failed), (0, 0, 0));
    // Arquivo que não é o esperado (HTML de manutenção) também é falha.
    cvm.server.reset().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes("<html>manutencao</html>"))
        .mount(&cvm.server)
        .await;
    let broken = svc.round(later + time::Duration::hours(8)).await;
    assert_eq!((broken.updated, broken.failed), (0, 2));
    let still = get(&app.router, "/api/v1/funds/FICT11/properties").await;
    assert_eq!(still.body["properties"].as_array().unwrap().len(), 5);
}

#[tokio::test]
async fn two_replicas_split_the_work() {
    let db = database().await;
    let cvm = FakeCvm::start().await;
    cvm.standard().await;
    portfolio(&db.store, "imoveisduas@teste.local").await;
    known_fund(&db.store, "Tijolo").await;
    let first = service(&db.store, &cvm);
    let second = service(&db.store, &cvm);
    let (a, b) = tokio::join!(first.round(NOW), second.round(NOW));
    // Cada arquivo foi lido uma vez só, por uma das duas.
    assert_eq!(a.updated + b.updated, 2);
    assert_eq!(cvm.hits(ROUTE_2026).await.0, 1);
    assert_eq!(cvm.hits(ROUTE_2025).await.0, 1);
}

#[tokio::test]
async fn nothing_is_read_without_a_fund_in_some_portfolio_or_with_the_source_off() {
    let db = database().await;
    let cvm = FakeCvm::start().await;
    cvm.standard().await;
    // Sem FII em carteira nenhuma.
    let report = service(&db.store, &cvm).round(NOW).await;
    assert_eq!((report.updated, report.unchanged, report.failed), (0, 0, 0));
    // Fonte desligada: só serve o gravado.
    portfolio(&db.store, "imoveisoff@teste.local").await;
    let off = PropertiesService::disabled(db.store.clone());
    assert!(!off.enabled());
    assert_eq!(off.round(NOW).await.updated, 0);
    assert_eq!(cvm.hits(ROUTE_2026).await, (0, 0));
}

#[tokio::test]
async fn the_route_says_what_it_knows_of_each_kind_of_fund() {
    let db = database().await;
    let cvm = FakeCvm::start().await;
    cvm.standard().await;
    portfolio(&db.store, "imoveisrota@teste.local").await;
    known_fund(&db.store, "Tijolo").await;
    service(&db.store, &cvm).round(NOW).await;
    let app = api(&db, "imoveisrota@teste.local");

    // O fundo de papel do arquivo entrega o informe e nenhum imóvel.
    let paper = get(&app.router, "/api/v1/funds/PAPE11/properties").await;
    assert_eq!(paper.status, StatusCode::OK);
    assert_eq!(paper.body["fund_type"], "paper");
    assert_eq!(paper.body["status"], "no_properties");
    assert_eq!(paper.body["reference_date"], "2026-09-30");
    assert_eq!(paper.body["properties"], json!([]));
    assert_eq!(
        paper.body["vacancy_history"][0]["vacancy"]["gap"],
        "no_rental_property"
    );
    // Símbolo que não é de FII (ou lixo) é 404; FII que ninguém identifica, "unknown_fund".
    let stock = get(&app.router, "/api/v1/funds/%20/properties").await;
    assert_eq!(stock.status, StatusCode::NOT_FOUND);
    let unknown = get(&app.router, "/api/v1/funds/ZZZZ11/properties").await;
    assert_eq!(unknown.status, StatusCode::OK);
    assert_eq!(unknown.body["status"], "unknown_fund");
    assert_eq!(unknown.body["fund_type"], json!(null));
    // Minúsculas valem (o símbolo é normalizado).
    let lower = get(&app.router, "/api/v1/funds/fict11/properties").await;
    assert_eq!(lower.body["symbol"], "FICT11");
    assert_eq!(lower.body["status"], "ok");
}

const FLAGGED: &str = "44.444.444/0001-44";

/// O caso do XP Malls: o informe mais novo traz quase todos os imóveis com
/// vacância de exatamente 100% (o campo preenchido com "sim"), e o anterior
/// tem a vacância de verdade. O card Fundamentos e a linha da seção Imóveis
/// leem da mesma conta e nunca divergem.
#[tokio::test]
async fn the_fundamentals_card_skips_a_quarter_filled_with_ones_and_says_which() {
    let db = database().await;
    let cvm = FakeCvm::start().await;
    let shop = |day: &str, vacancy: &str| {
        rental(
            FLAGGED,
            day,
            1,
            &format!("SHOPPING;Rua A, 1 - Recife - PE;1000;1;-;{vacancy};0;0.2"),
        )
    };
    let mut properties = vec![];
    for _ in 0..4 {
        properties.push(shop("2026-06-30", "0.052"));
    }
    for _ in 0..4 {
        properties.push(shop("2026-09-30", "1"));
    }
    // Um em cinco fora de 100%: 80% em "1", o limite da guarda.
    properties.push(shop("2026-09-30", "0"));
    cvm.serve(
        ROUTE_2026,
        quarterly(
            2026,
            &[(FLAGGED, "2026-06-30", 1), (FLAGGED, "2026-09-30", 1)],
            &properties,
            &[],
        ),
        "\"t-2026\"",
    )
    .await;
    cvm.serve(ROUTE_2025, file_2025(), "\"t-2025\"").await;
    let user = db
        .store
        .ensure_user("imoveisflag@teste.local")
        .await
        .unwrap();
    asset(&db.store, user, "FLAG11").await;
    let report = |cnpj: &str, issuer: &str| FundReport {
        cnpj: cnpj.to_owned(),
        issuer: issuer.to_owned(),
        isin: format!("BR{issuer}CTF000"),
        name: "SHOPPING FICTICIO FII".to_owned(),
        reference_date: date!(2026 - 10 - 01),
        version: 1,
        net_assets: Some(dec!(1000000)),
        shares: Some(dec!(10000)),
        total_assets: None,
        liquid_assets: None,
        debts: Default::default(),
    };
    db.store
        .save_fund_monthly(
            "fund_monthly:2026",
            &[report(FLAGGED, "FLAG")],
            &[],
            &Validators::default(),
            NOW,
        )
        .await
        .unwrap();
    service(&db.store, &cvm).round(NOW).await;

    // Sem a guarda o card mostraria 80% (4 de 5 imóveis a 100%, todos de 1000 m²).
    let by_symbol = db
        .store
        .fundamentals_for_scope(&Scope::One(PortfolioId(user)))
        .await
        .unwrap();
    let Some(prumo::domain::fundamentals::AssetFundamentals::Fund(fund)) = by_symbol.get("FLAG11")
    else {
        panic!("FLAG11: {by_symbol:?}");
    };
    assert_eq!(fund.vacancy.value(), Some(dec!(0.052)));
    assert_eq!(fund.vacancy_reference_date, Some(date!(2026 - 06 - 30)));
    assert_eq!(fund.vacancy_skipped, Some(date!(2026 - 09 - 30)));

    // Pela rota, o card diz qual informe ficou de fora; a linha da seção Imóveis
    // deixa o mesmo trimestre sem número.
    let app = api(&db, "imoveisflag@teste.local");
    let card = get(&app.router, "/api/v1/fundamentals").await;
    let entry = find(&card.body["assets"], "symbol", "FLAG11");
    assert_eq!(
        entry["fund"]["vacancy"],
        json!({"value": 0.052, "gap": null})
    );
    assert_eq!(entry["fund"]["vacancy_reference_date"], "2026-06-30");
    assert_eq!(entry["fund"]["vacancy_skipped"], "2026-09-30");
    let line = get(&app.router, "/api/v1/funds/FLAG11/properties").await;
    let history = line.body["vacancy_history"].as_array().unwrap();
    assert_eq!(history[0]["reference_date"], "2026-06-30");
    assert_eq!(history[0]["vacancy"]["value"], 0.052);
    assert_eq!(history[1]["reference_date"], "2026-09-30");
    assert_eq!(history[1]["vacancy"]["gap"], "implausible");
}
