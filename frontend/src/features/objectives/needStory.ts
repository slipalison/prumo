/*
 * As frases de "quanto falta", "quando chega" contra o prazo, "para chegar no
 * prazo" e "e se" dos Objetivos (telas-f1 § 1; método em docs/projecao.md,
 * "Quanto falta e o aporte para o prazo"). Funções puras: a tela passa o que a
 * API devolveu e o `Money` (o olho fechado mascara todo R$).
 *
 * O verbo é da conta, não da pessoa: "a conta pede", "chega em". Nada no
 * imperativo e nada de conselho; é cenário com premissas à vista.
 */

import type {
  Assumptions,
  ContributionRow,
  CurvePoint,
  IncomeCapacity,
  NeedResponse,
  NoContribution,
  Objective,
  Projection,
  Required,
  SensitivityRow,
} from "../../api/objectivesTypes";
import { MONTH_SHORT } from "../../lib/dates";
import { formatPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { baseText, formatDuration, formatMonth, shortDate } from "../../lib/objectives";
import { crossingPoint, type Crossing } from "./objectivesStory";

/** `AAAA-MM` → número de meses desde o ano zero; `null` se não for um mês. */
export function monthNumber(label: string | null | undefined): number | null {
  const match = /^(\d{4})-(\d{2})$/.exec(label ?? "");
  if (!match) return null;
  const month = Number(match[2]);
  return month >= 1 && month <= 12 ? Number(match[1]) * 12 + month - 1 : null;
}

/** O mês de hoje no Brasil, `AAAA-MM` (o mesmo relógio do servidor). */
export function currentMonth(now: Date = new Date()): string {
  const parts = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo", year: "numeric", month: "2-digit" }).formatToParts(now);
  const year = parts.find((p) => p.type === "year")?.value ?? "1970";
  const month = parts.find((p) => p.type === "month")?.value ?? "01";
  return `${year}-${month}`;
}

/** O prazo precisa ser depois do mês de hoje (a mesma regra do servidor). */
export function deadlineError(deadline: string, today: string): string | null {
  const asked = monthNumber(deadline);
  const now = monthNumber(today);
  if (asked === null || now === null) return "Escolha um mês no formato mês/ano.";
  return asked > now ? null : `Escolha um mês depois de ${formatMonth(today)}.`;
}

/** "5 anos depois do seu prazo", "7 meses antes do seu prazo", "no mês do seu prazo". */
export function deadlineRelation(month: string, deadline: string): string | null {
  const eta = monthNumber(month);
  const limit = monthNumber(deadline);
  if (eta === null || limit === null) return null;
  if (eta === limit) return "no mês do seu prazo";
  const gap = formatDuration(Math.abs(eta - limit));
  return eta > limit ? `${gap} depois do seu prazo` : `${gap} antes do seu prazo`;
}

/**
 * O título do bloco "Quando chega", na leitura escolhida: a data do base e,
 * com prazo, a distância até ele. Sem prazo (ou sem data), a frase de sempre.
 */
export function whenText(projection: Projection, deadline: string | null, money: Money, income: boolean): string {
  if (projection.state === "eta" && projection.month && deadline) {
    const relation = deadlineRelation(projection.month, deadline);
    if (relation) return `Cenário base: a meta chega em ${formatMonth(projection.month)}, ${relation}.`;
  }
  return baseText(projection, money, income);
}

/**
 * Onde o prazo cai na escala da curva (o traço em pé), com o mês escrito.
 * Fora da curva (o "só para ver" além do fim do desenho), sem traço.
 */
export function deadlinePoint(points: readonly CurvePoint[], deadline: string | null): Crossing | null {
  const first = points[0];
  const start = monthNumber(first?.month);
  const limit = monthNumber(deadline);
  if (start === null || limit === null) return null;
  return crossingPoint(points, { state: "eta", months: limit - start, month: deadline, ceiling: null });
}

/** O cenário base chega até o prazo (já chegou também conta). */
export function arrivesInTime(projection: Projection, deadline: string): boolean {
  if (projection.state === "reached") return true;
  if (projection.state !== "eta") return false;
  const eta = monthNumber(projection.month);
  const limit = monthNumber(deadline);
  return eta !== null && limit !== null && eta <= limit;
}

/**
 * O resumo do cabeçalho da página: com algum prazo, quantos chegam a tempo no
 * base com o aporte de hoje (a meta em reais de hoje, a do título); sem prazo,
 * o convite para escolher um.
 */
export function pageSummary(objectives: readonly Objective[]): string {
  const timed = objectives.filter((o) => o.status === "active" && o.target_date && o.scenarios);
  if (timed.length === 0) {
    return "Cenários com premissas à vista, não promessa. Com um prazo, cada objetivo mostra quanto aportar por mês para chegar lá.";
  }
  const inTime = timed.filter((o) => o.scenarios && o.target_date && arrivesInTime(o.scenarios.base.today, o.target_date)).length;
  if (timed.length === 1) {
    return inTime === 1
      ? "Com o aporte de hoje, o objetivo com prazo chega a tempo no cenário base."
      : "Com o aporte de hoje, o objetivo com prazo não chega a tempo no cenário base.";
  }
  return `Com o aporte de hoje, ${inTime} de ${timed.length} objetivos com prazo ${plural(inTime, ["chega", "chegam"])} a tempo no cenário base.`;
}

/** O motivo de não haver aporte que chegue ao prazo, em frase. */
export function reasonText(reason: NoContribution, assumptions: Pick<Assumptions, "income_yield_source">): string {
  switch (reason) {
    case "no_yield":
      return assumptions.income_yield_source === "informed"
        ? "o rendimento do dinheiro novo está em 0% ao ano, e aporte sem rendimento não traz renda nova"
        : "nenhum ativo da carteira pagou proventos em 12 meses, então o dinheiro novo não rende renda na conta";
    case "uncovered_month":
      return "em algum mês do ano a carteira não paga proventos, e a meta todo mês pede renda em todos os meses";
    case "out_of_reach":
      return "o aporte passaria do limite que o Prumo calcula, de um quatrilhão de reais por mês";
  }
}

/** Um aporte da tabela ou da lista: o valor, "sem aporte novo" ou "sem conta". */
export function requiredValue(required: Required, money: Money): string {
  if (required.amount === null) return "sem conta";
  if (required.amount <= 0) return "sem aporte novo";
  return money.brl(required.amount);
}

/**
 * O título do bloco "Para chegar no prazo": o aporte do base em reais de hoje
 * contra o das premissas. Já basta, chega sem aporte novo, pede mais (e,
 * acima de 3 vezes, quantas vezes) ou não há conta.
 */
export function needText(need: NeedResponse, money: Money): string | null {
  const required = need.required_contribution?.base.today;
  if (!required || !need.deadline) return null;
  const when = formatMonth(need.deadline);
  if (required.amount === null || required.reason !== null) {
    return `Sem conta para este prazo: ${reasonText(required.reason ?? "out_of_reach", need.assumptions)}.`;
  }
  if (required.amount <= 0) return `No cenário base, a meta chega em ${when} sem aporte novo.`;
  const premise = need.assumptions.monthly_contribution;
  const asked = money.brl(required.amount);
  const gap = money.brl(Math.abs(required.amount - premise));
  if (required.already_enough) {
    return `O aporte de hoje já basta para ${when}: a conta pede ${asked} por mês no cenário base, ${gap} a menos que a premissa.`;
  }
  const lead = `Para chegar em ${when}, a conta pede ${asked} por mês no cenário base`;
  if (need.times_average !== null && need.times_average > 3) {
    const times = need.times_average.toLocaleString("pt-BR", { maximumFractionDigits: 1 });
    const whose = need.assumptions.contribution_source === "informed" ? "o seu aporte" : "o seu aporte médio";
    return `${lead}: ${times} vezes ${whose}.`;
  }
  return `${lead}: ${gap} a mais que a premissa.`;
}

/** Uma linha da lista dos três cenários do bloco do prazo. */
export type ScenarioRow = { id: "optimistic" | "base" | "pessimistic" | "nominal"; label: string; value: string };

/**
 * Os três cenários em reais de hoje, com a taxa que cada um usa (a
 * rentabilidade real no patrimônio e na classe, o crescimento dos proventos na
 * renda), e a leitura da época no base.
 */
export function scenarioRows(need: NeedResponse, money: Money): ScenarioRow[] {
  const required = need.required_contribution;
  if (!required) return [];
  const { assumptions } = need;
  const income = need.measure !== "value";
  const center = income ? assumptions.income_growth_percent : assumptions.real_return_percent;
  const spread = assumptions.scenario_spread_percent;
  const rate = (value: number) => formatPercent(value, 2);
  const firstRate = income ? `proventos crescendo ${rate(center + spread)} ao ano` : `${rate(center + spread)} ao ano`;
  return [
    { id: "optimistic", label: `Otimista (${firstRate})`, value: requiredValue(required.optimistic.today, money) },
    { id: "base", label: `Base (${rate(center)})`, value: requiredValue(required.base.today, money) },
    { id: "pessimistic", label: `Pessimista (${rate(center - spread)})`, value: requiredValue(required.pessimistic.today, money) },
    {
      id: "nominal",
      label: "Em reais da época (a meta como número fixo)",
      value: `${requiredValue(required.base.nominal, money)} no base`,
    },
  ];
}

/** `0` → "0%"; `5.1` → "5,10%". */
export function rateText(value: number): string {
  return formatPercent(value, Number.isInteger(value) ? 0 : 2);
}

/** A data de uma linha "e se" em poucas letras. */
function etaText(projection: Projection): string {
  return shortDate(projection);
}

/**
 * Onde as datas de uma tabela "e se" caem, da taxa mais baixa à mais alta:
 * "entre abr/2037 e jan/2053", "em jun/2041" ou, quando uma ponta não chega,
 * as duas pontas por extenso.
 */
function spanPhrase(low: Projection, high: Projection): string {
  if (low.state === "eta" && high.state === "eta") {
    const a = formatMonth(high.month);
    const b = formatMonth(low.month);
    return a === b ? `chega em ${a}` : `chega entre ${a} e ${b}`;
  }
  if (high.state === "reached" && low.state === "reached") return "já foi atingida";
  return `fica em ${etaText(high)} com a maior taxa e ${etaText(low)} com a menor`;
}

/** O título da tabela "Se a rentabilidade (ou o rendimento) for outra". */
export function sensitivityTitle(lever: NeedResponse["sensitivity"]["lever"], rows: readonly SensitivityRow[]): string {
  const first = rows[0];
  const last = rows[rows.length - 1];
  if (!first || !last) return "";
  const what = lever === "real_return" ? "ao ano acima da inflação" : "ao ano de rendimento do dinheiro novo";
  return `Entre ${rateText(first.rate_percent)} e ${rateText(last.rate_percent)} ${what}, a meta ${spanPhrase(first.eta, last.eta)}.`;
}

/** O nome de cada linha da tabela do aporte. */
export function factorLabel(factor: number): string {
  if (factor === 0.5) return "metade";
  if (factor === 1) return "o de hoje";
  if (factor === 2) return "o dobro";
  return `${factor.toLocaleString("pt-BR")} vez`;
}

/** O título da tabela "Se o aporte for outro": o que o dobro faz com a data. */
export function contributionTitle(rows: readonly ContributionRow[]): string {
  const today = rows.find((r) => r.factor === 1);
  const double = rows.find((r) => r.factor === 2);
  if (!today || !double) return "";
  if (today.monthly_contribution <= 0) return "Com aporte zero nas premissas, mudar o aporte não muda a data.";
  if (double.eta.state === "reached") return "A meta já foi atingida, com qualquer aporte.";
  if (double.eta.state !== "eta") {
    return `Com o dobro do aporte de hoje, a conta ${double.eta.state === "beyond" ? "leva mais de 100 anos" : "não chega à meta"}.`;
  }
  const lead = `Com o dobro do aporte de hoje, a meta chega em ${formatMonth(double.eta.month)}`;
  const now = monthNumber(today.eta.month);
  const then = monthNumber(double.eta.month);
  if (today.eta.state !== "eta" || now === null || then === null || now <= then) {
    return now === then ? `${lead}, no mesmo mês.` : `${lead}.`;
  }
  return `${lead}, ${formatDuration(now - then)} antes.`;
}

/** Uma linha de "quanto falta": o rótulo e o valor já escritos. */
export type MissingRow = { id: string; label: string; value: string };

/** Quanto falta, conforme o objetivo: o título, a linha de baixo e as outras bases. */
export type MissingStory = {
  /** "Faltam" (patrimônio e classe) ou a frase inteira (renda). */
  lead: string;
  /** O número grande, já escrito; vazio quando a frase já o traz. */
  amount: string;
  /** A linha sob o número. */
  note: string;
  rows: MissingRow[];
};

/** "jan R$ 380,00 · fev R$ 310,00": os meses abaixo da meta, todos com valor. */
function monthsBelow(months: readonly number[], target: number, money: Money): string {
  return months
    .map((value, index) => ({ value, index }))
    .filter(({ value }) => value < target)
    .map(({ value, index }) => `${MONTH_SHORT[index] ?? ""} ${money.brl(value)}`)
    .join(" · ");
}

/** O nome curto do mês (1 a 12). */
const monthName = (month: number) => MONTH_SHORT[month - 1] ?? "";

/** A linha "pelo recebido nos 12 meses fechados", quando há recebido. */
function receivedRows(objective: Objective, money: Money): MissingRow[] {
  const received = objective.income_received_closed;
  if (received === null) return [];
  const value = `faltam ${money.brl(Math.max(objective.target - received, 0))}`;
  return [{ id: "received", label: "Pelo recebido nos 12 meses fechados", value }];
}

/** As linhas do piso: quantos meses chegam e os que ficam abaixo, todos com valor. */
function floorRows(capacity: IncomeCapacity, target: number, money: Money): MissingRow[] {
  const rows: MissingRow[] = [{ id: "reaching", label: `Meses que chegam a ${money.brl(target)}`, value: `${capacity.covered_months} de 12` }];
  const below = monthsBelow(capacity.months, target, money);
  if (below) rows.push({ id: "below", label: "Abaixo da meta", value: below });
  return rows;
}

/**
 * Quanto falta, em reais de hoje. Na meta de renda, a base do título é a
 * média de até 5 anos (`income_capacity`, decisão do dono) e os 12 meses ficam
 * ao lado, com o nome, junto do recebido nos 12 meses fechados.
 */
export function missingStory(objective: Objective, money: Money): MissingStory {
  const capacity = objective.income_capacity;
  if (objective.kind !== "monthly_income" || !capacity) {
    return { lead: "Faltam", amount: money.brl(Math.max(objective.missing, 0)), note: "em reais de hoje", rows: [] };
  }
  const target = objective.target;
  const lacking = money.brl(Math.max(capacity.missing, 0));
  const recentRow: MissingRow = { id: "recent", label: "Se repetir os 12 meses", value: `faltam ${money.brl(Math.max(capacity.missing_12m, 0))}` };
  const sideRows = [recentRow, ...receivedRows(objective, money)];
  if (objective.income_mode === "floor") {
    const name = monthName(capacity.floor_month);
    return {
      lead: `Faltam ${lacking} no menor mês`,
      amount: "",
      note: `${name} é o menor mês: ${money.brl(capacity.floor)}, pela média de até 5 anos`,
      rows: [...floorRows(capacity, target, money), ...sideRows],
    };
  }
  return { lead: `Faltam ${lacking} por mês`, amount: "", note: "pela carteira de hoje, na média de até 5 anos", rows: sideRows };
}

/**
 * A renda já coberta pela conta, mas ainda não pelo recebido (a meta é
 * marcada como concluída pelo recebido): a folga pela média de até 5 anos.
 */
export function coveredText(objective: Objective, money: Money): string {
  const capacity = objective.income_capacity;
  const floor = objective.income_mode === "floor";
  const reach = capacity ? capacityIn(capacity, floor) : objective.target;
  const slack = Math.max(reach - objective.target, 0);
  return `Faltam ${money.brl(0)} pela média de até 5 anos: a carteira já paga a meta, com folga de ${money.brl(slack)}. Ela é marcada como concluída quando o recebido chegar lá.`;
}

/** O que a carteira paga no modo da meta: o menor mês ou a média por mês. */
function capacityIn(capacity: IncomeCapacity, floor: boolean): number {
  return floor ? capacity.floor : capacity.monthly;
}

/**
 * Na meta de renda atingida numa base só: a frase com as duas, embaixo do
 * título (telas-f1 § 1, "Atingida numa base só"). `null` quando as duas
 * concordam.
 */
export function oneBasisText(objective: Objective, money: Money): string | null {
  const capacity = objective.income_capacity;
  if (objective.kind !== "monthly_income" || !capacity) return null;
  if (capacity.missing_12m <= 0 && capacity.missing > 0) {
    return `Pelos 12 meses, a carteira já paga a meta; pela média de até 5 anos, faltam ${money.brl(capacity.missing)}.`;
  }
  if (capacity.missing <= 0 && capacity.missing_12m > 0) {
    return `Pela média de até 5 anos, a carteira já paga a meta; pelos 12 meses, faltam ${money.brl(capacity.missing_12m)}.`;
  }
  return null;
}

/** "XPTO3, XPTO11": os ativos de uma lista, por extenso. */
const names = (list: readonly string[]) => list.join(", ");

/** Os avisos que só a meta de renda tem: o rendimento do dinheiro novo e os da média de até 5 anos. */
function incomeWarnings(objective: Objective, assumptions: Assumptions, money: Money): string[] {
  const warnings: string[] = [];
  const capacity = objective.income_capacity;
  if (assumptions.income_yield_source === "scenario") {
    const recent = assumptions.income_yield_12m_percent;
    const side = recent === null ? "" : ` (12 meses: ${formatPercent(recent, 2)})`;
    warnings.push(
      `O dinheiro novo rende ${formatPercent(assumptions.income_yield_percent, 2)} ao ano: é o rendimento do caminho pela meta da carteira, pela média de até 5 anos${side}.`,
    );
  }
  if (capacity?.bases_diverge) {
    warnings.push(
      `As duas bases diferem em mais de 10%: pela média de até 5 anos, faltam ${money.brl(capacity.missing)}; pelos 12 meses, ${money.brl(capacity.missing_12m)}.`,
    );
  }
  if (capacity && capacity.stopped.length > 0) {
    const n = capacity.stopped.length;
    warnings.push(
      `${n} ${plural(n, ["ativo não pagou", "ativos não pagaram"])} nada em 12 meses e ${plural(n, ["conta", "contam"])} zero: ${names(capacity.stopped)}. Veja "De onde vem o rendimento" em Estratégias.`,
    );
  }
  if (capacity && capacity.history_pending.length > 0) {
    const n = capacity.history_pending.length;
    warnings.push(
      `O histórico de 5 anos de ${n} ${plural(n, ["ativo", "ativos"])} ainda está em leitura; por ora, ${plural(n, ["ele entra", "eles entram"])} pelos 12 meses: ${names(capacity.history_pending)}.`,
    );
  }
  if (assumptions.starting_income <= 0) {
    warnings.push("Estimativa de renda indisponível agora: a conta parte de zero.");
  }
  return warnings;
}

/**
 * Os avisos das premissas, um por condição e em frase inteira, todos à vista:
 * a rentabilidade medida em 12 meses (patrimônio e classe); na renda, de onde
 * vem o rendimento do dinheiro novo, bases que divergem, ativos parados,
 * histórico em leitura e estimativa indisponível.
 */
export function premiseWarnings(objective: Objective, assumptions: Assumptions, money: Money): string[] {
  const book = shortBookWarning(assumptions, money);
  const shared = book ? [book] : [];
  if (objective.kind === "monthly_income") return [...shared, ...incomeWarnings(objective, assumptions, money)];
  if (assumptions.return_source !== "performance") return shared;
  return [
    `A rentabilidade de ${formatPercent(assumptions.real_return_percent, 2)} foi medida em 12 meses da carteira; um ano não é premissa de longo prazo. A tabela "e se" mostra a conta com outras taxas.`,
    ...shared,
  ];
}

/** O livro curto: a média do dinheiro novo saiu de menos de 12 meses (e de pelo menos um). */
function shortBookWarning(assumptions: Assumptions, money: Money): string | null {
  const months = assumptions.contribution_months;
  if (assumptions.contribution_source !== "ledger" || months === null || months <= 0 || months >= 12) return null;
  return `O aporte de ${money.brl(assumptions.monthly_contribution)} é a média do dinheiro novo de ${months} ${plural(months, ["mês", "meses"])} do livro; com pouco histórico, essa média muda rápido.`;
}

/**
 * O prazo que vai na consulta: o "só para ver" quando é um mês válido e
 * diferente do guardado; senão nenhum (o servidor usa o guardado).
 */
export function askedDeadline(draft: string | null, saved: string | null, today: string): string | null {
  if (draft === null || draft === saved) return null;
  return deadlineError(draft, today) === null ? draft : null;
}
