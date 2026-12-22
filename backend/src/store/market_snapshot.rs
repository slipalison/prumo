//! Uma leitura do mercado de uma vez só (docs/mercado.md § Rodada): a rodada
//! da tabela, os retornos no período e a página do Rastreador numa transação
//! `repeatable read` só de leitura. A tarefa troca a tabela e os retornos numa
//! transação (`replace_market_screen_and_returns`); quem lia cada um num
//! comando solto podia ler a rodada de um pregão e os benchmarks do seguinte
//! (o falso `benchmark_unavailable`, ou o padrão sem número). Aqui todo
//! comando vê o banco como estava no primeiro.
//!
//! A transação segura uma conexão do pool: quem lê o resto (as marcas e as
//! notas da pessoa) fecha a leitura antes ([`MarketSnapshot::finish`]), para
//! nunca esperar uma segunda conexão com a primeira presa.

use std::collections::HashMap;

use rust_decimal::Decimal;
use sqlx::{Postgres, Transaction};
use time::Date;

use super::etf::etf_listings;
use super::market::{
    screen_facets, screen_page, screen_rows, screen_run, session_statuses, Facets, ScreenLine,
    ScreenRun,
};
use super::market_returns::{benchmark_returns, returns, MarketBenchmarkReturn, MarketReturn};
use super::seal::universe_facts;
use super::{Store, StoreError};
use crate::domain::market::{Criteria, ScreenRow, Universe};
use crate::domain::questionnaire::B3EtfListing;
use crate::domain::returns::{ReturnPeriod, Sessions, Window};
use crate::domain::seal::facts::PaperFacts;

/// As leituras do mercado numa transação só (`Store::market_snapshot`).
pub struct MarketSnapshot {
    tx: Transaction<'static, Postgres>,
}

impl Store {
    /// Abre a leitura de uma vez só: `repeatable read`, só de leitura (a
    /// fotografia é a do primeiro comando).
    pub async fn market_snapshot(&self) -> Result<MarketSnapshot, StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("set transaction isolation level repeatable read, read only")
            .execute(&mut *tx)
            .await?;
        Ok(MarketSnapshot { tx })
    }
}

impl MarketSnapshot {
    /// A última montagem da tabela (`Store::market_screen_run`).
    pub async fn screen_run(&mut self) -> Result<ScreenRun, StoreError> {
        screen_run(&mut self.tx).await
    }

    /// Os retornos guardados dos índices num período.
    pub async fn benchmark_returns(
        &mut self,
        period: ReturnPeriod,
    ) -> Result<Vec<MarketBenchmarkReturn>, StoreError> {
        benchmark_returns(&mut self.tx, period).await
    }

    /// Os retornos guardados de um período, por símbolo.
    pub async fn returns(
        &mut self,
        period: ReturnPeriod,
        symbols: &[String],
    ) -> Result<HashMap<String, MarketReturn>, StoreError> {
        returns(&mut self.tx, period, symbols).await
    }

    /// As linhas da tabela dos símbolos dados.
    pub async fn screen_rows(
        &mut self,
        symbols: &[String],
    ) -> Result<HashMap<String, ScreenRow>, StoreError> {
        screen_rows(&mut self.tx, symbols).await
    }

    /// A lista de ETFs da B3, pela sigla do emissor.
    pub async fn etf_listings(&mut self) -> Result<HashMap<String, B3EtfListing>, StoreError> {
        etf_listings(&mut self.tx).await
    }

    /// O estado dos pregões de `[from, to]` para a conta (a base comum: todo
    /// pregão lido conta, com qualquer versão do universo).
    pub async fn session_statuses(&mut self, from: Date, to: Date) -> Result<Sessions, StoreError> {
        session_statuses(&mut self.tx, from, to, false, 1).await
    }

    /// Uma página do Rastreador, com o retorno da janela `window` (a da
    /// rodada; outra janela conta como ainda não calculada).
    pub async fn screen_page(
        &mut self,
        criteria: &Criteria,
        window: Option<Window>,
        excess_over: Option<Decimal>,
        hidden: &[String],
        limit: i64,
        offset: i64,
    ) -> Result<(i64, Vec<ScreenLine>), StoreError> {
        screen_page(
            &mut self.tx,
            criteria,
            window,
            excess_over,
            hidden,
            limit,
            offset,
        )
        .await
    }

    /// Os setores, os segmentos e quantos esperam o retorno na janela
    /// `window` do período.
    pub async fn screen_facets(
        &mut self,
        universe: Universe,
        period: ReturnPeriod,
        window: Option<Window>,
    ) -> Result<Facets, StoreError> {
        screen_facets(&mut self.tx, universe, period, window).await
    }

    /// Os fatos do Selo Prumo dos papéis do universo, sem nada da pessoa; quem
    /// a tarefa ainda não calculou fica de fora.
    pub async fn seal_facts(
        &mut self,
        universe: Universe,
    ) -> Result<HashMap<String, PaperFacts>, StoreError> {
        universe_facts(&mut *self.tx, universe).await
    }

    /// Fecha a leitura e solta a conexão.
    pub async fn finish(self) -> Result<(), StoreError> {
        self.tx.commit().await?;
        Ok(())
    }
}
