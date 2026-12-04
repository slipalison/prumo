-- O prazo desejado do objetivo (a proposta de metas, § 6.1): o mês em que a
-- pessoa quer chegar à meta, gravado como o dia 1 do mês. Com ele, Objetivos
-- mostra quanto aportar por mês para chegar lá (`GET /objectives/{id}/need`).
--
-- Só expande: a coluna é opcional e a versão anterior lista as colunas pelo
-- nome, então sobe sobre este banco e continua gravando objetivos sem prazo.
alter table objectives
    add column target_date date
        check (target_date is null or extract(day from target_date) = 1);
