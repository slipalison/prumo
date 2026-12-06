//! Respostas automáticas do universo (proposta de Metas § 4.3 e § 6.4): o
//! cache `auto_answers` (por símbolo, igual para todo mundo) passa a ter os
//! papéis de fora da carteira, para a régua "Seus critérios" e a cesta.
//!
//! **À parte da tarefa de 10 minutos da carteira** (`crate::auto_answers`): os
//! sujeitos dela não mudam, e ela não fica mais lenta. Esta rodada pula os
//! símbolos que a da carteira já calcula e reusa as mesmas peças
//! (`auto_answers::subject_for`, `domain::auto_answers::answers`,
//! `Store::save_auto_answers`): o mesmo papel responde igual dentro e fora da
//! carteira.
//!
//! **Os sujeitos** são um `enum` ([`UniverseSubject`]): a frente D põe as
//! ações, units e FIIs da B3 (a tabela do rastreador); a frente F, os ETFs da
//! lista da B3 (`etf_b3_listing`, ~244) que nenhuma carteira tem, pela mesma
//! leitura da carteira (`auto_answers::etf_subject` com o mercado B3 e
//! `domain::auto_answers::etf_answers`). Os EUA (frente G) entram pela lista
//! de estudo na tarefa da carteira (`us_auto_answer_subjects`), não aqui.
//!
//! **O ETF de fora como a régua o vê** ([`OutsideEtf`], [`b3_etfs`]): a
//! classe que o cadastro sugeriria (`domain::questionnaire::suggested_etf_class`),
//! o questionário do mesmo ETF cadastrado nela sem escolha de tipo (o caminho
//! do cadastro, `questionnaire::Identities::resolve`) e o índice da regra "um
//! por índice" da cesta (`domain::etf_metrics::index_key`).

use std::collections::BTreeSet;

use rust_decimal::Decimal;

use crate::auto_answers::{etf_subject, etf_subjects, subject_for};
use crate::domain::asset_class::AssetClass;
use crate::domain::auto_answers::{self, AutoRule, Outcome};
use crate::domain::ceiling::CeilingChoice;
use crate::domain::etf_metrics::{index_key, IndexKey};
use crate::domain::market::Kind;
use crate::domain::questionnaire::{
    suggested_etf_class, B3EtfListing, EtfType, EtfVenue, Questionnaire, Resolution,
};
use crate::domain::tax_book::TaxInstrument;
use crate::etf_data::b3::EtfKind;
use crate::market::income::class_of;
use crate::questionnaire::Identities;
use crate::store::etf_data::B3EtfPaper;
use crate::store::{Asset, Store, StoreError};

/// Um papel de fora da carteira que ganha respostas automáticas.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum UniverseSubject {
    /// Ação, unit ou FII do universo da B3 (frente D): o questionário da
    /// classe (empresas ou imóveis).
    B3 { symbol: String, class: AssetClass },
    /// ETF da lista da B3 (frente F): o questionário de ETF, pelo código de
    /// negociação.
    Etf { symbol: String },
}

impl UniverseSubject {
    /// A chave do cache (`auto_answers.symbol`).
    pub fn symbol(&self) -> &str {
        match self {
            UniverseSubject::B3 { symbol, .. } | UniverseSubject::Etf { symbol } => symbol,
        }
    }
}

/// Os papéis do universo que a tarefa da carteira **não** calcula, pelo
/// símbolo: as ações, units e FIIs da tabela do rastreador e os ETFs da lista
/// da B3.
pub async fn universe_subjects(store: &Store) -> Result<Vec<UniverseSubject>, StoreError> {
    let portfolio: std::collections::BTreeSet<String> = store
        .auto_answer_subjects()
        .await?
        .into_iter()
        .map(|(symbol, _)| symbol)
        .collect();
    let mut out: Vec<UniverseSubject> = store
        .universe_papers()
        .await?
        .into_iter()
        .filter(|p| !portfolio.contains(&p.symbol))
        .filter_map(|p| {
            let kind = Kind::parse(&p.kind)?;
            Some(UniverseSubject::B3 {
                symbol: p.symbol,
                class: class_of(kind),
            })
        })
        .collect();
    // Os ETFs: os de alguma carteira a tarefa dela já calcula (pelo mesmo
    // símbolo, com as mesmas regras).
    let held_etfs: BTreeSet<String> = etf_subjects(store)
        .await?
        .into_iter()
        .map(|(symbol, _)| symbol)
        .collect();
    out.extend(
        store
            .b3_etf_papers()
            .await?
            .into_iter()
            .filter(|p| !held_etfs.contains(&p.symbol))
            .map(|p| UniverseSubject::Etf { symbol: p.symbol }),
    );
    out.sort();
    out.dedup();
    Ok(out)
}

/// As respostas de um sujeito, do que está guardado (nada vai à rede).
pub async fn answer(
    store: &Store,
    subject: &UniverseSubject,
    today: time::Date,
) -> Result<Vec<(AutoRule, Outcome)>, StoreError> {
    match subject {
        UniverseSubject::B3 { symbol, class } => {
            let Some(checklist) = class.checklist() else {
                return Ok(Vec::new());
            };
            let data = subject_for(store, symbol, *class, today).await?;
            Ok(auto_answers::answers(checklist, &data, today))
        }
        // O caminho da carteira para um ETF da B3 (o primeiro pregão do Yahoo
        // só vale nos EUA).
        UniverseSubject::Etf { symbol } => {
            let data = etf_subject(store, symbol, EtfVenue::B3, None, today).await?;
            Ok(auto_answers::etf_answers(&data, today))
        }
    }
}

/// Um ETF da lista da B3 como a régua de quem está fora o vê (proposta de
/// Metas § 4.3.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideEtf {
    pub paper: B3EtfPaper,
    /// A classe que o cadastro sugeriria (Renda Fixa, Criptomoedas, Ações
    /// Internacionais ou Ações Nacionais).
    pub class: AssetClass,
    /// O questionário do mesmo ETF cadastrado nessa classe sem escolha de
    /// tipo: o de ETF com o tipo sugerido (o bloco da cesta, `suggested`).
    pub resolution: Resolution,
    /// O índice da regra "um por índice" (`None`: sem índice reconhecido).
    pub index: Option<IndexKey>,
}

impl OutsideEtf {
    /// O questionário que mede o ETF (núcleo, bloco do tipo e complemento).
    pub fn questionnaire(&self) -> Option<Questionnaire> {
        self.resolution.questionnaire
    }

    /// O tipo de ETF sugerido (amplo, setorial, renda fixa, cripto): o teto
    /// por tipo da cesta.
    pub fn suggested_type(&self) -> Option<EtfType> {
        self.resolution.suggested
    }

    /// Com quem o ETF não entra junto na cesta: o mesmo índice; sem índice
    /// reconhecido, a mesma gestora; sem gestora no registro, só ele.
    pub fn diversification_key(&self) -> String {
        match (&self.index, &self.paper.manager) {
            (Some(index), _) => format!("index:{}", index.code),
            (None, Some(manager)) => format!("manager:{}", manager.trim().to_uppercase()),
            (None, None) => format!("etf:{}", self.paper.acronym),
        }
    }

    /// O detalhe da B3 (o CNPJ) ainda não foi lido: as regras da CVM ficam
    /// em branco com `etf_data_pending`.
    pub fn data_pending(&self) -> bool {
        self.paper.cnpj.is_none()
    }
}

/// O ativo que o cadastro criaria para o ETF na classe, sem escolha de tipo
/// (o molde de `market::probe_asset`).
fn registered_as(paper: &B3EtfPaper, class: AssetClass) -> Asset {
    Asset {
        id: uuid::Uuid::nil(),
        asset_class: class,
        symbol: Some(paper.symbol.clone()),
        display_name: paper.name.clone(),
        quantity: Decimal::ZERO,
        manual_price: None,
        score_override: None,
        listed_on_b3: true,
        treasury: false,
        ceiling: CeilingChoice::None,
        tax_instrument: TaxInstrument::default_for(class, true, Some(&paper.symbol), &paper.name),
        tax_instrument_custom: false,
        checklist_choice: None,
    }
}

/// O ETF de fora a partir do que está guardado dele e da identificação do
/// cadastro (a lista da B3).
pub fn outside_etf(paper: B3EtfPaper, identities: &Identities) -> OutsideEtf {
    let listing = B3EtfListing {
        fixed_income: paper.kind == EtfKind::FixedIncome,
        crypto: paper.kind == EtfKind::Crypto,
        fund_name: paper.name.clone(),
    };
    let class = suggested_etf_class(&listing, paper.feeder);
    let resolution = identities.resolve(&registered_as(&paper, class), false);
    OutsideEtf {
        index: index_key(&paper.name),
        class,
        resolution,
        paper,
    }
}

/// Todos os ETFs da lista da B3 como a régua de quem está fora os vê (três
/// consultas, nada vai à rede). Quem está numa carteira também vem: a cesta
/// separa pelo `in_portfolio` dela.
pub async fn b3_etfs(store: &Store) -> Result<Vec<OutsideEtf>, StoreError> {
    let identities = Identities::load(store, std::iter::empty()).await?;
    Ok(store
        .b3_etf_papers()
        .await?
        .into_iter()
        .map(|paper| outside_etf(paper, &identities))
        .collect())
}
