//! Imóveis dos FIIs: a tarefa que mantém em dia os imóveis que cada fundo
//! declara no informe trimestral da CVM. A regra está em
//! `domain::fund_properties`; o porquê de cada escolha, em
//! `docs/fundamentos.md` ("Imóveis do FII").
//!
//! **Fonte.** O arquivo anual do informe trimestral de FII nos dados abertos da
//! CVM (`dados.cvm.gov.br/dados/FII/DOC/INF_TRIMESTRAL/DADOS/`), o mesmo que os
//! fundamentos já leem para a vacância do fundo; aqui se guarda, de todos os
//! fundos do arquivo, cada trimestre do ano e cada imóvel (ver [`cvm`]).
//!
//! **Uma vez por dia, sem baixar à toa.** Cada arquivo é conferido com GET
//! condicional (a CVM responde 304 quando nada mudou), linha a linha (o pod tem
//! 192 MiB: o `.zip` de 2 MB vai para um arquivo temporário e só os imóveis
//! ficam na memória), reservado no banco para uma réplica só (`cvm_sources`) e gravado
//! numa transação curta com `pg_advisory_xact_lock`.
//!
//! **Fonte fora do ar não quebra nada.** A falha fica em
//! `cvm_sources.last_error`, o gravado continua valendo e a próxima tentativa
//! vem em 6 h.

pub mod cvm;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use time::{Date, Month, OffsetDateTime};

use crate::domain::income::today_in_brazil;
use crate::fundamentals::download::{self, FetchError, Opened, Validators};
use crate::fundamentals::{due_with, Mode, CLAIM_FOR};
use crate::store::fundamentals::SourceState;
use crate::store::Store;

/// De quanto em quanto tempo a tarefa confere o que venceu.
pub const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);

const CVM_BASE: &str = "https://dados.cvm.gov.br";

/// A chave do arquivo de um ano em `cvm_sources`.
pub fn key(year: i32) -> String {
    format!("fund_properties:{year}")
}

/// Os anos lidos numa rodada: o de agora e o anterior (a CVM mantém os dois em
/// dia, e o do ano que vai começar ainda não existe em janeiro).
pub fn years(year: i32) -> [i32; 2] {
    [year, year - 1]
}

/// O começo da janela guardada: 1º de janeiro do ano anterior. Informe mais
/// velho que isso (de uma janela anterior) é apagado ao gravar.
pub fn keep_from(year: i32) -> Date {
    Date::from_calendar_date(year - 1, Month::January, 1).unwrap_or(Date::MIN)
}

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoundReport {
    /// Arquivos lidos (baixados) e gravados.
    pub updated: usize,
    /// Arquivos que a CVM disse não terem mudado (304) ou que ainda não existem.
    pub unchanged: usize,
    pub failed: usize,
}

pub struct PropertiesService {
    store: Store,
    /// `None`: fontes externas desligadas; a tela mostra o que já está gravado.
    http: Option<reqwest::Client>,
    base: String,
}

impl PropertiesService {
    pub fn new(store: Store, http: reqwest::Client) -> Self {
        Self {
            store,
            http: Some(http),
            base: CVM_BASE.to_owned(),
        }
    }

    /// Sem fonte: nada é buscado, só o gravado é servido.
    pub fn disabled(store: Store) -> Self {
        Self {
            store,
            http: None,
            base: CVM_BASE.to_owned(),
        }
    }

    /// Para os testes apontarem a CVM para um servidor falso.
    pub fn with_base(mut self, base: &str) -> Self {
        base.trim_end_matches('/').clone_into(&mut self.base);
        self
    }

    pub fn enabled(&self) -> bool {
        self.http.is_some()
    }

    /// Uma rodada: os arquivos vencidos, só se alguma carteira tem FII.
    pub async fn round(&self, now: OffsetDateTime) -> RoundReport {
        let mut report = RoundReport::default();
        let Some(http) = &self.http else {
            return report;
        };
        match self.store.fundamentals_wanted().await {
            Ok(wanted) if wanted.funds.is_empty() => return report,
            Ok(_) => {}
            Err(error) => {
                tracing::error!(error = %error, "carteiras ilegiveis para os imoveis dos fundos");
                return report;
            }
        }
        let states = match self.store.cvm_source_states().await {
            Ok(states) => states,
            Err(error) => {
                tracing::error!(error = %error, "estado dos arquivos da CVM ilegivel");
                return report;
            }
        };
        let current = today_in_brazil(now).year();
        let nobody = BTreeSet::new();
        for year in years(current) {
            let key = key(year);
            if due_with(false, states.get(&key), &nobody, now).is_none() {
                continue;
            }
            let fresh = match self.store.claim_cvm_source(&key, now, CLAIM_FOR).await {
                Ok(Some(fresh)) => fresh,
                Ok(None) => continue,
                Err(error) => {
                    tracing::error!(source = %key, error = %error, "reserva do arquivo falhou");
                    continue;
                }
            };
            // A decisão que vale é a tomada com o estado lido ao reservar: outra
            // réplica pode ter lido o arquivo nesse meio-tempo.
            let Some(mode) = due_with(false, Some(&fresh), &nobody, now) else {
                if let Err(error) = self.store.release_cvm_source(&key).await {
                    tracing::error!(source = %key, error = %error, "reserva nao solta");
                }
                continue;
            };
            match self.read(http, year, current, &mode, &fresh, now).await {
                Ok(true) => {
                    report.updated += 1;
                    tracing::info!(source = %key, "imoveis dos fundos lidos");
                }
                Ok(false) => report.unchanged += 1,
                Err(reason) => {
                    report.failed += 1;
                    tracing::warn!(source = %key, reason = %reason, "imoveis dos fundos nao lidos");
                    if let Err(error) = self
                        .store
                        .record_cvm_source_failure(&key, now, &reason)
                        .await
                    {
                        tracing::error!(source = %key, error = %error, "falha nao registrada");
                    }
                }
            }
        }
        report
    }

    /// Lê o arquivo do ano e grava. `Ok(false)`: nada mudou (304, ou o arquivo
    /// do ano ainda não existe).
    async fn read(
        &self,
        http: &reqwest::Client,
        year: i32,
        current: i32,
        mode: &Mode,
        state: &SourceState,
        now: OffsetDateTime,
    ) -> Result<bool, String> {
        let key = key(year);
        let url = format!(
            "{}{}",
            self.base,
            crate::fundamentals::cvm::fund_quarterly_path(year)
        );
        let known = match mode {
            Mode::Revalidate => Some(&state.validators).filter(|v| !v.is_empty()),
            Mode::Full | Mode::Extend(_) => None,
        };
        let download = match download::open(http, &url, known).await {
            Ok(Opened::NotModified) => {
                self.store
                    .record_cvm_source_unchanged(&key, now)
                    .await
                    .map_err(|e| e.to_string())?;
                return Ok(false);
            }
            Ok(Opened::Body(download)) => download,
            Err(FetchError::NotFound) => {
                self.store
                    .record_cvm_source_absent(&key, &BTreeSet::new(), now)
                    .await
                    .map_err(|e| e.to_string())?;
                return Ok(false);
            }
            Err(error) => return Err(error.to_string()),
        };
        let validators: Validators = download.validators.clone();
        let parsed = download
            .parse(move |reader| cvm::parse_fund_properties(reader, year))
            .await
            .map_err(|e| e.to_string())?;
        if parsed.unknown_class > 0 {
            tracing::warn!(
                source = %key,
                properties = parsed.unknown_class,
                "imoveis de classe desconhecida ficaram de fora"
            );
        }
        self.store
            .save_fund_properties(&key, &parsed.quarters, &validators, keep_from(current), now)
            .await
            .map(|_| true)
            .map_err(|e| e.to_string())
    }

    /// A rodada periódica, até o processo encerrar: a primeira na hora.
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let report = self.round(OffsetDateTime::now_utc()).await;
                tracing::info!(
                    updated = report.updated,
                    unchanged = report.unchanged,
                    failed = report.failed,
                    "imoveis dos fundos conferidos"
                );
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn the_files_of_a_round_and_the_window_kept() {
        assert_eq!(years(2026), [2026, 2025]);
        assert_eq!(key(2026), "fund_properties:2026");
        assert_eq!(keep_from(2026), date!(2025 - 01 - 01));
        assert_eq!(keep_from(2027), date!(2026 - 01 - 01));
    }
}
