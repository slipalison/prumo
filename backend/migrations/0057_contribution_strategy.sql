-- A estratégia de aporte (docs/estrategias.md): a que a pessoa escolheu no
-- Aportar fica registrada no aporte, com a distância da meta da carteira e a
-- medida do objetivo antes e depois, calculadas pelo servidor; a que ela deixou
-- escolhida num objetivo vem marcada no Aportar.
--
-- Só expande: colunas novas com nulo (o aporte de antes desta versão fica "sem
-- estratégia registrada") e uma tabela nova. A versão anterior sobe sobre este
-- banco: ela lista as colunas de `contributions` pelo nome e não conhece a
-- tabela nova.
alter table contributions
    add column strategy_kind text check (strategy_kind in ('balanced', 'directed', 'basket')),
    -- As classes e as partes: {"classes": [{"asset_class": "br_reits", "share": "100.00"}]}.
    add column strategy_params jsonb,
    add column objective_id uuid references objectives (id) on delete set null,
    -- A distância da meta da carteira (½·Σ|fatia − meta|, em p.p.).
    add column goal_distance_before numeric(7, 2),
    add column goal_distance_after numeric(7, 2),
    -- A medida do objetivo escolhido: renda média ou piso por mês, ou valor.
    add column objective_before numeric(20, 2),
    add column objective_after numeric(20, 2);

create table objective_strategies (
    objective_id uuid primary key references objectives (id) on delete cascade,
    kind text not null check (kind in ('balanced', 'directed', 'basket')),
    params jsonb not null default '{}'::jsonb,
    updated_at timestamptz not null default now()
);
