-- O cadastro de qualquer papel na página do ativo (docs/api.md, "Página do
-- ativo: cadastro e referências de preço"). Só expansão: tabelas novas.
--
-- `profile_fetches`: a última leitura de cada fonte de cadastro, por chave:
--   b3       -> emissor (4 letras), o GetDetail da B3;
--   sec      -> CIK, a parte cadastral da `submissions` da SEC;
--   yahoo    -> símbolo dos EUA, o `assetProfile` do Yahoo (reserva da SEC);
--   cvm_fund -> CNPJ do FII, a parte cadastral do informe mensal da CVM.
-- `profile` é o cadastro já limpo pelo servidor (JSON do próprio Prumo).
-- `status`: found (achou), missing (a fonte respondeu e não tem), failed (a
-- primeira tentativa falhou: sem leitura anterior). Falha depois de uma
-- leitura boa só grava `attempted_at` e `last_error`; o dado bom fica.
create table profile_fetches (
    source text not null check (source in ('b3', 'sec', 'yahoo', 'cvm_fund')),
    key text not null check (length(key) between 1 and 32),
    status text not null check (status in ('found', 'missing', 'failed')),
    profile jsonb,
    fetched_at timestamptz,
    attempted_at timestamptz not null,
    last_error text,
    primary key (source, key),
    check (status <> 'found' or (profile is not null and fetched_at is not null))
);

create index profile_fetches_due on profile_fetches (source, fetched_at);

-- A página aberta pede a leitura do cadastro; a tarefa busca em até um minuto
-- e apaga o pedido atendido.
create table profile_requests (
    market text not null check (market in ('b3', 'us')),
    symbol text not null check (symbol ~ '^[A-Z0-9][A-Z0-9.-]{0,15}$'),
    requested_at timestamptz not null,
    primary key (market, symbol)
);

-- O estado de cada fonte inteira: desligada no servidor (a página diz
-- `disabled`) e, no informe da CVM (um arquivo para todos os FIIs), quando foi
-- lido e a última falha.
create table profile_sources (
    source text primary key check (source in ('b3', 'yahoo', 'cvm_fund')),
    disabled boolean not null default false,
    read_at timestamptz,
    attempted_at timestamptz,
    last_error text
);
