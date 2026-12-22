//! Perguntas que toda carteira nova recebe. A pessoa edita, remove e
//! acrescenta; "restaurar padrão" volta a esta lista.
//!
//! O texto é o que a pessoa lê, então vai com acento — ele só sai do servidor
//! como dado do banco, nunca em log.

use super::asset_class::Checklist;

const STOCKS: &[&str] = &[
    "Teve lucro líquido em pelo menos 4 dos últimos 5 anos?",
    "O ROE médio dos últimos 5 anos ficou acima de 10%?",
    "Receita ou lucro cresceram acima da inflação nos últimos 5 anos?",
    "A dívida líquida é menor que 2 vezes o EBITDA?",
    "Paga dividendos há mais de 5 anos sem interromper?",
    "Está entre as líderes do setor em que atua?",
    "Tem governança sólida, sem escândalos recentes?",
    "O setor vai continuar existindo, sem risco claro de ficar obsoleto?",
    "É livre de controle estatal e de dependência de um único cliente?",
    "O preço está abaixo da média histórica do próprio P/L?",
];

const REAL_ESTATE: &[&str] = &[
    "Os imóveis ficam em regiões de alta demanda?",
    "Paga rendimentos todo mês há mais de 4 anos, sem cortes bruscos?",
    "Os imóveis são modernos, sem reforma pesada à vista?",
    "O dividend yield está na média do segmento ou acima?",
    "Nenhum inquilino ou imóvel passa de 25% da receita?",
    "A vacância está abaixo de 10%?",
    "Está negociado abaixo do valor patrimonial (P/VP menor que 1)?",
    "A gestora tem bom histórico e taxa de administração de até 1% ao ano?",
];

// O questionário de ETF (`docs/questionario-etf.md`): perguntas do Prumo, da
// proposta, com Sim = favorável (a nota é sins − nãos). Os limiares estão em
// `domain::questionnaire::limits`; trocar um lá pede trocar o texto aqui (o
// teste `etf_texts_carry_the_thresholds` confere).

/// N1–N6: o veículo e o custo, iguais para todo ETF.
pub const ETF_CORE: &[&str] = &[
    "A taxa total é de no máximo 0,30% ao ano?",
    "Nos últimos 12 meses, o ETF ficou no máximo 1 p.p. atrás do índice?",
    "O patrimônio passa de R$ 100 milhões (no ETF dos EUA, US$ 100 milhões)?",
    "Negocia há pelo menos 3 anos?",
    "O volume médio dos últimos 30 pregões passa de R$ 1 milhão?",
    "A forma de tratar os proventos (acumular ou distribuir) é a que você quer?",
];

/// A1–A3: ações, índice amplo.
pub const ETF_BROAD: &[&str] = &[
    "A carteira tem pelo menos 50 ativos?",
    "O maior ativo pesa no máximo 20%?",
    "Os 10 maiores somam no máximo 50%?",
];

/// B1–B4: setorial, fator, temático ou dividendos.
pub const ETF_SECTOR: &[&str] = &[
    "Você sabe explicar em uma frase por que esse recorte deve render mais ou proteger mais que o índice amplo?",
    "O índice tem pelo menos 5 anos de vida real, desde o lançamento (sem contar simulação)?",
    "O maior ativo pesa no máximo 20%?",
    "O giro da carteira foi de no máximo 50% no último ano?",
];

/// C1–C4: renda fixa.
pub const ETF_FIXED_INCOME: &[&str] = &[
    "A carteira é só de títulos públicos federais?",
    "O prazo médio da carteira (duration) cabe no seu horizonte?",
    "O prazo médio de repactuação passa de 720 dias (IR de 15%)?",
    "O indexador (Selic, IPCA+ ou prefixado) é o que você quer?",
];

/// D1–D3: cripto.
pub const ETF_CRYPTO: &[&str] = &[
    "Carrega o criptoativo à vista (não contratos futuros)?",
    "O custodiante dos ativos é nomeado no regulamento?",
    "Carregar um ativo só ou uma cesta é o que você quer?",
];

/// X2: todo ETF de fora.
pub const ETF_FOREIGN: &[&str] =
    &["A exposição ao dólar (com ou sem proteção cambial, o hedge) é a que você quer?"];

/// X1: o ETF da B3 (ou BDR) que compra um ETF de fora.
pub const ETF_FEEDER: &[&str] = &[
    "Somando a taxa do ETF daqui e a do ETF de fora que ele compra, o custo fica em até 0,60% ao ano?",
];

pub fn questions(checklist: Checklist) -> &'static [&'static str] {
    match checklist {
        Checklist::Stocks => STOCKS,
        Checklist::RealEstate => REAL_ESTATE,
        Checklist::EtfCore => ETF_CORE,
        Checklist::EtfBroad => ETF_BROAD,
        Checklist::EtfSector => ETF_SECTOR,
        Checklist::EtfFixedIncome => ETF_FIXED_INCOME,
        Checklist::EtfCrypto => ETF_CRYPTO,
        Checklist::EtfForeign => ETF_FOREIGN,
        Checklist::EtfFeeder => ETF_FEEDER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_is_a_short_question() {
        for checklist in Checklist::ALL {
            let list = questions(checklist);
            assert!(!list.is_empty());
            if !checklist.is_etf() {
                assert!(list.len() >= 6);
            }
            for prompt in list {
                assert!(prompt.ends_with('?'));
                assert!(prompt.chars().count() <= 120, "{prompt}");
            }
        }
    }

    #[test]
    fn no_etf_questionnaire_passes_twelve_questions() {
        use crate::domain::questionnaire::{EtfType, EtfVenue, Questionnaire};
        for kind in EtfType::ALL {
            for venue in [EtfVenue::B3, EtfVenue::Bdr, EtfVenue::Us] {
                let q = Questionnaire::Etf {
                    kind,
                    venue,
                    abroad: true,
                };
                let total: usize = q.checklists().into_iter().map(|c| questions(c).len()).sum();
                assert!(total <= 12, "{kind:?} {venue:?}: {total}");
            }
        }
    }

    #[test]
    fn etf_texts_carry_the_thresholds() {
        use crate::domain::questionnaire::limits;
        let pct = |d: rust_decimal::Decimal| {
            format!("{:.2}%", d * rust_decimal::Decimal::ONE_HUNDRED).replace('.', ",")
        };
        let whole = |d: rust_decimal::Decimal| {
            format!("{}%", (d * rust_decimal::Decimal::ONE_HUNDRED).normalize())
        };
        assert!(ETF_CORE[0].contains(&pct(limits::FEE_MAX)));
        assert!(ETF_CORE[1].contains(&format!(
            "{} p.p.",
            (limits::TRACKING_GAP_MAX * rust_decimal::Decimal::ONE_HUNDRED).normalize()
        )));
        assert!(ETF_CORE[2].contains(&format!(
            "R$ {} milhões",
            limits::NET_ASSETS_MIN / rust_decimal::Decimal::from(1_000_000)
        )));
        assert!(ETF_CORE[3].contains(&format!("{} anos", limits::AGE_MIN_YEARS)));
        assert!(ETF_CORE[4].contains(&format!("{} pregões", limits::VOLUME_SESSIONS)));
        assert!(ETF_CORE[4].contains(&format!(
            "R$ {} milhão",
            limits::VOLUME_MIN_BRL / rust_decimal::Decimal::from(1_000_000)
        )));
        assert!(ETF_BROAD[0].contains(&format!("{} ativos", limits::HOLDINGS_MIN)));
        assert!(ETF_BROAD[1].contains(&whole(limits::TOP_WEIGHT_MAX)));
        assert!(ETF_SECTOR[2].contains(&whole(limits::TOP_WEIGHT_MAX)));
        assert!(ETF_BROAD[2].contains(&whole(limits::TOP10_MAX)));
        assert!(ETF_SECTOR[1].contains(&format!("{} anos", limits::INDEX_AGE_MIN_YEARS)));
        assert!(ETF_SECTOR[3].contains(&whole(limits::TURNOVER_MAX)));
        assert!(ETF_FIXED_INCOME[2].contains(&format!("{} dias", limits::REPRICING_DAYS)));
        assert!(ETF_FEEDER[0].contains(&pct(limits::FEEDER_FEE_MAX)));
    }
}
