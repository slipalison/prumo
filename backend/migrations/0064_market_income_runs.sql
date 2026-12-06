-- A última rodada da renda por cota do universo (`market_income`): com que
-- impressão do dado ela rodou, quando e quantas linhas gravou
-- (`market::income::IncomeTask`, docs/mercado.md).
--
-- Antes a renda por cota só era refeita quando a tabela do rastreador era
-- refeita, na mesma rodada. Depois de um deploy sem pregão novo, a tabela
-- não mudava e `market_income` ficava vazia (visto em produção em
-- 06/12/2026). Agora a tarefa própria refaz a renda quando a impressão do
-- dado muda (o universo, os anúncios da B3, o histórico do Yahoo, a lista e
-- o dado dos ETFs, o dia), quando a última rodada passou do prazo ou quando
-- nunca rodou.
--
-- A tabela `b3_etfs` (0052) não é usada desde a 0053, que a trocou por
-- `etf_b3_listing`; fica no banco porque migração só expande.
--
-- Só expande: uma tabela nova, que a versão anterior ignora.
create table market_income_runs (
    id boolean primary key default true check (id),
    fingerprint text not null,
    computed_at timestamptz not null,
    row_count integer not null default 0
);
