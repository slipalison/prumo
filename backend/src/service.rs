//! Junta banco, cotações e regras: a carteira como a tela a vê, o plano de
//! aporte e a atualização de cotações.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use rust_decimal::Decimal;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auto_answers::{score_in, AutoAnswerView, AutoChangeView, AutoData};
use crate::domain::allocation::{self, class_index, percent, round_cents, Holding, Plan, Targets};
use crate::domain::asset_class::{AssetClass, Market, UnitKind};
use crate::domain::ceiling::Ceiling;
use crate::domain::etf_metrics::Lending;
use crate::domain::income::today_in_brazil;
use crate::domain::ledger::{self, Performance, Position};
use crate::domain::portfolio::{PortfolioId, Scope};
use crate::domain::profit::{total_profit, AssetProfit, TotalProfit};
use crate::domain::questionnaire::{EtfVenue, Questionnaire, Resolution};
use crate::domain::scoring::{self, ScoreSource};
use crate::domain::sector::{reference_key, SectorInfo, SectorSource};
use crate::live::reading::LiveReading;
use crate::live::{self, LiveQuotes};
use crate::questionnaire::{has_class_answers, Identities};
use crate::quotes::{fx_symbol, Quote, QuoteError, QuoteProvider};
use crate::store::live::Watch;
use crate::store::{unit_value, Asset, Question, Store, StoreError, StoredQuote};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceSource {
    Quote,
    Manual,
    Missing,
}

impl PriceSource {
    pub fn as_str(self) -> &'static str {
        match self {
            PriceSource::Quote => "quote",
            PriceSource::Manual => "manual",
            PriceSource::Missing => "missing",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssetView {
    pub asset: Asset,
    pub unit_price: Option<Decimal>,
    pub currency: String,
    pub price_source: PriceSource,
    pub quote_updated_at: Option<OffsetDateTime>,
    pub current_value: Decimal,
    pub class_percent: Decimal,
    /// A fatia que o motor mira para o ativo dentro da classe (`peso / Σ
    /// pesos` dos ativos elegíveis, peso = nota + 1). Zero para quem não recebe
    /// aporte.
    pub ideal_class_percent: Decimal,
    /// A nota: sins − nãos no checklist (pode ser negativa), 0 a 10 na manual;
    /// 0 com `score_source` `None` (nunca avaliado).
    pub score: i16,
    pub score_source: ScoreSource,
    /// As respostas dadas à mão (vencem sempre).
    pub answers: HashMap<Uuid, bool>,
    /// A resposta automática de cada pergunta ligada a uma regra
    /// (`docs/respostas-automaticas.md`); conta na nota só onde a pessoa não
    /// respondeu.
    pub auto_answers: HashMap<Uuid, AutoAnswerView>,
    /// As mudanças das automáticas que contam na nota hoje (último ano).
    pub auto_changes: Vec<AutoChangeView>,
    /// O questionário do ativo e por quê (`domain::questionnaire`).
    pub resolution: Resolution,
    /// Quanto da carteira do ETF da B3 está emprestado (CDA da CVM), para a
    /// faixa "O que a regra garante"; `None` fora da B3 ou sem a carteira.
    pub lending: Option<Lending>,
    /// Setor e segmento da fonte pública; `None` fora de Ações Nacionais e FIIs,
    /// ou enquanto a fonte não respondeu.
    pub sector: Option<SectorInfo>,
    /// Preço médio, custo e rentabilidade, do cache do livro.
    pub performance: Performance,
    /// De que carteira vem a posição: uma parte por ativo de carteira. Numa
    /// carteira, uma só; em "Todas", o mesmo papel de várias carteiras vira
    /// uma linha, com uma parte de cada.
    pub parts: Vec<AssetPart>,
}

/// O pedaço de uma posição que está numa carteira.
#[derive(Debug, Clone, PartialEq)]
pub struct AssetPart {
    pub portfolio_id: PortfolioId,
    /// O ativo daquela carteira.
    pub asset_id: Uuid,
    pub quantity: Decimal,
    pub current_value: Decimal,
    /// A posição do livro daquele ativo (custo e lucro sem arredondar).
    pub position: Position,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClassView {
    pub asset_class: AssetClass,
    pub target_percent: Decimal,
    pub current_value: Decimal,
    pub current_percent: Decimal,
    pub asset_count: usize,
    pub eligible: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PortfolioView {
    pub total_value: Decimal,
    pub quotes_updated_at: Option<OffsetDateTime>,
    pub targets: Targets,
    pub classes: Vec<ClassView>,
    pub assets: Vec<AssetView>,
    pub questions: Vec<Question>,
    /// Ganho de capital (realizado e não realizado) mais os proventos recebidos.
    pub profit: TotalProfit,
}

impl AssetView {
    /// Como os avisos citam o ativo: o nome que a pessoa lê. O símbolo do
    /// título do Tesouro é uma chave, não um ticker.
    pub fn label(&self) -> String {
        match &self.asset.symbol {
            Some(symbol) if !self.asset.treasury => symbol.clone(),
            _ => self.asset.display_name.clone(),
        }
    }

    /// O ativo como o motor do aporte o enxerga, com o teto de hoje
    /// (`crate::ceiling`).
    pub(crate) fn holding(&self, ceiling: Ceiling) -> Holding {
        Holding {
            asset_id: self.asset.id,
            asset_class: self.asset.asset_class,
            label: self.label(),
            value: self.current_value,
            unit_price: self.unit_price,
            unit: self.asset.market().unit_kind(),
            score: self.rated_score(),
            ceiling,
            excluded: false,
        }
    }

    /// A nota de quem foi avaliado; `None` para o ativo nunca avaliado (sem
    /// checklist respondido e sem nota manual), que fica sem nota — nota 0
    /// calculada é outra coisa e recebe.
    fn rated_score(&self) -> Option<i16> {
        (self.score_source != ScoreSource::None).then_some(self.score)
    }
}

impl PortfolioView {
    pub fn asset(&self, id: Uuid) -> Option<&AssetView> {
        self.assets.iter().find(|a| a.asset.id == id)
    }

    /// Os símbolos do `chart` de que o valor desta carteira depende: o de cada
    /// ativo cotável e o câmbio das moedas que aparecem.
    pub fn quote_symbols(&self) -> BTreeSet<String> {
        let mut symbols: BTreeSet<String> = self
            .assets
            .iter()
            .filter_map(|a| {
                let symbol = a.asset.symbol.as_deref()?;
                a.asset.market().quote_symbol(symbol)
            })
            .collect();
        symbols.extend(
            self.assets
                .iter()
                .filter(|a| a.currency != "BRL")
                .map(|a| fx_symbol(&a.currency)),
        );
        symbols
    }
}

/// Preço em reais de um ativo e de onde ele veio.
fn resolve_price(
    asset: &Asset,
    quotes: &HashMap<String, StoredQuote>,
) -> (Option<Decimal>, String, PriceSource, Option<OffsetDateTime>) {
    if asset.market().unit_kind() == UnitKind::Value {
        return (Some(Decimal::ONE), "BRL".into(), PriceSource::Manual, None);
    }
    if let Some(price) = asset.manual_price {
        return (Some(price), "BRL".into(), PriceSource::Manual, None);
    }
    let quote = asset
        .symbol
        .as_deref()
        .and_then(|s| asset.market().quote_symbol(s))
        .and_then(|s| quotes.get(&s));
    let Some(quote) = quote else {
        return (None, "BRL".into(), PriceSource::Missing, None);
    };
    if quote.currency == "BRL" {
        return (
            Some(quote.price),
            quote.currency.clone(),
            PriceSource::Quote,
            Some(quote.as_of()),
        );
    }
    match quotes.get(&fx_symbol(&quote.currency)) {
        Some(fx) => (
            Some((quote.price * fx.price).round_dp(8)),
            quote.currency.clone(),
            PriceSource::Quote,
            Some(quote.as_of().min(fx.as_of())),
        ),
        None => (
            None,
            quote.currency.clone(),
            PriceSource::Missing,
            Some(quote.as_of()),
        ),
    }
}

/// Onde procurar o setor de um ativo. O título do Tesouro é renda fixa sem
/// setor B3/CVM: nem é procurado, e não conta como "sem setor" de ações ou FIIs.
fn sector_key(asset: &Asset) -> Option<(SectorSource, String)> {
    if asset.treasury {
        return None;
    }
    reference_key(asset.asset_class, asset.symbol.as_deref()?)
}

/// A carteira (ou "Todas") inteira, pronta para a tela. Os critérios são da
/// pessoa; ativos, posições e lucro, do alcance. Em "Todas": as posições do
/// mesmo papel (classe e símbolo) juntadas numa linha, com a parte de cada
/// carteira; meta só existe numa carteira (`Scope::single`: "Todas" com mais
/// de uma mostra só a distribuição real, alvo zero em toda classe).
pub async fn portfolio(
    store: &Store,
    user: Uuid,
    scope: &Scope,
) -> Result<PortfolioView, StoreError> {
    let targets = match scope.single() {
        Some(portfolio) => store.goals(portfolio).await?,
        None => Targets::default(),
    };
    let assets = store.portfolio_assets(scope).await?;
    let questions = store.questions(user).await?;
    let answers = store.answers(scope).await?;
    // O cache da posição (livro já consolidado): uma leitura de `assets`, sem
    // refazer o livro — o stream chama isto a cada preço que muda.
    let positions = store.positions(scope).await?;

    let symbols: Vec<String> = assets
        .iter()
        .filter_map(|(_, a)| a.symbol.as_deref().and_then(|s| a.market().quote_symbol(s)))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut quotes = store.quotes(&symbols).await?;
    let fx: Vec<String> = quotes
        .values()
        .filter(|q| q.currency != "BRL")
        .map(|q| fx_symbol(&q.currency))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    quotes.extend(store.quotes(&fx).await?);

    let keys: Vec<_> = assets
        .iter()
        .filter_map(|(_, a)| sector_key(a))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let sectors = store.sector_reference(&keys).await?;

    let mut by_asset: HashMap<Uuid, HashMap<Uuid, bool>> = HashMap::new();
    for answer in answers {
        by_asset
            .entry(answer.asset_id)
            .or_default()
            .insert(answer.question_id, answer.answer);
    }

    // O questionário de cada ativo (ETF ou o da classe), do que está guardado.
    let identities = Identities::load(store, assets.iter().map(|(_, a)| a)).await?;
    let empty = HashMap::new();
    let resolutions: HashMap<Uuid, Resolution> = assets
        .iter()
        .map(|(_, a)| {
            let answered = has_class_answers(a, &questions, by_asset.get(&a.id).unwrap_or(&empty));
            (a.id, identities.resolve(a, answered))
        })
        .collect();

    // O emprestado dos ETFs da B3 ("O que a regra garante"): só o banco.
    let b3_etfs: Vec<String> = assets
        .iter()
        .filter(|(_, a)| resolutions.get(&a.id).is_some_and(is_b3_etf))
        .filter_map(|(_, a)| a.symbol.clone())
        .collect();
    let lent = store
        .etf_lending(&b3_etfs, today_in_brazil(OffsetDateTime::now_utc()))
        .await?;

    // As respostas automáticas: só o cache, nunca a rede.
    let asset_refs: Vec<(&Asset, &Resolution)> = assets
        .iter()
        .filter_map(|(_, a)| resolutions.get(&a.id).map(|r| (a, r)))
        .collect();
    let auto = AutoData::load(store, &asset_refs, OffsetDateTime::now_utc()).await?;

    let views: Vec<AssetView> = assets
        .into_iter()
        .map(|(portfolio_id, mut asset)| {
            // Quantidade e custo da mesma leitura: o valor e o custo batem
            // mesmo que um lançamento entre entre as duas consultas.
            let position = positions.get(&asset.id).copied().unwrap_or(Position {
                quantity: asset.quantity,
                ..Position::EMPTY
            });
            asset.quantity = position.quantity;
            let (unit_price, currency, price_source, quote_updated_at) =
                resolve_price(&asset, &quotes);
            let answers = by_asset.remove(&asset.id).unwrap_or_default();
            let resolution = resolutions
                .get(&asset.id)
                .cloned()
                .unwrap_or_else(|| identities.resolve(&asset, false));
            // A resposta da pessoa vence; a automática só no branco. Só as
            // perguntas do questionário do ativo contam.
            let auto_answers = auto.for_asset(&asset, &resolution, &questions);
            let (score, score_source) =
                score_in(&asset, &resolution, &questions, &answers, &auto_answers);
            let auto_changes = auto.changes_for(&asset, &resolution, &questions, &answers);
            let unit = asset.market().unit_kind();
            let current_value = round_cents(
                unit_price
                    .map(|p| unit_value(unit, asset.quantity, p))
                    .unwrap_or(Decimal::ZERO),
            );
            let sector = sector_key(&asset).and_then(|key| sectors.get(&key).cloned());
            let lending = resolutions
                .get(&asset.id)
                .filter(|r| is_b3_etf(r))
                .and(asset.symbol.as_ref())
                .and_then(|symbol| lent.get(symbol).copied());
            let performance =
                ledger::performance(&position, unit_price.map(|_| current_value), unit);
            let parts = vec![AssetPart {
                portfolio_id,
                asset_id: asset.id,
                quantity: asset.quantity,
                current_value,
                position,
            }];
            AssetView {
                asset,
                unit_price,
                currency,
                price_source,
                quote_updated_at,
                current_value,
                class_percent: Decimal::ZERO,
                ideal_class_percent: Decimal::ZERO,
                score,
                score_source,
                answers,
                auto_answers,
                auto_changes,
                resolution,
                lending,
                sector,
                performance,
                parts,
            }
        })
        .collect();
    let mut views = if scope.is_all() {
        merge_views(views)
    } else {
        views
    };

    let total_value: Decimal = views.iter().map(|v| v.current_value).sum();
    let mut class_values = [Decimal::ZERO; 7];
    let mut class_counts = [0usize; 7];
    let mut class_eligible = [false; 7];
    for view in &views {
        let i = class_index(view.asset.asset_class);
        class_values[i] += view.current_value;
        class_counts[i] += 1;
        // Nota ≥ 0 e preço: quem tem fatia na composição-alvo. O teto fica de
        // fora, como no ideal: ele depende das referências do dia, que só o
        // plano resolve, e aparece por ativo e no plano.
        class_eligible[i] |= scoring::weight(view.rated_score()) > 0
            && view.unit_price.is_some_and(|p| p > Decimal::ZERO);
    }
    // O ideal não depende do teto (filtro de compra do aporte, não da
    // composição-alvo).
    let holdings: Vec<Holding> = views.iter().map(|v| v.holding(Ceiling::None)).collect();
    let ideal = allocation::ideal_class_percents(&holdings);
    for (view, ideal) in views.iter_mut().zip(ideal) {
        view.class_percent = percent(
            view.current_value,
            class_values[class_index(view.asset.asset_class)],
        );
        view.ideal_class_percent = round_cents(ideal);
    }
    let bp_sum = targets.sum().max(1);
    let classes = AssetClass::ALL
        .into_iter()
        .map(|class| {
            let i = class_index(class);
            ClassView {
                asset_class: class,
                target_percent: percent(Decimal::from(targets.get(class)), Decimal::from(bp_sum)),
                current_value: class_values[i],
                current_percent: percent(class_values[i], total_value),
                asset_count: class_counts[i],
                eligible: class_eligible[i],
            }
        })
        .collect();
    let quotes_updated_at = views.iter().filter_map(|v| v.quote_updated_at).min();
    let (income_received, removed_assets) = store
        .profit_inputs(scope, today_in_brazil(OffsetDateTime::now_utc()))
        .await?;
    let profit_assets: Vec<AssetProfit> = views
        .iter()
        .map(|v| AssetProfit {
            asset_id: v.asset.id,
            label: v.label(),
            quantity: v.asset.quantity,
            performance: v.performance,
        })
        .collect();
    let profit = total_profit(&profit_assets, income_received, removed_assets);

    Ok(PortfolioView {
        total_value,
        quotes_updated_at,
        targets,
        classes,
        assets: views,
        questions,
        profit,
    })
}

/// O que junta dois ativos de carteiras diferentes numa linha de "Todas": a
/// classe e o símbolo. Sem símbolo (renda fixa por valor), cada ativo é a
/// própria linha.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum MergeKey {
    Symbol(AssetClass, String),
    Alone(Uuid),
}

fn merge_key(asset: &Asset) -> MergeKey {
    match &asset.symbol {
        Some(symbol) => MergeKey::Symbol(asset.asset_class, symbol.clone()),
        None => MergeKey::Alone(asset.id),
    }
}

/// Soma as posições do livro: o custo (e o lucro) só é conhecido se o de
/// todas as partes for.
fn sum_positions(parts: &[AssetPart]) -> Position {
    let sum = |values: Vec<Option<Decimal>>| values.into_iter().sum::<Option<Decimal>>();
    Position {
        quantity: parts.iter().map(|p| p.quantity).sum(),
        cost_basis: sum(parts.iter().map(|p| p.position.cost_basis).collect()),
        realized_gain: sum(parts.iter().map(|p| p.position.realized_gain).collect()),
    }
}

/// "Todas": junta as linhas do mesmo papel, na ordem da primeira aparição (a
/// ordem das carteiras). A linha juntada fica com o id, o cadastro, o preço, a
/// nota e as respostas do ativo da primeira carteira; quantidade, valor, custo
/// e lucro são a soma das partes.
fn merge_views(views: Vec<AssetView>) -> Vec<AssetView> {
    let mut order: Vec<MergeKey> = Vec::new();
    let mut groups: HashMap<MergeKey, Vec<AssetView>> = HashMap::new();
    for view in views {
        let key = merge_key(&view.asset);
        if !groups.contains_key(&key) {
            order.push(key.clone());
        }
        groups.entry(key).or_default().push(view);
    }
    order
        .into_iter()
        .filter_map(|key| groups.remove(&key))
        .filter_map(|group| {
            let mut group = group.into_iter();
            let mut merged = group.next()?;
            for other in group {
                merged.parts.extend(other.parts);
            }
            if merged.parts.len() > 1 {
                let position = sum_positions(&merged.parts);
                merged.asset.quantity = position.quantity;
                merged.current_value = merged.parts.iter().map(|p| p.current_value).sum();
                merged.performance = ledger::performance(
                    &position,
                    merged.unit_price.map(|_| merged.current_value),
                    merged.asset.market().unit_kind(),
                );
            }
            Some(merged)
        })
        .collect()
}

/// O plano para `amount` e a carteira de onde ele saiu. O teto de cada ativo
/// é o de hoje, pela escolha da pessoa (`crate::ceiling::resolve_ceilings`).
pub async fn plan(
    store: &Store,
    user: Uuid,
    portfolio_id: PortfolioId,
    amount: Decimal,
) -> Result<(Plan, PortfolioView), StoreError> {
    let view = portfolio(store, user, &Scope::One(portfolio_id)).await?;
    let today = today_in_brazil(OffsetDateTime::now_utc());
    let ceilings = crate::ceiling::resolve_ceilings(store, user, &view, today).await?;
    let holdings: Vec<Holding> = view
        .assets
        .iter()
        .map(|a| a.holding(ceilings.get(&a.asset.id).copied().unwrap_or_default()))
        .collect();
    let limits = store.allocation_limits(portfolio_id).await?;
    let plan = allocation::plan(amount, view.targets, &holdings, limits);
    Ok((plan, view))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefreshReport {
    pub refreshed: usize,
    pub failed: Vec<String>,
}

/// Busca cotações no provedor e guarda no banco.
pub struct QuoteService {
    store: Store,
    provider: Arc<dyn QuoteProvider>,
    live: Arc<LiveQuotes>,
}

impl QuoteService {
    pub fn new(store: Store, provider: Arc<dyn QuoteProvider>, live: Arc<LiveQuotes>) -> Self {
        Self {
            store,
            provider,
            live,
        }
    }

    pub fn provider(&self) -> &dyn QuoteProvider {
        self.provider.as_ref()
    }

    /// O preço ao vivo: avisos de preço novo e a assinatura do streamer.
    pub fn live(&self) -> &Arc<LiveQuotes> {
        &self.live
    }

    /// Cota um ativo agora, para ele já aparecer com preço. Falha não é erro
    /// para quem chama: o ativo fica sem preço até a próxima rodada. O título
    /// do Tesouro não tem o que buscar: o preço do dia já está no banco, posto
    /// pela rodada diária.
    pub async fn quote_now(&self, market: Market, symbol: &str) -> Option<Quote> {
        if !market.from_provider() {
            return self.stored_quote(market, symbol).await;
        }
        let report = self.refresh(&[(market, symbol.to_owned())]).await;
        if report.refreshed == 0 {
            return None;
        }
        // Símbolo novo no banco: o streamer passa a acompanhar já.
        self.live.resync();
        self.stored_quote(market, symbol).await
    }

    /// Alguém está olhando a página do papel da B3 `symbol`: ele é acompanhado
    /// ao vivo enquanto ela pedir ([`live::WATCH`]). A cotação que falta é pedida
    /// à parte, sem ninguém esperar; o papel que ninguém tem entra na assinatura
    /// quando ela chega, como o de quem passa a seguir. Só chame com papel que o
    /// app conhece.
    pub async fn watch(
        self: &Arc<Self>,
        symbol: &str,
        now: OffsetDateTime,
    ) -> Result<Watch, StoreError> {
        let watch = self.store.watch_symbol(symbol, now, live::WATCH).await?;
        if watch == (Watch::Watching { ask: true }) {
            let service = Arc::clone(self);
            let symbol = symbol.to_owned();
            tokio::spawn(async move {
                // Já tem cotação: a assinatura não espera a nova.
                service.live.resync();
                let _ = service.quote_now(Market::B3, &symbol).await;
            });
        }
        Ok(watch)
    }

    /// O preço de agora do papel da B3 `symbol`, com o volume do dia e se dá para
    /// confiar nele. Só o banco.
    pub async fn live_reading(
        &self,
        symbol: &str,
        now: OffsetDateTime,
    ) -> Result<LiveReading, StoreError> {
        let paper = self.store.live_paper(symbol, now).await?;
        Ok(live::reading::reading(
            &paper,
            self.live.connection().is_up(),
            now,
        ))
    }

    /// A cotação que o banco guarda do ativo, sem ir à rede.
    async fn stored_quote(&self, market: Market, symbol: &str) -> Option<Quote> {
        let provider_symbol = market.quote_symbol(symbol)?;
        let stored = self.store.quotes(&[provider_symbol]).await.ok()?;
        stored.into_values().next().map(|q| Quote {
            symbol: q.symbol,
            price: q.price,
            currency: q.currency,
            name: q.name,
            traded_at: q.traded_at,
        })
    }

    /// Atualiza os símbolos dados e o câmbio das moedas que aparecerem, e
    /// avisa quem acompanha a carteira ao vivo. O título do Tesouro fica de
    /// fora: quem o atualiza é a rodada diária de [`crate::treasury`].
    pub async fn refresh(&self, targets: &[(Market, String)]) -> RefreshReport {
        let mut report = RefreshReport::default();
        let mut currencies = BTreeSet::new();
        let mut stored = BTreeSet::new();
        for (market, symbol) in targets {
            if !market.from_provider() {
                continue;
            }
            let Some(provider_symbol) = market.quote_symbol(symbol) else {
                continue;
            };
            match self.fetch_and_store(&provider_symbol).await {
                Ok(quote) => {
                    report.refreshed += 1;
                    if quote.currency != "BRL" {
                        currencies.insert(quote.currency);
                    }
                    stored.insert(provider_symbol);
                }
                Err(error) => {
                    tracing::warn!(symbol = %provider_symbol, error = %error, "cotacao nao atualizada");
                    report.failed.push(symbol.clone());
                }
            }
        }
        for currency in currencies {
            let symbol = fx_symbol(&currency);
            match self.fetch_and_store(&symbol).await {
                Ok(_) => {
                    stored.insert(symbol);
                }
                Err(error) => {
                    tracing::warn!(symbol = %symbol, error = %error, "cambio nao atualizado");
                }
            }
        }
        self.live.announce(stored);
        report
    }

    async fn fetch_and_store(&self, provider_symbol: &str) -> Result<Quote, QuoteError> {
        let mut quote = self.provider.quote(provider_symbol).await?;
        quote.symbol = provider_symbol.to_owned();
        self.store
            .upsert_quote(&quote, OffsetDateTime::now_utc())
            .await
            .map_err(|e| QuoteError::Unavailable(e.to_string()))?;
        Ok(quote)
    }

    /// Todas as carteiras, os ativos seguidos (docs/mercado.md) e os papéis
    /// das listas de estudo dos EUA.
    pub async fn refresh_all(&self) -> RefreshReport {
        let followed = self.store.followed_symbols().await.unwrap_or_else(|error| {
            tracing::error!(error = %error, "seguidos ilegiveis");
            Vec::new()
        });
        let studied = crate::study_list::tracked(&self.store)
            .await
            .unwrap_or_else(|error| {
                tracing::error!(error = %error, "lista de estudo ilegivel");
                Vec::new()
            });
        match self.store.tracked_symbols().await {
            Ok(mut symbols) => {
                let extra = followed
                    .into_iter()
                    .map(|symbol| (Market::B3, symbol))
                    .chain(studied);
                for target in extra {
                    if !symbols.contains(&target) {
                        symbols.push(target);
                    }
                }
                self.refresh(&symbols).await
            }
            Err(error) => {
                tracing::error!(error = %error, "nao foi possivel listar os simbolos");
                RefreshReport::default()
            }
        }
    }

    /// Rodada periódica, até o processo encerrar.
    pub fn spawn_refresher(self: Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let report = self.refresh_all().await;
                tracing::info!(
                    refreshed = report.refreshed,
                    failed = report.failed.len(),
                    "cotacoes atualizadas"
                );
            }
        })
    }
}

/// O ativo está num questionário de ETF da B3, ou é reconhecido como ETF da B3.
fn is_b3_etf(r: &Resolution) -> bool {
    matches!(
        r.questionnaire,
        Some(Questionnaire::Etf {
            venue: EtfVenue::B3,
            ..
        })
    ) || r.identity.as_ref().is_some_and(|i| i.venue == EtfVenue::B3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn asset(class: AssetClass, symbol: Option<&str>, manual: Option<Decimal>) -> Asset {
        Asset {
            id: Uuid::new_v4(),
            asset_class: class,
            symbol: symbol.map(str::to_owned),
            display_name: "x".into(),
            quantity: dec!(1),
            manual_price: manual,
            score_override: None,
            listed_on_b3: class.native_market() == Market::B3,
            treasury: false,
            ceiling: crate::domain::ceiling::CeilingChoice::None,
            tax_instrument: crate::domain::tax_book::TaxInstrument::Stock,
            tax_instrument_custom: false,
            checklist_choice: None,
        }
    }

    fn stored(symbol: &str, price: Decimal, currency: &str) -> (String, StoredQuote) {
        (
            symbol.to_owned(),
            StoredQuote {
                symbol: symbol.to_owned(),
                price,
                currency: currency.to_owned(),
                name: None,
                fetched_at: OffsetDateTime::now_utc(),
                traded_at: None,
            },
        )
    }

    fn view(
        asset: Asset,
        portfolio: PortfolioId,
        value: Decimal,
        cost: Option<Decimal>,
    ) -> AssetView {
        let position = Position {
            quantity: asset.quantity,
            cost_basis: cost,
            realized_gain: Some(dec!(1)),
        };
        let unit = asset.market().unit_kind();
        AssetView {
            unit_price: Some(value / asset.quantity),
            currency: "BRL".into(),
            price_source: PriceSource::Quote,
            quote_updated_at: None,
            current_value: value,
            class_percent: Decimal::ZERO,
            ideal_class_percent: Decimal::ZERO,
            score: 5,
            score_source: ScoreSource::Manual,
            answers: HashMap::new(),
            auto_answers: HashMap::new(),
            auto_changes: Vec::new(),
            resolution: crate::domain::questionnaire::checklist_for(
                asset.asset_class,
                asset.market(),
                asset.tax_instrument,
                None,
                None,
                false,
            ),
            lending: None,
            sector: None,
            performance: ledger::performance(&position, Some(value), unit),
            parts: vec![AssetPart {
                portfolio_id: portfolio,
                asset_id: asset.id,
                quantity: asset.quantity,
                current_value: value,
                position,
            }],
            asset,
        }
    }

    #[test]
    fn all_portfolios_join_the_same_ticker_and_keep_each_part() {
        let (a, b) = (PortfolioId(Uuid::new_v4()), PortfolioId(Uuid::new_v4()));
        let knri_a = Asset {
            quantity: dec!(10),
            ..asset(AssetClass::BrReits, Some("KNRI11"), None)
        };
        let knri_b = Asset {
            quantity: dec!(5),
            ..asset(AssetClass::BrReits, Some("KNRI11"), None)
        };
        let cdb_a = asset(AssetClass::FixedIncome, None, None);
        let cdb_b = asset(AssetClass::FixedIncome, None, None);
        let first_id = knri_a.id;
        let merged = merge_views(vec![
            view(knri_a, a, dec!(1420), Some(dec!(1300))),
            view(cdb_a, a, dec!(1), Some(dec!(1))),
            view(knri_b, b, dec!(710), Some(dec!(600))),
            view(cdb_b, b, dec!(1), None),
        ]);
        // O mesmo papel vira uma linha; renda fixa sem símbolo, não.
        assert_eq!(merged.len(), 3);
        let knri = &merged[0];
        assert_eq!(knri.asset.id, first_id);
        assert_eq!(knri.asset.quantity, dec!(15));
        assert_eq!(knri.current_value, dec!(2130));
        assert_eq!(knri.parts.len(), 2);
        assert_eq!(knri.parts[1].portfolio_id, b);
        assert_eq!(knri.performance.cost_basis, Some(dec!(1900)));
        assert_eq!(knri.performance.average_price, Some(dec!(126.66666667)));
        assert_eq!(knri.performance.unrealized_gain, Some(dec!(230)));
        assert_eq!(knri.performance.realized_gain, Some(dec!(2)));
        // Custo desconhecido numa parte: desconhecido na linha.
        let unknown = merge_views(vec![
            view(
                Asset {
                    quantity: dec!(1),
                    ..asset(AssetClass::BrStocks, Some("WEGE3"), None)
                },
                a,
                dec!(50),
                Some(dec!(40)),
            ),
            view(
                Asset {
                    quantity: dec!(1),
                    ..asset(AssetClass::BrStocks, Some("WEGE3"), None)
                },
                b,
                dec!(50),
                None,
            ),
        ]);
        assert_eq!(unknown[0].performance.cost_basis, None);
        assert_eq!(unknown[0].performance.unrealized_gain, None);
    }

    #[test]
    fn treasury_bonds_and_other_classes_have_no_sector_key() {
        let key = sector_key;
        let stock = asset(AssetClass::BrStocks, Some("WEGE3"), None);
        assert_eq!(
            key(&stock),
            Some((SectorSource::B3Stocks, "WEGE".to_owned()))
        );
        // Título do Tesouro: renda fixa sem setor B3/CVM, nem chega a procurar.
        let bond = Asset {
            treasury: true,
            listed_on_b3: false,
            ..asset(AssetClass::FixedIncome, Some("TD-IPCA-20350515"), None)
        };
        assert_eq!(key(&bond), None);
        // Mesmo que a marca faltasse, a classe e o formato já não têm fonte.
        let unmarked = asset(AssetClass::FixedIncome, Some("TD-IPCA-20350515"), None);
        assert_eq!(key(&unmarked), None);
        assert_eq!(key(&asset(AssetClass::FixedIncome, None, None)), None);
    }

    #[test]
    fn price_comes_from_the_right_place() {
        let quotes: HashMap<String, StoredQuote> = [
            stored("KNRI11.SA", dec!(142), "BRL"),
            stored("QBTC11.SA", dec!(52), "BRL"),
            stored("AAPL", dec!(200), "USD"),
            stored("USDBRL=X", dec!(5.5), "BRL"),
            stored("ETH-USD", dec!(3000), "USD"),
            stored("VOD.L", dec!(70), "GBP"),
        ]
        .into_iter()
        .collect();

        let (price, _, source, _) =
            resolve_price(&asset(AssetClass::FixedIncome, None, None), &quotes);
        assert_eq!((price, source), (Some(Decimal::ONE), PriceSource::Manual));

        let (price, _, source, _) = resolve_price(
            &asset(AssetClass::BrReits, Some("KNRI11"), Some(dec!(150))),
            &quotes,
        );
        assert_eq!((price, source), (Some(dec!(150)), PriceSource::Manual));

        let (price, currency, source, at) =
            resolve_price(&asset(AssetClass::BrReits, Some("KNRI11"), None), &quotes);
        assert_eq!(
            (price, currency.as_str(), source),
            (Some(dec!(142)), "BRL", PriceSource::Quote)
        );
        assert!(at.is_some());

        let (price, currency, source, _) =
            resolve_price(&asset(AssetClass::IntlStocks, Some("AAPL"), None), &quotes);
        assert_eq!(
            (price, currency.as_str(), source),
            (Some(dec!(1100)), "USD", PriceSource::Quote)
        );

        let (price, _, source, _) =
            resolve_price(&asset(AssetClass::Crypto, Some("ETH"), None), &quotes);
        assert_eq!((price, source), (Some(dec!(16500)), PriceSource::Quote));

        // ETF de bitcoin da B3 dentro de Criptomoedas: cota em reais, sem câmbio.
        // Sem a marca, o mesmo símbolo vira `QBTC11-USD` e fica sem preço.
        let etf = Asset {
            listed_on_b3: true,
            ..asset(AssetClass::Crypto, Some("QBTC11"), None)
        };
        let (price, currency, source, _) = resolve_price(&etf, &quotes);
        assert_eq!(
            (price, currency.as_str(), source),
            (Some(dec!(52)), "BRL", PriceSource::Quote)
        );
        let (price, _, source, _) =
            resolve_price(&asset(AssetClass::Crypto, Some("QBTC11"), None), &quotes);
        assert_eq!((price, source), (None, PriceSource::Missing));

        let (price, _, source, _) =
            resolve_price(&asset(AssetClass::IntlStocks, Some("VOD.L"), None), &quotes);
        assert_eq!((price, source), (None, PriceSource::Missing));

        let (price, _, source, _) =
            resolve_price(&asset(AssetClass::BrStocks, Some("NADA3"), None), &quotes);
        assert_eq!((price, source), (None, PriceSource::Missing));
        assert_eq!(PriceSource::Missing.as_str(), "missing");
        assert_eq!(PriceSource::Quote.as_str(), "quote");
        assert_eq!(PriceSource::Manual.as_str(), "manual");
    }
}
