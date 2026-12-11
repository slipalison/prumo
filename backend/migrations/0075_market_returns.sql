-- Retorno no período do Rastreador (docs/mercado.md § Retorno no período):
-- o de cada papel e o dos índices de referência, trocados junto com a tabela
-- pronta (market_screen) na mesma transação. Regra em domain::returns.
--
-- O período é "ytd" (no ano), "12m" ou um ano fechado ("2025"): o ano fechado
-- ainda não é calculado, mas cabe sem migração; a troca diária apaga só ytd e
-- 12m. A janela é nominal (base_date, end_date) e as datas efetivas ficam ao
-- lado (base_price_date, price_date). Os retornos são frações (0,12 = 12%).
-- gaps: {"price_return": "<motivo>", "total_return": "<motivo>"}, só as
-- medidas sem número.
create table market_returns (
    symbol text not null,
    isin text not null,
    period text not null check (period ~ '^(ytd|12m|[0-9]{4})$'),
    base_date date not null,
    end_date date not null,
    base_price_date date,
    base_close numeric(20, 8),
    price_date date,
    close numeric(20, 8),
    split_factor numeric(24, 12),
    dividends numeric(24, 12),
    price_return numeric,
    total_return numeric,
    gaps jsonb not null default '{}',
    computed_at timestamptz not null,
    primary key (symbol, period)
);

create table market_benchmark_returns (
    benchmark text not null check (benchmark in ('ibov', 'ifix', 'smll', 'idiv', 'ibxx', 'cdi')),
    period text not null check (period ~ '^(ytd|12m|[0-9]{4})$'),
    base_date date not null,
    end_date date not null,
    -- Até quando o dado do índice vai dentro da janela (pode ser antes do fim
    -- quando a fonte ainda não publicou).
    value_as_of date,
    total_return numeric,
    gap text,
    computed_at timestamptz not null,
    primary key (benchmark, period)
);

-- A conta lê a série de cada papel pelo ISIN (o ticker pode mudar).
create index market_quotes_by_isin on market_quotes (isin, trade_date);
