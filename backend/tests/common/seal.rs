//! Um mercado fictício com os fatos do Selo Prumo já calculados: ações, units e
//! FIIs do Rastreador, para os testes da API, da tela e do assistente. Papéis,
//! setores e números inventados.

use std::collections::BTreeMap;

use prumo::domain::income::today_in_brazil;
use prumo::domain::seal::facts::{
    Classification, CompanyFacts, DebtExemption, Exercise, Figures, FundFacts, Governance,
    GovernanceLevel, Listed, PaperFacts, Reading, ShareType,
};
use prumo::domain::seal::tag_along::{FilesRead, TagAlongReadings};
use prumo::domain::seal::{NoSeal, SealKind};
use prumo::domain::stability::Stability;
use prumo::store::Store;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use sqlx::PgPool;
use time::macros::date;
use time::{Date, Duration, OffsetDateTime};

pub const ENERGY: &str = "Utilidade Pública|Energia Elétrica|Energia Elétrica";
pub const MINING: &str = "Materiais Básicos|Mineração|Minerais Metálicos";

pub fn today() -> Date {
    today_in_brazil(OffsetDateTime::now_utc())
}

/// Os dez exercícios que terminam no do ano passado: lucro em todos menos os
/// `losses` mais velhos, e a dívida sobre o EBITDA `leverage` no mais novo (1 nos
/// outros).
fn exercises(losses: i32, leverage: Decimal) -> Vec<Exercise> {
    let last = today().year() - 1;
    (last - 9..=last)
        .map(|year| Exercise {
            year,
            filed: true,
            net_income: Some(if year < last - 9 + losses {
                dec!(-50)
            } else {
                dec!(1000)
            }),
            net_debt: Some(dec!(500)),
            leverage: Some(if year == last { leverage } else { dec!(1) }),
            non_positive_ebitda: false,
        })
        .collect()
}

fn class(sector: &str, subsector: Option<&str>, segment: Option<&str>) -> Classification {
    Classification {
        sector: Some(sector.to_owned()),
        subsector: subsector.map(str::to_owned),
        segment: segment.map(str::to_owned),
    }
}

/// O setor, o subsetor e o segmento de uma chave (`setor|subsetor|segmento`).
fn class_of_key(key: &str) -> Classification {
    let mut parts = key.split('|');
    class(parts.next().unwrap(), parts.next(), parts.next())
}

fn company(
    segment: &str,
    (losses, leverage): (i32, Decimal),
    (level, share): (GovernanceLevel, ShareType),
) -> PaperFacts {
    PaperFacts {
        class: class_of_key(segment),
        reading: Reading::Sealed(Figures::Company(CompanyFacts {
            exercises: exercises(losses, leverage),
            debt_exemption: None,
            listed: Some(Listed {
                since: date!(1998 - 04 - 20),
                at_least: false,
            }),
            governance: Some(Governance {
                level,
                share,
                seen_on: today() - Duration::days(1),
            }),
            // Os arquivos da CVM lidos, sem linha da companhia.
            tag_along: TagAlongReadings {
                read: FilesRead {
                    declared: true,
                    reports: true,
                },
                ..TagAlongReadings::default()
            },
            stability: None,
        })),
    }
}

fn fund(segment: Option<&str>, vacancy: Decimal, properties: u32, debt: Decimal) -> PaperFacts {
    let recent = today() - Duration::days(40);
    PaperFacts {
        class: class("Tijolo", None, segment),
        reading: Reading::Sealed(Figures::Fund(FundFacts {
            vacancy_percent: Some(vacancy),
            vacancy_on: Some(recent),
            properties: Some(properties),
            properties_on: Some(recent),
            balance_on: Some(recent),
            net_assets: Some(dec!(1000000)),
            property_acquisition_debt: Some(debt),
            securitized_receivables_debt: Some(dec!(0)),
            other_payables: Some(dec!(0)),
            ..FundFacts::default()
        })),
    }
}

/// Os papéis e o que cada um é sem nenhuma nota da pessoa:
///
/// - `FORT3`: tudo atende, falta a nota (energia).
/// - `BETA3`: dívida 2,4 (atenção), falta a nota (energia).
/// - `GAMA4`: três prejuízos e dívida 5: não atende (mineração).
/// - `BANC3`: banco, dívida não se aplica, falta a nota.
/// - `DELT3`: sem companhia na CVM.
/// - `FAKE11` (logística) e `AAAA11` (sem segmento declarado): FIIs de tijolo.
/// - `PAPE11`: fundo de papel.
pub fn papers() -> BTreeMap<String, PaperFacts> {
    let common = (GovernanceLevel::NovoMercado, ShareType::Common);
    let mut bank = company(
        "Financeiro|Intermediários Financeiros|Bancos",
        (0, dec!(1)),
        common,
    );
    if let Reading::Sealed(Figures::Company(facts)) = &mut bank.reading {
        facts.debt_exemption = Some(DebtExemption::Financial);
    }
    [
        ("FORT3", company(ENERGY, (0, dec!(1)), common)),
        ("BETA3", company(ENERGY, (0, dec!(2.4)), common)),
        (
            "GAMA4",
            company(
                MINING,
                (3, dec!(5)),
                (GovernanceLevel::Level1, ShareType::Preferred),
            ),
        ),
        ("BANC3", bank),
        (
            "DELT3",
            PaperFacts::none(Some(SealKind::Company), NoSeal::NoData),
        ),
        ("FAKE11", fund(Some("Logística"), dec!(3), 12, dec!(100000))),
        ("AAAA11", fund(None, dec!(8), 6, dec!(0))),
        (
            "PAPE11",
            PaperFacts {
                class: class("Papel", None, Some("Títulos e Val. Mob.")),
                reading: Reading::None {
                    kind: Some(SealKind::Fund),
                    reason: NoSeal::PaperFund,
                },
            },
        ),
    ]
    .into_iter()
    .map(|(symbol, facts)| (symbol.to_owned(), facts))
    .collect()
}

/// A conta da nota calculada: o segmento (percentual de anos no prejuízo,
/// companhias, essencial) contra 20,208% da bolsa, e os anos da empresa no
/// prejuízo (os primeiros, desde 2010) e medidos.
fn stability(
    (loss_percent, companies, essential): (Decimal, u32, bool),
    (losses, measured_years): (i32, u32),
) -> Stability {
    Stability {
        segment_loss_percent: loss_percent,
        market_loss_percent: dec!(20.208245),
        segment_companies: companies,
        essential,
        loss_years: (2010..2010 + losses).collect(),
        measured_years,
        through_crises: measured_years >= 10,
        first_year: 2010,
        last_year: 2025,
    }
}

/// Os de [`papers`] com a nota calculada:
///
/// - `FORT3`: Estável, com o segmento essencial e nenhum ano no prejuízo.
/// - `BETA3`: Intermediário; o segmento é o mesmo, e o histórico desce um degrau.
/// - `GAMA4`: Instável, como o segmento; histórico curto.
/// - `BANC3`: Intermediário, como o segmento.
pub fn calculated_papers() -> BTreeMap<String, PaperFacts> {
    let energy = (dec!(13.864912), 45, true);
    let mut papers = papers();
    for (symbol, found) in [
        ("FORT3", stability(energy, (0, 16))),
        ("BETA3", stability(energy, (8, 16))),
        ("GAMA4", stability((dec!(28.0449), 7, false), (3, 9))),
        ("BANC3", stability((dec!(12.05), 21, false), (1, 16))),
    ] {
        if let Reading::Sealed(Figures::Company(facts)) =
            &mut papers.get_mut(symbol).unwrap().reading
        {
            facts.stability = Some(found);
        }
    }
    papers
}

/// O mercado de [`seed`] depois da rodada que já tem a nota calculada.
pub async fn seed_calculated(store: &Store, pool: &PgPool, at: OffsetDateTime) {
    seed(store, pool, at).await;
    store
        .save_seal_facts(&calculated_papers(), at)
        .await
        .unwrap();
}

/// Um papel na tabela do Rastreador.
pub async fn screened(pool: &PgPool, symbol: &str, kind: &str, liquidity: Decimal) {
    sqlx::query(
        "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, liquidity,
                                    sessions, computed_at)
         values ($1, $2, left($1, 4), 'BR' || $1, $1 || ' FICTICIA', 10, current_date, $3, 30,
                 now())",
    )
    .bind(symbol)
    .bind(kind)
    .bind(liquidity)
    .execute(pool)
    .await
    .unwrap();
}

/// O mercado de [`papers`], todo no Rastreador, com os fatos de uma rodada
/// feita em `at`, e `NOVO3`, que a tarefa ainda não calculou.
pub async fn seed(store: &Store, pool: &PgPool, at: OffsetDateTime) {
    for (n, (symbol, kind)) in [
        ("FORT3", "stock"),
        ("BETA3", "stock"),
        ("GAMA4", "stock"),
        ("BANC3", "stock"),
        ("DELT3", "stock"),
        ("NOVO3", "stock"),
        ("FAKE11", "fund"),
        ("AAAA11", "fund"),
        ("PAPE11", "fund"),
    ]
    .into_iter()
    .enumerate()
    {
        let liquidity = Decimal::from(9_000_000 - 1_000_000 * i64::try_from(n).unwrap());
        screened(pool, symbol, kind, liquidity).await;
    }
    store.save_seal_facts(&papers(), at).await.unwrap();
    sqlx::query(
        "insert into seal_runs (id, fingerprint, computed_at, symbols) values (true, 'teste', $1, 8)",
    )
    .bind(at)
    .execute(pool)
    .await
    .unwrap();
}
