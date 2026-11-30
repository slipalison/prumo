import { describe, expect, it } from "vitest";
import type { AssetRisk, Risk } from "../../api/riskTypes";
import { sampleRisk } from "../../test/riskHandlers";
import {
  byRiskShare,
  pairsTitle,
  riskAnswer,
  riskReturnTitle,
  sharesTitle,
  topShares,
  volatilityRelation,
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
  it("a oscilação da carteira contra a do Ibovespa", () => {
    expect(riskReturnTitle(sampleRisk())).toBe("A carteira oscilou 8,4% ao ano, menos da metade do Ibovespa (17,9%)");
    expect(riskReturnTitle(withVolatility(36, 18))).toBe("A carteira oscilou 36,0% ao ano, 2 vezes o Ibovespa (18,0%)");
  });

  it("sem o Ibovespa, só a carteira; sem a carteira, só o que o gráfico é", () => {
    expect(riskReturnTitle(withVolatility(8.42, null))).toBe("A carteira oscilou 8,4% ao ano");
    expect(riskReturnTitle({ ...sampleRisk(), benchmark: null })).toBe("A carteira oscilou 8,4% ao ano");
    expect(riskReturnTitle(withVolatility(null, 17.9))).toBe("Risco × retorno em 12 meses");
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
