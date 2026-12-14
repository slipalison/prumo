//! Séries históricas de fontes públicas: os índices de referência (CDI, Selic
//! e IPCA do Banco Central; Ibovespa do Yahoo; IFIX, SMLL, IDIV e IBrX 100 das
//! estatísticas da B3; S&P 500 e Bitcoin em reais, feitos dos fechamentos do
//! Yahoo e do dólar) e o fechamento diário dos ativos (Yahoo `chart`).
//!
//! Fica atrás de [`HistoryProvider`], separado do [`crate::quotes::QuoteProvider`]
//! (que cota o preço de agora): os testes trocam a rede por um falso, e a troca
//! de fonte não toca o resto.

pub mod b3;
pub mod bcb;
pub mod on_demand;
pub mod yahoo;

use async_trait::async_trait;
use rust_decimal::Decimal;
use time::Date;

/// Os índices que o Prumo guarda em `index_history`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IndexCode {
    /// CDI diário, em % ao dia (BCB/SGS 12).
    Cdi,
    /// Selic diária, em % ao dia (BCB/SGS 11).
    Selic,
    /// IPCA mensal, em % no mês, datado no dia 1º (BCB/SGS 433).
    Ipca,
    /// Ibovespa, fechamento em pontos (Yahoo `^BVSP`).
    Ibov,
    /// IFIX, o índice dos fundos imobiliários da B3, fechamento em pontos
    /// (estatísticas históricas da B3).
    Ifix,
    /// S&P 500 em reais: o fechamento do `^SP500TR` (o índice com os
    /// dividendos reinvestidos) vezes o dólar do dia (`USDBRL=X`), a
    /// referência de ações e REITs dos EUA.
    Sp500Brl,
    /// Bitcoin em reais: o fechamento do `BTC-USD` vezes o dólar do dia, a
    /// referência de cripto.
    BtcBrl,
    /// SMLL, o índice das empresas de menor valor de mercado da B3
    /// (estatísticas históricas da B3). Só para o retorno no período do
    /// Rastreador ([`IndexCode::screener_only`]).
    Smll,
    /// IDIV, o índice das ações que mais pagam proventos da B3 (estatísticas
    /// históricas da B3). Só para o Rastreador.
    Idiv,
    /// IBrX 100, as 100 ações mais negociadas da B3 (código `IBXX` nas
    /// estatísticas históricas da B3). Só para o Rastreador.
    Ibxx,
}

/// De onde vem cada índice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexSource {
    /// Série do SGS do Banco Central.
    Sgs(u32),
    /// Símbolo do `chart` do Yahoo.
    Yahoo(&'static str),
    /// Estatísticas históricas da B3.
    B3(b3::B3Index),
    /// Feito de fechamentos: os de `symbol` (em dólar) vezes o câmbio `fx` do
    /// dia, os dois do `chart` do Yahoo. Não é uma série que a fonte dê
    /// pronta: os dois símbolos seguem o caminho de gravação dos preços
    /// (`price_history`, com a regra do pregão aberto, a revisão dos últimos
    /// dias e o filtro de fechamento ruim) e a leitura monta o nível em reais
    /// (`Store::index_series`).
    Closes {
        symbol: &'static str,
        fx: &'static str,
    },
}

impl IndexCode {
    pub const ALL: [IndexCode; 10] = [
        IndexCode::Cdi,
        IndexCode::Selic,
        IndexCode::Ipca,
        IndexCode::Ibov,
        IndexCode::Ifix,
        IndexCode::Sp500Brl,
        IndexCode::BtcBrl,
        IndexCode::Smll,
        IndexCode::Idiv,
        IndexCode::Ibxx,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            IndexCode::Cdi => "cdi",
            IndexCode::Selic => "selic",
            IndexCode::Ipca => "ipca",
            IndexCode::Ibov => "ibov",
            IndexCode::Ifix => "ifix",
            IndexCode::Sp500Brl => "sp500_brl",
            IndexCode::BtcBrl => "btc_brl",
            IndexCode::Smll => "smll",
            IndexCode::Idiv => "idiv",
            IndexCode::Ibxx => "ibxx",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        IndexCode::ALL.into_iter().find(|c| c.as_str() == value)
    }

    /// Rótulo que a pessoa lê.
    pub fn label(self) -> &'static str {
        match self {
            IndexCode::Cdi => "CDI",
            IndexCode::Selic => "Selic",
            IndexCode::Ipca => "IPCA",
            IndexCode::Ibov => "Ibovespa",
            IndexCode::Ifix => "IFIX",
            IndexCode::Sp500Brl => "S&P 500 em reais",
            IndexCode::BtcBrl => "Bitcoin em reais",
            IndexCode::Smll => "SMLL",
            IndexCode::Idiv => "IDIV",
            IndexCode::Ibxx => "IBrX 100",
        }
    }

    pub fn source(self) -> IndexSource {
        match self {
            IndexCode::Cdi => IndexSource::Sgs(12),
            IndexCode::Selic => IndexSource::Sgs(11),
            IndexCode::Ipca => IndexSource::Sgs(433),
            IndexCode::Ibov => IndexSource::Yahoo(IBOV_SYMBOL),
            IndexCode::Ifix => IndexSource::B3(b3::IFIX),
            IndexCode::Sp500Brl => IndexSource::Closes {
                symbol: SP500_SYMBOL,
                fx: USD_BRL_SYMBOL,
            },
            IndexCode::BtcBrl => IndexSource::Closes {
                symbol: BITCOIN_SYMBOL,
                fx: USD_BRL_SYMBOL,
            },
            IndexCode::Smll => IndexSource::B3(b3::SMLL),
            IndexCode::Idiv => IndexSource::B3(b3::IDIV),
            IndexCode::Ibxx => IndexSource::B3(b3::IBXX),
        }
    }

    /// O IPCA sai uma vez por mês; os outros, por dia útil.
    pub fn monthly(self) -> bool {
        self == IndexCode::Ipca
    }

    /// Índice da B3, fechado com o pregão: o valor do dia só vale depois do
    /// fechamento (o do meio do pregão não entra). O Ibovespa vem do Yahoo,
    /// mas é o mesmo índice da B3.
    pub fn b3_close(self) -> bool {
        match self {
            IndexCode::Ibov
            | IndexCode::Ifix
            | IndexCode::Smll
            | IndexCode::Idiv
            | IndexCode::Ibxx => true,
            IndexCode::Cdi
            | IndexCode::Selic
            | IndexCode::Ipca
            | IndexCode::Sp500Brl
            | IndexCode::BtcBrl => false,
        }
    }

    /// Índice que simula a renda fixa privada pelo indexador (CDI, Selic e
    /// IPCA): guardado desde
    /// [`crate::domain::history_archive::SIMULATION_START`], o começo do Plano
    /// Real, com ou sem carteira (decisão de 14/12/2026).
    pub fn simulates_fixed_income(self) -> bool {
        matches!(self, IndexCode::Cdi | IndexCode::Selic | IndexCode::Ipca)
    }

    /// Índice que só o retorno no período do Rastreador usa (decisão de
    /// 11/12/2026): fica fora do Desempenho, do comparador e dos objetivos, e
    /// é guardado só pelos últimos [`crate::market::HISTORY_DAYS`] dias.
    pub fn screener_only(self) -> bool {
        match self {
            IndexCode::Smll | IndexCode::Idiv | IndexCode::Ibxx => true,
            IndexCode::Cdi
            | IndexCode::Selic
            | IndexCode::Ipca
            | IndexCode::Ibov
            | IndexCode::Ifix
            | IndexCode::Sp500Brl
            | IndexCode::BtcBrl => false,
        }
    }
}

/// Símbolo do Ibovespa no Yahoo.
pub const IBOV_SYMBOL: &str = "^BVSP";
/// Símbolo do S&P 500 com dividendos reinvestidos no Yahoo (pontos, bolsa dos
/// EUA). A classe conta os proventos recebidos; o índice de preço (`^GSPC`)
/// deixaria a classe com a vantagem do dividendo, pouco mais de 1% ao ano.
pub const SP500_SYMBOL: &str = "^SP500TR";
/// Bitcoin em dólar no Yahoo, o mesmo símbolo do cripto da carteira. O Yahoo
/// não cota bitcoin em reais (`BTC-BRL` responde 404; ver
/// `Market::quote_symbol`).
pub const BITCOIN_SYMBOL: &str = "BTC-USD";
/// O dólar em reais no Yahoo, o câmbio dos ativos em dólar.
pub const USD_BRL_SYMBOL: &str = "USDBRL=X";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum HistoryError {
    #[error("serie sem dado no provedor")]
    NotFound,
    #[error("provedor indisponivel: {0}")]
    Unavailable(String),
}

/// Um valor por data, em ordem crescente e sem data repetida.
pub type Series = Vec<(Date, Decimal)>;

/// O que um pedido de fechamentos traz: os fechamentos reais, os
/// desdobramentos (data do evento e fator) e o volume financeiro de cada
/// pregão que a fonte informou (na moeda do símbolo).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chart {
    pub closes: Series,
    pub splits: Vec<(Date, Decimal)>,
    pub traded: Series,
}

/// O pedido com os proventos (a busca sob demanda, [`on_demand`]): o
/// [`Chart`], os proventos por cota (brutos, na data ex; dois no mesmo dia
/// somados) e a moeda em que a fonte cota o símbolo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FullChart {
    pub chart: Chart,
    pub dividends: Series,
    pub currency: Option<String>,
}

#[async_trait]
pub trait HistoryProvider: Send + Sync {
    /// O índice de `from` a `to`, inclusive. Janela sem dado publicado é
    /// lista vazia, não erro.
    async fn index(&self, code: IndexCode, from: Date, to: Date) -> Result<Series, HistoryError>;

    /// Fechamento diário de um símbolo do Yahoo (`KNRI11.SA`, `AAPL`,
    /// `USDBRL=X`), de `from` a `to`, inclusive.
    async fn closes(&self, symbol: &str, from: Date, to: Date) -> Result<Series, HistoryError>;

    /// Os fechamentos de [`HistoryProvider::closes`] e os desdobramentos
    /// (data do evento e fator: cotas novas por cota antiga) do mesmo pedido.
    /// Quem não informa desdobramento devolve a lista vazia.
    async fn closes_and_splits(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
    ) -> Result<(Series, Vec<(Date, Decimal)>), HistoryError> {
        Ok((self.closes(symbol, from, to).await?, Vec::new()))
    }

    /// Os fechamentos e desdobramentos de [`HistoryProvider::closes_and_splits`]
    /// e o volume financeiro de cada pregão. Quem não informa volume devolve a
    /// lista vazia.
    async fn chart(&self, symbol: &str, from: Date, to: Date) -> Result<Chart, HistoryError> {
        let (closes, splits) = self.closes_and_splits(symbol, from, to).await?;
        Ok(Chart {
            closes,
            splits,
            traded: Vec::new(),
        })
    }

    /// O [`HistoryProvider::chart`] com os proventos e a moeda, no mesmo
    /// pedido. Quem não informa proventos nem moeda devolve vazio.
    async fn full_chart(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
    ) -> Result<FullChart, HistoryError> {
        Ok(FullChart {
            chart: self.chart(symbol, from, to).await?,
            dividends: Vec::new(),
            currency: None,
        })
    }
}

/// As fontes públicas de verdade: o SGS do Banco Central, o `chart` do Yahoo
/// e as estatísticas históricas da B3.
pub struct PublicHistory {
    bcb: bcb::BcbClient,
    yahoo: yahoo::YahooHistory,
    b3: b3::B3Indexes,
}

impl PublicHistory {
    pub fn new(http: reqwest::Client) -> Self {
        Self {
            bcb: bcb::BcbClient::new(http.clone()),
            yahoo: yahoo::YahooHistory::new(http.clone()),
            b3: b3::B3Indexes::new(http),
        }
    }

    pub fn with_bases(http: reqwest::Client, bcb_base: &str, yahoo_base: &str) -> Self {
        Self {
            bcb: bcb::BcbClient::with_base(http.clone(), bcb_base),
            yahoo: yahoo::YahooHistory::with_base(http.clone(), yahoo_base),
            b3: b3::B3Indexes::new(http),
        }
    }

    /// Troca o cliente das estatísticas da B3 (o teste aponta para o servidor
    /// falso e não espera entre os anos).
    pub fn with_b3(mut self, b3: b3::B3Indexes) -> Self {
        self.b3 = b3;
        self
    }
}

#[async_trait]
impl HistoryProvider for PublicHistory {
    async fn index(&self, code: IndexCode, from: Date, to: Date) -> Result<Series, HistoryError> {
        match code.source() {
            IndexSource::Sgs(series) => self.bcb.series(series, from, to).await,
            IndexSource::Yahoo(symbol) => self.yahoo.closes(symbol, from, to).await,
            IndexSource::B3(index) => self.b3.levels(index, from, to).await,
            // A fonte não tem a série pronta: os fechamentos dela são pedidos
            // como preço (`Performance::sync_prices`), nunca por aqui.
            IndexSource::Closes { .. } => Err(HistoryError::NotFound),
        }
    }

    async fn closes(&self, symbol: &str, from: Date, to: Date) -> Result<Series, HistoryError> {
        self.yahoo.closes(symbol, from, to).await
    }

    async fn closes_and_splits(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
    ) -> Result<(Series, Vec<(Date, Decimal)>), HistoryError> {
        self.yahoo.closes_and_splits(symbol, from, to).await
    }

    async fn chart(&self, symbol: &str, from: Date, to: Date) -> Result<Chart, HistoryError> {
        self.yahoo.chart(symbol, from, to).await
    }

    async fn full_chart(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
    ) -> Result<FullChart, HistoryError> {
        self.yahoo.full_chart(symbol, from, to).await
    }
}

/// Provedor que não busca nada — com `QUOTES_ENABLED=false` (sem rede). A
/// série da carteira continua; só os índices e os fechamentos ficam de fora.
pub struct DisabledHistory;

#[async_trait]
impl HistoryProvider for DisabledHistory {
    async fn index(&self, _: IndexCode, _: Date, _: Date) -> Result<Series, HistoryError> {
        Err(HistoryError::Unavailable("series desligadas".into()))
    }

    async fn closes(&self, _: &str, _: Date, _: Date) -> Result<Series, HistoryError> {
        Err(HistoryError::Unavailable("series desligadas".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn codes_round_trip_and_know_their_source() {
        for code in IndexCode::ALL {
            assert_eq!(IndexCode::parse(code.as_str()), Some(code));
            assert!(!code.label().is_empty());
        }
        assert_eq!(IndexCode::parse("ifix"), Some(IndexCode::Ifix));
        assert_eq!(IndexCode::parse("ivvb11"), None);
        assert_eq!(IndexCode::Cdi.source(), IndexSource::Sgs(12));
        assert_eq!(IndexCode::Selic.source(), IndexSource::Sgs(11));
        assert_eq!(IndexCode::Ipca.source(), IndexSource::Sgs(433));
        assert_eq!(IndexCode::Ibov.source(), IndexSource::Yahoo(IBOV_SYMBOL));
        assert_eq!(IndexCode::Ifix.source(), IndexSource::B3(b3::IFIX));
        assert_eq!(
            IndexCode::Sp500Brl.source(),
            IndexSource::Closes {
                symbol: "^SP500TR",
                fx: "USDBRL=X"
            }
        );
        assert_eq!(
            IndexCode::BtcBrl.source(),
            IndexSource::Closes {
                symbol: "BTC-USD",
                fx: "USDBRL=X"
            }
        );
        assert_eq!(IndexCode::parse("sp500_brl"), Some(IndexCode::Sp500Brl));
        assert_eq!(IndexCode::BtcBrl.label(), "Bitcoin em reais");
        assert!(IndexCode::Ipca.monthly());
        assert!(!IndexCode::Cdi.monthly());
        assert!(!IndexCode::Sp500Brl.monthly());
        // Os três da B3 só do Rastreador, com o código da página da B3.
        assert_eq!(IndexCode::Smll.source(), IndexSource::B3(b3::SMLL));
        assert_eq!(IndexCode::Idiv.source(), IndexSource::B3(b3::IDIV));
        assert_eq!(IndexCode::Ibxx.source(), IndexSource::B3(b3::IBXX));
        assert_eq!(b3::IBXX.code, "IBXX");
        assert_eq!(IndexCode::parse("ibxx"), Some(IndexCode::Ibxx));
        assert_eq!(IndexCode::Ibxx.label(), "IBrX 100");
        let only: Vec<IndexCode> = IndexCode::ALL
            .into_iter()
            .filter(|c| c.screener_only())
            .collect();
        assert_eq!(only, [IndexCode::Smll, IndexCode::Idiv, IndexCode::Ibxx]);
        let b3: Vec<IndexCode> = IndexCode::ALL
            .into_iter()
            .filter(|c| c.b3_close())
            .collect();
        assert_eq!(
            b3,
            [
                IndexCode::Ibov,
                IndexCode::Ifix,
                IndexCode::Smll,
                IndexCode::Idiv,
                IndexCode::Ibxx
            ]
        );
    }

    #[tokio::test]
    async fn an_index_made_of_closes_is_not_asked_as_an_index() {
        // Nenhum pedido sai: a base aponta para lugar nenhum e a resposta vem
        // antes de qualquer rede.
        let history = PublicHistory::with_bases(
            reqwest::Client::new(),
            "http://0.0.0.0:9",
            "http://0.0.0.0:9",
        );
        let d = date!(2026 - 11 - 25);
        for code in [IndexCode::Sp500Brl, IndexCode::BtcBrl] {
            assert_eq!(history.index(code, d, d).await, Err(HistoryError::NotFound));
        }
    }

    #[tokio::test]
    async fn disabled_history_fetches_nothing() {
        let d = date!(2026 - 11 - 25);
        assert!(DisabledHistory.index(IndexCode::Cdi, d, d).await.is_err());
        assert!(DisabledHistory.closes("KNRI11.SA", d, d).await.is_err());
    }
}
