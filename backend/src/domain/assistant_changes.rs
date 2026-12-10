//! O histórico das ações de um assistente pelo MCP (docs/mcp.md, "Desfazer";
//! migração 0073): seguir, deixar de seguir, adicionar à carteira e escolher
//! teto. Cada ação que mudou alguma coisa vira uma linha, com o antes e o
//! depois, e se desfaz — pela tela ou pelo próprio assistente — sem passar por
//! cima do que a pessoa mudou depois.
//!
//! Aqui só a regra pura: os nomes, o formato do antes e do depois (o mesmo que
//! a tela lê) e quando o "Desfazer" pula a mudança ([`blocked`]).

use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use rust_decimal::Decimal;
use serde_json::{json, Value};

use super::ceiling::{CeilingChoice, CeilingMethod};

/// A ação que o assistente fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangeAction {
    Follow,
    Unfollow,
    AddAsset,
    SetCeiling,
}

impl ChangeAction {
    pub const ALL: [ChangeAction; 4] = [
        ChangeAction::Follow,
        ChangeAction::Unfollow,
        ChangeAction::AddAsset,
        ChangeAction::SetCeiling,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ChangeAction::Follow => "follow",
            ChangeAction::Unfollow => "unfollow",
            ChangeAction::AddAsset => "add_asset",
            ChangeAction::SetCeiling => "set_ceiling",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        ChangeAction::ALL.into_iter().find(|a| a.as_str() == text)
    }
}

/// Por que o "Desfazer" pula a mudança (fica como está).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// O ativo adicionado já tem lançamento além do saldo inicial, aporte ou
    /// provento.
    HasRecords,
    /// A pessoa mudou depois (seguiu ou deixou de seguir, apagou o ativo,
    /// trocou o teto).
    ChangedLater,
    /// Voltar a seguir passaria do limite de seguidos ou da lista de estudo.
    Limit,
}

impl Blocked {
    pub fn as_str(self) -> &'static str {
        match self {
            Blocked::HasRecords => "has_records",
            Blocked::ChangedLater => "changed_later",
            Blocked::Limit => "limit",
        }
    }
}

/// O que um ativo da carteira já tem no livro e na renda.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Records {
    /// Saldos iniciais (a adição grava um, com quantidade).
    pub openings: u32,
    /// Os outros lançamentos (compra, venda, ajuste, evento).
    pub others: u32,
    /// Itens de aporte.
    pub contributions: u32,
    /// Proventos.
    pub income: u32,
}

impl Records {
    /// Tem alguma coisa além do saldo inicial que a adição gravou.
    pub fn beyond_opening(self) -> bool {
        self.openings > 1 || self.others > 0 || self.contributions > 0 || self.income > 0
    }
}

/// Como a mudança está hoje, para decidir o "Desfazer".
#[derive(Debug, Clone, PartialEq)]
pub enum Today {
    /// Seguir e deixar de seguir: se segue agora e se a lista está cheia.
    Follow { followed: bool, full: bool },
    /// Adicionar: o ativo, se ainda existe, com o que ele já tem.
    Asset(Option<Records>),
    /// Teto: a escolha de agora ([`ceiling_value`]); `None`: o ativo saiu.
    Ceiling(Option<Value>),
}

/// Por que desfazer `action` pularia, ou `None` se desfaz. `after` é o depois
/// gravado (o do teto, no formato de [`ceiling_value`]).
pub fn blocked(action: ChangeAction, after: Option<&Value>, today: &Today) -> Option<Blocked> {
    match (action, today) {
        (ChangeAction::Follow, Today::Follow { followed, .. }) => {
            (!followed).then_some(Blocked::ChangedLater)
        }
        (ChangeAction::Unfollow, Today::Follow { followed: true, .. }) => {
            Some(Blocked::ChangedLater)
        }
        (ChangeAction::Unfollow, Today::Follow { full, .. }) => full.then_some(Blocked::Limit),
        (ChangeAction::AddAsset, Today::Asset(None)) => Some(Blocked::ChangedLater),
        (ChangeAction::AddAsset, Today::Asset(Some(records))) => {
            records.beyond_opening().then_some(Blocked::HasRecords)
        }
        (ChangeAction::SetCeiling, Today::Ceiling(current)) => {
            (current.as_ref() != after).then_some(Blocked::ChangedLater)
        }
        // Estado que não é da ação: ninguém mexe no que não conhece.
        _ => Some(Blocked::ChangedLater),
    }
}

/// O nome do método de teto no contrato (`none`, `manual` ou o método).
fn ceiling_method_name(choice: CeilingChoice) -> &'static str {
    match choice {
        CeilingChoice::None => "none",
        CeilingChoice::Manual(_) => "manual",
        CeilingChoice::Method(method) => method.as_str(),
    }
}

/// A escolha do teto como o histórico guarda e a tela lê:
/// `{ "method": "none" | "manual" | "bazin" | …, "value": número | null }`.
pub fn ceiling_value(choice: CeilingChoice) -> Value {
    json!({
        "method": ceiling_method_name(choice),
        "value": choice.manual().and_then(|v| v.to_f64()),
    })
}

/// A escolha guardada por [`ceiling_value`]; `None` se o formato não é esse.
pub fn ceiling_from_value(value: &Value) -> Option<CeilingChoice> {
    match value.get("method")?.as_str()? {
        "none" => Some(CeilingChoice::None),
        "manual" => {
            let number = value.get("value")?.as_f64()?;
            // Pelo texto do número: 30.1 volta 30.1, sem a cauda do binário.
            let manual = number
                .to_string()
                .parse::<Decimal>()
                .ok()
                .or_else(|| Decimal::from_f64(number))?;
            Some(CeilingChoice::Manual(manual))
        }
        method => CeilingMethod::parse(method).map(CeilingChoice::Method),
    }
}

/// Um número decimal como texto, sem zeros à direita (`"10"`, `"25.5"`).
pub fn decimal_text(value: Decimal) -> String {
    value.normalize().to_string()
}

/// O depois de uma adição à carteira: a quantidade e o preço médio do saldo
/// inicial e o teto escolhido (`null` sem teto).
pub fn added_value(
    quantity: Decimal,
    average_price: Option<Decimal>,
    ceiling: CeilingChoice,
) -> Value {
    json!({
        "quantity": decimal_text(quantity),
        "average_price": average_price.map(decimal_text),
        "ceiling": (ceiling != CeilingChoice::None).then(|| ceiling_value(ceiling)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn actions_go_both_ways() {
        for action in ChangeAction::ALL {
            assert_eq!(ChangeAction::parse(action.as_str()), Some(action));
        }
        assert_eq!(ChangeAction::parse("delete_asset"), None);
    }

    #[test]
    fn the_ceiling_round_trips_through_the_history() {
        for choice in [
            CeilingChoice::None,
            CeilingChoice::Manual(dec!(30.1)),
            CeilingChoice::Manual(dec!(12.34567891)),
            CeilingChoice::Method(CeilingMethod::Graham),
            CeilingChoice::Method(CeilingMethod::FundYield),
        ] {
            let value = ceiling_value(choice);
            assert_eq!(ceiling_from_value(&value), Some(choice), "{value}");
        }
        assert_eq!(
            ceiling_value(CeilingChoice::Manual(dec!(30.5))),
            json!({ "method": "manual", "value": 30.5 })
        );
        assert_eq!(
            ceiling_value(CeilingChoice::None),
            json!({ "method": "none", "value": null })
        );
        assert_eq!(ceiling_from_value(&json!({ "method": "talvez" })), None);
        assert_eq!(ceiling_from_value(&json!({ "method": "manual" })), None);
    }

    #[test]
    fn an_addition_keeps_quantity_and_price_as_text() {
        assert_eq!(
            added_value(dec!(10.000), Some(dec!(25.50)), CeilingChoice::None),
            json!({ "quantity": "10", "average_price": "25.5", "ceiling": null })
        );
        let with_ceiling = added_value(dec!(3), None, CeilingChoice::Method(CeilingMethod::Bazin));
        assert_eq!(with_ceiling["average_price"], Value::Null);
        assert_eq!(with_ceiling["ceiling"]["method"], "bazin");
    }

    #[test]
    fn follow_undoes_only_while_still_followed() {
        let followed = Today::Follow {
            followed: true,
            full: false,
        };
        let gone = Today::Follow {
            followed: false,
            full: false,
        };
        assert_eq!(blocked(ChangeAction::Follow, None, &followed), None);
        assert_eq!(
            blocked(ChangeAction::Follow, None, &gone),
            Some(Blocked::ChangedLater)
        );
    }

    #[test]
    fn unfollow_undoes_while_not_followed_and_under_the_limit() {
        let free = Today::Follow {
            followed: false,
            full: false,
        };
        let full = Today::Follow {
            followed: false,
            full: true,
        };
        let back = Today::Follow {
            followed: true,
            full: true,
        };
        assert_eq!(blocked(ChangeAction::Unfollow, None, &free), None);
        assert_eq!(
            blocked(ChangeAction::Unfollow, None, &full),
            Some(Blocked::Limit)
        );
        assert_eq!(
            blocked(ChangeAction::Unfollow, None, &back),
            Some(Blocked::ChangedLater)
        );
    }

    #[test]
    fn an_addition_undoes_only_without_records() {
        let opening = Records {
            openings: 1,
            ..Records::default()
        };
        assert_eq!(
            blocked(ChangeAction::AddAsset, None, &Today::Asset(Some(opening))),
            None
        );
        assert_eq!(
            blocked(
                ChangeAction::AddAsset,
                None,
                &Today::Asset(Some(Records::default()))
            ),
            None
        );
        for records in [
            Records {
                others: 1,
                ..opening
            },
            Records {
                openings: 2,
                ..opening
            },
            Records {
                contributions: 1,
                ..opening
            },
            Records {
                income: 1,
                ..opening
            },
        ] {
            assert_eq!(
                blocked(ChangeAction::AddAsset, None, &Today::Asset(Some(records))),
                Some(Blocked::HasRecords),
                "{records:?}"
            );
        }
        assert_eq!(
            blocked(ChangeAction::AddAsset, None, &Today::Asset(None)),
            Some(Blocked::ChangedLater)
        );
    }

    #[test]
    fn a_ceiling_undoes_only_while_it_is_still_the_one_set() {
        let after = ceiling_value(CeilingChoice::Method(CeilingMethod::Graham));
        let same = Today::Ceiling(Some(after.clone()));
        let other = Today::Ceiling(Some(ceiling_value(CeilingChoice::None)));
        assert_eq!(blocked(ChangeAction::SetCeiling, Some(&after), &same), None);
        assert_eq!(
            blocked(ChangeAction::SetCeiling, Some(&after), &other),
            Some(Blocked::ChangedLater)
        );
        assert_eq!(
            blocked(
                ChangeAction::SetCeiling,
                Some(&after),
                &Today::Ceiling(None)
            ),
            Some(Blocked::ChangedLater)
        );
        // Estado de outra ação: não desfaz.
        assert_eq!(
            blocked(ChangeAction::SetCeiling, Some(&after), &Today::Asset(None)),
            Some(Blocked::ChangedLater)
        );
    }
}
