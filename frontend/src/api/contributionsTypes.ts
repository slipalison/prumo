// Espelho de Carteira › Aportes (docs/api.md § Aportes do livro): `GET
// /contributions/overview`, `/contributions/days` e `/contributions/entries`,
// por carteira e em "Todas". Um aporte é o dia de compras numa carteira; as
// vendas, resgates e amortizações são retiradas (entram no líquido, nunca na
// média). Valores em reais (câmbio do lançamento), datas `AAAA-MM-DD`.

import type { ObjectiveKind } from "./objectivesTypes";
import type { ContributionStrategy } from "./strategyTypes";
import type { AssetClass } from "./types";

/** O período da página, contado em meses de calendário ("12 meses" = o mês de hoje e os 11 antes). */
export type ContributionPeriodKey = "month" | "ytd" | "12m" | "2y" | "5y" | "all" | "custom";

/** De onde veio a compra: a importação da B3, a mão (inclui a migração) ou o Aportar. */
export type ContributionOrigin = "b3" | "manual" | "aportar";

export const CONTRIBUTION_ORIGINS: readonly ContributionOrigin[] = ["b3", "manual", "aportar"];

/** Os filtros comuns às três rotas. Sem `origin`, todas as origens. */
export type ContributionFilters = {
  period: ContributionPeriodKey;
  /** Só com `custom`. */
  from?: string;
  to?: string;
  asset_class?: AssetClass;
  /** Em "Todas", junta o mesmo símbolo das carteiras. */
  symbol?: string;
  /** Um ativo pelo id: o caminho do ativo sem símbolo (CDB, renda fixa por valor). */
  asset_id?: string;
  origin?: readonly ContributionOrigin[];
  /** Valor do aporte (dia × carteira), depois dos outros filtros. */
  min?: number;
  max?: number;
};

export type ContributionPeriodWindow = { key: ContributionPeriodKey; from: string; to: string; months: number };

/** O trecho logo antes, para a comparação; `covered: false` quando o livro não chega ao começo dele. */
export type ContributionPreviousWindow = { from: string; to: string; covered: boolean };

export type ContributionTotals = {
  contributions: number;
  /** A contagem no período sem os filtros de classe, ativo, origem e valor ("14 de 22 aportes"). */
  contributions_unfiltered: number;
  buys: number;
  assets: number;
  /** Σ compras com taxas. */
  bought: number;
  fees: number;
  /** Σ vendas, resgates e amortizações. */
  withdrawn: number;
  /** Aportado − retiradas. */
  net: number;
  /** Aportado ÷ aportes; `null` sem aporte. */
  mean: number | null;
  median: number | null;
  /** Aportado ÷ meses do período, contando os meses sem aporte. */
  monthly_mean: number;
  largest: { date: string; portfolio_id: string; value: number } | null;
  months_with: number;
  months_total: number;
  /** Meses seguidos com aporte até `until` (`AAAA-MM`); `null` sem aporte. */
  streak: { months: number; until: string } | null;
  /** O último aporte com os filtros até o fim do período, de qualquer data antes (o vazio diz "O último foi…"). */
  last: { date: string; portfolio_id: string; value: number } | null;
};

export type ContributionPreviousTotals = {
  contributions: number;
  bought: number;
  withdrawn: number;
  net: number;
  mean: number | null;
  median: number | null;
  monthly_mean: number;
  months_with: number;
  months_total: number;
};

export type ContributionMonth = {
  /** `AAAA-MM`. */
  month: string;
  bought: number;
  withdrawn: number;
  net: number;
  contributions: number;
  /** O último dia do mês parcial (o de hoje); `null` nos fechados. */
  until: string | null;
  by_class: Partial<Record<AssetClass, number>> | null;
  /** Só em "Todas": o aportado de cada carteira no mês. */
  by_portfolio: Partial<Record<string, number>> | null;
};

/** Um mês do livro, desde o primeiro com compra ou retirada; `until` no mês que não terminou. */
export type ContributionHistoryMonth = { month: string; bought: number; withdrawn: number; net: number; contributions: number; until: string | null };

export type ContributionRollingMonth = { month: string; bought: number; net: number };

export type ContributionPoint = { date: string; portfolio_id: string; value: number };

/** O que cada grupo do explorador ("Para onde foi") recebeu no período. */
type ContributionGroupBase = {
  bought: number;
  /** % do aportado no período. */
  share: number;
  /** Em quantos aportes o grupo entrou. */
  contributions: number;
  mean: number | null;
  /** Data da última compra. */
  last: string | null;
};

export type ContributionByClass = ContributionGroupBase & { asset_class: AssetClass; withdrawn: number };

/** Como a quantidade se escreve: `unit` (cota, ação), `fraction` (cripto, Tesouro) ou `value` (renda fixa por valor). */
export type ContributionUnit = "unit" | "fraction" | "value";

export type ContributionByAsset = ContributionGroupBase & {
  symbol: string | null;
  /** O id do ativo sem símbolo (a linha filtra por ele, com `asset_id`); `null` com símbolo (filtra por `symbol`). */
  asset_id: string | null;
  asset_class: AssetClass;
  display_name: string;
  unit: ContributionUnit;
  listed_on_b3: boolean;
  treasury: boolean;
  /** `null` em renda fixa por valor. */
  quantity: number | null;
  /** As compras do período com taxas ÷ a quantidade, em reais (não é o preço médio da posição); `null` por valor. */
  purchase_average_price: number | null;
};

export type ContributionByPortfolio = ContributionGroupBase & { portfolio_id: string; withdrawn: number };

/** Por que não há aporte que chegue ao objetivo no prazo. */
export type ContributionReferenceReason = "no_yield" | "uncovered_month" | "out_of_reach";

/**
 * O que um objetivo ativo pede por mês: `objective_need` (o "Para chegar no
 * prazo", só de objetivo com prazo) ou `objective_informed` (o aporte das
 * premissas).
 */
export type ContributionReference = {
  kind: "objective_need" | "objective_informed";
  objective_id: string;
  /** O nome do objetivo, o mesmo da tela de Objetivos ("Renda mensal (todo mês)"); dois do mesmo tipo têm o mesmo. */
  label: string;
  objective_kind: ObjectiveKind;
  asset_class: AssetClass | null;
  target: number;
  /** `null` com `reason` quando não há aporte que chegue. */
  monthly: number | null;
  /** `AAAA-MM`, só em `objective_need`. */
  deadline: string | null;
  already_enough: boolean;
  reason: ContributionReferenceReason | null;
};

export type ContributionOpening = {
  entries: number;
  assets: number;
  first: string;
  last: string;
  /** Pelo preço do dia de cada saldo inicial, só dos ativos com preço naquele dia. */
  value_at_day_price: number;
  /** Ativos sem preço no dia em que entraram (fora de `value_at_day_price`). */
  unpriced_assets: number;
  /** Ativos com saldo inicial sem preço médio. */
  unknown_cost_assets: number;
};

export type ContributionBridges = {
  /**
   * O "Aportes" do Desempenho no mesmo intervalo, em partes que fecham no
   * centavo: `contributions` = `net` + `opening` + `adjustments` + `transfers`
   * + `other`. `null` enquanto a série é refeita ou sem série.
   */
  performance: { contributions: number; net: number; opening: number; adjustments: number; transfers: number; other: number } | null;
  /** O aporte médio dos Objetivos (`average_new_money` da carteira). */
  objectives_monthly: { value: number; months: number; reinvest_income: boolean } | null;
};

export type ContributionsOverview = {
  today: string;
  period: ContributionPeriodWindow;
  /** `null` em "Tudo". */
  previous: ContributionPreviousWindow | null;
  first_buy: string | null;
  filtered: boolean;
  totals: ContributionTotals;
  previous_totals: ContributionPreviousTotals | null;
  /** Período e filtros. */
  months: ContributionMonth[];
  /** Filtros, sem o período (Calendário). */
  history: ContributionHistoryMonth[];
  /** Filtros, sem o período (12 meses móveis). */
  rolling_12m: ContributionRollingMonth[];
  points: ContributionPoint[];
  /** Período, origem e valor, sem classe e ativo (o explorador). */
  by_class: ContributionByClass[];
  by_asset: ContributionByAsset[];
  by_portfolio: ContributionByPortfolio[] | null;
  origins: Record<ContributionOrigin, number>;
  references: ContributionReference[];
  /** O livro inteiro; `null` sem saldo inicial. */
  opening: ContributionOpening | null;
  /** O que ficou fora no período, sem filtro. */
  excluded: { corporate_events: number; adjustments: number; transfers: number; removed_assets: number };
  /** Só sem filtro de classe, ativo, origem ou valor. */
  bridges: ContributionBridges | null;
};

/** O tipo do lançamento na lista de aportes; `transfer` é a transferência fundida de "Todas" (as duas pernas num item). */
export type ContributionEntryKind = "buy" | "sell" | "redemption" | "amortization" | "opening" | "transfer_in" | "transfer_out" | "transfer";

export type ContributionItem = {
  transaction_id: string;
  asset_id: string | null;
  symbol: string | null;
  display_name: string;
  asset_class: AssetClass;
  unit: ContributionUnit;
  listed_on_b3: boolean;
  treasury: boolean;
  kind: ContributionEntryKind;
  quantity: number;
  /** Na moeda do lançamento. */
  unit_price: number | null;
  currency: string;
  fx_rate: number | null;
  fees: number;
  /** Em reais, com o sinal do caminho (retirada e transferência que sai, negativas); `null` sem preço. */
  value: number | null;
  origin: ContributionOrigin;
  /** Lançamento à mão ou do Aportar que a importação da B3 reconheceu. */
  matched_b3: boolean;
  /** O registro do Aportar que trouxe o lançamento. */
  contribution_id: string | null;
  /** Em "Todas", a transferência vem numa linha só, com as duas carteiras. */
  transfer: { from_portfolio_id: string; to_portfolio_id: string } | null;
};

export type ContributionDayKind = "contribution" | "withdrawal" | "opening" | "transfer";

export type ContributionRegistration = { id: string; created_at: string; amount: number; cash_used: number; strategy: ContributionStrategy | null };

export type ContributionDay = {
  /** `AAAA-MM-DD:<portfolio_id>` (`…:opening`, `…:transfer`; em "Todas", `AAAA-MM-DD:all:transfer`). */
  key: string;
  date: string;
  /** `null` na transferência fundida de "Todas". */
  portfolio_id: string | null;
  kind: ContributionDayKind;
  /** Os quatro `null` no saldo inicial e na transferência. */
  bought: number | null;
  withdrawn: number | null;
  net: number | null;
  fees: number | null;
  origins: ContributionOrigin[];
  sold_same_day: boolean;
  registrations: ContributionRegistration[];
  items: ContributionItem[];
};

/** As contagens dos chips de tipo, no recorte (lançamentos). */
export type ContributionKindCounts = { buy: number; withdrawal: number; amortization: number; opening: number; transfers: number };

export type ContributionListKind = "buy" | "withdrawal" | "amortization";
export const CONTRIBUTION_LIST_KINDS: readonly ContributionListKind[] = ["buy", "withdrawal", "amortization"];

export type ContributionListInclude = "opening" | "transfers";
export const CONTRIBUTION_LIST_INCLUDES: readonly ContributionListInclude[] = ["opening", "transfers"];

/** O recorte da lista, além dos filtros da página. */
export type ContributionListQuery = {
  kinds: readonly ContributionListKind[];
  include: readonly ContributionListInclude[];
  sort: string;
  direction: "asc" | "desc";
  page: number;
};

type ListPage = { total: number; page: number; page_size: number; sort: string; direction: "asc" | "desc" };

/** Quantos blocos de cada tipo a lista inteira tem (antes da página), com qualquer recorte. */
export type ContributionDayCounts = Record<ContributionDayKind, number>;

export type ContributionDaysPage = ListPage & { kinds: ContributionKindCounts; counts: ContributionDayCounts; days: ContributionDay[] };

export type ContributionEntry = ContributionItem & { date: string; portfolio_id: string | null };

export type ContributionEntriesPage = ListPage & { kinds: ContributionKindCounts; entries: ContributionEntry[] };

/** Linhas por página da lista (o padrão do servidor). */
export const CONTRIBUTIONS_PAGE_SIZE = 50;
