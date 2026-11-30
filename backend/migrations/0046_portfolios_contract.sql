-- Várias carteiras, fase de CONTRAIR (docs/carteiras-migracao.md). A 0045
-- deixou de pé o que o código de antes das carteiras precisava; o código que
-- roda agora (e o pod velho do canário desta versão) já grava a carteira e o
-- titular em toda linha e mira as chaves novas. Aqui sai o que ficou velho:
--
-- 1. as chaves por pessoa que só existiam para o `on conflict (user_id, …)` do
--    código antigo; as por carteira/titular viram a chave primária;
-- 2. os índices por pessoa das tabelas por carteira (os por carteira já
--    existem);
-- 3. o preenchimento do canário (gatilhos `fill_*` e o padrão nil): linha sem
--    carteira passa a falhar alto, em vez de cair na carteira 1;
-- 4. `users.cash_since` (o caixa é da carteira, `portfolios.cash_since`);
-- 5. o custo da compra passa a ser obrigatório na foto.
--
-- O gatilho que cria a carteira 1 e o titular "Eu" de quem chega fica: ele
-- garante no banco que toda pessoa tem os dois.

-- ------------------------------------------------------------- chaves --

alter table goals drop constraint goals_pkey;
alter table goals add constraint goals_pkey primary key using index goals_one_per_class_in_portfolio;

alter table allocation_settings drop constraint allocation_settings_pkey;
alter table allocation_settings
    add constraint allocation_settings_pkey primary key using index allocation_settings_one_per_portfolio;

alter table health_rules drop constraint health_rules_pkey;
alter table health_rules
    add constraint health_rules_pkey primary key using index health_rules_one_per_rule_in_portfolio;

drop index income_events_one_external_ref;

alter table tax_carryforward drop constraint tax_carryforward_pkey;
alter table tax_carryforward
    add constraint tax_carryforward_pkey primary key using index tax_carryforward_one_per_taxpayer;

alter table tax_darf_payments drop constraint tax_darf_payments_pkey;
alter table tax_darf_payments
    add constraint tax_darf_payments_pkey primary key using index tax_darf_payments_one_per_taxpayer;

alter table tax_withholding_informed drop constraint tax_withholding_informed_pkey;
alter table tax_withholding_informed
    add constraint tax_withholding_informed_pkey primary key using index tax_withholding_informed_one_per_taxpayer;

-- ---------------------------------------------------- índices por pessoa --

drop index assets_by_user;
drop index contributions_by_user;
drop index transactions_by_user;
drop index income_events_by_pay_date;
drop index objectives_by_user;

-- ------------------------------------------------ preenchimento do canário --

drop trigger assets_fill_portfolio_id on assets;
drop trigger goals_fill_portfolio_id on goals;
drop trigger goal_history_fill_portfolio_id on goal_history;
drop trigger contributions_fill_portfolio_id on contributions;
drop trigger transactions_fill_portfolio_id on transactions;
drop trigger income_events_fill_portfolio_id on income_events;
drop trigger income_auto_dismissed_fill_portfolio_id on income_auto_dismissed;
drop trigger objectives_fill_portfolio_id on objectives;
drop trigger portfolio_snapshots_fill_portfolio_id on portfolio_snapshots;
drop trigger performance_rebuilds_fill_portfolio_id on performance_rebuilds;
drop trigger allocation_settings_fill_portfolio_id on allocation_settings;
drop trigger health_rules_fill_portfolio_id on health_rules;
drop trigger tax_carryforward_fill_taxpayer_id on tax_carryforward;
drop trigger tax_darf_payments_fill_taxpayer_id on tax_darf_payments;
drop trigger tax_withholding_informed_fill_taxpayer_id on tax_withholding_informed;
drop trigger alert_seen_fill_scope_id on alert_seen;
drop function fill_portfolio_id();
drop function fill_taxpayer_id();
drop function fill_scope_id();

alter table assets alter column portfolio_id drop default;
alter table goals alter column portfolio_id drop default;
alter table goal_history alter column portfolio_id drop default;
alter table contributions alter column portfolio_id drop default;
alter table transactions alter column portfolio_id drop default;
alter table income_events alter column portfolio_id drop default;
alter table income_auto_dismissed alter column portfolio_id drop default;
-- `objectives` fica anulável sem padrão: nulo é o objetivo de "Todas".
alter table objectives alter column portfolio_id drop default;
alter table portfolio_snapshots alter column portfolio_id drop default;
alter table performance_rebuilds alter column portfolio_id drop default;
alter table allocation_settings alter column portfolio_id drop default;
alter table health_rules alter column portfolio_id drop default;
alter table tax_carryforward alter column taxpayer_id drop default;
alter table tax_darf_payments alter column taxpayer_id drop default;
alter table tax_withholding_informed alter column taxpayer_id drop default;
alter table alert_seen alter column scope_id drop default;

-- ------------------------------------------------------- caixa da pessoa --
--
-- A carteira de quem chega começa o caixa no dia em que chega (Brasília), como
-- `users.cash_since` fazia.

create or replace function users_first_portfolio() returns trigger
language plpgsql as $$
begin
    insert into taxpayers (id, user_id, name, is_self, created_at)
    values (new.id, new.id, 'Eu', true, new.created_at)
    on conflict do nothing;
    insert into portfolios (id, user_id, name, position, taxpayer_id, cash_since, created_at)
    values (new.id, new.id, 'Minha carteira', 1, new.id,
            (now() at time zone 'America/Sao_Paulo')::date, new.created_at)
    on conflict do nothing;
    return null;
end
$$;

alter table users drop column cash_since;

-- ------------------------------------------------------ custo da compra --
--
-- O código desde a 0045 grava o custo da compra em toda foto e refaz a que
-- ficou sem ele. Se alguma ainda estiver nula, a série daquela carteira é
-- marcada para refazer desde ela (o pod velho deste canário também grava a
-- coluna, então tanto faz quem refaz) e a coluna recebe zero até lá.

select performance_mark_dirty(portfolio_id, min(date))
  from portfolio_snapshots
 where purchase_cost is null
 group by portfolio_id;
update portfolio_snapshots set purchase_cost = 0 where purchase_cost is null;
drop index portfolio_snapshots_without_purchase_cost;
alter table portfolio_snapshots alter column purchase_cost set not null;

-- ------------------------------------------------------------ confere --
--
-- A carteira e o titular de cada linha a chave estrangeira composta já garante
-- (um nil que tivesse escapado não passaria por ela). Falta a pessoa.

do $$
declare
    wrong bigint;
begin
    select count(*) into wrong
      from users u
     where not exists (select 1 from portfolios p where p.id = u.id and p.user_id = u.id)
        or not exists (select 1 from taxpayers t where t.id = u.id and t.user_id = u.id and t.is_self);
    if wrong > 0 then
        raise exception 'pessoa sem carteira 1 ou sem titular Eu: %', wrong;
    end if;
end
$$;
