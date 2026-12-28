import { http, HttpResponse, type HttpHandler } from "msw";
import type { StrategyChoice } from "../api/strategyTypes";
import type {
  BenchmarkCode,
  ClassesPerformance,
  NetWorth,
  Performance,
  PerformancePeriod,
  PerformanceYear,
  YearIndex,
} from "../api/performanceTypes";
import type { Plan } from "../api/types";
import { sampleAlerts } from "../test/alertsHandlers";
import { serverPlan } from "../test/basketWire";
import { autoAnswer, roeChange, roeEvidence } from "../test/autoAnswersFixtures";
import { samplePlan, type StoredAsset } from "../test/fixtures";
import type { AssetFundamentals } from "../api/fundamentalsTypes";
import { sampleFundMarket, samplePeriod, sampleRates } from "../test/fundamentalsHandlers";
import { cashRoute } from "../test/cashHandlers";
import { incomeListResponse, sampleCash } from "../test/incomeHandlers";
import { demoAgendaHandlers } from "./demoAgenda";
import { demoAttribution } from "./demoAttribution";
import { demoFundPropertiesHandlers } from "./demoFundProperties";
import { demoFundamentalsHistoryHandlers } from "./demoFundamentalsHistory";
import { demoImportB3Handlers } from "./demoImportB3Design";
import { demoReturnHandlers, demoSymbolFundamentals } from "./demoMarket";
import { demoMovementHandlers } from "./demoMovement";
import { demoNewsHandlers } from "./demoNews";
import { demoSealHandlers } from "./demoSeal";
import { demoUsHandlers } from "./demoUsFundamentals";
import { demoStudyListHandlers } from "./demoStudyList";
import { demoBenchmarkHandlers, withBenchmarkEffects } from "./demoBenchmarks";
import { demoNeedHandler, demoObjectivesHandler } from "./demoObjectivesDesign";
import { demoPathPlans, demoPlanWithStrategy, demoStrategiesHandlers } from "./demoStrategies";
import type { PathsBody } from "../test/strategyPlan";
import { demoResults } from "../test/resultsHandlers";
import { demoGoalHandlers } from "./demoGoals";
import { demoHomeHandlers } from "./demoHome";
import { demoIncomeLedger, demoIncomeSummary } from "./demoIncome";
import { demoIncomeHistoryHandlers } from "./demoIncomeHistory";
import { demoTypicalMonthsHandlers } from "./demoTypicalMonths";
import { sampleImpact } from "../test/objectivesHandlers";
import { sampleProjectionHandler } from "../test/projectionHandlers";
import { largeRisk, sampleDiversification } from "../test/riskHandlers";
import type { RiskWindow } from "../api/riskTypes";

/*
 * O que o modo de demonstração serve por cima do banco falso dos testes
 * (`test/handlers.ts`): as telas que, nos testes, começam vazias (Renda,
 * Desempenho, Alertas, objetivos) aparecem preenchidas, para medir e olhar o
 * desenho com a página cheia. Tudo FICTÍCIO, como os fixtures.
 */

/** O "hoje" dos fixtures. */
const TODAY = new Date("2026-11-25T12:00:00Z");
const DAY_MS = 86_400_000;

const iso = (date: Date) => date.toISOString().slice(0, 10);

/** O primeiro dia do período. */
function periodStart(period: PerformancePeriod): Date {
  switch (period) {
    case "month":
      return new Date(TODAY.getTime() - 30 * DAY_MS);
    case "ytd":
      return new Date("2026-01-01T12:00:00Z");
    case "12m":
      return new Date(TODAY.getTime() - 365 * DAY_MS);
    default:
      // 2 e 5 anos passam do começo da série (2024-11-25): a janela começa nela.
      return new Date("2024-11-25T12:00:00Z");
  }
}

/** Os dias do período, do mais velho para hoje (a série começa em 2024-11-25). */
function periodDays(period: PerformancePeriod): string[] {
  const from = periodStart(period);
  const days: string[] = [];
  for (let t = from.getTime(); t <= TODAY.getTime(); t += DAY_MS) days.push(iso(new Date(t)));
  return days;
}

/** Uma curva suave e determinística: tendência + ondas, sem aleatório. */
const wave = (i: number, drift: number, amp: number, freq: number) =>
  Math.round((drift * i + amp * Math.sin(i / freq) + (amp / 3) * Math.sin(i / (freq / 3.7))) * 100) / 100;

function demoNetWorth(period: PerformancePeriod): NetWorth {
  const days = periodDays(period);
  const points = days.map((date, i) => {
    // Um aporte por mês e, num mês, um resgate maior que ele (o mês a mês mostra o aporte negativo).
    const invested = 90_000 + Math.floor(i / 30) * 1_500 - (i >= days.length - 100 ? 4_000 : 0);
    const market = Math.round((invested * (1 + wave(i, 0.0002, 0.02, 40))) * 100) / 100;
    return {
      date,
      market_value: market,
      invested,
      gain: Math.round((market - invested) * 100) / 100,
      income: Math.round(i * 4.2 * 100) / 100,
      partial: i === days.length - 1,
    };
  });
  const first = points[0];
  const last = points.at(-1);
  const fromZero = !first || first.date === "2024-11-25";
  const round = (value: number) => Math.round(value * 100) / 100;
  const summary =
    first && last
      ? {
          from: fromZero ? null : first.date,
          to: last.date,
          start_value: fromZero ? 0 : first.market_value,
          contributions: round(last.invested - (fromZero ? 0 : first.invested)),
          market: round(last.gain - (fromZero ? 0 : first.gain)),
          income: round(last.income - (fromZero ? 0 : first.income)),
          end_value: last.market_value,
          invested: last.invested,
          gain: last.gain,
          income_total: last.income,
        }
      : null;
  return { period, starts_on: "2024-11-25", rebuilding_since: null, points, summary };
}

/** Um índice da tabela ano a ano, a partir dos meses (fictícios); o acumulado vem desde o começo da série. */
function demoYearIndex(months: Array<number | null>, asOf: string, before: number | null): YearIndex {
  let factor = 1 + (before ?? 0) / 100;
  const accumulated = months.map((m) => {
    if (m === null) return null;
    factor *= 1 + m / 100;
    return Math.round((factor - 1) * 10_000) / 100;
  });
  const total = months.reduce<number>((acc, m) => (m === null ? acc : acc * (1 + m / 100)), 1);
  return {
    months,
    accumulated,
    return_percent: Math.round((total - 1) * 10_000) / 100,
    accumulated_percent: accumulated.findLast((a) => a !== null) ?? null,
    as_of: asOf,
  };
}

/**
 * Até quando vai o índice no ano: o ano fechado, até o fim dele. No ano
 * corrente, o IPCA de um mês sai no mês seguinte; os outros, no dia útil seguinte.
 */
function indexAsOf(year: number, code: string, yearEnd: string): string {
  if (year !== 2026) return yearEnd;
  return code === "ipca" ? "2026-10-31" : "2026-11-24";
}

/** Um ano fictício: os meses da carteira, o acumulado e os índices nas mesmas janelas. */
function demoYear(
  year: number,
  months: Array<number | null>,
  cdi: number | null,
  indexes: Partial<Record<BenchmarkCode, Array<number | null>>>,
  previous: PerformanceYear | null,
): PerformanceYear {
  const before = previous?.accumulated_percent ?? 0;
  let factor = 1 + before / 100;
  const accumulated = months.map((m) => {
    if (m === null) return null;
    factor *= 1 + m / 100;
    return Math.round((factor - 1) * 10_000) / 100;
  });
  const total = months.reduce<number>((acc, m) => (m === null ? acc : acc * (1 + m / 100)), 1);
  const asOf = `${year}-12-31`;
  return {
    year,
    months,
    return_percent: Math.round((total - 1) * 10_000) / 100,
    cdi_percent: cdi,
    accumulated,
    accumulated_percent: accumulated.findLast((a) => a !== null) ?? 0,
    benchmarks: Object.fromEntries(
      Object.entries(indexes).map(([code, values]) => [
        code,
        demoYearIndex(
          values,
          indexAsOf(year, code, asOf),
          previous?.benchmarks[code as BenchmarkCode]?.accumulated_percent ?? null,
        ),
      ]),
    ),
  };
}

function demoPerformance(period: PerformancePeriod): Performance {
  const days = periodDays(period);
  const points = days.map((date, i) => ({
    date,
    portfolio: wave(i, 0.035, 2.2, 40),
    benchmarks: {
      cdi: Math.round(i * 0.04 * 100) / 100,
      ipca: Math.round(i * 0.013 * 100) / 100,
      ibov: wave(i, 0.03, 4, 28),
      ifix: wave(i, 0.022, 2.6, 34),
    },
  }));
  const last = points.at(-1);
  const portfolio = last?.portfolio ?? 0;
  const cdi = last?.benchmarks.cdi ?? 0;
  const n = null;
  const y2024 = demoYear(2024, [n, n, n, n, n, n, n, n, n, n, 0.4, 0.6], null, {
    cdi: [n, n, n, n, n, n, n, n, n, n, 0.2, 0.93],
    ipca: [n, n, n, n, n, n, n, n, n, n, 0.12, 0.52],
    ibov: [n, n, n, n, n, n, n, n, n, n, -1.1, -4.3],
    ifix: [n, n, n, n, n, n, n, n, n, n, -0.4, -0.7],
  }, null);
  // Meses que ora passam, ora ficam abaixo do CDI: as janelas de 12 meses móveis cruzam o zero.
  const y2025 = demoYear(2025, [1.8, 0.5, -0.9, 2.6, 1.4, 0.9, -0.3, 2.2, 1.6, 0.2, 2.4, 1.9], 12.8, {
    cdi: [1.01, 0.99, 0.96, 1.06, 1.14, 1.1, 1.28, 1.16, 1.22, 1.28, 1.05, 1.22],
    ipca: [0.16, 1.31, 0.56, 0.43, 0.26, 0.24, 0.26, -0.11, 0.48, 0.09, 0.18, 0.33],
    ibov: [4.86, -2.64, 6.08, 3.69, 1.45, 1.33, -4.17, 6.28, 3.4, 2.26, 6.37, 1.29],
    ifix: [-3.07, 3.34, 6.14, 3.01, 1.44, 0.63, -1.36, 1.15, 3.25, 0.12, 1.86, 1.8],
  }, y2024);
  const y2026 = demoYear(2026, [2.2, -0.4, 1.9, 1.4, -1.1, 1.6, 2.8, 0.3, -0.2, 2.1, 0.7, n], 12.1, {
    cdi: [1.16, 0.99, 1.08, 1.05, 1.12, 1.09, 1.18, 1.1, 1.06, 1.14, 0.95, n],
    ipca: [0.33, 0.7, 0.41, 0.38, 0.29, 0.21, 0.19, 0.1, 0.25, 0.3, n, n],
    ibov: [1.4, 1.7, -0.8, 2.2, -1.5, 0.9, 2.4, -0.6, 1.1, 0.4, -2.7, n],
    ifix: [1.1, 0.5, 0.9, -0.4, 0.6, 1.3, -0.9, 0.2, 0.8, 0.5, -1.9, n],
  }, y2025);
  const years: PerformanceYear[] = [y2024, y2025, y2026];
  const versus = (from: string, full: boolean) => ({
    from,
    to: iso(TODAY),
    return_percent: portfolio,
    cdi_percent: cdi,
    cdi_as_of: iso(TODAY),
    // Diferença composta, a mesma conta do servidor (docs/desempenho.md).
    excess_over_cdi: Math.round(((1 + portfolio / 100) / (1 + cdi / 100) - 1) * 10000) / 100,
    percent_of_cdi: cdi > 0 ? Math.round((portfolio / cdi) * 100) : null,
    full_window: full,
  });
  return {
    period,
    starts_on: "2024-11-25",
    rebuilding_since: null,
    window: { from: days[0] ?? iso(TODAY), to: iso(TODAY) },
    return_percent: portfolio,
    benchmarks: [
      { code: "cdi", label: "CDI", return_percent: cdi, as_of: iso(TODAY) },
      { code: "ipca", label: "IPCA", return_percent: last?.benchmarks.ipca ?? null, as_of: "2026-10-31" },
      { code: "ibov", label: "Ibovespa", return_percent: last?.benchmarks.ibov ?? null, as_of: "2026-11-24" },
      { code: "ifix", label: "IFIX", return_percent: last?.benchmarks.ifix ?? null, as_of: "2026-11-24" },
    ],
    points,
    summary: { twelve_months: versus("2025-11-25", true), since_start: versus("2024-11-25", true) },
    years,
    months_summary: {
      best: { year: 2026, month: 7, return_percent: 2.8 },
      worst: { year: 2026, month: 5, return_percent: -1.1 },
      positive: 20,
      negative: 5,
      flat: 0,
      versus: [
        { code: "cdi", label: "CDI", above: 14, compared: 25 },
        { code: "ipca", label: "IPCA", above: 18, compared: 24 },
        { code: "ibov", label: "Ibovespa", above: 13, compared: 25 },
        { code: "ifix", label: "IFIX", above: 17, compared: 25 },
      ],
    },
  };
}

/** Por classe, fictício: peso no fim do período e a rentabilidade de cada classe. */
function demoClasses(period: PerformancePeriod): ClassesPerformance {
  const days = periodDays(period);
  const from = days[0] ?? iso(TODAY);
  const to = iso(TODAY);
  const scale = Math.max(days.length / 365, 0.08);
  const r = (annual: number) => Math.round(annual * scale * 100) / 100;
  return {
    period,
    rebuilding_since: null,
    window: { from, to },
    classes: [
      {
        asset_class: "br_stocks",
        market_value: 41_250.4,
        weight_percent: 41.2,
        return_percent: r(9.8),
        from,
        to,
        full_window: true,
        benchmark: { code: "ibov", label: "Ibovespa", return_percent: r(7.4), as_of: "2026-11-24" },
      },
      {
        asset_class: "br_reits",
        market_value: 27_310.15,
        weight_percent: 27.3,
        return_percent: r(11.6),
        from,
        to,
        full_window: true,
        benchmark: { code: "ifix", label: "IFIX", return_percent: r(8.1), as_of: "2026-11-24" },
      },
      {
        asset_class: "intl_stocks",
        market_value: 12_080,
        weight_percent: 12.1,
        return_percent: r(14.2),
        from,
        to,
        full_window: true,
        benchmark: { code: "sp500_brl", label: "S&P 500 em reais", return_percent: r(16.8), as_of: "2026-11-24" },
      },
      {
        asset_class: "crypto",
        market_value: 4_120.7,
        weight_percent: 4.1,
        return_percent: r(-6.3),
        from: days[Math.floor(days.length / 3)] ?? from,
        to,
        full_window: false,
        benchmark: { code: "btc_brl", label: "Bitcoin em reais", return_percent: r(-9.1), as_of: "2026-11-24" },
      },
      {
        asset_class: "fixed_income",
        market_value: 15_300,
        weight_percent: 15.3,
        return_percent: r(12.4),
        from,
        to,
        full_window: true,
        benchmark: { code: "cdi", label: "CDI", return_percent: r(12.9), as_of: to },
      },
    ],
  };
}

/**
 * Dois FIIs FICTÍCIOS que só a demonstração tem (tickers inventados), para a
 * Análise mostrar um FII de cada tipo: um híbrido e um fundo de fundos. As
 * referências deles estão em `test/referencesFixtures.ts`.
 */
export function demoExtraAssets(): StoredAsset[] {
  const fund = (id: string, symbol: string, name: string, quantity: number, price: number, sector: string): StoredAsset => ({
    id,
    asset_class: "br_reits",
    symbol,
    display_name: name,
    quantity,
    quote_price: price,
    manual_price: null,
    currency: "BRL",
    score_override: 6,
    answers: {},
    sector,
  });
  const etf = (id: string, symbol: string, name: string, assetClass: StoredAsset["asset_class"], quantity: number, price: number) => ({
    id,
    asset_class: assetClass,
    symbol,
    display_name: name,
    quantity,
    quote_price: price,
    manual_price: null,
    currency: "BRL",
    score_override: null,
    answers: {},
    listed_on_b3: true,
  });
  return [
    fund("a-hibr", "HIBR11", "Híbrido Fictício FII", 10, 88, "Híbrido"),
    fund("a-foff", "FOFF11", "Fundo de Fundos Fictício FII", 12, 70.5, "Fundo de fundos"),
    // ETFs FICTÍCIOS (o questionário de ETF): um respondido no de empresas
    // (congelado, com o aviso da troca), um de índice de fora na B3 (núcleo,
    // bloco amplo e o complemento internacional) e um de cripto com nota na mão.
    {
      ...etf("a-ficb", "FICB11", "Fictício Ibovespa Fundo de Índice", "br_stocks", 40, 128.4),
      answers: { s1: true, s3: false },
      etf: {
        venue: "b3",
        evidence: "b3_list",
        fund_name: "FICTICIO IBOVESPA FUNDO DE INDICE",
        suggested: "etf_broad",
        lending: { share: 0.042, reference: "2026-10-31" },
      },
    },
    {
      ...etf("a-ficu", "FICU11", "Fictício S&P 500 Fundo de Índice", "intl_stocks", 12, 362.1),
      answers: { e1: true, e6: true, ea1: true },
      etf: {
        venue: "b3",
        evidence: "b3_list",
        fund_name: "FICTICIO S&P 500 FUNDO DE INDICE",
        suggested: "etf_broad",
        lending: { share: 0, reference: "2026-10-31" },
      },
    },
    {
      ...etf("a-hash", "HASH11", "Hashdex Nasdaq Crypto Index Fundo de Índice", "crypto", 30, 60),
      score_override: 6,
      etf: { venue: "b3", evidence: "tax_instrument", suggested: "etf_crypto" },
    },
  ];
}

/**
 * As respostas automáticas da demonstração (FICTÍCIAS): em ITSA4 o dado
 * concorda com a resposta dela, responde uma em branco (que mudou há pouco:
 * o aviso da Carteira) e não se aplica à terceira; em MXRF11 o P/VP diverge.
 */
export function seedDemoAutoAnswers(assets: StoredAsset[]): void {
  const itsa = assets.find((a) => a.id === "a-itsa");
  if (itsa) {
    itsa.auto_answers = {
      s1: autoAnswer("profit_4_of_5_years", true, {
        source: "cvm_annual",
        period: { from: "2021", to: "2025" },
        facts: [
          ...[2021, 2022, 2023, 2024, 2025].map((year, i) => ({
            label: String(year),
            value: String([12_100_000_000, 13_400_000_000, 14_800_000_000, 13_900_000_000, 15_200_000_000][i]),
            unit: "brl" as const,
            key: false,
          })),
          { label: "anos com lucro (de 5)", value: "5", unit: "count", key: true },
        ],
        reason: null,
      }),
      s2: autoAnswer("roe_average_5y_above_10", false, roeEvidence([0.1, 0.12, 0.1, 0.11, 0.05], 0.096)),
      s3: autoAnswer("net_debt_ebitda_below_2", null, {
        source: "cvm_annual",
        period: { from: "2025", to: "2025" },
        facts: [],
        reason: "not_applicable",
      }),
    };
    // s2 em branco: a automática conta, e mudou há três dias (o aviso da Carteira).
    itsa.answers = { s1: true };
    itsa.auto_changes = [roeChange("s2", new Date(Date.now() - 3 * 24 * 60 * 60 * 1000).toISOString())];
  }
  // ETF de índice de fora (alimentador do S&P 500): taxa pela despesa contábil,
  // distância pelo preço contra o S&P 500 em reais, patrimônio e idade pela
  // CVM, volume pela COTAHIST; a carteira é de cotas do fundo de fora, então as
  // perguntas da cesta ficam sem resposta com o motivo. Números fictícios.
  const ficu = assets.find((a) => a.id === "a-ficu");
  if (ficu) {
    const median = (value: string, unit: "percent" | "brl" | "years", sample: number) => ({
      label: `mediana dos ETFs da B3 (${sample} ETFs)`,
      value,
      unit,
      key: false,
    });
    const feeder = (rule: string) =>
      autoAnswer(rule, null, {
        source: "cvm_portfolio",
        period: { from: "2026-10-31", to: "2026-10-31" },
        facts: [{ label: "em cotas de outro fundo", value: "0.994", unit: "percent", key: true }],
        reason: "feeder_fund",
      });
    ficu.auto_answers = {
      e1: autoAnswer("etf_fee_max", true, {
        source: "cvm_expense_estimate",
        period: { from: "2025-01-01", to: "2025-12-31" },
        facts: [
          { label: "taxa estimada ao ano", value: "0.0021", unit: "percent", key: true },
          { label: "despesa de taxa de administração", value: "8925000", unit: "brl", key: false },
          { label: "patrimônio médio", value: "4250000000", unit: "brl", key: false },
          { label: "meses", value: "12", unit: "count", key: false },
          { label: "conta", value: "COFI 8.1.7.81 no último exercício completo", unit: "text", key: false },
          { label: "onde confirmar", value: "regulamento ou site do fundo (o regulamento está no Fundos.NET da CVM e da B3)", unit: "text", key: false },
          { label: "atenção", value: "a carteira está em cotas de outro fundo: a taxa do fundo de fora não está somada aqui; o custo somado é a pergunta do custo em cascata (X1)", unit: "text", key: false },
          median("0.00295", "percent", 109),
        ],
        reason: null,
      }),
      e2: autoAnswer("etf_tracking_12m", true, {
        source: "b3_price_tracking",
        period: { from: "2025-11-28", to: "2026-11-27" },
        facts: [
          { label: "diferença para o índice (pelo preço de fechamento)", value: "-0.0031", unit: "percent", key: true },
          { label: "retorno do ETF pelo preço de fechamento", value: "0.1412", unit: "percent", key: false },
          { label: "retorno do índice (S&P 500 total return em reais)", value: "0.1443", unit: "percent", key: false },
          median("-0.00462", "percent", 24),
        ],
        reason: null,
      }),
      e3: autoAnswer("etf_net_assets_min", true, {
        source: "cvm_fund_registry",
        period: { from: "2026-11-27", to: "2026-11-27" },
        facts: [{ label: "patrimônio", value: "4380000000", unit: "brl", key: true }, median("65000000", "brl", 236)],
        reason: null,
      }),
      e4: autoAnswer("etf_age_min", true, {
        source: "cvm_fund_registry",
        period: null,
        facts: [
          { label: "constituição do fundo", value: "2014-09-15", unit: "date", key: false },
          { label: "anos desde a constituição", value: "12", unit: "years", key: true },
          median("1.5", "years", 244),
        ],
        reason: null,
      }),
      e5: autoAnswer("etf_volume_30d_min", true, {
        source: "b3_trading",
        period: { from: "2026-10-13", to: "2026-11-24" },
        facts: [
          { label: "volume médio diário (30 pregões)", value: "152400000", unit: "brl", key: true },
          { label: "limiar", value: "1000000", unit: "brl", key: false },
        ],
        reason: null,
      }),
      ea1: feeder("etf_holdings_min"),
      ea2: feeder("etf_top_weight_max"),
      ea3: feeder("etf_top10_max"),
    };
  }
  const mxrf = assets.find((a) => a.id === "a-mxrf");
  if (mxrf) {
    mxrf.auto_answers = {
      r6: autoAnswer("price_to_book_below_1", true, {
        source: "cvm_fund_monthly",
        period: { from: "2026-11-24", to: "2026-11-24" },
        facts: [
          { label: "P/VP", value: "0.9712", unit: "multiple", key: true },
          { label: "fechamento", value: "8.37", unit: "brl", key: false },
          { label: "valor patrimonial por cota", value: "8.62", unit: "brl", key: false },
          { label: "informe mensal de", value: "2026-10-31", unit: "date", key: false },
        ],
        reason: null,
      }),
    };
  }
}

/** O plano dos testes com o que o desenho tem de mais longo: renda, referências de preço e os avisos de teto. */
function demoPlan(amount: number): Plan {
  const plan = samplePlan(amount);
  // ITSA4: Bazin e Graham; BTLG11: VP e Rendimento; TRXF11 (sem tipo): só o VP.
  const references: Plan["items"][number]["price_references"][] = [
    [
      { method: "bazin", value: 12.5 },
      { method: "graham", value: 9.5 },
    ],
    [
      { method: "nav", value: 99.1 },
      { method: "fund_yield", value: 99.79 },
    ],
    [{ method: "nav", value: 110.2 }],
    null,
  ];
  const income = [19.44, 6.3, 8.1, null];
  plan.items = plan.items.map((item, index) => ({
    ...item,
    price_references: references[index] ?? null,
    estimated_monthly_income: income[index] ?? null,
  }));
  // Um aviso que abre a folha do ativo (o checklist), como na vida real.
  plan.notices = [
    ...plan.notices,
    { code: "asset_above_ceiling", asset_id: "a-hglg", symbol: "HGLG11", unit_price: 140.8, max_price: 130, method: "manual" },
    { code: "asset_ceiling_unavailable", asset_id: "a-mxrf", symbol: "MXRF11", method: "fund_yield", reason: "no_dividends" },
  ];
  plan.income = { available: true, missing: [], added_monthly: 33.84, before_monthly: 410.5, after_monthly: 444.34 };
  return plan;
}

/** A holding da carteira fictícia nos fundamentos: margem e dívida sobre EBITDA "não se aplicam". */
function demoFundamentals(): AssetFundamentals[] {
  const holding = { value: null, gap: "holding" as const };
  return [
    {
      asset_id: "a-itsa",
      symbol: "ITSA4",
      kind: "company",
      fund: null,
      reason: null,
      company: {
        cvm_code: 99922,
        name: "HOLDING FICTICIA S.A.",
        template: "commercial",
        holding: true,
        judicial_recovery: false,
        issuer_status: "FASE OPERACIONAL",
        registration_status: "ATIVO",
        latest_filing: { kind: "quarterly", reference_date: "2026-09-30", version: 1, scope: "consolidated", column: "current" },
        synced_at: "2026-11-26T15:00:00Z",
        trailing: samplePeriod({ net_margin: holding, ebitda_margin: holding, net_debt_to_ebitda: holding }),
        years: [2021, 2022, 2023, 2024, 2025].map((year) => ({
          year,
          figures: samplePeriod({ period_end: `${year}-12-31`, net_margin: holding, ebitda_margin: holding, net_debt_to_ebitda: holding }),
        })),
        profitable_years: { positive: 5, known: 5, window: 5, gap: null },
        positive_operating_cash_years: { positive: 5, known: 5, window: 5, gap: null },
        revenue_cagr: holding,
        earnings_cagr: { value: 0.08, gap: null },
        shares: 1_000_000_000,
        earnings_per_share: { value: 1.4, gap: null },
        book_value_per_share: { value: 9.8, gap: null },
      },
    },
    {
      asset_id: "a-knri",
      symbol: "KNRI11",
      kind: "fund",
      company: null,
      reason: null,
      fund: {
        cnpj: "00.000.000/0001-91",
        name: "FUNDO FICTICIO FII",
        reference_date: "2026-10-01",
        net_assets: { value: 984_000_000, gap: null },
        shares: { value: 10_000_000, gap: null },
        nav_per_share: { value: 98.4, gap: null },
        price: 142,
        price_to_book: { value: 1.44, gap: null },
        vacancy: { value: 0.032, gap: null },
        vacancy_reference_date: "2026-09-30",
        vacancy_skipped: null,
        total_assets: { value: 1_051_000_000, gap: null },
        cash_share: { value: 0.064, gap: null },
        market: sampleFundMarket(),
        synced_at: "2026-11-26T15:00:00Z",
      },
    },
  ];
}

const asPeriod = (request: Request): PerformancePeriod =>
  (new URL(request.url).searchParams.get("period") as PerformancePeriod | null) ?? "12m";

export const demoHandlers: HttpHandler[] = [
  // Antes de todos: os estados do quadro da meta e os do Início pedidos no endereço.
  ...demoGoalHandlers,
  ...demoHomeHandlers,
  ...demoAgendaHandlers,
  http.post("/api/v1/plans", async ({ request }) => {
    const { amount, strategy } = (await request.json()) as { amount: number; strategy?: StrategyChoice };
    return HttpResponse.json(serverPlan(withBenchmarkEffects(demoPlanWithStrategy(demoPlan(amount), strategy))));
  }),
  http.post("/api/v1/plans/paths", async ({ request }) => {
    const body = (await request.json()) as PathsBody;
    return HttpResponse.json(demoPathPlans(demoPlan(body.amount), body));
  }),
  http.get("/api/v1/history/net-worth", ({ request }) => HttpResponse.json(demoNetWorth(asPeriod(request)))),
  http.get("/api/v1/performance", ({ request }) => HttpResponse.json(demoPerformance(asPeriod(request)))),
  http.get("/api/v1/performance/classes", ({ request }) => HttpResponse.json(demoClasses(asPeriod(request)))),
  http.get("/api/v1/performance/attribution", ({ request }) => {
    const period = asPeriod(request);
    return HttpResponse.json(demoAttribution(period, demoPerformance(period), demoClasses(period)));
  }),
  // O risco de uma carteira grande (36 ativos): o desenho medido com a matriz cheia.
  http.get("/api/v1/risk", ({ request }) =>
    HttpResponse.json(largeRisk((new URL(request.url).searchParams.get("window") as RiskWindow | null) ?? "12m")),
  ),
  http.get("/api/v1/risk/diversification", () => HttpResponse.json(sampleDiversification(largeRisk()))),
  http.get("/api/v1/income/summary", () => HttpResponse.json(demoIncomeSummary())),
  http.get("/api/v1/income", ({ request }) => incomeListResponse(demoIncomeLedger(), new URL(request.url))),
  ...demoIncomeHistoryHandlers(),
  ...demoTypicalMonthsHandlers(),
  cashRoute(sampleCash),
  http.get("/api/v1/results", () => HttpResponse.json({ assets: demoResults() })),
  http.get("/api/v1/fundamentals", () => HttpResponse.json({ assets: demoFundamentals(), rates: sampleRates() })),
  ...demoUsHandlers,
  ...demoStudyListHandlers,
  ...demoReturnHandlers,
  ...demoMovementHandlers,
  ...demoNewsHandlers,
  ...demoSealHandlers,
  ...demoFundamentalsHistoryHandlers,
  http.get("/api/v1/alerts", () => HttpResponse.json(sampleAlerts())),
  // Antes dos objetivos de sempre: a lista leva o caminho escolhido em Estratégias.
  ...demoStrategiesHandlers,
  ...demoBenchmarkHandlers,
  demoObjectivesHandler,
  demoNeedHandler,
  sampleProjectionHandler,
  http.post("/api/v1/objectives/impact", () => HttpResponse.json({ objectives: [sampleImpact()] })),
  ...demoFundPropertiesHandlers,
  ...demoImportB3Handlers,
  // Mercado: os fundamentos pelo símbolo (a folha e a página de qualquer ativo).
  demoSymbolFundamentals(demoFundamentals),
];
