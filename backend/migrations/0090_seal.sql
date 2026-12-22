-- Selo Prumo (docs/selo.md): um sinal só, por ação e por FII, de quatro
-- critérios. Os fatos são dado de mercado (CVM e B3), iguais para todo mundo;
-- os limites e as notas são da pessoa. O estado de cada critério e o nível
-- não ficam no banco: saem dos fatos com os limites e as notas de quem lê
-- (domain/seal.rs), e mudar um limite vale na hora.
--
-- Só expande: tabelas novas, colunas novas que aceitam nulo ou têm padrão, e
-- a regra das ações do assistente com um valor a mais. A versão anterior roda
-- com este banco: não lê as tabelas, grava `cvm_tickers` e `cvm_funds` sem as
-- colunas novas (o leitor novo relê depois, ver abaixo) e lê a ação nova como
-- mudança de uma versão mais nova (texto genérico, sem Desfazer).

-- Os números de cada critério por papel (tarefa de src/seal.rs), sem nada da
-- pessoa. `kind`: a régua (companhia ou fundo). `reason`: por que o papel não
-- tem selo (fundo de papel, ETF, sem dado na CVM...); nulo quando tem. O
-- setor, o subsetor e o segmento (no fundo, o tipo pelo balanço e o segmento
-- que o administrador declara) ficam em colunas: o catálogo e a cobertura das
-- notas leem só eles.
create table seal_facts (
    symbol text primary key check (char_length(symbol) between 1 and 60),
    kind text check (kind in ('company', 'fund')),
    reason text check (char_length(reason) between 1 and 40),
    sector text,
    subsector text,
    segment text,
    facts jsonb not null default '{}'::jsonb,
    computed_at timestamptz not null,
    check (kind is not null or reason is not null)
);

-- A última rodada dos fatos: a impressão do dado que ela leu e a reserva
-- entre as réplicas (por linha, como universe_answer_runs: nenhuma conexão
-- fica presa durante a rodada).
create table seal_runs (
    id boolean primary key default true check (id),
    fingerprint text,
    computed_at timestamptz,
    symbols integer not null default 0,
    duration_ms bigint not null default 0,
    claimed_until timestamptz
);

-- Os limites que a pessoa mudou, na unidade da tela (percentual em
-- percentual: 5 = 5%). Sem linha, o padrão. A faixa e a ordem dos dois
-- limites de cada critério são conferidas no servidor (domain/seal/limits.rs).
create table seal_limits (
    user_id uuid not null references users (id) on delete cascade,
    key text not null check (char_length(key) between 1 and 40),
    value numeric(10, 4) not null check (value >= 0),
    updated_at timestamptz not null default now(),
    primary key (user_id, key)
);

-- As notas de estabilidade que a pessoa dá: a um setor da B3, a um segmento
-- (`setor|subsetor|segmento`), a um segmento de FII (`none`: o administrador
-- não declara) ou a um ativo. Vale a mais específica.
create table seal_grades (
    user_id uuid not null references users (id) on delete cascade,
    scope text not null check (scope in ('sector', 'segment', 'fund_segment', 'asset')),
    key text not null check (char_length(key) between 1 and 300),
    grade text not null check (grade in ('perennial', 'intermediate', 'unstable')),
    updated_at timestamptz not null default now(),
    primary key (user_id, scope, key)
);

-- Desde quando o código negocia e está listado, como a companhia declara no
-- Formulário Cadastral (`Data_Inicio_Negociacao`, `Data_Inicio_Listagem`).
-- `dates_read`: a linha foi gravada por um código que já lê as duas; enquanto
-- houver linha sem a marca no ano de um arquivo, ele é lido de novo, inteiro
-- (a CVM responderia 304 ao GET condicional). Condição no dado, como o
-- `balance_read` da 0037: o pod antigo que regrave o formulário durante o
-- canário tira a marca, e o novo lê de novo, uma vez.
alter table cvm_tickers
    add column trading_since date,
    add column listed_since date,
    add column dates_read boolean not null default false;

-- As dívidas do FII no balanço do informe mensal (`ativo_passivo`):
-- `Obrigacoes_Aquisicao_Imoveis`, `Obrigacoes_Securitizacao_Recebiveis` e
-- `Outros_Valores_Pagar`. `debt_reference_date` e `debt_version` dizem de que
-- informe elas são: só valem com o patrimônio do mesmo informe, e enquanto
-- forem de outro (ou nulas) o arquivo do ano é lido de novo. Aqui uma marca
-- booleana não serve: o pod antigo regrava a linha no lugar, com o patrimônio
-- do mês novo, e deixaria a marca ao lado das dívidas do mês velho.
alter table cvm_funds
    add column property_acquisition_debt numeric,
    add column securitized_receivables_debt numeric,
    add column other_payables numeric,
    add column debt_reference_date date,
    add column debt_version integer;

-- O ajuste do selo pelo assistente (`set_seal`), com histórico e Desfazer.
alter table assistant_changes drop constraint assistant_changes_action_check;
alter table assistant_changes add constraint assistant_changes_action_check check (
    action in (
        'follow', 'unfollow', 'add_asset', 'set_ceiling',
        'create_portfolio', 'update_portfolio', 'set_class_targets',
        'add_transaction', 'update_transaction', 'delete_transaction',
        'register_contribution', 'transfer_position',
        'b3_import',
        'create_objective', 'update_objective', 'delete_objective',
        'set_objective_strategy',
        'add_income', 'update_income', 'delete_income',
        'set_darf_paid', 'set_withholding', 'set_carryforward',
        'create_taxpayer', 'rename_taxpayer',
        'set_asset_limit', 'set_analysis_rules', 'set_income_auto',
        'set_alerts', 'set_basket_settings',
        'save_screen', 'delete_screen',
        'add_question', 'update_question', 'delete_question',
        'set_seal'
    )
);
