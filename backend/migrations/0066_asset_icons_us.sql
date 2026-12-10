-- Logos dos EUA e o encaixe de cada logo no círculo (docs/icones.md).
--
-- 1. O símbolo passa a aceitar o formato dos EUA (`BRK-B`, `BF.B`; até 16,
--    como `sec_tickers` desde a 0048). Todo símbolo da B3 já guardado cabe no
--    padrão novo.
-- 2. `fit` e `plate`: como a tela encaixa o logo, decididos ao guardar (o SVG
--    cujo primeiro desenho cobre a viewBox e o PNG de cantos opacos são
--    `bleed`; o resto é `inset`, com a placa clara ou escura pela luminância
--    da marca). `framed_etag` é a versão dos bytes para a qual os dois foram
--    decididos. Nulo, ou de outra versão = ainda não decidido: o logo guardado
--    antes desta versão (ou regravado por uma réplica antiga durante o deploy)
--    ganha os dois na volta seguinte da tarefa dos logos (`crate::icons`), e
--    até lá a tela recebe o padrão do tipo (SVG `bleed`, PNG `inset` claro).
--
-- Só expande: o check fica mais largo e as colunas novas são nulas; a versão
-- anterior não as lê nem as escreve.
alter table asset_icons drop constraint asset_icons_symbol_check;
alter table asset_icons
    add constraint asset_icons_symbol_check check (symbol ~ '^[A-Z0-9][A-Z0-9.-]{0,15}$');
alter table asset_icons
    add column fit text check (fit in ('bleed', 'inset')),
    add column plate text check (plate in ('light', 'dark')),
    add column framed_etag text,
    add constraint asset_icons_plate_only_inset check (plate is null or fit = 'inset');
