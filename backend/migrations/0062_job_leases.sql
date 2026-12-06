-- A vez de cada tarefa em segundo plano entre as réplicas (`store::job_lease`).
-- Antes era um advisory lock de sessão, preso a uma conexão do pool durante a
-- rodada inteira, inclusive enquanto a tarefa esperava a rede (Telegram, CVM,
-- B3, Yahoo, Tesouro): com quatro conexões por réplica, três tarefas assim
-- deixavam as telas sem conexão. Agora a vez é uma linha com prazo, renovado
-- enquanto a tarefa roda; nenhuma conexão fica presa.
--
-- Só expande: uma tabela nova, que a versão anterior não conhece (ela segue
-- com o advisory lock de sessão, e a versão nova também o confere ao pegar a
-- vez, para as duas não rodarem juntas no canário).
create table job_leases (
    key bigint primary key,
    -- A réplica que está com a vez (um uuid por processo).
    holder uuid not null,
    claimed_until timestamptz not null
);
