import { describe, expect, it } from "vitest";
import { demoResults, label, percent, quarters, sampleCompany } from "../../test/resultsHandlers";
import {
  growthSubtitle,
  growthTally,
  growthTitle,
  newestIsRecord,
  recordSubtitle,
  recordTitle,
  resultsSummary,
  type StoryEntry,
} from "./resultsStory";

/** As cinco empresas fictícias da demonstração (holding, indústria, banco, varejo, mineradora). */
const DEMO: StoryEntry[] = demoResults().flatMap((asset) =>
  asset.kind === "company" && asset.company ? [{ symbol: asset.symbol, company: asset.company }] : [],
);

const grown = (symbol: string): StoryEntry => ({ symbol, company: sampleCompany() });
const shrunk = (symbol: string): StoryEntry => ({
  symbol,
  company: sampleCompany({
    year_ago: { period_end: "2025-09-30", top_line: percent(-0.1), net_income: percent(-0.2), net_margin_points: { value: 0, gap: null } },
  }),
});

describe("growthTally", () => {
  it("conta quem subiu as duas linhas; saiu do prejuízo conta como lucro maior", () => {
    const tally = growthTally(DEMO, "year_ago");
    expect(tally.judged).toHaveLength(5);
    expect(tally.both).toBe(4);
    expect(tally.leftLoss).toEqual(["VARE3"]);
    expect(tally.enteredLoss).toEqual([]);
  });

  it("deixa fora quem não tem a comparação ou não tem como dizer", () => {
    const missing: StoryEntry = { symbol: "SEMB3", company: sampleCompany({ year_ago: null }) };
    const noBase: StoryEntry = {
      symbol: "ZERO3",
      company: sampleCompany({
        year_ago: { period_end: "2025-09-30", top_line: percent(0.1), net_income: label("no_base"), net_margin_points: { value: null, gap: null } },
      }),
    };
    expect(growthTally([grown("INDU3"), missing, noBase], "year_ago").judged).toHaveLength(1);
  });
});

describe("growthTitle", () => {
  it("quantas aumentaram lucro e receita, no modo escolhido, sem nomear a melhor", () => {
    expect(growthTitle(DEMO, "year_ago")).toBe("4 de 5 empresas aumentaram lucro e receita contra um ano antes");
    expect(growthTitle(DEMO, "previous_quarter")).toBe("4 de 5 empresas aumentaram lucro e receita contra o trimestre anterior");
  });

  it("todas, nenhuma e uma no singular", () => {
    expect(growthTitle([grown("A3"), grown("B3")], "year_ago")).toBe("As 2 empresas aumentaram lucro e receita contra um ano antes");
    expect(growthTitle([shrunk("A3"), shrunk("B3")], "year_ago")).toBe("Nenhuma das 2 empresas aumentou lucro e receita contra um ano antes");
    expect(growthTitle([grown("A3"), shrunk("B3")], "year_ago")).toBe("1 de 2 empresas aumentou lucro e receita contra um ano antes");
  });

  it("uma empresa só: as duas variações escritas, com o rótulo do prejuízo", () => {
    expect(growthTitle([grown("INDU3")], "year_ago")).toBe("INDU3: lucro +25,0% e receita +25,0% contra um ano antes");
    const vare = DEMO.filter((entry) => entry.symbol === "VARE3");
    expect(growthTitle(vare, "year_ago")).toBe("VARE3: saiu do prejuízo e receita +9,3% contra um ano antes");
  });

  it("sem empresa comparável, só o rótulo", () => {
    expect(growthTitle([], "year_ago")).toBe("Lucro × receita");
    expect(growthTitle([{ symbol: "A3", company: sampleCompany({ previous_quarter: null }) }], "previous_quarter")).toBe("Lucro × receita");
  });

  it("o subtítulo diz o que se mede e contra o quê", () => {
    expect(growthSubtitle("year_ago")).toBe(
      "Variação do lucro (horizontal) e da receita (vertical) contra um ano antes; bolha = peso na carteira",
    );
  });
});

describe("resultsSummary", () => {
  it("a resposta do topo, contra um ano antes, cita quem saiu ou entrou no prejuízo", () => {
    expect(resultsSummary(DEMO)).toBe(
      "No trimestre mais novo, 4 de 5 empresas aumentaram lucro e receita contra um ano antes; VARE3 saiu do prejuízo.",
    );
    const entered: StoryEntry = {
      symbol: "QUEB3",
      company: sampleCompany({
        year_ago: { period_end: "2025-09-30", top_line: percent(0.05), net_income: label("entered_loss"), net_margin_points: { value: null, gap: null } },
      }),
    };
    expect(resultsSummary([grown("A3"), grown("B3"), entered])).toBe(
      "No trimestre mais novo, 2 de 3 empresas aumentaram lucro e receita contra um ano antes; QUEB3 entrou no prejuízo.",
    );
  });

  it("uma empresa só e nenhuma", () => {
    expect(resultsSummary([grown("INDU3")])).toBe("INDU3: lucro +25,0% e receita +25,0% contra um ano antes, no trimestre mais novo.");
    expect(resultsSummary([])).toBeNull();
  });
});

describe("oito trimestres", () => {
  it("o mais novo é o maior quando nenhum outro passa dele (empate conta); prejuízo nunca", () => {
    expect(newestIsRecord(quarters([[10, 1], [10, 2], [10, 3]]))).toBe(true);
    expect(newestIsRecord(quarters([[10, 3], [10, 1], [10, 3]]))).toBe(true);
    expect(newestIsRecord(quarters([[10, 3], [10, 1], [10, 2]]))).toBe(false);
    expect(newestIsRecord(quarters([[10, -3], [10, -1]]))).toBe(false);
    expect(newestIsRecord(quarters([[10, 3]]))).toBeNull();
  });

  it("o título conta em quantas empresas o destaque é o maior lucro do período", () => {
    expect(recordTitle(DEMO)).toBe("4 de 5 com o maior lucro no trimestre mais novo");
    expect(recordTitle(DEMO.slice(0, 2))).toBe("Todas as 2 com o maior lucro no trimestre mais novo");
    const mine = DEMO.filter((entry) => entry.symbol === "MINE3");
    expect(recordTitle([...mine, ...mine])).toBe("Nenhuma das 2 com o maior lucro no trimestre mais novo");
    expect(recordTitle(mine)).toBe("MINE3: trimestre mais novo abaixo do maior lucro");
    expect(recordTitle(DEMO.slice(0, 1))).toBe("ITSA4 com o maior lucro no trimestre mais novo");
    expect(recordTitle([])).toBe("Lucro por trimestre");
  });

  it("o subtítulo diz o período", () => {
    expect(recordSubtitle(DEMO)).toBe("Lucro líquido por trimestre, de 4T24 a 3T26");
    expect(recordSubtitle([{ symbol: "A3", company: sampleCompany({ quarters: quarters([[10, 1]]) }) }])).toBe(
      "Lucro líquido por trimestre",
    );
    expect(recordSubtitle([])).toBe("Lucro líquido por trimestre");
  });
});
