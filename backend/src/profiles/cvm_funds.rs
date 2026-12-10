//! A parte cadastral do informe mensal de FII da CVM
//! (`inf_mensal_fii_geral_AAAA.csv`, o mesmo arquivo que `sectors::cvm` lê
//! para o tipo do fundo): administrador, público-alvo, gestão, prazo, data de
//! funcionamento, segmento declarado, cotas emitidas e site. Uma linha por
//! fundo, a do informe mais novo.

use async_trait::async_trait;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::str::FromStr;
use time::Date;

use crate::domain::profile;
use crate::sectors::cvm::{field, latest_by_fund, read_csv, CvmFunds};
use crate::sectors::SectorError;

/// O cadastro de um FII no informe, como a CVM escreve (o resumo em código é
/// da rota). Guardado como JSON em `profile_fetches` (fonte `cvm_fund`, chave
/// o CNPJ do fundo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FundRegistry {
    pub name: Option<String>,
    pub reference_date: Option<Date>,
    pub operating_since: Option<Date>,
    pub audience: Option<String>,
    pub shares: Option<Decimal>,
    pub mandate: Option<String>,
    pub declared_segment: Option<String>,
    pub management: Option<String>,
    /// `Prazo_Duracao`: "Indeterminado" ou "Determinado".
    pub duration: Option<String>,
    pub duration_until: Option<Date>,
    pub administrator_name: Option<String>,
    pub administrator_cnpj: Option<String>,
    pub website: Option<String>,
}

fn value(row: &std::collections::HashMap<String, String>, name: &str) -> Option<String> {
    let text = field(row, name)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty()).then_some(text)
}

/// Lê o cadastro de cada FII com cota listada (com ISIN) do `.zip` do informe
/// de `year`: (CNPJ como o informe escreve, cadastro).
pub fn parse_registry(bytes: &[u8], year: i32) -> Result<Vec<(String, FundRegistry)>, SectorError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| SectorError::Format(format!("informe da CVM: {e}")))?;
    let rows = read_csv(&mut archive, &format!("inf_mensal_fii_geral_{year}.csv"))?;
    let mut out: Vec<(String, FundRegistry)> = latest_by_fund(rows)
        .into_iter()
        .filter(|(_, row)| !field(row, "Codigo_ISIN").is_empty())
        .map(|(cnpj, row)| {
            let registry = FundRegistry {
                name: value(&row, "Nome_Fundo_Classe").or_else(|| value(&row, "Nome_Fundo")),
                reference_date: profile::date(field(&row, "Data_Referencia")),
                operating_since: profile::date(field(&row, "Data_Funcionamento")),
                audience: value(&row, "Publico_Alvo"),
                shares: Decimal::from_str(field(&row, "Quantidade_Cotas_Emitidas"))
                    .ok()
                    .filter(|s| *s > Decimal::ZERO),
                mandate: value(&row, "Mandato"),
                declared_segment: value(&row, "Segmento_Atuacao"),
                management: value(&row, "Tipo_Gestao"),
                duration: value(&row, "Prazo_Duracao"),
                duration_until: profile::date(field(&row, "Data_Prazo_Duracao")),
                administrator_name: value(&row, "Nome_Administrador"),
                administrator_cnpj: profile::cnpj(field(&row, "CNPJ_Administrador")),
                website: profile::website(field(&row, "Site")),
            };
            (cnpj.chars().take(20).collect::<String>(), registry)
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// De onde vem o informe (o falso dos testes implementa).
#[async_trait]
pub trait FundRegistrySource: Send + Sync {
    async fn registry(&self) -> Result<Vec<(String, FundRegistry)>, String>;
}

#[async_trait]
impl FundRegistrySource for CvmFunds {
    async fn registry(&self) -> Result<Vec<(String, FundRegistry)>, String> {
        let (bytes, year) = self.archive().await.map_err(|e| e.to_string())?;
        let found = parse_registry(&bytes, year).map_err(|e| e.to_string())?;
        if found.is_empty() {
            return Err(format!("informe de {year} sem fundos"));
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use std::io::Write;
    use time::macros::date;

    const HEADER: &str = "Tipo_Fundo_Classe;CNPJ_Fundo_Classe;Data_Referencia;Versao;Data_Entrega;Nome_Fundo_Classe;Data_Funcionamento;Publico_Alvo;Codigo_ISIN;Quantidade_Cotas_Emitidas;Fundo_Exclusivo;Cotistas_Vinculo_Familiar;Mandato;Segmento_Atuacao;Tipo_Gestao;Prazo_Duracao;Data_Prazo_Duracao;Encerramento_Exercicio_Social;Mercado_Negociacao_Bolsa;Mercado_Negociacao_MBO;Mercado_Negociacao_MB;Entidade_Administradora_BVMF;Entidade_Administradora_CETIP;Nome_Administrador;CNPJ_Administrador;Logradouro;Numero;Complemento;Bairro;Cidade;Estado;CEP;Telefone1;Telefone2;Telefone3;Site;Email";

    /// Um informe fictício, em ISO-8859-1 como o da CVM: dois meses do mesmo
    /// fundo (fica o mais novo) e um fundo sem cota listada (fica de fora).
    fn archive() -> Vec<u8> {
        let rows = [
            "Classe;12.345.678/0001-90;2026-09-01;1;2026-10-07;FII TIJOLO FICTÍCIO;2012-03-15;INVESTIDORES EM GERAL;BRFICTCTF000;1000;N;N;;Lajes Corporativas;Ativa;Indeterminado;;31/12;S;N;N;S;N;FICTÍCIA DTVM S.A.;00000000000191;;;;;;;;;;;www.fiifict.test;",
            "Classe;12.345.678/0001-90;2026-10-01;1;2026-11-07;FII TIJOLO FICTÍCIO;2012-03-15;INVESTIDORES EM GERAL;BRFICTCTF000;1100;N;N;;Lajes Corporativas;Ativa;Indeterminado;;31/12;S;N;N;S;N;FICTÍCIA DTVM S.A.;00000000000191;;;;;;;;;;;www.fiifict.test;",
            "Classe;98.765.432/0001-10;2026-10-01;1;2026-11-07;FII FECHADO FICTÍCIO;2020-01-01;INVESTIDOR QUALIFICADO;;500;S;N;;Outros;Passiva;Determinado;31/12/2030;31/12;N;N;N;N;N;OUTRA DTVM;00000000000272;;;;;;;;;;;;",
        ];
        let mut text = String::from(HEADER);
        for row in rows {
            text.push('\n');
            text.push_str(row);
        }
        let latin1: Vec<u8> = text
            .chars()
            .map(|c| u8::try_from(u32::from(c)).unwrap())
            .collect();
        let mut out = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut out);
            writer
                .start_file(
                    "inf_mensal_fii_geral_2026.csv",
                    zip::write::SimpleFileOptions::default(),
                )
                .unwrap();
            writer.write_all(&latin1).unwrap();
            writer.finish().unwrap();
        }
        out.into_inner()
    }

    #[test]
    fn the_registry_keeps_the_newest_month_of_each_listed_fund() {
        let found = parse_registry(&archive(), 2026).unwrap();
        assert_eq!(found.len(), 1);
        let (cnpj, fund) = &found[0];
        assert_eq!(cnpj, "12.345.678/0001-90");
        assert_eq!(fund.name.as_deref(), Some("FII TIJOLO FICTÍCIO"));
        assert_eq!(fund.reference_date, Some(date!(2026 - 10 - 01)));
        assert_eq!(fund.shares, Some(dec!(1100)));
        assert_eq!(fund.operating_since, Some(date!(2012 - 03 - 15)));
        assert_eq!(fund.audience.as_deref(), Some("INVESTIDORES EM GERAL"));
        assert_eq!(fund.mandate, None);
        assert_eq!(fund.management.as_deref(), Some("Ativa"));
        assert_eq!(fund.duration.as_deref(), Some("Indeterminado"));
        assert_eq!(
            fund.administrator_name.as_deref(),
            Some("FICTÍCIA DTVM S.A.")
        );
        assert_eq!(
            fund.administrator_cnpj.as_deref(),
            Some("00.000.000/0001-91")
        );
        assert_eq!(fund.website.as_deref(), Some("https://www.fiifict.test"));
    }

    #[test]
    fn a_broken_archive_is_a_format_error() {
        assert!(parse_registry(b"nao e zip", 2026).is_err());
    }
}
