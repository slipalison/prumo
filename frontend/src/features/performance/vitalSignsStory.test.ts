import { describe, expect, it } from "vitest";
import type { AllocationPoint } from "../../api/allocationHistoryTypes";
import type { Risk } from "../../api/riskTypes";
import { createMoney } from "../../lib/money";
import { emptySummary, sampleSummary } from "../../test/incomeHandlers";
import { samplePerformance } from "../../test/performanceHandlers";
import { sampleRisk } from "../../test/riskHandlers";
import {
  concentrationSign,
  drawdownSign,
  goalSign,
  incomeSign,
  leadingGap,
  NO_VALUE,
  returnSign,
  vitalHeadline,
  volatilitySign,
} from "./vitalSignsStory";

/** Uma carteira FICTÍCIA de um mês: classes com fatia e meta, e os ativos. */
function point(
  date: string,
  classes: Array<[AllocationPoint["classes"][number]["asset_class"], number, number]>,
  assets: number[],
): AllocationPoint {
  return {
    date,
    classes: classes.map(([asset_class, percent, target_percent]) => ({ asset_class, percent, target_percent })),
    assets: assets.map((percent, i) => ({ asset_id: `a${i}`, percent })),
  };
}

const START = point("2025-11-28", [["fixed_income", 80, 40], ["br_stocks", 20, 60]], [80, 20]);
const NOW = point("2026-11-25", [["fixed_income", 60, 40], ["br_stocks", 40, 60]], [60, 40]);

/** A rentabilidade de 12 meses de exemplo: 9,6% contra 10% de CDI, a série cobrindo o ano. */
const twelveMonths = () =>
  samplePerformance({
    window: { from: "2025-11-25", to: "2026-11-25" },
    return_percent: 9.6,
    benchmarks: [{ code: "cdi", label: "CDI", return_percent: 10, as_of: "2026-11-25" }],
    points: [
      { date: "2025-11-25", portfolio: 0, benchmarks: { cdi: 0 } },
      { date: "2026-05-25", portfolio: 4, benchmarks: { cdi: 5 } },
      { date: "2026-11-25", portfolio: 9.6, benchmarks: { cdi: 10 } },
    ],
  });

describe("sinais vitais: rentabilidade × CDI", () => {
  it("o número é o percentual do CDI, a diferença composta vem escrita e o traço é a curva da carteira", () => {
    const sign = returnSign(twelveMonths());
    expect(sign.value).toBe("96% do CDI");
    expect(sign.compare).toMatchObject({ kind: "delta", reference: "do CDI", better: "up" });
    if (sign.compare?.kind !== "delta") throw new Error("sem comparação");
    expect(sign.compare.value).toBeCloseTo((1.096 / 1.1 - 1) * 100, 6);
    expect(sign.notes).toEqual(["+9,60% contra +10,00% do CDI"]);
    expect(sign.series).toEqual([0, 4, 9.6]);
    expect(sign.link).toEqual({ text: "Ver no gráfico de rentabilidade", panel: "painel-rentabilidade" });
  });

  it("carteira no negativo diz o próprio retorno (percentual do CDI negativo engana)", () => {
    const sign = returnSign({ ...twelveMonths(), return_percent: -3.2 });
    expect(sign.value).toBe("−3,20%");
  });

  it("sem o CDI publicado, o retorno e o aviso; série mais nova que o ano diz de quando ela começa", () => {
    const young = samplePerformance({ benchmarks: [{ code: "cdi", label: "CDI", return_percent: null, as_of: null }] });
    const sign = returnSign(young);
    expect(sign.value).toBe("+1,23%");
    expect(sign.compare).toBeNull();
    expect(sign.notes).toEqual(["O CDI do período ainda não foi publicado.", "a série começa em 23/11/2026"]);
  });

  it("sem dois fechamentos, diz o que falta e não desenha", () => {
    const sign = returnSign(samplePerformance({ window: { from: "2026-11-25", to: "2026-11-25" } }));
    expect(sign.value).toBe(NO_VALUE);
    expect(sign.notes).toEqual(["A rentabilidade aparece com dois fechamentos."]);
    expect(sign.series).toEqual([]);
  });
});

describe("sinais vitais: oscilação e queda (o /risk de 12 meses)", () => {
  it("a oscilação vem com a diferença em p.p. contra o Ibovespa, sem tom bom ou ruim", () => {
    const sign = volatilitySign(sampleRisk("12m"));
    expect(sign.value).toBe("8,4% ao ano");
    if (sign.compare?.kind !== "delta") throw new Error("sem comparação");
    expect(sign.compare).toMatchObject({ reference: "do Ibovespa", better: "none", note: "(17,9%)" });
    expect(sign.compare.value).toBeCloseTo(8.42 - 17.9, 6);
    expect(sign.compare.format(9.48)).toBe("9,5 p.p.");
    expect(sign.series.length).toBeGreaterThan(100);
  });

  it("sem o Ibovespa na janela, diz isso e fica só o número; histórico curto diz o que falta", () => {
    const base = sampleRisk("12m");
    const noIndex = volatilitySign({ ...base, benchmark: null });
    expect(noIndex.compare).toBeNull();
    expect(noIndex.notes).toContain("Ibovespa sem dado na janela.");
    const short = volatilitySign({
      ...base,
      portfolio: base.portfolio && { ...base.portfolio, volatility_percent: null, returns: 12 },
    });
    expect(short.value).toBe(NO_VALUE);
    expect(short.notes).toEqual(["A volatilidade precisa de 20 pregões de série (há 12)."]);
  });

  it("a queda é a distância de hoje até o pico da janela, com a maior queda ao lado", () => {
    const risk = sampleRisk("12m");
    const sign = drawdownSign(risk);
    const last = risk.drawdown_series.at(-1)?.portfolio ?? 0;
    expect(sign.value).toBe(last > -0.005 ? "No pico" : `−${Math.abs(last).toFixed(2).replace(".", ",")}%`);
    expect(sign.notes).toEqual(["a maior queda em 12 meses foi de 6,85%"]);
    expect(sign.baseline).toBe(0);
    expect(sign.series).toHaveLength(risk.drawdown_series.length);
  });

  it("no pico a carteira diz que renovou o pico; sem queda na janela, diz que não houve", () => {
    const base = sampleRisk("12m");
    const risk: Risk = {
      ...base,
      portfolio: base.portfolio && { ...base.portfolio, drawdown: null },
      drawdown_series: [
        { date: "2026-11-24", portfolio: -1, benchmark: null },
        { date: "2026-11-25", portfolio: 0, benchmark: null },
      ],
    };
    const sign = drawdownSign(risk);
    expect(sign.value).toBe("No pico");
    expect(sign.compare).toEqual({ kind: "text", text: "renovado em 25/11/2026" });
    expect(sign.notes).toEqual(["a carteira não teve queda em 12 meses"]);
  });

  it("sem série da carteira na curva, diz quantos pregões faltam", () => {
    const sign = drawdownSign({ ...sampleRisk("12m"), drawdown_series: [] });
    expect(sign.value).toBe(NO_VALUE);
    expect(sign.notes).toEqual(["A queda precisa de 20 pregões de série na janela."]);
  });
});

describe("sinais vitais: distância da meta e concentração (o /history/allocation)", () => {
  it("a soma é Σ|fatia − meta| ÷ 2, comparada com o começo, em palavras e sem seta", () => {
    const sign = goalSign([START, NOW]);
    // Começo: (40 + 40) / 2 = 40; hoje: (20 + 20) / 2 = 20.
    expect(sign.value).toBe("20,0 p.p.");
    expect(sign.compare).toEqual({ kind: "text", text: "20,0 p.p. abaixo de nov/2025" });
    expect(sign.notes).toEqual(["Renda Fixa está 20,0 p.p. acima da meta"]);
    expect(sign.series.filter((v) => v !== null)).toEqual([40, 20]);
  });

  it("um mês só: o número e o aviso, sem caminho; sem meta, diz para defini-la", () => {
    const one = goalSign([NOW]);
    expect(one.value).toBe("20,0 p.p.");
    expect(one.compare).toBeNull();
    expect(one.notes).toContain("O caminho aparece com fotos de dois meses.");
    const noGoal = goalSign([point("2026-11-25", [["fixed_income", 100, 0]], [100])]);
    expect(noGoal.value).toBe(NO_VALUE);
    expect(noGoal.notes).toEqual(["Sem metas por classe. Defina em Metas."]);
    expect(goalSign([]).notes).toEqual(["O histórico aparece quando a carteira tiver fotos de dois meses diferentes."]);
  });

  it("a classe mais longe da meta, no cartão e dentro da frase", () => {
    expect(leadingGap(NOW, "note")).toBe("Renda Fixa está 20,0 p.p. acima da meta");
    // Sem artigo: o nome da classe pode ser singular ou plural, feminino ou masculino.
    expect(leadingGap(NOW, "clause")).toBe("Renda Fixa está 20,0 p.p. acima da meta");
    const plural = point("2026-11-25", [["intl_stocks", 0, 30], ["fixed_income", 100, 70]], [100]);
    expect(leadingGap(plural, "note")).toBe("Ações Internacionais está 30,0 p.p. abaixo da meta");
    expect(leadingGap(plural, "clause")).toBe("Ações Internacionais está 30,0 p.p. abaixo da meta");
    expect(vitalHeadline({ allocation: [plural] })).toBe("Em 12 meses, Ações Internacionais está 30,0 p.p. abaixo da meta.");
    const onTarget = point("2026-11-25", [["fixed_income", 40, 40], ["br_stocks", 60, 60]], [40, 60]);
    expect(leadingGap(onTarget, "clause")).toBe("todas as classes com meta estão na meta");
  });

  it("a concentração é o número efetivo de ativos, contra o primeiro mês, sem seta", () => {
    const sign = concentrationSign([START, NOW]);
    // 80/20: 1 / (0,64 + 0,04) = 1,47; 60/40: 1 / (0,36 + 0,16) = 1,92.
    expect(sign.value).toBe("1,9 ativos");
    expect(sign.compare).toEqual({ kind: "text", text: "0,5 acima de nov/2025" });
    expect(sign.notes).toEqual(["de mesmo peso; a maior posição pesa 60,0%"]);
    expect(sign.series.filter((v) => v !== null)).toHaveLength(2);
  });

  it("um ativo só e a carteira sem foto", () => {
    const single = concentrationSign([point("2026-11-25", [["fixed_income", 100, 0]], [100])]);
    expect(single.value).toBe("1,0 ativo");
    expect(single.notes[0]).toBe("a carteira tem um ativo só");
    expect(concentrationSign([]).value).toBe(NO_VALUE);
  });
});

describe("sinais vitais: renda de 12 meses", () => {
  it("o valor passa pela máscara do olho; a diferença contra os 12 anteriores é em %", () => {
    const summary = { ...sampleSummary(), total_12m: 4600, total_prev_12m: 3900 };
    const rolling = [
      { month: "2026-10", total: 4000 },
      { month: "2026-11", total: 4600 },
    ];
    const shown = incomeSign(summary, rolling, createMoney(false));
    expect(shown.value).toMatch(/^R\$\s4,6\smil$/);
    expect(shown.compare).toMatchObject({ kind: "delta", reference: "dos 12 anteriores", better: "up" });
    if (shown.compare?.kind !== "delta") throw new Error("sem comparação");
    expect(shown.compare.value).toBeCloseTo(17.94, 1);
    expect(shown.series).toEqual([4000, 4600]);
    const hidden = incomeSign(summary, null, createMoney(true));
    expect(hidden.value).toBe("R$ ••••");
    expect(hidden.series).toEqual([]);
  });

  it("livro curto, janela anterior zerada e carteira sem proventos dizem o que falta", () => {
    const money = createMoney(false);
    expect(incomeSign({ ...sampleSummary(), total_prev_12m: null }, null, money).notes).toEqual([
      "O livro ainda não cobre os 12 meses anteriores.",
    ]);
    expect(incomeSign({ ...sampleSummary(), total_prev_12m: 0 }, null, money).notes).toEqual([
      "Não houve renda nos 12 meses anteriores.",
    ]);
    expect(incomeSign(emptySummary(), null, money).notes).toEqual(["Nenhum provento recebido em 12 meses."]);
  });
});

describe("sinais vitais: a frase do topo", () => {
  it("junta as regras de cada número, sem nota nem semáforo", () => {
    const text = vitalHeadline({ performance: twelveMonths(), risk: sampleRisk("12m"), allocation: [START, NOW] });
    expect(text).toMatch(
      /^Em 12 meses, a carteira rendeu 96% do CDI, oscilou menos da metade do Ibovespa e está \d,\d\d% abaixo do pico; Renda Fixa está 20,0 p\.p\. acima da meta\.$/,
    );
  });

  it("cada parte só entra se o dado existe", () => {
    expect(vitalHeadline({})).toBeNull();
    expect(vitalHeadline({ performance: twelveMonths() })).toBe("Em 12 meses, a carteira rendeu 96% do CDI.");
    expect(vitalHeadline({ allocation: [NOW] })).toBe("Em 12 meses, Renda Fixa está 20,0 p.p. acima da meta.");
    const falling = vitalHeadline({ performance: { ...twelveMonths(), return_percent: -3.2 } });
    expect(falling).toBe("Em 12 meses, a carteira caiu 3,20%.");
  });

  it("série mais nova que o ano diz desde quando; no pico, diz que está no pico", () => {
    expect(vitalHeadline({ performance: samplePerformance() })).toBe("Desde 23/11/2026, a carteira rendeu 1.215% do CDI.");
    const peak: Risk = {
      ...sampleRisk("12m"),
      drawdown_series: [{ date: "2026-11-25", portfolio: 0, benchmark: null }],
    };
    expect(vitalHeadline({ risk: peak })).toMatch(/está no pico\.$/);
  });
});
