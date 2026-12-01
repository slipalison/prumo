-- Respostas automaticas do checklist (docs/respostas-automaticas.md). So
-- expande: coluna nula e tabelas novas. A versao anterior sobe sobre este banco
-- sem ler nada daqui (o arranque ignora migracao desconhecida) e nao mexe nas
-- colunas novas.

-- A regra que responde a pergunta sozinha (`domain::auto_answers::AutoRule`),
-- ou nula: "so voce responde". A pessoa troca ou tira em Ajustes > Criterios;
-- editar o texto nao tira a regra.
alter table checklist_questions
    add column auto_rule text check (auto_rule is null or auto_rule ~ '^[a-z0-9_]{1,60}$');

-- A pergunta ja passou pela ligacao automatica (`domain::auto_answers::
-- rule_for_prompt`, por padrao sobre o texto)? As que ja existiam nascem com
-- `false`: a tarefa das respostas automaticas reve cada uma UMA vez e marca.
-- Pergunta criada pelo codigo novo, ou com a regra escolhida pela pessoa, ja
-- nasce revista: a escolha dela (inclusive "so voce responde") nunca e
-- desfeita. A pergunta criada por uma versao anterior (durante o canario) fica
-- com `false` e e revista depois.
alter table checklist_questions
    add column auto_rule_reviewed boolean not null default false;

-- Do cadastro da CVM (`cad_cia_aberta.csv`): a data de constituicao (`DT_CONST`)
-- e a especie de controle acionario (`CONTROLE_ACIONARIO`: ESTATAL, PRIVADO,
-- ESTRANGEIRO, com ou sem HOLDING). O leitor do cadastro passa para a versao 1
-- e le o arquivo de novo, inteiro, para preencher.
alter table cvm_companies
    add column constituted_on date,
    add column share_control text check (char_length(share_control) <= 60);

-- O cache das respostas automaticas: dado de MERCADO, nao da pessoa (a
-- resposta da regra para o ativo e a mesma para todo mundo). Refeito em segundo
-- plano quando o dado muda (`crate::auto_answers`); a nota so le daqui, nunca
-- vai a rede. `answer` nulo = sem resposta, com o motivo em `evidence`.
create table auto_answers (
    rule text not null check (rule ~ '^[a-z0-9_]{1,60}$'),
    symbol text not null check (symbol ~ '^[A-Z0-9]{4,12}$'),
    answer boolean,
    evidence jsonb not null,
    computed_at timestamptz not null,
    -- Desde quando a resposta e esta (a evidencia pode mudar sem a resposta).
    answer_since timestamptz not null,
    primary key (rule, symbol)
);

-- A carteira le por simbolo (a cada leitura e a cada preco do stream).
create index auto_answers_by_symbol on auto_answers (symbol);

-- Cada vez que a resposta de uma regra para um ativo muda (Sim -> Nao, branco
-- -> Sim...): o antes, o depois e o dado de cada lado. A tela mostra so as
-- mudancas das perguntas que contam na nota da pessoa (ligadas a regra e sem
-- resposta dela).
create table auto_answer_changes (
    id uuid primary key,
    rule text not null check (rule ~ '^[a-z0-9_]{1,60}$'),
    symbol text not null check (symbol ~ '^[A-Z0-9]{4,12}$'),
    previous boolean,
    answer boolean,
    previous_evidence jsonb not null,
    evidence jsonb not null,
    changed_at timestamptz not null
);

create index auto_answer_changes_by_symbol on auto_answer_changes (symbol, changed_at desc);
