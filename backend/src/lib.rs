//! Prumo — mantém a carteira no eixo.
//!
//! `domain` tem as regras puras (classes, nota, o motor do aporte); `store` o
//! Postgres; `quotes` o provedor de cotações; `treasury` a tabela diária do
//! Tesouro Direto; `service` junta tudo; `http` expõe a API e os estáticos.

pub mod agenda;
pub mod alerts;
pub mod analysis;
pub mod answers;
pub mod auth;
pub mod auto_answers;
pub mod b3_history;
pub mod b3_xlsx;
pub mod basket;
pub mod benchmark;
pub mod brapi;
pub mod ceiling;
pub mod compare;
pub mod config;
pub mod criteria;
pub mod dividends;
pub mod domain;
pub mod error;
pub mod etf;
pub mod etf_data;
pub mod focus;
pub mod follows;
pub mod fund_indicators;
pub mod fund_properties;
pub mod fundamentals;
pub mod history;
pub mod http;
pub mod icons;
pub mod income;
pub mod income_auto;
pub mod index_sync;
pub mod itag;
pub mod live;
pub mod market;
pub mod mcp;
pub mod movement;
pub mod news;
pub mod objectives;
pub mod performance;
pub mod period_returns;
pub mod price_history;
pub mod profiles;
pub mod projection;
pub mod questionnaire;
pub mod quotes;
pub mod risk;
pub mod seal;
pub mod sec;
pub mod sectors;
pub mod service;
pub mod store;
pub mod strategy;
pub mod study_list;
pub mod tax_ptax;
pub mod tax_selic;
pub mod telegram;
pub mod telemetry;
pub mod treasury;
pub mod universe_answers;
pub mod us_logos;
pub mod us_treasury;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use crate::agenda::fundos_net::FundosNet;
use crate::agenda::AgendaService;
use crate::alerts::AlertService;
use crate::auth::{AccessAuthenticator, Authenticator, DevAuthenticator};
use crate::brapi::{BrapiLogos, LogoSource};
use crate::config::{AuthConfig, Config};
use crate::dividends::{DisabledDividends, DividendProvider, YahooDividends};
use crate::domain::news_portals::PORTALS;
use crate::fund_properties::PropertiesService;
use crate::fundamentals::b3::B3Issuers;
use crate::fundamentals::FundamentalsService;
use crate::history::{DisabledHistory, HistoryProvider, PublicHistory};
use crate::http::{AppState, BuildInfo};
use crate::icons::IconService;
use crate::income::IncomeService;
use crate::income_auto::{B3Listed, IncomeAutoService};
use crate::live::yahoo::YahooStreamer;
use crate::live::LiveQuotes;
use crate::mcp::McpSettings;
use crate::news::google::GoogleNews;
use crate::news::portals::{self, PortalsService};
use crate::news::NewsService;
use crate::quotes::{QuoteError, QuoteProvider, SymbolMatch, YahooProvider};
use crate::sectors::SectorService;
use crate::service::QuoteService;
use crate::store::Store;
use crate::telegram::{BotApi, TelegramApi};
use crate::treasury::history::{DisabledTreasuryHistory, TreasuryHistory};
use crate::treasury::{TransparenteFeed, TreasurySync};

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("banco: {0}")]
    Database(#[from] sqlx::Error),
    #[error("migracao: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("rede: {0}")]
    Io(#[from] std::io::Error),
    #[error("cliente http: {0}")]
    Http(#[from] reqwest::Error),
}

/// De quanto em quanto tempo os preços do streamer vão para o banco (e para a
/// tela). Um segundo é o passo do próprio streamer na B3.
const LIVE_FLUSH_EVERY: Duration = Duration::from_secs(1);
/// Rodada de conferência do que assinar; ativo novo ou apagado já refaz na hora.
const LIVE_TRACK_EVERY: Duration = Duration::from_secs(60);

/// Provedor que não cota nada — para `QUOTES_ENABLED=false`.
pub struct DisabledQuotes;

#[async_trait]
impl QuoteProvider for DisabledQuotes {
    async fn quote(&self, _symbol: &str) -> Result<quotes::Quote, QuoteError> {
        Err(QuoteError::Unavailable("cotacoes desligadas".into()))
    }

    async fn search(&self, _query: &str) -> Result<Vec<SymbolMatch>, QuoteError> {
        Err(QuoteError::Unavailable("cotacoes desligadas".into()))
    }
}

/// O cliente HTTP do app por montar, com o `User-Agent` genérico do Prumo. Público
/// para a prova dos portais usar o mesmo.
pub fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent(concat!(
            "Mozilla/5.0 (compatible; prumo/",
            env!("CARGO_PKG_VERSION"),
            "; +https://github.com/slipalison/prumo)"
        ))
        .connect_timeout(Duration::from_secs(5))
}

/// O cliente HTTP do app (o `User-Agent` genérico do Prumo, sem dado da
/// pessoa). Público para o exemplo de calibração dos ETFs usar o mesmo.
pub fn http_client() -> Result<reqwest::Client, reqwest::Error> {
    client_builder().build()
}

/// O mesmo cliente, sem seguir redirecionamento: o da brapi leva o token e
/// baixa arquivo de URL que a própria resposta da API informa.
fn pinned_http_client() -> Result<reqwest::Client, reqwest::Error> {
    client_builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
}

/// Os dois pools (`Config::pool_split`): o das requisições das telas e o das
/// tarefas em segundo plano, que nunca tiram conexão de uma tela. Com uma
/// conexão só, os dois são o mesmo.
async fn pools(config: &Config) -> Result<(Store, Store), StartError> {
    match config.pool_split() {
        Some((screens, tasks)) => Ok((
            connect_with_retry(&config.database_url, screens, PoolRole::Screens).await?,
            connect_with_retry(&config.database_url, tasks, PoolRole::Background).await?,
        )),
        None => {
            let store = connect_with_retry(
                &config.database_url,
                config.database_max_connections,
                PoolRole::Screens,
            )
            .await?;
            Ok((store.clone(), store))
        }
    }
}

/// Sobe tudo e só volta quando o processo recebe sinal para encerrar.
pub async fn run(config: Config) -> Result<(), StartError> {
    // `store` para as telas, `background` para as tarefas; serviço usado
    // pelos dois lados tem uma instância de cada lado.
    let (store, background) = pools(&config).await?;
    store.migrate().await?;
    tracing::info!("migracoes aplicadas");

    let http = http_client()?;
    if config.sectors_enabled {
        Arc::new(SectorService::with_public_sources(
            background.clone(),
            &http,
        ))
        .spawn();
    }
    let auth = authenticator(&config, &http);
    let history = spawn_performance(&config, &background, &http);
    let live = LiveQuotes::new(background.clone());
    let (quotes, income) = spawn_quotes(&config, &store, &background, &http, &live);
    spawn_income_auto(&config, &background, &http);
    let alerts = spawn_alerts(&config, &store, &background, &http);
    let fundamentals = spawn_fundamentals(&config, &background, &http);
    spawn_public_data(&config, &background, &http, &fundamentals, &history);
    let agenda = spawn_agenda(&config, &background, &http);
    let news = spawn_news(&config, &background, &http)?;
    let icons = spawn_icons(&config, &background)?;
    spawn_profiles(&config, &background, &http)?;
    let us_treasury = spawn_us_treasury(&config, &store, &background, &http, &live);

    let state = AppState::new(
        store,
        auth,
        quotes,
        BuildInfo {
            version: config.version.clone(),
            commit: config.commit.clone(),
        },
        telemetry::install_metrics(),
    )
    .with_income_service(income)
    .with_alerts_service(alerts)
    .with_icon_service(icons)
    .with_fundamentals_service(fundamentals)
    .with_history_provider(history)
    .with_us_treasury_service(us_treasury)
    .with_agenda_service(agenda)
    .with_news_service(news)
    .with_mcp(mcp_settings(&config, &http));
    serve(&config, state).await
}

/// Quem entra: o Cloudflare Access em produção, a pessoa fixa no modo dev.
fn authenticator(config: &Config, http: &reqwest::Client) -> Arc<dyn Authenticator> {
    match &config.auth {
        AuthConfig::CloudflareAccess {
            team_domain,
            audience,
        } => Arc::new(AccessAuthenticator::new(
            team_domain,
            audience,
            http.clone(),
        )),
        AuthConfig::Dev { email } => {
            tracing::warn!(email = %email, "AUTH_MODE=dev: toda requisicao entra como esta pessoa");
            Arc::new(DevAuthenticator::new(email.clone()))
        }
    }
}

/// O servidor MCP (docs/mcp.md): ligado com o AUD próprio (modo Access) e o
/// endereço público; o token é conferido só no cabeçalho.
pub fn mcp_settings(config: &Config, http: &reqwest::Client) -> McpSettings {
    let missing = config.mcp.missing(&config.auth);
    if !missing.is_empty() {
        tracing::info!(faltam = ?missing, "MCP desligado");
        return McpSettings::disabled(missing);
    }
    let auth: Arc<dyn Authenticator> = match (&config.auth, &config.mcp.audience) {
        (AuthConfig::CloudflareAccess { team_domain, .. }, Some(audience)) => {
            Arc::new(AccessAuthenticator::new(team_domain, audience, http.clone()).header_only())
        }
        (AuthConfig::CloudflareAccess { .. }, None) => {
            return McpSettings::disabled(vec!["CF_ACCESS_MCP_AUD"]);
        }
        (AuthConfig::Dev { email }, _) => Arc::new(DevAuthenticator::new(email.clone())),
    };
    McpSettings {
        auth: Some(auth),
        public_url: config.mcp.public_url.clone(),
        public_host: config.mcp.public_host(),
        app_url: config.mcp.app_url.clone(),
        writes_per_minute: config.mcp.writes_per_minute,
        missing: Vec::new(),
    }
}

/// O histórico de preços (e do Tesouro) e, com `SNAPSHOT_AT`, a tarefa diária
/// do desempenho e a reconstrução da série quando o livro muda no passado
/// (importação da B3, lançamento antigo editado ou apagado). Devolve o
/// histórico, que as telas também leem.
fn spawn_performance(
    config: &Config,
    background: &Store,
    http: &reqwest::Client,
) -> Arc<dyn HistoryProvider> {
    let (history, bonds): (Arc<dyn HistoryProvider>, Arc<dyn TreasuryHistory>) =
        if config.quotes_enabled {
            (
                Arc::new(PublicHistory::new(http.clone())),
                Arc::new(TransparenteFeed::new(http.clone())),
            )
        } else {
            (Arc::new(DisabledHistory), Arc::new(DisabledTreasuryHistory))
        };
    if let Some(at) = config.snapshot_at {
        let performance = Arc::new(
            performance::Performance::new(background.clone(), Arc::clone(&history))
                .with_treasury_history(bonds),
        );
        Arc::clone(&performance).spawn(at);
        performance.spawn_rebuilds(performance::REBUILD_EVERY);
    }
    history
}

/// Cotações e proventos: o serviço das telas e, com as fontes ligadas, as
/// rodadas em segundo plano (cotações, histórico de dividendos, Tesouro
/// Direto, Focus, Selic e PTAX do IR, streamer).
fn spawn_quotes(
    config: &Config,
    store: &Store,
    background: &Store,
    http: &reqwest::Client,
    live: &Arc<LiveQuotes>,
) -> (Arc<QuoteService>, Arc<IncomeService>) {
    let (provider, dividends): (Arc<dyn QuoteProvider>, Arc<dyn DividendProvider>) =
        if config.quotes_enabled {
            (
                Arc::new(YahooProvider::new(http.clone())),
                Arc::new(YahooDividends::new(http.clone())),
            )
        } else {
            (Arc::new(DisabledQuotes), Arc::new(DisabledDividends))
        };
    let income = Arc::new(IncomeService::new(store.clone(), Arc::clone(&dividends)));
    let quotes = Arc::new(QuoteService::new(
        store.clone(),
        Arc::clone(&provider),
        Arc::clone(live),
    ));
    if config.quotes_enabled {
        spawn_quote_jobs(config, background, http, live, provider, dividends);
    }
    (quotes, income)
}

/// As rodadas das fontes de preço e de índice (só com `QUOTES_ENABLED`).
fn spawn_quote_jobs(
    config: &Config,
    background: &Store,
    http: &reqwest::Client,
    live: &Arc<LiveQuotes>,
    provider: Arc<dyn QuoteProvider>,
    dividends: Arc<dyn DividendProvider>,
) {
    Arc::new(QuoteService::new(
        background.clone(),
        provider,
        Arc::clone(live),
    ))
    .spawn_refresher(config.quotes_refresh);
    // O histórico de dividendos da estimativa de renda: fora do caminho das
    // requisições, uma conferência por hora (só o vencido vai ao Yahoo).
    Arc::new(IncomeService::new(background.clone(), dividends))
        .spawn_refresher(income::CHECK_EVERY);
    // O preço do Tesouro Direto: uma tabela por dia, fora do streamer.
    Arc::new(TreasurySync::new(
        background.clone(),
        Arc::new(TransparenteFeed::new(http.clone())),
        Arc::clone(live),
    ))
    .spawn(treasury::CHECK_EVERY, treasury::MAX_AGE);
    // O histórico inteiro do Tesouro Direto (todos os títulos, para a
    // simulação): o mesmo CSV, uma réplica por vez, só quando o arquivo muda.
    Arc::new(treasury::archive::TreasuryArchive::new(
        background.clone(),
        TransparenteFeed::new(http.clone()),
    ))
    .spawn(treasury::archive::CHECK_EVERY, treasury::archive::MAX_AGE);
    // O Focus do Banco Central para a projeção: uma busca por dia.
    Arc::new(focus::FocusSync::new(
        background.clone(),
        Arc::new(focus::OlindaFocus::new(http.clone())),
    ))
    .spawn(focus::CHECK_EVERY);
    // A Selic do mês para os juros do DARF em atraso (SGS 4390).
    Arc::new(tax_selic::TaxSelicSync::new(
        background.clone(),
        http.clone(),
    ))
    .spawn(tax_selic::CHECK_EVERY);
    // A PTAX de cada dia para o IR do exterior (SGS 1 e 10813).
    Arc::new(tax_ptax::TaxPtaxSync::new(background.clone(), http.clone()))
        .spawn(tax_ptax::CHECK_EVERY);
    if config.quotes_stream {
        live.spawn(LIVE_FLUSH_EVERY, LIVE_TRACK_EVERY);
        let streamer = YahooStreamer::default().with_connection(live.connection());
        tokio::spawn(streamer.run(live.symbols(), live.ticks()));
    }
}

/// Proventos automáticos: o anúncio da B3 vezes o livro. A busca na B3 só
/// com as fontes externas ligadas; a rodada (que refaz com o que já está no
/// banco) roda sempre, porque o livro muda no passado.
fn spawn_income_auto(config: &Config, background: &Store, http: &reqwest::Client) {
    let income_auto = if config.quotes_enabled {
        IncomeAutoService::new(background.clone(), Arc::new(B3Listed::new(http.clone())))
    } else {
        IncomeAutoService::disabled(background.clone())
    };
    Arc::new(income_auto).spawn(income_auto::CHECK_EVERY);
}

/// Alertas: só com o token do bot. Sem ele a tela diz que estão desligados.
fn spawn_alerts(
    config: &Config,
    store: &Store,
    background: &Store,
    http: &reqwest::Client,
) -> Arc<AlertService> {
    let telegram = config
        .telegram_bot_token
        .clone()
        .map(|token| Arc::new(BotApi::new(http.clone(), token)) as Arc<dyn TelegramApi>);
    let alerts = Arc::new(AlertService::new(store.clone(), telegram.clone()));
    let alert_jobs = Arc::new(AlertService::new(background.clone(), telegram));
    Arc::clone(&alert_jobs).spawn_polling();
    alert_jobs.spawn_digest(alerts::DIGEST_EVERY);
    alerts
}

/// Fundamentos: DFP/ITR e informes de FII da CVM, uma conferência por dia.
fn spawn_fundamentals(
    config: &Config,
    background: &Store,
    http: &reqwest::Client,
) -> Arc<FundamentalsService> {
    let fundamentals = Arc::new(if config.fundamentals_enabled {
        FundamentalsService::new(
            background.clone(),
            http.clone(),
            Arc::new(B3Issuers::new(http.clone())),
        )
    } else {
        FundamentalsService::disabled(background.clone())
    });
    if fundamentals.enabled() {
        Arc::clone(&fundamentals).spawn(fundamentals::CHECK_EVERY);
    }
    fundamentals
}

/// Agenda: documentos das companhias (CVM IPE, de todo o universo do mercado, e a
/// data de entrega do ITR e da DFP) e dos FIIs (Fundos.NET, os das carteiras e os
/// das páginas abertas). Na chave dos fundamentos.
fn spawn_agenda(config: &Config, background: &Store, http: &reqwest::Client) -> Arc<AgendaService> {
    let agenda = Arc::new(if config.fundamentals_enabled {
        AgendaService::new(
            background.clone(),
            http.clone(),
            Arc::new(FundosNet::new(http.clone())),
        )
    } else {
        AgendaService::disabled(background.clone())
    });
    if agenda.enabled() {
        Arc::clone(&agenda).spawn(agenda::CHECK_EVERY);
    }
    agenda
}

/// As rodadas do dado público dos ativos: as da CVM e da B3 na chave dos
/// fundamentos, a do Yahoo na das cotações, e as que só leem o banco sempre.
fn spawn_public_data(
    config: &Config,
    background: &Store,
    http: &reqwest::Client,
    fundamentals: &Arc<FundamentalsService>,
    history: &Arc<dyn HistoryProvider>,
) {
    if config.fundamentals_enabled {
        // Os índices do retorno no período só com as cotações ligadas (a
        // mesma chave do resto do histórico).
        let history = config.quotes_enabled.then(|| Arc::clone(history));
        spawn_cvm_and_b3(background, http, fundamentals, history);
    }
    if config.quotes_enabled {
        spawn_etf_questionnaire(background, http);
    }
    // Fundamentos dos EUA: a SEC (EDGAR) das empresas e REITs americanos da
    // carteira, dos seguidos e dos abertos na página do ativo. Sem
    // SEC_USER_AGENT (nome e contato que a SEC exige), só grava o motivo.
    Arc::new(sec::SecService::new(
        background.clone(),
        http.clone(),
        config.sec_user_agent.clone(),
        config.fundamentals_enabled,
        sec::client::Bases::default(),
    ))
    .spawn(sec::CHECK_EVERY);
    // Dados de ETF (docs/dados-etf.md): CVM, B3, Yahoo e SEC, para as regras
    // de ETF das respostas automáticas. Na chave dos fundamentos; a SEC só com
    // SEC_USER_AGENT.
    Arc::new(etf_data::EtfDataService::new(
        background.clone(),
        http.clone(),
        Arc::new(etf_data::b3::B3Etfs::new(http.clone())),
        Arc::new(etf_data::tracking::OpenPrices::new(http.clone())),
        config.sec_user_agent.clone(),
        config.fundamentals_enabled,
        etf_data::EtfBases::default(),
    ))
    .spawn(etf_data::CHECK_EVERY);
    // Respostas automáticas do checklist: o cache refeito quando o dado que as
    // regras leem muda (só o banco, nenhuma rede).
    Arc::new(auto_answers::AutoAnswerService::new(background.clone()))
        .spawn(auto_answers::CHECK_EVERY);
}

/// As rodadas na chave dos fundamentos (`FUNDAMENTALS_ENABLED`).
fn spawn_cvm_and_b3(
    background: &Store,
    http: &reqwest::Client,
    fundamentals: &Arc<FundamentalsService>,
    history: Option<Arc<dyn HistoryProvider>>,
) {
    // Mercado: o universo de ações e FIIs da B3 (COTAHIST e a página de cada
    // emissor) e a tabela do rastreador; lê os balanços das companhias do
    // universo e, com as cotações ligadas, completa os índices de referência
    // do retorno no período.
    let mut market = market::MarketService::new(
        background.clone(),
        Arc::new(market::b3::B3Series::new(http.clone())),
        Arc::new(market::b3::B3Supplements::new(http.clone())),
    )
    .with_fundamentals(Arc::clone(fundamentals));
    if let Some(history) = history {
        market = market.with_history(history);
    }
    Arc::new(market).spawn(market::CHECK_EVERY);
    // O histórico diário da B3 desde 1995 (a COTAHIST anual, lida em fluxo,
    // e os eventos de cada emissor): a simulação lê dele.
    Arc::new(
        b3_history::HistoryService::new(
            background.clone(),
            Arc::new(b3_history::annual::B3Annuals::new(http.clone())),
            Arc::new(market::b3::B3Series::new(http.clone())),
            Arc::new(b3_history::events::B3Events::new(http.clone())),
        )
        .with_yahoo(Arc::new(history::yahoo::YahooHistory::new(http.clone()))),
    )
    .spawn(b3_history::CHECK_EVERY);
    // O movimento dos papéis nos últimos 60 pregões, refeito quando o
    // histórico ganha um pregão ou um evento (só o banco).
    Arc::new(movement::MovementService::new(background.clone())).spawn(movement::CHECK_EVERY);
    // A renda por cota do universo (ações, units, FIIs e ETFs da B3 fora da
    // carteira): só o banco, quando o dado que ela lê muda; a primeira volta
    // é na subida.
    Arc::new(market::income::IncomeTask::new(background.clone()))
        .spawn(market::income::CHECK_EVERY);
    // Imóveis dos FIIs: o informe trimestral da CVM, do mesmo jeito dos
    // fundamentos (uma conferência por dia, GET condicional).
    Arc::new(PropertiesService::new(background.clone(), http.clone()))
        .spawn(fund_properties::CHECK_EVERY);
    // As respostas do universo (ações, units e FIIs fora da carteira): depois
    // da tabela do rastreador, uma vez por pregão e quando chega dado da CVM.
    Arc::new(universe_answers::UniverseAnswerService::new(
        background.clone(),
    ))
    .spawn(universe_answers::CHECK_EVERY);
    // A carteira do dia do ITAG, uma vez por dia: confirma o tag along que o
    // Selo Prumo mostra na PN e na unit fora do Nível 2.
    Arc::new(itag::ItagService::new(
        background.clone(),
        Arc::new(itag::B3Portfolio::new(http.clone())),
    ))
    .spawn(itag::CHECK_EVERY);
    // Os fatos do Selo Prumo (todos os papéis do Rastreador e os das
    // carteiras), no mesmo ritmo.
    Arc::new(seal::SealService::new(background.clone())).spawn(seal::CHECK_EVERY);
}

/// Notícias (só título, veículo, data e link), do RSS público do Google Notícias:
/// só o ticker sai do app. As dos ativos das carteiras e as dos papéis cuja página
/// alguém abriu. E dos portais, direto, o mercado em geral e as capas: dali nada da
/// pessoa sai do app. Na chave das cotações (`QUOTES_ENABLED`).
fn spawn_news(
    config: &Config,
    background: &Store,
    http: &reqwest::Client,
) -> Result<Arc<NewsService>, StartError> {
    if !config.quotes_enabled {
        return Ok(Arc::new(NewsService::disabled(background.clone())));
    }
    let news = Arc::new(NewsService::new(
        background.clone(),
        Arc::new(GoogleNews::new(http.clone())),
    ));
    Arc::clone(&news).spawn(news::CHECK_EVERY);
    let web = Arc::new(portals::web::HttpWeb::new(client_builder())?);
    Arc::new(PortalsService::new(background.clone(), web, &PORTALS)).spawn(portals::CHECK_EVERY);
    Ok(news)
}

/// Questionário de ETF: o tipo e o primeiro pregão dos papéis dos EUA no Yahoo. A
/// lista de ETFs da B3 vem dos dados de ETF.
fn spawn_etf_questionnaire(background: &Store, http: &reqwest::Client) {
    let instruments: Arc<dyn etf::InstrumentSource> =
        Arc::new(etf::YahooInstruments::new(http.clone()));
    Arc::new(etf::EtfService::new(background.clone(), Some(instruments))).spawn(etf::CHECK_EVERY);
}

/// Logos dos ativos: os da B3 só com o token da brapi; os dos EUA (Financial
/// Modeling Prep, sem chave) com as cotações ligadas (`QUOTES_ENABLED`, o
/// mesmo interruptor das outras fontes de mercado de fora). Sem fonte, o que
/// já está no cache continua servido e os ativos novos ficam com as iniciais.
fn spawn_icons(config: &Config, background: &Store) -> Result<Arc<IconService>, StartError> {
    let logos = config
        .brapi_token
        .clone()
        .map(|token| -> Result<Arc<dyn LogoSource>, reqwest::Error> {
            Ok(Arc::new(BrapiLogos::new(pinned_http_client()?, token)))
        })
        .transpose()?;
    if logos.is_none() {
        tracing::info!("BRAPI_TOKEN ausente: logos dos ativos desligados");
    }
    let mut service = IconService::new(background.clone(), logos);
    if config.quotes_enabled {
        service = service.with_us_source(Arc::new(us_logos::FmpLogos::new(pinned_http_client()?)));
    } else {
        tracing::info!("QUOTES_ENABLED=false: logos dos EUA desligados");
    }
    let icons = Arc::new(service);
    if icons.enabled() {
        Arc::clone(&icons).spawn_refresher(icons::CHECK_EVERY);
    }
    Ok(icons)
}

/// O cadastro dos papéis da página do ativo: a B3 e o informe da CVM com
/// `FUNDAMENTALS_ENABLED`, o Yahoo (reserva da SEC) com `QUOTES_ENABLED`. A
/// SEC entra pela leitura dos fundamentos dos EUA.
fn spawn_profiles(
    config: &Config,
    background: &Store,
    http: &reqwest::Client,
) -> Result<(), StartError> {
    let mut service = profiles::ProfileService::new(background.clone());
    if config.fundamentals_enabled {
        service = service
            .with_b3(Arc::new(profiles::b3::B3Details::new(http.clone())))
            .with_funds(Arc::new(sectors::cvm::CvmFunds::new(http.clone())));
    }
    if config.quotes_enabled {
        service = service.with_yahoo(Arc::new(profiles::yahoo::YahooProfiles::new(
            pinned_http_client()?,
        )));
    }
    // Mesmo sem fonte nenhuma, a volta grava "desligada" para a página dizer.
    Arc::new(service).spawn(profiles::CHECK_EVERY);
    Ok(())
}

/// O Treasury americano: o título pelo CUSIP, a curva do Tesouro americano e
/// o CPI dos TIPS. A rodada só vai à rede com Treasury na carteira.
fn spawn_us_treasury(
    config: &Config,
    store: &Store,
    background: &Store,
    http: &reqwest::Client,
    live: &Arc<LiveQuotes>,
) -> Arc<us_treasury::UsTreasuryService> {
    let source: Arc<dyn us_treasury::sources::UsTreasurySource> =
        Arc::new(us_treasury::sources::TreasuryOpenData::new(http.clone()));
    let service_of = |store: &Store| {
        if config.quotes_enabled {
            us_treasury::UsTreasuryService::new(store.clone(), Arc::clone(&source))
        } else {
            us_treasury::UsTreasuryService::disabled(store.clone())
        }
        .with_live(Arc::clone(live))
    };
    if config.quotes_enabled {
        Arc::new(service_of(background)).spawn(us_treasury::CHECK_EVERY);
    }
    Arc::new(service_of(store))
}

/// As duas portas (a pública e a operacional) até o sinal de encerrar.
async fn serve(config: &Config, state: AppState) -> Result<(), StartError> {
    let public = http::public_router(state.clone(), &config.static_dir);
    let operational = http::operational_router(state.clone());

    let public_listener = tokio::net::TcpListener::bind(("0.0.0.0", config.port)).await?;
    let operational_listener =
        tokio::net::TcpListener::bind(("0.0.0.0", config.operational_port)).await?;
    tracing::info!(port = config.port, operational_port = config.operational_port, version = %config.version, commit = %config.commit, "prumo no ar");

    let wait = |mut rx: tokio::sync::watch::Receiver<bool>| async move {
        let _ = rx.wait_for(|stop| *stop).await;
    };
    let public_server =
        axum::serve(public_listener, public).with_graceful_shutdown(wait(state.stopping()));
    let operational_server = axum::serve(operational_listener, operational)
        .with_graceful_shutdown(wait(state.stopping()));
    tokio::spawn(async move {
        shutdown_signal().await;
        tracing::info!("encerrando");
        state.stop();
    });
    let (public_result, operational_result) = tokio::join!(public_server, operational_server);
    public_result?;
    operational_result?;
    Ok(())
}

/// De quem é o pool (`Config::pool_split`).
#[derive(Clone, Copy)]
enum PoolRole {
    Screens,
    Background,
}

/// O Postgres pode demorar a aceitar conexão logo depois de um deploy.
async fn connect_with_retry(
    url: &str,
    max_connections: u32,
    role: PoolRole,
) -> Result<Store, sqlx::Error> {
    let mut attempt = 0u32;
    loop {
        let connected = match role {
            PoolRole::Screens => Store::connect_with(url, max_connections).await,
            PoolRole::Background => Store::connect_background(url, max_connections).await,
        };
        match connected {
            Ok(store) => return Ok(store),
            Err(error) if attempt < 10 => {
                attempt += 1;
                tracing::warn!(attempt, error = %error, "banco ainda indisponivel, tentando de novo");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(error) => return Err(error),
        }
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
