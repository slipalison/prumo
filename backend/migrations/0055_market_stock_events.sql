-- Os eventos em ações (bonificação, desdobramento, grupamento) que a B3 lista
-- para o emissor do universo, por ISIN, ao lado dos proventos em dinheiro
-- (`market_dividends`): trocados inteiros a cada leitura do emissor.
--
-- O valor do provento da B3 é por cota **da época**. Para somar os 12 meses
-- do DY do rastreador na cota de hoje, cada provento é dividido pelos eventos
-- em ações com data com no mesmo dia ou depois (a mesma regra da estimativa
-- da carteira, `domain::income::estimate::shares_after`; docs/mercado.md).
-- Sem isso, um fundo que desdobra 1:10 no meio do ano soma 6 × 1,00 + 6 × 0,10
-- e mostra DY de 66% em vez de 12%.
--
-- Só expande: a versão anterior sobe sobre este banco (a tabela nova é
-- ignorada por ela). Até o emissor ser lido de novo, a tabela fica vazia e o
-- DY é o de antes.
create table market_stock_events (
    issuer text not null references market_issuers (issuer) on delete cascade,
    isin text not null,
    record_date date not null,
    label text not null,
    -- Percentual na bonificação e no desdobramento; multiplicador no grupamento.
    factor numeric(24, 12) not null check (factor > 0),
    approved_on date
);
create index market_stock_events_by_isin on market_stock_events (isin, record_date);
