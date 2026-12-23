//! Os documentos das companhias que a tela do movimento guarda (o IPE de toda a
//! bolsa), para provar que as outras telas não os mostram. Companhias, códigos e
//! textos inventados.

use prumo::agenda::cvm::CompanyDocument;
use prumo::domain::agenda::{Document, DocumentCategory, DocumentSource};
use prumo::store::Store;
use time::{Date, OffsetDateTime};

/// O assunto de todo documento de [`save_disclosures`].
pub const SUBJECT: &str = "Assunto de fato ficticio";

/// Um documento entregue pela companhia `cvm_code` em `delivered_on`.
pub fn disclosure(
    number: u64,
    cvm_code: i32,
    category: DocumentCategory,
    delivered_on: Date,
) -> CompanyDocument {
    CompanyDocument {
        cvm_code,
        document_id: number.to_string(),
        document: Document {
            source: DocumentSource::CvmIpe,
            category,
            title: (category == DocumentCategory::Results).then(|| "Press-release".to_owned()),
            subject: Some(SUBJECT.to_owned()),
            reference_date: Some(delivered_on),
            delivered_on,
            version: 1,
            url: Some(format!(
                "https://www.rad.cvm.gov.br/ENET/frmDownloadDocumento.aspx?numSequencia={number}"
            )),
            filing: None,
        },
    }
}

/// Um fato relevante e um resultado de cada companhia de `codes`, em
/// `delivered_on`.
pub async fn save_disclosures(store: &Store, codes: &[i32], delivered_on: Date) {
    let mut number = 0;
    let mut documents = Vec::new();
    for code in codes {
        for category in [DocumentCategory::MaterialFact, DocumentCategory::Results] {
            number += 1;
            documents.push(disclosure(number, *code, category, delivered_on));
        }
    }
    let written = store
        .save_company_documents(&documents, OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert_eq!(written, number);
}
