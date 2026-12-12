import type { Transaction } from "../api/ledgerTypes";
import type { AssetClass, Contribution } from "../api/types";
import type { ContributionReference } from "../api/contributionsTypes";
import { objectiveReference, setContributionsContext } from "../test/contributionsHandlers";
import { getDb } from "../test/handlers";
import { SECOND_PORTFOLIO_ID } from "../test/scope";
import { demoBaseNeed } from "./demoObjectivesDesign";

/*
 * O livro FICTÍCIO de Carteira › Aportes na demonstração: ~32 meses nas duas
 * carteiras, com o que a página precisa mostrar. Compras da B3 a cada mês perto
 * do dia 10, uma segunda compra em meses alternados, um mês sem aporte, um mês
 * com dois dias, um aporte grande fora da curva, uma troca no mesmo dia
 * (compra e venda), uma venda solta, uma amortização, três registros do
 * Aportar (um pago em parte com o caixa, um casado depois pela B3), uma
 * aplicação em renda fixa por valor, uma compra em dólar, o saldo inicial do
 * primeiro mês (dois sem preço), uma transferência Reserva → Aposentadoria,
 * uma bonificação e um ativo removido (os dois fora das contas). Mais de 50
 * aportes em "Tudo", para a lista ter página 2. Nenhum dado é real.
 */

export const DEMO_CONTRIBUTIONS_TODAY = "2026-11-25";

const BASE = {
  display_name: "",
  fees: 0,
  currency: "BRL",
  fx_rate: null,
  external_ref: null,
  contribution_id: null,
  created_at: "2026-11-25T12:00:00Z",
} as const;

type Line = Pick<Transaction, "asset_id" | "asset_class" | "symbol" | "kind" | "trade_date" | "quantity" | "unit_price" | "source"> & Partial<Transaction>;

let sequence = 0;

function tx(line: Line): Transaction {
  sequence += 1;
  return { ...BASE, id: `t-demo-${sequence}`, ...line };
}

type Pick3 = { id: string; symbol: string; asset_class: AssetClass; price: number };

/** Os ativos que a pessoa compra a cada mês na Aposentadoria, em rodízio. */
const ROTATION: readonly Pick3[] = [
  { id: "a-itsa", symbol: "ITSA4", asset_class: "br_stocks", price: 9.8 },
  { id: "a-knri", symbol: "KNRI11", asset_class: "br_reits", price: 138 },
  { id: "a-ficb", symbol: "FICB11", asset_class: "br_stocks", price: 118 },
  { id: "a-btlg", symbol: "BTLG11", asset_class: "br_reits", price: 96 },
  { id: "a-ficu", symbol: "FICU11", asset_class: "intl_stocks", price: 330 },
  { id: "a-mxrf", symbol: "MXRF11", asset_class: "br_reits", price: 9.6 },
  { id: "a-hglg", symbol: "HGLG11", asset_class: "br_reits", price: 152 },
  { id: "a-hash", symbol: "HASH11", asset_class: "crypto", price: 52 },
];

/** Um número que muda de mês a mês sem sorteio: a demonstração é a mesma em toda recarga. */
function wobble(index: number, spread: number): number {
  return ((index * 37) % 11) / 10 - 0.5 + (((index * 13) % 7) / 7 - 0.5) * spread;
}

const pad = (n: number) => String(n).padStart(2, "0");

function monthAt(index: number): string {
  // O índice 0 é março de 2024.
  const absolute = 2024 * 12 + 2 + index;
  return `${Math.floor(absolute / 12)}-${pad((absolute % 12) + 1)}`;
}

/** O dia útil perto do dia pedido (sábado e domingo vão para segunda). */
function weekday(month: string, day: number): string {
  const at = new Date(`${month}-${pad(day)}T12:00:00Z`);
  const shift = { 0: 1, 6: 2 }[at.getUTCDay()] ?? 0;
  at.setUTCDate(at.getUTCDate() + shift);
  return at.toISOString().slice(0, 10);
}

function buyOf(asset: Pick3, date: string, value: number, extra: Partial<Transaction> = {}): Transaction {
  const quantity = Math.max(1, Math.round(value / asset.price));
  return tx({
    asset_id: asset.id,
    asset_class: asset.asset_class,
    symbol: asset.symbol,
    kind: "buy",
    trade_date: date,
    quantity,
    unit_price: asset.price,
    fees: Math.round(quantity * asset.price * 0.0003 * 100) / 100,
    source: "b3_import",
    external_ref: `b3:${date}:${asset.symbol}`,
    ...extra,
  });
}

const rotation = (index: number) => ROTATION[index % ROTATION.length] as Pick3;

/** O saldo inicial do primeiro mês (a migração): dois ativos sem preço médio. */
function openingBatch(): Transaction[] {
  const opening = (asset_id: string, asset_class: AssetClass, symbol: string, quantity: number, unit_price: number | null) =>
    tx({ asset_id, asset_class, symbol, kind: "opening", trade_date: "2024-03-04", quantity, unit_price, source: "migration" });
  return [
    opening("a-itsa", "br_stocks", "ITSA4", 1500, 8.9),
    opening("a-knri", "br_reits", "KNRI11", 8, 125),
    opening("a-hglg", "br_reits", "HGLG11", 12, null),
    opening("a-btc", "crypto", "BTC", 0.001, null),
    opening("a-ipca", "fixed_income", "", 60_000, 1),
  ].map((t) => (t.symbol === "" ? { ...t, symbol: null, display_name: "CDB IPCA+ Fictício" } : t));
}

/** Os meses sem aporte e os que têm dois dias (a regularidade e o "mais de um por mês"). */
const SKIPPED = new Set(["2025-04"]);
const TWO_DAYS = new Set(["2025-09"]);

/** A compra do mês da Aposentadoria (B3, dia 10) e, nos meses pares, a segunda (dia 24). */
function monthlyBuys(): Transaction[] {
  const out: Transaction[] = [];
  for (let index = 1; index <= 32; index += 1) {
    const month = monthAt(index);
    if (SKIPPED.has(month) || month > "2026-11") continue;
    const base = 1800 + index * 25 + wobble(index, 0.6) * 900;
    out.push(buyOf(rotation(index), weekday(month, 10), Math.round(base)));
    if (index % 2 === 0 || TWO_DAYS.has(month)) out.push(buyOf(rotation(index + 3), weekday(month, 24), Math.round(base * 0.45)));
  }
  return out;
}

/** O 13º de dezembro de 2025: um aporte grande fora da curva, em dois ativos no mesmo dia. */
function outlier(): Transaction[] {
  return [buyOf(rotation(4), "2025-12-17", 9800), buyOf(rotation(0), "2025-12-17", 4200)];
}

/** Compra e venda no mesmo dia (a troca), uma venda solta e uma amortização. */
function withdrawals(): Transaction[] {
  return [
    buyOf(rotation(3), "2026-03-18", 2100),
    tx({ asset_id: "a-mxrf", asset_class: "br_reits", symbol: "MXRF11", kind: "sell", trade_date: "2026-03-18", quantity: 80, unit_price: 9.9, fees: 0.24, source: "b3_import", external_ref: "b3:2026-03-18:MXRF11:v" }),
    tx({ asset_id: "a-trxf", asset_class: "br_reits", symbol: "TRXF11", kind: "sell", trade_date: "2025-07-21", quantity: 10, unit_price: 52.4, fees: 0.16, source: "b3_import", external_ref: "b3:2025-07-21:TRXF11:v" }),
    tx({ asset_id: "a-ipca", asset_class: "fixed_income", symbol: null, display_name: "CDB IPCA+ Fictício", kind: "amortization", trade_date: "2026-06-15", quantity: 1200, unit_price: 1, source: "manual" }),
  ];
}

/** Uma aplicação por valor (renda fixa), uma compra em dólar, uma bonificação e um desdobramento (os dois fora das contas). */
function others(): Transaction[] {
  return [
    tx({ asset_id: "a-ipca", asset_class: "fixed_income", symbol: null, display_name: "CDB IPCA+ Fictício", kind: "buy", trade_date: "2026-01-20", quantity: 5000, unit_price: 1, source: "manual" }),
    tx({ asset_id: "ust-note", asset_class: "intl_fixed_income", symbol: null, display_name: "", kind: "buy", trade_date: "2026-04-14", quantity: 2, unit_price: 1012.5, fees: 4, currency: "USD", fx_rate: 5.42, source: "manual" }),
    tx({ asset_id: "a-itsa", asset_class: "br_stocks", symbol: "ITSA4", kind: "bonus", trade_date: "2025-11-24", quantity: 150, unit_price: null, source: "b3_import" }),
    tx({ asset_id: "a-mxrf", asset_class: "br_reits", symbol: "MXRF11", kind: "split", trade_date: "2025-08-04", quantity: 2, unit_price: null, source: "manual" }),
  ];
}

/** Um FII que a pessoa vendeu e removeu da carteira: as compras dele ficam fora. */
function removedAsset(): Transaction[] {
  return [
    tx({ asset_id: null, asset_class: "br_reits", symbol: "XPML11", display_name: "XP Malls Fictício", kind: "buy", trade_date: "2025-02-11", quantity: 10, unit_price: 104, source: "b3_import" }),
  ];
}

/** Três registros do Aportar: maio (parte do caixa, com caminho), agosto (casado depois pela B3) e outubro. */
function aportar(): { transactions: Transaction[]; registrations: Contribution[] } {
  const registration = (id: string, date: string, cash: number, items: Transaction[], strategy: Contribution["strategy"]): Contribution => {
    const invested = Math.round(items.reduce((s, t) => s + t.quantity * (t.unit_price ?? 0), 0) * 100) / 100;
    return {
      id,
      created_at: `${date}T15:00:00Z`,
      amount: invested,
      cash_used: cash,
      invested,
      items: items.map((t) => ({
        asset_id: t.asset_id,
        symbol: t.symbol,
        display_name: t.display_name,
        quantity: t.quantity,
        unit_price: t.unit_price ?? 0,
        value: Math.round(t.quantity * (t.unit_price ?? 0) * 100) / 100,
      })),
      strategy,
    };
  };
  const may = [
    buyOf(rotation(1), "2026-05-12", 1600, { source: "plan", external_ref: null, fees: 0, contribution_id: "c-demo-1" }),
    buyOf(rotation(3), "2026-05-12", 1100, { source: "plan", external_ref: null, fees: 0, contribution_id: "c-demo-1" }),
  ];
  const august = [buyOf(rotation(2), "2026-08-11", 2300, { source: "plan", external_ref: "b3:2026-08-11:FICB11", contribution_id: "c-demo-2" })];
  const october = [buyOf(rotation(6), "2026-10-14", 1900, { source: "plan", external_ref: null, fees: 0, contribution_id: "c-demo-3" })];
  const directed = {
    kind: "directed" as const,
    classes: [{ asset_class: "br_reits" as const, share: 100 }],
    objective_id: "o-1",
    goal_distance_before: 6.2,
    goal_distance_after: 5.1,
    objective_before: null,
    objective_after: null,
  };
  return {
    transactions: [...may, ...august, ...october],
    registrations: [
      registration("c-demo-3", "2026-10-14", 0, october, null),
      registration("c-demo-2", "2026-08-11", 0, august, { ...directed, kind: "balanced", classes: [] }),
      registration("c-demo-1", "2026-05-12", 500, may, directed),
    ],
  };
}

/** A Reserva: Tesouro Selic a cada mês desde 2025 e o CDB em meses alternados; a transferência de KNRI11. */
function reserve(): Transaction[] {
  const out: Transaction[] = [
    tx({ asset_id: "r-cdb", asset_class: "fixed_income", symbol: null, display_name: "CDB Liquidez Diária Fictício", kind: "opening", trade_date: "2025-01-06", quantity: 4000, unit_price: 1, source: "manual" }),
  ];
  for (let index = 10; index <= 32; index += 1) {
    const month = monthAt(index);
    const day = weekday(month, 5);
    out.push(tx({ asset_id: "r-selic", asset_class: "fixed_income", symbol: "TD-SELIC-20290301", kind: "buy", trade_date: day, quantity: 0.05, unit_price: 15_800 + index * 120, source: "manual" }));
    if (index % 3 === 0) out.push(tx({ asset_id: "r-cdb", asset_class: "fixed_income", symbol: null, display_name: "CDB Liquidez Diária Fictício", kind: "buy", trade_date: day, quantity: 400, unit_price: 1, source: "manual" }));
  }
  return out;
}

/** A transferência de 4 KNRI11 da Reserva para a Aposentadoria (as duas pernas). */
function transfer(): { out: Transaction; in: Transaction } {
  const leg = { asset_class: "br_reits" as const, symbol: "KNRI11", trade_date: "2026-07-01", quantity: 4, unit_price: 131.5, source: "manual" as const, transfer_id: "tr-demo-1" };
  return { out: tx({ ...leg, asset_id: "r-knri", kind: "transfer_out" }), in: tx({ ...leg, asset_id: "a-knri", kind: "transfer_in" }) };
}

/** Troca o livro das duas carteiras da demonstração pelo de Carteira › Aportes. */
export function seedDemoContributions(): void {
  sequence = 0;
  const registered = aportar();
  const moved = transfer();
  const first = getDb();
  first.transactions = [...openingBatch(), ...monthlyBuys(), ...outlier(), ...withdrawals(), ...others(), ...removedAsset(), ...registered.transactions, moved.in];
  first.contributions = registered.registrations;
  const second = getDb(SECOND_PORTFOLIO_ID);
  second.transactions = [...reserve(), moved.out];
  setContributionsContext({
    today: DEMO_CONTRIBUTIONS_TODAY,
    references: [
      ...needReference("o-1", {}),
      ...needReference("g-1", { objective_kind: "monthly_income", label: "Renda mensal (todo mês)", target: 500 }),
      objectiveReference("g-1", 600, { kind: "objective_informed", objective_kind: "monthly_income", label: "Renda mensal (todo mês)", target: 500, deadline: null }),
      objectiveReference("o-fii", 800, { kind: "objective_informed", objective_kind: "class_value", asset_class: "br_reits", target: 200_000, deadline: null }),
    ],
  });
}

/**
 * O que um objetivo com prazo pede, o mesmo número de Planejar › Objetivos da
 * demonstração (com o aporte de hoje já bastando ou sem conta, como lá).
 */
function needReference(id: string, overrides: Partial<ContributionReference>): ContributionReference[] {
  const need = demoBaseNeed(id);
  if (!need) return [];
  const { amount, already_enough, reason } = need.required;
  return [objectiveReference(id, amount, { ...overrides, deadline: need.deadline, already_enough, reason })];
}
