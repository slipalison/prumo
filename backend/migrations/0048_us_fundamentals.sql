-- Fundamentos dos EUA pela SEC (EDGAR), docs/fundamentos.md secao EUA. So
-- expande: tabelas novas e a troca de duas checagens por outras mais largas (o
-- simbolo americano tem 1 letra, hifen ou ponto: O, BRK-B). A versao anterior
-- sobe sobre este banco sem ler nada daqui e so grava simbolos da B3, que
-- passam nas checagens novas.

-- A lista ticker -> CIK da SEC (`company_tickers.json`, ~10 mil linhas),
-- trocada inteira a cada leitura.
create table sec_tickers (
    ticker text primary key check (ticker ~ '^[A-Z0-9.-]{1,16}$'),
    cik integer not null check (cik > 0),
    title text not null check (char_length(title) <= 300)
);

create index sec_tickers_by_cik on sec_tickers (cik);

-- O estado de cada arquivo da SEC que nao e de uma empresa (hoje, so a lista
-- de tickers): GET condicional, reserva entre as replicas e a falha.
create table sec_sources (
    key text primary key check (key ~ '^[a-z0-9_:]{1,60}$'),
    etag text check (char_length(etag) <= 200),
    last_modified text check (char_length(last_modified) <= 200),
    checked_at timestamptz,
    attempted_at timestamptz,
    last_error text check (char_length(last_error) <= 500),
    claimed_until timestamptz,
    -- Por que a leitura da SEC esta desligada (sem SEC_USER_AGENT, ou
    -- FUNDAMENTALS_ENABLED=false); nulo quando ligada. Escrito pela tarefa a
    -- cada volta, lido pela tela para dizer o motivo.
    disabled_reason text check (char_length(disabled_reason) <= 200)
);

-- Cada empresa lida: o `submissions` (nome, SIC, fim do exercicio, tickers,
-- formulario anual) e o estado da `companyfacts`.
create table sec_companies (
    cik integer primary key check (cik > 0),
    name text not null default '' check (char_length(name) <= 300),
    sic text check (char_length(sic) <= 10),
    sic_description text check (char_length(sic_description) <= 200),
    fiscal_year_end text check (char_length(fiscal_year_end) <= 4),
    tickers text[] not null default '{}',
    annual_form text check (char_length(annual_form) <= 20),
    facts_etag text check (char_length(facts_etag) <= 200),
    facts_last_modified text check (char_length(facts_last_modified) <= 200),
    -- A SEC respondeu 404 na companyfacts: sem balanco em XBRL (ETF, fundo).
    no_facts boolean not null default false,
    checked_at timestamptz,
    attempted_at timestamptz,
    last_error text check (char_length(last_error) <= 500),
    claimed_until timestamptz
);

-- Os fatos XBRL que a conta usa (`domain::fundamentals::us::concepts`), um por
-- conceito, unidade e periodo: o entregue por ultimo (a reapresentacao
-- vence). Trocados inteiros a cada leitura da empresa.
create table sec_facts (
    cik integer not null references sec_companies (cik) on delete cascade,
    concept text not null check (char_length(concept) <= 300),
    unit text not null check (char_length(unit) <= 40),
    start_date date,
    end_date date not null,
    value numeric not null,
    form text not null check (char_length(form) <= 20),
    filed date not null,
    accession text not null check (char_length(accession) <= 30)
);

create index sec_facts_by_cik on sec_facts (cik);

-- Papel dos EUA aberto na pagina do ativo (fora de carteira): a tarefa le a
-- SEC dele enquanto o pedido tiver menos de 30 dias.
create table sec_requests (
    symbol text primary key check (symbol ~ '^[A-Z0-9.-]{1,16}$'),
    requested_at timestamptz not null
);

-- As respostas automaticas passam a cobrir os papeis dos EUA (simbolo de 1 a 5
-- letras, com hifen ou ponto de classe).
alter table auto_answers drop constraint auto_answers_symbol_check;
alter table auto_answers
    add constraint auto_answers_symbol_check check (symbol ~ '^[A-Z0-9.-]{1,16}$');
alter table auto_answer_changes drop constraint auto_answer_changes_symbol_check;
alter table auto_answer_changes
    add constraint auto_answer_changes_symbol_check check (symbol ~ '^[A-Z0-9.-]{1,16}$');
