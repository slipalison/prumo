//! O questionário de cada ativo com o dado guardado: a lista de ETFs da B3 e
//! o tipo do papel no Yahoo (`store::etf`) aplicados à regra pura de
//! `domain::questionnaire`. Só o banco, nenhuma rede.

use std::collections::HashMap;

use time::Date;
use uuid::Uuid;

use crate::domain::asset_class::Market;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::questionnaire::{
    b3_fund_issuer, checklist_for, class_questionnaire, identify, B3EtfListing, EtfIdentity,
    IdentityInputs, Resolution,
};
use crate::store::etf::UsInstrument;
use crate::store::{Asset, Question, Store, StoreError};

/// O que se sabe dos ativos para dizer se são ETF.
#[derive(Debug, Default, Clone)]
pub struct Identities {
    listings: HashMap<String, B3EtfListing>,
    instruments: HashMap<String, UsInstrument>,
}

impl Identities {
    /// Lê a lista da B3 e o Yahoo dos papéis dos EUA dos ativos (duas
    /// consultas).
    pub async fn load<'a>(
        store: &Store,
        assets: impl IntoIterator<Item = &'a Asset>,
    ) -> Result<Self, StoreError> {
        let us: Vec<String> = assets
            .into_iter()
            .filter(|a| a.market() == Market::Us)
            .filter_map(|a| a.symbol.clone())
            .collect();
        Ok(Self {
            listings: store.b3_etf_listings().await?,
            instruments: store.us_instruments(&us).await?,
        })
    }

    /// Se o ativo é ETF, e por quê.
    pub fn identity(&self, asset: &Asset) -> Option<EtfIdentity> {
        let symbol = asset.symbol.as_deref();
        let market = asset.market();
        let listing = match market {
            Market::B3 => symbol
                .and_then(b3_fund_issuer)
                .and_then(|issuer| self.listings.get(issuer)),
            _ => None,
        };
        let us_instrument = match market {
            Market::Us => symbol
                .and_then(|s| self.instruments.get(s))
                .and_then(|i| i.instrument_type.as_deref()),
            _ => None,
        };
        identify(&IdentityInputs {
            class: asset.asset_class,
            market,
            symbol,
            display_name: &asset.display_name,
            tax_instrument: asset.tax_instrument,
            b3_listing: listing,
            us_instrument,
        })
    }

    /// O primeiro pregão do papel dos EUA no Yahoo.
    pub fn first_trade(&self, symbol: &str) -> Option<Date> {
        self.instruments.get(symbol)?.first_trade_date
    }

    /// O questionário do ativo.
    pub fn resolve(&self, asset: &Asset, has_class_answers: bool) -> Resolution {
        checklist_for(
            asset.asset_class,
            asset.market(),
            asset.tax_instrument,
            self.identity(asset),
            asset.checklist_choice,
            has_class_answers,
        )
    }
}

/// O questionário de um ativo de uma carteira, com as respostas dela.
pub async fn resolve_one(
    store: &Store,
    user: Uuid,
    portfolio: PortfolioId,
    asset: &Asset,
) -> Result<Resolution, StoreError> {
    let identities = Identities::load(store, std::iter::once(asset)).await?;
    let questions = store.questions(user).await?;
    let answers: HashMap<Uuid, bool> = store
        .answers(&Scope::One(portfolio))
        .await?
        .into_iter()
        .filter(|a| a.asset_id == asset.id)
        .map(|a| (a.question_id, a.answer))
        .collect();
    Ok(identities.resolve(asset, has_class_answers(asset, &questions, &answers)))
}

/// Se a pessoa já respondeu à mão alguma pergunta do questionário da classe
/// (o que congela o ETF nele até ela trocar).
pub fn has_class_answers(
    asset: &Asset,
    questions: &[Question],
    answers: &HashMap<Uuid, bool>,
) -> bool {
    let Some(class) = class_questionnaire(asset.asset_class) else {
        return false;
    };
    let parts = class.checklists();
    questions
        .iter()
        .any(|q| parts.contains(&q.checklist) && answers.contains_key(&q.id))
}
