-- Mercado (docs/mercado.md): o universo de ações e FIIs da B3, os ativos que a
-- pessoa segue fora da carteira e o rastreador por filtros.
--
-- O universo sai da série diária de cotações da B3 (COTAHIST, um arquivo por
-- pregão); o número de ações e os proventos de cada emissor, da página pública
-- do emissor na B3; os balanços, dos mesmos arquivos da CVM dos fundamentos.
-- Nada aqui é da carteira: não entra no aporte nem no patrimônio.

-- Cada pregão da COTAHIST: lido, ausente (404: feriado que o calendário não
-- conhece, ou o arquivo do dia ainda não saiu) ou com falha. A reserva
-- (`claimed_until`) é a vez de uma réplica, como nos fundamentos.
create table market_sessions (
    trade_date date primary key,
    status text not null check (status in ('pending', 'read', 'absent', 'failed')),
    rows integer not null default 0 check (rows >= 0),
    attempted_at timestamptz,
    claimed_until timestamptz,
    last_error text
);

-- O fechamento e o volume de cada papel do universo em cada pregão. `close` é
-- o preço por unidade do lote padrão (o preço da B3 dividido pelo fator de
-- cotação); nulo quando só o fracionário negociou. `traded_value` soma o lote
-- padrão e o fracionário, em reais.
create table market_quotes (
    symbol text not null check (symbol ~ '^[A-Z0-9]{4}[0-9]{1,2}$'),
    trade_date date not null,
    isin text not null,
    kind text not null check (kind in ('stock', 'unit', 'fund')),
    short_name text not null,
    close numeric(20, 8) check (close > 0),
    traded_value numeric(24, 2) not null check (traded_value >= 0),
    trades integer not null check (trades >= 0),
    primary key (symbol, trade_date)
);
create index market_quotes_by_date on market_quotes (trade_date);

-- Os emissores do universo na página pública da B3: o número de ações (ou de
-- cotas) e o nome de pregão. O código CVM vai para `b3_issuer_cvm`, o mesmo
-- caminho dos fundamentos.
create table market_issuers (
    issuer text primary key check (issuer ~ '^[A-Z0-9]{4}$'),
    venue text not null check (venue in ('company', 'fund')),
    trading_name text,
    total_shares numeric check (total_shares > 0),
    fetched_at timestamptz,
    attempted_at timestamptz,
    claimed_until timestamptz,
    last_error text
);

-- Os proventos em dinheiro que a B3 lista para o emissor (os últimos ~12
-- meses), por ISIN: trocados inteiros a cada leitura do emissor.
create table market_dividends (
    issuer text not null references market_issuers (issuer) on delete cascade,
    isin text not null,
    record_date date not null,
    label text not null,
    rate numeric(24, 12) not null check (rate > 0),
    pay_date date
);
create index market_dividends_by_isin on market_dividends (isin, record_date);

-- A tabela pronta do rastreador: uma linha por papel, refeita pela tarefa
-- (nunca na hora da tela). Razões em fração (0,15 = 15%); nulo com o motivo em
-- `gaps` (indicador → código).
create table market_screen (
    symbol text primary key,
    kind text not null check (kind in ('stock', 'unit', 'fund')),
    issuer text not null,
    isin text not null,
    name text not null,
    price numeric(20, 8) not null check (price > 0),
    price_date date not null,
    previous_close numeric(20, 8),
    liquidity numeric(24, 2),
    sessions integer not null,
    sector text,
    subsector text,
    segment text,
    price_to_earnings numeric,
    price_to_book numeric,
    dividend_yield numeric,
    roe numeric,
    net_margin numeric,
    ebitda_margin numeric,
    net_debt_to_ebitda numeric,
    net_debt_to_equity numeric,
    revenue_cagr numeric,
    earnings_cagr numeric,
    market_cap numeric,
    vacancy numeric,
    net_assets numeric,
    earnings_per_share numeric,
    book_value_per_share numeric,
    dividends_12m numeric,
    judicial_recovery boolean,
    gaps jsonb not null default '{}'::jsonb,
    computed_at timestamptz not null
);
create index market_screen_by_kind on market_screen (kind);

-- Quando a tabela foi refeita, e a vez de uma réplica refazê-la.
create table market_screen_runs (
    id boolean primary key default true check (id),
    computed_at timestamptz,
    session date,
    claimed_until timestamptz
);

-- Os ativos que a pessoa segue fora da carteira.
create table market_follows (
    user_id uuid not null references users (id) on delete cascade,
    symbol text not null check (symbol ~ '^[A-Z0-9]{4}[0-9]{1,2}$'),
    created_at timestamptz not null,
    primary key (user_id, symbol)
);

-- Os filtros guardados do rastreador: critérios da pessoa, com nome.
create table market_saved_screens (
    id uuid primary key,
    user_id uuid not null references users (id) on delete cascade,
    name text not null check (char_length(name) between 1 and 60),
    criteria jsonb not null,
    created_at timestamptz not null,
    unique (user_id, name)
);
