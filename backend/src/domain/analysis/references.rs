//! Referências de preço públicas: **Bazin** e **Graham**. São fórmulas
//! conhecidas e abertas, mostradas como referência — não são preço justo, nem
//! alvo, nem recomendação de compra. O Prumo não diz "oportunidade".
//!
//! - **Bazin**: a média anual dos dividendos por cota (até 5 anos de histórico)
//!   dividida pelo rendimento-alvo da pessoa (padrão 6%). É o preço em que a
//!   cota pagaria o rendimento-alvo se repetisse a média.
//! - **Graham**: `√(22,5 × LPA × VPA)`. Precisa do lucro (LPA) e do patrimônio
//!   (VPA) por ação, que vêm dos fundamentos da CVM; sem eles, fica de fora. A
//!   **unit** não tem Graham ([`graham_reference`]): o preço dela é de uma cesta
//!   de ações.
//! - **Pelas duas** ([`combined_ceiling`]): o menor dos dois (na unit, o Bazin).
//!
//! Valem para ações e units. Os FIIs têm as próprias referências (valor
//! patrimonial e rendimento contra o juro de mercado), em
//! [`super::fund_references`].

use rust_decimal::{Decimal, MathematicalOps};
use serde::Serialize;
use time::Date;

use crate::domain::allocation::round_cents;
use crate::domain::fundamentals::{AssetFundamentals, CompanyMetrics};
use crate::domain::income::DividendPoint;
use crate::domain::market::Kind;
use crate::domain::performance::months_before;

/// Rendimento-alvo de fábrica do Bazin, em percentual.
pub const DEFAULT_BAZIN_YIELD: Decimal = Decimal::from_parts(6, 0, 0, false, 0);
/// O dos papéis dos EUA (dividendo bruto em dólar), em percentual: o juro de
/// lá é outro, e 6% deixaria quase toda ação americana sem referência útil.
pub const DEFAULT_BAZIN_YIELD_US: Decimal = Decimal::from_parts(3, 0, 0, false, 0);
/// Quantos anos de dividendo entram, no máximo.
pub const MAX_YEARS: u32 = 5;
const HUNDRED: Decimal = Decimal::ONE_HUNDRED;
/// A constante de Graham: 15 (P/L máximo) × 1,5 (P/VP máximo).
const GRAHAM_FACTOR: Decimal = Decimal::from_parts(225, 0, 0, false, 1);

/// Confere o rendimento-alvo que a pessoa mandou (percentual de 0 a 100,
/// exclusive o zero, até duas casas). A mensagem vai sem acento.
pub fn validate_bazin_yield(value: Decimal) -> Result<Decimal, String> {
    if value > Decimal::ZERO && value <= HUNDRED && value.normalize().scale() <= 2 {
        Ok(value.normalize())
    } else {
        Err("O rendimento-alvo precisa ser um percentual maior que 0 e ate 100, com ate duas casas."
            .to_owned())
    }
}

/// O teto de Bazin de um papel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bazin {
    /// Dividendo anual médio por cota, em reais.
    pub annual_average: Decimal,
    /// Quantos anos de 12 meses entraram na média (1 a 5).
    pub years: u32,
    /// `média ÷ rendimento-alvo`, em reais por cota.
    pub price: Decimal,
}

/// Uma janela de 12 meses do Bazin: de `from` (exclusive) a `to` (inclusive),
/// pela data ex.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BazinWindow {
    pub from: Date,
    pub to: Date,
    /// O dividendo por cota da janela; `None` quando a janela **não entra** na
    /// média (o papel ainda nem existia, ou o histórico não chega até ela).
    pub amount: Option<Decimal>,
}

/// As [`MAX_YEARS`] janelas de 12 meses que terminam hoje, hoje − 12 meses, e
/// assim por diante, da mais nova para a mais velha. A janela de agora entra
/// sempre; as mais velhas só entram **inteiras**, isto é, se o primeiro
/// dividendo conhecido é de antes do início delas — uma janela em que o papel
/// ainda nem existia (ou o histórico não chega) não vira "zero dividendo". Sem
/// nenhum dividendo, nenhuma entra.
pub fn bazin_windows(points: &[DividendPoint], today: Date) -> Vec<BazinWindow> {
    let first = points.iter().map(|p| p.ex_date).min();
    (0..MAX_YEARS)
        .map(|back| {
            let to = months_before(today, 12 * back);
            let from = months_before(today, 12 * (back + 1));
            let enters = first.is_some_and(|first| back == 0 || first <= from);
            let amount = enters.then(|| {
                points
                    .iter()
                    .filter(|p| p.ex_date > from && p.ex_date <= to)
                    .map(|p| p.amount)
                    .sum::<Decimal>()
            });
            BazinWindow { from, to, amount }
        })
        .collect()
}

/// O Bazin de um papel pelo histórico de dividendos por cota (já em reais):
/// a média das janelas que entram ([`bazin_windows`]) dividida pelo
/// rendimento-alvo. `None` sem nenhum dividendo, ou com média zero.
pub fn bazin(points: &[DividendPoint], today: Date, target_yield: Decimal) -> Option<Bazin> {
    if target_yield <= Decimal::ZERO {
        return None;
    }
    let mut total = Decimal::ZERO;
    let mut years = 0u32;
    // As janelas que entram são as primeiras: depois da primeira que fica de
    // fora, nenhuma mais velha entra.
    for amount in bazin_windows(points, today)
        .into_iter()
        .map_while(|w| w.amount)
    {
        total += amount;
        years += 1;
    }
    if years == 0 {
        return None;
    }
    let annual_average = total / Decimal::from(years);
    (annual_average > Decimal::ZERO).then(|| Bazin {
        annual_average: annual_average.round_dp(8),
        years,
        price: round_cents(annual_average * HUNDRED / target_yield),
    })
}

/// O número de Graham: `√(22,5 × LPA × VPA)`, em reais por ação. `None` com
/// lucro ou patrimônio por ação zero ou negativo (a raiz não existe).
pub fn graham(earnings_per_share: Decimal, book_value_per_share: Decimal) -> Option<Decimal> {
    if earnings_per_share <= Decimal::ZERO || book_value_per_share <= Decimal::ZERO {
        return None;
    }
    let product = GRAHAM_FACTOR
        .checked_mul(earnings_per_share)?
        .checked_mul(book_value_per_share)?;
    product.sqrt().map(round_cents)
}

/// Lucro e patrimônio por ação (reais) de uma companhia, quando a B3 informou
/// as ações e os dois números existem. É o que o Graham pede.
pub fn company_per_share(metrics: &CompanyMetrics) -> Option<(Decimal, Decimal)> {
    metrics
        .earnings_per_share
        .value()
        .zip(metrics.book_value_per_share.value())
}

/// Por que uma referência de preço (ou o teto que segue um método) está sem
/// valor. O código vai na API; o texto que a pessoa lê é da tela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceGap {
    /// Sem provento por cota no período (nunca buscado, ou não pagou).
    NoDividends,
    /// Sem os dados da CVM de que a conta precisa (lucro e patrimônio por
    /// ação, ou o valor patrimonial da cota).
    NoFundamentals,
    /// Lucro por ação zero ou negativo: a raiz do Graham não existe.
    Loss,
    /// Patrimônio por ação (ou por cota) zero ou negativo.
    NegativeEquity,
    /// O tipo do FII (tijolo, papel, híbrido, fundo de fundos) não é conhecido.
    UnknownFundType,
    /// FII híbrido sem a composição da carteira, que pondera o alvo.
    NoComposition,
    /// Falta a taxa de mercado do alvo (juro real do Tesouro ou CDI de 12 meses).
    NoMarketRate,
    /// O alvo de rendimento saiu zero ou negativo (juro real negativo sem
    /// prêmio): não há preço que o pague.
    NonPositiveTarget,
    /// "Pelas duas" sem nenhuma das duas.
    NoReference,
    /// O histórico de dividendos do papel ainda não foi lido (a rodada do
    /// universo lê aos poucos); `NoDividends` é "lido, e sem pagamento".
    DividendsPending,
    /// Os balanços (ou o informe do FII) ainda não foram lidos.
    FundamentalsPending,
    /// Graham de uma unit: o preço é de uma cesta de ações e o LPA é por ação
    /// ([`graham_reference`], a regra de todo o app).
    Unit,
    /// Graham de um REIT: o lucro contábil do REIT não mede o que ele paga.
    NotForReit,
    /// Emissor estrangeiro nos EUA (20-F/40-F, ou balanço em outra moeda).
    ForeignIssuer,
    /// Mais de uma classe de ação listada: o "por ação" não fecha.
    ShareClasses,
}

impl ReferenceGap {
    pub fn as_str(self) -> &'static str {
        match self {
            ReferenceGap::NoDividends => "no_dividends",
            ReferenceGap::NoFundamentals => "no_fundamentals",
            ReferenceGap::Loss => "loss",
            ReferenceGap::NegativeEquity => "negative_equity",
            ReferenceGap::UnknownFundType => "unknown_fund_type",
            ReferenceGap::NoComposition => "no_composition",
            ReferenceGap::NoMarketRate => "no_market_rate",
            ReferenceGap::NonPositiveTarget => "non_positive_target",
            ReferenceGap::NoReference => "no_reference",
            ReferenceGap::DividendsPending => "dividends_pending",
            ReferenceGap::FundamentalsPending => "fundamentals_pending",
            ReferenceGap::Unit => "unit",
            ReferenceGap::NotForReit => "not_for_reit",
            ReferenceGap::ForeignIssuer => "foreign_issuer",
            ReferenceGap::ShareClasses => "share_classes",
        }
    }
}

/// As duas referências de preço de uma ação, cada uma com o valor ou o motivo
/// de não haver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriceReferences {
    pub bazin: Result<Bazin, ReferenceGap>,
    pub graham: Result<Decimal, ReferenceGap>,
}

impl PriceReferences {
    /// Se a ação tem ao menos uma das duas.
    pub fn any(&self) -> bool {
        self.bazin.is_ok() || self.graham.is_ok()
    }

    /// "Pelas duas" ([`combined_ceiling`]): o menor dos dois valores, ou o que
    /// existir.
    pub fn combined(&self) -> Result<Decimal, ReferenceGap> {
        combined_ceiling(self.bazin.ok().map(|b| b.price), self.graham.ok())
            .ok_or(ReferenceGap::NoReference)
    }
}

/// O Graham de um papel da B3 pelo tipo dele e pelos fundamentos, ou o motivo
/// de não haver. É a **regra única** do Graham na B3: a Análise, o teto que
/// segue o método, o aviso do aporte e a página do ativo passam por aqui (via
/// [`price_references`]).
///
/// - **Unit** ([`Kind::Unit`], o tipo da tabela do rastreador, que sai do ISIN
///   `CDA` da COTAHIST): não tem Graham ([`ReferenceGap::Unit`]), com ou sem
///   balanço. O preço da unit é o de uma cesta de ações (1 ON e 2 PN, por
///   exemplo) e o LPA e o VPA são por ação: a raiz sairia por ação e seria
///   comparada com o preço da cesta. "Pelas duas" fica só com o Bazin, e o teto
///   pelo Graham fica sem valor, com o motivo.
/// - Ação, ou papel fora da tabela (`None`, tipo desconhecido): sem
///   fundamentos de companhia (ou sem as ações, que dão o "por ação"), lucro
///   não positivo ou patrimônio não positivo dizem o motivo.
pub fn graham_reference(
    kind: Option<Kind>,
    fundamentals: Option<&AssetFundamentals>,
) -> Result<Decimal, ReferenceGap> {
    if kind == Some(Kind::Unit) {
        return Err(ReferenceGap::Unit);
    }
    let Some(AssetFundamentals::Company(metrics)) = fundamentals else {
        return Err(ReferenceGap::NoFundamentals);
    };
    graham_of(
        metrics.earnings_per_share.value(),
        metrics.book_value_per_share.value(),
    )
}

/// O Graham pelas entradas (LPA e VPA), ou o motivo: sem alguma delas, lucro
/// não positivo ou patrimônio não positivo. A B3 e os EUA usam esta conta.
pub fn graham_of(
    earnings_per_share: Option<Decimal>,
    book_value_per_share: Option<Decimal>,
) -> Result<Decimal, ReferenceGap> {
    let (Some(earnings), Some(book)) = (earnings_per_share, book_value_per_share) else {
        return Err(ReferenceGap::NoFundamentals);
    };
    if earnings <= Decimal::ZERO {
        return Err(ReferenceGap::Loss);
    }
    if book <= Decimal::ZERO {
        return Err(ReferenceGap::NegativeEquity);
    }
    graham(earnings, book).ok_or(ReferenceGap::NoFundamentals)
}

/// As referências de uma ação (ou unit) da B3 a partir do que já está
/// guardado: o histórico de dividendos por cota (em reais; `None` se nunca foi
/// buscado), os fundamentos e o tipo do papel na tabela do rastreador (`None`
/// fora dela). A Análise, o aviso do aporte, o teto que segue o método e a
/// página do ativo chamam esta mesma conta.
pub fn price_references(
    dividends: Option<&[DividendPoint]>,
    fundamentals: Option<&AssetFundamentals>,
    kind: Option<Kind>,
    today: Date,
    target_yield: Decimal,
) -> PriceReferences {
    let bazin = dividends
        .and_then(|points| bazin(points, today, target_yield))
        .ok_or(ReferenceGap::NoDividends);
    PriceReferences {
        bazin,
        graham: graham_reference(kind, fundamentals),
    }
}

/// O teto pelas duas referências: o **menor** dos valores que existem. Abaixo
/// dele, o preço passa nos dois critérios (dividendos e lucro com patrimônio);
/// a média deixaria passar um preço acima de um deles. Com uma só, é ela. A
/// mesma regra vale para o VP e o Rendimento dos FIIs.
pub fn combined_ceiling(bazin: Option<Decimal>, graham: Option<Decimal>) -> Option<Decimal> {
    match (bazin, graham) {
        (Some(bazin), Some(graham)) => Some(bazin.min(graham)),
        (one, other) => one.or(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::fundamentals::{Figure, Gap, Template, Unsupported, YearCount};
    use proptest::prelude::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    const TODAY: Date = date!(2026 - 11 - 25);

    fn january_15(year: i32) -> Date {
        Date::from_calendar_date(year, time::Month::January, 15).unwrap()
    }

    fn point(day: Date, amount: Decimal) -> DividendPoint {
        DividendPoint {
            ex_date: day,
            amount,
        }
    }

    #[test]
    fn bazin_is_the_average_dividend_over_the_target_yield() {
        // Três anos completos: 1,20; 0,90 e 0,60 por cota => média 0,90.
        let points = [
            point(date!(2026 - 03 - 10), dec!(1.20)),
            point(date!(2025 - 03 - 10), dec!(0.90)),
            point(date!(2024 - 03 - 10), dec!(0.60)),
            // O primeiro dividendo conhecido é de antes do início da 3ª janela.
            point(date!(2023 - 01 - 10), dec!(0.10)),
        ];
        let bazin = bazin(&points, TODAY, dec!(6)).unwrap();
        // A janela de 2022 a 2023 não entra: o primeiro dividendo conhecido
        // (10/01/2023) é depois do início dela.
        assert_eq!(bazin.years, 3);
        assert_eq!(bazin.annual_average, dec!(0.9));
        assert_eq!(bazin.price, dec!(15));
    }

    #[test]
    fn a_new_payer_uses_only_the_trailing_year() {
        let points = [
            point(date!(2026 - 08 - 10), dec!(0.30)),
            point(date!(2026 - 02 - 10), dec!(0.30)),
        ];
        let bazin = bazin(&points, TODAY, dec!(6)).unwrap();
        assert_eq!(bazin.years, 1);
        assert_eq!(bazin.price, dec!(10));
    }

    #[test]
    fn no_dividends_means_no_reference() {
        assert_eq!(bazin(&[], TODAY, dec!(6)), None);
        // Dividendo só do futuro (ex depois de hoje): média zero.
        assert_eq!(
            bazin(&[point(date!(2026 - 12 - 01), dec!(1))], TODAY, dec!(6)),
            None
        );
        assert_eq!(bazin(&[point(TODAY, dec!(1))], TODAY, Decimal::ZERO), None);
    }

    #[test]
    fn the_history_is_capped_at_five_years() {
        // Um dividendo de 1 por ano, de 2018 a 2026: só 5 janelas entram.
        let points: Vec<DividendPoint> = (2018..=2026)
            .map(|y| point(january_15(y), dec!(1)))
            .collect();
        let bazin = bazin(&points, TODAY, dec!(10)).unwrap();
        assert_eq!(bazin.years, 5);
        assert_eq!(bazin.annual_average, dec!(1));
        assert_eq!(bazin.price, dec!(10));
    }

    #[test]
    fn the_combined_ceiling_is_the_lower_of_the_two() {
        assert_eq!(
            combined_ceiling(Some(dec!(18.69)), Some(dec!(77.77))),
            Some(dec!(18.69))
        );
        assert_eq!(
            combined_ceiling(Some(dec!(17.36)), Some(dec!(16.89))),
            Some(dec!(16.89))
        );
        // Com uma só referência, o teto é ela.
        assert_eq!(combined_ceiling(Some(dec!(40)), None), Some(dec!(40)));
        assert_eq!(combined_ceiling(None, Some(dec!(20.12))), Some(dec!(20.12)));
        assert_eq!(combined_ceiling(None, None), None);
    }

    #[test]
    fn graham_is_the_root_of_22_5_eps_bvps() {
        // 22,5 × 4 × 10 = 900 => 30.
        assert_eq!(graham(dec!(4), dec!(10)), Some(dec!(30)));
        assert_eq!(graham(dec!(0), dec!(10)), None);
        assert_eq!(graham(dec!(-1), dec!(10)), None);
        assert_eq!(graham(dec!(4), dec!(-10)), None);
    }

    fn company(
        earnings_per_share: Option<Decimal>,
        book_value_per_share: Option<Decimal>,
    ) -> AssetFundamentals {
        let figure = |value: Option<Decimal>| {
            value.map_or_else(|| Figure::missing(Gap::NoShares), Figure::known)
        };
        AssetFundamentals::Company(Box::new(CompanyMetrics {
            cvm_code: 1,
            name: "EMPRESA FICTICIA".to_owned(),
            template: Template::Commercial,
            holding: false,
            judicial_recovery: None,
            issuer_status: None,
            registration_status: None,
            years: Vec::new(),
            trailing: None,
            profitable_years: YearCount {
                positive: 0,
                known: 0,
                window: 0,
                gap: None,
            },
            positive_operating_cash_years: YearCount {
                positive: 0,
                known: 0,
                window: 0,
                gap: None,
            },
            revenue_cagr: Figure::missing(Gap::NoFiling),
            earnings_cagr: Figure::missing(Gap::NoFiling),
            latest_filing: None,
            shares: None,
            earnings_per_share: figure(earnings_per_share),
            book_value_per_share: figure(book_value_per_share),
            synced_at: None,
        }))
    }

    #[test]
    fn price_references_join_the_dividends_and_the_fundamentals() {
        let points = [
            point(date!(2026 - 08 - 10), dec!(0.30)),
            point(date!(2026 - 02 - 10), dec!(0.30)),
        ];
        // Bazin 0,60 ÷ 6% = 10; Graham √(22,5 × 4 × 10) = 30.
        let both = price_references(
            Some(&points),
            Some(&company(Some(dec!(4)), Some(dec!(10)))),
            Some(Kind::Stock),
            TODAY,
            dec!(6),
        );
        assert_eq!(both.bazin.map(|b| b.price), Ok(dec!(10)));
        assert_eq!(both.graham, Ok(dec!(30)));
        assert_eq!(both.combined(), Ok(dec!(10)));
        assert!(both.any());
        // A mesma conta que as funções soltas: nada de segunda fórmula.
        assert_eq!(both.bazin.ok(), bazin(&points, TODAY, dec!(6)));
        assert_eq!(both.graham.ok(), graham(dec!(4), dec!(10)));
        // Só o Bazin: sem fundamentos, ou fundamentos sem lucro e patrimônio.
        for fundamentals in [None, Some(company(None, Some(dec!(10))))] {
            let only = price_references(Some(&points), fundamentals.as_ref(), None, TODAY, dec!(6));
            assert_eq!(only.graham, Err(ReferenceGap::NoFundamentals));
            assert_eq!(only.bazin.map(|b| b.price), Ok(dec!(10)));
            assert_eq!(only.combined(), Ok(dec!(10)));
        }
        // Só o Graham: dividendo nunca buscado ou sem pagamento.
        for dividends in [None, Some(&[][..])] {
            let only = price_references(
                dividends,
                Some(&company(Some(dec!(4)), Some(dec!(10)))),
                None,
                TODAY,
                dec!(6),
            );
            assert_eq!(only.bazin, Err(ReferenceGap::NoDividends));
            assert_eq!(only.graham, Ok(dec!(30)));
            assert_eq!(only.combined(), Ok(dec!(30)));
        }
    }

    #[test]
    fn a_unit_has_no_graham_and_the_combined_is_the_bazin() {
        let points = [
            point(date!(2026 - 08 - 10), dec!(0.30)),
            point(date!(2026 - 02 - 10), dec!(0.30)),
        ];
        let forte = company(Some(dec!(4)), Some(dec!(10)));
        // A unit tem o balanço da companhia (LPA 4, VPA 10), mas o preço dela
        // é de uma cesta: nada de Graham, com o motivo, e "pelas duas" é o
        // Bazin (0,60 ÷ 6% = 10).
        let unit = price_references(
            Some(&points),
            Some(&forte),
            Some(Kind::Unit),
            TODAY,
            dec!(6),
        );
        assert_eq!(unit.graham, Err(ReferenceGap::Unit));
        assert_eq!(unit.bazin.map(|b| b.price), Ok(dec!(10)));
        assert_eq!(unit.combined(), Ok(dec!(10)));
        // O motivo vale com ou sem balanço, e com prejuízo também.
        for fundamentals in [None, Some(company(Some(dec!(-1)), Some(dec!(10))))] {
            assert_eq!(
                graham_reference(Some(Kind::Unit), fundamentals.as_ref()),
                Err(ReferenceGap::Unit)
            );
        }
        // Sem Bazin, a unit fica sem nenhuma das duas.
        let bare = price_references(None, Some(&forte), Some(Kind::Unit), TODAY, dec!(6));
        assert_eq!(bare.combined(), Err(ReferenceGap::NoReference));
        assert!(!bare.any());
        // A mesma companhia pela ação (ou papel fora da tabela do rastreador)
        // tem o Graham de sempre.
        for kind in [Some(Kind::Stock), None] {
            assert_eq!(graham_reference(kind, Some(&forte)), Ok(dec!(30)));
        }
    }

    #[test]
    fn each_missing_reference_says_why() {
        let none = price_references(None, None, None, TODAY, dec!(6));
        assert_eq!(none.bazin, Err(ReferenceGap::NoDividends));
        assert_eq!(none.graham, Err(ReferenceGap::NoFundamentals));
        assert_eq!(none.combined(), Err(ReferenceGap::NoReference));
        assert!(!none.any());
        // Prejuízo (LPA negativo ou zero): a raiz não existe.
        for eps in [dec!(-1), dec!(0)] {
            let loss = company(Some(eps), Some(dec!(10)));
            assert_eq!(graham_reference(None, Some(&loss)), Err(ReferenceGap::Loss));
        }
        let negative = company(Some(dec!(2)), Some(dec!(-3)));
        assert_eq!(
            graham_reference(None, Some(&negative)),
            Err(ReferenceGap::NegativeEquity)
        );
        let unsupported = AssetFundamentals::Unsupported(Unsupported::NotListedOnB3);
        assert_eq!(
            graham_reference(None, Some(&unsupported)),
            Err(ReferenceGap::NoFundamentals)
        );
        for gap in [
            ReferenceGap::NoDividends,
            ReferenceGap::NoFundamentals,
            ReferenceGap::Loss,
            ReferenceGap::NegativeEquity,
            ReferenceGap::UnknownFundType,
            ReferenceGap::NoComposition,
            ReferenceGap::NoMarketRate,
            ReferenceGap::NonPositiveTarget,
            ReferenceGap::NoReference,
            ReferenceGap::DividendsPending,
            ReferenceGap::FundamentalsPending,
            ReferenceGap::Unit,
            ReferenceGap::NotForReit,
            ReferenceGap::ForeignIssuer,
            ReferenceGap::ShareClasses,
        ] {
            assert_eq!(
                serde_json::to_value(gap).unwrap(),
                serde_json::Value::String(gap.as_str().to_owned())
            );
        }
    }

    #[test]
    fn the_five_windows_say_which_entered_the_average() {
        // O primeiro dividendo conhecido é de 2024-01: entram a janela de agora
        // e a de 2024-11 a 2025-11 (que começa depois dele); a de 2023-11 a
        // 2024-11 começa antes dele e fica de fora, com as mais velhas.
        let points = [
            point(date!(2026 - 03 - 10), dec!(1.20)),
            point(date!(2025 - 03 - 10), dec!(0.90)),
            point(date!(2024 - 01 - 10), dec!(0.30)),
        ];
        let windows = bazin_windows(&points, TODAY);
        assert_eq!(windows.len(), 5);
        assert_eq!(windows[0].to, TODAY);
        assert_eq!(windows[0].from, date!(2025 - 11 - 25));
        assert_eq!(windows[4].from, date!(2021 - 11 - 25));
        let amounts: Vec<Option<Decimal>> = windows.iter().map(|w| w.amount).collect();
        assert_eq!(
            amounts,
            [Some(dec!(1.20)), Some(dec!(0.90)), None, None, None]
        );
        // O Bazin é a média das que entraram: (1,20 + 0,90) ÷ 2 ÷ 6%.
        let b = bazin(&points, TODAY, dec!(6)).unwrap();
        assert_eq!((b.years, b.annual_average), (2, dec!(1.05)));
        assert_eq!(b.price, dec!(17.50));
        // Sem dividendo nenhum: nenhuma janela entra, e não há Bazin.
        assert!(bazin_windows(&[], TODAY).iter().all(|w| w.amount.is_none()));
        assert_eq!(bazin(&[], TODAY, dec!(6)), None);
    }

    #[test]
    fn graham_of_the_inputs_says_why_not() {
        assert_eq!(graham_of(Some(dec!(4)), Some(dec!(25))), Ok(dec!(47.43)));
        assert_eq!(
            graham_of(None, Some(dec!(25))),
            Err(ReferenceGap::NoFundamentals)
        );
        assert_eq!(
            graham_of(Some(dec!(-1)), Some(dec!(25))),
            Err(ReferenceGap::Loss)
        );
        assert_eq!(
            graham_of(Some(dec!(1)), Some(dec!(-2))),
            Err(ReferenceGap::NegativeEquity)
        );
    }

    #[test]
    fn the_target_yield_is_validated() {
        assert_eq!(validate_bazin_yield(dec!(6.00)), Ok(dec!(6)));
        assert!(validate_bazin_yield(dec!(0)).is_err());
        assert!(validate_bazin_yield(dec!(100.01)).is_err());
        assert!(validate_bazin_yield(dec!(5.555)).is_err());
        assert_eq!(validate_bazin_yield(DEFAULT_BAZIN_YIELD), Ok(dec!(6)));
    }

    proptest! {
        /// Um rendimento-alvo maior dá um teto menor, e o teto nunca é negativo.
        #[test]
        fn a_higher_target_yield_lowers_the_price(
            cents in proptest::collection::vec(1i64..500, 1..12),
            low in 1u32..50,
            extra in 1u32..50,
        ) {
            let points: Vec<DividendPoint> = cents
                .iter()
                .enumerate()
                .map(|(i, c)| point(TODAY - time::Duration::days(30 * i64::try_from(i).unwrap() + 1), Decimal::new(*c, 2)))
                .collect();
            let cheap = bazin(&points, TODAY, Decimal::from(low)).unwrap();
            let dear = bazin(&points, TODAY, Decimal::from(low + extra)).unwrap();
            prop_assert!(cheap.price >= dear.price);
            prop_assert!(dear.price >= Decimal::ZERO);
            prop_assert!(cheap.years >= 1 && cheap.years <= MAX_YEARS);
        }

        /// Mais lucro por ação nunca baixa o número de Graham.
        #[test]
        fn the_combined_ceiling_never_passes_either_reference(
            bazin in proptest::option::of(1i64..1_000_000),
            graham in proptest::option::of(1i64..1_000_000),
        ) {
            let bazin = bazin.map(|c| Decimal::new(c, 2));
            let graham = graham.map(|c| Decimal::new(c, 2));
            let ceiling = combined_ceiling(bazin, graham);
            prop_assert_eq!(ceiling.is_some(), bazin.is_some() || graham.is_some());
            if let Some(ceiling) = ceiling {
                prop_assert!(bazin.is_none_or(|b| ceiling <= b));
                prop_assert!(graham.is_none_or(|g| ceiling <= g));
                prop_assert!(Some(ceiling) == bazin || Some(ceiling) == graham);
            }
        }

        #[test]
        fn graham_grows_with_earnings(eps in 1i64..10_000, bvps in 1i64..10_000, more in 1i64..1000) {
            let base = graham(Decimal::new(eps, 2), Decimal::new(bvps, 2)).unwrap();
            let bigger = graham(Decimal::new(eps + more, 2), Decimal::new(bvps, 2)).unwrap();
            prop_assert!(bigger >= base);
        }
    }
}
