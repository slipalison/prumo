//! `GET /api/v1/cash`: o caixa da carteira — o que os proventos e as vendas
//! deixaram e ainda não foi aportado. A regra está em `domain::cash`; o campo
//! do aporte oferece o saldo ("+ R$ X em caixa — incluir?") e o motor não muda.
//! Em "Todas", a soma dos caixas das carteiras (só leitura).

use axum::extract::State;
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

use super::dto::decimal_out;
use super::{ApiQuery, AppState};
use crate::domain::cash::{Movement, MovementKind};
use crate::domain::income::today_in_brazil;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::sorting::{lookup, rank, sorted, Direction, KeyEntry, Order, TextKey};
use crate::error::ApiResult;
use crate::store::{CashReport, RECENT_SHOWN};

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

/// Quanto entrou de uma fonte e em quantos pagamentos.
#[derive(Debug, Serialize)]
pub struct CashSourceDto {
    #[serde(with = "decimal_out")]
    pub amount: Decimal,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct CashMovementDto {
    /// A carteira do movimento ("Todas" junta os de todas).
    pub portfolio_id: PortfolioId,
    #[serde(with = "iso_date")]
    pub date: Date,
    pub kind: MovementKind,
    /// O ativo (símbolo ou nome) ou "Aporte".
    pub label: String,
    /// Sempre positivo; o `kind` diz se entrou ou saiu.
    #[serde(with = "decimal_out")]
    pub amount: Decimal,
}

#[derive(Debug, Serialize)]
pub struct CashDto {
    /// O que há para aportar. Nunca negativo.
    #[serde(with = "decimal_out")]
    pub balance: Decimal,
    /// O dia (Brasília) em que o caixa começa a contar.
    #[serde(with = "iso_date")]
    pub since: Date,
    /// Proventos líquidos recebidos desde `since`.
    pub income: CashSourceDto,
    /// Líquido das vendas e resgates do livro desde `since`.
    pub sales: CashSourceDto,
    /// O que os aportes já tiraram do caixa.
    #[serde(with = "decimal_out")]
    pub used: Decimal,
    /// Saída que passou do saldo e foi cortada em zero (normalmente `0`):
    /// `balance = income + sales − used + adjustment`.
    #[serde(with = "decimal_out")]
    pub adjustment: Decimal,
    /// Os movimentos mais novos, do mais novo para o mais velho; com `sort`,
    /// os primeiros na ordem pedida (sobre todos, antes do corte).
    pub recent: Vec<CashMovementDto>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CashQuery {
    /// `date`, `kind`, `label` ou `amount`: muda só `recent`.
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    direction: Option<String>,
}

/// Por onde `recent` ordena.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CashSort {
    Date,
    Kind,
    /// O ativo ou "Aporte".
    Label,
    /// O valor com o sinal que a tela escreve: entrada positiva, aporte
    /// negativo.
    Amount,
}

const CASH_KEYS: [KeyEntry<CashSort>; 4] = [
    ("date", CashSort::Date, Direction::Desc),
    ("kind", CashSort::Kind, Direction::Asc),
    ("label", CashSort::Label, Direction::Asc),
    ("amount", CashSort::Amount, Direction::Desc),
];

/// A ordem fixa dos tipos: a de A a Z dos rótulos da tela (Aporte, Provento,
/// Venda).
const KIND_ORDER: [MovementKind; 3] = [
    MovementKind::Contribution,
    MovementKind::Income,
    MovementKind::Sale,
];

fn signed(m: &Movement) -> Decimal {
    if m.kind.is_inflow() {
        m.amount
    } else {
        -m.amount
    }
}

/// Os movimentos na ordem pedida; o empate fica na de hoje (mais novos
/// primeiro e, no mesmo dia, a entrada antes da saída).
fn sorted_movements(
    list: Vec<(PortfolioId, Movement)>,
    order: Order<CashSort>,
) -> Vec<(PortfolioId, Movement)> {
    let direction = order.direction;
    match order.key {
        CashSort::Date => sorted(list, direction, |(_, m)| Some(m.date)),
        CashSort::Kind => sorted(list, direction, |(_, m)| rank(&KIND_ORDER, &m.kind)),
        CashSort::Label => sorted(list, direction, |(_, m)| TextKey::of(&m.label)),
        CashSort::Amount => sorted(list, direction, |(_, m)| Some(signed(m))),
    }
}

impl CashDto {
    /// O caixa como `GET /cash` sem `sort`: `recent` do mais novo, cortado em
    /// [`RECENT_SHOWN`] (o assistente lê o mesmo, `get_cash`).
    pub(crate) fn newest_first(report: CashReport) -> Self {
        Self::of(report, None)
    }

    /// O caixa, com `recent` na ordem pedida e cortado em [`RECENT_SHOWN`].
    /// Saldo, fontes, `used` e `adjustment` não dependem da ordem.
    fn of(report: CashReport, order: Option<Order<CashSort>>) -> Self {
        let CashReport {
            since,
            state,
            recent,
        } = report;
        let mut recent = match order {
            Some(order) => sorted_movements(recent, order),
            None => recent,
        };
        recent.truncate(RECENT_SHOWN);
        Self {
            balance: state.balance,
            since,
            income: CashSourceDto {
                amount: state.income_in,
                count: state.income_count,
            },
            sales: CashSourceDto {
                amount: state.sales_in,
                count: state.sales_count,
            },
            used: state.contributions_out,
            adjustment: state.adjustment,
            recent: recent
                .into_iter()
                .map(|(portfolio_id, m)| CashMovementDto {
                    portfolio_id,
                    date: m.date,
                    kind: m.kind,
                    label: m.label,
                    amount: m.amount,
                })
                .collect(),
        }
    }
}

/// `GET /cash?sort=&direction=`.
pub async fn show(
    State(state): State<AppState>,
    scope: Scope,
    ApiQuery(query): ApiQuery<CashQuery>,
) -> ApiResult<Json<CashDto>> {
    let order =
        super::sorting::requested(query.sort.as_deref(), query.direction.as_deref(), |key| {
            lookup(&CASH_KEYS, key)
        })?;
    let today = today_in_brazil(OffsetDateTime::now_utc());
    let report = state.store.cash(&scope, today).await?;
    Ok(Json(CashDto::of(report, order)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;
    use uuid::Uuid;

    fn movement(
        date: Date,
        kind: MovementKind,
        amount: Decimal,
        label: &str,
    ) -> (PortfolioId, Movement) {
        (
            PortfolioId(Uuid::from_u128(1)),
            Movement {
                date,
                kind,
                amount,
                label: label.to_owned(),
            },
        )
    }

    fn labels(list: &[(PortfolioId, Movement)]) -> Vec<&str> {
        list.iter().map(|(_, m)| m.label.as_str()).collect()
    }

    #[test]
    fn the_amount_sorts_with_its_sign_and_the_kind_by_its_label() {
        let list = vec![
            movement(
                date!(2026 - 03 - 01),
                MovementKind::Contribution,
                dec!(500),
                "Aporte",
            ),
            movement(
                date!(2026 - 02 - 01),
                MovementKind::Income,
                dec!(40),
                "FUND11",
            ),
            movement(
                date!(2026 - 01 - 01),
                MovementKind::Sale,
                dec!(900),
                "FICT3",
            ),
        ];
        let by = |key: CashSort, direction: Direction| {
            labels(&sorted_movements(list.clone(), Order { key, direction }))
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        // O aporte é saída: negativo, no fim do "maior primeiro".
        assert_eq!(
            by(CashSort::Amount, Direction::Desc),
            ["FICT3", "FUND11", "Aporte"]
        );
        assert_eq!(
            by(CashSort::Amount, Direction::Asc),
            ["Aporte", "FUND11", "FICT3"]
        );
        // Aporte, Provento, Venda.
        assert_eq!(
            by(CashSort::Kind, Direction::Asc),
            ["Aporte", "FUND11", "FICT3"]
        );
        assert_eq!(
            by(CashSort::Label, Direction::Asc),
            ["Aporte", "FICT3", "FUND11"]
        );
        assert_eq!(
            by(CashSort::Date, Direction::Asc),
            ["FICT3", "FUND11", "Aporte"]
        );
    }
}
