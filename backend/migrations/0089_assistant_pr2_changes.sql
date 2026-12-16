-- O histórico das ações de assistente (0073, 0081, 0082) passa a guardar as
-- escritas do segundo PR do MCP (docs/mcp.md, "Ferramentas" e "Desfazer"):
-- os objetivos e a estratégia de cada um (`create_objective`,
-- `update_objective`, `delete_objective`, `set_objective_strategy`), os
-- proventos lançados à mão (`add_income`, `update_income`, `delete_income`),
-- os dados do IR (`set_darf_paid`, `set_withholding`, `set_carryforward`,
-- `create_taxpayer`, `rename_taxpayer`) e os ajustes (`set_asset_limit`,
-- `set_analysis_rules`, `set_income_auto`, `set_alerts`,
-- `set_basket_settings`, `save_screen`, `delete_screen`, `add_question`,
-- `update_question`, `delete_question`). A renda fixa e os títulos do
-- Tesouro entram como `add_asset`, que já existe.
--
-- Nas ações sobre linhas, `undo_state` (só do servidor;
-- store/assistant_changes/rows.rs) guarda as linhas inteiras de antes, as
-- colunas da tabela naquela hora e o resumo (SHA-256) das colunas da pessoa
-- como a ação as deixou, que o desfazer compara antes de mexer; quando a ação
-- apaga, também o que a cascata leva junto e volta com ela (a pergunta
-- apagada guarda as respostas dela e os eventos do histórico das respostas
-- que apontavam para ela). Nos ajustes (store/assistant_changes/settings.rs),
-- os valores de antes e de depois das chaves mexidas. Nenhuma guarda
-- documento: o titular só tem nome. O livro das ações da 0081 continua em
-- store/assistant_changes/book.rs.
--
-- `target`: a chave do que a ação mudou (`objective:<id>`, `income:<id>`,
-- `darf:<titular>:<ano>-<mês>:<código>`, `alerts`...), para o desfazer
-- segurar a mais velha enquanto uma mais nova no mesmo alvo estiver aberta.
-- Nulo nas ações de antes, que seguem com as regras próprias.
--
-- Só expande: a regra aceita tudo o que a anterior aceitava, e a coluna nova
-- é opcional. A versão anterior roda com este banco, não lê `target` e lê as
-- linhas das ações novas como mudança de uma versão mais nova (texto
-- genérico, sem Desfazer; PR #31).
alter table assistant_changes drop constraint assistant_changes_action_check;
alter table assistant_changes add constraint assistant_changes_action_check check (
    action in (
        'follow', 'unfollow', 'add_asset', 'set_ceiling',
        'create_portfolio', 'update_portfolio', 'set_class_targets',
        'add_transaction', 'update_transaction', 'delete_transaction',
        'register_contribution', 'transfer_position',
        'b3_import',
        'create_objective', 'update_objective', 'delete_objective',
        'set_objective_strategy',
        'add_income', 'update_income', 'delete_income',
        'set_darf_paid', 'set_withholding', 'set_carryforward',
        'create_taxpayer', 'rename_taxpayer',
        'set_asset_limit', 'set_analysis_rules', 'set_income_auto',
        'set_alerts', 'set_basket_settings',
        'save_screen', 'delete_screen',
        'add_question', 'update_question', 'delete_question'
    )
);

alter table assistant_changes
    add column target text check (char_length(target) between 1 and 200);

create index assistant_changes_by_target
    on assistant_changes (user_id, target) where target is not null;
