import { describe, expect, it } from "vitest";
import type { AssetRisk, CurvePoint, DiversificationWindow, Risk, RiskWindow } from "../../api/riskTypes";
import { sampleDiversification, sampleRisk } from "../../test/riskHandlers";
import {
  averageTitle,
  byRiskShare,
  drawdownNow,
  drawdownSummary,
  drawdownTitle,
  oppositeTitle,
  pairsTitle,
  plottedAssets,
  riskAnswer,
  riskReturnTitle,
  sessionsBetween,
  sharesTitle,
  topShares,
  volatilityRelation,
  volatilitySubtitle,
  volatilityTitle,
} from "./riskStory";

/** O risco de exemplo com a volatilidade da carteira e do Ibovespa trocadas. */
function withVolatility(portfolio: number | null, index: number | null): Risk {
  const risk = sampleRisk();
  if (!risk.portfolio || !risk.benchmark) throw new Error("fixture");
  return {
    ...risk,
    portfolio: { ...risk.portfolio, volatility_percent: portfolio },
    benchmark: { ...risk.benchmark, volatility_percent: index },
  };
}

const NO_ADVICE = /compr|vend|oportunidade|hora de|barat|car[oa]\b|arrisc|perigo|segur[oa]/i;

describe("volatilityRelation", () => {
  it("compara pela razão carteira ÷ Ibovespa", () => {
    expect(volatilityRelation(8.4, 17.9)).toBe("menos da metade do");
    expect(volatilityRelation(12, 17.9)).toBe("menos que o");
    expect(volatilityRelation(17, 17.9)).toBe("como o");
    expect(volatilityRelation(19.5, 17.9)).toBe("como o");
    expect(volatilityRelation(30, 17.9)).toBe("mais que o");
    expect(volatilityRelation(41, 17.9)).toBe("2,3 vezes o");
    expect(volatilityRelation(36, 18)).toBe("2 vezes o");
  });

  it("sem referência que oscilou, não compara", () => {
    expect(volatilityRelation(8, 0)).toBeNull();
    expect(volatilityRelation(Number.NaN, 10)).toBeNull();
  });
});

describe("riskReturnTitle", () => {
  it("conta quantos ativos oscilaram mais que a carteira inteira", () => {
    // Os sete ativos com preço da carteira de exemplo oscilam mais que ela (8,4%).
    expect(riskReturnTitle(sampleRisk())).toBe("Os 7 ativos oscilaram mais que a carteira inteira (8,4% ao ano)");
    // Com a carteira em 13%, cinco passam dela (ITSA4, HGLG11, BTLG11, TRXF11 e BTC); KNRI11 e MXRF11 ficam.
    expect(riskReturnTitle(withVolatility(13, 17.9))).toBe("5 dos 7 ativos oscilaram mais que a carteira inteira (13,0% ao ano)");
    expect(riskReturnTitle(withVolatility(30, 17.9))).toBe("1 dos 7 ativos oscilou mais que a carteira inteira (30,0% ao ano)");
    expect(riskReturnTitle(withVolatility(60, 17.9))).toBe("Nenhum dos 7 ativos oscilou mais que a carteira inteira (60,0% ao ano)");
  });

  it("o Ibovespa não entra na conta; com um ativo só, ele e a carteira", () => {
    expect(riskReturnTitle({ ...sampleRisk(), benchmark: null })).toBe("Os 7 ativos oscilaram mais que a carteira inteira (8,4% ao ano)");
    const risk = sampleRisk();
    expect(riskReturnTitle({ ...risk, assets: risk.assets.slice(0, 2) })).toBe("ITSA4 oscilou 21,4% ao ano; a carteira inteira, 8,4%");
  });

  it("sem a volatilidade da carteira ou sem ativo no desenho, só o que o gráfico é", () => {
    expect(riskReturnTitle(withVolatility(null, 17.9))).toBe("Risco × retorno em 12 meses");
    const risk = sampleRisk();
    expect(riskReturnTitle({ ...risk, assets: risk.assets.filter((a) => a.status !== "ok") })).toBe("Risco × retorno em 12 meses");
    expect(riskReturnTitle({ ...sampleRisk("24m"), portfolio: null })).toBe("Risco × retorno em 2 anos");
  });

  it("só desenha quem tem volatilidade e retorno na janela", () => {
    expect(plottedAssets(sampleRisk().assets).map((a) => a.label)).toEqual(["ITSA4", "HGLG11", "KNRI11", "BTLG11", "TRXF11", "MXRF11", "BTC"]);
    const [short] = sampleRisk().assets.slice(1, 2);
    if (!short?.metrics) throw new Error("fixture");
    expect(plottedAssets([{ ...short, metrics: { ...short.metrics, volatility_percent: null } }])).toEqual([]);
    expect(plottedAssets([{ ...short, status: "short" }])).toEqual([]);
  });

  it("nunca aconselha", () => {
    for (const [p, i] of [[8, 18], [17, 18], [40, 18]] as const) {
      expect(riskReturnTitle(withVolatility(p, i))).not.toMatch(NO_ADVICE);
    }
  });
});

describe("riskAnswer", () => {
  it("a oscilação e a maior queda, dizendo se já recuperou", () => {
    expect(riskAnswer(sampleRisk())).toBe(
      "Em 12 meses, a carteira oscilou 8,4% ao ano, menos da metade do Ibovespa (17,9%); a maior queda foi de 6,85%, já recuperada.",
    );
    const risk = sampleRisk();
    if (!risk.portfolio?.drawdown) throw new Error("fixture");
    const open = { ...risk, portfolio: { ...risk.portfolio, drawdown: { ...risk.portfolio.drawdown, recovered: null } } };
    expect(riskAnswer(open)).toMatch(/a maior queda foi de 6,85%, ainda não recuperada\.$/);
    expect(riskAnswer({ ...risk, window: "24m" })).toMatch(/^Em 2 anos, /);
  });

  it("sem queda na janela, diz isso; sem a volatilidade da carteira, nada", () => {
    const risk = sampleRisk();
    if (!risk.portfolio) throw new Error("fixture");
    expect(riskAnswer({ ...risk, portfolio: { ...risk.portfolio, drawdown: null } })).toMatch(/; não houve queda na janela\.$/);
    expect(riskAnswer({ ...risk, portfolio: { ...risk.portfolio, drawdown: null, return_percent: null } })).toBe(
      "Em 12 meses, a carteira oscilou 8,4% ao ano, menos da metade do Ibovespa (17,9%).",
    );
    expect(riskAnswer(withVolatility(null, 17.9))).toBeNull();
    expect(riskAnswer({ ...risk, portfolio: null })).toBeNull();
  });
});

describe("partes do risco", () => {
  const asset = (id: string, share: number | null, weight: number): AssetRisk => ({
    asset_id: id,
    label: id,
    asset_class: "br_stocks",
    weight_percent: weight,
    status: share === null ? "no_series" : "ok",
    metrics: null,
    risk_share_percent: share,
    in_correlation: share !== null,
  });

  it("ordena pela parte do risco; no empate e fora da conta, pelo peso", () => {
    const order = byRiskShare([asset("a", 2, 10), asset("b", null, 50), asset("c", 9, 1), asset("d", 2, 20), asset("e", null, 5)]);
    expect(order.map((a) => a.asset_id)).toEqual(["c", "d", "a", "b", "e"]);
  });

  it("os maiores são só os que entram na conta", () => {
    expect(topShares([asset("a", null, 70), asset("b", 1, 1), asset("c", 3, 1)], 5).map((a) => a.asset_id)).toEqual(["c", "b"]);
    expect(topShares(sampleRisk().assets, 5).map((a) => a.label)).toEqual(["ITSA4", "BTC", "HGLG11", "BTLG11", "TRXF11"]);
  });

  it("o título diz quem responde pela maior parte do risco e com que peso", () => {
    expect(sharesTitle(topShares(sampleRisk().assets, 5))).toBe("ITSA4 responde por 61,2% do risco com 23,3% do peso");
    expect(sharesTitle([])).toBe("As maiores partes do risco");
  });
});

describe("pairsTitle", () => {
  it("o par que mais anda junto e o número dele", () => {
    expect(pairsTitle({ a: "BTC", b: "ETH", value: 0.81 })).toBe("BTC e ETH são o par que mais anda junto (0,81)");
  });

  it("abaixo de 0,2 não chama de par; sem par, só o que o painel é", () => {
    expect(pairsTitle({ a: "BTC", b: "ETH", value: 0.15 })).toBe("Nenhum par anda junto: o maior valor é 0,15");
    expect(pairsTitle(null)).toBe("Os pares que mais andam juntos");
  });
});

/** Uma curva curta de datas seguidas, com a carteira e o Ibovespa dados. */
function curve(own: Array<number | null>, index: Array<number | null> = []): CurvePoint[] {
  return own.map((portfolio, i) => ({
    date: `2026-03-${String(i + 1).padStart(2, "0")}`,
    portfolio,
    benchmark: index[i] ?? null,
  }));
}

describe("drawdownTitle", () => {
  it("abaixo do pico, diz quanto e de quando é o pico", () => {
    const points = curve([0, 0, -1.5, -3, -2.1]);
    expect(drawdownNow(points)).toEqual({ value: -2.1, date: "2026-03-05", peak: "2026-03-02", atPeak: false });
    expect(drawdownTitle(points, "12m")).toBe("A carteira está 2,10% abaixo do pico de 02/03/2026");
  });

  it("no pico, diz que renovou e quando", () => {
    expect(drawdownTitle(curve([0, -2, -1, 0]), "12m")).toBe("A carteira está no pico, renovado em 04/03/2026");
    // −0,004% arredonda para 0,00%: é o pico, não "0,00% abaixo".
    expect(drawdownNow(curve([0, -0.004]))?.atPeak).toBe(true);
  });

  it("a carteira que começa depois da janela usa o último ponto dela; sem ela, só diz o que o gráfico é", () => {
    expect(drawdownNow(curve([null, null, 0, -4, null]))).toEqual({
      value: -4,
      date: "2026-03-04",
      peak: "2026-03-03",
      atPeak: false,
    });
    expect(drawdownTitle(curve([null, null], [0, -3]), "6m")).toBe("Queda desde o pico em 6 meses");
    expect(drawdownTitle([], "12m")).toBe("Queda desde o pico em 12 meses");
  });

  it("conta os pregões entre duas datas da curva", () => {
    const points = curve([0, 0, 0, 0, 0]);
    expect(sessionsBetween(points, "2026-03-02", "2026-03-05")).toBe(3);
    expect(sessionsBetween(points, "2026-03-02", "2026-04-05")).toBeNull();
  });
});

describe("drawdownSummary", () => {
  it("a maior queda, quanto levou para voltar e a mesma conta do Ibovespa", () => {
    const risk = sampleRisk();
    // 04/03 a 21/05 são 56 pregões (sem feriado na curva de exemplo); o Ibovespa ainda não voltou.
    expect(drawdownSummary(risk)).toBe(
      "A maior queda em 12 meses foi de 6,85% e levou 56 pregões para voltar; a do Ibovespa, 12,40%, ainda não voltou.",
    );
  });

  it("queda ainda aberta; sem queda na carteira; só o Ibovespa", () => {
    const risk = sampleRisk();
    if (!risk.portfolio?.drawdown || !risk.benchmark) throw new Error("fixture");
    const open = { ...risk, portfolio: { ...risk.portfolio, drawdown: { ...risk.portfolio.drawdown, recovered: null } } };
    expect(drawdownSummary(open)).toContain("foi de 6,85% e ainda não voltou; a do Ibovespa");
    const none = { ...risk, portfolio: { ...risk.portfolio, drawdown: null } };
    expect(drawdownSummary(none)).toBe(
      "A carteira não teve queda em 12 meses; a maior queda do Ibovespa foi de 12,40%, ainda não voltou.",
    );
    const alone = { ...risk, portfolio: null };
    expect(drawdownSummary(alone)).toBe("A maior queda do Ibovespa em 12 meses foi de 12,40%, ainda não voltou.");
    expect(drawdownSummary({ ...alone, benchmark: null })).toBe("");
  });

  it("um pregão só é no singular", () => {
    const risk = sampleRisk();
    if (!risk.portfolio?.drawdown) throw new Error("fixture");
    const points = curve([0, -1, 0]);
    const own = { ...risk.portfolio.drawdown, peak: "2026-03-02", trough: "2026-03-02", recovered: "2026-03-03" };
    const short: Risk = { ...risk, drawdown_series: points, portfolio: { ...risk.portfolio, drawdown: own }, benchmark: null };
    expect(drawdownSummary(short)).toBe("A maior queda em 12 meses foi de 6,85% e levou 1 pregão para voltar.");
  });
});

describe("volatilityTitle", () => {
  /** Uma linha de `n` pregões: a carteira começa em `start` e termina em `end`, em linha reta. */
  const line = (n: number, start: number, end: number): CurvePoint[] =>
    Array.from({ length: n }, (_, i) => ({
      date: `2026-01-${String((i % 28) + 1).padStart(2, "0")}`,
      portfolio: start + ((end - start) * i) / (n - 1),
      benchmark: 17.9,
    }));

  it("compara a volatilidade de hoje com a de 6 meses atrás", () => {
    expect(volatilityTitle(line(200, 12, 8.4), 63)).toBe(
      "A volatilidade da carteira caiu de 10,7% para 8,4% ao ano em 6 meses",
    );
    expect(volatilityTitle(line(200, 5, 12), 63)).toMatch(/^A volatilidade da carteira subiu de \d+,\d% para 12,0% ao ano em 6 meses$/);
  });

  it("mudança menor que 1 ponto é 'como há 6 meses'; linha curta diz só a de hoje", () => {
    expect(volatilityTitle(line(200, 8.1, 8.6), 63)).toMatch(/^A volatilidade da carteira está em 8,6% ao ano, como há 6 meses \(\d,\d%\)$/);
    expect(volatilityTitle(line(60, 12, 8.4), 63)).toBe("A volatilidade da carteira está em 8,4% ao ano");
  });

  it("sem a carteira, só o que o gráfico é", () => {
    expect(volatilityTitle([], 63)).toBe("Volatilidade dos últimos 63 pregões");
    expect(volatilityTitle([{ date: "2026-03-01", portfolio: null, benchmark: 17 }], 63)).toBe(
      "Volatilidade dos últimos 63 pregões",
    );
  });

  it("o subtítulo compara com o Ibovespa pelas palavras do topo", () => {
    expect(volatilitySubtitle(line(10, 8, 8), 63)).toBe(
      "Volatilidade dos últimos 63 pregões, levada para o ano, em %; hoje a carteira oscila menos da metade do Ibovespa (17,9%)",
    );
    expect(volatilitySubtitle(curve([null], [17]), 63)).toBe("Volatilidade dos últimos 63 pregões, levada para o ano, em %");
  });
});

describe("diversificação", () => {
  const window = (id: RiskWindow, average: number | null, pairs: DiversificationWindow["lowest_pairs"] = []): DiversificationWindow => ({
    window: id,
    assets: 7,
    pairs: 21,
    average,
    lowest_pairs: pairs,
  });
  const pair = (value: number) => ({ a: "x", b: "y", a_label: "IVVB11", b_label: "Tesouro Selic 2029", value, days: 200 });

  it("a média da janela escolhida contra a de 5 anos", () => {
    const windows = [window("12m", 0.34), window("60m", 0.28)];
    expect(averageTitle(windows, "12m")).toBe("Em média, os pares andam juntos 0,34 em 12 meses; em 5 anos, 0,28");
    // Na de 5 anos, a referência é a de 12 meses.
    expect(averageTitle(windows, "60m")).toBe("Em média, os pares andam juntos 0,28 em 5 anos; em 12 meses, 0,34");
  });

  it("abaixo de 0,2 não diz que andam juntos; negativa diz sentido oposto; sem número, só o que o painel é", () => {
    expect(averageTitle([window("12m", 0.12), window("60m", null)], "12m")).toBe(
      "Em média, os pares quase não andam juntos em 12 meses (0,12)",
    );
    expect(averageTitle([window("12m", -0.3)], "12m")).toBe("Em média, os pares andam em sentido oposto −0,30 em 12 meses");
    expect(averageTitle([window("12m", null)], "12m")).toBe("A correlação média dos pares, por janela");
    expect(averageTitle([], "12m")).toBe("A correlação média dos pares, por janela");
  });

  it("o par mais oposto, só quando passa de −0,2", () => {
    expect(oppositeTitle(window("12m", 0.3, [pair(-0.21), pair(-0.1)]))).toBe(
      "IVVB11 e Tesouro Selic 2029 são o par que mais anda em sentido oposto (−0,21)",
    );
    expect(oppositeTitle(window("12m", 0.3, [pair(-0.16)]))).toBe("Nenhum par anda em sentido oposto: o menor valor é −0,16");
    expect(oppositeTitle(window("12m", 0.3, [pair(0.02)]))).toBe("Nenhum par anda em sentido oposto: o menor valor é 0,02");
    expect(oppositeTitle(window("12m", null))).toBe("Os pares que mais andam em sentido oposto");
    expect(oppositeTitle(undefined)).toBe("Os pares que mais andam em sentido oposto");
  });

  it("nenhum título aconselha", () => {
    const risk = sampleRisk();
    const texts = [
      drawdownTitle(risk.drawdown_series, "12m"),
      drawdownSummary(risk),
      volatilityTitle(risk.rolling_volatility, 63),
      volatilitySubtitle(risk.rolling_volatility, 63),
      averageTitle(sampleDiversification().windows, "12m"),
      oppositeTitle(sampleDiversification().windows[1]),
    ];
    for (const text of texts) expect(text).not.toMatch(NO_ADVICE);
  });
});
