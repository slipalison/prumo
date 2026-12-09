//! A cesta pelos seus critérios nas estratégias (proposta § 4.3.4, itens 5 e
//! 6): no cenário, partes iguais entre os membros de cada classe, dentro e
//! fora da carteira; no plano, só os membros que já estão na carteira e têm
//! nota recebem (pelo motor); os de fora viram a lista "Para estudar", sem
//! valor em reais.

use rust_decimal::Decimal;
use serde::Serialize;
use uuid::Uuid;

use super::super::criteria::{market_code, CandidateDto, CriteriaDto, RowYieldDto};
use super::super::dto::decimal_out;
use super::super::AppState;
use crate::basket::{ClassBasket, Inputs, Row};
use crate::domain::asset_class::AssetClass;
use crate::domain::strategy::{BasketMix, Book, ClassShare, Strategy};
use crate::error::ApiResult;
use crate::store::market_income::PaperKind;
use crate::strategy::Loaded;
use crate::study_list::StudyStatus;

/// Um membro da cesta de fora da carteira: para estudar, sem valor.
#[derive(Debug, Serialize)]
pub struct StudyDto {
    pub symbol: String,
    pub market: &'static str,
    pub asset_class: AssetClass,
    pub name: String,
    pub kind: Option<PaperKind>,
    /// Sempre verdadeiro: precisa ser estudado e ter todas as perguntas
    /// respondidas antes de qualquer aporte.
    pub needs_study: bool,
    pub criteria: Option<CriteriaDto>,
    #[serde(flatten)]
    pub income: RowYieldDto,
    /// EUA: a leitura da SEC ainda não deu a régua; ausente quando pronta.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading: Option<StudyStatus>,
}

impl StudyDto {
    fn of(row: &Row) -> Self {
        Self {
            symbol: row.symbol().to_owned(),
            market: market_code(row.market),
            asset_class: row.asset_class,
            name: row.name.clone(),
            kind: row.kind,
            needs_study: true,
            criteria: row.measured.as_ref().map(CriteriaDto::of),
            income: RowYieldDto::of(row),
            reading: row.reading,
        }
    }
}

/// A cesta de uma classe numa estratégia.
#[derive(Debug, Serialize)]
pub struct BasketClassDto {
    asset_class: AssetClass,
    #[serde(with = "decimal_out")]
    share: Decimal,
    /// Linhas da régua da classe.
    total: usize,
    eligible: usize,
    /// Menos de 3 membros.
    incomplete: bool,
    /// Os membros, na ordem da caminhada (a régua inteira está em
    /// `/strategies/candidates`).
    members: Vec<CandidateDto>,
}

/// O que a cesta é, ao lado dos números do caminho.
#[derive(Debug, Serialize)]
pub struct BasketEntryDto {
    classes: Vec<BasketClassDto>,
    /// Membros já na carteira e de fora dela (os de fora ficam na conta do
    /// cenário e nunca num plano).
    in_portfolio: usize,
    outside: usize,
}

impl BasketEntryDto {
    pub fn of(baskets: &[ClassBasket], shares: &[ClassShare]) -> Self {
        let classes: Vec<BasketClassDto> = baskets
            .iter()
            .map(|b| {
                let excluded = b
                    .basket
                    .statuses
                    .iter()
                    .filter(|s| matches!(s, crate::domain::strategy::basket::Status::Excluded(_)))
                    .count();
                BasketClassDto {
                    asset_class: b.asset_class,
                    share: shares
                        .iter()
                        .find(|s| s.asset_class == b.asset_class)
                        .map_or(Decimal::ZERO, |s| s.share),
                    total: b.rows.len(),
                    eligible: b.rows.len() - excluded,
                    incomplete: b.basket.incomplete,
                    // Na ordem da caminhada, que abre a ordem da regra.
                    members: b
                        .basket
                        .members
                        .iter()
                        .enumerate()
                        .map(|(position, i)| CandidateDto::of(b, *i, position))
                        .collect(),
                }
            })
            .collect();
        let members: Vec<&Row> = baskets.iter().flat_map(ClassBasket::members).collect();
        let in_portfolio = members.iter().filter(|r| r.candidate.in_portfolio).count();
        Self {
            in_portfolio,
            outside: members.len() - in_portfolio,
            classes,
        }
    }
}

/// Uma estratégia pronta para a conta: com a cesta montada, o `Book` com os
/// membros de fora (valor zero, fora do motor) e a lista para estudar.
pub struct Resolved {
    pub book: Option<Book>,
    pub strategy: Strategy,
    pub baskets: Vec<ClassBasket>,
    pub study: Vec<StudyDto>,
}

impl Resolved {
    /// O `Book` da conta: o da cesta, ou o da carteira.
    pub fn book<'a>(&'a self, loaded: &'a Loaded) -> &'a Book {
        self.book.as_ref().unwrap_or(&loaded.book)
    }
}

/// Monta a cesta de agora de uma estratégia `basket` ainda sem membros; as
/// outras passam como vieram.
pub async fn resolve(
    state: &AppState,
    user: Uuid,
    loaded: &Loaded,
    strategy: Strategy,
    income_objective: bool,
) -> ApiResult<Resolved> {
    let Strategy::Basket(mix) = strategy else {
        return Ok(Resolved {
            book: None,
            strategy,
            baskets: Vec::new(),
            study: Vec::new(),
        });
    };
    let questions = state.store.questions(user).await?;
    let settings = state.store.strategy_settings(user).await?;
    let inputs = Inputs {
        user,
        loaded,
        questions: &questions,
        settings,
        income_objective,
        today: loaded.today,
    };
    let classes: Vec<AssetClass> = mix.shares.iter().map(|s| s.asset_class).collect();
    let baskets = crate::basket::baskets(&state.store, &inputs, &classes).await?;
    let (book, resolved) = crate::basket::scenario_book(&loaded.book, &baskets, &mix.shares);
    let study = baskets
        .iter()
        .flat_map(ClassBasket::members)
        .filter(|r| !r.candidate.in_portfolio)
        .map(StudyDto::of)
        .collect();
    Ok(Resolved {
        book: Some(book),
        strategy: Strategy::Basket(resolved),
        baskets,
        study,
    })
}

/// Uma cesta ainda sem membros, pelas classes e partes.
pub fn unresolved(shares: Vec<ClassShare>) -> Strategy {
    Strategy::Basket(BasketMix {
        shares,
        members: Vec::new(),
        symbols: Vec::new(),
    })
}
