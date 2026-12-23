//! Os arquivos da CVM que a Agenda lê, no mesmo formato dos fundamentos
//! (`fundamentals::cvm`: CSV com `;`, ISO-8859-1, sem aspas como delimitador):
//!
//! - `CIA_ABERTA/DOC/IPE/DADOS/ipe_cia_aberta_AAAA.zip`: os documentos
//!   periódicos e eventuais entregues no ano (um CSV, ~17 MB aberto, ~2 MB
//!   compactado). A Agenda mostra os dos ativos da pessoa; a tela do movimento, os
//!   de qualquer companhia do universo, com a entrega de resultado. Colunas `CNPJ_Companhia;Nome_Companhia;Codigo_CVM;
//!   Data_Referencia;Categoria;Tipo;Especie;Assunto;Data_Entrega;
//!   Tipo_Apresentacao;Protocolo_Entrega;Versao;Link_Download` (conferido em
//!   27/11/2026).
//! - o índice de `dfp_cia_aberta_AAAA.zip` e de `itr_cia_aberta_AAAA.zip`
//!   (`dfp_cia_aberta_AAAA.csv`, a primeira entrada do zip): cada DFP ou ITR
//!   entregue, com `DT_RECEB` (a data de entrega) e `LINK_DOC`. Só a primeira
//!   entrada é lida: o leitor para nela e o resto do arquivo (30 MB do ITR) não
//!   é baixado.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{Read, Seek};

use time::Date;

use crate::domain::agenda::{Document, DocumentCategory, DocumentSource};
use crate::domain::fundamentals::{fold, FilingKind};
use crate::fundamentals::cvm::{
    csv_reader, date, entry_name, format_error, integer, text, Columns, MAX_CSV,
};
use crate::fundamentals::download::{FetchError, Limited, ZipEntries};

/// O endereço do arquivo IPE de um ano, a partir da raiz do site.
pub fn ipe_path(year: i32) -> String {
    format!("/dados/CIA_ABERTA/DOC/IPE/DADOS/ipe_cia_aberta_{year}.zip")
}

/// O único endereço aceito para o documento original: o RAD da CVM.
const RAD: &str = "https://www.rad.cvm.gov.br/";

/// Um documento de uma companhia, com o número que o identifica na CVM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyDocument {
    pub cvm_code: i32,
    /// O `numSequencia` do link (único por documento entregue).
    pub document_id: String,
    pub document: Document,
}

/// Os tipos da categoria "Dados Econômico-Financeiros" que são a entrega de um
/// resultado. Os outros (relatório do agente fiduciário, de agência de rating,
/// laudo, relatório anual...) ficam de fora.
const RESULT_KINDS: [&str; 4] = [
    "press-release",
    "demonstracoes financeiras anuais completas",
    "demonstracoes financeiras intermediarias",
    "demonstracoes financeiras em padroes internacionais",
];

/// A categoria do IPE que o Prumo guarda, pela categoria e pelo tipo. As outras
/// (ata de reunião da administração, valores mobiliários negociados, políticas,
/// estatuto...) ficam de fora. O resultado do IPE é só da tela do movimento: o da
/// Agenda vem do ITR e da DFP.
pub fn ipe_category(category: &str, kind: &str) -> Option<DocumentCategory> {
    match fold(category.trim()).as_str() {
        "fato relevante" => Some(DocumentCategory::MaterialFact),
        "comunicado ao mercado" => Some(DocumentCategory::MarketNotice),
        "aviso aos acionistas" => Some(DocumentCategory::ShareholderNotice),
        "assembleia" => Some(DocumentCategory::Meeting),
        "dados economico-financeiros" => RESULT_KINDS
            .contains(&fold(kind.trim()).as_str())
            .then_some(DocumentCategory::Results),
        _ => None,
    }
}

/// O link do documento, só no RAD da CVM e sempre em https (o índice do ITR
/// e da DFP traz `http://`).
pub fn rad_link(link: &str) -> Option<String> {
    let link = link.trim();
    let secure = match link.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => link.to_owned(),
    };
    let clean = secure.starts_with(RAD)
        && secure.len() <= 300
        && secure
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/:.?=&_-%".contains(c));
    clean.then_some(secure)
}

/// O valor de um parâmetro da consulta de um link (`numSequencia=1063774`).
fn query_param<'a>(link: &'a str, name: &str) -> Option<&'a str> {
    let query = link.split_once('?')?.1;
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name && !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()))
            .then_some(value)
    })
}

fn optional(value: String, limit: usize) -> Option<String> {
    let value: String = value.chars().take(limit).collect();
    (!value.is_empty()).then_some(value)
}

/// O que a leitura de um IPE achou, além dos documentos que já entregou.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IpeSummary {
    /// Linhas do arquivo, de todas as companhias e categorias.
    pub rows: u64,
    /// Os documentos entregues ao gravador, pelo número.
    pub documents: BTreeSet<u64>,
    /// A entrega mais nova do arquivo inteiro, de qualquer companhia e categoria:
    /// até onde a CVM publicou.
    pub last_delivery: Option<Date>,
}

/// Onde está cada coluna do IPE.
struct IpeColumns {
    cvm: usize,
    category: usize,
    kind: usize,
    species: usize,
    subject: usize,
    reference: usize,
    delivered: usize,
    version: usize,
    link: usize,
}

impl IpeColumns {
    fn read<R: Read>(csv: &mut csv::Reader<R>) -> Result<Self, FetchError> {
        let columns = Columns::read(csv)?;
        Ok(Self {
            cvm: columns.index("Codigo_CVM")?,
            category: columns.index("Categoria")?,
            kind: columns.index("Tipo")?,
            species: columns.index("Especie")?,
            subject: columns.index("Assunto")?,
            reference: columns.index("Data_Referencia")?,
            delivered: columns.index("Data_Entrega")?,
            version: columns.index("Versao")?,
            link: columns.index("Link_Download")?,
        })
    }

    /// O documento de uma linha, com o número dele, se é de uma das companhias
    /// `codes` numa categoria guardada. Sem data de entrega, sem link do RAD ou
    /// sem número não há o que mostrar nem como reconhecer o documento de novo.
    fn document(
        &self,
        record: &csv::ByteRecord,
        codes: &HashSet<i32>,
    ) -> Option<(u64, CompanyDocument)> {
        let cvm_code = integer(record, self.cvm).filter(|c| codes.contains(c))?;
        let kind = text(record, self.kind);
        let category = ipe_category(&text(record, self.category), &kind)?;
        let delivered_on = date(record, self.delivered)?;
        let url = rad_link(&text(record, self.link))?;
        let number: u64 = query_param(&url, "numSequencia")?.parse().ok()?;
        if number == 0 {
            return None;
        }
        let title = [kind, text(record, self.species)]
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let document = Document {
            source: DocumentSource::CvmIpe,
            category,
            title: optional(title, 200),
            subject: optional(text(record, self.subject), 400),
            reference_date: date(record, self.reference),
            delivered_on,
            version: integer(record, self.version).unwrap_or(1),
            url: Some(url),
            filing: None,
        };
        Some((
            number,
            CompanyDocument {
                cvm_code,
                document_id: number.to_string(),
                document,
            },
        ))
    }
}

/// Lê o IPE de `year` linha a linha e entrega a `sink`, em lotes de até `batch`,
/// os documentos das companhias `codes` nas categorias guardadas. Linha repetida
/// (o arquivo repete algumas) conta uma vez. Na memória ficam um lote e os
/// números dos documentos já entregues, nunca o arquivo.
pub fn read_ipe<R: Read + Seek>(
    reader: R,
    year: i32,
    codes: &HashSet<i32>,
    batch: usize,
    sink: &mut dyn FnMut(Vec<CompanyDocument>) -> Result<(), FetchError>,
) -> Result<IpeSummary, FetchError> {
    let wanted_name = format!("ipe_cia_aberta_{year}.csv");
    let mut entries = ZipEntries::new(reader).map_err(format_error)?;
    while let Some(entry) = entries.next_entry().map_err(format_error)? {
        if entry_name(&entry)? != wanted_name {
            continue;
        }
        return read_ipe_csv(csv_reader(Limited::new(entry, MAX_CSV)), codes, batch, sink);
    }
    Err(format_error(format!("sem {wanted_name}")))
}

fn read_ipe_csv<R: Read>(
    mut csv: csv::Reader<R>,
    codes: &HashSet<i32>,
    batch: usize,
    sink: &mut dyn FnMut(Vec<CompanyDocument>) -> Result<(), FetchError>,
) -> Result<IpeSummary, FetchError> {
    let columns = IpeColumns::read(&mut csv)?;
    let mut summary = IpeSummary::default();
    let mut pending = Vec::with_capacity(batch);
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        summary.rows += 1;
        summary.last_delivery = summary.last_delivery.max(date(&record, columns.delivered));
        let Some((number, document)) = columns.document(&record, codes) else {
            continue;
        };
        if !summary.documents.insert(number) {
            continue;
        }
        pending.push(document);
        if pending.len() >= batch {
            sink(std::mem::replace(&mut pending, Vec::with_capacity(batch)))?;
        }
    }
    if !pending.is_empty() {
        sink(pending)?;
    }
    Ok(summary)
}

/// A entrega de um ITR ou de uma DFP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingReceipt {
    pub cvm_code: i32,
    pub kind: FilingKind,
    pub reference_date: Date,
    pub version: i32,
    pub received_on: Date,
    pub url: Option<String>,
}

/// O endereço do arquivo de DFP ou ITR (o mesmo dos fundamentos).
pub fn filing_path(kind: FilingKind, year: i32) -> String {
    crate::fundamentals::cvm::path(kind, year)
}

/// Lê o índice do `.zip` de DFP ou ITR de `year` (a primeira entrada) e para:
/// a entrega de cada documento das companhias `codes`, na versão mais alta.
pub fn parse_receipts<R: Read + Seek>(
    reader: R,
    kind: FilingKind,
    year: i32,
    codes: &HashSet<i32>,
) -> Result<Vec<FilingReceipt>, FetchError> {
    let prefix = match kind {
        FilingKind::Annual => "dfp",
        FilingKind::Quarterly => "itr",
    };
    let wanted_name = format!("{prefix}_cia_aberta_{year}.csv");
    let mut entries = ZipEntries::new(reader).map_err(format_error)?;
    while let Some(entry) = entries.next_entry().map_err(format_error)? {
        if entry_name(&entry)? != wanted_name {
            continue;
        }
        let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
        let columns = Columns::read(&mut csv)?;
        let cvm = columns.index("CD_CVM")?;
        let reference = columns.index("DT_REFER")?;
        let version = columns.index("VERSAO")?;
        let received = columns.index("DT_RECEB")?;
        let link = columns.optional("LINK_DOC");
        let mut best: HashMap<(i32, Date), FilingReceipt> = HashMap::new();
        let mut record = csv::ByteRecord::new();
        while csv.read_byte_record(&mut record).map_err(format_error)? {
            let Some(cvm_code) = integer(&record, cvm).filter(|c| codes.contains(c)) else {
                continue;
            };
            let (Some(reference_date), Some(received_on), Some(row_version)) = (
                date(&record, reference),
                date(&record, received),
                integer(&record, version),
            ) else {
                continue;
            };
            if best
                .get(&(cvm_code, reference_date))
                .is_some_and(|r| r.version >= row_version)
            {
                continue;
            }
            best.insert(
                (cvm_code, reference_date),
                FilingReceipt {
                    cvm_code,
                    kind,
                    reference_date,
                    version: row_version,
                    received_on,
                    url: link.and_then(|i| rad_link(&text(&record, i))),
                },
            );
        }
        let mut list: Vec<FilingReceipt> = best.into_values().collect();
        list.sort_by_key(|r| (r.cvm_code, r.reference_date));
        // O resto do arquivo (as demonstrações) não interessa: parar aqui
        // corta o download.
        return Ok(list);
    }
    Err(format_error(format!("sem {wanted_name}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fundamentals::cvm::fixtures::zip;
    use std::io::Cursor;
    use time::macros::date;

    const IPE_HEADER: &str = "CNPJ_Companhia;Nome_Companhia;Codigo_CVM;Data_Referencia;Categoria;Tipo;Especie;Assunto;Data_Entrega;Tipo_Apresentacao;Protocolo_Entrega;Versao;Link_Download";

    fn ipe_row(
        cvm: i32,
        category: &str,
        kind: &str,
        subject: &str,
        delivered: &str,
        seq: u32,
    ) -> String {
        format!(
            "00.000.000/0001-00;CIA FICTICIA SA;{cvm};{delivered};{category};{kind};;{subject};{delivered};AP - Apresentação;0{cvm}IPE0101;1;https://www.rad.cvm.gov.br/ENET/frmDownloadDocumento.aspx?Tela=ext&descTipo=IPE&CodigoInstituicao=1&numProtocolo=9{seq}&numSequencia={seq}&numVersao=1"
        )
    }

    fn codes(list: &[i32]) -> HashSet<i32> {
        list.iter().copied().collect()
    }

    /// O IPE lido em lotes de dois: os documentos na ordem do arquivo, o tamanho
    /// de cada lote e o resumo.
    fn read(
        bytes: &[u8],
        year: i32,
        codes: &HashSet<i32>,
    ) -> Result<(Vec<CompanyDocument>, Vec<usize>, IpeSummary), FetchError> {
        let mut found = Vec::new();
        let mut batches = Vec::new();
        let summary = read_ipe(Cursor::new(bytes), year, codes, 2, &mut |batch| {
            batches.push(batch.len());
            found.extend(batch);
            Ok(())
        })?;
        Ok((found, batches, summary))
    }

    #[test]
    fn the_ipe_keeps_the_wanted_companies_and_the_relevant_categories() {
        let rows = [
            ipe_row(
                99901,
                "Fato Relevante",
                "",
                "Aquisição de controle ficticia",
                "2026-11-20",
                101,
            ),
            ipe_row(
                99901,
                "Comunicado ao Mercado",
                "Outros Comunicados Não Considerados Fatos Relevantes",
                "",
                "2026-11-21",
                102,
            ),
            // A mesma linha duas vezes (o arquivo repete).
            ipe_row(
                99901,
                "Comunicado ao Mercado",
                "Outros Comunicados Não Considerados Fatos Relevantes",
                "",
                "2026-11-21",
                102,
            ),
            ipe_row(
                99901,
                "Aviso aos Acionistas",
                "Outros avisos",
                "Pagamento de dividendos",
                "2026-11-22",
                103,
            ),
            ipe_row(
                99901,
                "Assembleia",
                "AGE",
                "Reforma do estatuto",
                "2026-11-23",
                104,
            ),
            ipe_row(
                99901,
                "Reunião da Administração",
                "",
                "Ata",
                "2026-11-23",
                105,
            ),
            ipe_row(
                99902,
                "Fato Relevante",
                "",
                "De outra companhia",
                "2026-11-20",
                106,
            ),
        ];
        let csv = std::iter::once(IPE_HEADER.to_owned())
            .chain(rows)
            .collect::<Vec<_>>()
            .join("\n");
        let bytes = zip(&[("ipe_cia_aberta_2026.csv", csv)]);
        let (found, batches, summary) = read(&bytes, 2026, &codes(&[99901])).unwrap();
        // A repetida não entra em lote nenhum; o arquivo inteiro conta nas linhas.
        assert_eq!(batches, vec![2, 2]);
        assert_eq!(summary.rows, 7);
        assert_eq!(
            summary.documents.iter().copied().collect::<Vec<_>>(),
            vec![101, 102, 103, 104]
        );
        assert_eq!(summary.last_delivery, Some(date!(2026 - 11 - 23)));
        let categories: Vec<DocumentCategory> = found.iter().map(|d| d.document.category).collect();
        assert_eq!(
            categories,
            vec![
                DocumentCategory::MaterialFact,
                DocumentCategory::MarketNotice,
                DocumentCategory::ShareholderNotice,
                DocumentCategory::Meeting,
            ]
        );
        let fact = &found[0];
        assert_eq!(fact.document_id, "101");
        assert_eq!(fact.document.delivered_on, date!(2026 - 11 - 20));
        assert_eq!(
            fact.document.subject.as_deref(),
            Some("Aquisição de controle ficticia")
        );
        assert_eq!(fact.document.title, None);
        assert!(fact
            .document
            .url
            .as_deref()
            .is_some_and(|u| u.starts_with(RAD)));
        assert_eq!(
            found[1].document.title.as_deref(),
            Some("Outros Comunicados Não Considerados Fatos Relevantes")
        );
        // Sem nenhuma companhia: nada a gravar, e ainda se sabe até onde o arquivo
        // vai.
        let (none, _, summary) = read(&bytes, 2026, &HashSet::new()).unwrap();
        assert!(none.is_empty() && summary.documents.is_empty());
        assert_eq!(summary.last_delivery, Some(date!(2026 - 11 - 23)));
        // O gravador que falha para a leitura.
        let refused = read_ipe(Cursor::new(&bytes), 2026, &codes(&[99901]), 2, &mut |_| {
            Err(format_error("gravacao interrompida"))
        });
        assert!(refused.is_err());
        // Sem o CSV do ano, ou com coluna faltando: erro, não "nada".
        assert!(read(&bytes, 2025, &codes(&[99901])).is_err());
        let broken = zip(&[(
            "ipe_cia_aberta_2026.csv",
            "Codigo_CVM;Categoria\n1;x".to_owned(),
        )]);
        assert!(read(&broken, 2026, &codes(&[1])).is_err());
    }

    #[test]
    fn the_result_is_told_by_the_kind_of_the_economic_data() {
        let data = "Dados Econômico-Financeiros";
        for kind in [
            "Press-release",
            "Demonstrações Financeiras Anuais Completas",
            "Demonstrações Financeiras Intermediárias",
            "Demonstrações Financeiras em Padrões Internacionais",
        ] {
            assert_eq!(
                ipe_category(data, kind),
                Some(DocumentCategory::Results),
                "{kind}"
            );
        }
        for kind in [
            "Relatório de Agente Fiduciário",
            "Relatório de Agência de Rating",
            "Demonstrações Financeiras Adicionais",
            "",
        ] {
            assert_eq!(ipe_category(data, kind), None, "{kind}");
        }
        // Nas outras categorias o tipo não decide nada.
        assert_eq!(
            ipe_category("Fato Relevante", "Press-release"),
            Some(DocumentCategory::MaterialFact)
        );
        assert_eq!(ipe_category("Estatuto Social", ""), None);
    }

    #[test]
    fn a_document_without_a_number_a_date_or_a_link_is_left_out() {
        let row = |delivered: &str, link: &str| {
            format!("x;CIA FICTICIA SA;99901;;Fato Relevante;;;Fato;{delivered};AP;X;1;{link}")
        };
        let good = "https://www.rad.cvm.gov.br/ENET/frmDownloadDocumento.aspx?numSequencia=7";
        let zero = "https://www.rad.cvm.gov.br/ENET/frmDownloadDocumento.aspx?numSequencia=0";
        let csv = [
            IPE_HEADER.to_owned(),
            row("2026-11-20", good),
            row("", good),
            // O arquivo de antes de 2016 traz o número zerado.
            row("2026-11-20", zero),
            row("2026-11-20", "https://exemplo.com/x?numSequencia=8"),
            row("2026-11-20", ""),
        ]
        .join("\n");
        let bytes = zip(&[("ipe_cia_aberta_2026.csv", csv)]);
        let (found, _, summary) = read(&bytes, 2026, &codes(&[99901])).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].document_id, "7");
        assert_eq!(found[0].document.reference_date, None);
        assert_eq!(summary.rows, 5);
    }

    #[test]
    fn only_rad_links_are_kept() {
        assert_eq!(
            rad_link("http://www.rad.cvm.gov.br/ENETCONSULTA/frmDownloadDocumento.aspx?CodigoInstituicao=1&NumeroSequencialDocumento=1"),
            Some("https://www.rad.cvm.gov.br/ENETCONSULTA/frmDownloadDocumento.aspx?CodigoInstituicao=1&NumeroSequencialDocumento=1".to_owned())
        );
        assert_eq!(rad_link("javascript:alert(1)"), None);
        assert_eq!(rad_link("https://exemplo.com/x"), None);
        assert_eq!(rad_link("https://www.rad.cvm.gov.br/x\"onclick=1"), None);
        assert_eq!(
            query_param("https://x/y?a=1&numSequencia=77", "numSequencia"),
            Some("77")
        );
        assert_eq!(
            query_param("https://x/y?numSequencia=7a", "numSequencia"),
            None
        );
    }

    #[test]
    fn the_receipts_come_from_the_first_entry_in_the_highest_version() {
        let index = [
            "CNPJ_CIA;DT_REFER;VERSAO;DENOM_CIA;CD_CVM;CATEG_DOC;ID_DOC;DT_RECEB;LINK_DOC",
            "00.000.000/0001-00;2026-09-30;1;CIA FICTICIA SA;099901;ITR;1;2026-11-10;http://www.rad.cvm.gov.br/ENETCONSULTA/frmDownloadDocumento.aspx?CodigoInstituicao=1&NumeroSequencialDocumento=1",
            "00.000.000/0001-00;2026-09-30;2;CIA FICTICIA SA;099901;ITR;2;2026-11-14;http://www.rad.cvm.gov.br/ENETCONSULTA/frmDownloadDocumento.aspx?CodigoInstituicao=1&NumeroSequencialDocumento=2",
            "00.000.000/0001-00;2026-06-30;1;CIA FICTICIA SA;099901;ITR;3;2026-08-12;",
            "00.000.000/0001-00;2026-06-30;1;OUTRA FICTICIA SA;099902;ITR;4;2026-08-12;",
        ]
        .join("\n");
        let bytes = zip(&[
            ("itr_cia_aberta_2026.csv", index),
            ("itr_cia_aberta_DRE_con_2026.csv", "nao lido".to_owned()),
        ]);
        let found = parse_receipts(
            Cursor::new(&bytes),
            FilingKind::Quarterly,
            2026,
            &codes(&[99901]),
        )
        .unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].reference_date, date!(2026 - 06 - 30));
        assert_eq!(found[0].url, None);
        assert_eq!(found[1].version, 2);
        assert_eq!(found[1].received_on, date!(2026 - 11 - 14));
        assert!(found[1].url.as_deref().is_some_and(|u| u.starts_with(RAD)));
        assert!(
            parse_receipts(Cursor::new(&bytes), FilingKind::Annual, 2026, &codes(&[1])).is_err()
        );
        assert_eq!(
            filing_path(FilingKind::Annual, 2025),
            "/dados/CIA_ABERTA/DOC/DFP/DADOS/dfp_cia_aberta_2025.zip"
        );
        assert_eq!(
            ipe_path(2026),
            "/dados/CIA_ABERTA/DOC/IPE/DADOS/ipe_cia_aberta_2026.zip"
        );
    }
}
