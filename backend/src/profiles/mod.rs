//! O cadastro de qualquer papel para a página do ativo ("A empresa", "O
//! fundo"): a tarefa que lê as fontes e grava em `profile_fetches`; a rota só
//! lê o banco (`http::profile`). Fontes:
//!
//! - **B3** (`b3`): o `GetDetail` da companhia, pelo código CVM do emissor;
//! - **SEC** (`sec`): a parte cadastral da `submissions`, gravada pela leitura
//!   dos fundamentos dos EUA (`crate::sec`), sem pedido a mais;
//! - **Yahoo** (`yahoo`): o `assetProfile`, reserva da SEC para descrição,
//!   site e funcionários (a SEC nunca tem funcionários e quase nunca tem
//!   descrição), lido no servidor;
//! - **CVM** (`cvm_fund`): a parte cadastral do informe mensal dos FIIs, um
//!   arquivo para todos, lido uma vez por mês.
//!
//! A página aberta pede a leitura (`profile_requests`); a tarefa atende em até
//! um minuto. O que já foi lido é renovado depois de [`RENEW_AFTER`], poucos
//! por volta. Falha nunca apaga a leitura boa e espera [`RETRY_AFTER`]. Só uma
//! réplica por vez (`job_leases`, [`LOCK_KEY`]).

pub mod b3;
pub mod cvm_funds;
pub mod yahoo;

use std::sync::Arc;
use std::time::Duration;

use time::OffsetDateTime;

use crate::domain::asset_class::Market;
use crate::domain::market::Kind;
use crate::store::profiles::{FetchStatus, ProfileFetch};
use crate::store::{Store, StoreError};

use b3::CompanyDetailSource;
use cvm_funds::FundRegistrySource;
use yahoo::AssetProfileSource;

/// A vez da tarefa entre as réplicas.
pub const LOCK_KEY: i64 = 0x50_52_55_4d_4f_43;
/// De quanto em quanto tempo a tarefa olha os pedidos.
pub const CHECK_EVERY: Duration = Duration::from_secs(60);
/// Quanto um cadastro lido vale antes de ser renovado.
pub const RENEW_AFTER: time::Duration = time::Duration::days(30);
/// Quanto esperar depois de uma falha.
pub const RETRY_AFTER: time::Duration = time::Duration::hours(1);
/// Quanto esperar depois de uma falha do informe da CVM (um arquivo grande).
const FILE_RETRY_AFTER: time::Duration = time::Duration::hours(6);
const REQUESTS_PER_ROUND: i64 = 40;
const RENEW_PER_ROUND: i64 = 10;

/// O que uma volta fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoundReport {
    pub fetched: usize,
    pub failures: usize,
    pub funds: usize,
}

pub struct ProfileService {
    store: Store,
    b3: Option<Arc<dyn CompanyDetailSource>>,
    yahoo: Option<Arc<dyn AssetProfileSource>>,
    funds: Option<Arc<dyn FundRegistrySource>>,
    pause: Duration,
}

/// Se a chave precisa ser lida agora: nunca lida, lida há mais de
/// [`RENEW_AFTER`], ou só com falha, e sem tentativa nas últimas
/// [`RETRY_AFTER`].
pub fn due(fetch: Option<&ProfileFetch>, now: OffsetDateTime) -> bool {
    let Some(fetch) = fetch else {
        return true;
    };
    if now - fetch.attempted_at < RETRY_AFTER {
        return false;
    }
    match fetch.status {
        FetchStatus::Failed => true,
        FetchStatus::Found | FetchStatus::Missing => {
            fetch.fetched_at.is_none_or(|at| now - at >= RENEW_AFTER)
        }
    }
}

impl ProfileService {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            b3: None,
            yahoo: None,
            funds: None,
            pause: Duration::from_millis(300),
        }
    }

    pub fn with_b3(mut self, source: Arc<dyn CompanyDetailSource>) -> Self {
        self.b3 = Some(source);
        self
    }

    pub fn with_yahoo(mut self, source: Arc<dyn AssetProfileSource>) -> Self {
        self.yahoo = Some(source);
        self
    }

    pub fn with_funds(mut self, source: Arc<dyn FundRegistrySource>) -> Self {
        self.funds = Some(source);
        self
    }

    /// Para os testes não esperarem entre um pedido e outro.
    pub fn with_pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }

    pub fn enabled(&self) -> bool {
        self.b3.is_some() || self.yahoo.is_some() || self.funds.is_some()
    }

    /// Uma volta: os pedidos das páginas, a renovação e o informe da CVM.
    pub async fn round(&self, now: OffsetDateTime) -> Result<RoundReport, StoreError> {
        self.store
            .set_profile_source_disabled("b3", self.b3.is_none())
            .await?;
        self.store
            .set_profile_source_disabled("yahoo", self.yahoo.is_none())
            .await?;
        self.store
            .set_profile_source_disabled("cvm_fund", self.funds.is_none())
            .await?;
        let Some(lock) = self.store.try_job_lock(LOCK_KEY).await? else {
            return Ok(RoundReport::default());
        };
        let result = self.round_locked(now).await;
        lock.release().await;
        result
    }

    async fn round_locked(&self, now: OffsetDateTime) -> Result<RoundReport, StoreError> {
        let mut report = RoundReport::default();
        for (market, symbol, requested_at) in
            self.store.profile_requests(REQUESTS_PER_ROUND).await?
        {
            match market.as_str() {
                "b3" => self.b3_request(&symbol, now, &mut report).await?,
                _ => self.us_request(&symbol, now, &mut report).await?,
            }
            self.store
                .drop_profile_request(&market, &symbol, requested_at)
                .await?;
        }
        let stale_before = now - RENEW_AFTER;
        let retry_before = now - RETRY_AFTER;
        if self.b3.is_some() {
            for issuer in self
                .store
                .stale_profiles("b3", stale_before, retry_before, RENEW_PER_ROUND)
                .await?
            {
                self.fetch_b3(&issuer, now, &mut report).await?;
            }
        }
        if self.yahoo.is_some() {
            for symbol in self
                .store
                .stale_profiles("yahoo", stale_before, retry_before, RENEW_PER_ROUND)
                .await?
            {
                self.fetch_yahoo(&symbol, now, &mut report).await?;
            }
        }
        self.read_funds(now, &mut report).await?;
        Ok(report)
    }

    /// O pedido de um papel da B3: a companhia vai à B3 (o FII sai do que a
    /// CVM e a B3 já guardaram).
    async fn b3_request(
        &self,
        symbol: &str,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        if self.b3.is_none() {
            return Ok(());
        }
        let kind = self
            .store
            .market_screen_rows(&[symbol.to_owned()])
            .await?
            .remove(symbol)
            .map(|row| row.kind);
        if !matches!(kind, Some(Kind::Stock | Kind::Unit)) {
            return Ok(());
        }
        let Some(issuer) = symbol.get(..4) else {
            return Ok(());
        };
        let known = self
            .store
            .profile_fetches("b3", &[issuer.to_owned()])
            .await?
            .remove(issuer);
        if due(known.as_ref(), now) {
            self.fetch_b3(issuer, now, report).await?;
        }
        Ok(())
    }

    async fn fetch_b3(
        &self,
        issuer: &str,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        let Some(source) = &self.b3 else {
            return Ok(());
        };
        let code = self
            .store
            .issuer_codes(&[issuer.to_owned()])
            .await?
            .remove(issuer);
        let cvm_code = match code {
            // A B3 ainda não deu o código do emissor: a rodada do mercado traz.
            None
            | Some(crate::store::fundamentals::IssuerCode {
                fetched_at: None, ..
            }) => return Ok(()),
            Some(crate::store::fundamentals::IssuerCode { cvm_code: None, .. }) => {
                return self.store.save_profile("b3", issuer, None, now).await;
            }
            Some(crate::store::fundamentals::IssuerCode {
                cvm_code: Some(code),
                ..
            }) => code,
        };
        tokio::time::sleep(self.pause).await;
        match source.detail(cvm_code).await {
            Ok(found) => {
                let value = found.and_then(|f| serde_json::to_value(f).ok());
                self.store
                    .save_profile("b3", issuer, value.as_ref(), now)
                    .await?;
                report.fetched += 1;
            }
            Err(error) => {
                tracing::warn!(issuer, error = %error, "cadastro da B3 nao lido");
                self.store
                    .record_profile_failure("b3", issuer, &error, now)
                    .await?;
                report.failures += 1;
            }
        }
        Ok(())
    }

    /// O pedido de um papel dos EUA: o Yahoo, reserva da SEC (a SEC é lida
    /// pela tarefa dos fundamentos, que a página já pediu).
    async fn us_request(
        &self,
        symbol: &str,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        if self.yahoo.is_none() {
            return Ok(());
        }
        let Some(quote) = Market::Us.quote_symbol(symbol) else {
            return Ok(());
        };
        let known = self
            .store
            .profile_fetches("yahoo", std::slice::from_ref(&quote))
            .await?
            .remove(&quote);
        if due(known.as_ref(), now) {
            self.fetch_yahoo(&quote, now, report).await?;
        }
        Ok(())
    }

    async fn fetch_yahoo(
        &self,
        symbol: &str,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        let Some(source) = &self.yahoo else {
            return Ok(());
        };
        tokio::time::sleep(self.pause).await;
        match source.profile(symbol).await {
            Ok(found) => {
                let value = found.and_then(|f| serde_json::to_value(f).ok());
                self.store
                    .save_profile("yahoo", symbol, value.as_ref(), now)
                    .await?;
                report.fetched += 1;
            }
            Err(error) => {
                tracing::warn!(symbol, error = %error, "cadastro do Yahoo nao lido");
                self.store
                    .record_profile_failure("yahoo", symbol, &error, now)
                    .await?;
                report.failures += 1;
            }
        }
        Ok(())
    }

    /// O informe da CVM: lido se nunca foi, ou há mais de [`RENEW_AFTER`], sem
    /// falha nas últimas [`FILE_RETRY_AFTER`].
    async fn read_funds(
        &self,
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        let Some(source) = &self.funds else {
            return Ok(());
        };
        let state = self
            .store
            .profile_sources()
            .await?
            .remove("cvm_fund")
            .unwrap_or_default();
        let fresh = state.read_at.is_some_and(|at| now - at < RENEW_AFTER);
        let failed_recently = state.last_error.is_some()
            && state
                .attempted_at
                .is_some_and(|at| now - at < FILE_RETRY_AFTER);
        if fresh || failed_recently {
            return Ok(());
        }
        match source.registry().await {
            Ok(found) => {
                let values: Vec<(String, serde_json::Value)> = found
                    .into_iter()
                    .filter_map(|(cnpj, f)| Some((cnpj, serde_json::to_value(f).ok()?)))
                    .collect();
                self.store.save_profiles("cvm_fund", &values, now).await?;
                self.store
                    .record_profile_source("cvm_fund", None, now)
                    .await?;
                report.funds = values.len();
            }
            Err(error) => {
                tracing::warn!(error = %error, "informe da CVM nao lido para o cadastro");
                self.store
                    .record_profile_source("cvm_fund", Some(&error), now)
                    .await?;
                report.failures += 1;
            }
        }
        Ok(())
    }

    /// A volta periódica, até o processo encerrar (a primeira na hora).
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.round(OffsetDateTime::now_utc()).await {
                    Ok(report) if report.fetched + report.failures + report.funds > 0 => {
                        tracing::info!(
                            fetched = report.fetched,
                            failures = report.failures,
                            funds = report.funds,
                            "cadastros dos ativos conferidos"
                        );
                    }
                    Ok(_) => {}
                    Err(error) => tracing::warn!(error = %error, "cadastros nao conferidos"),
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    const NOW: OffsetDateTime = datetime!(2026-12-09 12:00 UTC);

    fn fetch(
        status: FetchStatus,
        fetched_days: Option<i64>,
        attempted_minutes: i64,
    ) -> ProfileFetch {
        ProfileFetch {
            status,
            profile: None,
            fetched_at: fetched_days.map(|d| NOW - time::Duration::days(d)),
            attempted_at: NOW - time::Duration::minutes(attempted_minutes),
            last_error: None,
        }
    }

    #[test]
    fn a_profile_is_read_once_a_month_and_waits_after_a_failure() {
        assert!(due(None, NOW));
        assert!(!due(
            Some(&fetch(FetchStatus::Found, Some(2), 2 * 24 * 60)),
            NOW
        ));
        assert!(due(
            Some(&fetch(FetchStatus::Found, Some(31), 31 * 24 * 60)),
            NOW
        ));
        assert!(due(
            Some(&fetch(FetchStatus::Missing, Some(31), 31 * 24 * 60)),
            NOW
        ));
        // Falhou há 10 minutos: espera; há 2 horas: tenta de novo.
        assert!(!due(Some(&fetch(FetchStatus::Failed, None, 10)), NOW));
        assert!(due(Some(&fetch(FetchStatus::Failed, None, 120)), NOW));
        // Leitura velha, mas uma tentativa (que falhou) agora há pouco: espera.
        assert!(!due(Some(&fetch(FetchStatus::Found, Some(40), 10)), NOW));
    }
}
