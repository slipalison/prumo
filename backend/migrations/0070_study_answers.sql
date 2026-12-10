-- As respostas de estudo (docs/api.md, "Respostas do questionário"): a
-- resposta da pessoa a uma pergunta do questionário de um ativo FORA da
-- carteira (seguido da B3 ou da lista de estudo dos EUA), por mercado e
-- símbolo. As da carteira continuam em `asset_answers`, por ativo de cada
-- carteira (mudam a nota do aporte); estas não entram no aporte.
--
-- `origin`: quem deu a resposta (`app`, na tela; `mcp`, um assistente de IA).
-- `client_key`/`client_name`: o cliente do MCP, quando ele se identifica
-- (docs/mcp.md). `note`: o motivo curto que o assistente mandou, em texto
-- simples (até 280 caracteres).
--
-- Deixar de seguir não apaga (seguir de novo traz tudo de volta). Pergunta
-- apagada leva a resposta junto, como na carteira.
--
-- Só expande: tabela nova, que a versão anterior ignora.
create table study_answers (
    user_id uuid not null references users (id) on delete cascade,
    market text not null check (market in ('b3', 'us')),
    symbol text not null,
    question_id uuid not null references checklist_questions (id) on delete cascade,
    answer boolean not null,
    origin text not null check (origin in ('app', 'mcp')),
    client_key text check (char_length(client_key) <= 200),
    client_name text check (char_length(client_name) <= 100),
    note text check (char_length(note) <= 280),
    updated_at timestamptz not null,
    primary key (user_id, market, symbol, question_id),
    check (
        (market = 'b3' and symbol ~ '^[A-Z0-9]{4}[0-9]{1,2}$')
        or (market = 'us' and symbol ~ '^[A-Z][A-Z0-9.-]{0,9}$')
    )
);

-- O "Restaurar padrão" conta as respostas de uma pergunta; a cascata apaga.
create index study_answers_by_question on study_answers (question_id);
