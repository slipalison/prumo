//! O que as telas e os assistentes leem da última rodada do movimento.
//!
//! As linhas saem com os nomes que a tarefa gravou (leitura, motivos): no
//! canário, a versão anterior serve o que a nova escreveu sem precisar
//! conhecer um nome novo.

use std::collections::BTreeMap;

use serde::Deserialize;
use sqlx::types::Json;
use sqlx::FromRow;
use time::{Date, OffsetDateTime};

use super::super::{Store, StoreError};
use crate::domain::b3_history::HistoryKind;

/// Um papel da rodada.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct PaperRow {
    pub isin: String,
    pub symbol: String,
    pub kind: String,
    pub crowd: String,
    pub share_class: Option<String>,
    pub sector: Option<String>,
    /// O papel irmão, e o ISIN dele.
    pub sibling: Option<String>,
    pub sibling_isin: Option<String>,
    pub issued: Option<f64>,
    pub issued_gap: Option<String>,
    pub next_usual_move: Option<f64>,
    pub next_usual_quantity: Option<f64>,
    pub next_usual_turnover: Option<f64>,
    /// Os papéis do setor que negociaram no último pregão, e os dias fora do
    /// comum do papel típico do grupo.
    pub sector_papers: Option<i32>,
    pub typical_unusual_days: Option<f64>,
}

/// Os 5 ou os 20 pregões até o dia.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PeriodRow {
    pub from: Option<String>,
    pub change: Option<f64>,
    pub beyond_market: Option<f64>,
    pub z: Option<f64>,
    pub value_ratio: Option<f64>,
    pub gap: Option<String>,
}

pub type Periods = BTreeMap<String, PeriodRow>;

/// Um pregão de um papel. `market_z`: quantas oscilações normais do próprio
/// mercado o dia dele foi.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct DayRow {
    pub trade_date: Date,
    pub reading: String,
    pub reasons: Vec<String>,
    pub last_trade: Option<Date>,
    pub last_price: Option<f64>,
    pub idle_sessions: Option<i32>,
    pub valid_days: i32,
    pub close: Option<f64>,
    pub average: Option<f64>,
    pub adjusted_close: Option<f64>,
    pub trades: Option<f64>,
    pub quantity: Option<f64>,
    pub value: Option<f64>,
    pub change: Option<f64>,
    pub average_change: Option<f64>,
    pub market: f64,
    pub market_z: Option<f64>,
    pub beyond_market: Option<f64>,
    pub usual_move: Option<f64>,
    pub z: Option<f64>,
    pub follow_through: Option<f64>,
    pub usual_trades: Option<f64>,
    pub usual_quantity: Option<f64>,
    pub usual_value: Option<f64>,
    pub value_ratio: Option<f64>,
    pub turnover: Option<f64>,
    pub usual_turnover: Option<f64>,
    pub sector_change: Option<f64>,
    pub sector_papers: i32,
    pub sibling_change: Option<f64>,
    pub sibling_reading: Option<String>,
    pub cash: f64,
    pub stock_event: Option<String>,
    pub periods: Json<Periods>,
}

/// Um papel num pregão, para a lista do mercado.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct ListRow {
    pub symbol: String,
    pub name: String,
    pub kind: String,
    pub crowd: String,
    pub sector: Option<String>,
    pub issued_gap: Option<String>,
    pub reading: String,
    pub reasons: Vec<String>,
    pub change: Option<f64>,
    pub average_change: Option<f64>,
    pub z: Option<f64>,
    pub trades: Option<f64>,
    pub usual_trades: Option<f64>,
    pub value: Option<f64>,
    pub usual_value: Option<f64>,
    pub value_ratio: Option<f64>,
    pub turnover: Option<f64>,
    pub usual_turnover: Option<f64>,
    pub periods: Json<Periods>,
}

/// Um papel que negociou num pregão, para as maiores altas e baixas.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct MoverRow {
    pub symbol: String,
    pub name: String,
    pub kind: String,
    pub change: Option<f64>,
    pub usual_value: f64,
}

/// O pregão de um grupo (`sector` vazio) ou de um setor.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct CrowdRow {
    pub trade_date: Date,
    pub crowd: String,
    pub sector: Option<String>,
    pub change: Option<f64>,
    pub z: Option<f64>,
    pub value_ratio: Option<f64>,
    pub papers: i32,
    pub with_reading: i32,
    pub strong_base: i32,
    pub strong_up: i32,
    pub strong_down: i32,
    pub unusual_up: i32,
    pub unusual_down: i32,
    pub unusual_flat: i32,
    pub euphoria: i32,
    pub panic: i32,
}

/// A rodada, como a tela a data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, FromRow)]
pub struct Published {
    pub session: Date,
    pub computed_at: OffsetDateTime,
}

impl Store {
    /// O último pregão com leitura e quando ela saiu; `None` antes da
    /// primeira.
    pub async fn movement_published(&self) -> Result<Option<Published>, StoreError> {
        Ok(
            sqlx::query_as("select session, computed_at from movement_runs")
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    /// Quantos pregões o histórico tem, até `limit`.
    pub async fn movement_known_sessions(&self, limit: usize) -> Result<usize, StoreError> {
        let count: i64 = sqlx::query_scalar(
            "select count(*) from (select 1 from b3_history_sessions limit $1) as s",
        )
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_one(&self.pool)
        .await?;
        Ok(usize::try_from(count).unwrap_or_default())
    }

    /// Os tipos dos papéis da B3 com os tickers dados, pelo uso mais novo de
    /// cada um.
    pub async fn history_kinds(
        &self,
        symbols: &[String],
    ) -> Result<BTreeMap<String, HistoryKind>, StoreError> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "select distinct on (s.symbol) s.symbol, a.kind
               from b3_history_symbols s join b3_history_assets a on a.isin = s.isin
              where s.symbol = any($1)
              order by s.symbol, s.last_date desc, s.isin",
        )
        .bind(symbols)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(symbol, kind)| Some((symbol, HistoryKind::parse(&kind)?)))
            .collect())
    }

    /// O papel com o ticker, pelo uso mais novo dele.
    pub async fn movement_paper(&self, symbol: &str) -> Result<Option<PaperRow>, StoreError> {
        Ok(sqlx::query_as(
            "select p.isin, p.symbol, p.kind, p.crowd, p.share_class, p.sector,
                    s.symbol as sibling, s.isin as sibling_isin, p.issued, p.issued_gap,
                    p.next_usual_move, p.next_usual_quantity, p.next_usual_turnover,
                    c.papers as sector_papers,
                    case p.crowd when 'stocks' then r.typical_stock_days
                                 else r.typical_fund_days end as typical_unusual_days
               from movement_papers p
               cross join movement_runs r
               left join movement_papers s on s.isin = p.sibling
               left join movement_crowds c on c.trade_date = r.session and c.crowd = p.crowd
                                          and c.sector = p.sector
              where p.symbol = $1
              order by p.last_trade desc, p.isin limit 1",
        )
        .bind(symbol)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Os pregões do papel, do mais velho ao mais novo.
    pub async fn movement_days(&self, paper: &PaperRow) -> Result<Vec<DayRow>, StoreError> {
        Ok(sqlx::query_as(
            "select d.trade_date, d.reading, d.reasons, d.last_trade, d.last_price,
                    d.idle_sessions, d.valid_days, d.close, d.average, d.adjusted_close, d.trades,
                    d.quantity, d.value, d.change, d.average_change, d.market, c.z as market_z,
                    d.beyond_market, d.usual_move, d.z, d.follow_through, d.usual_trades,
                    d.usual_quantity, d.usual_value, d.value_ratio, d.turnover, d.usual_turnover,
                    d.sector_change, d.sector_papers, s.change as sibling_change,
                    s.reading as sibling_reading, d.cash, d.stock_event, d.periods
               from movement_days d
               left join movement_crowds c on c.trade_date = d.trade_date and c.crowd = $2
                                          and c.sector is null
               left join movement_days s on s.trade_date = d.trade_date and s.isin = $3
                                        and s.trades is not null
              where d.isin = $1
              order by d.trade_date",
        )
        .bind(&paper.isin)
        .bind(&paper.crowd)
        .bind(&paper.sibling_isin)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Os papéis de um pregão: os que negociaram e, sem negócio, só os de
    /// `always`.
    pub async fn movement_list(
        &self,
        session: Date,
        always: &[String],
    ) -> Result<Vec<ListRow>, StoreError> {
        self.movement_rows(session, always, true).await
    }

    /// Os papéis de `symbols` num pregão.
    pub async fn movement_of(
        &self,
        session: Date,
        symbols: &[String],
    ) -> Result<Vec<ListRow>, StoreError> {
        self.movement_rows(session, symbols, false).await
    }

    /// Os de `symbols` e, com `traded`, todos os que negociaram, pelo ticker.
    /// O ticker que trocou de ISIN vem uma vez.
    async fn movement_rows(
        &self,
        session: Date,
        symbols: &[String],
        traded: bool,
    ) -> Result<Vec<ListRow>, StoreError> {
        Ok(sqlx::query_as(
            "select distinct on (p.symbol)
                    p.symbol, p.name, p.kind, p.crowd, p.sector, p.issued_gap, d.reading,
                    d.reasons, d.change, d.average_change, d.z, d.trades, d.usual_trades,
                    d.value, d.usual_value, d.value_ratio, d.turnover, d.usual_turnover, d.periods
               from movement_days d join movement_papers p on p.isin = d.isin
              where d.trade_date = $1
                and (p.symbol = any($2) or ($3 and d.trades is not null))
              order by p.symbol, (d.trades is null), p.last_trade desc, p.isin",
        )
        .bind(session)
        .bind(symbols)
        .bind(traded)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Os papéis que negociaram num pregão e cujo volume normal, em reais, é de
    /// `volume` ou mais. O ticker que trocou de ISIN vem uma vez, como em
    /// [`Store::movement_list`].
    pub async fn movement_movers(
        &self,
        session: Date,
        volume: f64,
    ) -> Result<Vec<MoverRow>, StoreError> {
        Ok(sqlx::query_as(
            "select symbol, name, kind, change, usual_value
               from (select distinct on (p.symbol)
                            p.symbol, p.name, p.kind, d.change, d.usual_value
                       from movement_days d join movement_papers p on p.isin = d.isin
                      where d.trade_date = $1 and d.trades is not null
                      order by p.symbol, p.last_trade desc, p.isin) t
              where usual_value >= $2",
        )
        .bind(session)
        .bind(volume)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Os grupos em cada pregão guardado e, do pregão pedido, os setores.
    pub async fn movement_crowds(&self, session: Date) -> Result<Vec<CrowdRow>, StoreError> {
        Ok(sqlx::query_as(
            "select trade_date, crowd, sector, change, z, value_ratio, papers, with_reading,
                    strong_base, strong_up, strong_down, unusual_up, unusual_down, unusual_flat,
                    euphoria, panic
               from movement_crowds
              where sector is null or trade_date = $1
              order by trade_date, crowd desc, sector nulls first",
        )
        .bind(session)
        .fetch_all(&self.pool)
        .await?)
    }
}
