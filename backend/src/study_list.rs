//! A lista de estudo dos EUA (proposta de Metas § 4.3.6 e § 6.7, frente G):
//! até [`STUDY_LIST_LIMIT`] ações, REITs ou ETFs dos EUA por pessoa, que
//! ganham a régua (as respostas automáticas) e a renda por cota sem estar na
//! carteira.
//!
//! **Por que lista e não universo.** A SEC daria os balanços em lote, mas não
//! há preço em lote gratuito: o Yahoo é um papel por pedido, e milhares por
//! dia seriam frágeis e abusivos (`docs/fundamentos.md` § Limites). A lista
//! entra no conjunto "de alguém" que as tarefas **já** leem, com os limites de
//! sempre: a SEC (`companyfacts`, 40 empresas por volta, `SEC_USER_AGENT`) e o
//! N-PORT por `Store::sec_wanted_symbols`; o Yahoo de primeiro pregão por
//! `Store::us_instrument_candidates`; o de preço, de proventos e de
//! fechamentos pelas rodadas de cotação, de renda e da série diária
//! ([`tracked`]); as respostas automáticas pela tarefa da carteira
//! (`Store::us_auto_answer_subjects` e [`etf_symbols`]). Nenhum leitor novo.
//!
//! **A renda por cota** ([`refresh_income`]) sai da mesma função da carteira
//! (`market::income::history_income`, as cinco janelas do Yahoo, fator 0,70)
//! e vai para `market_income` com `market = 'us'`, refeita no fim de cada
//! rodada da renda (de hora em hora; o histórico do Yahoo vale um dia).
//!
//! **Estar na lista não é recomendação**: a pessoa estuda e responde o
//! questionário; papel de fora nunca recebe dinheiro num plano.

use std::collections::{BTreeMap, HashMap};

use time::OffsetDateTime;

use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::questionnaire::{checklist_for, identify, IdentityInputs, Resolution};
use crate::domain::strategy::yields::TaxOrigin;
use crate::domain::tax_book::TaxInstrument;
use crate::market::income::{history_income, HistoryPaper};
use crate::store::market_income::{IncomeMarket, PaperKind};
use crate::store::study_list::EtfRead;
pub use crate::store::study_list::STUDY_LIST_LIMIT;
use crate::store::us_fundamentals::UsStored;
use crate::store::{Store, StoreError};

/// Os tipos que a lista grava em `market_income` (todos os dos EUA).
pub const US_KINDS: [PaperKind; 3] = [PaperKind::Stock, PaperKind::Reit, PaperKind::Etf];

/// O estado da leitura de um papel da lista (o contrato da API).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StudyStatus {
    /// A primeira leitura ainda não terminou (em até um dia).
    Pending,
    /// A SEC já foi lida: o papel tem régua.
    Ready,
    /// A leitura da SEC está desligada (sem `SEC_USER_AGENT`): fora da régua.
    SecDisabled,
    /// A SEC não tem o papel (ou não tem balanço em XBRL): fora da régua.
    NoSecData,
}

/// O estado de uma empresa ou REIT pelo que a SEC guardou.
pub fn company_status(stored: Option<&UsStored>) -> StudyStatus {
    match stored {
        None | Some(UsStored::Pending) => StudyStatus::Pending,
        Some(UsStored::Ready(_)) => StudyStatus::Ready,
        Some(UsStored::Disabled(_)) => StudyStatus::SecDisabled,
        Some(UsStored::NotInSec | UsStored::NoFacts) => StudyStatus::NoSecData,
    }
}

/// O estado de um ETF pela leitura dos fundos da SEC.
pub fn etf_status(sec_disabled: bool, read: Option<EtfRead>) -> StudyStatus {
    if sec_disabled {
        return StudyStatus::SecDisabled;
    }
    match read {
        Some(EtfRead::Ready) => StudyStatus::Ready,
        Some(EtfRead::NotInSec) => StudyStatus::NoSecData,
        Some(EtfRead::Pending) | None => StudyStatus::Pending,
    }
}

/// O tipo de um papel: ETF pelo `instrumentType` do Yahoo (a regra do
/// cadastro, `domain::questionnaire::identify`); senão, REIT ou ação pela
/// classe escolhida.
pub fn paper_kind(instrument_type: Option<&str>, class: AssetClass) -> PaperKind {
    if instrument_type == Some("ETF") {
        PaperKind::Etf
    } else if class == AssetClass::UsReits {
        PaperKind::Reit
    } else {
        PaperKind::Stock
    }
}

/// Os papéis das listas de todo mundo, para as rodadas de cotação, de renda e
/// da série diária (o Yahoo).
pub async fn tracked(store: &Store) -> Result<Vec<(Market, String)>, StoreError> {
    let mut out: Vec<(Market, String)> = store
        .study_list_symbols()
        .await?
        .into_iter()
        .map(|(symbol, _)| (Market::Us, symbol))
        .collect();
    out.dedup();
    Ok(out)
}

/// Os papéis das listas que o Yahoo diz serem ETF: entram nas respostas
/// automáticas de ETF (`auto_answers::etf_subjects`).
pub async fn etf_symbols(store: &Store) -> Result<Vec<String>, StoreError> {
    let symbols: Vec<String> = tracked(store).await?.into_iter().map(|(_, s)| s).collect();
    let instruments = store.us_instruments(&symbols).await?;
    Ok(symbols
        .into_iter()
        .filter(|s| {
            instruments
                .get(s)
                .and_then(|i| i.instrument_type.as_deref())
                == Some("ETF")
        })
        .collect())
}

/// Os papéis das listas como a renda por cota os lê: um por símbolo (REIT se
/// alguém o pôs como REIT), o código do Yahoo é o próprio e a retenção é a
/// dos EUA (30%).
pub async fn papers(store: &Store) -> Result<Vec<HistoryPaper>, StoreError> {
    let mut classes: BTreeMap<String, AssetClass> = BTreeMap::new();
    for (symbol, class) in store.study_list_symbols().await? {
        let entry = classes.entry(symbol).or_insert(class);
        if class == AssetClass::UsReits {
            *entry = class;
        }
    }
    let symbols: Vec<String> = classes.keys().cloned().collect();
    let instruments = store.us_instruments(&symbols).await?;
    Ok(classes
        .into_iter()
        .filter_map(|(symbol, class)| {
            let provider_symbol = Market::Us.quote_symbol(&symbol)?;
            let instrument = instruments
                .get(&symbol)
                .and_then(|i| i.instrument_type.as_deref());
            Some(HistoryPaper {
                kind: paper_kind(instrument, class),
                origin: TaxOrigin::UsEquity,
                provider_symbol,
                symbol,
            })
        })
        .collect())
}

/// Refaz a renda por cota dos papéis das listas e troca as linhas dos EUA numa
/// transação (quem saiu de todas as listas sai da tabela). Papel sem histórico
/// do Yahoo lido ainda fica sem linha: a tela diz "ainda sem dado". Nada vai à
/// rede. Devolve quantas linhas gravou.
pub async fn refresh_income(store: &Store, now: OffsetDateTime) -> Result<usize, StoreError> {
    let papers = papers(store).await?;
    let rows = history_income(store, IncomeMarket::Us, &papers, now).await?;
    store
        .replace_market_income(IncomeMarket::Us, &US_KINDS, &rows)
        .await
}

/// O questionário de um papel dos EUA fora da carteira: o do mesmo papel
/// cadastrado na classe, pela identificação do cadastro (ETF pelo Yahoo).
pub fn resolution(symbol: &str, class: AssetClass, name: &str, kind: PaperKind) -> Resolution {
    let tax = TaxInstrument::default_for(class, false, Some(symbol), name);
    let identity = identify(&IdentityInputs {
        class,
        market: Market::Us,
        symbol: Some(symbol),
        display_name: name,
        tax_instrument: tax,
        b3_listing: None,
        us_instrument: (kind == PaperKind::Etf).then_some("ETF"),
    });
    checklist_for(class, Market::Us, tax, identity, None, false)
}

/// Um papel dos EUA como a régua e a cesta o leem: o tipo, o estado da
/// leitura da SEC e o cadastro (CIK e SIC, quando lidos).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsReading {
    pub kind: PaperKind,
    pub status: StudyStatus,
    pub cik: Option<i32>,
    pub sic: Option<String>,
    pub name: Option<String>,
}

/// O tipo, o estado e o cadastro de cada papel (símbolo, classe), sem os
/// balanços: três consultas, nada vai à rede.
pub async fn readings(
    store: &Store,
    entries: &[(String, AssetClass)],
) -> Result<HashMap<String, UsReading>, StoreError> {
    let kinds = kinds(store, entries).await?;
    let is_etf = |s: &String| kinds.get(s) == Some(&PaperKind::Etf);
    let companies: Vec<String> = entries
        .iter()
        .map(|(s, _)| s.clone())
        .filter(|s| !is_etf(s))
        .collect();
    let etfs: Vec<String> = entries
        .iter()
        .map(|(s, _)| s.clone())
        .filter(|s| is_etf(s))
        .collect();
    let stored = store.us_readings(&companies).await?;
    let etf_reads = store.study_etf_reads(&etfs).await?;
    let etf_disabled = !etfs.is_empty()
        && store
            .etf_source(crate::store::etf_data::SEC_KEY)
            .await?
            .disabled_reason
            .is_some();
    Ok(entries
        .iter()
        .map(|(symbol, _)| {
            let kind = kinds.get(symbol).copied().unwrap_or(PaperKind::Stock);
            let record = stored.get(symbol);
            let filer = match record {
                Some(UsStored::Ready(r)) => Some(&r.filer),
                _ => None,
            };
            let status = if kind == PaperKind::Etf {
                etf_status(etf_disabled, etf_reads.get(symbol).copied())
            } else {
                company_status(record)
            };
            let reading = UsReading {
                kind,
                status,
                cik: filer.map(|f| f.cik),
                sic: filer.and_then(|f| f.sic.clone()),
                name: filer.map(|f| f.name.clone()),
            };
            (symbol.clone(), reading)
        })
        .collect())
}

/// O tipo de cada papel de uma lista, pelo Yahoo e pela classe.
pub async fn kinds(
    store: &Store,
    entries: &[(String, AssetClass)],
) -> Result<HashMap<String, PaperKind>, StoreError> {
    let symbols: Vec<String> = entries.iter().map(|(s, _)| s.clone()).collect();
    let instruments = store.us_instruments(&symbols).await?;
    Ok(entries
        .iter()
        .map(|(symbol, class)| {
            let instrument = instruments
                .get(symbol)
                .and_then(|i| i.instrument_type.as_deref());
            (symbol.clone(), paper_kind(instrument, *class))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_comes_from_the_yahoo_type_then_from_the_class() {
        assert_eq!(
            paper_kind(Some("ETF"), AssetClass::IntlStocks),
            PaperKind::Etf
        );
        assert_eq!(paper_kind(Some("ETF"), AssetClass::UsReits), PaperKind::Etf);
        assert_eq!(
            paper_kind(Some("EQUITY"), AssetClass::UsReits),
            PaperKind::Reit
        );
        assert_eq!(paper_kind(None, AssetClass::IntlStocks), PaperKind::Stock);
        assert!(US_KINDS.contains(&PaperKind::Etf));
        assert!(!US_KINDS.contains(&PaperKind::Fund));
    }

    #[test]
    fn a_company_status_follows_what_the_sec_stored() {
        assert_eq!(company_status(None), StudyStatus::Pending);
        assert_eq!(
            company_status(Some(&UsStored::Pending)),
            StudyStatus::Pending
        );
        assert_eq!(
            company_status(Some(&UsStored::Disabled("sem SEC_USER_AGENT".into()))),
            StudyStatus::SecDisabled
        );
        assert_eq!(
            company_status(Some(&UsStored::NotInSec)),
            StudyStatus::NoSecData
        );
        assert_eq!(
            company_status(Some(&UsStored::NoFacts)),
            StudyStatus::NoSecData
        );
    }

    #[test]
    fn an_etf_status_follows_the_fund_reading() {
        assert_eq!(
            etf_status(true, Some(EtfRead::Ready)),
            StudyStatus::SecDisabled
        );
        assert_eq!(etf_status(false, Some(EtfRead::Ready)), StudyStatus::Ready);
        assert_eq!(
            etf_status(false, Some(EtfRead::NotInSec)),
            StudyStatus::NoSecData
        );
        assert_eq!(etf_status(false, None), StudyStatus::Pending);
        assert_eq!(
            etf_status(false, Some(EtfRead::Pending)),
            StudyStatus::Pending
        );
    }
}
