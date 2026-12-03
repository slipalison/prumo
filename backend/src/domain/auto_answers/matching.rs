//! Que regra responde uma pergunta, pelo texto dela.
//!
//! As perguntas são texto livre da pessoa. A ligação é por **padrão** sobre o
//! texto normalizado (sem acento, em minúsculas, só letras e dígitos): o tema,
//! a comparação e o limiar escritos na pergunta precisam ser os da regra
//! ("ROE" + "histórico" + "maior" + 5, e nenhum outro número). Os números
//! dentro de parênteses não contam (é comentário da pessoa). As perguntas
//! padrão do próprio Prumo (`domain::defaults`) também ligam pelo texto exato.
//!
//! A mesma função liga a pergunta nova (cadastro) e as que já existiam (a
//! tarefa das respostas automáticas revê uma vez cada pergunta que nunca foi
//! revista; `Store::link_unreviewed_questions`).

use rust_decimal::Decimal;

use super::AutoRule;
use crate::domain::asset_class::Checklist;
use crate::domain::defaults;
use crate::domain::fundamentals::fold;

/// O texto da pergunta para comparar: minúsculas, sem acento, só letras e
/// dígitos separados por um espaço.
pub fn normalize(prompt: &str) -> String {
    let folded = fold(prompt);
    let mut out = String::with_capacity(folded.len());
    let mut space = false;
    for c in folded.chars() {
        if c.is_ascii_alphanumeric() {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        } else {
            space = true;
        }
    }
    out
}

/// O texto sem o que está entre parênteses (o comentário da pessoa).
fn outside_parentheses(prompt: &str) -> String {
    let mut out = String::with_capacity(prompt.len());
    let mut depth = 0usize;
    for c in prompt.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

/// Os números do texto, na ordem ("1,5" e "1.5" são 1,5).
#[cfg(test)]
fn numbers(text: &str) -> Vec<Decimal> {
    numbers_with_percent(text)
        .into_iter()
        .map(|(n, _)| n)
        .collect()
}

/// Os números do texto e se cada um vem com "%" logo depois.
fn numbers_with_percent(text: &str) -> Vec<(Decimal, bool)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        let mut end = i;
        if i + 1 < chars.len() && matches!(chars[i], ',' | '.') && chars[i + 1].is_ascii_digit() {
            i += 1;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            end = i;
        }
        let literal: String = chars[start..end]
            .iter()
            .map(|c| if *c == ',' { '.' } else { *c })
            .collect();
        let mut after = end;
        while after < chars.len() && chars[after] == ' ' {
            after += 1;
        }
        let percent = after < chars.len() && chars[after] == '%';
        if let Ok(value) = literal.parse::<Decimal>() {
            out.push((value.normalize(), percent));
        }
    }
    out
}

/// A pergunta pronta para os padrões.
struct Prompt {
    /// O texto inteiro, normalizado, com um espaço nas pontas (para frases).
    text: String,
    /// Os números de fora dos parênteses.
    numbers: Vec<Decimal>,
    /// Os que vêm com "%".
    percents: Vec<Decimal>,
}

impl Prompt {
    fn new(prompt: &str) -> Self {
        let found = numbers_with_percent(&outside_parentheses(prompt));
        Self {
            text: format!(" {} ", normalize(prompt)),
            numbers: found.iter().map(|(n, _)| *n).collect(),
            percents: found.iter().filter(|(_, p)| *p).map(|(n, _)| *n).collect(),
        }
    }

    /// Uma palavra inteira.
    fn word(&self, word: &str) -> bool {
        self.text.contains(&format!(" {word} "))
    }

    /// Uma palavra que começa assim ("histor" casa "historico" e
    /// "historicamente").
    fn prefix(&self, start: &str) -> bool {
        self.text.split(' ').any(|w| w.starts_with(start))
    }

    fn any_word(&self, words: &[&str]) -> bool {
        words.iter().any(|w| self.word(w))
    }

    fn any_prefix(&self, starts: &[&str]) -> bool {
        starts.iter().any(|s| self.prefix(s))
    }

    /// Uma frase de palavras inteiras ("5 anos").
    fn phrase(&self, phrase: &str) -> bool {
        self.text.contains(&format!(" {phrase} "))
    }

    /// Todo número de fora dos parênteses é um destes, e há ao menos um.
    fn only(&self, allowed: &[i64]) -> bool {
        !self.numbers.is_empty()
            && self
                .numbers
                .iter()
                .all(|n| allowed.iter().any(|a| *n == Decimal::from(*a)))
    }

    /// O limiar vem em percentual ("5%").
    fn percent(&self, value: i64) -> bool {
        self.percents.contains(&Decimal::from(value))
    }

    fn first_is(&self, value: i64) -> bool {
        self.numbers.first() == Some(&Decimal::from(value))
    }

    fn below(&self) -> bool {
        self.any_word(&["menor", "abaixo", "inferior"])
    }

    fn above(&self) -> bool {
        self.any_word(&["maior", "acima", "superior", "mais"])
    }
}

/// As perguntas padrão do Prumo que têm regra (`domain::defaults`), pelo texto
/// exato normalizado.
const PRUMO_DEFAULTS: &[(&str, AutoRule)] = &[
    (
        "Teve lucro líquido em pelo menos 4 dos últimos 5 anos?",
        AutoRule::ProfitIn4Of5Years,
    ),
    (
        "O ROE médio dos últimos 5 anos ficou acima de 10%?",
        AutoRule::RoeAverage5yAbove10,
    ),
    (
        "A dívida líquida é menor que 2 vezes o EBITDA?",
        AutoRule::NetDebtEbitdaBelow2,
    ),
    (
        "É livre de controle estatal e de dependência de um único cliente?",
        AutoRule::StateControl,
    ),
    ("A vacância está abaixo de 10%?", AutoRule::VacancyBelow10),
    (
        "Está negociado abaixo do valor patrimonial (P/VP menor que 1)?",
        AutoRule::PriceToBookBelow1,
    ),
    // O questionário de ETF: as padrão ligam pelo texto (`domain::defaults`).
    (defaults::ETF_CORE[0], AutoRule::EtfFeeMax),
    (defaults::ETF_CORE[1], AutoRule::EtfTracking12m),
    (defaults::ETF_CORE[2], AutoRule::EtfNetAssetsMin),
    (defaults::ETF_CORE[3], AutoRule::EtfAgeMin),
    (defaults::ETF_CORE[4], AutoRule::EtfVolume30dMin),
    (defaults::ETF_BROAD[0], AutoRule::EtfHoldingsMin),
    (defaults::ETF_BROAD[1], AutoRule::EtfTopWeightMax),
    (defaults::ETF_BROAD[2], AutoRule::EtfTop10Max),
    (defaults::ETF_SECTOR[3], AutoRule::EtfTurnoverMax),
    (defaults::ETF_FIXED_INCOME[0], AutoRule::EtfGovernmentOnly),
];

fn stock_pattern(p: &Prompt) -> Option<AutoRule> {
    if p.word("roe") && p.prefix("histor") && p.above() && p.only(&[5]) && p.percent(5) {
        return Some(AutoRule::RoeAbove5History);
    }
    if p.prefix("cresc")
        && p.any_prefix(&["receit", "lucr"])
        && p.above()
        && p.only(&[5])
        && p.percent(5)
        && p.phrase("5 anos")
        && !p.any_prefix(&["inflac", "ipca"])
    {
        return Some(AutoRule::Growth5yAbove5);
    }
    if p.prefix("div") && p.prefix("liq") && p.word("ebitda") && p.below() && p.first_is(2) {
        if p.phrase("5 anos") && p.only(&[2, 5]) {
            return Some(AutoRule::NetDebtEbitdaBelow2For5y);
        }
        if p.only(&[2]) && !p.prefix("ano") {
            return Some(AutoRule::NetDebtEbitdaBelow2);
        }
    }
    if p.phrase("30 anos")
        && p.any_prefix(&["mercado", "fundac", "fundad", "exist"])
        && p.above()
        && p.only(&[30])
    {
        return Some(AutoRule::Founded30Years);
    }
    if p.prefix("histor") && p.any_prefix(&["dividend", "provent"]) && p.numbers.is_empty() {
        return Some(AutoRule::DividendHistory5y);
    }
    // "Livre de controle estatal": a pergunta tem de pedir a ausência, senão
    // o Não do dado viraria o contrário do que ela pergunta.
    if p.word("estatal") && p.any_word(&["livre", "sem"]) {
        return Some(AutoRule::StateControl);
    }
    None
}

fn fund_pattern(p: &Prompt) -> Option<AutoRule> {
    if p.word("vacancia") && !p.word("financeira") && p.below() && p.only(&[10]) && p.percent(10) {
        return Some(AutoRule::VacancyBelow10);
    }
    if (p.word("pvp") || p.phrase("p vp")) && p.below() && p.first_is(1) {
        return Some(AutoRule::PriceToBookBelow1);
    }
    if p.word("liquidez")
        && p.above()
        && (p.phrase("1 milhao")
            || p.phrase("1 mi")
            || p.phrase("1 mm")
            || p.phrase("1 000 000")
            || p.word("1000000"))
    {
        return Some(AutoRule::LiquidityAbove1m);
    }
    if p.prefix("imove")
        && (p.phrase("mais de 5") || p.phrase("acima de 5") || p.phrase("superior a 5"))
        && p.only(&[5])
    {
        return Some(AutoRule::MoreThan5Properties);
    }
    // "Corte" (cortes bruscos no valor) é julgamento que a regra não mede.
    if p.any_prefix(&["distribu", "pag"])
        && p.any_prefix(&["dividend", "rendiment", "provent"])
        && p.phrase("4 anos")
        && p.only(&[4])
        && !p.prefix("corte")
    {
        return Some(AutoRule::ConsistentIncome4y);
    }
    if (p.word("yield") || p.word("dy")) && p.any_prefix(&["media", "median"]) && p.word("tipo") {
        return Some(AutoRule::YieldVsTypeMedian);
    }
    // "Não depende de um único imóvel": a regra só responde Não, então a
    // pergunta tem de pedir a ausência da dependência.
    if (p.any_word(&["unico", "unica"]) || p.phrase("um so") || p.phrase("uma so"))
        && p.any_prefix(&["imove", "inquilin"])
        && p.any_word(&["nao", "livre", "sem"])
    {
        return Some(AutoRule::SinglePropertyDependence);
    }
    None
}

/// A regra que responde a pergunta, se o texto pede uma que o Prumo tem.
pub fn rule_for_prompt(checklist: Checklist, prompt: &str) -> Option<AutoRule> {
    let wanted = normalize(prompt);
    if let Some((_, rule)) = PRUMO_DEFAULTS
        .iter()
        .find(|(known, rule)| rule.applies_to(checklist) && normalize(known) == wanted)
    {
        return Some(*rule);
    }
    let parsed = Prompt::new(prompt);
    match checklist {
        Checklist::Stocks => stock_pattern(&parsed),
        Checklist::RealEstate => fund_pattern(&parsed),
        // As perguntas de ETF ligam pelo texto exato das padrão (acima); o
        // texto livre da pessoa fica com ela, ou ela escolhe a regra.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn stock(prompt: &str) -> Option<AutoRule> {
        rule_for_prompt(Checklist::Stocks, prompt)
    }

    fn fund(prompt: &str) -> Option<AutoRule> {
        rule_for_prompt(Checklist::RealEstate, prompt)
    }

    #[test]
    fn numbers_inside_parentheses_are_a_comment() {
        assert_eq!(numbers("P/VP abaixo de 1,5"), vec![dec!(1.5)]);
        assert_eq!(
            numbers(&outside_parentheses("abaixo de 1 (eu aceito 1,5)")),
            vec![dec!(1)]
        );
        assert_eq!(numbers("menor que 2 nos 5 anos."), vec![dec!(2), dec!(5)]);
        assert_eq!(normalize("  Dív. Líquida/EBITDA!  "), "div liquida ebitda");
    }

    #[test]
    fn stock_questions_link_by_theme_comparison_and_threshold() {
        // Frases fictícias, parafraseadas, com pontuação, acento e caixa trocados.
        for (prompt, rule) in [
            (
                "O roe é HISTORICAMENTE maior que 5%.",
                AutoRule::RoeAbove5History,
            ),
            (
                "ROE historico acima de 5 % (olhe os anos de 2010 para trás)",
                AutoRule::RoeAbove5History,
            ),
            (
                "Crescimento do lucro ou da receita maior que 5% em 5 anos?",
                AutoRule::Growth5yAbove5,
            ),
            (
                "Divida liquida sobre EBITDA abaixo de 2 nos ultimos 5 anos",
                AutoRule::NetDebtEbitdaBelow2For5y,
            ),
            (
                "Dív. Líq./EBITDA menor que 2",
                AutoRule::NetDebtEbitdaBelow2,
            ),
            ("Mais de 30 anos de existência?", AutoRule::Founded30Years),
            (
                "Está no mercado há mais de 30 anos (desde a fundação)?",
                AutoRule::Founded30Years,
            ),
            ("Tem HISTÓRICO de proventos", AutoRule::DividendHistory5y),
            ("É livre de controle estatal?", AutoRule::StateControl),
            (
                "Sem controle estatal (nem cliente único)?",
                AutoRule::StateControl,
            ),
        ] {
            assert_eq!(stock(prompt), Some(rule), "{prompt}");
        }
    }

    #[test]
    fn another_threshold_or_the_opposite_question_does_not_link() {
        for prompt in [
            "ROE historicamente maior que 10%?",
            "ROE médio acima de 5%?",
            "Crescimento de receita acima de 10% em 5 anos?",
            "Receita ou lucro cresceram acima da inflação nos últimos 5 anos?",
            "Crescimento de lucro acima de 5 vezes em 5 anos?",
            "Dívida líquida/EBITDA menor que 3 nos últimos 5 anos?",
            "Mais de 20 anos de mercado?",
            "Paga dividendos há mais de 5 anos de histórico?",
            "É uma estatal?",
            "É líder do setor?",
            "Tem boa gestão?",
        ] {
            assert_eq!(stock(prompt), None, "{prompt}");
        }
    }

    #[test]
    fn fund_questions_link_by_theme_comparison_and_threshold() {
        for (prompt, rule) in [
            ("Vacância física menor que 10%?", AutoRule::VacancyBelow10),
            ("P/VP abaixo de 1,0?", AutoRule::PriceToBookBelow1),
            (
                "Negociado abaixo do P/VP 1? (eu topo até 1,5 se for bom)",
                AutoRule::PriceToBookBelow1,
            ),
            ("pvp menor que 1", AutoRule::PriceToBookBelow1),
            (
                "Liquidez diária acima de R$ 1 milhão?",
                AutoRule::LiquidityAbove1m,
            ),
            ("Tem mais de 5 imóveis?", AutoRule::MoreThan5Properties),
            (
                "Paga rendimentos há mais de 4 anos sem falhar?",
                AutoRule::ConsistentIncome4y,
            ),
            (
                "Distribui proventos de forma regular há 4 anos.",
                AutoRule::ConsistentIncome4y,
            ),
            (
                "O DY fica na média dos fundos do mesmo tipo ou acima?",
                AutoRule::YieldVsTypeMedian,
            ),
            (
                "Não depende de um só imóvel ou inquilino?",
                AutoRule::SinglePropertyDependence,
            ),
            (
                "Livre de inquilino único?",
                AutoRule::SinglePropertyDependence,
            ),
        ] {
            assert_eq!(fund(prompt), Some(rule), "{prompt}");
        }
        for prompt in [
            "P/VP abaixo de 1,05?",
            "Vacância financeira abaixo de 10%?",
            "Vacância abaixo de 5%?",
            "Paga rendimentos todo mês há mais de 4 anos, sem cortes bruscos?",
            "O dividend yield está na média do segmento ou acima?",
            "Depende de um único imóvel?",
            "Nenhum inquilino ou imóvel passa de 25% da receita?",
            "Os imóveis ficam em bairros valorizados?",
        ] {
            assert_eq!(fund(prompt), None, "{prompt}");
        }
    }

    #[test]
    fn a_question_only_links_rules_of_its_own_checklist() {
        assert_eq!(stock("Vacância abaixo de 10%?"), None);
        assert_eq!(fund("ROE historicamente maior que 5%?"), None);
    }

    #[test]
    fn the_prumo_defaults_with_a_rule_link_by_their_exact_text() {
        use crate::domain::defaults::questions;
        let linked = |c: Checklist| {
            questions(c)
                .iter()
                .filter(|p| rule_for_prompt(c, p).is_some())
                .count()
        };
        assert_eq!(linked(Checklist::Stocks), 4);
        assert_eq!(linked(Checklist::RealEstate), 2);
        assert_eq!(linked(Checklist::EtfCore), 5);
        assert_eq!(linked(Checklist::EtfBroad), 3);
        assert_eq!(linked(Checklist::EtfSector), 2);
        assert_eq!(linked(Checklist::EtfFixedIncome), 1);
        assert_eq!(linked(Checklist::EtfCrypto), 0);
        for (prompt, rule) in PRUMO_DEFAULTS {
            let home = rule.checklists()[0];
            assert!(questions(home).contains(prompt), "{prompt}");
            assert_eq!(rule_for_prompt(home, prompt), Some(*rule));
        }
    }
}
