-- Ganhar de um índice (docs/estrategias.md § Ganhar de um índice; docs/desempenho.md):
-- o objetivo de desempenho relativo. A carteira contra o CDI (em % dele), ou
-- contra um índice mais pontos ao ano (CDI + 2, IPCA + 6, Ibovespa, IFIX, S&P
-- 500 em reais), medida numa janela principal.
--
-- Tabela à parte, e não um `kind` novo em `objectives`: a versão anterior lê
-- `objectives` e devolve erro de decodificação em `kind` desconhecido (a lista
-- inteira e a tarefa diária quebrariam no meio do rollout). Ela não conhece esta
-- tabela, e nada aqui muda o que ela lê. Só expande.
--
-- O índice, a regra e a janela são domains: valem para o alvo de agora e para o
-- alvo guardado na conquista, com a mesma lista nos dois.
create domain benchmark_index_code as text
    check (value in ('cdi', 'ipca', 'ibov', 'ifix', 'sp500_brl'));
-- `percent_of`: 110 = 110% do CDI (só com o CDI); `spread`: 6 = o índice + 6 pontos ao ano.
create domain benchmark_rule as text check (value in ('percent_of', 'spread'));
create domain benchmark_window as text
    check (value in ('12m', '24m', '36m', '60m', 'since_start', 'since_created'));

create table benchmark_objectives (
    id uuid primary key,
    user_id uuid not null references users (id) on delete cascade,
    -- Nulo = o objetivo de "Todas", medido sobre a soma das carteiras.
    portfolio_id uuid references portfolios (id) on delete cascade,
    index_code benchmark_index_code not null,
    rule benchmark_rule not null,
    value numeric(7, 4) not null,
    main_window benchmark_window not null,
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
    achieved_index_code benchmark_index_code,
    achieved_rule benchmark_rule,
    achieved_value numeric(7, 4),
    achieved_window benchmark_window,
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
    -- A regra decide o resto: `percent_of` só no CDI e em (0, 500]; `spread` em
    -- qualquer índice e em [-50, 50].
    constraint benchmark_rule_fits check (
        case rule
            when 'percent_of' then index_code = 'cdi' and value > 0 and value <= 500
            else value >= -50 and value <= 50
        end
    )
);
create index benchmark_objectives_by_owner on benchmark_objectives (user_id, portfolio_id);
