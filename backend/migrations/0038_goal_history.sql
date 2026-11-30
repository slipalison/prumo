-- Historico das metas por classe (docs/painel.md, "Distancia da meta ao longo do
-- tempo"). A tabela `goals` guarda so a meta de agora; para comparar a fatia de
-- cada mes com a meta que valia naquele mes, cada mudanca de meta grava aqui uma
-- versao: o conjunto inteiro das sete classes, com o dia em que passou a valer
-- (`effective_on`, o dia de Brasilia). Duas mudancas no mesmo dia ficam com a
-- ultima. `goals` segue sendo a meta de agora; nada dela muda.
create table goal_history (
    user_id uuid not null references users (id) on delete cascade,
    effective_on date not null,
    asset_class text not null check (
        asset_class in ('br_stocks', 'br_reits', 'intl_stocks', 'us_reits', 'crypto', 'fixed_income', 'intl_fixed_income')
    ),
    target_bp integer not null check (target_bp between 0 and 10000),
    primary key (user_id, effective_on, asset_class)
);

-- Quem ja tem metas ganha a primeira versao com a meta de hoje, valendo desde o
-- dia do deploy (dia de Brasilia, UTC-3 fixo como no resto do app): nao se sabe
-- desde quando ela vale, e a tela diz que antes do primeiro registro compara
-- com a meta de hoje.
insert into goal_history (user_id, effective_on, asset_class, target_bp)
select user_id, ((now() at time zone 'UTC') - interval '3 hours')::date, asset_class, target_bp
  from goals;
