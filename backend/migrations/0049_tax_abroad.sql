-- IR do exterior (Lei 14.754/2023): a PTAX de cada dia para converter em reais
-- o custo, a venda e o imposto pago lá fora, e o prejuízo do exterior que a
-- pessoa traz de antes do Prumo. Regra, fontes e limites em docs/ir.md § 10.
-- Só expande: a versão anterior não lê nada daqui.

-- A PTAX de fechamento do dólar americano, de compra e de venda, como o Banco
-- Central publica (SGS 10813 e 1, o mesmo número da PTAX do Olinda). A lei
-- converte o custo, a venda e o rendimento pela de venda da data do fato
-- gerador (Lei 14.754/2023, art. 15; IN RFB 2.180/2024, art. 57) e o imposto
-- pago no exterior pela de compra do dia do pagamento (art. 4º, § 2º; IN, art.
-- 12, § 3º). Referência compartilhada entre as carteiras, como a Selic do mês.
create table tax_ptax_daily (
    day date primary key,
    buy numeric(12, 6) not null check (buy > 0),
    sell numeric(12, 6) not null check (sell > 0),
    fetched_at timestamptz not null
);

-- O prejuízo de aplicações financeiras no exterior ainda não compensado, como
-- estava em 1º de janeiro de `year` (o mesmo ano do resto do saldo). A lei
-- deixa compensar nos anos seguintes, uma vez só, pelo valor nominal (Lei
-- 14.754/2023, art. 9º, §§ 2º e 3º; IN RFB 2.180/2024, art. 11, § 3º).
alter table tax_carryforward
    add column abroad_loss numeric(20, 2) not null default 0 check (abroad_loss >= 0);
