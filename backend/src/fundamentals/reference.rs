//! Leitura do Formulário de Referência (FRE) e do Formulário Cadastral (FCA)
//! das companhias abertas, dos dados abertos da CVM, para o desconto de
//! holding (`domain::fundamentals::holding`, `docs/fundamentos.md`):
//!
//! - `CIA_ABERTA/DOC/FRE/DADOS/fre_cia_aberta_AAAA.zip`: `capital_social`
//!   (o capital emitido por classe, em ações), `participacao_sociedade` (o
//!   percentual que a companhia declara em cada sociedade) e
//!   `posicao_acionaria` (os acionistas de cada companhia com 5% ou mais de uma
//!   classe, e os acionistas deles);
//! - `CIA_ABERTA/DOC/FCA/DADOS/fca_cia_aberta_AAAA.zip`: `valor_mobiliario`
//!   (os códigos de negociação de cada companhia).
//!
//! Os dois são CSV com `;`, em ISO-8859-1, como os outros da CVM. De cada
//! companhia vale a versão mais nova do formulário dentro do arquivo
//! (`Data_Referencia`, `Versao`). Medido em 30/11/2026: o FRE do ano tem 8 MB
//! compactado (57 MB aberto); o FCA, 360 KB.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};
use std::str::FromStr;

use rust_decimal::Decimal;
use time::Date;

use super::cvm::{csv_reader, date, entry_name, format_error, integer, text, Columns, MAX_CSV};
use super::download::{FetchError, Limited, ZipEntries};
use crate::domain::fund_issuer::cnpj_digits;
use crate::domain::fundamentals::{fold, look_through, Position, ShareKind, ShareholderRow};

pub fn reference_path(year: i32) -> String {
    format!("/dados/CIA_ABERTA/DOC/FRE/DADOS/fre_cia_aberta_{year}.zip")
}

pub fn registration_path(year: i32) -> String {
    format!("/dados/CIA_ABERTA/DOC/FCA/DADOS/fca_cia_aberta_{year}.zip")
}

fn valid_cnpj(digits: &str) -> bool {
    digits.len() == 14 && digits != "00000000000000"
}

fn number(record: &csv::ByteRecord, index: usize) -> Option<Decimal> {
    let value = text(record, index);
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    Decimal::from_str(value).ok().map(|d| d.normalize())
}

/// A versão de um formulário: a data de referência e a versão.
pub type FormKey = (Date, i32);

/// O percentual que uma companhia declara ter numa sociedade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredStake {
    pub holder_cnpj: String,
    pub investee_cnpj: String,
    pub investee_name: String,
    pub percent: Option<Decimal>,
    pub form: FormKey,
}

/// As ações de uma holding numa investida, pela posição acionária da
/// investida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HolderPosition {
    pub holder_cnpj: String,
    pub investee_cnpj: String,
    pub position: Position,
    /// A versão do formulário da investida.
    pub form: FormKey,
}

/// O capital emitido de uma companhia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapitalRow {
    pub cnpj: String,
    pub common: Decimal,
    pub preferred: Decimal,
    pub approved_on: Option<Date>,
    pub form: FormKey,
}

/// O que o FRE de um ano dá para as holdings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReferenceForm {
    pub stakes: Vec<DeclaredStake>,
    /// As investidas cuja posição acionária foi lida, com a versão: as posições
    /// gravadas delas com versão menor saem (a holding que vendeu sai junto).
    pub investees: Vec<(String, FormKey)>,
    pub positions: Vec<HolderPosition>,
    pub capital: Vec<CapitalRow>,
}

/// Guarda, por companhia, só a versão mais nova do formulário.
pub(super) struct Newest<T> {
    rows: HashMap<String, (FormKey, Vec<T>)>,
}

impl<T> Newest<T> {
    pub(super) fn new() -> Self {
        Self {
            rows: HashMap::new(),
        }
    }

    pub(super) fn offer(&mut self, company: String, key: FormKey, row: T) {
        let entry = self.rows.entry(company).or_insert((key, Vec::new()));
        if key > entry.0 {
            *entry = (key, Vec::new());
        }
        if key == entry.0 {
            entry.1.push(row);
        }
    }

    /// Cada companhia com a versão que ficou e as linhas dela.
    pub(super) fn into_companies(self) -> impl Iterator<Item = (String, FormKey, Vec<T>)> {
        self.rows
            .into_iter()
            .map(|(company, (key, rows))| (company, key, rows))
    }
}

pub(super) struct FormColumns {
    company: usize,
    reference: usize,
    version: usize,
}

impl FormColumns {
    pub(super) fn read(columns: &Columns) -> Result<Self, FetchError> {
        Ok(Self {
            company: columns.index("CNPJ_Companhia")?,
            reference: columns.index("Data_Referencia")?,
            version: columns.index("Versao")?,
        })
    }

    pub(super) fn of(&self, record: &csv::ByteRecord) -> Option<(String, FormKey)> {
        let company = cnpj_digits(&text(record, self.company));
        if !valid_cnpj(&company) {
            return None;
        }
        Some((
            company,
            (
                date(record, self.reference)?,
                integer(record, self.version)?,
            ),
        ))
    }
}

/// Lê o FRE de `year`: as participações declaradas pelas companhias
/// `holders` (CNPJ só com dígitos), as posições delas nas investidas (as
/// declaradas neste arquivo e as `known_investees`) e o capital emitido das
/// holdings e das investidas.
pub fn parse_reference_form<R: Read + Seek>(
    reader: R,
    year: i32,
    holders: &HashSet<String>,
    known_investees: &HashSet<String>,
) -> Result<ReferenceForm, FetchError> {
    let capital_name = format!("fre_cia_aberta_capital_social_{year}.csv");
    let stakes_name = format!("fre_cia_aberta_participacao_sociedade_{year}.csv");
    let positions_name = format!("fre_cia_aberta_posicao_acionaria_{year}.csv");
    let mut capital: Newest<CapitalLine> = Newest::new();
    let mut stakes: Newest<DeclaredStake> = Newest::new();
    let mut shareholders: Newest<ShareholderRow> = Newest::new();
    let mut seen = (false, false, false);
    let mut entries = ZipEntries::new(reader).map_err(format_error)?;
    while let Some(entry) = entries.next_entry().map_err(format_error)? {
        let name = entry_name(&entry)?;
        if name == capital_name {
            seen.0 = true;
            read_capital(entry, &mut capital)?;
        } else if name == stakes_name {
            seen.1 = true;
            read_stakes(entry, holders, &mut stakes)?;
        } else if name == positions_name {
            seen.2 = true;
            read_shareholders(entry, holders, &mut shareholders)?;
        }
    }
    if !(seen.0 && seen.1 && seen.2) {
        return Err(format_error(format!(
            "formulario de referencia de {year} incompleto"
        )));
    }
    Ok(assemble_form(
        capital,
        stakes,
        shareholders,
        holders,
        known_investees,
    ))
}

/// Uma linha de capital emitido: a data de aprovação e as ações ordinárias e preferenciais.
type CapitalLine = (Option<Date>, Decimal, Decimal);

/// O capital emitido de cada companhia, na versão mais nova do formulário.
fn read_capital<R: Read>(entry: R, capital: &mut Newest<CapitalLine>) -> Result<(), FetchError> {
    let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
    let columns = Columns::read(&mut csv)?;
    let form = FormColumns::read(&columns)?;
    let kind = columns.index("Tipo_Capital")?;
    let approved = columns.index("Data_Autorizacao_Aprovacao")?;
    let common = columns.index("Quantidade_Acoes_Ordinarias")?;
    let preferred = columns.index("Quantidade_Acoes_Preferenciais")?;
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        if fold(&text(&record, kind)) != "capital emitido" {
            continue;
        }
        let Some((company, key)) = form.of(&record) else {
            continue;
        };
        let (Some(on), pn) = (number(&record, common), number(&record, preferred)) else {
            continue;
        };
        capital.offer(
            company,
            key,
            (date(&record, approved), on, pn.unwrap_or_default()),
        );
    }
    Ok(())
}

/// As participações declaradas pelas `holders`, na versão mais nova do formulário.
fn read_stakes<R: Read>(
    entry: R,
    holders: &HashSet<String>,
    stakes: &mut Newest<DeclaredStake>,
) -> Result<(), FetchError> {
    let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
    let columns = Columns::read(&mut csv)?;
    let form = FormColumns::read(&columns)?;
    let investee_name = columns.index("Razao_Social")?;
    let investee = columns.index("CNPJ")?;
    let percent = columns.index("Participacao_Emissor")?;
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        let Some((holder, key)) = form.of(&record) else {
            continue;
        };
        if !holders.contains(&holder) {
            continue;
        }
        let investee_cnpj = cnpj_digits(&text(&record, investee));
        if !valid_cnpj(&investee_cnpj) || investee_cnpj == holder {
            continue;
        }
        stakes.offer(
            holder.clone(),
            key,
            DeclaredStake {
                holder_cnpj: holder,
                investee_cnpj,
                investee_name: text(&record, investee_name).chars().take(200).collect(),
                percent: number(&record, percent)
                    .filter(|p| (Decimal::ZERO..=Decimal::ONE_HUNDRED).contains(p)),
                form: key,
            },
        );
    }
    Ok(())
}

/// Os acionistas de cada companhia, na versão mais nova do formulário.
fn read_shareholders<R: Read>(
    entry: R,
    holders: &HashSet<String>,
    shareholders: &mut Newest<ShareholderRow>,
) -> Result<(), FetchError> {
    let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
    let columns = Columns::read(&mut csv)?;
    let form = FormColumns::read(&columns)?;
    let id = columns.index("ID_Acionista")?;
    let holder_name = columns.index("Acionista")?;
    let holder = columns.index("CPF_CNPJ_Acionista")?;
    let related = columns.index("ID_Acionista_Relacionado")?;
    let common = columns.index("Quantidade_Acao_Ordinaria_Circulacao")?;
    let preferred = columns.index("Quantidade_Acao_Preferencial_Circulacao")?;
    let percent = columns.index("Percentual_Total_Acoes_Circulacao")?;
    let changed = columns.optional("Data_Ultima_Alteracao");
    let mut record = csv::ByteRecord::new();
    while csv.read_byte_record(&mut record).map_err(format_error)? {
        let Some((company, key)) = form.of(&record) else {
            continue;
        };
        let holder_cnpj = cnpj_digits(&text(&record, holder));
        let related_id = Some(text(&record, related)).filter(|r| !r.is_empty());
        // Guarda os acionistas diretos de toda companhia (a intermediária
        // de uma holding é um deles) e, dos acionistas dos acionistas, só
        // as linhas das holdings.
        if related_id.is_some() && !holders.contains(&holder_cnpj) {
            continue;
        }
        shareholders.offer(
            company,
            key,
            ShareholderRow {
                id: text(&record, id),
                related_id,
                holder: holder_cnpj,
                name: text(&record, holder_name).chars().take(200).collect(),
                common: number(&record, common).unwrap_or_default(),
                preferred: number(&record, preferred).unwrap_or_default(),
                percent_total: number(&record, percent),
                changed_on: changed.and_then(|i| date(&record, i)),
            },
        );
    }
    Ok(())
}

/// Junta o que foi lido nas linhas do formulário: participações, posições nas
/// investidas, investidas com acionistas e capital, tudo em ordem estável.
fn assemble_form(
    capital: Newest<CapitalLine>,
    stakes: Newest<DeclaredStake>,
    shareholders: Newest<ShareholderRow>,
    holders: &HashSet<String>,
    known_investees: &HashSet<String>,
) -> ReferenceForm {
    let mut form = ReferenceForm::default();
    let mut investees: HashSet<String> = known_investees.clone();
    for (_, (_, rows)) in stakes.rows {
        for stake in rows {
            investees.insert(stake.investee_cnpj.clone());
            form.stakes.push(stake);
        }
    }
    for (company, (key, rows)) in shareholders.rows {
        if !investees.contains(&company) {
            continue;
        }
        let present: HashSet<&str> = rows
            .iter()
            .filter(|r| holders.contains(&r.holder))
            .map(|r| r.holder.as_str())
            .collect();
        for holder in present {
            if let Some(position) = look_through(&rows, holder) {
                form.positions.push(HolderPosition {
                    holder_cnpj: holder.to_owned(),
                    investee_cnpj: company.clone(),
                    position,
                    form: key,
                });
            }
        }
        form.investees.push((company, key));
    }
    for (company, (key, rows)) in capital.rows {
        if !(holders.contains(&company) || investees.contains(&company)) {
            continue;
        }
        // Mais de uma linha de capital emitido na mesma versão: a aprovada por
        // último.
        if let Some((approved_on, common, preferred)) = rows.into_iter().max_by_key(|r| r.0) {
            form.capital.push(CapitalRow {
                cnpj: company,
                common,
                preferred,
                approved_on,
                form: key,
            });
        }
    }
    form.stakes.sort_by(|a, b| {
        (&a.holder_cnpj, &a.investee_cnpj).cmp(&(&b.holder_cnpj, &b.investee_cnpj))
    });
    form.positions.sort_by(|a, b| {
        (&a.holder_cnpj, &a.investee_cnpj).cmp(&(&b.holder_cnpj, &b.investee_cnpj))
    });
    form.investees.sort();
    form.capital.sort_by(|a, b| a.cnpj.cmp(&b.cnpj));
    form
}

/// Um código de negociação em bolsa do Formulário Cadastral.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickerRow {
    pub cnpj: String,
    pub ticker: String,
    pub kind: ShareKind,
    pub preferred_class: String,
    /// `Data_Inicio_Negociacao` e `Data_Inicio_Listagem`, como a companhia
    /// declara (há data impossível no arquivo; quem usa confere).
    pub trading_since: Option<Date>,
    pub listed_since: Option<Date>,
    pub form: FormKey,
}

/// O mesmo código em duas linhas do formulário (dois segmentos, duas
/// entidades): fica uma, com as datas mais velhas.
fn merge_tickers(rows: Vec<TickerRow>) -> Vec<TickerRow> {
    let oldest = |a: Option<Date>, b: Option<Date>| match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let mut out: Vec<TickerRow> = Vec::with_capacity(rows.len());
    for row in rows {
        match out.iter_mut().find(|o| o.ticker == row.ticker) {
            Some(known) => {
                known.trading_since = oldest(known.trading_since, row.trading_since);
                known.listed_since = oldest(known.listed_since, row.listed_since);
            }
            None => out.push(row),
        }
    }
    out
}

fn share_kind(security: &str) -> Option<ShareKind> {
    match fold(security).as_str() {
        "acoes ordinarias" => Some(ShareKind::Common),
        "acoes preferenciais" => Some(ShareKind::Preferred),
        "units" => Some(ShareKind::Unit),
        _ => None,
    }
}

fn valid_ticker(ticker: &str) -> bool {
    (4..=12).contains(&ticker.len())
        && ticker
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// Lê o FCA de `year`: os códigos de negociação em bolsa, ainda negociados,
/// de cada companhia (ações ON, PN e units), da versão mais nova, com o começo
/// da negociação e da listagem de cada um.
pub fn parse_registration_form<R: Read + Seek>(
    reader: R,
    year: i32,
) -> Result<Vec<TickerRow>, FetchError> {
    let wanted = format!("fca_cia_aberta_valor_mobiliario_{year}.csv");
    let mut tickers: Newest<TickerRow> = Newest::new();
    let mut seen = false;
    let mut entries = ZipEntries::new(reader).map_err(format_error)?;
    while let Some(entry) = entries.next_entry().map_err(format_error)? {
        if entry_name(&entry)? != wanted {
            continue;
        }
        seen = true;
        let mut csv = csv_reader(Limited::new(entry, MAX_CSV));
        let columns = Columns::read(&mut csv)?;
        let form = FormColumns::read(&columns)?;
        let security = columns.index("Valor_Mobiliario")?;
        let class = columns.index("Sigla_Classe_Acao_Preferencial")?;
        let code = columns.index("Codigo_Negociacao")?;
        let market = columns.index("Mercado")?;
        let ended = columns.index("Data_Fim_Negociacao")?;
        let trading_since = columns.optional("Data_Inicio_Negociacao");
        let listed_since = columns.optional("Data_Inicio_Listagem");
        let mut record = csv::ByteRecord::new();
        while csv.read_byte_record(&mut record).map_err(format_error)? {
            let Some((company, key)) = form.of(&record) else {
                continue;
            };
            let ticker = text(&record, code).to_uppercase();
            let listed = fold(&text(&record, market)) == "bolsa" && text(&record, ended).is_empty();
            let kind = share_kind(&text(&record, security));
            // A versão vale mesmo sem código: a companhia que deixou a bolsa
            // troca a lista velha por nenhuma.
            match kind.filter(|_| listed && valid_ticker(&ticker)) {
                Some(kind) => tickers.offer(
                    company.clone(),
                    key,
                    TickerRow {
                        cnpj: company,
                        ticker,
                        kind,
                        preferred_class: text(&record, class).chars().take(10).collect(),
                        trading_since: trading_since.and_then(|i| date(&record, i)),
                        listed_since: listed_since.and_then(|i| date(&record, i)),
                        form: key,
                    },
                ),
                None => {
                    tickers.rows.entry(company).or_insert((key, Vec::new()));
                }
            }
        }
    }
    if !seen {
        return Err(format_error(format!(
            "formulario cadastral de {year} sem valores mobiliarios"
        )));
    }
    let mut list: Vec<TickerRow> = Vec::new();
    for (company, (key, rows)) in tickers.rows {
        if rows.is_empty() {
            // A companhia sem código negociado: uma linha vazia não existe na
            // tabela; quem grava apaga os códigos de versão menor.
            list.push(TickerRow {
                cnpj: company,
                ticker: String::new(),
                kind: ShareKind::Common,
                preferred_class: String::new(),
                trading_since: None,
                listed_since: None,
                form: key,
            });
        } else {
            list.extend(merge_tickers(rows));
        }
    }
    list.sort_by(|a, b| (&a.cnpj, &a.ticker).cmp(&(&b.cnpj, &b.ticker)));
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::super::cvm::fixtures::zip;
    use super::*;
    use rust_decimal_macros::dec;
    use std::io::Cursor;
    use time::macros::date;

    const CAPITAL_HEADER: &str = "CNPJ_Companhia;Data_Referencia;Versao;ID_Documento;Nome_Companhia;ID_Capital_Social;Tipo_Capital;Data_Autorizacao_Aprovacao;Valor_Capital;Prazo_Integralizacao;Quantidade_Acoes_Ordinarias;Quantidade_Acoes_Preferenciais;Quantidade_Total_Acoes";
    const STAKES_HEADER: &str = "CNPJ_Companhia;Data_Referencia;Versao;ID_Documento;Nome_Companhia;ID_Sociedade;Razao_Social;CNPJ;Tipo_Sociedade;Descricao_Atividades;Pais_Sede;UF_Sede;Municipio_Sede;Participacao_Emissor;Possui_Registro_CVM;Codigo_CVM;Razao_Aquisicao_Manutencao;Data_Valor_Mercado;Data_Valor_Contabil;Valor_Mercado;Valor_Contabil";
    const POSITIONS_HEADER: &str = "CNPJ_Companhia;Data_Referencia;Versao;ID_Documento;Nome_Companhia;ID_Acionista;Acionista;Tipo_Pessoa_Acionista;CPF_CNPJ_Acionista;ID_Acionista_Relacionado;Acionista_Relacionado;Tipo_Pessoa_Acionista_Relacionado;CPF_CNPJ_Acionista_Relacionado;Quantidade_Acao_Ordinaria_Circulacao;Percentual_Acao_Ordinaria_Circulacao;Quantidade_Acao_Preferencial_Circulacao;Percentual_Acao_Preferencial_Circulacao;Quantidade_Total_Acoes_Circulacao;Percentual_Total_Acoes_Circulacao;Nacionalidade;Sigla_UF;Residente_Exterior;Representante_Legal;Tipo_Pessoa_Representante_Legal;CPF_CNPJ_Representante_legal;Data_Composicao_Capital_Social;Data_Ultima_Alteracao;Acionista_Controlador;Participante_Acordo_Acionistas";
    const TICKERS_HEADER: &str = "CNPJ_Companhia;Data_Referencia;Versao;ID_Documento;Nome_Empresarial;Valor_Mobiliario;Sigla_Classe_Acao_Preferencial;Classe_Acao_Preferencial;Codigo_Negociacao;Composicao_BDR_Unit;Mercado;Sigla_Entidade_Administradora;Entidade_Administradora;Data_Inicio_Negociacao;Data_Fim_Negociacao;Segmento;Data_Inicio_Listagem;Data_Fim_Listagem";

    const HOLDING: &str = "11.111.111/0001-11";
    const BANK: &str = "22.222.222/0001-22";
    const MIDDLE: &str = "33.333.333/0001-33";
    const PRIVATE: &str = "44444444000144";

    /// Uma linha da posição acionária: a versão do formulário e o
    /// `ID_Acionista` em `(version, id)`, as ações e o percentual em
    /// `(on, pn, pct)`.
    fn position(
        company: &str,
        (version, id): (u32, &str),
        holder: (&str, &str),
        related: &str,
        (on, pn, pct): (u64, u64, &str),
    ) -> String {
        format!(
            "{company};2026-12-31;{version};1;CIA;{id};{};PJ;{};{related};;;;{on};0;{pn};0;{};{pct};Brasil;;N;;;;;2026-05-19;N;N",
            holder.1,
            holder.0,
            on + pn
        )
    }

    /// Um FRE fictício: a holding declara 40% de um banco listado e 100% de uma
    /// fechada; no banco, a holding tem 1.000 ON direto e 50% de uma
    /// intermediária com 600 ON. A versão 1 do banco é velha e sai.
    fn reference_zip() -> Vec<u8> {
        let capital = [
            CAPITAL_HEADER.to_owned(),
            format!("{HOLDING};2026-12-31;2;1;HOLDING;1;Capital Emitido;2025-12-15;1;;100;200;300"),
            format!(
                "{HOLDING};2026-12-31;2;1;HOLDING;2;Capital Subscrito;2025-12-15;1;;999;999;1998"
            ),
            format!("{BANK};2026-12-31;5;1;BANCO;3;Capital Emitido;2024-01-01;1;;3000;1000;4000"),
            format!("{BANK};2026-12-31;5;1;BANCO;4;Capital Emitido;2025-06-01;1;;3250;1000;4250"),
            "55.555.555/0001-55;2026-12-31;1;1;OUTRA;5;Capital Emitido;2025-01-01;1;;7;0;7"
                .to_owned(),
        ]
        .join("\r\n");
        let stakes = [
            STAKES_HEADER.to_owned(),
            format!("{HOLDING};2026-12-31;1;1;HOLDING;1;BANCO VELHO;{};;;;;;10.00000000;;;;;;;", cnpj_digits(BANK)),
            format!("{HOLDING};2026-12-31;2;1;HOLDING;2;Banco Fictício S.A.;{};;;;;;40.00000000;;;;;;;", cnpj_digits(BANK)),
            format!("{HOLDING};2026-12-31;2;1;HOLDING;3;FECHADA SA;{PRIVATE};;;;;;100.00000000;;;;;;;"),
            format!("{HOLDING};2026-12-31;2;1;HOLDING;4;NO EXTERIOR LTD;00000000000000;;;;;;100.00000000;;;;;;;"),
            format!("{BANK};2026-12-31;5;1;BANCO;5;CORRETORA;{PRIVATE};;;;;;100.00000000;;;;;;;"),
        ]
        .join("\r\n");
        let positions = [
            POSITIONS_HEADER.to_owned(),
            position(BANK, (1, "9"), (HOLDING, "HOLDING"), "", (1, 0, "1")),
            position(
                BANK,
                (5, "1"),
                (HOLDING, "Holding Fictícia S.A."),
                "",
                (1000, 0, "25"),
            ),
            position(
                BANK,
                (5, "2"),
                (MIDDLE, "INTERMEDIARIA SA"),
                "",
                (600, 0, "15"),
            ),
            position(
                BANK,
                (5, "3"),
                (HOLDING, "Holding Fictícia S.A."),
                "2",
                (50, 50, "50"),
            ),
            position(
                BANK,
                (5, "4"),
                ("123.456.789-00", "PESSOA"),
                "2",
                (50, 50, "50"),
            ),
            position(
                "66.666.666/0001-66",
                (1, "1"),
                (HOLDING, "HOLDING"),
                "",
                (10, 0, "10"),
            ),
        ]
        .join("\r\n");
        zip(&[
            ("fre_cia_aberta_2026.csv", "x".to_owned()),
            ("fre_cia_aberta_capital_social_2026.csv", capital),
            ("fre_cia_aberta_participacao_sociedade_2026.csv", stakes),
            ("fre_cia_aberta_posicao_acionaria_2026.csv", positions),
        ])
    }

    fn holders() -> HashSet<String> {
        [cnpj_digits(HOLDING)].into_iter().collect()
    }

    #[test]
    fn the_stakes_positions_and_capital_of_a_holding() {
        let form = parse_reference_form(
            Cursor::new(reference_zip()),
            2026,
            &holders(),
            &HashSet::new(),
        )
        .unwrap();
        // Só a versão 2 da holding; a sociedade no exterior (CNPJ zerado) sai.
        assert_eq!(form.stakes.len(), 2);
        let bank = form
            .stakes
            .iter()
            .find(|s| s.investee_cnpj == cnpj_digits(BANK))
            .unwrap();
        assert_eq!(bank.percent, Some(dec!(40)));
        assert_eq!(bank.investee_name, "Banco Fictício S.A.");
        assert_eq!(bank.form, (date!(2026 - 12 - 31), 2));
        // 1.000 direto + 50% de 600 pela intermediária, da versão 5.
        assert_eq!(form.positions.len(), 1);
        let p = &form.positions[0];
        assert_eq!(p.investee_cnpj, cnpj_digits(BANK));
        assert_eq!(p.position.common, dec!(1300));
        assert_eq!(p.position.via, vec!["INTERMEDIARIA SA".to_owned()]);
        assert_eq!(p.form, (date!(2026 - 12 - 31), 5));
        // A companhia que não é investida declarada fica fora.
        assert!(form.investees.iter().all(|(c, _)| c != "66666666000166"));
        // Capital emitido: o da holding e o do banco (a aprovação mais nova).
        assert_eq!(form.capital.len(), 2);
        let bank_capital = form
            .capital
            .iter()
            .find(|c| c.cnpj == cnpj_digits(BANK))
            .unwrap();
        assert_eq!(bank_capital.common, dec!(3250));
        assert_eq!(bank_capital.approved_on, Some(date!(2025 - 06 - 01)));
    }

    #[test]
    fn a_known_investee_is_read_even_without_a_stake_in_this_file() {
        let known: HashSet<String> = ["66666666000166".to_owned()].into_iter().collect();
        let form =
            parse_reference_form(Cursor::new(reference_zip()), 2026, &holders(), &known).unwrap();
        assert!(form
            .positions
            .iter()
            .any(|p| p.investee_cnpj == "66666666000166"));
    }

    #[test]
    fn a_form_without_the_tables_is_an_error() {
        let bytes = zip(&[(
            "fre_cia_aberta_capital_social_2026.csv",
            CAPITAL_HEADER.to_owned(),
        )]);
        assert!(
            parse_reference_form(Cursor::new(&bytes), 2026, &holders(), &HashSet::new()).is_err()
        );
        assert!(parse_reference_form(
            Cursor::new(&b"nao e zip"[..]),
            2026,
            &holders(),
            &HashSet::new()
        )
        .is_err());
    }

    #[test]
    fn the_tickers_of_each_company() {
        let rows = [
            TICKERS_HEADER.to_owned(),
            format!("{BANK};2026-01-01;3;1;BANCO;Ações Ordinárias;;;BANC3;;Bolsa;B3;B3;2006-01-01;;Nível 1;1990-01-01;"),
            format!("{BANK};2026-01-01;3;1;BANCO;Ações Preferenciais;PN;Preferencial;BANC4;;Bolsa;B3;B3;2006-01-01;;Nível 1;1990-01-01;"),
            format!("{BANK};2026-01-01;3;1;BANCO;Debêntures;;;BANC11;;Balcão Organizado;B3;B3;2006-01-01;;;;"),
            format!("{BANK};2026-01-01;3;1;BANCO;Ações Preferenciais;PNA;Preferencial A;BANC5;;Bolsa;B3;B3;2006-01-01;2020-01-01;;;"),
            format!("{BANK};2026-01-01;2;1;BANCO;Ações Ordinárias;;;VELH3;;Bolsa;B3;B3;2006-01-01;;;;"),
            format!("{HOLDING};2026-01-01;1;1;HOLDING;Units;;;HOLD11;;Bolsa;B3;B3;2006-01-01;;;;"),
            format!("{MIDDLE};2026-01-01;1;1;FECHADA;Debêntures;;;MIDD11;;Balcão Organizado;B3;B3;2006-01-01;;;;"),
        ]
        .join("\r\n");
        let bytes = zip(&[("fca_cia_aberta_valor_mobiliario_2026.csv", rows)]);
        let list = parse_registration_form(Cursor::new(&bytes), 2026).unwrap();
        let of = |cnpj: &str| -> Vec<(String, ShareKind)> {
            list.iter()
                .filter(|t| t.cnpj == cnpj_digits(cnpj))
                .map(|t| (t.ticker.clone(), t.kind))
                .collect()
        };
        assert_eq!(
            of(BANK),
            vec![
                ("BANC3".to_owned(), ShareKind::Common),
                ("BANC4".to_owned(), ShareKind::Preferred)
            ]
        );
        assert_eq!(of(HOLDING), vec![("HOLD11".to_owned(), ShareKind::Unit)]);
        // Sem código em bolsa: uma linha vazia, para apagar a lista velha.
        assert_eq!(of(MIDDLE), vec![(String::new(), ShareKind::Common)]);
        assert!(
            parse_registration_form(Cursor::new(zip(&[("outro.csv", "x".to_owned())])), 2026)
                .is_err()
        );
    }

    /// O começo da negociação e da listagem de cada código, como a companhia
    /// declara: o mesmo código em duas linhas fica com as datas mais velhas.
    #[test]
    fn the_listing_dates_of_each_ticker() {
        let rows = [
            TICKERS_HEADER.to_owned(),
            format!("{BANK};2026-01-01;3;1;BANCO;Ações Ordinárias;;;BANC3;;Bolsa;B3;B3;2018-05-02;;Novo Mercado;2018-05-02;"),
            format!("{BANK};2026-01-01;3;1;BANCO;Ações Ordinárias;;;BANC3;;Bolsa;B3;B3;1998-04-20;;Nível 1;;"),
            format!("{BANK};2026-01-01;3;1;BANCO;Ações Preferenciais;PN;Preferencial;BANC4;;Bolsa;B3;B3;;;Nível 1;;"),
        ]
        .join("\r\n");
        let bytes = zip(&[("fca_cia_aberta_valor_mobiliario_2026.csv", rows)]);
        let list = parse_registration_form(Cursor::new(&bytes), 2026).unwrap();
        let dates: Vec<_> = list
            .iter()
            .map(|t| (t.ticker.as_str(), t.trading_since, t.listed_since))
            .collect();
        assert_eq!(
            dates,
            vec![
                (
                    "BANC3",
                    Some(date!(1998 - 04 - 20)),
                    Some(date!(2018 - 05 - 02))
                ),
                ("BANC4", None, None),
            ]
        );
        // Sem as colunas no arquivo, os códigos continuam lidos.
        let bare = [
            "CNPJ_Companhia;Data_Referencia;Versao;Valor_Mobiliario;Sigla_Classe_Acao_Preferencial;Codigo_Negociacao;Mercado;Data_Fim_Negociacao".to_owned(),
            format!("{BANK};2026-01-01;3;Ações Ordinárias;;BANC3;Bolsa;"),
        ]
        .join("\r\n");
        let bytes = zip(&[("fca_cia_aberta_valor_mobiliario_2026.csv", bare)]);
        let list = parse_registration_form(Cursor::new(&bytes), 2026).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].trading_since, list[0].listed_since), (None, None));
    }
}
