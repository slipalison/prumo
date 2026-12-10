//! Seguir e deixar de seguir um ativo fora da carteira: na B3, os seguidos do
//! mercado (`market_follows`, até [`MAX_FOLLOWS`], só papel do universo do
//! rastreador); nos EUA, a lista de estudo (`study_list`, o limite dela). Uma
//! regra só para a tela do mercado, a lista de estudo, a resposta que segue
//! antes de gravar e o assistente pelo MCP (docs/mcp.md).
//!
//! Seguir cota o papel na hora (o streamer passa a acompanhá-lo); deixar de
//! seguir refaz a assinatura do streamer.

use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::asset_class::{AssetClass, Market};
use crate::service::QuoteService;
use crate::store::study_list::StudyAdd;
use crate::store::{Store, StoreError};

/// Quantos papéis da B3 uma pessoa segue no máximo.
pub const MAX_FOLLOWS: usize = 200;

/// O que um pedido de seguir fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Follow {
    /// Passou a seguir agora.
    Added,
    /// Já seguia: nada mudou (na lista de estudo, a classe é regravada).
    Kept,
    /// No limite: nada mudou.
    Full,
}

impl From<StudyAdd> for Follow {
    fn from(added: StudyAdd) -> Self {
        match added {
            StudyAdd::Added => Follow::Added,
            StudyAdd::Kept => Follow::Kept,
            StudyAdd::Full => Follow::Full,
        }
    }
}

/// Segue um papel da B3 do universo (`symbol` já no formato da B3). `None`:
/// o papel não está no universo do rastreador, e nada mudou.
pub async fn follow_b3(
    store: &Store,
    quotes: &QuoteService,
    user: Uuid,
    symbol: &str,
    now: OffsetDateTime,
) -> Result<Option<Follow>, StoreError> {
    let known = store
        .market_screen_rows(std::slice::from_ref(&symbol.to_owned()))
        .await?;
    if !known.contains_key(symbol) {
        return Ok(None);
    }
    let follows = store.market_follows(user).await?;
    // Quem já segue não esbarra no limite: seguir de novo não muda nada.
    if follows.iter().any(|(s, _)| s == symbol) {
        return Ok(Some(Follow::Kept));
    }
    if follows.len() >= MAX_FOLLOWS {
        return Ok(Some(Follow::Full));
    }
    if !store.follow_symbol(user, symbol, now).await? {
        return Ok(Some(Follow::Kept));
    }
    // Cotação agora e o streamer refaz a assinatura; falha não é erro.
    let _ = quotes.quote_now(Market::B3, symbol).await;
    Ok(Some(Follow::Added))
}

/// Deixa de seguir um papel da B3. `false`: não seguia.
pub async fn unfollow_b3(
    store: &Store,
    quotes: &QuoteService,
    user: Uuid,
    symbol: &str,
) -> Result<bool, StoreError> {
    match store.unfollow_symbol(user, symbol).await {
        Ok(()) => {
            quotes.live().resync();
            Ok(true)
        }
        Err(StoreError::NotFound) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Põe um papel dos EUA na lista de estudo, com a classe (`intl_stocks` ou
/// `us_reits`; outra classe o banco recusa).
pub async fn follow_us(
    store: &Store,
    user: Uuid,
    symbol: &str,
    class: AssetClass,
    now: OffsetDateTime,
) -> Result<Follow, StoreError> {
    Ok(store
        .add_to_study_list(user, symbol, class, now)
        .await?
        .into())
}

/// Tira um papel da lista de estudo. `false`: não estava.
pub async fn unfollow_us(store: &Store, user: Uuid, symbol: &str) -> Result<bool, StoreError> {
    match store.remove_from_study_list(user, symbol).await {
        Ok(()) => Ok(true),
        Err(StoreError::NotFound) => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_study_list_answer_reads_as_a_follow() {
        assert_eq!(Follow::from(StudyAdd::Added), Follow::Added);
        assert_eq!(Follow::from(StudyAdd::Kept), Follow::Kept);
        assert_eq!(Follow::from(StudyAdd::Full), Follow::Full);
    }
}
