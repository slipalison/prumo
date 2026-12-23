//! A nota de estabilidade calculada do Selo Prumo (docs/selo.md, "A nota
//! calculada"): quantas vezes a operação das companhias de um segmento dá
//! prejuízo, se o segmento é essencial, e o histórico da própria empresa.
//! Regra pura: sem banco, sem rede.

use rust_decimal::Decimal;

/// O resultado da operação de uma companhia num exercício (a linha da DRE que
/// docs/selo.md define; negativo é prejuízo). Zero não é resultado: não entra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperatingYear {
    pub cvm_code: i32,
    /// O ano em que o exercício termina.
    pub year: i32,
    pub result: Decimal,
}

/// Uma companhia do cadastro da CVM, esteja ou não na bolsa hoje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredCompany {
    pub cvm_code: i32,
    /// `SETOR_ATIV`.
    pub activity: Option<String>,
    /// `CATEG_REG` (`Categoria A`).
    pub category: Option<String>,
    /// `TP_MERC` (`BOLSA`).
    pub market: Option<String>,
}
