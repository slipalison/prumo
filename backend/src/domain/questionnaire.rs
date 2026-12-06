//! Qual questionário dá a nota de um ativo (`docs/questionario-etf.md`).
//!
//! Até aqui o questionário vinha **só da classe**: um ETF da B3 caía no de
//! ações e era julgado como empresa ("o ROE está acima de 10%?"), e um ETF de
//! bitcoin ou de Tesouro ficava sem questionário. Agora ele vem do **ativo**:
//! [`checklist_for`] olha a classe, o que o ativo é ([`EtfIdentity`], de dado
//! de mercado, nunca da pessoa) e a escolha da pessoa ("Trocar tipo").
//!
//! - A classe continua decidindo meta, mercado e imposto.
//! - O questionário de ETF é um **núcleo** comum (o veículo e o custo) mais um
//!   **bloco** pelo que ele carrega ([`EtfType`]) e, na exposição de fora, o
//!   complemento internacional. Cada parte é um [`Checklist`] editável em
//!   Ajustes › Critérios.
//! - **Migração congelada**: o ETF que já tem resposta no questionário da
//!   classe (ações) fica nele ([`Why::Frozen`]) até a pessoa confirmar a troca;
//!   as respostas antigas não são apagadas, e voltar traz a nota de volta.
//! - A nota e o peso não mudam de regra: sins − nãos, peso = nota + 1.
//!
//! Regra pura: sem banco, sem rede.

use rust_decimal::Decimal;
use serde::Serialize;

use super::asset_class::{AssetClass, Checklist, Market};
use super::fundamentals::fold;
use super::tax_book::TaxInstrument;

/// Os limiares das perguntas de ETF, num lugar só. São o **ponto de partida**
/// da proposta (`docs/questionario-etf.md`, a fonte de cada um), a calibrar
/// pela distribuição real dos ETFs da B3. Trocar um número aqui pede trocar o
/// texto da pergunta padrão (`domain::defaults`); um teste confere que os dois
/// andam juntos.
pub mod limits {
    use rust_decimal::Decimal;

    /// N1: taxa total de até 0,30% ao ano (decisão do dono em 2026-12-03,
    /// pela calibração dos ETFs da B3: com 0,50%, 84% passavam).
    pub const FEE_MAX: Decimal = Decimal::from_parts(30, 0, 0, false, 4);
    /// N2: até 1 ponto percentual atrás do índice em 12 meses.
    pub const TRACKING_GAP_MAX: Decimal = Decimal::from_parts(1, 0, 0, false, 2);
    /// N3: patrimônio acima de 100 milhões (reais na B3, dólares nos EUA).
    pub const NET_ASSETS_MIN: Decimal = Decimal::from_parts(100_000_000, 0, 0, false, 0);
    /// N4: negocia há pelo menos 3 anos.
    pub const AGE_MIN_YEARS: i32 = 3;
    /// N5: volume médio dos últimos 30 pregões acima de R$ 1 milhão (o mesmo
    /// limiar da liquidez de FII).
    pub const VOLUME_MIN_BRL: Decimal = Decimal::from_parts(1_000_000, 0, 0, false, 0);
    /// N5: quantos pregões entram na média.
    pub const VOLUME_SESSIONS: usize = 30;
    /// A1: pelo menos 50 ativos na carteira.
    pub const HOLDINGS_MIN: u32 = 50;
    /// A2/B3: o maior ativo pesa no máximo 20% (UCITS, art. 53).
    pub const TOP_WEIGHT_MAX: Decimal = Decimal::from_parts(20, 0, 0, false, 2);
    /// A3: os 10 maiores somam no máximo 50%.
    pub const TOP10_MAX: Decimal = Decimal::from_parts(50, 0, 0, false, 2);
    /// B4: giro de no máximo 50% no último ano.
    pub const TURNOVER_MAX: Decimal = Decimal::from_parts(50, 0, 0, false, 2);
    /// X1: a taxa daqui somada à do ETF de fora, até 0,60% ao ano.
    pub const FEEDER_FEE_MAX: Decimal = Decimal::from_parts(60, 0, 0, false, 4);
    /// B2: o índice tem pelo menos 5 anos de vida real.
    pub const INDEX_AGE_MIN_YEARS: i32 = 5;
    /// C3: prazo médio de repactuação acima de 720 dias (IR de 15%, Lei
    /// 13.043/2014, art. 2º).
    pub const REPRICING_DAYS: u32 = 720;
}

/// O que um ETF carrega: decide o bloco de perguntas ao lado do núcleo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EtfType {
    /// Ações, índice amplo (Ibovespa, IBrX, IFIX, S&P 500, MSCI World…).
    Broad,
    /// Setorial, fator, temático ou dividendos.
    Sector,
    /// Renda fixa (Tesouro, IMA-B, crédito).
    FixedIncome,
    /// Cripto.
    Crypto,
}

impl EtfType {
    pub const ALL: [EtfType; 4] = [
        EtfType::Broad,
        EtfType::Sector,
        EtfType::FixedIncome,
        EtfType::Crypto,
    ];

    /// O código da escolha (`assets.checklist_choice`) e da API.
    pub fn code(self) -> &'static str {
        match self {
            EtfType::Broad => "etf_broad",
            EtfType::Sector => "etf_sector",
            EtfType::FixedIncome => "etf_fixed_income",
            EtfType::Crypto => "etf_crypto",
        }
    }

    /// O bloco "o que ele carrega" do tipo.
    pub fn block(self) -> Checklist {
        match self {
            EtfType::Broad => Checklist::EtfBroad,
            EtfType::Sector => Checklist::EtfSector,
            EtfType::FixedIncome => Checklist::EtfFixedIncome,
            EtfType::Crypto => Checklist::EtfCrypto,
        }
    }
}

/// Onde o ETF é negociado (muda o complemento internacional e os fatos fixos).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EtfVenue {
    /// ETF da B3 (Resolução CVM 175, Anexo V).
    B3,
    /// BDR de ETF, negociado na B3 (código terminado em 39).
    Bdr,
    /// ETF comprado direto nos EUA.
    Us,
}

/// Como o Prumo sabe que o ativo é ETF (o "Escolhido porque" da tela).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EtfEvidence {
    /// Está na lista de ETFs de renda variável da B3.
    B3List,
    /// Está na lista de ETFs de renda fixa da B3.
    B3ListFixedIncome,
    /// O instrumento fiscal é ETF (o nome diz "fundo de índice"; o ETF de
    /// bitcoin da B3; o ETF de índice de fora negociado na B3).
    TaxInstrument,
    /// O nome diz "fundo de índice" ou "ETF".
    IndexFundName,
    /// Negociado na B3 numa classe de fora da bolsa (renda fixa): é ETF.
    ListedOutsideStocks,
    /// BDR com código terminado em 39 (ou "DRE" no nome): BDR de ETF.
    BdrCode,
    /// O Yahoo Finance diz `instrumentType: ETF`.
    YahooEtf,
}

/// O que se sabe de um ETF.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EtfIdentity {
    pub venue: EtfVenue,
    pub evidence: EtfEvidence,
    /// O nome do fundo (da lista da B3, ou o do ativo): dá a pista do índice.
    pub fund_name: Option<String>,
}

/// O ETF na lista da B3 (`fundsListedProxy`, `typeFund` ETF, ETF-RF ou
/// ETF-CRIPTO).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct B3EtfListing {
    pub fixed_income: bool,
    /// Está na lista de ETFs de cripto (ETF-CRIPTO).
    pub crypto: bool,
    pub fund_name: String,
}

/// O que entra na identificação de um ativo.
#[derive(Debug, Clone, Copy)]
pub struct IdentityInputs<'a> {
    pub class: AssetClass,
    pub market: Market,
    pub symbol: Option<&'a str>,
    pub display_name: &'a str,
    pub tax_instrument: TaxInstrument,
    /// A sigla na lista de ETFs da B3, se está.
    pub b3_listing: Option<&'a B3EtfListing>,
    /// O `instrumentType` do Yahoo (EUA), se já foi lido.
    pub us_instrument: Option<&'a str>,
}

/// A palavra inteira aparece no texto (já em maiúsculas).
fn has_word(upper: &str, word: &str) -> bool {
    upper
        .split(|c: char| !c.is_alphanumeric())
        .any(|piece| piece == word)
}

/// O emissor da sigla de cota da B3 (`BOVA11` → `BOVA`): 4 letras e o 11.
pub fn b3_fund_issuer(symbol: &str) -> Option<&str> {
    let ok = symbol.len() == 6
        && symbol.is_ascii()
        && symbol[..4].chars().all(|c| c.is_ascii_alphanumeric())
        && &symbol[4..] == "11";
    ok.then(|| &symbol[..4])
}

fn is_index_fund_name(name: &str) -> bool {
    let upper = name.to_uppercase();
    let folded = fold(name);
    folded.contains("fundo de indice")
        || folded.contains("classe de indice")
        || has_word(&upper, "ETF")
}

/// Se o ativo é ETF, e por quê. `None`: o questionário é o da classe.
pub fn identify(inputs: &IdentityInputs<'_>) -> Option<EtfIdentity> {
    let symbol = inputs.symbol.unwrap_or_default();
    let upper_name = inputs.display_name.to_uppercase();
    let own_name = || Some(inputs.display_name.to_owned());
    match inputs.market {
        Market::B3 => {
            if let Some(listing) = inputs.b3_listing {
                return Some(EtfIdentity {
                    venue: EtfVenue::B3,
                    evidence: if listing.fixed_income {
                        EtfEvidence::B3ListFixedIncome
                    } else {
                        EtfEvidence::B3List
                    },
                    fund_name: Some(listing.fund_name.clone()),
                });
            }
            let bdr_etf = inputs.tax_instrument == TaxInstrument::Bdr
                && (symbol.ends_with("39") || has_word(&upper_name, "DRE"));
            if bdr_etf {
                return Some(EtfIdentity {
                    venue: EtfVenue::Bdr,
                    evidence: EtfEvidence::BdrCode,
                    fund_name: own_name(),
                });
            }
            let evidence = if inputs.tax_instrument == TaxInstrument::Etf {
                Some(EtfEvidence::TaxInstrument)
            } else if inputs.tax_instrument != TaxInstrument::Bdr
                && is_index_fund_name(inputs.display_name)
            {
                Some(EtfEvidence::IndexFundName)
            } else if matches!(
                inputs.class,
                AssetClass::FixedIncome | AssetClass::IntlFixedIncome
            ) {
                Some(EtfEvidence::ListedOutsideStocks)
            } else {
                None
            };
            evidence.map(|evidence| EtfIdentity {
                venue: EtfVenue::B3,
                evidence,
                fund_name: own_name(),
            })
        }
        Market::Us => (inputs.us_instrument == Some("ETF")).then(|| EtfIdentity {
            venue: EtfVenue::Us,
            evidence: EtfEvidence::YahooEtf,
            fund_name: own_name(),
        }),
        Market::Crypto | Market::Treasury | Market::UsTreasury | Market::Manual => None,
    }
}

/// Palavras do nome do fundo que indicam recorte (setor, fator, tema,
/// dividendos, commodity, moeda). Só a sugestão: a pessoa confirma com
/// "Trocar tipo".
const SECTOR_WORDS: &[&str] = &[
    "dividend",
    "small",
    "momento",
    "momentum",
    "valor",
    "value",
    "qualidade",
    "quality",
    "baixa vol",
    "low vol",
    "minimum vol",
    "esg",
    "sustent",
    "diversidade",
    "governanca",
    "agro",
    "financ",
    "consumo",
    "utilidade",
    "energia",
    "tecnolog",
    "semicondutor",
    "saude",
    "health",
    "infra",
    "blockchain",
    "clean",
    "ouro",
    "gold",
    "boi",
    "dolar",
    "petro",
    "milho",
    "carbono",
];

/// Pedaços do nome do fundo (já sem acento e em minúsculas) que dizem índice
/// de fora: o provedor (S&P, Nasdaq, MSCI, FTSE…), a bolsa ou o lugar.
const FOREIGN_PHRASES: &[&str] = &[
    "s&p",
    "nasdaq",
    "msci",
    "dow jones",
    "stoxx",
    "ftse",
    "nyse",
    "russell",
    "nikkei",
    "hang seng",
    "acwi",
    "estados unidos",
    "internacional",
    "international",
    "exterior",
    "mundial",
    "emergentes",
    "emerging",
    "desenvolvidos",
    "developed",
];

/// Palavras inteiras do nome do fundo que dizem índice de fora.
const FOREIGN_WORDS: &[&str] = &[
    "eua", "usa", "us", "global", "world", "europa", "europe", "china", "japao", "japan", "india",
    "asia",
];

/// Palavras inteiras do nome do fundo que dizem índice do Brasil. Vencem as
/// de fora: o provedor do índice (S&P, MSCI, Nasdaq, MarketVector) faz
/// índices da B3 e do Brasil ("S&P/B3 Brazil ESG", "MSCI Brazil 25/50",
/// "S&P Dividendos Brasil", "MarketVector Brazil Global Exposure").
const BRAZIL_WORDS: &[&str] = &[
    "brasil",
    "brazil",
    "b3",
    "ibovespa",
    "bovespa",
    "ibov",
    "bmfbovespa",
];

/// Se o nome do fundo diz um índice de fora (S&P 500, Nasdaq, MSCI World…).
/// Nome que diz Brasil ou B3 não é de fora, mesmo com o provedor de lá.
pub fn tracks_foreign_index(fund_name: &str) -> bool {
    let folded = fold(fund_name).replace("bm&f", "bmf");
    let words = || folded.split(|c: char| !c.is_alphanumeric());
    if words().any(|piece| BRAZIL_WORDS.contains(&piece)) {
        return false;
    }
    FOREIGN_PHRASES.iter().any(|p| folded.contains(p))
        || words().any(|piece| FOREIGN_WORDS.contains(&piece))
}

/// Pedaços do nome do fundo (já sem acento e em minúsculas) que dizem cripto,
/// os mesmos do cadastro (`quotes::classify_b3`): o ETF de renda variável da
/// lista com bitcoin no nome é cripto, como o da lista ETF-CRIPTO.
const CRYPTO_PIECES: &[&str] = &[
    "bitcoin",
    "crypto",
    "cripto",
    "ethereum",
    "blockchain",
    "solana",
];

/// Por que um ETF da B3 não cabe em nenhuma classe do Prumo: não segue ação,
/// FII, renda fixa nem cripto, e o Prumo não tem classe de commodity nem de
/// moeda. Fica fora da cesta e da régua das classes, com o motivo à vista
/// onde o papel aparece (a ficha "Seus critérios" da Página do ativo).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OffClass {
    /// Ouro ou prata: físico, à vista ou futuro.
    PreciousMetal,
    /// Futuro de commodity agrícola ou de energia (boi gordo, milho, petróleo).
    Commodity,
    /// Futuro ou referência de moeda (dólar).
    Currency,
}

/// Palavras inteiras do nome do fundo que dizem metal precioso (LBMA é a
/// referência de Londres do ouro e da prata).
const PRECIOUS_METAL_WORDS: &[&str] = &["ouro", "gold", "prata", "silver", "lbma"];
/// Palavras inteiras do nome que dizem futuro de commodity. "Commodities"
/// sozinho não conta: o índice de ações de empresas de commodities do Brasil
/// é ação.
const COMMODITY_WORDS: &[&str] = &[
    "boi", "milho", "soja", "cafe", "acucar", "etanol", "petroleo", "brent", "wti",
];
/// Palavras inteiras do nome que dizem moeda.
const CURRENCY_WORDS: &[&str] = &["dolar", "dollar", "cambial", "cambio"];

/// Se o nome do fundo diz um ETF que não cabe em classe nenhuma (ouro,
/// prata, futuro de commodity ou de moeda).
pub fn off_class(fund_name: &str) -> Option<OffClass> {
    let folded = fold(fund_name);
    let has = |list: &[&str]| {
        folded
            .split(|c: char| !c.is_alphanumeric())
            .any(|piece| list.contains(&piece))
    };
    if has(PRECIOUS_METAL_WORDS) {
        Some(OffClass::PreciousMetal)
    } else if has(COMMODITY_WORDS) {
        Some(OffClass::Commodity)
    } else if has(CURRENCY_WORDS) {
        Some(OffClass::Currency)
    } else {
        None
    }
}

/// A classe que o cadastro daria pelo nome a um ETF da B3 que não é ativo de
/// ninguém (proposta de Metas § 4.3.6): ETF-RF, Renda Fixa; ETF-CRIPTO, ou
/// cripto no nome, Criptomoedas; renda variável com índice de fora (pelo
/// nome, ou o alimentador, que compra o ETF de lá), Ações Internacionais; o
/// resto, Ações Nacionais. É a classe do questionário do ETF; a da cesta é
/// [`suggested_etf_class`].
pub fn listed_etf_class(listing: &B3EtfListing, feeder: bool) -> AssetClass {
    let folded = fold(&listing.fund_name);
    if listing.fixed_income {
        AssetClass::FixedIncome
    } else if listing.crypto || CRYPTO_PIECES.iter().any(|p| folded.contains(p)) {
        AssetClass::Crypto
    } else if feeder || tracks_foreign_index(&listing.fund_name) {
        AssetClass::IntlStocks
    } else {
        AssetClass::BrStocks
    }
}

/// A classe em que um ETF da B3 de fora entra na cesta e na régua, ou por
/// que ele não entra em nenhuma ([`OffClass`]): o ETF de ouro, de futuro de
/// boi ou de dólar não é ação brasileira nem internacional, mesmo com "B3"
/// ou "exterior" no nome. Renda fixa e cripto vêm antes (o ETF-CRIPTO de
/// ouro e bitcoin é cripto).
pub fn suggested_etf_class(listing: &B3EtfListing, feeder: bool) -> Result<AssetClass, OffClass> {
    let class = listed_etf_class(listing, feeder);
    match class {
        AssetClass::FixedIncome | AssetClass::Crypto => Ok(class),
        _ => off_class(&listing.fund_name).map_or(Ok(class), Err),
    }
}

/// O tipo de ETF que o Prumo sugere pelo que sabe (a pessoa troca).
pub fn suggested_type(class: AssetClass, identity: &EtfIdentity) -> EtfType {
    if identity.evidence == EtfEvidence::B3ListFixedIncome {
        return EtfType::FixedIncome;
    }
    match class {
        AssetClass::FixedIncome | AssetClass::IntlFixedIncome => EtfType::FixedIncome,
        AssetClass::Crypto => EtfType::Crypto,
        AssetClass::BrStocks
        | AssetClass::BrReits
        | AssetClass::IntlStocks
        | AssetClass::UsReits => {
            let name = fold(identity.fund_name.as_deref().unwrap_or_default());
            if SECTOR_WORDS.iter().any(|w| name.contains(w)) {
                EtfType::Sector
            } else {
                EtfType::Broad
            }
        }
    }
}

/// O questionário de um ativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Questionnaire {
    /// O de empresas (Ações Nacionais e Internacionais).
    Stocks,
    /// O de imóveis (FIIs e REITs).
    RealEstate,
    /// O de ETF: núcleo + bloco do tipo + complemento internacional.
    Etf {
        kind: EtfType,
        venue: EtfVenue,
        /// A exposição é de fora (classe internacional): soma o complemento.
        abroad: bool,
    },
}

impl Questionnaire {
    /// O código da API (`stocks`, `real_estate`, `etf_broad`…).
    pub fn code(self) -> &'static str {
        match self {
            Questionnaire::Stocks => "stocks",
            Questionnaire::RealEstate => "real_estate",
            Questionnaire::Etf { kind, .. } => kind.code(),
        }
    }

    /// As partes, na ordem da tela: o núcleo, o bloco e o complemento.
    pub fn checklists(self) -> Vec<Checklist> {
        match self {
            Questionnaire::Stocks => vec![Checklist::Stocks],
            Questionnaire::RealEstate => vec![Checklist::RealEstate],
            Questionnaire::Etf {
                kind,
                venue,
                abroad,
            } => {
                let mut parts = vec![Checklist::EtfCore, kind.block()];
                if abroad {
                    parts.push(Checklist::EtfForeign);
                    // O custo em cascata (a taxa daqui + a do ETF de fora) só
                    // existe no ETF da B3 de índice de fora e no BDR.
                    if venue != EtfVenue::Us {
                        parts.push(Checklist::EtfFeeder);
                    }
                }
                parts
            }
        }
    }

    pub fn contains(self, checklist: Checklist) -> bool {
        self.checklists().contains(&checklist)
    }
}

/// O questionário da classe, como sempre foi.
pub fn class_questionnaire(class: AssetClass) -> Option<Questionnaire> {
    match class.checklist()? {
        Checklist::RealEstate => Some(Questionnaire::RealEstate),
        _ => Some(Questionnaire::Stocks),
    }
}

/// A escolha da pessoa (`assets.checklist_choice`); ausente = o padrão do
/// Prumo para o ativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Choice {
    /// O questionário da classe (empresas ou imóveis).
    Class,
    Etf(EtfType),
}

impl Choice {
    pub fn code(self, class: AssetClass) -> &'static str {
        match self {
            Choice::Class => class_questionnaire(class).map_or("stocks", Questionnaire::code),
            Choice::Etf(kind) => kind.code(),
        }
    }

    /// Lê o código gravado. Código que este binário não conhece (de uma
    /// versão mais nova) fica `None`: o padrão do Prumo.
    pub fn parse(code: &str) -> Option<Self> {
        match code {
            "stocks" | "real_estate" => Some(Choice::Class),
            _ => EtfType::ALL
                .into_iter()
                .find(|k| k.code() == code)
                .map(Choice::Etf),
        }
    }
}

/// Por que o ativo recebe aquele questionário.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// O da classe (não é ETF, ou a classe não tem questionário).
    Class,
    /// É ETF (a evidência está em [`EtfIdentity`]).
    Etf,
    /// A pessoa escolheu ("Trocar tipo").
    Chosen,
    /// É ETF, mas já tinha resposta no questionário da classe: fica nele até
    /// a pessoa confirmar a troca.
    Frozen,
}

/// O questionário resolvido de um ativo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    /// `None`: sem questionário (Cripto e Renda Fixa que não são ETF).
    pub questionnaire: Option<Questionnaire>,
    pub why: Why,
    /// O que se sabe do ETF (`None`: o Prumo não o reconhece como ETF).
    pub identity: Option<EtfIdentity>,
    /// O tipo de ETF que o Prumo sugere (só com `identity`).
    pub suggested: Option<EtfType>,
}

impl Resolution {
    /// O ETF está no questionário da classe sem a pessoa ter escolhido: a
    /// tela oferece a troca (com prévia).
    pub fn offers_etf(&self) -> bool {
        self.why == Why::Frozen
    }

    pub fn checklists(&self) -> Vec<Checklist> {
        self.questionnaire
            .map(Questionnaire::checklists)
            .unwrap_or_default()
    }
}

/// O mercado do ETF que a pessoa declarou (sem identificação do Prumo).
fn venue_of(market: Market, tax_instrument: TaxInstrument) -> EtfVenue {
    match (market, tax_instrument) {
        (Market::Us, _) => EtfVenue::Us,
        (_, TaxInstrument::Bdr) => EtfVenue::Bdr,
        _ => EtfVenue::B3,
    }
}

fn abroad(class: AssetClass) -> bool {
    matches!(
        class,
        AssetClass::IntlStocks | AssetClass::UsReits | AssetClass::IntlFixedIncome
    )
}

/// Qual questionário o ativo recebe (`docs/questionario-etf.md` § "Qual
/// questionário"): a classe, o que o ativo é e a escolha da pessoa.
///
/// - Escolha da pessoa vence (o da classe só se a classe tem um).
/// - ETF sem escolha, com resposta no questionário da classe: fica nele
///   (migração congelada, [`Why::Frozen`]).
/// - ETF sem escolha e sem resposta: o de ETF do tipo sugerido.
/// - O resto: o da classe, como sempre.
pub fn checklist_for(
    class: AssetClass,
    market: Market,
    tax_instrument: TaxInstrument,
    identity: Option<EtfIdentity>,
    choice: Option<Choice>,
    has_class_answers: bool,
) -> Resolution {
    let suggested = identity.as_ref().map(|id| suggested_type(class, id));
    let etf = |kind: EtfType, venue: EtfVenue| Questionnaire::Etf {
        kind,
        venue,
        abroad: abroad(class),
    };
    let venue = identity
        .as_ref()
        .map_or_else(|| venue_of(market, tax_instrument), |id| id.venue);
    let class_one = class_questionnaire(class);
    let (questionnaire, why) = match (choice, &identity) {
        (Some(Choice::Etf(kind)), _) => (Some(etf(kind, venue)), Why::Chosen),
        (Some(Choice::Class), _) if class_one.is_some() => (class_one, Why::Chosen),
        (_, None) => (class_one, Why::Class),
        (_, Some(_)) if has_class_answers && class_one.is_some() => (class_one, Why::Frozen),
        (_, Some(_)) => (suggested.map(|kind| etf(kind, venue)), Why::Etf),
    };
    Resolution {
        questionnaire,
        why,
        identity,
        suggested,
    }
}

/// Se a pessoa pode escolher este questionário para o ativo: o de ETF
/// sempre; o da classe só se a classe tem um.
pub fn choice_allowed(class: AssetClass, choice: Choice) -> bool {
    match choice {
        Choice::Class => class.checklist().is_some(),
        Choice::Etf(_) => true,
    }
}

/// A fatia de um ativo na classe pelo peso (peso ÷ soma dos pesos), em
/// fração. `None` sem peso nenhum na classe.
pub fn class_share(weight: u32, others: u32) -> Option<Decimal> {
    let total = weight + others;
    (total > 0).then(|| Decimal::from(weight) / Decimal::from(total))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs<'a>(
        class: AssetClass,
        market: Market,
        symbol: &'a str,
        name: &'a str,
        tax: TaxInstrument,
    ) -> IdentityInputs<'a> {
        IdentityInputs {
            class,
            market,
            symbol: Some(symbol),
            display_name: name,
            tax_instrument: tax,
            b3_listing: None,
            us_instrument: None,
        }
    }

    #[test]
    fn the_b3_list_is_the_strongest_evidence_and_gives_the_fund_name() {
        let listing = B3EtfListing {
            fixed_income: false,
            crypto: false,
            fund_name: "FICTICIO ETF IBOVESPA FUNDO DE INDICE".into(),
        };
        let mut i = inputs(
            AssetClass::BrStocks,
            Market::B3,
            "FICT11",
            "Ficticio",
            TaxInstrument::Stock,
        );
        i.b3_listing = Some(&listing);
        let id = identify(&i).unwrap();
        assert_eq!(id.evidence, EtfEvidence::B3List);
        assert_eq!(id.venue, EtfVenue::B3);
        assert_eq!(suggested_type(AssetClass::BrStocks, &id), EtfType::Broad);
        let rf = B3EtfListing {
            fixed_income: true,
            crypto: false,
            fund_name: "FICTICIO IMA-B".into(),
        };
        i.b3_listing = Some(&rf);
        let id = identify(&i).unwrap();
        assert_eq!(id.evidence, EtfEvidence::B3ListFixedIncome);
        assert_eq!(
            suggested_type(AssetClass::BrStocks, &id),
            EtfType::FixedIncome
        );
    }

    #[test]
    fn without_the_list_the_tax_instrument_the_name_and_the_class_identify() {
        let crypto = identify(&inputs(
            AssetClass::Crypto,
            Market::B3,
            "QBTC11",
            "QR Bitcoin",
            TaxInstrument::Etf,
        ))
        .unwrap();
        assert_eq!(crypto.evidence, EtfEvidence::TaxInstrument);
        assert_eq!(suggested_type(AssetClass::Crypto, &crypto), EtfType::Crypto);
        let rf = identify(&inputs(
            AssetClass::FixedIncome,
            Market::B3,
            "IMAB11",
            "It Now IMA-B",
            TaxInstrument::Unsupported,
        ))
        .unwrap();
        assert_eq!(rf.evidence, EtfEvidence::ListedOutsideStocks);
        assert_eq!(
            suggested_type(AssetClass::FixedIncome, &rf),
            EtfType::FixedIncome
        );
        let named = identify(&inputs(
            AssetClass::BrStocks,
            Market::B3,
            "DIVX11",
            "Ficticio Dividendos Fundo de Índice",
            TaxInstrument::Stock,
        ))
        .unwrap();
        assert_eq!(named.evidence, EtfEvidence::IndexFundName);
        assert_eq!(
            suggested_type(AssetClass::BrStocks, &named),
            EtfType::Sector
        );
        // Ação comum não é ETF.
        assert!(identify(&inputs(
            AssetClass::BrStocks,
            Market::B3,
            "WEGE3",
            "WEG ON",
            TaxInstrument::Stock,
        ))
        .is_none());
    }

    #[test]
    fn a_bdr_is_an_etf_only_with_the_39_code_or_dre() {
        let etf = identify(&inputs(
            AssetClass::IntlStocks,
            Market::B3,
            "BFIC39",
            "Ficticio DRE",
            TaxInstrument::Bdr,
        ))
        .unwrap();
        assert_eq!(etf.venue, EtfVenue::Bdr);
        assert_eq!(etf.evidence, EtfEvidence::BdrCode);
        assert!(identify(&inputs(
            AssetClass::IntlStocks,
            Market::B3,
            "AAPL34",
            "Apple DRN",
            TaxInstrument::Bdr,
        ))
        .is_none());
    }

    #[test]
    fn a_us_etf_comes_from_the_yahoo_instrument_type() {
        let mut i = inputs(
            AssetClass::IntlStocks,
            Market::Us,
            "FICV",
            "Ficticio 500",
            TaxInstrument::Unsupported,
        );
        assert!(identify(&i).is_none());
        i.us_instrument = Some("EQUITY");
        assert!(identify(&i).is_none());
        i.us_instrument = Some("ETF");
        let id = identify(&i).unwrap();
        assert_eq!(
            (id.venue, id.evidence),
            (EtfVenue::Us, EtfEvidence::YahooEtf)
        );
    }

    fn b3_etf() -> EtfIdentity {
        EtfIdentity {
            venue: EtfVenue::B3,
            evidence: EtfEvidence::B3List,
            fund_name: Some("FICTICIO IBOVESPA".into()),
        }
    }

    #[test]
    fn an_etf_without_answers_gets_the_etf_questionnaire() {
        let r = checklist_for(
            AssetClass::BrStocks,
            Market::B3,
            TaxInstrument::Etf,
            Some(b3_etf()),
            None,
            false,
        );
        assert_eq!(r.why, Why::Etf);
        assert_eq!(
            r.checklists(),
            vec![Checklist::EtfCore, Checklist::EtfBroad]
        );
        assert!(!r.offers_etf());
    }

    #[test]
    fn an_etf_already_answered_as_a_company_stays_frozen_until_the_person_switches() {
        let frozen = checklist_for(
            AssetClass::BrStocks,
            Market::B3,
            TaxInstrument::Etf,
            Some(b3_etf()),
            None,
            true,
        );
        assert_eq!(frozen.questionnaire, Some(Questionnaire::Stocks));
        assert_eq!(frozen.why, Why::Frozen);
        assert!(frozen.offers_etf());
        assert_eq!(frozen.suggested, Some(EtfType::Broad));
        let switched = checklist_for(
            AssetClass::BrStocks,
            Market::B3,
            TaxInstrument::Etf,
            Some(b3_etf()),
            Some(Choice::Etf(EtfType::Broad)),
            true,
        );
        assert_eq!(switched.why, Why::Chosen);
        assert_eq!(switched.questionnaire.unwrap().code(), "etf_broad");
        // "Manter o de empresas": escolha explícita, sem a oferta.
        let kept = checklist_for(
            AssetClass::BrStocks,
            Market::B3,
            TaxInstrument::Etf,
            Some(b3_etf()),
            Some(Choice::Class),
            true,
        );
        assert_eq!(kept.questionnaire, Some(Questionnaire::Stocks));
        assert!(!kept.offers_etf());
    }

    #[test]
    fn crypto_and_fixed_income_etfs_gain_a_questionnaire_and_cannot_choose_the_class() {
        let id = EtfIdentity {
            venue: EtfVenue::B3,
            evidence: EtfEvidence::TaxInstrument,
            fund_name: None,
        };
        let crypto = checklist_for(
            AssetClass::Crypto,
            Market::B3,
            TaxInstrument::Etf,
            Some(id.clone()),
            Some(Choice::Class),
            true,
        );
        assert_eq!(
            crypto.checklists(),
            vec![Checklist::EtfCore, Checklist::EtfCrypto]
        );
        assert!(!choice_allowed(AssetClass::Crypto, Choice::Class));
        assert!(choice_allowed(AssetClass::BrReits, Choice::Class));
        // Cripto que não é ETF segue sem questionário.
        let coin = checklist_for(
            AssetClass::Crypto,
            Market::Crypto,
            TaxInstrument::Crypto,
            None,
            None,
            false,
        );
        assert_eq!(coin.questionnaire, None);
    }

    #[test]
    fn the_foreign_complement_depends_on_where_the_etf_trades() {
        let on_b3 = Questionnaire::Etf {
            kind: EtfType::Broad,
            venue: EtfVenue::B3,
            abroad: true,
        };
        assert_eq!(
            on_b3.checklists(),
            vec![
                Checklist::EtfCore,
                Checklist::EtfBroad,
                Checklist::EtfForeign,
                Checklist::EtfFeeder
            ]
        );
        let direct = Questionnaire::Etf {
            kind: EtfType::Broad,
            venue: EtfVenue::Us,
            abroad: true,
        };
        assert_eq!(
            direct.checklists(),
            vec![
                Checklist::EtfCore,
                Checklist::EtfBroad,
                Checklist::EtfForeign
            ]
        );
        // O ETF declarado pela pessoa num papel dos EUA ganha o de ETF dos EUA.
        let declared = checklist_for(
            AssetClass::IntlStocks,
            Market::Us,
            TaxInstrument::Unsupported,
            None,
            Some(Choice::Etf(EtfType::Sector)),
            false,
        );
        assert_eq!(
            declared.questionnaire,
            Some(Questionnaire::Etf {
                kind: EtfType::Sector,
                venue: EtfVenue::Us,
                abroad: true,
            })
        );
    }

    #[test]
    fn not_an_etf_keeps_the_class_questionnaire() {
        for class in AssetClass::ALL {
            let r = checklist_for(
                class,
                class.native_market(),
                TaxInstrument::Stock,
                None,
                None,
                true,
            );
            assert_eq!(r.questionnaire, class_questionnaire(class));
            assert_eq!(r.why, Why::Class);
        }
    }

    #[test]
    fn choices_round_trip_and_unknown_codes_mean_the_default() {
        for kind in EtfType::ALL {
            assert_eq!(Choice::parse(kind.code()), Some(Choice::Etf(kind)));
        }
        assert_eq!(Choice::parse("stocks"), Some(Choice::Class));
        assert_eq!(Choice::parse("real_estate"), Some(Choice::Class));
        assert_eq!(Choice::parse("fund_active"), None);
        assert_eq!(Choice::Class.code(AssetClass::BrReits), "real_estate");
        assert_eq!(Choice::Class.code(AssetClass::BrStocks), "stocks");
    }

    #[test]
    fn an_etf_outside_any_portfolio_gets_the_class_the_registration_would_suggest() {
        let listing = |fixed_income: bool, crypto: bool, name: &str| B3EtfListing {
            fixed_income,
            crypto,
            fund_name: name.into(),
        };
        let class = |l: &B3EtfListing| suggested_etf_class(l, false);
        assert_eq!(
            class(&listing(true, false, "FICTICIO IMA-B FUNDO DE INDICE")),
            Ok(AssetClass::FixedIncome)
        );
        assert_eq!(
            class(&listing(false, true, "FICTICIO BITCOIN FUNDO DE ÍNDICE")),
            Ok(AssetClass::Crypto)
        );
        for name in [
            "FICTICIO S&P 500 FUNDO DE INDICE",
            "FICTICIO NASDAQ-100 FUNDO DE INDICE",
            "FICTICIO MSCI WORLD FUNDO DE ÍNDICE",
            "FICTICIO ACOES EUA FUNDO DE INDICE",
            "FICTICIO CHINA FUNDO DE INDICE",
        ] {
            assert_eq!(
                class(&listing(false, false, name)),
                Ok(AssetClass::IntlStocks),
                "{name}"
            );
        }
        for name in [
            "FICTICIO IBOVESPA FUNDO DE INDICE",
            "FICTICIO SMALL CAP FUNDO DE INDICE",
            "FICTICIO DIVIDENDOS FUNDO DE ÍNDICE",
            // "us" só como palavra inteira: "BRUS", "plus" não contam.
            "FICTICIO BRUS PLUS FUNDO DE INDICE",
        ] {
            assert_eq!(
                class(&listing(false, false, name)),
                Ok(AssetClass::BrStocks),
                "{name}"
            );
        }
        // O alimentador compra o ETF de fora mesmo sem o nome dizer.
        assert_eq!(
            suggested_etf_class(&listing(false, false, "FICTICIO FUNDO DE INDICE"), true),
            Ok(AssetClass::IntlStocks)
        );
        // Renda fixa e cripto vencem o alimentador.
        assert_eq!(
            suggested_etf_class(&listing(false, true, "FICTICIO NASDAQ CRIPTO"), true),
            Ok(AssetClass::Crypto)
        );
    }

    #[test]
    fn b3_fund_issuers_are_four_characters_and_11() {
        assert_eq!(b3_fund_issuer("BOVA11"), Some("BOVA"));
        assert_eq!(b3_fund_issuer("BOVA3"), None);
        assert_eq!(b3_fund_issuer("AAPL34"), None);
    }

    #[test]
    fn the_class_share_is_the_weight_over_the_sum() {
        assert_eq!(class_share(5, 5), Some(Decimal::new(5, 1)));
        assert_eq!(class_share(0, 0), None);
    }
}

#[cfg(test)]
mod brazil_wins {
    use super::*;
    use crate::domain::etf_metrics::index_key;

    /// Conferência C-3: nomes da lista pública de ETFs da B3 (consultada em
    /// 06/12/2026). Provedor de fora com índice do Brasil é Ações Nacionais;
    /// índice de fora continua Ações Internacionais.
    fn class(name: &str) -> Result<AssetClass, OffClass> {
        suggested_etf_class(
            &B3EtfListing {
                fixed_income: false,
                crypto: false,
                fund_name: name.to_owned(),
            },
            false,
        )
    }

    #[test]
    fn a_brazilian_index_from_a_foreign_provider_stays_in_brazilian_stocks() {
        for name in [
            "BTG PACTUAL ESG FUNDO DE ÍNDICE S&P/B3 BRAZIL ESG",
            "BB ETF S&P DIVIDENDOS BRASIL FUNDO DE ÍNDICE RESPONSABILIDADE LIMITADA",
            "BTG PACTUAL MSCI BRAZIL 25/50 FUNDO DE ÍNDICE",
            "BTG PACTUAL S&P/B3 INGENIUS FUNDO DE ÍNDICE",
            "BUENA VISTA NASDAQ NOVO BRAZIL TOTAL RETURN FUNDO DE ÍNDICE DE RESPONSABILIDADE LIMITADA",
            "INVESTO MARKETVECTOR BRAZIL GLOBAL EXPOSURE ETF CLASSE DE ÍNDICE - RESPONSABILIDADE LIMITADA",
            "ISHARES BM&FBOVESPA SMALL CAP CLASSE DE  ÍNDICE - RESPONSABILIDADE LIMITADA",
            "BTG PACTUAL B3 IBOVESPA FUNDO DE ÍNDICE",
            // Ações de empresas de commodities e do agro do Brasil são ação.
            "BTG PACTUAL TEVA AÇÕES COMMODITIES BRASIL FUNDO DE ÍNDICE",
            "BB ETF IAGRO-FFS B3 FUNDO DE ÍNDICE RESPONSABILIDADE LIMITADA",
            "ISHARES INDICE CARBONO EFICIENTE (ICO2)  BRASIL IS CLASSE DE ÍNDICE - RESPONSABILIDADE LIMITADA",
        ] {
            assert_eq!(class(name), Ok(AssetClass::BrStocks), "{name}");
        }
        for name in [
            "BTG PACTUAL S&P 500 FUNDO DE ÍNDICE",
            "B-INDEX ETF S&P 500 BRL FUNDO DE ÍNDICE - RESPONSABILIDADE LIMITADA",
            "INVESTO ETF MSCI US TECHNOLOGY CLASSE DE ÍNDICE - INVESTIMENTO NO EXTERIOR - RESP LIMITADA",
            "INVESTO ETF S&P SMALLCAP 600 VALUE CLASSE DE ÍNDICE - RESPONSABILIDADE LIMITADA",
            "IT NOW ETF CONNECT E FUND MSCI CHINA  A50 FUNDO DE ÍNDICE RESPONSABILIDADE LIMITADA",
            "NU FTSE GLOBAL ALL CAP BRL HEDGE CLASSE DE ÍNDICE -  RESPONSABILIDADE LIMITADA",
            "INVESTO MSCI US REAL ESTATE ETF CLASSE DE ÍNDICE - IE - RESPONSABILIDADE LIMITADA",
        ] {
            assert_eq!(class(name), Ok(AssetClass::IntlStocks), "{name}");
        }
    }

    /// Defeito de 06/12/2026: GOLB11 e GOLX11 apareciam como Ações Nacionais
    /// (o "B3" do nome vencia). Ouro, prata, futuro de boi ou milho e dólar não
    /// são ação: ficam fora de toda classe, com o motivo. Nomes da lista
    /// pública de ETFs da B3 (consultada em 06/12/2026).
    #[test]
    fn gold_commodity_and_currency_etfs_fit_no_class() {
        for name in [
            // GOLB11 e GOLX11: futuro de ouro e ouro da B3.
            "BTG PACTUAL FUTURO DE OURO B3 FUNDO DE ÍNDICE",
            "TREND ETF B3 OURO CLASSE DE ÍNDICE - RESPONSABILIDADE LIMITADA",
            // Ouro de Londres com "exterior" no nome: nem Ações Internacionais.
            "TREND ETF LBMA OURO CLASSE DE ÍNDICE INVESTIMENTO NO EXTERIOR - RESPONSABILIDADE LIMITADA",
            "B-INDEX ETF OURO BRL B3 FUNDO DE ÍNDICE - RESPONSABILIDADE LIMITADA",
            "CLASSE A DA INVESTO ETF SOLACTIVE GOLD SPOT INDEX DE FUNDO DE ÍNDICE  RESPONSABILIDADE LIMITADA",
            "IT NOW GOLD BRL FUNDO DE ÍNDICE RESPONSABILIDADE LIMITADA",
            "GALAPAGOS OURO FÍSICO DEX FUNDO DE ÍNDICE",
            "BUENA VISTA NEOS GOLD HIGH INCOME INDEX FUNDO DE ÍNDICE DE RESPONSABILIDADE LIMITADA",
            "GALAPAGOS PRATA FÍSICA DEX FUNDO DE ÍNDICE",
            "TREND ETF LBMA PRATA CLASSE DE ÍNDICE - RESPONSABILIDADE LIMITADA",
        ] {
            assert_eq!(class(name), Err(OffClass::PreciousMetal), "{name}");
        }
        for name in [
            "BB ETF ÍNDICE FUTURO DE BOI GORDO B3 FUNDO DE ÍNDICE RESPONSABILIDADE LIMITADA",
            "BB ETF ÍNDICE FUTURO DE MILHO B3 FUNDO DE ÍNDICE RESPONSABILIDADE LIMITADA",
        ] {
            assert_eq!(class(name), Err(OffClass::Commodity), "{name}");
        }
        for name in [
            "BB ETF ÍNDICE FUTURO DE DOLAR S&P/B3 FUNDO DE ÍNDICE RESPONSABILIDADE LIMITADA",
            "BTG PACTUAL REFERENCE S&P/B3 CAMBIAL FUNDO DE ÍNDICE",
            "TREND ETF S&P / B3 DOLAR CLASSE DE ÍNDICE - RESPONSABILIDADE LIMITADA",
        ] {
            assert_eq!(class(name), Err(OffClass::Currency), "{name}");
        }
        // O questionário segue o da classe pelo nome (o ETF de ouro é setorial).
        assert_eq!(
            listed_etf_class(
                &B3EtfListing {
                    fixed_income: false,
                    crypto: false,
                    fund_name: "BTG PACTUAL FUTURO DE OURO B3 FUNDO DE ÍNDICE".into(),
                },
                false
            ),
            AssetClass::BrStocks
        );
        // "Tesouro" não é ouro: palavra inteira.
        assert_eq!(off_class("FICTICIO TESOURO PREFIXADO"), None);
    }

    /// HASH11 e QBTC11 (lista ETF-CRIPTO) são Criptomoedas, nunca Ações
    /// Nacionais, mesmo com "exterior", "Nasdaq" ou ouro no nome; e o ETF de
    /// renda variável com bitcoin no nome também.
    #[test]
    fn crypto_etfs_are_crypto_never_brazilian_stocks() {
        let listed = |crypto: bool, name: &str| {
            suggested_etf_class(
                &B3EtfListing {
                    fixed_income: false,
                    crypto,
                    fund_name: name.to_owned(),
                },
                true,
            )
        };
        for name in [
            "HASHDEX NASDAQ CME CRYPTO INDEX FUNDO DE ÍNDICE - RESPONSABILIDADE LIMITADA",
            "QR CME CF BITCOIN REFERENCE RATE FUNDO DE ÍNDICE - INVESTIMENTO NO EXTERIOR",
            "BUENA VISTA HASHDEX GOLD & BITCOIN FUNDO DE ÍNDICE - RESPONSABILIDADE LIMITADA",
            "QR CME CF SOLANA DOLLAR REFERENCE RATE FUNDO DE ÍNDICE RESPONSABILIDADE LIMITADA",
        ] {
            assert_eq!(listed(true, name), Ok(AssetClass::Crypto), "{name}");
            // Mesmo se a lista viesse sem o tipo: o nome diz cripto.
            assert_eq!(listed(false, name), Ok(AssetClass::Crypto), "{name}");
        }
        assert_eq!(
            class("BUENA VISTA NEOS BITCOIN HIGH INCOME INDEX FUNDO DE ÍNDICE - RESPONSABILIDADE LIMITADA"),
            Ok(AssetClass::Crypto)
        );
    }

    /// Conferência C-10: small cap de fora não é o SMLL da B3; o da B3 é.
    #[test]
    fn a_foreign_small_cap_is_not_the_b3_small_cap_index() {
        assert_eq!(
            index_key("INVESTO ETF MSCI US SMALL CAP CLASSE DE ÍNDICE"),
            None
        );
        assert_eq!(
            index_key("ISHARES BM&FBOVESPA SMALL CAP CLASSE DE  ÍNDICE").map(|k| k.code),
            Some("SMLL")
        );
        assert_eq!(
            index_key("BTG PACTUAL SMLL B3 FUNDO DE ÍNDICE").map(|k| k.code),
            Some("SMLL")
        );
        assert_eq!(
            index_key("BTG PACTUAL S&P 500 FUNDO DE ÍNDICE").map(|k| k.code),
            Some("SP500")
        );
    }
}
