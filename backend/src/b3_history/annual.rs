//! A COTAHIST anual (`COTAHIST_A<AAAA>.ZIP`, o mesmo host do diário) lida em
//! fluxo: o corpo HTTP passa por um canal pequeno para uma thread de bloqueio,
//! que abre o zip em fluxo (sem diretório central), descompacta, lê linha por
//! linha e devolve lotes de linhas do histórico, gravados na área de
//! passagem enquanto o resto ainda chega. Nada fica inteiro na memória: o
//! anual de 2026 tem ~115 MB compactado e ~800 MB aberto, e o pod tem 192
//! MiB. O que fica em memória: os pedaços em trânsito, o buffer do inflate,
//! uma linha e dois lotes de [`BATCH_ROWS`] linhas.
//!
//! O zip dos anos até 2024 tem o tamanho no cabeçalho local e o CRC é
//! conferido no fim; o de 2025 em diante é gravado em fluxo (o tamanho e o
//! CRC só no *data descriptor*, depois dos dados): lido até o fim do deflate,
//! sem o CRC. Nos dois, o rodapé da COTAHIST (o total de registros) tem de
//! bater com o que foi lido: arquivo cortado é falha, nunca ano pela metade.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Cursor, Read};

use async_trait::async_trait;
use time::Date;
use tokio::sync::mpsc;

use crate::domain::b3_history::{
    header_year, parse_history_line, trailer_count, trailer_matches, HistoryRow,
};
use crate::fundamentals::download::{
    open_request, ChannelReader, FetchError, Limited, Opened, Validators,
};
use crate::store::{Store, StoreError};

const SERIES_BASE: &str = "https://bvmf.bmfbovespa.com.br/InstDados/SerHist";
/// Linhas por lote gravado na área de passagem.
pub const BATCH_ROWS: usize = 5_000;
/// O maior arquivo aceito, compactado (o de 2026 tem ~115 MB).
pub const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;
/// O maior texto aceito, aberto (o de 2024 tem ~650 MB).
pub const MAX_TEXT: u64 = 4 * 1024 * 1024 * 1024;
/// Pedaços do corpo em trânsito entre a rede e o leitor.
const IN_FLIGHT: usize = 8;

/// O arquivo anual da B3.
#[async_trait]
pub trait AnnualSource: Send + Sync {
    /// Abre o arquivo do ano. Com `known`, o pedido é condicional (304: o
    /// arquivo não mudou).
    async fn open(&self, year: i32, known: Option<&Validators>) -> Result<Opened, FetchError>;
}

pub struct B3Annuals {
    http: reqwest::Client,
    base: String,
}

impl B3Annuals {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_base(http, SERIES_BASE)
    }

    pub fn with_base(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
        }
    }
}

/// O nome do arquivo anual na B3 (`COTAHIST_A2025.ZIP`).
pub fn annual_file(year: i32) -> String {
    format!("COTAHIST_A{year:04}.ZIP")
}

#[async_trait]
impl AnnualSource for B3Annuals {
    async fn open(&self, year: i32, known: Option<&Validators>) -> Result<Opened, FetchError> {
        let url = format!("{}/{}", self.base, annual_file(year));
        open_request(self.http.get(url), known).await
    }
}

/// O que a leitura de um arquivo anual achou.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnnualSummary {
    /// Registros `01` do arquivo (todos os mercados).
    pub records: u64,
    /// Linhas do histórico (à vista, lote padrão, papéis que entram).
    pub kept: u64,
    /// As linhas do histórico de cada pregão.
    pub sessions: BTreeMap<Date, u32>,
    /// Bytes compactados recebidos.
    pub downloaded: u64,
}

/// Lê o texto de um arquivo anual (já aberto), entregando lotes de até
/// `batch` linhas a `sink`. Confere o cabeçalho (o ano), cada registro (o ano
/// da data, a largura) e o rodapé (o total).
pub fn read_annual<R: BufRead>(
    mut reader: R,
    year: i32,
    batch: usize,
    sink: &mut dyn FnMut(Vec<HistoryRow>) -> Result<(), String>,
) -> Result<AnnualSummary, String> {
    let mut line = Vec::with_capacity(512);
    let mut tally = Tally::new(year, batch);
    loop {
        line.clear();
        let read = reader
            .read_until(b'\n', &mut line)
            .map_err(|e| format!("leitura: {e}"))?;
        if read == 0 {
            return tally.finish(sink);
        }
        let text = line.strip_suffix(b"\n").unwrap_or(&line);
        tally.take(text.strip_suffix(b"\r").unwrap_or(text), sink)?;
    }
}

/// O que a leitura de um arquivo anual já viu.
struct Tally {
    year: i32,
    batch: usize,
    header: bool,
    trailer: Option<u64>,
    summary: AnnualSummary,
    rows: Vec<HistoryRow>,
}

impl Tally {
    fn new(year: i32, batch: usize) -> Self {
        Self {
            year,
            batch,
            header: false,
            trailer: None,
            summary: AnnualSummary::default(),
            rows: Vec::with_capacity(batch),
        }
    }

    /// Uma linha: o cabeçalho (o ano), o rodapé (o total) ou um registro.
    fn take(
        &mut self,
        text: &[u8],
        sink: &mut dyn FnMut(Vec<HistoryRow>) -> Result<(), String>,
    ) -> Result<(), String> {
        if !self.header {
            if header_year(text) != Some(self.year) {
                return Err("arquivo de outro ano ou sem cabecalho".to_owned());
            }
            self.header = true;
            return Ok(());
        }
        if text.starts_with(b"99") {
            self.trailer = trailer_count(text);
            return Ok(());
        }
        if !text.starts_with(b"01") {
            return Ok(());
        }
        self.summary.records += 1;
        let records = self.summary.records;
        let Some(row) =
            parse_history_line(text).map_err(|_| format!("registro {records} ilegivel"))?
        else {
            return Ok(());
        };
        if row.date.year() != self.year {
            return Err(format!(
                "registro de {} no arquivo de {}",
                row.date, self.year
            ));
        }
        *self.summary.sessions.entry(row.date).or_insert(0) += 1;
        self.summary.kept += 1;
        self.rows.push(row);
        if self.rows.len() >= self.batch {
            sink(std::mem::replace(
                &mut self.rows,
                Vec::with_capacity(self.batch),
            ))?;
        }
        Ok(())
    }

    /// O fim do arquivo: o rodapé tem de bater com os registros lidos.
    fn finish(
        self,
        sink: &mut dyn FnMut(Vec<HistoryRow>) -> Result<(), String>,
    ) -> Result<AnnualSummary, String> {
        let records = self.summary.records;
        match self.trailer {
            Some(total) if trailer_matches(total, records) => {}
            Some(total) => return Err(format!("rodape diz {total} registros, lidos {records}")),
            None => return Err("arquivo sem rodape (cortado)".to_owned()),
        }
        if !self.rows.is_empty() {
            sink(self.rows)?;
        }
        Ok(self.summary)
    }
}

/// Abre o zip em fluxo (a primeira entrada) e lê o texto com [`read_annual`].
pub fn read_zip_stream<R: Read>(
    mut reader: R,
    year: i32,
    batch: usize,
    sink: &mut dyn FnMut(Vec<HistoryRow>) -> Result<(), String>,
) -> Result<AnnualSummary, String> {
    let mut head = [0u8; 30];
    reader
        .read_exact(&mut head)
        .map_err(|e| format!("zip: {e}"))?;
    if head[..4] != [0x50, 0x4b, 0x03, 0x04] {
        return Err("nao e zip".to_owned());
    }
    // Bit 3: o tamanho e o CRC só depois dos dados (zip gravado em fluxo).
    let descriptor = u16::from_le_bytes([head[6], head[7]]) & 0x0008 != 0;
    let options = if descriptor {
        zip::ZipReadOptions::new()
            .override_compressed_size(u64::MAX)
            .ignore_crc32(true)
    } else {
        zip::ZipReadOptions::new()
    };
    let mut joined = Cursor::new(head).chain(reader);
    let entry = zip::read::read_zipfile_from_stream_with_options(&mut joined, options)
        .map_err(|e| format!("zip: {e}"))?
        .ok_or_else(|| "zip vazio".to_owned())?;
    let text = BufReader::with_capacity(64 * 1024, Limited::new(entry, MAX_TEXT));
    read_annual(text, year, batch, sink)
}

/// Lê o corpo de `response` em fluxo e grava as linhas na área de passagem
/// (`batch_key`) à medida que chegam. A rede, a leitura e a gravação andam
/// juntas: a rede espera quando o leitor está cheio, e o leitor espera
/// quando a gravação está atrás (dois lotes em trânsito, no máximo).
pub async fn stage_annual(
    store: &Store,
    response: reqwest::Response,
    year: i32,
    batch_key: &str,
) -> Result<AnnualSummary, String> {
    let (body_tx, body_rx) = mpsc::channel::<Result<Vec<u8>, String>>(IN_FLIGHT);
    let (rows_tx, mut rows_rx) = mpsc::channel::<Vec<HistoryRow>>(2);
    let worker = tokio::task::spawn_blocking(move || {
        let reader = ChannelReader::new(body_rx);
        read_zip_stream(reader, year, BATCH_ROWS, &mut |rows| {
            rows_tx
                .blocking_send(rows)
                .map_err(|_| "gravacao interrompida".to_owned())
        })
    });
    let pump = pump_body(response, body_tx);
    // `move`: a gravação que falha solta o canal, e o leitor (e a rede) param.
    let save = async move {
        while let Some(rows) = rows_rx.recv().await {
            store
                .stage_b3_history(batch_key, &rows)
                .await
                .map_err(|e: StoreError| e.to_string())?;
        }
        Ok::<(), String>(())
    };
    let (pumped, saved) = tokio::join!(pump, save);
    let read = worker
        .await
        .map_err(|_| "leitura interrompida".to_owned())?;
    // A causa primeiro: a rede ou o banco que caíram explicam o erro do leitor.
    let downloaded = pumped?;
    saved?;
    let mut summary = read?;
    summary.downloaded = downloaded;
    Ok(summary)
}

/// Passa o corpo para o canal do leitor; devolve os bytes recebidos. O leitor
/// que parou (erro dele) encerra a bomba sem erro: o dele é o que vale.
async fn pump_body(
    mut response: reqwest::Response,
    body_tx: mpsc::Sender<Result<Vec<u8>, String>>,
) -> Result<u64, String> {
    let mut total = 0u64;
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                total += chunk.len() as u64;
                if total > MAX_DOWNLOAD {
                    let message = "arquivo grande demais".to_owned();
                    let _ = body_tx.send(Err(message.clone())).await;
                    return Err(message);
                }
                if body_tx.send(Ok(chunk.to_vec())).await.is_err() {
                    return Ok(total);
                }
            }
            Ok(None) => return Ok(total),
            Err(error) => {
                let message = error.without_url().to_string();
                let _ = body_tx.send(Err(message.clone())).await;
                return Err(message);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Um registro do lote padrão (papel inventado) de `day`.
    fn record(day: &str, market: &str, code: &str, close_cents: i64) -> String {
        let mut s = format!(
            "01{day}02{:<12}{market}{:<12}{:<10}   R$  ",
            "FICT4", "FICTICIA", "PN"
        );
        for _ in 0..7 {
            s.push_str(&format!("{close_cents:013}"));
        }
        s.push_str(&format!("{:05}{:018}{:018}", 3, 100, 12_345));
        s.push_str(&format!(
            "{:013}0{}{:07}{:013}{code:<12}100",
            0, "99991231", 1, 0
        ));
        s
    }

    fn file(year: i32, records: &[String], trailer: Option<u64>) -> Vec<u8> {
        let mut text = format!(
            "{:<245}\r\n",
            format!("00COTAHIST.{year}BOVESPA {year}1230")
        );
        for r in records {
            text.push_str(r);
            text.push_str("\r\n");
        }
        if let Some(total) = trailer {
            text.push_str(&format!(
                "{:<245}\r\n",
                format!("99COTAHIST.{year}BOVESPA {year}1230{total:011}")
            ));
        }
        text.into_bytes()
    }

    fn collect(
        text: &[u8],
        year: i32,
        batch: usize,
    ) -> (Result<AnnualSummary, String>, Vec<usize>) {
        let mut sizes = Vec::new();
        let out = read_annual(text, year, batch, &mut |rows| {
            sizes.push(rows.len());
            Ok(())
        });
        (out, sizes)
    }

    #[test]
    fn the_annual_text_is_read_in_batches_and_checked_by_the_trailer() {
        let records = vec![
            record("20250102", "010", "BRFICTACNPR1", 1000),
            record("20250102", "070", "BRFICTACNPR1", 50),
            record("20250103", "010", "BRFICTACNPR1", 1100),
            record("20250103", "010", "BRFAKEACNOR1", 900),
        ];
        let (out, sizes) = collect(&file(2025, &records, Some(4)), 2025, 2);
        let summary = out.unwrap();
        assert_eq!((summary.records, summary.kept), (4, 3));
        assert_eq!(sizes, vec![2, 1]);
        assert_eq!(summary.sessions.len(), 2);
        // O rodapé antigo conta também o cabeçalho e o rodapé.
        assert!(collect(&file(2025, &records, Some(6)), 2025, 10).0.is_ok());
        // Rodapé que não bate, ou sem rodapé: falha.
        assert!(collect(&file(2025, &records, Some(9)), 2025, 10).0.is_err());
        assert!(collect(&file(2025, &records, None), 2025, 10).0.is_err());
        // Arquivo de outro ano, registro de outro ano.
        assert!(collect(&file(2024, &records, Some(4)), 2025, 10).0.is_err());
        let stray = vec![record("20240102", "010", "BRFICTACNPR1", 1000)];
        assert!(collect(&file(2025, &stray, Some(1)), 2025, 10).0.is_err());
        // Registro ilegível.
        let short = vec!["01curto".to_owned()];
        assert!(collect(&file(2025, &short, Some(1)), 2025, 10).0.is_err());
        // O erro de quem grava para a leitura.
        let failing = read_annual(&file(2025, &records, Some(4))[..], 2025, 1, &mut |_| {
            Err("banco".into())
        });
        assert_eq!(failing.unwrap_err(), "banco");
    }

    fn zipped(text: &[u8], streamed: bool) -> Vec<u8> {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        if streamed {
            let mut out = Vec::new();
            {
                let mut writer = zip::ZipWriter::new_stream(&mut out);
                writer.start_file("COTAHIST_A2025.TXT", options).unwrap();
                writer.write_all(text).unwrap();
                writer.finish().unwrap();
            }
            out
        } else {
            let mut out = Cursor::new(Vec::new());
            {
                let mut writer = zip::ZipWriter::new(&mut out);
                writer.start_file("COTAHIST_A2025.TXT", options).unwrap();
                writer.write_all(text).unwrap();
                writer.finish().unwrap();
            }
            out.into_inner()
        }
    }

    #[test]
    fn both_zip_kinds_are_read_as_a_stream() {
        let records = vec![
            record("20250102", "010", "BRFICTACNPR1", 1000),
            record("20250103", "010", "BRFICTACNPR1", 1100),
        ];
        let text = file(2025, &records, Some(2));
        for streamed in [false, true] {
            let bytes = zipped(&text, streamed);
            let descriptor = u16::from_le_bytes([bytes[6], bytes[7]]) & 0x0008 != 0;
            assert_eq!(descriptor, streamed);
            let mut kept = 0;
            let summary = read_zip_stream(&bytes[..], 2025, 10, &mut |rows| {
                kept += rows.len();
                Ok(())
            })
            .unwrap();
            assert_eq!((summary.kept, kept), (2, 2));
        }
        // Cortado no meio do deflate: falha.
        let bytes = zipped(&text, true);
        let cut = &bytes[..bytes.len() / 2];
        assert!(read_zip_stream(cut, 2025, 10, &mut |_| Ok(())).is_err());
        assert!(read_zip_stream(
            &b"nao e zip, nem de longe, com 30 bytes ou mais"[..],
            2025,
            10,
            &mut |_| Ok(())
        )
        .is_err());
        assert!(read_zip_stream(&b"PK"[..], 2025, 10, &mut |_| Ok(())).is_err());
        assert_eq!(annual_file(1995), "COTAHIST_A1995.ZIP");
    }
}
