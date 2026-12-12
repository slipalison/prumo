//! As sete classes de ativo e o que cada uma decide: checklist e mercado. O
//! mercado (B3, EUA, cripto, Tesouro Direto ou valor informado) decide a
//! unidade e o símbolo na fonte de cotações.
//!
//! A classe diz o que o ativo **é** para a carteira; o mercado, onde ele é
//! **negociado**. Quase sempre andam juntos, mas um ETF de bitcoin da B3 é
//! cripto na carteira e ação na bolsa — por isso as classes que não são da B3
//! aceitam um ativo marcado como negociado lá (ETF, BDR). O título do Tesouro
//! Direto é Renda Fixa na carteira e tem mercado próprio: o preço vem da tabela
//! diária do Tesouro, não de bolsa. O título do Tesouro americano (Treasury) é
//! Renda Fixa Internacional com mercado próprio também: o preço sai da curva
//! diária do Tesouro americano (`domain::us_treasury`).

use serde::{Deserialize, Serialize};

/// Classe de ativo. A ordem de [`AssetClass::ALL`] é a ordem da interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetClass {
    BrStocks,
    BrReits,
    IntlStocks,
    UsReits,
    Crypto,
    FixedIncome,
    IntlFixedIncome,
}

/// Um checklist: uma lista de perguntas Sim/Não que a pessoa edita em Ajustes
/// › Critérios. O de empresas e o de imóveis são o questionário da classe; os
/// de ETF são as partes do questionário de ETF (o núcleo, um bloco por tipo e
/// os complementos de fora), que `domain::questionnaire` junta por ativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Checklist {
    Stocks,
    RealEstate,
    /// ETF: o veículo e o custo (vale para todo ETF).
    EtfCore,
    /// ETF de ações, índice amplo.
    EtfBroad,
    /// ETF setorial, de fator, temático ou de dividendos.
    EtfSector,
    /// ETF de renda fixa.
    EtfFixedIncome,
    /// ETF de cripto.
    EtfCrypto,
    /// ETF com exposição de fora: o dólar.
    EtfForeign,
    /// ETF da B3 (ou BDR) que compra um ETF de fora: o custo em cascata.
    EtfFeeder,
}

/// Onde o ativo é negociado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Market {
    /// B3, em reais: ação, FII, ETF e BDR.
    B3,
    /// Bolsa americana, em dólar.
    Us,
    /// Cripto, cotada em dólar.
    Crypto,
    /// Título do Tesouro Direto, em reais, cotado pelo preço de resgate do dia
    /// (tabela do Tesouro Transparente, não do Yahoo).
    Treasury,
    /// Título do Tesouro americano (Bill, Note, Bond, TIPS) pelo CUSIP, em
    /// dólar, por lote de US$ 100 de face, avaliado pela curva diária do
    /// Tesouro americano (`crate::us_treasury`, não do Yahoo).
    UsTreasury,
    /// Sem cotação: a pessoa informa o valor (renda fixa).
    Manual,
}

/// Como o ativo é comprado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    /// Cota ou ação inteira.
    Whole,
    /// Fração com até 8 casas (cripto).
    Fractional,
    /// Fração de centésimos de título, como o Tesouro Direto vende: 0,01 é o
    /// menor pedaço.
    Hundredth,
    /// Não há unidade: a pessoa informa o valor (renda fixa).
    Value,
}

impl AssetClass {
    pub const ALL: [AssetClass; 7] = [
        AssetClass::BrStocks,
        AssetClass::BrReits,
        AssetClass::IntlStocks,
        AssetClass::UsReits,
        AssetClass::Crypto,
        AssetClass::FixedIncome,
        AssetClass::IntlFixedIncome,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AssetClass::BrStocks => "br_stocks",
            AssetClass::BrReits => "br_reits",
            AssetClass::IntlStocks => "intl_stocks",
            AssetClass::UsReits => "us_reits",
            AssetClass::Crypto => "crypto",
            AssetClass::FixedIncome => "fixed_income",
            AssetClass::IntlFixedIncome => "intl_fixed_income",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        AssetClass::ALL.into_iter().find(|c| c.as_str() == value)
    }

    /// O nome da classe como a pessoa o lê na tela, com acento (o
    /// `CLASS_META` da interface). Para log e erro, [`AssetClass::label`].
    pub fn screen_name(self) -> &'static str {
        match self {
            AssetClass::BrStocks => "Ações Nacionais",
            AssetClass::BrReits => "Fundos Imobiliários",
            AssetClass::IntlStocks => "Ações Internacionais",
            AssetClass::UsReits => "REITs",
            AssetClass::Crypto => "Criptomoedas",
            AssetClass::FixedIncome => "Renda Fixa",
            AssetClass::IntlFixedIncome => "Renda Fixa Internacional",
        }
    }

    /// Rótulo que a pessoa lê (sem acento: atravessa log e JSON de erro).
    pub fn label(self) -> &'static str {
        match self {
            AssetClass::BrStocks => "Acoes Nacionais",
            AssetClass::BrReits => "Fundos Imobiliarios",
            AssetClass::IntlStocks => "Acoes Internacionais",
            AssetClass::UsReits => "REITs",
            AssetClass::Crypto => "Criptomoedas",
            AssetClass::FixedIncome => "Renda Fixa",
            AssetClass::IntlFixedIncome => "Renda Fixa Internacional",
        }
    }

    pub fn checklist(self) -> Option<Checklist> {
        match self {
            AssetClass::BrStocks | AssetClass::IntlStocks => Some(Checklist::Stocks),
            AssetClass::BrReits | AssetClass::UsReits => Some(Checklist::RealEstate),
            AssetClass::Crypto | AssetClass::FixedIncome | AssetClass::IntlFixedIncome => None,
        }
    }

    /// O mercado de um ativo da classe quando nada diz o contrário.
    pub fn native_market(self) -> Market {
        match self {
            AssetClass::BrStocks | AssetClass::BrReits => Market::B3,
            AssetClass::IntlStocks | AssetClass::UsReits => Market::Us,
            AssetClass::Crypto => Market::Crypto,
            AssetClass::FixedIncome | AssetClass::IntlFixedIncome => Market::Manual,
        }
    }

    /// Se a classe aceita um ativo negociado na B3 fora do seu mercado natural
    /// (ETF de bitcoin em Criptomoedas, BDR em Ações Internacionais, ETF de
    /// IMA-B em Renda Fixa). Ações Nacionais e FIIs já são da B3.
    pub fn accepts_b3_listing(self) -> bool {
        self.native_market() != Market::B3
    }

    /// O mercado de um ativo da classe, com a marca "negociado na B3".
    pub fn market(self, listed_on_b3: bool) -> Market {
        if listed_on_b3 {
            Market::B3
        } else {
            self.native_market()
        }
    }

    /// Se a classe aceita título público com preço do próprio Tesouro: o do
    /// Tesouro Direto em Renda Fixa e o Treasury americano em Renda Fixa
    /// Internacional.
    pub fn accepts_treasury(self) -> bool {
        matches!(self, AssetClass::FixedIncome | AssetClass::IntlFixedIncome)
    }

    /// O mercado de um ativo com as duas marcas: título do Tesouro vence a
    /// B3 (a restrição do banco impede as duas juntas). Na Renda Fixa
    /// Internacional, o título é o Treasury americano.
    pub fn market_of(self, listed_on_b3: bool, treasury: bool) -> Market {
        if treasury && self == AssetClass::IntlFixedIncome {
            Market::UsTreasury
        } else if treasury {
            Market::Treasury
        } else {
            self.market(listed_on_b3)
        }
    }
}

impl Market {
    pub fn unit_kind(self) -> UnitKind {
        match self {
            // O Treasury é comprado em lotes inteiros de US$ 100 de face.
            Market::B3 | Market::Us | Market::UsTreasury => UnitKind::Whole,
            Market::Crypto => UnitKind::Fractional,
            Market::Treasury => UnitKind::Hundredth,
            Market::Manual => UnitKind::Value,
        }
    }

    /// Se o preço vem do provedor de cotações (`chart` e streamer ao vivo). O
    /// Tesouro muda 1x por dia e vem da tabela do Tesouro: fica fora da
    /// atualização do provedor e da assinatura do streamer.
    pub fn from_provider(self) -> bool {
        matches!(self, Market::B3 | Market::Us | Market::Crypto)
    }

    /// Símbolo na fonte de cotações. `None` para o que não tem cotação. No
    /// Tesouro é a própria chave do título (`TD-IPCA-20350515`), a mesma da
    /// tabela `quotes`.
    pub fn quote_symbol(self, symbol: &str) -> Option<String> {
        match self {
            Market::B3 => Some(format!("{symbol}.SA")),
            Market::Us => Some(symbol.to_owned()),
            // O Yahoo nao cota cripto em reais (`BTC-BRL` responde 404, medido em
            // 25/11/2026): vem em dolar e o cambio `USDBRL=X` converte.
            Market::Crypto => Some(format!("{symbol}-USD")),
            Market::Treasury => Some(symbol.to_owned()),
            // O CUSIP com prefixo: nunca colide com um ticker do Yahoo.
            Market::UsTreasury => Some(super::us_treasury::quote_symbol(symbol)),
            Market::Manual => None,
        }
    }
}

impl Checklist {
    pub const ALL: [Checklist; 9] = [
        Checklist::Stocks,
        Checklist::RealEstate,
        Checklist::EtfCore,
        Checklist::EtfBroad,
        Checklist::EtfSector,
        Checklist::EtfFixedIncome,
        Checklist::EtfCrypto,
        Checklist::EtfForeign,
        Checklist::EtfFeeder,
    ];

    /// As partes do questionário de ETF, na ordem de Ajustes › Critérios.
    pub const ETF: [Checklist; 7] = [
        Checklist::EtfCore,
        Checklist::EtfBroad,
        Checklist::EtfSector,
        Checklist::EtfFixedIncome,
        Checklist::EtfCrypto,
        Checklist::EtfForeign,
        Checklist::EtfFeeder,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Checklist::Stocks => "stocks",
            Checklist::RealEstate => "real_estate",
            Checklist::EtfCore => "etf_core",
            Checklist::EtfBroad => "etf_broad",
            Checklist::EtfSector => "etf_sector",
            Checklist::EtfFixedIncome => "etf_fixed_income",
            Checklist::EtfCrypto => "etf_crypto",
            Checklist::EtfForeign => "etf_foreign",
            Checklist::EtfFeeder => "etf_feeder",
        }
    }

    /// Se é uma parte do questionário de ETF.
    pub fn is_etf(self) -> bool {
        Checklist::ETF.contains(&self)
    }

    pub fn parse(value: &str) -> Option<Self> {
        Checklist::ALL.into_iter().find(|c| c.as_str() == value)
    }
}

/// Normaliza o que a pessoa digitou: maiúsculas, sem espaços e sem o sufixo
/// do provedor (`knri11.sa` → `KNRI11`, `btc-brl` → `BTC`). Recusa o que não
/// parece símbolo.
pub fn normalize_symbol(raw: &str) -> Option<String> {
    let upper = raw.trim().to_uppercase();
    let base = upper
        .strip_suffix(".SA")
        .or_else(|| upper.strip_suffix("-BRL"))
        .or_else(|| upper.strip_suffix("-USD"))
        .unwrap_or(&upper);
    let valid = !base.is_empty()
        && base.len() <= 20
        && base
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    valid.then(|| base.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_round_trips_through_its_wire_name() {
        for class in AssetClass::ALL {
            assert_eq!(AssetClass::parse(class.as_str()), Some(class));
            let json = serde_json::to_string(&class).unwrap();
            assert_eq!(json, format!("\"{}\"", class.as_str()));
            assert!(!class.label().is_empty());
            assert!(!class.screen_name().is_empty());
        }
        // O nome da tela leva os acentos que o rótulo de log tira.
        assert_eq!(AssetClass::BrStocks.screen_name(), "Ações Nacionais");
        assert_eq!(AssetClass::BrReits.screen_name(), "Fundos Imobiliários");
        assert_eq!(AssetClass::parse("acoes"), None);
    }

    #[test]
    fn checklists_round_trip() {
        for checklist in Checklist::ALL {
            assert_eq!(Checklist::parse(checklist.as_str()), Some(checklist));
        }
        assert_eq!(Checklist::parse("crypto"), None);
        assert!(Checklist::ETF.iter().all(|c| c.is_etf()));
        assert!(!Checklist::Stocks.is_etf() && !Checklist::RealEstate.is_etf());
    }

    #[test]
    fn classes_pick_the_right_checklist_and_market() {
        assert_eq!(AssetClass::BrReits.checklist(), Some(Checklist::RealEstate));
        assert_eq!(AssetClass::UsReits.checklist(), Some(Checklist::RealEstate));
        assert_eq!(AssetClass::IntlStocks.checklist(), Some(Checklist::Stocks));
        assert_eq!(AssetClass::Crypto.checklist(), None);
        assert_eq!(AssetClass::BrStocks.native_market(), Market::B3);
        assert_eq!(AssetClass::Crypto.native_market(), Market::Crypto);
        assert_eq!(AssetClass::FixedIncome.native_market(), Market::Manual);
        assert_eq!(AssetClass::IntlFixedIncome.native_market(), Market::Manual);
        assert_eq!(Market::B3.unit_kind(), UnitKind::Whole);
        assert_eq!(Market::Us.unit_kind(), UnitKind::Whole);
        assert_eq!(Market::Crypto.unit_kind(), UnitKind::Fractional);
        assert_eq!(Market::Treasury.unit_kind(), UnitKind::Hundredth);
        assert_eq!(Market::Manual.unit_kind(), UnitKind::Value);
    }

    #[test]
    fn the_treasury_mark_wins_over_the_b3_one_and_only_fixed_income_takes_it() {
        for class in AssetClass::ALL {
            let bonds = matches!(class, AssetClass::FixedIncome | AssetClass::IntlFixedIncome);
            assert_eq!(class.accepts_treasury(), bonds);
            let bond_market = if class == AssetClass::IntlFixedIncome {
                Market::UsTreasury
            } else {
                Market::Treasury
            };
            assert_eq!(class.market_of(false, true), bond_market);
            assert_eq!(class.market_of(true, true), bond_market);
            assert_eq!(class.market_of(true, false), Market::B3);
            assert_eq!(class.market_of(false, false), class.native_market());
        }
        assert!(Market::B3.from_provider());
        assert!(Market::Us.from_provider());
        assert!(Market::Crypto.from_provider());
        assert!(!Market::Treasury.from_provider());
        assert!(!Market::UsTreasury.from_provider());
        assert!(!Market::Manual.from_provider());
        assert_eq!(Market::UsTreasury.unit_kind(), UnitKind::Whole);
    }

    #[test]
    fn only_classes_outside_b3_take_the_b3_listing() {
        for class in AssetClass::ALL {
            let native_b3 = matches!(class, AssetClass::BrStocks | AssetClass::BrReits);
            assert_eq!(class.accepts_b3_listing(), !native_b3, "{class:?}");
            assert_eq!(class.market(true), Market::B3);
            assert_eq!(class.market(false), class.native_market());
        }
    }

    #[test]
    fn quote_symbols_follow_the_provider_convention() {
        assert_eq!(
            Market::B3.quote_symbol("KNRI11").as_deref(),
            Some("KNRI11.SA")
        );
        assert_eq!(
            Market::Crypto.quote_symbol("BTC").as_deref(),
            Some("BTC-USD")
        );
        assert_eq!(Market::Us.quote_symbol("O").as_deref(), Some("O"));
        assert_eq!(Market::Manual.quote_symbol("X"), None);
        assert_eq!(
            Market::UsTreasury.quote_symbol("91282CJN2").as_deref(),
            Some("UST-91282CJN2")
        );
        // O título é cotado pela própria chave, sem sufixo de provedor.
        assert_eq!(
            Market::Treasury.quote_symbol("TD-IPCA-20350515").as_deref(),
            Some("TD-IPCA-20350515")
        );
        // Um ETF de bitcoin da B3 é cripto na carteira e `.SA` no provedor.
        assert_eq!(
            AssetClass::Crypto
                .market(true)
                .quote_symbol("QBTC11")
                .as_deref(),
            Some("QBTC11.SA")
        );
    }

    #[test]
    fn symbols_are_normalized() {
        assert_eq!(normalize_symbol(" knri11.sa ").as_deref(), Some("KNRI11"));
        assert_eq!(normalize_symbol("btc-brl").as_deref(), Some("BTC"));
        assert_eq!(normalize_symbol("eth-usd").as_deref(), Some("ETH"));
        assert_eq!(normalize_symbol("BRK.B").as_deref(), Some("BRK.B"));
        assert_eq!(normalize_symbol(""), None);
        assert_eq!(normalize_symbol("KN RI"), None);
        assert_eq!(normalize_symbol(&"A".repeat(21)), None);
    }
}
