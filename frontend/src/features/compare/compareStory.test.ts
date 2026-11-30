import { describe, expect, it } from "vitest";
import type { CompareReturns } from "../../api/compareTypes";
import { sampleReturns } from "../../test/compareHandlers";
import { returnsSubtitle, returnsTitle, spanPhrase } from "./compareStory";

/** A rentabilidade fictícia: ITSA4 +7,50%, KNRI11 +12,50%, HGLG11 +17,50%, carteira +6,00%, CDI +4,50%, Ibovespa +2,00%. */
const sample = (keys: string[], query = "period=12m&portfolio=true&benchmarks=cdi,ibov") =>
  sampleReturns(keys, new URLSearchParams(query));

const without = (data: CompareReturns, key: string): CompareReturns => ({
  ...data,
  series: data.series.map((curve) =>
    curve.key === key ? { ...curve, values: curve.values.map(() => null), return_percent: null, reason: "no_index_data" as const } : curve,
  ),
});

describe("returnsTitle", () => {
  it("a faixa dos ativos e o CDI, sem nomear o melhor", () => {
    const title = returnsTitle(sample(["ITSA4", "KNRI11", "HGLG11"]));
    expect(title).toBe("Em 12 meses, os 3 ativos ficaram entre +7,50% e +17,50%; o CDI, +4,50%");
    expect(title).not.toMatch(/HGLG11|melhor|maior/);
  });

  it("sem o CDI, a referência é a carteira; sem as duas, só a faixa", () => {
    expect(returnsTitle(sample(["ITSA4", "KNRI11"], "period=12m&portfolio=true&benchmarks=ibov"))).toBe(
      "Em 12 meses, os 2 ativos ficaram entre +7,50% e +12,50%; a sua carteira, +6,00%",
    );
    expect(returnsTitle(without(sample(["ITSA4", "KNRI11"]), "cdi"))).toMatch(/; a sua carteira, \+6,00%$/);
    expect(returnsTitle(sample(["ITSA4", "KNRI11"], "period=12m&benchmarks=ibov"))).toBe(
      "Em 12 meses, os 2 ativos ficaram entre +7,50% e +12,50%",
    );
  });

  it("um ativo só: o que ele fez, subindo ou caindo", () => {
    expect(returnsTitle(sample(["ITSA4"]))).toBe("ITSA4 rendeu +7,50% em 12 meses; o CDI, +4,50%");
    const data = sample(["ITSA4"]);
    const fell = { ...data, series: data.series.map((c) => (c.key === "ITSA4" ? { ...c, return_percent: -3.2 } : c)) };
    expect(returnsTitle(fell)).toBe("ITSA4 caiu 3,20% em 12 meses; o CDI, +4,50%");
  });

  it("ativos com o mesmo retorno; ativo sem linha fica de fora", () => {
    const data = sample(["ITSA4", "KNRI11"]);
    const same = { ...data, series: data.series.map((c) => (c.kind === "asset" ? { ...c, return_percent: 5 } : c)) };
    expect(returnsTitle(same)).toBe("Em 12 meses, os 2 ativos renderam +5,00%; o CDI, +4,50%");
    expect(returnsTitle(without(data, "KNRI11"))).toBe("ITSA4 rendeu +7,50% em 12 meses; o CDI, +4,50%");
  });

  it("sem nenhum ativo com linha, só o rótulo", () => {
    expect(returnsTitle(without(sample(["ITSA4"]), "ITSA4"))).toBe("Rentabilidade comparada");
  });
});

describe("spanPhrase e returnsSubtitle", () => {
  it("o período pelo chip; em Máximo e com o início igualado, desde a data", () => {
    expect(spanPhrase(sample(["ITSA4"], "period=ytd"))).toBe("no ano");
    expect(spanPhrase(sample(["ITSA4"], "period=1m"))).toBe("em 1 mês");
    expect(spanPhrase(sample(["ITSA4"], "period=max"))).toBe("desde 15/01/2026");
    expect(spanPhrase(sample(["ITSA4"], "period=12m&align_start=true"))).toBe("desde 15/01/2026");
  });

  it("o subtítulo diz as datas e o que entra na conta", () => {
    expect(returnsSubtitle(sample(["ITSA4"]))).toBe("Retorno acumulado de 15/01/2026 a 15/06/2026, só o preço dos ativos");
    expect(returnsSubtitle(sample(["ITSA4"], "period=12m&total_return=true&align_start=true"))).toBe(
      "Retorno acumulado de 15/01/2026 a 15/06/2026, com o início igualado, com proventos brutos reinvestidos na data ex",
    );
  });
});
