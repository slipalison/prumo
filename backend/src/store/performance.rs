//! Séries de referência, fechamentos e as fotos diárias de cada carteira.

use std::collections::HashMap;

use rust_decimal::Decimal;
use sqlx::pool::PoolConnection;
use sqlx::{FromRow, Postgres};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{Store, StoreError};
use crate::domain::performance::{DayTotals, Position, Quota};
use crate::domain::portfolio::PortfolioId;
use crate::domain::retro::in_reais;
use crate::history::{IndexCode, IndexSource, Series};

/// A foto de um dia.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub date: Date,
    pub market_value: Decimal,
    pub net_flow: Decimal,
    /// Proventos líquidos recebidos no dia: retorno, não aporte.
    pub income: Decimal,
    /// O custo da compra do dia (`domain::performance::purchase_cost`).
    pub purchase_cost: Decimal,
    pub quota: Quota,
    pub positions: Vec<Position>,
    pub taken_at: OffsetDateTime,
}

/// A foto sem as posições: o que as telas leem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapshotPoint {
    pub date: Date,
    pub market_value: Decimal,
    pub net_flow: Decimal,
    pub income: Decimal,
    /// O custo da compra do dia: "Todas" refaz a cota com a soma dele.
    pub purchase_cost: Decimal,
    pub quota_value: Decimal,
}

impl SnapshotPoint {
    /// O dinheiro do dia, sem a cota: o que soma entre carteiras.
    pub fn totals(&self) -> DayTotals {
        DayTotals {
            date: self.date,
            market_value: self.market_value,
            net_flow: self.net_flow,
            income: self.income,
            purchase_cost: self.purchase_cost,
        }
    }
}

#[derive(FromRow)]
struct SnapshotRow {
    date: Date,
    market_value: Decimal,
    net_flow: Decimal,
    income: Decimal,
    purchase_cost: Decimal,
    quota_value: Decimal,
    quotas: Decimal,
    positions: String,
    taken_at: OffsetDateTime,
}

impl TryFrom<SnapshotRow> for Snapshot {
    type Error = sqlx::Error;

    fn try_from(row: SnapshotRow) -> Result<Self, Self::Error> {
        let positions: Vec<Position> = serde_json::from_str(&row.positions)
            .map_err(|e| sqlx::Error::Decode(format!("posicoes da foto: {e}").into()))?;
        Ok(Snapshot {
            date: row.date,
            market_value: row.market_value,
            net_flow: row.net_flow,
            income: row.income,
            purchase_cost: row.purchase_cost,
            quota: Quota {
                quotas: row.quotas.normalize(),
                value: row.quota_value.normalize(),
            },
            positions,
            taken_at: row.taken_at,
        })
    }
}

/// O advisory lock da tarefa diária, preso a uma conexão. Duas réplicas
/// pedem o mesmo número; só uma leva. Se o processo cair, o Postgres solta o
/// lock quando a conexão fecha.
pub struct JobLock {
    key: i64,
    conn: Option<PoolConnection<Postgres>>,
}

impl JobLock {
    /// Solta o lock e devolve a conexão ao pool. Se o `unlock` falhar, a
    /// conexão é fechada (e o lock vai junto).
    pub async fn release(mut self) {
        if let Some(mut conn) = self.conn.take() {
            let unlocked: Result<(bool,), sqlx::Error> =
                sqlx::query_as("select pg_advisory_unlock($1)")
                    .bind(self.key)
                    .fetch_one(&mut *conn)
                    .await;
            if !matches!(unlocked, Ok((true,))) {
                drop(conn.detach());
            }
        }
    }
}

impl Drop for JobLock {
    /// Sem `release` (pânico, tarefa cancelada): a conexão não volta ao pool
    /// com o lock preso — ela é fechada.
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            drop(conn.detach());
        }
    }
}

impl Store {
    /// Tenta o advisory lock `key` sem esperar. `None`: outra réplica está
    /// rodando a tarefa.
    pub async fn try_job_lock(&self, key: i64) -> Result<Option<JobLock>, StoreError> {
        let mut conn = self.pool.acquire().await?;
        let (taken,): (bool,) = sqlx::query_as("select pg_try_advisory_lock($1)")
            .bind(key)
            .fetch_one(&mut *conn)
            .await?;
        Ok(taken.then(|| JobLock {
            key,
            conn: Some(conn),
        }))
    }

    /// A primeira e a última data guardadas de um índice.
    pub async fn index_bounds(&self, code: IndexCode) -> Result<Option<(Date, Date)>, StoreError> {
        let (first, last): (Option<Date>, Option<Date>) =
            sqlx::query_as("select min(date), max(date) from index_history where code = $1")
                .bind(code.as_str())
                .fetch_one(&self.pool)
                .await?;
        Ok(first.zip(last))
    }

    /// Grava (ou corrige) os valores de um índice.
    pub async fn upsert_index(&self, code: IndexCode, values: &Series) -> Result<(), StoreError> {
        if values.is_empty() {
            return Ok(());
        }
        let dates: Vec<Date> = values.iter().map(|(d, _)| *d).collect();
        let numbers: Vec<Decimal> = values.iter().map(|(_, v)| *v).collect();
        sqlx::query(
            "insert into index_history (code, date, value)
             select $1, d, v from unnest($2::date[], $3::numeric[]) as t (d, v)
             on conflict (code, date) do update set value = excluded.value",
        )
        .bind(code.as_str())
        .bind(&dates)
        .bind(&numbers)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// O índice de `from` a `to`, inclusive, em ordem. O feito de fechamentos
    /// (`IndexSource::Closes`) é montado aqui, dos preços guardados.
    pub async fn index_series(
        &self,
        code: IndexCode,
        from: Date,
        to: Date,
    ) -> Result<Series, StoreError> {
        if let IndexSource::Closes { symbol, fx } = code.source() {
            return self.closes_in_reais(symbol, fx, from, to).await;
        }
        let rows: Vec<(Date, Decimal)> = sqlx::query_as(
            "select date, value from index_history
              where code = $1 and date between $2 and $3 order by date",
        )
        .bind(code.as_str())
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(d, v)| (d, v.normalize())).collect())
    }

    /// O nível em reais de um índice feito de fechamentos: o fechamento de
    /// `symbol` vezes o câmbio `fx`, cada um valendo até o próximo
    /// (`retro::in_reais`, a mesma conta que dá o valor em reais de um ativo
    /// em dólar na carteira). O fechamento de hoje da bolsa dos EUA anda com o
    /// dólar de ontem até o de hoje fechar (câmbio nunca entra no dia
    /// corrente), e a leitura seguinte já usa o novo: nada guardado fica para
    /// trás quando um dos dois muda. O último preço antes de `from` entra na
    /// conta (é o que vale no começo da janela), mas só saem as datas de
    /// `from` a `to`.
    async fn closes_in_reais(
        &self,
        symbol: &str,
        fx: &str,
        from: Date,
        to: Date,
    ) -> Result<Series, StoreError> {
        let mut prices = self
            .price_series(&[symbol.to_owned(), fx.to_owned()], from, to)
            .await?;
        let closes = prices.remove(symbol).unwrap_or_default();
        let Some(rate) = prices.remove(fx) else {
            return Ok(Vec::new());
        };
        Ok(in_reais(&closes, Some(&rate))
            .into_iter()
            .filter(|(date, _)| *date >= from && *date <= to)
            .collect())
    }

    pub async fn last_price_date(&self, symbol: &str) -> Result<Option<Date>, StoreError> {
        let (date,): (Option<Date>,) =
            sqlx::query_as("select max(date) from price_history where symbol = $1")
                .bind(symbol)
                .fetch_one(&self.pool)
                .await?;
        Ok(date)
    }

    /// Grava fechamentos. Data que já existe não muda: o cache guarda o preço
    /// como era no dia (o Yahoo reescreve o passado num desdobramento).
    /// Fechamento ruim da fonte (um salto curto que volta, sem desdobramento;
    /// `domain::price_check`) não entra, e o guardado que a chegada revela
    /// ruim sai (`screen_closes`). Devolve, em ordem, as datas que entraram de
    /// fato: pedir de novo um trecho já guardado não suja a série de ninguém.
    ///
    /// Grava como veio, sem a regra do pregão aberto: é para dado já assentado
    /// (testes, carga). Quem grava o que a fonte acabou de dizer usa
    /// [`Store::record_prices`].
    pub async fn insert_prices(
        &self,
        symbol: &str,
        closes: &Series,
    ) -> Result<Vec<Date>, StoreError> {
        let closes = self.screen_closes(symbol, closes).await?;
        self.insert_closes(symbol, &closes).await
    }

    /// A gravação crua (o filtro já passou): `on conflict do nothing`, e as
    /// datas que entraram de fato, em ordem.
    pub(super) async fn insert_closes(
        &self,
        symbol: &str,
        closes: &Series,
    ) -> Result<Vec<Date>, StoreError> {
        if closes.is_empty() {
            return Ok(Vec::new());
        }
        let dates: Vec<Date> = closes.iter().map(|(d, _)| *d).collect();
        let values: Vec<Decimal> = closes.iter().map(|(_, v)| *v).collect();
        let rows: Vec<(Date,)> = sqlx::query_as(
            "insert into price_history (symbol, date, close)
             select $1, d, c from unnest($2::date[], $3::numeric[]) as t (d, c)
             on conflict (symbol, date) do nothing
             returning date",
        )
        .bind(symbol)
        .bind(&dates)
        .bind(&values)
        .fetch_all(&self.pool)
        .await?;
        let mut inserted: Vec<Date> = rows.into_iter().map(|(d,)| d).collect();
        inserted.sort();
        Ok(inserted)
    }

    /// O fechamento de cada símbolo exatamente em `date` (quem não tem, fica
    /// de fora).
    pub async fn closes_on(
        &self,
        symbols: &[String],
        date: Date,
    ) -> Result<HashMap<String, Decimal>, StoreError> {
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(String, Decimal)> = sqlx::query_as(
            "select symbol, close from price_history where date = $1 and symbol = any($2)",
        )
        .bind(date)
        .bind(symbols)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(s, c)| (s, c.normalize())).collect())
    }

    /// As moedas que aparecem nas cotações dos símbolos dados.
    pub async fn quote_currencies(&self, symbols: &[String]) -> Result<Vec<String>, StoreError> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "select distinct currency from quotes where symbol = any($1) order by currency",
        )
        .bind(symbols)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(c,)| c).collect())
    }

    /// Quem entra na tarefa diária: cada carteira (arquivada inclusive: a
    /// série dela continua respondendo pelo id) que tem ativo ou já tem série.
    pub async fn snapshot_portfolios(&self) -> Result<Vec<PortfolioId>, StoreError> {
        let rows: Vec<(Uuid,)> = sqlx::query_as(
            "select id from portfolios p
              where exists (select 1 from assets a where a.portfolio_id = p.id)
                 or exists (select 1 from portfolio_snapshots s where s.portfolio_id = p.id)
              order by user_id, position, id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(id,)| PortfolioId(id)).collect())
    }

    /// A primeira foto de qualquer carteira: de onde as séries de referência
    /// precisam começar.
    pub async fn first_snapshot_date(&self) -> Result<Option<Date>, StoreError> {
        let (date,): (Option<Date>,) = sqlx::query_as("select min(date) from portfolio_snapshots")
            .fetch_one(&self.pool)
            .await?;
        Ok(date)
    }

    /// A última foto da carteira antes de `date`.
    pub async fn snapshot_before(
        &self,
        portfolio: PortfolioId,
        date: Date,
    ) -> Result<Option<Snapshot>, StoreError> {
        let row: Option<SnapshotRow> = sqlx::query_as(
            // Nulo (foto de antes da 0045) lê como zero: a marca de
            // `mark_missing_purchase_cost` refaz a foto.
            "select date, market_value, net_flow, income, coalesce(purchase_cost, 0) as purchase_cost,
                    quota_value, quotas, positions::text as positions, taken_at
               from portfolio_snapshots where portfolio_id = $1 and date < $2
              order by date desc limit 1",
        )
        .bind(portfolio.as_uuid())
        .bind(date)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Snapshot::try_from).transpose()?)
    }

    /// Troca a série da carteira a partir de `from` pelos dias dados, numa
    /// transação: some tudo de `from` em diante e entra o que foi refeito. Com
    /// `starts_on`, some também o que ficou antes do começo da série (o
    /// lançamento mais antigo foi apagado ou mudou de data).
    pub async fn replace_snapshots(
        &self,
        portfolio: PortfolioId,
        starts_on: Option<Date>,
        from: Date,
        days: &[Snapshot],
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "delete from portfolio_snapshots
              where portfolio_id = $1 and (date >= $2 or ($3::date is not null and date < $3))",
        )
        .bind(portfolio.as_uuid())
        .bind(from)
        .bind(starts_on)
        .execute(&mut *tx)
        .await?;
        // Em lotes: anos de série cabem, sem estourar o limite de parâmetros.
        for chunk in days.chunks(1000) {
            let mut positions = Vec::with_capacity(chunk.len());
            for day in chunk {
                positions.push(
                    serde_json::to_string(&day.positions)
                        .map_err(|e| StoreError::Invalid(format!("posicoes da foto: {e}")))?,
                );
            }
            let column = |f: fn(&Snapshot) -> Decimal| chunk.iter().map(f).collect::<Vec<_>>();
            sqlx::query(
                "insert into portfolio_snapshots
                    (user_id, portfolio_id, date, market_value, net_flow, income, quota_value, quotas,
                     positions, taken_at, purchase_cost)
                 select o.user_id, o.id, d, mv, nf, inc, qv, q, p::jsonb, t, pc
                   from portfolios o,
                        unnest($2::date[], $3::numeric[], $4::numeric[], $5::numeric[], $6::numeric[],
                               $7::numeric[], $8::text[], $9::timestamptz[], $10::numeric[])
                     as x (d, mv, nf, inc, qv, q, p, t, pc)
                  where o.id = $1",
            )
            .bind(portfolio.as_uuid())
            .bind(chunk.iter().map(|d| d.date).collect::<Vec<_>>())
            .bind(column(|d| d.market_value))
            .bind(column(|d| d.net_flow))
            .bind(column(|d| d.income))
            .bind(column(|d| d.quota.value))
            .bind(column(|d| d.quota.quotas))
            .bind(&positions)
            .bind(chunk.iter().map(|d| d.taken_at).collect::<Vec<_>>())
            .bind(column(|d| d.purchase_cost))
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Marca para refazer, desde a primeira foto sem o custo da compra, a série
    /// de cada carteira que tem foto assim. A carteira que já está marcada
    /// desde antes fica como está: remarcar trocaria o `marked_at` e a espera
    /// da reconstrução (`REBUILD_SETTLE`) nunca venceria.
    pub async fn mark_missing_purchase_cost(&self) -> Result<u64, StoreError> {
        let marked = sqlx::query(
            "select performance_mark_dirty(n.portfolio_id, n.since)
               from (select portfolio_id, min(date) as since
                       from portfolio_snapshots
                      where purchase_cost is null
                      group by portfolio_id) n
              where not exists (select 1 from performance_rebuilds r
                                 where r.portfolio_id = n.portfolio_id and r.dirty_since <= n.since)",
        )
        .execute(&self.pool)
        .await?;
        Ok(marked.rows_affected())
    }

    /// Apaga a série inteira da carteira (o livro ficou vazio).
    pub async fn clear_snapshots(&self, portfolio: PortfolioId) -> Result<(), StoreError> {
        sqlx::query("delete from portfolio_snapshots where portfolio_id = $1")
            .bind(portfolio.as_uuid())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// A série inteira da carteira, em ordem. O custo da compra nulo (foto de
    /// antes da 0045, que a reconstrução refaz) lê como zero.
    pub async fn snapshot_points(
        &self,
        portfolio: PortfolioId,
    ) -> Result<Vec<SnapshotPoint>, StoreError> {
        let rows: Vec<(Date, Decimal, Decimal, Decimal, Decimal, Decimal)> = sqlx::query_as(
            "select date, market_value, net_flow, income, coalesce(purchase_cost, 0), quota_value
               from portfolio_snapshots
              where portfolio_id = $1 order by date",
        )
        .bind(portfolio.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(date, market_value, net_flow, income, purchase_cost, quota_value)| {
                    SnapshotPoint {
                        date,
                        market_value,
                        net_flow,
                        income,
                        purchase_cost,
                        quota_value: quota_value.normalize(),
                    }
                },
            )
            .collect())
    }
}
