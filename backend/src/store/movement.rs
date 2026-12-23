//! O movimento de cada papel no Postgres (docs/movimento.md, migração 0093):
//! o que a tarefa lê do histórico da B3 e o que ela grava ([`Store`] e
//! [`MovementWriter`]). As consultas das telas moram em [`read`]. A conta é
//! `domain::movement`; quem a roda, `crate::movement`.

pub mod read;

use std::collections::HashMap;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use sqlx::{Postgres, Transaction as DbTransaction};
use time::{Date, OffsetDateTime};

use super::b3_history::HistoryAsset;
use super::{Store, StoreError};
use crate::domain::b3_history::HistoryKind;
use crate::domain::fund_issuer::cnpj_digits;
use crate::domain::movement::adjusted::RawDay;
use crate::domain::movement::{
    Capital, Counts, CrowdHistory, Group, IssuedGap, Outlook, PaperDay, PeriodReading, RULE_VERSION,
};

/// A última rodada.
#[derive(Debug, Clone, PartialEq)]
pub struct MovementRun {
    /// O último pregão que ela leu.
    pub session: Date,
    pub fingerprint: String,
    pub rule_version: i32,
    pub computed_at: OffsetDateTime,
    pub duration_ms: i64,
}

/// O que se grava de um papel, além dos dias.
#[derive(Debug, Clone, PartialEq)]
pub struct MovementPaper {
    pub isin: String,
    pub symbol: String,
    pub issuer: String,
    pub name: String,
    pub kind: HistoryKind,
    pub group: Group,
    pub share_class: Option<String>,
    pub sector: Option<String>,
    /// O ISIN do outro papel mais negociado do emissor.
    pub sibling: Option<String>,
    pub issued: Result<f64, IssuedGap>,
    pub last_trade: Date,
    pub outlook: Outlook,
}

/// Uma rodada pronta, sem os dias.
#[derive(Debug, Clone, PartialEq)]
pub struct MovementTotals {
    pub session: Date,
    pub fingerprint: String,
    pub computed_at: OffsetDateTime,
    pub duration_ms: i64,
    /// Os dias fora do comum do papel típico de cada grupo.
    pub typical_unusual_days: HashMap<Group, f64>,
}

type AssetRow = (String, String, String, String, String, String, Date, Date);
type QuoteRow = (String, Date, Decimal, Decimal, i32, i64, i64);

/// O tipo como a tela o chama.
fn kind_name(kind: HistoryKind) -> &'static str {
    match kind {
        HistoryKind::Unit => "unit",
        HistoryKind::Fii => "fund",
        _ => "stock",
    }
}

impl Store {
    /// Os últimos `limit` pregões do histórico, do mais velho ao mais novo.
    pub async fn movement_sessions(&self, limit: usize) -> Result<Vec<Date>, StoreError> {
        let mut days: Vec<Date> = sqlx::query_scalar(
            "select trade_date from b3_history_sessions order by trade_date desc limit $1",
        )
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(&self.pool)
        .await?;
        days.reverse();
        Ok(days)
    }

    /// A impressão do dado que a conta lê entre os pregões `from` e `to`: os
    /// pregões e quando cada um foi lido, e os eventos em ações e proventos
    /// das quatro fontes do ajuste com data no período. O provento com data
    /// com no último pregão ainda não mudou preço nenhum.
    pub async fn movement_fingerprint(&self, from: Date, to: Date) -> Result<String, StoreError> {
        let print: String = sqlx::query_scalar(
            "select concat_ws('|', $1::date, $2::date,
                (select md5(string_agg(concat_ws(',', trade_date, loaded_at), ';'
                            order by trade_date))
                   from b3_history_sessions where trade_date between $1 and $2),
                (select md5(string_agg(concat_ws(',', isin, record_date, label, factor, seq), ';'
                            order by isin, record_date, label, factor, seq))
                   from b3_history_stock_events where record_date >= $1 and record_date < $2),
                (select md5(string_agg(concat_ws(',', issuer, type_stock, record_date, label,
                                                 rate, seq), ';'
                            order by issuer, type_stock, record_date, label, rate, seq))
                   from b3_history_cash where record_date >= $1 and record_date < $2),
                (select md5(string_agg(concat_ws(',', isin, record_date, label, factor), ';'
                            order by isin, record_date, label, factor))
                   from market_stock_events where record_date >= $1 and record_date < $2),
                (select md5(string_agg(concat_ws(',', isin, record_date, label, rate), ';'
                            order by isin, record_date, label, rate))
                   from market_dividends where record_date >= $1 and record_date < $2),
                (select md5(string_agg(concat_ws(',', symbol, ex_date, amount), ';'
                            order by symbol, ex_date))
                   from dividend_history
                  where symbol like '%.SA' and ex_date > $1 and ex_date <= $2),
                (select md5(string_agg(concat_ws(',', p.symbol, p.ex_date, p.factor), ';'
                            order by p.symbol, p.ex_date))
                   from price_splits p
                   join b3_history_yahoo y on y.symbol || '.SA' = p.symbol
                                          and y.checked_at is not null
                  where p.ex_date > $1 and p.ex_date <= $2))",
        )
        .bind(from)
        .bind(to)
        .fetch_one(&self.pool)
        .await?;
        Ok(print)
    }

    /// A última rodada; `None`: nenhuma ainda.
    pub async fn movement_run(&self) -> Result<Option<MovementRun>, StoreError> {
        let row: Option<(Date, String, i32, OffsetDateTime, i64)> = sqlx::query_as(
            "select session, fingerprint, rule_version, computed_at, duration_ms
               from movement_runs",
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(
            |(session, fingerprint, rule_version, computed_at, duration_ms)| MovementRun {
                session,
                fingerprint,
                rule_version,
                computed_at,
                duration_ms,
            },
        ))
    }

    /// As ações, units e FIIs que negociaram de `from` em diante, pelo ISIN.
    pub async fn movement_universe(&self, from: Date) -> Result<Vec<HistoryAsset>, StoreError> {
        let kinds: Vec<&str> = [HistoryKind::Stock, HistoryKind::Unit, HistoryKind::Fii]
            .into_iter()
            .map(HistoryKind::as_str)
            .collect();
        let rows: Vec<AssetRow> = sqlx::query_as(
            "select isin, issuer, kind, symbol, short_name, specification, first_date, last_date
               from b3_history_assets
              where kind = any($1) and last_date >= $2
              order by isin",
        )
        .bind(kinds)
        .bind(from)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(
                |(isin, issuer, kind, symbol, short_name, specification, first, last)| {
                    Some(HistoryAsset {
                        isin,
                        issuer,
                        kind: HistoryKind::parse(&kind)?,
                        symbol,
                        short_name,
                        specification,
                        first_date: first,
                        last_date: last,
                    })
                },
            )
            .collect())
    }

    /// Os pregões de cada ISIN dentro de `sessions` (em ordem de data), com a
    /// posição de cada um nela.
    pub async fn movement_quotes(
        &self,
        isins: &[String],
        sessions: &[Date],
    ) -> Result<HashMap<String, Vec<RawDay>>, StoreError> {
        let (Some(from), Some(to)) = (sessions.first(), sessions.last()) else {
            return Ok(HashMap::new());
        };
        let rows: Vec<QuoteRow> = sqlx::query_as(
            "select isin, trade_date, close_price, avg_price, trades, quantity, traded_cents
               from b3_history_quotes
              where isin = any($1) and trade_date between $2 and $3
              order by isin, trade_date",
        )
        .bind(isins)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, Vec<RawDay>> = HashMap::new();
        for (isin, date, close, average, trades, quantity, cents) in rows {
            let Ok(session) = sessions.binary_search(&date) else {
                continue;
            };
            // Contagens e centavos de um pregão: cabem exatos em `f64`.
            out.entry(isin).or_default().push(RawDay {
                session,
                date,
                close,
                average: average.to_f64().unwrap_or_default(),
                trades: f64::from(trades),
                quantity: quantity as f64,
                value: cents as f64 / 100.0,
            });
        }
        Ok(out)
    }

    /// O que se sabe dos títulos de cada emissor.
    pub async fn movement_capital(
        &self,
        issuers: &[String],
    ) -> Result<HashMap<String, Capital>, StoreError> {
        let totals: Vec<(String, Decimal)> = sqlx::query_as(
            "select issuer, total_shares from market_issuers
              where issuer = any($1) and total_shares is not null",
        )
        .bind(issuers)
        .fetch_all(&self.pool)
        .await?;
        let companies: Vec<(String, String)> = sqlx::query_as(
            "select i.issuer, c.cnpj from b3_issuer_cvm i
               join cvm_companies c on c.cvm_code = i.cvm_code
              where i.issuer = any($1)",
        )
        .bind(issuers)
        .fetch_all(&self.pool)
        .await?;
        let companies: Vec<(String, String)> = companies
            .into_iter()
            .map(|(issuer, cnpj)| (issuer, cnpj_digits(&cnpj)))
            .collect();
        let cnpjs: Vec<&str> = companies.iter().map(|(_, cnpj)| cnpj.as_str()).collect();
        let filed: HashMap<String, (Decimal, Decimal)> =
            sqlx::query_as::<_, (String, Decimal, Decimal)>(
                "select cnpj, common, preferred from cvm_share_capital where cnpj = any($1)",
            )
            .bind(cnpjs)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(|(cnpj, common, preferred)| (cnpj, (common, preferred)))
            .collect();
        let mut out: HashMap<String, Capital> = HashMap::new();
        for (issuer, total) in totals {
            out.entry(issuer).or_default().total = total.to_f64();
        }
        for (issuer, cnpj) in companies {
            if let Some((common, preferred)) = filed.get(&cnpj) {
                let capital = out.entry(issuer).or_default();
                (capital.common, capital.preferred) = (common.to_f64(), preferred.to_f64());
            }
        }
        Ok(out)
    }

    /// O nome de cada papel como o Rastreador mostra.
    pub async fn market_names(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<String, String>, StoreError> {
        let rows: Vec<(String, String)> =
            sqlx::query_as("select symbol, name from market_screen where symbol = any($1)")
                .bind(symbols)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().collect())
    }

    /// Começa a gravar uma rodada. Quem lê vê a de antes até o
    /// [`MovementWriter::finish`].
    pub async fn movement_writer(&self) -> Result<MovementWriter, StoreError> {
        Ok(MovementWriter {
            tx: self.pool.begin().await?,
            changed: 0,
        })
    }
}

/// A gravação de uma rodada, numa transação só. Cada linha só é escrita se
/// mudou: o pregão novo não regrava os outros 59.
pub struct MovementWriter {
    tx: DbTransaction<'static, Postgres>,
    changed: u64,
}

/// O período de 5 ou de 20 pregões em JSON.
fn period_json(period: &PeriodReading, sessions: &[Date]) -> Value {
    let from = period.from.and_then(|at| sessions.get(at));
    json!({
        "from": from.map(Date::to_string),
        "change": period.moved.map(|m| m.change),
        "beyond_market": period.moved.map(|m| m.beyond_market),
        "z": period.moved.map(|m| m.z),
        "value_ratio": period.moved.map(|m| m.value_ratio),
        "gap": period.gap,
    })
}

/// A linha de um dia em `movement_days`; `None`: pregão fora da janela.
fn day_json(isin: &str, day: &PaperDay, sessions: &[Date]) -> Option<Value> {
    let reasons: Vec<&str> = day.reasons.iter().flatten().map(|r| r.as_str()).collect();
    let last = day.last_trade;
    Some(json!({
        "isin": isin,
        "trade_date": sessions.get(day.session)?.to_string(),
        "class": day.class.as_str(),
        "reading": day.reading.as_str(),
        "reasons": reasons,
        "last_trade": last.and_then(|l| sessions.get(l.session)).map(Date::to_string),
        "last_price": last.map(|l| l.close),
        "idle_sessions": last.map(|l| day.session - l.session),
        "valid_days": day.valid_days,
        "close": day.close,
        "average": day.average,
        "adjusted_close": day.adjusted_close,
        "trades": day.trades,
        "quantity": day.quantity,
        "value": day.value,
        "change": day.change,
        "average_change": day.average_change,
        "market": day.market,
        "beyond_market": day.beyond_market,
        "usual_move": day.usual_move,
        "z": day.z,
        "follow_through": day.follow_through,
        "usual_trades": day.usual_trades,
        "usual_quantity": day.usual_quantity,
        "usual_value": day.usual_value,
        "value_ratio": day.value_ratio,
        "turnover": day.turnover,
        "usual_turnover": day.usual_turnover,
        "sector_change": day.sector_change,
        "sector_papers": day.sector_papers,
        "cash": day.cash,
        "stock_event": day.event.map(|e| e.as_str()),
        "periods": {
            "5": period_json(&day.short_period, sessions),
            "20": period_json(&day.long_period, sessions),
        },
    }))
}

fn paper_json(paper: &MovementPaper) -> Value {
    json!({
        "isin": paper.isin,
        "symbol": paper.symbol,
        "issuer": paper.issuer,
        "name": paper.name,
        "kind": kind_name(paper.kind),
        "crowd": paper.group.as_str(),
        "share_class": paper.share_class,
        "sector": paper.sector,
        "sibling": paper.sibling,
        "issued": paper.issued.ok(),
        "issued_gap": paper.issued.err().map(|g| g.as_str()),
        "last_trade": paper.last_trade.to_string(),
        "next_usual_move": paper.outlook.usual_move,
        "next_usual_quantity": paper.outlook.usual_quantity,
        "next_usual_turnover": paper.outlook.usual_turnover,
    })
}

fn crowd_json(history: &CrowdHistory, sessions: &[Date]) -> Vec<Value> {
    history
        .days
        .iter()
        .filter_map(|day| {
            let Counts {
                papers,
                with_reading,
                strong_base,
                strong_up,
                strong_down,
                unusual_up,
                unusual_down,
                unusual_flat,
                euphoria,
                panic,
            } = day.counts;
            Some(json!({
                "trade_date": sessions.get(day.session)?.to_string(),
                "crowd": history.group.as_str(),
                "sector": history.sector,
                "change": day.change,
                "z": day.z,
                "value": day.value,
                "value_ratio": day.value_ratio,
                "papers": papers,
                "with_reading": with_reading,
                "strong_base": strong_base,
                "strong_up": strong_up,
                "strong_down": strong_down,
                "unusual_up": unusual_up,
                "unusual_down": unusual_down,
                "unusual_flat": unusual_flat,
                "euphoria": euphoria,
                "panic": panic,
            }))
        })
        .collect()
}

impl MovementWriter {
    /// Grava os papéis e os dias de um lote. `sessions`: as datas da janela,
    /// pela posição que os dias usam.
    pub async fn save(
        &mut self,
        batch: &[(MovementPaper, Vec<PaperDay>)],
        sessions: &[Date],
    ) -> Result<(), StoreError> {
        let papers: Vec<Value> = batch.iter().map(|(paper, _)| paper_json(paper)).collect();
        sqlx::query(
            "insert into movement_papers as p
             select * from jsonb_populate_recordset(null::movement_papers, $1)
             on conflict (isin) do update set
                symbol = excluded.symbol, issuer = excluded.issuer, name = excluded.name,
                kind = excluded.kind, crowd = excluded.crowd,
                share_class = excluded.share_class, sector = excluded.sector,
                sibling = excluded.sibling, issued = excluded.issued,
                issued_gap = excluded.issued_gap, last_trade = excluded.last_trade,
                next_usual_move = excluded.next_usual_move,
                next_usual_quantity = excluded.next_usual_quantity,
                next_usual_turnover = excluded.next_usual_turnover
              where (p.*) is distinct from (excluded.*)",
        )
        .bind(Value::Array(papers))
        .execute(&mut *self.tx)
        .await?;
        let days: Vec<Value> = batch
            .iter()
            .flat_map(|(paper, days)| {
                days.iter()
                    .filter_map(|day| day_json(&paper.isin, day, sessions))
            })
            .collect();
        let written = sqlx::query(
            "insert into movement_days as d
             select * from jsonb_populate_recordset(null::movement_days, $1)
             on conflict (isin, trade_date) do update set
                class = excluded.class, reading = excluded.reading, reasons = excluded.reasons,
                last_trade = excluded.last_trade, last_price = excluded.last_price,
                idle_sessions = excluded.idle_sessions, valid_days = excluded.valid_days,
                close = excluded.close, average = excluded.average,
                adjusted_close = excluded.adjusted_close, trades = excluded.trades,
                quantity = excluded.quantity, value = excluded.value, change = excluded.change,
                average_change = excluded.average_change, market = excluded.market,
                beyond_market = excluded.beyond_market, usual_move = excluded.usual_move,
                z = excluded.z, follow_through = excluded.follow_through,
                usual_trades = excluded.usual_trades, usual_quantity = excluded.usual_quantity,
                usual_value = excluded.usual_value, value_ratio = excluded.value_ratio,
                turnover = excluded.turnover, usual_turnover = excluded.usual_turnover,
                sector_change = excluded.sector_change, sector_papers = excluded.sector_papers,
                cash = excluded.cash, stock_event = excluded.stock_event,
                periods = excluded.periods
              where (d.*) is distinct from (excluded.*)",
        )
        .bind(Value::Array(days))
        .execute(&mut *self.tx)
        .await?;
        self.changed += written.rows_affected();
        Ok(())
    }

    /// Apaga o que não é mais dos pregões guardados nem dos papéis da rodada,
    /// troca os grupos e os setores, grava a rodada e publica tudo. Devolve
    /// quantos dias de papel mudaram.
    pub async fn finish(
        mut self,
        isins: &[String],
        crowds: &[CrowdHistory],
        sessions: &[Date],
        kept: Date,
        totals: &MovementTotals,
    ) -> Result<u64, StoreError> {
        sqlx::query("delete from movement_days where trade_date < $1 or not isin = any($2)")
            .bind(kept)
            .bind(isins)
            .execute(&mut *self.tx)
            .await?;
        sqlx::query("delete from movement_papers where not isin = any($1)")
            .bind(isins)
            .execute(&mut *self.tx)
            .await?;
        sqlx::query("delete from movement_crowds")
            .execute(&mut *self.tx)
            .await?;
        for history in crowds {
            sqlx::query(
                "insert into movement_crowds
                 select * from jsonb_populate_recordset(null::movement_crowds, $1)",
            )
            .bind(Value::Array(crowd_json(history, sessions)))
            .execute(&mut *self.tx)
            .await?;
        }
        sqlx::query(
            "insert into movement_runs (session, fingerprint, rule_version, computed_at,
                                        duration_ms, typical_stock_days, typical_fund_days)
             values ($1, $2, $3, $4, $5, $6, $7)
             on conflict (id) do update set
                session = excluded.session,
                fingerprint = excluded.fingerprint, rule_version = excluded.rule_version,
                computed_at = excluded.computed_at, duration_ms = excluded.duration_ms,
                typical_stock_days = excluded.typical_stock_days,
                typical_fund_days = excluded.typical_fund_days",
        )
        .bind(totals.session)
        .bind(&totals.fingerprint)
        .bind(RULE_VERSION)
        .bind(totals.computed_at)
        .bind(totals.duration_ms)
        .bind(totals.typical_unusual_days.get(&Group::Stocks))
        .bind(totals.typical_unusual_days.get(&Group::Funds))
        .execute(&mut *self.tx)
        .await?;
        self.tx.commit().await?;
        Ok(self.changed)
    }
}
