-- O histórico das ações de um assistente de IA pelo MCP (docs/mcp.md,
-- "Desfazer"; docs/api.md, "Assistentes de IA"): seguir, deixar de seguir,
-- adicionar à carteira e escolher teto. Uma linha por ação aceita que mudou
-- alguma coisa; as respostas do questionário continuam em `answer_events`.
--
-- `before`/`after`: o antes e o depois, no formato que a tela lê — o teto
-- com o método e o valor; a adição com a quantidade e o preço médio do saldo
-- inicial (em texto decimal) e o teto. `asset_class`: nos EUA, a classe da lista de estudo (o
-- desfazer de "deixar de seguir" põe de volta com ela); na adição, a do ativo.
-- `portfolio_id`/`asset_id`: a carteira e o ativo da adição e do teto; ficam
-- nulos se a carteira ou o ativo saírem (o histórico fica).
--
-- `undone_at`/`undone_origin`: quando e por onde a ação foi desfeita (`app`,
-- na tela; `mcp`, pelo próprio assistente). Nada apaga histórico.
--
-- `assistant_access_log.outcome` ganha os motivos novos de recusa das
-- ferramentas da carteira e do mercado.
--
-- Só expande: tabela nova, que a versão anterior ignora, e uma regra que
-- aceita tudo o que a anterior aceitava.
create table assistant_changes (
    id uuid primary key,
    user_id uuid not null references users (id) on delete cascade,
    client_key text not null check (char_length(client_key) between 1 and 200),
    client_name text check (char_length(client_name) <= 100),
    action text not null check (action in ('follow', 'unfollow', 'add_asset', 'set_ceiling')),
    market text not null check (market in ('b3', 'us')),
    symbol text not null check (char_length(symbol) between 1 and 20),
    asset_class text check (
        asset_class in ('br_stocks', 'br_reits', 'intl_stocks', 'us_reits', 'crypto', 'fixed_income', 'intl_fixed_income')
    ),
    portfolio_id uuid references portfolios (id) on delete set null,
    asset_id uuid references assets (id) on delete set null,
    before jsonb,
    after jsonb,
    at timestamptz not null,
    undone_at timestamptz,
    undone_origin text check (undone_origin in ('app', 'mcp')),
    check ((undone_at is null) = (undone_origin is null))
);

create index assistant_changes_by_user on assistant_changes (user_id, at desc);
create index assistant_changes_by_symbol on assistant_changes (user_id, market, symbol, at desc);

alter table assistant_access_log drop constraint assistant_access_log_outcome_check;
alter table assistant_access_log add constraint assistant_access_log_outcome_check check (
    outcome in (
        'ok', 'refused_disabled', 'refused_blocked', 'refused_rate_limit',
        'refused_not_followed', 'refused_invalid', 'failed',
        'refused_not_found', 'refused_not_held', 'refused_ambiguous',
        'refused_duplicate', 'refused_limit', 'refused_out_of_scope'
    )
);
