-- Assistentes de IA pelo MCP (docs/mcp.md; docs/api.md, "Assistentes de IA").
--
-- `assistant_settings`: o interruptor da pessoa. Nasce desligado (sem linha =
-- desligado); desligado, toda chamada de ferramenta da pessoa é recusada.
--
-- `assistant_clients`: quem já entrou. `client_key` é `oauth:<client_id>` ou
-- `service:<id do token de serviço>` quando o token do Access identifica o
-- cliente, ou `unknown`. `name` é o que o próprio assistente informou.
-- `blocked_at`: bloqueado pela pessoa (só ele é recusado).
--
-- `assistant_access_log`: cada chamada de ferramenta, aceita ou recusada, por
-- 90 dias (o servidor apaga o que passou disso). `kind = 'write'` conta no
-- limite de escritas por minuto, que vale para as duas réplicas por ser lido
-- daqui.
--
-- Só expande: tabelas novas, que a versão anterior ignora.
create table assistant_settings (
    user_id uuid primary key references users (id) on delete cascade,
    enabled boolean not null,
    enabled_since timestamptz,
    updated_at timestamptz not null
);

create table assistant_clients (
    user_id uuid not null references users (id) on delete cascade,
    client_key text not null check (char_length(client_key) between 1 and 200),
    name text check (char_length(name) <= 100),
    first_seen timestamptz not null,
    last_seen timestamptz not null,
    blocked_at timestamptz,
    primary key (user_id, client_key)
);

create table assistant_access_log (
    id uuid primary key,
    user_id uuid not null references users (id) on delete cascade,
    client_key text not null,
    client_name text,
    at timestamptz not null,
    tool text not null check (char_length(tool) <= 60),
    kind text not null check (kind in ('read', 'write')),
    market text,
    symbol text,
    outcome text not null check (
        outcome in (
            'ok', 'refused_disabled', 'refused_blocked', 'refused_rate_limit',
            'refused_not_followed', 'refused_invalid', 'failed'
        )
    ),
    count integer,
    batch_id uuid
);

create index assistant_access_log_by_user on assistant_access_log (user_id, at desc);
