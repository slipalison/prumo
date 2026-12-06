-- A cesta pelos seus critérios (docs/estrategias.md): os números que a pessoa
-- ajusta no cabeçalho da cesta. Sem linha, os padrões: até 5 membros por
-- classe, liquidez média diária de pelo menos R$ 1 milhão (o limiar que as
-- perguntas de FII e de ETF já usam) e no máximo 2 por subsetor (ações) ou por
-- tipo e segmento (FIIs).
--
-- Só expande: uma tabela nova, que a versão anterior não conhece.
create table strategy_settings (
    user_id uuid primary key references users (id) on delete cascade,
    basket_size smallint not null default 5 check (basket_size between 3 and 10),
    min_liquidity numeric(20, 2) not null default 1000000 check (min_liquidity >= 0),
    max_per_segment smallint not null default 2 check (max_per_segment between 1 and 10),
    updated_at timestamptz not null default now()
);
