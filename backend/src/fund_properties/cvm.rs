//! Leitura dos imóveis do informe trimestral de FII da CVM
//! (`FII/DOC/INF_TRIMESTRAL/DADOS/inf_trimestral_fii_AAAA.zip`), linha a linha,
//! como os outros arquivos da CVM (ver `crate::fundamentals::cvm`): CSV com `;` em
//! ISO-8859-1, sem aspas como delimitador.
//!
//! Do `.zip` entram três tabelas:
//!
//! - `inf_trimestral_fii_geral_AAAA.csv`: um informe por fundo e trimestre
//!   (`CNPJ_Fundo_Classe`, `Data_Referencia`, `Versao`); a versão mais alta de
//!   cada trimestre é a que vale;
//! - `inf_trimestral_fii_imovel_AAAA.csv`: os imóveis (`Classe`, `Nome_Imovel`,
//!   `Endereco`, `Area`, `Percentual_Vacancia`, `Percentual_Inadimplencia`,
//!   `Percentual_Receitas_FII`), um por linha, de todas as classes;
//! - `inf_trimestral_fii_terreno_AAAA.csv`: os terrenos (`Endereco`,
//!   `Outras_Caracteristicas_Relevantes`, `Area`).
//!
//! Das outras 13 tabelas do arquivo (aquisição, alienação, inquilinos,
//! contratos...) o Prumo não lê nada: elas passam pelo fluxo sem ser
//! guardadas.

use std::collections::HashMap;
use std::io::{Read, Seek};

use time::Date;

use crate::domain::fund_properties::{FundProperty, PropertyKind};
use crate::fundamentals::cvm::{
    csv_reader, date, entry_name, format_error, integer, number, text, Columns, MAX_CSV,
};
use crate::fundamentals::download::{FetchError, Limited, ZipEntries};

/// O tamanho do que cabe nas colunas do banco (o arquivo diz `varchar(255)`).
const MAX_TEXT: usize = 255;

/// O informe de um fundo num trimestre e os imóveis dele, na ordem do arquivo
/// (primeiro os da tabela `imovel`, depois os terrenos).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarterFile {
    pub cnpj: String,
    pub reference_date: Date,
    pub version: i32,
    pub properties: Vec<FundProperty>,
}

/// O que um arquivo anual dá.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Parsed {
    /// Um por fundo e trimestre, do CNPJ e da data mais velhos aos mais novos.
    pub quarters: Vec<QuarterFile>,
    /// Imóveis de uma classe que o Prumo não conhece: ficam de fora, e a
    /// rodada os conta no log em vez de perder o arquivo inteiro.
    pub unknown_class: usize,
}

type Key = (String, Date, i32);

/// Onde estão o CNPJ, a data e a versão do informe.
struct Keys {
    cnpj: usize,
    reference: usize,
    version: usize,
}

impl Keys {
    fn read(columns: &Columns) -> Result<Self, FetchError> {
        Ok(Self {
            cnpj: columns.index("CNPJ_Fundo_Classe")?,
            reference: columns.index("Data_Referencia")?,
            version: columns.index("Versao")?,
        })
    }

    fn of(&self, record: &csv::ByteRecord) -> Option<Key> {
        let cnpj = text(record, self.cnpj);
        if cnpj.is_empty() {
            return None;
        }
        Some((
            cnpj.chars().take(20).collect(),
            date(record, self.reference)?,
            integer(record, self.version)?,
        ))
    }
}

fn clipped(value: String) -> String {
    if value.chars().count() <= MAX_TEXT {
        value
    } else {
        value.chars().take(MAX_TEXT).collect()
    }
}

/// Lê os imóveis do informe trimestral de `year`.
pub fn parse_fund_properties<R: Read + Seek>(reader: R, year: i32) -> Result<Parsed, FetchError> {
    let general_name = format!("inf_trimestral_fii_geral_{year}.csv");
    let property_name = format!("inf_trimestral_fii_imovel_{year}.csv");
    let land_name = format!("inf_trimestral_fii_terreno_{year}.csv");
    let mut newest: HashMap<(String, Date), i32> = HashMap::new();
    let mut rented: HashMap<Key, Vec<FundProperty>> = HashMap::new();
    let mut lands: HashMap<Key, Vec<FundProperty>> = HashMap::new();
    let mut unknown_class = 0usize;
    let (mut saw_general, mut saw_property, mut saw_land) = (false, false, false);
    let mut entries = ZipEntries::new(reader).map_err(format_error)?;
    while let Some(entry) = entries.next_entry().map_err(format_error)? {
        let name = entry_name(&entry)?;
        if name == general_name {
            saw_general = true;
            let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
            let columns = Columns::read(&mut csv)?;
            let keys = Keys::read(&columns)?;
            let mut record = csv::ByteRecord::new();
            while csv.read_byte_record(&mut record).map_err(format_error)? {
                if let Some((cnpj, reference, version)) = keys.of(&record) {
                    let known = newest.entry((cnpj, reference)).or_insert(version);
                    *known = (*known).max(version);
                }
            }
        } else if name == property_name {
            saw_property = true;
            let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
            let columns = Columns::read(&mut csv)?;
            let keys = Keys::read(&columns)?;
            let class = columns.index("Classe")?;
            let property = columns.index("Nome_Imovel")?;
            let address = columns.index("Endereco")?;
            let area = columns.index("Area")?;
            let vacancy = columns.index("Percentual_Vacancia")?;
            let delinquency = columns.optional("Percentual_Inadimplencia");
            let revenue = columns.optional("Percentual_Receitas_FII");
            let mut record = csv::ByteRecord::new();
            while csv.read_byte_record(&mut record).map_err(format_error)? {
                let Some(key) = keys.of(&record) else {
                    continue;
                };
                let Some(kind) = PropertyKind::from_class(&text(&record, class)) else {
                    unknown_class += 1;
                    continue;
                };
                rented.entry(key).or_default().push(FundProperty {
                    kind,
                    name: clipped(text(&record, property)),
                    address: clipped(text(&record, address)),
                    area: number(&text(&record, area)),
                    vacancy: number(&text(&record, vacancy)),
                    delinquency: delinquency.and_then(|i| number(&text(&record, i))),
                    revenue_share: revenue.and_then(|i| number(&text(&record, i))),
                });
            }
        } else if name == land_name {
            saw_land = true;
            let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
            let columns = Columns::read(&mut csv)?;
            let keys = Keys::read(&columns)?;
            let address = columns.index("Endereco")?;
            let area = columns.index("Area")?;
            let features = columns.optional("Outras_Caracteristicas_Relevantes");
            let mut record = csv::ByteRecord::new();
            while csv.read_byte_record(&mut record).map_err(format_error)? {
                let Some(key) = keys.of(&record) else {
                    continue;
                };
                lands.entry(key).or_default().push(FundProperty {
                    kind: PropertyKind::Land,
                    // O terreno não tem nome: "Terreno" é o que o fundo
                    // escreve como característica, quando escreve.
                    name: clipped(
                        features
                            .map(|i| text(&record, i))
                            .filter(|f| f != "-")
                            .unwrap_or_default(),
                    ),
                    address: clipped(text(&record, address)),
                    area: number(&text(&record, area)),
                    vacancy: None,
                    delinquency: None,
                    revenue_share: None,
                });
            }
        }
    }
    if !saw_general || !saw_property || !saw_land {
        return Err(format_error(format!(
            "informe trimestral de {year} incompleto"
        )));
    }
    let mut quarters: Vec<QuarterFile> = newest
        .into_iter()
        .map(|((cnpj, reference_date), version)| {
            let key = (cnpj, reference_date, version);
            let mut properties = rented.remove(&key).unwrap_or_default();
            properties.extend(lands.remove(&key).unwrap_or_default());
            QuarterFile {
                cnpj: key.0,
                reference_date,
                version,
                properties,
            }
        })
        .collect();
    quarters.sort_by(|a, b| (&a.cnpj, a.reference_date).cmp(&(&b.cnpj, b.reference_date)));
    Ok(Parsed {
        quarters,
        unknown_class,
    })
}

#[cfg(test)]
mod tests {
    use rust_decimal_macros::dec;
    use time::macros::date;

    use super::*;
    use crate::fundamentals::cvm::fixtures::zip;
    use std::io::Cursor;

    const GENERAL_HEADER: &str = "Tipo_Fundo_Classe;CNPJ_Fundo_Classe;Data_Referencia;Versao;Data_Entrega;Nome_Fundo_Classe;Codigo_ISIN";
    const PROPERTY_HEADER: &str = "CNPJ_Fundo_Classe;Data_Referencia;Versao;Classe;Nome_Imovel;Endereco;Area;Numero_Unidades;Outras_Caracteristicas_Relevantes;Percentual_Vacancia;Percentual_Inadimplencia;Percentual_Receitas_FII;Percentual_Locado;Percentual_Vendido";
    const LAND_HEADER: &str = "CNPJ_Fundo_Classe;Data_Referencia;Versao;Endereco;Outras_Caracteristicas_Relevantes;Area;Percentual_Terreno_Total_Investido;Percentual_Terreno_PL";

    const A: &str = "11.111.111/0001-11";
    const B: &str = "22.222.222/0001-22";

    fn general(rows: &[(&str, &str, u32)]) -> String {
        let mut lines = vec![GENERAL_HEADER.to_owned()];
        for (cnpj, reference, version) in rows {
            lines.push(format!(
                "Classe;{cnpj};{reference};{version};2026-05-14;FUNDO FICTICIO;BRFICTCTF001"
            ));
        }
        lines.join("\n")
    }

    fn property(cnpj: &str, reference: &str, version: u32, class: &str, rest: &str) -> String {
        format!("{cnpj};{reference};{version};{class};{rest}")
    }

    fn archive(general: String, properties: Vec<String>, lands: Vec<String>) -> Vec<u8> {
        let mut property_lines = vec![PROPERTY_HEADER.to_owned()];
        property_lines.extend(properties);
        let mut land_lines = vec![LAND_HEADER.to_owned()];
        land_lines.extend(lands);
        zip(&[
            (
                "inf_trimestral_fii_aquisicao_imovel_2026.csv",
                "X;Y".to_owned(),
            ),
            ("inf_trimestral_fii_geral_2026.csv", general),
            (
                "inf_trimestral_fii_imovel_2026.csv",
                property_lines.join("\n"),
            ),
            ("inf_trimestral_fii_terreno_2026.csv", land_lines.join("\n")),
        ])
    }

    #[test]
    fn every_quarter_keeps_its_newest_version_and_all_the_property_kinds() {
        let bytes = archive(
            general(&[
                (A, "2026-03-31", 1),
                (A, "2026-06-30", 1),
                (A, "2026-06-30", 2),
                (B, "2026-06-30", 1),
            ]),
            vec![
                property(
                    A,
                    "2026-03-31",
                    1,
                    "Imóveis para renda acabados",
                    "Torre Sul;Av. Paulista, 1000 - São Paulo - SP;1200.5;10;-;0.1;0.02;0.6;;",
                ),
                // A versão 1 do segundo trimestre foi substituída pela 2.
                property(
                    A,
                    "2026-06-30",
                    1,
                    "Imóveis para renda acabados",
                    "Torre Velha;Rua Antiga, 1;900;5;-;0.9;0;0.5;;",
                ),
                property(
                    A,
                    "2026-06-30",
                    2,
                    "Imóveis para renda acabados",
                    "TORRE SUL;Av. Paulista, 1000 - São Paulo - SP;1200.5;10;-;0.05;0;0.7;;",
                ),
                property(
                    A,
                    "2026-06-30",
                    2,
                    "Imóveis para renda em construção",
                    "Torre Nova;Rua Obra, 5 - Curitiba/PR;300;;-;;;;;",
                ),
                property(
                    A,
                    "2026-06-30",
                    2,
                    "Imóveis para venda acabados",
                    "Sala 12;Rua Venda, 9;42;1;-;1;;;;",
                ),
                property(
                    A,
                    "2026-06-30",
                    2,
                    "Imóveis para renda acabados",
                    "Galpão;Rodovia X, km 3, Jundiaí - SP;5000;1;-;;;;;",
                ),
                // Classe que o Prumo não conhece: fica de fora e é contada.
                property(
                    A,
                    "2026-06-30",
                    2,
                    "Imóveis de outra coisa",
                    "Y;Z;1;1;-;0;0;0;;",
                ),
            ],
            vec![format!(
                "{A};2026-06-30;2;Rua do Terreno, 7 - Campinas - SP;Terreno;8000;0.1;0.02"
            )],
        );
        let parsed = parse_fund_properties(Cursor::new(&bytes), 2026).unwrap();
        assert_eq!(parsed.unknown_class, 1);
        let keys: Vec<(&str, Date, i32, usize)> = parsed
            .quarters
            .iter()
            .map(|q| {
                (
                    q.cnpj.as_str(),
                    q.reference_date,
                    q.version,
                    q.properties.len(),
                )
            })
            .collect();
        assert_eq!(
            keys,
            [
                (A, date!(2026 - 03 - 31), 1, 1),
                (A, date!(2026 - 06 - 30), 2, 5),
                // O fundo sem imóvel declarado continua com o informe dele.
                (B, date!(2026 - 06 - 30), 1, 0),
            ]
        );
        let second = &parsed.quarters[1].properties;
        let kinds: Vec<PropertyKind> = second.iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds,
            [
                PropertyKind::Rental,
                PropertyKind::RentalConstruction,
                PropertyKind::Sale,
                PropertyKind::Rental,
                PropertyKind::Land,
            ]
        );
        // O dado fica como o fundo escreveu: caixa alta, acento, tudo.
        assert_eq!(second[0].name, "TORRE SUL");
        assert_eq!(second[0].address, "Av. Paulista, 1000 - São Paulo - SP");
        assert_eq!(second[0].area, Some(dec!(1200.5)));
        assert_eq!(second[0].vacancy, Some(dec!(0.05)));
        assert_eq!(second[0].delinquency, Some(dec!(0)));
        assert_eq!(second[0].revenue_share, Some(dec!(0.7)));
        // Coluna vazia é "não informou", nunca zero.
        assert_eq!(second[1].vacancy, None);
        assert_eq!(second[3].vacancy, None);
        assert_eq!(second[3].revenue_share, None);
        // O terreno: sem vacância nem receita, e o nome é a característica.
        assert_eq!(second[4].name, "Terreno");
        assert_eq!(second[4].address, "Rua do Terreno, 7 - Campinas - SP");
        assert_eq!(second[4].area, Some(dec!(8000)));
        assert_eq!(second[4].vacancy, None);
    }

    #[test]
    fn a_land_without_features_has_no_name() {
        let bytes = archive(
            general(&[(A, "2026-03-31", 1)]),
            vec![],
            vec![format!("{A};2026-03-31;1;Rua T, 1;-;10;0;0")],
        );
        let parsed = parse_fund_properties(Cursor::new(&bytes), 2026).unwrap();
        assert_eq!(parsed.quarters[0].properties[0].name, "");
    }

    #[test]
    fn a_missing_table_is_a_failure_not_an_empty_file() {
        // Sem a tabela `terreno`: o arquivo não é o esperado.
        let bytes = zip(&[
            (
                "inf_trimestral_fii_geral_2026.csv",
                general(&[(A, "2026-03-31", 1)]),
            ),
            (
                "inf_trimestral_fii_imovel_2026.csv",
                PROPERTY_HEADER.to_owned(),
            ),
        ]);
        let error = parse_fund_properties(Cursor::new(&bytes), 2026).unwrap_err();
        assert!(error.to_string().contains("incompleto"), "{error}");
        // Coluna renomeada.
        let renamed = zip(&[
            ("inf_trimestral_fii_geral_2026.csv", "A;B\n1;2".to_owned()),
            (
                "inf_trimestral_fii_imovel_2026.csv",
                PROPERTY_HEADER.to_owned(),
            ),
            (
                "inf_trimestral_fii_terreno_2026.csv",
                LAND_HEADER.to_owned(),
            ),
        ]);
        let error = parse_fund_properties(Cursor::new(&renamed), 2026).unwrap_err();
        assert!(error.to_string().contains("falta a coluna"), "{error}");
    }
}
