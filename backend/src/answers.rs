//! O questionário de um ativo para responder à mão, na página ou pelo
//! assistente (docs/api.md, "Respostas do questionário"; docs/mcp.md): de que
//! ativo se trata (seguido, na lista de estudo, na carteira), que questionário
//! vale, as respostas da pessoa e as do dado público, e o andamento das listas.
//! Só o banco, nenhuma rede.

use std::collections::HashMap;

use time::OffsetDateTime;
use uuid::Uuid;

use crate::auto_answers::AutoAnswerView;
use crate::criteria::{cached_answers, universe_questionnaire};
use crate::domain::answers::{Answered, Origin, Tally};
use crate::domain::asset_class::{AssetClass, Checklist, Market};
use crate::domain::auto_answers::AutoRule;
use crate::domain::fundamentals::us::sec_ticker;
use crate::domain::income_auto::parse_ticker;
use crate::domain::market::Kind;
use crate::domain::portfolio::PortfolioId;
use crate::domain::questionnaire::Questionnaire;
use crate::questionnaire::resolve_one;
use crate::service;
use crate::store::answers::{ManualAnswer, StudyKey, StudySummary};
use crate::store::auto_answers::CachedAnswer;
use crate::store::market_income::PaperKind;
use crate::store::{Asset, Question, Store, StoreError};

/// Um ativo da pessoa, numa carteira, com as partes do questionário dele.
#[derive(Debug, Clone)]
pub struct Held {
    pub portfolio: PortfolioId,
    pub asset: Asset,
    pub checklists: Vec<Checklist>,
}

/// O ativo cujo questionário se lê ou responde.
#[derive(Debug, Clone)]
pub struct Target {
    /// `B3` ou `Us`.
    pub market: Market,
    pub symbol: String,
    pub class: AssetClass,
    pub questionnaire: Questionnaire,
    /// Seguido (B3) ou na lista de estudo (EUA).
    pub followed: bool,
    /// Os ativos da pessoa com o símbolo, nas carteiras, que têm questionário
    /// (pela ordem das carteiras).
    pub held: Vec<Held>,
    pub name: Option<String>,
    /// B3: ação, unit ou FII do universo (`None` fora dele).
    pub kind: Option<Kind>,
}

impl Target {
    pub fn in_portfolio(&self) -> bool {
        !self.held.is_empty()
    }

    pub fn study_key(&self, user: Uuid) -> StudyKey {
        StudyKey {
            user,
            market: self.market,
            symbol: self.symbol.clone(),
        }
    }

    pub fn checklists(&self) -> Vec<Checklist> {
        self.questionnaire.checklists()
    }
}

/// O símbolo da B3 como o mercado guarda (`FORT3`, `TIJO11`); `None` se não é.
pub fn b3_symbol(raw: &str) -> Option<String> {
    let upper = raw.trim().to_ascii_uppercase();
    parse_ticker(&upper)
        .filter(|t| t.code == upper)
        .map(|_| upper)
}

/// O mesmo papel: nos EUA pela grafia da SEC (`BRK.B` = `BRK-B`); nas outras
/// bolsas, sem diferença de caixa.
pub(crate) fn same_symbol(market: Market, held: &str, wanted: &str) -> bool {
    match market {
        Market::Us => sec_ticker(held) == sec_ticker(wanted),
        _ => held.eq_ignore_ascii_case(wanted),
    }
}

/// Os ativos da pessoa com o símbolo, com o questionário de cada um.
async fn held(
    store: &Store,
    user: Uuid,
    market: Market,
    symbol: &str,
) -> Result<Vec<(Held, Questionnaire)>, StoreError> {
    let scope = store.person_scope(user).await?;
    let mut out = Vec::new();
    for (portfolio, asset) in store.portfolio_assets(&scope).await? {
        let matches = asset.market() == market
            && asset
                .symbol
                .as_deref()
                .is_some_and(|s| same_symbol(market, s, symbol));
        if !matches {
            continue;
        }
        let resolution = resolve_one(store, user, portfolio, &asset).await?;
        if let Some(questionnaire) = resolution.questionnaire {
            out.push((
                Held {
                    portfolio,
                    checklists: resolution.checklists(),
                    asset,
                },
                questionnaire,
            ));
        }
    }
    Ok(out)
}

/// Um papel da B3: o da carteira, ou o do universo do mercado. `None` fora dos
/// dois.
pub async fn resolve_b3(
    store: &Store,
    user: Uuid,
    symbol: &str,
) -> Result<Option<Target>, StoreError> {
    let held = held(store, user, Market::B3, symbol).await?;
    let followed = store
        .market_follows(user)
        .await?
        .iter()
        .any(|(s, _)| s == symbol);
    let row = store
        .market_screen_rows(&[symbol.to_owned()])
        .await?
        .remove(symbol);
    let (class, questionnaire) = match (held.first(), &row) {
        (Some((h, questionnaire)), _) => (h.asset.asset_class, *questionnaire),
        (None, Some(row)) => (
            match row.kind {
                Kind::Fund => AssetClass::BrReits,
                Kind::Stock | Kind::Unit => AssetClass::BrStocks,
            },
            universe_questionnaire(row.kind),
        ),
        (None, None) => return Ok(None),
    };
    let name = row
        .as_ref()
        .map(|r| r.name.clone())
        .or_else(|| held.first().map(|(h, _)| h.asset.display_name.clone()));
    Ok(Some(Target {
        market: Market::B3,
        symbol: symbol.to_owned(),
        class,
        questionnaire,
        followed,
        kind: row.map(|r| r.kind),
        held: held.into_iter().map(|(h, _)| h).collect(),
        name,
    }))
}

/// Um papel dos EUA: o da carteira, o da lista de estudo ou, fora dos dois,
/// o da classe pedida (`intl_stocks` sem classe).
pub async fn resolve_us(
    store: &Store,
    user: Uuid,
    symbol: &str,
    class: Option<AssetClass>,
) -> Result<Target, StoreError> {
    let held = held(store, user, Market::Us, symbol).await?;
    let entry = store
        .study_list(user)
        .await?
        .into_iter()
        .find(|e| e.symbol == symbol);
    let class = held
        .first()
        .map(|(h, _)| h.asset.asset_class)
        .or(entry.as_ref().map(|e| e.asset_class))
        .or(class)
        .unwrap_or(AssetClass::IntlStocks);
    let reading = crate::study_list::readings(store, &[(symbol.to_owned(), class)])
        .await?
        .remove(symbol);
    let name = reading
        .as_ref()
        .and_then(|r| r.name.clone())
        .or_else(|| held.first().map(|(h, _)| h.asset.display_name.clone()));
    let questionnaire = match held.first() {
        Some((_, questionnaire)) => *questionnaire,
        None => {
            let kind = reading.as_ref().map_or(PaperKind::Stock, |r| r.kind);
            let display = name.clone().unwrap_or_else(|| symbol.to_owned());
            crate::study_list::resolution(symbol, class, &display, kind)
                .questionnaire
                .unwrap_or(match class {
                    AssetClass::UsReits => Questionnaire::RealEstate,
                    _ => Questionnaire::Stocks,
                })
        }
    };
    Ok(Target {
        market: Market::Us,
        symbol: symbol.to_owned(),
        class,
        questionnaire,
        followed: entry.is_some(),
        held: held.into_iter().map(|(h, _)| h).collect(),
        name,
        kind: None,
    })
}

/// Uma pergunta do questionário com as duas respostas.
#[derive(Debug, Clone)]
pub struct SheetQuestion {
    pub question: Question,
    /// A ordem no questionário (1, 2, …).
    pub order: u32,
    /// A resposta do dado (só pergunta ligada a regra).
    pub auto: Option<AutoAnswerView>,
    pub mine: Option<ManualAnswer>,
}

impl SheetQuestion {
    pub fn answered(&self) -> Answered {
        Answered {
            mine: self.mine.as_ref().map(|m| m.answer),
            auto: self.auto.as_ref().and_then(|a| a.answer),
        }
    }

    /// A regra ligada, quando ela responde o checklist da pergunta.
    pub fn rule(&self) -> Option<AutoRule> {
        self.question
            .auto_rule
            .filter(|r| r.applies_to(self.question.checklist))
    }
}

/// O questionário de um ativo, respondido.
#[derive(Debug, Clone)]
pub struct Sheet {
    pub questions: Vec<SheetQuestion>,
    pub tally: Tally,
}

impl Sheet {
    /// A parte calculável: perguntas ligadas a regra, e o que o dado
    /// respondeu (`rules`, `yes`, `no`, `no_data`).
    pub fn calculable(&self) -> (u32, u32, u32, u32) {
        let linked: Vec<&SheetQuestion> = self
            .questions
            .iter()
            .filter(|q| q.rule().is_some())
            .collect();
        let yes = linked
            .iter()
            .filter(|q| q.auto.as_ref().and_then(|a| a.answer) == Some(true))
            .count();
        let no = linked
            .iter()
            .filter(|q| q.auto.as_ref().and_then(|a| a.answer) == Some(false))
            .count();
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        (
            count(linked.len()),
            count(yes),
            count(no),
            count(linked.len() - yes - no),
        )
    }
}

fn in_questionnaire(questions: &[Question], questionnaire: Questionnaire) -> Vec<Question> {
    questions
        .iter()
        .filter(|q| questionnaire.contains(q.checklist))
        .cloned()
        .collect()
}

fn build(
    questions: Vec<Question>,
    auto: &HashMap<Uuid, AutoAnswerView>,
    mine: &HashMap<Uuid, ManualAnswer>,
) -> Sheet {
    let questions: Vec<SheetQuestion> = questions
        .into_iter()
        .enumerate()
        .map(|(i, question)| SheetQuestion {
            order: u32::try_from(i + 1).unwrap_or(u32::MAX),
            auto: auto.get(&question.id).cloned(),
            mine: mine.get(&question.id).cloned(),
            question,
        })
        .collect();
    let tally = Tally::of(questions.iter().map(SheetQuestion::answered));
    Sheet { questions, tally }
}

/// O questionário respondido. Na carteira, as respostas do primeiro ativo (a
/// carteira manda); fora dela, as de estudo.
pub async fn sheet(store: &Store, user: Uuid, target: &Target) -> Result<Sheet, StoreError> {
    let questions = store.questions(user).await?;
    let mine_questions = in_questionnaire(&questions, target.questionnaire);
    if let Some(first) = target.held.first() {
        let scope = store.person_scope(user).await?;
        let view = service::portfolio(store, user, &scope).await?;
        let auto = view
            .assets
            .iter()
            .find(|a| {
                a.parts.iter().any(|p| p.asset_id == first.asset.id) || a.asset.id == first.asset.id
            })
            .map(|a| a.auto_answers.clone())
            .unwrap_or_default();
        let mine = store.portfolio_answers(first.asset.id).await?;
        return Ok(build(mine_questions, &auto, &mine));
    }
    let cache = store
        .auto_answers_for(std::slice::from_ref(&target.symbol))
        .await?;
    let auto = cached_answers(&questions, target.questionnaire, &target.symbol, &cache);
    let mine = store.study_answers(&target.study_key(user)).await?;
    Ok(build(mine_questions, &auto, &mine))
}

/// O andamento do questionário de um papel fora da carteira.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub questionnaire: Questionnaire,
    pub tally: Tally,
    pub last: Option<(Origin, OffsetDateTime)>,
}

fn progress(
    questions: &[Question],
    questionnaire: Questionnaire,
    symbol: &str,
    cache: &HashMap<(String, AutoRule), CachedAnswer>,
    summary: Option<&StudySummary>,
) -> Progress {
    let auto = cached_answers(questions, questionnaire, symbol, cache);
    let tally = Tally::of(
        questions
            .iter()
            .filter(|q| questionnaire.contains(q.checklist))
            .map(|q| Answered {
                mine: summary.and_then(|s| s.answers.get(&q.id).copied()),
                auto: auto.get(&q.id).and_then(|a| a.answer),
            }),
    );
    Progress {
        questionnaire,
        tally,
        last: summary.and_then(|s| s.last),
    }
}

/// O andamento de papéis da B3 do universo (os que saíram dele ficam de fora).
pub async fn b3_progress(
    store: &Store,
    user: Uuid,
    symbols: &[String],
) -> Result<HashMap<String, Progress>, StoreError> {
    if symbols.is_empty() {
        return Ok(HashMap::new());
    }
    let questions = store.questions(user).await?;
    let rows = store.market_screen_rows(symbols).await?;
    let cache = store.auto_answers_for(symbols).await?;
    let summaries = store.study_summaries(user, Market::B3, symbols).await?;
    Ok(rows
        .into_iter()
        .map(|(symbol, row)| {
            let p = progress(
                &questions,
                universe_questionnaire(row.kind),
                &symbol,
                &cache,
                summaries.get(&symbol),
            );
            (symbol, p)
        })
        .collect())
}

/// O andamento de papéis dos EUA (símbolo, classe), pelo questionário de quem
/// está fora da carteira.
pub async fn us_progress(
    store: &Store,
    user: Uuid,
    entries: &[(String, AssetClass)],
) -> Result<HashMap<String, Progress>, StoreError> {
    if entries.is_empty() {
        return Ok(HashMap::new());
    }
    let questions = store.questions(user).await?;
    let symbols: Vec<String> = entries.iter().map(|(s, _)| s.clone()).collect();
    let readings = crate::study_list::readings(store, entries).await?;
    let cache = store.auto_answers_for(&symbols).await?;
    let summaries = store.study_summaries(user, Market::Us, &symbols).await?;
    Ok(entries
        .iter()
        .map(|(symbol, class)| {
            let reading = readings.get(symbol);
            let kind = reading.map_or(PaperKind::Stock, |r| r.kind);
            let name = reading
                .and_then(|r| r.name.clone())
                .unwrap_or_else(|| symbol.clone());
            let questionnaire = crate::study_list::resolution(symbol, *class, &name, kind)
                .questionnaire
                .unwrap_or(match class {
                    AssetClass::UsReits => Questionnaire::RealEstate,
                    _ => Questionnaire::Stocks,
                });
            let p = progress(
                &questions,
                questionnaire,
                symbol,
                &cache,
                summaries.get(symbol),
            );
            (symbol.clone(), p)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_b3_symbol_is_the_market_code() {
        assert_eq!(b3_symbol(" fort3 "), Some("FORT3".to_owned()));
        assert_eq!(b3_symbol("TIJO11"), Some("TIJO11".to_owned()));
        assert_eq!(b3_symbol("AAPL"), None);
    }

    #[test]
    fn us_symbols_match_across_spellings() {
        assert!(same_symbol(Market::Us, "BRK-B", "BRK.B"));
        assert!(same_symbol(Market::B3, "fort3", "FORT3"));
        assert!(!same_symbol(Market::B3, "FORT3", "FORT4"));
    }
}
