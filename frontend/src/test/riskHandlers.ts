import { http, HttpResponse } from "msw";
import type { AssetRisk, CurvePoint, Diversification, Risk, RiskMetrics, RiskWindow } from "../api/riskTypes";
import type { AssetClass } from "../api/types";

/**
 * O risco FICTÍCIO da carteira de exemplo (`fixtures.ts`): números redondos e
 * plausíveis, nada de carteira de verdade. As partes do risco somam 100% e a
 * matriz é simétrica, como a do servidor.
 */
const ORDER = ["a-itsa", "a-hglg", "a-knri", "a-btlg", "a-trxf", "a-mxrf", "a-btc"] as const;

const MATRIX: number[][] = [
  [1, 0.31, 0.28, 0.3, 0.26, 0.18, 0.12],
  [0.31, 1, 0.64, 0.71, 0.52, 0.33, 0.05],
  [0.28, 0.64, 1, 0.6, 0.49, 0.35, 0.03],
  [0.3, 0.71, 0.6, 1, 0.55, 0.29, 0.08],
  [0.26, 0.52, 0.49, 0.55, 1, 0.27, -0.04],
  [0.18, 0.33, 0.35, 0.29, 0.27, 1, -0.02],
  [0.12, 0.05, 0.03, 0.08, -0.04, -0.02, 1],
];

const FROM: Record<RiskWindow, string> = {
  "6m": "2026-05-26",
  "12m": "2025-11-26",
  "24m": "2024-11-26",
  "36m": "2023-11-24",
  "60m": "2021-11-26",
};

const DAYS: Record<RiskWindow, number> = { "6m": 124, "12m": 249, "24m": 498, "36m": 747, "60m": 1243 };

function metrics(window: RiskWindow, volatility: number, ret: number, depth: number, recovered: string | null): RiskMetrics {
  return {
    from: FROM[window],
    to: "2026-11-26",
    full_window: true,
    returns: DAYS[window],
    volatility_percent: volatility,
    return_percent: ret,
    drawdown: { depth_percent: depth, peak: "2026-03-04", trough: "2026-04-08", recovered },
  };
}

function asset(
  id: string,
  label: string,
  assetClass: AssetClass,
  weight: number,
  data: Pick<AssetRisk, "status" | "metrics" | "risk_share_percent">,
): AssetRisk {
  return {
    asset_id: id,
    label,
    asset_class: assetClass,
    weight_percent: weight,
    in_correlation: (ORDER as readonly string[]).includes(id),
    ...data,
  };
}

export function sampleRisk(window: RiskWindow = "12m"): Risk {
  const m = (v: number, r: number, d: number, recovered: string | null = "2026-05-21") => metrics(window, v, r, d, recovered);
  return {
    window,
    from: FROM[window],
    to: "2026-11-26",
    trading_days: DAYS[window],
    limits: { min_returns: 20, min_common: 60, trading_days_per_year: 252, rolling_days: 63 },
    rebuilding_since: null,
    portfolio: m(8.42, 11.37, -6.85),
    benchmark: { code: "ibov", label: "Ibovespa", ...m(17.9, 9.12, -12.4, null) },
    model: { volatility_percent: 5.61, days: DAYS[window], covered_weight_percent: 29.26 },
    assets: [
      asset("a-ipca", "Tesouro IPCA+ 2035", "fixed_income", 70.74, { status: "no_series", metrics: null, risk_share_percent: null }),
      asset("a-itsa", "ITSA4", "br_stocks", 23.31, { status: "ok", metrics: m(21.4, 18.2, -14.1), risk_share_percent: 61.2 }),
      asset("a-hglg", "HGLG11", "br_reits", 1.41, { status: "ok", metrics: m(14.2, 6.1, -9.3), risk_share_percent: 8.4 }),
      asset("a-knri", "KNRI11", "br_reits", 1.18, { status: "ok", metrics: m(12.8, 9.7, -7.9), risk_share_percent: 6.1 }),
      asset("a-btlg", "BTLG11", "br_reits", 1.18, { status: "ok", metrics: m(13.5, 4.2, -10.2, null), risk_share_percent: 6.6 }),
      asset("a-trxf", "TRXF11", "br_reits", 0.9, { status: "ok", metrics: m(16.3, -3.1, -15.8, null), risk_share_percent: 6.4 }),
      asset("a-mxrf", "MXRF11", "br_reits", 0.7, { status: "ok", metrics: m(9.8, 11.2, -4.6), risk_share_percent: 2.1 }),
      asset("a-btc", "BTC", "crypto", 0.58, { status: "ok", metrics: m(48.6, 32.5, -27.3), risk_share_percent: 9.2 }),
    ],
    correlation: {
      asset_ids: [...ORDER],
      values: MATRIX,
      top_pairs: [
        { a: "a-hglg", b: "a-btlg", value: 0.71, days: DAYS[window] },
        { a: "a-hglg", b: "a-knri", value: 0.64, days: DAYS[window] },
        { a: "a-knri", b: "a-btlg", value: 0.6, days: DAYS[window] },
        { a: "a-btlg", b: "a-trxf", value: 0.55, days: DAYS[window] },
        { a: "a-hglg", b: "a-trxf", value: 0.52, days: DAYS[window] },
      ],
    },
    drawdown_series: sampleDrawdownSeries(window),
    rolling_volatility: sampleRollingVolatility(window),
  };
}

const WINDOWS: readonly RiskWindow[] = ["6m", "12m", "24m", "36m", "60m"];

/* ---------------- As curvas da queda e da volatilidade móvel (fictícias) ---------------- */

type Anchor = readonly [string, number];

const DAY_MS = 86_400_000;
const time = (iso: string) => Date.parse(`${iso}T00:00:00Z`);

/** Os dias úteis de `from` a `to` (os pregões fictícios), como `AAAA-MM-DD`. */
function weekdays(from: string, to: string): string[] {
  const days: string[] = [];
  for (let t = time(from); t <= time(to); t += DAY_MS) {
    const day = new Date(t);
    if (day.getUTCDay() !== 0 && day.getUTCDay() !== 6) days.push(day.toISOString().slice(0, 10));
  }
  return days;
}

/** A interpolação linear entre as âncoras (antes da primeira e depois da última, o valor delas). */
function between(anchors: readonly Anchor[], iso: string): number {
  const t = time(iso);
  const first = anchors[0];
  const last = anchors.at(-1);
  if (!first || !last) return 0;
  if (t <= time(first[0])) return first[1];
  if (t >= time(last[0])) return last[1];
  const at = anchors.findIndex(([date]) => time(date) >= t);
  const [fromDate, fromValue] = anchors[at - 1] ?? first;
  const [toDate, toValue] = anchors[at] ?? last;
  const share = (t - time(fromDate)) / (time(toDate) - time(fromDate));
  return fromValue + (toValue - fromValue) * share;
}

/**
 * Um balanço fixo para a curva não ser uma poligonal reta. Some até 2 dias
 * de cada âncora (o pico, o fundo e a volta ficam exatos) e cresce até o
 * máximo 4 dias depois.
 */
function wobble(anchors: readonly Anchor[], iso: string, i: number, amplitude: number): number {
  const nearest = Math.min(...anchors.map(([date]) => Math.abs(time(date) - time(iso)) / DAY_MS));
  return Math.sin(i * 1.7) * Math.cos(i * 0.37) * amplitude * Math.min(1, Math.max(0, nearest - 2) / 4);
}

const round3 = (n: number) => Math.round(n * 1000) / 1000;

/** A queda da carteira: pico em 04/03, fundo de −6,85% em 08/04, volta em 21/05, novo pico em 12/10 e −2,1% hoje. */
const OWN_DRAWDOWN: readonly Anchor[] = [
  ["2025-11-26", 0],
  ["2026-01-15", 0],
  ["2026-02-10", -2.4],
  ["2026-03-04", 0],
  ["2026-04-08", -6.85],
  ["2026-05-21", 0],
  ["2026-07-06", 0],
  ["2026-08-05", -3.1],
  ["2026-09-10", -0.8],
  ["2026-10-12", 0],
  ["2026-11-26", -2.1],
];

/** A do Ibovespa: mesmo pico, queda de −12,4% que ainda não voltou, −8,4% hoje. */
const INDEX_DRAWDOWN: readonly Anchor[] = [
  ["2025-11-26", 0],
  ["2026-03-04", 0],
  ["2026-04-08", -12.4],
  ["2026-06-10", -9],
  ["2026-09-01", -7],
  ["2026-11-26", -8.4],
];

/** A volatilidade de 63 pregões: a da carteira cai de 11,2% (há 6 meses) para 8,0%; a do Ibovespa fica perto de 17%. */
const OWN_VOLATILITY: readonly Anchor[] = [
  ["2026-02-25", 10.8],
  ["2026-05-26", 11.2],
  ["2026-08-14", 9.6],
  ["2026-11-26", 8],
];
const INDEX_VOLATILITY: readonly Anchor[] = [
  ["2026-02-25", 16],
  ["2026-05-26", 19.5],
  ["2026-08-14", 18.2],
  ["2026-11-26", 16.8],
];

/**
 * A queda desde o pico de cada pregão da janela (`drawdown_series`): nunca
 * acima de zero, com o pico, o fundo e a volta exatos nas âncoras.
 */
export function sampleDrawdownSeries(window: RiskWindow): CurvePoint[] {
  return weekdays(FROM[window], "2026-11-26").map((date, i) => {
    const wobbled = (anchors: readonly Anchor[]) =>
      round3(Math.min(0, between(anchors, date) + wobble(anchors, date, i, 0.15)));
    return { date, portfolio: wobbled(OWN_DRAWDOWN), benchmark: wobbled(INDEX_DRAWDOWN) };
  });
}

/** A volatilidade móvel (`rolling_volatility`): só depois de 63 pregões na janela, como o servidor. */
export function sampleRollingVolatility(window: RiskWindow, days = 63): CurvePoint[] {
  return weekdays(FROM[window], "2026-11-26")
    .map((date, i) => ({ date, i }))
    .filter(({ i }) => i >= days)
    .map(({ date, i }) => ({
      date,
      portfolio: round3(between(OWN_VOLATILITY, date) + wobble(OWN_VOLATILITY, date, i, 0.35)),
      benchmark: round3(between(INDEX_VOLATILITY, date) + wobble(INDEX_VOLATILITY, date, i, 0.5)),
    }));
}

/** O nome do ativo na matriz de exemplo, para os pares opostos. */
const NAMES: Record<string, string> = {
  "a-itsa": "ITSA4",
  "a-hglg": "HGLG11",
  "a-knri": "KNRI11",
  "a-btlg": "BTLG11",
  "a-trxf": "TRXF11",
  "a-mxrf": "MXRF11",
  "a-btc": "BTC",
};

/**
 * A diversificação de um `Risk` de exemplo: a média simples dos pares da
 * matriz e os 5 de menor correlação, a mesma conta do servidor. As janelas
 * mais longas andam um pouco mais separadas (a média cai com o tempo) e, nas
 * mais curtas, entram menos ativos.
 */
export function sampleDiversification(risk: Risk = sampleRisk()): Diversification {
  const { asset_ids: ids, values } = risk.correlation;
  const label = (id: string) => risk.assets.find((a) => a.asset_id === id)?.label ?? NAMES[id] ?? id;
  const pairs = values.flatMap((row, r) =>
    row.flatMap((value, c) => (c > r && value !== null ? [{ r, c, value }] : [])),
  );
  const mean = pairs.reduce((sum, p) => sum + p.value, 0) / Math.max(pairs.length, 1);
  const lowest = [...pairs]
    .sort((x, y) => x.value - y.value || x.r - y.r || x.c - y.c)
    .slice(0, 5)
    .map(({ r, c, value }) => ({
      a: ids[r] ?? "",
      b: ids[c] ?? "",
      a_label: label(ids[r] ?? ""),
      b_label: label(ids[c] ?? ""),
      value,
      days: 249,
    }));
  const slope: Record<RiskWindow, number> = { "6m": 0.05, "12m": 0, "24m": -0.03, "36m": -0.05, "60m": -0.06 };
  return {
    to: "2026-11-26",
    min_common: 60,
    rebuilding_since: null,
    windows: WINDOWS.map((window) => ({
      window,
      assets: ids.length,
      pairs: pairs.length,
      average: round2(mean + slope[window]),
      lowest_pairs: lowest,
    })),
  };
}

export const riskHandlers = [
  http.get("/api/v1/risk", ({ request }) => {
    const asked = new URL(request.url).searchParams.get("window") ?? "12m";
    const window = WINDOWS.find((w) => w === asked);
    if (!window) {
      return HttpResponse.json(
        {
          type: "urn:prumo:error:validation_failed",
          title: "Dados inválidos",
          status: 422,
          code: "validation_failed",
          detail: "A janela precisa ser 6m, 12m, 24m, 36m ou 60m.",
        },
        { status: 422, headers: { "Content-Type": "application/problem+json" } },
      );
    }
    return HttpResponse.json(sampleRisk(window));
  }),
  http.get("/api/v1/risk/diversification", () => HttpResponse.json(sampleDiversification())),
];

type Group = "stock" | "fii" | "bond" | "crypto" | "us";

/** Os 36 ativos fictícios da carteira grande: tickers curtos e nomes longos de título. */
const LARGE: Array<[string, AssetClass, Group]> = [
  ["ITSA4", "br_stocks", "stock"],
  ["WEGE3", "br_stocks", "stock"],
  ["BBAS3", "br_stocks", "stock"],
  ["EGIE3", "br_stocks", "stock"],
  ["TAEE11", "br_stocks", "stock"],
  ["VALE3", "br_stocks", "stock"],
  ["PETR4", "br_stocks", "stock"],
  ["BBSE3", "br_stocks", "stock"],
  ["CPLE6", "br_stocks", "stock"],
  ["KLBN11", "br_stocks", "stock"],
  ["SAPR11", "br_stocks", "stock"],
  ["ABCB4", "br_stocks", "stock"],
  ["KNRI11", "br_reits", "fii"],
  ["HGLG11", "br_reits", "fii"],
  ["BTLG11", "br_reits", "fii"],
  ["TRXF11", "br_reits", "fii"],
  ["MXRF11", "br_reits", "fii"],
  ["XPLG11", "br_reits", "fii"],
  ["VISC11", "br_reits", "fii"],
  ["HGRU11", "br_reits", "fii"],
  ["KNCR11", "br_reits", "fii"],
  ["RBRR11", "br_reits", "fii"],
  ["ALZR11", "br_reits", "fii"],
  ["PVBI11", "br_reits", "fii"],
  ["IVVB11", "intl_stocks", "us"],
  ["AAPL", "intl_stocks", "us"],
  ["MSFT", "intl_stocks", "us"],
  ["O", "us_reits", "us"],
  ["VNQ", "us_reits", "us"],
  ["BTC", "crypto", "crypto"],
  ["ETH", "crypto", "crypto"],
  ["Tesouro Prefixado 2031", "fixed_income", "bond"],
  ["Tesouro IPCA+ 2045", "fixed_income", "bond"],
  ["Tesouro Selic 2029", "fixed_income", "bond"],
  ["CDB Banco Fictício 120% do CDI", "fixed_income", "bond"],
  ["Tesouro IPCA+ com Juros Semestrais 2035", "fixed_income", "bond"],
];

const BASE: Record<Group, Record<Group, number>> = {
  stock: { stock: 0.55, fii: 0.3, bond: 0.15, crypto: 0.12, us: 0.2 },
  fii: { stock: 0.3, fii: 0.6, bond: 0.25, crypto: 0.05, us: 0.08 },
  bond: { stock: 0.15, fii: 0.25, bond: 0.7, crypto: 0, us: -0.05 },
  crypto: { stock: 0.12, fii: 0.05, bond: 0, crypto: 0.8, us: 0.25 },
  us: { stock: 0.2, fii: 0.08, bond: -0.05, crypto: 0.25, us: 0.65 },
};

/** Um número fixo em [−1, 1] por par: a mesma matriz em toda rodada. */
const wiggle = (i: number, j: number) => Math.sin(i * 12.9898 + j * 78.233) * 0.15;
const round2 = (n: number) => Math.round(n * 100) / 100;

/** O peso do ativo `i` na carteira grande: o CDB (34) e o título (35) pesam mais. */
function largeWeight(i: number): number {
  if (i === 34) return 12;
  if (i === 35) return 6;
  return 1 + ((i * 7) % 5) * 0.6;
}

/** Quanto o tipo pesa no risco além do peso na carteira: título pouco, cripto muito. */
function riskFactor(group: Group): number {
  if (group === "bond") return 0.2;
  return group === "crypto" ? 3 : 1;
}

/** A volatilidade fictícia do ativo `i`, na faixa do tipo dele. */
function largeVolatility(group: Group, i: number): number {
  switch (group) {
    case "crypto":
      return 52 + i;
    case "bond":
      return 4 + i / 10;
    case "fii":
      return 10 + (i % 6);
    default:
      return 18 + (i % 9);
  }
}

/**
 * Uma carteira FICTÍCIA grande (36 ativos) para medir o desenho com muitos
 * ativos: a demonstração usa esta. O CDB não tem série; o título com juros
 * semestrais paga no caminho; o resto entra na correlação.
 */
export function largeRisk(window: RiskWindow = "12m"): Risk {
  const base = sampleRisk(window);
  const total = LARGE.reduce((sum, _, i) => sum + largeWeight(i), 0);
  const shares = LARGE.map(([, , group], i) => (i < 34 ? largeWeight(i) * riskFactor(group) : 0));
  const shareTotal = shares.reduce((a, b) => a + b, 0);
  const assets: AssetRisk[] = LARGE.map(([label, assetClass, group], i) => {
    const id = `l-${i}`;
    const weight = round2((largeWeight(i) / total) * 100);
    if (i === 34) return asset(id, label, assetClass, weight, { status: "no_series", metrics: null, risk_share_percent: null });
    if (i === 35) return asset(id, label, assetClass, weight, { status: "pays_along_the_way", metrics: null, risk_share_percent: null });
    const volatility = largeVolatility(group, i);
    const ret = round2(((i * 37) % 41) - 12 + (group === "crypto" ? 15 : 0));
    return {
      ...asset(id, label, assetClass, weight, {
        status: "ok",
        metrics: metrics(window, volatility, ret, -round2(volatility * 0.6), i % 3 === 0 ? null : "2026-05-21"),
        risk_share_percent: round2(((shares[i] ?? 0) / shareTotal) * 100),
      }),
      in_correlation: true,
    };
  });
  const inMatrix = assets.filter((a) => a.in_correlation);
  const index = inMatrix.map((a) => LARGE.findIndex((_, i) => `l-${i}` === a.asset_id));
  const values = index.map((i, r) =>
    index.map((j, c) => {
      if (r === c) return 1;
      const [a, b] = r < c ? [i, j] : [j, i];
      const gi = LARGE[a]?.[2] ?? "stock";
      const gj = LARGE[b]?.[2] ?? "stock";
      return round2(Math.max(-1, Math.min(1, BASE[gi][gj] + wiggle(a, b))));
    }),
  );
  const pairs = values
    .flatMap((row, r) => row.map((value, c) => ({ r, c, value })).filter((cell) => cell.c > cell.r))
    .sort((x, y) => y.value - x.value || x.r - y.r || x.c - y.c)
    .slice(0, 5)
    .map(({ r, c, value }) => ({ a: inMatrix[r]?.asset_id ?? "", b: inMatrix[c]?.asset_id ?? "", value, days: DAYS[window] }));
  return {
    ...base,
    assets: [...assets].sort((a, b) => b.weight_percent - a.weight_percent),
    model: { volatility_percent: 9.84, days: DAYS[window], covered_weight_percent: round2(100 - (assets[34]?.weight_percent ?? 0) - (assets[35]?.weight_percent ?? 0)) },
    correlation: { asset_ids: inMatrix.map((a) => a.asset_id), values, top_pairs: pairs },
  };
}
