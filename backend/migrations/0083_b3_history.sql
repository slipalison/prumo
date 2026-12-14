-- Histórico diário da B3 desde 1995 (docs/mercado.md § Histórico desde 1995):
-- o preço de todo papel à vista do lote padrão (ações, units, FIIs, Fiagro,
-- fundos de índice, BDRs), inclusive os que saíram da bolsa, lido da COTAHIST
-- anual (um arquivo por ano) e, depois, do arquivo de cada pregão. Para o
-- ajuste da simulação, os eventos em ações e os proventos em dinheiro de cada
-- emissor, com o histórico inteiro que a página do emissor da B3 publica.
-- Tarefa em b3_history (lease em job_leases, um ano por vez, retomável).
-- Só tabelas novas: a versão anterior do app não lê nenhuma.

-- Um papel num pregão. A chave é o ISIN (o ticker é reutilizado e muda; nos
-- primeiros meses de 1995 a B3 publica um código antigo no lugar do ISIN, que
-- é ligado ao ISIN pelo ticker, b3_history_links). Os preços são por ação (o
-- da COTAHIST dividido pelo fator de cotação, quote_factor: 1000 nos anos 90),
-- em numeric porque a divisão por potência de 10 é exata e o numeric desses
-- valores ocupa 5 a 7 bytes (menos que um bigint). O volume fica em centavos.
create table b3_history_quotes (
    isin text not null,
    trade_date date not null,
    symbol text not null,
    bdi smallint not null,
    quote_factor integer not null check (quote_factor > 0),
    open_price numeric not null,
    high_price numeric not null,
    low_price numeric not null,
    avg_price numeric not null,
    close_price numeric not null check (close_price > 0),
    trades integer not null,
    quantity bigint not null,
    traded_cents bigint not null,
    primary key (isin, trade_date)
);

-- A área de passagem da carga: as linhas de um arquivo (o anual de um ano,
-- `A2025`, ou o de um pregão, `D20261215`) entram aqui em lotes enquanto o
-- arquivo chega e vão para b3_history_quotes um mês por transação (curta: o
-- pool das tarefas tem uma conexão por réplica). Sem WAL: some num crash, e a
-- carga recomeça o arquivo.
create unlogged table b3_history_staging (
    batch text not null,
    isin text not null,
    issuer text not null,
    kind text not null,
    trade_date date not null,
    symbol text not null,
    bdi smallint not null,
    short_name text not null,
    specification text not null,
    quote_factor integer not null,
    open_price numeric not null,
    high_price numeric not null,
    low_price numeric not null,
    avg_price numeric not null,
    close_price numeric not null,
    trades integer not null,
    quantity bigint not null,
    traded_cents bigint not null
);
create index b3_history_staging_batch on b3_history_staging (batch, trade_date);

-- A carga de cada ano: lido (com as linhas e os pregões), ausente (404: o ano
-- corrente antes do primeiro pregão) ou com falha. `complete`: o arquivo lido
-- foi publicado depois de o ano acabar; o ano lido antes disso é conferido de
-- novo (GET condicional) uma vez, no ano seguinte.
create table b3_history_years (
    year integer primary key check (year >= 1995),
    status text not null check (status in ('loaded', 'absent', 'failed')),
    rows integer,
    sessions integer,
    first_session date,
    last_session date,
    complete boolean not null default false,
    etag text,
    last_modified text,
    downloaded_bytes bigint,
    loaded_at timestamptz,
    attempted_at timestamptz not null,
    error text
);

-- Os pregões que o histórico tem, e de onde vieram.
create table b3_history_sessions (
    trade_date date primary key,
    source text not null check (source in ('annual', 'daily')),
    rows integer not null,
    loaded_at timestamptz not null
);

-- Cada papel: o que ele é (pelo código BDI e pela classe do ISIN do último
-- pregão), o emissor (as 4 letras), o último ticker, nome e especificação, e
-- o primeiro e o último pregão.
create table b3_history_assets (
    isin text primary key,
    issuer text not null,
    kind text not null check (kind in ('stock', 'unit', 'fii', 'fiagro', 'etf', 'bdr')),
    symbol text not null,
    short_name text not null,
    specification text not null,
    bdi smallint not null,
    first_date date not null,
    last_date date not null
);
create index b3_history_assets_issuer on b3_history_assets (issuer);

-- Que ISIN usou cada ticker, e quando (a leitura por ticker).
create table b3_history_symbols (
    symbol text not null,
    isin text not null,
    first_date date not null,
    last_date date not null,
    primary key (symbol, isin)
);

-- O código antigo de 1995 (`PETRACPN`) e o ISIN que o mesmo ticker passou a
-- usar logo depois (`BRPETRACNPR6`): as linhas do código antigo são gravadas
-- com o ISIN.
create table b3_history_links (
    code text primary key,
    isin text not null,
    symbol text not null,
    last_date date not null
);

-- A leitura dos eventos de cada emissor (companhia) na B3: a página do
-- emissor (nome de pregão e eventos em ações) e o histórico de proventos em
-- dinheiro (paginado). `cash_since`: a data com mais antiga que a B3 lista.
create table b3_history_issuers (
    issuer text primary key,
    status text not null check (status in ('read', 'absent', 'failed')),
    trading_name text,
    cash_rows integer,
    stock_rows integer,
    cash_since date,
    fetched_at timestamptz,
    attempted_at timestamptz not null,
    error text
);

-- Proventos em dinheiro do histórico da B3, por emissor e espécie (ON, PN,
-- PNA, UNT...), como a B3 publica: a data com, o tipo, o valor bruto por ação
-- da época (o publicado dividido pelo lote de cotação, 1000 nos anos 90).
-- `seq` separa linhas idênticas (parcela): cada uma é um pagamento.
create table b3_history_cash (
    issuer text not null,
    type_stock text not null,
    record_date date not null,
    label text not null,
    rate numeric not null check (rate > 0),
    seq smallint not null,
    approved_on date,
    primary key (issuer, type_stock, record_date, label, rate, seq)
);

-- Eventos em ações (bonificação, desdobramento, grupamento, cisão...) da
-- página do emissor, pelo ISIN, com o histórico inteiro que ela lista.
create table b3_history_stock_events (
    issuer text not null,
    isin text not null,
    record_date date not null,
    label text not null,
    factor numeric not null,
    seq smallint not null,
    approved_on date,
    primary key (issuer, isin, record_date, label, factor, seq)
);
create index b3_history_stock_events_isin on b3_history_stock_events (isin);

-- A conferência dos desdobramentos do Yahoo de cada papel listado (o
-- ticker com `.SA`): os eventos ficam em `price_splits` (migração 0030, o
-- cache que o Prumo já tem); aqui, quando e com que ticker o papel foi
-- consultado. O papel fora da bolsa não é consultado (o Yahoo não lista).
-- `absent`: o Yahoo não conhece o ticker.
create table b3_history_yahoo (
    isin text primary key,
    symbol text not null,
    status text not null check (status in ('read', 'absent', 'failed')),
    splits integer,
    checked_at timestamptz,
    attempted_at timestamptz not null,
    error text
);
