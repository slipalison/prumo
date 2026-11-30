-- Imoveis dos FIIs (docs/fundamentos.md, "Imoveis do FII"): o que cada fundo
-- declara no informe trimestral da CVM (`inf_trimestral_fii_imovel_*.csv` e
-- `inf_trimestral_fii_terreno_*.csv`), trimestre a trimestre. Referencia
-- compartilhada entre as carteiras, como o resto da CVM; o estado de cada imovel
-- nao e gravado (sai do endereco na leitura, domain::fund_properties::location)
-- e a vacancia do fundo em cada trimestre tambem sai da conta na leitura.

-- O informe de um fundo num trimestre, na versao mais alta que o arquivo trouxe
-- (reapresentacao vence; um arquivo velho nunca desfaz a reapresentacao). A
-- linha existe mesmo quando o fundo nao declara imovel: "sem imovel" e uma
-- resposta, "sem informe" e outra.
create table cvm_fund_quarters (
    cnpj text not null check (char_length(cnpj) <= 20),
    reference_date date not null,
    version integer not null check (version >= 0),
    updated_at timestamptz not null,
    primary key (cnpj, reference_date)
);

-- Os imoveis do informe, na ordem do arquivo. Os numeros ficam como o fundo
-- declarou (fracao de 0 a 1 nas porcentagens; m2 na area), sem restricao de
-- faixa: ha vacancia negativa e soma de receita de 600% no arquivo, e quem usa
-- decide o que descartar. `kind`: a classe do informe (imovel para renda
-- acabado, em construcao, para venda) ou o terreno.
create table cvm_fund_properties (
    cnpj text not null,
    reference_date date not null,
    position integer not null check (position >= 0),
    kind text not null
        check (kind in ('rental', 'rental_construction', 'sale', 'sale_construction', 'land')),
    name text not null check (char_length(name) <= 255),
    address text not null check (char_length(address) <= 400),
    area numeric,
    vacancy numeric,
    delinquency numeric,
    revenue_share numeric,
    primary key (cnpj, reference_date, position),
    foreign key (cnpj, reference_date)
        references cvm_fund_quarters (cnpj, reference_date) on delete cascade
);
