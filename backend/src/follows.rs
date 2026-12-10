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
use crate::store::assistant_changes::NewChange;
use crate::store::{ListAdd, Store, StoreError};

/// Quantos papéis da B3 uma pessoa segue no máximo.
pub const MAX_FOLLOWS: usize = 200;

/// O que um pedido de seguir fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Follow {
    /// Passou a seguir agora.
    Added,
    /// Já seguia: nada mudou (na lista de estudo, a pessoa regrava a classe).
    Kept,
    /// No limite: nada mudou.
    Full,
}

impl From<ListAdd> for Follow {
    fn from(added: ListAdd) -> Self {
        match added {
            ListAdd::Added => Follow::Added,
            ListAdd::Kept => Follow::Kept,
            ListAdd::Full => Follow::Full,
        }
    }
}

/// Segue um papel da B3 do universo (`symbol` já no formato da B3). `None`:
/// o papel não está no universo do rastreador, e nada mudou. Com `change` (o
/// assistente), a ação entra no histórico na mesma transação.
pub async fn follow_b3(
    store: &Store,
    quotes: &QuoteService,
    user: Uuid,
    symbol: &str,
    now: OffsetDateTime,
    change: Option<&NewChange<'_>>,
) -> Result<Option<Follow>, StoreError> {
    let known = store
        .market_screen_rows(std::slice::from_ref(&symbol.to_owned()))
        .await?;
    if !known.contains_key(symbol) {
        return Ok(None);
    }
    let added = store
        .follow_symbol(user, symbol, now, MAX_FOLLOWS, change)
        .await?;
    if added == ListAdd::Added {
        // Cotação agora e o streamer refaz a assinatura; falha não é erro.
        let _ = quotes.quote_now(Market::B3, symbol).await;
    }
    Ok(Some(added.into()))
}

/// Deixa de seguir um papel da B3. `false`: não seguia. Com `change` (o
/// assistente), a ação entra no histórico na mesma transação.
pub async fn unfollow_b3(
    store: &Store,
    quotes: &QuoteService,
    user: Uuid,
    symbol: &str,
    change: Option<&NewChange<'_>>,
) -> Result<bool, StoreError> {
    match store.unfollow_symbol(user, symbol, change).await {
        Ok(()) => {
            quotes.live().resync();
            Ok(true)
        }
        Err(StoreError::NotFound) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Põe um papel dos EUA na lista de estudo, com a classe (`intl_stocks` ou
/// `us_reits`; outra classe o banco recusa). Com `change` (o assistente), a
/// ação entra no histórico na mesma transação e não regrava a classe de quem
/// já está.
pub async fn follow_us(
    store: &Store,
    user: Uuid,
    symbol: &str,
    class: AssetClass,
    now: OffsetDateTime,
    change: Option<&NewChange<'_>>,
) -> Result<Follow, StoreError> {
    Ok(store
        .add_to_study_list(user, symbol, class, now, change)
        .await?
        .into())
}

/// Tira um papel da lista de estudo; a classe que ele tinha, ou `None` se não
/// estava. Com `change` (o assistente), a ação entra no histórico na mesma
/// transação.
pub async fn unfollow_us(
    store: &Store,
    user: Uuid,
    symbol: &str,
    change: Option<&NewChange<'_>>,
) -> Result<Option<AssetClass>, StoreError> {
    match store.remove_from_study_list(user, symbol, change).await {
        Ok(class) => Ok(Some(class)),
        Err(StoreError::NotFound) => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_answer_reads_as_a_follow() {
        assert_eq!(Follow::from(ListAdd::Added), Follow::Added);
        assert_eq!(Follow::from(ListAdd::Kept), Follow::Kept);
        assert_eq!(Follow::from(ListAdd::Full), Follow::Full);
    }
}
