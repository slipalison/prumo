-- A cobertura dos proventos da B3 por emissor (docs/mercado.md § A borda dos
-- 12 meses): desde que data com os proventos guardados cobrem tudo, somando as
-- leituras seguidas (cada uma lista os ~12 meses antes dela). Antes, a conta
-- olhava só a última leitura, e o emissor lido depois do fim da janela (ou a
-- janela de 366 dias) ficava sem a borda coberta a cada releitura. Só expande:
-- a versão anterior não lê a coluna, e a linha que ela gravar sem a coluna
-- volta à conta antiga (domain::returns::b3_coverage).
alter table market_issuers add column dividends_since date;

-- O ponto de partida é a conta antiga: a data com mais antiga guardada ou 365
-- dias antes da última leitura, o que vier antes.
update market_issuers i
   set dividends_since = least(
           (select min(d.record_date) from market_dividends d where d.issuer = i.issuer),
           (i.fetched_at at time zone 'America/Sao_Paulo')::date - 365)
 where i.fetched_at is not null;
