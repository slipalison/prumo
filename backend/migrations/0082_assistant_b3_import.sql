-- O histórico das ações de assistente (0073, 0081) passa a guardar a
-- importação do extrato da B3 pelo MCP (`b3_import`; docs/mcp.md,
-- "Importação da B3" e "Desfazer"): uma linha por gravação aceita, com o resumo do
-- que entrou no `after` (contagens, carteiras e códigos) e, em `undo_state`
-- (só do servidor; store/assistant_changes/imports.rs), o que o desfazer
-- precisa para voltar exatamente ao antes: os ids do que a gravação criou
-- (ativos, lançamentos, proventos), os lançamentos que ganharam o
-- `external_ref`, as linhas inteiras do que ela apagou ou trocou (saldos
-- iniciais e ajustes substituídos, proventos provisionados ou automáticos
-- trocados), as ligações de corretora de antes e o resumo (SHA-256) de como
-- ela deixou tudo, que o desfazer compara antes de mexer.
--
-- `market` é `b3` e `symbol` fica nulo: a importação mexe em vários ativos
-- (a 0081 já deixou o símbolo opcional).
--
-- Só expande: a regra aceita tudo o que a anterior aceitava. A versão
-- anterior roda com este banco e lê as linhas da ação nova como mudança de
-- uma versão mais nova (texto genérico, sem Desfazer; PR #31).
alter table assistant_changes drop constraint assistant_changes_action_check;
alter table assistant_changes add constraint assistant_changes_action_check check (
    action in (
        'follow', 'unfollow', 'add_asset', 'set_ceiling',
        'create_portfolio', 'update_portfolio', 'set_class_targets',
        'add_transaction', 'update_transaction', 'delete_transaction',
        'register_contribution', 'transfer_position',
        'b3_import'
    )
);
