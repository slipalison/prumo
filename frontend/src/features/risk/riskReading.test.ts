import { describe, expect, it } from "vitest";
import type { AssetRisk, CurvePoint, DiversificationWindow, Risk, RiskWindow } from "../../api/riskTypes";
import { createMoney } from "../../lib/money";
import { ADVICE } from "../../test/riskPages";
import { largeRisk, sampleDiversification, sampleRisk } from "../../test/riskHandlers";
import {
  ASSETS_HOW,
  AVERAGE_HOW,
  DRAWDOWN_HOW,
  MATRIX_HOW,
  OPPOSITE_HOW,
  PAIRS_HOW,
  RISK_RETURN_HOW,
  rollingHow,
  SHARES_HOW,
  VOLATILITY_HOW,
  type HowTo,
} from "./riskHowTo";
import {
  assetsReading,
  averageReading,
  correlationBands,
  dailySwing,
  drawdownReading,
  matrixReading,
  namedPair,
  oppositeReading,
  pairReading,
  riskReturnReading,
  rollingReading,
  sharesReading,
  sourcesAnswer,
  strongestPairs,
  togetherAnswer,
  topShares,
  volatilityReading,
} from "./riskStory";

/*
 * "O seu número" de cada painel do Risco: com e sem referência, no caso que
 * não se recuperou, com um ativo só, sem dado e com o olho fechado. E a
 * varredura: nenhuma leitura, fixa ou montada, dá conselho.
 */

const visible = createMoney(false);
const hidden = createMoney(true);

/** O R$ do `Intl` vem com espaço sem quebra: os testes comparam com espaço comum. */
const plain = (text: string | null) => text?.replaceAll(/\s/g, " ") ?? null;

function withPortfolio(change: Partial<NonNullable<Risk["portfolio"]>>): Risk {
  const risk = sampleRisk();
  if (!risk.portfolio) throw new Error("fixture");
  return { ...risk, portfolio: { ...risk.portfolio, ...change } };
}

const asset = (id: string, share: number | null, weight: number, status: AssetRisk["status"] = "ok"): AssetRisk => ({
  asset_id: id,
  label: id,
  asset_class: "br_stocks",
  weight_percent: weight,
  status,
  metrics: null,
  risk_share_percent: share,
  in_correlation: share !== null,
});

const window = (id: RiskWindow, average: number | null, pairs: DiversificationWindow["lowest_pairs"] = []): DiversificationWindow => ({
  window: id,
  assets: 7,
  pairs: 21,
  average,
  lowest_pairs: pairs,
});

const lowPair = (value: number) => ({ a: "x", b: "y", a_label: "IVVB11", b_label: "Tesouro Selic 2029", value, days: 200 });

describe("volatilityReading", () => {
  it("leva a volatilidade do ano para um pregão: a anual dividida pela raiz dos pregões do ano", () => {
    expect(dailySwing(15.8745, 252)).toBeCloseTo(1, 3);
    expect(dailySwing(8.42, 252)).toBeCloseTo(0.5304, 3);
    expect(dailySwing(10, 0)).toBe(0);
  });

  it("com o Ibovespa: quanto cada R$ 100 sobe ou cai num pregão comum, na carteira e no índice", () => {
    expect(plain(volatilityReading(sampleRisk(), visible))).toBe(
      "Num pregão comum de 12 meses, cada R$ 100,00 da carteira subiu ou caiu cerca de R$ 0,53; no Ibovespa, cerca de R$ 1,13.",
    );
    expect(plain(volatilityReading(sampleRisk("24m"), visible))).toMatch(/^Num pregão comum de 2 anos, /);
  });

  it("sem o Ibovespa, só a carteira; sem a volatilidade da carteira, nada", () => {
    expect(plain(volatilityReading({ ...sampleRisk(), benchmark: null }, visible))).toBe(
      "Num pregão comum de 12 meses, cada R$ 100,00 da carteira subiu ou caiu cerca de R$ 0,53.",
    );
    const risk = sampleRisk();
    if (!risk.benchmark) throw new Error("fixture");
    expect(plain(volatilityReading({ ...risk, benchmark: { ...risk.benchmark, volatility_percent: null } }, visible))).toBe(
      "Num pregão comum de 12 meses, cada R$ 100,00 da carteira subiu ou caiu cerca de R$ 0,53.",
    );
    expect(volatilityReading(withPortfolio({ volatility_percent: null }), visible)).toBeNull();
    expect(volatilityReading({ ...sampleRisk(), portfolio: null }, visible)).toBeNull();
  });

  it("com o olho fechado sai em percentual, sem R$", () => {
    expect(volatilityReading(sampleRisk(), hidden)).toBe(
      "Num pregão comum de 12 meses, a carteira subiu ou caiu cerca de 0,53%; o Ibovespa, cerca de 1,13%.",
    );
  });
});

describe("drawdownReading", () => {
  it("recuperada: quanto valiam R$ 100 do pico no pior momento, com o Ibovespa e a volta", () => {
    expect(plain(drawdownReading(sampleRisk(), visible))).toBe(
      "No pior momento de 12 meses, cada R$ 100,00 que a carteira valia no pico valia R$ 93,15 (no Ibovespa, R$ 87,60); o valor voltou ao pico em 21/05/2026.",
    );
  });

  it("queda que não se recuperou diz isso; sem o Ibovespa, só a carteira", () => {
    const open = withPortfolio({ drawdown: { depth_percent: -23.4, peak: "2026-03-04", trough: "2026-04-08", recovered: null } });
    expect(plain(drawdownReading({ ...open, benchmark: null }, visible))).toBe(
      "No pior momento de 12 meses, cada R$ 100,00 que a carteira valia no pico valia R$ 76,60; ainda não voltou ao pico.",
    );
  });

  it("sem queda na janela, diz isso; sem a carteira ou sem retorno medido, nada", () => {
    expect(drawdownReading(withPortfolio({ drawdown: null }), visible)).toBe(
      "Em 12 meses, a carteira não fechou nenhum pregão abaixo do maior valor que já tinha tido.",
    );
    expect(drawdownReading(withPortfolio({ drawdown: null, return_percent: null }), visible)).toBeNull();
    expect(drawdownReading({ ...sampleRisk(), portfolio: null }, visible)).toBeNull();
  });

  it("com o olho fechado sai em percentual, sem R$", () => {
    expect(drawdownReading(sampleRisk(), hidden)).toBe(
      "No pior momento de 12 meses, a carteira valia 6,85% menos que no pico (o Ibovespa, 12,40% menos); o valor voltou ao pico em 21/05/2026.",
    );
  });
});

describe("rollingReading", () => {
  /** Uma linha de `n` pregões: a carteira começa em `start` e termina em `end`, em linha reta. */
  const line = (n: number, start: number, end: number): CurvePoint[] =>
    Array.from({ length: n }, (_, i) => ({
      date: `2026-01-${String((i % 28) + 1).padStart(2, "0")}`,
      portfolio: start + ((end - start) * i) / (n - 1),
      benchmark: 17.9,
    }));

  it("a ponta da linha num pregão comum, contra a de 6 meses atrás", () => {
    // 200 pontos de 15,87 a 7,94: a ponta dá 0,50% ao dia; 126 pregões antes, a linha estava em 12,96 (0,82%).
    expect(plain(rollingReading(line(200, 15.8745, 7.93725), 63, 252, visible))).toBe(
      "Nos últimos 63 pregões, cada R$ 100,00 da carteira subiu ou caiu cerca de R$ 0,50 num pregão comum; há 6 meses, cerca de R$ 0,82.",
    );
  });

  it("linha com menos de 6 meses diz só a de hoje; sem a carteira na linha, nada", () => {
    expect(plain(rollingReading(line(60, 12, 7.93725), 63, 252, visible))).toBe(
      "Nos últimos 63 pregões, cada R$ 100,00 da carteira subiu ou caiu cerca de R$ 0,50 num pregão comum.",
    );
    expect(rollingReading([], 63, 252, visible)).toBeNull();
    expect(rollingReading([{ date: "2026-03-01", portfolio: null, benchmark: 17 }], 63, 252, visible)).toBeNull();
  });

  it("com o olho fechado sai em percentual, sem R$", () => {
    expect(rollingReading(line(60, 12, 7.93725), 63, 252, hidden)).toBe(
      "Nos últimos 63 pregões, a carteira subiu ou caiu cerca de 0,50% num pregão comum.",
    );
  });
});

describe("o que anda junto", () => {
  it("a resposta da página: a média em palavras, na escala dela, e o par mais junto", () => {
    const pair = { a: "BTC", b: "ETH", value: 0.81 };
    expect(togetherAnswer(0.3, pair, "12m")).toBe(
      "Em 12 meses, os ativos andam em parte juntos: a correlação média dos pares é 0,30, numa escala de −1 a 1; o par que mais anda junto é BTC e ETH (0,81).",
    );
    expect(togetherAnswer(0.82, null, "60m")).toBe(
      "Em 5 anos, os ativos quase sempre andam juntos: a correlação média dos pares é 0,82, numa escala de −1 a 1.",
    );
    expect(togetherAnswer(0.05, { ...pair, value: 0.15 }, "12m")).toBe(
      "Em 12 meses, os ativos quase não andam juntos: a correlação média dos pares é 0,05, numa escala de −1 a 1.",
    );
    expect(togetherAnswer(-0.3, null, "12m")).toMatch(/^Em 12 meses, os ativos tendem a andar em sentidos opostos: /);
  });

  it("o par ganha o nome que a tela mostra", () => {
    const assets = sampleRisk().assets;
    expect(namedPair(assets, { a: "a-hglg", b: "a-btlg", value: 0.71 })).toEqual({ a: "HGLG11", b: "BTLG11", value: 0.71 });
    expect(namedPair(assets, { a: "a-hglg", b: "sumiu", value: 0.3 })).toEqual({ a: "HGLG11", b: "?", value: 0.3 });
    expect(namedPair(assets, undefined)).toBeNull();
  });

  it("sem a média, só o par; sem nenhum dos dois (ou com par sem relação), nada", () => {
    expect(togetherAnswer(null, { a: "BTC", b: "ETH", value: 0.81 }, "12m")).toBe("Em 12 meses, o par que mais anda junto é BTC e ETH (0,81).");
    expect(togetherAnswer(null, { a: "BTC", b: "ETH", value: 0.1 }, "12m")).toBeNull();
    expect(togetherAnswer(null, null, "12m")).toBeNull();
  });

  it("a média contra a outra janela: mais, menos ou tão juntos", () => {
    expect(averageReading([window("12m", 0.3), window("60m", 0.24)], "12m")).toBe(
      "Em média, os ativos andam em parte juntos: num pregão em que um sobe ou cai, os outros tendem a ir para o mesmo lado, mas nem sempre. Em 12 meses andam mais juntos do que em 5 anos (0,30 contra 0,24).",
    );
    // Escolhida a de 5 anos, a referência é a de 12 meses.
    expect(averageReading([window("12m", 0.3), window("60m", 0.24)], "60m")).toMatch(
      /Em 5 anos andam menos juntos do que em 12 meses \(0,24 contra 0,30\)\.$/,
    );
    expect(averageReading([window("12m", 0.3), window("60m", 0.28)], "12m")).toMatch(
      /Em 12 meses andam tão juntos quanto em 5 anos \(0,30 e 0,28\)\.$/,
    );
  });

  it("as faixas da média são as da própria medida; sem referência, só a frase; sem número, nada", () => {
    expect(averageReading([window("12m", 0.1)], "12m")).toBe(
      "Em média, os ativos quase não andam juntos: o sobe e desce de um diz pouco sobre o dos outros.",
    );
    expect(averageReading([window("12m", 0.75), window("60m", null)], "12m")).toBe(
      "Em média, os ativos quase sempre andam juntos: num pregão em que um sobe ou cai, quase todos vão para o mesmo lado.",
    );
    expect(averageReading([window("12m", -0.25)], "12m")).toBe(
      "Em média, os ativos tendem a andar em sentidos opostos: num pregão em que uns sobem, outros tendem a cair.",
    );
    expect(averageReading([window("12m", null)], "12m")).toBeNull();
    expect(averageReading([], "12m")).toBeNull();
  });

  it("o par mais junto em palavras, pela força; abaixo de 0,2 nenhum anda junto; sem par, nada", () => {
    const pair = (value: number) => ({ a: "BTC", b: "ETH", value });
    expect(pairReading(pair(0.81))).toBe(
      "BTC e ETH vão para o mesmo lado na grande maioria dos pregões (0,81): no sobe e desce, contam quase como um ativo só.",
    );
    expect(pairReading(pair(0.55))).toBe(
      "BTC e ETH vão para o mesmo lado na maior parte dos pregões (0,55), mas cada um ainda tem movimento próprio.",
    );
    expect(pairReading(pair(0.3))).toBe(
      "BTC e ETH são o par que mais anda junto, e mesmo assim a relação é fraca (0,30): cada um tem bastante movimento próprio.",
    );
    expect(pairReading(pair(0.15))).toBe(
      "Nenhum par anda junto de forma clara: mesmo o maior valor, 0,15 (BTC e ETH), fica perto de zero, que é andar sem relação.",
    );
    expect(pairReading(null)).toBeNull();
  });

  it("o par mais oposto em palavras, pela força; acima de −0,2 nenhum anda em sentido oposto; sem par, nada", () => {
    expect(oppositeReading(window("12m", 0.3, [lowPair(-0.21), lowPair(-0.1)]))).toBe(
      "IVVB11 e Tesouro Selic 2029 tendem a ir para lados opostos, mas a relação é fraca (−0,21): acontece só em parte dos pregões.",
    );
    expect(oppositeReading(window("12m", 0.3, [lowPair(-0.5)]))).toBe(
      "IVVB11 e Tesouro Selic 2029 vão para lados opostos na maior parte dos pregões (−0,50): quando um sobe, o outro costuma cair.",
    );
    expect(oppositeReading(window("12m", 0.3, [lowPair(-0.8)]))).toBe(
      "IVVB11 e Tesouro Selic 2029 vão para lados opostos na grande maioria dos pregões (−0,80): quando um sobe, o outro cai.",
    );
    expect(oppositeReading(window("12m", 0.3, [lowPair(-0.04)]))).toBe(
      "Nenhum par anda em sentido oposto de forma clara: o menor valor, −0,04 (IVVB11 e Tesouro Selic 2029), fica perto de zero, que é andar sem relação.",
    );
    expect(oppositeReading(window("12m", null))).toBeNull();
    expect(oppositeReading(undefined)).toBeNull();
  });

  it("a matriz inteira pela contagem dos pares em cada faixa", () => {
    const risk = sampleRisk();
    expect(correlationBands(risk.correlation.values)).toEqual({ pairs: 21, together: 14, strong: 1, opposite: 0, unrelated: 7, only: null });
    expect(matrixReading(risk.correlation.values)).toBe(
      "Dos 21 pares, 14 andam juntos (0,2 ou mais), 1 deles fortemente (0,7 ou mais); 7 não têm relação clara e nenhum anda em sentido oposto (−0,2 ou menos).",
    );
    // Um par de cada jeito, e o par sem número (poucos pregões em comum) fica de fora.
    expect(
      matrixReading([
        [1, 0.3, -0.5, null],
        [0.3, 1, 0.05, 0.1],
        [-0.5, 0.05, 1, null],
        [null, 0.1, null, 1],
      ]),
    ).toBe("Dos 4 pares, 1 anda junto (0,2 ou mais), nenhum deles fortemente (0,7 ou mais); 2 não têm relação clara e 1 anda em sentido oposto (−0,2 ou menos).");
    expect(matrixReading([[1, 0.1, 0.05], [0.1, 1, -0.1], [0.05, -0.1, 1]])).toBe(
      "Dos 3 pares, nenhum anda junto (0,2 ou mais); 3 não têm relação clara e nenhum anda em sentido oposto (−0,2 ou menos).",
    );
    expect(matrixReading([[1, 0.9, 0.8], [0.9, 1, -0.4], [0.8, -0.4, 1]])).toBe(
      "Dos 3 pares, 2 andam juntos (0,2 ou mais), 2 deles fortemente (0,7 ou mais); todos têm relação clara e 1 anda em sentido oposto (−0,2 ou menos).",
    );
  });

  it("com um par só, o número dele em palavras; sem par, nada", () => {
    expect(matrixReading([[1, 0.31], [0.31, 1]])).toBe("O único par da matriz tem correlação de 0,31: andam juntos fracamente.");
    expect(matrixReading([[1, null], [null, 1]])).toBeNull();
    expect(matrixReading([])).toBeNull();
  });
});

describe("de onde vem o risco", () => {
  it("as maiores partes somadas contra o peso delas: mais, menos ou o mesmo", () => {
    expect(sharesReading(topShares(sampleRisk().assets, 5))).toBe(
      "Os 5 ativos de maior parte respondem juntos por 91,8% do risco com 27,4% do peso: pesam mais na oscilação da carteira do que no valor dela.",
    );
    expect(sharesReading([asset("a", 10, 30), asset("b", 5, 20)])).toBe(
      "Os 2 ativos de maior parte respondem juntos por 15,0% do risco com 50,0% do peso: pesam menos na oscilação da carteira do que no valor dela.",
    );
    expect(sharesReading([asset("a", 30, 30.2), asset("b", 20, 20)])).toMatch(/pesam na oscilação da carteira o mesmo que no valor dela\.$/);
  });

  it("com um ativo só na conta, diz isso; sem parte do risco calculada, nada", () => {
    expect(sharesReading([asset("ITSA4", 100, 23.3)])).toBe(
      "ITSA4 é o único ativo na conta: a oscilação medida da carteira de hoje vem toda dele.",
    );
    expect(sharesReading([asset("a", null, 70, "no_series")])).toBeNull();
    expect(sharesReading([])).toBeNull();
  });

  it("a resposta da página: a volatilidade com os pesos de hoje e quem mais pesa nela", () => {
    const risk = sampleRisk();
    const top = topShares(risk.assets, 5);
    expect(sourcesAnswer(risk, top)).toBe(
      "Com os pesos de hoje, a carteira teria oscilado 5,6% ao ano em 12 meses; ITSA4 é quem mais pesa nisso: 61,2% do risco com 23,3% do peso.",
    );
    expect(sourcesAnswer({ ...risk, model: null }, top)).toBe("Em 12 meses, ITSA4 é quem mais pesa no risco: 61,2% do risco com 23,3% do peso.");
    expect(sourcesAnswer(risk, [])).toBeNull();
    expect(sourcesAnswer(risk, [asset("a", null, 70, "no_series")])).toBeNull();
  });

  it("o risco × retorno pelas duas pontas do desenho; com um ativo só, os números dele; sem ativo, nada", () => {
    const risk = sampleRisk();
    expect(riskReturnReading(risk)).toBe(
      "Mais à direita está BTC, quem mais oscilou (48,6% ao ano), com retorno de +32,50%; mais à esquerda, MXRF11 (9,8% ao ano), com +11,20%.",
    );
    expect(riskReturnReading({ ...risk, assets: risk.assets.slice(0, 2) })).toBe(
      "ITSA4 oscilou 21,4% ao ano e teve retorno de +18,20% em 12 meses.",
    );
    expect(riskReturnReading({ ...risk, assets: risk.assets.filter((a) => a.status !== "ok") })).toBeNull();
  });

  it("a tabela diz quantos ativos têm número e quantos entram na conta", () => {
    expect(assetsReading(sampleRisk().assets)).toBe(
      "Dos 8 ativos, 7 têm preço bastante para medir na janela e 7 entram na conta da parte do risco; os outros dizem o motivo na própria linha.",
    );
    expect(assetsReading([asset("a", 60, 60), asset("b", 40, 40)])).toBe(
      "Os 2 ativos têm preço bastante para medir na janela e entram na conta da parte do risco.",
    );
    expect(assetsReading([asset("a", 100, 60), asset("b", null, 30), asset("c", null, 10, "short")])).toBe(
      "Dos 3 ativos, 2 têm preço bastante para medir na janela e 1 entra na conta da parte do risco; os outros dizem o motivo na própria linha.",
    );
    expect(assetsReading([asset("a", 100, 100)])).toBe("O único ativo tem preço bastante para medir na janela.");
    expect(assetsReading([asset("a", null, 100, "no_series")])).toBe(
      "O único ativo não tem número na janela: a linha dele diz o motivo.",
    );
    expect(assetsReading([])).toBeNull();
  });
});

describe("o Risco explica como ler, nunca aconselha", () => {
  it("nenhuma linha fixa de “O que mede” e “Como ler” manda fazer ou julga o número", () => {
    // Os dez painéis de análise das três páginas.
    const all: Array<[string, HowTo]> = [
      ["volatilidade", VOLATILITY_HOW],
      ["queda desde o pico", DRAWDOWN_HOW],
      ["volatilidade móvel", rollingHow(63)],
      ["correlação média", AVERAGE_HOW],
      ["pares que andam juntos", PAIRS_HOW],
      ["pares opostos", OPPOSITE_HOW],
      ["matriz de correlação", MATRIX_HOW],
      ["risco × retorno", RISK_RETURN_HOW],
      ["parte do risco", SHARES_HOW],
      ["tabela por ativo", ASSETS_HOW],
    ];
    for (const [panel, how] of all) {
      expect(how.measures, panel).not.toMatch(ADVICE);
      expect(how.scale, panel).not.toMatch(ADVICE);
      // Uma frase que cabe em três linhas: explicação, não aula.
      expect(how.measures.length, panel).toBeLessThanOrEqual(190);
      expect(how.scale.length, panel).toBeLessThanOrEqual(330);
      // Nenhuma traz R$ escrito: o exemplo em dinheiro vem só de "O seu número", pelo `useMoney()`.
      expect(`${how.measures} ${how.scale}`, panel).not.toMatch(/R\$/);
    }
  });

  it("nenhum “O seu número” manda fazer ou julga o número, em nenhuma carteira nem janela", () => {
    const texts: Array<string | null> = [];
    for (const risk of [sampleRisk(), sampleRisk("60m"), largeRisk("12m"), largeRisk("6m")]) {
      const data = sampleDiversification(risk);
      const top = topShares(risk.assets, 5);
      const [first] = strongestPairs(risk.correlation.asset_ids, risk.correlation.values, 1);
      const pair = first ? { a: first.a, b: first.b, value: first.value } : null;
      for (const money of [visible, hidden]) {
        texts.push(
          volatilityReading(risk, money),
          drawdownReading(risk, money),
          rollingReading(risk.rolling_volatility, 63, 252, money),
        );
      }
      texts.push(
        togetherAnswer(data.windows.find((w) => w.window === risk.window)?.average ?? null, pair, risk.window),
        averageReading(data.windows, risk.window),
        pairReading(pair),
        oppositeReading(data.windows.find((w) => w.window === risk.window)),
        matrixReading(risk.correlation.values),
        sharesReading(top),
        sourcesAnswer(risk, top),
        riskReturnReading(risk),
        assetsReading(risk.assets),
      );
    }
    // E os ramos que a carteira de exemplo não visita.
    texts.push(
      pairReading({ a: "A", b: "B", value: 0.1 }),
      pairReading({ a: "A", b: "B", value: 0.3 }),
      pairReading({ a: "A", b: "B", value: 0.5 }),
      oppositeReading(window("12m", 0, [lowPair(-0.3)])),
      oppositeReading(window("12m", 0, [lowPair(-0.5)])),
      oppositeReading(window("12m", 0, [lowPair(-0.9)])),
      averageReading([window("12m", 0.05)], "12m"),
      averageReading([window("12m", 0.9)], "12m"),
      averageReading([window("12m", -0.4)], "12m"),
      sharesReading([asset("a", 10, 30), asset("b", 5, 20)]),
      drawdownReading(withPortfolio({ drawdown: null }), visible),
    );
    const said = texts.filter((text): text is string => text !== null);
    expect(said.length).toBeGreaterThan(40);
    for (const text of said) expect(text).not.toMatch(ADVICE);
  });

  it("a varredura pega conselho e juízo de verdade, e deixa passar a leitura", () => {
    for (const advice of [
      "Reduza a posição em BTC.",
      "Diversifique mais a carteira.",
      "A volatilidade está alta demais.",
      "O risco está baixo.",
      "É um bom momento para comprar.",
      "Evite ativos que oscilam muito.",
      "Você deveria vender.",
      "Carteira arriscada.",
      "É o melhor ativo da carteira.",
    ]) {
      expect(advice).toMatch(ADVICE);
    }
    for (const reading of [
      "A carteira está 2,10% abaixo do pico de 12/10/2026",
      "No pior momento de 12 meses, cada R$ 100,00 que a carteira valia no pico valia R$ 93,15.",
      "Maior queda",
      "Sua carteira",
      "embaixo da matriz",
    ]) {
      expect(reading).not.toMatch(ADVICE);
    }
  });
});
