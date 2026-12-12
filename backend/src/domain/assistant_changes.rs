//! O histórico das ações de um assistente pelo MCP (docs/mcp.md, "Desfazer";
//! migrações 0073 e 0081): seguir, deixar de seguir, adicionar à carteira,
//! escolher teto e a gestão da carteira — criar e editar carteira, metas por
//! classe, lançamentos, aporte e transferência. Cada ação que mudou alguma
//! coisa vira uma linha, com o antes e o depois, e se desfaz — pela tela ou
//! pelo próprio assistente — sem passar por cima do que a pessoa mudou depois.
//!
//! Aqui só a regra pura: os nomes, o formato do antes e do depois (o mesmo que
//! a tela lê), o teto exato que o desfazer confere e restaura
//! ([`ceiling_code`]), quando o "Desfazer" pula a mudança ([`blocked`]) e se
//! o livro de cada ativo ainda fecha sem o que o assistente lançou
//! ([`book_fits`]).
//!
//! Uma versão mais nova do Prumo pode gravar ações que esta não conhece (e sem
//! mercado nem símbolo); depois de uma volta de versão, elas continuam no
//! histórico. Esta versão as lê como [`ChangeAction::Unknown`]: aparecem com
//! texto genérico e nunca se desfazem aqui ([`Blocked::NewerVersion`]).

use std::collections::HashSet;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use super::allocation::Targets;
use super::asset_class::AssetClass;
use super::ceiling::{CeilingChoice, CeilingMethod};
use super::ledger::{replay, Entry};

/// A ação que o assistente fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangeAction {
    Follow,
    Unfollow,
    AddAsset,
    SetCeiling,
    /// Uma carteira nova.
    CreatePortfolio,
    /// Nome, posição, titular do IR ou arquivamento de uma carteira.
    UpdatePortfolio,
    /// As metas por classe de uma carteira.
    SetClassTargets,
    /// Um lançamento novo no livro de um ativo.
    AddTransaction,
    /// Um lançamento editado (numa transferência, as duas pernas).
    UpdateTransaction,
    /// Um lançamento apagado (numa transferência, as duas pernas).
    DeleteTransaction,
    /// O "Registrar comprados" do Aportar: o aporte e as compras dele.
    RegisterContribution,
    /// Cotas de uma carteira para outra (as duas pernas).
    TransferPosition,
    /// As planilhas da Área do Investidor da B3 (0082): os ativos, os
    /// lançamentos, os proventos e as ligações de corretora que a gravação fez.
    B3Import,
    /// Gravada por uma versão mais nova do Prumo, com um código que esta não
    /// conhece. Só se lê (o código fica com quem leu a linha); nunca se grava
    /// nem se desfaz aqui. Fora de [`ChangeAction::ALL`].
    Unknown,
}

impl ChangeAction {
    pub const ALL: [ChangeAction; 13] = [
        ChangeAction::Follow,
        ChangeAction::Unfollow,
        ChangeAction::AddAsset,
        ChangeAction::SetCeiling,
        ChangeAction::CreatePortfolio,
        ChangeAction::UpdatePortfolio,
        ChangeAction::SetClassTargets,
        ChangeAction::AddTransaction,
        ChangeAction::UpdateTransaction,
        ChangeAction::DeleteTransaction,
        ChangeAction::RegisterContribution,
        ChangeAction::TransferPosition,
        ChangeAction::B3Import,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ChangeAction::Follow => "follow",
            ChangeAction::Unfollow => "unfollow",
            ChangeAction::AddAsset => "add_asset",
            ChangeAction::SetCeiling => "set_ceiling",
            ChangeAction::CreatePortfolio => "create_portfolio",
            ChangeAction::UpdatePortfolio => "update_portfolio",
            ChangeAction::SetClassTargets => "set_class_targets",
            ChangeAction::AddTransaction => "add_transaction",
            ChangeAction::UpdateTransaction => "update_transaction",
            ChangeAction::DeleteTransaction => "delete_transaction",
            ChangeAction::RegisterContribution => "register_contribution",
            ChangeAction::TransferPosition => "transfer_position",
            ChangeAction::B3Import => "b3_import",
            ChangeAction::Unknown => "unknown",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        ChangeAction::ALL.into_iter().find(|a| a.as_str() == text)
    }

    /// Mexe no livro de lançamentos (o desfazer refaz a posição).
    pub fn writes_book(self) -> bool {
        matches!(
            self,
            ChangeAction::AddTransaction
                | ChangeAction::UpdateTransaction
                | ChangeAction::DeleteTransaction
                | ChangeAction::RegisterContribution
                | ChangeAction::TransferPosition
        )
    }

    /// A ação de uma linha do histórico: a que esta versão conhece, ou
    /// [`ChangeAction::Unknown`].
    pub fn read(text: &str) -> Self {
        Self::parse(text).unwrap_or(ChangeAction::Unknown)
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
    /// A ação foi gravada por uma versão mais nova do Prumo: só ela sabe
    /// desfazer (nada muda aqui).
    NewerVersion,
}

impl Blocked {
    pub fn as_str(self) -> &'static str {
        match self {
            Blocked::HasRecords => "has_records",
            Blocked::ChangedLater => "changed_later",
            Blocked::Limit => "limit",
            Blocked::NewerVersion => "newer_version",
        }
    }
}

/// Por que um pedido de desfazer não desfez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoSkip {
    /// A regra pula a mudança (fica como está).
    Blocked(Blocked),
    /// Já tinha sido desfeita.
    AlreadyUndone,
}

impl UndoSkip {
    pub fn as_str(self) -> &'static str {
        match self {
            UndoSkip::Blocked(reason) => reason.as_str(),
            UndoSkip::AlreadyUndone => "already_undone",
        }
    }

    /// O motivo de a mudança, como está, não se desfazer (a tela mostra só
    /// o da não desfeita).
    pub fn blocked(self) -> Option<Blocked> {
        match self {
            UndoSkip::Blocked(reason) => Some(reason),
            UndoSkip::AlreadyUndone => None,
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

/// Seguir e deixar de seguir, hoje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FollowToday {
    /// Desde quando a pessoa segue o papel agora; `None`: não segue.
    pub since: Option<OffsetDateTime>,
    /// Os seguidos (ou a lista de estudo) estão no limite.
    pub full: bool,
    /// O papel ainda pode ser seguido (na B3, está no universo).
    pub available: bool,
}

/// Um ativo adicionado, hoje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetToday {
    pub records: Records,
    /// O ativo e o livro dele estão exatamente como a adição gravou (nome,
    /// teto, preço manual, saldo inicial…).
    pub as_added: bool,
}

/// Uma carteira criada pelo assistente, hoje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortfolioToday {
    /// Tem alguma coisa da pessoa: ativo, lançamento, aporte, provento, meta,
    /// objetivo, regra, corretora ligada.
    pub records: bool,
    /// Nome e titular como o assistente deixou, e não arquivada.
    pub as_created: bool,
}

/// Campos que o assistente trocou (da carteira, ou as metas), hoje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldsToday {
    /// Cada campo trocado ainda está como o assistente deixou.
    pub as_left: bool,
    /// O de antes ainda cabe (o nome de antes livre, o titular de antes existe).
    pub restorable: bool,
}

/// Os lançamentos de uma ação no livro, hoje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookToday {
    /// Estão como o assistente deixou (no apagar: continuam apagados e os
    /// ativos continuam lá).
    pub as_left: bool,
    /// O livro de cada ativo fecha com o desfazer (nenhuma venda posterior
    /// passa da posição; a transferência que criou o ativo no destino: ele não
    /// tem outro registro).
    pub fits: bool,
}

/// Como a mudança está hoje, para decidir o "Desfazer".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Today {
    Follow(FollowToday),
    /// Adicionar: o ativo, se ainda existe.
    Asset(Option<AssetToday>),
    /// Teto: a escolha de agora; `None`: o ativo saiu.
    Ceiling(Option<CeilingChoice>),
    /// Criar carteira: a carteira, se ainda existe.
    Portfolio(Option<PortfolioToday>),
    /// Editar carteira e metas: `None`, a carteira saiu.
    Fields(Option<FieldsToday>),
    /// Lançamentos, aporte e transferência: `None`, o que a ação gravou (ou
    /// o ativo de um lançamento apagado) saiu.
    Book(Option<BookToday>),
    /// Uma ação que esta versão não conhece: nada a conferir.
    Unknown,
}

/// Por que desfazer a mudança `action`, feita em `at`, pularia, ou `None` se
/// desfaz. `after_ceiling`: o teto que o assistente gravou (só no teto).
/// `newer`: uma ação do assistente mais nova, ainda não desfeita, mexeu no
/// mesmo alvo (o mesmo papel, em seguir e deixar de seguir; o mesmo ativo, em
/// adicionar e teto). Aí esta pula com `changed_later` mesmo que o estado de
/// hoje bata com o depois dela: a pessoa pode ter voltado a esse valor depois
/// da mais nova, e voltar esta passaria por cima dela.
pub fn blocked(
    action: ChangeAction,
    at: OffsetDateTime,
    after_ceiling: Option<CeilingChoice>,
    newer: bool,
    today: &Today,
) -> Option<Blocked> {
    // A ação de uma versão mais nova nunca se desfaz aqui, com ou sem estado.
    if action == ChangeAction::Unknown {
        return Some(Blocked::NewerVersion);
    }
    match by_state(action, at, after_ceiling, today) {
        // Um lançamento depois é o motivo mais claro, mesmo com ação mais nova.
        Some(Blocked::HasRecords) => Some(Blocked::HasRecords),
        _ if newer => Some(Blocked::ChangedLater),
        state => state,
    }
}

/// Por que o estado de hoje não deixa desfazer, sem olhar outras ações.
fn by_state(
    action: ChangeAction,
    at: OffsetDateTime,
    after_ceiling: Option<CeilingChoice>,
    today: &Today,
) -> Option<Blocked> {
    match (action, today) {
        (ChangeAction::Follow, Today::Follow(follow)) => match follow.since {
            // Não segue mais, ou segue de novo por conta própria depois.
            None => Some(Blocked::ChangedLater),
            Some(since) => (since > at).then_some(Blocked::ChangedLater),
        },
        (ChangeAction::Unfollow, Today::Follow(follow)) => unfollow_blocked(follow),
        (ChangeAction::AddAsset, Today::Asset(asset)) => match asset {
            None => Some(Blocked::ChangedLater),
            Some(asset) if asset.records.beyond_opening() => Some(Blocked::HasRecords),
            Some(asset) => (!asset.as_added).then_some(Blocked::ChangedLater),
        },
        (ChangeAction::SetCeiling, Today::Ceiling(current)) => match (current, after_ceiling) {
            (Some(current), Some(after)) => (*current != after).then_some(Blocked::ChangedLater),
            _ => Some(Blocked::ChangedLater),
        },
        (ChangeAction::CreatePortfolio, Today::Portfolio(portfolio)) => match portfolio {
            None => Some(Blocked::ChangedLater),
            Some(p) if p.records => Some(Blocked::HasRecords),
            Some(p) => (!p.as_created).then_some(Blocked::ChangedLater),
        },
        (ChangeAction::UpdatePortfolio | ChangeAction::SetClassTargets, Today::Fields(fields)) => {
            match fields {
                Some(f) if f.as_left && f.restorable => None,
                _ => Some(Blocked::ChangedLater),
            }
        }
        // Recriar o apagado: o livro que não fecha mais mudou depois.
        (ChangeAction::DeleteTransaction, Today::Book(book)) => match book {
            Some(b) if b.as_left && b.fits => None,
            _ => Some(Blocked::ChangedLater),
        },
        // Tirar o que o assistente gravou (no livro, ou o que a importação da
        // B3 gravou): um lançamento depois que depende dele é registro da
        // pessoa.
        (action, Today::Book(book)) if action.writes_book() || action == ChangeAction::B3Import => {
            match book {
                Some(b) if !b.as_left => Some(Blocked::ChangedLater),
                Some(b) => (!b.fits).then_some(Blocked::HasRecords),
                None => Some(Blocked::ChangedLater),
            }
        }
        // Estado que não é da ação: ninguém mexe no que não conhece.
        _ => Some(Blocked::ChangedLater),
    }
}

/// Voltar a seguir: só se não segue agora, o papel ainda pode ser seguido e
/// há lugar.
fn unfollow_blocked(follow: &FollowToday) -> Option<Blocked> {
    if follow.since.is_some() || !follow.available {
        return Some(Blocked::ChangedLater);
    }
    follow.full.then_some(Blocked::Limit)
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

/// A escolha do teto exata, em texto, para o desfazer conferir e restaurar
/// sem passar pelo número de ponto flutuante da tela: `none`, `manual:12.5`
/// ou o método.
pub fn ceiling_code(choice: CeilingChoice) -> String {
    match choice {
        CeilingChoice::Manual(value) => format!("manual:{}", value.normalize()),
        other => ceiling_method_name(other).to_owned(),
    }
}

/// A escolha de [`ceiling_code`]; `None` se o texto não é desse formato.
pub fn ceiling_from_code(code: &str) -> Option<CeilingChoice> {
    match code.split_once(':') {
        Some(("manual", value)) => value.parse::<Decimal>().ok().map(CeilingChoice::Manual),
        Some(_) => None,
        None if code == "none" => Some(CeilingChoice::None),
        None => CeilingMethod::parse(code).map(CeilingChoice::Method),
    }
}

/// Um número decimal como texto, sem zeros à direita (`"10"`, `"25.5"`).
pub fn decimal_text(value: Decimal) -> String {
    value.normalize().to_string()
}

/// As metas por classe como o histórico mostra: o percentual de cada classe
/// (`{ "br_stocks": 40.0, … }`, as sete).
pub fn targets_value(targets: Targets) -> Value {
    Value::Object(
        AssetClass::ALL
            .into_iter()
            .map(|class| {
                let percent = Decimal::from(targets.get(class)) / Decimal::ONE_HUNDRED;
                (class.as_str().to_owned(), json!(percent.to_f64()))
            })
            .collect(),
    )
}

/// As metas por classe exatas, em pontos-base, para o desfazer conferir e
/// restaurar (`{ "br_stocks": 4000, … }`).
pub fn targets_code(targets: Targets) -> Value {
    Value::Object(
        AssetClass::ALL
            .into_iter()
            .map(|class| (class.as_str().to_owned(), json!(targets.get(class))))
            .collect(),
    )
}

/// As metas de [`targets_code`]; `None` se o valor não é desse formato.
pub fn targets_from_code(value: &Value) -> Option<Targets> {
    let object = value.as_object()?;
    let mut targets = Targets::default();
    for class in AssetClass::ALL {
        let bp = object.get(class.as_str())?.as_u64()?;
        targets.set(class, u32::try_from(bp).ok()?);
    }
    Some(targets)
}

/// Um lançamento de hoje no livro: o id, o ativo e a entrada.
#[derive(Debug, Clone, PartialEq)]
pub struct BookLine {
    pub id: Uuid,
    pub asset_id: Uuid,
    pub entry: Entry,
}

/// O livro de cada ativo tocado ainda fecha depois do desfazer: sem os
/// lançamentos `removed` e com os `restored` de volta (o apagado, ou o de
/// antes de uma edição, com a ordem de entrada dele). `current` traz o livro
/// inteiro de cada ativo tocado.
pub fn book_fits(current: &[BookLine], removed: &HashSet<Uuid>, restored: &[BookLine]) -> bool {
    let touched: HashSet<Uuid> = current
        .iter()
        .filter(|line| removed.contains(&line.id))
        .chain(restored)
        .map(|line| line.asset_id)
        .collect();
    touched.into_iter().all(|asset| {
        let entries: Vec<Entry> = current
            .iter()
            .filter(|line| line.asset_id == asset && !removed.contains(&line.id))
            .chain(restored.iter().filter(|line| line.asset_id == asset))
            .map(|line| line.entry.clone())
            .collect();
        replay(&entries).is_ok()
    })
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
    use crate::domain::ledger::Kind;
    use rust_decimal_macros::dec;
    use time::Duration;

    const AT: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    #[test]
    fn actions_go_both_ways() {
        for action in ChangeAction::ALL {
            assert_eq!(ChangeAction::parse(action.as_str()), Some(action));
            assert_eq!(ChangeAction::read(action.as_str()), action);
        }
        assert_eq!(ChangeAction::parse("delete_asset"), None);
        // O código de uma versão mais nova se lê, como desconhecido.
        assert_eq!(
            ChangeAction::read("future_book_action"),
            ChangeAction::Unknown
        );
        assert_eq!(ChangeAction::parse("unknown"), None);
        assert!(!ChangeAction::ALL.contains(&ChangeAction::Unknown));
    }

    #[test]
    fn an_action_of_a_newer_version_never_undoes_here() {
        let today = [
            Today::Unknown,
            follow(Some(AT)),
            Today::Asset(None),
            Today::Ceiling(None),
        ];
        for state in today {
            for newer in [false, true] {
                assert_eq!(
                    blocked(ChangeAction::Unknown, AT, None, newer, &state),
                    Some(Blocked::NewerVersion),
                    "{state:?}"
                );
            }
        }
        let skip = UndoSkip::Blocked(Blocked::NewerVersion);
        assert_eq!(skip.as_str(), "newer_version");
        assert_eq!(skip.blocked(), Some(Blocked::NewerVersion));
        // Estado desconhecido numa ação conhecida: ninguém mexe.
        assert_eq!(
            blocked(ChangeAction::Follow, AT, None, false, &Today::Unknown),
            Some(Blocked::ChangedLater)
        );
    }

    #[test]
    fn the_ceiling_reads_as_the_screen_and_round_trips_exactly() {
        for choice in [
            CeilingChoice::None,
            CeilingChoice::Manual(dec!(30.1)),
            CeilingChoice::Manual(dec!(123456789012345.12345678)),
            CeilingChoice::Method(CeilingMethod::Graham),
            CeilingChoice::Method(CeilingMethod::FundYield),
        ] {
            let code = ceiling_code(choice);
            assert_eq!(ceiling_from_code(&code), Some(choice), "{code}");
        }
        assert_eq!(
            ceiling_code(CeilingChoice::Manual(dec!(30.50))),
            "manual:30.5"
        );
        assert_eq!(
            ceiling_value(CeilingChoice::Manual(dec!(30.5))),
            json!({ "method": "manual", "value": 30.5 })
        );
        assert_eq!(
            ceiling_value(CeilingChoice::None),
            json!({ "method": "none", "value": null })
        );
        for bad in ["talvez", "manual:", "manual:x", "graham:1"] {
            assert_eq!(ceiling_from_code(bad), None, "{bad}");
        }
    }

    #[test]
    fn undo_skips_read_as_the_contract() {
        assert_eq!(UndoSkip::AlreadyUndone.as_str(), "already_undone");
        assert_eq!(UndoSkip::AlreadyUndone.blocked(), None);
        let limit = UndoSkip::Blocked(Blocked::Limit);
        assert_eq!(limit.as_str(), "limit");
        assert_eq!(limit.blocked(), Some(Blocked::Limit));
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

    fn follow(since: Option<OffsetDateTime>) -> Today {
        Today::Follow(FollowToday {
            since,
            full: false,
            available: true,
        })
    }

    #[test]
    fn follow_undoes_only_the_follow_the_assistant_made() {
        let undo = |today: &Today| blocked(ChangeAction::Follow, AT, None, false, today);
        assert_eq!(undo(&follow(Some(AT))), None);
        assert_eq!(undo(&follow(Some(AT - Duration::days(1)))), None);
        assert_eq!(undo(&follow(None)), Some(Blocked::ChangedLater));
        // A pessoa deixou de seguir e seguiu de novo depois: o seguir é dela.
        assert_eq!(
            undo(&follow(Some(AT + Duration::seconds(1)))),
            Some(Blocked::ChangedLater)
        );
    }

    #[test]
    fn unfollow_undoes_while_not_followed_available_and_under_the_limit() {
        let undo = |today: FollowToday| {
            blocked(
                ChangeAction::Unfollow,
                AT,
                None,
                false,
                &Today::Follow(today),
            )
        };
        let free = FollowToday {
            since: None,
            full: false,
            available: true,
        };
        assert_eq!(undo(free), None);
        assert_eq!(
            undo(FollowToday { full: true, ..free }),
            Some(Blocked::Limit)
        );
        for changed in [
            FollowToday {
                since: Some(AT),
                full: true,
                ..free
            },
            FollowToday {
                available: false,
                ..free
            },
        ] {
            assert_eq!(undo(changed), Some(Blocked::ChangedLater), "{changed:?}");
        }
    }

    #[test]
    fn an_addition_undoes_only_as_added_and_without_records() {
        let opening = Records {
            openings: 1,
            ..Records::default()
        };
        let undo = |asset: Option<AssetToday>| {
            blocked(
                ChangeAction::AddAsset,
                AT,
                None,
                false,
                &Today::Asset(asset),
            )
        };
        let as_added = AssetToday {
            records: opening,
            as_added: true,
        };
        assert_eq!(undo(Some(as_added)), None);
        assert_eq!(
            undo(Some(AssetToday {
                records: Records::default(),
                as_added: true
            })),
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
            // Um lançamento depois é o motivo mais claro, mesmo com o resto mudado.
            assert_eq!(
                undo(Some(AssetToday {
                    records,
                    as_added: false
                })),
                Some(Blocked::HasRecords),
                "{records:?}"
            );
        }
        assert_eq!(
            undo(Some(AssetToday {
                as_added: false,
                ..as_added
            })),
            Some(Blocked::ChangedLater)
        );
        assert_eq!(undo(None), Some(Blocked::ChangedLater));
    }

    #[test]
    fn a_ceiling_undoes_only_while_it_is_still_the_one_set() {
        let after = CeilingChoice::Method(CeilingMethod::Graham);
        let undo = |current: Option<CeilingChoice>, after: Option<CeilingChoice>| {
            blocked(
                ChangeAction::SetCeiling,
                AT,
                after,
                false,
                &Today::Ceiling(current),
            )
        };
        assert_eq!(undo(Some(after), Some(after)), None);
        assert_eq!(
            undo(
                Some(CeilingChoice::Manual(dec!(12.50))),
                Some(CeilingChoice::Manual(dec!(12.5)))
            ),
            None
        );
        assert_eq!(
            undo(Some(CeilingChoice::None), Some(after)),
            Some(Blocked::ChangedLater)
        );
        assert_eq!(undo(None, Some(after)), Some(Blocked::ChangedLater));
        assert_eq!(undo(Some(after), None), Some(Blocked::ChangedLater));
    }

    #[test]
    fn a_state_of_another_action_never_undoes() {
        assert_eq!(
            blocked(ChangeAction::Follow, AT, None, false, &Today::Asset(None)),
            Some(Blocked::ChangedLater)
        );
        assert_eq!(
            blocked(ChangeAction::SetCeiling, AT, None, false, &follow(Some(AT))),
            Some(Blocked::ChangedLater)
        );
    }

    /// Uma ação mais nova e aberta do assistente no mesmo alvo segura a mais
    /// antiga, mesmo com o estado de hoje igual ao depois dela (a pessoa
    /// voltou a esse valor depois da mais nova).
    #[test]
    fn a_newer_open_action_on_the_same_target_holds_the_older_one() {
        let bazin = CeilingChoice::Method(CeilingMethod::Bazin);
        let as_left = [
            (ChangeAction::Follow, None, follow(Some(AT))),
            (
                ChangeAction::Unfollow,
                None,
                Today::Follow(FollowToday {
                    since: None,
                    full: true,
                    available: true,
                }),
            ),
            (
                ChangeAction::AddAsset,
                None,
                Today::Asset(Some(AssetToday {
                    records: Records::default(),
                    as_added: true,
                })),
            ),
            (
                ChangeAction::SetCeiling,
                Some(bazin),
                Today::Ceiling(Some(bazin)),
            ),
        ];
        for (action, after, today) in as_left {
            assert_eq!(
                blocked(action, AT, after, true, &today),
                Some(Blocked::ChangedLater),
                "{action:?}"
            );
        }
        // Sem a mais nova, o teto ainda igual se desfaz.
        assert_eq!(
            blocked(
                ChangeAction::SetCeiling,
                AT,
                Some(bazin),
                false,
                &Today::Ceiling(Some(bazin))
            ),
            None
        );
        // O lançamento depois continua sendo o motivo dito.
        let bought = Today::Asset(Some(AssetToday {
            records: Records {
                others: 1,
                ..Records::default()
            },
            as_added: false,
        }));
        assert_eq!(
            blocked(ChangeAction::AddAsset, AT, None, true, &bought),
            Some(Blocked::HasRecords)
        );
    }

    #[test]
    fn a_created_portfolio_undoes_only_while_empty_and_as_created() {
        let undo = |today: Option<PortfolioToday>| {
            blocked(
                ChangeAction::CreatePortfolio,
                AT,
                None,
                false,
                &Today::Portfolio(today),
            )
        };
        let fresh = PortfolioToday {
            records: false,
            as_created: true,
        };
        assert_eq!(undo(Some(fresh)), None);
        assert_eq!(
            undo(Some(PortfolioToday {
                records: true,
                as_created: false
            })),
            Some(Blocked::HasRecords)
        );
        assert_eq!(
            undo(Some(PortfolioToday {
                as_created: false,
                ..fresh
            })),
            Some(Blocked::ChangedLater)
        );
        assert_eq!(undo(None), Some(Blocked::ChangedLater));
    }

    #[test]
    fn edited_fields_undo_only_as_left_and_restorable() {
        for action in [ChangeAction::UpdatePortfolio, ChangeAction::SetClassTargets] {
            let undo = |today: Option<FieldsToday>| {
                blocked(action, AT, None, false, &Today::Fields(today))
            };
            let left = FieldsToday {
                as_left: true,
                restorable: true,
            };
            assert_eq!(undo(Some(left)), None, "{action:?}");
            for changed in [
                Some(FieldsToday {
                    as_left: false,
                    ..left
                }),
                Some(FieldsToday {
                    restorable: false,
                    ..left
                }),
                None,
            ] {
                assert_eq!(undo(changed), Some(Blocked::ChangedLater), "{action:?}");
            }
        }
    }

    #[test]
    fn the_book_undoes_as_left_and_says_why_it_does_not() {
        let left = BookToday {
            as_left: true,
            fits: true,
        };
        let depends = BookToday {
            fits: false,
            ..left
        };
        let edited = BookToday {
            as_left: false,
            fits: false,
        };
        for action in [
            ChangeAction::AddTransaction,
            ChangeAction::UpdateTransaction,
            ChangeAction::RegisterContribution,
            ChangeAction::TransferPosition,
        ] {
            let undo =
                |today: Option<BookToday>| blocked(action, AT, None, false, &Today::Book(today));
            assert_eq!(undo(Some(left)), None, "{action:?}");
            // Uma venda depois que depende do lançamento: registro da pessoa.
            assert_eq!(undo(Some(depends)), Some(Blocked::HasRecords), "{action:?}");
            assert_eq!(
                undo(Some(edited)),
                Some(Blocked::ChangedLater),
                "{action:?}"
            );
            assert_eq!(undo(None), Some(Blocked::ChangedLater), "{action:?}");
            assert_eq!(
                blocked(action, AT, None, true, &Today::Book(Some(left))),
                Some(Blocked::ChangedLater),
                "{action:?}"
            );
        }
        // Recriar o apagado que o livro não comporta mais: mudou depois.
        let restore = |today: Option<BookToday>| {
            blocked(
                ChangeAction::DeleteTransaction,
                AT,
                None,
                false,
                &Today::Book(today),
            )
        };
        assert_eq!(restore(Some(left)), None);
        assert_eq!(restore(Some(depends)), Some(Blocked::ChangedLater));
        assert_eq!(restore(None), Some(Blocked::ChangedLater));
        // O estado de outra ação nunca desfaz.
        assert_eq!(
            blocked(
                ChangeAction::AddTransaction,
                AT,
                None,
                false,
                &Today::Asset(None)
            ),
            Some(Blocked::ChangedLater)
        );
    }

    fn line(id: u128, asset: u128, kind: Kind, day: u8, seq: i64, quantity: Decimal) -> BookLine {
        BookLine {
            id: Uuid::from_u128(id),
            asset_id: Uuid::from_u128(asset),
            entry: Entry {
                kind,
                trade_date: time::Date::from_calendar_date(2026, time::Month::March, day).unwrap(),
                seq,
                quantity,
                unit_price: Some(dec!(10)),
                fees: Decimal::ZERO,
                fx_rate: Decimal::ONE,
            },
        }
    }

    #[test]
    fn the_book_fits_without_what_the_assistant_wrote() {
        let buy = line(1, 100, Kind::Buy, 2, 1, dec!(10));
        let sell = line(2, 100, Kind::Sell, 5, 2, dec!(6));
        let other = line(3, 200, Kind::Buy, 2, 3, dec!(1));
        let book = vec![buy.clone(), sell.clone(), other.clone()];
        let removed = |ids: &[u128]| ids.iter().map(|i| Uuid::from_u128(*i)).collect();
        // Tirar a venda: fecha. Tirar a compra que sustenta a venda: não.
        assert!(book_fits(&book, &removed(&[2]), &[]));
        assert!(!book_fits(&book, &removed(&[1]), &[]));
        // Nada tocado: fecha (o livro de outro ativo nem entra na conta).
        assert!(book_fits(&book, &HashSet::new(), &[]));
        // Voltar a edição: a compra era de 5, a venda de 6 não cabe.
        let smaller = line(1, 100, Kind::Buy, 2, 1, dec!(5));
        assert!(!book_fits(&book, &removed(&[1]), &[smaller]));
        // Recriar a compra apagada antes da venda: fecha de novo.
        let without_buy = vec![sell, other];
        assert!(book_fits(&without_buy, &HashSet::new(), &[buy]));
        // Recriar uma venda grande demais: não fecha.
        let big_sell = line(9, 200, Kind::Sell, 9, 9, dec!(2));
        assert!(!book_fits(&without_buy, &HashSet::new(), &[big_sell]));
    }

    #[test]
    fn targets_read_as_percent_and_round_trip_exactly() {
        let mut targets = Targets::default();
        targets.set(AssetClass::BrStocks, 4050);
        targets.set(AssetClass::BrReits, 5950);
        let value = targets_value(targets);
        assert_eq!(value["br_stocks"], json!(40.5));
        assert_eq!(value["crypto"], json!(0.0));
        assert_eq!(targets_from_code(&targets_code(targets)), Some(targets));
        assert_eq!(targets_from_code(&json!({ "br_stocks": 10 })), None);
        assert_eq!(targets_from_code(&json!("x")), None);
    }
}
