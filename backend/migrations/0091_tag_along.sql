-- O tag along de PN e unit no Selo Prumo (docs/selo.md): o percentual que a
-- companhia declarou, a resposta dela ao informe de governança e a carteira do
-- dia do ITAG. Dado de mercado, igual para todo mundo.
--
-- Só expande: três tabelas novas. A versão anterior roda com este banco sem ler
-- nenhuma, e os fatos do selo que ela regravar no canário (sem as leituras) a
-- nova recalcula: a impressão da rodada leva a versão dos fatos.

-- O tag along declarado no Formulário de Referência de 2022, o último em que a
-- CVM publicou o percentual, por espécie e classe. `share_class` vazio: o
-- formulário não separa classe. `percent` como veio (há 300), nulo quando a
-- célula não traz número. A versão mais nova de cada companhia
-- (`reference_date`, `version`), entregue em `delivered_on`. Trocada inteira a
-- cada leitura do arquivo.
create table cvm_declared_tag_along (
    cnpj text not null check (cnpj ~ '^[0-9]{14}$'),
    share_type text not null check (share_type in ('common', 'preferred', 'unit')),
    share_class text not null default '' check (char_length(share_class) <= 10),
    percent numeric check (percent >= 0),
    reference_date date not null,
    version integer not null,
    delivered_on date,
    updated_at timestamptz not null default now(),
    primary key (cnpj, share_type, share_class)
);

-- A resposta de cada companhia à prática 1.5.1 do informe de governança, uma
-- por ano de arquivo: a leitura usa o ano corrente e o anterior. `answer` nulo:
-- o informe veio sem a resposta.
create table cvm_governance_answers (
    cnpj text not null check (cnpj ~ '^[0-9]{14}$'),
    file_year integer not null check (file_year between 2018 and 2200),
    answer text check (answer in ('yes', 'partially', 'no')),
    reference_date date not null,
    version integer not null,
    delivered_on date,
    updated_at timestamptz not null default now(),
    primary key (cnpj, file_year)
);

-- A última carteira do dia lida de um índice da B3 (hoje, só o ITAG), com a
-- reserva entre as réplicas. `listed_on` é a data que a B3 dá à carteira. Uma
-- falha grava só a tentativa e o motivo: a carteira boa fica.
create table b3_index_portfolios (
    index_code text primary key check (index_code ~ '^[A-Z0-9]{4,8}$'),
    listed_on date,
    symbols text[] not null default '{}',
    fetched_at timestamptz,
    attempted_at timestamptz,
    last_error text check (char_length(last_error) <= 300),
    claimed_until timestamptz,
    check ((listed_on is null) = (fetched_at is null))
);
