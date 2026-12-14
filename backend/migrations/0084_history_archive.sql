-- Histórico para simulação, fora da B3 (docs/tesouro.md, "Histórico de todos
-- os títulos"; docs/mercado.md, "Histórico sob demanda"): o Tesouro Direto
-- inteiro, inclusive os títulos vencidos, desde a primeira data do CSV do
-- Tesouro Transparente; e o histórico que o Yahoo dá, buscado na hora em que
-- alguém pede, das ações e ETFs dos EUA e das criptomoedas. Os índices (CDI,
-- Selic e IPCA desde 1995) e o dólar (PTAX desde 1995) seguem nas tabelas
-- deles (`index_history`, `tax_ptax_daily`), sem mudança de esquema.
--
-- Só cria tabela: a versão anterior não lê nada daqui.

-- Um dia de um título do Tesouro Direto, como o CSV traz: as taxas e os
-- preços da manhã. `symbol` é a chave do título no Prumo
-- (`TD-<tipo>-<aaaammdd>`, a mesma do ativo e da cotação). Preço zero no CSV
-- é título fora de venda (compra) ou sem resgate (venda) no dia: fica nulo.
-- A taxa pode ser negativa (o IPCA+ perto do vencimento, em 2020).
create table treasury_history (
    symbol text not null check (symbol like 'TD-%'),
    date date not null,
    buy_rate numeric(12, 6),
    sell_rate numeric(12, 6),
    buy_price numeric(24, 8) check (buy_price > 0),
    sell_price numeric(24, 8) check (sell_price > 0),
    base_price numeric(24, 8) check (base_price > 0),
    primary key (symbol, date)
);

-- A carga do CSV inteiro (uma linha só): o que a fonte disse do arquivo
-- (`etag`, `last_modified`, para o GET condicional), quando a tarefa olhou por
-- último e quando a última carga terminou, com o que ela viu.
create table treasury_history_loads (
    source text primary key check (source = 'tesouro_transparente'),
    etag text,
    last_modified text,
    checked_at timestamptz not null,
    loaded_at timestamptz,
    first_date date,
    last_date date,
    bonds integer check (bonds >= 0),
    rows integer check (rows >= 0)
);

-- A busca sob demanda de um símbolo do Yahoo (`MSFT`, `BTC-USD`): se a fonte
-- conhece o símbolo, em que moeda ele é cotado, o primeiro pregão que ela
-- deu, quando foi a última ida à fonte (a carga inteira ou só a ponta) e
-- quando a carga desde o começo terminou. O fechamento vai para
-- `price_history`, os desdobramentos para `price_splits` e os proventos para
-- `dividend_archive`, como os de qualquer símbolo.
create table price_demands (
    symbol text primary key check (char_length(symbol) between 1 and 30),
    found boolean not null,
    currency text check (char_length(currency) between 3 and 5),
    first_date date,
    fetched_at timestamptz not null,
    full_at timestamptz
);

-- Os proventos por cota (brutos, na data ex) de todo o histórico que o Yahoo
-- dá de um símbolo buscado sob demanda. Fica fora de `dividend_history`, o
-- cache da estimativa de renda, que guarda só a janela de 10 anos e apaga o
-- que sai dela.
create table dividend_archive (
    symbol text not null,
    ex_date date not null,
    amount numeric(24, 8) not null check (amount > 0),
    primary key (symbol, ex_date)
);
