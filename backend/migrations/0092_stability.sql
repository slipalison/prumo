-- O dado da nota de estabilidade calculada do Selo Prumo (docs/selo.md, "A nota
-- calculada"): o resultado da operação de todas as companhias da CVM, inclusive
-- as que saíram da bolsa, e o que o cadastro diz do registro de cada uma. Dado de
-- mercado, igual para todo mundo.
--
-- Só expande: uma tabela nova e duas colunas que aceitam nulo. A versão anterior
-- roda com este banco: não lê a tabela, e o cadastro que ela regravar no canário
-- não toca nas colunas (ela grava a versão do leitor dela, e a nova relê).

-- Uma linha por companhia e exercício, com o ano em que ele termina
-- (`fiscal_year`), o arquivo da DFP de onde veio (`file_year`) e o resultado da
-- operação em reais; negativo é prejuízo. Zero não é resultado: não entra. A
-- leitura de um arquivo troca as linhas dele; `updated_at` só muda na linha que
-- mudou, porque o selo recalcula tudo quando ele anda.
create table cvm_operating_results (
    cvm_code integer not null check (cvm_code > 0),
    fiscal_year integer not null check (fiscal_year between 2000 and 2200),
    file_year integer not null check (file_year between 2010 and 2200),
    result numeric not null check (result <> 0),
    updated_at timestamptz not null default now(),
    primary key (cvm_code, fiscal_year)
);

-- `CATEG_REG` (`Categoria A`: pode ter ação em bolsa) e `TP_MERC` (`BOLSA`) do
-- cadastro. Nulas até o leitor de versão 2 reler o arquivo; e em branco no
-- arquivo para os registros mais antigos.
alter table cvm_companies
    add column category text,
    add column market text;
