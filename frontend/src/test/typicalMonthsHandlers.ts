import { http, HttpResponse } from "msw";
import type { TypicalAsset, TypicalCadence, TypicalMonth, TypicalMonths } from "../api/typicalMonthsTypes";

/*
 * O histórico FICTÍCIO dos meses em que um ativo costuma pagar, no formato de
 * `GET /income/typical-months`, para os testes e a demonstração. Nenhum valor tem
 * relação com carteira nenhuma.
 */

/** O ritmo de pagamento de um ativo fictício. */
export type TypicalKind =
  /** Todo mês, nos 5 anos. */
  | "monthly"
  /** Quatro meses por ano (a partir do mês `seed % 3 + 1`). */
  | "quarterly"
  /** Junho e dezembro. */
  | "half_yearly"
  /** Todo mês, mas com só 2 anos e 8 meses de histórico. */
  | "young"
  /** Mensal por 4 anos e, depois, só junho e dezembro. */
  | "changed"
  /** Nos 5 anos, em meses que mudam todo ano (poucos anos em cada). */
  | "scattered"
  | "no_payments"
  | "pending";

const round2 = (value: number) => Math.round(value * 100) / 100;

type Plan = { paid: (month: number) => number; observed: (month: number) => number; recent: (month: number) => boolean };

const FIVE = () => 5;

/** Quantos anos cada mês aparece num histórico de `months` meses fechados, terminando em outubro. */
function observedIn(months: number): (month: number) => number {
  // Os meses fechados terminam em outubro; contando para trás, cada mês aparece `floor` ou `ceil` vezes.
  return (month) => {
    let count = 0;
    for (let back = 0; back < months; back += 1) {
      const calendar = ((10 - 1 - back) % 12 + 12) % 12 + 1;
      if (calendar === month) count += 1;
    }
    return count;
  };
}

/** Quantos anos pagaram em `m`: o último mês do trimestre trouxe quatro e os outros, cinco. */
function quarterlyPaid(months: readonly number[], m: number): number {
  if (!months.includes(m)) return 0;
  return m === months[3] ? 4 : 5;
}

/** Quantos anos pagaram em `m` no fundo de pagamento irregular. */
function scatteredPaid(m: number, first: number): number {
  if (m % 4 === first % 4) return 3;
  return m % 5 === 0 ? 1 : 0;
}

function planOf(kind: TypicalKind, seed: number): Plan {
  const first = (seed % 3) + 1;
  switch (kind) {
    case "monthly":
      return { paid: FIVE, observed: FIVE, recent: () => true };
    case "quarterly": {
      const months = [first, first + 3, first + 6, first + 9];
      return { paid: (m) => quarterlyPaid(months, m), observed: FIVE, recent: (m) => months.includes(m) };
    }
    case "half_yearly":
      return { paid: (m) => (m === 6 || m === 12 ? 5 : 0), observed: FIVE, recent: (m) => m === 6 || m === 12 };
    case "young": {
      const observed = observedIn(32);
      return { paid: observed, observed, recent: () => true };
    }
    case "changed":
      return { paid: (m) => (m === 6 || m === 12 ? 5 : 4), observed: FIVE, recent: (m) => m === 6 || m === 12 };
    case "scattered":
      return { paid: (m) => scatteredPaid(m, first), observed: FIVE, recent: (m) => m % 4 === first % 4 };
    default:
      return { paid: () => 0, observed: FIVE, recent: () => false };
  }
}

/** A data com mais recente do mês, com hoje em 25/11/2026 (o último mês fechado é outubro). */
function lastRecordDate(month: number): string {
  const year = month > 10 ? 2025 : 2026;
  return `${year}-${String(month).padStart(2, "0")}-${24 + (month % 5)}`;
}

function monthOf(plan: Plan, month: number, base: number): TypicalMonth {
  const paid = plan.paid(month);
  return {
    month,
    years_paid: paid,
    years_observed: plan.observed(month),
    typical: paid > 0 ? round2(base * (1 + 0.15 * Math.sin(month))) : null,
    typical_day: paid > 0 ? 24 + (month % 5) : null,
    last_record_date: paid > 0 ? lastRecordDate(month) : null,
    paid_last_12m: paid > 0 && plan.recent(month),
  };
}

const CADENCE: Partial<Record<TypicalKind, TypicalCadence>> = {
  monthly: { recent_months: 12, earlier_months: 12, changed: false },
  half_yearly: { recent_months: 2, earlier_months: 2, changed: false },
  changed: { recent_months: 2, earlier_months: 12, changed: true },
};

/** O histórico de um ativo fictício; `seed` muda o mês de partida e o valor. */
export function typicalAsset(symbol: string, kind: TypicalKind, seed = 0, assetId: string | null = null): TypicalAsset {
  const base: Pick<TypicalAsset, "symbol" | "asset_id"> = { symbol, asset_id: assetId };
  if (kind === "no_payments") return { ...base, status: "no_payments", history_months: null, payments: null, months: [], cadence: null };
  if (kind === "pending") return { ...base, status: "pending", history_months: null, payments: null, months: [], cadence: null };
  const plan = planOf(kind, seed);
  const price = 0.45 + seed * 0.07;
  const months = Array.from({ length: 12 }, (_, index) => monthOf(plan, index + 1, price));
  const payments = months.reduce((acc, m) => acc + m.years_paid, 0);
  return {
    ...base,
    status: "ok",
    history_months: kind === "young" ? 32 : 60,
    payments,
    months,
    cadence: kind === "young" ? null : (CADENCE[kind] ?? { recent_months: 4, earlier_months: 4, changed: false }),
  };
}

export const typicalMonthsOf = (assets: TypicalAsset[]): TypicalMonths => ({ today: "2026-11-25", window_months: 60, assets });

/**
 * A rota: sem parâmetro, a carteira (`portfolio`); com `symbol`, o ativo com esse
 * símbolo entre `known` (ou `pending`, o que o servidor diz de um símbolo que ainda não
 * buscou). Os testes trocam por `server.use(...)` o que precisam.
 */
export function typicalMonthsHandlers(portfolio: TypicalAsset[], known: TypicalAsset[] = portfolio) {
  return [
    http.get("/api/v1/income/typical-months", ({ request }) => {
      const symbol = new URL(request.url).searchParams.get("symbol");
      if (symbol === null) return HttpResponse.json(typicalMonthsOf(portfolio));
      const found = known.find((a) => a.symbol === symbol.toUpperCase());
      return HttpResponse.json(typicalMonthsOf([{ ...(found ?? typicalAsset(symbol.toUpperCase(), "pending")), asset_id: null }]));
    }),
  ];
}

/** Sem ativos que paguem: a tela Renda não monta o calendário. */
export const defaultTypicalHandlers = typicalMonthsHandlers([]);
