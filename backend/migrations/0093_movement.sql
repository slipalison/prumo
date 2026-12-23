-- De quanta gente saiu o movimento de cada papel (docs/movimento.md): a leitura
-- dos últimos 60 pregões de cada ação, unit e FII, o dia de cada grupo e de cada
-- setor, e a rodada que escreveu tudo. Dado de mercado, igual para todo mundo,
-- refeito pela tarefa (`src/movement.rs`) a partir do histórico da B3.
--
-- Só expande: quatro tabelas novas. A versão anterior roda com este banco sem
-- saber delas.
--
-- Variações em fração (0,05 é 5%), dinheiro em reais, tudo `double precision`: é
-- o resultado de uma conta, não um valor guardado.

-- Um papel com leitura, pelo ISIN. `share_class` é a espécie (ON, PN, PNA; nula
-- no FII); `issued` são os títulos emitidos da espécie dele e `issued_gap` diz
-- por que falta. `sibling` é o ISIN do outro papel mais negociado do mesmo
-- emissor. As colunas `next_*` são o normal dele para o pregão que ainda não
-- terminou.
create table movement_papers (
    isin text primary key,
    symbol text not null,
    issuer text not null,
    name text not null,
    kind text not null check (kind in ('stock', 'unit', 'fund')),
    crowd text not null check (crowd in ('stocks', 'funds')),
    share_class text,
    sector text,
    sibling text,
    issued double precision check (issued > 0),
    issued_gap text check (issued_gap in ('unit', 'share_class', 'unknown')),
    last_trade date not null,
    next_usual_move double precision,
    next_usual_quantity double precision,
    next_usual_turnover double precision,
    check (issued is null or issued_gap is null)
);
create index movement_papers_symbol on movement_papers (symbol);

-- Um pregão de um papel, da estreia em diante, também sem negócio
-- (`no_trade`) e sem leitura (`no_reading`, com o motivo em `reasons`). `class`
-- é a classe da pesquisa e `reading`, o que a tela mostra. `beyond_market` é o
-- que ele andou além do mercado; `z`, quantas oscilações normais isso dá.
-- `periods`: os 5 e os 20 pregões até este.
create table movement_days (
    isin text not null,
    trade_date date not null,
    class text not null,
    reading text not null,
    reasons text[] not null,
    last_trade date,
    last_price double precision,
    idle_sessions integer,
    valid_days integer not null,
    close double precision,
    average double precision,
    adjusted_close double precision,
    trades double precision,
    quantity double precision,
    value double precision,
    change double precision,
    average_change double precision,
    market double precision not null,
    beyond_market double precision,
    usual_move double precision,
    z double precision,
    follow_through double precision,
    usual_trades double precision,
    usual_quantity double precision,
    usual_value double precision,
    value_ratio double precision,
    turnover double precision,
    usual_turnover double precision,
    sector_change double precision,
    sector_papers integer not null,
    cash double precision not null,
    stock_event text check (stock_event in ('split', 'reverse_split', 'bonus')),
    periods jsonb not null,
    primary key (isin, trade_date)
);
create index movement_days_session on movement_days (trade_date);

-- O pregão de cada grupo (`sector` nulo) e de cada setor dele: a mediana das
-- variações, o volume contra o normal e quantos papéis saíram do comum.
create table movement_crowds (
    trade_date date not null,
    crowd text not null check (crowd in ('stocks', 'funds')),
    sector text,
    change double precision,
    z double precision,
    value double precision not null,
    value_ratio double precision,
    papers integer not null,
    with_reading integer not null,
    strong_base integer not null,
    strong_up integer not null,
    strong_down integer not null,
    unusual_up integer not null,
    unusual_down integer not null,
    unusual_flat integer not null,
    euphoria integer not null,
    panic integer not null,
    unique nulls not distinct (trade_date, crowd, sector)
);

-- A última rodada, uma linha: o último pregão que ela leu, a impressão do dado de
-- que ela partiu, a versão da regra e quantos dias fora do comum o papel típico
-- de cada grupo tem nos 60.
create table movement_runs (
    id boolean primary key default true check (id),
    session date not null,
    fingerprint text not null,
    rule_version integer not null,
    computed_at timestamptz not null,
    duration_ms bigint not null,
    typical_stock_days double precision,
    typical_fund_days double precision
);
