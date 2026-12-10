-- O histórico das respostas dadas à mão (docs/api.md, "Respostas do
-- questionário"): cada mudança numa resposta de estudo (`study_answers`) ou de
-- carteira (`asset_answers`), com o antes e o depois, quem fez, o cliente do
-- MCP, a nota e o lote. Uma gravação (um toque na tela, uma chamada de
-- ferramenta do assistente, um "Limpar todas", um "Desfazer") é um lote.
-- Desfazer grava um lote novo (`action = 'undo'`) e marca os eventos que
-- desfez (`undone_by`); desfazer o lote de undo é o "Refazer". Nada apaga
-- histórico: a pergunta apagada fica `null` (a tela diz "(pergunta apagada)") e
-- o ativo de carteira apagado fica só pelo id.
--
-- `asset_answers` ganha a origem, o cliente, a nota e a data da resposta
-- atual, para a tela dizer "Sua resposta · via MCP · Claude · 09/12 14:32".
-- As colunas são opcionais ou têm padrão: a versão anterior continua gravando
-- só (asset_id, question_id, answer), e a resposta antiga fica sem data.
--
-- Só expande: tabela nova e colunas novas com padrão.
create table answer_events (
    id uuid primary key,
    batch_id uuid not null,
    user_id uuid not null references users (id) on delete cascade,
    market text not null,
    symbol text not null,
    -- Resposta de carteira: o ativo e a carteira; nulos = resposta de estudo.
    asset_id uuid,
    portfolio_id uuid,
    question_id uuid references checklist_questions (id) on delete set null,
    before boolean,
    after boolean,
    origin text not null check (origin in ('app', 'mcp')),
    action text not null check (
        action in ('answer', 'undo', 'clear', 'from_portfolio', 'from_study')
    ),
    client_key text check (char_length(client_key) <= 200),
    client_name text check (char_length(client_name) <= 100),
    note text check (char_length(note) <= 280),
    at timestamptz not null,
    -- O lote de undo que desfez este evento.
    undone_by uuid,
    -- Num evento de undo: o evento que ele desfez (desfazer este é o
    -- "Refazer", que reativa aquele).
    reverts uuid,
    check ((asset_id is null) = (portfolio_id is null))
);

create index answer_events_by_symbol on answer_events (user_id, market, symbol, at desc);
create index answer_events_by_batch on answer_events (batch_id);
create index answer_events_by_origin on answer_events (user_id, origin, at desc);

alter table asset_answers
    add column origin text not null default 'app' check (origin in ('app', 'mcp')),
    add column client_key text check (char_length(client_key) <= 200),
    add column client_name text check (char_length(client_name) <= 100),
    add column note text check (char_length(note) <= 280),
    add column updated_at timestamptz;

-- As respostas que já existem ficam sem data (não se sabe quando foram dadas);
-- as novas, mesmo gravadas pela versão anterior, levam a hora da gravação.
alter table asset_answers alter column updated_at set default now();
