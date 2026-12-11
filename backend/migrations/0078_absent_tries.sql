-- O pregão que a B3 respondeu sem arquivo (404) é tentado de novo algumas
-- vezes antes de a resposta valer (docs/mercado.md § Rodada, passo 1): no
-- preenchimento dos pregões antigos, um 404 de uma hora virava "feriado" para
-- sempre e o pregão sumia da conta. Depois das tentativas, o dia em que o
-- Ibovespa fechou é pregão cujo arquivo a B3 não tem mais (o motivo
-- session_unavailable no retorno no período); sem ele, feriado. Só expande: a
-- versão anterior não lê a coluna, e o 404 que ela gravar não conta tentativa
-- (o pregão é tentado de novo).
alter table market_sessions
    add column absent_tries integer not null default 0 check (absent_tries >= 0);

-- O 404 já gravado conta como a primeira tentativa: o pregão antigo volta a
-- ser pedido mais duas vezes.
update market_sessions set absent_tries = 1 where status = 'absent';
