-- ETF como benchmark do Rastreador (docs/mercado.md § Retorno no período): o
-- fechamento e o volume dos ETFs da B3 (etf_sessions) passam a ficar o mesmo
-- tempo da série do universo (~420 dias; antes, 120), e o retorno no período
-- de cada ETF ganha linha em market_returns. Só expande.

-- O ETF é lido pelo ticker (etf_sessions), não pelo ISIN da série do
-- universo: a linha dele fica sem ISIN.
alter table market_returns alter column isin drop not null;

-- Quantos ETFs o pregão gravou (null: lido por uma versão que não contava).
-- Pregão com ETF gravado e sem nenhuma linha em etf_sessions perdeu o volume
-- (uma réplica da versão anterior, durante a troca de versão, apaga o que
-- passou de 120 dias) e é lido de novo só para os ETFs.
alter table market_sessions add column etf_rows integer check (etf_rows >= 0);

-- O que a versão anterior já apagou (os pregões de mais de 120 dias lidos com
-- os ETFs) volta para a releitura.
update market_sessions s
   set etf_read = false
  from (select trade_date from market_sessions where etf_read
        except
        select trade_date from etf_sessions) lost
 where s.trade_date = lost.trade_date;
