// Espelho exato do JSON de docs/api.md. Campo novo no contrato entra aqui
// primeiro; o compilador aponta o resto.

import type { AutoAnswer, AutoChange, AutoRuleCode } from "./autoAnswersTypes";
import type { StudyMember } from "./basketTypes";
import type { BenchmarkEffect } from "./benchmarkTypes";
import type { ContributionStrategy, ObjectiveEffect, PlanGoalEffect, StoredStrategy, StrategyChoice } from "./strategyTypes";
import type { Ceiling, CeilingChoice, CeilingMethod, PriceReference, ReferenceGap } from "./ceilingTypes";
import type { TaxInstrument } from "./taxTypes";

export const ASSET_CLASSES = [
  "br_stocks",
  "br_reits",
  "intl_stocks",
  "us_reits",
  "crypto",
  "fixed_income",
  "intl_fixed_income",
] as const;

export type AssetClass = (typeof ASSET_CLASSES)[number];

/** Os checklists de antes: o de empresas e o de imóveis. */
export type ClassChecklistKind = "stocks" | "real_estate";

/**
 * As partes do questionário de ETF (docs/questionario-etf.md): o núcleo, um
 * bloco por tipo e o complemento internacional (X1 e X2).
 */
export type EtfChecklistKind =
  | "etf_core"
  | "etf_broad"
  | "etf_sector"
  | "etf_fixed_income"
  | "etf_crypto"
  | "etf_foreign"
  | "etf_feeder";

export type ChecklistKind = ClassChecklistKind | EtfChecklistKind;

/** O tipo de ETF ("Trocar tipo"). */
export type EtfType = "etf_broad" | "etf_sector" | "etf_fixed_income" | "etf_crypto";

/** O questionário inteiro de um ativo: o da classe ou um de ETF. */
export type QuestionnaireKind = ClassChecklistKind | EtfType;

/** Onde o ETF é negociado: na B3, como BDR de ETF ou nos EUA. */
export type EtfVenue = "b3" | "bdr" | "us";

/** Como o Prumo sabe que o ativo é ETF. */
export type EtfEvidence =
  | "b3_list"
  | "b3_list_fixed_income"
  | "tax_instrument"
  | "index_fund_name"
  | "listed_outside_stocks"
  | "bdr_code"
  | "yahoo_etf";

/** Por que o ativo recebe aquele questionário. */
export type QuestionnaireWhy = "class" | "etf" | "chosen" | "frozen";

/** O questionário de um ativo (docs/api.md § Questionário de ETF). */
export type AssetQuestionnaire = {
  /** `null`: sem questionário (só a nota manual). */
  kind: QuestionnaireKind | null;
  /** As partes, na ordem da tela. */
  checklists: ChecklistKind[];
  why: QuestionnaireWhy;
  /** O que a pessoa escolheu; `null` = o padrão do Prumo. */
  chosen: QuestionnaireKind | null;
  /** `null`: o Prumo não reconhece o ativo como ETF. */
  etf: { venue: EtfVenue; evidence: EtfEvidence; fund_name: string | null; suggested: EtfType | null } | null;
  /** O mercado do ETF, se a pessoa escolher um de ETF. */
  venue: EtfVenue;
  /** O que "Trocar tipo" oferece. */
  options: QuestionnaireKind[];
  /** ETF ainda no questionário da classe sem a pessoa ter escolhido: avisa e oferece a troca. */
  offer: boolean;
  /** Quanto da carteira do ETF da B3 está emprestado (CDA da CVM): fração e o mês da carteira; `null` sem o dado. */
  lending: { share: number; reference: string } | null;
};

/** Um lado da prévia da troca ("Ver como fica"). */
export type QuestionnaireSide = {
  kind: QuestionnaireKind | null;
  checklists: ChecklistKind[];
  score: number;
  score_source: ScoreSource;
  /** nota + 1; negativa ou sem nota, 0. */
  weight: number;
  /** A fatia do peso na classe (fração de 0 a 1), com os outros como estão. */
  class_share: number | null;
  questions: number;
  answered: number;
};

export type QuestionnairePreview = {
  asset_id: string;
  from: QuestionnaireSide;
  to: QuestionnaireSide;
  /** A nota manual vence: a troca não muda a nota. */
  manual: boolean;
};

export type ClassSummary = {
  asset_class: AssetClass;
  target_percent: number;
  current_value: number;
  current_percent: number;
  asset_count: number;
  eligible: boolean;
};

export type PriceSource = "quote" | "manual" | "missing";
export type ScoreSource = "checklist" | "manual" | "none";

export type Asset = {
  id: string;
  asset_class: AssetClass;
  symbol: string | null;
  display_name: string;
  /**
   * Negociado na B3 (ETF, BDR) — cotado em reais, cota inteira. Sempre `true`
   * em Ações Nacionais e FIIs.
   */
  listed_on_b3: boolean;
  /**
   * Título do Tesouro Direto: `symbol` é a chave do título (`TD-IPCA-20350515`),
   * a quantidade é fracionária e o preço de resgate vem da tabela do Tesouro.
   */
  treasury: boolean;
  quantity: number;
  /** Preço efetivo em reais (cotação ou manual). */
  unit_price: number | null;
  /** O preço manual gravado, se houver — vence a cotação. */
  manual_price: number | null;
  /**
   * O teto de preço que a pessoa escolheu (um método ou um valor próprio), com o
   * valor de hoje: acima dele, ou com o método sem valor, o ativo fica fora do
   * aporte. `null` = sem teto.
   */
  ceiling: Ceiling | null;
  currency: string;
  price_source: PriceSource;
  quote_updated_at: string | null;
  current_value: number;
  class_percent: number;
  /**
   * A fatia que o motor mira para o ativo dentro da classe (peso ÷ soma dos
   * pesos dos que recebem aporte, peso = nota + 1), de 0 a 100. Zero para quem
   * não recebe (sem nota, nota negativa ou sem preço).
   */
  ideal_class_percent: number;
  /**
   * Sins − nãos do checklist (pode ser negativa: de −N a +N) ou a manual, de 0
   * a 10. Com `score_source` `none` (nunca avaliado) vem 0, mas é "sem nota".
   */
  score: number;
  score_source: ScoreSource;
  score_override: number | null;
  /** As respostas dadas à mão: vencem sempre. */
  answers: Record<string, boolean>;
  /**
   * A resposta automática de cada pergunta ligada a uma regra, por id da
   * pergunta (docs/respostas-automaticas.md). Conta na nota só onde a pessoa
   * não respondeu.
   */
  auto_answers: Record<string, AutoAnswer>;
  /** As mudanças das automáticas que contam na nota hoje (último ano), da mais nova para a mais velha. */
  auto_changes: AutoChange[];
  /**
   * Setor, subsetor e segmento da fonte pública (B3 nas ações, CVM nos FIIs).
   * Nulos onde não há fonte (EUA, cripto, renda fixa) ou enquanto ela não respondeu.
   */
  sector: string | null;
  subsector: string | null;
  segment: string | null;
  /**
   * Do livro de lançamentos, em reais. `null` = desconhecido (saldo inicial
   * sem preço), diferente de zero. Renda fixa por valor não tem preço médio.
   */
  average_price: number | null;
  cost_basis: number | null;
  unrealized_gain: number | null;
  realized_gain: number | null;
  /** `unrealized_gain / cost_basis`, de 0 a 100 (pode passar de 100 ou ser negativo). */
  return_percent: number | null;
  /** O que o ativo é para o IR (docs/ir.md); `unsupported` fica fora da conta. */
  tax_instrument: TaxInstrument;
  /** O que o Prumo escolheria pela classe, pela B3 e pelo nome. */
  tax_instrument_default: TaxInstrument;
  /**
   * A parte de cada carteira (docs/api.md § Carteiras): numa carteira, uma; em
   * "Todas", uma por carteira que tem o papel. O nome da carteira vem da lista
   * de carteiras (`GET /portfolios`). Ausente em servidor de antes das carteiras.
   */
  portfolios?: AssetPortfolioPart[];
  /**
   * Qual questionário, por quê e o que dá para escolher (docs/questionario-etf.md).
   * Ausente em servidor de antes do questionário de ETF: o da classe.
   */
  questionnaire?: AssetQuestionnaire;
  /** Só na resposta do `POST /assets`: quantas respostas de estudo foram copiadas para o ativo novo. */
  answers_copied?: number;
};

/** A parte de uma carteira numa posição (em "Todas", a quebra da linha juntada). */
export type AssetPortfolioPart = {
  portfolio_id: string;
  /** O ativo naquela carteira (para abrir lá). */
  asset_id: string;
  quantity: number;
  /** Da última leitura: o preço ao vivo atualiza só a linha. */
  current_value: number;
  /** `null` = desconhecido. */
  cost_basis: number | null;
  average_price: number | null;
};

/** De quem é a resposta: uma carteira ou "Todas". */
export type PortfolioScope = { id: string; name: string } | "all";

export type ChecklistQuestion = {
  id: string;
  position: number;
  prompt: string;
  /** A regra que responde sozinha (`GET /auto-rules`); `null`: só a pessoa responde. */
  auto_rule: AutoRuleCode | null;
};

/** As perguntas de cada checklist; as de ETF faltam em servidor de antes delas. */
export type Checklists = Record<ClassChecklistKind, ChecklistQuestion[]> &
  Partial<Record<EtfChecklistKind, ChecklistQuestion[]>>;

/** Por que um ativo não entrou inteiro no lucro total. */
export type ProfitGap = "unknown_cost" | "unknown_realized" | "missing_price";

/**
 * Lucro total: ganho de capital (realizado + não realizado) + proventos
 * recebidos. O que o Prumo não sabe fica de fora e vem em `partial_assets`
 * (docs/api.md § Lucro total).
 */
export type Profit = {
  unrealized: number;
  realized: number;
  income_received: number;
  total: number;
  /** Algum ativo ficou fora (custo desconhecido ou sem cotação): o total é parcial. */
  partial: boolean;
  partial_assets: Array<{ asset_id: string; label: string; reason: ProfitGap }>;
  /** Há venda de ativo já removido da carteira, que o total não enxerga. */
  removed_assets: boolean;
};

export type Portfolio = {
  total_value: number;
  quotes_updated_at: string | null;
  classes: ClassSummary[];
  assets: Asset[];
  profit: Profit;
  checklists: Checklists;
  /** Ausente em servidor anterior às várias carteiras. */
  scope?: PortfolioScope;
};

/** Um ativo no evento `prices` do stream: só o que muda com o preço. */
export type LiveAsset = Pick<
  Asset,
  | "id"
  | "unit_price"
  | "currency"
  | "price_source"
  | "quote_updated_at"
  | "current_value"
  | "class_percent"
  | "unrealized_gain"
  | "return_percent"
  | "ideal_class_percent"
>;

/** Evento `prices` de `GET /portfolio/stream` (docs/api.md § Carteira ao vivo). */
export type LivePrices = {
  total_value: number;
  quotes_updated_at: string | null;
  classes: ClassSummary[];
  assets: LiveAsset[];
  /** Muda com o preço (o ganho não realizado). */
  profit: Profit;
};

export type GoalTargets = Record<AssetClass, number>;

export type GoalsRequest = { targets: Partial<GoalTargets> };
export type GoalsResponse = { targets: GoalTargets };

export type CreateAssetRequest = {
  asset_class: AssetClass;
  symbol?: string;
  display_name?: string;
  quantity?: number;
  amount?: number;
  manual_price?: number | null;
  score_override?: number | null;
  listed_on_b3?: boolean;
  /** Título do Tesouro Direto: `symbol` é a chave que `GET /symbols` devolve. */
  treasury?: boolean;
  /** Ausente ou `null` = sem teto: ativo novo nasce sem teto. */
  ceiling?: CeilingChoice | null;
  /** Preço médio de entrada, em reais (por unidade). Sem ele, custo desconhecido. */
  average_price?: number;
  /** Renda fixa por valor: quanto foi aplicado. */
  invested?: number;
  /** Leva as respostas de estudo do símbolo para o ativo novo (o interruptor do cadastro); ausente = não leva. */
  bring_study_answers?: boolean;
};

export type UpdateAssetRequest = {
  quantity?: number;
  amount?: number;
  display_name?: string;
  manual_price?: number | null;
  score_override?: number | null;
  answers?: Record<string, boolean | null>;
  listed_on_b3?: boolean;
  /** Ausente fica como está; `null` tira o teto. */
  ceiling?: CeilingChoice | null;
  /** `null` volta ao padrão. */
  tax_instrument?: TaxInstrument | null;
  /** "Trocar tipo": o questionário escolhido; `null` volta ao padrão do Prumo. As respostas de antes ficam guardadas. */
  questionnaire?: QuestionnaireKind | null;
};

export type PlanItem = {
  asset_id: string;
  asset_class: AssetClass;
  symbol: string | null;
  display_name: string;
  listed_on_b3: boolean;
  treasury: boolean;
  quantity: number;
  unit_price: number;
  value: number;
  divisible: boolean;
  class_percent_after: number;
  /** Renda mensal que este item soma, estimada pelo que a cota pagou em 12 meses, líquida do IR retido na fonte; `null` sem histórico. */
  estimated_monthly_income: number | null;
  /**
   * Referências públicas de preço (Bazin e Graham nas ações, VP e Rendimento nos
   * FIIs), só as que têm valor e só informativas: presente quando o ativo não
   * tem teto e há ao menos uma. `null` nos demais.
   */
  price_references: PriceReference[] | null;
};

export type PlanClassStatus =
  | "receiving"
  | "below_target"
  | "on_target"
  | "above_target"
  | "blocked"
  | "no_target";

export type PlanClass = {
  asset_class: AssetClass;
  target_percent: number;
  percent_before: number;
  percent_after: number;
  allocated: number;
  status: PlanClassStatus;
};

/**
 * Por que a classe abaixo da meta não recebe: sem ativo, sem nota, só notas
 * negativas entre os avaliados, sem preço, acima do teto de preço, com o teto
 * pelo método sem valor, com os ativos todos no limite de concentração ou,
 * no objetivo de renda, só com quem não paga proventos (`excluded`).
 */
export type BlockReason =
  | "excluded"
  | "no_assets"
  | "unrated"
  | "negative_scores"
  | "unpriced"
  | "above_ceiling"
  | "ceiling_unavailable"
  | "concentration_limit";

export type PlanNotice =
  | { code: "class_blocked"; asset_class: AssetClass; amount: number; reason: BlockReason }
  | { code: "assets_without_price"; symbols: string[] }
  | { code: "assets_without_score"; symbols: string[] }
  | { code: "assets_with_negative_score"; symbols: string[] }
  | { code: "no_targets" }
  | {
      code: "asset_above_ceiling";
      asset_id: string;
      symbol: string;
      unit_price: number;
      max_price: number;
      /** `manual` (valor próprio) ou o método que deu o teto. */
      method: CeilingMethod | "manual";
    }
  | { code: "asset_ceiling_unavailable"; asset_id: string; symbol: string; method: CeilingMethod; reason: ReferenceGap }
  | { code: "concentration_limit"; max_percent: number; asset_ids: string[]; symbols: string[]; amount: number }
  | {
      /** Na cesta: a parte de uma classe que não compra nenhum membro da carteira e para onde foi (`to` vazio: ficou de fora). */
      code: "basket_part_moved";
      asset_class: AssetClass;
      amount: number;
      reason: BasketPartReason;
      /** `price_above_part`: o membro mais barato; `members_cannot_receive`: os membros da carteira na classe. */
      symbols: string[];
      /** `price_above_part`: o preço de uma unidade dele. */
      unit_price: number | null;
      to: AssetClass[];
    };

/** Por que a parte de uma classe da cesta não compra nada. */
export type BasketPartReason = "no_member_in_portfolio" | "price_above_part" | "members_cannot_receive";

/** A renda mensal estimada da carteira antes e depois do aporte (estimativa, não extrato). */
export type PlanIncome = {
  /** `false` quando nenhum ativo tem histórico em cache ainda (o plano não espera o provedor). */
  available: boolean;
  /** Ativos que pagam provento e ficaram sem estimativa. */
  missing: string[];
  added_monthly: number;
  before_monthly: number;
  after_monthly: number;
};

export type Plan = {
  amount: number;
  invested: number;
  change: number;
  unallocated: number;
  total_before: number;
  total_after: number;
  items: PlanItem[];
  classes: PlanClass[];
  notices: PlanNotice[];
  /** `null` quando nenhum ativo da carteira paga provento (só renda fixa e cripto). */
  income: PlanIncome | null;
  /** O caminho do aporte, como foi pedido (ausente no servidor de antes das estratégias). */
  strategy?: StoredStrategy | null;
  /** A distância da meta da carteira antes e depois, em todo caminho. */
  goal_effect?: PlanGoalEffect | null;
  /** O efeito em todos os objetivos ativos (renda nos dois modos e nas duas bases); ausente, o Aportar usa `/objectives/impact`. */
  objective_effects?: ObjectiveEffect[] | null;
  /** O efeito nos objetivos "ganhar de um índice": a conta de empate antes e depois (ausente no servidor de antes deles). */
  benchmark_effects?: BenchmarkEffect[] | null;
  /** Na cesta: os membros de fora da carteira ("Para estudar"), sem valor; vazio nos outros caminhos. */
  study?: StudyMember[];
};

export type ContributionItemRequest = {
  asset_id: string;
  quantity: number;
  unit_price: number;
};

export type ContributionRequest = {
  amount: number;
  /** Quanto do aporte veio do caixa (`GET /cash`); ausente = dinheiro todo de fora. */
  cash_used?: number;
  items: ContributionItemRequest[];
  /** O caminho e o objetivo do plano registrado; o servidor refaz as distâncias com o que foi comprado. */
  strategy?: StrategyChoice;
};

export type ContributionItem = {
  asset_id: string | null;
  symbol: string | null;
  display_name: string;
  quantity: number;
  unit_price: number;
  value: number;
};

export type Contribution = {
  id: string;
  created_at: string;
  amount: number;
  /** A parte do aporte que saiu do caixa. */
  cash_used: number;
  invested: number;
  items: ContributionItem[];
  /** A carteira do aporte (em "Todas", a de cada um). */
  portfolio_id?: string;
  /**
   * O caminho registrado (proposta § 5.4): `null` (ou ausente) nos aportes de
   * antes da versão. O servidor refaz as distâncias e a medida do objetivo
   * com o que foi de fato comprado.
   */
  strategy?: ContributionStrategy | null;
};

export type SymbolSuggestion = {
  symbol: string;
  display_name: string;
  exchange: string;
  suggested_class: AssetClass;
  listed_on_b3: boolean;
  /** Título do Tesouro Direto: cadastre com `treasury: true`. */
  treasury: boolean;
};

export type QuotesRefreshResult = {
  refreshed: number;
  failed: string[];
};

export type Info = { version: string; commit: string };
export type Me = { email: string };

export type Problem = {
  type?: string;
  title?: string;
  status?: number;
  detail?: string;
  code?: string;
  /** Membro de extensão das recusas de referência do Rastreador: o código que falhou. */
  benchmark?: string;
  /** Membro de extensão: o motivo do sem número (`listed_after_base_date`...). */
  gap?: string;
};
