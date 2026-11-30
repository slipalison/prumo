-- Noticias dos ativos (docs/agenda.md, "Noticias"): so o titulo, o veiculo, a
-- data e o link de cada materia, nunca o texto (direito autoral). E REFERENCIA
-- compartilhada entre as carteiras, como os documentos da Agenda: a mesma
-- noticia de PETR4 serve a todo mundo que tem PETR4. So entra o que cita o
-- ticker (ou o nome do ativo) no titulo.

-- Uma noticia ligada a um ticker. A mesma materia que cita dois tickers
-- aparece em duas linhas (a chave e o ticker mais o identificador da fonte).
create table news_items (
    symbol text not null check (symbol ~ '^[A-Z0-9]{4,12}$'),
    -- O identificador da materia na fonte (o `guid` do RSS).
    item_id text not null check (char_length(item_id) between 1 and 600),
    title text not null check (char_length(title) between 1 and 400),
    outlet text check (char_length(outlet) <= 120),
    published_at timestamptz not null,
    -- Abre fora do app: so https.
    url text not null check (char_length(url) <= 1000 and url ~ '^https://'),
    fetched_at timestamptz not null,
    primary key (symbol, item_id)
);

create index news_items_by_symbol on news_items (symbol, published_at desc);
create index news_items_by_date on news_items (published_at);

-- A vez de cada replica buscar um ticker: quem marca primeiro busca; a outra
-- pula. A falha espera antes da proxima tentativa.
create table news_fetches (
    symbol text primary key check (symbol ~ '^[A-Z0-9]{4,12}$'),
    fetched_at timestamptz,
    attempted_at timestamptz,
    last_error text check (char_length(last_error) <= 300),
    claimed_until timestamptz
);
