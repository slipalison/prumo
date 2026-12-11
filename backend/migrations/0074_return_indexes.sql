-- Rastreador: o retorno no período de cada papel ao lado de um índice de
-- referência. Entram SMLL, IDIV e IBrX 100 (`ibxx`), das mesmas estatísticas
-- históricas da B3 do IFIX, guardados só pelos últimos ~420 dias (fonte e
-- método em docs/mercado.md). Só alarga a lista de códigos aceitos: nenhum
-- dado existente muda.
alter table index_history drop constraint index_history_code_check;
alter table index_history add constraint index_history_code_check
    check (code in ('cdi', 'selic', 'ipca', 'ibov', 'ifix', 'smll', 'idiv', 'ibxx'));
