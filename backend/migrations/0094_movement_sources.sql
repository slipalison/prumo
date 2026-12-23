-- As fontes da tela do movimento do dia (docs/agenda.md, "O IPE de toda a
-- bolsa"; docs/mercado.md, "O volume do dia ao vivo"). Dado de mercado, igual
-- para todo mundo.
--
-- Só expande: duas tabelas novas e colunas que aceitam nulo. A versão anterior roda
-- com este banco: não lê nada disto, e o que ela regravar no canário não toca nas
-- colunas novas.

-- A entrega de resultado das companhias (IPE da CVM, categoria "Dados
-- Econômico-Financeiros": press-release e demonstrações). Fica fora de
-- `corporate_documents` de propósito: a Agenda mostra o resultado pela entrega do
-- ITR e da DFP (`cvm_filing_receipts`), e a versão anterior lê aquela tabela
-- inteira, sem olhar a categoria; o press-release apareceria como um segundo
-- resultado.
create table corporate_results (
    -- `numSequencia` do link da CVM, o mesmo número de `corporate_documents`.
    document_id text primary key check (document_id ~ '^[0-9]{1,20}$'),
    cvm_code integer not null check (cvm_code > 0),
    -- O tipo e a espécie como a CVM escreve ("Press-release").
    title text check (char_length(title) <= 200),
    subject text check (char_length(subject) <= 400),
    reference_date date,
    delivered_on date not null,
    version integer not null check (version >= 0),
    url text not null check (char_length(url) <= 300 and url ~ '^https://'),
    updated_at timestamptz not null
);

create index corporate_results_by_company on corporate_results (cvm_code, delivered_on);

-- Até que dia de entrega o arquivo que a CVM publicou cobre. Só o IPE preenche
-- (`documents:AAAA`); nula até a versão nova ler o arquivo.
alter table cvm_sources add column covered_until date;

-- O volume acumulado do dia que vem junto do preço ao vivo: quantos títulos
-- negociaram, o dia a que o número pertence e a hora do negócio que o trouxe. Os
-- três juntos ou nenhum.
alter table quotes
    add column volume_day date,
    add column day_volume bigint check (day_volume > 0),
    add column volume_at timestamptz,
    add constraint quotes_volume_is_whole
        check ((volume_day is null) = (day_volume is null)
           and (volume_day is null) = (volume_at is null));

-- Os papéis da B3 cuja página alguém está olhando: enquanto a página pede, eles
-- entram na assinatura do preço ao vivo, nas duas réplicas (docs/mercado.md, "O
-- papel da página aberta"). Cada um vence sozinho em `until`. Não diz quem olha.
create table live_watches (
    symbol text primary key check (symbol ~ '^[A-Z0-9]{4,12}$'),
    -- Desde quando é acompanhado, sem interrupção: cotação gravada antes disso
    -- ainda não é a de quem acabou de abrir a página.
    since timestamptz not null,
    until timestamptz not null,
    -- A última vez que uma réplica pediu a cotação dele para a página.
    asked_at timestamptz
);
