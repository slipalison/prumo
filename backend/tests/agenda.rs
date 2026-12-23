//! Agenda contra uma CVM e um Fundos.NET falsos (wiremock, arquivos no formato
//! real) e um Postgres de verdade: a rodada que lê só o que é da carteira, o
//! GET condicional, a fonte fora do ar, a rota com os proventos, o fora do
//! padrão, os documentos e os dias sem pregão, e o selo da Renda. E as fontes da
//! tela do movimento: o IPE de toda a bolsa, que não muda a Agenda de ninguém, e os
//! documentos do FII cuja página alguém abriu.
//!
//! Companhias, fundos, códigos CVM, CNPJs e valores são FICTÍCIOS.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Write;
use std::sync::Arc;
use std::time::Duration as StdDuration;

use axum::http::StatusCode;
use common::*;
use prumo::agenda::fundos_net::FundosNet;
use prumo::agenda::AgendaService;
use prumo::domain::agenda::disclosure::{disclosure, Disclosure};
use prumo::domain::agenda::DocumentCategory;
use prumo::domain::fundamentals::FundReport;
use prumo::domain::income::today_in_brazil;
use prumo::fundamentals::b3::IssuerInfo;
use prumo::fundamentals::download::Validators;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const COMPANY: i32 = 99_901;
const FUND_CNPJ: &str = "11.111.111/0001-11";

fn today() -> Date {
    today_in_brazil(OffsetDateTime::now_utc())
}

fn days(n: i64) -> Date {
    today().saturating_add(Duration::days(n))
}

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

/// O IPE do ano de hoje: um fato relevante da companhia da carteira, uma ata
/// que a Agenda não guarda e um fato de outra companhia.
fn ipe(year: i32) -> Vec<u8> {
    let header = "CNPJ_Companhia;Nome_Companhia;Codigo_CVM;Data_Referencia;Categoria;Tipo;Especie;Assunto;Data_Entrega;Tipo_Apresentacao;Protocolo_Entrega;Versao;Link_Download";
    let link = |seq: u32| {
        format!("https://www.rad.cvm.gov.br/ENET/frmDownloadDocumento.aspx?Tela=ext&descTipo=IPE&CodigoInstituicao=1&numProtocolo=8{seq}&numSequencia={seq}&numVersao=1")
    };
    let day = today();
    let rows = [
        format!("00.000.000/0001-00;CIA FICTICIA SA;{COMPANY};{day};Fato Relevante;;;Aquisição fictícia;{day};AP - Apresentação;X;1;{}", link(501)),
        format!("00.000.000/0001-00;CIA FICTICIA SA;{COMPANY};{day};Reunião da Administração;;Ata;Ata fictícia;{day};AP - Apresentação;X;1;{}", link(502)),
        format!("00.000.000/0002-00;OUTRA FICTICIA SA;99902;{day};Fato Relevante;;;De outra;{day};AP - Apresentação;X;1;{}", link(503)),
    ];
    let csv = std::iter::once(header.to_owned())
        .chain(rows)
        .collect::<Vec<_>>()
        .join("\n");
    zip(&[(format!("ipe_cia_aberta_{year}.csv"), csv)])
}

/// O ITR do ano de hoje: o índice (a entrega) e uma demonstração que a Agenda
/// não lê.
fn itr(year: i32) -> Vec<u8> {
    let index = [
        "CNPJ_CIA;DT_REFER;VERSAO;DENOM_CIA;CD_CVM;CATEG_DOC;ID_DOC;DT_RECEB;LINK_DOC".to_owned(),
        format!("00.000.000/0001-00;{};1;CIA FICTICIA SA;0{COMPANY};ITR;7;{};http://www.rad.cvm.gov.br/ENETCONSULTA/frmDownloadDocumento.aspx?CodigoInstituicao=1&NumeroSequencialDocumento=7", days(-40), days(-1)),
    ]
    .join("\n");
    zip(&[
        (format!("itr_cia_aberta_{year}.csv"), index),
        (
            format!("itr_cia_aberta_DRE_con_{year}.csv"),
            "x".repeat(4096),
        ),
    ])
}

/// A consulta do Fundos.NET de um fundo fictício.
fn listing() -> String {
    let day = today();
    let br = format!(
        "{:02}/{:02}/{}",
        day.day(),
        u8::from(day.month()),
        day.year()
    );
    json!({
        "draw": 1, "recordsFiltered": 2, "recordsTotal": 2,
        "data": [
            {"id": 7_000_001, "categoriaDocumento": "Fato Relevante", "tipoDocumento": "",
             "especieDocumento": "", "dataEntrega": format!("{br} 18:00"), "dataReferencia": br,
             "situacaoDocumento": "A", "versao": 1},
            {"id": 7_000_002, "categoriaDocumento": "Aviso aos Cotistas - Estruturado",
             "tipoDocumento": "Rendimentos e Amortizações", "especieDocumento": "",
             "dataEntrega": format!("{br} 18:00"), "dataReferencia": br,
             "situacaoDocumento": "A", "versao": 1}
        ]
    })
    .to_string()
}

struct Sources {
    server: MockServer,
}

impl Sources {
    async fn start() -> Self {
        let server = MockServer::start().await;
        let year = today().year();
        Mock::given(method("GET"))
            .and(path(format!(
                "/dados/CIA_ABERTA/DOC/IPE/DADOS/ipe_cia_aberta_{year}.zip"
            )))
            .and(header("if-none-match", "\"ipe\""))
            .respond_with(ResponseTemplate::new(304))
            .with_priority(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!(
                "/dados/CIA_ABERTA/DOC/IPE/DADOS/ipe_cia_aberta_{year}.zip"
            )))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("etag", "\"ipe\"")
                    .set_body_bytes(ipe(year)),
            )
            .with_priority(2)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!(
                "/dados/CIA_ABERTA/DOC/ITR/DADOS/itr_cia_aberta_{year}.zip"
            )))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("etag", "\"itr\"")
                    .set_body_bytes(itr(year)),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/fnet/publico/pesquisarGerenciadorDocumentosDados"))
            .and(query_param("cnpjFundo", "11111111000111"))
            .respond_with(ResponseTemplate::new(200).set_body_string(listing()))
            .mount(&server)
            .await;
        // O resto (o ano anterior, a DFP do ano) ainda não existe.
        Sources { server }
    }

    fn service(&self, store: &prumo::store::Store) -> AgendaService {
        let http = reqwest::Client::new();
        AgendaService::new(
            store.clone(),
            http.clone(),
            Arc::new(FundosNet::with_base(http, &self.server.uri())),
        )
        .with_base(&self.server.uri())
        .with_pause(StdDuration::ZERO)
    }

    async fn hits(&self, route: &str) -> usize {
        self.server
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .filter(|r| r.url.path() == route)
            .count()
    }
}

struct Person {
    app: TestApp,
    user: Uuid,
    _dir: tempfile_dir::Dir,
}

async fn person(db: &Database, email: &str) -> Person {
    let dir = tempfile_dir::Dir::new();
    let quotes = FakeQuotes::with_market();
    {
        let mut prices = quotes.prices.lock().unwrap();
        prices.insert("FICT3.SA".into(), (dec!(20), "BRL", "Cia Ficticia ON"));
        prices.insert("FUNR11.SA".into(), (dec!(90), "BRL", "Fundo Ficticio FII"));
    }
    let app = app(&db.store, email, quotes, &dir.path());
    let user = db.store.ensure_user(email).await.unwrap();
    Person {
        app,
        user,
        _dir: dir,
    }
}

async fn add_asset(p: &Person, class: &str, symbol: &str, quantity: u32) -> String {
    let reply = post(
        &p.app.router,
        "/api/v1/assets",
        json!({ "asset_class": class, "symbol": symbol, "quantity": quantity }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text);
    reply.body["id"].as_str().unwrap().to_owned()
}

/// O que a tarefa dos fundamentos já deixa no banco: o código CVM da
/// companhia e o CNPJ do fundo.
async fn reference_data(db: &Database) {
    db.store
        .save_issuer_code(
            "FICT",
            &IssuerInfo {
                cvm_code: Some(COMPANY),
                total_shares: Some(dec!(1000000)),
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
    db.store
        .save_fund_reports(
            "fund_monthly:2026",
            &[FundReport {
                cnpj: FUND_CNPJ.to_owned(),
                issuer: "FUNR".to_owned(),
                isin: "BRFUNRCTF000".to_owned(),
                name: "FUNDO FICTICIO FII".to_owned(),
                reference_date: days(-30),
                version: 1,
                net_assets: Some(dec!(1000)),
                shares: Some(dec!(10)),
                total_assets: None,
                liquid_assets: None,
                debts: Default::default(),
            }],
            &Validators::default(),
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
}

/// Doze rendimentos mensais de 0,80 do FII fictício, um anunciado de 0,60
/// (corte de 25%) e um ainda sem data de pagamento.
async fn fund_announcements(db: &Database) {
    let pool = PgPoolOptions::new().connect(&db.url).await.unwrap();
    let insert = |record: Date, rate: Decimal, pay: Option<Date>, approved: Option<Date>| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "insert into b3_cash_announcements
                    (issuer, isin, label, record_date, rate, pay_date, approved_on)
                 values ('FUNR', 'BRFUNRCTF000', 'RENDIMENTO', $1, $2, $3, $4)",
            )
            .bind(record)
            .bind(rate)
            .bind(pay)
            .bind(approved)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    for k in 1..=12 {
        let record = days(-30 * k);
        insert(record, dec!(0.80), Some(record + Duration::days(15)), None).await;
    }
    insert(days(3), dec!(0.60), Some(days(20)), Some(days(-2))).await;
    insert(days(33), dec!(0.80), None, None).await;
    // Um resíduo avulso dez dias depois de um rendimento: abaixo de todos, mas
    // fora do lugar do pagamento do mês. Não é corte.
    insert(days(-20), dec!(0.004), Some(days(-5)), None).await;
    sqlx::query("insert into b3_issuer_fetches (issuer, fetched_at) values ('FUNR', now())")
        .execute(&pool)
        .await
        .unwrap();
}

/// A companhia fictícia: JCP trimestral de 0,15 e dividendo semestral de 0,20
/// nos 12 meses, e uma data com que declara 3 × 0,4128 de dividendo, pago em
/// três parcelas anuais (um aumento extraordinário).
async fn company_announcements(db: &Database) {
    let pool = PgPoolOptions::new().connect(&db.url).await.unwrap();
    let insert =
        |label: &'static str, record: Date, rate: Decimal, pay: Date, approved: Option<Date>| {
            let pool = pool.clone();
            async move {
                sqlx::query(
                    "insert into b3_cash_announcements
                    (issuer, isin, label, record_date, rate, pay_date, approved_on)
                 values ('FICT', 'BRFICTACNOR0', $1, $2, $3, $4, $5)",
                )
                .bind(label)
                .bind(record)
                .bind(rate)
                .bind(pay)
                .bind(approved)
                .execute(&pool)
                .await
                .unwrap();
            }
        };
    for back in [20, 111, 202, 293] {
        let record = days(-back);
        insert(
            "JRS CAP PROPRIO",
            record,
            dec!(0.15),
            record + Duration::days(10),
            None,
        )
        .await;
    }
    for back in [60, 240] {
        let record = days(-back);
        insert(
            "DIVIDENDO",
            record,
            dec!(0.20),
            record + Duration::days(10),
            None,
        )
        .await;
    }
    for pay in [days(30), days(395), days(760)] {
        insert("DIVIDENDO", days(5), dec!(0.4128), pay, Some(days(-1))).await;
    }
    sqlx::query("insert into b3_issuer_fetches (issuer, fetched_at) values ('FICT', now())")
        .execute(&pool)
        .await
        .unwrap();
}

fn of_type<'a>(events: &'a [Value], kind: &str) -> Vec<&'a Value> {
    events.iter().filter(|e| e["type"] == kind).collect()
}

fn symbols(event: &Value) -> Vec<String> {
    event["assets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["symbol"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[tokio::test]
async fn the_agenda_reads_only_the_portfolio_and_shows_it_by_day() {
    let db = database().await;
    let sources = Sources::start().await;
    reference_data(&db).await;
    let ana = person(&db, "agenda-ana@prumo.test").await;
    add_asset(&ana, "br_stocks", "FICT3", 50).await;
    let fund = add_asset(&ana, "br_reits", "FUNR11", 100).await;
    let bia = person(&db, "agenda-bia@prumo.test").await;
    add_asset(&bia, "br_reits", "MXRF11", 10).await;

    // A rodada: o IPE e o ITR do ano, o fundo no Fundos.NET; o ano anterior e
    // a DFP do ano ainda não existem (404).
    let service = sources.service(&db.store);
    let now = OffsetDateTime::now_utc();
    let report = service.round(now).await;
    assert_eq!(report.updated, 2, "{report:?}");
    assert_eq!(report.unchanged, 4, "{report:?}");
    assert_eq!(report.failed, 0, "{report:?}");
    assert_eq!(report.funds_fetched, 1, "{report:?}");
    // Logo depois, nada venceu: nenhum pedido novo.
    let again = service.round(now + Duration::minutes(5)).await;
    assert_eq!(again, prumo::agenda::RoundReport::default());
    let year = today().year();
    let ipe_route = format!("/dados/CIA_ABERTA/DOC/IPE/DADOS/ipe_cia_aberta_{year}.zip");
    assert_eq!(sources.hits(&ipe_route).await, 1);
    // No dia seguinte, o IPE não mudou (304) e o gravado fica.
    let later = service.round(now + Duration::hours(21)).await;
    assert_eq!(later.failed, 0, "{later:?}");
    assert_eq!(sources.hits(&ipe_route).await, 2);

    fund_announcements(&db).await;
    company_announcements(&db).await;
    db.store.regenerate_income_auto(ana.user).await.unwrap();

    let from = days(-60);
    let to = days(60);
    let reply = get(
        &ana.app.router,
        &format!("/api/v1/agenda?from={from}&to={to}"),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    assert_eq!(reply.body["today"], today().to_string());
    assert!(reply.body["calendar_until"].as_i64().unwrap() >= 2027);
    assert!(reply.body["updated"]["cvm_documents"].is_string());
    assert!(reply.body["updated"]["fund_documents"].is_string());
    let events = reply.body["events"].as_array().unwrap().clone();

    // O fato relevante da companhia (a ata e a outra companhia ficam de fora)
    // e o do fundo; o aviso estruturado de rendimento do fundo também fica.
    let facts = of_type(&events, "material_fact");
    assert_eq!(facts.len(), 2, "{facts:?}");
    let company_fact = facts
        .iter()
        .find(|e| symbols(e) == ["FICT3"])
        .expect("fato da companhia");
    assert_eq!(company_fact["document"]["source"], "cvm_ipe");
    assert_eq!(company_fact["document"]["subject"], "Aquisição fictícia");
    assert!(company_fact["document"]["url"]
        .as_str()
        .unwrap()
        .starts_with("https://www.rad.cvm.gov.br/"));
    let fund_fact = facts
        .iter()
        .find(|e| symbols(e) == ["FUNR11"])
        .expect("fato do fundo");
    assert_eq!(fund_fact["document"]["source"], "fundos_net");
    assert!(fund_fact["document"]["url"]
        .as_str()
        .unwrap()
        .starts_with("https://fnet.bmfbovespa.com.br/fnet/publico/exibirDocumento?id=7000001"));
    assert!(of_type(&events, "notice").is_empty());

    // O ITR entregue ontem.
    let results = of_type(&events, "results");
    assert_eq!(results.len(), 1, "{results:?}");
    assert_eq!(results[0]["date"], days(-1).to_string());
    assert_eq!(results[0]["document"]["filing"], "quarterly");
    assert_eq!(
        results[0]["document"]["reference_date"],
        days(-40).to_string()
    );
    assert!(results[0]["document"]["url"]
        .as_str()
        .unwrap()
        .starts_with("https://"));

    // O rendimento de 0,60 é corte (−25%) contra os 0,80 dos 12 meses: um
    // evento no dia do anúncio e a marca na data com e no pagamento.
    let unusual = of_type(&events, "unusual_income");
    assert_eq!(unusual.len(), 2, "{unusual:?}");
    let fund_cut = unusual
        .iter()
        .find(|e| symbols(e) == ["FUNR11"])
        .expect("corte do fundo");
    assert_eq!(fund_cut["date"], days(-2).to_string());
    assert_eq!(fund_cut["unusual"]["direction"], "cut");
    assert_eq!(fund_cut["unusual"]["basis"], "similar");
    assert_eq!(fund_cut["unusual"]["kind"], "reit_income");
    assert_eq!(fund_cut["unusual"]["recent"]["change"], -0.25);
    assert_eq!(fund_cut["unusual"]["recent"]["usual"], 0.8);
    assert!(fund_cut["unusual"]["long"].is_null());
    // O resíduo avulso não vira corte.
    assert!(unusual
        .iter()
        .all(|e| e["unusual"]["record_date"] != days(-20).to_string()));
    // O dividendo extraordinário em três parcelas: um evento, um aumento contra o
    // maior pagamento dos 12 meses.
    let raise = unusual
        .iter()
        .find(|e| symbols(e) == ["FICT3"])
        .expect("aumento da companhia");
    assert_eq!(raise["date"], days(-1).to_string());
    assert_eq!(raise["unusual"]["direction"], "increase");
    assert_eq!(raise["unusual"]["basis"], "largest");
    assert!(raise["unusual"]["kind"].is_null());
    assert_eq!(raise["unusual"]["installments"], 3);
    assert_eq!(raise["unusual"]["per_unit"], 1.2384);
    assert_eq!(raise["unusual"]["recent"]["usual"], 0.2);
    assert_eq!(raise["unusual"]["pay_dates"].as_array().unwrap().len(), 3);
    let payments = of_type(&events, "income_payment");
    let cut_payment = payments
        .iter()
        .find(|e| e["date"] == days(20).to_string())
        .expect("pagamento do corte");
    assert_eq!(cut_payment["income"]["unusual"]["direction"], "cut");
    assert_eq!(cut_payment["income"]["net"], 60.0);
    assert_eq!(cut_payment["income"]["state"], "upcoming");
    let records = of_type(&events, "income_record");
    assert!(records
        .iter()
        .any(|e| e["date"] == days(3).to_string() && e["income"]["unusual"]["direction"] == "cut"));
    // O anúncio sem data de pagamento: só a data com, estimada pelas 100 cotas.
    let undated = records
        .iter()
        .find(|e| e["income"]["state"] == "undated")
        .expect("a definir");
    assert_eq!(undated["date"], days(33).to_string());
    assert_eq!(undated["income"]["net"], 80.0);
    assert!(undated["income"]["pay_date"].is_null());
    // Um mês normal do fundo não é marcado; a parcela do dividendo extraordinário é.
    assert!(payments
        .iter()
        .filter(|e| symbols(e) == ["FUNR11"] && e["date"] != days(20).to_string())
        .all(|e| e["income"]["unusual"].is_null()));
    assert!(payments
        .iter()
        .filter(|e| symbols(e) == ["FICT3"] && e["date"] == days(30).to_string())
        .all(|e| e["income"]["unusual"]["direction"] == "increase"));

    // Os dias sem pregão do período estão lá, sem ativo.
    for closed in of_type(&events, "market_closed") {
        assert!(closed["assets"].as_array().unwrap().is_empty());
        assert!(closed["closure"].is_string());
    }

    // O selo da Renda: o provento a receber fora do padrão.
    let badge = get(&ana.app.router, "/api/v1/agenda/unusual-income").await;
    assert_eq!(badge.status, StatusCode::OK, "{}", badge.text);
    let items = badge.body["items"].as_array().unwrap();
    // Uma linha por data com: as três parcelas do dividendo são um item só.
    assert_eq!(items.len(), 2, "{items:?}");
    let cut = items.iter().find(|i| i["asset_id"] == fund).expect("corte");
    assert_eq!(cut["direction"], "cut");
    assert_eq!(cut["per_unit"], 0.6);
    assert_eq!(cut["installments"], 1);
    assert_eq!(cut["income_ids"].as_array().unwrap().len(), 1);
    let raise = items
        .iter()
        .find(|i| i["asset_id"] != fund)
        .expect("aumento");
    assert_eq!(raise["direction"], "increase");
    assert_eq!(raise["basis"], "largest");
    assert_eq!(raise["installments"], 3);
    assert_eq!(raise["income_ids"].as_array().unwrap().len(), 3);
    let upcoming = get(&ana.app.router, "/api/v1/income?status=upcoming").await;
    let ids: Vec<&Value> = upcoming
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["id"])
        .collect();
    for item in items {
        for id in item["income_ids"].as_array().unwrap() {
            assert!(ids.contains(&id), "{id}");
        }
    }

    // Quem não tem os ativos não vê os documentos deles.
    let other = get(
        &bia.app.router,
        &format!("/api/v1/agenda?from={from}&to={to}"),
    )
    .await;
    assert_eq!(other.status, StatusCode::OK, "{}", other.text);
    let theirs = other.body["events"].as_array().unwrap();
    assert!(
        theirs.iter().all(|e| e["type"] == "market_closed"),
        "{theirs:?}"
    );
    let none = get(&bia.app.router, "/api/v1/agenda/unusual-income").await;
    assert!(none.body["items"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn the_range_is_validated_and_a_source_out_of_service_keeps_the_last_good_data() {
    let db = database().await;
    reference_data(&db).await;
    let ana = person(&db, "agenda-limites@prumo.test").await;
    add_asset(&ana, "br_stocks", "FICT3", 10).await;

    let inverted = get(
        &ana.app.router,
        &format!("/api/v1/agenda?from={}&to={}", days(5), days(1)),
    )
    .await;
    assert_eq!(inverted.status, StatusCode::UNPROCESSABLE_ENTITY);
    let long = get(
        &ana.app.router,
        &format!("/api/v1/agenda?from={}&to={}", days(-300), days(300)),
    )
    .await;
    assert_eq!(long.status, StatusCode::UNPROCESSABLE_ENTITY);
    let unknown = get(&ana.app.router, "/api/v1/agenda?ate=2026-01-01").await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);
    let default = get(&ana.app.router, "/api/v1/agenda").await;
    assert_eq!(default.status, StatusCode::OK, "{}", default.text);
    assert_eq!(default.body["from"], days(-30).to_string());
    assert_eq!(default.body["to"], days(90).to_string());

    // A CVM fora do ar: a falha fica registrada e nada quebra.
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let http = reqwest::Client::new();
    let service = AgendaService::new(
        db.store.clone(),
        http.clone(),
        Arc::new(FundosNet::with_base(http, &server.uri())),
    )
    .with_base(&server.uri())
    .with_pause(StdDuration::ZERO);
    let report = service.round(OffsetDateTime::now_utc()).await;
    assert_eq!(report.failed, 6, "{report:?}");
    assert_eq!(report.updated, 0);
    // Seis horas sem tentar de novo.
    let soon = service
        .round(OffsetDateTime::now_utc() + Duration::hours(1))
        .await;
    assert_eq!(soon.failed, 0, "{soon:?}");
    let still = get(&ana.app.router, "/api/v1/agenda").await;
    assert_eq!(still.status, StatusCode::OK);

    // Desligada, a tarefa não busca nada.
    let off = AgendaService::disabled(db.store.clone());
    assert!(!off.enabled());
    assert_eq!(
        off.round(OffsetDateTime::now_utc()).await,
        prumo::agenda::RoundReport::default()
    );
}

/// Uma linha do IPE: o número do documento, a companhia, a categoria, o tipo, o
/// assunto, a versão e o dia da entrega.
type IpeRow = (
    u32,
    i32,
    &'static str,
    &'static str,
    &'static str,
    i32,
    Date,
);

const FACT: &str = "Fato Relevante";
const NOTICE: &str = "Comunicado ao Mercado";
const DATA: &str = "Dados Econômico-Financeiros";

fn ipe_of(year: i32, rows: &[IpeRow]) -> Vec<u8> {
    let mut csv = "CNPJ_Companhia;Nome_Companhia;Codigo_CVM;Data_Referencia;Categoria;Tipo;Especie;Assunto;Data_Entrega;Tipo_Apresentacao;Protocolo_Entrega;Versao;Link_Download".to_owned();
    for (id, cvm, category, kind, subject, version, day) in rows {
        csv.push_str(&format!("\n00.000.000/0001-00;FICTICIA SA;{cvm};{day};{category};{kind};;{subject};{day};AP - Apresentação;X;{version};https://www.rad.cvm.gov.br/ENET/frmDownloadDocumento.aspx?Tela=ext&numSequencia={id}&numVersao={version}"));
    }
    zip(&[(format!("ipe_cia_aberta_{year}.csv"), csv)])
}

/// A CVM que só tem o IPE do ano, na edição `etag` gerada em `made`: quem pede
/// com a etiqueta dela recebe 304. Troca a edição anterior.
async fn publish(server: &MockServer, etag: &str, made: OffsetDateTime, body: Vec<u8>) {
    server.reset().await;
    let route = ipe_route(today().year());
    Mock::given(method("GET"))
        .and(path(&route))
        .and(header("if-none-match", etag))
        .respond_with(ResponseTemplate::new(304))
        .with_priority(1)
        .mount(server)
        .await;
    let made = made
        .to_offset(time::UtcOffset::UTC)
        .format(&time::macros::format_description!(
            "[weekday repr:short], [day] [month repr:short] [year] [hour]:[minute]:[second] GMT"
        ))
        .unwrap();
    Mock::given(method("GET"))
        .and(path(&route))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("etag", etag)
                .insert_header("last-modified", made.as_str())
                .set_body_bytes(body),
        )
        .with_priority(2)
        .mount(server)
        .await;
}

fn ipe_route(year: i32) -> String {
    format!("/dados/CIA_ABERTA/DOC/IPE/DADOS/ipe_cia_aberta_{year}.zip")
}

/// Uma companhia do universo do mercado, que ninguém tem na carteira.
async fn market_company(db: &Database, issuer: &str, cvm_code: i32) {
    db.store
        .save_market_issuer(
            issuer,
            &prumo::store::market::IssuerFacts {
                venue: "company",
                trading_name: None,
                total_shares: Some(dec!(1000)),
                cvm_code: Some(cvm_code),
                cash: Vec::new(),
                stock: Vec::new(),
            },
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
}

fn cvm_service(db: &Database, server: &MockServer) -> AgendaService {
    let http = reqwest::Client::new();
    AgendaService::new(
        db.store.clone(),
        http.clone(),
        Arc::new(FundosNet::with_base(http, &server.uri())),
    )
    .with_base(&server.uri())
    .with_pause(StdDuration::ZERO)
}

/// O que as telas da Agenda respondem à pessoa, sem a hora das fontes.
async fn agenda_screens(p: &Person) -> [Value; 2] {
    let mut agenda = get(
        &p.app.router,
        &format!("/api/v1/agenda?from={}&to={}", days(-60), days(60)),
    )
    .await;
    assert_eq!(agenda.status, StatusCode::OK, "{}", agenda.text);
    agenda.body["updated"] = Value::Null;
    let unusual = get(&p.app.router, "/api/v1/agenda/unusual-income").await;
    assert_eq!(unusual.status, StatusCode::OK, "{}", unusual.text);
    [agenda.body, unusual.body]
}

fn ids(documents: &[prumo::agenda::cvm::CompanyDocument]) -> Vec<&str> {
    documents.iter().map(|d| d.document_id.as_str()).collect()
}

/// Um dia de entrega dentro do ano corrente: os testes de 1º a 3 de janeiro
/// ficam no próprio dia 1º.
fn this_year(back: i64) -> Date {
    days(-back).max(Date::from_calendar_date(today().year(), time::Month::January, 1).unwrap())
}

const FORT: i32 = 99_902;
const BETA: i32 = 99_903;
const OUTSIDE: i32 = 99_904;

#[tokio::test]
async fn the_ipe_of_the_whole_market_is_stored_and_the_agenda_stays_with_the_portfolio() {
    let db = database().await;
    reference_data(&db).await;
    let ana = person(&db, "agenda-bolsa@prumo.test").await;
    add_asset(&ana, "br_stocks", "FICT3", 50).await;
    let server = MockServer::start().await;
    let (day, before) = (this_year(1), this_year(2));
    let rows: Vec<IpeRow> = vec![
        (601, COMPANY, FACT, "", "Aquisição fictícia", 1, day),
        (
            602,
            COMPANY,
            DATA,
            "Press-release",
            "Resultado do trimestre",
            1,
            day,
        ),
        (603, FORT, FACT, "", "Venda de ativo", 1, day),
        (
            604,
            FORT,
            DATA,
            "Press-release",
            "Resultado do trimestre",
            1,
            before,
        ),
        (
            605,
            FORT,
            DATA,
            "Relatório de Agência de Rating",
            "Nota",
            1,
            day,
        ),
        (
            606,
            BETA,
            NOTICE,
            "Esclarecimentos sobre questionamentos da CVM/B3",
            "Oscilação atípica",
            1,
            day,
        ),
        (607, BETA, FACT, "", "Guidance", 1, before),
        (608, OUTSIDE, FACT, "", "De fora do universo", 1, day),
    ];
    let year = today().year();
    let now = OffsetDateTime::now_utc();
    publish(&server, "\"v1\"", now, ipe_of(year, &rows)).await;
    let service = cvm_service(&db, &server);

    // Só a carteira, como antes: é o que a Agenda tem de continuar mostrando.
    let report = service.round(now).await;
    assert_eq!((report.updated, report.failed), (1, 0), "{report:?}");
    let expected = agenda_screens(&ana).await;
    let shown = of_type(expected[0]["events"].as_array().unwrap(), "material_fact").len();
    assert_eq!(shown, 1);
    assert!(db
        .store
        .company_documents(FORT, before, day)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        db.store.companies_documents_until(&[FORT]).await.unwrap(),
        None
    );

    // O universo do mercado entra: o mesmo arquivo é lido de novo, só para as
    // companhias que faltam.
    market_company(&db, "FORT", FORT).await;
    market_company(&db, "BETA", BETA).await;
    let report = service.round(now + Duration::minutes(5)).await;
    assert_eq!((report.updated, report.failed), (1, 0), "{report:?}");
    assert_eq!(
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.url.path() == ipe_route(year))
            .count(),
        2
    );

    // As telas da pessoa são as mesmas, com o fato e o resultado da companhia
    // dela e das outras já no banco.
    assert_eq!(agenda_screens(&ana).await, expected);

    // De uma companhia: os fatos e a entrega de resultado, do mais novo para o
    // mais velho; o relatório de rating não é resultado.
    let fort = db.store.company_documents(FORT, before, day).await.unwrap();
    assert_eq!(
        ids(&fort),
        if day == before {
            ["604", "603"]
        } else {
            ["603", "604"]
        }
    );
    let result = fort.iter().find(|d| d.document_id == "604").unwrap();
    assert_eq!(result.document.title.as_deref(), Some("Press-release"));
    assert_eq!(disclosure(&result.document), Disclosure::Results);
    let fact = fort.iter().find(|d| d.document_id == "603").unwrap();
    assert_eq!(disclosure(&fact.document), Disclosure::Fact);
    // O da carteira também tem o resultado aqui, e a Agenda não o mostra.
    let held = db
        .store
        .company_documents(COMPANY, before, day)
        .await
        .unwrap();
    assert_eq!(ids(&held), ["602", "601"]);

    // De um setor: só as categorias pedidas, os mais novos até o limite.
    let sector = [FORT, BETA];
    let facts = [DocumentCategory::MaterialFact, DocumentCategory::Results];
    let all = db
        .store
        .sector_documents(&sector, &facts, before, day, 50)
        .await
        .unwrap();
    let mut found = ids(&all);
    found.sort_unstable();
    assert_eq!(found, ["603", "604", "607"]);
    let newest = db
        .store
        .sector_documents(&sector, &facts, before, day, 1)
        .await
        .unwrap();
    assert_eq!(newest, all[..1]);
    assert!(db
        .store
        .sector_documents(&[], &facts, before, day, 50)
        .await
        .unwrap()
        .is_empty());
    assert!(db
        .store
        .sector_documents(&sector, &[], before, day, 50)
        .await
        .unwrap()
        .is_empty());
    // O esclarecimento pedido pela B3 se distingue do fato.
    let notices = db
        .store
        .sector_documents(&sector, &[DocumentCategory::MarketNotice], before, day, 50)
        .await
        .unwrap();
    assert_eq!(ids(&notices), ["606"]);
    assert_eq!(disclosure(&notices[0].document), Disclosure::Clarification);

    // De fora do universo, nada.
    assert!(db
        .store
        .company_documents(OUTSIDE, before, day)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        db.store
            .companies_documents_until(&[OUTSIDE])
            .await
            .unwrap(),
        None
    );
    // Gerado agora: o arquivo cobre até ontem, ou até a entrega mais nova.
    assert_eq!(
        db.store.companies_documents_until(&[FORT]).await.unwrap(),
        Some(day.min(days(-1)))
    );
}

#[tokio::test]
async fn a_republished_ipe_changes_only_what_changed_and_an_old_reader_is_read_again() {
    let db = database().await;
    let server = MockServer::start().await;
    market_company(&db, "FORT", FORT).await;
    market_company(&db, "BETA", BETA).await;
    let ana = person(&db, "agenda-edicoes@prumo.test").await;
    add_asset(&ana, "br_reits", "MXRF11", 1).await;
    let year = today().year();
    let day = this_year(1);
    let now = OffsetDateTime::now_utc();
    let first: Vec<IpeRow> = vec![
        (701, FORT, FACT, "", "Primeiro", 1, day),
        (702, FORT, FACT, "", "Vai sair do arquivo", 1, day),
        (
            703,
            BETA,
            DATA,
            "Press-release",
            "Vai sair do arquivo",
            1,
            day,
        ),
        (704, BETA, FACT, "", "Assunto velho", 1, day),
    ];
    publish(&server, "\"v1\"", now, ipe_of(year, &first)).await;
    let service = cvm_service(&db, &server);
    assert_eq!(service.round(now).await.updated, 1);
    let pool = PgPoolOptions::new().connect(&db.url).await.unwrap();
    let stamps = || async {
        sqlx::query_as::<_, (String, OffsetDateTime)>(
            "select document_id, updated_at from corporate_documents
             union all select document_id, updated_at from corporate_results order by 1",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let original = stamps().await;
    assert_eq!(original.len(), 4);

    // Um dia depois, a mesma edição: 304, e nada é tocado.
    let next = now + Duration::hours(21);
    let same = service.round(next).await;
    assert_eq!((same.updated, same.failed), (0, 0), "{same:?}");
    assert_eq!(stamps().await, original);

    // A edição da semana: um documento novo, um assunto corrigido e dois a menos.
    let second: Vec<IpeRow> = vec![
        (701, FORT, FACT, "", "Primeiro", 1, day),
        (704, BETA, FACT, "", "Assunto novo", 1, day),
        (705, BETA, FACT, "", "Chegou depois", 1, day),
    ];
    publish(&server, "\"v2\"", now, ipe_of(year, &second)).await;
    let week = now + Duration::days(7);
    assert_eq!(service.round(week).await.updated, 1);
    let changed = stamps().await;
    let kept: Vec<&str> = changed.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(kept, ["701", "704", "705"]);
    // O que não mudou não foi regravado.
    assert_eq!(changed[0], original[0]);
    assert!(changed[1].1 > original[3].1);
    let beta = db.store.company_documents(BETA, day, day).await.unwrap();
    assert_eq!(beta[1].document.subject.as_deref(), Some("Assunto novo"));

    // O arquivo que a versão anterior do app leu (só os documentos da Agenda, sem
    // a versão do leitor) é lido de novo, sem esperar a CVM republicar.
    sqlx::query(
        "update cvm_sources set reader_version = 0, covered_until = null where source = $1",
    )
    .bind(format!("documents:{year}"))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        db.store.companies_documents_until(&[FORT]).await.unwrap(),
        None
    );
    let soon = week + Duration::minutes(5);
    assert_eq!(service.round(soon).await.updated, 1);
    assert!(db
        .store
        .companies_documents_until(&[FORT])
        .await
        .unwrap()
        .is_some());
    // E só uma vez.
    let again = service.round(soon + Duration::minutes(5)).await;
    assert_eq!(again, prumo::agenda::RoundReport::default());

    // O que ficou velho sai das duas tabelas.
    assert_eq!(
        db.store.prune_corporate_documents(days(1)).await.unwrap(),
        3
    );
}

/// Abre as notícias da página de um papel.
async fn open_page(router: &axum::Router, symbol: &str) {
    let page = get(
        router,
        &format!("/api/v1/market/assets/{symbol}/movement/news"),
    )
    .await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
}

#[tokio::test]
async fn opening_the_page_of_a_fund_nobody_holds_fetches_its_documents_once_a_day() {
    let db = database().await;
    let sources = Sources::start().await;
    reference_data(&db).await;
    let pool = PgPoolOptions::new().connect(&db.url).await.unwrap();
    for (symbol, kind, issuer) in [("FUNR11", "fund", "FUNR"), ("FICT3", "stock", "FICT")] {
        sqlx::query(
            "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, sessions, computed_at)
             values ($1, $2, $3, 'BR' || $1, 'Papel Ficticio', 10, current_date, 30, now())",
        )
        .bind(symbol)
        .bind(kind)
        .bind(issuer)
        .execute(&pool)
        .await
        .unwrap();
    }
    let ana = person(&db, "agenda-pagina@prumo.test").await;
    let route = "/fnet/publico/pesquisarGerenciadorDocumentosDados";
    let now = OffsetDateTime::now_utc();
    // Duas réplicas, com o mesmo banco.
    let replicas = [(); 2].map(|()| Arc::new(sources.service(&db.store)));
    let routers = replicas.clone().map(|service| {
        prumo::http::public_router(ana.app.state.clone().with_agenda_service(service), "static")
    });

    // A ação não pede nada: o IPE já tem os documentos dela.
    open_page(&routers[0], "FICT3").await;
    assert_eq!(
        replicas[0].asked_round(now).await,
        prumo::agenda::RoundReport::default()
    );
    // O FII pede, e a página não espera a fonte: nada foi buscado ainda.
    for router in &routers {
        open_page(router, "FUNR11").await;
        open_page(router, "FUNR11").await;
    }
    assert_eq!(sources.hits(route).await, 0);
    assert_eq!(replicas[0].asked_round(now).await.funds_fetched, 1);
    // A outra réplica acha a busca feita, e a página aberta de novo também.
    assert_eq!(replicas[1].asked_round(now).await.funds_fetched, 0);
    open_page(&routers[0], "FUNR11").await;
    assert_eq!(
        replicas[0]
            .asked_round(now + Duration::hours(1))
            .await
            .funds_fetched,
        0
    );
    assert_eq!(sources.hits(route).await, 1);

    let cnpj = db
        .store
        .agenda_fund_cnpjs(&["FUNR".to_owned()])
        .await
        .unwrap()["FUNR"]
        .clone();
    let stored = db
        .store
        .agenda_documents(&[], std::slice::from_ref(&cnpj), days(-1), today())
        .await
        .unwrap();
    assert_eq!(stored.len(), 1);
    // A pessoa não tem o fundo: a Agenda dela não o mostra.
    let agenda = agenda_screens(&ana).await;
    assert!(of_type(agenda[0]["events"].as_array().unwrap(), "material_fact").is_empty());

    // Um dia depois, o pedido busca de novo.
    replicas[0].ask_fund("FUNR");
    assert_eq!(
        replicas[0]
            .asked_round(now + Duration::hours(21))
            .await
            .funds_fetched,
        1
    );
    assert_eq!(sources.hits(route).await, 2);
}

/// A tarefa acorda com o pedido da página, sem esperar a rodada de hora em hora.
#[tokio::test]
async fn the_task_wakes_up_for_a_fund_the_page_asked() {
    let db = database().await;
    let sources = Sources::start().await;
    reference_data(&db).await;
    let service = Arc::new(sources.service(&db.store));
    let task = Arc::clone(&service).spawn(StdDuration::from_secs(3600));
    service.ask_fund("FUNR");
    let route = "/fnet/publico/pesquisarGerenciadorDocumentosDados";
    let fetched = async {
        while sources.hits(route).await == 0 {
            tokio::time::sleep(StdDuration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(StdDuration::from_secs(20), fetched)
        .await
        .expect("a tarefa não buscou o fundo pedido");
    task.abort();
    // Desligada, a página não pede nada.
    let off = AgendaService::disabled(db.store.clone());
    off.ask_fund("FUNR");
    assert_eq!(
        off.asked_round(OffsetDateTime::now_utc()).await,
        prumo::agenda::RoundReport::default()
    );
}
