-- A página do emissor da B3 passa horas travando ou voltando sem corpo
-- (desde 14/12/2026, também para PETR e VALE), e o corpo vazio era lido como
-- "a B3 não conhece o emissor" (`absent`): companhias que negociam todo dia
-- ficaram sem a leitura dos eventos e proventos. Agora o corpo vazio é falha,
-- tentada de novo com uma espera que dobra a cada falha seguida (`failures`,
-- de 6 horas até 30 dias); os `absent` gravados até aqui voltam a ser lidos.
--
-- Só acrescenta coluna com padrão: a versão anterior do app não a lê e segue
-- rodando; o `failed` que ela vê, ela tenta de novo em 6 horas.
alter table b3_history_issuers add column failures integer not null default 0;

update b3_history_issuers
   set status = 'failed', error = 'a B3 respondeu vazio', failures = 1
 where status = 'absent';
