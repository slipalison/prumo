//! `sort` e `direction` nas rotas que ordenam no servidor: a regra está em
//! `domain::sorting`; aqui só o erro vira o `422 validation_failed` que a API
//! já usa para valor desconhecido.

use crate::domain::sorting::{self, Direction, Order};
use crate::error::{ApiError, ApiResult};

/// A ordem pedida na consulta; `None` sem `sort` (a ordem de hoje da rota).
pub fn requested<K>(
    sort: Option<&str>,
    direction: Option<&str>,
    key: impl Fn(&str) -> Option<(K, Direction)>,
) -> ApiResult<Option<Order<K>>> {
    sorting::requested(sort, direction, key).map_err(|e| ApiError::validation(e.to_string()))
}
