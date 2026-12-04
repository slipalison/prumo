-- A falha do detalhe da B3 de um ETF fica registrada (docs/dados-etf.md,
-- "Detalhe da B3"). A B3 às vezes responde o detalhe com 200 e corpo vazio
-- (medido em 04/12/2026: de 1 em 25 a 1 em 4 pedidos, ao acaso, em qualquer
-- ETF). A volta tenta de novo na hora; se todas as tentativas vierem vazias, o
-- ETF guarda quando e por quê, e espera 20 h em vez de voltar a cada 15 min.
--
-- Só expande: a versão anterior sobe sobre este banco (as colunas novas são
-- nulas e ela não as lê).
alter table etf_b3_listing
    add column detail_attempted_at timestamptz,
    add column detail_error text check (char_length(detail_error) <= 500);
