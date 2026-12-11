//! O retorno no período do Rastreador contra uma B3 falsa, índices falsos e um
//! Postgres de verdade: os índices de referência completados no refazer da
//! tabela.
//!
//! Companhias, fundos, tickers e números são inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use common::market::*;
use common::*;
use prumo::history::{HistoryError, HistoryProvider, IndexCode, Series};
use prumo::market::b3::{IssuerSource, SessionSource};
use prumo::market::MarketService;
use prumo::store::market::IssuerFacts;
use prumo::store::Store;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::{date, datetime};
use time::{Date, OffsetDateTime, Weekday};

/// Segunda, 30/11/2026, 20h30 em Brasília: o pregão do dia já saiu.
const NOW: OffsetDateTime = datetime!(2026-11-30 23:30 UTC);

/// Os índices em memória: um valor por dia útil (pontos crescendo devagar; o
/// CDI a 0,05% ao dia). Guarda cada pedido.
#[derive(Default)]
struct FakeIndexes {
    requests: Mutex<Vec<(IndexCode, Date, Date)>>,
}

impl FakeIndexes {
    fn asked(&self) -> Vec<(IndexCode, Date, Date)> {
        self.requests.lock().unwrap().clone()
    }
}

#[async_trait]
impl HistoryProvider for FakeIndexes {
    async fn index(&self, code: IndexCode, from: Date, to: Date) -> Result<Series, HistoryError> {
        self.requests.lock().unwrap().push((code, from, to));
        let mut out = Series::new();
        let mut day = from;
        let mut level = dec!(1000);
        while day <= to {
            if !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday) {
                let value = if code == IndexCode::Cdi {
                    dec!(0.05)
                } else {
                    level
                };
                out.push((day, value));
                level += Decimal::ONE;
            }
            day = day.next_day().unwrap();
        }
        Ok(out)
    }

    async fn closes(&self, _: &str, _: Date, _: Date) -> Result<Series, HistoryError> {
        Err(HistoryError::NotFound)
    }
}

/// Dois pregões (27 e 30/11) com uma ação e um FII.
fn sources() -> (Arc<FakeSessions>, Arc<FakeIssuers>) {
    let sessions = Arc::new(FakeSessions::default());
    {
        let mut files = sessions.files.lock().unwrap();
        for (day, fort, fake) in [
            (date!(2026 - 11 - 27), 4000, 10000),
            (date!(2026 - 11 - 30), 4200, 9500),
        ] {
            files.insert(
                day,
                Ok(session(
                    day,
                    &[
                        paper("FORT3", "BRFORTACNOR1", fort, 100_000_000),
                        paper("FAKE11", "BRFAKECTF007", fake, 50_000_000),
                    ],
                )),
            );
        }
    }
    let issuers = Arc::new(FakeIssuers::default());
    issuers.facts.lock().unwrap().extend(HashMap::from([
        (
            "FORT".to_owned(),
            IssuerFacts {
                venue: "company",
                trading_name: Some("FORTE".into()),
                total_shares: Some(dec!(100)),
                cvm_code: None,
                cash: Vec::new(),
                stock: Vec::new(),
            },
        ),
        (
            "FAKE".to_owned(),
            IssuerFacts {
                venue: "fund",
                trading_name: Some("FII FAKE".into()),
                total_shares: Some(dec!(10000)),
                cvm_code: None,
                cash: Vec::new(),
                stock: Vec::new(),
            },
        ),
    ]));
    (sessions, issuers)
}

fn service(
    store: &Store,
    sessions: &Arc<FakeSessions>,
    issuers: &Arc<FakeIssuers>,
    indexes: &Arc<FakeIndexes>,
) -> MarketService {
    MarketService::new(
        store.clone(),
        Arc::clone(sessions) as Arc<dyn SessionSource>,
        Arc::clone(issuers) as Arc<dyn IssuerSource>,
    )
    .with_history(Arc::clone(indexes) as Arc<dyn HistoryProvider>)
    .with_pause(Duration::ZERO)
}

/// O refazer da tabela completa os índices do retorno no período e o CDI,
/// desde 420 dias antes de hoje e só até o pregão da tabela (o CDI até o
/// pregão anterior); com tudo guardado, a rodada seguinte não pede nada.
#[tokio::test]
async fn the_screen_refresh_completes_the_return_indexes_up_to_its_session() {
    let db = database().await;
    let (sessions, issuers) = sources();
    let indexes = Arc::new(FakeIndexes::default());
    let report = service(&db.store, &sessions, &issuers, &indexes)
        .round(NOW)
        .await;
    assert_eq!(report.screen_rows, Some(2), "{report:?}");

    let start = date!(2025 - 10 - 06);
    let mut asked = indexes.asked();
    asked.sort();
    assert_eq!(
        asked,
        vec![
            (IndexCode::Cdi, start, date!(2026 - 11 - 27)),
            (IndexCode::Ibov, start, date!(2026 - 11 - 30)),
            (IndexCode::Ifix, start, date!(2026 - 11 - 30)),
            (IndexCode::Smll, start, date!(2026 - 11 - 30)),
            (IndexCode::Idiv, start, date!(2026 - 11 - 30)),
            (IndexCode::Ibxx, start, date!(2026 - 11 - 30)),
        ]
    );
    // O piso caiu numa segunda; a fonte respondeu desde ela.
    for code in [
        IndexCode::Ibov,
        IndexCode::Ifix,
        IndexCode::Smll,
        IndexCode::Idiv,
        IndexCode::Ibxx,
    ] {
        assert_eq!(
            db.store.index_bounds(code).await.unwrap(),
            Some((start, date!(2026 - 11 - 30))),
            "{code:?}"
        );
    }
    assert_eq!(
        db.store.index_bounds(IndexCode::Cdi).await.unwrap(),
        Some((start, date!(2026 - 11 - 27)))
    );

    // Sete horas depois a tabela vence pela idade: refeita, sem pedir índice.
    let later = service(&db.store, &sessions, &issuers, &indexes)
        .round(NOW + time::Duration::hours(7))
        .await;
    assert!(later.screen_rows.is_some(), "{later:?}");
    assert_eq!(indexes.asked().len(), 6);
}

/// Sem as fontes de cotação ligadas (sem `with_history`), a tabela sai do
/// mesmo jeito e nenhum índice é pedido.
#[tokio::test]
async fn without_the_history_the_screen_is_built_without_indexes() {
    let db = database().await;
    let (sessions, issuers) = sources();
    let report = MarketService::new(
        db.store.clone(),
        Arc::clone(&sessions) as Arc<dyn SessionSource>,
        Arc::clone(&issuers) as Arc<dyn IssuerSource>,
    )
    .with_pause(Duration::ZERO)
    .round(NOW)
    .await;
    assert_eq!(report.screen_rows, Some(2), "{report:?}");
    assert_eq!(db.store.index_bounds(IndexCode::Smll).await.unwrap(), None);
}
