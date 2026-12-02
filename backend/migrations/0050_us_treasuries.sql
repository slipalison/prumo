-- Títulos públicos americanos (Treasury Bills, Notes, Bonds e TIPS) na Renda
-- Fixa Internacional, cadastrados pelo CUSIP e avaliados todo dia pela curva
-- do Tesouro americano. Explicação, fontes e fórmulas em docs/treasuries.md.
--
-- Só expande: a versão anterior sobe sobre este banco (a restrição nova aceita
-- tudo o que a antiga aceitava; as tabelas novas ela não lê).

-- 1. A marca `treasury` ("o preço vem do próprio Tesouro") vale também na Renda
-- Fixa Internacional: lá o título é o Treasury e o símbolo é o CUSIP.
alter table assets drop constraint assets_treasury_is_fixed_income;
alter table assets add constraint assets_treasury_is_fixed_income
    check (not treasury or (asset_class in ('fixed_income', 'intl_fixed_income')
                            and symbol is not null and not listed_on_b3));

-- 2. Os dados de cada título, como o Fiscal Data do Tesouro americano publica
-- ("Treasury Securities Auctions Data"). Compartilhado entre as carteiras,
-- como `quotes`: o 91282CJN2 é o mesmo para todo mundo. Não é dado da pessoa.
create table us_treasury_securities (
    cusip text primary key check (cusip ~ '^[0-9A-Z*@#]{8}[0-9]$'),
    kind text not null check (kind in ('bill', 'note', 'bond', 'tips')),
    -- Cupom em % ao ano; zero no Bill.
    coupon_rate numeric(10, 6) not null check (coupon_rate >= 0),
    issue_date date not null,
    -- De quando os juros correm (a dated date da emissão original).
    dated_date date not null,
    first_coupon date,
    maturity date not null,
    -- TIPS: o CPI de referência da dated date, a base do index ratio.
    ref_cpi_base numeric(14, 6) check (ref_cpi_base > 0),
    term text not null check (char_length(term) between 1 and 40),
    fetched_at timestamptz not null,
    constraint us_treasury_securities_dates check (dated_date <= issue_date and maturity > dated_date),
    constraint us_treasury_securities_tips_cpi check ((kind = 'tips') = (ref_cpi_base is not null)),
    constraint us_treasury_securities_bill_coupon check ((kind = 'bill') = (coupon_rate = 0))
);

-- 3. As curvas par diárias do Tesouro americano (home.treasury.gov): a nominal
-- ("Daily Treasury Par Yield Curve Rates", 1 mês a 30 anos) e a real ("Par Real
-- Yield Curve", 5 a 30 anos, a dos TIPS). Um vértice por linha.
create table us_treasury_curves (
    kind text not null check (kind in ('nominal', 'real')),
    date date not null,
    tenor_years numeric(9, 6) not null check (tenor_years > 0),
    rate numeric(8, 4) not null check (rate between -50 and 100),
    primary key (kind, date, tenor_years)
);

-- 4. O CPI de referência diário dos TIPS (Fiscal Data, "TIPS and CPI Data"):
-- o mesmo para todos os títulos no dia; o index ratio é ele sobre a base.
create table us_treasury_ref_cpi (
    day date primary key,
    ref_cpi numeric(14, 6) not null check (ref_cpi > 0),
    fetched_at timestamptz not null
);

-- 5. O download condicional: o ETag e o Last-Modified de cada arquivo baixado
-- (a curva de cada ano), para a conferência de hora em hora custar um 304.
create table us_treasury_downloads (
    resource text primary key check (char_length(resource) between 1 and 80),
    etag text,
    last_modified text,
    fetched_at timestamptz not null
);

-- 6. Renda: o cupom do Treasury é juro (`interest`, tipo novo) e o que a rodada
-- gera a partir do calendário do título e do livro é uma origem nova
-- (`us_treasury`), derivada como a `b3_announcement`: refeita a cada rodada,
-- sem tocar o que veio da pessoa ou do extrato.
alter table income_events drop constraint income_events_kind_check;
alter table income_events add constraint income_events_kind_check
    check (kind in ('dividend', 'jcp', 'reit_income', 'amortization', 'other', 'interest'));
alter table income_events drop constraint income_events_source_check;
alter table income_events add constraint income_events_source_check
    check (source in ('manual', 'estimate', 'b3_import', 'b3_announcement', 'us_treasury'));
