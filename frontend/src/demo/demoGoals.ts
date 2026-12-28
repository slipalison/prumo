import { http, type HttpHandler } from "msw";
import type { AssetClass } from "../api/types";
import type { StoredAsset } from "../test/fixtures";
import { emptyGoals, getDb } from "../test/handlers";
import { panelState } from "../test/panelHandlers";

/*
 * Os estados do quadro da meta na demonstração (docs/design.md, "Carteira"),
 * pelo endereço: `#/carteira?metas=na-meta`. Cada um troca a carteira falsa por
 * uma de R$ 100 mil redondos, com as fatias e as metas do estado. Tudo FICTÍCIO.
 */
export const GOAL_STATES = [
  "longe",
  "na-meta",
  "classe-vazia",
  "meta-zero",
  "sete-classes",
  "sem-metas",
  "uma-classe",
  "tudo-numa-classe",
  "sem-valor",
] as const;
export type GoalState = (typeof GOAL_STATES)[number];

/** O estado pedido no endereço (`?metas=` depois da rota). */
export function goalStateOf(hash: string): GoalState | undefined {
  const at = hash.indexOf("?");
  const wanted = at === -1 ? null : new URLSearchParams(hash.slice(at)).get("metas");
  return GOAL_STATES.find((name) => name === wanted);
}

/** A fatia de hoje e a meta de cada classe, em % da carteira. */
type Shares = Partial<Record<AssetClass, readonly [current: number, goal: number]>>;

const FAR: Shares = { fixed_income: [47, 25], br_stocks: [23, 20], br_reits: [13, 20], intl_stocks: [7, 24], us_reits: [4, 6], crypto: [6, 5] };

const withoutGoals = (shares: Shares): Shares => Object.fromEntries(Object.entries(shares).map(([name, [current]]) => [name, [current, 0]]));

const SHARES: Readonly<Record<GoalState, Shares>> = {
  longe: FAR,
  "na-meta": { fixed_income: [25.3, 25], br_stocks: [20.2, 20], br_reits: [19.8, 20], intl_stocks: [24.9, 25], us_reits: [4.9, 5], crypto: [4.9, 5] },
  "classe-vazia": { ...FAR, br_stocks: [25, 20], br_reits: [15, 20], us_reits: [0, 6] },
  "meta-zero": { ...FAR, br_reits: [13, 25], crypto: [6, 0] },
  "sete-classes": { ...FAR, fixed_income: [40, 20], intl_stocks: [8, 20], intl_fixed_income: [6, 9] },
  "sem-metas": withoutGoals(FAR),
  "uma-classe": { fixed_income: [100, 100] },
  "tudo-numa-classe": { ...FAR, fixed_income: [100, 25], br_stocks: [0, 20], br_reits: [0, 20], intl_stocks: [0, 24], us_reits: [0, 6], crypto: [0, 5] },
  "sem-valor": FAR,
};

/** O papel fictício: a parte dele na classe, o preço e quanto rendeu. Sem código, o valor é informado. */
type Piece = { symbol: string | null; name: string; part: number; price: number; gain: number; listed?: true };

const PIECES: Readonly<Record<AssetClass, readonly Piece[]>> = {
  fixed_income: [
    { symbol: null, name: "Tesouro IPCA+ 2035", part: 0.6, price: 1, gain: 1.09 },
    { symbol: null, name: "CDB Fictício 2029", part: 0.4, price: 1, gain: 1.06 },
  ],
  br_stocks: [
    { symbol: "ITSA4", name: "Itaúsa", part: 0.6, price: 12, gain: 1.2 },
    { symbol: "WEGE3", name: "WEG", part: 0.4, price: 48, gain: 1.11 },
  ],
  br_reits: [
    { symbol: "KNRI11", name: "Kinea Renda Imobiliária", part: 0.4, price: 140, gain: 1.04 },
    { symbol: "HGLG11", name: "Pátria Log", part: 0.35, price: 160, gain: 1.02 },
    { symbol: "MXRF11", name: "Maxi Renda", part: 0.25, price: 9, gain: 0.97 },
  ],
  intl_stocks: [
    { symbol: "IVVB11", name: "iShares S&P 500", part: 0.6, price: 400, gain: 1.18, listed: true },
    { symbol: "AAPL34", name: "Apple", part: 0.4, price: 64, gain: 1.07, listed: true },
  ],
  us_reits: [{ symbol: "ALUG11", name: "Investo REITs", part: 1, price: 40, gain: 0.98, listed: true }],
  crypto: [{ symbol: "BTC", name: "Bitcoin", part: 1, price: 300_000, gain: 1.31 }],
  intl_fixed_income: [{ symbol: null, name: "Bond Fictício 2031", part: 1, price: 1, gain: 1.03 }],
};

const TOTAL = 100_000;

function assetOf(assetClass: AssetClass, share: number, piece: Piece, index: number, priced: boolean): StoredAsset {
  const value = (TOTAL * share * piece.part) / 100;
  const price = priced ? piece.price : null;
  return {
    id: `meta-${assetClass}-${index}`,
    asset_class: assetClass,
    symbol: piece.symbol,
    display_name: piece.name,
    quantity: Number((value / piece.price).toFixed(6)),
    quote_price: price,
    manual_price: piece.symbol === null ? price : null,
    currency: "BRL",
    score_override: 7,
    answers: {},
    cost_basis: Math.round(value / piece.gain),
    ...(piece.listed && { listed_on_b3: true }),
  };
}

/** O estado que já trocou a carteira falsa: depois disso ela é a da pessoa. */
let applied: GoalState | undefined;

function changePortfolio(): undefined {
  const state = goalStateOf(window.location.hash);
  if (!state || state === applied) return undefined;
  applied = state;
  const db = getDb();
  const shares = Object.entries(SHARES[state]) as Array<[AssetClass, readonly [number, number]]>;
  const held = shares.filter(([, [current]]) => current > 0);
  db.assets = held.flatMap(([assetClass, [current]]) =>
    PIECES[assetClass].map((piece, index) => assetOf(assetClass, current, piece, index, state !== "sem-valor")),
  );
  db.goals = { ...emptyGoals(), ...Object.fromEntries(shares.map(([assetClass, [, goal]]) => [assetClass, goal])) };
  // Os fechamentos dos exemplos são de outros ativos: sem eles, o dia sai dos fatores da demonstração.
  panelState.references = { ...panelState.references, assets: [] };
  return undefined;
}

/** Antes das outras rotas da carteira: troca o banco falso e deixa o pedido seguir. */
export const demoGoalHandlers: HttpHandler[] = [http.get("/api/v1/portfolio", () => changePortfolio())];
