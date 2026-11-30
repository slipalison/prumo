//! A importação da B3 pela corretora (resposta 3 do dono): o extrato da B3 é
//! do CPF inteiro, de todas as corretoras; cada corretora (a coluna
//! "Instituição") vai para uma carteira. Regra pura: as corretoras do envio,
//! para onde cada uma vai e a prévia de cada carteira. Detalhes em
//! `docs/importacao-b3.md`, "Várias carteiras".
//!
//! Para onde vai a corretora, nesta ordem:
//! 1. com uma carteira só (ativa), tudo vai para ela: nada a perguntar;
//! 2. a escolha que veio na decisão da tela;
//! 3. a ligação gravada (`portfolio_b3_institutions`), se a carteira dela
//!    continua ativa;
//! 4. sem nada disso, a corretora fica **por escolher**: as linhas dela não
//!    entram em plano nenhum e a gravação fica travada até a pessoa escolher.

use std::collections::BTreeMap;

use aws_lc_rs::digest;
use serde::Serialize;

use super::b3_import::{fold, summary_of, with_lines, Preview};
use super::portfolio::PortfolioId;

/// Tamanho máximo da chave gravada (o banco aceita até 200 caracteres).
pub const MAX_KEY_CHARS: usize = 200;

/// A chave de uma corretora: o texto da coluna "Instituição" sem acento,
/// caixa nem espaço a mais. Vazia = linha sem corretora (que não vira
/// ligação: escolhe-se a cada envio).
pub fn institution_key(raw: Option<&str>) -> String {
    raw.map(fold)
        .unwrap_or_default()
        .chars()
        .take(MAX_KEY_CHARS)
        .collect()
}

/// Uma corretora do envio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Institution {
    /// A chave ([`institution_key`]); vazia para as linhas sem corretora.
    pub key: String,
    /// Como a planilha escreve (o primeiro texto visto); `None` sem corretora.
    pub name: Option<String>,
    /// Quantas linhas (negócios, eventos e proventos) ela tem no envio.
    pub lines: usize,
}

/// As corretoras do envio, pela chave.
pub fn institutions(preview: &Preview) -> Vec<Institution> {
    let mut found: BTreeMap<String, Institution> = BTreeMap::new();
    let mut see = |raw: Option<&String>| {
        let key = institution_key(raw.map(String::as_str));
        let entry = found.entry(key.clone()).or_insert_with(|| Institution {
            key,
            name: raw.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()),
            lines: 0,
        });
        entry.lines += 1;
    };
    for asset in &preview.assets {
        asset
            .trades
            .iter()
            .for_each(|t| see(t.institution.as_ref()));
        asset
            .events
            .iter()
            .for_each(|e| see(e.institution.as_ref()));
        asset
            .income
            .iter()
            .for_each(|i| see(i.institution.as_ref()));
    }
    found.into_values().collect()
}

/// De onde veio o destino de uma corretora.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteSource {
    /// A pessoa só tem uma carteira ativa.
    OnlyPortfolio,
    /// A escolha da tela, neste envio.
    Choice,
    /// A ligação gravada.
    Link,
}

/// O destino de uma corretora; `portfolio: None` = por escolher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Route {
    pub portfolio: Option<PortfolioId>,
    pub source: Option<RouteSource>,
}

/// O destino de cada corretora do envio (regra no começo do módulo).
/// `active` são as carteiras ativas da pessoa; escolha e ligação para carteira
/// fora delas não valem.
pub fn route(
    institutions: &[Institution],
    active: &[PortfolioId],
    links: &BTreeMap<String, PortfolioId>,
    choices: &BTreeMap<String, PortfolioId>,
) -> BTreeMap<String, Route> {
    let valid = |p: &PortfolioId| active.contains(p);
    institutions
        .iter()
        .map(|institution| {
            let key = &institution.key;
            let route = match active {
                [only] => Route {
                    portfolio: Some(*only),
                    source: Some(RouteSource::OnlyPortfolio),
                },
                _ => {
                    if let Some(p) = choices.get(key).filter(|p| valid(p)) {
                        Route {
                            portfolio: Some(*p),
                            source: Some(RouteSource::Choice),
                        }
                    } else if let Some(p) = links.get(key).filter(|p| valid(p)) {
                        Route {
                            portfolio: Some(*p),
                            source: Some(RouteSource::Link),
                        }
                    } else {
                        Route {
                            portfolio: None,
                            source: None,
                        }
                    }
                }
            };
            (key.clone(), route)
        })
        .collect()
}

/// A prévia de cada carteira: os ativos com só as linhas das corretoras que
/// vão para ela. Linha de corretora por escolher não entra em nenhuma.
pub fn split(
    preview: &Preview,
    routes: &BTreeMap<String, Route>,
) -> BTreeMap<PortfolioId, Preview> {
    let target = |raw: Option<&String>| {
        routes
            .get(&institution_key(raw.map(String::as_str)))
            .and_then(|r| r.portfolio)
    };
    let mut by_portfolio: BTreeMap<PortfolioId, Vec<_>> = BTreeMap::new();
    for asset in &preview.assets {
        let mut parts: BTreeMap<PortfolioId, (Vec<_>, Vec<_>, Vec<_>)> = BTreeMap::new();
        for line in &asset.trades {
            if let Some(p) = target(line.institution.as_ref()) {
                parts.entry(p).or_default().0.push(line.clone());
            }
        }
        for line in &asset.events {
            if let Some(p) = target(line.institution.as_ref()) {
                parts.entry(p).or_default().1.push(line.clone());
            }
        }
        for line in &asset.income {
            if let Some(p) = target(line.institution.as_ref()) {
                parts.entry(p).or_default().2.push(line.clone());
            }
        }
        for (portfolio, (trades, events, income)) in parts {
            by_portfolio
                .entry(portfolio)
                .or_default()
                .push(with_lines(asset, trades, events, income));
        }
    }
    by_portfolio
        .into_iter()
        .map(|(portfolio, assets)| {
            let summary = summary_of(&assets, 0, 0);
            (
                portfolio,
                Preview {
                    files: preview.files.clone(),
                    assets,
                    unrecognized: Vec::new(),
                    ignored: Vec::new(),
                    summary,
                },
            )
        })
        .collect()
}

/// O resumo de tudo o que seria gravado no envio: o `digest` de cada plano e
/// o destino de cada corretora. Quando só a carteira da rota (`home`) recebe
/// linhas, é o `digest` do plano dela — o de sempre, com uma carteira só.
pub fn combined_digest(
    home: PortfolioId,
    plans: &[(PortfolioId, &str)],
    routes: &BTreeMap<String, Route>,
) -> String {
    if let [(portfolio, digest)] = plans {
        if *portfolio == home {
            return (*digest).to_owned();
        }
    }
    let canonical = serde_json::to_vec(&(plans, routes)).unwrap_or_default();
    let hash = digest::digest(&digest::SHA256, &canonical);
    hash.as_ref()
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::asset_class::AssetClass;
    use crate::domain::b3_import::{
        AssetGroup, AssetTotals, ClassBasis, IncomeKind, IncomeLine, IncomeStatus, PreviewSummary,
        TradeLine, TradeMarket, TradeSide,
    };
    use rust_decimal_macros::dec;
    use time::macros::date;
    use uuid::Uuid;

    fn trade(reference: &str, institution: Option<&str>, quantity: i64) -> TradeLine {
        TradeLine {
            external_ref: reference.to_owned(),
            date: date!(2026 - 03 - 02),
            side: TradeSide::Buy,
            market: TradeMarket::Spot,
            code: "WEGE3".to_owned(),
            institution: institution.map(str::to_owned),
            quantity: quantity.into(),
            unit_price: dec!(10),
            total: dec!(10) * rust_decimal::Decimal::from(quantity),
            line: 2,
        }
    }

    fn income(reference: &str, institution: Option<&str>) -> IncomeLine {
        IncomeLine {
            external_ref: reference.to_owned(),
            kind: IncomeKind::Dividend,
            status: IncomeStatus::Received,
            date: Some(date!(2026 - 04 - 01)),
            code: "WEGE3".to_owned(),
            product: "WEGE3 - WEG S.A.".to_owned(),
            quantity: None,
            unit_price: None,
            net_amount: dec!(5),
            institution: institution.map(str::to_owned),
            source: crate::domain::b3_import::FileKind::IncomeReceived,
            line: 3,
        }
    }

    /// Um envio fictício: três negócios em duas corretoras e um sem corretora.
    fn preview() -> Preview {
        Preview {
            files: Vec::new(),
            assets: vec![AssetGroup {
                key: "WEGE3".to_owned(),
                name: Some("WEG S.A.".to_owned()),
                suggested_class: AssetClass::BrStocks,
                class_basis: ClassBasis::Name,
                listed_on_b3: true,
                treasury: false,
                totals: AssetTotals::default(),
                trades: vec![
                    trade("a", Some("CORRETORA FICTÍCIA S.A."), 10),
                    trade("b", Some("Corretora  Ficticia s.a."), 5),
                    trade("c", Some("OUTRA DTVM"), 7),
                    trade("d", None, 1),
                ],
                events: Vec::new(),
                income: vec![income("e", Some("OUTRA DTVM"))],
            }],
            unrecognized: Vec::new(),
            ignored: Vec::new(),
            summary: PreviewSummary::default(),
        }
    }

    #[test]
    fn institutions_are_folded_and_counted() {
        let found = institutions(&preview());
        let keys: Vec<(&str, usize)> = found.iter().map(|i| (i.key.as_str(), i.lines)).collect();
        assert_eq!(
            keys,
            vec![("", 1), ("corretora ficticia s.a.", 2), ("outra dtvm", 2)]
        );
        assert_eq!(found[1].name.as_deref(), Some("CORRETORA FICTÍCIA S.A."));
        assert_eq!(found[0].name, None);
        assert_eq!(institution_key(Some(&"x".repeat(300))).len(), MAX_KEY_CHARS);
    }

    #[test]
    fn the_route_follows_the_only_portfolio_the_choice_then_the_link() {
        let (a, b, archived) = (
            PortfolioId(Uuid::new_v4()),
            PortfolioId(Uuid::new_v4()),
            PortfolioId(Uuid::new_v4()),
        );
        let found = institutions(&preview());
        let links = BTreeMap::from([
            ("corretora ficticia s.a.".to_owned(), a),
            ("outra dtvm".to_owned(), archived),
        ]);
        // Uma carteira só: tudo para ela, sem pergunta, ligação ou não.
        let only = route(&found, &[a], &links, &BTreeMap::new());
        assert!(only
            .values()
            .all(|r| r.portfolio == Some(a) && r.source == Some(RouteSource::OnlyPortfolio)));
        // Duas: ligação vale; ligação para carteira fora das ativas, não.
        let two = route(&found, &[a, b], &links, &BTreeMap::new());
        assert_eq!(
            two["corretora ficticia s.a."].source,
            Some(RouteSource::Link)
        );
        assert_eq!(two["outra dtvm"].portfolio, None);
        assert_eq!(two[""].portfolio, None);
        // A escolha passa na frente da ligação.
        let choices = BTreeMap::from([
            ("corretora ficticia s.a.".to_owned(), b),
            ("outra dtvm".to_owned(), b),
        ]);
        let chosen = route(&found, &[a, b], &links, &choices);
        assert_eq!(chosen["corretora ficticia s.a."].portfolio, Some(b));
        assert_eq!(
            chosen["corretora ficticia s.a."].source,
            Some(RouteSource::Choice)
        );
    }

    #[test]
    fn each_portfolio_gets_only_its_lines_and_unrouted_lines_stay_out() {
        let (a, b) = (PortfolioId(Uuid::new_v4()), PortfolioId(Uuid::new_v4()));
        let found = institutions(&preview());
        let choices = BTreeMap::from([
            ("corretora ficticia s.a.".to_owned(), a),
            ("outra dtvm".to_owned(), b),
        ]);
        let routes = route(&found, &[a, b], &BTreeMap::new(), &choices);
        let parts = split(&preview(), &routes);
        assert_eq!(parts.len(), 2);
        let first = &parts[&a].assets[0];
        assert_eq!(first.key, "WEGE3");
        assert_eq!(first.trades.len(), 2);
        assert_eq!(first.totals.bought_quantity, dec!(15));
        assert!(first.income.is_empty());
        let second = &parts[&b].assets[0];
        assert_eq!(second.trades.len(), 1);
        assert_eq!(second.income.len(), 1);
        assert_eq!(second.totals.income_received, dec!(5));
        // A linha sem corretora não foi para lugar nenhum.
        let routed: usize = parts
            .values()
            .map(|p| p.assets.iter().map(|g| g.trades.len()).sum::<usize>())
            .sum();
        assert_eq!(routed, 3);
        assert_eq!(parts[&a].summary.trades, 2);
    }

    #[test]
    fn the_combined_digest_is_the_plan_digest_with_one_portfolio() {
        let (a, b) = (PortfolioId(Uuid::new_v4()), PortfolioId(Uuid::new_v4()));
        let routes = BTreeMap::new();
        assert_eq!(combined_digest(a, &[(a, "abc")], &routes), "abc");
        let other = combined_digest(a, &[(b, "abc")], &routes);
        assert_eq!(other.len(), 32);
        assert_ne!(other, "abc");
        let both = combined_digest(a, &[(a, "abc"), (b, "def")], &routes);
        assert_ne!(both, combined_digest(a, &[(a, "abc"), (b, "deg")], &routes));
    }
}
