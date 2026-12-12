import type { AccessEntry, ActivityBatch, AssistantChange, AssistantClient, ChangeAction } from "../../api/assistantsTypes";
import type { SortSpec } from "../../lib/sort";
import { clientName } from "./assistantsStory";

/*
 * A ordem das listas de Ajustes › Assistentes de IA (docs/design.md, "Ordenar
 * tabelas e listas"). "Assistentes que já entraram" chega inteira e ordena no
 * navegador; as três visões da atividade têm teto (100 lotes, 200 acessos,
 * 100 mudanças) e ordenam no servidor, antes do corte (`GET
 * /assistants/activity?sort=&direction=`): as chaves aqui são as do servidor.
 */

/** Quem já entrou: o padrão é o servidor, do último uso para o mais antigo. */
export const CLIENTS_SORT: SortSpec<AssistantClient> = {
  id: "assistentes.clientes",
  defaultIs: { by: "last_seen", dir: "desc" },
  fields: [
    { key: "name", label: "Assistente", kind: "text", value: (client) => clientName(client) },
    { key: "first_seen", label: "Primeira vez", kind: "date", value: (client) => client.first_seen },
    { key: "last_seen", label: "Último uso", kind: "date", value: (client) => client.last_seen },
    { key: "answers", label: "Respostas", kind: "number", value: (client) => client.answers },
  ],
};

/**
 * Falha e recusas primeiro, `ok` por último; um código que a tela ainda não
 * conhece fica logo antes do `ok` (a ordem do servidor, R4).
 */
export const OUTCOME_RANK: readonly string[] = [
  "failed",
  "refused_blocked",
  "refused_disabled",
  "refused_rate_limit",
  "refused_not_followed",
  "refused_not_held",
  "refused_ambiguous",
  "refused_not_found",
  "refused_invalid",
  "other",
  "ok",
];

/** O código do resultado na `rank`: o desconhecido vira "other" (logo antes do `ok`), como no servidor. */
export function outcomeRankOf(outcome: string): string {
  return OUTCOME_RANK.includes(outcome) ? outcome : "other";
}

/**
 * A ordem dos tipos de mudança, a mesma do servidor: as do ativo ("Entrou na
 * carteira", "Entrou nos seus seguidos", "Saiu…", "Teto…"), depois as de
 * carteira e metas, depois as do livro, a importação da B3 e, no fim, a de
 * uma versão mais nova (como no servidor).
 */
export const ACTION_RANK: readonly ChangeAction[] = [
  "add_asset",
  "follow",
  "unfollow",
  "set_ceiling",
  "create_portfolio",
  "update_portfolio",
  "set_class_targets",
  "add_transaction",
  "update_transaction",
  "delete_transaction",
  "register_contribution",
  "transfer_position",
  "b3_import",
  "unknown",
];

/** Todos os acessos. "O que fez" não ordena (a frase é montada na tela); o ativo citado nela entra como campo. */
export const ACCESS_SORT: SortSpec<AccessEntry> = {
  id: "assistentes.acessos",
  defaultIs: { by: "at", dir: "desc" },
  fields: [
    { key: "at", label: "Quando", kind: "date", value: (entry) => entry.at },
    // Sem nome ("assistente via MCP") conta como sem dado e vai para o fim.
    { key: "client", label: "Assistente", kind: "text", value: (entry) => entry.client_name },
    { key: "symbol", label: "Ativo", kind: "text", value: (entry) => entry.symbol },
    { key: "outcome", label: "Resultado", kind: "status", rank: OUTCOME_RANK, value: (entry) => outcomeRankOf(entry.outcome) },
  ],
};

/** As respostas, por lote: ordena os lotes; as mudanças dentro de cada um ficam na ordem dele. */
export const ANSWERS_SORT: SortSpec<ActivityBatch> = {
  id: "assistentes.respostas",
  defaultIs: { by: "at", dir: "desc" },
  fields: [
    { key: "at", label: "Quando", kind: "date", value: (batch) => batch.at },
    { key: "client", label: "Assistente", kind: "text", value: (batch) => batch.client_name },
    { key: "symbol", label: "Ativo", kind: "text", value: (batch) => batch.symbol },
    { key: "count", label: "Respostas", kind: "number", value: (batch) => batch.count },
  ],
};

export const CHANGES_SORT: SortSpec<AssistantChange> = {
  id: "assistentes.mudancas",
  defaultIs: { by: "at", dir: "desc" },
  fields: [
    { key: "at", label: "Quando", kind: "date", value: (change) => change.at },
    { key: "client", label: "Assistente", kind: "text", value: (change) => change.client_name },
    { key: "symbol", label: "Ativo", kind: "text", value: (change) => change.symbol },
    {
      key: "action",
      label: "O que mudou",
      kind: "ordinal",
      rank: ACTION_RANK,
      value: (change) => change.action,
      phrases: ["Pelo tipo de mudança", "Pelo tipo, ao contrário"],
    },
  ],
};
