//! Download dos arquivos da CVM e da SEC: o GET condicional (ETag e
//! Last-Modified, que as duas respeitam com 304) e a leitura do `.zip`.
//!
//! O corpo passa por um canal pequeno para uma thread de bloqueio, que o grava
//! num arquivo temporário anônimo (no `/tmp` do pod; o sistema apaga ao
//! fechar, mesmo se o processo cair) e depois abre o `.zip` pelo diretório
//! central ([`ZipEntries`]), lendo o CSV linha por linha. Não se lê o `.zip`
//! em fluxo (`zip::read::read_zipfile_from_stream`): o arquivo escrito em
//! fluxo, como o Risk/Return da SEC, põe o tamanho de cada entrada num *data
//! descriptor* depois dos dados, e a leitura em fluxo recusa ("The file length
//! is not available in the local header"). O diretório central sempre tem os
//! tamanhos. O que fica em memória é só o diretório e o que o leitor escolhe
//! guardar (as companhias da carteira). O pod tem 192 MiB; o ITR de um ano tem
//! 30 MB compactado e 780 MB aberto, e só vai a disco o compactado.

use std::io::{Read, Seek, SeekFrom};
use std::time::Duration;

use reqwest::header::{HeaderMap, ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED};
use reqwest::StatusCode;
use tokio::sync::mpsc;

/// O maior arquivo aceito, compactado. Os maiores hoje: o Risk/Return da SEC
/// (~37 MB) e o ITR da CVM (~31 MB).
pub const MAX_DOWNLOAD: usize = 256 * 1024 * 1024;
/// Prazo do download inteiro: 30 MB numa rede lenta ainda cabe.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
/// Pedaços em trânsito entre a rede e o leitor.
const IN_FLIGHT: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FetchError {
    #[error("fonte indisponivel: {0}")]
    Unavailable(String),
    /// 404: o arquivo do ano ainda não existe (janeiro, antes da primeira DFP).
    #[error("arquivo ainda nao publicado")]
    NotFound,
    #[error("formato inesperado: {0}")]
    Format(String),
}

/// O que identifica uma versão do arquivo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Validators {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

impl Validators {
    /// Os que vieram na resposta.
    pub fn of(headers: &HeaderMap) -> Self {
        let header = |name| {
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.chars().take(200).collect::<String>())
        };
        Self {
            etag: header(ETAG),
            last_modified: header(LAST_MODIFIED),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.etag.is_none() && self.last_modified.is_none()
    }

    /// A mesma versão: o ETag, se os dois têm; senão o Last-Modified.
    pub fn same_version(&self, other: &Validators) -> bool {
        match (&self.etag, &other.etag) {
            (Some(a), Some(b)) => a == b,
            _ => match (&self.last_modified, &other.last_modified) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            },
        }
    }
}

/// O resultado de abrir o arquivo.
pub enum Opened {
    /// 304: a versão que o Prumo já leu continua valendo.
    NotModified,
    Body(Download),
}

/// Um corpo pronto para ler, com a versão que o servidor informou.
pub struct Download {
    response: reqwest::Response,
    pub validators: Validators,
}

/// Abre `url`. Com `known`, o pedido é condicional.
pub async fn open(
    http: &reqwest::Client,
    url: &str,
    known: Option<&Validators>,
) -> Result<Opened, FetchError> {
    open_request(http.get(url), known).await
}

/// Abre um pedido já montado (com os cabeçalhos de quem chama, como o
/// `User-Agent` da SEC). Com `known`, o pedido é condicional.
pub async fn open_request(
    request: reqwest::RequestBuilder,
    known: Option<&Validators>,
) -> Result<Opened, FetchError> {
    let mut request = request.timeout(DOWNLOAD_TIMEOUT);
    if let Some(known) = known {
        if let Some(etag) = &known.etag {
            request = request.header(IF_NONE_MATCH, etag);
        }
        if let Some(at) = &known.last_modified {
            request = request.header(IF_MODIFIED_SINCE, at);
        }
    }
    let response = request
        .send()
        .await
        .map_err(|e| FetchError::Unavailable(e.without_url().to_string()))?;
    match response.status() {
        StatusCode::NOT_MODIFIED => return Ok(Opened::NotModified),
        StatusCode::NOT_FOUND => return Err(FetchError::NotFound),
        status if !status.is_success() => {
            return Err(FetchError::Unavailable(format!("status {status}")));
        }
        _ => {}
    }
    let validators = Validators::of(response.headers());
    Ok(Opened::Body(Download {
        response,
        validators,
    }))
}

/// O corpo como `Read`, alimentado pelo canal (também a carga em fluxo da
/// COTAHIST anual, `b3_history::annual`).
pub(crate) struct ChannelReader {
    rx: mpsc::Receiver<Result<Vec<u8>, String>>,
    chunk: Vec<u8>,
    at: usize,
}

impl ChannelReader {
    pub(crate) fn new(rx: mpsc::Receiver<Result<Vec<u8>, String>>) -> Self {
        Self {
            rx,
            chunk: Vec::new(),
            at: 0,
        }
    }
}

impl Read for ChannelReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while self.at >= self.chunk.len() {
            match self.rx.blocking_recv() {
                None => return Ok(0),
                Some(Err(error)) => return Err(std::io::Error::other(error)),
                Some(Ok(chunk)) => {
                    self.chunk = chunk;
                    self.at = 0;
                }
            }
        }
        let n = buf.len().min(self.chunk.len() - self.at);
        buf[..n].copy_from_slice(&self.chunk[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// O corpo inteiro, num arquivo temporário anônimo posicionado no início:
/// `Read + Seek`, como o [`ZipEntries`] precisa.
pub type Body = std::fs::File;

/// Grava o que chega do canal em `file` e volta ao início.
fn spool(mut reader: ChannelReader, mut file: Body) -> Result<Body, FetchError> {
    let local = |e: std::io::Error| FetchError::Unavailable(format!("arquivo temporario: {e}"));
    std::io::copy(&mut reader, &mut file).map_err(local)?;
    file.seek(SeekFrom::Start(0)).map_err(local)?;
    Ok(file)
}

impl Download {
    /// A resposta, para quem lê o corpo em fluxo sem passar por arquivo
    /// (a COTAHIST anual, `b3_history::annual`).
    pub fn into_response(self) -> reqwest::Response {
        self.response
    }

    /// Baixa o corpo inteiro (até [`MAX_DOWNLOAD`]) para um arquivo
    /// temporário e o lê com `parse` numa thread de bloqueio.
    pub async fn parse<T, F>(self, parse: F) -> Result<T, FetchError>
    where
        T: Send + 'static,
        F: FnOnce(Body) -> Result<T, FetchError> + Send + 'static,
    {
        let (tx, rx) = mpsc::channel(IN_FLIGHT);
        let reader = ChannelReader::new(rx);
        let worker = tokio::task::spawn_blocking(move || {
            let file = tempfile::tempfile()
                .map_err(|e| FetchError::Unavailable(format!("arquivo temporario: {e}")))?;
            parse(spool(reader, file)?)
        });
        let mut response = self.response;
        let mut total = 0usize;
        let mut network: Option<FetchError> = None;
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    total += chunk.len();
                    if total > MAX_DOWNLOAD {
                        network = Some(FetchError::Format("arquivo grande demais".to_owned()));
                        let _ = tx.send(Err("arquivo grande demais".to_owned())).await;
                        break;
                    }
                    if tx.send(Ok(chunk.to_vec())).await.is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    let message = error.without_url().to_string();
                    network = Some(FetchError::Unavailable(message.clone()));
                    let _ = tx.send(Err(message)).await;
                    break;
                }
            }
        }
        drop(tx);
        let parsed = worker
            .await
            .map_err(|_| FetchError::Format("leitura interrompida".to_owned()))?;
        match (parsed, network) {
            (Ok(value), _) => Ok(value),
            // A rede caiu no meio: o erro do leitor é consequência.
            (Err(_), Some(error)) => Err(error),
            (Err(error), None) => Err(error),
        }
    }
}

/// As entradas de um `.zip`, na ordem do arquivo, pelo diretório central.
///
/// Serve ao arquivo com *data descriptor* (o tamanho só depois dos dados), que
/// a leitura em fluxo recusa. Entrada que o leitor não pede não é aberta.
pub struct ZipEntries<R> {
    archive: zip::ZipArchive<R>,
    next: usize,
}

impl<R: Read + Seek> ZipEntries<R> {
    pub fn new(reader: R) -> zip::result::ZipResult<Self> {
        Ok(Self {
            archive: zip::ZipArchive::new(reader)?,
            next: 0,
        })
    }

    /// A próxima entrada; `None` depois da última.
    pub fn next_entry(&mut self) -> zip::result::ZipResult<Option<zip::read::ZipFile<'_, R>>> {
        if self.next >= self.archive.len() {
            return Ok(None);
        }
        self.next += 1;
        self.archive.by_index(self.next - 1).map(Some)
    }
}

/// Um leitor que recusa passar de `limit` bytes (CSV aberto de tamanho absurdo
/// é arquivo errado ou bomba de descompressão, nunca dado a cortar em silêncio).
pub struct Limited<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Limited<R> {
    pub fn new(inner: R, limit: u64) -> Self {
        Self { inner, left: limit }
    }
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        let n64 = u64::try_from(n).unwrap_or(u64::MAX);
        if n64 > self.left {
            return Err(std::io::Error::other("arquivo aberto grande demais"));
        }
        self.left -= n64;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    /// O zip escrito em fluxo, como o da SEC: o tamanho de cada entrada só no
    /// data descriptor, depois dos dados.
    fn streamed_zip(files: &[(&str, &str)]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut writer = zip::ZipWriter::new_stream(&mut out);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            for (name, content) in files {
                writer.start_file(*name, options).unwrap();
                writer.write_all(content.as_bytes()).unwrap();
            }
            writer.finish().unwrap();
        }
        out
    }

    fn read_all<R: Read + Seek>(reader: R) -> Vec<(String, String)> {
        let mut entries = ZipEntries::new(reader).unwrap();
        let mut out = Vec::new();
        while let Some(mut entry) = entries.next_entry().unwrap() {
            let name = entry.name().unwrap().into_owned();
            let mut text = String::new();
            entry.read_to_string(&mut text).unwrap();
            out.push((name, text));
        }
        out
    }

    #[test]
    fn a_zip_with_data_descriptors_is_read_by_its_central_directory() {
        let bytes = streamed_zip(&[
            (
                "sub.tsv", "adsh
1
",
            ),
            (
                "num.tsv", "tag
X
",
            ),
        ]);
        // Bit 3 das flags: o cabeçalho local não tem o tamanho.
        assert_ne!(u16::from_le_bytes([bytes[6], bytes[7]]) & 0x0008, 0);
        // A leitura em fluxo recusa, com o erro visto em produção.
        let error = zip::read::read_zipfile_from_stream(&mut bytes.as_slice())
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("file length is not available"), "{error}");
        assert_eq!(
            read_all(Cursor::new(bytes)),
            vec![
                (
                    "sub.tsv".to_owned(),
                    "adsh
1
"
                    .to_owned()
                ),
                (
                    "num.tsv".to_owned(),
                    "tag
X
"
                    .to_owned()
                )
            ]
        );
        assert!(ZipEntries::new(Cursor::new(b"nao e zip".to_vec())).is_err());
    }

    #[test]
    fn a_zip_with_sizes_in_the_local_header_reads_the_same() {
        // O zip comum (o da CVM hoje): o tamanho já no cabeçalho local.
        let mut out = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut out);
            writer
                .start_file("a.csv", zip::write::SimpleFileOptions::default())
                .unwrap();
            writer
                .write_all(
                    b"x;y
",
                )
                .unwrap();
            writer.finish().unwrap();
        }
        let bytes = out.into_inner();
        assert_eq!(u16::from_le_bytes([bytes[6], bytes[7]]) & 0x0008, 0);
        assert_eq!(
            read_all(Cursor::new(bytes)),
            vec![(
                "a.csv".to_owned(),
                "x;y
"
                .to_owned()
            )]
        );
    }

    #[tokio::test]
    async fn the_body_goes_to_a_seekable_file_before_the_reader() {
        let server = MockServer::start().await;
        let bytes = streamed_zip(&[(
            "a.csv", "x;y
1;2
",
        )]);
        Mock::given(method("GET"))
            .and(path("/a.zip"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_bytes(bytes)
                    .insert_header("etag", "\"v1\""),
            )
            .mount(&server)
            .await;
        let http = reqwest::Client::new();
        let Opened::Body(body) = open(&http, &format!("{}/a.zip", server.uri()), None)
            .await
            .unwrap()
        else {
            panic!("esperava o corpo");
        };
        assert_eq!(body.validators.etag.as_deref(), Some("\"v1\""));
        let read = body.parse(|file| Ok(read_all(file))).await.unwrap();
        assert_eq!(
            read,
            vec![(
                "a.csv".to_owned(),
                "x;y
1;2
"
                .to_owned()
            )]
        );
    }

    #[test]
    fn validators_compare_by_etag_then_date() {
        let a = Validators {
            etag: Some("\"1\"".into()),
            last_modified: Some("x".into()),
        };
        let b = Validators {
            etag: Some("\"2\"".into()),
            last_modified: Some("x".into()),
        };
        assert!(!a.same_version(&b));
        assert!(a.same_version(&a.clone()));
        let only_date = Validators {
            etag: None,
            last_modified: Some("x".into()),
        };
        assert!(a.same_version(&only_date));
        assert!(!Validators::default().same_version(&Validators::default()));
        assert!(Validators::default().is_empty());
    }

    #[test]
    fn limited_refuses_past_the_limit() {
        let mut ok = Limited::new(&b"abc"[..], 3);
        let mut out = Vec::new();
        assert!(ok.read_to_end(&mut out).is_ok());
        let mut too_big = Limited::new(&b"abcd"[..], 3);
        assert!(too_big.read_to_end(&mut Vec::new()).is_err());
    }
}
