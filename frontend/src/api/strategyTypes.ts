import type { CandidatePayer } from "./basketTypes";
import type { IncomeMode, NoContribution, ObjectiveKind, Projection, ReceivedEta } from "./objectivesTypes";
import type { ServerGoalEffect } from "./strategyServer";
import type { AssetClass } from "./types";

/*
 * Estratégias de aporte de um objetivo (Planejar › Estratégias) e o caminho do
 * aporte no Aportar. Contrato: `metas-pesquisa/proposta.md` §§ 4.0–4.4, 5.3,
 * 5.4, 6.2 e `telas-f1.md` § 6; as divergências com o servidor ficam em
 * `metas-pesquisa/contrato-f1.md`. Números em JSON são números, como no resto
 * da API; percentuais de 0 a 100; meses `AAAA-MM`.
 */

/** Uma classe de um caminho direcionado e a parte dela no aporte (até duas casas; as partes somam 100). */
export type StrategyClassShare = { asset_class: AssetClass; share: number };

/**
 * Como o aporte entra. `balanced` é o de sempre (pela meta da carteira);
 * `directed`, só nas classes escolhidas, na divisão escolhida; `basket` (fase
 * 2), nas classes escolhidas, só para os membros da cesta que já estão na
 * carteira (os de fora ficam em "Para estudar", nunca no plano).
 */
export type StrategyParams =
  | { kind: "balanced" }
  | { kind: "directed"; classes: StrategyClassShare[] }
  | { kind: "basket"; classes: StrategyClassShare[] };

/** O tipo do caminho gravado num aporte. */
export type StrategyKind = "balanced" | "directed" | "basket";

/** O que vai no `POST /plans` e no `POST /contributions`: o caminho e, se houver, o objetivo do aporte. */
export type StrategyChoice = StrategyParams & { objective_id?: string | null };

/** O sentido da distância da meta: menos de 0,05 p.p. de diferença é "não muda". */
export type GoalVerdict = "closer" | "farther" | "unchanged";

/** A distância da meta da carteira antes e depois (proposta § 4.4). */
export type GoalEffect = {
  /** `½·Σ|fatia − meta|`, em p.p., antes. */
  distance_before: number;
  distance_after: number;
  verdict: GoalVerdict;
  /**
   * Só no direcionado a uma classe abaixo da meta: até quanto o aporte nela
   * ainda aproxima a carteira da meta (`null` no resto).
   */
  turning_point: number | null;
  /** Quanto de aporte nas outras classes traz de volta à meta quem ficou acima, antes e depois. */
  back_to_target_before: number;
  back_to_target_after: number;
  /** As classes com meta zero e valor depois: com alguma, a carteira não volta à meta sem vender. */
  needs_selling_after: AssetClass[];
};

/** Uma classe antes e depois, contra a meta de verdade (o mesmo desenho do `BalancePanel`). */
export type StrategyClassEffect = {
  asset_class: AssetClass;
  target_percent: number;
  percent_before: number;
  percent_after: number;
  allocated: number;
};

/** A data nas duas leituras da meta: reais de hoje (a do título) e reais da época. */
export type EtaPair = { today: Projection; nominal: Projection };

/** A faixa do prazo: o pessimista e o otimista, nas duas leituras. */
export type EtaRange = { pessimistic: EtaPair; optimistic: EtaPair };

/** O aporte para o prazo, além do valor: se o de hoje já basta, ou por que não há conta. */
export type RequiredNote = { already_enough: boolean; reason: NoContribution | null };

/** Por que um caminho não fecha a conta (a linha fica, com o motivo). */
export type StrategyGap =
  /** Pela meta da carteira, sem metas por classe: não há como dividir. */
  | { code: "no_targets" }
  /** O dinheiro novo do caminho não rende proventos: sem capital para renda. */
  | { code: "no_yield" }
  /**
   * Objetivo de renda: a classe do direcionado não paga proventos (Renda Fixa
   * sem renda por cota). No fio, `capital.reason: no_yield` com o aviso
   * `class_blocked`/`excluded` nos `notices` do caminho.
   */
  | { code: "class_excluded" }
  /** Nenhum ativo avaliado na classe: nada a pôr. */
  | { code: "no_assets" }
  /** Renda todo mês: nada no caminho paga nestes meses (1 a 12). */
  | { code: "uncovered_months"; months: number[] }
  /** Objetivo de valor numa classe: o direcionado a outra classe não soma a ele. */
  | { code: "not_this_objective" }
  /** Nem R$ 1 bilhão chega à meta por este caminho. */
  | { code: "not_reached" }
  /** Cesta: nenhum papel passa nas regras da cesta nas classes escolhidas. */
  | { code: "no_members" };

/** A maior fatia de um ativo depois, contra o limite por ativo de Ajustes. */
export type LargestAsset = { symbol: string; percent: number; limit_percent: number | null };

/**
 * A cesta de uma classe no caminho "Cesta pelos seus critérios": quantos
 * membros, quantos de fora da carteira e quantos ativos a régua mediu.
 */
export type BasketClassMembers = { asset_class: AssetClass; members: number; outside: number; total: number };

/** Só as contagens de membros (o Aportar monta a linha "A cesta de hoje" sem o tamanho da régua). */
export type BasketMemberCounts = Omit<BasketClassMembers, "total">;

/** Um ponto da curva do caminho no tempo (a medida do objetivo, cenário base). */
export type StrategyCurvePoint = { months: number; month: string; base: number; base_today: number };

/** Uma leitura de quando chega: em quantos meses, em que mês e a faixa do otimista ao pessimista (`AAAA-MM`). */
export type HeadlineTime = { months: number; date: string; from: string | null; to: string | null };

/**
 * Só no caminho da cesta: os membros que a conta de Valor e Tempo supõe
 * comprar, quantos estão fora da carteira e as classes (para o link da
 * página Cesta). Sai do `basket` da entrada, no adaptador: o servidor não
 * repete na manchete.
 */
export type HeadlineBasket = { members: number; outside: number; classes: StrategyClassShare[] };

/** A base do objetivo na faixa de Valor e Tempo: renda pela média, renda todo mês, ou valor. */
export type HeadlineBasis = "average" | "floor" | "value";

/**
 * Valor e Tempo de um caminho (`headline`, decisão do dono 1, 2026-12-09):
 * quanto falta investir à vista (`capital`) e quando chega aportando o de hoje
 * (`time`). Na renda, o objetivo conta pelo recebido: `received` diz quando os
 * 12 meses fechados chegam à meta. `deadline_monthly` só com prazo.
 */
export type StrategyHeadline = {
  basis: HeadlineBasis;
  /** Quanto falta investir à vista neste caminho, pela previsão; no patrimônio, igual em todos. */
  capital: number | null;
  /** O aporte da premissa, por mês. */
  monthly: number;
  /** Cenário base; `null` quando não chega no horizonte. */
  time: { today: HeadlineTime; nominal: HeadlineTime } | null;
  /** Só renda: quando o recebido (12 meses fechados) chega à meta neste caminho. */
  received: { months: number; date: string } | null;
  /** `monthly` × meses até chegar, em reais de hoje. */
  contributed: number | null;
  /** O aporte por mês até o prazo; só com prazo. */
  deadline_monthly: number | null;
  /** Só na cesta: quem a conta supõe comprar (a linha "conta com N membros fora da sua carteira"). */
  basket?: HeadlineBasket;
};

export type StrategyEntry = {
  /** Chave estável: `balanced`, `directed:br_reits`, `mix`. */
  id: string;
  params: StrategyParams;
  /** O sob medida que a pessoa montou (`mix=`): só um por vez. */
  custom: boolean;
  /** Pela meta da carteira: as classes que recebem um aporte de hoje, na ordem da Carteira. */
  receiving_classes: AssetClass[];
  /** O que impede a conta de fechar; `null` quando fecha. */
  gap: StrategyGap | null;
  /** Rendimento líquido do dinheiro novo, % ao ano: média de até 5 anos e 12 meses. */
  net_yield_percent: number | null;
  net_yield_12m_percent: number | null;
  /** Capital à vista que paga a meta, no modo do objetivo (média ou todo mês), nas duas bases. */
  capital: number | null;
  capital_12m: number | null;
  /** Só na renda: o capital no outro modo, para "renda média × todo mês" lado a lado. */
  capital_other_mode: number | null;
  capital_other_mode_12m: number | null;
  /** Por que o capital do outro modo não fecha (o mês sem provento, nada rende); `null` quando fecha. */
  gap_other_mode: StrategyGap | null;
  /** O prazo com o aporte da premissa, nas duas leituras; pela média e pelos 12 meses. */
  eta: EtaPair | null;
  eta_12m: EtaPair | null;
  /** A faixa do prazo pela média de até 5 anos (pessimista e otimista). */
  eta_range: EtaRange | null;
  /** O aporte por mês para chegar no prazo (reais de hoje, cenário base); `null` sem prazo. */
  required_contribution: number | null;
  required_contribution_12m: number | null;
  /** Pela média, reais de hoje: o aporte de hoje já basta, ou o motivo de não haver conta; `null` sem prazo. */
  required_note: RequiredNote | null;
  /** Um aporte da premissa hoje. */
  goal_effect_once: GoalEffect | null;
  /** O caminho inteiro, até o capital (`null` quando o capital não fecha). */
  goal_effect_path: GoalEffect | null;
  /** As classes depois de um aporte da premissa e no fim do caminho. */
  classes_once: StrategyClassEffect[];
  classes_path: StrategyClassEffect[];
  /** Renda por mês depois do caminho (patrimônio e classe), média e 12 meses. */
  income_after: number | null;
  income_after_12m: number | null;
  largest_asset_after: LargestAsset | null;
  /** % da renda que vem dos três maiores pagadores, depois do caminho. */
  top3_income_percent_after: number | null;
  /** Renda: quanto a carteira paga em cada mês do calendário depois do capital (12 valores, jan a dez). */
  months_after: number[] | null;
  /** Renda: a curva do cenário base com o aporte da premissa. */
  curve: StrategyCurvePoint[];
  /** Só na cesta: os membros por classe (na ordem das classes do caminho); `null` nos outros caminhos. */
  basket: BasketClassMembers[] | null;
  /** Valor e Tempo do caminho; `null` sem objetivo ou no servidor de antes. */
  headline: StrategyHeadline | null;
};

/** As marcas de um ativo na conta do rendimento (proposta § 3.1); o número vai em `value` quando a frase o cita. */
export type YieldMarkCode =
  | "cut"
  | "grew"
  | "falling"
  | "rising"
  | "stopped"
  | "short_history"
  | "insufficient_history"
  | "never_paid"
  | "outlier_year"
  | "sources_disagree"
  | "amortization_excluded"
  | "history_pending"
  | "tax_composition_unknown"
  | "etf_tax_by_duration"
  | "no_source_history"
  | "tax_not_deducted";

/**
 * `value`: em `cut`/`grew`, o % contra a média dos anos anteriores (47 = 47%
 * abaixo; 83 = +83%); em `short_history`, as janelas (2 a 4); em
 * `amortization_excluded`, o valor por cota fora da conta.
 */
export type YieldMark = { code: YieldMarkCode; value?: number | null };

/** Um ativo que algum caminho recebe, com as cinco janelas de 12 meses (proposta § 3.1). */
export type StrategyBuy = {
  symbol: string;
  asset_class: AssetClass;
  /** Os `id` dos caminhos que põem dinheiro neste ativo. */
  paths: string[];
  /**
   * Proventos brutos por cota de hoje, da janela mais nova (12 meses) à mais
   * velha (49–60): `null` é janela sem dado (antes do primeiro provento), `0`
   * é janela sem pagamento.
   */
  windows: Array<number | null>;
  /** A média das janelas inteiras, por cota; `null` sem janela inteira (`insufficient_history`, `never_paid`). */
  average: number | null;
  /** Quantas janelas a média usa (1 a 5). */
  average_years: number;
  yield_percent: number | null;
  yield_12m_percent: number | null;
  marks: YieldMark[];
  /** Se paga provento (`AssetYieldDto.payer`); `null` no servidor de antes do campo. */
  payer: CandidatePayer | null;
};

/** Uma linha do "E se o rendimento (renda) ou a rentabilidade (patrimônio) for outro". */
export type StrategySensitivityRow = {
  /** Renda: o rendimento do dinheiro novo; patrimônio e classe: a rentabilidade real. % ao ano. */
  rate_percent: number;
  /** O `id` do caminho cujo rendimento é esta linha; `null` nas linhas fixas (4, 6, 8, 10, 12%). */
  path_id: string | null;
  /** É a premissa do objetivo (patrimônio e classe). */
  premise: boolean;
  /** Renda: o capital à vista para a meta. */
  capital: number | null;
  /** O aporte por mês para o prazo (`null` sem prazo). */
  required_contribution: number | null;
  /** Quando a meta chega com o aporte da premissa (reais de hoje). */
  eta: Projection | null;
};

/** O aviso de premissa que a página mostra à vista, um por condição. */
export type StrategyNotice =
  | { code: "bases_diverge" }
  | { code: "stopped"; symbols: string[] }
  | { code: "history_pending"; symbols: string[] }
  | { code: "never_paid"; symbols: string[] }
  | { code: "insufficient_history"; symbols: string[] }
  | { code: "no_estimate" };

/** As datas de onde vêm os números (os ⓘ dizem a base e a data). */
export type StrategySources = {
  /** O dia dos preços e das janelas (`AAAA-MM-DD`). */
  as_of: string;
  /** O primeiro e o último mês das janelas (`AAAA-MM`). */
  windows_from: string;
  windows_to: string;
  /** O ano da regra de imposto que dá o líquido. */
  tax_year: number;
};

export type StrategiesResponse = {
  objective_id: string;
  kind: ObjectiveKind;
  income_mode: IncomeMode | null;
  asset_class: AssetClass | null;
  target: number;
  /** O prazo da conta: o da consulta, senão o guardado; `null` sem prazo. */
  deadline: string | null;
  /** O prazo guardado no objetivo. */
  saved_deadline: string | null;
  /** De onde veio o prazo da conta: o "só para ver" da consulta ou o guardado. */
  deadline_source: "query" | "saved" | null;
  /** O prazo guardado já passou: sem conta para ele. */
  deadline_passed: boolean;
  /** O aporte por mês da premissa do objetivo. */
  monthly_contribution: number;
  /** Quanto falta hoje: renda por mês pela média de até 5 anos, ou R$ no patrimônio e na classe. */
  missing: number;
  /** Renda: quanto falta pelos 12 meses. */
  missing_12m: number | null;
  /**
   * A carteira de hoje já está na meta pela base do título (renda: a média de
   * até 5 anos; patrimônio e classe: o valor de hoje); `surplus` é a folga.
   */
  reached: boolean;
  surplus: number | null;
  /** O objetivo marcado como alcançado (na renda, pelo recebido nos 12 meses fechados). */
  reached_received: boolean;
  /**
   * Renda: o recebido nos 12 meses fechados no modo da meta (a média, ou o
   * menor mês; `null` no piso sem nada recebido e fora da renda). É dele o
   * "faltam" do objetivo (decisão do dono, 2026-12-04); o capital sai da
   * previsão, que é o que dinheiro novo muda.
   */
  received: number | null;
  /** Renda com o recebido abaixo da meta: quando ele chega lá só com os ativos de hoje. */
  received_eta: ReceivedEta | null;
  /** A distância da meta de hoje; `null` sem metas por classe. */
  goal_distance: number | null;
  /** Os capitais pelas duas bases diferem em mais de 10% (guarda 4). */
  bases_diverge: boolean;
  /** O caminho guardado deste objetivo (vem escolhido no Aportar). */
  chosen: StrategyParams | null;
  /** Renda: quanto a carteira de hoje paga em cada mês do calendário (12 valores, jan a dez), pela média. */
  months_today: number[] | null;
  strategies: StrategyEntry[];
  buys: StrategyBuy[];
  sensitivity: StrategySensitivityRow[];
  notices: StrategyNotice[];
  sources: StrategySources;
};

/**
 * A estratégia como a API a devolve (resposta do `PUT …/strategy`, `strategy`
 * de `GET /objectives` e o eco do `POST /plans`): achatada, com `classes`
 * vazio no balanceado.
 */
export type StoredStrategy = { kind: StrategyKind; classes: StrategyClassShare[]; objective_id: string | null };

/** A forma da tela a partir da guardada; direcionado e cesta sem classe não são caminho. */
export function paramsOf(stored: Pick<StoredStrategy, "kind" | "classes"> | null | undefined): StrategyParams | null {
  if (!stored) return null;
  if (stored.kind === "balanced") return { kind: "balanced" };
  if (stored.classes.length === 0) return null;
  return stored.kind === "directed" ? { kind: "directed", classes: stored.classes } : { kind: "basket", classes: stored.classes };
}

/** As classes de um caminho por classes (direcionado ou cesta); vazio no da meta da carteira. */
export function classesOf(params: StrategyParams): StrategyClassShare[] {
  return params.kind === "balanced" ? [] : params.classes;
}

/** O efeito do aporte num objetivo (o `objective_effects` do `POST /plans`). */
export type ObjectiveEffect = {
  objective_id: string;
  /** De qual alcance é o objetivo: a carteira ou "Todas". */
  scope?: "portfolio" | "all";
  kind: ObjectiveKind;
  income_mode: IncomeMode | null;
  asset_class: AssetClass | null;
  target: number;
  /** Valor, ou renda por mês pela média de até 5 anos (no todo mês, o menor mês). */
  before: number;
  after: number;
  /** Quanto falta depois (≥ 0). */
  missing_after: number;
  /** O progresso em % da meta; ausente, a tela calcula de `before`/`after` e `target`. */
  percent_before?: number;
  percent_after?: number;
  /** Renda: a mesma conta pelos 12 meses. */
  before_12m: number | null;
  after_12m: number | null;
  /** Renda todo mês: o menor mês do calendário (1 a 12) e quantos meses chegam à meta depois. */
  floor_month?: number | null;
  months_reaching_after?: number | null;
  projection_before: EtaPair;
  projection_after: EtaPair;
};

/**
 * O efeito do plano na meta da carteira (`goal_effect` do `POST /plans`), como
 * o servidor manda: a distância e o veredito vêm `null` quando a carteira não
 * tem metas por classe (não há distância para medir).
 */
export type PlanGoalEffect = ServerGoalEffect;

/** Com distância para medir: o plano tem metas por classe. */
export function hasDistance(effect: PlanGoalEffect | null | undefined): effect is PlanGoalEffect & GoalEffect {
  return !!effect && effect.distance_before !== null && effect.distance_after !== null && effect.verdict !== null;
}

/** O caminho gravado com um aporte (`strategy` do `GET /contributions`; `null` nos de antes da versão). */
export type ContributionStrategy = {
  kind: StrategyKind;
  /** As classes do direcionado; vazio no da meta da carteira. */
  classes: StrategyClassShare[];
  objective_id: string | null;
  goal_distance_before: number | null;
  goal_distance_after: number | null;
  /** A medida do objetivo escolhido: renda por mês pela média, o menor mês ou o valor. */
  objective_before: number | null;
  objective_after: number | null;
};
