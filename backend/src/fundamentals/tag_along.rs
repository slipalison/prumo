//! O tag along de PN e unit nos dados abertos da CVM, para o Selo Prumo
//! (`domain::seal::tag_along`, docs/selo.md):
//!
//! - `CIA_ABERTA/DOC/FRE/DADOS/fre_cia_aberta_2022.zip`, tabela
//!   `direito_acao`: o percentual por espécie e classe. É o último ano: a CVM
//!   tirou o campo do formulário depois, e o arquivo do ano não tem a tabela;
//! - `CIA_ABERTA/DOC/CGVN/DADOS/cgvn_cia_aberta_AAAA.zip`, tabela `praticas`: a
//!   resposta de cada companhia à prática 1.5.1 do Código Brasileiro de
//!   Governança Corporativa.
//!
//! Os dois são CSV com `;`, em ISO-8859-1, e trazem ao lado a tabela dos
//! documentos entregues, de onde sai a data da entrega (a `Data_Referencia` é o
//! começo ou o fim do ano, não o dia em que a companhia disse). De cada
//! companhia vale a versão mais nova. Medido em 22/12/2026: o FRE de 2022 tem 10
//! MB compactado e 839 linhas de direitos (615 companhias); o informe de 2026, 4
//! MB, com 360 companhias.

use std::collections::HashMap;
use std::io::{Read, Seek};

use rust_decimal::Decimal;
use time::Date;

use super::cvm::{csv_reader, date, entry_name, format_error, number, text, Columns, MAX_CSV};
use super::download::{FetchError, Limited, ZipEntries};
use super::reference::{FormColumns, FormKey, Newest};
use crate::domain::fundamentals::fold;
use crate::domain::seal::facts::ShareType;
use crate::domain::seal::tag_along::{DeclaredLine, GovernanceReport, PracticeAnswer};

/// O último ano em que a CVM publicou o percentual.
pub const DECLARED_YEAR: i32 = 2022;
/// A prática do informe: oferta a todos os acionistas na venda do controle.
const PRACTICE: &str = "1.5.1";

pub fn governance_path(year: i32) -> String {
    format!("/dados/CIA_ABERTA/DOC/CGVN/DADOS/cgvn_cia_aberta_{year}.zip")
}

/// Uma linha do tag along declarado, com a companhia e a versão do formulário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredRow {
    pub cnpj: String,
    pub line: DeclaredLine,
    pub form: FormKey,
}

/// O informe de governança de uma companhia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportRow {
    pub cnpj: String,
    pub report: GovernanceReport,
    pub form: FormKey,
}

/// O dia da entrega de cada documento do arquivo, pelo número dele.
type Deliveries = HashMap<String, Date>;

/// Lê do `.zip` as duas tabelas pelo nome, na ordem em que vierem. Arquivo sem
/// uma delas é erro, não "ninguém declarou".
fn read_tables<R: Read + Seek>(
    reader: R,
    (documents, lines): (&str, &str),
    mut on_documents: impl FnMut(&mut dyn Read) -> Result<(), FetchError>,
    mut on_lines: impl FnMut(&mut dyn Read) -> Result<(), FetchError>,
) -> Result<(), FetchError> {
    let mut seen = (false, false);
    let mut entries = ZipEntries::new(reader).map_err(format_error)?;
    while let Some(mut entry) = entries.next_entry().map_err(format_error)? {
        let name = entry_name(&entry)?;
        if name == documents {
            seen.0 = true;
            on_documents(&mut entry)?;
        } else if name == lines {
            seen.1 = true;
            on_lines(&mut entry)?;
        }
    }
    if seen == (true, true) {
        Ok(())
    } else {
        Err(format_error(format!("falta {documents} ou {lines}")))
    }
}

/// A tabela dos documentos: o número e o dia da entrega de cada um.
fn read_deliveries(
    entry: &mut dyn Read,
    (id, delivered): (&str, &str),
) -> Result<Deliveries, FetchError> {
    let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
    let columns = Columns::read(&mut csv)?;
    let (id, delivered) = (columns.index(id)?, columns.index(delivered)?);
    let mut out = Deliveries::new();
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        if let Some(on) = date(&record, delivered) {
            out.insert(text(&record, id), on);
        }
    }
    Ok(out)
}

/// A espécie de uma linha dos direitos. `None`: o formulário não diz (a
/// companhia sem ação em bolsa deixa vazio).
fn share_type(text: &str) -> Option<ShareType> {
    let text = fold(text);
    match text.as_str() {
        "ordinaria" => Some(ShareType::Common),
        "preferencial" => Some(ShareType::Preferred),
        _ => text
            .starts_with("certificados de deposito")
            .then_some(ShareType::Unit),
    }
}

/// A classe da preferencial: a última palavra de `Preferencial Classe A`.
fn share_class(text: &str) -> Option<String> {
    text.split_whitespace()
        .last()
        .map(|class| class.chars().take(10).collect::<String>().to_uppercase())
}

/// O percentual e o documento de uma linha dos direitos.
struct Right {
    share: ShareType,
    class: Option<String>,
    percent: Option<Decimal>,
    document: String,
}

fn read_rights(entry: &mut dyn Read, rights: &mut Newest<Right>) -> Result<(), FetchError> {
    let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
    let columns = Columns::read(&mut csv)?;
    let form = FormColumns::read(&columns)?;
    let document = columns.index("ID_Documento")?;
    let share = columns.index("Especie_Acao")?;
    let class = columns.index("Classe_Acao_Preferencial")?;
    let percent = columns.index("Percentual_Tag_Along")?;
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        let found = form.of(&record).zip(share_type(&text(&record, share)));
        let Some(((company, key), share)) = found else {
            continue;
        };
        rights.offer(
            company,
            key,
            Right {
                share,
                class: share_class(&text(&record, class)),
                percent: number(&text(&record, percent)).filter(|p| *p >= Decimal::ZERO),
                document: text(&record, document),
            },
        );
    }
    Ok(())
}

/// A mesma espécie e classe em mais de uma linha do formulário (duas emissões):
/// fica uma, com o menor percentual; sem número numa delas, sem número.
fn merge_lines(rights: Vec<Right>, deliveries: &Deliveries) -> Vec<DeclaredLine> {
    let mut out: Vec<DeclaredLine> = Vec::with_capacity(rights.len());
    for right in rights {
        let same = out
            .iter_mut()
            .find(|l| l.share == right.share && l.class == right.class);
        match same {
            Some(line) => line.percent = line.percent.zip(right.percent).map(|(a, b)| a.min(b)),
            None => out.push(DeclaredLine {
                share: right.share,
                class: right.class,
                percent: right.percent,
                delivered_on: deliveries.get(&right.document).copied(),
            }),
        }
    }
    out
}

/// Lê o Formulário de Referência de `year`: o tag along declarado por espécie e
/// classe, na versão mais nova de cada companhia. Tabela sem linha nenhuma é
/// erro.
pub fn parse_declared<R: Read + Seek>(
    reader: R,
    year: i32,
) -> Result<Vec<DeclaredRow>, FetchError> {
    let mut rights: Newest<Right> = Newest::new();
    let mut deliveries = Deliveries::new();
    read_tables(
        reader,
        (
            &format!("fre_cia_aberta_{year}.csv"),
            &format!("fre_cia_aberta_direito_acao_{year}.csv"),
        ),
        |entry| {
            deliveries = read_deliveries(entry, ("ID_DOC", "DT_RECEB"))?;
            Ok(())
        },
        |entry| read_rights(entry, &mut rights),
    )?;
    let mut out: Vec<DeclaredRow> = rights
        .into_companies()
        .flat_map(|(cnpj, form, rows)| {
            merge_lines(rows, &deliveries)
                .into_iter()
                .map(move |line| DeclaredRow {
                    cnpj: cnpj.clone(),
                    line,
                    form,
                })
        })
        .collect();
    if out.is_empty() {
        return Err(format_error(format!(
            "formulario de referencia de {year} sem direitos das acoes"
        )));
    }
    out.sort_by(|a, b| a.cnpj.cmp(&b.cnpj));
    Ok(out)
}

/// A resposta do informe. `None`: em branco, ou um texto que não é resposta.
fn practice_answer(text: &str) -> Option<PracticeAnswer> {
    match fold(text).as_str() {
        "sim" => Some(PracticeAnswer::Yes),
        "parcialmente" => Some(PracticeAnswer::Partially),
        "nao" => Some(PracticeAnswer::No),
        _ => None,
    }
}

/// A resposta e o documento de uma linha das práticas.
type Answer = (Option<PracticeAnswer>, String);

fn read_answers(entry: &mut dyn Read, answers: &mut Newest<Answer>) -> Result<(), FetchError> {
    let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
    let columns = Columns::read(&mut csv)?;
    let form = FormColumns::read(&columns)?;
    let document = columns.index("ID_Documento")?;
    let item = columns.index("ID_Item")?;
    let answer = columns.index("Pratica_Adotada")?;
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        if text(&record, item) != PRACTICE {
            continue;
        }
        if let Some((company, key)) = form.of(&record) {
            let given = practice_answer(&text(&record, answer));
            answers.offer(company, key, (given, text(&record, document)));
        }
    }
    Ok(())
}

/// Lê o informe de governança de `year`: a resposta de cada companhia à prática
/// [`PRACTICE`], na versão mais nova. Vazio vale: em janeiro quase ninguém
/// entregou.
pub fn parse_reports<R: Read + Seek>(reader: R, year: i32) -> Result<Vec<ReportRow>, FetchError> {
    let mut answers: Newest<Answer> = Newest::new();
    let mut deliveries = Deliveries::new();
    read_tables(
        reader,
        (
            &format!("cgvn_cia_aberta_{year}.csv"),
            &format!("cgvn_cia_aberta_praticas_{year}.csv"),
        ),
        |entry| {
            deliveries = read_deliveries(entry, ("ID_Documento", "Data_Entrega"))?;
            Ok(())
        },
        |entry| read_answers(entry, &mut answers),
    )?;
    let mut out: Vec<ReportRow> = answers
        .into_companies()
        .filter_map(|(cnpj, form, rows)| {
            let (answer, document) = rows.into_iter().next()?;
            Some(ReportRow {
                cnpj,
                report: GovernanceReport {
                    answer,
                    delivered_on: deliveries.get(&document).copied(),
                },
                form,
            })
        })
        .collect();
    out.sort_by(|a, b| a.cnpj.cmp(&b.cnpj));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::cvm::fixtures::zip;
    use super::*;
    use rust_decimal_macros::dec;
    use std::io::Cursor;
    use time::macros::date;

    const FORMS: &str =
        "CNPJ_CIA;DT_REFER;VERSAO;DENOM_CIA;CD_CVM;CATEG_DOC;ID_DOC;DT_RECEB;LINK_DOC";
    const RIGHTS: &str = "CNPJ_Companhia;Data_Referencia;Versao;ID_Documento;Nome_Companhia;Especie_Acao;Classe_Acao_Preferencial;Percentual_Tag_Along;Direito_Dividendo";
    const REPORTS: &str = "CNPJ_Companhia;Data_Referencia;Versao;Nome_Empresarial;ID_Documento;Codigo_CVM;Categoria;Data_Entrega";
    const PRACTICES: &str = "CNPJ_Companhia;Data_Referencia;Versao;Nome_Empresarial;ID_Documento;ID_Item;Capitulo;Principio;Pratica_Recomendada;Pratica_Adotada;Explicacao";

    const FORTE: &str = "11.111.111/0001-11";
    const BETA: &str = "22.222.222/0001-22";
    const NOVA: &str = "33.333.333/0001-33";

    /// Uma linha dos direitos: a versão e o documento em `(version, document)`.
    fn right(
        cnpj: &str,
        (version, document): (u32, u32),
        (share, class, percent): (&str, &str, &str),
    ) -> String {
        format!("{cnpj};2022-01-01;{version};{document};CIA;{share};{class};{percent};Texto \"livre\", com aspas")
    }

    fn form(document: u32, on: &str) -> String {
        format!("{FORTE};2022-01-01;1;CIA;099901;FRE NOVO;{document};{on};http://exemplo.test")
    }

    fn rights_zip(rows: Vec<String>) -> Vec<u8> {
        let forms = [
            FORMS.to_owned(),
            form(101, "2022-05-31"),
            form(102, "2022-11-10"),
            form(201, "2022-06-01"),
        ];
        let rows: Vec<String> = [RIGHTS.to_owned()].into_iter().chain(rows).collect();
        zip(&[
            ("fre_cia_aberta_direito_acao_2022.csv", rows.join("\r\n")),
            (
                "fre_cia_aberta_capital_social_2022.csv",
                "x;y\r\n".to_owned(),
            ),
            ("fre_cia_aberta_2022.csv", forms.join("\r\n")),
        ])
    }

    fn line(share: ShareType, class: Option<&str>, percent: Option<Decimal>) -> DeclaredLine {
        DeclaredLine {
            share,
            class: class.map(str::to_owned),
            percent,
            delivered_on: None,
        }
    }

    #[test]
    fn the_newest_form_gives_the_percent_of_each_class() {
        let bytes = rights_zip(vec![
            right(FORTE, (1, 101), ("Preferencial", "", "100.000000")),
            right(FORTE, (2, 102), ("Ordinária", "", "80.000000")),
            right(
                FORTE,
                (2, 102),
                ("Preferencial", "Preferencial Classe A", "300.000000"),
            ),
            right(
                FORTE,
                (2, 102),
                ("Preferencial", "Preferencial Classe B", "0.000000"),
            ),
            // A mesma classe em duas linhas: a menor.
            right(
                FORTE,
                (2, 102),
                ("Preferencial", "Preferencial Classe A", "250.000000"),
            ),
            right(
                BETA,
                (1, 201),
                (
                    "Certificados de Depósito de Valores Mobiliários",
                    "",
                    "100.000000",
                ),
            ),
            right(BETA, (1, 201), ("Preferencial", "", "")),
            right(BETA, (1, 201), ("Ordinária", "", "-1.000000")),
            // Sem espécie não há papel; sem CNPJ não há companhia.
            right(NOVA, (1, 301), ("", "", "0.000000")),
            right("", (1, 302), ("Ordinária", "", "100.000000")),
        ]);
        let rows = parse_declared(Cursor::new(&bytes), 2022).unwrap();
        let of = |cnpj: &str| -> Vec<DeclaredLine> {
            rows.iter()
                .filter(|r| r.cnpj == cnpj)
                .map(|r| r.line.clone())
                .collect()
        };
        let on = |line: DeclaredLine, day: Date| DeclaredLine {
            delivered_on: Some(day),
            ..line
        };
        use ShareType::{Common, Preferred, Unit};
        let second = date!(2022 - 11 - 10);
        assert_eq!(
            of("11111111000111"),
            vec![
                on(line(Common, None, Some(dec!(80))), second),
                on(line(Preferred, Some("A"), Some(dec!(250))), second),
                on(line(Preferred, Some("B"), Some(dec!(0))), second),
            ]
        );
        assert_eq!(rows[0].form, (date!(2022 - 01 - 01), 2));
        let first = date!(2022 - 06 - 01);
        assert_eq!(
            of("22222222000122"),
            vec![
                on(line(Unit, None, Some(dec!(100))), first),
                on(line(Preferred, None, None), first),
                on(line(Common, None, None), first),
            ]
        );
        assert_eq!(rows.len(), 6);
    }

    #[test]
    fn a_reference_form_without_the_rights_is_an_error() {
        // O arquivo dos anos seguintes: sem a tabela.
        let bytes = zip(&[("fre_cia_aberta_2022.csv", FORMS.to_owned())]);
        assert!(parse_declared(Cursor::new(&bytes), 2022).is_err());
        // Com a tabela vazia.
        assert!(parse_declared(Cursor::new(&rights_zip(Vec::new())), 2022).is_err());
        assert!(parse_declared(Cursor::new(&b"nao e zip"[..]), 2022).is_err());
    }

    fn practice(cnpj: &str, (version, document): (u32, u32), item: &str, answer: &str) -> String {
        format!("{cnpj};2026-12-31;{version};CIA;{document};{item};Acionistas;Mudança de Controle;O estatuto;{answer};")
    }

    fn reports_zip(rows: Vec<String>) -> Vec<u8> {
        let documents = [
            REPORTS.to_owned(),
            format!("{FORTE};2026-12-31;1;CIA;501;099901;Código de Governança;2026-07-29"),
            format!("{FORTE};2026-12-31;2;CIA;502;099901;Código de Governança;2026-09-02"),
            format!("{BETA};2026-12-31;1;CIA;503;099902;Código de Governança;2026-07-30"),
        ];
        let rows: Vec<String> = [PRACTICES.to_owned()].into_iter().chain(rows).collect();
        zip(&[
            ("cgvn_cia_aberta_2026.csv", documents.join("\r\n")),
            ("cgvn_cia_aberta_praticas_2026.csv", rows.join("\r\n")),
        ])
    }

    #[test]
    fn the_newest_report_answers_the_practice() {
        let bytes = reports_zip(vec![
            practice(FORTE, (1, 501), "1.5.1", "Sim"),
            practice(FORTE, (2, 502), "1.1.1", "Sim"),
            practice(FORTE, (2, 502), "1.5.1", "Não"),
            practice(BETA, (1, 503), "1.5.1", ""),
            practice(NOVA, (1, 504), "1.5.1", "Parcialmente"),
        ]);
        let rows = parse_reports(Cursor::new(&bytes), 2026).unwrap();
        let read: Vec<_> = rows
            .iter()
            .map(|r| (r.cnpj.as_str(), r.report.answer, r.report.delivered_on))
            .collect();
        assert_eq!(
            read,
            vec![
                (
                    "11111111000111",
                    Some(PracticeAnswer::No),
                    Some(date!(2026 - 09 - 02))
                ),
                // Entregue sem a resposta.
                ("22222222000122", None, Some(date!(2026 - 07 - 30))),
                // O documento não está na lista: sem a data.
                ("33333333000133", Some(PracticeAnswer::Partially), None),
            ]
        );
        assert_eq!(rows[0].form, (date!(2026 - 12 - 31), 2));
    }

    #[test]
    fn a_report_file_of_january_may_be_empty_but_not_broken() {
        assert_eq!(
            parse_reports(Cursor::new(&reports_zip(Vec::new())), 2026).unwrap(),
            vec![]
        );
        let bytes = zip(&[("cgvn_cia_aberta_2026.csv", REPORTS.to_owned())]);
        assert!(parse_reports(Cursor::new(&bytes), 2026).is_err());
        assert_eq!(
            governance_path(2026),
            "/dados/CIA_ABERTA/DOC/CGVN/DADOS/cgvn_cia_aberta_2026.zip"
        );
    }
}
