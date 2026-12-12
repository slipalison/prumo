-- A versão do universo com que cada pregão foi lido (docs/mercado.md § A
-- tarefa): a regra de quem entra no universo (domain::market::classify)
-- passou a aceitar a unit com a classe UNT no ISIN (a BPAC11, versão 2), e
-- market_quotes só guarda os papéis do universo. O pregão lido com uma versão
-- anterior (nulo: lido antes desta coluna, a versão 1) não tem o papel novo e
-- é lido de novo pela tarefa do mercado, do mais novo ao mais velho, até 40
-- por rodada; para o papel novo, enquanto isso, ele conta como ainda não
-- lido (history_pending).
--
-- Só expande: a versão anterior do app não lê nem grava a coluna. O pregão
-- que ela ler durante a troca fica nulo e a versão nova o lê de novo.
alter table market_sessions
    add column universe_version smallint check (universe_version > 0);
