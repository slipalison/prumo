//! Os arquivos da CVM dos ETFs da B3 (`dados.cvm.gov.br`, CSV em `;` e
//! latin1 dentro de `.zip`), lidos pelo diretório central do `.zip` e linha a
//! linha (ver `crate::fundamentals::download`):
//!
//! - **registro de fundos e classes** (`FI/CAD/DADOS/registro_fundo_classe.zip`,
//!   todo dia): só `Tipo_Fundo = FIIM` (fundo de índice). A idade é a
//!   `Data_Constituicao` do **fundo** — a da classe é a da adaptação à Res. 175
//!   (2025) e faria todo ETF parecer novo; o patrimônio é o da classe
//!   (`Patrimonio_Liquido` e a data dele; o do fundo está parado em 2025);
//! - **carteira mensal** (`FI/DOC/CDA/DADOS/cda_fi_AAAAMM.zip`, ~2 meses de
//!   atraso): só `cda_fie_AAAAMM.csv` (as linhas `CLASSES FIIM`) e o
//!   `cda_fie_CONFID_AAAAMM.csv` (quem tem posição confidencial no mês). Os
//!   blocos dos fundos abertos (`cda_fi_BLC_*`) vêm depois e não são baixados;
//! - **balancete** (`FIE/DOC/BALANCETE/DADOS/balancete_fie_AAAAMM.zip`): do
//!   plano COFI, o ativo (1), o passivo (4) e a despesa de taxa de
//!   administração acumulada no exercício (8.1.7.81.00-1).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Seek};

use rust_decimal::Decimal;
use time::Date;

use crate::domain::etf_metrics::{aggregate_portfolio, position_kind, CdaRow, PortfolioStats};
use crate::domain::fundamentals::fold;
use crate::fundamentals::cvm::{csv_reader, date, entry_name, format_error, number, text, Columns};
use crate::fundamentals::download::{FetchError, Limited, ZipEntries};

/// O maior CSV aberto aceito (o `registro_fundo.csv` tem ~27 MB; a CDA dos
/// fundos estruturados, ~6 MB).
const MAX_CSV: u64 = 256 * 1024 * 1024;

pub const REGISTRY_PATH: &str = "/dados/FI/CAD/DADOS/registro_fundo_classe.zip";

pub fn portfolio_path(year: i32, month: u8) -> String {
    format!("/dados/FI/DOC/CDA/DADOS/cda_fi_{year:04}{month:02}.zip")
}

pub fn ledger_path(year: i32, month: u8) -> String {
    format!("/dados/FIE/DOC/BALANCETE/DADOS/balancete_fie_{year:04}{month:02}.zip")
}

/// Um fundo de índice do registro da CVM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CvmFund {
    pub cnpj: String,
    pub name: String,
    pub status: String,
    pub constituted_on: Option<Date>,
    pub fiscal_year_end_month: Option<u8>,
    pub net_assets: Option<Decimal>,
    pub net_assets_on: Option<Date>,
    pub manager: Option<String>,
}

/// Só os dígitos do CNPJ (a CDA e o balancete escrevem com pontuação).
pub fn digits(cnpj: &str) -> String {
    cnpj.chars().filter(char::is_ascii_digit).collect()
}

fn valid_cnpj(cnpj: &str) -> bool {
    cnpj.len() == 14
}

struct ClassRow {
    net_assets: Option<Decimal>,
    on: Option<Date>,
}

/// O registro: os fundos `FIIM` que não foram cancelados, com o patrimônio
/// da classe. Arquivo sem as colunas é erro de formato, nunca lista vazia.
pub fn parse_registry<R: Read + Seek>(reader: R) -> Result<Vec<CvmFund>, FetchError> {
    let mut classes: HashMap<String, ClassRow> = HashMap::new();
    let mut funds: Vec<(String, CvmFund)> = Vec::new();
    let (mut saw_funds, mut saw_classes) = (false, false);
    let mut entries = ZipEntries::new(reader).map_err(format_error)?;
    while let Some(entry) = entries.next_entry().map_err(format_error)? {
        let name = entry_name(&entry)?;
        if name.starts_with("registro_classe") {
            saw_classes = true;
            read_classes(entry, &mut classes)?;
        } else if name.starts_with("registro_fundo") {
            saw_funds = true;
            read_funds(entry, &mut funds)?;
        }
        if saw_funds && saw_classes {
            break;
        }
    }
    if !(saw_funds && saw_classes) {
        return Err(format_error(
            "faltam registro_fundo ou registro_classe no zip",
        ));
    }
    Ok(funds
        .into_iter()
        .map(|(id, mut fund)| {
            if let Some(class) = classes.get(&id) {
                fund.net_assets = class.net_assets;
                fund.net_assets_on = class.on;
            }
            fund
        })
        .collect())
}

fn read_classes<R: Read>(entry: R, out: &mut HashMap<String, ClassRow>) -> Result<(), FetchError> {
    let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
    let columns = Columns::read(&mut csv)?;
    let id = columns.index("ID_Registro_Fundo")?;
    let kind = columns.index("Tipo_Classe")?;
    let net_assets = columns.index("Patrimonio_Liquido")?;
    let on = columns.index("Data_Patrimonio_Liquido")?;
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        if !text(&record, kind).ends_with("FIIM") {
            continue;
        }
        out.insert(
            text(&record, id),
            ClassRow {
                net_assets: number(&text(&record, net_assets)),
                on: date(&record, on),
            },
        );
    }
    Ok(())
}

fn read_funds<R: Read>(entry: R, out: &mut Vec<(String, CvmFund)>) -> Result<(), FetchError> {
    let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
    let columns = Columns::read(&mut csv)?;
    let id = columns.index("ID_Registro_Fundo")?;
    let cnpj = columns.index("CNPJ_Fundo")?;
    let kind = columns.index("Tipo_Fundo")?;
    let name = columns.index("Denominacao_Social")?;
    let status = columns.index("Situacao")?;
    let constituted = columns.index("Data_Constituicao")?;
    let fiscal_end = columns.optional("Data_Fim_Exercicio_Social");
    let manager = columns.optional("Gestor");
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        if text(&record, kind) != "FIIM" {
            continue;
        }
        let situation = text(&record, status);
        let number = digits(&text(&record, cnpj));
        if fold(&situation).starts_with("cancelad") || !valid_cnpj(&number) {
            continue;
        }
        let fund = CvmFund {
            cnpj: number,
            name: text(&record, name).chars().take(300).collect(),
            status: situation.chars().take(60).collect(),
            constituted_on: date(&record, constituted),
            fiscal_year_end_month: fiscal_end
                .and_then(|i| date(&record, i))
                .map(|d| u8::from(d.month())),
            net_assets: None,
            net_assets_on: None,
            manager: manager
                .map(|i| text(&record, i).chars().take(300).collect::<String>())
                .filter(|m| !m.is_empty()),
        };
        out.push((text(&record, id), fund));
    }
    Ok(())
}

/// Em funcionamento (o universo da mediana): nem pré-operacional nem em
/// liquidação.
pub fn operating(status: &str) -> bool {
    fold(status).contains("funcionamento normal")
}

/// A carteira de um ETF no mês.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdaFund {
    pub cnpj: String,
    pub stats: PortfolioStats,
}

#[derive(Default)]
struct Draft {
    reference: Option<Date>,
    net_assets: Option<Decimal>,
    rows: Vec<CdaRow>,
}

/// O ativo de uma linha: o código de negociação quando ele tem letra (o
/// mesmo da ação emprestada); senão o código SELIC com o vencimento (título
/// público), senão o emissor com a descrição.
fn asset_key(code: &str, selic: &str, maturity: &str, issuer: &str, description: &str) -> String {
    if code.chars().any(|c| c.is_ascii_alphabetic()) {
        return code.to_owned();
    }
    if !selic.is_empty() {
        return format!("selic:{selic}:{maturity}");
    }
    format!("{issuer}|{description}|{code}")
}

/// A CDA dos ETFs: cada fundo `CLASSES FIIM` com a carteira somada por ativo.
pub fn parse_portfolios<R: Read + Seek>(reader: R) -> Result<Vec<CdaFund>, FetchError> {
    let mut drafts: BTreeMap<String, Draft> = BTreeMap::new();
    let mut confidential: HashSet<String> = HashSet::new();
    let (mut saw_open, mut saw_confidential) = (false, false);
    let mut entries = ZipEntries::new(reader).map_err(format_error)?;
    while let Some(entry) = entries.next_entry().map_err(format_error)? {
        let name = entry_name(&entry)?;
        if name.starts_with("cda_fie_CONFID") {
            saw_confidential = true;
            read_confidential(entry, &mut confidential)?;
        } else if name.starts_with("cda_fie_") {
            saw_open = true;
            read_open(entry, &mut drafts)?;
        }
        if saw_open && saw_confidential {
            break;
        }
    }
    if !saw_open {
        return Err(format_error("falta cda_fie no zip"));
    }
    Ok(drafts
        .into_iter()
        .filter_map(|(cnpj, d)| {
            let stats = aggregate_portfolio(
                d.reference?,
                d.net_assets?,
                &d.rows,
                confidential.contains(&cnpj),
            )?;
            Some(CdaFund { cnpj, stats })
        })
        .collect())
}

fn is_index_fund(kind: &str) -> bool {
    kind.trim().ends_with("FIIM")
}

fn read_open<R: Read>(entry: R, drafts: &mut BTreeMap<String, Draft>) -> Result<(), FetchError> {
    let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
    let columns = Columns::read(&mut csv)?;
    let kind = columns.index("TP_FUNDO_CLASSE")?;
    let cnpj = columns.index("CNPJ_FUNDO_CLASSE")?;
    let reference = columns.index("DT_COMPTC")?;
    let net_assets = columns.index("VL_PATRIM_LIQ")?;
    let application = columns.index("TP_APLIC")?;
    let asset_type = columns.optional("TP_ATIVO");
    let value = columns.index("VL_MERC_POS_FINAL")?;
    let code = columns.index("CD_ATIVO")?;
    let description = columns.optional("DS_ATIVO");
    let issuer = columns.optional("EMISSOR");
    let selic = columns.optional("CD_SELIC");
    let maturity = columns.optional("DT_VENC");
    let field =
        |record: &csv::ByteRecord, i: Option<usize>| i.map(|i| text(record, i)).unwrap_or_default();
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        if !is_index_fund(&text(&record, kind)) {
            continue;
        }
        let number_of = digits(&text(&record, cnpj));
        if !valid_cnpj(&number_of) {
            continue;
        }
        let draft = drafts.entry(number_of).or_default();
        if let Some(day) = date(&record, reference) {
            draft.reference = Some(draft.reference.map_or(day, |d| d.max(day)));
        }
        if let Some(pl) = number(&text(&record, net_assets)) {
            draft.net_assets = Some(pl);
        }
        let Some(amount) = number(&text(&record, value)) else {
            continue;
        };
        let aplic = text(&record, application);
        let kind_of = position_kind(&aplic);
        let tp_ativo = fold(&field(&record, asset_type));
        let folded = fold(&aplic);
        let fund_quota = folded.starts_with("cotas de fundos")
            || (folded.starts_with("investimento no exterior")
                && (tp_ativo.contains("fund") || tp_ativo == "outros"));
        draft.rows.push(CdaRow {
            kind: kind_of,
            fund_quota,
            asset: asset_key(
                &text(&record, code),
                &field(&record, selic),
                &field(&record, maturity),
                &field(&record, issuer),
                &field(&record, description),
            ),
            value: amount,
        });
    }
    Ok(())
}

fn read_confidential<R: Read>(entry: R, out: &mut HashSet<String>) -> Result<(), FetchError> {
    let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
    let columns = Columns::read(&mut csv)?;
    let kind = columns.index("TP_FUNDO_CLASSE")?;
    let cnpj = columns.index("CNPJ_FUNDO_CLASSE")?;
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        if is_index_fund(&text(&record, kind)) {
            out.insert(digits(&text(&record, cnpj)));
        }
    }
    Ok(())
}

/// Um mês do balancete de um ETF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRow {
    pub cnpj: String,
    pub month: Date,
    pub fee_accumulated: Decimal,
    pub net_assets: Decimal,
}

/// Ativo total (1.0.0.00.00-7), passivo (4.0.0.00.00-8) e despesa de taxa de
/// administração do fundo (8.1.7.81.00-1), como o arquivo escreve (o dígito
/// verificador no fim).
pub const ACCOUNT_ASSETS: &str = "10000007";
pub const ACCOUNT_LIABILITIES: &str = "40000008";
pub const ACCOUNT_FEE: &str = "81781001";

#[derive(Default)]
struct LedgerDraft {
    month: Option<Date>,
    assets: Option<Decimal>,
    liabilities: Decimal,
    fee: Decimal,
}

/// O balancete do mês dos ETFs: patrimônio (ativo menos passivo) e a despesa
/// de taxa de administração acumulada no exercício, em valor positivo.
pub fn parse_ledger<R: Read + Seek>(reader: R) -> Result<Vec<LedgerRow>, FetchError> {
    let mut drafts: BTreeMap<String, LedgerDraft> = BTreeMap::new();
    let mut saw = false;
    let mut entries = ZipEntries::new(reader).map_err(format_error)?;
    while let Some(entry) = entries.next_entry().map_err(format_error)? {
        if !entry_name(&entry)?.starts_with("balancete_fie") {
            continue;
        }
        saw = true;
        let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
        let columns = Columns::read(&mut csv)?;
        let kind = columns.index("TP_FUNDO_CLASSE")?;
        let cnpj = columns.index("CNPJ_FUNDO_CLASSE")?;
        let reference = columns.index("DT_COMPTC")?;
        let account = columns.index("CD_CONTA_BALCTE")?;
        let balance = columns.index("VL_SALDO_BALCTE")?;
        let plan = columns.optional("PLANO_CONTA_BALCTE");
        let mut record = csv::ByteRecord::new();
        while csv.read_byte_record(&mut record).map_err(format_error)? {
            if !is_index_fund(&text(&record, kind))
                || plan.is_some_and(|p| text(&record, p) != "COFI")
            {
                continue;
            }
            let code = text(&record, account);
            if ![ACCOUNT_ASSETS, ACCOUNT_LIABILITIES, ACCOUNT_FEE].contains(&code.as_str()) {
                continue;
            }
            let Some(value) = number(&text(&record, balance)) else {
                continue;
            };
            let draft = drafts.entry(digits(&text(&record, cnpj))).or_default();
            if let Some(day) = date(&record, reference) {
                draft.month = day.replace_day(1).ok();
            }
            match code.as_str() {
                ACCOUNT_ASSETS => draft.assets = Some(value),
                ACCOUNT_LIABILITIES => draft.liabilities = value,
                _ => draft.fee = value.abs(),
            }
        }
    }
    if !saw {
        return Err(format_error("falta balancete_fie no zip"));
    }
    Ok(drafts
        .into_iter()
        .filter(|(cnpj, _)| valid_cnpj(cnpj))
        .filter_map(|(cnpj, d)| {
            Some(LedgerRow {
                cnpj,
                month: d.month?,
                fee_accumulated: d.fee,
                net_assets: d.assets? - d.liabilities,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use rust_decimal_macros::dec;
    use time::macros::date;

    use super::*;
    use crate::fundamentals::cvm::fixtures::zip;
    use std::io::Cursor;

    const FUND_HEADER: &str = "ID_Registro_Fundo;CNPJ_Fundo;Codigo_CVM;Data_Registro;Data_Constituicao;Tipo_Fundo;Denominacao_Social;Data_Cancelamento;Situacao;Data_Inicio_Situacao;Data_Adaptacao_RCVM175;Data_Inicio_Exercicio_Social;Data_Fim_Exercicio_Social;Patrimonio_Liquido;Data_Patrimonio_Liquido;Diretor;CNPJ_Administrador;Administrador;Tipo_Pessoa_Gestor;CPF_CNPJ_Gestor;Gestor";
    const CLASS_HEADER: &str = "ID_Registro_Fundo;ID_Registro_Classe;CNPJ_Classe;Codigo_CVM;Data_Registro;Data_Constituicao;Data_Inicio;Tipo_Classe;Denominacao_Social;Situacao;Data_Inicio_Situacao;Classificacao;Indicador_Desempenho;Classe_Cotas;Classificacao_Anbima;Tributacao_Longo_Prazo;Entidade_Investimento;Permitido_Aplicacao_CemPorCento_Exterior;Classe_ESG;Forma_Condominio;Exclusivo;Publico_Alvo;Patrimonio_Liquido;Data_Patrimonio_Liquido;CNPJ_Auditor;Auditor;CNPJ_Custodiante;Custodiante;CNPJ_Controlador;Controlador";

    fn registry() -> Vec<u8> {
        let classes = format!(
            "{CLASS_HEADER}\n\
             10;20;11111111000191;27;2025-04-23;2025-04-23;2025-04-23;Classes de Cotas de Fundos FIIM;FUNDO TESTE IBOVESPA CLASSE DE ÍNDICE;Em Funcionamento Normal;2025-04-23;;;;;;;;N;Aberto;;;16980000000.50;2026-11-30;;;;;;\n\
             11;21;22222222000191;28;2025-05-01;2025-05-01;2025-05-01;Classes de Cotas de Fundos FIIM;FUNDO NOVO;Fase Pré-Operacional;2025-05-01;;;;;;;;N;Aberto;;;0.00;2026-11-30;;;;;;\n\
             12;22;33333333000191;29;2025-05-01;2025-05-01;2025-05-01;Classes de Cotas de Fundos FII;FII QUALQUER;Em Funcionamento Normal;2025-05-01;;;;;;;;N;Fechado;;;5.00;2026-11-30;;;;;;\n"
        );
        let funds = format!(
            "{FUND_HEADER}\n\
             10;11111111000191;27;2008-11-19;2008-11-19;FIIM;FUNDO TESTE IBOVESPA CLASSE DE ÍNDICE;;Em Funcionamento Normal;2008-11-19;2025-04-23;2026-04-01;2027-03-31;9498172265.94;2025-04-30;;;;PJ;99999999000191;GESTORA FICTÍCIA LTDA\n\
             11;22.222.222/0001-91;28;2025-05-01;2025-05-01;FIIM;FUNDO NOVO;;Fase Pré-Operacional;2025-05-01;;;;0;2025-05-01;;;;;;\n\
             12;33333333000191;29;2025-05-01;2025-05-01;FII;FII QUALQUER;;Em Funcionamento Normal;2025-05-01;;;;0;2025-05-01;;;;;;\n\
             13;44444444000191;30;2010-01-01;2010-01-01;FIIM;ETF ENCERRADO;2020-01-01;Cancelado;2020-01-01;;;;0;2019-12-31;;;;;;\n"
        );
        zip(&[
            ("registro_classe.csv", classes),
            ("registro_fundo.csv", funds),
        ])
    }

    #[test]
    fn the_registry_keeps_the_index_funds_with_the_fund_date_and_the_class_equity() {
        let funds = parse_registry(Cursor::new(registry())).unwrap();
        assert_eq!(funds.len(), 2);
        let etf = &funds[0];
        assert_eq!(etf.cnpj, "11111111000191");
        assert_eq!(etf.constituted_on, Some(date!(2008 - 11 - 19)));
        assert_eq!(etf.fiscal_year_end_month, Some(3));
        assert_eq!(etf.net_assets, Some(dec!(16980000000.50)));
        assert_eq!(etf.net_assets_on, Some(date!(2026 - 11 - 30)));
        assert_eq!(etf.manager.as_deref(), Some("GESTORA FICTÍCIA LTDA"));
        assert_eq!(etf.name, "FUNDO TESTE IBOVESPA CLASSE DE ÍNDICE");
        assert!(operating(&etf.status));
        let new = &funds[1];
        assert_eq!(new.cnpj, "22222222000191");
        assert_eq!(new.fiscal_year_end_month, None);
        assert!(!operating(&new.status));
    }

    #[test]
    fn a_registry_without_its_files_or_columns_is_an_error() {
        let only_funds = zip(&[("registro_fundo.csv", format!("{FUND_HEADER}\n"))]);
        assert!(matches!(
            parse_registry(Cursor::new(&only_funds)),
            Err(FetchError::Format(_))
        ));
        let broken = zip(&[
            (
                "registro_classe.csv",
                "ID_Registro_Fundo;Outra\n1;2\n".to_owned(),
            ),
            ("registro_fundo.csv", format!("{FUND_HEADER}\n")),
        ]);
        assert!(matches!(
            parse_registry(Cursor::new(&broken)),
            Err(FetchError::Format(_))
        ));
        assert!(parse_registry(Cursor::new(&b"isto nao e zip"[..])).is_err());
    }

    const CDA_HEADER: &str = "TP_FUNDO_CLASSE;CNPJ_FUNDO_CLASSE;DENOM_SOCIAL;DT_COMPTC;ID_DOC;VL_PATRIM_LIQ;TP_APLIC;TP_ATIVO;EMISSOR_LIGADO;TP_NEGOC;QT_VENDA_NEGOC;VL_VENDA_NEGOC;QT_AQUIS_NEGOC;VL_AQUIS_NEGOC;QT_POS_FINAL;VL_MERC_POS_FINAL;VL_CUSTO_POS_FINAL;DT_CONFID_APLIC;CD_ATIVO;DS_ATIVO;DT_VENC;PF_PJ_EMISSOR;CPF_CNPJ_EMISSOR;EMISSOR;RISCO_EMISSOR;CD_SELIC;DT_INI_VIGENCIA;CD_PAIS;PAIS;CD_BV_MERC;BV_MERC";

    fn cda_line([kind, cnpj, aplic, ativo, value, code, selic, venc, issuer]: [&str; 9]) -> String {
        format!("{kind};{cnpj};FUNDO;2026-09-30;1;1000.00;{aplic};{ativo};N;;;;;;;{value};;;{code};;{venc};;;{issuer};;{selic};;;;;")
    }

    fn cda() -> Vec<u8> {
        let a = "11.111.111/0001-91";
        let b = "22.222.222/0001-91";
        let open = [
            CDA_HEADER.to_owned(),
            cda_line([
                "CLASSES FIIM",
                a,
                "Ações",
                "Ação ordinária",
                "300.00",
                "AAAA3",
                "",
                "",
                "",
            ]),
            cda_line([
                "CLASSES FIIM",
                a,
                "Ações e outros TVM cedidos em empréstimo",
                "Ação ordinária",
                "100.00",
                "AAAA3",
                "",
                "",
                "",
            ]),
            cda_line([
                "CLASSES FIIM",
                a,
                "Ações",
                "Ação preferencial",
                "250.00",
                "BBBB4",
                "",
                "",
                "",
            ]),
            cda_line([
                "CLASSES FIIM",
                a,
                "Disponibilidades",
                "Outros",
                "20.00",
                "",
                "",
                "",
                "",
            ]),
            cda_line([
                "CLASSES FIIM",
                a,
                "Mercado Futuro - Posições compradas",
                "Contrato Futuro",
                "5.00",
                "",
                "",
                "",
                "",
            ]),
            cda_line([
                "CLASSES FIIM",
                a,
                "Investimento no Exterior",
                "Outros",
                "330.00",
                "9000032",
                "",
                "",
                "ISHARES FICTICIO",
            ]),
            cda_line([
                "CLASSES FIIM",
                b,
                "Títulos Públicos",
                "",
                "600.00",
                "",
                "210100",
                "2028-03-01",
                "",
            ]),
            cda_line([
                "CLASSES FIIM",
                b,
                "Títulos Públicos",
                "",
                "300.00",
                "",
                "210100",
                "2030-03-01",
                "",
            ]),
            cda_line([
                "CLASSES FIIM",
                b,
                "Operações Compromissadas",
                "",
                "100.00",
                "",
                "100000",
                "2026-10-01",
                "",
            ]),
            cda_line([
                "CLASSES - FIAGRO",
                "33.333.333/0001-91",
                "Ações",
                "",
                "999.00",
                "CCCC3",
                "",
                "",
                "",
            ]),
        ]
        .join("\n");
        let confidential = "TP_FUNDO_CLASSE;CNPJ_FUNDO_CLASSE;DENOM_SOCIAL;DT_COMPTC;ID_DOC;TP_APLIC;VL_VENDA_NEGOC;VL_AQUIS_NEGOC;VL_MERC_POS_FINAL;VL_CUSTO_POS_FINAL;DT_CONFID_APLIC\nCLASSES FIIM;22.222.222/0001-91;FUNDO;2026-09-30;2;Ações;0;0;1;0;2026-12-31\n".to_owned();
        zip(&[
            ("cda_fie_202609.csv", open),
            ("cda_fie_CONFID_202609.csv", confidential),
            ("cda_fi_BLC_1_202609.csv", "ignorado".to_owned()),
        ])
    }

    #[test]
    fn the_portfolio_is_summed_by_asset_for_index_funds_only() {
        let funds = parse_portfolios(Cursor::new(cda())).unwrap();
        assert_eq!(funds.len(), 2);
        let a = &funds[0];
        assert_eq!(a.cnpj, "11111111000191");
        assert_eq!(a.stats.reference, date!(2026 - 09 - 30));
        assert_eq!(a.stats.net_assets, dec!(1000));
        assert_eq!(a.stats.holdings, 3);
        assert_eq!(a.stats.top_weight, Some(dec!(0.4)));
        assert_eq!(a.stats.top10_weight, Some(dec!(0.98)));
        assert_eq!(a.stats.lent_share, dec!(0.1));
        assert_eq!(a.stats.fund_share, dec!(0.33));
        assert!(!a.stats.confidential);
        let b = &funds[1];
        assert_eq!(b.stats.holdings, 2);
        assert_eq!(b.stats.government_share, dec!(1));
        assert_eq!(b.stats.private_share, dec!(0));
        assert!(b.stats.confidential);
    }

    #[test]
    fn a_zip_without_the_index_fund_portfolio_is_an_error() {
        let other = zip(&[("cda_fi_BLC_1_202609.csv", "x".to_owned())]);
        assert!(matches!(
            parse_portfolios(Cursor::new(&other)),
            Err(FetchError::Format(_))
        ));
    }

    #[test]
    fn the_ledger_keeps_equity_and_the_fee_account() {
        let csv = "TP_FUNDO_CLASSE;CNPJ_FUNDO_CLASSE;DT_COMPTC;PLANO_CONTA_BALCTE;CD_CONTA_BALCTE;VL_SALDO_BALCTE\n\
            CLASSES FIIM;11.111.111/0001-91;2026-10-31;COFI;10000007;18401033652.68\n\
            CLASSES FIIM;11.111.111/0001-91;2026-10-31;COFI;40000008;678801971.96\n\
            CLASSES FIIM;11.111.111/0001-91;2026-10-31;COFI;81781001;-7450372.96\n\
            CLASSES FIIM;11.111.111/0001-91;2026-10-31;COFI;81781056;-2664170.07\n\
            CLASSES FIIM;22.222.222/0001-91;2026-10-31;COFI;10000007;1000.00\n\
            CLASSE FIF/FAPI;33.333.333/0001-91;2026-10-31;COFI;81781001;-5.00\n";
        let rows = parse_ledger(Cursor::new(zip(&[(
            "balancete_fie_202610.csv",
            csv.to_owned(),
        )])))
        .unwrap();
        assert_eq!(
            rows,
            vec![
                LedgerRow {
                    cnpj: "11111111000191".into(),
                    month: date!(2026 - 10 - 01),
                    fee_accumulated: dec!(7450372.96),
                    net_assets: dec!(17722231680.72),
                },
                LedgerRow {
                    cnpj: "22222222000191".into(),
                    month: date!(2026 - 10 - 01),
                    fee_accumulated: Decimal::ZERO,
                    net_assets: dec!(1000),
                },
            ]
        );
        assert!(parse_ledger(Cursor::new(zip(&[("outro.csv", String::new())]))).is_err());
    }

    #[test]
    fn paths_follow_the_cvm_layout() {
        assert_eq!(
            portfolio_path(2026, 9),
            "/dados/FI/DOC/CDA/DADOS/cda_fi_202609.zip"
        );
        assert_eq!(
            ledger_path(2026, 10),
            "/dados/FIE/DOC/BALANCETE/DADOS/balancete_fie_202610.zip"
        );
        assert_eq!(digits("10.406.511/0001-61"), "10406511000161");
    }
}
