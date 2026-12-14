-- A conferência dos desdobramentos do Yahoo de cada papel listado (o
-- ticker com `.SA`): os eventos ficam em `price_splits` (migração 0030, o
-- cache que o Prumo já tem); aqui, quando e com que ticker o papel foi
-- consultado. O papel fora da bolsa não é consultado (o Yahoo não lista).
-- `absent`: o Yahoo não conhece o ticker.
--
-- Só cria tabela: a versão anterior do app não a lê e segue rodando.
create table b3_history_yahoo (
    isin text primary key,
    symbol text not null,
    status text not null check (status in ('read', 'absent', 'failed')),
    splits integer,
    checked_at timestamptz,
    attempted_at timestamptz not null,
    error text
);
