//! O movimento dos papéis (docs/movimento.md): a tarefa lê o histórico da B3
//! e grava os últimos 60 pregões. A primeira carga, a volta sem novidade, o
//! pregão novo, o evento descoberto depois e a poda. Papéis e números
//! inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;

use common::movement::*;
use common::*;
use prumo::movement::{MovementReport, MovementService, EVENTS_EVERY, LOCK_KEY};
use prumo::store::movement::read::{CrowdRow, DayRow};
use prumo::store::Store;
use time::macros::{date, datetime};
use time::{Date, OffsetDateTime};

const LAST: Date = date!(2026 - 12 - 18);
const NOW: OffsetDateTime = datetime!(2026-12-18 23:40 UTC);

struct World {
    db: Database,
    exchange: Exchange,
    task: MovementService,
}

impl World {
    async fn new(sessions: usize) -> Self {
        let db = database().await;
        let exchange = Exchange::open(&db.url, LAST, sessions).await;
        let task = MovementService::new(db.store.clone());
        Self { db, exchange, task }
    }

    fn store(&self) -> &Store {
        &self.db.store
    }

    async fn round(&self, now: OffsetDateTime) -> Option<MovementReport> {
        self.task.round(now).await.unwrap()
    }

    async fn days(&self, symbol: &str) -> Vec<DayRow> {
        let paper = self.store().movement_paper(symbol).await.unwrap().unwrap();
        self.store().movement_days(&paper).await.unwrap()
    }

    async fn last(&self, symbol: &str) -> DayRow {
        self.days(symbol).await.pop().unwrap()
    }
}

/// As contagens que as linhas de um pregão somam, por grupo e por setor.
async fn counted(store: &Store, session: Date) -> BTreeMap<(String, Option<String>), [i32; 7]> {
    let mut out: BTreeMap<(String, Option<String>), [i32; 7]> = BTreeMap::new();
    for row in store.movement_list(session, &[]).await.unwrap() {
        let unusual = ["euphoria", "panic", "backed", "few_trades", "fragile"]
            .contains(&row.reading.as_str());
        let change = row.change.unwrap_or_default();
        let line = [
            true,
            row.reading != "no_reading",
            unusual && change > 0.0,
            unusual && change < 0.0,
            unusual && change == 0.0,
            row.reading == "euphoria",
            row.reading == "panic",
        ];
        let sectors = [None, row.sector.clone()];
        let count = 1 + usize::from(row.sector.is_some());
        for sector in sectors.into_iter().take(count) {
            let total = out.entry((row.crowd.clone(), sector)).or_default();
            for (sum, one) in total.iter_mut().zip(line) {
                *sum += i32::from(one);
            }
        }
    }
    out
}

fn counts_of(row: &CrowdRow) -> [i32; 7] {
    [
        row.papers,
        row.with_reading,
        row.unusual_up,
        row.unusual_down,
        row.unusual_flat,
        row.euphoria,
        row.panic,
    ]
}

#[tokio::test]
async fn the_first_round_reads_the_last_sixty_sessions() {
    let w = World::new(130).await;
    w.exchange.issue().await;
    let report = w.round(NOW).await.unwrap();
    assert_eq!((report.session, report.papers), (LAST, COVERED));
    assert_eq!(report.changed, (COVERED * 60) as u64);

    // O roteiro do último pregão.
    let readings = [
        ("FORT3", "euphoria", 0.09),
        ("DLTA3", "panic", -0.09),
        ("OMGA3", "backed", 0.07),
        ("ZETA3", "few_trades", 0.06),
        ("BETA3", "fragile", -0.08),
    ];
    for (symbol, reading, change) in readings {
        let day = w.last(symbol).await;
        assert_eq!(day.reading, reading, "{symbol}");
        assert!((day.change.unwrap() - change).abs() < 1e-3, "{symbol}");
    }
    let beta = w.last("BETA3").await;
    assert_eq!(
        beta.reasons,
        ["few_trades_under_20", "close_far_from_average"]
    );
    assert_eq!((beta.trades, beta.usual_trades), (Some(14.0), Some(300.0)));
    assert_eq!(beta.sibling_reading.as_deref(), Some("common"));
    // As oito do setor, sem ela.
    assert_eq!(beta.sector_papers, 7);
    let quiet = w.last("QUIE3").await;
    assert_eq!((quiet.reading.as_str(), quiet.close), ("no_trade", None));
    assert_eq!(
        quiet.last_trade,
        w.exchange.sessions.iter().rev().nth(1).copied()
    );
    assert_eq!(quiet.idle_sessions, Some(1));

    // Do mais velho ao mais novo, um por pregão.
    let days: Vec<Date> = w
        .days("GAMA11")
        .await
        .iter()
        .map(|d| d.trade_date)
        .collect();
    assert_eq!(days, w.exchange.sessions[70..]);

    // Os tipos sem regra ficam de fora.
    for symbol in ["FIAG11", "INDX11", "PAPL34"] {
        assert_eq!(w.store().movement_paper(symbol).await.unwrap(), None);
    }

    // Os títulos emitidos, por espécie.
    let issued = |symbol: &'static str| {
        let store = w.store();
        async move {
            let paper = store.movement_paper(symbol).await.unwrap().unwrap();
            (paper.issued, paper.issued_gap)
        }
    };
    assert_eq!(issued("GAMA11").await, (Some(1_000_000.0), None));
    assert_eq!(issued("BETA3").await, (Some(1_000_000.0), None));
    assert_eq!(issued("BETA4").await, (Some(3_000_000.0), None));
    assert_eq!(issued("FORT11").await, (None, Some("unit".into())));
    assert_eq!(issued("FICT5").await, (None, Some("share_class".into())));
    assert_eq!(issued("FORT3").await, (None, Some("unknown".into())));
    assert_eq!(w.last("GAMA11").await.turnover, Some(0.1));
}

#[tokio::test]
async fn the_counts_are_the_ones_the_rows_add_up_to() {
    let w = World::new(130).await;
    w.round(NOW).await.unwrap();
    let mut groups = 0;
    for session in &w.exchange.sessions[70..] {
        let counted = counted(w.store(), *session).await;
        let crowds: Vec<CrowdRow> = w.store().movement_crowds(*session).await.unwrap();
        groups = crowds.iter().filter(|c| c.sector.is_none()).count();
        let on_the_day: Vec<&CrowdRow> =
            crowds.iter().filter(|c| c.trade_date == *session).collect();
        assert_eq!(on_the_day.len(), counted.len());
        for row in on_the_day {
            let key = (row.crowd.clone(), row.sector.clone());
            assert_eq!(counts_of(row), counted[&key], "{session} {key:?}");
        }
    }
    assert_eq!(groups, 2 * 60);
}

#[tokio::test]
async fn nothing_new_means_nothing_to_do() {
    let w = World::new(100).await;
    w.round(NOW).await.unwrap();
    assert_eq!(w.round(NOW + 5 * EVENTS_EVERY).await, None);
    // O pregão relido inteiro: refaz a conta, e nada muda no banco.
    sqlx::query("update b3_history_sessions set loaded_at = now() where trade_date = $1")
        .bind(LAST)
        .execute(&w.exchange.pool)
        .await
        .unwrap();
    assert_eq!(w.round(NOW + EVENTS_EVERY / 2).await, None);
    let again = w.round(NOW + EVENTS_EVERY).await.unwrap();
    assert_eq!(again.changed, 0);

    // Outra réplica com a vez: nesta, nada.
    let other = Store::connect(&w.db.url).await.unwrap();
    let lock = other.try_job_lock(LOCK_KEY).await.unwrap().unwrap();
    w.exchange.trade(next_session(LAST), &[]).await;
    assert_eq!(w.round(NOW).await, None);
    lock.release().await;
    assert!(w.round(NOW).await.is_some());
}

#[tokio::test]
async fn a_new_session_adds_a_day_and_drops_the_oldest() {
    let w = World::new(130).await;
    w.round(NOW).await.unwrap();
    let before = w.days("GAMA11").await;
    let next = next_session(LAST);
    w.exchange.trade(next, &[]).await;
    // Na volta seguinte, sem esperar a hora dos eventos.
    let report = w.round(NOW + time::Duration::minutes(10)).await.unwrap();
    // Só o pregão novo de cada papel foi escrito.
    assert_eq!((report.session, report.changed), (next, COVERED as u64));
    let after = w.days("GAMA11").await;
    assert_eq!(after.len(), 60);
    assert_eq!(after[..59], before[1..]);
    assert_eq!(after[59].trade_date, next);
    assert_eq!(
        w.exchange.count("movement_days").await,
        (COVERED * 60) as i64
    );
    let crowds = w.exchange.count("movement_crowds").await;
    assert_eq!(crowds, 3 * 60);

    // Dois pregões que ficaram para trás entram juntos.
    let second = next_session(next);
    w.exchange.trade(second, &[]).await;
    let third = next_session(second);
    w.exchange.trade(third, &[]).await;
    let report = w.round(NOW + time::Duration::DAY).await.unwrap();
    assert_eq!(
        (report.session, report.changed),
        (third, 2 * COVERED as u64)
    );
}

#[tokio::test]
async fn an_event_found_later_redoes_the_days_it_touches() {
    let w = World::new(130).await;
    // O preço cai à metade no pregão 100, sem ninguém dizer por quê.
    let (record, day) = (w.exchange.sessions[99], w.exchange.sessions[100]);
    w.exchange.split_prices("XMPL3", day, 2).await;
    w.round(NOW).await.unwrap();
    let on = |days: &[DayRow]| days.iter().find(|d| d.trade_date == day).cloned().unwrap();
    let before = on(&w.days("XMPL3").await);
    assert_eq!(before.reading, "no_reading");
    assert_eq!(before.reasons, ["corporate_event"]);
    assert_eq!(before.change, None);

    w.exchange.record_split("XMPL3", record).await;
    assert_eq!(w.round(NOW + EVENTS_EVERY / 2).await, None);
    let report = w.round(NOW + EVENTS_EVERY).await.unwrap();
    assert!(report.changed > 0 && report.changed < (COVERED * 60) as u64);
    let days = w.days("XMPL3").await;
    let after = on(&days);
    assert_eq!(after.reading, "common");
    assert_eq!(after.stock_event.as_deref(), Some("split"));
    assert!(after.change.unwrap().abs() < 0.02);
    // A quantidade normal anda para a base de ações do dia.
    assert_eq!(after.usual_quantity, Some(200_000.0));
    let split_at = days.iter().position(|d| d.trade_date == day).unwrap();
    let (old, new) = (days[split_at - 1].clone(), days[split_at].clone());
    let ratio = old.adjusted_close.unwrap() / new.adjusted_close.unwrap();
    assert!((ratio - 1.0).abs() < 0.02, "{ratio}");
}

#[tokio::test]
async fn a_dividend_enters_when_the_paper_trades_without_it() {
    let w = World::new(100).await;
    // Data com no último pregão: ainda não mudou preço nenhum.
    w.exchange.record_cash("GAMA11", LAST, 0.8).await;
    w.round(NOW).await.unwrap();
    w.exchange.record_cash("FAKE11", LAST, 0.5).await;
    assert_eq!(w.round(NOW + 2 * EVENTS_EVERY).await, None);

    let next = next_session(LAST);
    w.exchange.trade(next, &[]).await;
    w.round(NOW + time::Duration::DAY).await.unwrap();
    let day = w.last("GAMA11").await;
    assert_eq!(day.cash, 0.8);
    let raw = day.close.unwrap() / day.last_price.unwrap() - 1.0;
    let with_cash = raw + 0.8 / day.last_price.unwrap();
    assert!((day.change.unwrap() - with_cash).abs() < 1e-9);
}

#[tokio::test]
async fn the_first_reading_waits_for_sixty_one_sessions() {
    let w = World::new(60).await;
    assert_eq!(w.round(NOW).await, None);
    assert_eq!(w.store().movement_published().await.unwrap(), None);
    assert_eq!(w.store().movement_known_sessions(60).await.unwrap(), 60);
    let next = next_session(LAST);
    w.exchange.trade(next, &[]).await;
    let report = w.round(NOW).await.unwrap();
    assert_eq!(report.session, next);
    // O último tem os 60 pregões anteriores; os de antes, não.
    let days = w.days("GAMA11").await;
    assert_eq!(days.len(), 60);
    let (last, before) = days.split_last().unwrap();
    assert_eq!((last.reading.as_str(), last.valid_days), ("common", 59));
    assert!(before.iter().all(|d| d.reasons == ["short_history"]));
}

#[tokio::test]
async fn the_paper_that_changed_kind_leaves() {
    let w = World::new(100).await;
    w.round(NOW).await.unwrap();
    // A B3 passou o fundo para o grupo dos Fiagros.
    sqlx::query("update b3_history_assets set kind = 'fiagro' where symbol = 'GAMA11'")
        .execute(&w.exchange.pool)
        .await
        .unwrap();
    w.exchange.trade(next_session(LAST), &[]).await;
    let report = w.round(NOW + time::Duration::DAY).await.unwrap();
    assert_eq!(report.papers, COVERED - 1);
    assert_eq!(w.store().movement_paper("GAMA11").await.unwrap(), None);
    assert_eq!(
        w.exchange.count("movement_days").await,
        ((COVERED - 1) * 60) as i64
    );
}
