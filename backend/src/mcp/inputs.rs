//! Os argumentos que várias ferramentas do MCP leem do mesmo jeito: o mercado
//! e o símbolo, a carteira (pelo nome ou pelo id, entre as ativas) e os
//! números (texto ou número JSON, decimal exato).

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserializer, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use super::tools::{Ctx, Refusal};
use crate::answers::b3_symbol;
use crate::domain::asset_class::Market;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::store::answers::study_symbol_ok;

/// Um número JSON (ou texto numérico) como decimal exato, opcional.
pub(super) fn optional_decimal<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Decimal>, D::Error> {
    crate::http::dto::optional_decimal(deserializer)
}

/// Um decimal como número JSON (como a API devolve dinheiro).
pub(super) fn number(value: Decimal) -> Value {
    json!(value.to_f64())
}

pub(super) fn optional_number(value: Option<Decimal>) -> Value {
    value.map_or(Value::Null, number)
}

/// O mercado e o símbolo pedidos. `market` é `b3` ou `us`; sem ele, código no
/// formato da B3 é da B3 e o resto, dos EUA.
pub(super) fn market_symbol(raw: &str, market: Option<&str>) -> Result<(Market, String), Refusal> {
    let upper = raw.trim().to_ascii_uppercase();
    let market = match market.map(str::trim) {
        Some("b3") => Market::B3,
        Some("us") => Market::Us,
        None | Some("") => {
            if b3_symbol(&upper).is_some() {
                Market::B3
            } else {
                Market::Us
            }
        }
        Some(_) => return Err(Refusal::invalid("O mercado é b3 ou us.")),
    };
    match market {
        Market::B3 => b3_symbol(&upper)
            .map(|symbol| (Market::B3, symbol))
            .ok_or_else(|| Refusal::invalid(format!("{upper} não é um código da B3."))),
        _ if study_symbol_ok(Market::Us, &upper) => Ok((Market::Us, upper)),
        _ => Err(Refusal::invalid(format!(
            "{upper} não é um código dos EUA."
        ))),
    }
}

/// Uma carteira ativa (não arquivada) da pessoa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PortfolioRef {
    pub id: PortfolioId,
    pub name: String,
}

impl PortfolioRef {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name })
    }
}

/// As carteiras ativas, na ordem da pessoa.
pub(super) async fn active_portfolios(ctx: &Ctx<'_>) -> Result<Vec<PortfolioRef>, Refusal> {
    Ok(ctx
        .store
        .portfolios(ctx.user)
        .await?
        .into_iter()
        .filter(|p| p.archived_at.is_none())
        .map(|p| PortfolioRef {
            id: p.id,
            name: p.name,
        })
        .collect())
}

/// Os nomes, para a frase que pede a carteira.
pub(super) fn names(portfolios: &[PortfolioRef]) -> String {
    portfolios
        .iter()
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// A carteira pedida entre `active`: pelo id, pelo nome exato ou, sem nome
/// exato, pelo nome sem diferença de maiúsculas, se só uma carteira tem esse
/// nome assim ("Renda" e "renda" podem coexistir: aí a pessoa diz qual).
/// `None` pedido: nenhuma.
pub(super) fn pick_portfolio(
    active: &[PortfolioRef],
    raw: Option<&str>,
) -> Result<Option<PortfolioRef>, Refusal> {
    let Some(raw) = raw.map(str::trim).filter(|r| !r.is_empty()) else {
        return Ok(None);
    };
    let by_id = raw.parse::<Uuid>().ok();
    let exact: Vec<&PortfolioRef> = active
        .iter()
        .filter(|p| Some(p.id.as_uuid()) == by_id || p.name.trim() == raw)
        .collect();
    let found = if exact.is_empty() {
        let lower = raw.to_lowercase();
        active
            .iter()
            .filter(|p| p.name.trim().to_lowercase() == lower)
            .collect()
    } else {
        exact
    };
    match found.as_slice() {
        [only] => Ok(Some((*only).clone())),
        [] => Err(Refusal::new(
            "refused_not_found",
            format!(
                "Carteira \"{raw}\" não encontrada. As carteiras ativas: {}.",
                names(active)
            ),
        )),
        several => {
            let several: Vec<PortfolioRef> = several.iter().map(|p| (*p).clone()).collect();
            Err(Refusal::new(
                "refused_ambiguous",
                format!(
                    "Mais de uma carteira se chama \"{raw}\", só com maiúsculas diferentes: \
                     {}. Pergunte qual e mande portfolio com o nome exato.",
                    names(&several)
                ),
            ))
        }
    }
}

/// O alcance de uma leitura: a carteira pedida (entre `active`), ou todas as
/// ativas (como "Todas" no app).
pub(super) async fn scope_of(
    ctx: &Ctx<'_>,
    active: &[PortfolioRef],
    raw: Option<&str>,
) -> Result<(Scope, Option<PortfolioRef>), Refusal> {
    match pick_portfolio(active, raw)? {
        Some(chosen) => Ok((Scope::One(chosen.id), Some(chosen))),
        None => Ok((ctx.store.person_scope(ctx.user).await?, None)),
    }
}

/// A carteira onde uma escrita cai: a pedida; sem pedido, a única ativa. Com
/// mais de uma e nenhuma pedida, recusa com a lista.
pub(super) fn writable(
    active: &[PortfolioRef],
    raw: Option<&str>,
) -> Result<PortfolioRef, Refusal> {
    if let Some(chosen) = pick_portfolio(active, raw)? {
        return Ok(chosen);
    }
    match active {
        [only] => Ok(only.clone()),
        _ => Err(ambiguous(active)),
    }
}

/// Mais de uma carteira serve: a pessoa diz qual.
pub(super) fn ambiguous(portfolios: &[PortfolioRef]) -> Refusal {
    Refusal::new(
        "refused_ambiguous",
        format!(
            "A pessoa tem mais de uma carteira com isso. Pergunte qual e mande portfolio com o \
             nome: {}.",
            names(portfolios)
        ),
    )
}

/// O argumento `portfolio` das leituras: opcional, e sem ele "Todas".
pub(super) fn reading_portfolio_property() -> Value {
    json!({
        "type": "string",
        "description": "Opcional: o nome (ou o id) de uma carteira. Sem ele, todas as carteiras ativas juntas, como \"Todas\" no app."
    })
}

/// O alcance que a resposta de uma leitura diz: `"all"` ou a carteira pedida.
pub(super) fn scope_json(chosen: Option<&PortfolioRef>) -> Value {
    chosen.map_or_else(|| json!("all"), PortfolioRef::json)
}

/// Um DTO da rota como JSON. Se não serializar, a falha é do servidor (vai
/// para o log), nunca do pedido do assistente.
pub(super) fn dto_json<T: Serialize>(dto: &T) -> Result<Value, Refusal> {
    serde_json::to_value(dto).map_err(|error| {
        tracing::error!(%error, "resposta do MCP nao serializou");
        Refusal::failed()
    })
}

/// Um teto pedido pelo assistente (`limit`, `periods`…): de 1 a `max`; sem
/// pedido, `default`.
pub(super) fn bounded(
    name: &str,
    asked: Option<usize>,
    default: usize,
    max: usize,
) -> Result<usize, Refusal> {
    match asked {
        None => Ok(default),
        Some(n) if (1..=max).contains(&n) => Ok(n),
        Some(n) => Err(Refusal::invalid(format!(
            "{name} vai de 1 a {max} (recebi {n})."
        ))),
    }
}

/// As posições de `len` itens que cabem em `max`: todas, ou `max` espaçadas
/// por igual com as duas pontas. Menos de dois pontos não desenha a curva:
/// `max` abaixo de 2 vale como 2.
pub(super) fn spaced(len: usize, max: usize) -> Vec<usize> {
    let max = max.max(2);
    if len <= max {
        return (0..len).collect();
    }
    let last = len - 1;
    let steps = max - 1;
    let mut out: Vec<usize> = (0..max).map(|i| i * last / steps).collect();
    out.dedup();
    out
}

/// Os itens nas posições de [`spaced`] e se cortou.
pub(super) fn sample<T>(items: Vec<T>, max: usize) -> (Vec<T>, bool) {
    let keep = spaced(items.len(), max);
    if keep.len() == items.len() {
        return (items, false);
    }
    let mut wanted = keep.into_iter().peekable();
    let picked = items
        .into_iter()
        .enumerate()
        .filter_map(|(i, item)| {
            (wanted.peek() == Some(&i)).then(|| {
                wanted.next();
                item
            })
        })
        .collect();
    (picked, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn portfolio(n: u128, name: &str) -> PortfolioRef {
        PortfolioRef {
            id: PortfolioId(Uuid::from_u128(n)),
            name: name.to_owned(),
        }
    }

    #[test]
    fn the_market_comes_from_the_symbol_when_missing() {
        assert_eq!(
            market_symbol(" fort3 ", None).unwrap(),
            (Market::B3, "FORT3".to_owned())
        );
        assert_eq!(
            market_symbol("xmpl", None).unwrap(),
            (Market::Us, "XMPL".to_owned())
        );
        assert_eq!(
            market_symbol("FORT3", Some("us")).unwrap(),
            (Market::Us, "FORT3".to_owned())
        );
        assert!(market_symbol("XMPL", Some("b3")).is_err());
        assert!(market_symbol("XMPL", Some("crypto")).is_err());
        assert!(market_symbol("1ABC", Some("us")).is_err());
    }

    #[test]
    fn a_portfolio_is_picked_by_name_or_id() {
        let active = [portfolio(1, "Longo prazo"), portfolio(2, "Renda")];
        assert_eq!(pick_portfolio(&active, None).unwrap(), None);
        assert_eq!(pick_portfolio(&active, Some("  ")).unwrap(), None);
        assert_eq!(
            pick_portfolio(&active, Some("renda")).unwrap(),
            Some(active[1].clone())
        );
        let by_id = Uuid::from_u128(1).to_string();
        assert_eq!(
            pick_portfolio(&active, Some(&by_id)).unwrap(),
            Some(active[0].clone())
        );
        let missing = pick_portfolio(&active, Some("Outra")).unwrap_err();
        assert_eq!(missing.outcome, "refused_not_found");
        assert!(missing.message.contains("Longo prazo, Renda"));
    }

    /// Os nomes são únicos só com as maiúsculas: o exato vence; sem exato,
    /// dois que só mudam nas maiúsculas não viram uma escolha silenciosa.
    #[test]
    fn a_portfolio_name_matches_exactly_first_and_never_guesses() {
        let active = [
            portfolio(1, "Renda"),
            portfolio(2, "renda"),
            portfolio(3, "Longo prazo"),
        ];
        assert_eq!(
            pick_portfolio(&active, Some("renda")).unwrap(),
            Some(active[1].clone())
        );
        assert_eq!(
            pick_portfolio(&active, Some(" Renda ")).unwrap(),
            Some(active[0].clone())
        );
        assert_eq!(
            pick_portfolio(&active, Some("LONGO PRAZO")).unwrap(),
            Some(active[2].clone())
        );
        let guess = pick_portfolio(&active, Some("RENDA")).unwrap_err();
        assert_eq!(guess.outcome, "refused_ambiguous");
        assert!(guess.message.contains("Renda, renda"), "{}", guess.message);
        assert_eq!(
            writable(&active, Some("RENDA")).unwrap_err().outcome,
            "refused_ambiguous"
        );
    }

    #[test]
    fn a_write_needs_a_portfolio_when_there_are_several() {
        let one = [portfolio(1, "Única")];
        assert_eq!(writable(&one, None).unwrap(), one[0].clone());
        let two = [portfolio(1, "A"), portfolio(2, "B")];
        assert_eq!(
            writable(&two, None).unwrap_err().outcome,
            "refused_ambiguous"
        );
        assert_eq!(writable(&two, Some("b")).unwrap(), two[1].clone());
    }

    #[test]
    fn a_cap_goes_from_one_to_the_max_and_says_what_it_got() {
        assert_eq!(bounded("limit", None, 20, 50).unwrap(), 20);
        assert_eq!(bounded("limit", Some(1), 20, 50).unwrap(), 1);
        assert_eq!(bounded("limit", Some(50), 20, 50).unwrap(), 50);
        let over = bounded("limit", Some(51), 20, 50).unwrap_err();
        assert_eq!(over.outcome, "refused_invalid");
        assert_eq!(over.message, "limit vai de 1 a 50 (recebi 51).");
        assert!(bounded("periods", Some(0), 20, 50).is_err());
    }

    #[test]
    fn a_sample_keeps_both_ends_and_never_falls_back_to_everything() {
        assert_eq!(spaced(3, 5), vec![0, 1, 2]);
        assert_eq!(spaced(11, 3), vec![0, 5, 10]);
        assert_eq!(spaced(1000, 1), vec![0, 999]);
        assert_eq!(spaced(0, 4), Vec::<usize>::new());
        let (few, cut) = sample(vec!['a', 'b'], 5);
        assert_eq!((few, cut), (vec!['a', 'b'], false));
        let (picked, cut) = sample((0..10).collect::<Vec<_>>(), 4);
        assert_eq!((picked, cut), (vec![0, 3, 6, 9], true));
        let (two, cut) = sample((0..500).collect::<Vec<_>>(), 1);
        assert_eq!((two, cut), (vec![0, 499], true));
    }

    #[test]
    fn the_reading_scope_is_all_or_the_chosen_portfolio() {
        assert_eq!(scope_json(None), json!("all"));
        let chosen = portfolio(7, "Renda");
        assert_eq!(scope_json(Some(&chosen)), chosen.json());
        assert_eq!(reading_portfolio_property()["type"], json!("string"));
        assert_eq!(dto_json(&vec![1, 2]).unwrap(), json!([1, 2]));
    }
}
