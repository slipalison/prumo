-- Questionario de ETF (docs/questionario-etf.md). So expande: valores novos no
-- check, colunas nulas ou com padrao, tabelas novas. A versao anterior sobe
-- sobre este banco: ela ignora a pergunta de checklist que nao conhece (leitura
-- tolerante, lancada antes) e nao le as colunas e tabelas novas. Nenhum texto
-- de pergunta aqui: as perguntas padrao chegam pelo codigo, uma vez por pessoa.

-- As partes do questionario de ETF: o nucleo comum, um bloco por tipo e os
-- complementos de fora. Cada uma e um checklist editavel em Ajustes > Criterios.
alter table checklist_questions drop constraint checklist_questions_checklist_check;
alter table checklist_questions add constraint checklist_questions_checklist_check
    check (checklist in ('stocks', 'real_estate', 'etf_core', 'etf_broad', 'etf_sector',
                         'etf_fixed_income', 'etf_crypto', 'etf_foreign', 'etf_feeder'));

-- A escolha de questionario do ativo ("Trocar tipo"): nula = o padrao do Prumo
-- para o ativo (`domain::questionnaire::checklist_for`). O ETF que ja tinha
-- resposta no questionario de acoes fica nele sem esta coluna (migracao
-- congelada pela regra, nao por dado gravado): nada muda na nota de ninguem.
alter table assets
    add column checklist_choice text check (checklist_choice ~ '^[a-z_]{1,40}$');

-- Os questionarios padrao que a pessoa ja recebeu (uma vez): quem apagou as
-- perguntas de ETF nao as recebe de volta. Quem chega depois desta versao ja
-- nasce com todos.
alter table users
    add column seeded_checklists text[] not null default '{}';

-- A lista de ETFs da B3 (fundsListedProxy, typeFund ETF e ETF-RF): a sigla do
-- emissor, renda fixa ou nao, e o nome do fundo (a pista do indice). Trocada
-- inteira a cada leitura; e dado de mercado, igual para todo mundo.
create table b3_etfs (
    issuer text primary key check (issuer ~ '^[A-Z0-9]{4}$'),
    fixed_income boolean not null,
    fund_name text not null check (char_length(fund_name) <= 300),
    fetched_at timestamptz not null
);

-- Quando a lista foi lida (a vez de uma replica, como nas outras fontes).
create table etf_list_state (
    id boolean primary key default true check (id),
    fetched_at timestamptz,
    attempted_at timestamptz,
    last_error text
);

-- O `chart` do Yahoo dos papeis dos EUA de alguma carteira: o tipo
-- (`instrumentType`: ETF, EQUITY...) e o primeiro pregao (`firstTradeDate`).
create table us_instruments (
    symbol text primary key check (symbol ~ '^[A-Z0-9.-]{1,16}$'),
    instrument_type text check (char_length(instrument_type) <= 40),
    first_trade_date date,
    fetched_at timestamptz,
    attempted_at timestamptz not null,
    last_error text
);

-- O fechamento e o volume de cada ETF da B3 em cada pregao (COTAHIST, BDI 14),
-- para a liquidez do questionario. Fora do universo do rastreador.
create table etf_sessions (
    symbol text not null check (symbol ~ '^[A-Z0-9]{4}[0-9]{1,2}$'),
    trade_date date not null,
    close numeric(20, 8) check (close > 0),
    traded_value numeric(24, 2) not null check (traded_value >= 0),
    trades integer not null check (trades >= 0),
    primary key (symbol, trade_date)
);
create index etf_sessions_by_date on etf_sessions (trade_date);

-- O pregao ja lido sem os ETFs (por uma versao anterior) e lido de novo, uma
-- vez, dentro da janela.
alter table market_sessions add column etf_read boolean not null default false;
