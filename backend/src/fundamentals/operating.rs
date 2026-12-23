//! O resultado da operação de todas as companhias da CVM, para a nota de
//! estabilidade calculada do Selo Prumo (docs/selo.md, "A nota calculada").
//!
//! Sai da DFP de cada ano (`CIA_ABERTA/DOC/DFP/DADOS/dfp_cia_aberta_AAAA.zip`), a
//! mesma do histórico, mas lida para todas as companhias do arquivo, e só nas
//! duas DRE (a individual e a consolidada). De cada companhia fica um número, o
//! do exercício do arquivo:
//!
//! - só o exercício inteiro (coluna `ÚLTIMO`, 12 meses), na maior versão;
//! - a consolidada no lugar da individual, quando a companhia a preenche;
//! - a linha é a de "antes do resultado financeiro e dos tributos"; no banco, na
//!   seguradora e em quem ganha mais com dinheiro do que com venda, a de "antes
//!   dos tributos".
//!
//! O arquivo é lido linha a linha, um quadro por vez: da DRE inteira (até 49 mil
//! linhas por quadro) ficam em memória só as contas de nível 1 e a primeira filha
//! de cada uma, de umas 700 companhias.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Seek};
use std::ops::RangeInclusive;

use rust_decimal::Decimal;
use time::Date;

use super::cvm::{
    csv_reader, date, entry_name, fold_order, format_error, integer, multiplier, number,
    statement_entry, text, Columns, MAX_CSV,
};
use super::download::{FetchError, Limited, ZipEntries};
use crate::domain::fundamentals::{fold, Column, FilingKind, Scope, Statement};
use crate::domain::stability::OperatingYear;

/// Os dias de um exercício inteiro: 12 meses, com a folga de quem fecha o ano em
/// 52 ou 53 semanas. O de uma companhia nova, ou o de quem mudou a data de
/// fechamento, é mais curto e não conta.
const FULL_YEAR_DAYS: RangeInclusive<i64> = 360..=371;
/// A receita de vendas.
const SALES: &str = "3.01";
/// A primeira filha do resultado financeiro, pelo texto (fica em 3.06.01).
const FINANCE_INCOME: &str = "receitas financeiras";

/// Onde estão as colunas da DRE.
struct IncomeColumns {
    cvm: usize,
    version: usize,
    currency: usize,
    scale: usize,
    order: usize,
    start: usize,
    end: usize,
    code: usize,
    description: usize,
    value: usize,
}

/// Uma linha da DRE que conta.
struct Row {
    cvm_code: i32,
    version: i32,
    end: Date,
    code: String,
    account: Account,
}

/// Uma conta: o texto dela (sem acento, em minúsculas) e o valor em reais.
struct Account {
    label: String,
    value: Decimal,
}

/// Se a conta é de nível 1 (`3.05`).
fn top_level(code: &str) -> bool {
    matches!(code.as_bytes(), [b'3', b'.', a, b] if a.is_ascii_digit() && b.is_ascii_digit())
}

/// Se a conta é de nível 1 ou a primeira filha de uma (`3.06.01`).
fn kept(code: &str) -> bool {
    top_level(code) || code.strip_suffix(".01").is_some_and(top_level)
}

impl IncomeColumns {
    fn read(columns: &Columns) -> Result<Self, FetchError> {
        Ok(Self {
            cvm: columns.index("CD_CVM")?,
            version: columns.index("VERSAO")?,
            currency: columns.index("MOEDA")?,
            scale: columns.index("ESCALA_MOEDA")?,
            order: columns.index("ORDEM_EXERC")?,
            start: columns.index("DT_INI_EXERC")?,
            end: columns.index("DT_FIM_EXERC")?,
            code: columns.index("CD_CONTA")?,
            description: columns.index("DS_CONTA")?,
            value: columns.index("VL_CONTA")?,
        })
    }

    /// A linha, se é de uma conta que interessa num exercício inteiro.
    fn of(&self, record: &csv::ByteRecord) -> Option<Row> {
        let code = text(record, self.code);
        if !kept(&code) || fold_order(&text(record, self.order)) != Some(Column::Current) {
            return None;
        }
        let end = date(record, self.end)?;
        let days = (end - date(record, self.start)?).whole_days() + 1;
        if !FULL_YEAR_DAYS.contains(&days) {
            return None;
        }
        let multiplier = multiplier(&text(record, self.currency), &text(record, self.scale))?;
        Some(Row {
            cvm_code: integer(record, self.cvm)?,
            version: integer(record, self.version)?,
            end,
            account: Account {
                label: fold(&text(record, self.description)),
                value: (number(&text(record, self.value))? * multiplier).normalize(),
            },
            code,
        })
    }
}

/// A DRE de uma companhia num quadro.
#[derive(Default)]
struct IncomeStatement {
    /// A versão e o fim do exercício: a maior versão vale inteira, e as contas de
    /// dois exercícios nunca se misturam.
    document: Option<(i32, Date)>,
    accounts: BTreeMap<String, Account>,
}

impl IncomeStatement {
    fn offer(&mut self, row: Row) {
        let document = Some((row.version, row.end));
        if document < self.document {
            return;
        }
        if document > self.document {
            self.document = document;
            self.accounts.clear();
        }
        self.accounts.insert(row.code, row.account);
    }

    /// A conta de nível 1 com este texto; se há mais de uma, a de código maior (a
    /// mais perto do lucro).
    fn last(&self, label: impl Fn(&str) -> bool) -> Option<&Account> {
        self.accounts
            .iter()
            .rev()
            .filter(|(code, _)| top_level(code))
            .map(|(_, account)| account)
            .find(|account| label(&account.label))
    }

    /// Se a companhia preencheu o quadro. Todo em zero é quadro em branco (quem
    /// não tem controladas entrega assim a consolidada); sem o lucro do período,
    /// está pela metade.
    fn filled(&self) -> bool {
        self.accounts.values().any(|a| !a.value.is_zero()) && self.last(is_net_result).is_some()
    }

    /// Se a companhia ganha mais com dinheiro do que com venda no ano.
    fn mostly_financial(&self) -> bool {
        let sales = self
            .accounts
            .get(SALES)
            .map_or(Decimal::ZERO, |a| a.value.max(Decimal::ZERO));
        self.accounts.iter().any(|(code, account)| {
            !top_level(code) && account.label == FINANCE_INCOME && account.value > sales
        })
    }

    /// O resultado da operação. `None`: nenhuma linha o diz.
    fn operating_result(&self) -> Option<Decimal> {
        let before_finance = (!self.mostly_financial())
            .then(|| self.last(|label| label.contains("antes do resultado financeiro")))
            .flatten();
        before_finance
            .or_else(|| self.last(is_before_taxes))
            .map(|account| account.value)
    }

    /// O exercício e o resultado da operação. `None`: a companhia não preencheu o
    /// quadro.
    fn close(&self) -> Option<Closed> {
        let (_, end) = self.document.filter(|_| self.filled())?;
        Some(Closed {
            year: end.year(),
            result: self.operating_result(),
        })
    }
}

/// "Lucro/Prejuízo Consolidado do Período" e as variações.
fn is_net_result(label: &str) -> bool {
    label.contains("periodo") && (label.contains("lucro") || label.contains("prejuizo"))
}

/// "Resultado Antes dos Tributos sobre o Lucro", ou o "antes da Tributação" do
/// plano dos bancos.
fn is_before_taxes(label: &str) -> bool {
    (label.contains("antes dos tributos") && !label.contains("financeiro"))
        || label.contains("antes da tributacao")
}

/// Um quadro preenchido, reduzido ao que fica.
struct Closed {
    year: i32,
    result: Option<Decimal>,
}

/// Lê uma das DRE: o quadro de cada companhia que a preencheu.
fn read_view<R: Read>(reader: R) -> Result<HashMap<i32, Closed>, FetchError> {
    let mut csv = csv_reader(reader);
    let columns = IncomeColumns::read(&Columns::read(&mut csv)?)?;
    let mut companies: HashMap<i32, IncomeStatement> = HashMap::new();
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        if let Some(row) = columns.of(&record) {
            companies.entry(row.cvm_code).or_default().offer(row);
        }
    }
    Ok(companies
        .into_iter()
        .filter_map(|(code, statement)| Some((code, statement.close()?)))
        .collect())
}

/// Lê o `.zip` da DFP de `year`: o resultado da operação de cada companhia do
/// arquivo, por código. Arquivo sem uma das DRE, ou sem companhia nenhuma, é erro,
/// não "nenhuma companhia".
///
/// A consolidada preenchida vale mesmo quando não diz o resultado da operação (ou
/// diz zero): a companhia fica sem o ano, porque o número da individual é de outra
/// coisa, a controladora sozinha.
pub fn parse_operating_results<R: Read + Seek>(
    reader: R,
    year: i32,
) -> Result<Vec<OperatingYear>, FetchError> {
    let (mut individual, mut consolidated) = (None, None);
    let mut entries = ZipEntries::new(reader).map_err(format_error)?;
    while let Some(entry) = entries.next_entry().map_err(format_error)? {
        let view = match statement_entry(&entry_name(&entry)?, FilingKind::Annual, year) {
            Some((Statement::Income, Scope::Individual)) => &mut individual,
            Some((Statement::Income, Scope::Consolidated)) => &mut consolidated,
            _ => continue,
        };
        *view = Some(read_view(Limited::new(entry, MAX_CSV))?);
    }
    let (Some(mut companies), Some(consolidated)) = (individual, consolidated) else {
        return Err(format_error(format!("falta uma DRE na DFP de {year}")));
    };
    companies.extend(consolidated);
    let mut results: Vec<OperatingYear> = companies
        .into_iter()
        .filter_map(|(cvm_code, closed)| {
            Some(OperatingYear {
                cvm_code,
                year: closed.year,
                result: closed.result.filter(|r| !r.is_zero())?,
            })
        })
        .collect();
    if results.is_empty() {
        return Err(format_error(format!(
            "DFP de {year} sem o resultado de nenhuma companhia"
        )));
    }
    results.sort_by_key(|r| r.cvm_code);
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::super::cvm::fixtures::{flow_row, zip, COMPANY_HEADER};
    use super::*;
    use rust_decimal_macros::dec;
    use std::io::Cursor;

    const YEAR: (&str, &str) = ("2025-01-01", "2025-12-31");
    const SOLD: (&str, &str) = ("3.01", "Receita de Venda de Bens e/ou Serviços");
    const BEFORE_FINANCE: (&str, &str) = (
        "3.05",
        "Resultado Antes do Resultado Financeiro e dos Tributos",
    );
    const FINANCE: (&str, &str) = ("3.06", "Resultado Financeiro");
    const FINANCE_IN: (&str, &str) = ("3.06.01", "Receitas Financeiras");
    const BEFORE_TAXES: (&str, &str) = ("3.07", "Resultado Antes dos Tributos sobre o Lucro");
    const NET: (&str, &str) = ("3.11", "Lucro/Prejuízo Consolidado do Período");

    /// Uma linha da DRE de 2025: versão 1, exercício inteiro, em milhares.
    fn row(cvm: i32, account: (&str, &str), value: i64) -> String {
        version_row(cvm, 1, YEAR, account, value)
    }

    fn version_row(
        cvm: i32,
        version: u32,
        dates: (&str, &str),
        account: (&str, &str),
        value: i64,
    ) -> String {
        flow_row(
            &format!("{cvm:06}"),
            dates.1,
            version,
            "ÚLTIMO",
            dates,
            account,
            &format!("{value}.0000000000"),
        )
    }

    /// Uma companhia que vende: a receita, o resultado da operação e o lucro.
    fn seller(cvm: i32, operating: i64, net: i64) -> Vec<String> {
        vec![
            row(cvm, SOLD, 1000),
            row(cvm, BEFORE_FINANCE, operating),
            row(cvm, FINANCE, -50),
            row(cvm, FINANCE_IN, 30),
            row(cvm, BEFORE_TAXES, operating - 50),
            row(cvm, NET, net),
        ]
    }

    fn statement(rows: Vec<String>) -> String {
        std::iter::once(COMPANY_HEADER.to_owned())
            .chain(rows)
            .collect::<Vec<_>>()
            .join("\r\n")
    }

    /// A consolidada vem antes da individual no `.zip`, como no de verdade.
    fn archive(consolidated: Vec<String>, individual: Vec<String>) -> Vec<u8> {
        zip(&[
            (
                "dfp_cia_aberta_2025.csv",
                "CNPJ_CIA;DT_REFER\r\n".to_owned(),
            ),
            ("dfp_cia_aberta_BPP_con_2025.csv", "nao e lido".to_owned()),
            ("dfp_cia_aberta_DRE_con_2025.csv", statement(consolidated)),
            ("dfp_cia_aberta_DRE_ind_2025.csv", statement(individual)),
        ])
    }

    fn read(consolidated: Vec<String>, individual: Vec<String>) -> Vec<(i32, Decimal)> {
        let bytes = archive(consolidated, individual);
        parse_operating_results(Cursor::new(&bytes), 2025)
            .unwrap()
            .into_iter()
            .map(|r| {
                assert_eq!(r.year, 2025);
                (r.cvm_code, r.result)
            })
            .collect()
    }

    #[test]
    fn every_company_of_the_file_has_its_operating_result() {
        let mut individual = seller(99902, -7, 3);
        individual.extend(seller(99901, 1, 1));
        // A consolidada substitui a individual; o prejuízo da operação é negativo
        // mesmo com lucro no fim.
        assert_eq!(
            read(seller(99901, 200, -10), individual),
            vec![(99901, dec!(200_000)), (99902, dec!(-7_000))]
        );
    }

    #[test]
    fn a_blank_or_unfinished_view_does_not_replace_the_other() {
        let blank = vec![
            row(99901, SOLD, 0),
            row(99901, BEFORE_FINANCE, 0),
            row(99901, NET, 0),
        ];
        // Sem a linha do lucro ou prejuízo do período.
        let unfinished = vec![row(99902, SOLD, 10), row(99902, BEFORE_FINANCE, 5)];
        let mut individual = seller(99901, 40, 30);
        individual.extend(seller(99902, 50, 30));
        assert_eq!(
            read([blank, unfinished].concat(), individual),
            vec![(99901, dec!(40_000)), (99902, dec!(50_000))]
        );
    }

    /// Quem preencheu a consolidada sem o resultado da operação, ou com ele em
    /// zero, fica sem o ano: o da individual é só o da controladora.
    #[test]
    fn a_filled_view_without_the_result_leaves_the_year_out() {
        let consolidated = [
            vec![row(99901, SOLD, 10), row(99901, NET, 5)],
            vec![row(99902, BEFORE_FINANCE, 0), row(99902, NET, 5)],
            seller(99903, 60, 30),
        ]
        .concat();
        let individual = [seller(99901, 40, 30), seller(99902, 50, 30)].concat();
        assert_eq!(read(consolidated, individual), vec![(99903, dec!(60_000))]);
    }

    #[test]
    fn a_bank_and_a_company_that_lives_on_interest_use_the_result_before_taxes() {
        // O plano dos bancos: sem a linha "antes do resultado financeiro".
        let bank = vec![
            row(99901, ("3.01", "Receitas de Intermediação Financeira"), 900),
            row(
                99901,
                ("3.05", "Resultado antes da Tributação sobre o Lucro"),
                -120,
            ),
            row(99901, ("3.09", "Lucro ou Prejuízo Líquido do Período"), 80),
        ];
        // A receita financeira passa da de vendas: vale o antes dos tributos.
        let lender = |cvm: i32, sold: i64| {
            vec![
                row(cvm, SOLD, sold),
                row(cvm, BEFORE_FINANCE, -15),
                row(cvm, FINANCE, 90),
                row(cvm, FINANCE_IN, 100),
                row(cvm, BEFORE_TAXES, 75),
                row(cvm, NET, 60),
            ]
        };
        // Igual à de vendas não passa; venda negativa conta como zero.
        let rows = [
            bank,
            lender(99902, 99),
            lender(99903, 100),
            lender(99904, -5),
        ]
        .concat();
        // Sem a linha antes dos tributos, quem vive de juros fica sem o ano.
        let nothing_before_taxes = lender(99905, 1)
            .into_iter()
            .filter(|r| !r.contains(BEFORE_TAXES.1))
            .collect::<Vec<_>>();
        assert_eq!(
            read([rows, nothing_before_taxes].concat(), Vec::new()),
            vec![
                (99901, dec!(-120_000)),
                (99902, dec!(75_000)),
                (99903, dec!(-15_000)),
                (99904, dec!(75_000)),
            ]
        );
    }

    /// Só a primeira filha com o texto exato é a receita financeira.
    #[test]
    fn only_the_finance_income_line_makes_a_company_financial() {
        let other = |code: &str, label: &str| {
            let mut rows = seller(99901, -15, 60);
            rows.push(row(99901, (code, label), 5000));
            read(rows, Vec::new())
        };
        let sells = vec![(99901, dec!(-15_000))];
        assert_eq!(other("3.08.01", "Receitas Financeiras Líquidas"), sells);
        assert_eq!(other("3.06.02", "Receitas Financeiras"), sells);
        assert_eq!(other("3.06.01.01", "Receitas Financeiras"), sells);
        assert_eq!(
            other("3.08.01", " RECEITAS FINANCEIRAS "),
            vec![(99901, dec!(-65_000))]
        );
    }

    #[test]
    fn the_line_closest_to_the_profit_wins() {
        let rows = vec![
            row(99901, SOLD, 1000),
            row(
                99901,
                ("3.07", "Resultado Antes do Resultado Financeiro, final"),
                70,
            ),
            row(99901, BEFORE_FINANCE, 50),
            row(99901, NET, 5),
        ];
        assert_eq!(read(rows, Vec::new()), vec![(99901, dec!(70_000))]);
    }

    #[test]
    fn only_the_highest_version_of_a_full_year_counts() {
        let dated = |version: u32, dates: (&str, &str), operating: i64| {
            vec![
                version_row(99901, version, dates, BEFORE_FINANCE, operating),
                version_row(99901, version, dates, NET, 1),
            ]
        };
        // A versão 2 troca a 1, e a 1 que vem depois não a desfaz.
        let rows = [dated(1, YEAR, 10), dated(2, YEAR, 20), dated(1, YEAR, 30)].concat();
        assert_eq!(read(rows, Vec::new()), vec![(99901, dec!(20_000))]);
        // 53 semanas é um ano; nove meses, não, nem numa versão maior.
        let long = ("2024-12-26", "2025-12-31");
        let short = ("2025-04-01", "2025-12-31");
        let rows = [dated(1, long, 10), dated(9, short, 90)].concat();
        assert_eq!(read(rows, Vec::new()), vec![(99901, dec!(10_000))]);
        // Dois exercícios inteiros no mesmo arquivo não se misturam: o mais novo.
        let older = ("2024-04-01", "2025-03-31");
        let mut rows = dated(1, YEAR, 40);
        rows.push(version_row(
            99901,
            1,
            older,
            ("3.07", "Resultado Antes do Resultado Financeiro"),
            99,
        ));
        assert_eq!(read(rows, Vec::new()), vec![(99901, dec!(40_000))]);
    }

    #[test]
    fn the_comparison_column_and_other_currencies_do_not_count() {
        let mut rows = seller(99901, 10, 5);
        rows.extend(
            seller(99901, 999, 5)
                .into_iter()
                .map(|r| r.replace("ÚLTIMO", "PENÚLTIMO")),
        );
        // Em unidades: o valor já está em reais.
        rows.extend(
            seller(99902, 10, 5)
                .into_iter()
                .map(|r| r.replace("REAL;MIL", "REAL;UNIDADE")),
        );
        rows.extend(
            seller(99903, 10, 5)
                .into_iter()
                .map(|r| r.replace("REAL;MIL", "DOLAR;MIL")),
        );
        assert_eq!(
            read(rows, Vec::new()),
            vec![(99901, dec!(10_000)), (99902, dec!(10))]
        );
    }

    #[test]
    fn a_file_without_the_statements_or_the_companies_is_an_error() {
        let failure = |bytes: &[u8], year: i32| {
            parse_operating_results(Cursor::new(bytes), year)
                .unwrap_err()
                .to_string()
        };
        // Só uma das duas DRE: metade das companhias.
        let half = zip(&[(
            "dfp_cia_aberta_DRE_con_2025.csv",
            statement(seller(99901, 10, 5)),
        )]);
        assert!(failure(&half, 2025).contains("falta uma DRE na DFP de 2025"));
        // As duas sem linha nenhuma, ou só com exercício incompleto.
        assert!(failure(&archive(Vec::new(), Vec::new()), 2025).contains("nenhuma companhia"));
        let short = vec![version_row(99901, 1, ("2025-04-01", "2025-12-31"), NET, 1)];
        assert!(failure(&archive(short, Vec::new()), 2025).contains("nenhuma companhia"));
        // O arquivo de outro ano, uma coluna a menos e o que nem é zip.
        let good = archive(seller(99901, 10, 5), Vec::new());
        assert!(failure(&good, 2024).contains("falta uma DRE"));
        let renamed = zip(&[(
            "dfp_cia_aberta_DRE_ind_2025.csv",
            COMPANY_HEADER.replace("VL_CONTA", "VALOR"),
        )]);
        assert!(failure(&renamed, 2025).contains("falta a coluna VL_CONTA"));
        assert!(!failure(b"<html>manutencao</html>", 2025).is_empty());
    }
}
