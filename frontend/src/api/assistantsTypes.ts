import type { AnswerEvent, AnswerMarket } from "./answersTypes";
import type { TransactionKind } from "./ledgerTypes";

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

export type ActivityView = "answers" | "changes" | "access";

/** As contas de um período; `changes` são as mudanças via MCP (seguir, carteira, teto), desfeitas inclusive. */
/** A conta de um período, linha a linha: `batches` são os lotes de respostas (sem o teto da lista). */
export type ActivityCount = { answers: number; assets: number; accesses: number; changes: number; batches: number };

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

/** Os códigos que a tela traduz. */
export type KnownAccessOutcome =
  | "ok"
  | "refused_disabled"
  | "refused_blocked"
  | "refused_rate_limit"
  | "refused_not_followed"
  | "refused_not_held"
  | "refused_ambiguous"
  | "refused_not_found"
  | "refused_invalid"
  | "failed";

/** Um código novo do servidor chega como texto e aparece pelo nome (nunca some). */
export type AccessOutcome = KnownAccessOutcome | (string & Record<never, never>);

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

/** As ações que esta versão conhece: as de um ativo, as de carteira e metas, as do livro e a importação da B3. */
export const KNOWN_CHANGE_ACTIONS = [
  "follow",
  "unfollow",
  "add_asset",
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
] as const;

/**
 * O que o assistente mudou fora do questionário: um ativo, uma carteira, as
 * metas, o livro ou a importação da B3. `unknown`: uma ação gravada por uma
 * versão mais nova do Prumo (depois de uma volta de versão), com um código que
 * esta não conhece; a leitura da API (`readChange`) a traz assim.
 */
export type ChangeAction = (typeof KNOWN_CHANGE_ACTIONS)[number] | "unknown";

/** Os mercados do ativo da mudança (o do livro vai além da B3 e dos EUA). */
export const KNOWN_CHANGE_MARKETS = ["b3", "us", "crypto", "treasury", "us_treasury", "manual"] as const;

/** O mercado do ativo da mudança. */
export type ChangeMarket = (typeof KNOWN_CHANGE_MARKETS)[number];

/**
 * Um teto do histórico de mudanças (`CeilingValue` do contrato; outro nome para
 * não colidir com `Ceiling` de `ceilingTypes.ts`). `value` é o valor próprio;
 * nos métodos vem nulo, e a tela o ignora se vier.
 */
export type ChangeCeiling = {
  method: "none" | "manual" | "bazin" | "graham" | "combined" | "nav" | "fund_yield";
  value: number | null;
};

/** A entrada na carteira: quantidade e preço médio em texto decimal, como o resto da API. */
export type ChangeAdded = { quantity: string; average_price: string | null; ceiling: ChangeCeiling | null };

/** Os campos da carteira: os que a criação deu, ou só os que a edição trocou. */
export type ChangePortfolioFields = { name?: string; position?: number; taxpayer_id?: string | null; archived?: boolean };

/** As metas por classe, em percentual (`{ "br_stocks": 60, … }`). */
export type ChangeTargets = Record<string, number>;

/** Um lançamento do livro, com os números em texto decimal. */
export type ChangeTransaction = {
  id: string;
  kind: TransactionKind;
  trade_date: string;
  quantity: string;
  unit_price: string | null;
  fees: string;
  currency: string;
  fx_rate: string | null;
  name: string;
};

/** O aporte registrado: o valor, o que veio do caixa e as compras. */
export type ChangeContribution = {
  contribution_id: string;
  amount: string;
  cash_used: string;
  items: { symbol: string | null; name: string; quantity: string; unit_price: string; value: string }[];
};

/** A transferência entre carteiras, vista da origem. */
export type ChangeTransfer = {
  transfer_id: string;
  to_portfolio_id: string;
  to_portfolio: string;
  trade_date: string;
  quantity: string;
  created_asset: boolean;
};

/**
 * O que a importação da B3 gravou, em contagens: as carteiras com ativo criado
 * ou atualizado, os lançamentos novos, os que já existiam e foram reconhecidos
 * no extrato, os saldos iniciais e ajustes trocados pelo histórico, os
 * proventos novos e os atualizados (o "a receber" que virou recebido), as
 * corretoras ligadas e os códigos dos ativos criados (até 20, em ordem).
 */
export type ChangeImport = {
  portfolios: number;
  assets_created: number;
  assets_updated: number;
  transactions: number;
  adopted: number;
  replaced_entries: number;
  income: number;
  income_replaced: number;
  linked_institutions: number;
  created_symbols: string[];
};

/** O antes ou o depois de uma mudança: a forma vem da ação. */
export type ChangeValue =
  | ChangeCeiling
  | ChangeAdded
  | ChangePortfolioFields
  | ChangeTargets
  | ChangeTransaction
  | ChangeContribution
  | ChangeTransfer
  | ChangeImport;

/** Por que o Desfazer não vale agora (quando a mudança ainda não foi desfeita). */
export type ChangeBlock = "has_records" | "changed_later" | "limit" | "newer_version";

/** Uma mudança gravada por um assistente (`ChangeDto`). */
export type AssistantChange = {
  id: string;
  at: string;
  /** `null`: a tela diz "assistente via MCP". */
  client_name: string | null;
  action: ChangeAction;
  /** `null` nas mudanças de carteira e de metas (e no aporte com vários ativos; e num mercado que esta versão não conhece). */
  market: ChangeMarket | null;
  symbol: string | null;
  asset_class: string | null;
  /** `null` em seguir e deixar de seguir, ou com a carteira apagada. */
  portfolio: { id: string; name: string } | null;
  /** O teto, os campos da carteira, as metas ou o lançamento de antes. */
  before: ChangeValue | null;
  /** O teto novo, a entrada na carteira, a carteira, as metas, o lançamento, o aporte, a transferência ou o que a importação gravou. */
  after: ChangeValue | null;
  undone: { at: string; origin: "app" | "mcp" } | null;
  can_undo: boolean;
  blocked: ChangeBlock | null;
};

/**
 * Uma mudança como o servidor a manda: uma versão mais nova do Prumo pode ter
 * gravado ações e mercados que esta não conhece. A tela só lê o que passou
 * por `readChange` (`api/assistants.ts`).
 */
export type AssistantChangeWire = Omit<AssistantChange, "action" | "market"> & { action: string; market: string | null };

export type UndoChangeReason = ChangeBlock | "already_undone";

/** `POST /assistants/changes/{id}/undo`: a mudança como ficou, desfeita ou não. */
export type UndoChangeResult = { undone: boolean; reason: UndoChangeReason | null; change: AssistantChange };

/** `GET /assistants/activity?period=&view=`. */
export type AssistantsActivity = {
  period: ActivityPeriod;
  view: ActivityView;
  counts: Record<ActivityPeriod, ActivityCount>;
  batches: ActivityBatch[];
  accesses: AccessEntry[];
  /** Só na visão `changes` (da mais nova, até 100); nas outras, vazia. */
  changes: AssistantChange[];
};

/** A atividade como o servidor a manda (as mudanças antes de `readChange`). */
export type AssistantsActivityWire = Omit<AssistantsActivity, "changes"> & { changes: AssistantChangeWire[] };
