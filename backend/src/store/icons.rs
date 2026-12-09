//! Cache dos logos dos ativos (`asset_icons`, migração 0019): o SVG já saneado
//! de cada símbolo e o estado da última busca.
//!
//! A reserva dos símbolos a buscar ([`Store::claim_icons`]) é uma transação
//! curta sob um advisory lock transacional: o lock cai no commit e nenhuma
//! conexão fica presa durante a ida à rede. Quem chega depois enxerga a reserva
//! e pula o símbolo.

use std::collections::HashMap;

use time::OffsetDateTime;

use super::{decode_error, Store, StoreError};
use crate::domain::icon_fit::{svg_framing, Fit, Framing, Plate};

/// Como terminou a última tentativa de um símbolo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconOutcome {
    /// Reservado por uma réplica que ainda busca (ou que caiu no meio).
    Pending,
    Found,
    /// A fonte não tem logo para o símbolo (ou o arquivo foi recusado).
    Missing,
    /// Rede, limite ou token: tenta de novo em breve.
    Failed,
}

impl IconOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            IconOutcome::Pending => "pending",
            IconOutcome::Found => "found",
            IconOutcome::Missing => "missing",
            IconOutcome::Failed => "failed",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        [
            IconOutcome::Pending,
            IconOutcome::Found,
            IconOutcome::Missing,
            IconOutcome::Failed,
        ]
        .into_iter()
        .find(|o| o.as_str() == value)
    }
}

/// O que se sabe de um símbolo para decidir se busca de novo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconState {
    pub outcome: IconOutcome,
    pub attempted_at: Option<OffsetDateTime>,
    pub claimed_at: Option<OffsetDateTime>,
}

/// Um logo guardado, pronto para servir.
/// Um logo pronto para guardar: já saneado (SVG) ou reescrito (PNG), com o
/// encaixe decidido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconFile<'a> {
    pub content_type: &'a str,
    pub bytes: &'a [u8],
    /// `brapi` ou `fmp`.
    pub source: &'a str,
    pub url: &'a str,
    pub framing: Framing,
}

/// Uma entrada do índice de logos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconVersion {
    pub symbol: String,
    /// O `ETag` sem aspas.
    pub version: String,
    /// O encaixe decidido para esta versão; sem ele (logo de antes do encaixe,
    /// ou regravado por uma réplica antiga), o padrão do tipo.
    pub framing: Framing,
}

/// Um logo guardado cujo encaixe falta decidir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnframedIcon {
    pub symbol: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
    pub etag: String,
}

fn framing_of(content_type: &str, fit: Option<&str>, plate: Option<&str>) -> Framing {
    match fit.and_then(Fit::parse) {
        Some(Fit::Bleed) => Framing::BLEED,
        Some(Fit::Inset) => Framing::inset(plate.and_then(Plate::parse).unwrap_or(Plate::Light)),
        None => Framing::default_for(content_type),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredIcon {
    pub content_type: String,
    pub bytes: Vec<u8>,
    pub etag: String,
}

type StateRow = (
    String,
    String,
    Option<OffsetDateTime>,
    Option<OffsetDateTime>,
);

fn state_of(row: StateRow) -> Result<(String, IconState), sqlx::Error> {
    let (symbol, outcome, attempted_at, claimed_at) = row;
    let outcome = IconOutcome::parse(&outcome).ok_or_else(|| decode_error(&outcome))?;
    Ok((
        symbol,
        IconState {
            outcome,
            attempted_at,
            claimed_at,
        },
    ))
}

impl Store {
    /// Reserva, numa transação só, os símbolos de `symbols` que `is_due` manda
    /// buscar, e devolve só esses. Se outra réplica está reservando neste
    /// instante, devolve vazio (a próxima rodada confere de novo).
    pub async fn claim_icons(
        &self,
        symbols: &[String],
        lock_key: i64,
        now: OffsetDateTime,
        is_due: impl Fn(Option<&IconState>) -> bool,
    ) -> Result<Vec<String>, StoreError> {
        self.claim_icons_up_to(symbols, lock_key, now, usize::MAX, is_due)
            .await
    }

    /// Como [`Store::claim_icons`], reservando no máximo `limit` dos vencidos,
    /// na ordem dada (a prioridade de quem chama).
    pub async fn claim_icons_up_to(
        &self,
        symbols: &[String],
        lock_key: i64,
        now: OffsetDateTime,
        limit: usize,
        is_due: impl Fn(Option<&IconState>) -> bool,
    ) -> Result<Vec<String>, StoreError> {
        let mut tx = self.pool.begin().await?;
        let (locked,): (bool,) = sqlx::query_as("select pg_try_advisory_xact_lock($1)")
            .bind(lock_key)
            .fetch_one(&mut *tx)
            .await?;
        if !locked {
            return Ok(Vec::new());
        }
        let rows: Vec<StateRow> = sqlx::query_as(
            "select symbol, outcome, attempted_at, claimed_at
               from asset_icons where symbol = any($1)",
        )
        .bind(symbols)
        .fetch_all(&mut *tx)
        .await?;
        let states: HashMap<String, IconState> =
            rows.into_iter().map(state_of).collect::<Result<_, _>>()?;
        let due: Vec<String> = symbols
            .iter()
            .filter(|s| is_due(states.get(*s)))
            .take(limit)
            .cloned()
            .collect();
        if !due.is_empty() {
            sqlx::query(
                "insert into asset_icons (symbol, outcome, claimed_at)
                 select s, 'pending', $2 from unnest($1::text[]) as t (s)
                 on conflict (symbol) do update set claimed_at = excluded.claimed_at",
            )
            .bind(&due)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(due)
    }

    /// Larga a reserva dos símbolos que a rodada desistiu de buscar.
    pub async fn release_icon_claims(&self, symbols: &[String]) -> Result<(), StoreError> {
        sqlx::query("update asset_icons set claimed_at = null where symbol = any($1)")
            .bind(symbols)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Grava o logo (já saneado) e encerra a reserva.
    /// Guarda um SVG da brapi já saneado, com o encaixe decidido aqui.
    pub async fn save_icon(
        &self,
        symbol: &str,
        svg: &[u8],
        source_url: &str,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let file = IconFile {
            content_type: "image/svg+xml",
            bytes: svg,
            source: "brapi",
            url: source_url,
            framing: svg_framing(svg),
        };
        self.save_icon_file(symbol, &file, now).await
    }

    /// Guarda um logo pronto, com o tipo, a fonte e o encaixe da versão.
    pub async fn save_icon_file(
        &self,
        symbol: &str,
        file: &IconFile<'_>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into asset_icons
                 (symbol, outcome, content_type, bytes, source, source_url, fetched_at,
                  attempted_at, fit, plate, framed_etag)
             values ($1, 'found', $2, $3, $4, $5, $6, $6, $7, $8, md5($3))
             on conflict (symbol) do update set
                 outcome = 'found', content_type = excluded.content_type, bytes = excluded.bytes,
                 source = excluded.source, source_url = excluded.source_url,
                 fetched_at = excluded.fetched_at, attempted_at = excluded.attempted_at,
                 claimed_at = null, error = null, fit = excluded.fit, plate = excluded.plate,
                 framed_etag = excluded.framed_etag",
        )
        .bind(symbol)
        .bind(file.content_type)
        .bind(file.bytes)
        .bind(file.source)
        .bind(file.url)
        .bind(now)
        .bind(file.framing.fit.as_str())
        .bind(file.framing.plate.map(Plate::as_str))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Até `limit` logos guardados sem o encaixe da versão atual.
    pub async fn unframed_icons(&self, limit: i64) -> Result<Vec<UnframedIcon>, StoreError> {
        let rows: Vec<(String, String, Vec<u8>, String)> = sqlx::query_as(
            "select symbol, content_type, bytes, etag from asset_icons
              where bytes is not null and framed_etag is distinct from etag
              order by symbol limit $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(symbol, content_type, bytes, etag)| UnframedIcon {
                symbol,
                content_type,
                bytes,
                etag,
            })
            .collect())
    }

    /// Grava o encaixe decidido para a versão `etag` do logo (se os bytes
    /// mudaram no meio do caminho, não grava: a volta seguinte decide de novo).
    pub async fn save_icon_framing(
        &self,
        symbol: &str,
        etag: &str,
        framing: Framing,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "update asset_icons set fit = $3, plate = $4, framed_etag = $2
              where symbol = $1 and etag = $2",
        )
        .bind(symbol)
        .bind(etag)
        .bind(framing.fit.as_str())
        .bind(framing.plate.map(Plate::as_str))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// A fonte não tem (ou recusamos) o logo: apaga o que houvesse e encerra a
    /// reserva.
    pub async fn save_icon_missing(
        &self,
        symbol: &str,
        reason: &str,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let reason: String = reason.chars().take(300).collect();
        sqlx::query(
            "insert into asset_icons (symbol, outcome, attempted_at, error)
             values ($1, 'missing', $2, $3)
             on conflict (symbol) do update set
                 outcome = 'missing', content_type = null, bytes = null, source_url = null,
                 attempted_at = excluded.attempted_at, claimed_at = null, error = excluded.error",
        )
        .bind(symbol)
        .bind(now)
        .bind(reason)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// A busca falhou: guarda o motivo e encerra a reserva, sem tocar no logo
    /// que já houvesse (um logo velho vale mais que nenhum).
    pub async fn save_icon_failure(
        &self,
        symbol: &str,
        reason: &str,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let reason: String = reason.chars().take(300).collect();
        sqlx::query(
            "insert into asset_icons (symbol, outcome, attempted_at, error)
             values ($1, 'failed', $2, $3)
             on conflict (symbol) do update set
                 outcome = 'failed', attempted_at = excluded.attempted_at,
                 claimed_at = null, error = excluded.error",
        )
        .bind(symbol)
        .bind(now)
        .bind(reason)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// O logo guardado do símbolo, se há.
    pub async fn icon(&self, symbol: &str) -> Result<Option<StoredIcon>, StoreError> {
        let row: Option<(String, Vec<u8>, String)> = sqlx::query_as(
            "select content_type, bytes, etag from asset_icons
              where symbol = $1 and bytes is not null",
        )
        .bind(symbol)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(content_type, bytes, etag)| StoredIcon {
            content_type,
            bytes,
            etag,
        }))
    }

    /// Os símbolos com logo e a versão de cada um (o `ETag`), sem os bytes.
    pub async fn icon_versions(&self) -> Result<Vec<IconVersion>, StoreError> {
        type Row = (String, String, String, Option<String>, Option<String>, bool);
        let rows: Vec<Row> = sqlx::query_as(
            "select symbol, etag, content_type, fit, plate, framed_etag is not distinct from etag
               from asset_icons where bytes is not null order by symbol",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(symbol, version, content_type, fit, plate, current)| {
                let framing = if current {
                    framing_of(&content_type, fit.as_deref(), plate.as_deref())
                } else {
                    Framing::default_for(&content_type)
                };
                IconVersion {
                    symbol,
                    version,
                    framing,
                }
            })
            .collect())
    }

    /// O estado de um símbolo (o que a próxima rodada vai olhar).
    /// Os papéis do universo do mercado (a tabela do rastreador), dos mais
    /// negociados aos menos: a ordem em que os logos dele são buscados.
    pub async fn icon_universe(&self) -> Result<Vec<String>, StoreError> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "select symbol from market_screen order by liquidity desc nulls last, symbol",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(s,)| s).collect())
    }

    pub async fn icon_state(&self, symbol: &str) -> Result<Option<IconState>, StoreError> {
        let row: Option<StateRow> = sqlx::query_as(
            "select symbol, outcome, attempted_at, claimed_at from asset_icons where symbol = $1",
        )
        .bind(symbol)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(state_of).transpose()?.map(|(_, state)| state))
    }
}
