-- A lista de estudo dos EUA (proposta de Metas § 4.3.6 e § 6.7, frente G): até
-- 100 ações, REITs ou ETFs dos EUA por pessoa, que entram no conjunto "de
-- alguém" que as tarefas já leem (a SEC, o N-PORT, o Yahoo de preço, de
-- proventos e de primeiro pregão, e as respostas automáticas dos EUA). Não há
-- universo dos EUA: não existe preço em lote gratuito (docs/fundamentos.md §
-- Limites). Estar na lista não é recomendação: a pessoa estuda e responde o
-- questionário.
--
-- A classe é a que a pessoa escolhe ao pôr na lista (Ações Internacionais ou
-- REITs), como no cadastro. O limite de 100 é conferido pela API, numa
-- transação que trava a pessoa.
--
-- Só expande: tabela nova, que a versão anterior ignora.
create table study_list (
    user_id uuid not null references users (id) on delete cascade,
    symbol text not null check (symbol ~ '^[A-Z][A-Z0-9.-]{0,9}$'),
    asset_class text not null check (asset_class in ('intl_stocks', 'us_reits')),
    created_at timestamptz not null default now(),
    primary key (user_id, symbol)
);

-- A união das tarefas lê os símbolos de todo mundo.
create index study_list_by_symbol on study_list (symbol);
