//! Os imóveis de um FII, do informe trimestral da CVM: o que o fundo declara
//! de cada imóvel (nome, endereço, área, vacância, inadimplência e a parte da
//! receita do fundo) e o que sai deles (a vacância física do fundo trimestre a
//! trimestre, e se a parte da receita de cada imóvel dá para usar). Regra pura;
//! a leitura do arquivo está em `crate::fund_properties`, o banco em
//! `store::fund_properties` e o método em `docs/fundamentos.md` ("Imóveis do
//! FII").
//!
//! **O Prumo não muda o que o fundo declara.** O nome e o endereço ficam como
//! vieram (a tela só os deixa legíveis); o estado (UF) é lido do endereço
//! ([`location::state_of`]) porque a CVM não tem coluna de cidade nem de UF, e
//! sem estado achado o imóvel fica sem estado, nunca com um chute.

pub mod location;

use rust_decimal::Decimal;
use serde::Serialize;
use time::Date;

use super::fundamentals::{fold, physical_vacancy, Figure, Gap, RentalProperty, Vacancy};

/// Casas da soma das partes da receita.
const REVENUE_DP: u32 = 6;

/// Quanto a soma das partes da receita pode passar de 1 sem ser erro de
/// preenchimento: 12 dos 684 fundos do informe de 30/09/2026 passam disso (a
/// soma chega a 6).
const REVENUE_TOLERANCE: Decimal = Decimal::from_parts(105, 0, 0, false, 2);

/// O que o imóvel é no informe: a classe das tabelas `imovel` e `terreno`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyKind {
    /// Imóvel para renda acabado: o único com vacância.
    Rental,
    RentalConstruction,
    Sale,
    SaleConstruction,
    /// Terreno (tabela própria do informe).
    Land,
}

impl PropertyKind {
    pub const ALL: [PropertyKind; 5] = [
        PropertyKind::Rental,
        PropertyKind::RentalConstruction,
        PropertyKind::Sale,
        PropertyKind::SaleConstruction,
        PropertyKind::Land,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PropertyKind::Rental => "rental",
            PropertyKind::RentalConstruction => "rental_construction",
            PropertyKind::Sale => "sale",
            PropertyKind::SaleConstruction => "sale_construction",
            PropertyKind::Land => "land",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        PropertyKind::ALL.into_iter().find(|k| k.as_str() == value)
    }

    /// A classe do informe (`Classe`: "Imóveis para renda acabados"), sem
    /// depender de caixa nem de acento. `None` para classe que o Prumo não
    /// conhece.
    pub fn from_class(class: &str) -> Option<Self> {
        match fold(class).trim() {
            "imoveis para renda acabados" => Some(PropertyKind::Rental),
            "imoveis para renda em construcao" => Some(PropertyKind::RentalConstruction),
            "imoveis para venda acabados" => Some(PropertyKind::Sale),
            "imoveis para venda em construcao" => Some(PropertyKind::SaleConstruction),
            _ => None,
        }
    }
}

/// Um imóvel como o fundo declarou. Os números vêm crus (fração de 0 a 1 nas
/// partes e na vacância; m² na área): quem usa filtra o que não faz sentido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FundProperty {
    pub kind: PropertyKind,
    pub name: String,
    pub address: String,
    pub area: Option<Decimal>,
    pub vacancy: Option<Decimal>,
    pub delinquency: Option<Decimal>,
    /// A parte da receita do fundo que vem do imóvel.
    pub revenue_share: Option<Decimal>,
}

/// O informe trimestral de um fundo: a data, a versão e os imóveis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quarter {
    pub reference_date: Date,
    pub version: i32,
    pub properties: Vec<FundProperty>,
}

/// A vacância física do fundo num trimestre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VacancyPoint {
    pub reference_date: Date,
    pub value: Figure,
    /// Imóveis que entraram na média.
    pub properties: u32,
}

/// Uma fração de 0 a 1; o que sai disso (erro de preenchimento, como a
/// vacância negativa que há no arquivo) não é número.
pub fn fraction(value: Option<Decimal>) -> Option<Decimal> {
    value.filter(|v| (Decimal::ZERO..=Decimal::ONE).contains(v))
}

/// A área em m², quando é positiva (o arquivo traz 0 onde o fundo não sabe).
pub fn area(value: Option<Decimal>) -> Option<Decimal> {
    value.filter(|a| *a > Decimal::ZERO)
}

/// Quantos imóveis para renda acabados, no mínimo, e que parte deles com
/// vacância de exatamente 100% fazem o trimestre ser lido como erro de
/// preenchimento. Medido no informe de 2026: em 47 dos 707 trimestres de fundo
/// com 3 imóveis ou mais, pelo menos 80% dos imóveis declaram exatamente 1 (35
/// deles, todos): o fundo que tinha 5,2% de vacância no informe anterior vai a
/// 92% e volta, o que não é vacância, é o campo preenchido com "sim". Com um ou
/// dois imóveis vale o que o fundo declarou: um prédio vago é possível.
const FULL_MIN_PROPERTIES: usize = 3;
const FULL_MIN_SHARE_PERCENT: usize = 80;

/// Se `rental` tem [`FULL_MIN_PROPERTIES`] imóveis ou mais (com área positiva e
/// vacância de 0 a 1, os que entram na média) e pelo menos
/// [`FULL_MIN_SHARE_PERCENT`]% deles declaram 100% vagos.
fn mostly_fully_vacant(rental: &[RentalProperty]) -> bool {
    let counted: Vec<Decimal> = rental
        .iter()
        .filter(|p| p.area.is_some_and(|a| a > Decimal::ZERO))
        .filter_map(|p| fraction(p.vacancy))
        .collect();
    let full = counted.iter().filter(|v| **v == Decimal::ONE).count();
    counted.len() >= FULL_MIN_PROPERTIES && full * 100 >= counted.len() * FULL_MIN_SHARE_PERCENT
}

/// A vacância física de cada trimestre (média ponderada pela área dos imóveis
/// para renda acabados, a mesma conta da vacância do fundo), do mais velho ao
/// mais novo. O trimestre em que três ou mais imóveis, quase todos declarando 100% vagos
/// ([`mostly_fully_vacant`]), fica sem número, com [`Gap::Implausible`].
pub fn vacancy_history(quarters: &[Quarter]) -> Vec<VacancyPoint> {
    let mut points: Vec<VacancyPoint> = quarters
        .iter()
        .map(|quarter| {
            let rental: Vec<RentalProperty> = quarter
                .properties
                .iter()
                .filter(|p| p.kind == PropertyKind::Rental)
                .map(|p| RentalProperty {
                    area: p.area,
                    vacancy: p.vacancy,
                })
                .collect();
            let (value, properties) = physical_vacancy(&rental);
            let value = if mostly_fully_vacant(&rental) {
                Figure::missing(Gap::Implausible)
            } else {
                value
            };
            VacancyPoint {
                reference_date: quarter.reference_date,
                value,
                properties,
            }
        })
        .collect();
    points.sort_by_key(|p| p.reference_date);
    points
}

/// A vacância que o card Fundamentos mostra: a do informe mais novo, e, quando
/// ele ficou sem número por preenchimento errado ([`mostly_fully_vacant`]), a do
/// último trimestre que tem número, com a data do informe que ficou de fora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardVacancy {
    pub vacancy: Vacancy,
    /// O informe mais novo, deixado de fora por [`Gap::Implausible`].
    pub skipped: Option<Date>,
}

/// A vacância do card a partir da linha trimestral (a mesma [`vacancy_history`],
/// para as duas visões nunca divergirem). `None` sem nenhum informe. Se o
/// informe mais novo é `implausible` e nenhum outro tem número, o card fica com
/// o motivo e a data do que foi deixado de fora.
pub fn card_vacancy(history: &[VacancyPoint]) -> Option<CardVacancy> {
    let last = history.last()?;
    let point = |p: &VacancyPoint| Vacancy {
        reference_date: p.reference_date,
        value: p.value,
        properties: p.properties,
    };
    if last.value.gap() != Some(Gap::Implausible) {
        return Some(CardVacancy {
            vacancy: point(last),
            skipped: None,
        });
    }
    let chosen = history
        .iter()
        .rev()
        .find(|p| p.value.value().is_some())
        .unwrap_or(last);
    Some(CardVacancy {
        vacancy: point(chosen),
        skipped: Some(last.reference_date),
    })
}

/// A soma das partes da receita que os imóveis para renda acabados declaram,
/// de 0 a 1. Só quando dá para usar: sem nenhuma parte (ou todas zero, o caso de metade dos fundos),
/// [`Gap::NotReported`]; uma parte fora de 0 a 1, ou soma acima de 1,05,
/// [`Gap::Implausible`]. A soma abaixo de 1 é normal: o resto é receita que não
/// vem de imóvel (aplicações, por exemplo).
pub fn revenue_coverage(properties: &[FundProperty]) -> Figure {
    let shares: Vec<Decimal> = properties
        .iter()
        .filter(|p| p.kind == PropertyKind::Rental)
        .filter_map(|p| p.revenue_share)
        .collect();
    if shares
        .iter()
        .any(|s| *s < Decimal::ZERO || *s > Decimal::ONE)
    {
        return Figure::missing(Gap::Implausible);
    }
    let total: Decimal = shares.iter().sum();
    if total <= Decimal::ZERO {
        Figure::missing(Gap::NotReported)
    } else if total > REVENUE_TOLERANCE {
        Figure::missing(Gap::Implausible)
    } else {
        Figure::known(total.round_dp(REVENUE_DP).normalize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn property(
        kind: PropertyKind,
        area: Option<Decimal>,
        vacancy: Option<Decimal>,
    ) -> FundProperty {
        FundProperty {
            kind,
            name: "Imovel".to_owned(),
            address: "Rua A, 1".to_owned(),
            area,
            vacancy,
            delinquency: None,
            revenue_share: None,
        }
    }

    fn with_share(share: Option<Decimal>) -> FundProperty {
        FundProperty {
            revenue_share: share,
            ..property(PropertyKind::Rental, Some(dec!(100)), Some(dec!(0)))
        }
    }

    #[test]
    fn the_class_of_the_report_is_read_without_case_or_accents() {
        assert_eq!(
            PropertyKind::from_class("Imóveis para renda acabados"),
            Some(PropertyKind::Rental)
        );
        assert_eq!(
            PropertyKind::from_class("IMÓVEIS PARA RENDA EM CONSTRUÇÃO"),
            Some(PropertyKind::RentalConstruction)
        );
        assert_eq!(
            PropertyKind::from_class("Imoveis para venda acabados"),
            Some(PropertyKind::Sale)
        );
        assert_eq!(
            PropertyKind::from_class("Imóveis para venda em construção"),
            Some(PropertyKind::SaleConstruction)
        );
        assert_eq!(PropertyKind::from_class("Terrenos"), None);
        for kind in PropertyKind::ALL {
            assert_eq!(PropertyKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(PropertyKind::parse("x"), None);
    }

    #[test]
    fn fractions_and_areas_drop_what_cannot_be_right() {
        assert_eq!(fraction(Some(dec!(0.25))), Some(dec!(0.25)));
        assert_eq!(fraction(Some(dec!(0))), Some(dec!(0)));
        assert_eq!(fraction(Some(dec!(1))), Some(dec!(1)));
        assert_eq!(fraction(Some(dec!(-0.1))), None);
        assert_eq!(fraction(Some(dec!(25))), None);
        assert_eq!(fraction(None), None);
        assert_eq!(area(Some(dec!(120.5))), Some(dec!(120.5)));
        assert_eq!(area(Some(dec!(0))), None);
        assert_eq!(area(Some(dec!(-1))), None);
    }

    #[test]
    fn the_vacancy_of_each_quarter_weights_by_area_and_ignores_other_kinds() {
        let q1 = Quarter {
            reference_date: date!(2026 - 03 - 31),
            version: 1,
            properties: vec![
                property(PropertyKind::Rental, Some(dec!(300)), Some(dec!(0.1))),
                property(PropertyKind::Rental, Some(dec!(100)), Some(dec!(0.5))),
                // Em construção e para venda não têm vacância que conte.
                property(
                    PropertyKind::RentalConstruction,
                    Some(dec!(900)),
                    Some(dec!(1)),
                ),
                property(PropertyKind::Sale, Some(dec!(50)), Some(dec!(1))),
            ],
        };
        let q3 = Quarter {
            reference_date: date!(2026 - 09 - 30),
            version: 2,
            properties: vec![property(
                PropertyKind::Rental,
                Some(dec!(200)),
                Some(dec!(0)),
            )],
        };
        let empty = Quarter {
            reference_date: date!(2026 - 06 - 30),
            version: 1,
            properties: vec![property(PropertyKind::Land, Some(dec!(10)), None)],
        };
        let history = vacancy_history(&[q3, q1, empty]);
        let dates: Vec<Date> = history.iter().map(|p| p.reference_date).collect();
        assert_eq!(
            dates,
            [
                date!(2026 - 03 - 31),
                date!(2026 - 06 - 30),
                date!(2026 - 09 - 30)
            ]
        );
        // (300 x 0,1 + 100 x 0,5) / 400 = 0,2.
        assert_eq!(history[0].value.value(), Some(dec!(0.2)));
        assert_eq!(history[0].properties, 2);
        // Sem imóvel para renda no trimestre: o motivo, não zero.
        assert_eq!(history[1].value.gap(), Some(Gap::NoRentalProperty));
        assert_eq!(history[1].properties, 0);
        assert_eq!(history[2].value.value(), Some(dec!(0)));
    }

    #[test]
    fn a_quarter_where_nearly_all_properties_are_fully_vacant_is_a_filling_error() {
        let full = |n: usize| Quarter {
            reference_date: date!(2026 - 09 - 30),
            version: 1,
            properties: (0..n)
                .map(|_| property(PropertyKind::Rental, Some(dec!(100)), Some(dec!(1))))
                .collect(),
        };
        // Três imóveis todos a 100%: não é vacância, é o campo preenchido com "sim".
        let flagged = &vacancy_history(&[full(3)])[0];
        assert_eq!(flagged.value.gap(), Some(Gap::Implausible));
        assert_eq!(flagged.properties, 3);
        // Um ou dois imóveis a 100%: um prédio vago é possível, vale o declarado.
        assert_eq!(vacancy_history(&[full(1)])[0].value.value(), Some(dec!(1)));
        assert_eq!(vacancy_history(&[full(2)])[0].value.value(), Some(dec!(1)));
        // Um em três fora de 100% (67%): a média é a de sempre.
        let mut mixed = full(3);
        mixed.properties[0].vacancy = Some(dec!(0.5));
        assert_eq!(
            vacancy_history(&[mixed])[0].value.value(),
            Some(dec!(0.833333))
        );
        // Dois em dez fora de 100% (80%, o caso do XP Malls): ainda é o erro.
        let mut nearly = full(10);
        nearly.properties[0].vacancy = Some(dec!(0));
        nearly.properties[1].vacancy = Some(dec!(0));
        assert_eq!(
            vacancy_history(&[nearly.clone()])[0].value.gap(),
            Some(Gap::Implausible)
        );
        // Três em dez fora de 100% (70%): vale o declarado.
        nearly.properties[2].vacancy = Some(dec!(0));
        assert!(vacancy_history(&[nearly])[0].value.value().is_some());
        // Imóvel sem área, ou com vacância fora de 0 a 1, não conta para os três.
        let mut odd = full(3);
        odd.properties[0].area = None;
        odd.properties[1].vacancy = Some(dec!(-1));
        assert_eq!(vacancy_history(&[odd])[0].value.value(), Some(dec!(1)));
    }

    #[test]
    fn the_card_shows_the_last_valid_quarter_and_says_which_one_was_left_out() {
        let ok = |day: Date, vacancy: Decimal| VacancyPoint {
            reference_date: day,
            value: Figure::known(vacancy),
            properties: 4,
        };
        let bad = |day: Date| VacancyPoint {
            reference_date: day,
            value: Figure::missing(Gap::Implausible),
            properties: 19,
        };
        // Sem informe: nada.
        assert_eq!(card_vacancy(&[]), None);
        // O mais novo vale: é ele, sem nada de fora.
        let fine = card_vacancy(&[
            ok(date!(2026 - 06 - 30), dec!(0.05)),
            ok(date!(2026 - 09 - 30), dec!(0.04)),
        ])
        .unwrap();
        assert_eq!(fine.vacancy.reference_date, date!(2026 - 09 - 30));
        assert_eq!(fine.skipped, None);
        // O mais novo é erro de preenchimento: vale o último com número.
        let skipped = card_vacancy(&[
            ok(date!(2026 - 03 - 31), dec!(0.06)),
            ok(date!(2026 - 06 - 30), dec!(0.052)),
            bad(date!(2026 - 09 - 30)),
        ])
        .unwrap();
        assert_eq!(skipped.vacancy.reference_date, date!(2026 - 06 - 30));
        assert_eq!(skipped.vacancy.value.value(), Some(dec!(0.052)));
        assert_eq!(skipped.skipped, Some(date!(2026 - 09 - 30)));
        // Nenhum outro tem número: fica o motivo, com a data do que ficou de fora.
        let none = card_vacancy(&[bad(date!(2026 - 09 - 30))]).unwrap();
        assert_eq!(none.vacancy.value.gap(), Some(Gap::Implausible));
        assert_eq!(none.skipped, Some(date!(2026 - 09 - 30)));
        // Sem imóvel para renda no mais novo: o motivo de sempre, nada de fora.
        let paper = VacancyPoint {
            reference_date: date!(2026 - 09 - 30),
            value: Figure::missing(Gap::NoRentalProperty),
            properties: 0,
        };
        let card = card_vacancy(&[ok(date!(2026 - 06 - 30), dec!(0.05)), paper]).unwrap();
        assert_eq!(card.vacancy.value.gap(), Some(Gap::NoRentalProperty));
        assert_eq!(card.skipped, None);
    }

    #[test]
    fn the_revenue_shares_are_used_only_when_they_make_sense() {
        assert_eq!(revenue_coverage(&[]).gap(), Some(Gap::NotReported));
        // Todas zero (o fundo não preenche): não informa.
        assert_eq!(
            revenue_coverage(&[with_share(Some(dec!(0))), with_share(None)]).gap(),
            Some(Gap::NotReported)
        );
        // Abaixo de 1 é normal; o número fica como veio.
        let usual = revenue_coverage(&[with_share(Some(dec!(0.6))), with_share(Some(dec!(0.3)))]);
        assert_eq!(usual.value(), Some(dec!(0.9)));
        // Um pouco acima de 1 (arredondamento do fundo) ainda vale.
        assert_eq!(
            revenue_coverage(&[with_share(Some(dec!(0.5))), with_share(Some(dec!(0.54)))]).value(),
            Some(dec!(1.04))
        );
        // Só o imóvel para renda acabado conta (o terreno não rende).
        let land = FundProperty {
            kind: PropertyKind::Land,
            revenue_share: Some(dec!(0.9)),
            ..with_share(None)
        };
        assert_eq!(
            revenue_coverage(&[with_share(Some(dec!(0.5))), land]).value(),
            Some(dec!(0.5))
        );
        // Acima de 1,05, ou parte fora de 0 a 1: erro de preenchimento.
        assert_eq!(
            revenue_coverage(&[with_share(Some(dec!(0.6))), with_share(Some(dec!(0.6)))]).gap(),
            Some(Gap::Implausible)
        );
        assert_eq!(
            revenue_coverage(&[with_share(Some(dec!(6)))]).gap(),
            Some(Gap::Implausible)
        );
        assert_eq!(
            revenue_coverage(&[with_share(Some(dec!(-0.2))), with_share(Some(dec!(0.5)))]).gap(),
            Some(Gap::Implausible)
        );
    }
}
