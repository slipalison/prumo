//! O servidor MCP em `/mcp` (docs/mcp.md) de ponta a ponta: o token do Access
//! com o AUD próprio (o do site não abre o MCP, o do MCP não abre a API), o
//! interruptor da pessoa, o cliente bloqueado, o limite de escritas, as
//! respostas com histórico e o "Desfazer" do lote; as leituras da carteira e
//! do mercado; seguir, adicionar e escolher teto com histórico e as regras do
//! "Desfazer" (pelo assistente e pela tela), a ação e o histórico numa
//! transação só e o desfazer que não passa por cima do que a pessoa fez
//! depois. JWKS falso, chave gerada no teste; carteira, papéis e perguntas
//! fictícios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use axum::http::StatusCode;
use common::mcp::*;
use common::*;
use serde_json::{json, Value};

fn initialize(name: &str, title: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": { "name": name, "title": title, "version": "1.0" } } })
}

async fn screen(url: &str, symbol: &str) {
    let pool = sqlx::PgPool::connect(url).await.unwrap();
    sqlx::query(
        "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, sessions, computed_at)
         values ($1, 'stock', substr($1, 1, 4), 'BR' || $1, 'Empresa Ficticia', 10, current_date, 30, now())",
    )
    .bind(symbol)
    .execute(&pool)
    .await
    .unwrap();
}

async fn question(f: &Fixture, prompt: &str) -> String {
    let created = site(
        f,
        "POST",
        "/api/v1/checklists/stocks/questions",
        Some(json!({ "prompt": prompt })),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    created.body["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn without_configuration_mcp_answers_a_clear_404() {
    let db = database().await;
    let dir = tempfile_dir::Dir::new();
    let app = app(&db.store, EMAIL, FakeQuotes::with_market(), &dir.path());
    let reply = send(&app.router, rpc_request(HOST, None, &initialize("x", "X"))).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(reply.body["code"], "mcp_disabled");
    let settings = get(&app.router, "/api/v1/settings/assistants").await;
    assert_eq!(settings.body["server"]["enabled"], false);
    assert_eq!(settings.body["server"]["url"], Value::Null);
    assert_eq!(settings.body["access"]["enabled"], false);
}

#[tokio::test]
async fn one_token_does_not_open_the_other_door() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    let init = initialize("cliente", "Cliente");

    // O token do site não abre o MCP; o do MCP abre.
    let site_on_mcp = rpc(&f.router, &f.site(), init.clone()).await;
    assert_eq!(
        site_on_mcp.status,
        StatusCode::UNAUTHORIZED,
        "{}",
        site_on_mcp.text
    );
    let ok = rpc(&f.router, &f.mcp(), init.clone()).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
    assert_eq!(ok.body["result"]["serverInfo"]["name"], "prumo");

    // O token do MCP não abre a API.
    let mcp_on_api = send(&f.router, site_request("GET", "/api/v1/me", &f.mcp(), None)).await;
    assert_eq!(mcp_on_api.status, StatusCode::UNAUTHORIZED);
    let site_on_api = site(&f, "GET", "/api/v1/me", None).await;
    assert_eq!(site_on_api.status, StatusCode::OK);

    // Só o cabeçalho: o cookie do Access não vale no MCP.
    let cookie = format!("CF_Authorization={}", f.mcp());
    let by_cookie = send(
        &f.router,
        rpc_request(HOST, Some(("cookie", &cookie)), &init),
    )
    .await;
    assert_eq!(by_cookie.status, StatusCode::UNAUTHORIZED);
    // Outro host: recusado pelo SDK.
    let other_host = send(
        &f.router,
        rpc_request(
            "outro.exemplo",
            Some(("cf-access-jwt-assertion", &f.mcp())),
            &init,
        ),
    )
    .await;
    assert_eq!(other_host.status, StatusCode::FORBIDDEN);

    // O catálogo: as sessenta e três ferramentas, leitura marcada como leitura
    // e destrutivas só as escritas que trocam uma escolha ou apagam.
    let list = rpc(
        &f.router,
        &f.mcp(),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    )
    .await;
    let tools = list.body["result"]["tools"].as_array().unwrap().clone();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "list_followed_assets",
            "get_asset_profile",
            "get_questionnaire",
            "answer_questions",
            "undo_last_batch",
            "get_portfolio",
            "list_contributions",
            "get_income",
            "get_taxes",
            "search_assets",
            "screen_assets",
            "follow_asset",
            "unfollow_asset",
            "add_to_portfolio",
            "set_ceiling",
            "get_cash",
            "create_portfolio",
            "update_portfolio",
            "set_class_targets",
            "list_transactions",
            "add_transaction",
            "update_transaction",
            "delete_transaction",
            "register_contribution",
            "transfer_position",
            "preview_b3_import",
            "commit_b3_import",
            "plan_contribution",
            "compare_paths",
            "get_price_history",
            "simulate",
            "get_performance",
            "get_risk",
            "get_analysis",
            "get_income_history",
            "get_income_projection",
            "get_agenda",
            "get_news",
            "get_objectives",
            "get_objective_strategies",
            "get_basket_candidates",
            "calculate",
            "get_composition",
            "get_results",
            "compare_assets",
            "get_tax_return",
            "manage_objective",
            "set_objective_strategy",
            "manage_income",
            "update_taxes",
            "manage_taxpayer",
            "set_asset_limit",
            "set_analysis_rules",
            "set_income_auto",
            "set_alerts",
            "set_basket_settings",
            "manage_saved_screen",
            "manage_checklist",
            "adopt_auto_answers",
            "get_seal",
            "set_seal",
            "get_movements",
            "get_asset_movement",
        ]
    );
    assert_eq!(names.len(), READS.len() + WRITES.len());
    let hint = |name: &str, key: &str| {
        tools.iter().find(|t| t["name"] == name).unwrap()["annotations"][key].clone()
    };
    for name in READS {
        assert_eq!(hint(name, "readOnlyHint"), true, "{name}");
    }
    for name in WRITES {
        assert_eq!(hint(name, "readOnlyHint"), false, "{name}");
    }
    for (name, destructive) in [
        ("follow_asset", false),
        ("add_to_portfolio", false),
        ("unfollow_asset", true),
        ("set_ceiling", true),
        ("create_portfolio", false),
        ("update_portfolio", true),
        ("set_class_targets", true),
        ("add_transaction", false),
        ("update_transaction", true),
        ("delete_transaction", true),
        ("register_contribution", false),
        ("transfer_position", false),
        ("commit_b3_import", true),
        ("manage_objective", true),
        ("set_objective_strategy", true),
        ("manage_income", true),
        ("update_taxes", true),
        ("manage_taxpayer", true),
        ("set_asset_limit", true),
        ("set_analysis_rules", true),
        ("set_income_auto", true),
        ("set_alerts", true),
        ("set_basket_settings", true),
        ("manage_saved_screen", true),
        ("manage_checklist", true),
        ("adopt_auto_answers", true),
        ("set_seal", true),
    ] {
        assert_eq!(hint(name, "destructiveHint"), destructive, "{name}");
    }
    // Das escritas do PR 2, gravar de novo o mesmo valor não muda nada nas
    // set_* e no adopt_auto_answers; as manage_* e update_taxes criam ou
    // apagam.
    for name in &WRITES[WRITES.len() - 14..] {
        let idempotent = name.starts_with("set_") || *name == "adopt_auto_answers";
        assert_eq!(hint(name, "idempotentHint"), idempotent, "{name}");
    }
}

/// As leituras do catálogo.
const READS: &[&str] = &[
    "list_followed_assets",
    "get_asset_profile",
    "get_questionnaire",
    "get_portfolio",
    "list_contributions",
    "get_income",
    "get_taxes",
    "search_assets",
    "screen_assets",
    "get_cash",
    "list_transactions",
    "preview_b3_import",
    "plan_contribution",
    "compare_paths",
    "get_price_history",
    "simulate",
    "get_performance",
    "get_risk",
    "get_analysis",
    "get_income_history",
    "get_income_projection",
    "get_agenda",
    "get_news",
    "get_objectives",
    "get_objective_strategies",
    "get_basket_candidates",
    "calculate",
    "get_composition",
    "get_results",
    "compare_assets",
    "get_tax_return",
    "get_seal",
    "get_movements",
    "get_asset_movement",
];

/// As escritas do catálogo.
const WRITES: &[&str] = &[
    "answer_questions",
    "undo_last_batch",
    "follow_asset",
    "unfollow_asset",
    "add_to_portfolio",
    "set_ceiling",
    "create_portfolio",
    "update_portfolio",
    "set_class_targets",
    "add_transaction",
    "update_transaction",
    "delete_transaction",
    "register_contribution",
    "transfer_position",
    "commit_b3_import",
    "manage_objective",
    "set_objective_strategy",
    "manage_income",
    "update_taxes",
    "manage_taxpayer",
    "set_asset_limit",
    "set_analysis_rules",
    "set_income_auto",
    "set_alerts",
    "set_basket_settings",
    "manage_saved_screen",
    "manage_checklist",
    "adopt_auto_answers",
    "set_seal",
];

#[tokio::test]
async fn the_assistant_answers_with_history_switch_block_and_limit() {
    let db = database().await;
    let f = fixture(&db, 3).await;
    screen(&db.url, "FORT3").await;
    screen(&db.url, "LONG3").await;
    let q1 = question(&f, "Pergunta fictícia 1?").await;
    let q2 = question(&f, "Pergunta fictícia 2?").await;
    // Um token de serviço do Access identifica o cliente; o nome vem do initialize.
    let service = token(
        &f.key,
        &f.issuer,
        MCP_AUD,
        json!({ "common_name": "svc-teste.access" }),
    );
    let init = rpc(
        &f.router,
        &service,
        initialize("cliente-teste", "Cliente Teste"),
    )
    .await;
    assert_eq!(init.status, StatusCode::OK, "{}", init.text);

    // Nasce desligado: toda chamada recusada, e registrada.
    let off = tool(&f.router, &service, "list_followed_assets", json!({})).await;
    assert_eq!(off["isError"], true);
    assert!(tool_text(&off).contains("desligado"), "{off}");
    let on = site(
        &f,
        "PUT",
        "/api/v1/settings/assistants",
        Some(json!({ "access_enabled": true })),
    )
    .await;
    assert_eq!(on.body["access"]["enabled"], true, "{}", on.text);
    assert_eq!(on.body["server"]["url"], format!("https://{HOST}/mcp"));
    assert_eq!(on.body["rate_limit_per_minute"], 3);
    let client = find(&on.body["clients"], "id", "service:svc-teste.access");
    assert_eq!(client["name"], "Cliente Teste");

    // Fora dos seguidos: recusa. Seguido: lê o questionário.
    let outside = tool(
        &f.router,
        &service,
        "get_questionnaire",
        json!({ "symbol": "FORT3" }),
    )
    .await;
    assert_eq!(outside["isError"], true);
    assert!(tool_text(&outside).contains("seguidos"), "{outside}");
    site(&f, "PUT", "/api/v1/market/follows/FORT3", None).await;
    let sheet = tool(
        &f.router,
        &service,
        "get_questionnaire",
        json!({ "symbol": "fort3" }),
    )
    .await;
    assert_eq!(sheet["isError"], false, "{sheet}");
    let questions = &sheet["structuredContent"]["questions"];
    assert!(questions
        .as_array()
        .unwrap()
        .iter()
        .any(|q| q["question_id"] == q1.as_str()));
    assert_eq!(sheet["structuredContent"]["answers_go_to"], "study");
    let listed = tool(&f.router, &service, "list_followed_assets", json!({})).await;
    let fort = find(&listed["structuredContent"]["assets"], "symbol", "FORT3");
    assert_eq!(fort["in_portfolio"], false);
    // A nota da lista é a do questionário: o mesmo número e o mesmo intervalo.
    assert_eq!(
        fort["score_so_far"],
        sheet["structuredContent"]["score_so_far"]
    );
    assert_eq!(
        fort["full_score_range"],
        sheet["structuredContent"]["full_score_range"]
    );
    assert!(fort["score_so_far"].is_i64(), "{listed}");
    let profile = tool(
        &f.router,
        &service,
        "get_asset_profile",
        json!({ "symbol": "FORT3" }),
    )
    .await;
    assert_eq!(profile["structuredContent"]["kind"], "stock", "{profile}");
    assert!(profile["structuredContent"].get("quantity").is_none());

    // Pergunta de fora do questionário: recusa sem gravar nada.
    let stranger = tool(
        &f.router,
        &service,
        "answer_questions",
        json!({ "symbol": "FORT3", "answers": [{ "question_id": uuid::Uuid::new_v4(), "answer": "yes" }] }),
    )
    .await;
    assert_eq!(stranger["isError"], true);

    // Escrita 1: um lote com duas respostas e uma nota.
    let answered = tool(
        &f.router,
        &service,
        "answer_questions",
        json!({ "symbol": "FORT3", "answers": [
            { "question_id": q1, "answer": "yes", "note": "Motivo curto em texto simples." },
            { "question_id": q2, "answer": "no" } ] }),
    )
    .await;
    assert_eq!(answered["isError"], false, "{answered}");
    assert_eq!(answered["structuredContent"]["changed"], 2);
    let batch = answered["structuredContent"]["batch_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let page = site(&f, "GET", "/api/v1/market/assets/FORT3/answers", None).await;
    let mine = |page: &Value, q: &str| find(&page["questions"], "question_id", q)["mine"].clone();
    assert_eq!(mine(&page.body, &q1)["origin"], "mcp");
    assert_eq!(mine(&page.body, &q1)["client_name"], "Cliente Teste");
    assert_eq!(
        mine(&page.body, &q1)["note"],
        "Motivo curto em texto simples."
    );
    assert_eq!(page.body["latest_mcp_batch"]["batch_id"], batch.as_str());
    assert_eq!(page.body["latest_mcp_batch"]["count"], 2);

    // A pessoa muda uma depois; escrita 2: o desfazer do lote pula essa.
    site(
        &f,
        "PUT",
        &format!("/api/v1/market/assets/FORT3/answers/{q2}"),
        Some(json!({ "answer": true })),
    )
    .await;
    let undone = tool(&f.router, &service, "undo_last_batch", json!({})).await;
    assert_eq!(undone["structuredContent"]["undone"], 1, "{undone}");
    assert_eq!(undone["structuredContent"]["skipped"], 1);
    let page = site(&f, "GET", "/api/v1/market/assets/FORT3/answers", None).await;
    assert_eq!(mine(&page.body, &q1), Value::Null);
    assert_eq!(mine(&page.body, &q2)["answer"], true);
    assert_eq!(mine(&page.body, &q2)["origin"], "app");
    assert_eq!(page.body["latest_mcp_batch"]["undone"], true);

    // Escrita 3 (num ativo da carteira: grava na carteira); a 4ª passa do limite.
    let created = site(
        &f,
        "POST",
        "/api/v1/assets",
        Some(json!({ "asset_class": "br_stocks", "symbol": "LONG3", "quantity": "5" })),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let third = tool(
        &f.router,
        &service,
        "answer_questions",
        json!({ "symbol": "LONG3", "answers": [{ "question_id": q1, "answer": "yes" }] }),
    )
    .await;
    assert_eq!(
        third["structuredContent"]["saved_to"], "portfolio",
        "{third}"
    );
    let held = site(&f, "GET", "/api/v1/market/assets/LONG3/answers", None).await;
    assert_eq!(held.body["in_portfolio"], true);
    assert_eq!(mine(&held.body, &q1)["origin"], "mcp");
    let fourth = tool(
        &f.router,
        &service,
        "answer_questions",
        json!({ "symbol": "FORT3", "answers": [{ "question_id": q1, "answer": "no" }] }),
    )
    .await;
    assert_eq!(fourth["isError"], true);
    assert!(tool_text(&fourth).contains("Limite de 3"), "{fourth}");
    // Ler continua valendo.
    let read = tool(&f.router, &service, "list_followed_assets", json!({})).await;
    assert_eq!(read["isError"], false);

    // Cliente bloqueado: só ele é recusado.
    let blocked = site(
        &f,
        "PUT",
        "/api/v1/settings/assistants/clients/service:svc-teste.access",
        Some(json!({ "blocked": true })),
    )
    .await;
    assert!(blocked.body["blocked_at"].is_string(), "{}", blocked.text);
    let refused = tool(&f.router, &service, "list_followed_assets", json!({})).await;
    assert!(tool_text(&refused).contains("bloqueado"), "{refused}");
    let other = tool(&f.router, &f.mcp(), "list_followed_assets", json!({})).await;
    assert_eq!(other["isError"], false, "{other}");
    let never = site(
        &f,
        "PUT",
        "/api/v1/settings/assistants/clients/oauth:nunca",
        Some(json!({ "blocked": true })),
    )
    .await;
    assert_eq!(never.status, StatusCode::NOT_FOUND);

    // Desligar o acesso recusa todos.
    site(
        &f,
        "PUT",
        "/api/v1/settings/assistants",
        Some(json!({ "access_enabled": false })),
    )
    .await;
    let off = tool(&f.router, &f.mcp(), "list_followed_assets", json!({})).await;
    assert!(tool_text(&off).contains("desligado"), "{off}");

    // A atividade: os lotes do assistente e cada chamada, com o motivo.
    let activity = site(&f, "GET", "/api/v1/assistants/activity", None).await;
    assert_eq!(activity.status, StatusCode::OK, "{}", activity.text);
    assert_eq!(
        activity.body["counts"]["7d"]["answers"], 3,
        "{}",
        activity.text
    );
    assert_eq!(activity.body["counts"]["7d"]["assets"], 2);
    let batches = activity.body["batches"].as_array().unwrap();
    assert_eq!(batches.len(), 2);
    let first = batches
        .iter()
        .find(|b| b["batch_id"] == batch.as_str())
        .unwrap();
    assert_eq!(first["undone"], true);
    assert_eq!(first["events"].as_array().unwrap().len(), 2);
    let log = site(
        &f,
        "GET",
        "/api/v1/assistants/activity?view=access&period=all",
        None,
    )
    .await;
    let outcomes: Vec<&str> = log.body["accesses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["outcome"].as_str().unwrap())
        .collect();
    for expected in [
        "refused_disabled",
        "refused_not_followed",
        "refused_invalid",
        "refused_rate_limit",
        "refused_blocked",
        "ok",
    ] {
        assert!(outcomes.contains(&expected), "{expected} em {outcomes:?}");
    }
}

#[tokio::test]
async fn the_assistant_reads_portfolio_income_taxes_and_market() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    screen(&db.url, "FORT3").await;
    let knri = add_by_app(
        &f,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10, "average_price": 130,
                "ceiling": { "method": "manual", "value": 150 } }),
    )
    .await;
    add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "FORT3", "quantity": 4 }),
    )
    .await;
    let contribution = site(
        &f,
        "POST",
        "/api/v1/contributions",
        Some(json!({ "amount": 1420, "items": [{ "asset_id": knri, "quantity": 10, "unit_price": 142 }] })),
    )
    .await;
    assert_eq!(
        contribution.status,
        StatusCode::CREATED,
        "{}",
        contribution.text
    );
    let income = site(
        &f,
        "POST",
        "/api/v1/income",
        Some(json!({ "asset_id": knri, "kind": "reit_income", "pay_date": day(-20), "amount_per_unit": 1.1 })),
    )
    .await;
    assert_eq!(income.status, StatusCode::CREATED, "{}", income.text);

    // Carteira: posição, peso, teto e totais.
    let portfolio = ok(&f, "get_portfolio", json!({})).await;
    assert_eq!(portfolio["scope"], "all");
    assert_eq!(portfolio["portfolios"].as_array().unwrap().len(), 1);
    let position = find(&portfolio["positions"], "symbol", "KNRI11");
    assert_eq!(position["market"], "b3");
    assert_eq!(position["asset_class"], "br_reits");
    assert_eq!(position["quantity"], 20.0, "{position}");
    assert_eq!(position["price"], 142.0);
    assert_eq!(position["current_value"], 2840.0);
    assert!(position["average_price"].is_number());
    assert!(position["weight_percent"].is_number());
    assert!(position["unrealized_gain"].is_number());
    assert_eq!(position["ceiling"]["method"], "manual");
    assert_eq!(position["ceiling"]["value"], 150.0);
    assert_eq!(position["portfolios"].as_array().unwrap().len(), 1);
    assert!(find(&portfolio["classes"], "asset_class", "br_reits")["current_percent"].is_number());
    assert_eq!(portfolio["totals"]["current_value"], 2840.0);
    let one = ok(
        &f,
        "get_portfolio",
        json!({ "portfolio": portfolio["portfolios"][0]["name"] }),
    )
    .await;
    assert_eq!(one["scope"]["name"], portfolio["portfolios"][0]["name"]);
    assert!(
        refused(&f, "get_portfolio", json!({ "portfolio": "Outra" }))
            .await
            .contains("não encontrada")
    );

    // Aportes.
    // Aportes, lidos do livro: a compra do Aportar é um aporte; o saldo
    // inicial dos dois ativos fica à parte.
    let contributions = ok(&f, "list_contributions", json!({ "limit": 5 })).await;
    let first = &contributions["contributions"][0];
    assert_eq!(first["kind"], "contribution", "{contributions}");
    assert_eq!(first["bought"], 1420.0);
    assert_eq!(first["origins"], json!(["aportar"]));
    assert_eq!(first["items"][0]["symbol"], "KNRI11");
    assert_eq!(first["items"][0]["kind"], "buy");
    assert!(first["portfolio"].is_string());
    let summary = &contributions["summary"];
    assert_eq!(summary["contributions"], 1);
    assert_eq!(summary["bought"], 1420.0);
    assert_eq!(summary["mean_per_contribution"], 1420.0);
    assert_eq!(contributions["opening"]["assets"], 2);
    assert_eq!(contributions["more"], false);
    assert!(contributions["note"]
        .as_str()
        .unwrap()
        .contains("Desempenho"));
    let before = ok(
        &f,
        "list_contributions",
        json!({ "from": day(-400), "to": day(-200) }),
    )
    .await;
    assert_eq!(before["summary"]["contributions"], 0, "{before}");
    assert!(refused(&f, "list_contributions", json!({ "limit": 500 }))
        .await
        .contains("limit vai de 1 a 100"));
    assert!(refused(&f, "list_contributions", json!({ "to": day(1) }))
        .await
        .contains("depois de hoje"));

    // Proventos, com o filtro por símbolo.
    let paid = ok(&f, "get_income", json!({})).await;
    let event = &paid["events"][0];
    assert_eq!(event["symbol"], "KNRI11", "{paid}");
    assert_eq!(event["kind"], "reit_income");
    assert_eq!(event["status"], "received");
    assert_eq!(event["net"], 11.0);
    // O id e a origem: o lançado à mão é o que manage_income edita e apaga.
    assert!(event["id"].is_string(), "{paid}");
    assert_eq!(event["source"], "manual");
    assert_eq!(paid["window_total_net"], 11.0);
    assert!(paid["total_12m"].is_number());
    assert!(paid["monthly_average"].is_number());
    assert!(paid["by_payer"].is_array());
    let only = ok(&f, "get_income", json!({ "symbol": "knri11" })).await;
    assert_eq!(only["count"], 1);
    let none = ok(&f, "get_income", json!({ "symbol": "FORT3" })).await;
    assert_eq!(none["count"], 0);
    assert!(
        refused(&f, "get_income", json!({ "from": day(1), "to": day(0) }))
            .await
            .contains("depois")
    );

    // IR: o titular pelo nome; nenhum documento, nem o e-mail.
    let taxes = tool(&f.router, &f.mcp(), "get_taxes", json!({})).await;
    assert_eq!(taxes["isError"], false, "{taxes}");
    let content = &taxes["structuredContent"];
    assert!(content["taxpayer"].is_string(), "{content}");
    assert!(content["months"].is_array());
    assert!(content["losses_carried_forward"].is_object());
    assert!(content["unpaid_darfs"].is_array());
    let text = taxes.to_string().to_lowercase();
    for secret in ["cpf", "cnpj", "document", "e-mail", EMAIL] {
        assert!(!text.contains(secret), "{secret} em {text}");
    }

    // Mercado: busca, rastreador (com filtro guardado) e o perfil de qualquer papel.
    let found = ok(&f, "search_assets", json!({ "query": "fort3" })).await;
    assert_eq!(found["results"][0]["symbol"], "FORT3", "{found}");
    assert_eq!(found["results"][0]["in_portfolio"], true);
    assert_eq!(found["results"][0]["followed"], false);
    let screened = ok(
        &f,
        "screen_assets",
        json!({ "universe": "stocks", "page_size": 5 }),
    )
    .await;
    let row = find(&screened["rows"], "symbol", "FORT3");
    assert_eq!(row["in_portfolio"], true, "{screened}");
    assert_eq!(screened["page_size"], 5);
    assert!(refused(
        &f,
        "screen_assets",
        json!({ "universe": "stocks", "page_size": 51 })
    )
    .await
    .contains("page_size"));
    let saved = site(
        &f,
        "POST",
        "/api/v1/market/screens",
        Some(json!({ "name": "Filtro fictício", "criteria": { "universe": "stocks" } })),
    )
    .await;
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.text);
    let by_saved = ok(
        &f,
        "screen_assets",
        json!({ "saved_screen": "filtro fictício" }),
    )
    .await;
    assert!(by_saved["total"].as_i64().unwrap() >= 1);
    assert!(
        refused(&f, "screen_assets", json!({ "saved_screen": "Outro" }))
            .await
            .contains("Filtro fictício")
    );
    screen(&db.url, "LONG3").await;
    let profile = ok(&f, "get_asset_profile", json!({ "symbol": "LONG3" })).await;
    assert_eq!(profile["followed"], false);
    assert_eq!(profile["in_portfolio"], false);
    assert_eq!(profile["kind"], "stock");
    // As referências de preço e o cadastro da Página do ativo, sem a carteira.
    assert_eq!(profile["price_references"]["kind"], "stock");
    assert!(profile["price_references"].get("ceiling").is_none());
    assert!(profile.get("company_profile").is_some());
    assert!(
        refused(&f, "get_asset_profile", json!({ "symbol": "ZZZZ3" }))
            .await
            .contains("universo")
    );
    // O questionário continua só do que a pessoa segue ou tem.
    assert!(
        refused(&f, "get_questionnaire", json!({ "symbol": "LONG3" }))
            .await
            .contains("seguidos")
    );
}

#[tokio::test]
async fn assistant_actions_go_to_the_history_and_undo_by_the_rules() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    screen(&db.url, "FORT3").await;
    screen(&db.url, "LONG3").await;

    // Seguir: muda uma vez; de novo, nada (e sem registro).
    let followed = ok(&f, "follow_asset", json!({ "symbol": "FORT3" })).await;
    assert_eq!(followed["changed"], true, "{followed}");
    let again = ok(&f, "follow_asset", json!({ "symbol": "FORT3" })).await;
    assert_eq!(again["changed"], false);
    let follows = site(&f, "GET", "/api/v1/market/follows", None).await;
    find(&follows.body["follows"], "symbol", "FORT3");
    assert!(refused(&f, "follow_asset", json!({ "symbol": "ZZZZ3" }))
        .await
        .contains("universo"));
    let activity = site(&f, "GET", "/api/v1/assistants/activity?view=changes", None).await;
    assert_eq!(
        activity.body["counts"]["7d"]["changes"], 1,
        "{}",
        activity.text
    );
    let change = &activity.body["changes"][0];
    assert_eq!(change["action"], "follow");
    assert_eq!(change["symbol"], "FORT3");
    assert_eq!(change["market"], "b3");
    assert_eq!(change["can_undo"], true);
    assert_eq!(change["blocked"], Value::Null);
    assert_eq!(change["portfolio"], Value::Null);
    let answers_view = site(&f, "GET", "/api/v1/assistants/activity", None).await;
    assert_eq!(answers_view.body["changes"], json!([]));

    // undo_last_batch desfaz a ação mais nova: deixa de seguir.
    let undone = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(undone["kind"], "change", "{undone}");
    assert_eq!(undone["undone"], 1);
    assert_eq!(undone["change"]["action"], "follow");
    assert_eq!(undone["change"]["undone"]["origin"], "mcp");
    let follows = site(&f, "GET", "/api/v1/market/follows", None).await;
    assert_eq!(follows.body["follows"], json!([]), "{}", follows.text);
    let nothing = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(nothing["undone"], 0, "{nothing}");

    // EUA: tirar da lista e desfazer pela tela volta com a mesma classe.
    ok(
        &f,
        "follow_asset",
        json!({ "symbol": "XMPL", "market": "us", "asset_class": "us_reits" }),
    )
    .await;
    let unfollowed = ok(
        &f,
        "unfollow_asset",
        json!({ "symbol": "XMPL", "market": "us" }),
    )
    .await;
    assert_eq!(unfollowed["changed"], true, "{unfollowed}");
    let not_there = ok(
        &f,
        "unfollow_asset",
        json!({ "symbol": "XMPL", "market": "us" }),
    )
    .await;
    assert_eq!(not_there["changed"], false);
    let id = unfollowed["change_id"].as_str().unwrap();
    let by_app = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{id}/undo"),
        None,
    )
    .await;
    assert_eq!(by_app.status, StatusCode::OK, "{}", by_app.text);
    assert_eq!(by_app.body["undone"], true);
    assert_eq!(by_app.body["reason"], Value::Null);
    assert_eq!(by_app.body["change"]["undone"]["origin"], "app");
    assert_eq!(by_app.body["change"]["asset_class"], "us_reits");
    let study = site(&f, "GET", "/api/v1/study-list", None).await;
    assert_eq!(
        find(&study.body["items"], "symbol", "XMPL")["asset_class"],
        "us_reits"
    );
    let twice = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{id}/undo"),
        None,
    )
    .await;
    assert_eq!(twice.body["undone"], false);
    assert_eq!(twice.body["reason"], "already_undone");
    let ghost = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{}/undo", uuid::Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(ghost.status, StatusCode::NOT_FOUND);

    // Adicionar: com saldo inicial e teto; de novo, recusa; Tesouro, pela chave da busca.
    let added = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "LONG3", "quantity": 10, "average_price": 9.5,
                "ceiling": { "method": "manual", "value": 12 } }),
    )
    .await;
    assert_eq!(added["changed"], true, "{added}");
    assert_eq!(added["asset_class"], "br_stocks");
    assert_eq!(added["ceiling"]["value"], 12.0);
    assert!(
        refused(&f, "add_to_portfolio", json!({ "symbol": "LONG3" }))
            .await
            .contains("já está na carteira")
    );
    assert!(
        refused(&f, "add_to_portfolio", json!({ "symbol": "TD-FICTICIO" }))
            .await
            .contains("TD-IPCA-20350515")
    );
    let on_long = site(
        &f,
        "GET",
        "/api/v1/assistants/changes?market=b3&symbol=long3",
        None,
    )
    .await;
    assert_eq!(on_long.status, StatusCode::OK, "{}", on_long.text);
    let add_change = &on_long.body[0];
    assert_eq!(add_change["action"], "add_asset");
    assert_eq!(
        add_change["after"],
        json!({ "quantity": "10", "average_price": "9.5",
                "ceiling": { "method": "manual", "value": 12.0 } })
    );
    assert!(add_change["portfolio"]["name"].is_string());
    assert_eq!(add_change["can_undo"], true);

    // Teto: muda, o mesmo de novo não muda nada.
    let ceiling = ok(
        &f,
        "set_ceiling",
        json!({ "symbol": "LONG3", "ceiling": { "method": "graham" } }),
    )
    .await;
    assert_eq!(ceiling["changed"], true, "{ceiling}");
    assert_eq!(
        ceiling["before"],
        json!({ "method": "manual", "value": 12.0 })
    );
    assert_eq!(
        ceiling["after"],
        json!({ "method": "graham", "value": null })
    );
    let same = ok(
        &f,
        "set_ceiling",
        json!({ "symbol": "LONG3", "ceiling": { "method": "graham" } }),
    )
    .await;
    assert_eq!(same["changed"], false);
    assert!(refused(
        &f,
        "set_ceiling",
        json!({ "symbol": "FORT3", "ceiling": { "method": "none" } })
    )
    .await
    .contains("não está na carteira"));
    assert!(refused(
        &f,
        "set_ceiling",
        json!({ "symbol": "LONG3", "ceiling": { "method": "nav" } })
    )
    .await
    .contains("recusou"));

    // A pessoa muda o teto depois: o desfazer pula com changed_later.
    let ceiling_id = ceiling["change_id"].as_str().unwrap().to_owned();
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    let long = find(&portfolio.body["assets"], "symbol", "LONG3")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let patched = site(
        &f,
        "PATCH",
        &format!("/api/v1/assets/{long}"),
        Some(json!({ "ceiling": { "method": "bazin" } })),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    let later = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{ceiling_id}/undo"),
        None,
    )
    .await;
    assert_eq!(later.body["undone"], false, "{}", later.text);
    assert_eq!(later.body["reason"], "changed_later");
    assert_eq!(later.body["change"]["blocked"], "changed_later");
    assert_eq!(later.body["change"]["can_undo"], false);

    // Teto escolhido pelo assistente e ainda igual: undo_last_batch volta ao de antes.
    ok(
        &f,
        "set_ceiling",
        json!({ "symbol": "LONG3", "ceiling": { "method": "none" } }),
    )
    .await;
    let back = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(back["change"]["action"], "set_ceiling", "{back}");
    assert_eq!(back["undone"], 1);
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    assert_eq!(
        find(&portfolio.body["assets"], "symbol", "LONG3")["ceiling"]["method"],
        "bazin"
    );

    // Uma compra depois da adição: o desfazer pula com has_records.
    let bought = site(
        &f,
        "POST",
        "/api/v1/transactions",
        Some(json!({ "asset_id": long, "kind": "buy", "trade_date": day(0), "quantity": 1, "unit_price": 10 })),
    )
    .await;
    assert_eq!(bought.status, StatusCode::CREATED, "{}", bought.text);
    let add_id = added["change_id"].as_str().unwrap();
    let kept = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{add_id}/undo"),
        None,
    )
    .await;
    assert_eq!(kept.body["undone"], false, "{}", kept.text);
    assert_eq!(kept.body["reason"], "has_records");
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    find(&portfolio.body["assets"], "symbol", "LONG3");

    // Adição sem lançamento depois: o desfazer tira o ativo da carteira.
    let fort = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "FORT3", "quantity": 3 }),
    )
    .await;
    let fort_id = fort["change_id"].as_str().unwrap();
    let removed = site(
        &f,
        "POST",
        &format!("/api/v1/assistants/changes/{fort_id}/undo"),
        None,
    )
    .await;
    assert_eq!(removed.body["undone"], true, "{}", removed.text);
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    assert!(portfolio.body["assets"]
        .as_array()
        .unwrap()
        .iter()
        .all(|a| a["symbol"] != "FORT3"));

    // Duas carteiras: a escrita pede qual, com os nomes.
    let renda = site(
        &f,
        "POST",
        "/api/v1/portfolios",
        Some(json!({ "name": "Renda fictícia" })),
    )
    .await;
    assert_eq!(renda.status, StatusCode::CREATED, "{}", renda.text);
    let ask = refused(&f, "add_to_portfolio", json!({ "symbol": "FORT3" })).await;
    assert!(ask.contains("Renda fictícia"), "{ask}");
    let in_renda = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "LONG3", "portfolio": "renda fictícia" }),
    )
    .await;
    assert_eq!(in_renda["portfolio"]["name"], "Renda fictícia");
    let which = refused(
        &f,
        "set_ceiling",
        json!({ "symbol": "LONG3", "ceiling": { "method": "none" } }),
    )
    .await;
    assert!(which.contains("Renda fictícia"), "{which}");

    // Todas as ações ficam no registro, e as recusas com o motivo.
    let log = outcomes(&f).await;
    for expected in [
        "refused_not_found",
        "refused_not_held",
        "refused_duplicate",
        "refused_ambiguous",
        "refused_invalid",
        "ok",
    ] {
        assert!(log.iter().any(|o| o == expected), "{expected} em {log:?}");
    }
}

#[tokio::test]
async fn the_switch_and_the_write_limit_cover_the_new_tools() {
    let db = database().await;
    let f = fixture(&db, 2).await;
    screen(&db.url, "FORT3").await;
    screen(&db.url, "LONG3").await;

    // Desligado: leitura e escrita novas recusadas.
    for (name, arguments) in [
        ("get_portfolio", json!({})),
        ("search_assets", json!({ "query": "fort3" })),
        ("follow_asset", json!({ "symbol": "FORT3" })),
        ("add_to_portfolio", json!({ "symbol": "FORT3" })),
    ] {
        assert!(
            refused(&f, name, arguments).await.contains("desligado"),
            "{name}"
        );
    }
    switch_on(&f).await;

    // Duas escritas por minuto: seguir e deixar de seguir contam; a 3ª passa.
    ok(&f, "follow_asset", json!({ "symbol": "FORT3" })).await;
    ok(&f, "unfollow_asset", json!({ "symbol": "FORT3" })).await;
    let third = refused(&f, "add_to_portfolio", json!({ "symbol": "LONG3" })).await;
    assert!(third.contains("Limite de 2"), "{third}");
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    assert_eq!(portfolio.body["assets"], json!([]), "{}", portfolio.text);
    // Ler continua valendo.
    ok(&f, "get_portfolio", json!({})).await;
    let log = outcomes(&f).await;
    assert!(log.iter().any(|o| o == "refused_rate_limit"), "{log:?}");
    assert!(log.iter().any(|o| o == "refused_disabled"), "{log:?}");
}

/// Escrita e histórico numa transação só: se o registro falha, nada muda (e a
/// nova tentativa não esbarra num "já existe"); dois desfazer ao mesmo tempo
/// desfazem uma vez; o limite de seguidos aguenta pedidos em paralelo.
#[tokio::test]
async fn assistant_writes_and_their_history_are_one_transaction() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    for symbol in ["FORT3", "LONG3"] {
        screen(&db.url, symbol).await;
    }
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    let followed = site(&f, "PUT", "/api/v1/market/follows/FORT3", None).await;
    assert_eq!(followed.status, StatusCode::NO_CONTENT, "{}", followed.text);
    add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "LONG3", "quantity": "4",
                "ceiling": { "method": "manual", "value": 20 } }),
    )
    .await;

    // O registro do histórico falha: cada escrita volta inteira.
    sqlx::raw_sql(
        "create function assistant_changes_fail() returns trigger language plpgsql as
           $$ begin raise exception 'falha de teste'; end $$;
         create trigger assistant_changes_fail before insert on assistant_changes
           for each row execute function assistant_changes_fail();",
    )
    .execute(&pool)
    .await
    .unwrap();
    for (name, arguments) in [
        ("follow_asset", json!({ "symbol": "LONG3" })),
        (
            "follow_asset",
            json!({ "symbol": "XMPL", "market": "us", "asset_class": "us_reits" }),
        ),
        ("unfollow_asset", json!({ "symbol": "FORT3" })),
        (
            "add_to_portfolio",
            json!({ "symbol": "FORT3", "quantity": 3, "average_price": 7 }),
        ),
        (
            "set_ceiling",
            json!({ "symbol": "LONG3", "ceiling": { "method": "graham" } }),
        ),
    ] {
        let result = tool(&f.router, &f.mcp(), name, arguments).await;
        assert_eq!(result["isError"], true, "{name}: {result}");
    }
    let follows = site(&f, "GET", "/api/v1/market/follows", None).await;
    let symbols: Vec<&str> = follows.body["follows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["symbol"].as_str().unwrap())
        .collect();
    assert_eq!(symbols, vec!["FORT3"], "{}", follows.text);
    let study = site(&f, "GET", "/api/v1/study-list", None).await;
    assert_eq!(study.body["items"], json!([]), "{}", study.text);
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    let assets = portfolio.body["assets"].as_array().unwrap();
    assert_eq!(assets.len(), 1, "{}", portfolio.text);
    let ceiling = &assets[0]["ceiling"];
    assert_eq!(ceiling["method"], "manual", "o teto ficou o de antes");
    assert_eq!(ceiling["value"], 20.0);
    let (book,): (i64,) =
        sqlx::query_as("select count(*) from transactions where symbol = 'FORT3'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(book, 0, "nem o saldo inicial da adição ficou");
    let (history,): (i64,) = sqlx::query_as("select count(*) from assistant_changes")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(history, 0);

    // Sem a falha, a mesma adição entra: nada ficou pela metade.
    sqlx::raw_sql(
        "drop trigger assistant_changes_fail on assistant_changes;
         drop function assistant_changes_fail();",
    )
    .execute(&pool)
    .await
    .unwrap();
    let added = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "FORT3", "quantity": 3, "average_price": 7 }),
    )
    .await;
    assert_eq!(added["changed"], true, "{added}");

    // Dois desfazer da mesma ação ao mesmo tempo: um desfaz, o outro não.
    let unfollowed = ok(&f, "unfollow_asset", json!({ "symbol": "FORT3" })).await;
    let id = change_id(&unfollowed);
    let uri = format!("/api/v1/assistants/changes/{id}/undo");
    let (one, two) = tokio::join!(site(&f, "POST", &uri, None), site(&f, "POST", &uri, None));
    let mut undone: Vec<bool> = [&one, &two]
        .iter()
        .map(|r| r.body["undone"].as_bool().unwrap())
        .collect();
    undone.sort_unstable();
    assert_eq!(undone, vec![false, true], "{} / {}", one.text, two.text);
    let late = if one.body["undone"] == true {
        &two
    } else {
        &one
    };
    assert_eq!(late.body["reason"], "already_undone", "{}", late.text);
    let follows = site(&f, "GET", "/api/v1/market/follows", None).await;
    find(&follows.body["follows"], "symbol", "FORT3");

    // Um desfazer pulado não marca nada: a ação segue aberta.
    let follow_long = ok(&f, "follow_asset", json!({ "symbol": "LONG3" })).await;
    let long_id = change_id(&follow_long);
    let gone = site(&f, "DELETE", "/api/v1/market/follows/LONG3", None).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT, "{}", gone.text);
    let skipped = undo_by_app(&f, &long_id).await;
    assert_eq!(skipped.body["undone"], false);
    assert_eq!(skipped.body["change"]["undone"], Value::Null);
    let (marked,): (bool,) =
        sqlx::query_as("select undone_at is not null from assistant_changes where id = $1")
            .bind(uuid::Uuid::parse_str(&long_id).unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!marked);

    // O limite de seguidos com pedidos em paralelo (outra pessoa): só um
    // passa do 199.
    let other = db.store.ensure_user("paralelo@teste.local").await.unwrap();
    sqlx::query(
        "insert into market_follows (user_id, symbol, created_at)
         select $1, 'F' || lpad(g::text, 3, '0') || '3', now() from generate_series(1, 199) g",
    )
    .bind(other)
    .execute(&pool)
    .await
    .unwrap();
    let now = time::OffsetDateTime::now_utc();
    let tries =
        futures_util::future::join_all(["PARA3", "PARB3", "PARC3", "PARD3"].map(|symbol| {
            db.store
                .follow_symbol(other, symbol, now, prumo::follows::MAX_FOLLOWS, None)
        }))
        .await;
    let added = tries
        .iter()
        .filter(|t| matches!(t, Ok(prumo::store::ListAdd::Added)))
        .count();
    assert_eq!(added, 1, "{tries:?}");
    let (total,): (i64,) = sqlx::query_as("select count(*) from market_follows where user_id = $1")
        .bind(other)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(total, 200);

    // Apagar um ativo ou uma carteira não varre o histórico inteiro.
    let indexes: Vec<(String,)> = sqlx::query_as(
        "select indexdef from pg_indexes where tablename = 'assistant_changes' order by indexname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let indexes: Vec<String> = indexes.into_iter().map(|(d,)| d).collect();
    for wanted in [
        "(asset_id) WHERE (asset_id IS NOT NULL)",
        "(portfolio_id) WHERE (portfolio_id IS NOT NULL)",
    ] {
        assert!(
            indexes.iter().any(|d| d.ends_with(wanted)),
            "{wanted} em {indexes:?}"
        );
    }

    // Um desfazer abandonado no meio (o pedido caiu enquanto voltava a ação):
    // nada fica marcado como desfeito sem ter voltado. Por último, porque a
    // transação abandonada segura a pessoa até a conexão ser limpa.
    let user = db.store.ensure_user(EMAIL).await.unwrap();
    let follow_again = ok(&f, "follow_asset", json!({ "symbol": "LONG3" })).await;
    let again_id = uuid::Uuid::parse_str(&change_id(&follow_again)).unwrap();
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("select 1 from market_follows where user_id = $1 and symbol = 'LONG3' for update")
        .bind(user)
        .execute(&mut *holder)
        .await
        .unwrap();
    let dropped = tokio::time::timeout(
        std::time::Duration::from_millis(500),
        db.store.undo_assistant_change(
            user,
            again_id,
            prumo::domain::answers::Origin::App,
            time::OffsetDateTime::now_utc(),
        ),
    )
    .await;
    assert!(dropped.is_err(), "o desfazer devia esperar a trava");
    holder.rollback().await.unwrap();
    let (marked, still): (bool, bool) = sqlx::query_as(
        "select c.undone_at is not null,
                exists (select 1 from market_follows m
                         where m.user_id = c.user_id and m.symbol = 'LONG3')
           from assistant_changes c where c.id = $1",
    )
    .bind(again_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!marked, "nada marcado como desfeito");
    assert!(still, "e o seguir continua");
}

/// O desfazer não passa por cima do que a pessoa fez depois: seguir de novo
/// pela tela, editar o ativo ou o saldo inicial; desfazer a adição leva o
/// saldo inicial junto (sem posição fantasma no IR); o teto de valor próprio
/// guarda as casas do banco; o `undo_last_batch` passa pelas mudanças que não
/// se desfazem mais e as lista; e o nome da carteira não vira palpite.
#[tokio::test]
async fn undo_respects_what_the_person_did_later() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    for symbol in ["OLDF3", "FORT3", "LONG3", "MOLD3", "DEMO3"] {
        screen(&db.url, symbol).await;
    }
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();

    // A ação mais antiga, que ninguém mexe depois.
    let oldest = ok(&f, "follow_asset", json!({ "symbol": "OLDF3" })).await;
    let oldest_id = change_id(&oldest);

    // Seguir do assistente; a pessoa deixa de seguir e segue de novo: o
    // seguir agora é dela, o desfazer pula.
    let follow = ok(&f, "follow_asset", json!({ "symbol": "FORT3" })).await;
    for method in ["DELETE", "PUT"] {
        let reply = site(&f, method, "/api/v1/market/follows/FORT3", None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.text);
    }
    let kept = undo_by_app(&f, &change_id(&follow)).await;
    assert_eq!(kept.body["undone"], false, "{}", kept.text);
    assert_eq!(kept.body["reason"], "changed_later");
    let follows = site(&f, "GET", "/api/v1/market/follows", None).await;
    find(&follows.body["follows"], "symbol", "FORT3");

    // O mesmo na lista de estudo dos EUA.
    let listed = ok(
        &f,
        "follow_asset",
        json!({ "symbol": "XMPL", "market": "us" }),
    )
    .await;
    let out = site(&f, "DELETE", "/api/v1/study-list/XMPL", None).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT, "{}", out.text);
    let back = site(
        &f,
        "POST",
        "/api/v1/study-list",
        Some(json!({ "symbol": "XMPL", "asset_class": "intl_stocks" })),
    )
    .await;
    assert_eq!(back.status, StatusCode::CREATED, "{}", back.text);
    let kept = undo_by_app(&f, &change_id(&listed)).await;
    assert_eq!(kept.body["reason"], "changed_later", "{}", kept.text);
    let study = site(&f, "GET", "/api/v1/study-list", None).await;
    find(&study.body["items"], "symbol", "XMPL");

    // Deixar de seguir com outra ação do assistente depois no mesmo papel:
    // só a mais nova se desfaz.
    let mine = site(&f, "PUT", "/api/v1/market/follows/LONG3", None).await;
    assert_eq!(mine.status, StatusCode::NO_CONTENT, "{}", mine.text);
    let first = ok(&f, "unfollow_asset", json!({ "symbol": "LONG3" })).await;
    ok(&f, "follow_asset", json!({ "symbol": "LONG3" })).await;
    let last = ok(&f, "unfollow_asset", json!({ "symbol": "LONG3" })).await;
    let older = undo_by_app(&f, &change_id(&first)).await;
    assert_eq!(older.body["reason"], "changed_later", "{}", older.text);
    let newest = undo_by_app(&f, &change_id(&last)).await;
    assert_eq!(newest.body["undone"], true, "{}", newest.text);
    let follows = site(&f, "GET", "/api/v1/market/follows", None).await;
    find(&follows.body["follows"], "symbol", "LONG3");

    // Adicionar; a pessoa troca o nome: o desfazer pula e o ativo fica.
    let added = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "MOLD3", "quantity": 10, "average_price": 9.5 }),
    )
    .await;
    let add_id = change_id(&added);
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    let mold = find(&portfolio.body["assets"], "symbol", "MOLD3").clone();
    let mold_id = mold["id"].as_str().unwrap().to_owned();
    let name = mold["display_name"].as_str().unwrap().to_owned();
    let renamed = site(
        &f,
        "PATCH",
        &format!("/api/v1/assets/{mold_id}"),
        Some(json!({ "display_name": "Nome escolhido pela pessoa" })),
    )
    .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.text);
    let kept = undo_by_app(&f, &add_id).await;
    assert_eq!(kept.body["undone"], false, "{}", kept.text);
    assert_eq!(kept.body["reason"], "changed_later");
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    assert_eq!(
        find(&portfolio.body["assets"], "symbol", "MOLD3")["display_name"],
        "Nome escolhido pela pessoa"
    );

    // Com o nome de volta, o ativo está como a adição o deixou: o desfazer
    // tira o ativo e o saldo inicial que ela gravou (nada sobra no livro nem
    // no IR).
    let restored = site(
        &f,
        "PATCH",
        &format!("/api/v1/assets/{mold_id}"),
        Some(json!({ "display_name": name })),
    )
    .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    // Uma migração futura que soma colunas ao ativo e ao livro não faz a
    // adição antiga parecer mudada: o retrato é de colunas nomeadas.
    sqlx::raw_sql(
        "alter table assets add column future_note text not null default 'nova';
         alter table transactions add column future_flag boolean not null default true;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let removed = undo_by_app(&f, &add_id).await;
    assert_eq!(removed.body["undone"], true, "{}", removed.text);
    let (book,): (i64,) =
        sqlx::query_as("select count(*) from transactions where symbol = 'MOLD3'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(book, 0, "o saldo inicial da adição saiu junto");
    let year = time::OffsetDateTime::now_utc().year();
    let irpf = site(&f, "GET", &format!("/api/v1/tax/irpf/{year}"), None).await;
    assert_eq!(irpf.status, StatusCode::OK, "{}", irpf.text);
    assert!(
        irpf.body["assets"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["symbol"] != "MOLD3"),
        "{}",
        irpf.text
    );

    // A pessoa corrige a quantidade do saldo inicial: o desfazer pula.
    let demo = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "DEMO3", "quantity": 10 }),
    )
    .await;
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    let demo_asset = find(&portfolio.body["assets"], "symbol", "DEMO3")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let opening = site(
        &f,
        "GET",
        &format!("/api/v1/transactions?asset_id={demo_asset}"),
        None,
    )
    .await;
    let opening_id = opening.body[0]["id"].as_str().unwrap().to_owned();
    let fixed = site(
        &f,
        "PATCH",
        &format!("/api/v1/transactions/{opening_id}"),
        Some(json!({ "quantity": 12 })),
    )
    .await;
    assert_eq!(fixed.status, StatusCode::OK, "{}", fixed.text);
    let kept = undo_by_app(&f, &change_id(&demo)).await;
    assert_eq!(kept.body["reason"], "changed_later", "{}", kept.text);

    // Teto de valor próprio com mais casas que o banco: o depois é o
    // gravado, o mesmo valor de novo não muda nada, e o desfazer volta.
    let precise = ok(
        &f,
        "set_ceiling",
        json!({ "symbol": "DEMO3", "ceiling": { "method": "manual", "value": 12.123456789 } }),
    )
    .await;
    assert_eq!(precise["changed"], true, "{precise}");
    assert_eq!(precise["after"]["value"], 12.12345679);
    let again = ok(
        &f,
        "set_ceiling",
        json!({ "symbol": "DEMO3", "ceiling": { "method": "manual", "value": 12.123456789 } }),
    )
    .await;
    assert_eq!(again["changed"], false, "{again}");
    let on_demo = site(
        &f,
        "GET",
        "/api/v1/assistants/changes?market=b3&symbol=DEMO3",
        None,
    )
    .await;
    assert_eq!(on_demo.body[0]["action"], "set_ceiling");
    assert_eq!(on_demo.body[0]["can_undo"], true, "{}", on_demo.text);
    let back = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(back["change"]["action"], "set_ceiling", "{back}");
    assert_eq!(back["undone"], 1);
    assert!(back.get("passed_over").is_none(), "{back}");

    // Um lote de respostas que a pessoa trocou inteiro depois.
    let q = question(&f, "Pergunta fictícia de teste?").await;
    let answered = ok(
        &f,
        "answer_questions",
        json!({ "symbol": "FORT3", "answers": [{ "question_id": q, "answer": "yes" }] }),
    )
    .await;
    let batch = answered["batch_id"].as_str().unwrap().to_owned();
    site(
        &f,
        "PUT",
        &format!("/api/v1/market/assets/FORT3/answers/{q}"),
        Some(json!({ "answer": false })),
    )
    .await;

    // O teto escolhido pelo assistente e trocado pela pessoa depois.
    let graham = ok(
        &f,
        "set_ceiling",
        json!({ "symbol": "DEMO3", "ceiling": { "method": "graham" } }),
    )
    .await;
    let patched = site(
        &f,
        "PATCH",
        &format!("/api/v1/assets/{demo_asset}"),
        Some(json!({ "ceiling": { "method": "bazin" } })),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);

    // undo_last_batch para na mais nova que não se desfaz: nada desfaz, diz
    // qual é e por quê, e nunca desfaz uma mais antiga no lugar dela.
    let held = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(held["undone"], 0, "{held}");
    assert_eq!(held["kind"], "change");
    assert_eq!(held["reason"], "changed_later");
    assert_eq!(held["change"]["id"], change_id(&graham).as_str());
    let message = held["message"].as_str().unwrap();
    assert!(
        message.starts_with("Nada foi desfeito em DEMO3 (teto)"),
        "{message}"
    );
    assert!(message.contains("passe change com o id dela"), "{message}");
    assert!(held.get("passed_over").is_none(), "{held}");
    let follows = site(&f, "GET", "/api/v1/market/follows", None).await;
    find(&follows.body["follows"], "symbol", "OLDF3");
    let again = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(
        again["change"]["id"],
        change_id(&graham).as_str(),
        "{again}"
    );
    assert_eq!(again["undone"], 0);

    // Pelo id: o lote que a pessoa trocou inteiro diz isso e nada desfaz.
    let answers = ok(&f, "undo_last_batch", json!({ "change": &batch })).await;
    assert_eq!(answers["kind"], "answers", "{answers}");
    assert_eq!(answers["undone"], 0);
    assert_eq!(answers["reason"], "changed_later");
    assert_eq!(answers["batch"]["batch_id"], batch.as_str());
    assert!(answers["message"]
        .as_str()
        .unwrap()
        .starts_with("Nada foi desfeito: as respostas de FORT3 mudaram depois"));
    assert_eq!(my_answer(&f, &q).await, false);

    // Pelo id, a mais antiga, que ainda se desfaz.
    let undone = ok(&f, "undo_last_batch", json!({ "change": &oldest_id })).await;
    assert_eq!(undone["undone"], 1, "{undone}");
    assert_eq!(undone["change"]["id"], oldest_id.as_str());
    assert_eq!(undone["change"]["action"], "follow");
    let follows = site(&f, "GET", "/api/v1/market/follows", None).await;
    assert!(follows.body["follows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|s| s["symbol"] != "OLDF3"));

    // A mesma de novo: já desfeita, nada muda.
    let twice = ok(&f, "undo_last_batch", json!({ "change": &oldest_id })).await;
    assert_eq!(twice["undone"], 0, "{twice}");
    assert_eq!(twice["reason"], "already_undone");

    // Id que não é de mudança do assistente: recusa.
    let unknown = refused(
        &f,
        "undo_last_batch",
        json!({ "change": "00000000-0000-0000-0000-00000000abcd" }),
    )
    .await;
    assert!(unknown.contains("change_id"), "{unknown}");
    let malformed = refused(&f, "undo_last_batch", json!({ "change": "carteira" })).await;
    assert!(malformed.starts_with("Argumentos inválidos"), "{malformed}");

    // Nomes de carteira que só mudam nas maiúsculas: o exato vale; sem
    // exato, recusa com os nomes em vez de escolher uma.
    for name in ["Caixa fictícia", "caixa fictícia"] {
        let created = site(
            &f,
            "POST",
            "/api/v1/portfolios",
            Some(json!({ "name": name })),
        )
        .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    }
    let guess = refused(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "FORT3", "portfolio": "CAIXA FICTÍCIA" }),
    )
    .await;
    assert!(guess.contains("Caixa fictícia, caixa fictícia"), "{guess}");
    let exact = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "FORT3", "portfolio": "caixa fictícia" }),
    )
    .await;
    assert_eq!(exact["portfolio"]["name"], "caixa fictícia");
}

/// Desfazer uma mudança mais antiga nunca passa por cima de uma mais nova do
/// assistente, ainda aberta, no mesmo alvo — mesmo quando a pessoa voltou ao
/// valor que a antiga deixou: o teto (duas trocas), as respostas (dois lotes
/// na mesma pergunta) e a adição com um teto do assistente depois. Vale pela
/// tela e pelo `undo_last_batch`; desfeita a mais nova, a antiga volta a se
/// desfazer, na ordem.
#[tokio::test]
async fn undo_never_jumps_over_a_newer_assistant_change() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    for symbol in ["FORT3", "LONG3", "DEMO3"] {
        screen(&db.url, symbol).await;
    }

    // Teto: o assistente troca nenhum → Bazin (A) e Bazin → Graham (B); a
    // pessoa volta a Bazin. Desfazer A pela tela pula: B está aberta.
    let long = add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "LONG3", "quantity": "4" }),
    )
    .await;
    let set = |method: &str| json!({ "symbol": "LONG3", "ceiling": { "method": method } });
    let ceiling_a = ok(&f, "set_ceiling", set("bazin")).await;
    let ceiling_b = ok(&f, "set_ceiling", set("graham")).await;
    patch_ceiling(&f, &long, json!({ "method": "bazin" })).await;
    let held = undo_by_app(&f, &change_id(&ceiling_a)).await;
    assert_eq!(held.body["undone"], false, "{}", held.text);
    assert_eq!(held.body["reason"], "changed_later");
    assert_eq!(held.body["change"]["can_undo"], false);

    // Respostas: o lote A diz sim, o lote B diz não, a pessoa volta ao sim.
    // Desfazer A pela tela pula a pergunta (B está aberto).
    let followed = site(&f, "PUT", "/api/v1/market/follows/FORT3", None).await;
    assert_eq!(followed.status, StatusCode::NO_CONTENT, "{}", followed.text);
    let q = question(&f, "Pergunta fictícia de teste?").await;
    let answer = |value: &str| json!({ "symbol": "FORT3", "answers": [{ "question_id": q, "answer": value }] });
    let batch_a = ok(&f, "answer_questions", answer("yes")).await["batch_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let batch_b = ok(&f, "answer_questions", answer("no")).await["batch_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let back = site(
        &f,
        "PUT",
        &format!("/api/v1/market/assets/FORT3/answers/{q}"),
        Some(json!({ "answer": true })),
    )
    .await;
    assert!(back.status.is_success(), "{}", back.text);
    let by_app = site(
        &f,
        "POST",
        "/api/v1/market/answers/undo",
        Some(json!({ "batch_id": batch_a })),
    )
    .await;
    assert_eq!(by_app.status, StatusCode::OK, "{}", by_app.text);
    assert_eq!(by_app.body["undone"], 0);
    assert_eq!(by_app.body["skipped"], 1);
    assert_eq!(my_answer(&f, &q).await, true, "a resposta da pessoa fica");

    // Adição (sem teto) e teto do assistente depois; a pessoa tira o teto: o
    // ativo está como a adição deixou, mas o teto do assistente está aberto.
    let add = ok(
        &f,
        "add_to_portfolio",
        json!({ "symbol": "DEMO3", "quantity": 5 }),
    )
    .await;
    let demo_ceiling = ok(
        &f,
        "set_ceiling",
        json!({ "symbol": "DEMO3", "ceiling": { "method": "graham" } }),
    )
    .await;
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    let demo = find(&portfolio.body["assets"], "symbol", "DEMO3")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    patch_ceiling(&f, &demo, Value::Null).await;
    assert_eq!(ceiling_of(&f, "DEMO3").await, "none");
    let kept = undo_by_app(&f, &change_id(&add)).await;
    assert_eq!(kept.body["reason"], "changed_later", "{}", kept.text);

    // O undo_last_batch para na mais nova (o teto de DEMO3, que a pessoa
    // tirou) e nada muda: nunca passa por cima dela.
    let nothing = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(nothing["undone"], 0, "{nothing}");
    assert_eq!(
        nothing["change"]["id"],
        change_id(&demo_ceiling).as_str(),
        "{nothing}"
    );
    assert_eq!(nothing["reason"], "changed_later");
    assert_eq!(ceiling_of(&f, "LONG3").await, "bazin");
    let portfolio = site(&f, "GET", "/api/v1/portfolio", None).await;
    find(&portfolio.body["assets"], "symbol", "DEMO3");
    assert_eq!(my_answer(&f, &q).await, true);

    // Pelo id, as mais antigas seguem a mesma regra: o teto A com B aberta não
    // se desfaz; o lote B (a pessoa voltou ao sim) e o A (com o B aberto)
    // também não.
    let held_a = ok(
        &f,
        "undo_last_batch",
        json!({ "change": change_id(&ceiling_a) }),
    )
    .await;
    assert_eq!(held_a["undone"], 0, "{held_a}");
    assert_eq!(held_a["reason"], "changed_later");
    for batch in [&batch_b, &batch_a] {
        let held = ok(&f, "undo_last_batch", json!({ "change": batch })).await;
        assert_eq!(held["undone"], 0, "{held}");
        assert_eq!(held["kind"], "answers");
    }
    assert_eq!(my_answer(&f, &q).await, true);

    // A pessoa volta o teto de LONG3 ao Graham de B: B se desfaz pelo id
    // (volta ao Bazin de A); com B desfeita, A também se desfaz (volta a
    // nenhum).
    patch_ceiling(&f, &long, json!({ "method": "graham" })).await;
    let undo_b = ok(
        &f,
        "undo_last_batch",
        json!({ "change": change_id(&ceiling_b) }),
    )
    .await;
    assert_eq!(undo_b["undone"], 1, "{undo_b}");
    assert_eq!(undo_b["change"]["id"], change_id(&ceiling_b).as_str());
    assert_eq!(ceiling_of(&f, "LONG3").await, "bazin");
    let undo_a = ok(
        &f,
        "undo_last_batch",
        json!({ "change": change_id(&ceiling_a) }),
    )
    .await;
    assert_eq!(undo_a["undone"], 1, "{undo_a}");
    assert_eq!(undo_a["change"]["id"], change_id(&ceiling_a).as_str());
    assert_eq!(ceiling_of(&f, "LONG3").await, "none");
}

/// A pessoa escolhe o teto pela tela (`null` tira).
async fn patch_ceiling(f: &Fixture, asset: &str, ceiling: Value) {
    let patched = site(
        f,
        "PATCH",
        &format!("/api/v1/assets/{asset}"),
        Some(json!({ "ceiling": ceiling })),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
}

/// O método do teto de hoje do ativo da carteira (`none` sem teto).
async fn ceiling_of(f: &Fixture, symbol: &str) -> String {
    let portfolio = site(f, "GET", "/api/v1/portfolio", None).await;
    find(&portfolio.body["assets"], "symbol", symbol)["ceiling"]["method"]
        .as_str()
        .unwrap_or("none")
        .to_owned()
}

/// A resposta da pessoa de agora numa pergunta de FORT3.
async fn my_answer(f: &Fixture, question: &str) -> Value {
    let page = site(f, "GET", "/api/v1/market/assets/FORT3/answers", None).await;
    find(&page.body["questions"], "question_id", question)["mine"]["answer"].clone()
}

/// Uma tabela do Rastreador com o retorno no período, por SQL, no pregão de
/// 30/11/2026 (frações; papéis e números inventados): no ano, BANC4 0,15,
/// CRED3 0,20 (0,18 pelo preço), POUP3 0,05, FORT3 0,12 (Bens Industriais);
/// em 12 meses, 0,25, 0,10, 0,40 e 0,30; o NOVO3 estreou depois das duas
/// datas-base. Índices no ano / 12 meses: IBOV 0,10 / 0,20, CDI 0,13 / 0,14;
/// os outros, 0,05 / 0,08.
async fn returns_market(url: &str) {
    let pool = sqlx::PgPool::connect(url).await.unwrap();
    sqlx::query(
        "insert into market_screen (symbol, kind, issuer, isin, name, price, price_date, sessions,
                                    sector, computed_at)
         select s, 'stock', left(s, 4), 'BR' || s, n, 10, '2026-11-30', 30, sec, now()
           from (values ('BANC4', 'BANCO FICTICIO', 'Financeiro'),
                        ('CRED3', 'CREDITO FICTICIO', 'Financeiro'),
                        ('POUP3', 'POUPANCA FICTICIA', 'Financeiro'),
                        ('NOVO3', 'NOVO FICTICIO', 'Financeiro'),
                        ('FORT3', 'FORTE FICTICIA', 'Bens Industriais')) as v (s, n, sec)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into market_screen_runs (id, computed_at, session) values (true, now(), '2026-11-30')
         on conflict (id) do update set computed_at = now(), session = '2026-11-30'",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into market_returns (symbol, isin, period, base_date, end_date, base_price_date,
                                     base_close, price_date, close, split_factor, dividends,
                                     price_return, total_return, gaps, computed_at)
         select s, 'BR' || s, p, b, '2026-11-30', case when t is null then null else bp end,
                10, case when t is null then null else '2026-11-30'::date end, 11, 1, 0.2, pr, t,
                case when t is null
                     then '{\"price_return\": \"listed_after_base_date\",
                            \"total_return\": \"listed_after_base_date\"}'
                     else '{}' end::jsonb,
                now()
           from (values ('BANC4', 'ytd', 0.12, 0.15), ('CRED3', 'ytd', 0.18, 0.20),
                        ('POUP3', 'ytd', 0.03, 0.05), ('FORT3', 'ytd', 0.10, 0.12),
                        ('NOVO3', 'ytd', null, null),
                        ('BANC4', '12m', 0.20, 0.25), ('CRED3', '12m', 0.08, 0.10),
                        ('POUP3', '12m', 0.35, 0.40), ('FORT3', '12m', 0.26, 0.30),
                        ('NOVO3', '12m', null, null)) as v (s, p, pr, t)
           join (values ('ytd', '2025-12-31'::date, '2025-12-30'::date),
                        ('12m', '2025-11-30'::date, '2025-11-28'::date)) as w (wp, b, bp)
             on w.wp = v.p",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into market_benchmark_returns (benchmark, period, base_date, end_date, value_as_of,
                                               total_return, computed_at)
         select c, p, b, '2026-11-30', '2026-11-30',
                case c when 'ibov' then iy when 'cdi' then cy else 0.05 end
                  * case p when 'ytd' then 1 else 0 end
                + case c when 'ibov' then it when 'cdi' then ct else 0.08 end
                  * case p when '12m' then 1 else 0 end,
                now()
           from unnest(array['ibov', 'ifix', 'smll', 'idiv', 'ibxx', 'cdi']) as c,
                (values ('ytd', '2025-12-31'::date), ('12m', '2025-11-30'::date)) as w (p, b),
                (values (0.10, 0.20, 0.13, 0.14)) as r (iy, it, cy, ct)",
    )
    .execute(&pool)
    .await
    .unwrap();
}

/// O assistente pergunta pelo retorno no período: os bancos acima de um banco
/// no ano (o exemplo da ferramenta), acima de vários ao mesmo tempo, o
/// benchmark do pedido no lugar do guardado, a recusa com o motivo e o bloco
/// de retornos do perfil.
#[tokio::test]
async fn the_assistant_screens_by_the_period_return_and_the_benchmark() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    returns_market(&db.url).await;

    let banks = ok(
        &f,
        "screen_assets",
        json!({ "universe": "stocks", "period": "ytd", "sectors": ["Financeiro"],
                "benchmark": "BANC4", "ranges": { "excess_return": { "min": 0 } } }),
    )
    .await;
    let symbols = |page: &Value| -> Vec<String> {
        page["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["symbol"].as_str().unwrap().to_owned())
            .collect()
    };
    // Com a faixa no excess_return, o benchmark sai do resultado.
    assert_eq!(symbols(&banks), vec!["CRED3"], "{banks}");
    assert_eq!(banks["total"], 1);
    assert_eq!(
        banks["period"],
        json!({ "code": "ytd", "base_date": "2025-12-31", "base_session": "2025-12-30",
                "end_date": "2026-11-30" })
    );
    assert_eq!(banks["benchmarks"][0]["code"], "BANC4");
    assert_eq!(banks["benchmarks"][0]["label"], "BANCO FICTICIO");
    assert_eq!(banks["benchmarks"][0]["kind"], "asset");
    assert_eq!(banks["benchmarks"][0]["total_return"], 0.15);
    // Sem a faixa, ele fica na lista, marcado, com folga zero.
    let all_banks = ok(
        &f,
        "screen_assets",
        json!({ "universe": "stocks", "period": "ytd", "sectors": ["Financeiro"],
                "benchmark": "BANC4" }),
    )
    .await;
    let bank = find(&all_banks["rows"], "symbol", "BANC4");
    assert_eq!(bank["is_benchmark"], true);
    assert_eq!(bank["indicators"]["excess_return"], 0.0);
    let cred = find(&banks["rows"], "symbol", "CRED3");
    assert_eq!(cred["indicators"]["total_return"], 0.2);
    assert_eq!(
        cred["return_dates"],
        json!({ "base": "2025-12-30", "end": "2026-11-30" })
    );

    // Acima do Ibovespa e do CDI em 12 meses (a folga é sobre o maior, 0,20).
    let both = ok(
        &f,
        "screen_assets",
        json!({ "universe": "stocks", "beat": ["IBOV", "CDI"],
                "ranges": { "excess_return": { "min": 0 } }, "sort": "excess_return",
                "direction": "desc" }),
    )
    .await;
    assert_eq!(symbols(&both), vec!["POUP3", "FORT3", "BANC4"], "{both}");
    assert_eq!(both["period"]["code"], "12m");
    let novo = ok(&f, "screen_assets", json!({ "universe": "stocks" })).await;
    let novo = find(&novo["rows"], "symbol", "NOVO3");
    assert_eq!(novo["gaps"]["excess_return"], "listed_after_base_date");
    assert_eq!(novo["return_dates"], Value::Null);
    assert_eq!(novo["stale_price"], false);
    // O fechamento de 19/11 está 6 pregões atrás do da tabela (30/11; o
    // feriado de 20/11 não conta): preço antigo.
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    sqlx::query("update market_screen set price_date = '2026-11-19' where symbol = 'NOVO3'")
        .execute(&pool)
        .await
        .unwrap();
    let page = ok(&f, "screen_assets", json!({ "universe": "stocks" })).await;
    assert_eq!(find(&page["rows"], "symbol", "NOVO3")["stale_price"], true);
    assert_eq!(find(&page["rows"], "symbol", "CRED3")["stale_price"], false);

    // O filtro guardado com beat; o benchmark do pedido fica no lugar dele.
    let saved = site(
        &f,
        "POST",
        "/api/v1/market/screens",
        Some(json!({ "name": "Acima de tudo", "criteria": {
            "universe": "stocks", "beat": ["IBOV", "CDI"],
            "ranges": { "excess_return": { "min": 0 } } } })),
    )
    .await;
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.text);
    let over = ok(
        &f,
        "screen_assets",
        json!({ "saved_screen": "Acima de tudo", "benchmark": "CRED3" }),
    )
    .await;
    assert_eq!(over["benchmarks"].as_array().unwrap().len(), 1, "{over}");
    assert_eq!(over["benchmarks"][0]["code"], "CRED3");

    for (arguments, says) in [
        (
            json!({ "universe": "stocks", "benchmark": "XPTO3" }),
            "XPTO3",
        ),
        (
            json!({ "universe": "stocks", "period": "ytd", "benchmark": "NOVO3" }),
            "estreou na bolsa depois da data-base",
        ),
        (
            json!({ "universe": "stocks", "benchmark": "IBOV", "beat": ["CDI"] }),
            "nao os dois",
        ),
    ] {
        let text = refused(&f, "screen_assets", arguments.clone()).await;
        assert!(text.contains(says), "{arguments}: {text}");
    }

    // O perfil: os dois períodos, contra o Ibovespa (a classe).
    let profile = ok(&f, "get_asset_profile", json!({ "symbol": "CRED3" })).await;
    let ytd = &profile["returns"]["ytd"];
    assert_eq!(ytd["price_return"], 0.18, "{profile}");
    assert_eq!(ytd["total_return"], 0.2);
    assert_eq!(ytd["excess_return"], 0.1);
    assert_eq!(ytd["base_price_date"], "2025-12-30");
    assert_eq!(ytd["benchmark"]["code"], "IBOV");
    assert_eq!(ytd["benchmark"]["total_return"], 0.1);
    assert_eq!(ytd["gaps"], json!({}));
    assert_eq!(profile["returns"]["12m"]["excess_return"], -0.1);
    // Retorno gravado sem a lista dos proventos (uma versão anterior): o
    // número fica, a lista é nula.
    assert_eq!(ytd["dividends"], 0.2);
    assert_eq!(ytd["dividends_used"], Value::Null);
    // Com a lista que a conta guardou: em ordem, uma linha por parcela.
    sqlx::query(
        "update market_returns set dividend_items = '[
            {\"source\": \"b3\", \"label\": \"DIVIDENDO\", \"record_date\": \"2026-06-10\",
             \"ex_date\": \"2026-06-11\", \"rate\": \"0.1\", \"amount\": \"0.1\",
             \"pay_date\": \"2026-06-30\"},
            {\"source\": \"b3\", \"label\": \"DIVIDENDO\", \"record_date\": \"2026-06-10\",
             \"ex_date\": \"2026-06-11\", \"rate\": \"0.1\", \"amount\": \"0.1\",
             \"pay_date\": \"2026-12-30\"}]'::jsonb
          where symbol = 'CRED3' and period = 'ytd'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let profile = ok(&f, "get_asset_profile", json!({ "symbol": "CRED3" })).await;
    assert_eq!(
        profile["returns"]["ytd"]["dividends_used"],
        json!({ "total": 0.2, "items": [
            { "source": "b3", "label": "DIVIDENDO", "record_date": "2026-06-10",
              "ex_date": "2026-06-11", "rate": 0.1, "amount": 0.1, "pay_date": "2026-06-30" },
            { "source": "b3", "label": "DIVIDENDO", "record_date": "2026-06-10",
              "ex_date": "2026-06-11", "rate": 0.1, "amount": 0.1, "pay_date": "2026-12-30" }
        ] })
    );
    let novo = ok(&f, "get_asset_profile", json!({ "symbol": "NOVO3" })).await;
    assert_eq!(
        novo["returns"]["12m"]["gaps"]["total_return"],
        "listed_after_base_date"
    );
    assert_eq!(novo["returns"]["12m"]["total_return"], Value::Null);
}

/// Depois de uma volta de versão, o histórico pode ter linhas que esta versão
/// não conhece: uma ação nova, com mercado e símbolo nulos ou de outro
/// mercado. A Atividade (com as ordens), a página do ativo, o desfazer pela
/// tela e o `undo_last_batch` respondem: elas aparecem com o código, sem antes
/// nem depois, e nunca se desfazem aqui (`newer_version`); a ação mais nova de
/// outra versão no mesmo ativo segura a adição mais antiga; o resto segue se
/// desfazendo.
#[tokio::test]
async fn changes_of_a_newer_version_are_read_and_never_undone() {
    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;
    screen(&db.url, "FORT3").await;
    let follow = change_id(&ok(&f, "follow_asset", json!({ "symbol": "FORT3" })).await);
    let add = change_id(&ok(&f, "add_to_portfolio", json!({ "symbol": "FORT3" })).await);

    // O banco como a migração de uma versão mais nova o deixaria, com as
    // linhas que ela grava.
    let pool = sqlx::PgPool::connect(&db.url).await.unwrap();
    for sql in [
        "alter table assistant_changes drop constraint assistant_changes_action_check",
        "alter table assistant_changes drop constraint assistant_changes_market_check",
        "alter table assistant_changes alter column market drop not null",
        "alter table assistant_changes alter column symbol drop not null",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let (user, portfolio, asset): (uuid::Uuid, uuid::Uuid, uuid::Uuid) = sqlx::query_as(
        "select user_id, portfolio_id, asset_id from assistant_changes where id = $1",
    )
    .bind(uuid::Uuid::parse_str(&add).unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    let book = uuid::Uuid::new_v4();
    let wallet = uuid::Uuid::new_v4();
    let fixed = uuid::Uuid::new_v4();
    for (id, action, market, symbol, asset_id, seconds) in [
        (
            book,
            "future_book_action",
            Some("b3"),
            Some("FORT3"),
            Some(asset),
            1,
        ),
        (wallet, "future_wallet_action", None, None, None, 2),
        (fixed, "future_book_action", Some("manual"), None, None, 3),
    ] {
        sqlx::query(
            "insert into assistant_changes (id, user_id, client_key, client_name, action,
                                            market, symbol, portfolio_id, asset_id, after,
                                            undo_state, at)
             values ($1, $2, 'cliente-novo', 'Claude', $3, $4, $5, $6, $7,
                     '{\"name\": \"Reserva\", \"kind\": \"buy\"}'::jsonb,
                     '{\"transaction_ids\": []}'::jsonb,
                     now() + make_interval(secs => $8))",
        )
        .bind(id)
        .bind(user)
        .bind(action)
        .bind(market)
        .bind(symbol)
        .bind(portfolio)
        .bind(asset_id)
        .bind(f64::from(seconds))
        .execute(&pool)
        .await
        .unwrap();
    }
    let newer = [book.to_string(), wallet.to_string(), fixed.to_string()];

    // A Atividade lê todas, em qualquer ordem; as de outra versão vêm com o
    // código, sem antes nem depois e sem Desfazer.
    for query in [
        "",
        "&sort=action&direction=asc",
        "&sort=symbol",
        "&sort=client",
    ] {
        let uri = format!("/api/v1/assistants/activity?view=changes&period=all{query}");
        let activity = site(&f, "GET", &uri, None).await;
        assert_eq!(
            activity.status,
            StatusCode::OK,
            "{query}: {}",
            activity.text
        );
        assert_eq!(
            activity.body["changes"].as_array().unwrap().len(),
            5,
            "{query}"
        );
    }
    let sorted = site(
        &f,
        "GET",
        "/api/v1/assistants/activity?view=changes&period=all&sort=action&direction=asc",
        None,
    )
    .await;
    let actions: Vec<&str> = sorted.body["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["action"].as_str().unwrap())
        .collect();
    assert_eq!(
        &actions[..2],
        ["add_asset", "follow"],
        "as conhecidas antes"
    );
    let activity = site(
        &f,
        "GET",
        "/api/v1/assistants/activity?view=changes&period=all",
        None,
    )
    .await;
    assert_eq!(activity.body["counts"]["all"]["changes"], 5);
    let changes = &activity.body["changes"];
    let created = find(changes, "id", &wallet.to_string());
    assert_eq!(created["action"], "future_wallet_action");
    assert_eq!(created["market"], Value::Null);
    assert_eq!(created["symbol"], Value::Null);
    assert_eq!(created["after"], Value::Null);
    assert_eq!(created["can_undo"], false);
    assert_eq!(created["blocked"], "newer_version");
    let manual = find(changes, "id", &fixed.to_string());
    assert_eq!(manual["market"], "manual");
    assert_eq!(manual["blocked"], "newer_version");
    // A adição mais antiga não passa por cima do lançamento da outra versão.
    assert_eq!(find(changes, "id", &add)["blocked"], "changed_later");
    assert_eq!(find(changes, "id", &follow)["can_undo"], true);

    // A página do ativo também.
    let on_asset = site(
        &f,
        "GET",
        "/api/v1/assistants/changes?market=b3&symbol=FORT3",
        None,
    )
    .await;
    assert_eq!(on_asset.status, StatusCode::OK, "{}", on_asset.text);
    assert_eq!(on_asset.body.as_array().unwrap().len(), 3);
    assert_eq!(
        find(&on_asset.body, "id", &book.to_string())["blocked"],
        "newer_version"
    );

    // Desfazer pela tela recusa com o motivo, sem mudar nada.
    for id in &newer {
        let reply = undo_by_app(&f, id).await;
        assert_eq!(reply.body["undone"], false, "{}", reply.text);
        assert_eq!(reply.body["reason"], "newer_version");
        assert_eq!(reply.body["change"]["undone"], Value::Null);
    }
    let (open,): (i64,) = sqlx::query_as(
        "select count(*) from assistant_changes where undone_at is null and id = any($1)",
    )
    .bind(vec![book, wallet, fixed])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(open, 3);

    // O assistente para na mais nova (da outra versão): nada desfaz e diz
    // por quê; nunca passa por cima dela.
    let held = ok(&f, "undo_last_batch", json!({})).await;
    assert_eq!(held["undone"], 0, "{held}");
    assert_eq!(held["change"]["action"], "future_book_action");
    assert_eq!(held["reason"], "newer_version");
    let message = held["message"].as_str().unwrap();
    assert!(message.contains("versão mais nova do Prumo"), "{message}");
    let follows = site(&f, "GET", "/api/v1/market/follows", None).await;
    find(&follows.body["follows"], "symbol", "FORT3");
    // Pelo id: cada uma da outra versão recusa com o motivo; o seguir se
    // desfaz.
    for id in &newer {
        let kept = ok(&f, "undo_last_batch", json!({ "change": id })).await;
        assert_eq!(kept["reason"], "newer_version", "{kept}");
    }
    let undone = ok(&f, "undo_last_batch", json!({ "change": &follow })).await;
    assert_eq!(undone["change"]["id"], follow.as_str(), "{undone}");
    assert_eq!(undone["undone"], 1);
}

/// Os fechamentos do pregão anterior, em memória (a foto diária do painel).
#[derive(Default)]
struct Closes {
    by_symbol: std::sync::Mutex<std::collections::HashMap<String, prumo::history::Series>>,
}

#[async_trait::async_trait]
impl prumo::history::HistoryProvider for Closes {
    async fn index(
        &self,
        _: prumo::history::IndexCode,
        _: time::Date,
        _: time::Date,
    ) -> Result<prumo::history::Series, prumo::history::HistoryError> {
        Ok(prumo::history::Series::new())
    }

    async fn closes(
        &self,
        symbol: &str,
        from: time::Date,
        to: time::Date,
    ) -> Result<prumo::history::Series, prumo::history::HistoryError> {
        let all = self.by_symbol.lock().unwrap();
        Ok(all
            .get(symbol)
            .map(|s| {
                s.iter()
                    .filter(|(d, _)| *d >= from && *d <= to)
                    .copied()
                    .collect()
            })
            .unwrap_or_default())
    }
}

/// Os lançamentos do ativo passam para `date` (o saldo inicial de ontem).
async fn backdate_by_app(f: &Fixture, asset_id: &str, date: time::Date) {
    let list = site(
        f,
        "GET",
        &format!("/api/v1/transactions?asset_id={asset_id}"),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    for item in list.body.as_array().unwrap() {
        let id = item["id"].as_str().unwrap();
        let moved = site(
            f,
            "PATCH",
            &format!("/api/v1/transactions/{id}"),
            Some(json!({ "trade_date": date.to_string() })),
        )
        .await;
        assert_eq!(moved.status, StatusCode::OK, "{}", moved.text);
    }
}

#[tokio::test]
async fn get_portfolio_brings_the_day_and_the_month_of_the_panel() {
    use prumo::domain::asset_class::Market;
    use prumo::domain::panel::closing_day;
    use prumo::performance::{local_date, Performance, BRASILIA};
    use rust_decimal_macros::dec;

    let db = database().await;
    let f = fixture(&db, 60).await;
    switch_on(&f).await;

    // Sem fechamento anterior, o dia fica sem número; o mês, sem série.
    let empty = ok(&f, "get_portfolio", json!({})).await;
    assert_eq!(empty["day"], Value::Null, "{empty}");
    assert_eq!(empty["month"]["as_of"], Value::Null);
    assert_eq!(empty["month"]["patrimony_change"], Value::Null);

    // Ontem fechou a 140 (agora 142, +1,43%) e a 52 (agora 50, −3,85%).
    let knri = add_by_app(
        &f,
        json!({ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10 }),
    )
    .await;
    let wege = add_by_app(
        &f,
        json!({ "asset_class": "br_stocks", "symbol": "WEGE3", "quantity": 20 }),
    )
    .await;
    let now = time::OffsetDateTime::now_utc();
    let today = local_date(now);
    let yesterday = today - time::Duration::days(1);
    backdate_by_app(&f, &knri, yesterday).await;
    backdate_by_app(&f, &wege, yesterday).await;
    let closes = std::sync::Arc::new(Closes::default());
    {
        let mut all = closes.by_symbol.lock().unwrap();
        all.insert("KNRI11.SA".to_owned(), vec![(yesterday, dec!(140))]);
        all.insert("WEGE3.SA".to_owned(), vec![(yesterday, dec!(52))]);
    }
    // A tarefa de ontem roda depois do fechamento (19h30 de Brasília).
    let at = yesterday
        .with_time(time::macros::time!(19:30))
        .assume_offset(BRASILIA);
    assert!(
        Performance::new(db.store.clone(), closes)
            .run_daily(at)
            .await
            .unwrap()
            .ran
    );

    let portfolio = ok(&f, "get_portfolio", json!({})).await;
    // Nada do que já havia saiu.
    assert_eq!(portfolio["totals"]["current_value"], 2420.0, "{portfolio}");
    assert_eq!(portfolio["positions"].as_array().unwrap().len(), 2);
    let day = &portfolio["day"];
    assert_eq!(day["date"], today.to_string(), "{day}");
    assert_eq!(day["own_hours"], false);
    let close = closing_day(yesterday, Market::B3);
    assert_eq!(day["since"], close.to_string(), "{day}");
    assert_eq!(day["other_days"], json!([]));
    assert_eq!(day["without_trade"], json!([]));
    // 10 × (142 − 140) + 20 × (50 − 52) = −20 sobre 1.400 + 1.040.
    assert_eq!(day["result"], -20.0);
    assert_eq!(day["change_percent"], -0.82);
    assert_eq!(day["assets_measured"], 2);
    assert_eq!(
        day["by_class"],
        json!([
            { "asset_class": "br_stocks", "result": -40.0, "change_percent": -3.85, "assets": 1 },
            { "asset_class": "br_reits", "result": 20.0, "change_percent": 1.43, "assets": 1 },
        ])
    );
    assert_eq!(day["gainers"][0]["symbol"], "KNRI11");
    assert_eq!(day["gainers"][0]["change_percent"], 1.43);
    assert_eq!(day["gainers"].as_array().unwrap().len(), 1);
    assert_eq!(day["losers"][0]["symbol"], "WEGE3");
    assert_eq!(day["losers"][0]["result"], -40.0);
    assert!(portfolio["note"].as_str().unwrap().contains("fechamento"));

    // O mês: o mesmo de GET /portfolio/month, com a variação do patrimônio.
    let page = site(&f, "GET", "/api/v1/portfolio/month", None).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    let month = &portfolio["month"];
    for key in [
        "as_of",
        "month_starts_on",
        "previous_month_end",
        "current_return",
        "previous_return",
        "current",
        "previous",
    ] {
        assert_eq!(month[key], page.body[key], "{key}");
    }
    assert_eq!(month["as_of"], today.to_string());
    let flow = month["current"]["contribution"].as_f64().unwrap()
        + month["previous"]["contribution"].as_f64().unwrap();
    assert_eq!(flow, 2440.0);
    assert_eq!(
        month["patrimony_change"].is_object(),
        month["previous_month_end"].is_object()
    );
}
