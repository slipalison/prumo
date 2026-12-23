//! A leitura do movimento do papel contra a prova da pesquisa que escreveu a
//! regra: a mesma conta, papel-dia por papel-dia. Nada dos arquivos dela fica
//! no repositório: os caminhos vêm do ambiente, e o teste só compara e soma.
//!
//! Fica fora do `cargo test` de sempre. Rodar com
//! `PRUMO_MOVEMENT_QUOTES=<pregoes.csv> PRUMO_MOVEMENT_DATA=<pasta dos
//! eventos> PRUMO_MOVEMENT_CLASSES=<classes_fable.csv>
//! cargo test --test movement_measure -- --ignored --nocapture`:
//!
//! - os pregões, já fora do `.gz`: `isin,symbol,issuer,kind,trade_date,
//!   traded_as,f,o,h,l,v,c,n,qty,cents`. Valem os do primeiro dia das classes
//!   em diante (a conta da pesquisa começou ali);
//! - a pasta: `desdobramentos.csv`, `desdobramentos_yahoo.csv`,
//!   `proventos.csv`, `emissor_cvm.csv`, `capital_por_classe.csv`,
//!   `cvm_tickers.csv` e `acoes_emitidas_hoje.csv`;
//! - as classes: `isin,trade_date,classe,sentido,motivo,...`.
//!
//! Três rodadas. Na primeira, o ajuste da pesquisa (`movement_proof::theirs`)
//! alimenta a conta do Prumo: tem de dar tudo igual. Na segunda, o ajuste do
//! Prumo com os mesmos eventos. Na terceira, também o contador de negócios
//! restaurado. Das duas últimas, cada diferença sai com a causa.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod movement_proof;

use movement_proof::compare::{compare, Outcome};
use movement_proof::files::Files;
use movement_proof::{ours, theirs, Inputs};

/// O primeiro dia do período que a comparação cobra.
const FROM: &str = "2024-01-01";

fn report(name: &str, outcome: &Outcome) {
    println!("== {name}");
    println!(
        "   papel-dias: {} (desde {FROM}: {}); classes diferentes: {} ({})",
        outcome.rows, outcome.rows_from, outcome.wrong, outcome.wrong_from
    );
    for (pair, count) in &outcome.pairs {
        println!("   {count:>6}  {pair}");
    }
    for (column, count) in &outcome.columns {
        println!("   coluna {column}: {count} fora do arredondamento");
    }
    for place in &outcome.places {
        println!("   {place}");
    }
    for (cause, count) in &outcome.causes {
        println!("   causa {cause}: {count}");
    }
}

#[test]
#[ignore = "lê os arquivos da pesquisa, fora do repositório"]
fn the_reading_is_the_one_the_research_proved() {
    let files = Files::read(FROM);
    let research = theirs::adjust(&files);
    let base = Inputs::new(&files, &research, theirs::shares(&files));
    let first = compare(&files, &base, None);
    report("ajuste da pesquisa", &first);

    let adjusted = ours::adjust(&files, false);
    for line in ours::differences(&files, &research, &adjusted) {
        println!("   passo {line}");
    }
    let second = Inputs::new(&files, &adjusted, theirs::shares(&files));
    let second = compare(&files, &second, Some(&base));
    report("ajuste do Prumo", &second);

    let restored = ours::adjust(&files, true);
    let third = Inputs::new(&files, &restored, theirs::shares(&files));
    let third = compare(&files, &third, Some(&base));
    report("ajuste do Prumo e contador restaurado", &third);

    assert_eq!(first.wrong_from, 0);
    assert_eq!(third.unexplained(), 0);
}
