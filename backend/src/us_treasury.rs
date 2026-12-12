//! O Treasury americano no Prumo: busca os dados do título, as curvas par
//! diárias e o CPI de referência dos TIPS nas fontes oficiais
//! ([`sources`]), avalia cada título que alguma carteira guarda e grava o
//! preço do dia (em `quotes` e em `price_history`) e os cupons na Renda.
//! As fórmulas são de `domain::us_treasury`; o porquê, as fontes e os limites,
//! de `docs/treasuries.md`.
//!
//! - **Nada sai do app sem Treasury na carteira**: a rodada só busca curva e
//!   CPI quando alguém guarda um título. A prévia do cadastro, que é a pessoa
//!   pedindo um CUSIP, busca o que falta para avaliar aquele título.
//! - **Uma rodada por hora** ([`CHECK_EVERY`]): o arquivo da curva do ano é
//!   conferido com download condicional (ETag/Last-Modified, um 304 quando não
//!   mudou), os anos passados uma vez por semana, o CPI uma vez por dia.
//! - **CPI de referência que o Fiscal Data ainda não tem** (o começo de cada
//!   mês): calculado pela regra do Tesouro com o CPI-U do BLS
//!   (`domain::us_treasury::ref_cpi`), guardado como `computed` e trocado
//!   pelo oficial quando ele chega.
//! - **Falha não derruba nada**: o preço e o cupom de ontem continuam, e a
//!   próxima rodada tenta de novo.
//! - **Uma réplica por vez** grava preço, histórico e cupons (o advisory lock
//!   [`LOCK_KEY`]); a busca na rede fica fora do lock (o download condicional
//!   já evita baixar duas vezes).

pub mod sources;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use rust_decimal::Decimal;
use time::macros::offset;
use time::{Date, OffsetDateTime, Time, UtcOffset};
use uuid::Uuid;

use crate::domain::agenda::MaturityDetail;
use crate::domain::asset_class::Market;
use crate::domain::income::today_in_brazil;
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::treasury::Bond;
use crate::domain::us_treasury::income::coupon_incomes;
use crate::domain::us_treasury::ref_cpi::{self, RefCpiOrigin};
use crate::domain::us_treasury::{
    index_ratio, maturity_principal, quote_symbol, value_from_curve, Curve, CurveKind, Security,
    SecurityKind, Valuation, ValuationError, LOT_FACE,
};
use crate::history::USD_BRL_SYMBOL;
use crate::live::LiveQuotes;
use crate::quotes::Quote;
use crate::store::{AssetCoupon, Store, StoreError, UsTreasuryHolding};
use sources::{DisabledUsTreasury, Download, SourceError, UsTreasurySource, Validators};

/// De quanto em quanto tempo a rodada roda.
pub const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);

/// O advisory lock da gravação ("PRUMO" + migração 0x50).
pub const LOCK_KEY: i64 = 0x50_52_55_4d_4f_50;

/// O arquivo da curva do ano corrente é conferido a cada rodada (custa um 304
/// quando não mudou); o de um ano que já fechou, uma vez por semana.
const CURRENT_YEAR_EVERY: time::Duration = time::Duration::minutes(50);
const PAST_YEAR_EVERY: time::Duration = time::Duration::days(7);
/// O CPI de referência sai uma vez por mês (com o mês seguinte inteiro):
/// conferir uma vez por dia sobra.
const CPI_EVERY: time::Duration = time::Duration::hours(20);
/// Quantos dias à frente o CPI de referência é pedido (o Tesouro publica o mês
/// seguinte inteiro).
const CPI_AHEAD_DAYS: i64 = 45;
/// Até quantos dias para trás a fórmula tapa o CPI de referência que o Fiscal
/// Data não tem: o buraco é o começo do mês corrente (a v1 do BLS só devolve
/// três anos, e um dia antigo sem o oficial não é o caso que ela resolve).
const COMPUTED_WINDOW: time::Duration = time::Duration::days(90);
/// A marca do download do CPI-U no BLS (uma tentativa por dia).
const CPI_U_RESOURCE: &str = "cpi_u";
/// Quantos dias a curva mais nova pode estar atrás de hoje (fim de semana e
/// feriado americano): a avaliação de hoje precisa do CPI do dia dela.
const CURVE_LAG_DAYS: i64 = 10;
/// Quantos anos de curva, no máximo, a série de preço busca para trás.
const MAX_YEARS_BACK: i32 = 10;
/// Até quando os cupons a receber entram na Renda: um ano à frente (a Agenda
/// pede até 400 dias).
const INCOME_AHEAD_DAYS: i64 = 366;

/// Brasília: a data do preço é o dia da curva, à meia-noite daqui (como o
/// Tesouro Direto).
const BRASILIA: UtcOffset = offset!(-3);

/// O que deu errado ao buscar um título.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum LookupError {
    #[error("cusip desconhecido do tesouro americano")]
    NotFound,
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error("banco: {0}")]
    Store(String),
}

impl From<StoreError> for LookupError {
    fn from(error: StoreError) -> Self {
        LookupError::Store(error.to_string())
    }
}

/// O que uma rodada fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoundReport {
    /// Títulos com preço gravado.
    pub priced: usize,
    /// Dias novos de histórico gravados.
    pub history_days: usize,
    /// Arquivos de curva baixados (não conta o 304).
    pub curve_files: usize,
    pub coupons_inserted: usize,
    pub coupons_updated: usize,
    pub coupons_deleted: usize,
    /// Outra réplica estava gravando.
    pub skipped: bool,
}

pub struct UsTreasuryService {
    store: Store,
    source: Arc<dyn UsTreasurySource>,
    live: Option<Arc<LiveQuotes>>,
}

/// A meia-noite do dia em Brasília.
fn midnight(day: Date) -> OffsetDateTime {
    day.with_time(Time::MIDNIGHT).assume_offset(BRASILIA)
}

/// O CPI do dia, ou o mais novo antes dele (o cupom que vai cair usa o index
/// ratio mais recente que se conhece).
fn cpi_on(cpi: &BTreeMap<Date, Decimal>, day: Date) -> Option<Decimal> {
    cpi.range(..=day).next_back().map(|(_, c)| *c)
}

/// O index ratio do título no dia (só no TIPS), pelo CPI exato do dia.
fn exact_ratio(security: &Security, cpi: &BTreeMap<Date, Decimal>, day: Date) -> Option<Decimal> {
    index_ratio(*cpi.get(&day)?, security.ref_cpi_base?)
}

impl UsTreasuryService {
    pub fn new(store: Store, source: Arc<dyn UsTreasurySource>) -> Self {
        Self {
            store,
            source,
            live: None,
        }
    }

    /// Sem fontes: o que já está no banco continua valendo.
    pub fn disabled(store: Store) -> Self {
        Self::new(store, Arc::new(DisabledUsTreasury))
    }

    /// Avisa quem acompanha a carteira ao vivo quando um preço muda.
    pub fn with_live(mut self, live: Arc<LiveQuotes>) -> Self {
        self.live = Some(live);
        self
    }

    /// O título do CUSIP: o guardado ou, se ainda não, o do Fiscal Data (e
    /// guarda).
    pub async fn security(
        &self,
        cusip: &str,
        now: OffsetDateTime,
    ) -> Result<Security, LookupError> {
        if let Some(security) = self.store.us_treasury_security(cusip).await? {
            return Ok(security);
        }
        let security = self
            .source
            .security(cusip)
            .await?
            .ok_or(LookupError::NotFound)?;
        self.store.save_us_treasury_security(&security, now).await?;
        Ok(security)
    }

    /// A avaliação de hoje para a prévia do cadastro: pelo banco e, se ainda
    /// falta a curva (ou o CPI do TIPS), busca o que falta só para este título
    /// (download condicional, os mesmos intervalos da rodada) e avalia de novo.
    /// É a pessoa pedindo o título: a rodada continua sem ir à rede enquanto
    /// nenhuma carteira guarda um Treasury.
    pub async fn preview_valuation(
        &self,
        security: &Security,
        now: OffsetDateTime,
    ) -> Result<Result<Valuation, ValuationError>, StoreError> {
        let today = today_in_brazil(now);
        let valued = self.valuation(security, today).await?;
        if !matches!(
            valued,
            Err(ValuationError::EmptyCurve | ValuationError::MissingIndexRatio)
        ) {
            return Ok(valued);
        }
        let holding = UsTreasuryHolding {
            cusip: security.cusip.clone(),
            first_trade: None,
        };
        self.fetch_market_data(&[(holding, security.clone())], now)
            .await?;
        self.valuation(security, today).await
    }

    /// A avaliação de hoje pelo que está no banco (curva e CPI), sem rede.
    pub async fn valuation(
        &self,
        security: &Security,
        today: Date,
    ) -> Result<Result<Valuation, ValuationError>, StoreError> {
        let kind = CurveKind::for_security(security.kind);
        let Some(curve) = self.store.latest_us_treasury_curve(kind, today).await? else {
            return Ok(Err(ValuationError::EmptyCurve));
        };
        let ratio = self.ratio_on(security, curve.date).await?;
        Ok(value_from_curve(security, &curve, ratio))
    }

    /// O index ratio do TIPS num dia, pelo CPI guardado do dia; `None` fora
    /// do TIPS ou sem o CPI.
    pub async fn ratio_on(
        &self,
        security: &Security,
        day: Date,
    ) -> Result<Option<Decimal>, StoreError> {
        if security.kind != SecurityKind::Tips {
            return Ok(None);
        }
        let cpi = self.store.us_treasury_ref_cpi(day, day).await?;
        Ok(exact_ratio(security, &cpi, day))
    }

    /// O CPI de referência de um dia que o banco ainda não tem (o de uma
    /// compra): o do Fiscal Data e, se ele ainda não publicou o dia (ou não
    /// respondeu), o calculado pela regra do Tesouro com o CPI-U do BLS. Erro
    /// só quando nem a fórmula fecha e o Fiscal Data falhou.
    pub async fn fetch_ref_cpi(
        &self,
        cusip: &str,
        day: Date,
    ) -> Result<Option<Decimal>, LookupError> {
        let now = OffsetDateTime::now_utc();
        let official = self.source.ref_cpi(cusip, day, day).await;
        if let Ok(values) = &official {
            self.store.save_us_treasury_ref_cpi(values, now).await?;
            if let Some((_, cpi)) = values.iter().find(|(d, _)| *d == day) {
                return Ok(Some(*cpi));
            }
        }
        self.fill_computed_cpi(day, day, now).await?;
        if let Some(cpi) = self.store.us_treasury_ref_cpi(day, day).await?.remove(&day) {
            return Ok(Some(cpi));
        }
        official?;
        Ok(None)
    }

    /// Busca nas fontes o que falta para avaliar os títulos guardados: a
    /// curva (nominal e/ou real) dos anos da série e o CPI de referência dos
    /// TIPS. Erro de uma fonte vira aviso no log; o resto segue.
    async fn fetch_market_data(
        &self,
        held: &[(UsTreasuryHolding, Security)],
        now: OffsetDateTime,
    ) -> Result<usize, StoreError> {
        let today = today_in_brazil(now);
        let oldest = held
            .iter()
            .filter_map(|(h, _)| h.first_trade)
            .min()
            .unwrap_or(today);
        let first_year = oldest
            .year()
            .max(today.year() - MAX_YEARS_BACK)
            .min(today.year() - 1);
        let mut kinds = BTreeSet::new();
        for (_, security) in held {
            kinds.insert(CurveKind::for_security(security.kind).as_str());
        }
        let mut files = 0;
        for kind in kinds.into_iter().filter_map(CurveKind::parse) {
            for year in first_year..=today.year() {
                files += self.fetch_curve_year(kind, year, today, now).await?;
            }
        }
        let tips: Vec<&(UsTreasuryHolding, Security)> = held
            .iter()
            .filter(|(_, s)| s.kind == SecurityKind::Tips)
            .collect();
        if let Some((_, any_tips)) = tips.first() {
            let needed_from = tips
                .iter()
                .map(|(h, s)| {
                    h.first_trade
                        .unwrap_or(today - time::Duration::days(CURVE_LAG_DAYS))
                        .max(s.dated_date)
                })
                .min()
                .unwrap_or(today);
            self.fetch_cpi(&any_tips.cusip, needed_from, today, now)
                .await?;
        }
        Ok(files)
    }

    async fn fetch_curve_year(
        &self,
        kind: CurveKind,
        year: i32,
        today: Date,
        now: OffsetDateTime,
    ) -> Result<usize, StoreError> {
        let resource = format!("curve:{}:{year}", kind.as_str());
        let mark = self.store.us_treasury_download(&resource).await?;
        let every = if year >= today.year() {
            CURRENT_YEAR_EVERY
        } else {
            PAST_YEAR_EVERY
        };
        if mark.fetched_at.is_some_and(|at| now - at < every) {
            return Ok(0);
        }
        let cached = Validators {
            etag: mark.etag,
            last_modified: mark.last_modified,
        };
        match self.source.curve_year(kind, year, &cached).await {
            Ok(Download::NotModified) => {
                self.store
                    .save_us_treasury_download(&resource, None, None, now)
                    .await?;
                Ok(0)
            }
            Ok(Download::Fresh { body, validators }) => {
                self.store.save_us_treasury_curves(&body).await?;
                self.store
                    .save_us_treasury_download(
                        &resource,
                        validators.etag.as_deref(),
                        validators.last_modified.as_deref(),
                        now,
                    )
                    .await?;
                Ok(1)
            }
            Err(error) => {
                tracing::warn!(resource = %resource, error = %error, "curva do tesouro americano nao atualizada");
                Ok(0)
            }
        }
    }

    /// O CPI de referência dos TIPS: o oficial do Fiscal Data e, nos dias
    /// recentes que ele ainda não publicou, o calculado pela regra do Tesouro
    /// com o CPI-U do BLS ([`Self::fill_computed_cpi`]).
    async fn fetch_cpi(
        &self,
        cusip: &str,
        needed_from: Date,
        today: Date,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        self.fetch_official_cpi(cusip, needed_from, today, now)
            .await?;
        self.fill_computed_cpi(needed_from.max(today - COMPUTED_WINDOW), today, now)
            .await
    }

    /// O CPI de referência oficial do Fiscal Data, no máximo uma vez por dia,
    /// desde o último dia oficial guardado.
    async fn fetch_official_cpi(
        &self,
        cusip: &str,
        needed_from: Date,
        today: Date,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mark = self.store.us_treasury_download("ref_cpi").await?;
        let have_start = !self
            .store
            .us_treasury_ref_cpi(needed_from, needed_from)
            .await?
            .is_empty();
        let fresh = mark.fetched_at.is_some_and(|at| now - at < CPI_EVERY);
        if have_start && fresh {
            return Ok(());
        }
        let from = if have_start {
            self.store
                .last_official_us_treasury_ref_cpi_day()
                .await?
                .map_or(needed_from, |d| d.min(today))
        } else {
            needed_from
        };
        let to = today + time::Duration::days(CPI_AHEAD_DAYS);
        match self.source.ref_cpi(cusip, from, to).await {
            Ok(values) => {
                self.store.save_us_treasury_ref_cpi(&values, now).await?;
                self.store
                    .save_us_treasury_download("ref_cpi", None, None, now)
                    .await?;
            }
            Err(error) => {
                tracing::warn!(error = %error, "cpi de referencia dos tips nao atualizado");
            }
        }
        Ok(())
    }

    /// Tapa com a fórmula do Tesouro (`domain::us_treasury::ref_cpi`) os dias
    /// de `[from, to]` sem CPI de referência guardado: pelo CPI-U guardado e,
    /// se ainda faltar, pelo do BLS, pedido no máximo uma vez por dia (a
    /// tentativa conta, mesmo a que falha: a v1 sem chave tem limite diário
    /// por IP). Falha do BLS só vira aviso no log; o dia cujo CPI-U de `M−2`
    /// ainda não saiu continua sem índice. O oficial, quando chega, troca o
    /// calculado (`save_us_treasury_ref_cpi`).
    async fn fill_computed_cpi(
        &self,
        from: Date,
        to: Date,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        if from > to {
            return Ok(());
        }
        let stored = self.store.us_treasury_ref_cpi(from, to).await?;
        let missing: Vec<Date> = (0..=(to - from).whole_days())
            .map(|k| from + time::Duration::days(k))
            .filter(|day| !stored.contains_key(day))
            .collect();
        let (Some(first), Some(last)) = (missing.first(), missing.last()) else {
            return Ok(());
        };
        let months_from = ref_cpi::month_shift(*first, -3).unwrap_or(*first);
        let months_to = ref_cpi::month_of(*last);
        let mut cpi_u = self.store.us_cpi_u(months_from, months_to).await?;
        let compute = |cpi_u: &BTreeMap<Date, Decimal>| -> Vec<(Date, Decimal)> {
            missing
                .iter()
                .filter_map(|day| Some((*day, ref_cpi::reference_cpi_from(*day, cpi_u)?)))
                .collect()
        };
        let mut computed = compute(&cpi_u);
        if computed.len() < missing.len() {
            let mark = self.store.us_treasury_download(CPI_U_RESOURCE).await?;
            if !mark.fetched_at.is_some_and(|at| now - at < CPI_EVERY) {
                self.store
                    .save_us_treasury_download(CPI_U_RESOURCE, None, None, now)
                    .await?;
                match self.source.cpi_u().await {
                    Ok(months) => {
                        self.store.save_us_cpi_u(&months, now).await?;
                        cpi_u.extend(
                            months
                                .into_iter()
                                .filter(|(m, _)| (months_from..=months_to).contains(m)),
                        );
                        computed = compute(&cpi_u);
                    }
                    Err(error) => {
                        tracing::warn!(error = %error, "cpi-u do bls nao atualizado");
                    }
                }
            }
        }
        self.store
            .save_computed_us_treasury_ref_cpi(&computed, now)
            .await
    }

    /// De onde veio o CPI de referência do dia (oficial ou calculado).
    pub async fn ref_cpi_origin(&self, day: Date) -> Result<Option<RefCpiOrigin>, StoreError> {
        self.store.us_treasury_ref_cpi_origin(day).await
    }

    /// Os títulos guardados com os dados (busca o que falta; o CUSIP que a
    /// fonte não responde fica para a próxima rodada).
    async fn held(
        &self,
        now: OffsetDateTime,
    ) -> Result<Vec<(UsTreasuryHolding, Security)>, StoreError> {
        let holdings = self.store.us_treasury_holdings().await?;
        let cusips: Vec<String> = holdings.iter().map(|h| h.cusip.clone()).collect();
        let mut known = self.store.us_treasury_securities(&cusips).await?;
        let mut held = Vec::with_capacity(holdings.len());
        for holding in holdings {
            let security = match known.remove(&holding.cusip) {
                Some(security) => security,
                None => match self.security(&holding.cusip, now).await {
                    Ok(security) => security,
                    Err(error) => {
                        tracing::warn!(cusip = %holding.cusip, error = %error, "titulo do tesouro americano sem dados");
                        continue;
                    }
                },
            };
            held.push((holding, security));
        }
        Ok(held)
    }

    /// Grava o preço de hoje de um título (a curva mais nova) e o histórico
    /// que falta desde o primeiro lançamento. Devolve `(gravou o preço, dias
    /// novos de histórico)`.
    async fn price(
        &self,
        holding: &UsTreasuryHolding,
        security: &Security,
        now: OffsetDateTime,
    ) -> Result<(bool, usize), StoreError> {
        let today = today_in_brazil(now);
        let kind = CurveKind::for_security(security.kind);
        let symbol = quote_symbol(&security.cusip);
        let start = holding
            .first_trade
            .unwrap_or(today)
            .max(security.dated_date);
        let from = match self.store.last_price_day(&symbol).await? {
            Some(last) => (last + time::Duration::days(1)).max(start),
            None => start,
        };
        let latest = self.store.latest_us_treasury_curve(kind, today).await?;
        let Some(latest) = latest else {
            return Ok((false, 0));
        };
        let cpi_from = from.min(latest.date);
        let cpi = if security.kind == SecurityKind::Tips {
            self.store
                .us_treasury_ref_cpi(cpi_from, latest.date)
                .await?
        } else {
            BTreeMap::new()
        };
        let value = |curve: &Curve| {
            value_from_curve(security, curve, exact_ratio(security, &cpi, curve.date)).ok()
        };
        let mut priced = false;
        if let Some(valued) = value(&latest) {
            self.store
                .upsert_quote(
                    &Quote {
                        symbol: symbol.clone(),
                        price: valued.value_per_lot,
                        currency: "USD".to_owned(),
                        name: Some(security.name()),
                        traded_at: Some(midnight(latest.date)),
                    },
                    now,
                )
                .await?;
            priced = true;
        }
        let series: Vec<(Date, Decimal)> = if from <= latest.date {
            self.store
                .us_treasury_curves(kind, from, latest.date)
                .await?
                .iter()
                .filter_map(|curve| value(curve).map(|v| (curve.date, v.value_per_lot)))
                .collect()
        } else {
            Vec::new()
        };
        let added = if series.is_empty() {
            0
        } else {
            self.store
                .record_prices(&symbol, &series, &[], now)
                .await?
                .len()
        };
        Ok((priced, added))
    }

    /// Refaz os cupons de uma carteira: o calendário de cada Treasury dela
    /// vezes o livro, até um ano à frente, no câmbio do dia do pagamento (o
    /// que já caiu) ou no de hoje (o que vai cair).
    pub async fn regenerate_income(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        now: OffsetDateTime,
    ) -> Result<crate::store::CouponOutcome, StoreError> {
        let today = today_in_brazil(now);
        let scope = Scope::One(portfolio);
        let assets: Vec<_> = self
            .store
            .assets(&scope)
            .await?
            .into_iter()
            .filter(|a| a.market() == Market::UsTreasury)
            .collect();
        let cusips: Vec<String> = assets.iter().filter_map(|a| a.symbol.clone()).collect();
        let securities = self.store.us_treasury_securities(&cusips).await?;
        let entries = if assets.is_empty() {
            HashMap::new()
        } else {
            self.store.entries_by_asset(&scope).await?
        };
        let first = entries
            .values()
            .flatten()
            .map(|e| e.trade_date)
            .min()
            .unwrap_or(today);
        let fx_now = self
            .store
            .quotes(&[USD_BRL_SYMBOL.to_owned()])
            .await?
            .remove(USD_BRL_SYMBOL)
            .map(|q| q.price);
        let fx_history = self
            .store
            .closes_between(USD_BRL_SYMBOL, first, today)
            .await?;
        let tips_from = securities
            .values()
            .filter(|s| s.kind == SecurityKind::Tips)
            .map(|s| s.dated_date.max(first))
            .min();
        let cpi = match tips_from {
            Some(from) => {
                self.store
                    .us_treasury_ref_cpi(from, today + time::Duration::days(CPI_AHEAD_DAYS))
                    .await?
            }
            None => BTreeMap::new(),
        };
        let fx = |day: Date| {
            if day > today {
                return fx_now;
            }
            fx_history
                .range(..=day)
                .next_back()
                .filter(|(d, _)| (day - **d).whole_days() <= 7)
                .map(|(_, c)| *c)
                .or(fx_now)
        };
        let mut wanted = Vec::new();
        for asset in &assets {
            let (Some(symbol), Some(asset_entries)) = (&asset.symbol, entries.get(&asset.id))
            else {
                continue;
            };
            let Some(security) = securities.get(symbol) else {
                continue;
            };
            let ratio = |day: Date| index_ratio(cpi_on(&cpi, day)?, security.ref_cpi_base?);
            match coupon_incomes(
                security,
                asset_entries,
                today + time::Duration::days(INCOME_AHEAD_DAYS),
                ratio,
                fx,
            ) {
                Ok(coupons) => wanted.extend(coupons.into_iter().map(|coupon| AssetCoupon {
                    asset_id: asset.id,
                    symbol: symbol.clone(),
                    display_name: asset.display_name.clone(),
                    coupon,
                })),
                Err(error) => {
                    tracing::error!(asset = %asset.id, error = %error, "livro nao fecha nos cupons do treasury");
                    return Ok(crate::store::CouponOutcome::default());
                }
            }
        }
        self.store
            .regenerate_us_treasury_income(user, portfolio, &wanted)
            .await
    }

    /// Deixa um título recém-cadastrado pronto: busca o que falta da curva e
    /// do CPI, grava o preço e o histórico e refaz os cupons da carteira. Erro
    /// de fonte não impede nada (o preço chega na próxima rodada).
    pub async fn prepare(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        security: &Security,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let holding = self
            .store
            .us_treasury_holdings()
            .await?
            .into_iter()
            .find(|h| h.cusip == security.cusip)
            .unwrap_or(UsTreasuryHolding {
                cusip: security.cusip.clone(),
                first_trade: None,
            });
        let held = vec![(holding.clone(), security.clone())];
        self.fetch_market_data(&held, now).await?;
        let (priced, _) = self.price(&holding, security, now).await?;
        if priced {
            self.announce([quote_symbol(&security.cusip)].into_iter().collect());
        }
        self.regenerate_income(user, portfolio, now).await?;
        Ok(())
    }

    fn announce(&self, symbols: BTreeSet<String>) {
        if let Some(live) = &self.live {
            live.announce(symbols);
        }
    }

    /// Uma rodada: busca, avalia, grava o preço e o histórico e refaz os
    /// cupons de toda carteira com Treasury.
    pub async fn round(&self, now: OffsetDateTime) -> Result<RoundReport, StoreError> {
        let held = self.held(now).await?;
        let mut report = RoundReport {
            curve_files: if held.is_empty() {
                0
            } else {
                self.fetch_market_data(&held, now).await?
            },
            ..RoundReport::default()
        };
        let portfolios = self.store.us_treasury_portfolios().await?;
        if held.is_empty() && portfolios.is_empty() {
            return Ok(report);
        }
        let Some(lock) = self.store.try_job_lock(LOCK_KEY).await? else {
            report.skipped = true;
            return Ok(report);
        };
        let result = self
            .round_locked(&held, &portfolios, now, &mut report)
            .await;
        lock.release().await;
        result.map(|()| report)
    }

    async fn round_locked(
        &self,
        held: &[(UsTreasuryHolding, Security)],
        portfolios: &[(Uuid, PortfolioId)],
        now: OffsetDateTime,
        report: &mut RoundReport,
    ) -> Result<(), StoreError> {
        let mut changed = BTreeSet::new();
        for (holding, security) in held {
            let (priced, added) = self.price(holding, security, now).await?;
            if priced {
                report.priced += 1;
                changed.insert(quote_symbol(&security.cusip));
            }
            report.history_days += added;
        }
        self.announce(changed);
        for (user, portfolio) in portfolios {
            let outcome = self.regenerate_income(*user, *portfolio, now).await?;
            report.coupons_inserted += outcome.inserted;
            report.coupons_updated += outcome.updated;
            report.coupons_deleted += outcome.deleted;
        }
        Ok(())
    }

    /// A rodada periódica, até o processo encerrar (a primeira na hora).
    pub fn spawn(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                match self.round(OffsetDateTime::now_utc()).await {
                    Ok(report) if report.priced > 0 || report.curve_files > 0 => {
                        tracing::info!(
                            priced = report.priced,
                            history_days = report.history_days,
                            curve_files = report.curve_files,
                            coupons_inserted = report.coupons_inserted,
                            coupons_updated = report.coupons_updated,
                            coupons_deleted = report.coupons_deleted,
                            "treasuries atualizados"
                        );
                    }
                    Ok(_) => {}
                    Err(error) => {
                        tracing::warn!(error = %error, "treasuries nao atualizados");
                    }
                }
            }
        })
    }
}

/// O vencimento de cada título da carteira com posição, para a Agenda: o
/// Treasury pelo título guardado (face e principal em dólares, o TIPS com o
/// index ratio mais recente e o piso) e o Tesouro Direto pela chave.
pub async fn agenda_maturities(
    store: &Store,
    assets: &HashMap<Uuid, crate::store::Asset>,
    today: Date,
) -> Result<Vec<(Uuid, Date, MaturityDetail)>, StoreError> {
    let cusips: Vec<String> = assets
        .values()
        .filter(|a| a.market() == Market::UsTreasury)
        .filter_map(|a| a.symbol.clone())
        .collect();
    let securities = store.us_treasury_securities(&cusips).await?;
    let cpi = if securities.values().any(|s| s.kind == SecurityKind::Tips) {
        store
            .us_treasury_ref_cpi(
                today - time::Duration::days(CPI_AHEAD_DAYS),
                today + time::Duration::days(CPI_AHEAD_DAYS),
            )
            .await?
    } else {
        BTreeMap::new()
    };
    let latest_cpi = cpi.values().next_back().copied();
    let mut found = Vec::new();
    for asset in assets.values().filter(|a| a.quantity > Decimal::ZERO) {
        let Some(symbol) = asset.symbol.as_deref() else {
            continue;
        };
        match asset.market() {
            Market::UsTreasury => {
                let Some(security) = securities.get(symbol) else {
                    continue;
                };
                let ratio = latest_cpi
                    .zip(security.ref_cpi_base)
                    .and_then(|(c, b)| index_ratio(c, b));
                found.push((
                    asset.id,
                    security.maturity,
                    MaturityDetail {
                        quantity: asset.quantity,
                        face_usd: Some(asset.quantity * LOT_FACE),
                        principal_usd: Some(
                            (maturity_principal(ratio) * asset.quantity).round_dp(2),
                        ),
                    },
                ));
            }
            Market::Treasury => {
                if let Some(bond) = Bond::from_symbol(symbol) {
                    found.push((
                        asset.id,
                        bond.maturity,
                        MaturityDetail {
                            quantity: asset.quantity,
                            face_usd: None,
                            principal_usd: None,
                        },
                    ));
                }
            }
            _ => {}
        }
    }
    Ok(found)
}

/// A estimativa de renda dos Treasuries com cupom da carteira: os cupons dos
/// próximos 12 meses por lote (o contrato; no TIPS, com o index ratio mais
/// recente), em reais pelo câmbio de hoje, sem retenção lá fora
/// (`withholding::foreign_rate`: o juro de Treasury é isento), vezes a
/// quantidade de hoje. O que caiu nos
/// últimos 12 meses (`trailing_12m`) sai do livro, como nos outros ativos. O
/// Bill não paga cupom e fica de fora. Devolve também os CUSIPs sem
/// estimativa (sem câmbio ou sem os dados do título).
pub async fn estimate(
    store: &Store,
    assets: &[&crate::service::AssetView],
    ledgers: &HashMap<Uuid, Vec<crate::domain::ledger::Entry>>,
    with_ledger: bool,
    today: Date,
) -> (Vec<crate::income::AssetIncome>, Vec<String>) {
    use crate::domain::income::estimate::{
        last_payment, AssetEstimate, EstimateSource, GrossNet, UnitPayment,
    };
    use crate::domain::income::monthly_estimate;

    let mine: Vec<&crate::service::AssetView> = assets
        .iter()
        .copied()
        .filter(|a| a.asset.market() == Market::UsTreasury)
        .collect();
    if mine.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let cusips: Vec<String> = mine.iter().filter_map(|a| a.asset.symbol.clone()).collect();
    let securities = store
        .us_treasury_securities(&cusips)
        .await
        .unwrap_or_else(|error| {
            tracing::error!(error = %error, "titulos do treasury ilegiveis para a estimativa");
            HashMap::new()
        });
    let fx = store
        .quotes(&[USD_BRL_SYMBOL.to_owned()])
        .await
        .ok()
        .and_then(|mut q| q.remove(USD_BRL_SYMBOL))
        .map(|q| q.price);
    let cpi = if securities.values().any(|s| s.kind == SecurityKind::Tips) {
        store
            .us_treasury_ref_cpi(
                today - time::Duration::days(INCOME_AHEAD_DAYS),
                today + time::Duration::days(CPI_AHEAD_DAYS),
            )
            .await
            .unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    let withholding = crate::domain::income::withholding::foreign_rate(
        crate::domain::income::Origin::of(
            crate::domain::asset_class::AssetClass::IntlFixedIncome,
            Market::UsTreasury,
        ),
        crate::domain::income::IncomeKind::Interest,
    );
    // O cupom não tem retenção nos EUA, mas paga 15% aqui, na declaração
    // anual (Lei 14.754/2023, art. 2º, § 1º; o mesmo que `domain::tax::abroad`
    // cobra). A estimativa é "o que sobra": 85% do bruto. O recebido continua
    // sendo o que caiu na conta (bruto = líquido no provento): o imposto sai
    // depois, na declaração.
    let kept =
        (Decimal::ONE - withholding) * (Decimal::ONE - crate::domain::tax::abroad::ANNUAL_RATE);
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for view in mine {
        let Some(symbol) = view.asset.symbol.as_deref() else {
            continue;
        };
        let security = securities.get(symbol);
        if security.is_some_and(|s| !s.pays_coupon()) {
            continue;
        }
        let (Some(security), Some(rate)) = (security, fx) else {
            missing.push(symbol.to_owned());
            continue;
        };
        let ratio = |day: Date| match security.kind {
            SecurityKind::Tips => index_ratio(cpi_on(&cpi, day)?, security.ref_cpi_base?),
            _ => Some(Decimal::ONE),
        };
        let unit = |(day, amount): (Date, Decimal)| {
            let gross = (amount * ratio(day)? * rate).round_dp(8);
            Some(UnitPayment {
                ex_date: day,
                record_date: None,
                pay_date: Some(day),
                gross,
                net: (gross * kept).round_dp(8),
            })
        };
        let payments: Vec<UnitPayment> = security
            .coupons_between(
                today + time::Duration::days(1),
                today + time::Duration::days(365),
            )
            .into_iter()
            .filter_map(unit)
            .collect();
        // O último cupom pago, nos 365 dias até hoje (o dia do cupom é o da
        // data ex e o do pagamento; data com não há).
        let paid: Vec<UnitPayment> = security
            .coupons_between(today - time::Duration::days(364), today)
            .into_iter()
            .filter_map(unit)
            .collect();
        let per_unit_12m = GrossNet {
            gross: payments
                .iter()
                .map(|p| p.gross)
                .sum::<Decimal>()
                .round_dp(8),
            net: payments.iter().map(|p| p.net).sum::<Decimal>().round_dp(8),
        };
        let quantity = view.asset.quantity;
        let trailing_12m = with_ledger
            .then(|| {
                let entries = ledgers.get(&view.asset.id).map_or(&[][..], Vec::as_slice);
                coupon_incomes(security, entries, today, ratio, |_| Some(rate))
                    .map(|coupons| {
                        coupons
                            .iter()
                            .filter(|c| (today - c.pay_date).whole_days() < 365)
                            .map(|c| c.amounts.net)
                            .sum::<Decimal>()
                    })
                    .ok()
            })
            .flatten();
        found.push(crate::income::AssetIncome {
            asset_id: view.asset.id,
            estimate: AssetEstimate {
                source: EstimateSource::UsTreasury,
                per_unit_12m,
                monthly: GrossNet {
                    gross: monthly_estimate(per_unit_12m.gross, quantity),
                    net: monthly_estimate(per_unit_12m.net, quantity),
                },
                usual: None,
                above_usual: false,
                last_payment: last_payment(&paid, today),
            },
            trailing_12m,
            payments,
            ends: Some(security.maturity),
        });
    }
    (found, missing)
}
