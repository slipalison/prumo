//! Mercado: a tarefa que mantém o universo de ações e FIIs da B3 e a tabela
//! pronta do rastreador (docs/mercado.md).
//!
//! Uma rodada por hora, três passos, cada um falhando sozinho (o gravado
//! continua valendo):
//!
//! 1. **Pregões.** Os arquivos diários da COTAHIST que faltam nos últimos 45
//!    dias de pregão (o primeiro preenchimento lê ~30 arquivos de ~600 KB;
//!    depois, um por dia). Lido em memória e descartado: só ficam os papéis do
//!    universo, ~800 linhas por pregão. Depois, o preenchimento dos pregões
//!    mais velhos, de 46 a [`HISTORY_DAYS`] dias atrás (o retorno de 12 meses
//!    precisa deles): até [`BACKFILL_PER_ROUND`] arquivos por rodada, do mais
//!    velho para o mais novo, um por vez. A série guardada é a de
//!    [`KEEP_DAYS`], a mesma para os ETFs do arquivo (o fechamento e o volume:
//!    o questionário de ETF lê 30 pregões; o ETF como benchmark do retorno no
//!    período, 13 meses). Pregão lido com uma versão do universo anterior
//!    ([`UNIVERSE_VERSION`]) é lido de novo, até [`UNIVERSE_REREAD_PER_ROUND`]
//!    por rodada, para o papel que a regra nova aceita ganhar o histórico; e o
//!    lido sem os ETFs guardados (por uma versão anterior), só para eles, até
//!    [`ETF_REREAD_PER_ROUND`] por rodada.
//! 2. **Emissores.** A página pública de cada emissor do universo na B3, a cada
//!    3 dias: número de ações, código CVM (os fundamentos passam a ler os
//!    balanços dessa companhia), os proventos e os eventos em ações que a
//!    página lista (~12 meses), acumulados entre leituras. Uma pausa entre
//!    pedidos, como nas outras buscas na B3.
//! 3. **A tabela.** Refeita quando chega pregão novo, quando um emissor foi
//!    lido, quando um índice guardado ficou mais novo que o do retorno no
//!    período, ou a cada 6 horas (os balanços da CVM mudam sem aviso), em
//!    lotes de 50 papéis (os fundamentos de cada lote são lidos do banco e
//!    soltos). Antes de refazer, os índices de referência do retorno no
//!    período ([`RETURN_INDEXES`]) e o CDI são completados até o pregão da
//!    tabela (com as fontes de cotação ligadas; [`crate::index_sync`]). O
//!    retorno no período ([`returns`]) é trocado na mesma transação da tabela.
//!
//! A renda por cota do universo (`market_income`) é de outra tarefa
//! ([`income::IncomeTask`]), que refaz quando o dado que ela lê muda.
//!
//! Duas réplicas: cada pregão, cada emissor e a tabela são reservados no banco.

pub mod b3;
pub mod income;
pub mod returns;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime, UtcOffset};

use self::b3::{IssuerSource, SessionSource};
use crate::domain::asset_class::AssetClass;
use crate::domain::ceiling::CeilingChoice;
use crate::domain::income::today_in_brazil;
use crate::domain::market::{
    average_liquidity, distinct_dividends, parse_cotahist, parse_cotahist_etfs, screen_row,
    Classification, Kind, ScreenInput, ScreenRow, LIQUIDITY_SESSIONS, UNIVERSE_VERSION,
};
use crate::domain::returns::ABSENT_TRIES;
use crate::domain::sector::SectorSource;
use crate::domain::tax::calendar::is_trading_day;
use crate::domain::tax_book::TaxInstrument;
use crate::fundamentals::FundamentalsService;
use crate::history::{HistoryProvider, IndexCode};
use crate::index_sync::{self, Revise, Want};
use crate::store::market::{IssuerState, ScreenRun, SessionState, UniverseQuote};
use crate::store::{Asset, Store, StoreError};

pub const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);
/// Quantos dias de calendário para trás a tarefa procura pregão faltando.
pub const SESSION_WINDOW_DAYS: i64 = 45;
/// O que fica guardado da série (o resto é apagado): o que o retorno de 12
/// meses precisa ([`HISTORY_DAYS`]).
pub const KEEP_DAYS: i64 = HISTORY_DAYS;
/// Pregões relidos só para os ETFs por rodada (os lidos por uma versão que
/// deixava o ETF de fora ou guardava só 120 dias), do mais novo ao mais
/// velho: ~200 na primeira vez, umas 5 rodadas.
pub const ETF_REREAD_PER_ROUND: usize = 40;
/// Pregões relidos por rodada para o universo (os lidos com uma versão do
/// universo anterior, [`UNIVERSE_VERSION`]), do mais novo ao mais velho, no
/// mesmo ritmo da releitura dos ETFs: os ~290 da janela guardada em umas 8
/// rodadas.
pub const UNIVERSE_REREAD_PER_ROUND: usize = 40;
/// Pregões antigos (de 46 a [`KEEP_DAYS`] dias atrás) lidos por rodada no
/// preenchimento: ~40 arquivos de ~600 KB, um por vez. O primeiro
/// preenchimento (~250 pregões) leva umas 7 rodadas.
pub const BACKFILL_PER_ROUND: usize = 40;
/// Pregão que não veio (feriado fora do calendário, arquivo atrasado): tenta de
/// novo depois disto, nos últimos dias.
pub const ABSENT_RETRY: time::Duration = time::Duration::hours(3);
pub const ABSENT_RETRY_DAYS: i64 = 5;
/// O pregão mais velho que isso sem arquivo (o do preenchimento) é pedido de
/// novo até a B3 responder [`ABSENT_TRIES`] vezes que não há arquivo, com
/// esta folga entre um pedido e outro: um 404 de uma hora não vira feriado
/// para sempre.
pub const ABSENT_OLD_RETRY: time::Duration = time::Duration::hours(12);
pub const FAILED_RETRY: time::Duration = time::Duration::hours(1);
/// A B3 publica o arquivo do dia no começo da noite.
pub const PUBLISHED_AT_HOUR: u8 = 20;
/// O emissor é lido de novo depois disto (proventos novos, ações novas).
pub const ISSUER_TTL: time::Duration = time::Duration::days(3);
pub const ISSUER_RETRY: time::Duration = time::Duration::hours(6);
/// Teto de emissores lidos por rodada (o universo tem ~800).
pub const MAX_ISSUERS_PER_ROUND: usize = 400;
/// A tabela é refeita no máximo a cada... e no mínimo a cada...
pub const SCREEN_MAX_AGE: time::Duration = time::Duration::hours(6);
pub const CLAIM_FOR: time::Duration = time::Duration::minutes(30);
/// A releitura de um pregão só para os ETFs: com falha, espera isto.
pub const ETF_CLAIM_FOR: time::Duration = time::Duration::hours(6);
/// A releitura de um pregão para o universo: com falha, a mesma espera.
pub const UNIVERSE_CLAIM_FOR: time::Duration = ETF_CLAIM_FOR;
/// Pausa entre dois pedidos à B3.
pub const PAUSE: Duration = Duration::from_millis(800);
/// Papéis por lote no refazer da tabela.
const BATCH: usize = 50;
/// Quantos dias de calendário de história o retorno no período precisa: os
/// 12 meses, os 10 pregões de folga antes da data-base e um mês a mais para
/// saber se o papel já negociava antes dela (docs/mercado.md).
pub const HISTORY_DAYS: i64 = 420;
/// Os índices de referência do retorno no período do Rastreador, e o CDI.
pub const RETURN_INDEXES: [IndexCode; 6] = [
    IndexCode::Ibov,
    IndexCode::Ifix,
    IndexCode::Smll,
    IndexCode::Idiv,
    IndexCode::Ibxx,
    IndexCode::Cdi,
];

fn brazil(now: OffsetDateTime) -> OffsetDateTime {
    UtcOffset::from_hms(-3, 0, 0).map_or(now, |offset| now.to_offset(offset))
}

/// Dia de pregão pelo calendário do Prumo; ano fora da tabela, dia útil.
fn trading_day(date: Date) -> bool {
    is_trading_day(date).unwrap_or_else(|_| {
        !matches!(
            date.weekday(),
            time::Weekday::Saturday | time::Weekday::Sunday
        )
    })
}

/// O pregão anterior a `date` pelo calendário.
fn previous_session(date: Date) -> Date {
    let mut day = date;
    for _ in 0..10 {
        day = day.previous_day().unwrap_or(day);
        if trading_day(day) {
            break;
        }
    }
    day
}

/// O que o refazer da tabela quer dos índices: os últimos [`HISTORY_DAYS`]
/// dias até o pregão `latest` da tabela; o CDI, até o pregão anterior (a taxa
/// de um dia rende até o pregão seguinte e sai no dia seguinte). Nada depois
/// disso: a tabela não usa, e o pedido de um dia que a fonte ainda não
/// publicou se repetiria a cada rodada.
pub fn index_wants(latest: Date, today: Date) -> Vec<Want> {
    RETURN_INDEXES
        .into_iter()
        .map(|code| Want {
            code,
            start: today - time::Duration::days(HISTORY_DAYS),
            floor: true,
            to: if code == IndexCode::Cdi {
                previous_session(latest)
            } else {
                latest
            },
        })
        .collect()
}

/// Se o pregão `date` precisa ser lido agora.
pub fn session_due(date: Date, state: Option<&SessionState>, now: OffsetDateTime) -> bool {
    let local = brazil(now);
    let today = local.date();
    if date > today || !trading_day(date) {
        return false;
    }
    if date == today && local.hour() < PUBLISHED_AT_HOUR {
        return false;
    }
    let Some(state) = state else {
        return true;
    };
    let since =
        |at: Option<OffsetDateTime>, wait: time::Duration| at.is_none_or(|at| now - at >= wait);
    match state.status.as_str() {
        "read" => false,
        "absent" if (today - date).whole_days() <= ABSENT_RETRY_DAYS => {
            since(state.attempted_at, ABSENT_RETRY)
        }
        "absent" => {
            state.absent_tries < ABSENT_TRIES && since(state.attempted_at, ABSENT_OLD_RETRY)
        }
        "failed" => since(state.attempted_at, FAILED_RETRY),
        _ => true,
    }
}

/// Os pregões a ler agora, do mais novo para o mais velho.
pub fn sessions_due(states: &HashMap<Date, SessionState>, now: OffsetDateTime) -> Vec<Date> {
    let today = brazil(now).date();
    (0..=SESSION_WINDOW_DAYS)
        .map(|back| today - time::Duration::days(back))
        .filter(|date| session_due(*date, states.get(date), now))
        .collect()
}

/// Os pregões antigos a preencher agora (de `SESSION_WINDOW_DAYS + 1` a
/// [`KEEP_DAYS`] dias atrás), do mais velho para o mais novo (as datas-base
/// dos retornos vêm primeiro), até `limit`. A regra de cada dia é a de
/// [`session_due`]: lido nunca de novo; ausente (404) de novo a cada
/// [`ABSENT_OLD_RETRY`] até [`ABSENT_TRIES`] respostas sem arquivo (aí vale:
/// feriado, ou pregão cujo arquivo a B3 não tem mais); falha, depois de uma
/// hora.
pub fn backfill_due(
    states: &HashMap<Date, SessionState>,
    now: OffsetDateTime,
    limit: usize,
) -> Vec<Date> {
    let today = brazil(now).date();
    (SESSION_WINDOW_DAYS + 1..=KEEP_DAYS)
        .rev()
        .map(|back| today - time::Duration::days(back))
        .filter(|date| session_due(*date, states.get(date), now))
        .take(limit)
        .collect()
}

/// Os pregões desde `since` lidos sem os ETFs guardados (por uma versão
/// anterior; `SessionState::etf_read`), do mais novo ao mais velho.
pub fn etf_sessions_due(states: &HashMap<Date, SessionState>, since: Date) -> Vec<Date> {
    let mut due: Vec<Date> = states
        .iter()
        .filter(|(d, s)| **d >= since && s.status == "read" && !s.etf_read)
        .map(|(d, _)| *d)
        .collect();
    due.sort_unstable_by(|a, b| b.cmp(a));
    due
}

/// Os pregões desde `since` lidos com uma versão do universo anterior à de
/// agora ([`UNIVERSE_VERSION`]; `SessionState::universe_version`), do mais
/// novo ao mais velho: a liquidez e o fim da janela do retorno vêm primeiro.
pub fn universe_sessions_due(states: &HashMap<Date, SessionState>, since: Date) -> Vec<Date> {
    let mut due: Vec<Date> = states
        .iter()
        .filter(|(d, s)| {
            **d >= since && s.status == "read" && s.universe_version < UNIVERSE_VERSION
        })
        .map(|(d, _)| *d)
        .collect();
    due.sort_unstable_by(|a, b| b.cmp(a));
    due
}

/// Se o emissor precisa ser lido agora: nunca lido ou lido há mais de
/// [`ISSUER_TTL`], e sem falha nas últimas [`ISSUER_RETRY`].
pub fn issuer_due(state: Option<&IssuerState>, now: OffsetDateTime) -> bool {
    let failed_recently =
        state.is_some_and(|s| s.failed && s.attempted_at.is_some_and(|at| now - at < ISSUER_RETRY));
    let stale = state
        .and_then(|s| s.fetched_at)
        .is_none_or(|at| now - at >= ISSUER_TTL);
    stale && !failed_recently
}

/// Se a tabela do rastreador precisa ser refeita: a rodada mudou o que ela
/// usa (ou um índice guardado ficou mais novo que o do retorno no período,
/// `Store::market_returns_behind`), há pregão mais novo que o dela, ou ela
/// passou de [`SCREEN_MAX_AGE`].
pub fn screen_due(changed: bool, run: &ScreenRun, latest: Date, now: OffsetDateTime) -> bool {
    changed
        || run.session.is_none_or(|s| s < latest)
        || run.computed_at.is_none_or(|at| now - at >= SCREEN_MAX_AGE)
}

/// Os emissores a ler agora: nunca lidos primeiro, depois os mais velhos; o
/// que falhou há pouco espera.
pub fn issuers_due(
    universe: &[(String, &'static str)],
    states: &HashMap<String, IssuerState>,
    now: OffsetDateTime,
    limit: usize,
) -> Vec<(String, &'static str)> {
    let mut due: Vec<(Option<OffsetDateTime>, String, &'static str)> = universe
        .iter()
        .filter_map(|(issuer, venue)| {
            let state = states.get(issuer);
            issuer_due(state, now)
                .then(|| (state.and_then(|s| s.fetched_at), issuer.clone(), *venue))
        })
        .collect();
    due.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    due.into_iter()
        .take(limit)
        .map(|(_, issuer, venue)| (issuer, venue))
        .collect()
}

/// O ativo "de mentira" (sem id, sem quantidade) para ler os fundamentos de um
/// papel fora da carteira pelo mesmo caminho da carteira.
pub fn probe_asset(symbol: &str, kind: Kind) -> Asset {
    let class = if kind == Kind::Fund {
        AssetClass::BrReits
    } else {
        AssetClass::BrStocks
    };
    Asset {
        id: uuid::Uuid::nil(),
        asset_class: class,
        symbol: Some(symbol.to_owned()),
        display_name: symbol.to_owned(),
        quantity: Decimal::ZERO,
        manual_price: None,
        score_override: None,
        listed_on_b3: true,
        treasury: false,
        ceiling: CeilingChoice::None,
        tax_instrument: TaxInstrument::default_for(class, true, Some(symbol), symbol),
        tax_instrument_custom: false,
        checklist_choice: None,
    }
}

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoundReport {
    pub sessions_read: usize,
    /// Pregões antigos lidos no preenchimento ([`backfill_due`]).
    pub sessions_backfilled: usize,
    /// Pregões lidos de novo só para os ETFs.
    pub etf_sessions_read: usize,
    /// Pregões lidos de novo para o universo ([`universe_sessions_due`]).
    pub universe_sessions_read: usize,
    pub sessions_absent: usize,
    pub sessions_failed: usize,
    pub issuers_fetched: usize,
    pub issuers_failed: usize,
    /// Linhas da tabela refeita; `None` se não foi refeita.
    pub screen_rows: Option<usize>,
}

pub struct MarketService {
    store: Store,
    sessions: Option<Arc<dyn SessionSource>>,
    issuers: Option<Arc<dyn IssuerSource>>,
    fundamentals: Option<Arc<FundamentalsService>>,
    history: Option<Arc<dyn HistoryProvider>>,
    pause: Duration,
    backfill: usize,
}

impl MarketService {
    pub fn new(
        store: Store,
        sessions: Arc<dyn SessionSource>,
        issuers: Arc<dyn IssuerSource>,
    ) -> Self {
        Self {
            store,
            sessions: Some(sessions),
            issuers: Some(issuers),
            fundamentals: None,
            history: None,
            pause: PAUSE,
            backfill: BACKFILL_PER_ROUND,
        }
    }

    /// A fonte dos índices de referência (com `QUOTES_ENABLED`): o refazer da
    /// tabela completa os índices do retorno no período antes de montar.
    pub fn with_history(mut self, history: Arc<dyn HistoryProvider>) -> Self {
        self.history = Some(history);
        self
    }

    /// Avisa os fundamentos quando uma companhia nova do universo ganha código
    /// CVM (eles passam a ler os balanços dela na próxima rodada).
    pub fn with_fundamentals(mut self, fundamentals: Arc<FundamentalsService>) -> Self {
        self.fundamentals = Some(fundamentals);
        self
    }

    /// Pausa entre pedidos à B3 (os testes usam zero).
    pub fn with_pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }

    /// Pregões antigos lidos por rodada no preenchimento (padrão
    /// [`BACKFILL_PER_ROUND`]; os testes que olham só a janela recente usam
    /// zero).
    pub fn with_backfill(mut self, per_round: usize) -> Self {
        self.backfill = per_round;
        self
    }

    async fn sync_sessions(&self, now: OffsetDateTime, report: &mut RoundReport) {
        let Some(source) = &self.sessions else {
            return;
        };
        let today = brazil(now).date();
        let from = today - time::Duration::days(KEEP_DAYS);
        let states = match self.store.market_sessions(from).await {
            Ok(states) => states,
            Err(error) => {
                tracing::error!(error = %error, "pregoes ilegiveis");
                return;
            }
        };
        let mut first = true;
        for date in sessions_due(&states, now) {
            if !self.claim_session(date, now).await {
                continue;
            }
            if !first {
                tokio::time::sleep(self.pause).await;
            }
            first = false;
            let outcome = self.read_session(source.as_ref(), date, now).await;
            count_session(report, date, outcome);
        }
        // O universo antes dos ETFs: a releitura dele grava os ETFs do mesmo
        // arquivo, e o pregão não é baixado duas vezes.
        self.reread_universe_sessions(source.as_ref(), &states, now, &mut first, report)
            .await;
        self.reread_etf_sessions(source.as_ref(), &states, now, &mut first, report)
            .await;
        self.backfill_sessions(source.as_ref(), &states, now, &mut first, report)
            .await;
        if let Err(error) = self.store.prune_market(from).await {
            tracing::error!(error = %error, "serie antiga nao apagada");
        }
    }

    /// O preenchimento dos pregões antigos ([`backfill_due`]): um arquivo por
    /// vez, com a mesma reserva e o mesmo registro dos recentes (os ETFs
    /// entram com o pregão).
    async fn backfill_sessions(
        &self,
        source: &dyn SessionSource,
        states: &HashMap<Date, SessionState>,
        now: OffsetDateTime,
        first: &mut bool,
        report: &mut RoundReport,
    ) {
        for date in backfill_due(states, now, self.backfill) {
            if !self.claim_session(date, now).await {
                continue;
            }
            if !*first {
                tokio::time::sleep(self.pause).await;
            }
            *first = false;
            let outcome = self.read_session(source, date, now).await;
            if matches!(outcome, Ok("read")) {
                report.sessions_backfilled += 1;
            } else {
                count_session(report, date, outcome);
            }
        }
    }

    /// Reserva o pregão para esta réplica (`false`: outra réplica o tem, a
    /// reserva falhou ou ele já foi conferido).
    async fn claim_session(&self, date: Date, now: OffsetDateTime) -> bool {
        let fresh = match self.store.claim_market_session(date, now, CLAIM_FOR).await {
            Ok(Some(fresh)) => fresh,
            Ok(None) => return false,
            Err(error) => {
                tracing::error!(error = %error, "reserva do pregao falhou");
                return false;
            }
        };
        // A lista lida no começo pode estar velha: outra réplica pode ter
        // conferido este pregão e soltado a reserva nesse meio-tempo.
        if !session_due(date, Some(&fresh), now) {
            if let Err(error) = self.store.release_market_session(date).await {
                tracing::error!(error = %error, "reserva do pregao nao solta");
            }
            return false;
        }
        true
    }

    /// Baixa o pregão e grava o que deu: `"read"`, `"absent"` ou `"failed"`
    /// (com os ETFs do arquivo).
    async fn read_session(
        &self,
        source: &dyn SessionSource,
        date: Date,
        now: OffsetDateTime,
    ) -> Result<&'static str, StoreError> {
        match source.session(date).await {
            Ok(None) => self
                .store
                .record_market_session(date, "absent", None, now)
                .await
                .map(|()| "absent"),
            Ok(Some(text)) => self.save_session_file(date, &text, now).await,
            Err(reason) => {
                tracing::warn!(date = %date, reason = %reason, "pregao nao lido");
                self.store
                    .record_market_session(date, "failed", Some(&reason), now)
                    .await
                    .map(|()| "failed")
            }
        }
    }

    /// O arquivo do pregão baixado: as cotações (e os ETFs) quando ele tem
    /// papéis, a falha com o motivo quando não tem ou está ilegível.
    async fn save_session_file(
        &self,
        date: Date,
        text: &[u8],
        now: OffsetDateTime,
    ) -> Result<&'static str, StoreError> {
        let reason = match parse_cotahist(text, Some(date)) {
            Ok((_, quotes)) if !quotes.is_empty() => {
                let saved = self
                    .store
                    .save_market_session(date, &quotes, now)
                    .await
                    .map(|()| "read");
                if saved.is_ok() {
                    self.save_etfs(date, text).await;
                    self.save_history(date, text, now).await;
                }
                return saved;
            }
            Ok(_) => "arquivo sem papeis".to_owned(),
            Err(reason) => reason.to_string(),
        };
        self.store
            .record_market_session(date, "failed", Some(&reason), now)
            .await
            .map(|()| "failed")
    }

    /// Pregão lido com uma versão do universo anterior ([`UNIVERSE_VERSION`]):
    /// lido de novo inteiro (o universo e os ETFs do arquivo, como na leitura
    /// de sempre), em toda a janela guardada, do mais novo ao mais velho, até
    /// [`UNIVERSE_REREAD_PER_ROUND`]. O que já estava guardado do pregão sai do
    /// mesmo arquivo; o papel que a regra nova aceita ganha o histórico.
    /// Falha só vai ao log: o pregão continua lido como estava e é tentado de
    /// novo depois da reserva ([`UNIVERSE_CLAIM_FOR`]).
    async fn reread_universe_sessions(
        &self,
        source: &dyn SessionSource,
        states: &HashMap<Date, SessionState>,
        now: OffsetDateTime,
        first: &mut bool,
        report: &mut RoundReport,
    ) {
        let since = brazil(now).date() - time::Duration::days(KEEP_DAYS);
        for date in universe_sessions_due(states, since)
            .into_iter()
            .take(UNIVERSE_REREAD_PER_ROUND)
        {
            match self
                .store
                .claim_universe_session(date, UNIVERSE_VERSION, now, UNIVERSE_CLAIM_FOR)
                .await
            {
                Ok(true) => {}
                Ok(false) => continue,
                Err(error) => {
                    tracing::error!(error = %error, "reserva do pregao do universo falhou");
                    continue;
                }
            }
            if !*first {
                tokio::time::sleep(self.pause).await;
            }
            *first = false;
            match source.session(date).await {
                Ok(Some(text)) => match self.save_session_file(date, &text, now).await {
                    Ok("read") => report.universe_sessions_read += 1,
                    Ok(outcome) => {
                        tracing::warn!(date = %date, outcome, "pregao do universo nao relido")
                    }
                    Err(error) => {
                        tracing::error!(date = %date, error = %error, "pregao do universo nao gravado")
                    }
                },
                Ok(None) => tracing::warn!(date = %date, "pregao lido sumiu da b3"),
                Err(reason) => {
                    tracing::warn!(date = %date, reason = %reason, "pregao do universo nao lido")
                }
            }
        }
    }

    /// Pregão lido sem os ETFs guardados (por uma versão anterior, que os
    /// deixava de fora ou apagava o que passava de 120 dias): lido de novo só
    /// para eles, em toda a janela guardada, até [`ETF_REREAD_PER_ROUND`].
    async fn reread_etf_sessions(
        &self,
        source: &dyn SessionSource,
        states: &HashMap<Date, SessionState>,
        now: OffsetDateTime,
        first: &mut bool,
        report: &mut RoundReport,
    ) {
        let since = brazil(now).date() - time::Duration::days(KEEP_DAYS);
        for date in etf_sessions_due(states, since)
            .into_iter()
            .take(ETF_REREAD_PER_ROUND)
        {
            match self.store.claim_etf_session(date, now, ETF_CLAIM_FOR).await {
                Ok(true) => {}
                Ok(false) => continue,
                Err(error) => {
                    tracing::error!(error = %error, "reserva do pregao dos etfs falhou");
                    continue;
                }
            }
            if !*first {
                tokio::time::sleep(self.pause).await;
            }
            *first = false;
            match source.session(date).await {
                Ok(Some(text)) => {
                    if self.save_etfs(date, &text).await {
                        report.etf_sessions_read += 1;
                    }
                }
                Ok(None) => tracing::warn!(date = %date, "pregao lido sumiu da b3"),
                Err(reason) => {
                    tracing::warn!(date = %date, reason = %reason, "pregao dos etfs nao lido")
                }
            }
        }
    }

    /// Os ETFs do arquivo do pregão (`true`: gravados). Falha só vai ao log:
    /// o pregão fica para a releitura.
    async fn save_etfs(&self, date: Date, text: &[u8]) -> bool {
        let saved = match parse_cotahist_etfs(text) {
            Ok(etfs) => self
                .store
                .save_etf_session(date, &etfs)
                .await
                .map_err(|e| e.to_string()),
            Err(reason) => Err(reason.to_string()),
        };
        match saved {
            Ok(()) => true,
            Err(reason) => {
                tracing::warn!(date = %date, reason = %reason, "etfs do pregao nao gravados");
                false
            }
        }
    }

    /// O pregão no histórico desde 1995 (`b3_history`). Falha só vai ao log:
    /// a tarefa do histórico relê o pregão que faltar.
    async fn save_history(&self, date: Date, text: &[u8], now: OffsetDateTime) {
        if let Err(reason) = crate::b3_history::save_session(&self.store, date, text, now).await {
            tracing::warn!(date = %date, reason = %reason, "pregao nao gravado no historico");
        }
    }

    async fn sync_issuers(&self, now: OffsetDateTime, report: &mut RoundReport) {
        let Some(source) = &self.issuers else {
            return;
        };
        let since = brazil(now).date() - time::Duration::days(SESSION_WINDOW_DAYS);
        let (universe, states) = match (
            self.store.market_universe_issuers(since).await,
            self.store.market_issuer_states().await,
        ) {
            (Ok(universe), Ok(states)) => (universe, states),
            (Err(error), _) | (_, Err(error)) => {
                tracing::error!(error = %error, "emissores do universo ilegiveis");
                return;
            }
        };
        let mut first = true;
        let mut new_codes = false;
        for (issuer, venue) in issuers_due(&universe, &states, now, MAX_ISSUERS_PER_ROUND) {
            let fresh = match self
                .store
                .claim_market_issuer(&issuer, venue, now, CLAIM_FOR)
                .await
            {
                Ok(Some(fresh)) => fresh,
                Ok(None) => continue,
                Err(error) => {
                    tracing::error!(error = %error, "reserva do emissor falhou");
                    continue;
                }
            };
            // A decisão que vale é a tomada com o estado lido ao reservar.
            if !issuer_due(Some(&fresh), now) {
                if let Err(error) = self.store.release_market_issuer(&issuer).await {
                    tracing::error!(error = %error, "reserva do emissor nao solta");
                }
                continue;
            }
            if !first {
                tokio::time::sleep(self.pause).await;
            }
            first = false;
            match source.issuer(&issuer, venue).await {
                Ok(facts) => {
                    let had_code = fresh.fetched_at.is_some();
                    match self.store.save_market_issuer(&issuer, &facts, now).await {
                        Ok(()) => {
                            report.issuers_fetched += 1;
                            new_codes |= facts.cvm_code.is_some() && !had_code;
                        }
                        Err(error) => {
                            report.issuers_failed += 1;
                            tracing::error!(issuer = %issuer, error = %error, "emissor nao gravado");
                        }
                    }
                }
                Err(reason) => {
                    report.issuers_failed += 1;
                    tracing::warn!(issuer = %issuer, reason = %reason, "emissor indisponivel na B3");
                    if let Err(error) = self
                        .store
                        .record_market_issuer_failure(&issuer, &reason, now)
                        .await
                    {
                        tracing::error!(error = %error, "falha do emissor nao registrada");
                    }
                }
            }
        }
        if new_codes {
            if let Some(fundamentals) = &self.fundamentals {
                fundamentals.wake();
            }
        }
    }

    /// Refaz a tabela do rastreador se venceu. `Ok(None)`: não precisou (ou
    /// outra réplica está refazendo).
    async fn refresh_screen(
        &self,
        now: OffsetDateTime,
        changed: bool,
    ) -> Result<Option<usize>, StoreError> {
        let sessions = self
            .store
            .market_read_sessions(LIQUIDITY_SESSIONS as i64)
            .await?;
        let Some(latest) = sessions.first().copied() else {
            return Ok(None);
        };
        let run = self.store.market_screen_run().await?;
        let behind = self.store.market_returns_behind().await?;
        if !screen_due(changed || behind, &run, latest, now) {
            return Ok(None);
        }
        let Some(fresh) = self.store.claim_market_screen(now, CLAIM_FOR).await? else {
            return Ok(None);
        };
        // A lida antes pode estar velha: outra réplica pode ter refeito a
        // tabela (e os retornos) e soltado a reserva nesse meio-tempo.
        let behind = self.store.market_returns_behind().await?;
        if !screen_due(changed || behind, &fresh, latest, now) {
            self.store.release_market_screen().await?;
            return Ok(None);
        }
        self.sync_indexes(latest, now).await;
        let built = match self.build_screen(&sessions, now).await {
            Ok(rows) => returns::build_returns(&self.store, &rows, latest)
                .await
                .map(|returns| (rows, returns)),
            Err(error) => Err(error),
        };
        let (rows, returns) = match built {
            Ok(built) => built,
            Err(error) => {
                self.store.release_market_screen().await?;
                return Err(error);
            }
        };
        self.store
            .replace_market_screen_and_returns(&rows, &returns, Some(latest), now)
            .await?;
        Ok(Some(rows.len()))
    }

    /// Completa os índices de referência até o pregão `latest` ([`index_wants`]).
    /// Falha vai ao log: a tabela sai com o que estiver guardado.
    async fn sync_indexes(&self, latest: Date, now: OffsetDateTime) {
        let Some(history) = &self.history else {
            return;
        };
        let wants = index_wants(latest, brazil(now).date());
        if let Err(error) =
            index_sync::sync(&self.store, history.as_ref(), &wants, now, Revise::No).await
        {
            tracing::error!(error = %error, "indices do rastreador nao gravados");
        }
    }

    /// Monta as linhas a partir do que está guardado (nada vai à rede).
    pub async fn build_screen(
        &self,
        sessions: &[Date],
        now: OffsetDateTime,
    ) -> Result<Vec<ScreenRow>, StoreError> {
        build_screen(&self.store, sessions, now).await
    }

    /// Uma rodada inteira.
    pub async fn round(&self, now: OffsetDateTime) -> RoundReport {
        let mut report = RoundReport::default();
        self.sync_sessions(now, &mut report).await;
        self.sync_issuers(now, &mut report).await;
        // Toda leitura que muda a série guardada refaz a tabela e o retorno
        // no período: o pregão novo, o antigo do preenchimento e as
        // releituras (o papel novo do universo, a série dos ETFs).
        let changed = report.sessions_read > 0
            || report.sessions_backfilled > 0
            || report.universe_sessions_read > 0
            || report.etf_sessions_read > 0
            || report.issuers_fetched > 0;
        match self.refresh_screen(now, changed).await {
            Ok(rows) => report.screen_rows = rows,
            Err(error) => tracing::error!(error = %error, "tabela do rastreador nao refeita"),
        }
        // A renda por cota do universo é da tarefa própria
        // (`income::IncomeTask`): a tabela nova muda a impressão do dado, e
        // ela refaz na volta seguinte.
        report
    }

    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let report = self.round(OffsetDateTime::now_utc()).await;
                tracing::info!(
                    sessions_read = report.sessions_read,
                    sessions_backfilled = report.sessions_backfilled,
                    universe_sessions_read = report.universe_sessions_read,
                    etf_sessions_read = report.etf_sessions_read,
                    sessions_failed = report.sessions_failed,
                    issuers_fetched = report.issuers_fetched,
                    issuers_failed = report.issuers_failed,
                    screen_rows = report.screen_rows,
                    "mercado conferido"
                );
            }
        })
    }
}

fn kind_of(quote: &UniverseQuote) -> Option<Kind> {
    Kind::parse(&quote.kind)
}

/// As linhas da tabela, em lotes: os fundamentos de cada lote são lidos pelo
/// caminho da carteira (`fundamentals_for_assets`) e soltos.
pub async fn build_screen(
    store: &Store,
    sessions: &[Date],
    now: OffsetDateTime,
) -> Result<Vec<ScreenRow>, StoreError> {
    let today = today_in_brazil(now);
    let quotes = store.market_universe_quotes(sessions).await?;
    let issuers: Vec<String> = quotes
        .iter()
        .map(|q| q.symbol.get(..4).unwrap_or(&q.symbol).to_owned())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let records = store.market_issuer_records(&issuers).await?;
    let isins: Vec<String> = quotes.iter().map(|q| q.isin.clone()).collect();
    // O DY lê a data com e o valor de cada linha, sem a idêntica repetida
    // (a parcela conta; `distinct_dividends`, a regra do retorno no período).
    let dividends: HashMap<String, Vec<(Date, Decimal)>> = store
        .market_dividends(&isins)
        .await?
        .into_iter()
        .map(|(isin, lines)| {
            let events = distinct_dividends(&lines)
                .into_iter()
                .map(|d| (d.record_date, d.rate))
                .collect();
            (isin, events)
        })
        .collect();
    let stock_events = store.market_stock_events(&isins).await?;
    let keys: Vec<(SectorSource, String)> = quotes
        .iter()
        .filter_map(|q| {
            let source = match kind_of(q)? {
                Kind::Fund => SectorSource::CvmReits,
                _ => SectorSource::B3Stocks,
            };
            Some((source, q.symbol.get(..4)?.to_owned()))
        })
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let sectors = store.sector_reference(&keys).await?;
    let empty: Vec<(Date, Decimal)> = Vec::new();
    let mut rows = Vec::with_capacity(quotes.len());
    for batch in quotes.chunks(BATCH) {
        let probes: Vec<Asset> = batch
            .iter()
            .filter_map(|q| kind_of(q).map(|k| probe_asset(&q.symbol, k)))
            .collect();
        let refs: Vec<&Asset> = probes.iter().collect();
        let fundamentals = store.fundamentals_for_assets(&refs).await?;
        for quote in batch {
            let (Some(kind), Some(price), Some(price_date)) =
                (kind_of(quote), quote.close, quote.close_date)
            else {
                continue;
            };
            let issuer = quote.symbol.get(..4).unwrap_or(&quote.symbol);
            let record = records.get(issuer);
            let source = if kind == Kind::Fund {
                SectorSource::CvmReits
            } else {
                SectorSource::B3Stocks
            };
            let classification = sectors
                .get(&(source, issuer.to_owned()))
                .map(|info| Classification {
                    sector: Some(info.sector.clone()),
                    subsector: info.subsector.clone(),
                    segment: info.segment.clone(),
                })
                .unwrap_or_default();
            let input = ScreenInput {
                symbol: &quote.symbol,
                kind,
                isin: &quote.isin,
                short_name: &quote.short_name,
                price,
                price_date,
                previous_close: quote.previous_close,
                liquidity: average_liquidity(&[quote.traded], sessions.len()),
                sessions: i32::try_from(sessions.len()).unwrap_or(i32::MAX),
                trading_name: record.and_then(|r| r.trading_name.as_deref()),
                fundamentals: fundamentals.get(&quote.symbol),
                classification,
                dividends: record.map(|_| dividends.get(&quote.isin).unwrap_or(&empty).as_slice()),
                stock_events: stock_events.get(&quote.isin).map_or(&[], Vec::as_slice),
                total_shares: record.and_then(|r| r.total_shares),
                today,
            };
            rows.push(screen_row(&input));
        }
    }
    Ok(rows)
}

/// Soma o desfecho de um pregão no relatório da rodada.
fn count_session(report: &mut RoundReport, date: Date, outcome: Result<&str, StoreError>) {
    match outcome {
        Ok("read") => report.sessions_read += 1,
        Ok("absent") => report.sessions_absent += 1,
        Ok(_) => report.sessions_failed += 1,
        Err(error) => {
            report.sessions_failed += 1;
            tracing::error!(date = %date, error = %error, "pregao nao gravado");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::{date, datetime};

    fn state(status: &str, ago: Option<time::Duration>, now: OffsetDateTime) -> SessionState {
        SessionState {
            status: status.to_owned(),
            attempted_at: ago.map(|a| now - a),
            etf_read: status == "read",
            absent_tries: i32::from(status == "absent"),
            universe_version: UNIVERSE_VERSION,
        }
    }

    #[test]
    fn a_session_is_read_once_after_it_is_published() {
        // Segunda, 30/11/2026, 15h em Brasília.
        let afternoon = datetime!(2026-11-30 18:00 UTC);
        let evening = datetime!(2026-11-30 23:30 UTC);
        let monday = date!(2026 - 11 - 30);
        assert!(!session_due(monday, None, afternoon));
        assert!(session_due(monday, None, evening));
        // Fim de semana e futuro, nunca.
        assert!(!session_due(date!(2026 - 11 - 29), None, evening));
        assert!(!session_due(date!(2026 - 12 - 01), None, evening));
        let friday = date!(2026 - 11 - 27);
        assert!(!session_due(
            friday,
            Some(&state("read", None, evening)),
            evening
        ));
        assert!(session_due(
            friday,
            Some(&state("pending", None, evening)),
            evening
        ));
        // Ausente: de novo em 3 horas, só nos últimos dias.
        let absent = state("absent", Some(time::Duration::hours(1)), evening);
        assert!(!session_due(friday, Some(&absent), evening));
        let absent = state("absent", Some(time::Duration::hours(4)), evening);
        assert!(session_due(friday, Some(&absent), evening));
        assert!(!session_due(date!(2026 - 11 - 02), Some(&absent), evening));
        // Falha: de novo em uma hora.
        let failed = state("failed", Some(time::Duration::minutes(10)), evening);
        assert!(!session_due(friday, Some(&failed), evening));
        let failed = state("failed", Some(time::Duration::hours(2)), evening);
        assert!(session_due(friday, Some(&failed), evening));
        // A janela: ~30 pregões em 45 dias, do mais novo ao mais velho.
        let due = sessions_due(&HashMap::new(), evening);
        assert_eq!(due.first(), Some(&monday));
        assert!(due.len() >= 28 && due.len() <= 33, "{}", due.len());
        assert!(due.windows(2).all(|w| w[0] > w[1]));
        // Ano fora do calendário: dia útil.
        assert!(trading_day(date!(2040 - 01 - 03)));
        assert!(!trading_day(date!(2040 - 01 - 07)));
    }

    #[test]
    fn old_sessions_are_filled_oldest_first_a_few_per_round() {
        let now = datetime!(2026-11-30 23:30 UTC);
        let mut states = HashMap::new();
        // Nada guardado: os mais velhos primeiro, 40 por rodada, só entre 46 e
        // 420 dias atrás e só em dia de pregão.
        let due = backfill_due(&states, now, BACKFILL_PER_ROUND);
        assert_eq!(due.len(), BACKFILL_PER_ROUND);
        assert_eq!(due.first(), Some(&date!(2025 - 10 - 06)));
        assert!(due.windows(2).all(|w| w[0] < w[1]));
        assert!(due.iter().all(|d| trading_day(*d)));
        let all = backfill_due(&states, now, usize::MAX);
        assert_eq!(all.last(), Some(&date!(2026 - 10 - 15)));
        assert!(all.len() > 240 && all.len() < 270, "{}", all.len());
        // Lido não volta; ausente velho com três 404 (já valeu) também não;
        // a falha de há duas horas sim.
        states.insert(date!(2025 - 10 - 06), state("read", None, now));
        let mut settled = state("absent", Some(time::Duration::hours(13)), now);
        settled.absent_tries = ABSENT_TRIES;
        states.insert(date!(2025 - 10 - 07), settled);
        states.insert(
            date!(2025 - 10 - 08),
            state("failed", Some(time::Duration::hours(2)), now),
        );
        let due = backfill_due(&states, now, 2);
        assert_eq!(due, vec![date!(2025 - 10 - 08), date!(2025 - 10 - 09)]);
        // O ausente velho com menos de três 404 volta, com 12 horas de folga:
        // um arquivo que a B3 não serviu numa hora pode voltar noutra.
        let once = state("absent", Some(time::Duration::hours(4)), now);
        states.insert(date!(2025 - 10 - 07), once.clone());
        assert_eq!(backfill_due(&states, now, 1), vec![date!(2025 - 10 - 08)]);
        let mut twice = state("absent", Some(time::Duration::hours(13)), now);
        twice.absent_tries = ABSENT_TRIES - 1;
        states.insert(date!(2025 - 10 - 07), twice);
        assert_eq!(backfill_due(&states, now, 1), vec![date!(2025 - 10 - 07)]);
        states.insert(date!(2025 - 10 - 07), once);
        // A releitura só dos ETFs anda da mais nova para a mais velha, a
        // partir de `since` (a janela guardada).
        let mut old = state("read", None, now);
        old.etf_read = false;
        states.insert(date!(2025 - 10 - 10), old.clone());
        states.insert(date!(2026 - 11 - 27), old);
        assert_eq!(
            etf_sessions_due(&states, date!(2026 - 10 - 16)),
            vec![date!(2026 - 11 - 27)]
        );
        assert_eq!(
            etf_sessions_due(&states, date!(2025 - 10 - 06)),
            vec![date!(2026 - 11 - 27), date!(2025 - 10 - 10)]
        );
    }

    /// O pregão lido com uma versão do universo anterior volta, do mais novo
    /// ao mais velho, a partir de `since`; o lido com a de agora, o ausente e
    /// o ainda não lido, não.
    #[test]
    fn sessions_read_with_an_older_universe_are_read_again_newest_first() {
        let now = datetime!(2026-11-30 23:30 UTC);
        let older = |status: &str| SessionState {
            universe_version: UNIVERSE_VERSION - 1,
            ..state(status, None, now)
        };
        let states = HashMap::from([
            (date!(2025 - 10 - 10), older("read")),
            (date!(2026 - 11 - 26), older("read")),
            (date!(2026 - 11 - 27), older("read")),
            (date!(2026 - 11 - 25), state("read", None, now)),
            (date!(2026 - 11 - 24), older("absent")),
            (date!(2026 - 11 - 23), older("failed")),
        ]);
        assert_eq!(
            universe_sessions_due(&states, date!(2026 - 10 - 16)),
            vec![date!(2026 - 11 - 27), date!(2026 - 11 - 26)]
        );
        assert_eq!(
            universe_sessions_due(&states, date!(2025 - 10 - 06)),
            vec![
                date!(2026 - 11 - 27),
                date!(2026 - 11 - 26),
                date!(2025 - 10 - 10)
            ]
        );
    }

    #[test]
    fn issuers_are_read_every_few_days_oldest_first() {
        let now = datetime!(2026-11-30 12:00 UTC);
        let universe = vec![
            ("AAAA".to_owned(), "company"),
            ("BBBB".to_owned(), "fund"),
            ("CCCC".to_owned(), "company"),
            ("DDDD".to_owned(), "company"),
            ("EEEE".to_owned(), "company"),
        ];
        let mut states = HashMap::new();
        let fetched = |days: i64| IssuerState {
            fetched_at: Some(now - time::Duration::days(days)),
            attempted_at: Some(now - time::Duration::days(days)),
            failed: false,
        };
        states.insert("AAAA".to_owned(), fetched(1));
        states.insert("CCCC".to_owned(), fetched(5));
        states.insert(
            "DDDD".to_owned(),
            IssuerState {
                fetched_at: None,
                attempted_at: Some(now - time::Duration::hours(1)),
                failed: true,
            },
        );
        states.insert("EEEE".to_owned(), fetched(4));
        let due = issuers_due(&universe, &states, now, 10);
        assert_eq!(
            due,
            vec![
                ("BBBB".to_owned(), "fund"),
                ("CCCC".to_owned(), "company"),
                ("EEEE".to_owned(), "company"),
            ]
        );
        assert_eq!(issuers_due(&universe, &states, now, 1).len(), 1);
    }

    #[test]
    fn the_indexes_are_wanted_up_to_the_session_of_the_screen() {
        // Segunda, 30/11/2026: o CDI até sexta, 27/11; os índices até a
        // segunda; todos desde 420 dias antes de hoje.
        let wants = index_wants(date!(2026 - 11 - 30), date!(2026 - 12 - 01));
        assert_eq!(wants.len(), 6);
        for want in &wants {
            assert_eq!(want.start, date!(2025 - 10 - 07), "{want:?}");
            assert!(want.floor);
            let to = if want.code == IndexCode::Cdi {
                date!(2026 - 11 - 27)
            } else {
                date!(2026 - 11 - 30)
            };
            assert_eq!(want.to, to, "{want:?}");
        }
        // Depois de um feriado (20/11/2026, sexta), o anterior é a quinta.
        assert_eq!(
            previous_session(date!(2026 - 11 - 23)),
            date!(2026 - 11 - 19)
        );
    }

    #[test]
    fn the_probe_asset_has_the_class_of_the_kind() {
        assert_eq!(
            probe_asset("FAKE11", Kind::Fund).asset_class,
            AssetClass::BrReits
        );
        assert_eq!(
            probe_asset("FICT11", Kind::Unit).asset_class,
            AssetClass::BrStocks
        );
        assert!(probe_asset("FICT3", Kind::Stock).listed_on_b3);
    }
}
