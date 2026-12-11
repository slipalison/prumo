//! A lista de estudo dos EUA (`/study-list`; proposta de Metas § 6.2, frente
//! G; contrato em `docs/api.md`): até 100 ações, REITs ou ETFs dos EUA por
//! pessoa, com o estado da leitura da SEC, a régua (as respostas automáticas
//! das perguntas da pessoa) e a renda por cota quando houver. Da pessoa: sem o
//! prefixo de carteira. Nada vai à rede: pôr na lista só grava; as tarefas de
//! sempre leem na volta seguinte.

use std::collections::{BTreeSet, HashMap};

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::dto::decimal_out;
use super::strategy::MarkDto;
use super::us_fundamentals::{us_class, valid_us_symbol};
use super::{ApiJson, ApiPath, AppState, CurrentUser};
use crate::domain::asset_class::{AssetClass, Checklist, Market};
use crate::domain::auto_answers::AutoRule;
use crate::domain::fundamentals::us::sec_ticker;
use crate::error::{ApiError, ApiResult};
use crate::follows::{self, Follow};
use crate::sec::views::USD_BRL;
use crate::store::auto_answers::CachedAnswer;
use crate::store::market_income::{IncomeMarket, MarketIncome, PaperKind};
use crate::store::study_list::{StudyEntry, STUDY_LIST_LIMIT};
use crate::store::us_fundamentals::{UsStored, TICKERS_KEY};
use crate::study_list::{company_status, etf_status, kinds, StudyStatus};

/// O símbolo cabe na lista: o de `valid_us_symbol`, com até 10 caracteres (a
/// regra da migração 0059).
pub(super) fn study_symbol(raw: &str) -> Option<String> {
    valid_us_symbol(raw).filter(|s| s.len() <= 10)
}

pub(super) fn study_list_full() -> ApiError {
    ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        code: "study_list_full",
        title: "A lista de estudo esta cheia",
        detail: format!(
            "A lista de estudo tem o limite de {STUDY_LIST_LIMIT} papeis. Tire um para por outro."
        ),
        extensions: Vec::new(),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddRequest {
    pub symbol: String,
    pub asset_class: AssetClass,
}

#[derive(Debug, Serialize)]
pub struct StudyPriceDto {
    #[serde(with = "decimal_out")]
    pub price: Decimal,
    pub currency: String,
    /// O preço em reais pelo câmbio do dia (`null` sem câmbio).
    #[serde(with = "decimal_out::option")]
    pub price_brl: Option<Decimal>,
    #[serde(with = "time::serde::rfc3339")]
    pub as_of: OffsetDateTime,
}

/// A régua: as perguntas da pessoa ligadas a uma regra automática, no
/// questionário que vale para o papel, e o que o cache respondeu.
#[derive(Debug, Serialize)]
pub struct StudyAnswersDto {
    /// Os questionários que valeram (`stocks`, `real_estate`, `etf_core`…).
    pub checklists: Vec<Checklist>,
    pub rules: usize,
    pub yes: usize,
    pub no: usize,
    pub no_data: usize,
    #[serde(with = "time::serde::rfc3339")]
    pub computed_at: OffsetDateTime,
}

/// A renda por cota (`market_income`, a mesma conta da carteira), em reais
/// pelo câmbio do pedido; sem câmbio, nenhuma.
#[derive(Debug, Serialize)]
pub struct StudyIncomeDto {
    /// Em % ao ano, líquido dos 30% retidos nos EUA, pela média de até 5 anos
    /// (`null` sem preço em reais, ou sem histórico de proventos na fonte:
    /// marca `no_source_history`).
    #[serde(with = "decimal_out::option")]
    pub yield_percent: Option<Decimal>,
    /// O mesmo pelos 12 meses.
    #[serde(with = "decimal_out::option")]
    pub yield_12m_percent: Option<Decimal>,
    /// `u` e `u12`, em reais por cota por ano.
    #[serde(with = "decimal_out")]
    pub unit_net: Decimal,
    #[serde(with = "decimal_out")]
    pub recent_net: Decimal,
    /// As cinco janelas brutas por cota, em reais, da mais nova para a mais
    /// velha (`null`: janela sem dado).
    pub windows: Vec<Option<f64>>,
    /// Janelas inteiras na média.
    pub years: u8,
    /// As marcas do § 3.1, no formato de `/objectives/{id}/strategies`.
    pub marks: Vec<MarkDto>,
    #[serde(with = "time::serde::rfc3339")]
    pub computed_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub struct StudyItemDto {
    pub symbol: String,
    pub asset_class: AssetClass,
    /// `stock`, `reit` ou `etf` (o ETF pelo tipo do Yahoo).
    pub kind: &'static str,
    pub name: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub added_at: OffsetDateTime,
    pub status: StudyStatus,
    pub in_portfolio: bool,
    pub asset_id: Option<Uuid>,
    /// Fora da carteira: estudar e responder o questionário antes.
    pub needs_study: bool,
    pub price: Option<StudyPriceDto>,
    /// `null`: ainda sem resposta calculada, ou fora da régua (SEC desligada,
    /// sem dado na SEC).
    pub answers: Option<StudyAnswersDto>,
    /// `null`: o histórico de proventos ainda não foi lido.
    pub income: Option<StudyIncomeDto>,
    /// O andamento do questionário de estudo; `null` na carteira (lá vale a
    /// nota).
    pub questionnaire: Option<super::answers::QuestionnaireProgressDto>,
}

#[derive(Debug, Serialize)]
pub struct StudyListDto {
    pub limit: usize,
    pub count: usize,
    /// A leitura da SEC está desligada (sem `SEC_USER_AGENT`).
    pub sec_disabled: bool,
    pub items: Vec<StudyItemDto>,
}

fn percent(unit: Decimal, price: Option<Decimal>) -> Option<Decimal> {
    price
        .filter(|p| *p > Decimal::ZERO)
        .map(|p| (unit / p * Decimal::ONE_HUNDRED).round_dp(2))
}

/// A renda guardada em dólar vira reais pelo câmbio do pedido, o mesmo do
/// preço (conferência C-9).
fn income_dto(row: &MarketIncome, usd_brl: Decimal, price_brl: Option<Decimal>) -> StudyIncomeDto {
    let income = &row.income.converted(usd_brl);
    let unit = income.unit.unwrap_or(Decimal::ZERO);
    // Sem histórico na fonte (`unit` sem número): sem rendimento, com a marca.
    let price = price_brl.filter(|_| income.unit.is_some());
    StudyIncomeDto {
        yield_percent: percent(unit, price),
        yield_12m_percent: percent(income.unit_12m, price),
        unit_net: unit.round_dp(6),
        recent_net: income.unit_12m.round_dp(6),
        windows: income
            .windows
            .iter()
            .map(|w| w.and_then(|d| d.round_dp(6).to_f64()))
            .collect(),
        years: income.count,
        marks: income.marks.iter().map(MarkDto::from).collect(),
        computed_at: row.computed_at,
    }
}

/// Os questionários que valem para o papel: a regra do cadastro
/// (`checklist_for`), com o ETF pelo tipo do Yahoo.
fn checklists_of(entry: &StudyEntry, name: &str, kind: PaperKind) -> Vec<Checklist> {
    crate::study_list::resolution(&entry.symbol, entry.asset_class, name, kind).checklists()
}

fn answers_dto(
    symbol: &str,
    checklists: Vec<Checklist>,
    linked: &HashMap<Checklist, BTreeSet<AutoRule>>,
    cache: &HashMap<(String, AutoRule), CachedAnswer>,
) -> Option<StudyAnswersDto> {
    let rules: BTreeSet<AutoRule> = checklists
        .iter()
        .filter_map(|c| linked.get(c))
        .flatten()
        .copied()
        .collect();
    let cached: Vec<&CachedAnswer> = rules
        .iter()
        .filter_map(|rule| cache.get(&(symbol.to_owned(), *rule)))
        .collect();
    let computed_at = cached.iter().map(|c| c.computed_at).max()?;
    let yes = cached.iter().filter(|c| c.answer == Some(true)).count();
    let no = cached.iter().filter(|c| c.answer == Some(false)).count();
    Some(StudyAnswersDto {
        checklists,
        rules: rules.len(),
        yes,
        no,
        no_data: rules.len() - yes - no,
        computed_at,
    })
}

/// `GET /study-list`: a lista da pessoa, pelo símbolo.
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<StudyListDto>> {
    let store = &state.store;
    let entries = store.study_list(user.id).await?;
    let pairs: Vec<(String, AssetClass)> = entries
        .iter()
        .map(|e| (e.symbol.clone(), e.asset_class))
        .collect();
    let symbols: Vec<String> = pairs.iter().map(|(s, _)| s.clone()).collect();
    let kinds = kinds(store, &pairs).await?;
    let is_etf = |s: &String| kinds.get(s) == Some(&PaperKind::Etf);
    let companies: Vec<String> = symbols.iter().filter(|s| !is_etf(s)).cloned().collect();
    let etfs: Vec<String> = symbols.iter().filter(|s| is_etf(s)).cloned().collect();
    let stored = store.us_stored(&companies).await?;
    let etf_reads = store.study_etf_reads(&etfs).await?;
    let etf_disabled = store
        .etf_source(crate::store::etf_data::SEC_KEY)
        .await?
        .disabled_reason
        .is_some();
    let sec_disabled = store
        .sec_source(TICKERS_KEY)
        .await?
        .disabled_reason
        .is_some();
    let held: HashMap<String, Uuid> = store
        .assets(&store.person_scope(user.id).await?)
        .await?
        .into_iter()
        .filter(|a| us_class(a.asset_class) && !a.listed_on_b3)
        .filter_map(|a| a.symbol.as_deref().map(|s| (sec_ticker(s), a.id)))
        .collect();
    let mut quote_symbols: Vec<String> = symbols
        .iter()
        .filter_map(|s| Market::Us.quote_symbol(s))
        .collect();
    quote_symbols.push(USD_BRL.to_owned());
    let quotes = store.quotes(&quote_symbols).await?;
    let fx = quotes
        .get(USD_BRL)
        .map(|q| q.price)
        .filter(|p| *p > Decimal::ZERO);
    let incomes = store.market_income(IncomeMarket::Us, &symbols).await?;
    let mut linked: HashMap<Checklist, BTreeSet<AutoRule>> = HashMap::new();
    for question in store.questions(user.id).await? {
        if let Some(rule) = question.auto_rule {
            linked.entry(question.checklist).or_default().insert(rule);
        }
    }
    let cache = store.auto_answers_for(&symbols).await?;
    let progress = crate::answers::us_progress(store, user.id, &pairs).await?;

    let items = entries
        .into_iter()
        .map(|entry| {
            let kind = kinds
                .get(&entry.symbol)
                .copied()
                .unwrap_or(PaperKind::Stock);
            let record = stored.get(&entry.symbol);
            let status = if kind == PaperKind::Etf {
                etf_status(etf_disabled, etf_reads.get(&entry.symbol).copied())
            } else {
                company_status(record)
            };
            let quote = Market::Us
                .quote_symbol(&entry.symbol)
                .and_then(|q| quotes.get(&q))
                .filter(|q| q.price > Decimal::ZERO);
            let sec_name = match record {
                Some(UsStored::Ready(r)) => Some(r.filer.name.clone()),
                _ => None,
            };
            let name = sec_name.or_else(|| quote.and_then(|q| q.name.clone()));
            let price_brl = quote.and_then(|q| match q.currency.as_str() {
                "BRL" => Some(q.price),
                "USD" => fx.map(|rate| (q.price * rate).round_dp(6)),
                _ => None,
            });
            let price = quote.map(|q| StudyPriceDto {
                price: q.price,
                currency: q.currency.clone(),
                price_brl,
                as_of: q.as_of(),
            });
            let in_scale = matches!(status, StudyStatus::Ready | StudyStatus::Pending);
            let display = name.clone().unwrap_or_else(|| entry.symbol.clone());
            let answers = in_scale
                .then(|| {
                    answers_dto(
                        &entry.symbol,
                        checklists_of(&entry, &display, kind),
                        &linked,
                        &cache,
                    )
                })
                .flatten();
            let asset_id = held.get(&sec_ticker(&entry.symbol)).copied();
            StudyItemDto {
                questionnaire: asset_id
                    .is_none()
                    .then(|| progress.get(&entry.symbol).map(Into::into))
                    .flatten(),
                kind: kind.as_str(),
                name,
                added_at: entry.created_at,
                status,
                in_portfolio: asset_id.is_some(),
                asset_id,
                needs_study: asset_id.is_none(),
                price,
                answers,
                income: incomes
                    .get(&entry.symbol)
                    .zip(fx)
                    .map(|(row, rate)| income_dto(row, rate, price_brl)),
                symbol: entry.symbol,
                asset_class: entry.asset_class,
            }
        })
        .collect::<Vec<_>>();
    Ok(Json(StudyListDto {
        limit: STUDY_LIST_LIMIT,
        count: items.len(),
        sec_disabled,
        items,
    }))
}

/// `POST /study-list`: põe um papel dos EUA na lista (ou troca a classe de
/// quem já está). Cheia: 422 `study_list_full`. Só grava: a SEC, o Yahoo e as
/// respostas automáticas leem na volta seguinte das tarefas.
/// A resposta de `POST /study-list`: o papel como ficou e se entrou agora
/// (201) ou já estava (200, com a classe trocada se veio outra).
#[derive(Debug, Serialize)]
pub struct AddedDto {
    symbol: String,
    asset_class: AssetClass,
    created: bool,
}

pub async fn add(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(request): ApiJson<AddRequest>,
) -> ApiResult<(StatusCode, Json<AddedDto>)> {
    let symbol = study_symbol(&request.symbol)
        .ok_or_else(|| ApiError::validation("Simbolo dos EUA invalido."))?;
    if !us_class(request.asset_class) {
        return Err(ApiError::validation(
            "A lista de estudo aceita Acoes Internacionais ou REITs.",
        ));
    }
    let now = OffsetDateTime::now_utc();
    let followed = follows::follow_us(
        &state.store,
        user.id,
        &symbol,
        request.asset_class,
        now,
        None,
    )
    .await?;
    let status = match followed {
        Follow::Full => return Err(study_list_full()),
        Follow::Added => StatusCode::CREATED,
        Follow::Kept => StatusCode::OK,
    };
    Ok((
        status,
        Json(AddedDto {
            symbol,
            asset_class: request.asset_class,
            created: status == StatusCode::CREATED,
        }),
    ))
}

/// `DELETE /study-list/{symbol}`: tira da lista. O que é de carteira fica.
pub async fn remove(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(raw): ApiPath<String>,
) -> ApiResult<StatusCode> {
    let symbol = study_symbol(&raw).ok_or_else(ApiError::not_found)?;
    if follows::unfollow_us(&state.store, user.id, &symbol, None)
        .await?
        .is_some()
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn a_study_symbol_is_a_us_ticker_of_up_to_ten_characters() {
        assert_eq!(study_symbol(" brk.b "), Some("BRK.B".to_owned()));
        assert_eq!(study_symbol("ABCDEFGHIJ"), Some("ABCDEFGHIJ".to_owned()));
        assert_eq!(study_symbol("ABCDEFGHIJK"), None);
        assert_eq!(study_symbol("1ABC"), None);
    }

    #[test]
    fn the_full_list_answers_with_its_own_code() {
        let error = study_list_full();
        assert_eq!(error.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error.code, "study_list_full");
        assert!(error.detail.contains("100"));
    }

    #[test]
    fn yields_need_a_price() {
        assert_eq!(percent(dec!(7), Some(dec!(100))), Some(dec!(7.00)));
        assert_eq!(percent(dec!(7), Some(Decimal::ZERO)), None);
        assert_eq!(percent(dec!(7), None), None);
    }
}
