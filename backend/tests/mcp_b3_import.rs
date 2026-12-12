//! A importação do extrato da B3 pelo assistente (docs/mcp.md, "Importação
//! da B3" e "Desfazer da importação"; docs/importacao-b3.md, "Pelo
//! assistente"): `preview_b3_import` e `commit_b3_import` com os `.xlsx` em
//! base64 ou com as linhas transcritas, a mesma prévia e as mesmas travas da
//! tela, os tetos de tamanho, as recusas sem gravar nada e o "Desfazer" que
//! volta o banco exatamente ao antes — ou recusa, sem mexer, quando alguma
//! coisa que a importação tocou mudou depois.
//!
//! As planilhas são FICTÍCIAS, montadas aqui no formato da Área do Investidor
//! (cabeçalhos iguais): códigos públicos, quantidades e valores inventados.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use common::mcp::*;
use common::*;
use prumo::domain::asset_class::AssetClass;
use prumo::domain::portfolio::PortfolioId;
use prumo::store::{NewAsset, NewContributionItem};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use rust_xlsxwriter::Workbook;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

// --- planilhas fictícias -------------------------------------------------------

const BROKER: &str = "CORRETORA FICTICIA S/A";
const WEG: &str = "WEGE3 - WEG S.A.";

const TRADES: [&str; 9] = [
    "Data do Negócio",
    "Tipo de Movimentação",
    "Mercado",
    "Prazo/Vencimento",
    "Instituição",
    "Código de Negociação",
    "Quantidade",
    "Preço",
    "Valor",
];

/// As linhas da Negociação: (data, Compra/Venda, código, quantidade, preço).
fn trade_rows(rows: &[(&str, &str, &str, f64, f64)]) -> Vec<Vec<Value>> {
    rows.iter()
        .map(|(date, side, code, quantity, price)| {
            vec![
                json!(date),
                json!(side),
                json!("Mercado à Vista"),
                json!("-"),
                json!(BROKER),
                json!(code),
                json!(quantity),
                json!(price),
                json!(quantity * price),
            ]
        })
        .collect()
}

/// Um `.xlsx` de uma aba com os cabeçalhos e as linhas dados, e as abas
/// extras (`filler`) que a leitura não reconhece e deixa de fora.
fn workbook(name: &str, header: &[&str], rows: &[Vec<Value>], filler: &[String]) -> Vec<u8> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name(name).unwrap();
    for (c, title) in header.iter().enumerate() {
        sheet
            .write_string(0, u16::try_from(c).unwrap(), *title)
            .unwrap();
    }
    for (r, row) in rows.iter().enumerate() {
        let r = u32::try_from(r + 1).unwrap();
        for (c, value) in row.iter().enumerate() {
            let c = u16::try_from(c).unwrap();
            match value {
                Value::Number(number) => {
                    sheet.write_number(r, c, number.as_f64().unwrap()).unwrap();
                }
                Value::String(text) => {
                    sheet.write_string(r, c, text).unwrap();
                }
                _ => {}
            }
        }
    }
    if !filler.is_empty() {
        let notes = book.add_worksheet();
        notes.set_name("Notas").unwrap();
        for (r, text) in filler.iter().enumerate() {
            notes
                .write_string(u32::try_from(r).unwrap(), 0, text)
                .unwrap();
        }
    }
    book.save_to_buffer().unwrap()
}

fn trades(rows: &[(&str, &str, &str, f64, f64)]) -> Vec<u8> {
    workbook("Negociação", &TRADES, &trade_rows(rows), &[])
}

fn movements(rows: &[(&str, &str, &str, &str, f64)]) -> Vec<u8> {
    let rows: Vec<Vec<Value>> = rows
        .iter()
        .map(|(direction, date, movement, product, quantity)| {
            vec![
                json!(direction),
                json!(date),
                json!(movement),
                json!(product),
                json!(BROKER),
                json!(quantity),
                json!("-"),
                json!("-"),
            ]
        })
        .collect();
    workbook(
        "Movimentação",
        &[
            "Entrada/Saída",
            "Data",
            "Movimentação",
            "Produto",
            "Instituição",
            "Quantidade",
            "Preço unitário",
            "Valor da Operação",
        ],
        &rows,
        &[],
    )
}

/// Proventos: (produto, data, evento, quantidade, preço, líquido); `provisioned`
/// é a planilha de "a receber".
fn income(provisioned: bool, rows: &[(&str, &str, &str, f64, f64, f64)]) -> Vec<u8> {
    let (name, header): (&str, Vec<&str>) = if provisioned {
        (
            "Proventos a Receber",
            vec![
                "Produto",
                "Tipo",
                "Tipo de Evento",
                "Previsão de pagamento",
                "Instituição",
                "Conta",
                "Quantidade",
                "Preço unitário",
                "Valor líquido",
            ],
        )
    } else {
        (
            "Proventos Recebidos",
            vec![
                "Produto",
                "Pagamento",
                "Tipo de Evento",
                "Instituição",
                "Quantidade",
                "Preço unitário",
                "Valor líquido",
            ],
        )
    };
    let rows: Vec<Vec<Value>> = rows
        .iter()
        .map(|(product, date, kind, quantity, price, net)| {
            if provisioned {
                vec![
                    json!(product),
                    json!("ON"),
                    json!(kind),
                    json!(date),
                    json!(BROKER),
                    json!(12345),
                    json!(quantity),
                    json!(price),
                    json!(net),
                ]
            } else {
                vec![
                    json!(product),
                    json!(date),
                    json!(kind),
                    json!(BROKER),
                    json!(quantity),
                    json!(price),
                    json!(net),
                ]
            }
        })
        .collect();
    workbook(name, &header, &rows, &[])
}

/// Texto que não comprime (um gerador linear simples, sempre o mesmo): para
/// a planilha ficar do tamanho das de verdade.
fn noise(cells: usize, chars: usize) -> Vec<String> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    (0..cells)
        .map(|_| {
            (0..chars)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    char::from(ALPHABET[usize::try_from(state % 64).unwrap()])
                })
                .collect()
        })
        .collect()
}

// --- envio ------------------------------------------------------------------------

fn files(list: &[(&str, Vec<u8>)]) -> Value {
    Value::Array(
        list.iter()
            .map(|(name, bytes)| json!({ "name": name, "content_base64": STANDARD.encode(bytes) }))
            .collect(),
    )
}

/// A prévia que deu certo.
async fn preview(f: &Fixture, args: &Value) -> Value {
    ok(f, "preview_b3_import", args.clone()).await
}

/// A gravação com o `digest` da prévia; o `structuredContent`.
async fn commit(f: &Fixture, args: &Value, digest: &Value) -> Value {
    let mut args = args.clone();
    args["digest"] = digest.clone();
    ok(f, "commit_b3_import", args).await
}

/// A prévia e a gravação, em seguida.
async fn import(f: &Fixture, args: &Value) -> Value {
    let seen = preview(f, args).await;
    assert_eq!(seen["ready"], true, "{seen}");
    commit(f, args, &seen["digest"]).await
}

/// O que importa do banco da pessoa, tabela a tabela, como texto JSON do
/// banco (sem ponto flutuante). `updated_at` do ativo fica de fora: refazer a
/// posição o toca mesmo quando ela volta igual.
async fn snapshot(pool: &PgPool, user: Uuid) -> Vec<(&'static str, String)> {
    let mut all = Vec::new();
    for (table, order) in [
        ("assets", "id"),
        ("transactions", "id"),
        ("income_events", "id"),
        ("portfolio_b3_institutions", "institution"),
        ("contributions", "id"),
    ] {
        let sql = format!(
            "select coalesce(jsonb_agg(to_jsonb(x) - 'updated_at' order by x.{order}), \
             '[]'::jsonb)::text from {table} x where x.user_id = $1"
        );
        let (rows,): (String,) = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user)
            .fetch_one(pool)
            .await
            .unwrap();
        all.push((table, rows));
    }
    all
}

async fn count(pool: &PgPool, user: Uuid, table: &str) -> i64 {
    let (n,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "select count(*) from {table} where user_id = $1"
    )))
    .bind(user)
    .fetch_one(pool)
    .await
    .unwrap();
    n
}

fn today_text() -> String {
    let today = prumo::performance::local_date(time::OffsetDateTime::now_utc());
    format!(
        "{:02}/{:02}/{}",
        today.day(),
        u8::from(today.month()),
        today.year()
    )
}

/// A carteira de antes: 100 WEGE3 digitadas no cadastro (saldo inicial de
/// hoje, custo desconhecido) e um "Já comprei" de 10 hoje a R$ 50.
async fn seed_wege(db: &Database, user: Uuid) {
    let portfolio = PortfolioId::first_of(user);
    let wege = db
        .store
        .insert_asset(
            user,
            portfolio,
            &NewAsset {
                asset_class: AssetClass::BrStocks,
                symbol: Some("WEGE3".into()),
                display_name: "WEG".into(),
                quantity: dec!(100),
                manual_price: None,
                score_override: None,
                listed_on_b3: true,
                treasury: false,
                ceiling: prumo::domain::ceiling::CeilingChoice::None,
            },
        )
        .await
        .unwrap();
    db.store
        .record_contribution(
            user,
            portfolio,
            dec!(500),
            Decimal::ZERO,
            &[NewContributionItem {
                asset_id: wege.id,
                quantity: dec!(10),
                unit_price: dec!(50),
            }],
        )
        .await
        .unwrap();
}

// --- o caminho inteiro e o desfazer ------------------------------------------------

#[tokio::test]
async fn the_import_is_undone_back_to_exactly_what_was_there() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    seed_wege(&db, user).await;

    // Uma importação antes: o dividendo "a receber" de WEGE3.
    let announced = json!({
        "files": files(&[(
            "a-receber.xlsx",
            income(true, &[(WEG, "10/06/2025", "Dividendo", 100.0, 1.0, 100.0)]),
        )])
    });
    let first = import(&f, &announced).await;
    let first_id = change_id(&first);
    assert_eq!(first["summary"]["income_new"], 1, "{first}");

    // A importação que o teste desfaz: o histórico de WEGE3 (troca o saldo
    // inicial e adota a compra de hoje), BOVA11 nova (só o código: a classe
    // vem da decisão), o recebido que troca o "a receber" e a corretora ligada.
    let args = json!({
        "files": files(&[
            (
                "negociacao.xlsx",
                trades(&[
                    ("10/03/2020", "Compra", "WEGE3", 50.0, 40.0),
                    (&today_text(), "Compra", "WEGE3", 10.0, 50.4),
                    ("05/01/2022", "Compra", "BOVA11", 10.0, 100.0),
                ]),
            ),
            (
                "movimentacao.xlsx",
                movements(&[("Credito", "10/04/2021", "Desdobro", WEG, 50.0)]),
            ),
            (
                "recebidos.xlsx",
                income(false, &[(WEG, "12/06/2025", "Dividendo", 100.0, 1.0, 99.5)]),
            ),
        ]),
        "decisions": {
            "assets": { "BOVA11": { "asset_class": "br_stocks" } },
            "institutions": { BROKER: { "portfolio_id": user, "remember": true } }
        }
    });
    let before = snapshot(&pool, user).await;
    let cash_before = site(&f, "GET", "/api/v1/cash", None).await;
    let seen = preview(&f, &args).await;
    assert_eq!(seen["ready"], true, "{seen}");
    let plan = &seen["plans"][0];
    let wege = plan["assets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["key"] == "WEGE3")
        .unwrap();
    assert_eq!(wege["replaced"][0]["kind"], "opening", "{wege}");
    // Nada mudou com a prévia.
    assert_eq!(snapshot(&pool, user).await, before);

    let done = commit(&f, &args, &seen["digest"]).await;
    let id = change_id(&done);
    assert_eq!(done["summary"]["assets_created"], 1, "{done}");
    assert_eq!(done["summary"]["income_replaced"], 1, "{done}");
    assert!(done["message"].as_str().unwrap().contains("se desfaz"));
    let after = snapshot(&pool, user).await;
    assert_ne!(after, before);
    let (links,): (i64,) =
        sqlx::query_as("select count(*) from portfolio_b3_institutions where user_id = $1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(links, 1);

    // No histórico: o tipo novo, com o resumo do que entrou.
    let activity = site(
        &f,
        "GET",
        "/api/v1/assistants/activity?view=changes&period=all",
        None,
    )
    .await;
    let change = find(&activity.body["changes"], "id", &id);
    assert_eq!(change["action"], "b3_import");
    assert_eq!(change["market"], "b3");
    assert_eq!(change["symbol"], Value::Null);
    assert_eq!(change["can_undo"], true, "{change}");
    assert_eq!(change["after"]["assets_created"], 1);
    assert_eq!(
        change["after"]["transactions"], done["summary"]["transactions_new"],
        "{change}"
    );
    assert_eq!(change["after"]["adopted"], 1);
    assert_eq!(change["after"]["replaced_entries"], 1);
    assert_eq!(change["after"]["income_replaced"], 1);
    assert_eq!(change["after"]["linked_institutions"], 1);
    assert_eq!(change["after"]["created_symbols"], json!(["BOVA11"]));
    // A primeira importação: o provisionado dela foi trocado depois.
    let older = find(&activity.body["changes"], "id", &first_id);
    assert_eq!(older["blocked"], "changed_later", "{older}");

    // O desfazer pelo assistente: tudo volta, a série fica marcada para
    // refazer desde o lançamento mais antigo que saiu.
    sqlx::query("delete from performance_rebuilds where user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(undone["change"]["action"], "b3_import");
    assert!(undone["message"]
        .as_str()
        .unwrap()
        .starts_with("Desfeito: a importação da B3"));
    assert_eq!(snapshot(&pool, user).await, before);
    let cash_after = site(&f, "GET", "/api/v1/cash", None).await;
    assert_eq!(cash_after.body, cash_before.body);
    let (dirty,): (time::Date,) =
        sqlx::query_as("select min(dirty_since) from performance_rebuilds where user_id = $1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(dirty <= time::macros::date!(2020 - 03 - 10), "{dirty}");

    // Desfazer de novo: já desfeita.
    let again = undo_by_app(&f, &id).await;
    assert_eq!(again.body["reason"], "already_undone", "{}", again.text);

    // A primeira volta a se desfazer (o provisionado está como ela deixou).
    let activity = site(
        &f,
        "GET",
        "/api/v1/assistants/activity?view=changes&period=all",
        None,
    )
    .await;
    let older = find(&activity.body["changes"], "id", &first_id);
    assert_eq!(older["can_undo"], true, "{older}");
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["change"]["id"], first_id.as_str());
    assert_eq!(count(&pool, user, "income_events").await, 0);
}

#[tokio::test]
async fn the_undo_refuses_without_touching_when_something_changed_later() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    let args = json!({
        "files": files(&[(
            "negociacao.xlsx",
            trades(&[
                ("05/01/2022", "Compra", "BOVA11", 10.0, 100.0),
                ("06/01/2022", "Compra", "BOVA11", 5.0, 101.0),
            ]),
        )]),
        "decisions": { "assets": { "BOVA11": { "asset_class": "br_stocks" } } }
    });
    let done = import(&f, &args).await;
    let id = change_id(&done);
    let (bought, asset): (Uuid, Uuid) = sqlx::query_as(
        "select id, asset_id from transactions where user_id = $1 order by trade_date limit 1",
    )
    .bind(user)
    .fetch_one(&pool)
    .await
    .unwrap();

    // A pessoa edita um lançamento importado: o desfazer recusa e nada muda.
    let edited = site(
        &f,
        "PATCH",
        &format!("/api/v1/transactions/{bought}"),
        Some(json!({ "fees": "1.50" })),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    let held = snapshot(&pool, user).await;
    let refused = undo_by_app(&f, &id).await;
    assert_eq!(refused.body["reason"], "changed_later", "{}", refused.text);
    assert_eq!(snapshot(&pool, user).await, held);
    let text = refused_undo_text(&f).await;
    assert!(text.contains("a pessoa mudou isso depois"), "{text}");

    // Voltou ao que a importação deixou; o ativo criado ganha uma compra de
    // fora da importação: recusa de novo.
    site(
        &f,
        "PATCH",
        &format!("/api/v1/transactions/{bought}"),
        Some(json!({ "fees": "0" })),
    )
    .await;
    let extra = site(
        &f,
        "POST",
        "/api/v1/transactions",
        Some(json!({
            "asset_id": asset, "kind": "buy", "trade_date": "2023-01-10",
            "quantity": "1", "unit_price": "90"
        })),
    )
    .await;
    assert_eq!(extra.status, StatusCode::CREATED, "{}", extra.text);
    let held = snapshot(&pool, user).await;
    let refused = undo_by_app(&f, &id).await;
    assert_eq!(refused.body["reason"], "changed_later", "{}", refused.text);
    assert_eq!(snapshot(&pool, user).await, held);

    // Sem a compra de fora, o desfazer volta: o ativo criado sai.
    let extra_id = extra.body["id"].as_str().unwrap();
    site(
        &f,
        "DELETE",
        &format!("/api/v1/transactions/{extra_id}"),
        None,
    )
    .await;
    let undone = undo_by_app(&f, &id).await;
    assert_eq!(undone.body["reason"], Value::Null, "{}", undone.text);
    assert_eq!(count(&pool, user, "assets").await, 0);
    assert_eq!(count(&pool, user, "transactions").await, 0);
}

#[tokio::test]
async fn an_older_assistant_entry_the_import_recognized_waits_for_the_import_undo() {
    let db = database().await;
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    add_by_app(&f, json!({ "asset_class": "br_stocks", "symbol": "FORT3" })).await;
    let date = day(-10);
    let bought = ok(
        &f,
        "add_transaction",
        json!({ "symbol": "FORT3", "kind": "buy", "quantity": 10, "unit_price": 20,
                "trade_date": date }),
    )
    .await;
    let older = change_id(&bought);

    // O extrato traz a mesma compra: a importação a reconhece (não duplica).
    let (year, rest) = date.split_once('-').unwrap();
    let (month, dd) = rest.split_once('-').unwrap();
    let typed = format!("{dd}/{month}/{year}");
    let args = json!({
        "files": files(&[(
            "negociacao.xlsx",
            trades(&[(&typed, "Compra", "FORT3", 10.0, 20.0)]),
        )])
    });
    let done = import(&f, &args).await;
    assert_eq!(done["summary"]["transactions_existing"], 1, "{done}");
    let newer = change_id(&done);

    // A mais antiga não se desfaz por cima da importação, que tocou a compra.
    let refused = undo_by_app(&f, &older).await;
    assert_eq!(refused.body["reason"], "changed_later", "{}", refused.text);
    let undone = undo_by_app(&f, &newer).await;
    assert_eq!(undone.body["undone"], true, "{}", undone.text);
    let undone = undo_by_app(&f, &older).await;
    assert_eq!(undone.body["undone"], true, "{}", undone.text);
}

/// A frase do motivo, como o assistente lê, de uma nova tentativa pelo MCP.
async fn refused_undo_text(f: &Fixture) -> String {
    let result = ok(f, "undo_last_batch", json!({})).await;
    result["message"].as_str().unwrap_or_default().to_owned()
}

// --- as duas formas, a mesma prévia ----------------------------------------------------

#[tokio::test]
async fn transcribed_rows_and_files_give_the_same_preview_and_bad_input_writes_nothing() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    let rows = [
        ("05/01/2022", "Compra", "IVVB11", 3.0, 250.75),
        ("07/02/2022", "Compra", "IVVB11", 2.0, 248.1),
    ];
    let decisions = json!({ "assets": { "IVVB11": { "asset_class": "intl_stocks" } } });
    let by_file = json!({
        "files": files(&[("negociacao.xlsx", trades(&rows))]),
        "decisions": decisions,
    });
    let by_rows = json!({
        "sheets": [{ "name": "Negociação", "headers": TRADES, "rows": trade_rows(&rows) }],
        "decisions": decisions,
    });
    let from_file = preview(&f, &by_file).await;
    let from_rows = preview(&f, &by_rows).await;
    assert_eq!(from_rows["digest"], from_file["digest"]);
    assert_eq!(from_rows["plans"], from_file["plans"]);
    assert_eq!(from_rows["files"][0]["status"], "read");
    assert_eq!(from_rows["files"][0]["kinds"], json!(["trades"]));

    // Sem a classe: a prévia diz o que falta e a gravação recusa.
    let unsure = json!({ "sheets": by_rows["sheets"].clone() });
    let seen = preview(&f, &unsure).await;
    assert_eq!(seen["ready"], false);
    assert_eq!(
        seen["plans"][0]["assets"][0]["class_needs_confirmation"],
        true
    );
    assert!(seen["message"]
        .as_str()
        .unwrap()
        .contains("classe por confirmar"));
    let mut blocked = unsure.clone();
    blocked["digest"] = seen["digest"].clone();
    let text = refused(&f, "commit_b3_import", blocked).await;
    assert!(text.contains("import_blocked"), "{text}");

    // Sem digest, ou com o de outra prévia: nada.
    let text = refused(&f, "commit_b3_import", by_rows.clone()).await;
    assert!(text.contains("digest"), "{text}");
    let mut stale = by_rows.clone();
    stale["digest"] = json!("0".repeat(32));
    let text = refused(&f, "commit_b3_import", stale).await;
    assert!(text.contains("preview_stale"), "{text}");

    // Base64 inválido, arquivo que não é .xlsx, cabeçalho de nada: recusa com
    // o motivo e o nome, sem ecoar o conteúdo.
    let bad = json!({ "files": [{ "name": "a.xlsx", "content_base64": "%%%SEGREDO%%%" }] });
    let text = refused(&f, "preview_b3_import", bad.clone()).await;
    assert!(text.contains("a.xlsx") && text.contains("base64"), "{text}");
    assert!(!text.contains("SEGREDO"), "{text}");
    let not_xlsx = json!({ "files": files(&[("notas.xlsx", b"QBTC11;10;SEGREDO".to_vec())]) });
    let text = refused(&f, "preview_b3_import", not_xlsx).await;
    assert!(
        text.contains("notas.xlsx") && text.contains("not_xlsx"),
        "{text}"
    );
    assert!(!text.contains("SEGREDO"), "{text}");
    let unknown =
        json!({ "sheets": [{ "headers": ["Ativo", "Quanto"], "rows": [["HASH11", 3]] }] });
    let text = refused(&f, "preview_b3_import", unknown.clone()).await;
    assert!(text.contains("unknown_format"), "{text}");
    let mut with_digest = unknown;
    with_digest["digest"] = from_rows["digest"].clone();
    let text = refused(&f, "commit_b3_import", with_digest).await;
    assert!(text.contains("Nada foi gravado"), "{text}");
    let nested = json!({ "sheets": [{ "headers": TRADES, "rows": [[{ "x": 1 }]] }] });
    let text = refused(&f, "preview_b3_import", nested).await;
    assert!(text.contains("linha 2, coluna 1"), "{text}");
    assert_eq!(count(&pool, user, "transactions").await, 0);
    assert_eq!(count(&pool, user, "assets").await, 0);

    // As linhas transcritas gravam com o digest da prévia dos arquivos.
    let done = commit(&f, &by_rows, &from_file["digest"]).await;
    assert_eq!(done["summary"]["transactions_new"], 2, "{done}");
    assert_eq!(count(&pool, user, "transactions").await, 2);
    // A mesma importação de novo: nada a gravar, nada no histórico.
    let again = import(&f, &by_file).await;
    assert_eq!(again["change_id"], Value::Null, "{again}");
    assert!(again["message"]
        .as_str()
        .unwrap()
        .starts_with("Nada a gravar"));
}

// --- tamanho -------------------------------------------------------------------------

#[tokio::test]
async fn ten_real_sized_spreadsheets_fit_and_more_is_refused_in_portuguese() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let f = fixture(&db, 100).await;
    switch_on(&f).await;
    let user = db.store.ensure_user(EMAIL).await.unwrap();

    // Dez planilhas de quase 1 MB cada (uma aba de notas que não comprime):
    // o teto da tela, 10 MiB juntas, passa pelo /mcp em base64.
    let filler = noise(130, 10_000);
    let big = workbook(
        "Negociação",
        &TRADES,
        &trade_rows(&[("05/01/2022", "Compra", "HASH11", 1.0, 30.0)]),
        &filler,
    );
    assert!(big.len() > 900 * 1024, "{}", big.len());
    assert!(big.len() * 10 < 10 * 1024 * 1024, "{}", big.len());
    let ten: Vec<(&str, Vec<u8>)> = (0..10).map(|_| ("negociacao.xlsx", big.clone())).collect();
    let args = json!({
        "files": files(&ten),
        "decisions": { "assets": { "HASH11": { "asset_class": "crypto" } } }
    });
    let seen = preview(&f, &args).await;
    assert_eq!(seen["files"].as_array().unwrap().len(), 10);
    assert!(seen["files"]
        .as_array()
        .unwrap()
        .iter()
        .all(|file| file["status"] == "read"));

    // Onze planilhas, ou mais de 10 MiB juntas: recusa, com o motivo.
    let small = trades(&[("05/01/2022", "Compra", "HASH11", 1.0, 30.0)]);
    let eleven: Vec<(&str, Vec<u8>)> = (0..11).map(|_| ("n.xlsx", small.clone())).collect();
    let text = refused(&f, "preview_b3_import", json!({ "files": files(&eleven) })).await;
    assert!(text.contains("no máximo 10"), "{text}");
    let heavy = "A".repeat(15 * 1024 * 1024);
    let text = refused(
        &f,
        "preview_b3_import",
        json!({ "files": [{ "name": "grande.xlsx", "content_base64": heavy }] }),
    )
    .await;
    assert!(text.contains("10 MiB"), "{text}");

    // O pedido acima do teto do /mcp: 413 com o motivo em pt-BR, lido ou não
    // o corpo (pelo tamanho declarado, ou parando a leitura no teto).
    let huge = json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call",
                       "params": { "name": "preview_b3_import",
                                   "arguments": { "files": [{ "name": "x.xlsx",
                                       "content_base64": "A".repeat(17 * 1024 * 1024) }] } } });
    let streamed = send(
        &f.router,
        rpc_request(HOST, Some(("cf-access-jwt-assertion", &f.mcp())), &huge),
    )
    .await;
    assert_eq!(streamed.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        streamed.body["code"], "payload_too_large",
        "{}",
        streamed.text
    );
    assert!(streamed.body["detail"].as_str().unwrap().contains("16 MiB"));
    let declared = Request::builder()
        .method("POST")
        .uri("/mcp")
        .header("host", HOST)
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .header("cf-access-jwt-assertion", f.mcp())
        .header(header::CONTENT_LENGTH, 40 * 1024 * 1024)
        .body(Body::from("{}"))
        .unwrap();
    let declared = send(&f.router, declared).await;
    assert_eq!(declared.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(declared.body["code"], "payload_too_large");
    assert_eq!(count(&pool, user, "transactions").await, 0);
}

// --- as travas do MCP ------------------------------------------------------------------

#[tokio::test]
async fn the_switch_and_the_write_limit_hold_and_the_import_counts_as_one_write() {
    let db = database().await;
    let pool = PgPool::connect(&db.url).await.unwrap();
    let f = fixture(&db, 1).await;
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    let args = json!({
        "files": files(&[(
            "negociacao.xlsx",
            trades(&[("05/01/2022", "Compra", "QBTC11", 4.0, 20.0)]),
        )]),
        "decisions": { "assets": { "QBTC11": { "asset_class": "crypto" } } }
    });
    // Desligado: nem a prévia.
    let text = refused(&f, "preview_b3_import", args.clone()).await;
    assert!(text.contains("desligado"), "{text}");
    let mut with_digest = args.clone();
    with_digest["digest"] = json!("x");
    refused(&f, "commit_b3_import", with_digest).await;

    switch_on(&f).await;
    // Uma escrita por minuto: a prévia não conta (duas seguidas), a gravação
    // conta uma.
    preview(&f, &args).await;
    let seen = preview(&f, &args).await;
    commit(&f, &args, &seen["digest"]).await;
    let text = refused(&f, "undo_last_batch", json!({})).await;
    assert!(text.contains("Limite de 1 escritas"), "{text}");
    assert_eq!(count(&pool, user, "transactions").await, 1);
    let log = outcomes(&f).await;
    assert_eq!(log[..3], ["refused_rate_limit", "ok", "ok"], "{log:?}");
}
