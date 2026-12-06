//! A renda por cota do universo (`market_income`, proposta de Metas § 3.1 e
//! § 6.4): a tarefa própria ([`IncomeTask`]) que grava o rendimento do cenário
//! de cada papel de fora da carteira.
//!
//! **Quando roda** ([`due`]). A cada [`CHECK_EVERY`] confere a impressão do
//! dado que a conta lê (`Store::market_income_fingerprint`: o universo, os
//! anúncios da B3, o histórico do Yahoo, a lista e o dado dos ETFs) com o dia
//! de hoje. Refaz quando ela mudou, quando a última rodada passou de
//! [`MAX_AGE`], quando nunca rodou ou quando a tabela ficou vazia depois de ter
//! linhas. Sem mudança, não refaz. Antes a renda só era refeita junto com a
//! tabela do rastreador; depois de um deploy sem pregão novo, `market_income`
//! ficava vazia (visto em produção em 06/12/2026). A primeira volta é na
//! subida do processo, então o deploy enche a tabela sem esperar a rodada do
//! mercado. Duas réplicas: a vez é de quem pega `job_leases` ([`LOCK_KEY`]),
//! e nenhuma conexão fica presa entre as consultas.
//!
//! **A mesma conta da carteira.** Cada papel passa por
//! `domain::strategy::yields::scenario_of`, o caminho que a carteira usa
//! (`crate::strategy`): a janela 0 das ações, units e FIIs da B3 pelos anúncios
//! da B3 com rótulo (`market_dividends`, divididos pelos eventos em ações de
//! `market_stock_events`), as janelas 1 a 4 pelo histórico do Yahoo
//! (`dividend_cache`, que a rodada semanal do universo em `crate::income`
//! enche). O mesmo papel, com os mesmos anúncios e o mesmo histórico, tem o
//! mesmo número dentro e fora da carteira.
//!
//! **Nada vai à rede**, e o dado é lido em lotes de [`BATCH`] papéis (uma
//! conexão por vez). A troca é uma transação só.
//!
//! **Quem acrescenta.** A frente F (ETFs da B3, [`refresh_etfs`]) e a G (EUA
//! da lista de estudo) usam [`history_income`] (só o Yahoo, sem rótulo) e
//! trocam as linhas do seu tipo com `Store::replace_market_income`; o passo
//! dos ETFs roda em [`refresh`], depois do da D.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use time::OffsetDateTime;

use crate::domain::asset_class::{AssetClass, Market};
use crate::domain::income::estimate::b3_window_start;
use crate::domain::income::today_in_brazil;
use crate::domain::market::Kind;
use crate::domain::strategy::yields::{self, Announced, Payout, TaxOrigin};
use crate::etf_data::b3::EtfKind;
use crate::market::ISSUER_TTL;
use crate::quotes::fx_symbol;
use crate::store::etf_data::B3EtfPaper;
use crate::store::market_income::{
    IncomeMarket, IncomeRun, MarketIncome, PaperKind, UniversePaper,
};
use crate::store::{CachedDividends, Store, StoreError};

/// Papéis por lote: o histórico do Yahoo de cada lote é lido e solto.
pub const BATCH: usize = 100;

/// De quanto em quanto tempo a tarefa confere se o dado mudou.
pub const CHECK_EVERY: Duration = Duration::from_secs(15 * 60);
/// Refaz mesmo sem o dado mudar depois disto (o dia já entra na impressão).
pub const MAX_AGE: time::Duration = time::Duration::hours(24);
/// A vez da tarefa entre as réplicas (`job_leases`).
pub const LOCK_KEY: i64 = 0x50_52_55_4d_4f_49;

/// Os tipos que a frente D grava.
pub const B3_UNIVERSE_KINDS: [PaperKind; 3] = [PaperKind::Stock, PaperKind::Unit, PaperKind::Fund];

/// A classe de um papel do universo da B3: FII é Fundos Imobiliários; ação e
/// unit, Ações Nacionais (a mesma de `market::probe_asset`).
pub fn class_of(kind: Kind) -> AssetClass {
    match kind {
        Kind::Fund => AssetClass::BrReits,
        Kind::Stock | Kind::Unit => AssetClass::BrStocks,
    }
}

/// O tipo de `market_income` de um papel do universo da B3.
pub fn paper_kind(kind: Kind) -> PaperKind {
    match kind {
        Kind::Stock => PaperKind::Stock,
        Kind::Unit => PaperKind::Unit,
        Kind::Fund => PaperKind::Fund,
    }
}

/// Até quando a leitura da B3 de um emissor do universo vale antes de ceder
/// ao Yahoo: o prazo de releitura do rastreador ([`ISSUER_TTL`], 3 dias)
/// mais 4 dias de folga. Uma releitura que falha (nova tentativa em 6 h)
/// mantém a última leitura boa em vez de trocar a fonte da janela 0.
pub const UNIVERSE_B3_FRESH_FOR: time::Duration =
    ISSUER_TTL.saturating_add(time::Duration::days(4));

/// Um papel que só tem o histórico do Yahoo (ETF da B3, EUA): frentes F e G.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryPaper {
    /// O código como `market_income` guarda (`BOVA11`, `AAPL`).
    pub symbol: String,
    /// O código no Yahoo (`BOVA11.SA`, `AAPL`).
    pub provider_symbol: String,
    pub kind: PaperKind,
    /// Quem retém o quê: `B3Etf` no ETF da B3 (15%; renda fixa até 25%),
    /// `UsEquity` nos EUA (30%).
    pub origin: TaxOrigin,
}

/// O histórico do Yahoo de cada símbolo do provedor, por cota de hoje, na
/// moeda `currency` (a da linha que vai ser gravada), e quando foi lido. O
/// provento noutra moeda passa pelo real (`XXXBRL=X` ÷ `currency`BRL=X); sem
/// câmbio para alguma das duas, o símbolo fica de fora.
async fn histories(
    store: &Store,
    provider_symbols: &[String],
    currency: &str,
) -> Result<HashMap<String, (Vec<Payout>, OffsetDateTime)>, StoreError> {
    let cache = store.dividend_cache(provider_symbols).await?;
    let currencies: Vec<String> = cache
        .values()
        .map(|c| c.currency.as_str())
        .chain(std::iter::once(currency))
        .filter(|c| *c != "BRL")
        .map(fx_symbol)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let fx = store.quotes(&currencies).await?;
    let in_brl = |c: &str| {
        if c == "BRL" {
            Some(rust_decimal::Decimal::ONE)
        } else {
            fx.get(&fx_symbol(c))
                .map(|q| q.price)
                .filter(|p| *p > rust_decimal::Decimal::ZERO)
        }
    };
    let target = in_brl(currency);
    Ok(cache
        .into_iter()
        .filter_map(|(symbol, cached): (String, CachedDividends)| {
            let rate = if cached.currency == currency {
                rust_decimal::Decimal::ONE
            } else {
                in_brl(&cached.currency)? / target?
            };
            let points =
                yields::history_payouts(cached.events.iter().map(|e| (e.ex_date, e.amount)), rate);
            Some((symbol, (points, cached.fetched_at)))
        })
        .collect())
}

/// O que se sabe do histórico de `symbol`: lido, o provedor sem o papel, ou
/// ainda não lido.
pub fn yahoo_read<'a>(
    found: &'a HashMap<String, (Vec<Payout>, OffsetDateTime)>,
    misses: &HashMap<String, OffsetDateTime>,
    symbol: &str,
) -> yields::YahooRead<'a> {
    match (found.get(symbol), misses.get(symbol)) {
        (Some((points, at)), _) => yields::YahooRead::Read(points, *at),
        (None, Some(at)) => yields::YahooRead::Missing(*at),
        (None, None) => yields::YahooRead::NotYet,
    }
}

/// A renda por cota de papéis que só têm o histórico do Yahoo (sem a B3 com
/// rótulo): as cinco janelas do Yahoo, pela mesma função. Papel sem histórico
/// lido fica de fora (ainda não há o que gravar; a rodada do Yahoo o lê); o
/// que o provedor não tem ganha a linha sem rendimento, com a marca
/// `no_source_history`.
pub async fn history_income(
    store: &Store,
    market: IncomeMarket,
    papers: &[HistoryPaper],
    now: OffsetDateTime,
) -> Result<Vec<MarketIncome>, StoreError> {
    let today = today_in_brazil(now);
    let mut out = Vec::with_capacity(papers.len());
    for batch in papers.chunks(BATCH) {
        let symbols: Vec<String> = batch.iter().map(|p| p.provider_symbol.clone()).collect();
        let found = histories(store, &symbols, market.currency()).await?;
        let misses = store.dividend_misses(&symbols).await?;
        for paper in batch {
            let (history, fetched_at) = match yahoo_read(&found, &misses, &paper.provider_symbol) {
                yields::YahooRead::Read(points, at) => (Some(points), at),
                yields::YahooRead::Missing(at) => (None, at),
                yields::YahooRead::NotYet => continue,
            };
            let sources = yields::Sources {
                labeled: None,
                history,
                history_as_of: Some(today_in_brazil(fetched_at)),
            };
            if let Some(income) = yields::scenario(sources, paper.origin, today) {
                out.push(MarketIncome {
                    market,
                    symbol: paper.symbol.clone(),
                    kind: paper.kind,
                    income,
                    recent_source: yields::RecentSource::Yahoo,
                    history_fetched_at: Some(fetched_at),
                    computed_at: now,
                });
            }
        }
    }
    Ok(out)
}

/// A renda por cota das ações, units e FIIs do universo da B3 (a tabela do
/// rastreador), pelo caminho da carteira. Papel sem fonte nenhuma (nem a B3
/// nem o Yahoo) fica de fora.
pub async fn b3_universe_income(
    store: &Store,
    papers: &[UniversePaper],
    now: OffsetDateTime,
) -> Result<Vec<MarketIncome>, StoreError> {
    let today = today_in_brazil(now);
    let since = b3_window_start(today);
    let mut out = Vec::with_capacity(papers.len());
    for batch in papers.chunks(BATCH) {
        let isins: Vec<String> = batch.iter().map(|p| p.isin.clone()).collect();
        let issuers: Vec<String> = batch
            .iter()
            .map(|p| p.symbol.get(..4).unwrap_or(&p.symbol).to_owned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let provider: Vec<String> = batch
            .iter()
            .filter_map(|p| Market::B3.quote_symbol(&p.symbol))
            .collect();
        let cash = store.market_cash_announcements(&isins, since).await?;
        let stock = store.market_stock_events(&isins).await?;
        let fetched = store.market_issuer_fetches(&issuers).await?;
        let found = histories(store, &provider, IncomeMarket::B3.currency()).await?;
        let misses = store.dividend_misses(&provider).await?;
        for paper in batch {
            let Some(kind) = Kind::parse(&paper.kind) else {
                continue;
            };
            let class = class_of(kind);
            let Some(origin) = TaxOrigin::of(class, Market::B3) else {
                continue;
            };
            let issuer = paper.symbol.get(..4).unwrap_or(&paper.symbol);
            // A B3 tem o papel quando o emissor foi lido: sem anúncio nos 12
            // meses, a lista vazia (não pagou) é a resposta dela.
            let announced = fetched.get(issuer).map(|fetched_at| Announced {
                cash: cash.get(&paper.isin).map_or(&[], Vec::as_slice),
                stock: stock.get(&paper.isin).map_or(&[], Vec::as_slice),
                fetched_at: *fetched_at,
                fresh_for: UNIVERSE_B3_FRESH_FOR,
            });
            let history = Market::B3
                .quote_symbol(&paper.symbol)
                .map_or(yields::YahooRead::NotYet, |s| {
                    yahoo_read(&found, &misses, &s)
                });
            let Some((income, source)) =
                yields::scenario_of(announced, history, class, origin, today, now)
            else {
                continue;
            };
            out.push(MarketIncome {
                market: IncomeMarket::B3,
                symbol: paper.symbol.clone(),
                kind: paper_kind(kind),
                income,
                recent_source: source,
                history_fetched_at: match history {
                    yields::YahooRead::Read(_, at) => Some(at),
                    yields::YahooRead::Missing(_) | yields::YahooRead::NotYet => None,
                },
                computed_at: now,
            });
        }
    }
    Ok(out)
}

/// Os ETFs da lista da B3 como papéis só com o histórico do Yahoo, com o
/// fator do ETF da B3 (`TaxOrigin::b3_etf`, o mesmo da carteira): renda
/// fixa quando a lista o põe em ETF-RF.
pub fn etf_history_papers(papers: &[B3EtfPaper]) -> Vec<HistoryPaper> {
    papers
        .iter()
        .filter_map(|p| {
            Some(HistoryPaper {
                provider_symbol: Market::B3.quote_symbol(&p.symbol)?,
                symbol: p.symbol.clone(),
                kind: PaperKind::Etf,
                origin: TaxOrigin::b3_etf(p.kind == EtfKind::FixedIncome),
            })
        })
        .collect()
}

/// A renda por cota dos ETFs da B3 (frente F): as cinco janelas do Yahoo pela
/// mesma função; quem acumula sai com zero e `never_paid` (ou `stopped`, se
/// parou). Troca só as linhas de ETF. Devolve quantas gravou.
pub async fn refresh_etfs(store: &Store, now: OffsetDateTime) -> Result<usize, StoreError> {
    let papers = etf_history_papers(&store.b3_etf_papers().await?);
    let rows = history_income(store, IncomeMarket::B3, &papers, now).await?;
    store
        .replace_market_income(IncomeMarket::B3, &[PaperKind::Etf], &rows)
        .await
}

/// Refaz a renda por cota do universo (ações, units e FIIs; depois os ETFs
/// da B3) e troca as linhas de cada tipo, numa transação cada. Devolve
/// quantas gravou.
pub async fn refresh(store: &Store, now: OffsetDateTime) -> Result<usize, StoreError> {
    let papers = store.universe_papers().await?;
    let rows = b3_universe_income(store, &papers, now).await?;
    let stocks = store
        .replace_market_income(IncomeMarket::B3, &B3_UNIVERSE_KINDS, &rows)
        .await?;
    Ok(stocks + refresh_etfs(store, now).await?)
}

/// Se a renda por cota precisa ser refeita: nunca rodou; a tabela ficou sem
/// linhas da B3 depois de uma rodada que gravou; a última rodada passou de
/// [`MAX_AGE`]; ou a impressão do dado (com o dia) mudou.
pub fn due(last: Option<&IncomeRun>, b3_rows: i64, fingerprint: &str, now: OffsetDateTime) -> bool {
    let Some(last) = last else {
        return true;
    };
    (b3_rows == 0 && last.rows > 0)
        || now - last.computed_at >= MAX_AGE
        || last.fingerprint != fingerprint
}

/// A tarefa da renda por cota do universo (só o banco, nenhuma rede).
pub struct IncomeTask {
    store: Store,
}

impl IncomeTask {
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    /// Uma volta: com a vez, confere e, se venceu, refaz. `None` quando não
    /// refez (outra réplica com a vez, ou nada mudou).
    pub async fn round(&self, now: OffsetDateTime) -> Result<Option<usize>, StoreError> {
        let Some(lock) = self.store.try_job_lock(LOCK_KEY).await? else {
            return Ok(None);
        };
        let result = self.round_locked(now).await;
        lock.release().await;
        result
    }

    async fn round_locked(&self, now: OffsetDateTime) -> Result<Option<usize>, StoreError> {
        // A impressão antes da conta: o que mudar durante ela muda a
        // impressão de novo, e a volta seguinte refaz.
        let fingerprint = format!(
            "{}|{}",
            self.store.market_income_fingerprint().await?,
            today_in_brazil(now)
        );
        let last = self.store.market_income_run().await?;
        let b3_rows = self.store.b3_market_income_rows().await?;
        if !due(last.as_ref(), b3_rows, &fingerprint, now) {
            return Ok(None);
        }
        let rows = refresh(&self.store, now).await?;
        self.store
            .finish_market_income_run(&IncomeRun {
                fingerprint,
                computed_at: now,
                rows: i32::try_from(rows).unwrap_or(i32::MAX),
            })
            .await?;
        Ok(Some(rows))
    }

    /// A volta periódica, até o processo encerrar (a primeira na subida).
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.round(OffsetDateTime::now_utc()).await {
                    Ok(Some(rows)) => tracing::info!(rows, "renda por cota do universo refeita"),
                    Ok(None) => {}
                    Err(error) => {
                        tracing::error!(error = %error, "renda por cota do universo nao refeita");
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    const NOW: OffsetDateTime = datetime!(2026-12-06 18:00 UTC);

    fn run(fingerprint: &str, hours_ago: i64, rows: i32) -> IncomeRun {
        IncomeRun {
            fingerprint: fingerprint.into(),
            computed_at: NOW - time::Duration::hours(hours_ago),
            rows,
        }
    }

    #[test]
    fn the_income_is_due_only_when_something_changed() {
        // Nunca rodou (o banco logo depois do deploy): refaz.
        assert!(due(None, 0, "a", NOW));
        assert!(due(None, 900, "a", NOW));
        // Mesma impressão, dentro do prazo: não refaz, mesmo vazia se a
        // última rodada não gravou nada (universe sem papel).
        assert!(!due(Some(&run("a", 1, 900)), 900, "a", NOW));
        assert!(!due(Some(&run("a", 1, 0)), 0, "a", NOW));
        // A impressão mudou (dado novo ou outro dia): refaz.
        assert!(due(Some(&run("a", 1, 900)), 900, "b", NOW));
        // Passou do prazo: refaz.
        assert!(due(Some(&run("a", 24, 900)), 900, "a", NOW));
        assert!(!due(Some(&run("a", 23, 900)), 900, "a", NOW));
        // A tabela ficou vazia depois de uma rodada que gravou: refaz.
        assert!(due(Some(&run("a", 1, 900)), 0, "a", NOW));
    }

    #[test]
    fn the_class_of_a_paper_follows_its_kind() {
        assert_eq!(class_of(Kind::Fund), AssetClass::BrReits);
        assert_eq!(class_of(Kind::Unit), AssetClass::BrStocks);
        assert_eq!(class_of(Kind::Stock), AssetClass::BrStocks);
        assert_eq!(paper_kind(Kind::Unit), PaperKind::Unit);
        assert!(B3_UNIVERSE_KINDS.contains(&paper_kind(Kind::Fund)));
        assert!(!B3_UNIVERSE_KINDS.contains(&PaperKind::Etf));
    }

    #[test]
    fn an_etf_is_read_from_yahoo_by_its_trading_code_with_factor_one() {
        let paper = B3EtfPaper {
            symbol: "QBTC11".into(),
            acronym: "QBTC".into(),
            kind: crate::etf_data::b3::EtfKind::Crypto,
            name: "FICTICIO BITCOIN FUNDO DE INDICE".into(),
            cnpj: None,
            manager: None,
            feeder: false,
        };
        let papers = etf_history_papers(&[paper]);
        assert_eq!(papers.len(), 1);
        assert_eq!(papers[0].provider_symbol, "QBTC11.SA");
        assert_eq!(papers[0].kind, PaperKind::Etf);
        assert_eq!(papers[0].origin, TaxOrigin::b3_etf(false));
    }
}
