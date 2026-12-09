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

/** Na renda, a data da conta é previsão: o objetivo só é marcado com o recebido (decisão do dono, 2026-12-04). */
export const RECEIVED_MARKS = "O objetivo é marcado quando o recebido nos 12 meses fechados chegar lá.";

/**
 * O título de "Quando chega" na renda com a previsão abaixo da meta: a data é
 * a da previsão pelos ativos, no condicional e com o nome, e a frase diz que o
 * objetivo espera o recebido. Nunca "a meta chega" pela previsão (revisão do
 * designer, C1). Sem data, a frase de sempre.
 */
function incomeWhenText(projection: Projection, deadline: string | null, money: Money): string {
  if (projection.state !== "eta" || !projection.month) return baseText(projection, money, true);
  const relation = deadline ? deadlineRelation(projection.month, deadline) : null;
  const tail = relation ? `, ${relation}` : ` (daqui a ${formatDuration(projection.months ?? 0)})`;
  return `Previsão dos ativos, cenário base: a renda chegaria à meta em ${formatMonth(projection.month)}${tail}. ${RECEIVED_MARKS}`;
}

/**
 * O título do bloco "Quando chega", na leitura escolhida: a data do base e,
 * com prazo, a distância até ele. Sem prazo (ou sem data), a frase de sempre.
 * Na renda, a data é a da previsão, com o nome.
 */
export function whenText(projection: Projection, deadline: string | null, money: Money, income: boolean): string {
  if (income) return incomeWhenText(projection, deadline, money);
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
function spanPhrase(low: Projection, high: Projection, income: boolean): string {
  if (low.state === "eta" && high.state === "eta") {
    const a = formatMonth(high.month);
    const b = formatMonth(low.month);
    const where = a === b ? `em ${a}` : `entre ${a} e ${b}`;
    // Na renda, a data é previsão: o condicional e o nome (revisão do designer, C1).
    return income ? `pela previsão, a renda chegaria à meta ${where}` : `a meta chega ${where}`;
  }
  const ends = `${etaText(high)} com a maior taxa e ${etaText(low)} com a menor`;
  return income ? `pela previsão, a data fica em ${ends}` : `a meta fica em ${ends}`;
}

/** Na renda, a conta "já na meta" é a previsão: o objetivo espera o recebido (decisão do dono, 2026-12-04). */
const INCOME_FORECAST_TAIL = ": é a previsão pelos ativos de hoje, e o objetivo é marcado quando o recebido chegar lá";

/** O título da tabela "Se a rentabilidade (ou o rendimento) for outra". */
export function sensitivityTitle(lever: NeedResponse["sensitivity"]["lever"], rows: readonly SensitivityRow[]): string {
  const first = rows[0];
  const last = rows.at(-1);
  if (!first || !last) return "";
  const what = lever === "real_return" ? "ao ano acima da inflação" : "ao ano de rendimento do dinheiro novo";
  const span = `Entre ${rateText(first.rate_percent)} e ${rateText(last.rate_percent)} ${what}`;
  if (first.eta.state === "reached" && last.eta.state === "reached") {
    return `${span}, a conta já parte acima da meta${lever === "income_yield" ? INCOME_FORECAST_TAIL : ""}.`;
  }
  return `${span}, ${spanPhrase(first.eta, last.eta, lever === "income_yield")}.`;
}

/** O nome de cada linha da tabela do aporte. */
export function factorLabel(factor: number): string {
  if (factor === 0.5) return "metade";
  if (factor === 1) return "o de hoje";
  if (factor === 2) return "o dobro";
  return `${factor.toLocaleString("pt-BR")} vez`;
}

/** O título da tabela "Se o aporte for outro": o que o dobro faz com a data. */
export function contributionTitle(rows: readonly ContributionRow[], income = false): string {
  const today = rows.find((r) => r.factor === 1);
  const double = rows.find((r) => r.factor === 2);
  if (!today || !double) return "";
  if (today.monthly_contribution <= 0) return "Com aporte zero nas premissas, mudar o aporte não muda a data.";
  if (double.eta.state === "reached") return `A conta já parte acima da meta, com qualquer aporte${income ? INCOME_FORECAST_TAIL : ""}.`;
  if (double.eta.state !== "eta") {
    return `Com o dobro do aporte de hoje, a conta ${double.eta.state === "beyond" ? "leva mais de 100 anos" : "não chega à meta"}.`;
  }
  const arrives = income ? "a previsão chegaria à meta em" : "a meta chega em";
  const lead = `Com o dobro do aporte de hoje, ${arrives} ${formatMonth(double.eta.month)}`;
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

/**
 * Uma linha de previsão: `faltariam R$ 50,00`, ou que os ativos de hoje
 * pagariam a meta, com a folga. Previsão é condicional: só o recebido diz que
 * a meta chegou (decisão do dono, 2026-12-04).
 */
function forecastLack(missing: number, money: Money): string {
  return missing > 0 ? `faltariam ${money.brl(missing)}` : `pagariam a meta, com folga de ${money.brl(-missing)}`;
}

/** As linhas do piso: quantos meses chegam e os que ficam abaixo, todos com valor (previsão). */
function floorRows(capacity: IncomeCapacity, target: number, money: Money): MissingRow[] {
  const rows: MissingRow[] = [
    { id: "weakest", label: "Menor mês da previsão", value: `${monthName(capacity.floor_month)} ${money.brl(capacity.floor)}` },
    { id: "reaching", label: `Meses que chegariam a ${money.brl(target)}, pela média de até 5 anos`, value: `${capacity.covered_months} de 12` },
  ];
  const below = monthsBelow(capacity.months, target, money);
  if (below) rows.push({ id: "below", label: "Abaixo da meta", value: below });
  return rows;
}

/** O que a carteira pagaria no modo da meta: o menor mês ou a média por mês. */
function capacityIn(capacity: IncomeCapacity, floor: boolean): number {
  return floor ? capacity.floor : capacity.monthly;
}

/** O mesmo, pelos 12 meses. */
function capacity12In(capacity: IncomeCapacity, floor: boolean): number {
  return floor ? capacity.floor_12m : capacity.monthly_12m;
}

/**
 * O andamento da renda pelo recebido nos 12 meses fechados, em % da meta (pode
 * passar de 100). É a conta do número que a tela mostra ao lado: o `percent`
 * do objetivo é o da barra da faixa, que na base "estimate" vem da previsão, e
 * por isso não serve a uma frase sobre o recebido (revisão do designer, I10:
 * "R$ 402,00 de R$ 500,00 (82,1%)", quando o certo é 80,4%).
 */
export function receivedPercent(objective: Pick<Objective, "income_received_closed" | "target">): number {
  const received = objective.income_received_closed ?? 0;
  return objective.target > 0 ? (received / objective.target) * 100 : 0;
}

/** A estimativa cobre a meta, mas o recebido ainda não: o caso em que as duas leituras precisam vir juntas. */
export function forecastAhead(objective: Objective): boolean {
  const capacity = objective.income_capacity;
  return objective.kind === "monthly_income" && capacity !== null && capacity.missing <= 0 && objective.missing > 0;
}

/**
 * Quanto falta, em reais de hoje. Na meta de renda, o número é o do
 * **recebido** nos 12 meses fechados, no modo da meta (decisão do dono,
 * 2026-12-04): é o mesmo que marca a conclusão. A estimativa pelos ativos de
 * hoje vem nas linhas de baixo, com o nome de previsão.
 */
export function missingStory(objective: Objective, money: Money): MissingStory {
  const capacity = objective.income_capacity;
  if (objective.kind !== "monthly_income" || !capacity) {
    return { lead: "Faltam", amount: money.brl(Math.max(objective.missing, 0)), note: "em reais de hoje", rows: [] };
  }
  const target = objective.target;
  const floor = objective.income_mode === "floor";
  const lacking = money.brl(Math.max(objective.missing, 0));
  const forecastRows: MissingRow[] = [
    { id: "scenario", label: "Previsão pela média de até 5 anos", value: forecastLack(target - capacityIn(capacity, floor), money) },
    { id: "recent", label: "Previsão se repetir os 12 meses", value: forecastLack(target - capacity12In(capacity, floor), money) },
  ];
  const received = objective.income_received_closed;
  const nothing = received === null ? "nada recebido nos 12 meses fechados" : null;
  if (floor) {
    return {
      lead: `Faltam ${lacking} no menor mês`,
      amount: "",
      note: nothing ?? `pelo menor mês recebido nos 12 meses fechados (${money.brl(received ?? 0)})`,
      rows: [...forecastRows, ...floorRows(capacity, target, money)],
    };
  }
  return {
    lead: `Faltam ${lacking} por mês`,
    amount: "",
    note: `pelo recebido nos 12 meses fechados (${money.brl(received ?? 0)} por mês)`,
    rows: forecastRows,
  };
}

/**
 * A previsão, na linha de baixo do "quanto falta" da meta de renda: o que os
 * ativos de hoje pagariam pelo que pagaram por cota, nas duas bases, e por que
 * o recebido ainda não chegou lá quando a previsão já passa da meta. `null`
 * fora da meta de renda.
 */
export function forecastText(objective: Objective, money: Money): string | null {
  const capacity = objective.income_capacity;
  if (objective.kind !== "monthly_income" || !capacity) return null;
  const floor = objective.income_mode === "floor";
  const per = floor ? "no menor mês" : "por mês";
  const scenario = capacityIn(capacity, floor);
  const recent = capacity12In(capacity, floor);
  const lead = `Os ativos de hoje, pelo que pagaram por cota, pagariam ${money.brl(scenario)} ${per} pela média de até 5 anos (12 meses: ${money.brl(recent)})`;
  if (!forecastAhead(objective)) return `${lead}.`;
  return `${lead}: ${money.brl(scenario - objective.target)} acima da meta, então nenhum capital a mais é preciso. O recebido ainda não chegou lá porque parte das cotas de hoje ainda não estava na carteira quando os proventos dos 12 meses foram pagos; a meta é marcada como concluída quando ele chegar.`;
}

/**
 * Quando o recebido chega à meta só com os ativos de hoje, sem aporte: o
 * título de "Quando chega" na meta de renda com a previsão acima da meta e o
 * recebido abaixo. `null` sem mês para dizer.
 */
export function receivedEtaText(objective: Objective): string | null {
  const eta = objective.received_eta;
  if (!eta?.month && !eta?.month_12m) return null;
  if (eta.month && eta.month_12m && eta.month !== eta.month_12m) {
    return `Pelo recebido, a meta chega em ${formatMonth(eta.month)} só com os ativos de hoje, sem aporte (pela média de até 5 anos; se repetir os 12 meses, em ${formatMonth(eta.month_12m)}).`;
  }
  const month = eta.month ?? eta.month_12m ?? "";
  const basis = eta.month ? "pela média de até 5 anos" : "se repetir os 12 meses";
  return `Pelo recebido, a meta chega em ${formatMonth(month)} só com os ativos de hoje, sem aporte (${basis}).`;
}

/**
 * Na meta de renda com as duas previsões em lados opostos da meta: a frase
 * com as duas, embaixo do título (telas-f1 § 1). `null` quando concordam.
 */
export function oneBasisText(objective: Objective, money: Money): string | null {
  const capacity = objective.income_capacity;
  if (objective.kind !== "monthly_income" || !capacity) return null;
  if (capacity.missing_12m <= 0 && capacity.missing > 0) {
    return `Se repetir os 12 meses, os ativos de hoje pagariam a meta; pela média de até 5 anos, faltariam ${money.brl(capacity.missing)}.`;
  }
  if (capacity.missing <= 0 && capacity.missing_12m > 0) {
    return `Pela média de até 5 anos, os ativos de hoje pagariam a meta; se repetir os 12 meses, faltariam ${money.brl(capacity.missing_12m)}.`;
  }
  return null;
}

/** "XPTO3, XPTO11": os ativos de uma lista, por extenso. */
const names = (list: readonly string[]) => list.join(", ");

/** Os avisos que só a meta de renda tem: o rendimento do dinheiro novo e os da média de até 5 anos. */
function incomeWarnings(objective: Objective, assumptions: Assumptions, money: Money): string[] {
  const warnings: string[] = [];
  const capacity = objective.income_capacity;
  const { target } = objective;
  const floor = objective.income_mode === "floor";
  if (assumptions.income_yield_source === "scenario") {
    const recent = assumptions.income_yield_12m_percent;
    const side = recent === null ? "" : ` (12 meses: ${formatPercent(recent, 2)})`;
    warnings.push(
      `O dinheiro novo rende ${formatPercent(assumptions.income_yield_percent, 2)} ao ano: é o rendimento do caminho pela meta da carteira, pela média de até 5 anos${side}.`,
    );
  }
  if (capacity?.bases_diverge) {
    warnings.push(
      `As duas previsões diferem em mais de 10%: pela média de até 5 anos, ${forecastLack(target - capacityIn(capacity, floor), money)}; se repetir os 12 meses, ${forecastLack(target - capacity12In(capacity, floor), money)}.`,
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
  if (capacity && capacity.never_paid.length > 0) {
    const n = capacity.never_paid.length;
    warnings.push(
      `${n} ${plural(n, ["ativo não pagou", "ativos não pagaram"])} provento nenhum no histórico e ${plural(n, ["conta", "contam"])} zero: ${names(capacity.never_paid)}.`,
    );
  }
  if (capacity && capacity.insufficient_history.length > 0) {
    const n = capacity.insufficient_history.length;
    warnings.push(
      `${n} ${plural(n, ["ativo paga", "ativos pagam"])} há menos de 1 ano: sem média, ${plural(n, ["entra", "entram"])} pelo que ${plural(n, ["pagou", "pagaram"])} nos 12 meses: ${names(capacity.insufficient_history)}.`,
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
