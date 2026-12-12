-- Os proventos que a conta do retorno total usou em cada período
-- (docs/mercado.md § Retorno no período; o get_asset_profile do MCP os
-- mostra): a mesma lista que deu a soma de `dividends`, guardada junto, na
-- mesma conta. Uma lista de objetos { source, label, record_date, ex_date,
-- rate, amount, pay_date } em ordem de data ex; datas em ISO, valores em
-- texto. Nulo: sem a soma, ou gravado por uma versão anterior (a tarefa
-- regrava tudo na rodada seguinte que refaz a tabela).
--
-- Só expande: a versão anterior do app não lê nem grava a coluna.
alter table market_returns add column dividend_items jsonb;
