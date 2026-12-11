//! Ordenar uma lista pela coluna, no servidor, antes do corte (paginação ou
//! teto). A regra é uma só para toda rota que ordena (`docs/api.md`,
//! "Ordenar no servidor"):
//!
//! - os parâmetros são `sort` (a chave) e `direction` (`asc` ou `desc`); sem
//!   `direction`, vale a primeira direção do tipo da chave (número, maior
//!   primeiro; data passada, mais recente; data futura, mais próxima; texto,
//!   de A a Z; estado e tipo, na ordem fixa); `direction` sem `sort`, chave ou
//!   sentido desconhecidos são recusados, nunca ignorados;
//! - sem valor (nulo, texto vazio) vai **sempre para o fim**, nos dois
//!   sentidos;
//! - empate fica na ordem em que a lista veio (a ordem padrão da rota): a
//!   ordenação é estável e não há critério de desempate escondido;
//! - texto compara sem acento e sem caixa ([`fold`]), com os trechos de
//!   dígitos pelo valor (`BOVA9` antes de `BOVA11`), como o
//!   `Intl.Collator("pt-BR", { sensitivity: "base", numeric: true })` da tela.

use std::cmp::Ordering;

use super::news::fold;

/// O sentido da ordem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Asc,
    Desc,
}

impl Direction {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "asc" => Some(Direction::Asc),
            "desc" => Some(Direction::Desc),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Asc => "asc",
            Direction::Desc => "desc",
        }
    }

    /// A comparação crescente, no sentido pedido.
    pub fn apply(self, ordering: Ordering) -> Ordering {
        match self {
            Direction::Asc => ordering,
            Direction::Desc => ordering.reverse(),
        }
    }
}

/// A ordem pedida: a chave da rota e o sentido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order<K> {
    pub key: K,
    pub direction: Direction,
}

/// Por que `sort`/`direction` não valem. O texto atravessa o log: sem acento.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OrderError {
    #[error("Valor desconhecido em sort: {0}.")]
    UnknownKey(String),
    #[error("Valor desconhecido em direction: {0}.")]
    UnknownDirection(String),
    #[error("direction vai junto com sort.")]
    DirectionWithoutSort,
}

/// Uma chave da tabela de uma rota: o nome no parâmetro, a chave e a primeira
/// direção dela (a do primeiro clique na tela).
pub type KeyEntry<K> = (&'static str, K, Direction);

/// A chave `text` numa tabela de chaves.
pub fn lookup<K: Copy>(table: &[KeyEntry<K>], text: &str) -> Option<(K, Direction)> {
    table
        .iter()
        .find(|(name, _, _)| *name == text)
        .map(|(_, key, first)| (*key, *first))
}

/// Lê `sort` e `direction`. `key` diz a chave e a primeira direção dela (ou
/// `None` se a rota, ou a visão pedida, não tem essa chave). `Ok(None)`: sem
/// `sort`, a ordem de hoje da rota.
pub fn requested<K>(
    sort: Option<&str>,
    direction: Option<&str>,
    key: impl Fn(&str) -> Option<(K, Direction)>,
) -> Result<Option<Order<K>>, OrderError> {
    let direction = direction
        .map(|d| Direction::parse(d.trim()).ok_or_else(|| OrderError::UnknownDirection(d.into())))
        .transpose()?;
    let Some(sort) = sort else {
        return match direction {
            Some(_) => Err(OrderError::DirectionWithoutSort),
            None => Ok(None),
        };
    };
    let (key, first) = key(sort.trim()).ok_or_else(|| OrderError::UnknownKey(sort.into()))?;
    Ok(Some(Order {
        key,
        direction: direction.unwrap_or(first),
    }))
}

/// Compara dois valores no sentido pedido, com o vazio no fim nos dois
/// sentidos.
pub fn compare<V: Ord>(a: Option<&V>, b: Option<&V>, direction: Direction) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => direction.apply(x.cmp(y)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// As linhas pelo valor que `value` lê de cada uma, no sentido pedido. O
/// vazio vai para o fim nos dois sentidos; o empate fica na ordem em que as
/// linhas vieram (estável). O valor é lido uma vez por linha.
pub fn sorted<T, V: Ord>(
    rows: Vec<T>,
    direction: Direction,
    value: impl Fn(&T) -> Option<V>,
) -> Vec<T> {
    let mut keyed: Vec<(Option<V>, T)> = rows.into_iter().map(|row| (value(&row), row)).collect();
    keyed.sort_by(|a, b| compare(a.0.as_ref(), b.0.as_ref(), direction));
    keyed.into_iter().map(|(_, row)| row).collect()
}

/// Como ler uma lista com teto que o banco já devolve numa ordem (a
/// `natural`, a de sem `sort`): o corte que vai no SQL e a ordem que ainda
/// falta aplicar em memória.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading<K> {
    /// `Some(teto)`: o banco corta (`LIMIT`) e devolve só o que a resposta
    /// mostra. `None`: o banco devolve o conjunto inteiro do filtro, e o
    /// corte vem depois de ordenar.
    pub limit: Option<i64>,
    /// A ordem a aplicar em memória antes do corte; `None`: a do banco basta.
    pub order: Option<Order<K>>,
}

impl<K: PartialEq> Reading<K> {
    /// Pedir a própria `natural`, ou não pedir nada, não muda a lista: a
    /// ordenação é estável e a lista já vem nessa ordem, com o empate dela.
    /// Então o corte fica no banco, sem ler o conjunto inteiro. Só outra ordem
    /// lê o conjunto inteiro do filtro para ordenar antes de cortar.
    pub fn of(requested: Option<Order<K>>, natural: Order<K>, shown: i64) -> Self {
        let order = requested.filter(|order| *order != natural);
        Self {
            limit: order.is_none().then_some(shown),
            order,
        }
    }
}

/// A posição de `value` numa ordem fixa (tipo de provento, tipo de
/// movimento): fora da lista é vazio.
pub fn rank<T: PartialEq>(order: &[T], value: &T) -> Option<usize> {
    order.iter().position(|v| v == value)
}

/// Um texto pronto para ordenar: sem acento, sem caixa e com a pontuação
/// reduzida a um espaço ([`fold`]); os números comparam pelo valor.
#[derive(Debug, Clone)]
pub struct TextKey(String);

impl TextKey {
    /// `None` quando não sobra letra nem dígito (texto vazio é vazio).
    pub fn of(text: &str) -> Option<Self> {
        let folded = fold(text);
        (!folded.is_empty()).then_some(Self(folded))
    }
}

impl PartialEq for TextKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for TextKey {}

impl PartialOrd for TextKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for TextKey {
    fn cmp(&self, other: &Self) -> Ordering {
        natural(&self.0, &other.0)
    }
}

/// A classe de um caractere já dobrado, na ordem do colador: espaço, dígito,
/// letra.
fn class(c: char) -> u8 {
    if c == ' ' {
        0
    } else if c.is_ascii_digit() {
        1
    } else {
        2
    }
}

/// Os dígitos seguidos a partir daqui, sem os zeros da frente.
fn digits(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut run = String::new();
    while let Some(c) = chars.next_if(char::is_ascii_digit) {
        if !(run.is_empty() && c == '0') {
            run.push(c);
        }
    }
    run
}

/// Dois textos dobrados em ordem natural: trecho de dígitos pelo valor (mais
/// dígitos significativos é maior), o resto caractere a caractere.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        let ordering = match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let (m, n) = (digits(&mut x), digits(&mut y));
                m.len().cmp(&n.len()).then_with(|| m.cmp(&n))
            }
            (Some(c), Some(d)) => {
                x.next();
                y.next();
                class(c).cmp(&class(d)).then(c.cmp(&d))
            }
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Key {
        Value,
        Name,
    }

    const KEYS: [KeyEntry<Key>; 2] = [
        ("value", Key::Value, Direction::Desc),
        ("name", Key::Name, Direction::Asc),
    ];

    fn read(sort: Option<&str>, direction: Option<&str>) -> Result<Option<Order<Key>>, OrderError> {
        requested(sort, direction, |s| lookup(&KEYS, s))
    }

    #[test]
    fn without_sort_the_route_keeps_its_order() {
        assert_eq!(read(None, None), Ok(None));
    }

    #[test]
    fn without_direction_the_key_opens_in_its_first_direction() {
        assert_eq!(
            read(Some("value"), None),
            Ok(Some(Order {
                key: Key::Value,
                direction: Direction::Desc
            }))
        );
        assert_eq!(
            read(Some("name"), None).unwrap().unwrap().direction,
            Direction::Asc
        );
        assert_eq!(
            read(Some("value"), Some("asc")).unwrap().unwrap().direction,
            Direction::Asc
        );
        assert_eq!(
            read(Some(" name "), Some(" desc ")).unwrap().unwrap(),
            Order {
                key: Key::Name,
                direction: Direction::Desc
            }
        );
    }

    #[test]
    fn what_the_route_does_not_know_is_refused() {
        assert_eq!(
            read(Some("preço"), None),
            Err(OrderError::UnknownKey("preço".into()))
        );
        assert_eq!(
            read(Some("value"), Some("down")),
            Err(OrderError::UnknownDirection("down".into()))
        );
        assert_eq!(
            read(None, Some("asc")),
            Err(OrderError::DirectionWithoutSort)
        );
        // Sentido inválido sem `sort` diz o sentido, não a falta de `sort`.
        assert_eq!(
            read(None, Some("x")),
            Err(OrderError::UnknownDirection("x".into()))
        );
        assert_eq!(
            OrderError::UnknownKey("preço".into()).to_string(),
            "Valor desconhecido em sort: preço."
        );
    }

    #[test]
    fn the_empty_goes_last_in_both_directions() {
        let rows = vec![
            ("a", Some(2)),
            ("b", None),
            ("c", Some(5)),
            ("d", None),
            ("e", Some(1)),
        ];
        let names = |rows: Vec<(&'static str, Option<i32>)>| -> Vec<&'static str> {
            rows.into_iter().map(|(n, _)| n).collect()
        };
        assert_eq!(
            names(sorted(rows.clone(), Direction::Desc, |r| r.1)),
            ["c", "a", "e", "b", "d"]
        );
        assert_eq!(
            names(sorted(rows, Direction::Asc, |r| r.1)),
            ["e", "a", "c", "b", "d"]
        );
    }

    #[test]
    fn a_tie_keeps_the_order_the_rows_came_in() {
        let rows = vec![("a", 1), ("b", 2), ("c", 1), ("d", 2), ("e", 1)];
        let names = |rows: Vec<(&'static str, i32)>| -> Vec<&'static str> {
            rows.into_iter().map(|(n, _)| n).collect()
        };
        assert_eq!(
            names(sorted(rows.clone(), Direction::Asc, |r| Some(r.1))),
            ["a", "c", "e", "b", "d"]
        );
        assert_eq!(
            names(sorted(rows, Direction::Desc, |r| Some(r.1))),
            ["b", "d", "a", "c", "e"]
        );
    }

    fn texts(list: &[&'static str], direction: Direction) -> Vec<&'static str> {
        sorted(list.to_vec(), direction, |t| TextKey::of(t))
    }

    #[test]
    fn text_ignores_accent_and_case() {
        assert_eq!(TextKey::of("Ação"), TextKey::of("acao"));
        assert_eq!(TextKey::of("ITAÚ"), TextKey::of("itau"));
        // "Ação" e "acao" empatam: ficam na ordem em que vieram.
        assert_eq!(
            texts(&["Banco", "Ação", "acao", "Açúcar"], Direction::Asc),
            ["Ação", "acao", "Açúcar", "Banco"]
        );
    }

    #[test]
    fn numbers_inside_text_compare_by_value() {
        assert_eq!(
            texts(&["BOVA11", "BOVA9", "BOVA10", "BOVA"], Direction::Asc),
            ["BOVA", "BOVA9", "BOVA10", "BOVA11"]
        );
        assert_eq!(
            texts(&["BOVA11", "BOVA9", "BOVA10"], Direction::Desc),
            ["BOVA11", "BOVA10", "BOVA9"]
        );
        // Zero à frente não muda o número.
        assert_eq!(TextKey::of("Lote 007"), TextKey::of("lote 7"));
        assert!(TextKey::of("lote 7") < TextKey::of("lote 70"));
        // Espaço antes de dígito, dígito antes de letra.
        assert!(TextKey::of("fii x") < TextKey::of("fii1"));
        assert!(TextKey::of("fii1") < TextKey::of("fiia"));
    }

    #[test]
    fn empty_text_is_empty() {
        assert_eq!(TextKey::of(""), None);
        assert_eq!(TextKey::of("  - "), None);
        assert_eq!(
            texts(&["", "Zeta", "  ", "alfa"], Direction::Desc),
            ["Zeta", "alfa", "", "  "]
        );
    }

    #[test]
    fn the_natural_order_reads_with_the_cut_in_the_database() {
        let natural = Order {
            key: Key::Value,
            direction: Direction::Desc,
        };
        let cut_in_sql = Reading {
            limit: Some(30),
            order: None,
        };
        assert_eq!(Reading::of(None, natural, 30), cut_in_sql);
        // Pedir por nome a ordem de sem `sort` dá a mesma lista: o corte
        // continua no banco.
        assert_eq!(Reading::of(Some(natural), natural, 30), cut_in_sql);
        // Outra ordem (outra chave, ou a mesma no outro sentido) lê tudo e
        // corta depois de ordenar.
        for other in [
            Order {
                key: Key::Value,
                direction: Direction::Asc,
            },
            Order {
                key: Key::Name,
                direction: Direction::Desc,
            },
        ] {
            assert_eq!(
                Reading::of(Some(other), natural, 30),
                Reading {
                    limit: None,
                    order: Some(other)
                }
            );
        }
        // Estável: ordenar pela ordem que a lista já tem não muda nada,
        // nem o empate.
        let rows = vec![("a", 3), ("b", 2), ("c", 2), ("d", 1)];
        assert_eq!(sorted(rows.clone(), Direction::Desc, |r| Some(r.1)), rows);
    }

    #[test]
    fn rank_is_the_position_in_the_fixed_order() {
        let order = ["contribution", "income", "sale"];
        assert_eq!(rank(&order, &"income"), Some(1));
        assert_eq!(rank(&order, &"other"), None);
        assert_eq!(Direction::parse("desc"), Some(Direction::Desc));
        assert_eq!(Direction::Asc.as_str(), "asc");
    }
}
