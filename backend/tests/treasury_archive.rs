//! A carga do histórico inteiro do Tesouro Direto (`treasury_history`, para a
//! simulação) contra um Postgres de verdade e o CSV num servidor de mentira:
//! o recorte do arquivo real (`tests/data/precotaxatesourodireto_amostra.csv`,
//! com títulos vencidos em 2008, 2020 e 2021), o GET condicional, a carga
//! repetida sem escrever nada, a retomada depois de uma carga interrompida, a
//! falha sem marca de completa e a vez entre as réplicas.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use prumo::domain::asset_class::Market;
use prumo::domain::history_archive::{Coverage, TreasuryDay, TreasuryRow};
use prumo::domain::treasury::{Bond, BondKind};
use prumo::history::on_demand::{EnsureError, Fetch, OnDemandHistory};
use prumo::history::DisabledHistory;
use prumo::store::history_archive::{DailySource, SeriesUnit};
use prumo::treasury::archive::{ArchiveReport, TreasuryArchive, LOCK_KEY};
use prumo::treasury::{TransparenteFeed, KNOWN_CSV_PATH};
use rust_decimal_macros::dec;
use std::sync::Arc;
use time::macros::{date, datetime};
use time::Duration;
use wiremock::matchers::{header, header_exists, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SAMPLE: &str = include_str!("data/precotaxatesourodireto_amostra.csv");
const ETAG: &str = "\"1797243675.53-14778636\"";
const MODIFIED: &str = "Fri, 11 Dec 2026 10:01:15 GMT";

fn csv(body: &str, etag: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/csv")
        .insert_header("etag", etag)
        .insert_header("last-modified", MODIFIED)
        .set_body_string(body)
}

/// O servidor sem o `package_show` (o CKAN fora do ar): o caminho conhecido
/// do CSV vale.
async fn archive(db: &Database, server: &MockServer, batch: usize) -> TreasuryArchive {
    TreasuryArchive::new(
        db.store.clone(),
        TransparenteFeed::with_base(reqwest::Client::new(), &format!("{}/", server.uri())),
    )
    .with_batch(batch)
}

#[tokio::test]
async fn the_whole_csv_is_kept_with_matured_bonds_and_reloaded_only_when_it_changes() {
    let db = database().await;
    let server = MockServer::start().await;
    let now = datetime!(2026-12-14 12:00 UTC);
    let on_demand = OnDemandHistory::new(db.store.clone(), Arc::new(DisabledHistory));

    // Antes da carga, o título não tem série e a busca diz por quê.
    assert!(matches!(
        on_demand
            .ensure_history_at(
                Market::Treasury,
                "TD-PRE-20270101",
                date!(2005 - 01 - 01),
                now
            )
            .await,
        Err(EnsureError::TreasuryNotLoaded)
    ));

    // Fonte fora do ar: erro, nada gravado, nenhuma marca.
    let down = Mock::given(method("GET"))
        .and(path(KNOWN_CSV_PATH))
        .respond_with(ResponseTemplate::new(503))
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    let job = archive(&db, &server, 5).await;
    assert!(job.load(now).await.is_err());
    assert_eq!(db.store.treasury_history_load().await.unwrap(), None);
    drop(down);

    // Página de erro no lugar do CSV: erro de formato, nenhuma marca.
    let html = Mock::given(method("GET"))
        .and(path(KNOWN_CSV_PATH))
        .respond_with(csv("<html>manutencao</html>\n", ETAG))
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    assert!(job.load(now).await.is_err());
    assert_eq!(db.store.treasury_history_load().await.unwrap(), None);
    drop(html);

    // A carga: lotes de 5 linhas, as 27 do recorte.
    let first = Mock::given(method("GET"))
        .and(path(KNOWN_CSV_PATH))
        .respond_with(csv(SAMPLE, ETAG))
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    let Some(ArchiveReport::Loaded { summary, written }) =
        job.run_if_stale(now, Duration::hours(20)).await.unwrap()
    else {
        panic!("a primeira rodada carrega");
    };
    drop(first);
    assert_eq!(written, 27);
    assert_eq!(
        (summary.rows, summary.bonds, summary.unreadable),
        (27, 15, 0)
    );
    assert_eq!(
        (summary.first, summary.last),
        (date!(2004 - 12 - 31), date!(2026 - 11 - 19))
    );
    let load = db.store.treasury_history_load().await.unwrap().unwrap();
    assert_eq!(load.file.etag.as_deref(), Some(ETAG));
    assert_eq!(load.file.last_modified.as_deref(), Some(MODIFIED));
    assert_eq!((load.loaded_at, load.checked_at), (Some(now), now));
    assert_eq!((load.bonds, load.rows), (Some(15), Some(27)));

    // Os 15 títulos, inclusive os três vencidos.
    let all = db.store.treasury_archive().await.unwrap();
    assert_eq!(all.len(), 15);
    let matured = all
        .iter()
        .find(|(symbol, _)| symbol == "TD-PREJS-20080101")
        .unwrap();
    assert_eq!(
        matured.1,
        Coverage {
            first: date!(2004 - 12 - 31),
            last: date!(2004 - 12 - 31),
            days: 1
        }
    );
    assert_eq!(
        db.store
            .treasury_days(
                "TD-PREJS-20080101",
                date!(2004 - 01 - 01),
                date!(2026 - 12 - 31)
            )
            .await
            .unwrap(),
        vec![TreasuryDay {
            date: date!(2004 - 12 - 31),
            buy_rate: Some(dec!(17.14)),
            sell_rate: Some(dec!(17.24)),
            buy_price: Some(dec!(849.02)),
            sell_price: Some(dec!(847.13)),
            base_price: Some(dec!(895.37)),
        }]
    );
    // No dia do vencimento não há compra nem resgate pelo PU da manhã: os
    // preços ficam nulos, a taxa e o PU base ficam.
    let last_day = db
        .store
        .treasury_days(
            "TD-IGPMJS-20210401",
            date!(2021 - 03 - 31),
            date!(2021 - 03 - 31),
        )
        .await
        .unwrap();
    assert_eq!(last_day[0].sell_price, None);
    assert_eq!(last_day[0].buy_price, None);
    assert_eq!(last_day[0].sell_rate, Some(dec!(5.08)));
    assert_eq!(last_day[0].base_price, Some(dec!(5663.84)));

    // A leitura da simulação: o preço de resgate, em reais.
    let selic = Bond::new(BondKind::Selic, date!(2029 - 03 - 01));
    let series = db
        .store
        .daily_series(
            &DailySource::Treasury(selic),
            date!(2026 - 11 - 01),
            date!(2026 - 11 - 30),
        )
        .await
        .unwrap();
    assert_eq!(
        series.unit,
        SeriesUnit::Price {
            currency: Some("BRL".into())
        }
    );
    assert_eq!(
        series.points,
        vec![
            (date!(2026 - 11 - 18), dec!(20295.34)),
            (date!(2026 - 11 - 19), dec!(20305.65)),
        ]
    );
    assert_eq!(series.coverage.unwrap().days, 2);

    // A busca do título agora responde pelo guardado, sem rede; o vencido
    // também; o que o arquivo não tem é desconhecido.
    let found = on_demand
        .ensure_history_at(
            Market::Treasury,
            "td-prejs-20080101",
            date!(2004 - 01 - 01),
            now,
        )
        .await
        .unwrap();
    assert_eq!(found.series_symbol, "TD-PREJS-20080101");
    assert_eq!(found.currency.as_deref(), Some("BRL"));
    assert_eq!(found.fetch, Fetch::Cached);
    assert_eq!(found.coverage.unwrap().first, date!(2004 - 12 - 31));
    for unknown in ["TD-PRE-20990101", "TD-XYZ-20300101"] {
        assert!(matches!(
            on_demand
                .ensure_history_at(Market::Treasury, unknown, date!(2005 - 01 - 01), now)
                .await,
            Err(EnsureError::UnknownSymbol(_))
        ));
    }

    // Em dia: a rodada seguinte nem vai à fonte.
    assert_eq!(
        job.run_if_stale(now, Duration::hours(20)).await.unwrap(),
        None
    );

    // Um dia depois, o arquivo igual: pedido condicional, 304, só a olhada
    // fica marcada.
    let later = now + Duration::days(1);
    let same = Mock::given(method("GET"))
        .and(path(KNOWN_CSV_PATH))
        .and(header("if-none-match", ETAG))
        .and(header_exists("if-modified-since"))
        .respond_with(ResponseTemplate::new(304))
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    assert_eq!(
        job.run_if_stale(later, Duration::hours(20)).await.unwrap(),
        Some(ArchiveReport::Unchanged)
    );
    drop(same);
    // A data vai como veio (com vírgula: o matcher do wiremock separa por
    // vírgula, então a conferência é aqui).
    let requests = server.received_requests().await.unwrap();
    let conditional = requests
        .iter()
        .rev()
        .find(|r| r.url.path() == KNOWN_CSV_PATH)
        .unwrap();
    assert_eq!(
        conditional
            .headers
            .get("if-modified-since")
            .unwrap()
            .to_str()
            .unwrap(),
        MODIFIED
    );
    let load = db.store.treasury_history_load().await.unwrap().unwrap();
    assert_eq!((load.loaded_at, load.checked_at), (Some(now), later));

    // Outra réplica com a vez: esta pula.
    let held = db.store.try_job_lock(LOCK_KEY).await.unwrap().unwrap();
    let much_later = later + Duration::days(2);
    assert_eq!(
        job.run_if_stale(much_later, Duration::hours(20))
            .await
            .unwrap(),
        None
    );
    held.release().await;

    // Arquivo novo (outra marca) com as mesmas linhas: lido inteiro, nada
    // reescrito.
    let again = Mock::given(method("GET"))
        .and(path(KNOWN_CSV_PATH))
        .respond_with(csv(SAMPLE, "\"novo\""))
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    let Some(ArchiveReport::Loaded { written, summary }) = job
        .run_if_stale(much_later, Duration::hours(20))
        .await
        .unwrap()
    else {
        panic!("o arquivo mudou");
    };
    drop(again);
    assert_eq!((written, summary.rows), (0, 27));
    assert_eq!(
        db.store
            .treasury_history_load()
            .await
            .unwrap()
            .unwrap()
            .file
            .etag
            .as_deref(),
        Some("\"novo\"")
    );
}

/// A carga que parou no meio deixa o que gravou e não marca a carga como
/// completa; a seguinte completa sem duplicar nada e corrige o que a fonte
/// mudou.
#[tokio::test]
async fn an_interrupted_load_is_resumed_by_the_next_one() {
    let db = database().await;
    let server = MockServer::start().await;
    let now = datetime!(2026-12-14 12:00 UTC);
    // A primeira carga gravou alguns lotes e caiu: uma linha certa, uma com o
    // preço que a fonte corrigiu depois.
    let stale = TreasuryRow {
        symbol: "TD-SELIC-20310301".into(),
        day: TreasuryDay {
            date: date!(2026 - 11 - 19),
            buy_rate: Some(dec!(0.11)),
            sell_rate: Some(dec!(0.12)),
            buy_price: Some(dec!(20251.92)),
            sell_price: Some(dec!(20200)),
            base_price: Some(dec!(20232.91)),
        },
    };
    let right = TreasuryRow {
        symbol: "TD-SELIC-20290301".into(),
        day: TreasuryDay {
            date: date!(2026 - 11 - 19),
            buy_rate: Some(dec!(0.05)),
            sell_rate: Some(dec!(0.06)),
            buy_price: Some(dec!(20320.65)),
            sell_price: Some(dec!(20305.65)),
            base_price: Some(dec!(20305.65)),
        },
    };
    assert_eq!(
        db.store
            .upsert_treasury_history(&[stale, right.clone()])
            .await
            .unwrap(),
        2
    );
    // Gravar de novo a mesma linha não escreve nada.
    assert_eq!(db.store.upsert_treasury_history(&[right]).await.unwrap(), 0);
    assert_eq!(db.store.upsert_treasury_history(&[]).await.unwrap(), 0);
    db.store.touch_treasury_history_load(now).await.unwrap();
    let load = db.store.treasury_history_load().await.unwrap().unwrap();
    assert_eq!(load.loaded_at, None);
    assert_eq!(load.file.etag, None);

    // A seguinte: o pedido sem condição (não houve carga completa), as 25
    // linhas que faltavam e a corrigida.
    Mock::given(method("GET"))
        .and(path(KNOWN_CSV_PATH))
        .respond_with(csv(SAMPLE, ETAG))
        .expect(1)
        .mount(&server)
        .await;
    let job = archive(&db, &server, 1).await;
    let ArchiveReport::Loaded { written, summary } = job.load(now).await.unwrap() else {
        panic!("carrega");
    };
    assert_eq!((written, summary.rows), (26, 27));
    let fixed = db
        .store
        .treasury_days(
            "TD-SELIC-20310301",
            date!(2026 - 11 - 19),
            date!(2026 - 11 - 19),
        )
        .await
        .unwrap();
    assert_eq!(fixed[0].sell_price, Some(dec!(20232.91)));
    let requests = server.received_requests().await.unwrap();
    let download = requests
        .iter()
        .find(|r| r.url.path() == KNOWN_CSV_PATH)
        .unwrap();
    assert!(download.headers.get("if-none-match").is_none());
}
