//! O que é essencial na nota de estabilidade (docs/selo.md, "A nota
//! calculada"): o segmento em que as duas valem:
//!
//! - o gasto da família com ele cresce menos que a renda: elasticidade de Engel
//!   menor que 1, na Pesquisa de Orçamentos Familiares de 2017–2018 do IBGE;
//! - o volume dele caiu menos que o PIB nas crises, a de 2015 e 2016 somados e a
//!   de 2020 (comércio, serviços, indústria e contas nacionais do IBGE).
//!
//! Os números são de anos fechados, por isso ficam no código. Quem os refaz é
//! `scripts/ibge_essential.py`, que também diz que gasto e que atividade
//! respondem por cada segmento; aqui, só a regra decide quem é essencial.

use rust_decimal::Decimal;

use crate::domain::fundamentals::fold;

/// A variação do volume em 2015, 2016 e 2020, em percentual.
type Crises = [Decimal; 3];

/// Um segmento da B3 com gasto direto da família.
struct Segment {
    /// O subsetor, onde o nome do segmento se repete na B3.
    subsector: Option<&'static str>,
    name: &'static str,
    /// Quanto o gasto sobe, em %, quando o consumo da família sobe 1%.
    engel: Decimal,
    /// `None`: o IBGE não mede a atividade em um dos anos.
    volume: Option<Crises>,
}

/// `units` ÷ 10^`scale`.
const fn decimal(units: i32, scale: u32) -> Decimal {
    Decimal::from_parts(units.unsigned_abs(), 0, 0, units < 0, scale)
}

/// As três variações, em décimos de percentual.
const fn crises(tenths: [i32; 3]) -> Crises {
    let [first, second, third] = tenths;
    [decimal(first, 1), decimal(second, 1), decimal(third, 1)]
}

/// Um segmento: a elasticidade em milésimos e o volume em décimos de percentual.
const fn segment(name: &'static str, engel: i32, volume: Option<[i32; 3]>) -> Segment {
    Segment {
        subsector: None,
        name,
        engel: decimal(engel, 3),
        volume: match volume {
            Some(tenths) => Some(crises(tenths)),
            None => None,
        },
    }
}

/// Um segmento cujo nome a B3 repete em outro subsetor.
const fn within(
    subsector: &'static str,
    name: &'static str,
    engel: i32,
    volume: Option<[i32; 3]>,
) -> Segment {
    Segment {
        subsector: Some(subsector),
        ..segment(name, engel, volume)
    }
}

/// O PIB.
const GDP: Crises = crises([-35, -33, -33]);

/// Segmento fora da lista não tem gasto direto da família.
const SEGMENTS: [Segment; 37] = [
    segment("Energia Elétrica", 532, Some([-4, 65, -10])),
    segment("Água e Saneamento", 374, Some([-4, 65, -10])),
    segment("Gás", 182, Some([-4, 65, -10])),
    segment("Telecomunicações", 1115, Some([-4, -34, -34])),
    within(
        "Comércio e Distribuição",
        "Medicamentos e Outros Produtos",
        683,
        Some([30, -21, 83]),
    ),
    within(
        "Medicamentos e Outros Produtos",
        "Medicamentos e Outros Produtos",
        683,
        Some([-124, -17, 21]),
    ),
    segment(
        "Serv.Méd.Hospit.,Análises e Diagnósticos",
        1574,
        Some([2, 3, -45]),
    ),
    within(
        "Comércio e Distribuição",
        "Alimentos",
        552,
        Some([-26, -31, 60]),
    ),
    segment("Alimentos Diversos", 433, Some([-18, 5, 42])),
    segment("Carnes e Derivados", 389, Some([-18, 5, 42])),
    segment("Açucar e Alcool", 931, Some([-18, 5, 42])),
    segment("Cervejas e Refrigerantes", 706, Some([-47, -31, -2])),
    segment("Produtos de Limpeza", 655, Some([-57, -10, 2])),
    segment("Produtos de Cuidado Pessoal", 522, Some([30, -21, 83])),
    segment(
        "Tecidos, Vestuário e Calçados",
        896,
        Some([-86, -109, -225]),
    ),
    segment("Vestuário", 896, Some([-117, -58, -237])),
    segment("Fios e Tecidos", 896, Some([-150, -46, -69])),
    segment("Calçados", 800, Some([-77, -13, -188])),
    segment("Acessórios", 1384, Some([-86, -109, -225])),
    segment("Eletrodomésticos", 629, Some([-130, -128, 100])),
    segment("Móveis", 851, Some([-165, -121, 119])),
    segment("Utensílios Domésticos", 851, Some([-165, -121, 119])),
    segment("Automóveis e Motocicletas", 1562, Some([-259, -121, -279])),
    segment("Distribuição de Combustíveis", 1137, Some([-61, -92, -97])),
    segment(
        "Exploração, Refino e Distribuição",
        930,
        Some([-59, -85, 44]),
    ),
    segment("Serviços Educacionais", 1695, Some([-40, -29, -290])),
    segment("Restaurante e Similares", 1047, None),
    segment("Hotelaria", 1647, None),
    segment("Viagens e Turismo", 1647, None),
    segment("Linhas Aéreas de Passageiros", 1647, Some([43, 13, -369])),
    segment("Atividades Esportivas", 1478, Some([-40, -29, -290])),
    segment("Produção de Eventos e Shows", 1478, Some([-40, -29, -290])),
    segment("Bicicletas", 1478, Some([-13, -95, 25])),
    segment("Brinquedos e Jogos", 1142, Some([-13, -95, 25])),
    segment("Bancos", 1497, Some([-12, -34, 33])),
    segment("Incorporações", 2192, Some([-90, -100, -21])),
    segment("Computadores e Equipamentos", 816, Some([-18, -123, -162])),
];

/// A variação somada de 2015 e 2016, como um fator (0,9 = caiu 10%).
fn recession(volume: &Crises) -> Decimal {
    let factor = |change: Decimal| Decimal::ONE + change / Decimal::ONE_HUNDRED;
    factor(volume[0]) * factor(volume[1])
}

/// Se o volume caiu menos que o PIB nas duas crises.
fn resisted(volume: &Crises) -> bool {
    recession(volume) > recession(&GDP) && volume[2] > GDP[2]
}

impl Segment {
    fn is(&self, subsector: Option<&str>, name: &str) -> bool {
        let inside = |wanted: &str| subsector.is_some_and(|s| fold(s) == fold(wanted));
        fold(self.name) == fold(name) && self.subsector.is_none_or(inside)
    }

    fn essential(&self) -> bool {
        self.engel < Decimal::ONE && self.volume.as_ref().is_some_and(resisted)
    }
}

/// Se o segmento da B3 é essencial. O nome vale sem caixa nem acento: a B3 já
/// mudou os dela.
pub fn is_essential(subsector: Option<&str>, name: &str) -> bool {
    SEGMENTS
        .iter()
        .find(|s| s.is(subsector, name))
        .is_some_and(Segment::essential)
}

#[cfg(test)]
mod tests {
    use rust_decimal_macros::dec;

    use super::*;

    /// Os essenciais da tabela, pela regra. Uma tabela nova que mude um deles
    /// muda notas: a diferença tem de aparecer aqui.
    #[test]
    fn the_rule_says_which_segments_are_essential() {
        let essential: Vec<(Option<&str>, &str)> = SEGMENTS
            .iter()
            .filter(|s| s.essential())
            .map(|s| (s.subsector, s.name))
            .collect();
        assert_eq!(
            essential,
            [
                (None, "Energia Elétrica"),
                (None, "Água e Saneamento"),
                (None, "Gás"),
                (
                    Some("Comércio e Distribuição"),
                    "Medicamentos e Outros Produtos"
                ),
                (Some("Comércio e Distribuição"), "Alimentos"),
                (None, "Alimentos Diversos"),
                (None, "Carnes e Derivados"),
                (None, "Açucar e Alcool"),
                (None, "Produtos de Limpeza"),
                (None, "Produtos de Cuidado Pessoal"),
            ]
        );
    }

    /// Cada condição reprova sozinha: a renda (telefone), a recessão de 2015 e
    /// 2016 (fábrica de remédio, bebida), a de 2020 (roupa) e a falta da medida.
    #[test]
    fn each_condition_can_fail_alone() {
        let with = |engel, volume: Option<Crises>| Segment {
            engel,
            volume,
            ..segment("Fictício", 0, None)
        };
        let calm = Some([dec!(0), dec!(0), dec!(0)]);
        assert!(with(dec!(0.999), calm).essential());
        assert!(!with(dec!(1), calm).essential());
        assert!(!with(dec!(0.5), None).essential());
        // O PIB caiu 6,6845% nos dois anos somados e 3,3% em 2020.
        for (volume, expected) in [
            ([dec!(-6.6844), dec!(0), dec!(0)], true),
            ([dec!(-6.6845), dec!(0), dec!(0)], false),
            ([dec!(0), dec!(0), dec!(-3.2)], true),
            ([dec!(0), dec!(0), dec!(-3.3)], false),
        ] {
            assert_eq!(with(dec!(0.5), Some(volume)).essential(), expected);
        }
    }

    #[test]
    fn the_segment_is_found_by_its_name_and_by_its_subsector() {
        // A B3 repete o nome: a farmácia é essencial; a fábrica, não.
        let medicine = "Medicamentos e Outros Produtos";
        assert!(is_essential(Some("Comércio e Distribuição"), medicine));
        assert!(!is_essential(Some(medicine), medicine));
        assert!(!is_essential(None, medicine));
        // Sem o subsetor na tabela, qualquer um serve; caixa e acento não contam.
        assert!(is_essential(Some("Gás"), "GAS"));
        assert!(is_essential(None, "Açúcar e Álcool"));
        assert!(!is_essential(Some("Mineração"), "Minerais Metálicos"));
    }
}
