/*
 * As calculadoras (Planejar, uma página por calculadora, e as seções da folha do
 * FII). Contas puras, no navegador, sem dado do servidor: cada uma recebe as
 * premissas que a pessoa vê e edita e devolve o cenário. Nada aqui promete
 * nada: é aritmética com os números que a pessoa escolheu (docs/projecao.md,
 * "Calculadoras").
 */

import { plural } from "./format";

/** Positivo de verdade: `NaN` não é (por isso não é o mesmo que `!(x <= 0)`). */
const isPositive = (value: number) => value > 0;

/** Zero ou mais; `NaN` não é. */
const isNonNegative = (value: number) => value >= 0;

/** O mais longe que uma conta olha, em meses (100 anos): além disso, "mais de 100 anos". */
export const MAX_MONTHS = 1200;

// ---------------------------------------------------------------------------
// Juros compostos
// ---------------------------------------------------------------------------

export type CompoundInput = {
  /** O que a pessoa já tem, em reais. */
  initial: number;
  /** Quanto aporta por mês (no fim de cada mês), em reais. */
  monthly: number;
  /** A taxa efetiva ao ano, em % (a que a pessoa escolher). */
  annualRate: number;
};

/** A taxa mensal equivalente à taxa efetiva anual (em %). */
export function monthlyRate(annualPercent: number): number {
  return (1 + annualPercent / 100) ** (1 / 12) - 1;
}

/** O saldo depois de `months` meses: o que já tem rende, e cada aporte entra no fim do mês. */
export function futureValue({ initial, monthly, annualRate }: CompoundInput, months: number): number {
  const rate = monthlyRate(annualRate);
  if (rate === 0) return initial + monthly * months;
  const growth = (1 + rate) ** months;
  return initial * growth + (monthly * (growth - 1)) / rate;
}

/**
 * Em quantos meses o saldo chega a `target`: `0` se já chegou, `null` se não
 * chega em [`MAX_MONTHS`] (aporte zero e taxa que não cobre, ou 100 anos).
 */
export function monthsToTarget(input: CompoundInput, target: number): number | null {
  if (!isPositive(target)) return null;
  if (input.initial >= target) return 0;
  const { initial, monthly, annualRate } = input;
  const rate = monthlyRate(annualRate);
  let months: number;
  if (rate > 0) {
    // Resolve initial·g + monthly·(g−1)/rate = target para g = (1+rate)^n.
    const base = initial + monthly / rate;
    if (base <= 0 || target + monthly / rate <= 0) return null;
    months = Math.ceil(Math.log((target + monthly / rate) / base) / Math.log(1 + rate));
  } else if (monthly > 0 && rate === 0) {
    months = Math.ceil((target - initial) / monthly);
  } else {
    return stepsToTarget(input, target);
  }
  if (!Number.isFinite(months) || months < 0) return null;
  // A conta com logaritmo pode errar por um mês na borda: confere de fato.
  while (months > 0 && futureValue(input, months - 1) >= target) months -= 1;
  while (months <= MAX_MONTHS && futureValue(input, months) < target) months += 1;
  return months > MAX_MONTHS ? null : months;
}

/** Mês a mês, para a taxa que não é positiva (o saldo pode até encolher). */
function stepsToTarget(input: CompoundInput, target: number): number | null {
  let balance = input.initial;
  const rate = monthlyRate(input.annualRate);
  for (let month = 1; month <= MAX_MONTHS; month += 1) {
    const next = balance * (1 + rate) + input.monthly;
    if (next >= target) return month;
    if (next <= balance) return null;
    balance = next;
  }
  return null;
}

export type YearRow = {
  year: number;
  /** O que a pessoa pôs: o que já tinha mais os aportes até o fim do ano. */
  invested: number;
  /** O saldo no fim do ano. */
  balance: number;
  /** Os juros acumulados (saldo menos o que pôs). */
  interest: number;
};

/** O saldo ao fim de cada ano, do 1.º até `years`. */
export function yearByYear(input: CompoundInput, years: number): YearRow[] {
  const rows: YearRow[] = [];
  for (let year = 1; year <= years; year += 1) {
    const balance = futureValue(input, year * 12);
    const invested = input.initial + input.monthly * year * 12;
    rows.push({ year, invested, balance, interest: balance - invested });
  }
  return rows;
}

/** "3 meses", "1 ano"; vazio quando é zero. */
function countText(count: number, words: [string, string]): string {
  return count === 0 ? "" : `${count} ${plural(count, words)}`;
}

/** "7 anos e 3 meses", "11 meses", "1 ano". */
export function durationText(months: number): string {
  const years = Math.floor(months / 12);
  const rest = months % 12;
  const y = countText(years, ["ano", "anos"]);
  const m = countText(rest, ["mês", "meses"]);
  if (y && m) return `${y} e ${m}`;
  return y || m || "0 meses";
}

// ---------------------------------------------------------------------------
// Reserva de emergência
// ---------------------------------------------------------------------------

export type ReserveInput = {
  /** Quanto a pessoa gasta por mês, em reais. */
  monthlyExpense: number;
  /** Quantos meses de gasto a reserva cobre. */
  months: number;
  /** O que já guardou para isso, em reais. */
  saved: number;
  /** Quanto separa por mês para completar, em reais. */
  monthlySaving: number;
};

export type Reserve = {
  target: number;
  /** O que falta (zero se já cobre). */
  missing: number;
  /** A parte da meta que já está guardada, de 0 a 1. */
  covered: number;
  /** Quantos meses de gasto o que já guardou cobre. */
  monthsCovered: number;
  /** Em quantos meses completa com o que separa por mês; `null` sem aporte. */
  monthsToComplete: number | null;
};

export function reserve({ monthlyExpense, months, saved, monthlySaving }: ReserveInput): Reserve {
  const target = monthlyExpense * months;
  const missing = Math.max(0, target - saved);
  let monthsToComplete: number | null = null;
  if (missing === 0) monthsToComplete = 0;
  else if (monthlySaving > 0) monthsToComplete = Math.ceil(missing / monthlySaving);
  return {
    target,
    missing,
    covered: target > 0 ? Math.min(1, saved / target) : 0,
    monthsCovered: monthlyExpense > 0 ? saved / monthlyExpense : 0,
    monthsToComplete,
  };
}

// ---------------------------------------------------------------------------
// Renda com proventos
// ---------------------------------------------------------------------------

export type IncomeNeed = {
  /** O patrimônio que, ao rendimento escolhido, paga a renda. */
  required: number;
  /** O que falta do que já tem (zero se já paga). */
  missing: number;
  /** A renda mensal que o patrimônio de hoje daria a esse rendimento. */
  incomeToday: number;
  /** A parte da renda que o patrimônio de hoje já cobre, de 0 a 1. */
  covered: number;
};

/**
 * Quanto patrimônio paga `monthlyIncome` por mês a um rendimento de `yieldPercent`
 * ao ano (proventos de 12 meses ÷ patrimônio). `null` com rendimento que não é positivo.
 */
export function incomeNeed(monthlyIncome: number, yieldPercent: number, current: number): IncomeNeed | null {
  if (!isPositive(yieldPercent) || !isNonNegative(monthlyIncome)) return null;
  const required = (monthlyIncome * 12) / (yieldPercent / 100);
  return {
    required,
    missing: Math.max(0, required - current),
    incomeToday: (current * (yieldPercent / 100)) / 12,
    covered: monthlyIncome > 0 ? Math.min(1, (current * (yieldPercent / 100)) / 12 / monthlyIncome) : 1,
  };
}

/** O patrimônio da renda a cada rendimento da lista (a mesma conta, lado a lado). */
export function incomeByYield(
  monthlyIncome: number,
  yields: readonly number[],
): Array<{ yieldPercent: number; required: number }> {
  return yields.flatMap((yieldPercent) => {
    const need = incomeNeed(monthlyIncome, yieldPercent, 0);
    return need ? [{ yieldPercent, required: need.required }] : [];
  });
}

// ---------------------------------------------------------------------------
// Número mágico de FII
// ---------------------------------------------------------------------------

/** As casas que o preço e o rendimento por cota têm (centavos de centavo): a conta é em inteiros. */
const SCALE = 1_000_000;

export type MagicNumber = {
  /** Quantas cotas fazem o rendimento do mês comprar uma cota nova. */
  needed: number;
  /** Quantas cotas a pessoa tem (`null` fora da carteira). */
  owned: number | null;
  /** Quantas faltam (`null` fora da carteira; zero se já tem). */
  missing: number | null;
  /** O que as cotas que faltam custariam ao preço dado (`null` fora da carteira). */
  cost: number | null;
};

/**
 * `⌈preço ÷ rendimento por cota⌉`: com tantas cotas, o rendimento de um mês
 * paga uma cota nova. Em inteiros (escala de 6 casas), para `1,1 ÷ 0,1` dar 11
 * e não 12. `null` com preço ou rendimento que não são positivos.
 */
export function magicNumber(price: number, monthlyYield: number, owned: number | null): MagicNumber | null {
  if (!isPositive(price) || !isPositive(monthlyYield)) return null;
  const needed = Math.ceil(Math.round(price * SCALE) / Math.round(monthlyYield * SCALE));
  if (!Number.isFinite(needed) || needed <= 0) return null;
  if (owned === null) return { needed, owned: null, missing: null, cost: null };
  const missing = Math.max(0, needed - Math.floor(owned));
  return { needed, owned, missing, cost: missing * price };
}

// ---------------------------------------------------------------------------
// Pré-preenchimento
// ---------------------------------------------------------------------------

/**
 * O aporte médio por mês dos últimos 12 meses (a soma dos aportes feitos de
 * `since` até `now`, dividida por 12); `null` sem aporte nesse período.
 */
export function averageMonthlyContribution(
  contributions: ReadonlyArray<{ created_at: string; amount: number }>,
  now: Date,
): number | null {
  const since = new Date(now);
  since.setFullYear(since.getFullYear() - 1);
  const total = contributions
    .filter((c) => {
      const at = new Date(c.created_at);
      return at >= since && at <= now;
    })
    .reduce((sum, c) => sum + c.amount, 0);
  return total > 0 ? Math.round((total / 12) * 100) / 100 : null;
}
