-- Dados de ETF (docs/dados-etf.md): os leitores da CVM (registro de fundos,
-- carteira CDA, balancete), da B3 (lista de ETFs) e da SEC (lista de fundos,
-- N-CEN, Risk/Return, N-PORT), a diferenca para o indice pelo preco e a
-- mediana dos ETFs da B3 por medida. So expande: tabelas novas, nada
-- existente muda. A versao anterior sobe sobre este banco sem ler nada daqui.

-- Os dois identificadores que se repetem nas tabelas, com a forma conferida
-- num lugar so: o CNPJ (14 digitos, sem pontuacao) e a serie de fundo da SEC
-- (`S` e 9 digitos). Dominio sobre `text`: a coluna continua texto para quem
-- le e escreve, e o protocolo entrega o tipo-base.
create domain etf_cnpj as text check (value ~ '^[0-9]{14}$');
create domain sec_series_id as text check (value ~ '^S[0-9]{9}$');

-- O estado de cada arquivo lido (GET condicional, reserva entre as replicas,
-- a falha e o motivo de a leitura estar desligada).
create table etf_sources (
    key text primary key check (key ~ '^[a-z0-9_:-]{1,60}$'),
    etag text check (char_length(etag) <= 200),
    last_modified text check (char_length(last_modified) <= 200),
    checked_at timestamptz,
    attempted_at timestamptz,
    last_error text check (char_length(last_error) <= 500),
    claimed_until timestamptz,
    -- Por que a leitura esta desligada (a SEC sem SEC_USER_AGENT); nulo quando
    -- ligada. Escrito pela tarefa a cada volta, lido pelas respostas.
    disabled_reason text check (char_length(disabled_reason) <= 200)
);

-- Os fundos de indice (Tipo_Fundo = FIIM) do registro de fundos da CVM, todos
-- (a mediana precisa do universo), trocados inteiros a cada leitura. A idade
-- vem do fundo (`Data_Constituicao` do registro_fundo, nunca a da classe, que
-- e a da adaptacao a Res. 175); o patrimonio, da classe.
create table etf_cvm_funds (
    cnpj etf_cnpj primary key,
    name text not null check (char_length(name) <= 300),
    status text not null check (char_length(status) <= 60),
    constituted_on date,
    fiscal_year_end_month smallint check (fiscal_year_end_month between 1 and 12),
    net_assets numeric,
    net_assets_on date,
    manager text check (char_length(manager) <= 300)
);

-- A lista de ETFs da B3 (renda variavel, renda fixa e cripto) e, para os que
-- alguem tem, segue ou abriu, o CNPJ e o codigo de negociacao do detalhe.
create table etf_b3_listing (
    acronym text primary key check (acronym ~ '^[A-Z0-9]{4}$'),
    b3_id bigint not null,
    kind text not null check (kind in ('etf', 'etf_rf', 'etf_crypto')),
    name text not null check (char_length(name) <= 300),
    trading_code text check (trading_code ~ '^[A-Z0-9]{4,12}$'),
    cnpj etf_cnpj,
    detail_at timestamptz,
    detail_claimed_until timestamptz,
    listed_at timestamptz not null
);

-- A carteira mensal (CDA) de cada ETF da CVM, ja somada por ativo: so a mais
-- nova de cada fundo.
create table etf_portfolios (
    cnpj etf_cnpj primary key,
    reference date not null,
    net_assets numeric not null,
    holdings integer not null check (holdings >= 0),
    top_weight numeric,
    top10_weight numeric,
    lent_share numeric not null,
    government_share numeric not null,
    private_share numeric not null,
    fund_share numeric not null,
    -- O fundo tem posicao confidencial no mes (a carteira aberta esta
    -- incompleta: as contas de concentracao ficam sem resposta).
    confidential boolean not null default false
);

-- O balancete mensal (plano COFI) de cada ETF: a despesa de taxa de
-- administracao acumulada no exercicio (conta 8.1.7.81.00-1, em valor
-- positivo) e o patrimonio (ativo menos passivo) no fim do mes.
create table etf_ledger (
    cnpj etf_cnpj not null,
    month date not null check (extract(day from month) = 1),
    fee_accumulated numeric not null,
    net_assets numeric not null,
    primary key (cnpj, month)
);

-- A diferenca para o indice em 12 meses pelo preco de fechamento (ETF da B3),
-- calculada uma vez por dia para os ETFs que alguem tem, segue ou abriu.
create table etf_tracking (
    symbol text primary key check (symbol ~ '^[A-Z0-9]{4,12}$'),
    index_code text check (char_length(index_code) <= 20),
    from_date date,
    to_date date,
    etf_return numeric,
    index_return numeric,
    -- Por que nao ha conta (indice sem serie aberta, sem preco...).
    problem text check (char_length(problem) <= 40),
    computed_at timestamptz not null
);

-- A mediana dos ETFs da B3 de cada medida (onde o ativo fica), recalculada
-- quando a fonte muda.
create table etf_medians (
    measure text primary key check (measure ~ '^[a-z0-9_]{1,40}$'),
    median numeric not null,
    sample integer not null check (sample > 0),
    reference date,
    computed_at timestamptz not null
);

-- ETF da B3 aberto na pagina do ativo (fora de carteira): os leitores cuidam
-- dele enquanto o pedido tiver menos de 30 dias.
create table etf_requests (
    symbol text primary key check (symbol ~ '^[A-Z0-9.-]{1,16}$'),
    requested_at timestamptz not null
);

-- SEC: as classes de fundo (`company_tickers_mf.json`), trocadas inteiras.
create table sec_fund_classes (
    symbol text primary key check (symbol ~ '^[A-Z0-9.-]{1,16}$'),
    cik integer not null check (cik > 0),
    series_id sec_series_id not null,
    class_id text not null check (class_id ~ '^C[0-9]{9}$')
);

create index sec_fund_classes_by_series on sec_fund_classes (series_id);

-- SEC N-CEN: o mais novo de cada serie de ETF (diferenca e erro para o
-- indice, se segue indice, se e alavancado ou inverso, se empresta ativos).
create table sec_ncen_funds (
    series_id sec_series_id primary key,
    report_date date not null,
    accession text not null check (char_length(accession) <= 30),
    is_etf boolean,
    is_index boolean,
    is_multi_inverse boolean,
    did_lend boolean,
    tracking_difference numeric,
    tracking_error numeric,
    monthly_avg_net_assets numeric
);

-- SEC Risk/Return: a taxa (despesa liquida sobre o patrimonio) e o giro da
-- carteira do prospecto mais novo de cada classe (ou da serie, quando o
-- prospecto nao separa a classe: `class_id` vazio).
create table sec_rr_facts (
    series_id sec_series_id not null,
    class_id text not null check (class_id = '' or class_id ~ '^C[0-9]{9}$'),
    tag text not null check (tag in ('NetExpensesOverAssets', 'ExpensesOverAssets', 'PortfolioTurnoverRate')),
    value numeric not null,
    period_end date,
    filed date not null,
    accession text not null check (char_length(accession) <= 30),
    primary key (series_id, class_id, tag)
);

-- SEC N-PORT: a carteira do trimestre mais novo de cada serie que alguem tem,
-- segue ou abriu (patrimonio, numero de posicoes, maior peso, 10 maiores) e o
-- estado da leitura.
create table sec_nport (
    series_id sec_series_id primary key,
    report_date date,
    accession text check (char_length(accession) <= 30),
    net_assets numeric,
    holdings integer check (holdings >= 0),
    top_weight numeric,
    top10_weight numeric,
    checked_at timestamptz,
    attempted_at timestamptz,
    last_error text check (char_length(last_error) <= 500),
    claimed_until timestamptz
);
