//! Quantos títulos da espécie do papel existem, para dizer que parte deles
//! trocou de mão.

use serde::Serialize;

use crate::domain::b3_history::HistoryKind;

/// Por que o papel não tem o número de títulos emitidos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssuedGap {
    /// A unit é um pacote de ações: ninguém publica quantas existem.
    Unit,
    /// A CVM soma as preferenciais; quantas são PNA e quantas PNB, não diz.
    ShareClass,
    Unknown,
}

impl IssuedGap {
    pub const ALL: [IssuedGap; 3] = [IssuedGap::Unit, IssuedGap::ShareClass, IssuedGap::Unknown];

    pub fn as_str(self) -> &'static str {
        match self {
            IssuedGap::Unit => "unit",
            IssuedGap::ShareClass => "share_class",
            IssuedGap::Unknown => "unknown",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        IssuedGap::ALL.into_iter().find(|g| g.as_str() == value)
    }
}

/// O que se sabe dos títulos do emissor. `total`: todas as ações, ou as cotas
/// do fundo, da página do emissor na B3 (relida a cada poucos dias); `common`
/// e `preferred`: o capital do formulário da CVM.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Capital {
    pub total: Option<f64>,
    pub common: Option<f64>,
    pub preferred: Option<f64>,
}

/// A espécie do papel pela especificação da B3 (`PNA     N1` → `PNA`); só a
/// ação tem.
pub fn share_class(kind: HistoryKind, specification: &str) -> Option<String> {
    let class = specification.split_whitespace().next()?;
    (kind == HistoryKind::Stock && matches!(class.get(..2), Some("ON" | "PN")))
        .then(|| class.to_owned())
}

/// Os títulos da espécie do papel. A divisão entre ordinárias e preferenciais
/// é a da CVM; o total, o da B3, que já conta a emissão e o desdobramento
/// recentes.
pub fn issued(kind: HistoryKind, class: Option<&str>, capital: &Capital) -> Result<f64, IssuedGap> {
    let count = match (kind, class) {
        (HistoryKind::Unit, _) => return Err(IssuedGap::Unit),
        (HistoryKind::Stock, Some("ON")) => of_class(capital, capital.common),
        (HistoryKind::Stock, Some("PN")) => of_class(capital, capital.preferred),
        (HistoryKind::Stock, Some(_)) => return Err(IssuedGap::ShareClass),
        (HistoryKind::Stock, None) => None,
        _ => capital.total,
    };
    count.filter(|n| *n > 0.0).ok_or(IssuedGap::Unknown)
}

fn of_class(capital: &Capital, of_class: Option<f64>) -> Option<f64> {
    let count = of_class?;
    let filed = capital.common? + capital.preferred?;
    Some(match capital.total.filter(|_| filed > 0.0) {
        Some(total) => total * (count / filed),
        None => count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPITAL: Capital = Capital {
        total: Some(4_000.0),
        common: Some(500.0),
        preferred: Some(1_500.0),
    };

    fn of(kind: HistoryKind, class: Option<&str>) -> Result<f64, IssuedGap> {
        issued(kind, class, &CAPITAL)
    }

    #[test]
    fn the_class_of_the_share_takes_its_part_of_the_total() {
        assert_eq!(of(HistoryKind::Stock, Some("ON")), Ok(1_000.0));
        assert_eq!(of(HistoryKind::Stock, Some("PN")), Ok(3_000.0));
        assert_eq!(of(HistoryKind::Fii, None), Ok(4_000.0));
        // Sem a B3, o capital que a companhia entregou à CVM.
        let filed = Capital {
            total: None,
            ..CAPITAL
        };
        assert_eq!(issued(HistoryKind::Stock, Some("ON"), &filed), Ok(500.0));
    }

    #[test]
    fn what_nobody_publishes_has_its_reason() {
        assert_eq!(of(HistoryKind::Unit, None), Err(IssuedGap::Unit));
        assert_eq!(
            of(HistoryKind::Stock, Some("PNB")),
            Err(IssuedGap::ShareClass)
        );
        assert_eq!(of(HistoryKind::Stock, None), Err(IssuedGap::Unknown));
        // Sem o capital da CVM, o total não diz quanto é de cada espécie.
        let total = Capital {
            common: None,
            preferred: None,
            ..CAPITAL
        };
        assert_eq!(
            issued(HistoryKind::Stock, Some("ON"), &total),
            Err(IssuedGap::Unknown)
        );
        // A PN de quem a CVM diz não ter preferencial.
        let common_only = Capital {
            preferred: Some(0.0),
            ..CAPITAL
        };
        assert_eq!(
            issued(HistoryKind::Stock, Some("PN"), &common_only),
            Err(IssuedGap::Unknown)
        );
        for gap in IssuedGap::ALL {
            assert_eq!(IssuedGap::parse(gap.as_str()), Some(gap));
        }
        assert_eq!(IssuedGap::parse("none"), None);
    }

    #[test]
    fn the_class_is_the_first_word_of_the_specification() {
        let class = |text| share_class(HistoryKind::Stock, text);
        assert_eq!(class("ON      NM").as_deref(), Some("ON"));
        assert_eq!(class("PNA EDJ N1").as_deref(), Some("PNA"));
        assert_eq!(class("DR1"), None);
        assert_eq!(class(""), None);
        assert_eq!(share_class(HistoryKind::Unit, "UNT     N2"), None);
        assert_eq!(share_class(HistoryKind::Fii, "CI"), None);
    }
}
