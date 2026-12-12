import type { Evidence, EvidenceReason } from "./autoAnswersTypes";
import type { AssetClass } from "./types";

/*
 * Respostas do questionário fora da carteira (respostas de estudo), o
 * histórico com origem e o Desfazer (docs/api.md § Respostas do questionário:
 * estudo, histórico e Desfazer). Espelho exato do JSON.
 */

/** De onde veio a resposta: `app` = na tela, `mcp` = por um assistente de IA. */
export type AnswerOrigin = "app" | "mcp";

/** O que a mudança foi: resposta, desfeita, limpas de uma vez, veio da carteira, foi para a carteira. */
export type AnswerAction = "answer" | "undo" | "clear" | "from_portfolio" | "from_study";

export type AnswerMarket = "b3" | "us";

/** A classe da lista de estudo dos EUA, que escolhe o questionário (ação ou REIT). */
export type UsAnswersClass = "intl_stocks" | "us_reits";

/** A resposta da pessoa numa pergunta (de estudo ou, na carteira, a do ativo). */
export type MyAnswer = {
  answer: boolean;
  origin: AnswerOrigin;
  /** O nome que o assistente informou; `null` quando não se identificou (a tela diz só "via MCP"). */
  client_name: string | null;
  /** O motivo curto que o assistente mandou (texto simples). */
  note: string | null;
  /** `null` em resposta de carteira de antes do histórico. */
  at: string | null;
};

/** O que o dado público responde (a mesma evidência das respostas automáticas). */
export type DataAnswer = {
  answer: boolean | null;
  reason: EvidenceReason | null;
  evidence: Evidence;
  computed_at: string | null;
};

export type AnswerQuestion = {
  question_id: string;
  checklist: string;
  order: number;
  /** O texto da pergunta, como a pessoa escreveu (só existe em tempo de execução). */
  prompt: string;
  /** A regra ligada; `null`: só a pessoa responde. */
  rule: string | null;
  rule_label: string | null;
  /** `null` sem regra. */
  auto: DataAnswer | null;
  mine: MyAnswer | null;
  /** A resposta que vale (a da pessoa vence a do dado); `null` sem nenhuma. */
  effective: boolean | null;
  /** A última mudança da pessoa nesta pergunta: o "Desfazer" da linha. */
  last_event_id: string | null;
};

export type AnswerCounts = {
  total: number;
  /** `mine + by_data`: cada pergunta conta uma vez. */
  answered: number;
  mine: number;
  by_data: number;
  yes: number;
  no: number;
  unanswered: number;
};

/** A parte calculável: as perguntas ligadas a regra, pelo dado. */
export type CalculablePart = { rules: number; yes: number; no: number; no_data: number };

/** O lote mais novo do assistente neste ativo nos últimos 7 dias. */
export type McpBatch = {
  batch_id: string;
  at: string;
  client_name: string | null;
  count: number;
  undone: boolean;
  /** O lote que o desfez; desfazê-lo é o "Refazer". */
  undo_batch_id: string | null;
};

/** Uma mudança no histórico, de estudo ou de carteira. */
export type AnswerEvent = {
  id: string;
  batch_id: string;
  at: string;
  scope: "study" | "portfolio";
  asset_id: string | null;
  portfolio_id: string | null;
  market: AnswerMarket;
  symbol: string;
  /** `null`: a pergunta foi apagada. */
  question_id: string | null;
  prompt: string | null;
  before: boolean | null;
  after: boolean | null;
  origin: AnswerOrigin;
  action: AnswerAction;
  client_name: string | null;
  note: string | null;
  /** Um lote posterior desfez esta mudança. */
  undone: boolean;
};

/** `GET /market/assets/{s}/answers` e `GET /market/us/{s}/answers?class=`. */
export type AssetAnswers = {
  symbol: string;
  market: AnswerMarket;
  asset_class: AssetClass;
  questionnaire: string;
  followed: boolean;
  in_portfolio: boolean;
  asset_id: string | null;
  /** Fora da carteira e sem seguir: responder segue (B3) ou põe na lista de estudo (EUA). */
  auto_follow_on_answer: boolean;
  questions: AnswerQuestion[];
  counts: AnswerCounts;
  score_so_far: number;
  full_score_range: { min: number; max: number };
  calculable: CalculablePart;
  latest_mcp_batch: McpBatch | null;
  events_total: number;
  events: AnswerEvent[];
};

/** `GET …/answers/events?direction=`: o histórico só, por data, até 200; `events_total` conta todas. */
export type AnswerEvents = { events: AnswerEvent[]; events_total: number };

/** `PUT …/answers/{question_id}`. */
export type AnswerWrite = { followed_now: boolean; event_id: string | null; batch_id: string | null };

/** `POST …/answers/clear`. */
export type AnswersCleared = { cleared: number; batch_id: string | null };

/** `POST /market/answers/undo`. */
export type AnswersUndone = { undone: number; skipped: number; batch_id: string | null };

export type UndoTarget = { event_id: string } | { batch_id: string };

/** O andamento do questionário na linha de Seguidos e da lista de estudo (`null` na carteira). */
export type QuestionnaireProgress = {
  answered: number;
  total: number;
  /** As sem resposta; ausente em servidor de antes da nota. */
  unanswered?: number;
  /** A nota, a mesma da página do ativo (sins − nãos das que valem); ausente em servidor de antes dela. */
  score_so_far?: number;
  /** Até onde a nota pode ir com as que faltam (a mesma da página do ativo). */
  full_score_range?: { min: number; max: number };
  last_answer: { origin: AnswerOrigin; at: string } | null;
};

/** De quem são as respostas: o mercado, o símbolo e, nos EUA, a classe. */
export type AnswersTarget = { symbol: string; market: AnswerMarket; usClass?: UsAnswersClass };
