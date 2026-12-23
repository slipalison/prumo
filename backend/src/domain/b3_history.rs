//! Histórico diário da B3 desde 1995: as regras puras (docs/mercado.md §
//! Histórico desde 1995). Sem banco e sem rede.
//!
//! - **Quem entra** ([`history_kind`]): todo papel do mercado à vista
//!   (`TPMERC` 010) do lote padrão que é ação, unit, cota de FII, de Fiagro, de
//!   fundo de índice (o BDI 14, que também tem os FI-Infra e, nos anos 90, os
//!   certificados de investimento) ou BDR. Opção, termo, fracionário, direito,
//!   recibo, bônus e índice ficam fora.
//! - **A linha** ([`parse_history_line`]): o registro de 245 posições, com o
//!   preço dividido pelo fator de cotação (`FATCOT`: 1000 nos anos 90, o preço
//!   do lote de mil ações).
//! - **O ajuste** ([`adjust_series`]): o preço cru, o ajustado por
//!   desdobramento, grupamento e bonificação, e o de retorno total (cada
//!   provento reinvestido no fechamento do pregão em que sai do preço). O
//!   salto que nenhum evento explica marca a janela como de ajuste incerto
//!   ([`Coverage`]), nunca some.
//! - **Os eventos do Yahoo** ([`confirm_yahoo_splits`]): o desdobramento, o
//!   grupamento ou a bonificação que o Yahoo lista e a B3 não entra só onde
//!   a B3 não tem evento perto e se o preço confirmar.

use std::collections::BTreeSet;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::Serialize;
use time::Date;

use super::income::estimate::stock_multiplier;
use super::income_auto::StockAnnouncement;
use super::market::LINE;
use super::price_check::bad_closes;

/// O primeiro ano guardado (a pessoa escolheu a era do Real).
pub const FIRST_YEAR: i32 = 1995;

/// O que o papel é, pelo código BDI e pela classe do ISIN.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryKind {
    /// Ação (ON, PN, PNA...), inclusive a de emissão nova que negocia à
    /// parte (classe `A01`...).
    Stock,
    /// Unit (`CDA` ou `UNT`).
    Unit,
    /// Cota de FII (BDI 12).
    Fii,
    /// Cota de Fiagro (BDI 13).
    Fiagro,
    /// Cota do BDI 14: fundo de índice (ETF), FI-Infra e, nos anos 90, os
    /// certificados de investimento (FINOR, FINAM).
    Etf,
    /// BDR (BDI 34, 35 e 36).
    Bdr,
}

impl HistoryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            HistoryKind::Stock => "stock",
            HistoryKind::Unit => "unit",
            HistoryKind::Fii => "fii",
            HistoryKind::Fiagro => "fiagro",
            HistoryKind::Etf => "etf",
            HistoryKind::Bdr => "bdr",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            HistoryKind::Stock,
            HistoryKind::Unit,
            HistoryKind::Fii,
            HistoryKind::Fiagro,
            HistoryKind::Etf,
            HistoryKind::Bdr,
        ]
        .into_iter()
        .find(|k| k.as_str() == value)
    }

    /// Papel de companhia: os eventos vêm do histórico do emissor na B3.
    pub fn is_company(self) -> bool {
        matches!(self, HistoryKind::Stock | HistoryKind::Unit)
    }
}

/// Um ISIN brasileiro (`BRPETRACNPR6`): `BR` e mais 10 letras ou dígitos.
pub fn is_isin(code: &str) -> bool {
    code.len() == 12
        && code.starts_with("BR")
        && code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// As 4 letras do emissor: no ISIN, depois do `BR`; no código antigo de 1995
/// (`PETRACPN`), as primeiras.
pub fn issuer_of(code: &str) -> Option<&str> {
    if is_isin(code) {
        code.get(2..6)
    } else {
        code.get(..4)
    }
}

/// O BDI do papel de bolsa fora dos segmentos próprios (FII, Fiagro, fundo de
/// índice, BDR): lote padrão, os regimes especiais (sancionada, concordata,
/// recuperação extrajudicial e judicial, RAET, intervenção), o 58 ("outros",
/// onde a B3 pôs papéis em leilão especial) e o 61, um segmento de 1996 a
/// 2001 em que alguns papéis negociavam só ali (nunca no mesmo dia que no
/// `02`). Antes dos BDIs próprios, a B3 também punha nele BDR (até 2022) e
/// FII (até 2019).
fn share_bdi(bdi: &str) -> bool {
    matches!(
        bdi,
        "02" | "05" | "06" | "07" | "08" | "09" | "11" | "58" | "61"
    )
}

/// A classe de ação de emissão nova que negocia à parte (`A01`, `A02`...).
fn special_share(class: &str) -> bool {
    class.len() == 3 && class.starts_with('A') && class[1..].bytes().all(|b| b.is_ascii_digit())
}

/// O código antigo de 1995 (`PETRACPN`, `BRGEACPNF`): emissor, o tipo (`AC`
/// ação; `S1` e `B1`, ação de emissão nova; `CI`, certificado) e a espécie.
fn old_code_kind(bdi: &str, code: &str) -> Option<HistoryKind> {
    match (code.get(4..6)?, bdi) {
        ("AC" | "S1" | "B1", b) if share_bdi(b) => Some(HistoryKind::Stock),
        ("AC", "14") => Some(HistoryKind::Unit),
        ("CI", "14") => Some(HistoryKind::Etf),
        _ => None,
    }
}

/// O que o papel é, pelo código BDI, o tipo de mercado e o código (ISIN ou,
/// nos primeiros meses de 1995, o código antigo `PETRACPN`); `None` fora do
/// histórico. A tabela saiu da varredura dos 32 arquivos anuais
/// (docs/mercado.md § O que entra).
pub fn history_kind(bdi: &str, market: &str, code: &str) -> Option<HistoryKind> {
    if market != "010" {
        return None;
    }
    if !is_isin(code) {
        return old_code_kind(bdi, code);
    }
    let class = code.get(6..9)?;
    match (bdi, class) {
        // `ARN`: preferencial resgatável dos anos 90.
        (b, "ACN" | "ARN") if share_bdi(b) => Some(HistoryKind::Stock),
        (b, c) if share_bdi(b) && special_share(c) => Some(HistoryKind::Stock),
        (b, "CDA" | "UNT") if share_bdi(b) => Some(HistoryKind::Unit),
        (b, "BDR") if share_bdi(b) => Some(HistoryKind::Bdr),
        (b, "CTF") if share_bdi(b) => Some(HistoryKind::Fii),
        ("12", "CTF") => Some(HistoryKind::Fii),
        ("13", "CTF") => Some(HistoryKind::Fiagro),
        ("14", "CTF") => Some(HistoryKind::Etf),
        // Até 2007 o BDI 14 também trazia BDR e certificado de depósito de
        // ações (as units do Unibanco, o da YPF).
        ("14", "BDR") => Some(HistoryKind::Bdr),
        ("14", "CDA") => Some(HistoryKind::Unit),
        ("34" | "36", "BDR") => Some(HistoryKind::Bdr),
        ("35", "BDR" | "UNT") => Some(HistoryKind::Bdr),
        _ => None,
    }
}

/// A espécie com que a B3 publica o provento da companhia (`typeStock`: ON,
/// PN, PNA..., UNT) para um papel: pela classe e pela espécie do ISIN
/// (`ACNOR` é ON, `ACNPR` PN, `ACNPA` PNA; `CDA` e `UNT`, unit); no código
/// antigo, pelo fim dele (`PETRACPN` é PN).
pub fn type_stock_of(code: &str) -> Option<String> {
    if !is_isin(code) {
        return match code.get(4..6) {
            Some("AC") => code.get(6..).map(str::to_owned).filter(|t| !t.is_empty()),
            _ => None,
        };
    }
    match code.get(6..9)? {
        "CDA" | "UNT" => Some("UNT".to_owned()),
        "ACN" => match code.get(9..11)? {
            "OR" => Some("ON".to_owned()),
            "PR" => Some("PN".to_owned()),
            spec if spec.starts_with('P') => Some(format!("PN{}", &spec[1..])),
            _ => None,
        },
        _ => None,
    }
}

// ------------------------------------------------------------- a linha --

/// Um papel num pregão, como a COTAHIST publica, com os preços por ação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    /// O ISIN (ou o código antigo, nos primeiros meses de 1995).
    pub isin: String,
    pub issuer: String,
    pub kind: HistoryKind,
    pub date: Date,
    /// O código de negociação do dia (`PETR4`; `PET 4` até 1998).
    pub symbol: String,
    pub bdi: i16,
    pub short_name: String,
    /// A especificação do papel (`PN N1`, `CI ER`...).
    pub specification: String,
    /// O fator de cotação: o preço publicado é o de quantas ações.
    pub quote_factor: i32,
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub average: Decimal,
    pub close: Decimal,
    pub trades: i32,
    pub quantity: i64,
    /// O volume financeiro, em centavos.
    pub traded_cents: i64,
}

/// Linha `01` ilegível (curta, número que não é número, data inválida).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("linha ilegivel da cotahist")]
pub struct BadLine;

fn text(line: &[u8], from: usize, to: usize) -> &str {
    line.get(from..to)
        .and_then(|b| std::str::from_utf8(b).ok())
        .unwrap_or("")
        .trim()
}

/// Texto em Latin-1 (os nomes da B3), sem caractere de controle (o banco não
/// aceita o NUL).
fn latin1(line: &[u8], from: usize, to: usize) -> String {
    line.get(from..to)
        .unwrap_or_default()
        .iter()
        .map(|&b| if b < 0x20 { ' ' } else { char::from(b) })
        .collect::<String>()
        .trim()
        .to_owned()
}

fn number(line: &[u8], from: usize, to: usize) -> Result<i64, BadLine> {
    text(line, from, to).parse().map_err(|_| BadLine)
}

fn ymd(value: &str) -> Option<Date> {
    if value.len() != 8 {
        return None;
    }
    let year: i32 = value.get(..4)?.parse().ok()?;
    let month: u8 = value.get(4..6)?.parse().ok()?;
    let day: u8 = value.get(6..8)?.parse().ok()?;
    Date::from_calendar_date(year, time::Month::try_from(month).ok()?, day).ok()
}

/// O preço publicado (centavos do lote de `factor` ações) por ação. O fator é
/// potência de 10 na prática, e aí a conta é exata; outro fator divide.
pub fn per_share(cents: i64, factor: i32) -> Decimal {
    let mut scale = 2u32;
    let mut rest = factor;
    while rest > 1 && rest % 10 == 0 {
        rest /= 10;
        scale += 1;
    }
    let value = Decimal::try_new(cents, scale).unwrap_or_else(|_| Decimal::new(cents, 2));
    if rest == 1 {
        value
    } else {
        value / Decimal::from(rest)
    }
}

/// Lê um registro `01` (o pregão de um papel). `Ok(None)`: papel fora do
/// histórico (outro mercado, opção, fracionário, direito...) ou sem
/// fechamento.
pub fn parse_history_line(line: &[u8]) -> Result<Option<HistoryRow>, BadLine> {
    if line.len() < LINE {
        return Err(BadLine);
    }
    let bdi = text(line, 10, 12);
    let market = text(line, 24, 27);
    let code = text(line, 230, 242);
    let Some(kind) = history_kind(bdi, market, code) else {
        return Ok(None);
    };
    let date = ymd(text(line, 2, 10)).ok_or(BadLine)?;
    let factor = i32::try_from(number(line, 210, 217)?).map_err(|_| BadLine)?;
    if factor <= 0 {
        return Err(BadLine);
    }
    let price = |from: usize, to: usize| number(line, from, to).map(|c| per_share(c, factor));
    let close = price(108, 121)?;
    if close <= Decimal::ZERO {
        return Ok(None);
    }
    Ok(Some(HistoryRow {
        isin: code.to_owned(),
        issuer: issuer_of(code).unwrap_or(code).to_owned(),
        kind,
        date,
        symbol: text(line, 12, 24).to_owned(),
        bdi: bdi.parse().map_err(|_| BadLine)?,
        short_name: latin1(line, 27, 39),
        specification: latin1(line, 39, 49),
        quote_factor: factor,
        open: price(56, 69)?,
        high: price(69, 82)?,
        low: price(82, 95)?,
        average: price(95, 108)?,
        close,
        trades: i32::try_from(number(line, 147, 152)?).map_err(|_| BadLine)?,
        quantity: number(line, 152, 170)?,
        traded_cents: number(line, 170, 188)?,
    }))
}

/// O ano do cabeçalho de um arquivo anual (`00COTAHIST.2025BOVESPA ...`).
pub fn header_year(line: &[u8]) -> Option<i32> {
    if !line.starts_with(b"00COTAHIST") {
        return None;
    }
    text(line, 11, 15).parse().ok()
}

/// O total de registros do rodapé (`99COTAHIST...`, posições 32 a 42).
pub fn trailer_count(line: &[u8]) -> Option<u64> {
    if !line.starts_with(b"99COTAHIST") {
        return None;
    }
    text(line, 31, 42).parse().ok()
}

/// O rodapé confere com os registros lidos: a B3 conta os `01` (arquivos
/// novos) ou os `01` mais o cabeçalho e o rodapé (até os anos 2000).
pub fn trailer_matches(trailer: u64, records: u64) -> bool {
    trailer == records || trailer == records + 2
}

/// As linhas do histórico do arquivo de um pregão (o diário, ~600 KB, lido
/// em memória pela tarefa do mercado). Registro de outro dia ou ilegível:
/// erro (o arquivo inteiro fica de fora, nunca metade).
pub fn parse_history_text(text: &[u8], date: Date) -> Result<Vec<HistoryRow>, String> {
    let mut rows = Vec::new();
    for line in text.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if !line.starts_with(b"01") {
            continue;
        }
        let Some(row) = parse_history_line(line).map_err(|e| e.to_string())? else {
            continue;
        };
        if row.date != date {
            return Err(format!("registro de {} no arquivo de {date}", row.date));
        }
        rows.push(row);
    }
    Ok(rows)
}

/// O arquivo anual lido depois de o ano acabar (uma semana de folga para a
/// B3 fechar o arquivo) é o completo.
pub fn year_complete(year: i32, today: Date) -> bool {
    Date::from_calendar_date(year + 1, time::Month::January, 8).is_ok_and(|done| today >= done)
}

// ------------------------------------------------------------- o ajuste --

/// Como a série sai.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Adjust {
    /// O preço como a B3 publicou (por ação da época).
    None,
    /// Ajustado por desdobramento, grupamento e bonificação, na base de ações
    /// do último pregão da série.
    Splits,
    /// Retorno total: também os proventos em dinheiro, brutos, reinvestidos
    /// no fechamento do pregão em que saem do preço.
    TotalReturn,
}

impl Adjust {
    pub fn as_str(self) -> &'static str {
        match self {
            Adjust::None => "none",
            Adjust::Splits => "splits",
            Adjust::TotalReturn => "total_return",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Adjust::None, Adjust::Splits, Adjust::TotalReturn]
            .into_iter()
            .find(|a| a.as_str() == value)
    }
}

/// De onde veio um provento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventSource {
    /// O histórico de proventos do emissor na B3.
    B3History,
    /// A página do emissor na B3 (~12 meses, acumulados pelo mercado).
    B3Recent,
    /// O histórico de proventos do Yahoo (10 anos).
    Yahoo,
}

/// De onde veio um evento em ações.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StockSource {
    /// A página do emissor na B3 (ou a do mercado, para os recentes).
    B3,
    /// Os desdobramentos do Yahoo (`price_splits`), só onde a B3 não tem
    /// evento e o preço confirma ([`confirm_yahoo_splits`]).
    Yahoo,
}

/// O que o evento faz com o preço.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriceEventKind {
    /// Quantas ações uma ação vira: 2 no desdobramento de 1 para 2; 0,01 no
    /// grupamento de 100 para 1; 1,1 na bonificação de 10%.
    Split {
        multiplier: Decimal,
        source: StockSource,
    },
    /// Provento em dinheiro, bruto, por ação na data com.
    Cash {
        amount: Decimal,
        source: EventSource,
    },
    /// Evento em ações que o Prumo não ajusta (cisão, incorporação,
    /// resgate...).
    Other,
}

/// Um evento pela data com: quem tinha a ação nesse dia leva; o efeito entra
/// no primeiro pregão do papel depois dela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceEvent {
    pub record_date: Date,
    pub label: String,
    pub kind: PriceEventKind,
}

/// O evento em ações da B3: o multiplicador da bonificação, do desdobramento
/// e do grupamento; outro rótulo (ou fator inválido) é um evento que o Prumo
/// não ajusta.
pub fn stock_event(event: &StockAnnouncement) -> PriceEvent {
    PriceEvent {
        record_date: event.record_date,
        label: event.label.clone(),
        kind: stock_multiplier(event).map_or(PriceEventKind::Other, |multiplier| {
            PriceEventKind::Split {
                multiplier,
                source: StockSource::B3,
            }
        }),
    }
}

/// Um provento do Yahoo (data ex, valor na base de ações do dia em que foi
/// baixado, `fetched_on`) como evento pela data com (o dia antes da data ex,
/// que basta para a conta: o efeito entra no primeiro pregão depois dela) e
/// por ação da época: multiplicado pelos desdobramentos e grupamentos entre a
/// data e o dia baixado, que o Yahoo já descontou.
pub fn yahoo_event(
    ex_date: Date,
    amount: Decimal,
    fetched_on: Date,
    splits: &[PriceEvent],
) -> Option<PriceEvent> {
    let record_date = ex_date.previous_day()?;
    let after: Decimal = splits
        .iter()
        .filter(|e| e.record_date >= record_date && e.record_date < fetched_on)
        .filter_map(split_multiplier)
        .product();
    Some(PriceEvent {
        record_date,
        label: "YAHOO".to_owned(),
        kind: PriceEventKind::Cash {
            amount: amount * after,
            source: EventSource::Yahoo,
        },
    })
}

/// Um pregão do papel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Bar {
    pub date: Date,
    pub symbol: String,
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub average: Decimal,
    pub close: Decimal,
    /// O fechamento cru, por ação da época (igual a `close` sem ajuste).
    pub raw_close: Decimal,
    /// Quanto o preço cru foi multiplicado (1 sem ajuste).
    pub factor: Decimal,
    pub trades: i32,
    pub quantity: i64,
    /// O volume financeiro, em reais.
    pub traded_value: Decimal,
    pub quote_factor: i32,
}

/// O que deixa a série ajustada incerta numa data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueKind {
    /// O preço dobrou ou mais ([`JUMP_UP`]) ou caiu 44% ou mais
    /// ([`JUMP_DOWN`]) entre dois pregões, e nenhum evento conhecido explica:
    /// desdobramento, bonificação ou grupamento que a B3 não lista, ou
    /// movimento forte de verdade. O Prumo não sabe qual: a janela que passa
    /// por aqui fica incerta.
    UnexplainedJump,
    /// Um fechamento num trecho curto que salta para longe e volta ao nível
    /// de antes (`price_check::bad_closes`): fica fora da série ajustada.
    SuspectClose,
    /// Evento em ações que o Prumo não ajusta (cisão, incorporação...).
    UnadjustedEvent,
    /// Evento em ações que o Yahoo lista, a B3 não, e o preço não confirma
    /// ([`confirm_yahoo_splits`]): fica fora do ajuste, e a janela que passa
    /// por aqui fica incerta (o Prumo não sabe se houve o evento).
    UnconfirmedEvent,
}

/// Um ponto de atenção da série.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub date: Date,
    pub kind: IssueKind,
    /// O pregão anterior do papel (o salto é entre ele e `date`).
    pub previous: Option<Date>,
    /// A razão entre os dois fechamentos, já com os eventos conhecidos.
    pub ratio: Option<Decimal>,
    /// O rótulo do evento, como a B3 escreve (`YAHOO <fator>` no evento do
    /// Yahoo).
    pub label: Option<String>,
}

/// Um evento em ações que o ajuste usou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppliedEvent {
    /// O pregão em que o evento entra no preço (o primeiro depois da data
    /// com).
    pub date: Date,
    pub record_date: Date,
    /// Quantas ações uma ação virou.
    pub multiplier: Decimal,
    pub source: StockSource,
    pub label: String,
}

/// O quanto se pode confiar no ajuste da série.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Coverage {
    pub first_date: Option<Date>,
    pub last_date: Option<Date>,
    /// Desde que data com os eventos em ações vêm de uma lista da B3
    /// (`None`: nenhuma lista; só a detecção de saltos).
    pub splits_from: Option<Date>,
    /// Desde que data com os proventos em dinheiro são conhecidos (`None`:
    /// desconhecidos; o retorno total não é confiável em janela nenhuma).
    pub dividends_from: Option<Date>,
    /// Até que dia os proventos são conhecidos, quando a lista para antes de
    /// hoje (o histórico do Yahoo guardado sem leitura da B3 depois).
    pub dividends_until: Option<Date>,
    /// Os pontos de atenção, por data.
    pub issues: Vec<Issue>,
    /// Os eventos em ações que o ajuste usou na janela, com a fonte de cada
    /// um (`b3` ou `yahoo`).
    pub stock_events: Vec<AppliedEvent>,
    /// O dia em que os desdobramentos do Yahoo do papel foram conferidos
    /// (`None`: não foram; o papel fora da bolsa, que o Yahoo não lista, fica
    /// só com a B3).
    pub yahoo_checked_on: Option<Date>,
}

impl Coverage {
    /// Se a janela `(from, to]` passa por um ponto que quebra o ajuste.
    fn broken_between(&self, from: Date, to: Date) -> bool {
        self.issues
            .iter()
            .any(|i| i.kind != IssueKind::SuspectClose && i.date > from && i.date <= to)
    }

    /// Se o ajuste `adjust` de `from` a `to` é confiável: sem salto
    /// inexplicado nem evento não ajustado dentro dela e, no retorno total,
    /// com os proventos conhecidos desde `from`. O preço cru sempre é.
    pub fn reliable(&self, adjust: Adjust, from: Date, to: Date) -> bool {
        match adjust {
            Adjust::None => true,
            Adjust::Splits => !self.broken_between(from, to),
            Adjust::TotalReturn => {
                !self.broken_between(from, to)
                    && self.dividends_from.is_some_and(|d| d <= from)
                    && self.dividends_until.is_none_or(|d| to <= d)
            }
        }
    }

    /// O primeiro pregão a partir do qual o ajuste vale até o fim da série
    /// (`None`: em nenhum trecho, ou série vazia).
    pub fn reliable_from(&self, adjust: Adjust) -> Option<Date> {
        let first = self.first_date?;
        let after_issues = self
            .issues
            .iter()
            .filter(|i| i.kind != IssueKind::SuspectClose)
            .map(|i| i.date)
            .max()
            .map_or(first, |d| d.max(first));
        match adjust {
            Adjust::None => Some(first),
            Adjust::Splits => Some(after_issues),
            Adjust::TotalReturn => {
                let dividends = self.dividends_from?;
                let last = self.last_date?;
                if self.dividends_until.is_some_and(|until| until < last) {
                    return None;
                }
                Some(after_issues.max(dividends))
            }
        }
    }
}

/// A série crua de um papel, em ordem de data, e os eventos conhecidos dele.
#[derive(Debug, Clone, Copy)]
pub struct SeriesInput<'a> {
    pub bars: &'a [Bar],
    pub events: &'a [PriceEvent],
    pub splits_from: Option<Date>,
    pub dividends_from: Option<Date>,
    pub dividends_until: Option<Date>,
    /// Os desdobramentos que o Yahoo lista para o papel, a conferir
    /// ([`confirm_yahoo_splits`]).
    pub yahoo_splits: &'a [YahooSplit],
    pub yahoo_checked_on: Option<Date>,
}

/// Um desdobramento do Yahoo: a data ex e o fator (ações novas por ação
/// velha: 8 no desdobramento de 1 para 8, 0,1 no grupamento de 10 para 1,
/// 1,05 na bonificação de 5%).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YahooSplit {
    pub ex_date: Date,
    pub factor: Decimal,
}

/// Quantos dias corridos para cada lado da data com de um evento em ações da
/// B3 contam como o mesmo evento: o do Yahoo nessa distância fica de fora (a
/// B3 vence). Para o mesmo evento, a data ex do Yahoo é o pregão seguinte à
/// data com da B3 (um a quatro dias); a folga cobre uma semana de pregões e
/// um feriado de data trocada. Pelo calendário, não pelos pregões do papel:
/// a decisão não muda com a janela pedida (o evento da B3 logo fora dela
/// conta igual).
pub const SAME_EVENT_DAYS: i64 = 10;

/// Quanto o pregão do evento, já ajustado pelo fator do Yahoo, pode andar e
/// ainda confirmar o evento, como razão: menos de 1,25 para cima ou para
/// baixo (alta de menos de 25%, queda de menos de 20%; `ln 1,25` = 0,223).
/// É o pregão comum mais o provento que às vezes sai no mesmo dia, e fica
/// abaixo da distância entre os fatores vizinhos que o Yahoo pode trocar (1
/// para 3 e 1 para 4 distam `4/3`; 1 para 2 e 2 para 3, também). O limite é
/// aberto: o passo cru redondo que dá 1,25 ou 0,8 com o fator do Yahoo
/// (preço de centavos, ou um 1 para 4 num pregão de 0,2, que o 1 para 5
/// explica sem movimento) não confirma. Além disso, o pregão tem de andar
/// para o lado do evento, pelo menos metade dele (o ajustado mais perto de 1
/// que o cru): a bonificação de 10% num pregão parado não se confirma. A
/// conferência com os papéis listados (docs/mercado.md § A conferência):
/// os 503 confirmados andaram, ajustados, até 0,213 em `|ln|` (p99 0,174);
/// os recusados mais perto do limite estavam nele ou além (0,2231 em
/// diante).
pub const CONFIRM_LIMIT: Decimal = Decimal::from_parts(125, 0, 0, false, 2);

/// A distância de uma razão a 1, como razão de 1 para cima: 0,8 e 1,25
/// distam igual (1,25). `None`: razão que não é positiva.
fn spread(ratio: Decimal) -> Option<Decimal> {
    if ratio <= Decimal::ZERO {
        None
    } else if ratio >= Decimal::ONE {
        Some(ratio)
    } else {
        Decimal::ONE.checked_div(ratio)
    }
}

/// Se o degrau cru `step` (fechamento do pregão ex ÷ o anterior) confirma o
/// evento de fator `factor`: ajustado, o passo fica a menos de
/// [`CONFIRM_LIMIT`] de 1 e mais perto de 1 que o cru. Conta exata, em
/// `Decimal`.
fn price_confirms(factor: Decimal, step: Decimal) -> bool {
    let adjusted = factor.checked_mul(step).and_then(spread);
    match (adjusted, spread(step)) {
        (Some(adjusted), Some(raw)) => adjusted < CONFIRM_LIMIT && adjusted < raw,
        _ => false,
    }
}

/// O que a conferência dos eventos do Yahoo decidiu: os que entram no ajuste
/// e os pontos de atenção dos que o preço não confirmou.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfirmedSplits {
    pub events: Vec<PriceEvent>,
    pub issues: Vec<Issue>,
    /// O pregão e o fator de cada um que o preço não confirmou (os mesmos de
    /// `issues`).
    pub denied: Vec<(Date, Decimal)>,
}

fn yahoo_label(factor: Decimal) -> String {
    format!("YAHOO {}", factor.normalize())
}

/// Os eventos do Yahoo que entram no ajuste. Cada um cai no primeiro pregão
/// do papel na data ex ou depois; fica de fora o que está a até
/// [`SAME_EVENT_DAYS`] dias de um evento em ações da B3 (a B3 vence)
/// e o que o degrau do preço não confirma ([`CONFIRM_LIMIT`]), que vira
/// ponto de atenção. Dois do Yahoo no mesmo pregão contam como um (o produto
/// dos fatores). `bars` em ordem de data, com o fechamento cru.
pub fn confirm_yahoo_splits(
    bars: &[Bar],
    events: &[PriceEvent],
    yahoo: &[YahooSplit],
) -> ConfirmedSplits {
    let closes: Vec<(Date, Decimal)> = bars.iter().map(|b| (b.date, b.close)).collect();
    confirm_by_closes(&closes, events, yahoo)
}

/// [`confirm_yahoo_splits`] só com a data e o fechamento cru de cada pregão.
fn confirm_by_closes(
    closes: &[(Date, Decimal)],
    events: &[PriceEvent],
    yahoo: &[YahooSplit],
) -> ConfirmedSplits {
    let b3_dates: Vec<Date> = events
        .iter()
        .filter(|e| !matches!(e.kind, PriceEventKind::Cash { .. }))
        .map(|e| e.record_date)
        .collect();
    let mut by_session: std::collections::BTreeMap<usize, Decimal> =
        std::collections::BTreeMap::new();
    for split in yahoo.iter().filter(|s| s.factor > Decimal::ZERO) {
        let at = closes.partition_point(|(date, _)| *date < split.ex_date);
        let near_b3 = b3_dates
            .iter()
            .any(|&d| (split.ex_date - d).whole_days().abs() <= SAME_EVENT_DAYS);
        if at > 0 && at < closes.len() && !near_b3 {
            *by_session.entry(at).or_insert(Decimal::ONE) *= split.factor;
        }
    }
    let mut out = ConfirmedSplits::default();
    for (at, factor) in by_session.into_iter().filter(|(_, f)| *f != Decimal::ONE) {
        let ((before, base), (after, close)) = (closes[at - 1], closes[at]);
        let step = close / base;
        if price_confirms(factor, step) {
            out.events.push(PriceEvent {
                record_date: before,
                label: yahoo_label(factor),
                kind: PriceEventKind::Split {
                    multiplier: factor,
                    source: StockSource::Yahoo,
                },
            });
        } else {
            out.denied.push((after, factor));
            out.issues.push(Issue {
                date: after,
                kind: IssueKind::UnconfirmedEvent,
                previous: Some(before),
                ratio: Some(step.round_dp(6)),
                label: Some(yahoo_label(factor)),
            });
        }
    }
    out
}

/// A série ajustada e a cobertura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adjusted {
    pub bars: Vec<Bar>,
    pub coverage: Coverage,
}

/// Casas dos níveis encadeados (a precisão do `Decimal` vai a 28 dígitos).
const LEVEL_PLACES: u32 = 18;
/// Casas dos preços ajustados.
const PRICE_PLACES: u32 = 8;

/// O passo que sobe até aqui sem evento é salto: o grupamento de 2 para 1 ou
/// mais.
pub const JUMP_UP: f64 = 2.0;
/// O passo que desce até aqui sem evento é salto: o desdobramento de 1 para
/// 2 (ou a bonificação de 100%) mesmo num pregão de alta de até 12%. A
/// conferência achou a bonificação de 100% da WEG em 2015, fora da lista da
/// B3, num passo de 0,508 (docs/mercado.md § A conferência).
pub const JUMP_DOWN: f64 = 0.56;

fn far(ratio: Decimal) -> bool {
    ratio
        .to_f64()
        .is_some_and(|r| r >= JUMP_UP || r <= JUMP_DOWN)
}

/// Os eventos de um passo de `previous` a `date`: data com em
/// `[previous, date)`.
fn step_events(
    events: &[PriceEvent],
    previous: Date,
    date: Date,
) -> impl Iterator<Item = &PriceEvent> {
    events
        .iter()
        .filter(move |e| e.record_date >= previous && e.record_date < date)
}

fn split_multiplier(event: &PriceEvent) -> Option<Decimal> {
    match event.kind {
        PriceEventKind::Split { multiplier, .. } => Some(multiplier),
        _ => None,
    }
}

/// O que um passo de `previous` a `date` traz: quantas ações uma ação vira,
/// o dinheiro por ação de `previous` (o provento com data com depois de um
/// desdobramento no mesmo passo é por ação nova: multiplicado por ele; o da
/// mesma data com é por ação velha, como em `shares_after`) e os eventos não
/// ajustados.
struct Step<'a> {
    multiplier: Decimal,
    cash: Decimal,
    splits: Vec<&'a PriceEvent>,
    unadjusted: Vec<&'a PriceEvent>,
}

fn step<'a>(events: &'a [PriceEvent], previous: Date, date: Date) -> Step<'a> {
    let inside: Vec<&PriceEvent> = step_events(events, previous, date).collect();
    let multiplier: Decimal = inside.iter().filter_map(|e| split_multiplier(e)).product();
    let cash = inside
        .iter()
        .filter_map(|e| match e.kind {
            PriceEventKind::Cash { amount, .. } => {
                let before: Decimal = inside
                    .iter()
                    .filter(|s| s.record_date < e.record_date)
                    .filter_map(|s| split_multiplier(s))
                    .product();
                Some(amount * before)
            }
            _ => None,
        })
        .sum();
    let splits = inside
        .iter()
        .copied()
        .filter(|e| split_multiplier(e).is_some())
        .collect();
    let unadjusted = inside
        .into_iter()
        .filter(|e| e.kind == PriceEventKind::Other)
        .collect();
    Step {
        multiplier,
        cash,
        splits,
        unadjusted,
    }
}

/// O que o ajuste sabe do passo que chega a um pregão do papel, para quem
/// anda a série por conta própria (`domain::movement`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionStep {
    /// Quantas ações uma ação do pregão anterior virou, e o rótulo do evento
    /// que fez isso (o primeiro, se houver mais de um).
    pub multiplier: Decimal,
    pub label: Option<String>,
    /// Os proventos em dinheiro do passo, por ação do pregão anterior.
    pub cash: Decimal,
    /// Evento em ações que o Prumo não ajusta (cisão, incorporação...).
    pub unadjusted: bool,
    /// O fator do evento que o Yahoo lista e o preço não confirma: fica fora
    /// do ajuste.
    pub denied: Option<Decimal>,
}

/// O passo que chega a cada pregão de `closes` (em ordem de data, com o
/// fechamento cru), pelas mesmas regras de [`adjust_series`]: o retorno total
/// do passo é `(multiplier × fechamento + cash) ÷ fechamento anterior`. O
/// primeiro não tem passo: sai neutro.
pub fn session_steps(
    closes: &[(Date, Decimal)],
    events: &[PriceEvent],
    yahoo: &[YahooSplit],
) -> Vec<SessionStep> {
    let confirmed = confirm_by_closes(closes, events, yahoo);
    let mut all: Vec<PriceEvent> = events.to_vec();
    all.extend(confirmed.events);
    all.sort_by_key(|e| e.record_date);
    let mut previous: Option<Date> = None;
    closes
        .iter()
        .map(|&(date, _)| {
            // Sem pregão anterior, nenhum evento cai entre os dois.
            let from = previous.replace(date).unwrap_or(date);
            let step = step(&all, from, date);
            SessionStep {
                multiplier: step.multiplier,
                label: step.splits.first().map(|e| e.label.clone()),
                cash: step.cash,
                unadjusted: !step.unadjusted.is_empty(),
                denied: confirmed
                    .denied
                    .iter()
                    .find(|(at, _)| *at == date)
                    .map(|(_, factor)| *factor),
            }
        })
        .collect()
}

/// Os fechamentos na base de ações do último pregão (cada um dividido pelos
/// desdobramentos com data com nele ou depois, antes do último), para achar
/// os fechamentos suspeitos sem confundir com desdobramento.
fn split_adjusted_closes(bars: &[Bar], events: &[PriceEvent]) -> Vec<(Date, Decimal)> {
    let Some(last) = bars.last().map(|b| b.date) else {
        return Vec::new();
    };
    bars.iter()
        .map(|bar| {
            let after: Decimal = events
                .iter()
                .filter(|e| e.record_date >= bar.date && e.record_date < last)
                .filter_map(split_multiplier)
                .product();
            let close = if after > Decimal::ZERO {
                bar.close / after
            } else {
                bar.close
            };
            (bar.date, close)
        })
        .collect()
}

/// Os níveis encadeados de cada pregão bom: (data, nível só com
/// desdobramentos, nível de retorno total).
type Levels = Vec<(Date, Decimal, Decimal)>;

/// Anda os pregões bons (sem os suspeitos), encadeando os níveis e anotando
/// os saltos que os eventos conhecidos não explicam e os eventos não
/// ajustados.
/// O que a caminhada anota: os pontos de atenção e os eventos em ações usados.
#[derive(Default)]
struct Notes {
    issues: Vec<Issue>,
    applied: Vec<AppliedEvent>,
}

impl Notes {
    /// Os eventos em ações do passo que termina no pregão `date`.
    fn note_step(&mut self, step: &Step<'_>, before: Date, date: Date) {
        for event in &step.unadjusted {
            self.issues.push(Issue {
                date,
                kind: IssueKind::UnadjustedEvent,
                previous: Some(before),
                ratio: None,
                label: Some(event.label.clone()),
            });
        }
        for event in &step.splits {
            if let PriceEventKind::Split { multiplier, source } = event.kind {
                self.applied.push(AppliedEvent {
                    date,
                    record_date: event.record_date,
                    multiplier,
                    source,
                    label: event.label.clone(),
                });
            }
        }
    }
}

fn walk(
    bars: &[Bar],
    events: &[PriceEvent],
    suspect: &BTreeSet<Date>,
    notes: &mut Notes,
) -> Levels {
    let mut levels: Levels = Vec::with_capacity(bars.len());
    let mut previous: Option<(Date, Decimal)> = None;
    let (mut split_level, mut total_level) = (Decimal::ONE, Decimal::ONE);
    for bar in bars.iter().filter(|b| !suspect.contains(&b.date)) {
        if let Some((before, price)) = previous {
            let step = step(events, before, bar.date);
            notes.note_step(&step, before, bar.date);
            let moved = step.multiplier * bar.close;
            let total_ratio = ((moved + step.cash) / price).round_dp(LEVEL_PLACES);
            if far(total_ratio) {
                notes.issues.push(Issue {
                    date: bar.date,
                    kind: IssueKind::UnexplainedJump,
                    previous: Some(before),
                    ratio: Some(total_ratio.round_dp(6)),
                    label: None,
                });
            }
            split_level = (split_level * moved / price).round_dp(LEVEL_PLACES);
            total_level = (total_level * total_ratio).round_dp(LEVEL_PLACES);
        }
        levels.push((bar.date, split_level, total_level));
        previous = Some((bar.date, bar.close));
    }
    levels
}

/// A barra com os preços multiplicados por `factor`.
fn scaled(bar: &Bar, factor: Decimal) -> Bar {
    let at = |price: Decimal| (price * factor).round_dp(PRICE_PLACES);
    Bar {
        open: at(bar.open),
        high: at(bar.high),
        low: at(bar.low),
        average: at(bar.average),
        close: at(bar.close),
        factor: factor.round_dp(12),
        ..bar.clone()
    }
}

/// A série no ajuste pedido e a cobertura. O nível de cada pregão vem do
/// anterior: `(M × fechamento + D) ÷ fechamento anterior`, com `M` as ações
/// em que uma ação virou e `D` o dinheiro por ação do passo (`D` = 0 só com
/// desdobramento). A série ajustada é ancorada no último pregão (o ajustado
/// dele é o cru), como a do Yahoo; um retorno entre duas datas sai igual em
/// qualquer âncora. Sem ajuste, a série vem inteira (com os suspeitos); com
/// ajuste, sem os fechamentos suspeitos.
pub fn adjust_series(input: &SeriesInput<'_>, adjust: Adjust) -> Adjusted {
    let yahoo = confirm_yahoo_splits(input.bars, input.events, input.yahoo_splits);
    let mut events: Vec<PriceEvent> = input.events.to_vec();
    events.extend(yahoo.events);
    events.sort_by_key(|e| e.record_date);
    let mut notes = Notes {
        issues: yahoo.issues,
        ..Notes::default()
    };
    let suspect: BTreeSet<Date> = bad_closes(&split_adjusted_closes(input.bars, &events), &[])
        .into_iter()
        .collect();
    for date in &suspect {
        notes.issues.push(Issue {
            date: *date,
            kind: IssueKind::SuspectClose,
            previous: None,
            ratio: None,
            label: None,
        });
    }
    let levels = walk(input.bars, &events, &suspect, &mut notes);
    let Notes {
        mut issues,
        applied,
    } = notes;
    issues.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.label.cmp(&b.label)));
    let coverage = Coverage {
        first_date: input.bars.first().map(|b| b.date),
        last_date: input.bars.last().map(|b| b.date),
        splits_from: input.splits_from,
        dividends_from: input.dividends_from,
        dividends_until: input.dividends_until,
        issues,
        stock_events: applied,
        yahoo_checked_on: input.yahoo_checked_on,
    };
    let bars = match (adjust, levels.last()) {
        (Adjust::None, _) | (_, None) => input.bars.to_vec(),
        (_, Some(&(_, split_last, total_last))) => {
            let anchor = input
                .bars
                .iter()
                .rev()
                .find(|b| !suspect.contains(&b.date))
                .map_or(Decimal::ONE, |b| b.close);
            input
                .bars
                .iter()
                .filter(|b| !suspect.contains(&b.date))
                .zip(levels.iter())
                .map(|(bar, &(_, split, total))| {
                    let level = if adjust == Adjust::Splits {
                        split / split_last
                    } else {
                        total / total_last
                    };
                    scaled(bar, anchor * level / bar.close)
                })
                .collect()
        }
    };
    Adjusted { bars, coverage }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;
    use time::Duration;

    /// Uma linha de 245 posições no formato da COTAHIST (papel inventado).
    fn line(
        bdi: &str,
        symbol: &str,
        market: &str,
        code: &str,
        close_cents: i64,
        factor: i32,
    ) -> Vec<u8> {
        let mut s = format!(
            "0119950102{bdi}{symbol:<12}{market}{:<12}{:<10}   R$  ",
            "FICTICIA", "PN *"
        );
        for price in [
            close_cents - 10,
            close_cents + 20,
            close_cents - 30,
            close_cents + 5,
            close_cents,
        ] {
            s.push_str(&format!("{price:013}"));
        }
        s.push_str(&format!("{:013}{:013}", 0, 0));
        s.push_str(&format!("{:05}{:018}{:018}", 12, 3000, 456_789));
        s.push_str(&format!(
            "{:013}0{}{factor:07}{:013}{code:<12}100",
            0, "99991231", 0
        ));
        assert_eq!(s.len(), 245);
        s.into_bytes()
    }

    #[test]
    fn the_line_gives_the_price_per_share_with_the_quote_factor() {
        let row = parse_history_line(&line("02", "PET 4", "010", "BRPETRACNPR6", 10500, 1000))
            .unwrap()
            .unwrap();
        assert_eq!(row.close, dec!(0.105));
        assert_eq!(row.open, dec!(0.1049));
        assert_eq!(row.high, dec!(0.1052));
        assert_eq!(row.low, dec!(0.1047));
        assert_eq!(row.average, dec!(0.10505));
        assert_eq!(row.quote_factor, 1000);
        assert_eq!(row.symbol, "PET 4");
        assert_eq!(row.issuer, "PETR");
        assert_eq!(row.kind, HistoryKind::Stock);
        assert_eq!(row.date, date!(1995 - 01 - 02));
        assert_eq!(
            (row.trades, row.quantity, row.traded_cents),
            (12, 3000, 456_789)
        );
        assert_eq!(row.specification, "PN *");
        // Fator 1: o preço publicado já é por ação.
        let one = parse_history_line(&line("02", "PETR4", "010", "BRPETRACNPR6", 4709, 1))
            .unwrap()
            .unwrap();
        assert_eq!(one.close, dec!(47.09));
        // O código antigo de 1995 entra, com o emissor das 4 primeiras letras.
        let old = parse_history_line(&line("02", "PET 4", "010", "PETRACPN", 10500, 1000))
            .unwrap()
            .unwrap();
        assert_eq!(
            (old.isin.as_str(), old.issuer.as_str()),
            ("PETRACPN", "PETR")
        );
    }

    #[test]
    fn the_filter_keeps_the_spot_market_and_drops_the_rest() {
        // Fracionário, opção, direito: fora.
        for (bdi, market, code) in [
            ("96", "020", "BRPETRACNPR6"),
            ("78", "070", "BRPETRACNPR6"),
            ("10", "010", "BRAZULD01PR9"),
            ("22", "010", "BRAMERN01OR0"),
            ("02", "010", "BRIBOVINDM18"),
            ("58", "010", "BRCTBACPA001"),
            ("14", "010", "BRMMXMTRV001"),
            ("14", "010", "BRPLIMDBP001"),
            ("02", "010", "BRRCTBCSA001"),
            ("12", "010", "BRBCFFD01001"),
            ("02", "010", "BBRADRON"),
            ("10", "010", "PSIADRPN"),
        ] {
            assert_eq!(
                history_kind(bdi, market, code),
                None,
                "{bdi} {market} {code}"
            );
        }
        let cases = [
            ("02", "BRPETRACNPR6", HistoryKind::Stock),
            ("08", "BRAMERACNOR6", HistoryKind::Stock),
            ("58", "BRAZULACNPR4", HistoryKind::Stock),
            ("02", "BRGOLLA01PR5", HistoryKind::Stock),
            ("02", "BRTAEECDAM10", HistoryKind::Unit),
            ("02", "BRBPACUNT006", HistoryKind::Unit),
            ("12", "BRHGLGCTF004", HistoryKind::Fii),
            ("13", "BRAAGRCTF017", HistoryKind::Fiagro),
            ("14", "BRBOVACTF003", HistoryKind::Etf),
            ("34", "BRAAPLBDR004", HistoryKind::Bdr),
            ("35", "BRPPLAUNT007", HistoryKind::Bdr),
            ("36", "BRBIVBBDR004", HistoryKind::Bdr),
            ("02", "PETRACPN", HistoryKind::Stock),
            ("02", "BRGEACPNF", HistoryKind::Stock),
            ("06", "HEBBS1PN", HistoryKind::Stock),
            ("14", "YPFFACDA", HistoryKind::Unit),
            ("14", "NCGRCIPN", HistoryKind::Etf),
            ("61", "BRBSCTACNPA1", HistoryKind::Stock),
            ("02", "BREMBRARNPB1", HistoryKind::Stock),
            ("02", "BRAAPLBDR004", HistoryKind::Bdr),
            ("14", "BRTEFCBDR001", HistoryKind::Bdr),
            ("14", "BRUBBRCDA001", HistoryKind::Unit),
            ("02", "BRFAMBCTF001", HistoryKind::Fii),
            ("58", "BRHSRECTF001", HistoryKind::Fii),
            ("08", "BRRNEWCDA001", HistoryKind::Unit),
        ];
        for (bdi, code, kind) in cases {
            assert_eq!(history_kind(bdi, "010", code), Some(kind), "{bdi} {code}");
            assert_eq!(HistoryKind::parse(kind.as_str()), Some(kind));
        }
        assert!(HistoryKind::Unit.is_company() && !HistoryKind::Fii.is_company());
        assert_eq!(HistoryKind::parse("x"), None);
        // Sem fechamento: fora; linha curta: ilegível.
        assert_eq!(
            parse_history_line(&line("02", "PETR4", "010", "BRPETRACNPR6", 0, 1)).unwrap(),
            None
        );
        assert_eq!(parse_history_line(b"01curta"), Err(BadLine));
        let mut bad = line("02", "PETR4", "010", "BRPETRACNPR6", 100, 1);
        bad[150] = b'X';
        assert_eq!(parse_history_line(&bad), Err(BadLine));
        let zero = line("02", "PETR4", "010", "BRPETRACNPR6", 100, 0);
        assert_eq!(parse_history_line(&zero), Err(BadLine));
    }

    #[test]
    fn header_trailer_and_odd_factors() {
        assert_eq!(header_year(b"00COTAHIST.1995BOVESPA 19991210"), Some(1995));
        assert_eq!(header_year(b"01COTAHIST.1995"), None);
        assert_eq!(
            trailer_count(b"99COTAHIST.2025BOVESPA 2025123000003174698    "),
            Some(3_174_698)
        );
        assert_eq!(trailer_count(b"00COTAHIST"), None);
        assert!(trailer_matches(104_793, 104_791));
        assert!(trailer_matches(3_174_698, 3_174_698));
        assert!(!trailer_matches(10, 7));
        assert_eq!(per_share(12_345, 1), dec!(123.45));
        assert_eq!(per_share(12_345, 100), dec!(1.2345));
        assert_eq!(per_share(300, 3), dec!(1));
    }

    #[test]
    fn the_daily_file_keeps_only_its_own_day() {
        let mut text = b"00COTAHIST.1995BOVESPA 19950102\r\n".to_vec();
        text.extend(line("02", "PETR4", "010", "BRPETRACNPR6", 100, 1));
        text.extend(b"\r\n");
        text.extend(line("78", "PETRA1", "070", "BRPETRACNPR6", 100, 1));
        text.extend(b"\r\n99COTAHIST\r\n");
        let rows = parse_history_text(&text, date!(1995 - 01 - 02)).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(parse_history_text(&text, date!(1995 - 01 - 03)).is_err());
        assert!(parse_history_text(b"01curto", date!(1995 - 01 - 03)).is_err());
        assert!(year_complete(2025, date!(2026 - 01 - 08)));
        assert!(!year_complete(2025, date!(2026 - 01 - 07)));
    }

    #[test]
    fn the_type_of_the_paper_follows_the_isin() {
        assert_eq!(type_stock_of("BRPETRACNOR9").as_deref(), Some("ON"));
        assert_eq!(type_stock_of("BRPETRACNPR6").as_deref(), Some("PN"));
        assert_eq!(type_stock_of("BRVALEACNPA3").as_deref(), Some("PNA"));
        assert_eq!(type_stock_of("BRELETACNPB7").as_deref(), Some("PNB"));
        assert_eq!(type_stock_of("BRTAEECDAM10").as_deref(), Some("UNT"));
        assert_eq!(type_stock_of("BRBPACUNT006").as_deref(), Some("UNT"));
        assert_eq!(type_stock_of("BRHGLGCTF004"), None);
        assert_eq!(type_stock_of("BRGOLLA01PR5"), None);
        assert_eq!(type_stock_of("BRXXXXACNZZ1"), None);
        assert_eq!(type_stock_of("PETRACPN").as_deref(), Some("PN"));
        assert_eq!(type_stock_of("ACESACON").as_deref(), Some("ON"));
        assert_eq!(type_stock_of("NCGRCIPN"), None);
        assert_eq!(issuer_of("BRPETRACNPR6"), Some("PETR"));
        assert_eq!(issuer_of("PETRACPN"), Some("PETR"));
        assert_eq!(issuer_of("AB"), None);
    }

    fn bar(day: i64, close: Decimal) -> Bar {
        Bar {
            date: date!(2001 - 01 - 01) + Duration::days(day),
            symbol: "FICT4".into(),
            open: close,
            high: close,
            low: close,
            average: close,
            close,
            raw_close: close,
            factor: Decimal::ONE,
            trades: 1,
            quantity: 100,
            traded_value: dec!(1000),
            quote_factor: 1,
        }
    }

    fn day(n: i64) -> Date {
        date!(2001 - 01 - 01) + Duration::days(n)
    }

    fn split(record: i64, multiplier: Decimal) -> PriceEvent {
        PriceEvent {
            record_date: day(record),
            label: "DESDOBRAMENTO".into(),
            kind: PriceEventKind::Split {
                multiplier,
                source: StockSource::B3,
            },
        }
    }

    fn cash(record: i64, amount: Decimal) -> PriceEvent {
        PriceEvent {
            record_date: day(record),
            label: "DIVIDENDO".into(),
            kind: PriceEventKind::Cash {
                amount,
                source: EventSource::B3History,
            },
        }
    }

    fn input<'a>(bars: &'a [Bar], events: &'a [PriceEvent]) -> SeriesInput<'a> {
        SeriesInput {
            bars,
            events,
            splits_from: Some(day(0)),
            dividends_from: Some(day(0)),
            dividends_until: None,
            yahoo_splits: &[],
            yahoo_checked_on: None,
        }
    }

    #[test]
    fn a_known_split_disappears_from_the_adjusted_series() {
        // 100 → desdobramento de 1 para 2 (data com no dia 1) → 49.
        let bars = [
            bar(0, dec!(100)),
            bar(1, dec!(100)),
            bar(2, dec!(49)),
            bar(3, dec!(52)),
        ];
        let events = [split(1, dec!(2))];
        let out = adjust_series(&input(&bars, &events), Adjust::Splits);
        let closes: Vec<Decimal> = out.bars.iter().map(|b| b.close).collect();
        assert_eq!(closes, vec![dec!(50), dec!(50), dec!(49), dec!(52)]);
        assert_eq!(out.bars[0].factor, dec!(0.5));
        assert_eq!(out.bars[0].raw_close, dec!(100));
        assert_eq!(out.bars[0].high, dec!(50));
        assert!(out.coverage.issues.is_empty());
        assert!(out.coverage.reliable(Adjust::Splits, day(0), day(3)));
        // Sem o evento, o salto fica marcado e a janela que passa por ele é
        // incerta; a que não passa, não.
        let unknown = adjust_series(&input(&bars, &[]), Adjust::Splits);
        assert_eq!(unknown.coverage.issues.len(), 1);
        let jump = &unknown.coverage.issues[0];
        assert_eq!(
            (jump.kind, jump.date, jump.previous),
            (IssueKind::UnexplainedJump, day(2), Some(day(1)))
        );
        assert_eq!(jump.ratio, Some(dec!(0.49)));
        assert!(!unknown.coverage.reliable(Adjust::Splits, day(0), day(3)));
        assert!(unknown.coverage.reliable(Adjust::Splits, day(2), day(3)));
        assert!(unknown.coverage.reliable(Adjust::None, day(0), day(3)));
        assert_eq!(unknown.coverage.reliable_from(Adjust::Splits), Some(day(2)));
        // Sem ajuste, a série crua.
        let raw = adjust_series(&input(&bars, &events), Adjust::None);
        assert_eq!(raw.bars, bars.to_vec());
        // O desdobramento de 1 para 2 num pregão de alta (100 → 54) também é
        // salto; a queda de 40% (100 → 60), não.
        for (close, jumps) in [(dec!(54), 1), (dec!(60), 0), (dec!(205), 1)] {
            let moved = [bar(0, dec!(100)), bar(1, close)];
            let out = adjust_series(&input(&moved, &[]), Adjust::Splits);
            assert_eq!(out.coverage.issues.len(), jumps, "{close}");
        }
    }

    fn yahoo(ex: i64, factor: Decimal) -> YahooSplit {
        YahooSplit {
            ex_date: day(ex),
            factor,
        }
    }

    #[test]
    fn a_yahoo_split_the_price_confirms_fills_the_gap_of_the_b3() {
        // A B3 não lista o desdobramento de 1 para 8 (data ex no dia 2); o
        // Yahoo lista, e o preço cai de 80 para 10,5.
        let bars = [
            bar(0, dec!(80)),
            bar(1, dec!(80)),
            bar(2, dec!(10.5)),
            bar(3, dec!(10.5)),
        ];
        let splits = [yahoo(2, dec!(8))];
        let with = SeriesInput {
            yahoo_splits: &splits,
            yahoo_checked_on: Some(day(10)),
            ..input(&bars, &[])
        };
        let out = adjust_series(&with, Adjust::Splits);
        let closes: Vec<Decimal> = out.bars.iter().map(|b| b.close).collect();
        assert_eq!(closes, vec![dec!(10), dec!(10), dec!(10.5), dec!(10.5)]);
        assert!(out.coverage.issues.is_empty());
        assert!(out.coverage.reliable(Adjust::Splits, day(0), day(3)));
        assert_eq!(out.coverage.yahoo_checked_on, Some(day(10)));
        assert_eq!(
            out.coverage.stock_events,
            vec![AppliedEvent {
                date: day(2),
                record_date: day(1),
                multiplier: dec!(8),
                source: StockSource::Yahoo,
                label: "YAHOO 8".into(),
            }]
        );
        // Sem o Yahoo, o mesmo degrau é salto sem explicação.
        let without = adjust_series(&input(&bars, &[]), Adjust::Splits);
        assert_eq!(without.coverage.issues[0].kind, IssueKind::UnexplainedJump);
    }

    #[test]
    fn the_b3_wins_and_a_yahoo_split_the_price_denies_stays_out() {
        let closes = [100, 100]
            .into_iter()
            .chain(std::iter::repeat_n(50, 17))
            .chain([46]);
        let bars: Vec<Bar> = closes
            .enumerate()
            .map(|(i, c)| bar(i as i64, Decimal::from(c)))
            .collect();
        // A B3 tem o desdobramento (data com no dia 1, efeito no dia 2); o
        // Yahoo diz o mesmo três dias depois: fica de fora, sem marca.
        let b3 = [split(1, dec!(2))];
        let near = [yahoo(4, dec!(2))];
        let out = adjust_series(
            &SeriesInput {
                yahoo_splits: &near,
                ..input(&bars, &b3)
            },
            Adjust::Splits,
        );
        assert_eq!(out.coverage.stock_events.len(), 1);
        assert_eq!(out.coverage.stock_events[0].source, StockSource::B3);
        assert!(out.coverage.issues.is_empty());
        // Bonificação de 10% que o preço não mostra (o pregão parado no dia
        // 18): fora do ajuste, e a janela fica incerta. A de 10% com queda de
        // 8% (dia 19) entra.
        let small = [yahoo(18, dec!(1.1)), yahoo(19, dec!(1.1))];
        let out = adjust_series(
            &SeriesInput {
                yahoo_splits: &small,
                ..input(&bars, &b3)
            },
            Adjust::Splits,
        );
        let unconfirmed = &out.coverage.issues;
        assert_eq!(unconfirmed.len(), 1);
        assert_eq!(
            (
                unconfirmed[0].kind,
                unconfirmed[0].date,
                unconfirmed[0].ratio
            ),
            (IssueKind::UnconfirmedEvent, day(18), Some(dec!(1)))
        );
        assert_eq!(unconfirmed[0].label.as_deref(), Some("YAHOO 1.1"));
        assert!(!out.coverage.reliable(Adjust::Splits, day(0), day(19)));
        assert!(out.coverage.reliable(Adjust::Splits, day(18), day(19)));
        let sources: Vec<StockSource> =
            out.coverage.stock_events.iter().map(|e| e.source).collect();
        assert_eq!(sources, vec![StockSource::B3, StockSource::Yahoo]);
        // O fator errado (1 para 4 onde o preço caiu à metade) não se
        // confirma; nem o evento antes do primeiro pregão ou depois do último.
        let wrong = [yahoo(-3, dec!(2)), yahoo(2, dec!(4)), yahoo(30, dec!(2))];
        let out = confirm_yahoo_splits(&bars, &[], &wrong);
        assert!(out.events.is_empty());
        assert_eq!(out.issues.len(), 1);
        assert_eq!(out.issues[0].ratio, Some(dec!(0.5)));
        // A distância à B3 é pelo calendário, mesmo com o evento da B3 fora
        // da janela: a 6 dias do último pregão, é o mesmo evento; a 21, não.
        let last = [yahoo(19, dec!(1.1))];
        assert!(confirm_yahoo_splits(&bars, &[split(25, dec!(1.1))], &last)
            .events
            .is_empty());
        assert_eq!(
            confirm_yahoo_splits(&bars, &[split(40, dec!(1.1))], &last)
                .events
                .len(),
            1
        );
    }

    #[test]
    fn the_price_confirms_within_the_tolerance_and_in_the_direction() {
        assert!(price_confirms(dec!(2), dec!(0.5)));
        assert!(price_confirms(dec!(2), dec!(0.6)));
        assert!(!price_confirms(dec!(2), dec!(0.65)));
        assert!(price_confirms(dec!(0.1), dec!(10.2)));
        assert!(price_confirms(dec!(1.05), dec!(0.95)));
        assert!(!price_confirms(dec!(1.05), dec!(0.99)));
        assert!(!price_confirms(dec!(1.05), dec!(1.02)));
        assert!(!price_confirms(dec!(0), dec!(1)));
        assert!(!price_confirms(dec!(2), dec!(0)));
        // O limite é aberto: 0,8 e 1,25 redondos não confirmam.
        assert!(!price_confirms(dec!(4), dec!(0.2)));
        assert!(!price_confirms(dec!(0.01), dec!(80)));
        assert!(!price_confirms(dec!(0.8), dec!(1.5625)));
        assert!(price_confirms(dec!(4), dec!(0.21)));
        assert!(price_confirms(dec!(0.01), dec!(124)));
    }

    #[test]
    fn the_total_return_reinvests_the_dividend_at_the_ex_close() {
        // R$ 2 com data com no dia 1: sai do preço no dia 2 (98).
        let bars = [
            bar(0, dec!(100)),
            bar(1, dec!(100)),
            bar(2, dec!(98)),
            bar(3, dec!(99)),
        ];
        let events = [cash(1, dec!(2))];
        let out = adjust_series(&input(&bars, &events), Adjust::TotalReturn);
        // Do dia 1 ao 2 o retorno total é zero; do 0 ao 3, 99 × (100/98) / 100.
        assert_eq!(out.bars[1].close, out.bars[2].close);
        let total = out.bars[3].close / out.bars[0].close - Decimal::ONE;
        assert_eq!(total.round_dp(8), dec!(0.01020408));
        // Só por desdobramento, o provento não entra.
        let splits = adjust_series(&input(&bars, &events), Adjust::Splits);
        assert_eq!(splits.bars[0].close, dec!(100));
        // Sem os proventos conhecidos, o retorno total não é confiável.
        let unknown = SeriesInput {
            dividends_from: None,
            ..input(&bars, &events)
        };
        let out = adjust_series(&unknown, Adjust::TotalReturn);
        assert!(!out.coverage.reliable(Adjust::TotalReturn, day(0), day(3)));
        assert_eq!(out.coverage.reliable_from(Adjust::TotalReturn), None);
        let later = SeriesInput {
            dividends_from: Some(day(2)),
            ..input(&bars, &events)
        };
        let out = adjust_series(&later, Adjust::TotalReturn);
        assert!(!out.coverage.reliable(Adjust::TotalReturn, day(0), day(3)));
        assert!(out.coverage.reliable(Adjust::TotalReturn, day(2), day(3)));
        assert_eq!(
            out.coverage.reliable_from(Adjust::TotalReturn),
            Some(day(2))
        );
        // A lista que para antes do fim: a janela que passa dela não vale.
        let stale = SeriesInput {
            dividends_until: Some(day(2)),
            ..input(&bars, &events)
        };
        let out = adjust_series(&stale, Adjust::TotalReturn);
        assert!(out.coverage.reliable(Adjust::TotalReturn, day(0), day(2)));
        assert!(!out.coverage.reliable(Adjust::TotalReturn, day(0), day(3)));
        assert_eq!(out.coverage.reliable_from(Adjust::TotalReturn), None);
    }

    #[test]
    fn a_dividend_after_a_split_in_the_same_step_is_per_new_share() {
        // Sem pregão nos dias 1 e 2: desdobramento (data com no dia 1) e R$ 1
        // por ação nova (data com no dia 2) caem no mesmo passo.
        let bars = [bar(0, dec!(100)), bar(3, dec!(49))];
        let events = [split(1, dec!(2)), cash(2, dec!(1))];
        let out = adjust_series(&input(&bars, &events), Adjust::TotalReturn);
        // Uma ação velha virou duas (2 × 49) e recebeu 2 × R$ 1: 100/100.
        assert_eq!(out.bars[0].close, out.bars[1].close);
        // Na mesma data com, o provento é por ação velha.
        let same = [split(1, dec!(2)), cash(1, dec!(2))];
        let out = adjust_series(&input(&bars, &same), Adjust::TotalReturn);
        assert_eq!(out.bars[0].close, out.bars[1].close);
    }

    #[test]
    fn the_steps_are_the_ones_the_adjusted_series_walks() {
        let bars = [
            bar(0, dec!(100)),
            bar(1, dec!(100)),
            bar(2, dec!(49)),
            bar(3, dec!(48)),
            bar(4, dec!(48)),
            bar(5, dec!(47)),
        ];
        let events = [
            split(1, dec!(2)),
            cash(2, dec!(1.5)),
            PriceEvent {
                record_date: day(4),
                label: "CISAO".into(),
                kind: PriceEventKind::Other,
            },
        ];
        // O do Yahoo três dias depois do da B3 é o mesmo evento; o que o
        // preço não confirma fica de fora, com o fator à mão.
        let yahoo_splits = [yahoo(4, dec!(1.1))];
        let closes: Vec<(Date, Decimal)> = bars.iter().map(|b| (b.date, b.close)).collect();
        let far_events = &events[1..2];
        let steps = session_steps(&closes, &events, &[]);
        let facts: Vec<(Decimal, Decimal, bool)> = steps
            .iter()
            .map(|s| (s.multiplier, s.cash, s.unadjusted))
            .collect();
        assert_eq!(
            facts,
            vec![
                (dec!(1), dec!(0), false),
                (dec!(1), dec!(0), false),
                (dec!(2), dec!(0), false),
                (dec!(1), dec!(1.5), false),
                (dec!(1), dec!(0), false),
                (dec!(1), dec!(0), true),
            ]
        );
        assert_eq!(steps[2].label.as_deref(), Some("DESDOBRAMENTO"));
        assert_eq!(steps[3].label, None);
        let denied: Vec<Option<Decimal>> = session_steps(&closes, far_events, &yahoo_splits)
            .iter()
            .map(|s| s.denied)
            .collect();
        assert_eq!(denied, vec![None, None, None, None, Some(dec!(1.1)), None]);
        // O retorno total de cada passo é o da série ajustada.
        let adjusted = adjust_series(&input(&bars, &events), Adjust::TotalReturn).bars;
        for i in 1..bars.len() {
            let ours = (steps[i].multiplier * bars[i].close + steps[i].cash) / bars[i - 1].close;
            let theirs = adjusted[i].close / adjusted[i - 1].close;
            assert_eq!(ours.round_dp(6), theirs.round_dp(6), "passo {i}");
        }
        assert!(session_steps(&[], &events, &[]).is_empty());
    }

    #[test]
    fn a_short_spike_is_suspect_and_left_out_of_the_adjusted_series() {
        let bars = [
            bar(0, dec!(110)),
            bar(1, dec!(1.1)),
            bar(2, dec!(109)),
            bar(3, dec!(110)),
        ];
        let out = adjust_series(&input(&bars, &[]), Adjust::Splits);
        assert_eq!(out.bars.len(), 3);
        assert!(out.bars.iter().all(|b| b.date != day(1)));
        assert_eq!(out.coverage.issues.len(), 1);
        assert_eq!(out.coverage.issues[0].kind, IssueKind::SuspectClose);
        // O suspeito não quebra a janela.
        assert!(out.coverage.reliable(Adjust::Splits, day(0), day(3)));
        assert_eq!(out.coverage.reliable_from(Adjust::Splits), Some(day(0)));
        // Sem ajuste, a série crua inteira.
        assert_eq!(
            adjust_series(&input(&bars, &[]), Adjust::None).bars.len(),
            4
        );
    }

    #[test]
    fn an_event_the_prumo_does_not_adjust_breaks_the_window() {
        let bars = [bar(0, dec!(100)), bar(1, dec!(90)), bar(2, dec!(91))];
        let events = [PriceEvent {
            record_date: day(0),
            label: "CISAO".into(),
            kind: PriceEventKind::Other,
        }];
        let out = adjust_series(&input(&bars, &events), Adjust::Splits);
        assert_eq!(out.coverage.issues.len(), 1);
        let issue = &out.coverage.issues[0];
        assert_eq!(
            (issue.kind, issue.date),
            (IssueKind::UnadjustedEvent, day(1))
        );
        assert_eq!(issue.label.as_deref(), Some("CISAO"));
        assert!(!out.coverage.reliable(Adjust::Splits, day(0), day(2)));
        assert!(out.coverage.reliable(Adjust::Splits, day(1), day(2)));
    }

    #[test]
    fn stock_events_and_yahoo_dividends_become_price_events() {
        let announcement = |label: &str, factor: Decimal| StockAnnouncement {
            issuer: "FICT".into(),
            isin: "BRFICTACNPR1".into(),
            label: label.into(),
            record_date: day(5),
            factor,
            approved_on: None,
        };
        assert_eq!(
            stock_event(&announcement("DESDOBRAMENTO", dec!(100))).kind,
            PriceEventKind::Split {
                multiplier: dec!(2),
                source: StockSource::B3,
            }
        );
        assert_eq!(
            stock_event(&announcement("GRUPAMENTO", dec!(0.01))).kind,
            PriceEventKind::Split {
                multiplier: dec!(0.01),
                source: StockSource::B3,
            }
        );
        assert_eq!(
            stock_event(&announcement("BONIFICACAO", dec!(10))).kind,
            PriceEventKind::Split {
                multiplier: dec!(1.1),
                source: StockSource::B3,
            }
        );
        assert_eq!(
            stock_event(&announcement("CISAO", dec!(3))).kind,
            PriceEventKind::Other
        );
        // O Yahoo baixado no dia 20 deu R$ 0,50 com data ex no dia 3; houve um
        // desdobramento de 1 para 2 depois (data com no dia 5): por ação da
        // época, R$ 1, com data com no dia 2.
        let splits = [split(5, dec!(2))];
        let event = yahoo_event(day(3), dec!(0.5), day(20), &splits).unwrap();
        assert_eq!(event.record_date, day(2));
        assert_eq!(
            event.kind,
            PriceEventKind::Cash {
                amount: dec!(1.0),
                source: EventSource::Yahoo
            }
        );
        assert_eq!(Adjust::parse("total_return"), Some(Adjust::TotalReturn));
        assert_eq!(Adjust::parse("splits").map(Adjust::as_str), Some("splits"));
        assert_eq!(Adjust::parse("x"), None);
    }

    #[test]
    fn an_empty_series_has_no_coverage() {
        let out = adjust_series(&input(&[], &[]), Adjust::TotalReturn);
        assert!(out.bars.is_empty());
        assert_eq!(out.coverage.first_date, None);
        assert_eq!(out.coverage.reliable_from(Adjust::Splits), None);
    }
}
