-- O histórico de proventos da B3 acha a companhia pelo nome de pregão, mas
-- nem sempre na grafia que a página do emissor escreve: `KLABIN S/A` só acha
-- os proventos como `KLABINSA` (a forma que o site da B3 pede). A leitura
-- agora tenta as duas; os emissores com sinal no nome lidos sem proventos
-- voltam à fila.
--
-- Só muda linhas do cache: a versão anterior do app segue rodando.
update b3_history_issuers
   set status = 'failed', error = 'historico pelo nome compacto, relido', failures = 1
 where status = 'read' and cash_rows = 0 and trading_name ~ '[^A-Za-z0-9 ]';
