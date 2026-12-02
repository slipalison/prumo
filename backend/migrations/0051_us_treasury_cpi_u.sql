-- O CPI de referência dos TIPS no dia que o Fiscal Data ainda não publicou:
-- calculado pela regra do Tesouro (31 CFR 356, Appendix B, I.B.3) com o CPI-U
-- do BLS, e trocado pelo oficial quando ele chega. Explicação em
-- docs/treasuries.md.
--
-- Só expande: a versão anterior sobe sobre este banco (a coluna nova tem
-- padrão, e a tabela nova ela não lê).

-- 1. A origem de cada dia: `official` (Fiscal Data, "TIPS and CPI Data") ou
-- `computed` (a fórmula). O que já está guardado veio do Fiscal Data.
alter table us_treasury_ref_cpi
    add column source text not null default 'official'
        check (source in ('official', 'computed'));

-- 2. O CPI-U mensal (all items, U.S. city average, não dessazonalizado: a
-- série CUUR0000SA0 do BLS), um mês por linha, no primeiro dia do mês.
create table us_cpi_u (
    month date primary key check (extract(day from month) = 1),
    value numeric(12, 3) not null check (value > 0),
    fetched_at timestamptz not null
);
