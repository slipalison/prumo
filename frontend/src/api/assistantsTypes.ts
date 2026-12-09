import type { AnswerEvent, AnswerMarket } from "./answersTypes";

/*
 * Ajustes › Assistentes de IA (docs/api.md § Assistentes de IA (MCP)): o
 * interruptor da pessoa, quem já entrou e o que fez. Espelho exato do JSON.
 */

export type AssistantClient = {
  /** `oauth:<client_id>`, `service:<id>` ou `unknown` (clientes sem identificação, juntos). */
  id: string;
  /** O nome que o próprio assistente informou; `null`: a tela diz "assistente via MCP". */
  name: string | null;
  first_seen: string;
  last_seen: string;
  answers: number;
  blocked_at: string | null;
};

/** `GET /settings/assistants`. */
export type AssistantsSettings = {
  /** O MCP configurado neste servidor; desligado, `url` é `null` e `missing` lista as variáveis que faltam. */
  server: { enabled: boolean; url: string | null; missing: string[] };
  /** O interruptor da pessoa (nasce desligado). */
  access: { enabled: boolean; since: string | null };
  /** Escritas por minuto aceitas da pessoa, somando todas as ferramentas que gravam. */
  rate_limit_per_minute: number;
  /** Por quantos dias os acessos ficam guardados (as respostas, para sempre). */
  access_log_days: number;
  clients: AssistantClient[];
};

export type ActivityPeriod = "7d" | "30d" | "all";

export type ActivityView = "answers" | "access";

export type ActivityCount = { answers: number; assets: number; accesses: number };

/** Um lote do assistente: uma chamada de ferramenta que gravou respostas. */
export type ActivityBatch = {
  batch_id: string;
  at: string;
  client_name: string | null;
  market: AnswerMarket;
  symbol: string;
  count: number;
  undone: boolean;
  undo_batch_id: string | null;
  events: AnswerEvent[];
};

export type AccessOutcome =
  | "ok"
  | "refused_disabled"
  | "refused_blocked"
  | "refused_rate_limit"
  | "refused_not_followed"
  | "refused_invalid"
  | "failed";

/** Uma chamada de ferramenta, aceita ou recusada. */
export type AccessEntry = {
  at: string;
  client_name: string | null;
  /** O nome da ferramenta MCP (em inglês: é código). */
  tool: string;
  market: AnswerMarket | null;
  symbol: string | null;
  outcome: AccessOutcome;
  /** Respostas gravadas ou desfeitas. */
  count: number | null;
};

/** `GET /assistants/activity?period=&view=`. */
export type AssistantsActivity = {
  period: ActivityPeriod;
  view: ActivityView;
  counts: Record<ActivityPeriod, ActivityCount>;
  batches: ActivityBatch[];
  accesses: AccessEntry[];
};
