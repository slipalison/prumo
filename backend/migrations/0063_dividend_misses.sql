-- Os símbolos que o provedor do histórico de proventos (o Yahoo) não tem: a
-- busca respondeu 404. Sem esta linha o papel ficava "renda por cota ainda
-- não lida" para sempre, e a rodada pedia de novo a cada dez minutos; com
-- ela, a tela diz "sem histórico de proventos na fonte" e a busca volta a
-- tentar só quando a leitura vence (um dia), como o cache.
--
-- Só expande: uma tabela nova, que a versão anterior não conhece.
create table dividend_misses (
    -- O símbolo do provedor (`KNRI11.SA`, `AAPL`), como em `dividend_fetches`.
    symbol text primary key,
    fetched_at timestamptz not null
);
