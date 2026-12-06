-- Ganhar de um índice (docs/estrategias.md § Ganhar de um índice; docs/desempenho.md):
-- o objetivo de desempenho relativo. A carteira contra o CDI (em % dele), ou
-- contra um índice mais pontos ao ano (CDI + 2, IPCA + 6, Ibovespa, IFIX, S&P
-- 500 em reais), medida numa janela principal.
--
-- Tabela à parte, e não um `kind` novo em `objectives`: a versão anterior lê
-- `objectives` e devolve erro de decodificação em `kind` desconhecido (a lista
-- inteira e a tarefa diária quebrariam no meio do rollout). Ela não conhece esta
-- tabela, e nada aqui muda o que ela lê. Só expande.
create table benchmark_objectives (
    id uuid primary key,
    user_id uuid not null references users (id) on delete cascade,
    -- Nulo = o objetivo de "Todas", medido sobre a soma das carteiras.
    portfolio_id uuid references portfolios (id) on delete cascade,
    index_code text not null check (index_code in ('cdi', 'ipca', 'ibov', 'ifix', 'sp500_brl')),
    -- `percent_of`: 110 = 110% do CDI (só com o CDI); `spread`: 6 = o índice + 6 pontos ao ano.
    rule text not null check (rule in ('percent_of', 'spread')),
    value numeric(7, 4) not null,
    main_window text not null
        check (main_window in ('12m', '24m', '36m', '60m', 'since_start', 'since_created')),
    created_at timestamptz not null default now(),
    -- A conquista: o primeiro fim de mês fechado em que a janela principal, inteira
    -- e de pelo menos 12 meses, ficou acima do alvo, com o índice publicado até lá.
    -- O placar continua mudando depois; a conquista guarda o alvo daquele dia
    -- (índice, regra, valor e janela), a janela e os dois números. Trocar o alvo
    -- apaga a conquista (o que o objetivo mede mudou), como nos outros objetivos.
    achieved_at timestamptz,
    achieved_from date,
    achieved_to date,
    achieved_portfolio_return numeric(12, 8),
    achieved_target_return numeric(12, 8),
    achieved_index_code text check (achieved_index_code in ('cdi', 'ipca', 'ibov', 'ifix', 'sp500_brl')),
    achieved_rule text check (achieved_rule in ('percent_of', 'spread')),
    achieved_value numeric(7, 4),
    achieved_window text
        check (achieved_window in ('12m', '24m', '36m', '60m', 'since_start', 'since_created')),
    -- A conquista é inteira ou não existe.
    constraint benchmark_achievement_whole check (
        (achieved_at is null and achieved_from is null and achieved_to is null
         and achieved_portfolio_return is null and achieved_target_return is null
         and achieved_index_code is null and achieved_rule is null
         and achieved_value is null and achieved_window is null)
        or (achieved_at is not null and achieved_from is not null and achieved_to is not null
         and achieved_portfolio_return is not null and achieved_target_return is not null
         and achieved_index_code is not null and achieved_rule is not null
         and achieved_value is not null and achieved_window is not null)
    ),
    constraint benchmark_percent_only_for_cdi check (rule <> 'percent_of' or index_code = 'cdi'),
    constraint benchmark_value_range check (
        (rule = 'percent_of' and value > 0 and value <= 500)
        or (rule = 'spread' and value >= -50 and value <= 50)
    )
);
create index benchmark_objectives_by_owner on benchmark_objectives (user_id, portfolio_id);
