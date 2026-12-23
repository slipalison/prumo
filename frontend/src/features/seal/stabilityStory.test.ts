import { describe, expect, it } from "vitest";
import type { SealCalculated } from "../../api/sealTypes";
import { criterionOf } from "../../test/sealSamples";
import {
  accountOf,
  besideSegment,
  compareTitle,
  cutsText,
  gradeCounts,
  historyShare,
  historyParts,
  lossAgainstMarket,
  lossAxis,
  lossText,
  scaleModel,
  segmentSteps,
  whySteps,
  whyTitle,
  type SegmentAccount,
} from "./stabilityStory";

const MARKET = 20.16;
const account = (over: Partial<SegmentAccount> = {}): SegmentAccount => ({ grade: "intermediate", loss: 14.2, market: MARKET, companies: 14, essential: false, ...over });
const calculatedOf = (symbol: string, over: Partial<SealCalculated> = {}): SealCalculated => {
  const { calculated } = criterionOf(symbol, "segment");
  if (!calculated) throw new Error(`${symbol} não tem a calculada`);
  return { ...calculated, ...over };
};
const steps = (symbol: string, over: Partial<SealCalculated> = {}) => whySteps(calculatedOf(symbol, over), symbol).map(({ label, result, text }) => ({ label, result, text }));
const historyOf = (over: Partial<SealCalculated>) => {
  const { result, text } = steps("FORT3", over)[2] ?? {};
  return `${result}. ${text}`;
};
const segmentOf = (over: Partial<SegmentAccount>) => {
  const [segment, essential] = segmentSteps(account(over));
  return { segment: segment?.text, note: segment?.note, essential: `${essential?.result}. ${essential?.text}` };
};
const NEEDS = "São precisos 10, com os das crises de 2015, 2016 e 2020.";

describe("o porquê da calculada, lido de cima para baixo", () => {
  it("histórico limpo: o segmento é Intermediário e a empresa sobe um degrau", () => {
    expect(calculatedOf("FORT3").grade).toBe("perennial");
    expect(steps("FORT3")).toEqual([
      {
        label: "O segmento",
        result: "Intermediário",
        text: "Nas empresas do segmento, a operação deu prejuízo em 14,2% dos anos: mais da metade da média da bolsa (20,2%), sem passar dela.",
      },
      { label: "Serviço essencial", result: "Não", text: "Pelas pesquisas do IBGE." },
      { label: "O histórico de FORT3", result: "Sobe um degrau", text: "Nenhum ano com prejuízo da operação em 16 anos." },
    ]);
  });

  it("a energia elétrica: essencial decide, e o histórico no meio não muda", () => {
    expect(steps("ALFA4").map(({ result, text }) => `${result}. ${text}`)).toEqual([
      "Estável. Nas empresas do segmento, a operação deu prejuízo em 13,9% dos anos, sem passar da média da bolsa (20,2%).",
      "Sim. Por isso a nota é Estável até a média da bolsa, e não só até a metade dela.",
      "Não muda a nota. Prejuízo da operação em 2 de 16 anos: 2015 e 2020. São 12,5% dos anos, sem passar da média da bolsa (20,2%).",
    ]);
  });

  it.each<[string, Partial<SegmentAccount>, string]>([
    ["até a metade", { grade: "perennial", loss: 6.8 }, "Nas empresas do segmento, a operação deu prejuízo em 6,8% dos anos, até metade da média da bolsa (20,2%)."],
    ["acima da média", { grade: "unstable", loss: 34.8 }, "Nas empresas do segmento, a operação deu prejuízo em 34,8% dos anos, mais que a média da bolsa (20,2%)."],
    [
      "sem empresa com histórico, o número vem de cima",
      { loss: 17.3, companies: 0 },
      "Nos níveis acima do segmento, a operação deu prejuízo em 17,3% dos anos: mais da metade da média da bolsa (20,2%), sem passar dela.",
    ],
  ])("o segmento %s", (_, over, text) => {
    expect(segmentOf(over).segment).toBe(text);
  });

  it("quantas empresas entraram na conta: poucas, uma, nenhuma, e a que a B3 só põe no setor", () => {
    expect(segmentOf({ companies: 24 }).note).toBe("24 empresas na conta, com as que saíram da bolsa.");
    expect(segmentOf({ companies: 5 }).note).toBe("5 empresas na conta; com tão poucas, os números do setor pesam junto.");
    expect(segmentOf({ companies: 1 }).note).toBe("1 empresa na conta; com uma só, os números do setor pesam junto.");
    expect(segmentOf({ companies: 0 }).note).toMatch(/^Nenhuma empresa deste segmento tem histórico para entrar na conta\./);
    const [sector] = segmentSteps(account(), true);
    expect(sector?.note).toBe("A B3 diz só o setor desta empresa: o número é o dele.");
    expect(sector?.text).toMatch(/^Nos níveis acima do segmento,/);
  });

  it("o serviço essencial: decidiu, já seria assim, ou não bastou", () => {
    expect(segmentOf({ essential: true, grade: "perennial", loss: 13.9 }).essential).toMatch(/^Sim\. Por isso a nota é Estável até a média/);
    expect(segmentOf({ essential: true, grade: "perennial", loss: 5.3 }).essential).toBe("Sim. A nota já seria Estável sem isso.");
    expect(segmentOf({ essential: true, grade: "unstable", loss: 22.3 }).essential).toBe("Sim. Mesmo assim, o prejuízo passa da média da bolsa.");
    expect(segmentOf({}).essential).toBe("Não. Pelas pesquisas do IBGE.");
  });

  it.each<[string, Partial<SealCalculated>, string]>([
    ["limpo, já no alto", { segment_grade: "perennial", grade: "perennial" }, "Continua Estável. Nenhum ano com prejuízo da operação em 16 anos. Não há degrau acima de Estável."],
    [
      "pior que a bolsa, com poucos anos",
      { history: "worse", grade: "unstable", loss_years: 4, loss_year_list: [2014, 2015, 2016, 2020] },
      "Desce um degrau. Prejuízo da operação em 4 de 16 anos: 2014, 2015, 2016 e 2020. São 25,0% dos anos, mais que a média da bolsa (20,2%).",
    ],
    [
      "pior que a bolsa, com muitos anos: a frase não lista",
      { history: "worse", grade: "unstable", loss_years: 5, loss_year_list: [2014, 2015, 2016, 2017, 2020], measured_years: 13 },
      "Desce um degrau. Prejuízo da operação em 5 de 13 anos (38,5%), mais que a média da bolsa (20,2%).",
    ],
    [
      "pior, já embaixo",
      { history: "worse", segment_grade: "unstable", grade: "unstable", loss_years: 5, loss_year_list: [2015, 2016, 2020, 2021, 2024] },
      "Continua Instável. Prejuízo da operação em 5 de 16 anos (31,3%), mais que a média da bolsa (20,2%). Não há degrau abaixo de Instável.",
    ],
    ["um ano só", { history: "mixed", grade: "intermediate", loss_years: 1, loss_year_list: [2015] }, "Não muda a nota. Prejuízo da operação em 1 de 16 anos: 2015. São 6,3% dos anos, sem passar da média da bolsa (20,2%)."],
    ["curto", { history: "short", grade: "intermediate", measured_years: 6 }, `Não entra na conta. 6 anos medidos, nenhum com prejuízo da operação. ${NEEDS}`],
    ["um ano medido", { history: "short", measured_years: 1, loss_years: 1, loss_year_list: [2025] }, `Não entra na conta. 1 ano medido, 1 com prejuízo da operação. ${NEEDS}`],
    ["nenhum ano medido", { history: "short", measured_years: 0 }, `Não entra na conta. Nenhum ano medido desta empresa. ${NEEDS}`],
    [
      "anos bastantes, sem uma das crises",
      { history: "short", measured_years: 11, loss_years: 1, loss_year_list: [2012] },
      "Não entra na conta. 11 anos medidos, 1 com prejuízo da operação, mas falta o de alguma das crises: 2015, 2016 ou 2020.",
    ],
  ])("o histórico: %s", (_, over, text) => {
    expect(historyOf(over)).toBe(text);
  });

  it("o título diz qual nota a conta explica", () => {
    expect(whyTitle("perennial", false)).toBe("Por que Estável");
    expect(whyTitle("perennial", true)).toBe("Por que a calculada é Estável");
  });

  it("“prejuízo” vem sempre com “da operação” ou com a operação na frase", () => {
    for (const symbol of ["FORT3", "ALFA4", "BETA3", "GAMA11", "NOVA3", "CURT3", "AERF3", "RECU3"]) {
      for (const { text } of steps(symbol)) {
        if (/prejuízo/i.test(text)) expect(text, symbol).toMatch(/operação|Mesmo assim/);
      }
    }
  });
});

describe("o número à vista nunca contradiz a nota", () => {
  it("mostra só as casas que faltam para ficar do lado certo do corte", () => {
    expect(lossText(14.2, MARKET)).toBe("14,2%");
    expect(lossText(20.24, MARKET)).toBe("20,24%");
    // A metade é 10,08: 10,1 com uma casa pareceria igual a ela.
    expect(lossText(10.12, MARKET)).toBe("10,12%");
    expect(segmentOf({ grade: "unstable", loss: 20.24 }).segment).toBe("Nas empresas do segmento, a operação deu prejuízo em 20,24% dos anos, mais que a média da bolsa (20,16%).");
  });

  it("o que a barra diz a quem não vê a linha da bolsa", () => {
    expect(lossAgainstMarket(34.8, MARKET)).toBe("34,8%, mais que a média da bolsa");
    expect(lossAgainstMarket(14.2, MARKET)).toBe("14,2%, até a média da bolsa");
    expect(lossAgainstMarket(6.8, MARKET)).toBe("6,8%, até metade da média da bolsa");
  });

  it("o eixo vai do zero ao maior segmento, e a linha da bolsa nunca encosta na borda", () => {
    expect(lossAxis([34.8, 5.3], MARKET)).toEqual({ market: MARKET, top: 34.8 });
    expect(lossAxis([5.3], MARKET).top).toBeCloseTo(25.2);
  });
});

describe("a régua do segmento", () => {
  it("três zonas, com a do segmento marcada, e os dois cortes pelo nome", () => {
    const model = scaleModel(account());
    expect(model.zones.map(({ grade, here }) => [grade, here])).toEqual([["perennial", false], ["intermediate", true], ["unstable", false]]);
    expect(model.zones.map(({ from, to }) => [from, to])).toEqual([[0, 25], [25, 50], [50, 100]]);
    expect(model.ticks.map((tick) => tick.text)).toEqual(["metade: 10,1%", "bolsa: 20,2%"]);
    expect(model.marker.at).toBeCloseTo(35.2, 1);
    expect(model.summary).toBe("Estável até 10,1%, Intermediário até 20,2%, Instável acima. O segmento está em 14,2%.");
  });

  it("no serviço essencial são duas: não há zona de Intermediário", () => {
    const model = scaleModel(account({ essential: true, grade: "perennial", loss: 13.9 }));
    expect(model.zones.map(({ grade }) => grade)).toEqual(["perennial", "unstable"]);
    expect(model.ticks.map((tick) => tick.text)).toEqual(["bolsa: 20,2%"]);
    expect(model.summary).toBe("Por ser essencial, Estável até 20,2% e Instável acima. O segmento está em 13,9%.");
  });

  it("acima do dobro da média, a marca para no fim e diz que passou", () => {
    expect(scaleModel(account({ grade: "unstable", loss: 55 })).marker).toEqual({ at: 100, beyond: true });
  });

  it("o selo e o catálogo contam a mesma coisa", () => {
    expect(accountOf(calculatedOf("FORT3"))).toEqual(account({ companies: 3 }));
  });
});

describe("nas tabelas", () => {
  it("o histórico em poucas palavras, e o que ordena por ele", () => {
    expect(historyParts(calculatedOf("FORT3"))).toEqual({ count: "0 de 16 anos", effect: "sobe um degrau" });
    expect(historyParts(calculatedOf("ALFA4"))).toEqual({ count: "2 de 16 anos", effect: "não muda" });
    expect(historyParts(calculatedOf("BETA3"))).toEqual({ count: "5 de 16 anos", effect: "continua Instável" });
    expect(historyParts(calculatedOf("NOVA3"))).toEqual({ count: "6 anos", effect: "não entra na conta" });
    expect(historyParts(calculatedOf("AERF3"))).toEqual({ count: "nenhum ano", effect: "não entra na conta" });
    expect(historyShare(calculatedOf("ALFA4"))).toBe(0.125);
    // O curto não é zero prejuízo: vai para o fim nas duas direções.
    expect(historyShare(calculatedOf("NOVA3"))).toBeNull();
  });

  it("a calculada contra a do segmento, na linha empilhada", () => {
    expect(besideSegment(calculatedOf("FORT3"))).toBe("Um degrau acima do segmento (Intermediário), pelo histórico");
    expect(besideSegment(calculatedOf("GAMA11"))).toBe("Um degrau abaixo do segmento (Estável), pelo histórico");
    expect(besideSegment(calculatedOf("ALFA4"))).toBe("A mesma do segmento");
    expect(besideSegment(calculatedOf("NOVA3"))).toBe("A mesma do segmento: o histórico não entra na conta");
  });

  it("o título da comparação conta os segmentos acima da média", () => {
    expect(compareTitle(["unstable", "perennial", "unstable"], MARKET)).toBe("Em 2 dos 3 segmentos, a operação deu prejuízo em mais anos que a média da bolsa (20,2%)");
    expect(compareTitle(["perennial", "perennial"], MARKET)).toBe("Em nenhum dos 2 segmentos a operação deu prejuízo em mais anos que a média da bolsa (20,2%)");
    expect(gradeCounts(["unstable", "perennial", "unstable"])).toEqual(["1 Estável", "2 Instável"]);
  });

  it("os cortes, com os números de hoje ou só em palavras", () => {
    expect(cutsText(MARKET)).toBe(
      "Até metade da média da bolsa (hoje, até 10,1% dos anos): Estável. Até a média (20,2%): Intermediário. Acima dela: Instável. Num serviço essencial, é Estável até a média.",
    );
    expect(cutsText(null)).toBe("Até metade da média da bolsa: Estável. Até a média: Intermediário. Acima dela: Instável. Num serviço essencial, é Estável até a média.");
  });
});
