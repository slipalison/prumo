-- O histórico das ações de assistente (0073) passa a guardar a gestão da
-- carteira pelo MCP (docs/mcp.md, "Desfazer"): criar e editar carteira
-- (`create_portfolio`, `update_portfolio`), metas por classe
-- (`set_class_targets`), lançamentos (`add_transaction`,
-- `update_transaction`, `delete_transaction`), o "Registrar comprados" do
-- Aportar (`register_contribution`) e a transferência entre carteiras
-- (`transfer_position`).
--
-- `market`/`symbol` ficam opcionais: a ação na carteira (criar, editar,
-- metas) e o aporte de vários ativos não têm um ativo só. Num lançamento, são
-- os do ativo, de qualquer mercado (cripto, Tesouro, renda fixa sem cotação),
-- e o símbolo pode ser mais longo que o da B3 e dos EUA; renda fixa sem
-- código fica sem símbolo (o nome vai no `after`).
--
-- `undo_state` das ações novas (só do servidor; store/assistant_book.rs): nas
-- do livro, os ids dos lançamentos, as linhas inteiras de antes (para recriar
-- com o mesmo id e a mesma ordem) e o retrato das de depois (só colunas
-- nomeadas), mais o aporte e o ativo que a transferência criou; nas metas, as
-- de antes e as de depois em pontos-base; na carteira criada, nada além do
-- `after`.
--
-- Só expande: regras que aceitam tudo o que as anteriores aceitavam e duas
-- colunas que deixam de ser obrigatórias. A versão anterior roda com este
-- banco e lê as linhas das ações novas como mudança de uma versão mais nova
-- (texto genérico, sem Desfazer; PR #31).
alter table assistant_changes drop constraint assistant_changes_action_check;
alter table assistant_changes add constraint assistant_changes_action_check check (
    action in (
        'follow', 'unfollow', 'add_asset', 'set_ceiling',
        'create_portfolio', 'update_portfolio', 'set_class_targets',
        'add_transaction', 'update_transaction', 'delete_transaction',
        'register_contribution', 'transfer_position'
    )
);

alter table assistant_changes alter column market drop not null;
alter table assistant_changes drop constraint assistant_changes_market_check;
alter table assistant_changes add constraint assistant_changes_market_check check (
    market in ('b3', 'us', 'crypto', 'treasury', 'us_treasury', 'manual')
);

alter table assistant_changes alter column symbol drop not null;
alter table assistant_changes drop constraint assistant_changes_symbol_check;
alter table assistant_changes add constraint assistant_changes_symbol_check check (
    char_length(symbol) between 1 and 100
);
