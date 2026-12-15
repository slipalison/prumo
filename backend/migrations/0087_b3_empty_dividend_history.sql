-- O histórico de proventos da B3 (GetListedCashDividends) também falha sem
-- avisar: em 14 e 15/12/2026 devolveu páginas sem linha nenhuma para quem
-- paga (a página do emissor da CEMIG listava 22 proventos recentes), e a
-- leitura gravou "lido, sem proventos". Agora o histórico vazio é falha
-- quando a página do emissor lista proventos recentes ou havia proventos
-- guardados; os lidos sem proventos até aqui voltam à fila (o que de fato
-- não paga custa uma leitura a mais).
--
-- Só muda linhas do cache: a versão anterior do app segue rodando.
update b3_history_issuers
   set status = 'failed', error = 'historico de proventos vazio, relido', failures = 1
 where status = 'read' and cash_rows = 0;
