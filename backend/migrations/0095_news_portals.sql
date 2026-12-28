-- Os portais lidos direto e a capa das notícias (docs/agenda.md, "Portais" e
-- "Capas"). Dado de mercado, igual para todo mundo.
--
-- Só expande: quatro tabelas, uma visão e três colunas que aceitam nulo. A versão
-- anterior roda com este banco: continua lendo e gravando `news_items` como antes, e
-- o que ela regravar no canário não toca nas colunas novas.

-- A capa de uma matéria, em duas medidas, escritas pelo Prumo (nunca os bytes que
-- vieram de fora). Matérias com a mesma foto dividem a linha.
create table news_covers (
    id uuid primary key,
    -- O endereço da foto no portal: a mesma foto não se busca duas vezes.
    source_url text not null unique
        check (char_length(source_url) <= 1000 and source_url ~ '^https://'),
    width integer not null check (width between 1 and 640),
    height integer not null check (height > 0),
    -- 640 e 240 px de largura no máximo, em JPEG.
    image bytea not null check (octet_length(image) <= 1048576),
    thumb bytea not null check (octet_length(thumb) <= 262144),
    created_at timestamptz not null
);
-- JPEG não encolhe mais: gravar sem tentar comprimir de novo.
alter table news_covers
    alter column image set storage external,
    alter column thumb set storage external;

-- As matérias dos portais: título, veículo, data e link direto, sem o texto.
create table news_articles (
    id uuid primary key,
    -- O portal, como `domain::news_portals` o chama.
    portal text not null check (portal ~ '^[a-z0-9]{2,20}$'),
    outlet text not null check (char_length(outlet) <= 100),
    url text not null unique check (char_length(url) <= 1000 and url ~ '^https://'),
    title text not null check (char_length(title) between 1 and 400),
    -- O título sem acento, caixa nem pontuação: casa a matéria com a do agregador.
    title_key text not null,
    published_at timestamptz not null,
    -- É do mercado em geral (`domain::news_market`).
    market boolean not null,
    -- A primeira matéria que contou a mesma história: a lista do mercado mostra uma
    -- por história.
    story_id uuid not null,
    -- A foto que o feed declarou; nulo: só a página diz.
    image_url text check (char_length(image_url) <= 1000 and image_url ~ '^https://'),
    cover_id uuid references news_covers (id) on delete set null,
    -- `pending`: ainda por buscar; `ready`: achou; `none`: não tem.
    cover_state text not null default 'pending'
        check (cover_state in ('pending', 'ready', 'none')),
    cover_tries smallint not null default 0 check (cover_tries >= 0),
    cover_tried_at timestamptz,
    fetched_at timestamptz not null
);

create index news_articles_market on news_articles (published_at desc) where market;
create index news_articles_published on news_articles (published_at);
create index news_articles_story on news_articles (story_id);
create index news_articles_title on news_articles (title_key);
create index news_articles_cover on news_articles (cover_id) where cover_id is not null;
create index news_articles_waiting on news_articles (published_at desc)
    where cover_state = 'pending';

-- Os papéis que o título cita.
create table news_article_symbols (
    article_id uuid not null references news_articles (id) on delete cascade,
    symbol text not null check (symbol ~ '^[A-Z0-9]{4,12}$'),
    primary key (article_id, symbol)
);

create index news_article_symbols_by_symbol on news_article_symbols (symbol);

-- A vez de cada feed (`source` é o endereço dele) e a da rodada de capas
-- (`covers`): uma réplica por vez, e o feed só é lido de novo depois do intervalo.
create table news_sources (
    source text primary key check (char_length(source) <= 300),
    etag text,
    last_modified text,
    fetched_at timestamptz,
    attempted_at timestamptz,
    last_error text check (char_length(last_error) <= 300),
    claimed_until timestamptz
);

-- A manchete do agregador que é a mesma matéria de um portal: casa pelo nome do
-- veículo e pelo título. Nulas até a versão nova gravar a manchete de novo.
alter table news_items
    add column outlet_key text,
    add column title_key text,
    add column article_id uuid references news_articles (id) on delete set null;

create index news_items_article on news_items (article_id) where article_id is not null;
create index news_items_unlinked on news_items (title_key) where article_id is null;

-- O que as telas leem, uma linha por papel e matéria: a do agregador que nenhum
-- portal tem e a do portal, com o link direto e a capa. A matéria que veio dos dois
-- lados é a do portal, uma vez só.
create view news_lines as
select i.symbol, i.item_id, i.title, i.outlet, i.published_at, i.url,
       null::uuid as cover_id, null::integer as cover_width, null::integer as cover_height
  from news_items i
 where i.article_id is null
union all
select s.symbol, a.id::text, a.title, a.outlet, a.published_at, a.url,
       c.id, c.width, c.height
  from news_article_symbols s
  join news_articles a on a.id = s.article_id
  left join news_covers c on c.id = a.cover_id;
