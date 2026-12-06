-- A renda por cota de quem está fora da carteira (proposta de Metas § 3.1 e
-- § 6.1; docs/estrategias.md): o rendimento do cenário de cada papel do
-- universo, pela mesma função da carteira (`domain::strategy::yields`), para a
-- régua e a cesta lerem sem refazer a conta. Dado de mercado, igual para todo
-- mundo, refeito pela tarefa do mercado (nunca na hora da tela).
--
-- Quem grava: a frente D (ações, units e FIIs da B3, no fim da rodada do
-- mercado), a F (os ETFs da B3, `kind = 'etf'`) e a G (os papéis dos EUA da
-- lista de estudo, `market = 'us'`). Cada uma troca só as linhas do seu
-- (mercado, tipo), numa transação.
--
-- Só expande: tabelas novas, que a versão anterior ignora.
create table market_income (
    market text not null check (market in ('b3', 'us')),
    symbol text not null check (symbol ~ '^[A-Z0-9][A-Z0-9.-]{0,15}$'),
    -- O tipo do papel: quem grava troca só o seu.
    kind text not null check (kind in ('stock', 'unit', 'fund', 'etf', 'reit')),
    -- Janelas inteiras de 365 dias na média (`n`, de 0 a 5).
    windows smallint not null check (windows between 0 and 5),
    -- O recorrente bruto por cota de hoje de cada janela, da mais nova para a
    -- mais velha (`a_k`); `null` = janela sem dado (antes do primeiro
    -- provento ou não lida), diferente de 0 (janela inteira sem pagamento).
    years jsonb not null,
    average_gross numeric(24, 12) not null,    -- ā, a média bruta
    recent_gross numeric(24, 12) not null,     -- a_0, os 12 meses, sem amortização
    net_factor numeric(7, 6) not null check (net_factor between 0 and 1),
    -- u e u12: o líquido por cota por ano, pela média e pelos 12 meses. O u
    -- não é sempre ā × f (histórico de menos de um ano conta os 12 meses;
    -- parou ou nunca pagou, zero): por isso vai gravado.
    unit_net numeric(24, 12) not null,
    recent_net numeric(24, 12) not null,
    amortization numeric(24, 12) not null default 0,  -- o que saiu da janela 0
    -- 12 números (janeiro a dezembro): o líquido por cota no mês do pagamento,
    -- escalado para a média (Σ = u) e pelos 12 meses (Σ = u12).
    months jsonb not null,
    months_12m jsonb not null,
    jcp_share numeric(7, 6) not null default 0,       -- a parte de JCP nos 12 meses
    first_payment date,
    -- As marcas (`short_history`, `cut`, `stopped`…), cada uma com o seu
    -- número: [{"code": "cut", "percent": "-47.06"}, …].
    marks jsonb not null default '[]'::jsonb,
    -- De onde veio a janela 0 ('b3': os anúncios com rótulo; 'yahoo': o
    -- histórico) e quando o histórico longo foi lido (`null`: ainda não).
    recent_source text not null check (recent_source in ('b3', 'yahoo')),
    history_fetched_at timestamptz,
    computed_at timestamptz not null,
    primary key (market, symbol)
);
create index market_income_by_kind on market_income (market, kind);

-- A rodada das respostas automáticas do universo (`crate::universe_answers`):
-- a impressão do dado da última e a vez de uma réplica. Reserva por linha, e
-- não advisory lock de sessão, para nenhuma das quatro conexões do pool ficar
-- presa durante a rodada.
create table universe_answer_runs (
    id boolean primary key default true check (id),
    fingerprint text,
    computed_at timestamptz,
    claimed_until timestamptz,
    symbols integer not null default 0,
    changed integer not null default 0,
    duration_ms bigint not null default 0
);
