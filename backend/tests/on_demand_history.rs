//! A busca sob demanda do histórico de um símbolo dos EUA ou cripto
//! (`OnDemandHistory::ensure_history`) e a leitura da simulação
//! (`Store::daily_series`) contra um Postgres de verdade: o `chart` do Yahoo
//! num servidor de mentira (o recorte real de `MSFT`, ver
//! `tests/fixtures/README.md`) e um provedor falso para os casos de borda
//! (desconhecido, fora do ar, demorado, limite, ponta). Carteira fictícia.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use async_trait::async_trait;
use common::*;
use prumo::domain::asset_class::Market;
use prumo::domain::portfolio::PortfolioId;
use prumo::domain::tax::abroad::Ptax;
use prumo::history::on_demand::{EnsureError, Fetch, OnDemandHistory};
use prumo::history::{
    Chart, FullChart, HistoryError, HistoryProvider, IndexCode, PublicHistory, Series,
};
use prumo::store::history_archive::{DailySource, SeriesUnit};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use sqlx::PgPool;
use time::macros::{date, datetime};
use time::{Date, Duration, OffsetDateTime};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const MSFT_FULL: &str = include_str!("fixtures/history/yahoo_msft_full.json");
/// Segunda-feira, 19h em Brasília: o pregão de hoje dos EUA ainda não fechou.
const NOW: OffsetDateTime = datetime!(2026-12-14 22:00 UTC);

/// O provedor falso: devolve as respostas na ordem e guarda cada pedido.
#[derive(Default)]
struct FakeYahoo {
    answers: Mutex<VecDeque<Result<FullChart, HistoryError>>>,
    calls: Mutex<Vec<(String, Date, Date)>>,
    delay: StdDuration,
}

impl FakeYahoo {
    fn answer(&self, answer: Result<FullChart, HistoryError>) {
        self.answers.lock().unwrap().push_back(answer);
    }

    fn calls(&self) -> Vec<(String, Date, Date)> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl HistoryProvider for FakeYahoo {
    async fn index(&self, _: IndexCode, _: Date, _: Date) -> Result<Series, HistoryError> {
        Ok(Vec::new())
    }

    async fn closes(&self, _: &str, _: Date, _: Date) -> Result<Series, HistoryError> {
        Ok(Vec::new())
    }

    async fn full_chart(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
    ) -> Result<FullChart, HistoryError> {
        self.calls
            .lock()
            .unwrap()
            .push((symbol.to_owned(), from, to));
        tokio::time::sleep(self.delay).await;
        self.answers
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err(HistoryError::Unavailable("sem resposta".into())))
    }
}

fn chart(closes: &[(Date, Decimal)], dividends: &[(Date, Decimal)]) -> FullChart {
    FullChart {
        chart: Chart {
            closes: closes.to_vec(),
            splits: Vec::new(),
            traded: Vec::new(),
        },
        dividends: dividends.to_vec(),
        currency: Some("USD".into()),
    }
}

fn quick(db: &Database, provider: Arc<dyn HistoryProvider>) -> OnDemandHistory {
    OnDemandHistory::new(db.store.clone(), provider).with_limits(
        StdDuration::from_secs(5),
        StdDuration::ZERO,
        60,
    )
}

/// O símbolo que ninguém tem, pelo cliente de verdade: a primeira busca traz
/// tudo desde o primeiro pregão, a segunda não vai à rede; a leitura da
/// simulação devolve o fechamento real, a moeda e os proventos de todo o
/// histórico.
#[tokio::test]
async fn a_us_symbol_nobody_holds_is_loaded_once_from_its_first_session() {
    let db = database().await;
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v8/finance/chart/MSFT"))
        .and(query_param("events", "split,div"))
        .and(query_param("interval", "1d"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(MSFT_FULL.as_bytes().to_vec(), "application/json"),
        )
        .expect(1)
        .mount(&server)
        .await;
    let yahoo = Arc::new(PublicHistory::with_bases(
        reqwest::Client::new(),
        &server.uri(),
        &server.uri(),
    ));
    let on_demand = quick(&db, yahoo);

    let first = on_demand
        .ensure_history_at(Market::Us, "msft", date!(1990 - 01 - 01), NOW)
        .await
        .unwrap();
    assert_eq!(first.fetch, Fetch::Full);
    assert_eq!(
        (first.symbol.as_str(), first.series_symbol.as_str()),
        ("MSFT", "MSFT")
    );
    assert_eq!(first.currency.as_deref(), Some("USD"));
    let coverage = first.coverage.unwrap();
    assert_eq!(
        (coverage.first, coverage.last, coverage.days),
        (date!(1986 - 03 - 13), date!(2003 - 02 - 21), 9)
    );
    // O pedido foi um só, desde antes de qualquer pregão.
    let requests = server.received_requests().await.unwrap();
    let period1 = requests[0]
        .url
        .query_pairs()
        .find(|(k, _)| k == "period1")
        .unwrap()
        .1
        .parse::<i64>()
        .unwrap();
    assert!(period1 < 0, "{period1}");

    // A segunda, desde qualquer data: o guardado basta, nada vai à rede (o
    // servidor espera um pedido só).
    let second = on_demand
        .ensure_history_at(Market::Us, "MSFT", date!(1900 - 01 - 01), NOW)
        .await
        .unwrap();
    assert_eq!(second.fetch, Fetch::Cached);
    assert_eq!(second.coverage, first.coverage);

    // A leitura: o fechamento real (US$ 48,30 na véspera do desdobro de 2003),
    // em dólar; os eventos e os proventos de todo o histórico.
    let series = db
        .store
        .daily_series(
            &DailySource::Symbol("MSFT".into()),
            date!(2003 - 02 - 13),
            date!(2003 - 02 - 18),
        )
        .await
        .unwrap();
    assert_eq!(
        series.unit,
        SeriesUnit::Price {
            currency: Some("USD".into())
        }
    );
    assert_eq!(
        series.points,
        vec![
            (date!(2003 - 02 - 13), dec!(46.99000168)),
            (date!(2003 - 02 - 14), dec!(48.29999924)),
            (date!(2003 - 02 - 18), dec!(24.95999908)),
        ]
    );
    let splits = db.store.price_splits(&["MSFT".to_owned()]).await.unwrap();
    assert_eq!(splits["MSFT"].len(), 9);
    assert_eq!(
        db.store
            .simulation_dividends("MSFT", date!(1986 - 01 - 01), date!(2026 - 12 - 31))
            .await
            .unwrap(),
        vec![
            (date!(2003 - 02 - 19), dec!(0.08)),
            (date!(2003 - 10 - 15), dec!(0.16))
        ]
    );
    let demand = db.store.price_demand("MSFT").await.unwrap().unwrap();
    assert!(demand.found);
    assert_eq!(demand.first_date, Some(date!(1986 - 03 - 13)));
    assert_eq!(demand.full_at, Some(NOW));
}

/// Os casos de borda, com o provedor falso.
#[tokio::test]
async fn unknown_unavailable_slow_and_limited_answers_are_clear() {
    let db = database().await;
    let fake = Arc::new(FakeYahoo::default());
    let on_demand = quick(&db, fake.clone());

    // Mercados fora da busca: nada vai à rede.
    for market in [Market::B3, Market::Manual, Market::UsTreasury] {
        assert!(matches!(
            on_demand
                .ensure_history_at(market, "XMPL", date!(2020 - 01 - 01), NOW)
                .await,
            Err(EnsureError::Unsupported(m)) if m == market
        ));
    }
    assert!(matches!(
        on_demand
            .ensure_history_at(Market::Us, "  ", date!(2020 - 01 - 01), NOW)
            .await,
        Err(EnsureError::UnknownSymbol(_))
    ));
    assert!(fake.calls().is_empty());

    // Desconhecido: a resposta fica lembrada por um dia.
    fake.answer(Err(HistoryError::NotFound));
    let unknown = on_demand
        .ensure_history_at(Market::Us, "XPTOZ", date!(2020 - 01 - 01), NOW)
        .await
        .unwrap_err();
    assert!(matches!(&unknown, EnsureError::UnknownSymbol(s) if s == "XPTOZ"));
    assert!(unknown
        .user_message()
        .starts_with("Símbolo desconhecido: XPTOZ"));
    assert!(matches!(
        on_demand
            .ensure_history_at(
                Market::Us,
                "XPTOZ",
                date!(2020 - 01 - 01),
                NOW + Duration::hours(23)
            )
            .await,
        Err(EnsureError::UnknownSymbol(_))
    ));
    assert_eq!(fake.calls().len(), 1);
    // Resposta vazia também é desconhecido; depois de um dia pergunta de novo.
    fake.answer(Ok(chart(&[], &[])));
    assert!(matches!(
        on_demand
            .ensure_history_at(
                Market::Us,
                "XPTOZ",
                date!(2020 - 01 - 01),
                NOW + Duration::hours(25)
            )
            .await,
        Err(EnsureError::UnknownSymbol(_))
    ));
    assert_eq!(fake.calls().len(), 2);

    // Fora do ar: o erro diz, nada fica lembrado.
    fake.answer(Err(HistoryError::Unavailable("503".into())));
    let down = on_demand
        .ensure_history_at(Market::Us, "XMPL", date!(2020 - 01 - 01), NOW)
        .await
        .unwrap_err();
    assert!(matches!(down, EnsureError::Unavailable(_)));
    assert!(down.user_message().contains("Yahoo não respondeu"));
    assert_eq!(db.store.price_demand("XMPL").await.unwrap(), None);

    // Demorado: o tempo máximo vence.
    let slow = Arc::new(FakeYahoo {
        delay: StdDuration::from_millis(500),
        ..FakeYahoo::default()
    });
    let impatient = OnDemandHistory::new(db.store.clone(), slow.clone()).with_limits(
        StdDuration::from_millis(100),
        StdDuration::ZERO,
        60,
    );
    assert!(matches!(
        impatient
            .ensure_history_at(Market::Us, "XMPL", date!(2020 - 01 - 01), NOW)
            .await,
        Err(EnsureError::Timeout(_))
    ));

    // O teto do minuto: o segundo pedido espera a vaga.
    let limited_fake = Arc::new(FakeYahoo::default());
    limited_fake.answer(Err(HistoryError::NotFound));
    let limited = OnDemandHistory::new(db.store.clone(), limited_fake.clone()).with_limits(
        StdDuration::from_secs(5),
        StdDuration::ZERO,
        1,
    );
    assert!(limited
        .ensure_history_at(Market::Us, "NOPEA", date!(2020 - 01 - 01), NOW)
        .await
        .is_err());
    let limit = limited
        .ensure_history_at(Market::Us, "NOPEB", date!(2020 - 01 - 01), NOW)
        .await
        .unwrap_err();
    assert!(matches!(limit, EnsureError::RateLimited(s) if (1..=60).contains(&s)));
    assert_eq!(limited_fake.calls().len(), 1);
}

/// Cripto vai como `-USD`; a ponta só depois de seis horas, desde a revisão
/// dos últimos dias; ponta que falha não derruba a leitura; o símbolo que
/// alguém tem marca a série da carteira para refazer.
#[tokio::test]
async fn the_tip_is_asked_later_and_holders_are_marked() {
    let db = database().await;
    let fake = Arc::new(FakeYahoo::default());
    let on_demand = quick(&db, fake.clone());
    let user = db.store.ensure_user("sobdemanda@prumo.test").await.unwrap();
    let pool = PgPool::connect(&db.url).await.unwrap();
    let asset = uuid::Uuid::new_v4();
    sqlx::query(
        "insert into assets (id, user_id, portfolio_id, asset_class, symbol, display_name, quantity, listed_on_b3, tax_instrument)
         values ($1, $2, $2, 'crypto', 'BTC', 'Bitcoin', 0, false, 'unsupported')",
    )
    .bind(asset)
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into transactions (id, user_id, portfolio_id, asset_id, symbol, asset_class, display_name, kind,
                                   trade_date, quantity, unit_price, currency, fx_rate)
         values (gen_random_uuid(), $2, $2, $1, 'BTC', 'crypto', 'Bitcoin', 'buy', '2026-12-01', 1, 100, 'USD', 5)",
    )
    .bind(asset)
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();

    fake.answer(Ok(chart(
        &[
            (date!(2014 - 09 - 17), dec!(457.33)),
            (date!(2014 - 09 - 18), dec!(424.44)),
            (date!(2026 - 12 - 11), dec!(90000)),
        ],
        &[],
    )));
    let full = on_demand
        .ensure_history_at(Market::Crypto, "BTC-USD", date!(2015 - 01 - 01), NOW)
        .await
        .unwrap();
    assert_eq!(full.fetch, Fetch::Full);
    assert_eq!(full.series_symbol, "BTC-USD");
    assert_eq!(full.currency.as_deref(), Some("USD"));
    assert_eq!(fake.calls()[0].0, "BTC-USD");
    assert_eq!(fake.calls()[0].1, date!(1900 - 01 - 01));
    // Entrou passado do ativo de alguém: a série da carteira é refeita.
    let dirty = db
        .store
        .dirty_since(PortfolioId(user))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(dirty.since, date!(2014 - 09 - 17));

    // Antes de seis horas: o guardado.
    let soon = on_demand
        .ensure_history_at(
            Market::Crypto,
            "BTC",
            date!(2015 - 01 - 01),
            NOW + Duration::hours(5),
        )
        .await
        .unwrap();
    assert_eq!(soon.fetch, Fetch::Cached);
    assert_eq!(fake.calls().len(), 1);

    // Depois: a ponta, desde a revisão dos últimos dias.
    let later = NOW + Duration::hours(7);
    fake.answer(Ok(chart(
        &[
            (date!(2026 - 12 - 11), dec!(90000)),
            (date!(2026 - 12 - 12), dec!(91000)),
            (date!(2026 - 12 - 13), dec!(92000)),
        ],
        &[],
    )));
    let tip = on_demand
        .ensure_history_at(Market::Crypto, "BTC", date!(2015 - 01 - 01), later)
        .await
        .unwrap();
    assert_eq!(tip.fetch, Fetch::Tip);
    assert_eq!(fake.calls()[1].1, date!(2026 - 12 - 08));
    assert_eq!(tip.coverage.unwrap().last, date!(2026 - 12 - 13));
    let demand = db.store.price_demand("BTC-USD").await.unwrap().unwrap();
    assert_eq!((demand.fetched_at, demand.full_at), (later, Some(NOW)));
    assert_eq!(demand.currency.as_deref(), Some("USD"));

    // Ponta que falha: vale o guardado.
    let much_later = later + Duration::days(2);
    fake.answer(Err(HistoryError::Unavailable("503".into())));
    let failed = on_demand
        .ensure_history_at(Market::Crypto, "BTC", date!(2015 - 01 - 01), much_later)
        .await
        .unwrap();
    assert_eq!(failed.fetch, Fetch::TipFailed);
    assert_eq!(failed.coverage.unwrap().days, 5);
}

/// A leitura dos índices e do dólar, com a unidade e o que está guardado.
#[tokio::test]
async fn daily_series_reads_indexes_and_the_dollar() {
    let db = database().await;
    db.store
        .upsert_index(
            IndexCode::Cdi,
            &vec![
                (date!(1995 - 01 - 02), dec!(0.157333)),
                (date!(1995 - 01 - 03), dec!(0.157333)),
            ],
        )
        .await
        .unwrap();
    db.store
        .upsert_index(IndexCode::Ipca, &vec![(date!(1995 - 01 - 01), dec!(1.70))])
        .await
        .unwrap();
    db.store
        .upsert_tax_ptax(&[(
            date!(1995 - 01 - 02),
            Ptax {
                buy: dec!(0.8430),
                sell: dec!(0.8450),
            },
        )])
        .await
        .unwrap();

    let cdi = db
        .store
        .daily_series(
            &DailySource::Index(IndexCode::Cdi),
            date!(1995 - 01 - 03),
            date!(1995 - 12 - 31),
        )
        .await
        .unwrap();
    assert_eq!(cdi.unit, SeriesUnit::PercentPerDay);
    assert_eq!(cdi.points, vec![(date!(1995 - 01 - 03), dec!(0.157333))]);
    let coverage = cdi.coverage.unwrap();
    assert_eq!((coverage.first, coverage.days), (date!(1995 - 01 - 02), 2));

    let ipca = db
        .store
        .daily_series(
            &DailySource::Index(IndexCode::Ipca),
            date!(1995 - 01 - 01),
            date!(1995 - 12 - 31),
        )
        .await
        .unwrap();
    assert_eq!(ipca.unit, SeriesUnit::PercentPerMonth);
    assert_eq!(ipca.points, vec![(date!(1995 - 01 - 01), dec!(1.7))]);

    let dollar = db
        .store
        .daily_series(
            &DailySource::UsdBrl,
            date!(1995 - 01 - 01),
            date!(1995 - 01 - 31),
        )
        .await
        .unwrap();
    assert_eq!(dollar.points, vec![(date!(1995 - 01 - 02), dec!(0.8450))]);
    assert_eq!(dollar.coverage.unwrap().first, date!(1995 - 01 - 02));

    // Sem nada guardado: sem cobertura, sem pontos, moeda desconhecida.
    let nothing = db
        .store
        .daily_series(
            &DailySource::Symbol("XMPL".into()),
            date!(2020 - 01 - 01),
            date!(2020 - 12 - 31),
        )
        .await
        .unwrap();
    assert_eq!(nothing.coverage, None);
    assert!(nothing.points.is_empty());
    assert_eq!(nothing.unit, SeriesUnit::Price { currency: None });
    assert_eq!(
        db.store.index_coverage(IndexCode::Ibov).await.unwrap(),
        None
    );
    // O feito de fechamentos cobre o que o símbolo dele cobre.
    assert_eq!(
        db.store.index_coverage(IndexCode::BtcBrl).await.unwrap(),
        None
    );
    // Sem busca sob demanda completa, os proventos vêm da janela da renda.
    assert!(db
        .store
        .simulation_dividends("XMPL", date!(2020 - 01 - 01), date!(2020 - 12 - 31))
        .await
        .unwrap()
        .is_empty());
}
