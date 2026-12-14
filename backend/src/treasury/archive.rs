//! O histórico inteiro do Tesouro Direto, para a simulação: todos os títulos,
//! inclusive os vencidos, em todas as datas do CSV do Tesouro Transparente
//! (desde 31/12/2004), com os preços e as taxas da manhã, em
//! `treasury_history` (migração 0084).
//!
//! - **Em fluxo.** O arquivo (uns 15 MB, ~180 mil linhas) é lido linha a
//!   linha e gravado em lotes de [`BATCH`] linhas: só um lote e um pedaço do
//!   download ficam na memória (o pod tem 192 MiB).
//! - **Uma réplica por vez.** A carga roda na vez [`LOCK_KEY`] (`job_leases`);
//!   a outra réplica vê a vez ocupada e pula.
//! - **Uma vez por dia, e só se o arquivo mudou.** A rodada confere a cada
//!   [`CHECK_EVERY`] se a última olhada tem mais de [`MAX_AGE`]; o pedido é
//!   condicional (`If-None-Match`/`If-Modified-Since` com as marcas da última
//!   carga completa): arquivo igual responde `304` e nada é lido.
//! - **Retomável.** Cada lote é gravado na hora e a linha igual à guardada não
//!   é escrita de novo. A carga só fica marcada como completa no fim
//!   (`treasury_history_loads`): a que parar no meio (queda do pod, rede) deixa
//!   o que já gravou e é refeita na rodada seguinte, sem duplicar nada.
//!
//! O método e os limites estão em `docs/tesouro.md` ("Histórico de todos os
//! títulos").

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use super::{fold, parse_date, parse_price, FeedError, Opened, TransparenteFeed};
use crate::domain::history_archive::{ArchiveSummary, TreasuryDay, TreasuryRow};
use crate::domain::treasury::{Bond, BondKind};
use crate::store::{Store, StoreError};

/// A vez da carga entre as réplicas ("PRUMO" + migração 0084).
pub const LOCK_KEY: i64 = 0x50_52_55_4d_4f_84;
/// De quanto em quanto tempo a rodada confere se a carga está velha.
pub const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);
/// Idade da última olhada a partir da qual a fonte é consultada de novo (um
/// pouco menos de um dia, como a cotação do dia).
pub const MAX_AGE: time::Duration = time::Duration::hours(20);
/// Linhas por gravação.
pub const BATCH: usize = 2_000;
/// Tempo para o arquivo inteiro chegar, com a gravação dos lotes no meio.
const LOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// As colunas que a carga lê, achadas pelo nome do cabeçalho. O preço de
/// resgate é obrigatório (como na cotação do dia); as outras, se faltarem,
/// ficam nulas.
#[derive(Debug, Clone, Copy)]
struct Columns {
    title: usize,
    maturity: usize,
    base_date: usize,
    sell_price: usize,
    buy_rate: Option<usize>,
    sell_rate: Option<usize>,
    buy_price: Option<usize>,
    base_price: Option<usize>,
    widest: usize,
}

impl Columns {
    fn from_header(line: &str) -> Result<Self, FeedError> {
        let names: Vec<String> = line.split(';').map(fold).collect();
        let optional = |wanted: &str| names.iter().position(|n| n == wanted);
        let find = |wanted: &str| {
            optional(wanted).ok_or_else(|| {
                FeedError::Malformed(format!("coluna \"{wanted}\" ausente do cabecalho"))
            })
        };
        let title = find("tipo titulo")?;
        let maturity = find("data vencimento")?;
        let base_date = find("data base")?;
        let sell_price = find("pu venda manha")?;
        Ok(Self {
            title,
            maturity,
            base_date,
            sell_price,
            buy_rate: optional("taxa compra manha"),
            sell_rate: optional("taxa venda manha"),
            buy_price: optional("pu compra manha"),
            base_price: optional("pu base manha"),
            widest: [title, maturity, base_date, sell_price]
                .into_iter()
                .max()
                .unwrap_or(0),
        })
    }
}

/// Lê o CSV linha a linha e junta as linhas em lotes para gravar. Guarda só o
/// lote da vez e o resumo (datas, títulos, contagens).
pub struct ArchiveBoard {
    batch: usize,
    columns: Option<Columns>,
    pending: Vec<TreasuryRow>,
    bonds: BTreeSet<Bond>,
    span: Option<(Date, Date)>,
    rows: usize,
    unreadable: usize,
    unknown_titles: BTreeSet<String>,
}

impl ArchiveBoard {
    pub fn new(batch: usize) -> Self {
        Self {
            batch: batch.max(1),
            columns: None,
            pending: Vec::new(),
            bonds: BTreeSet::new(),
            span: None,
            rows: 0,
            unreadable: 0,
            unknown_titles: BTreeSet::new(),
        }
    }

    /// Uma linha do arquivo, com ou sem o fim de linha. A primeira não vazia
    /// é o cabeçalho; sem as colunas obrigatórias, é erro (página de erro,
    /// formato novo).
    pub fn push_line(&mut self, line: &str) -> Result<(), FeedError> {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.trim().is_empty() {
            return Ok(());
        }
        let Some(columns) = self.columns else {
            self.columns = Some(Columns::from_header(line)?);
            return Ok(());
        };
        let fields: Vec<&str> = line.split(';').collect();
        if fields.len() <= columns.widest {
            self.unreadable += 1;
            return Ok(());
        }
        let Some(kind) = BondKind::from_title(fields[columns.title]) else {
            self.unknown_titles
                .insert(fields[columns.title].trim().to_owned());
            return Ok(());
        };
        let (Some(maturity), Some(date), Some(sell)) = (
            parse_date(fields[columns.maturity]),
            parse_date(fields[columns.base_date]),
            parse_price(fields[columns.sell_price]),
        ) else {
            self.unreadable += 1;
            return Ok(());
        };
        let number =
            |at: Option<usize>| at.and_then(|i| fields.get(i)).and_then(|f| parse_price(f));
        let price = |value: Option<Decimal>| value.filter(|p| *p > Decimal::ZERO);
        let bond = Bond::new(kind, maturity);
        self.pending.push(TreasuryRow {
            symbol: bond.symbol(),
            day: TreasuryDay {
                date,
                buy_rate: number(columns.buy_rate),
                sell_rate: number(columns.sell_rate),
                buy_price: price(number(columns.buy_price)),
                sell_price: price(Some(sell)),
                base_price: price(number(columns.base_price)),
            },
        });
        self.bonds.insert(bond);
        self.span = Some(self.span.map_or((date, date), |(first, last)| {
            (first.min(date), last.max(date))
        }));
        self.rows += 1;
        Ok(())
    }

    /// Se o lote da vez já tem o tamanho de uma gravação.
    pub fn ready(&self) -> bool {
        self.pending.len() >= self.batch
    }

    /// O lote da vez, para gravar (o board fica vazio para o próximo).
    pub fn take(&mut self) -> Vec<TreasuryRow> {
        std::mem::take(&mut self.pending)
    }

    /// Tipos de título que o Prumo não conhece (um título novo do Tesouro).
    pub fn unknown_titles(&self) -> &BTreeSet<String> {
        &self.unknown_titles
    }

    /// O fim do arquivo. Sem cabeçalho ou sem nenhuma linha de título é erro:
    /// a carga não fica marcada como completa.
    pub fn finish(self) -> Result<ArchiveSummary, FeedError> {
        if self.columns.is_none() {
            return Err(FeedError::Malformed("arquivo vazio".into()));
        }
        let Some((first, last)) = self.span else {
            return Err(FeedError::Malformed(format!(
                "nenhuma linha de titulo ({} linhas ilegiveis)",
                self.unreadable
            )));
        };
        Ok(ArchiveSummary {
            first,
            last,
            bonds: self.bonds.len(),
            rows: self.rows,
            unreadable: self.unreadable,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error(transparent)]
    Feed(#[from] FeedError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// O que uma carga fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveReport {
    /// O arquivo não mudou desde a última carga completa (`304`).
    Unchanged,
    /// O arquivo foi lido inteiro: o resumo e quantas linhas entraram ou
    /// mudaram.
    Loaded {
        summary: ArchiveSummary,
        written: u64,
    },
}

/// A carga do histórico inteiro do Tesouro.
pub struct TreasuryArchive {
    store: Store,
    feed: TransparenteFeed,
    batch: usize,
}

impl TreasuryArchive {
    pub fn new(store: Store, feed: TransparenteFeed) -> Self {
        Self {
            store,
            feed,
            batch: BATCH,
        }
    }

    /// Troca o tamanho do lote (o teste grava vários lotes com um recorte).
    pub fn with_batch(mut self, batch: usize) -> Self {
        self.batch = batch;
        self
    }

    /// Carrega se a última olhada tem mais de `max_age` (ou nunca houve), na
    /// vez [`LOCK_KEY`]. `None`: estava em dia, ou outra réplica está com a
    /// vez.
    pub async fn run_if_stale(
        &self,
        now: OffsetDateTime,
        max_age: time::Duration,
    ) -> Result<Option<ArchiveReport>, ArchiveError> {
        if !self.stale(now, max_age).await? {
            return Ok(None);
        }
        let Some(lock) = self.store.try_job_lock(LOCK_KEY).await? else {
            return Ok(None);
        };
        // A outra réplica pode ter terminado entre a conferência e a vez.
        let report = match self.stale(now, max_age).await {
            Ok(true) => self.load(now).await.map(Some),
            Ok(false) => Ok(None),
            Err(error) => Err(error.into()),
        };
        lock.release().await;
        report
    }

    async fn stale(
        &self,
        now: OffsetDateTime,
        max_age: time::Duration,
    ) -> Result<bool, StoreError> {
        Ok(self
            .store
            .treasury_history_load()
            .await?
            .is_none_or(|load| now - load.checked_at >= max_age))
    }

    /// Baixa o CSV (condicional às marcas da última carga completa) e grava
    /// todas as linhas, em lotes. Não pega a vez: quem chama decide.
    pub async fn load(&self, now: OffsetDateTime) -> Result<ArchiveReport, ArchiveError> {
        let known = self
            .store
            .treasury_history_load()
            .await?
            .filter(|load| load.loaded_at.is_some())
            .map(|load| load.file);
        let path = self.feed.csv_path().await;
        let (mut lines, file) = match self
            .feed
            .open_csv(&path, known.as_ref(), LOAD_TIMEOUT)
            .await?
        {
            Opened::NotModified => {
                self.store.touch_treasury_history_load(now).await?;
                return Ok(ArchiveReport::Unchanged);
            }
            Opened::Changed(lines, file) => (lines, file),
        };
        let mut board = ArchiveBoard::new(self.batch);
        let mut written = 0;
        while let Some(line) = lines.next_line().await? {
            board.push_line(&line)?;
            if board.ready() {
                written += self.store.upsert_treasury_history(&board.take()).await?;
            }
        }
        written += self.store.upsert_treasury_history(&board.take()).await?;
        if !board.unknown_titles().is_empty() {
            tracing::warn!(titles = ?board.unknown_titles(), "tipos de titulo do tesouro que o prumo nao conhece");
        }
        let summary = board.finish()?;
        if summary.unreadable > 0 {
            tracing::warn!(
                rows = summary.unreadable,
                "linhas do historico do tesouro ilegiveis"
            );
        }
        self.store
            .save_treasury_history_load(&file, &summary, now)
            .await?;
        Ok(ArchiveReport::Loaded { summary, written })
    }

    /// A rodada periódica, até o processo encerrar. Falhar não derruba nada:
    /// o que já foi gravado fica, e a próxima conferência tenta de novo.
    pub fn spawn(
        self: Arc<Self>,
        check_every: Duration,
        max_age: time::Duration,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(check_every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.run_if_stale(OffsetDateTime::now_utc(), max_age).await {
                    Ok(Some(ArchiveReport::Loaded { summary, written })) => tracing::info!(
                        rows = summary.rows,
                        written,
                        bonds = summary.bonds,
                        first = %summary.first,
                        last = %summary.last,
                        "historico do tesouro carregado"
                    ),
                    Ok(Some(ArchiveReport::Unchanged) | None) => {}
                    Err(error) => {
                        tracing::warn!(error = %error, "historico do tesouro nao carregado");
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    const HEADER: &str = "Tipo Titulo;Data Vencimento;Data Base;Taxa Compra Manha;Taxa Venda Manha;PU Compra Manha;PU Venda Manha;PU Base Manha";

    fn board_of(lines: &[&str], batch: usize) -> (ArchiveBoard, Vec<TreasuryRow>) {
        let mut board = ArchiveBoard::new(batch);
        let mut rows = Vec::new();
        for line in lines {
            board.push_line(line).unwrap();
            if board.ready() {
                rows.extend(board.take());
            }
        }
        rows.extend(board.take());
        (board, rows)
    }

    #[test]
    fn keeps_every_row_of_every_bond_including_matured_ones() {
        let (board, rows) = board_of(
            &[
                HEADER,
                "Tesouro Selic;01/03/2029;19/11/2026;0,05;0,06;20320,65;20305,65;20305,65\r\n",
                "Tesouro Selic;01/03/2029;18/11/2026;0,05;0,06;20310,33;20295,34;20295,34",
                // Venceu em 2008: entra também.
                "Tesouro Prefixado;01/01/2008;03/01/2006;16,02;16,07;745,97;745,34;744,90",
                // Fora de venda e sem resgate no dia: os preços ficam nulos;
                // a taxa negativa entra como veio.
                "Tesouro IPCA+ com Juros Semestrais;15/08/2020;14/08/2020;-1,78;-1,66;0,00;0,00;3407,83",
                "",
            ],
            2,
        );
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].symbol, "TD-SELIC-20290301");
        assert_eq!(
            rows[0].day,
            TreasuryDay {
                date: date!(2026 - 11 - 19),
                buy_rate: Some(dec!(0.05)),
                sell_rate: Some(dec!(0.06)),
                buy_price: Some(dec!(20320.65)),
                sell_price: Some(dec!(20305.65)),
                base_price: Some(dec!(20305.65)),
            }
        );
        assert_eq!(rows[2].symbol, "TD-PRE-20080101");
        assert_eq!(rows[2].day.sell_price, Some(dec!(745.34)));
        let closed = &rows[3];
        assert_eq!(closed.symbol, "TD-IPCAJS-20200815");
        assert_eq!(closed.day.buy_rate, Some(dec!(-1.78)));
        assert_eq!(closed.day.buy_price, None);
        assert_eq!(closed.day.sell_price, None);
        assert_eq!(closed.day.base_price, Some(dec!(3407.83)));
        assert_eq!(
            board.finish().unwrap(),
            ArchiveSummary {
                first: date!(2006 - 01 - 03),
                last: date!(2026 - 11 - 19),
                bonds: 3,
                rows: 4,
                unreadable: 0,
            }
        );
    }

    #[test]
    fn batches_have_the_asked_size() {
        let mut board = ArchiveBoard::new(2);
        board.push_line(HEADER).unwrap();
        board
            .push_line("Tesouro Selic;01/03/2029;19/11/2026;0,05;0,06;1,00;1,00;1,00")
            .unwrap();
        assert!(!board.ready());
        board
            .push_line("Tesouro Selic;01/03/2029;18/11/2026;0,05;0,06;1,00;1,00;1,00")
            .unwrap();
        assert!(board.ready());
        assert_eq!(board.take().len(), 2);
        assert!(!board.ready());
        assert!(board.take().is_empty());
        // Lote zero vira um.
        assert_eq!(ArchiveBoard::new(0).batch, 1);
    }

    #[test]
    fn counts_unreadable_rows_and_names_unknown_types() {
        let (board, rows) = board_of(
            &[
                HEADER,
                "Tesouro Selic;01/03/2029;19/11/2026;0,05;0,06;20320,65;20305,65;20305,65",
                "Tesouro Selic;01/03/2028;sem data;0,05;0,06;1;1;1",
                "Tesouro Selic;01/03/2027;19/11/2026;0,05;0,06;20320,65;abc;20332,84",
                "Tesouro Selic;curto",
                "Tesouro Novo;01/01/2040;19/11/2026;1;1;1;1;1",
                // Taxa ilegível: a linha entra, sem a taxa.
                "Tesouro Selic;01/03/2031;19/11/2026;x;0,06;20251,92;20232,91;20232,91",
            ],
            BATCH,
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].day.buy_rate, None);
        assert_eq!(rows[1].day.sell_rate, Some(dec!(0.06)));
        assert_eq!(
            board.unknown_titles().iter().collect::<Vec<_>>(),
            ["Tesouro Novo"]
        );
        let summary = board.finish().unwrap();
        assert_eq!((summary.rows, summary.unreadable, summary.bonds), (2, 3, 2));
    }

    #[test]
    fn columns_are_found_by_name_and_the_optional_ones_may_be_missing() {
        let (board, rows) = board_of(
            &[
                "\u{feff}Extra;Tipo Título;PU Venda Manhã;Data Base;Data Vencimento",
                "x;Tesouro Renda+ Aposentadoria Extra;1974,09;19/11/2026;15/12/2049",
            ],
            BATCH,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].symbol, "TD-RENDA-20491215");
        assert_eq!(rows[0].day.sell_price, Some(dec!(1974.09)));
        assert_eq!(rows[0].day.buy_rate, None);
        assert_eq!(rows[0].day.base_price, None);
        assert_eq!(board.finish().unwrap().rows, 1);
    }

    #[test]
    fn a_file_without_header_or_rows_is_an_error() {
        assert!(matches!(
            ArchiveBoard::new(BATCH).finish(),
            Err(FeedError::Malformed(_))
        ));
        let mut board = ArchiveBoard::new(BATCH);
        assert!(board.push_line("<html>erro</html>").is_err());
        let (only_header, _) = board_of(&[HEADER], BATCH);
        assert!(matches!(only_header.finish(), Err(FeedError::Malformed(_))));
        let error = Columns::from_header("Tipo Titulo;Data Vencimento;Data Base").unwrap_err();
        assert!(error.to_string().contains("pu venda manha"), "{error}");
    }
}
