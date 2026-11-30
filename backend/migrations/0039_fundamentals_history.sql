-- Historico de indicadores ano a ano e desconto de holding
-- (docs/fundamentos.md, "Historico ano a ano" e "Desconto de holding").
-- Tudo aqui e REFERENCIA compartilhada entre as carteiras, como o resto dos
-- fundamentos. Nenhuma linha existente muda; nada e "marcado" para trabalho:
-- quem decide reler e o codigo, pela versao do leitor gravada no dado.

-- A versao do leitor que leu cada arquivo. O leitor de DFP passou a guardar
-- os proventos da DVA (juros sobre capital proprio e dividendos, para o
-- payout): arquivo lido por um leitor de versao menor e lido de novo, inteiro,
-- pelo codigo novo (que grava a versao dele). O pod antigo nao conhece a
-- coluna e nao a mexe: nao "consome" a releitura.
alter table cvm_sources add column reader_version integer not null default 0;

-- Um ano de cada FII: o patrimonio e as cotas do informe mensal mais novo do
-- ano (para o P/VP no fim do ano) e a vacancia do informe trimestral mais novo
-- do ano. Os dois lados sao gravados por arquivos diferentes; cada lado so e
-- trocado por um informe igual ou mais novo do mesmo ano.
create table cvm_fund_years (
    cnpj text not null check (char_length(cnpj) <= 20),
    year integer not null check (year between 2000 and 2100),
    nav_reference_date date,
    nav_version integer check (nav_version >= 0),
    net_assets numeric,
    shares numeric,
    vacancy_reference_date date,
    vacancy numeric check (vacancy between 0 and 1),
    vacancy_gap text check (vacancy_gap in ('no_rental_property')),
    properties integer check (properties >= 0),
    updated_at timestamptz not null,
    primary key (cnpj, year),
    check (vacancy is null or vacancy_gap is null)
);

-- Formulario de Referencia, "participacoes em sociedades": o percentual que
-- cada companhia da carteira declara ter em outras sociedades, da versao mais
-- nova do formulario. CNPJs so com os digitos.
create table cvm_holding_stakes (
    holder_cnpj text not null check (holder_cnpj ~ '^[0-9]{14}$'),
    investee_cnpj text not null check (investee_cnpj ~ '^[0-9]{14}$'),
    investee_name text not null check (char_length(investee_name) <= 200),
    -- Percentual do capital total, como a companhia declara (37.52 = 37,52%).
    percent numeric check (percent >= 0 and percent <= 100),
    reference_date date not null,
    version integer not null check (version >= 0),
    updated_at timestamptz not null,
    primary key (holder_cnpj, investee_cnpj)
);

-- Formulario de Referencia da investida, "posicao acionaria": as acoes de
-- cada classe que a holding tem nela, direto e pelas intermediarias que a
-- propria tabela abre (a parte da holding no capital total da intermediaria
-- vezes as acoes da intermediaria). So acionista com 5% ou mais de uma classe
-- aparece na tabela da CVM.
create table cvm_holding_positions (
    holder_cnpj text not null check (holder_cnpj ~ '^[0-9]{14}$'),
    investee_cnpj text not null check (investee_cnpj ~ '^[0-9]{14}$'),
    common numeric not null check (common >= 0),
    preferred numeric not null check (preferred >= 0),
    -- As intermediarias (nomes como a CVM escreve), vazio quando e direto.
    via text[] not null default '{}',
    -- A data mais nova de alteracao das linhas usadas.
    changed_on date,
    reference_date date not null,
    version integer not null check (version >= 0),
    updated_at timestamptz not null,
    primary key (holder_cnpj, investee_cnpj)
);

-- Formulario de Referencia, "capital social": o capital emitido por classe,
-- em acoes, da versao mais nova do formulario.
create table cvm_share_capital (
    cnpj text primary key check (cnpj ~ '^[0-9]{14}$'),
    common numeric not null check (common >= 0),
    preferred numeric not null check (preferred >= 0),
    approved_on date,
    reference_date date not null,
    version integer not null check (version >= 0),
    updated_at timestamptz not null
);

-- Formulario Cadastral, "valores mobiliarios": os codigos de negociacao em
-- bolsa de cada companhia, ainda negociados, da versao mais nova.
create table cvm_tickers (
    cnpj text not null check (cnpj ~ '^[0-9]{14}$'),
    ticker text not null check (ticker ~ '^[A-Z0-9]{4,12}$'),
    -- common (ON), preferred (PN) ou unit.
    kind text not null check (kind in ('common', 'preferred', 'unit')),
    -- PNA, PNB...; vazio na ON, na unit e na PN de classe unica.
    preferred_class text not null default '' check (char_length(preferred_class) <= 10),
    reference_date date not null,
    version integer not null check (version >= 0),
    updated_at timestamptz not null,
    primary key (cnpj, ticker)
);
