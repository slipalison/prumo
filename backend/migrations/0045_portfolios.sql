-- Várias carteiras, fase de EXPANDIR (docs/api.md, "Carteiras"; plano em
-- docs/carteiras-migracao.md). Nenhuma coluna de antes sai, nenhuma chave de
-- que o código de antes dependa sai (abaixo), e esse código (que filtra
-- `user_id`) continua certo em cima dela. A fase de CONTRAIR (0046, na versão
-- seguinte) derruba o que ficou velho.
--
-- A ideia que faz tudo caber: a carteira 1 de cada pessoa tem o MESMO id da
-- pessoa (`portfolios.id = users.id`), e o titular "Eu" também
-- (`taxpayers.id = users.id`). O preenchimento é `portfolio_id = user_id`; o
-- código velho, que filtra `user_id`, vê exatamente as mesmas linhas; os locks
-- por pessoa (`cash:{id}`, `b3_import:{id}`, a renda automática) têm a mesma
-- chave nos pods velhos e novos durante o canário; e a rota sem prefixo é a
-- carteira 1, para sempre.
--
-- Canário (pods velhos e novos no mesmo banco): o pod velho grava sem
-- `portfolio_id`. A coluna tem o padrão "nil" (o uuid de zeros) e um gatilho
-- `before insert` troca o nil pelo `user_id` — a carteira 1. Por que nil e não
-- nulo: em `objectives`, nulo é escolha ("Todas", resposta 5 do dono) e tem de
-- passar; o nil só aparece quando a coluna NÃO veio no insert (o código velho).
--
-- Chaves únicas: a nova (por carteira) nasce aqui. A antiga (por pessoa) que o
-- código velho cita num `on conflict (user_id, ...)` fica de pé ao lado da nova
-- até a 0046 — `goals`, `allocation_settings`, `health_rules`, o
-- `external_ref` de `income_events` e as três do IR —, porque o Postgres só
-- acha o alvo do `on conflict` pelas colunas exatas. A antiga que o código
-- velho NÃO cita (só a usa para recusar duplicado, pelo código 23505, o mesmo
-- com a nova) sai já, trocada pela nova: com só a carteira 1, por carteira e
-- por pessoa são a mesma coisa, e as fatias já podem gravar uma segunda
-- carteira nessas tabelas nos testes.

-- --------------------------------------------------------- titulares --
--
-- Quem declara o IR (o CPF, sem guardar o número). Toda pessoa tem o titular
-- "Eu" (`is_self`), com o id dela. Carteira de familiar ganha outro titular e
-- é apurada à parte (resposta 4 do dono).

create table taxpayers (
    id uuid primary key,
    user_id uuid not null references users (id) on delete cascade,
    name text not null check (char_length(name) between 1 and 60),
    is_self boolean not null default false,
    created_at timestamptz not null default now(),
    unique (id, user_id),
    unique (user_id, name)
);

create unique index taxpayers_one_self on taxpayers (user_id) where is_self;

-- ---------------------------------------------------------- carteiras --
--
-- `taxpayer_id` nulo = a carteira fica fora do IR. `cash_since` é a data do
-- caixa da carteira (era `users.cash_since`, que fica até a 0046 para o código
-- velho). A carteira 1 nunca é arquivada: a rota sem prefixo aponta para ela.

create table portfolios (
    id uuid primary key,
    user_id uuid not null references users (id) on delete cascade,
    name text not null check (char_length(name) between 1 and 60),
    position smallint not null check (position >= 1),
    taxpayer_id uuid,
    cash_since date not null,
    archived_at timestamptz,
    created_at timestamptz not null default now(),
    unique (id, user_id),
    unique (user_id, name),
    foreign key (taxpayer_id, user_id) references taxpayers (id, user_id) on delete set null (taxpayer_id),
    constraint portfolios_first_never_archived check (archived_at is null or id <> user_id)
);

create index portfolios_by_user on portfolios (user_id, position);

insert into taxpayers (id, user_id, name, is_self, created_at)
select id, id, 'Eu', true, created_at from users;

insert into portfolios (id, user_id, name, position, taxpayer_id, cash_since, created_at)
select id, id, 'Minha carteira', 1, id, cash_since, created_at from users;

-- Pessoa nova (inclusive a que o pod velho cria no canário) já nasce com a
-- carteira 1 e o titular "Eu". O `ensure_user` novo também cria os dois (e
-- `on conflict do nothing` aqui e lá).
create function users_first_portfolio() returns trigger
language plpgsql as $$
begin
    insert into taxpayers (id, user_id, name, is_self, created_at)
    values (new.id, new.id, 'Eu', true, new.created_at)
    on conflict do nothing;
    insert into portfolios (id, user_id, name, position, taxpayer_id, cash_since, created_at)
    values (new.id, new.id, 'Minha carteira', 1, new.id, new.cash_since, new.created_at)
    on conflict do nothing;
    return null;
end
$$;

create trigger users_first_portfolio
    after insert on users
    for each row execute function users_first_portfolio();

-- ------------------------------------------- preenchimento no canário --

create function fill_portfolio_id() returns trigger
language plpgsql as $$
begin
    if new.portfolio_id = '00000000-0000-0000-0000-000000000000'::uuid then
        new.portfolio_id := new.user_id;
    end if;
    return new;
end
$$;

create function fill_taxpayer_id() returns trigger
language plpgsql as $$
begin
    if new.taxpayer_id = '00000000-0000-0000-0000-000000000000'::uuid then
        new.taxpayer_id := new.user_id;
    end if;
    return new;
end
$$;

create function fill_scope_id() returns trigger
language plpgsql as $$
begin
    if new.scope_id = '00000000-0000-0000-0000-000000000000'::uuid then
        new.scope_id := new.user_id;
    end if;
    return new;
end
$$;

-- ---------------------------------------------- tabelas por carteira --
--
-- Cada uma: coluna com o padrão nil → preenchimento `= user_id` → chave
-- estrangeira composta `(portfolio_id, user_id)` (a carteira é da mesma pessoa
-- da linha) → gatilho do canário → índices novos ao lado dos antigos.
-- `asset_answers` e `contribution_items` herdam a carteira do ativo e do aporte.

-- assets
alter table assets add column portfolio_id uuid not null default '00000000-0000-0000-0000-000000000000';
update assets set portfolio_id = user_id;
alter table assets add constraint assets_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
create trigger assets_fill_portfolio_id before insert on assets
    for each row execute function fill_portfolio_id();
create index assets_by_portfolio on assets (portfolio_id);
drop index assets_one_symbol_per_class;
create unique index assets_one_symbol_per_class_in_portfolio
    on assets (portfolio_id, asset_class, symbol) where symbol is not null;
-- Alvo da chave dos lançamentos e proventos: o ativo é da mesma carteira.
create unique index assets_id_in_portfolio on assets (id, portfolio_id);

-- goals
alter table goals add column portfolio_id uuid not null default '00000000-0000-0000-0000-000000000000';
update goals set portfolio_id = user_id;
alter table goals add constraint goals_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
create trigger goals_fill_portfolio_id before insert on goals
    for each row execute function fill_portfolio_id();
create unique index goals_one_per_class_in_portfolio on goals (portfolio_id, asset_class);

-- goal_history
alter table goal_history add column portfolio_id uuid not null default '00000000-0000-0000-0000-000000000000';
update goal_history set portfolio_id = user_id;
alter table goal_history add constraint goal_history_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
create trigger goal_history_fill_portfolio_id before insert on goal_history
    for each row execute function fill_portfolio_id();
alter table goal_history drop constraint goal_history_pkey;
alter table goal_history add primary key (portfolio_id, effective_on, asset_class);

-- contributions
alter table contributions add column portfolio_id uuid not null default '00000000-0000-0000-0000-000000000000';
update contributions set portfolio_id = user_id;
alter table contributions add constraint contributions_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
create trigger contributions_fill_portfolio_id before insert on contributions
    for each row execute function fill_portfolio_id();
create index contributions_by_portfolio on contributions (portfolio_id, created_at desc);

-- transactions
alter table transactions add column portfolio_id uuid not null default '00000000-0000-0000-0000-000000000000';
update transactions set portfolio_id = user_id;
alter table transactions add constraint transactions_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
alter table transactions add constraint transactions_asset_in_portfolio_fkey
    foreign key (asset_id, portfolio_id) references assets (id, portfolio_id) on delete set null (asset_id);
create trigger transactions_fill_portfolio_id before insert on transactions
    for each row execute function fill_portfolio_id();
create index transactions_by_portfolio on transactions (portfolio_id, trade_date desc, seq desc);
drop index transactions_one_external_ref;
create unique index transactions_one_external_ref_in_portfolio
    on transactions (portfolio_id, external_ref) where external_ref is not null;

-- income_events
alter table income_events add column portfolio_id uuid not null default '00000000-0000-0000-0000-000000000000';
update income_events set portfolio_id = user_id;
alter table income_events add constraint income_events_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
alter table income_events add constraint income_events_asset_in_portfolio_fkey
    foreign key (asset_id, portfolio_id) references assets (id, portfolio_id) on delete set null (asset_id);
create trigger income_events_fill_portfolio_id before insert on income_events
    for each row execute function fill_portfolio_id();
create index income_events_by_portfolio on income_events (portfolio_id, pay_date desc);
create unique index income_events_one_external_ref_in_portfolio
    on income_events (portfolio_id, external_ref) where external_ref is not null;

-- income_auto_dismissed
alter table income_auto_dismissed add column portfolio_id uuid not null default '00000000-0000-0000-0000-000000000000';
update income_auto_dismissed set portfolio_id = user_id;
alter table income_auto_dismissed add constraint income_auto_dismissed_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
create trigger income_auto_dismissed_fill_portfolio_id before insert on income_auto_dismissed
    for each row execute function fill_portfolio_id();
alter table income_auto_dismissed drop constraint income_auto_dismissed_pkey;
alter table income_auto_dismissed add primary key (portfolio_id, external_ref);

-- objectives: ANULÁVEL. Nulo = objetivo de "Todas" as carteiras (resposta 5 do
-- dono). O que já existe vai para a carteira 1, como o resto; o gatilho só
-- troca o nil (coluna fora do insert, o código velho), nunca o nulo escolhido.
alter table objectives add column portfolio_id uuid default '00000000-0000-0000-0000-000000000000';
update objectives set portfolio_id = user_id;
alter table objectives add constraint objectives_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
create trigger objectives_fill_portfolio_id before insert on objectives
    for each row execute function fill_portfolio_id();
create index objectives_by_portfolio on objectives (portfolio_id, kind, created_at);

-- portfolio_snapshots
alter table portfolio_snapshots add column portfolio_id uuid not null default '00000000-0000-0000-0000-000000000000';
update portfolio_snapshots set portfolio_id = user_id;
alter table portfolio_snapshots add constraint portfolio_snapshots_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
create trigger portfolio_snapshots_fill_portfolio_id before insert on portfolio_snapshots
    for each row execute function fill_portfolio_id();
alter table portfolio_snapshots drop constraint portfolio_snapshots_pkey;
alter table portfolio_snapshots add primary key (portfolio_id, date);

-- performance_rebuilds
alter table performance_rebuilds add column portfolio_id uuid not null default '00000000-0000-0000-0000-000000000000';
update performance_rebuilds set portfolio_id = user_id;
alter table performance_rebuilds add constraint performance_rebuilds_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
create trigger performance_rebuilds_fill_portfolio_id before insert on performance_rebuilds
    for each row execute function fill_portfolio_id();
alter table performance_rebuilds drop constraint performance_rebuilds_pkey;
alter table performance_rebuilds add primary key (portfolio_id);

-- allocation_settings
alter table allocation_settings add column portfolio_id uuid not null default '00000000-0000-0000-0000-000000000000';
update allocation_settings set portfolio_id = user_id;
alter table allocation_settings add constraint allocation_settings_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
create trigger allocation_settings_fill_portfolio_id before insert on allocation_settings
    for each row execute function fill_portfolio_id();
create unique index allocation_settings_one_per_portfolio on allocation_settings (portfolio_id);

-- health_rules
alter table health_rules add column portfolio_id uuid not null default '00000000-0000-0000-0000-000000000000';
update health_rules set portfolio_id = user_id;
alter table health_rules add constraint health_rules_portfolio_fkey
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade;
create trigger health_rules_fill_portfolio_id before insert on health_rules
    for each row execute function fill_portfolio_id();
create unique index health_rules_one_per_rule_in_portfolio on health_rules (portfolio_id, rule);

-- ------------------------------------------------- tabelas por titular --
--
-- O IR é por CPF: o saldo de antes do Prumo, o DARF pago e o IR retido
-- informado são do titular, que junta o livro de todas as carteiras dele.

alter table tax_carryforward add column taxpayer_id uuid not null default '00000000-0000-0000-0000-000000000000';
update tax_carryforward set taxpayer_id = user_id;
alter table tax_carryforward add constraint tax_carryforward_taxpayer_fkey
    foreign key (taxpayer_id, user_id) references taxpayers (id, user_id) on delete cascade;
create trigger tax_carryforward_fill_taxpayer_id before insert on tax_carryforward
    for each row execute function fill_taxpayer_id();
create unique index tax_carryforward_one_per_taxpayer on tax_carryforward (taxpayer_id);

alter table tax_darf_payments add column taxpayer_id uuid not null default '00000000-0000-0000-0000-000000000000';
update tax_darf_payments set taxpayer_id = user_id;
alter table tax_darf_payments add constraint tax_darf_payments_taxpayer_fkey
    foreign key (taxpayer_id, user_id) references taxpayers (id, user_id) on delete cascade;
create trigger tax_darf_payments_fill_taxpayer_id before insert on tax_darf_payments
    for each row execute function fill_taxpayer_id();
create unique index tax_darf_payments_one_per_taxpayer
    on tax_darf_payments (taxpayer_id, year, month, code);

alter table tax_withholding_informed add column taxpayer_id uuid not null default '00000000-0000-0000-0000-000000000000';
update tax_withholding_informed set taxpayer_id = user_id;
alter table tax_withholding_informed add constraint tax_withholding_informed_taxpayer_fkey
    foreign key (taxpayer_id, user_id) references taxpayers (id, user_id) on delete cascade;
create trigger tax_withholding_informed_fill_taxpayer_id before insert on tax_withholding_informed
    for each row execute function fill_taxpayer_id();
create unique index tax_withholding_informed_one_per_taxpayer
    on tax_withholding_informed (taxpayer_id, year, month);

-- ------------------------------------------------------------ alertas --
--
-- O que já valia na última apuração passa a ser por escopo: a carteira (meta,
-- teto, objetivo, saúde) ou o titular (isenção do IR). Sem chave estrangeira:
-- o escopo é uma coisa ou outra. As chaves de antes valem para a carteira 1
-- (e para o titular "Eu", mesmo id): nada é avisado de novo.

alter table alert_seen add column scope_id uuid not null default '00000000-0000-0000-0000-000000000000';
update alert_seen set scope_id = user_id;
create trigger alert_seen_fill_scope_id before insert on alert_seen
    for each row execute function fill_scope_id();
alter table alert_seen drop constraint alert_seen_pkey;
alter table alert_seen add primary key (user_id, scope_id, kind, key);

-- ---------------------------------------------- importação da B3 --
--
-- Cada corretora do extrato (coluna "Instituição") ligada a uma carteira
-- (resposta 3 do dono). Corretora sem ligação: a prévia pergunta. O texto é o
-- da planilha, normalizado pelo código da importação.

create table portfolio_b3_institutions (
    user_id uuid not null references users (id) on delete cascade,
    institution text not null check (char_length(institution) between 1 and 200),
    portfolio_id uuid not null,
    created_at timestamptz not null default now(),
    primary key (user_id, institution),
    foreign key (portfolio_id, user_id) references portfolios (id, user_id) on delete cascade
);

-- ---------------------------------------- transferência entre carteiras --
--
-- Resposta 1 do dono: transferir mantém o custo médio — não é venda no IR nem
-- aporte/resgate no desempenho de "Todas". Dois lançamentos com o mesmo
-- `transfer_id`: `transfer_out` na carteira de origem e `transfer_in` na de
-- destino, com a quantidade e o custo médio por unidade em reais (`unit_price`,
-- nulo quando o custo é desconhecido). A regra (as duas pernas na mesma
-- transação, carteiras diferentes da mesma pessoa, mesma quantidade) é do
-- código do livro. Nenhuma linha assim existe enquanto só há a carteira 1: o
-- pod velho nunca lê um tipo que não conhece.

alter table transactions drop constraint transactions_kind_check;
alter table transactions add constraint transactions_kind_check check (
    kind in ('opening', 'buy', 'sell', 'split', 'reverse_split', 'bonus', 'amortization', 'redemption', 'adjustment',
             'transfer_out', 'transfer_in')
);
alter table transactions
    add column transfer_id uuid,
    add constraint transactions_transfer_has_id
        check ((kind in ('transfer_out', 'transfer_in')) = (transfer_id is not null)),
    add constraint transactions_transfer_in_reais
        check (kind not in ('transfer_out', 'transfer_in') or (currency = 'BRL' and fx_rate is null));
create unique index transactions_one_leg_per_transfer
    on transactions (transfer_id, kind) where transfer_id is not null;

-- --------------------------------------------------- série suja --
--
-- A marca de "refazer a série" passa a ser por carteira. Mesma assinatura (o
-- código velho chama `performance_mark_dirty(user_id, data)`, e o id da pessoa
-- é o da carteira 1); o argumento passa a ser a carteira. Carteira que já
-- sumiu (remoção em cascata) não marca.

drop function performance_mark_dirty(uuid, date);
create function performance_mark_dirty(p_portfolio uuid, p_since date) returns void
language sql as $$
    insert into performance_rebuilds (user_id, portfolio_id, dirty_since, marked_at)
    select p.user_id, p.id, p_since, clock_timestamp()
      from portfolios p
     where p.id = p_portfolio
    on conflict (portfolio_id) do update set
        dirty_since = least(performance_rebuilds.dirty_since, excluded.dirty_since),
        marked_at = excluded.marked_at
$$;

create or replace function transactions_mark_dirty() returns trigger
language plpgsql as $$
begin
    if tg_op in ('UPDATE', 'DELETE') then
        perform performance_mark_dirty(old.portfolio_id, old.trade_date);
    end if;
    if tg_op in ('INSERT', 'UPDATE') then
        perform performance_mark_dirty(new.portfolio_id, new.trade_date);
    end if;
    return null;
end
$$;

create or replace function income_events_mark_dirty() returns trigger
language plpgsql as $$
begin
    if tg_op in ('UPDATE', 'DELETE') then
        perform performance_mark_dirty(old.portfolio_id, old.pay_date);
    end if;
    if tg_op in ('INSERT', 'UPDATE') then
        perform performance_mark_dirty(new.portfolio_id, new.pay_date);
    end if;
    return null;
end
$$;

create or replace function assets_mark_dirty() returns trigger
language plpgsql as $$
declare
    first_trade date;
begin
    select min(trade_date) into first_trade from transactions where asset_id = new.id;
    if first_trade is not null then
        perform performance_mark_dirty(new.portfolio_id, first_trade);
    end if;
    return null;
end
$$;

-- ------------------------------------------------ custo da compra --
--
-- "Todas" é a conta da cota aplicada à soma do patrimônio, do fluxo, dos
-- proventos e do custo da compra do dia de cada carteira (docs/desempenho.md).
-- Os três primeiros já são guardados; o custo da compra passa a ser. Nulo =
-- foto de antes desta coluna (ou gravada por um pod velho no canário): o
-- código novo marca para refazer toda carteira com foto assim, a cada rodada
-- da reconstrução, até não sobrar nenhuma. A marca mora no dado, e não numa
-- linha que a migração grava: o pod velho que refizesse a série consumiria a
-- marca e gravaria a coluna vazia de novo. A cota não muda (a conta é a mesma).

alter table portfolio_snapshots add column purchase_cost numeric(20, 2);
create index portfolio_snapshots_without_purchase_cost
    on portfolio_snapshots (portfolio_id, date) where purchase_cost is null;

-- ------------------------------------------------------------ confere --

do $$
declare
    wrong bigint;
    rel text;
begin
    select count(*) into wrong
      from users u
     where not exists (select 1 from portfolios p where p.id = u.id and p.user_id = u.id and p.cash_since = u.cash_since)
        or not exists (select 1 from taxpayers t where t.id = u.id and t.user_id = u.id and t.is_self);
    if wrong > 0 then
        raise exception 'pessoa sem carteira 1 ou sem titular Eu: %', wrong;
    end if;

    foreach rel in array array['assets', 'goals', 'goal_history', 'contributions', 'transactions',
                               'income_events', 'income_auto_dismissed', 'objectives',
                               'portfolio_snapshots', 'performance_rebuilds', 'allocation_settings',
                               'health_rules'] loop
        execute format('select count(*) from %I where portfolio_id is distinct from user_id', rel) into wrong;
        if wrong > 0 then
            raise exception '% linha(s) de % fora da carteira 1', wrong, rel;
        end if;
    end loop;

    foreach rel in array array['tax_carryforward', 'tax_darf_payments', 'tax_withholding_informed'] loop
        execute format('select count(*) from %I where taxpayer_id is distinct from user_id', rel) into wrong;
        if wrong > 0 then
            raise exception '% linha(s) de % fora do titular Eu', wrong, rel;
        end if;
    end loop;

    select count(*) into wrong from alert_seen where scope_id is distinct from user_id;
    if wrong > 0 then
        raise exception '% linha(s) de alert_seen fora da carteira 1', wrong;
    end if;
end
$$;
