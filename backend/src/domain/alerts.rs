//! Alertas fora do app: que tipos existem, o que vale um aviso e como o resumo
//! diário é escrito. Regra pura: sem banco, sem rede, sem relógio.
//!
//! O resumo sai uma vez por dia e só quando há algo a dizer. Dois jeitos de um
//! tipo entrar nele:
//!
//! - **por data** (`income_tomorrow`): o provento que cai amanhã;
//! - **por transição** (os demais): só o que passou a valer desde a última
//!   apuração. Uma classe que já estava fora da meta ontem não volta a ser
//!   avisada hoje; se sair e voltar, avisa de novo. É o que impede o spam.
//!
//! O texto do resumo é o que a pessoa lê no Telegram (UTF-8), como a tela: vai
//! em português correto, com acento. A regra de texto sem acento vale para log
//! e para o erro HTTP, que não passam por aqui. O que `hide_values` esconde está
//! em [`render_digest`].

use std::collections::HashSet;

use rust_decimal::Decimal;
use time::{Date, Time};
use uuid::Uuid;

use super::asset_class::AssetClass;
use super::health::{RuleId, Subject, Warning};
use super::income::{ObjectiveKind, YearMonth};

/// Limite do Telegram por mensagem é 4096; fica folga para o rodapé.
const MESSAGE_BUDGET: usize = 3800;

/// Horário padrão do resumo (Brasília).
pub const DEFAULT_SEND_AT: Time = time::macros::time!(08:00);

/// Quanto tempo vale um código de vinculação.
pub const LINK_CODE_TTL_MINUTES: i64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AlertKind {
    /// Provento que cai amanhã.
    IncomeTomorrow,
    /// Classe X pontos percentuais fora da meta.
    ClassDrift,
    /// Ativo voltou a custar menos que o próprio teto de preço.
    PriceBelowCeiling,
    /// Objetivo atingido.
    ObjectiveAchieved,
    /// Isentômetro de ações acima de X% do limite mensal.
    TaxExemption,
    /// Aviso novo da análise da carteira.
    HealthWarning,
}

impl AlertKind {
    /// A ordem da tela e do resumo.
    pub const ALL: [AlertKind; 6] = [
        AlertKind::IncomeTomorrow,
        AlertKind::ClassDrift,
        AlertKind::PriceBelowCeiling,
        AlertKind::ObjectiveAchieved,
        AlertKind::TaxExemption,
        AlertKind::HealthWarning,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AlertKind::IncomeTomorrow => "income_tomorrow",
            AlertKind::ClassDrift => "class_drift",
            AlertKind::PriceBelowCeiling => "price_below_ceiling",
            AlertKind::ObjectiveAchieved => "objective_achieved",
            AlertKind::TaxExemption => "tax_exemption",
            AlertKind::HealthWarning => "health_warning",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        AlertKind::ALL.into_iter().find(|k| k.as_str() == value)
    }

    /// `true` nos tipos que só avisam o que mudou desde a última apuração.
    pub fn is_transition(self) -> bool {
        self != AlertKind::IncomeTomorrow
    }

    /// `true` no tipo que só existe num ano com regra de IR cadastrada
    /// (`domain/tax/rules`): sem regra do ano, ele fica indisponível, e o
    /// Prumo não usa a regra de outro ano.
    pub fn needs_tax_rules(self) -> bool {
        self == AlertKind::TaxExemption
    }

    /// Se o tipo pode ser apurado agora: `tax_rules` diz se o ano de hoje tem
    /// regra de IR.
    pub fn is_available(self, tax_rules: bool) -> bool {
        tax_rules || !self.needs_tax_rules()
    }

    /// O limite de fábrica (em pontos percentuais ou % do limite), se o tipo tem.
    pub fn default_threshold(self) -> Option<Decimal> {
        match self {
            AlertKind::ClassDrift => Some(Decimal::from(5)),
            AlertKind::TaxExemption => Some(Decimal::from(80)),
            _ => None,
        }
    }

    /// Confere o limite que a pessoa mandou: de 0 (exclusive) a 100, até duas casas.
    pub fn validate_threshold(self, value: Decimal) -> Result<Decimal, String> {
        if self.default_threshold().is_none() {
            return Err("Esse alerta nao tem limite.".to_owned());
        }
        if value > Decimal::ZERO && value <= Decimal::ONE_HUNDRED && value.normalize().scale() <= 2
        {
            Ok(value.normalize())
        } else {
            Err(
                "O limite precisa ser maior que 0 e ate 100, com ate duas casas decimais."
                    .to_owned(),
            )
        }
    }
}

/// Um tipo como a pessoa o deixou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeSetting {
    pub enabled: bool,
    pub threshold: Option<Decimal>,
}

/// Os seis tipos de uma pessoa. O padrão liga tudo o que o servidor sabe apurar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertConfig {
    settings: [TypeSetting; 6],
}

impl Default for AlertConfig {
    fn default() -> Self {
        let mut settings = [TypeSetting {
            enabled: false,
            threshold: None,
        }; 6];
        for kind in AlertKind::ALL {
            settings[kind as usize] = TypeSetting {
                enabled: true,
                threshold: kind.default_threshold(),
            };
        }
        Self { settings }
    }
}

impl AlertConfig {
    pub fn get(&self, kind: AlertKind) -> TypeSetting {
        self.settings[kind as usize]
    }

    pub fn set(&mut self, kind: AlertKind, setting: TypeSetting) {
        self.settings[kind as usize] = setting;
    }

    /// Os tipos ligados que podem ser apurados agora (`tax_rules`: o ano de
    /// hoje tem regra de IR).
    pub fn active(&self, tax_rules: bool) -> impl Iterator<Item = AlertKind> + '_ {
        AlertKind::ALL
            .into_iter()
            .filter(move |k| k.is_available(tax_rules) && self.get(*k).enabled)
    }
}

/// `HH:MM`, de 00:00 a 23:59.
pub fn parse_send_at(text: &str) -> Option<Time> {
    let (hour, minute) = text.split_once(':')?;
    if hour.len() != 2 || minute.len() != 2 {
        return None;
    }
    Time::from_hms(hour.parse().ok()?, minute.parse().ok()?, 0).ok()
}

pub fn format_send_at(at: Time) -> String {
    format!("{:02}:{:02}", at.hour(), at.minute())
}

// ------------------------------------------------------------------ itens --

/// O que o resumo pode dizer.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    IncomeTomorrow {
        label: String,
        /// Líquido (depois do IR retido).
        net: Decimal,
    },
    ClassDrift {
        class: AssetClass,
        current: Decimal,
        target: Decimal,
    },
    PriceBelowCeiling {
        asset_id: Uuid,
        label: String,
        price: Decimal,
        ceiling: Decimal,
    },
    ObjectiveAchieved {
        id: Uuid,
        kind: ObjectiveKind,
        target: Decimal,
    },
    Health(Warning),
    /// Vendas de ações do mês perto do limite de isenção (`over: false`) ou
    /// acima dele (`over: true`), de um titular (o CPF). `taxpayer: None` é o
    /// "Eu"; outro titular (carteira de familiar) tem o isentômetro dele.
    TaxExemption {
        year: i32,
        month: u8,
        sales: Decimal,
        limit: Decimal,
        over: bool,
        taxpayer: Option<OtherTaxpayer>,
    },
}

/// O titular de um aviso do IR quando não é o "Eu".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherTaxpayer {
    pub id: Uuid,
    pub name: String,
}

impl Item {
    pub fn kind(&self) -> AlertKind {
        match self {
            Item::IncomeTomorrow { .. } => AlertKind::IncomeTomorrow,
            Item::ClassDrift { .. } => AlertKind::ClassDrift,
            Item::PriceBelowCeiling { .. } => AlertKind::PriceBelowCeiling,
            Item::ObjectiveAchieved { .. } => AlertKind::ObjectiveAchieved,
            Item::Health(_) => AlertKind::HealthWarning,
            Item::TaxExemption { .. } => AlertKind::TaxExemption,
        }
    }

    /// A identidade do item dentro do tipo, para saber se já foi avisado.
    pub fn key(&self) -> String {
        match self {
            Item::IncomeTomorrow { label, .. } => format!("income:{label}"),
            Item::ClassDrift { class, .. } => format!("class:{}", class.as_str()),
            Item::PriceBelowCeiling { asset_id, .. } => format!("asset:{asset_id}"),
            Item::ObjectiveAchieved { id, .. } => format!("objective:{id}"),
            // Um aviso ao chegar perto e outro ao passar, por mês.
            // O do "Eu" mantém a chave de antes das carteiras (nada reenviado).
            Item::TaxExemption {
                year,
                month,
                over,
                taxpayer,
                ..
            } => {
                let side = if *over { "over" } else { "near" };
                match taxpayer {
                    None => format!("stocks:{year}-{month:02}:{side}"),
                    Some(other) => format!("stocks:{}:{year}-{month:02}:{side}", other.id),
                }
            }
            Item::Health(warning) => format!(
                "{}:{}",
                warning.rule.as_str(),
                match &warning.subject {
                    Subject::Asset { id, .. } => format!("asset:{id}"),
                    Subject::TopAssets { .. } => "top".to_owned(),
                    Subject::Sector { class, sector } => {
                        format!("sector:{}:{sector}", class.as_str())
                    }
                    Subject::Class(class) => format!("class:{}", class.as_str()),
                    // Os meses vazios mudam de um mês para o outro; o aviso é um só.
                    Subject::IncomeGaps { .. } => "gaps".to_owned(),
                    Subject::Payer { id, label, .. } => match id {
                        Some(id) => format!("payer:{id}"),
                        None => format!("payer:{label}"),
                    },
                }
            ),
        }
    }
}

/// Uma classe da carteira como a apuração de desvio a enxerga.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassShare {
    pub class: AssetClass,
    /// Meta, em % da carteira.
    pub target: Decimal,
    /// Fatia de agora, em % da carteira.
    pub current: Decimal,
}

/// As classes que estão a `limit` pontos percentuais ou mais da meta. Sem valor
/// na carteira (`total_is_zero`) nada está fora de meta: está vazia.
pub fn class_drifts(shares: &[ClassShare], limit: Decimal, total_is_zero: bool) -> Vec<Item> {
    if total_is_zero {
        return Vec::new();
    }
    shares
        .iter()
        .filter(|s| (s.current - s.target).abs() >= limit)
        .map(|s| Item::ClassDrift {
            class: s.class,
            current: s.current,
            target: s.target,
        })
        .collect()
}

/// Um ativo com teto de preço.
#[derive(Debug, Clone, PartialEq)]
pub struct CeilingAsset {
    pub asset_id: Uuid,
    pub label: String,
    /// Preço de agora, em reais; `None` sem cotação.
    pub price: Option<Decimal>,
    pub ceiling: Option<Decimal>,
}

/// Os ativos compráveis pelo teto: preço de agora no teto ou abaixo dele (o
/// motor do aporte só tira o ativo quando o preço passa do teto).
pub fn below_ceiling(assets: &[CeilingAsset]) -> Vec<Item> {
    assets
        .iter()
        .filter_map(|a| {
            let (price, ceiling) = (a.price?, a.ceiling?);
            (price > Decimal::ZERO && price <= ceiling).then(|| Item::PriceBelowCeiling {
                asset_id: a.asset_id,
                label: a.label.clone(),
                price,
                ceiling,
            })
        })
        .collect()
}

/// O isentômetro de ações do mês: avisa quando as vendas chegam a `threshold`%
/// do limite de isenção, e de novo quando passam dele. `limit` e `sales` vêm
/// da mesma apuração da tela Impostos (`domain/tax`); sem limite, nada a dizer.
pub fn exemption_alert(
    year: i32,
    month: u8,
    sales: Decimal,
    limit: Decimal,
    threshold: Decimal,
) -> Option<Item> {
    if limit <= Decimal::ZERO {
        return None;
    }
    let over = sales > limit;
    let near = sales * Decimal::ONE_HUNDRED >= limit * threshold;
    (over || near).then_some(Item::TaxExemption {
        year,
        month,
        sales,
        limit,
        over,
        taxpayer: None,
    })
}

/// Do que está valendo agora, o que ainda não foi avisado.
pub fn new_items(active: Vec<Item>, seen: &HashSet<String>) -> Vec<Item> {
    active
        .into_iter()
        .filter(|item| !seen.contains(&item.key()))
        .collect()
}

// ----------------------------------------------------------------- resumo --

/// `R$ 1.234,56`.
fn brl(value: Decimal) -> String {
    let rounded = value.round_dp(2);
    let negative = rounded.is_sign_negative() && !rounded.is_zero();
    let text = format!("{:.2}", rounded.abs());
    let (whole, cents) = text.split_once('.').unwrap_or((text.as_str(), "00"));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    format!("{}R$ {grouped},{cents}", if negative { "-" } else { "" })
}

/// O nome da classe como a pessoa o lê (o mesmo da tela).
fn class_name(class: AssetClass) -> &'static str {
    match class {
        AssetClass::BrStocks => "Ações Nacionais",
        AssetClass::BrReits => "Fundos Imobiliários",
        AssetClass::IntlStocks => "Ações Internacionais",
        AssetClass::UsReits => "REITs",
        AssetClass::Crypto => "Criptomoedas",
        AssetClass::FixedIncome => "Renda Fixa",
        AssetClass::IntlFixedIncome => "Renda Fixa Internacional",
    }
}

/// `12,5` (sem zeros à direita).
fn number(value: Decimal) -> String {
    value.round_dp(2).normalize().to_string().replace('.', ",")
}

fn pct(value: Decimal) -> String {
    format!("{}%", number(value))
}

fn describe(item: &Item, hide_values: bool) -> String {
    match item {
        Item::IncomeTomorrow { label, net } => {
            if hide_values {
                format!("{label} paga amanhã.")
            } else {
                format!("{label} paga amanhã: {} líquidos.", brl(*net))
            }
        }
        Item::ClassDrift {
            class,
            current,
            target,
        } => {
            let gap = (*current - *target).abs();
            let side = if current > target { "acima" } else { "abaixo" };
            format!(
                "{} está com {} da carteira (meta {}), {} p.p. {side}.",
                class_name(*class),
                pct(*current),
                pct(*target),
                number(gap)
            )
        }
        Item::PriceBelowCeiling {
            label,
            price,
            ceiling,
            ..
        } => {
            if hide_values {
                format!("{label} voltou a ficar no seu teto de preço ou abaixo.")
            } else {
                format!(
                    "{label} voltou a ficar no seu teto de preço: {} (teto {}).",
                    brl(*price),
                    brl(*ceiling)
                )
            }
        }
        Item::ObjectiveAchieved { kind, target, .. } => {
            let what = match kind {
                ObjectiveKind::MonthlyIncome => "renda mensal",
                ObjectiveKind::NetWorth => "patrimônio",
                ObjectiveKind::ClassValue => "valor da classe",
            };
            if hide_values {
                format!("Objetivo de {what} atingido.")
            } else {
                format!("Objetivo de {what} atingido: {}.", brl(*target))
            }
        }
        Item::Health(warning) => describe_health(warning, hide_values),
        Item::TaxExemption {
            sales,
            limit,
            over,
            taxpayer,
            ..
        } => {
            let used = pct(*sales * Decimal::ONE_HUNDRED / *limit);
            let who = taxpayer
                .as_ref()
                .map_or("Você", |other| other.name.as_str());
            let mut text = if *over {
                format!(
                    "{who} já vendeu {used} do limite de isenção de ações do mês: passou dele, e o lucro das ações vendidas no mês passa a ser tributado."
                )
            } else {
                format!("{who} já vendeu {used} do limite de isenção de ações do mês.")
            };
            if !hide_values {
                if *over {
                    text.push_str(&format!(
                        " Vendas de {} contra o limite de {}.",
                        brl(*sales),
                        brl(*limit)
                    ));
                } else {
                    text.push_str(&format!(
                        " Faltam {} para perder a isenção ({} de {}).",
                        brl(*limit - *sales),
                        brl(*sales),
                        brl(*limit)
                    ));
                }
            }
            text
        }
    }
}

/// `02/2026, 03/2026 e mais 4`: os primeiros meses vazios, sem encher a mensagem.
fn months_text(months: &[YearMonth]) -> String {
    const SHOWN: usize = 4;
    let mut names: Vec<String> = months
        .iter()
        .take(SHOWN)
        .map(|m| format!("{:02}/{}", m.month, m.year))
        .collect();
    if months.len() > SHOWN {
        names.push(format!("mais {}", months.len() - SHOWN));
    }
    names.join(", ")
}

fn describe_health(warning: &Warning, hide_values: bool) -> String {
    let current = number(warning.current);
    let limit = number(warning.limit);
    let mut text = match (&warning.rule, &warning.subject) {
        (RuleId::MaxAsset, Subject::Asset { label, .. }) => {
            format!("{label} está com {current}% da carteira (limite {limit}%).")
        }
        (RuleId::TopFive, Subject::TopAssets { labels }) => format!(
            "Os 5 maiores ativos ({}) somam {current}% da carteira (limite {limit}%).",
            labels.join(", ")
        ),
        (RuleId::MaxSector, Subject::Sector { class, sector }) => format!(
            "O setor {sector} tem {current}% de {} (limite {limit}%).",
            class_name(*class)
        ),
        (RuleId::MinAssets, Subject::Class(class)) => format!(
            "{} tem {current} ativo(s); o mínimo que você definiu é {limit}.",
            class_name(*class)
        ),
        (RuleId::EmptyClass, Subject::Class(class)) => {
            format!("{} tem meta e nenhum ativo.", class_name(*class))
        }
        (RuleId::IncomeEveryMonth, Subject::IncomeGaps { empty_months, .. }) => {
            format!(
                "Você recebeu provento em {current} dos últimos 12 meses (mínimo {limit}). Sem provento em {}.",
                months_text(empty_months)
            )
        }
        (
            RuleId::MaxPayer,
            Subject::Payer {
                label,
                received,
                total,
                ..
            },
        ) => {
            let mut text = format!(
                "{label} pagou {current}% da sua renda dos últimos 12 meses (limite {limit}%)."
            );
            if !hide_values {
                text.push_str(&format!(" Foram {} de {}.", brl(*received), brl(*total)));
            }
            text
        }
        // Combinação que a regra não produz: o texto genérico não perde o aviso.
        (rule, _) => format!(
            "Aviso de saúde ({}): {current} contra o limite {limit}.",
            rule.as_str()
        ),
    };
    if let (Some(needed), false) = (warning.needed_contribution, hide_values) {
        if needed > Decimal::ZERO {
            text.push_str(&format!(
                " Um aporte de cerca de {} em outros ativos volta ao limite.",
                brl(needed)
            ));
        }
    }
    text
}

/// Os avisos de uma carteira no resumo. `name: None` é o grupo sem título
/// (uma carteira só, ou o que é da pessoa, como o IR).
#[derive(Debug, Clone, PartialEq)]
pub struct DigestGroup {
    pub name: Option<String>,
    pub items: Vec<Item>,
}

/// A mensagem do dia, ou `None` sem nada a dizer. Com `hide_values`, nenhum
/// valor em reais: só nomes e percentuais (o teto de preço e o aporte
/// necessário somem; o provento diz só quem paga).
pub fn render_digest(today: Date, items: &[Item], hide_values: bool) -> Option<String> {
    render_digest_groups(
        today,
        &[DigestGroup {
            name: None,
            items: items.to_vec(),
        }],
        hide_values,
    )
}

/// O resumo de quem tem mais de uma carteira: cada grupo com o nome da
/// carteira por cima das seções dela, na ordem dada. Grupo vazio não aparece;
/// grupo sem nome não tem título (é o que sai com uma carteira só).
pub fn render_digest_groups(
    today: Date,
    groups: &[DigestGroup],
    hide_values: bool,
) -> Option<String> {
    let total: usize = groups.iter().map(|g| g.items.len()).sum();
    if total == 0 {
        return None;
    }
    let mut text = format!(
        "Prumo – resumo de {:02}/{:02}",
        today.day(),
        u8::from(today.month())
    );
    let mut used = text.len();
    let mut shown = 0usize;
    'groups: for group in groups.iter().filter(|g| !g.items.is_empty()) {
        let heading = group
            .name
            .as_ref()
            .map(|name| format!("\n\n== {name} =="))
            .unwrap_or_default();
        let mut headed = heading.is_empty();
        for kind in AlertKind::ALL {
            let lines: Vec<String> = group
                .items
                .iter()
                .filter(|i| i.kind() == kind)
                .map(|i| format!("- {}", describe(i, hide_values)))
                .collect();
            if lines.is_empty() {
                continue;
            }
            let title = format!("\n\n{}", section_title(kind));
            let mut titled = false;
            for line in lines {
                let extra = line.len()
                    + 1
                    + if titled { 0 } else { title.len() }
                    + if headed { 0 } else { heading.len() };
                if used + extra > MESSAGE_BUDGET {
                    break 'groups;
                }
                if !headed {
                    text.push_str(&heading);
                    headed = true;
                }
                if !titled {
                    text.push_str(&title);
                    titled = true;
                }
                used += extra;
                text.push('\n');
                text.push_str(&line);
                shown += 1;
            }
        }
    }
    if shown < total {
        text.push_str(&format!(
            "\n\n... e mais {} aviso(s). Abra o Prumo para ver tudo.",
            total - shown
        ));
    }
    Some(text)
}

fn section_title(kind: AlertKind) -> &'static str {
    match kind {
        AlertKind::IncomeTomorrow => "Proventos amanhã",
        AlertKind::ClassDrift => "Classes fora da meta",
        AlertKind::PriceBelowCeiling => "No seu teto de preço",
        AlertKind::ObjectiveAchieved => "Objetivos atingidos",
        AlertKind::TaxExemption => "Isentômetro de ações",
        AlertKind::HealthWarning => "Análise da carteira",
    }
}

/// A mensagem do botão "Enviar teste agora": diz que o canal funciona e o que
/// virá, sem dado nenhum da carteira.
pub fn test_message(send_at: Time) -> String {
    format!(
        "Prumo: teste de alerta. Este chat está vinculado; o resumo diário chega às {} (horário de Brasília), só quando houver algo a dizer.",
        format_send_at(send_at)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn warning(rule: RuleId, subject: Subject, current: Decimal, limit: Decimal) -> Warning {
        Warning {
            rule,
            subject,
            current,
            limit,
            needed_contribution: Some(dec!(1234.5)),
        }
    }

    fn one_of_each() -> Vec<Item> {
        vec![
            Item::IncomeTomorrow {
                label: "KNRI11".into(),
                net: dec!(90),
            },
            Item::ClassDrift {
                class: AssetClass::BrReits,
                current: dec!(28.4),
                target: dec!(20),
            },
            Item::PriceBelowCeiling {
                asset_id: id(1),
                label: "ITSA4".into(),
                price: dec!(9.5),
                ceiling: dec!(10),
            },
            Item::ObjectiveAchieved {
                id: id(2),
                kind: ObjectiveKind::MonthlyIncome,
                target: dec!(3000),
            },
            Item::Health(warning(
                RuleId::MaxAsset,
                Subject::Asset {
                    id: id(3),
                    label: "KNRI11".into(),
                },
                dec!(23.5),
                dec!(15),
            )),
        ]
    }

    #[test]
    fn kinds_round_trip_and_the_exemption_needs_a_year_with_rules() {
        for kind in AlertKind::ALL {
            assert_eq!(AlertKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(AlertKind::parse("outro"), None);
        assert!(AlertKind::TaxExemption.is_available(true));
        assert!(!AlertKind::TaxExemption.is_available(false));
        assert!(AlertKind::ALL
            .into_iter()
            .filter(|k| *k != AlertKind::TaxExemption)
            .all(|k| k.is_available(false)));
        assert!(!AlertKind::IncomeTomorrow.is_transition());
        assert!(AlertKind::HealthWarning.is_transition());
    }

    #[test]
    fn the_default_config_turns_everything_on_and_the_exemption_needs_tax_rules() {
        let config = AlertConfig::default();
        let active: Vec<_> = config.active(true).collect();
        assert_eq!(active, AlertKind::ALL);
        // Ano sem regra de IR: o isentômetro sai da apuração, o resto segue.
        let without: Vec<_> = config.active(false).collect();
        assert_eq!(
            without,
            [
                AlertKind::IncomeTomorrow,
                AlertKind::ClassDrift,
                AlertKind::PriceBelowCeiling,
                AlertKind::ObjectiveAchieved,
                AlertKind::HealthWarning,
            ]
        );
        assert_eq!(config.get(AlertKind::ClassDrift).threshold, Some(dec!(5)));
        assert!(config.get(AlertKind::TaxExemption).enabled);
        assert_eq!(
            config.get(AlertKind::TaxExemption).threshold,
            Some(dec!(80))
        );
        // Desligado pela pessoa: não entra nem com regra do ano.
        let mut off = config;
        off.set(
            AlertKind::TaxExemption,
            TypeSetting {
                enabled: false,
                threshold: Some(dec!(80)),
            },
        );
        assert!(!off.active(true).any(|k| k == AlertKind::TaxExemption));
    }

    #[test]
    fn thresholds_are_validated() {
        let drift = AlertKind::ClassDrift;
        assert_eq!(drift.validate_threshold(dec!(7.50)), Ok(dec!(7.5)));
        assert_eq!(drift.validate_threshold(dec!(100)), Ok(dec!(100)));
        for bad in [dec!(0), dec!(-1), dec!(100.01), dec!(1.234)] {
            assert!(drift.validate_threshold(bad).is_err(), "{bad}");
        }
        assert!(AlertKind::HealthWarning
            .validate_threshold(dec!(5))
            .is_err());
    }

    #[test]
    fn send_at_is_hh_mm() {
        assert_eq!(parse_send_at("08:00"), Some(time::macros::time!(08:00)));
        assert_eq!(parse_send_at("23:59"), Some(time::macros::time!(23:59)));
        for bad in ["8:00", "24:00", "08:60", "0800", "08:00:00", "ab:cd", ""] {
            assert_eq!(parse_send_at(bad), None, "{bad}");
        }
        assert_eq!(format_send_at(time::macros::time!(07:05)), "07:05");
    }

    #[test]
    fn money_and_numbers_use_the_brazilian_format() {
        assert_eq!(brl(dec!(1234.5)), "R$ 1.234,50");
        assert_eq!(brl(dec!(0.126)), "R$ 0,13");
        assert_eq!(brl(dec!(1234567.891)), "R$ 1.234.567,89");
        assert_eq!(brl(dec!(-12.3)), "-R$ 12,30");
        assert_eq!(brl(dec!(999)), "R$ 999,00");
        assert_eq!(number(dec!(8.40)), "8,4");
        assert_eq!(number(dec!(20.00)), "20");
        assert_eq!(pct(dec!(28.4)), "28,4%");
    }

    #[test]
    fn class_drift_uses_the_limit_inclusive() {
        let shares = [
            ClassShare {
                class: AssetClass::BrStocks,
                target: dec!(50),
                current: dec!(44.9),
            },
            ClassShare {
                class: AssetClass::BrReits,
                target: dec!(30),
                current: dec!(35),
            },
            ClassShare {
                class: AssetClass::Crypto,
                target: dec!(0),
                current: dec!(0),
            },
        ];
        let found = class_drifts(&shares, dec!(5), false);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].key(), "class:br_stocks");
        assert_eq!(found[1].key(), "class:br_reits");
        // Carteira sem valor: não há o que desviar.
        assert!(class_drifts(&shares, dec!(5), true).is_empty());
    }

    #[test]
    fn below_ceiling_needs_price_and_ceiling_and_accepts_equal() {
        let asset = |price, ceiling| CeilingAsset {
            asset_id: id(7),
            label: "ITSA4".into(),
            price,
            ceiling,
        };
        let found = below_ceiling(&[
            asset(Some(dec!(10)), Some(dec!(10))),
            asset(Some(dec!(10.01)), Some(dec!(10))),
            asset(None, Some(dec!(10))),
            asset(Some(dec!(5)), None),
            asset(Some(dec!(0)), Some(dec!(10))),
        ]);
        assert_eq!(found.len(), 1);
        assert!(matches!(&found[0], Item::PriceBelowCeiling { price, .. } if *price == dec!(10)));
    }

    #[test]
    fn the_exemption_warns_at_the_threshold_and_again_above_the_limit() {
        let alert = |sales| exemption_alert(2026, 11, sales, dec!(20000), dec!(80));
        assert_eq!(alert(dec!(15999.99)), None);
        let near = alert(dec!(16000)).unwrap();
        assert!(matches!(near, Item::TaxExemption { over: false, .. }));
        // No limite exato ainda é isento: só avisa que está perto.
        assert!(matches!(
            alert(dec!(20000)),
            Some(Item::TaxExemption { over: false, .. })
        ));
        let over = alert(dec!(20000.01)).unwrap();
        assert!(matches!(over, Item::TaxExemption { over: true, .. }));
        assert_eq!(near.key(), "stocks:2026-11:near");
        assert_eq!(over.key(), "stocks:2026-11:over");
        assert_eq!(near.kind(), AlertKind::TaxExemption);
        assert_eq!(exemption_alert(2026, 11, dec!(5), dec!(0), dec!(80)), None);
        // Mês novo, aviso novo.
        let december = exemption_alert(2026, 12, dec!(16000), dec!(20000), dec!(80)).unwrap();
        assert_ne!(december.key(), near.key());
    }

    #[test]
    fn another_taxpayer_has_its_own_exemption_warning() {
        let id = Uuid::from_u128(7);
        let Some(Item::TaxExemption {
            year,
            month,
            sales,
            limit,
            over,
            ..
        }) = exemption_alert(2026, 11, dec!(16500), dec!(20000), dec!(80))
        else {
            panic!("sem aviso");
        };
        let other = Item::TaxExemption {
            year,
            month,
            sales,
            limit,
            over,
            taxpayer: Some(OtherTaxpayer {
                id,
                name: "Titular ficticio".into(),
            }),
        };
        assert_eq!(other.key(), format!("stocks:{id}:2026-11:near"));
        assert_eq!(
            describe(&other, true),
            "Titular ficticio já vendeu 82,5% do limite de isenção de ações do mês."
        );
    }

    #[test]
    fn the_exemption_text_has_values_only_when_allowed() {
        let near = exemption_alert(2026, 11, dec!(16500), dec!(20000), dec!(80)).unwrap();
        assert_eq!(
            describe(&near, false),
            "Você já vendeu 82,5% do limite de isenção de ações do mês. Faltam R$ 3.500,00 para perder a isenção (R$ 16.500,00 de R$ 20.000,00)."
        );
        assert_eq!(
            describe(&near, true),
            "Você já vendeu 82,5% do limite de isenção de ações do mês."
        );
        let over = exemption_alert(2026, 11, dec!(25000), dec!(20000), dec!(80)).unwrap();
        assert_eq!(
            describe(&over, false),
            "Você já vendeu 125% do limite de isenção de ações do mês: passou dele, e o lucro das ações vendidas no mês passa a ser tributado. Vendas de R$ 25.000,00 contra o limite de R$ 20.000,00."
        );
        assert!(!describe(&over, true).contains("R$"));
        let text = render_digest(date!(2026 - 11 - 25), &[near], false).unwrap();
        assert!(
            text.contains("Isentômetro de ações\n- Você já vendeu 82,5%"),
            "{text}"
        );
    }

    #[test]
    fn only_what_was_not_seen_is_new() {
        let items = one_of_each();
        let seen: HashSet<String> = [items[1].key(), items[2].key()].into_iter().collect();
        let fresh = new_items(items.clone(), &seen);
        assert_eq!(fresh.len(), 3);
        assert!(fresh.iter().all(|i| !seen.contains(&i.key())));
    }

    #[test]
    fn health_keys_tell_subjects_apart() {
        let a = Item::Health(warning(
            RuleId::MaxAsset,
            Subject::Asset {
                id: id(1),
                label: "A".into(),
            },
            dec!(20),
            dec!(15),
        ));
        let b = Item::Health(warning(
            RuleId::MaxAsset,
            Subject::Asset {
                id: id(2),
                label: "B".into(),
            },
            dec!(20),
            dec!(15),
        ));
        let top = Item::Health(warning(
            RuleId::TopFive,
            Subject::TopAssets {
                labels: vec!["A".into()],
            },
            dec!(70),
            dec!(60),
        ));
        let sector = Item::Health(warning(
            RuleId::MaxSector,
            Subject::Sector {
                class: AssetClass::BrStocks,
                sector: "Financeiro".into(),
            },
            dec!(50),
            dec!(40),
        ));
        let keys: HashSet<String> = [&a, &b, &top, &sector].iter().map(|i| i.key()).collect();
        assert_eq!(keys.len(), 4);
        // O mesmo aviso com número diferente continua sendo o mesmo aviso.
        let a2 = Item::Health(warning(
            RuleId::MaxAsset,
            Subject::Asset {
                id: id(1),
                label: "A".into(),
            },
            dec!(31),
            dec!(15),
        ));
        assert_eq!(a.key(), a2.key());
    }

    #[test]
    fn the_digest_is_silent_without_items() {
        assert_eq!(render_digest(date!(2026 - 11 - 25), &[], false), None);
    }

    #[test]
    fn the_digest_with_values_says_the_numbers() {
        let text = render_digest(date!(2026 - 11 - 25), &one_of_each(), false).unwrap();
        assert_eq!(
            text,
            "Prumo – resumo de 25/11\n\
             \n\
             Proventos amanhã\n\
             - KNRI11 paga amanhã: R$ 90,00 líquidos.\n\
             \n\
             Classes fora da meta\n\
             - Fundos Imobiliários está com 28,4% da carteira (meta 20%), 8,4 p.p. acima.\n\
             \n\
             No seu teto de preço\n\
             - ITSA4 voltou a ficar no seu teto de preço: R$ 9,50 (teto R$ 10,00).\n\
             \n\
             Objetivos atingidos\n\
             - Objetivo de renda mensal atingido: R$ 3.000,00.\n\
             \n\
             Análise da carteira\n\
             - KNRI11 está com 23,5% da carteira (limite 15%). Um aporte de cerca de R$ 1.234,50 em outros ativos volta ao limite."
        );
    }

    #[test]
    fn the_digest_without_values_keeps_names_and_percentages_only() {
        let text = render_digest(date!(2026 - 11 - 25), &one_of_each(), true).unwrap();
        assert!(!text.contains("R$"), "{text}");
        assert!(text.contains("KNRI11 paga amanhã."));
        assert!(text.contains("28,4% da carteira (meta 20%)"));
        assert!(text.contains("ITSA4 voltou a ficar no seu teto de preço ou abaixo."));
        assert!(text.contains("Objetivo de renda mensal atingido."));
        assert!(text.contains("KNRI11 está com 23,5% da carteira (limite 15%)."));
    }

    /// Mais de uma carteira (fictícias): o nome de cada uma por cima das
    /// seções dela; o grupo da pessoa (sem nome) e o vazio não ganham título.
    #[test]
    fn the_digest_of_several_portfolios_names_each_one() {
        let all = one_of_each();
        let groups = [
            DigestGroup {
                name: None,
                items: Vec::new(),
            },
            DigestGroup {
                name: Some("Aposentadoria".into()),
                items: vec![all[0].clone(), all[2].clone()],
            },
            DigestGroup {
                name: Some("Reserva".into()),
                items: vec![all[3].clone()],
            },
        ];
        let text = render_digest_groups(date!(2026 - 11 - 25), &groups, false).unwrap();
        assert_eq!(
            text,
            "Prumo – resumo de 25/11\n\
             \n\
             == Aposentadoria ==\n\
             \n\
             Proventos amanhã\n\
             - KNRI11 paga amanhã: R$ 90,00 líquidos.\n\
             \n\
             No seu teto de preço\n\
             - ITSA4 voltou a ficar no seu teto de preço: R$ 9,50 (teto R$ 10,00).\n\
             \n\
             == Reserva ==\n\
             \n\
             Objetivos atingidos\n\
             - Objetivo de renda mensal atingido: R$ 3.000,00."
        );
        // Um grupo sem nome é o resumo de sempre.
        assert_eq!(
            render_digest_groups(
                date!(2026 - 11 - 25),
                &[DigestGroup {
                    name: None,
                    items: all.clone()
                }],
                false
            ),
            render_digest(date!(2026 - 11 - 25), &all, false)
        );
        assert_eq!(
            render_digest_groups(date!(2026 - 11 - 25), &groups[..1], false),
            None
        );
    }

    #[test]
    fn health_texts_cover_every_rule() {
        let cases = [
            (
                warning(
                    RuleId::TopFive,
                    Subject::TopAssets {
                        labels: vec!["A".into(), "B".into()],
                    },
                    dec!(71),
                    dec!(60),
                ),
                "Os 5 maiores ativos (A, B) somam 71% da carteira (limite 60%).",
            ),
            (
                warning(
                    RuleId::MaxSector,
                    Subject::Sector {
                        class: AssetClass::BrStocks,
                        sector: "Financeiro".into(),
                    },
                    dec!(55),
                    dec!(40),
                ),
                "O setor Financeiro tem 55% de Ações Nacionais (limite 40%).",
            ),
            (
                Warning {
                    needed_contribution: None,
                    ..warning(
                        RuleId::MinAssets,
                        Subject::Class(AssetClass::BrReits),
                        dec!(2),
                        dec!(3),
                    )
                },
                "Fundos Imobiliários tem 2 ativo(s); o mínimo que você definiu é 3.",
            ),
            (
                Warning {
                    needed_contribution: None,
                    ..warning(
                        RuleId::EmptyClass,
                        Subject::Class(AssetClass::Crypto),
                        dec!(0),
                        dec!(1),
                    )
                },
                "Criptomoedas tem meta e nenhum ativo.",
            ),
        ];
        for (warning, expected) in cases {
            let text = describe_health(&warning, true);
            assert_eq!(text, expected);
        }
        let gaps = Warning {
            needed_contribution: None,
            ..warning(
                RuleId::IncomeEveryMonth,
                Subject::IncomeGaps {
                    empty_months: (1..=6)
                        .map(|month| YearMonth { year: 2026, month })
                        .collect(),
                    payers: Vec::new(),
                },
                dec!(6),
                dec!(12),
            )
        };
        let payer = Warning {
            needed_contribution: None,
            ..warning(
                RuleId::MaxPayer,
                Subject::Payer {
                    id: None,
                    label: "KNRI11".into(),
                    received: dec!(900),
                    total: dec!(2000.5),
                },
                dec!(45),
                dec!(25),
            )
        };
        assert_eq!(
            describe_health(&gaps, true),
            "Você recebeu provento em 6 dos últimos 12 meses (mínimo 12). Sem provento em 01/2026, 02/2026, 03/2026, 04/2026, mais 2."
        );
        assert_eq!(
            describe_health(&payer, true),
            "KNRI11 pagou 45% da sua renda dos últimos 12 meses (limite 25%)."
        );
        assert_eq!(
            describe_health(&payer, false),
            "KNRI11 pagou 45% da sua renda dos últimos 12 meses (limite 25%). Foram R$ 900,00 de R$ 2.000,50."
        );
        assert_ne!(
            Item::Health(payer.clone()).key(),
            Item::Health(Warning {
                subject: Subject::Payer {
                    id: Some(id(9)),
                    label: "KNRI11".into(),
                    received: dec!(1),
                    total: dec!(2)
                },
                ..payer
            })
            .key()
        );
        assert_eq!(Item::Health(gaps.clone()).key(), "income_every_month:gaps");
        // Combinação que a regra não produz: cai no texto genérico.
        let odd = warning(
            RuleId::MaxAsset,
            Subject::Class(AssetClass::Crypto),
            dec!(1),
            dec!(2),
        );
        assert!(describe_health(&odd, true).starts_with("Aviso de saúde (max_asset)"));
    }

    #[test]
    fn a_long_digest_is_cut_before_the_telegram_limit() {
        let items: Vec<Item> = (0..400)
            .map(|n| {
                Item::Health(warning(
                    RuleId::MaxAsset,
                    Subject::Asset {
                        id: id(n),
                        label: format!("ATIVO{n}"),
                    },
                    dec!(20),
                    dec!(15),
                ))
            })
            .collect();
        let text = render_digest(date!(2026 - 11 - 25), &items, false).unwrap();
        assert!(text.len() < 4096, "{}", text.len());
        assert!(text.contains("... e mais "));
        assert!(text.ends_with("Abra o Prumo para ver tudo."));
    }

    #[test]
    fn the_test_message_has_no_portfolio_data() {
        let text = test_message(time::macros::time!(08:00));
        assert!(text.contains("08:00"));
        assert!(!text.contains("R$"));
    }

    fn arbitrary_items() -> impl Strategy<Value = Vec<Item>> {
        let item = prop_oneof![
            ("[A-Z]{4}[0-9]{1,2}", 1u32..10_000_000).prop_map(|(label, cents)| {
                Item::IncomeTomorrow {
                    label,
                    net: Decimal::new(i64::from(cents), 2),
                }
            }),
            (0u32..10_000, 0u32..10_000).prop_map(|(current, target)| Item::ClassDrift {
                class: AssetClass::FixedIncome,
                current: Decimal::new(i64::from(current), 2),
                target: Decimal::new(i64::from(target), 2),
            }),
            (
                "[A-Z]{4}[0-9]",
                1u32..1_000_000,
                1u32..1_000_000,
                any::<u128>()
            )
                .prop_map(|(label, price, ceiling, n)| Item::PriceBelowCeiling {
                    asset_id: Uuid::from_u128(n),
                    label,
                    price: Decimal::new(i64::from(price), 2),
                    ceiling: Decimal::new(i64::from(ceiling), 2),
                }),
            (1u32..100_000_000, 1u32..100_000_000, 1u8..=12).prop_map(|(sales, limit, month)| {
                Item::TaxExemption {
                    year: 2026,
                    month,
                    sales: Decimal::new(i64::from(sales), 2),
                    limit: Decimal::new(i64::from(limit), 2),
                    over: sales > limit,
                    taxpayer: None,
                }
            }),
            (1u32..100_000_000, any::<u128>()).prop_map(|(target, n)| Item::ObjectiveAchieved {
                id: Uuid::from_u128(n),
                kind: ObjectiveKind::NetWorth,
                target: Decimal::new(i64::from(target), 2),
            }),
            (
                any::<u128>(),
                1u32..10_000,
                1u32..10_000,
                prop::option::of(1u32..100_000_000)
            )
                .prop_map(|(n, current, limit, needed)| Item::Health(Warning {
                    rule: RuleId::MaxAsset,
                    subject: Subject::Asset {
                        id: Uuid::from_u128(n),
                        label: "ABCD3".into(),
                    },
                    current: Decimal::new(i64::from(current), 2),
                    limit: Decimal::new(i64::from(limit), 2),
                    needed_contribution: needed.map(|v| Decimal::new(i64::from(v), 2)),
                })),
        ];
        prop::collection::vec(item, 0..60)
    }

    proptest! {
        #[test]
        fn the_digest_without_values_never_leaks_a_real_amount(items in arbitrary_items()) {
            if let Some(text) = render_digest(date!(2026 - 11 - 25), &items, true) {
                prop_assert!(!text.contains("R$"));
            }
        }

        #[test]
        fn the_digest_always_fits_one_message(items in arbitrary_items(), hide in any::<bool>()) {
            match render_digest(date!(2026 - 11 - 25), &items, hide) {
                None => prop_assert!(items.is_empty()),
                Some(text) => {
                    prop_assert!(text.len() < 4096);
                }
            }
        }

        #[test]
        fn new_items_never_repeat_what_was_seen(items in arbitrary_items(), take in 0usize..30) {
            let seen: HashSet<String> = items.iter().take(take).map(Item::key).collect();
            let fresh = new_items(items.clone(), &seen);
            prop_assert!(fresh.iter().all(|i| !seen.contains(&i.key())));
            prop_assert!(fresh.len() <= items.len());
        }
    }
}
