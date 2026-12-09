-- O rendimento-alvo do Bazin dos papéis dos EUA (ação e REIT), em % ao ano,
-- sobre os dividendos brutos em dólar. Fica ao lado do da B3 porque o juro de
-- lá é outro: a referência em dólar com os 6% da B3 sairia baixa demais para
-- quase toda ação americana. Nulo = o padrão do código (3%), como o
-- `bazin_yield` desde a 0024: quem nunca mexeu acompanha o padrão.
--
-- Só expande: uma coluna nova, nula, que a versão anterior ignora.
alter table analysis_settings
    add column bazin_yield_us numeric(5, 2)
        check (bazin_yield_us > 0 and bazin_yield_us <= 100);
