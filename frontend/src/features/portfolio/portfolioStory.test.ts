import { describe, expect, it } from "vitest";
import type { ClassSummary } from "../../api/types";
import type { CompositionNode } from "../../lib/composition";
import type { SectorSlice } from "../../lib/sectors";
import {
  classGaps,
  classOrder,
  compositionTitle,
  gapPhrase,
  goalLeads,
  goalTitle,
  isOnTarget,
  planTitle,
  points,
  sectorSubtitle,
  sectorTitle,
  shareTitle,
  summedGap,
  type ClassShare,
} from "./portfolioStory";

const share = (assetClass: ClassShare["assetClass"], current: number, target: number): ClassShare => ({ assetClass, current, target });

describe("distância até a meta", () => {
  it("escreve os p.p. com uma casa, sem sinal, e diz o sentido; até 0,5 p.p. é na meta", () => {
    expect(points(-7)).toBe("7,0 p.p.");
    expect(gapPhrase(34.76)).toBe("34,8 p.p. acima");
    expect(gapPhrase(-7)).toBe("7,0 p.p. abaixo");
    expect(gapPhrase(0.5)).toBe("na meta");
    expect(gapPhrase(-0.5)).toBe("na meta");
    expect(gapPhrase(0.51)).toBe("0,5 p.p. acima");
    expect(isOnTarget(-0.49)).toBe(true);
  });

  it("ordena da mais longe para a mais perto e deixa de fora a classe sem meta e sem valor", () => {
    const gaps = classGaps([share("br_stocks", 23, 30), share("us_reits", 0, 0), share("fixed_income", 69.8, 35), share("crypto", 2, 0)]);
    expect(gaps.map((g) => [g.assetClass, Number(g.gap.toFixed(1))])).toEqual([
      ["fixed_income", 34.8],
      ["br_stocks", -7],
      ["crypto", 2],
    ]);
  });
});

describe("a distância da carteira inteira", () => {
  it("é a metade da soma das distâncias: o que está em classes acima da meta", () => {
    expect(summedGap([share("fixed_income", 60, 40), share("br_stocks", 30, 30), share("br_reits", 10, 30)])).toBe(20);
    // Meta zero com dinheiro conta; classe sem meta e sem valor, não.
    expect(summedGap([share("fixed_income", 90, 100), share("crypto", 10, 0), share("us_reits", 0, 0)])).toBe(10);
    expect(summedGap([share("fixed_income", 60, 60), share("br_stocks", 40, 40)])).toBe(0);
  });
});

describe("as classes que o título cita", () => {
  it("são as que o desenho destaca: a mais longe e, longe no sentido oposto, a outra", () => {
    const names = (classes: ClassShare[]) => goalLeads(classes).map((lead) => lead.assetClass);
    expect(names([share("fixed_income", 60, 40), share("br_stocks", 15, 20), share("br_reits", 25, 40)])).toEqual(["fixed_income", "br_reits"]);
    expect(names([share("fixed_income", 45, 40), share("br_stocks", 27, 30), share("br_reits", 28, 30)])).toEqual(["fixed_income"]);
    expect(names([share("fixed_income", 50.4, 50), share("br_stocks", 49.6, 50)])).toEqual([]);
  });
});

describe("goalTitle", () => {
  it("a classe mais longe e, com outra a 5 p.p. ou mais no sentido oposto, ela também", () => {
    expect(goalTitle([share("fixed_income", 69.8, 35), share("intl_stocks", 0, 20), share("br_stocks", 23, 30)])).toBe(
      "Renda Fixa está 34,8 p.p. acima da meta; Ações Internacionais, 20,0 p.p. abaixo",
    );
  });

  it("a segunda classe só entra no sentido oposto e a partir de 5 p.p.", () => {
    expect(goalTitle([share("fixed_income", 49, 35), share("br_stocks", 26, 30), share("br_reits", 25, 35)])).toBe(
      "Renda Fixa está 14,0 p.p. acima da meta; Fundos Imobiliários, 10,0 p.p. abaixo",
    );
    expect(goalTitle([share("fixed_income", 40, 35), share("br_stocks", 26, 30), share("br_reits", 34, 35)])).toBe(
      "Renda Fixa está 5,0 p.p. acima da meta",
    );
    // Abaixo da meta, a segunda que está acima.
    expect(goalTitle([share("br_stocks", 10, 30), share("fixed_income", 60, 40)])).toBe(
      "Ações Nacionais está 20,0 p.p. abaixo da meta; Renda Fixa, 20,0 p.p. acima",
    );
  });

  it("todas a até 0,5 p.p.: na meta", () => {
    expect(goalTitle([share("br_stocks", 30.4, 30), share("fixed_income", 69.6, 70)])).toBe("Todas as classes estão na meta");
  });

  it("sem meta nenhuma, ou sem classe para medir, não inventa conclusão", () => {
    expect(goalTitle([share("br_stocks", 50, 0), share("fixed_income", 50, 0)])).toBeNull();
    expect(goalTitle([])).toBeNull();
  });
});

describe("planTitle", () => {
  const plan = (assetClass: ClassShare["assetClass"], target: number, before: number, after: number) => ({ assetClass, target, before, after });

  it("conta as classes que ficam mais perto da meta e a que segue mais longe", () => {
    expect(
      planTitle([
        plan("br_stocks", 30, 23.31, 24.37),
        plan("br_reits", 10, 5.36, 6.43),
        plan("intl_stocks", 20, 0, 0),
        plan("us_reits", 0, 0, 0),
        plan("crypto", 5, 0.58, 1.78),
        plan("fixed_income", 35, 70.76, 67.42),
      ]),
    ).toBe("O aporte aproxima 4 classes da meta; Renda Fixa segue 32,4 p.p. acima");
  });

  it("uma classe só, no singular", () => {
    expect(planTitle([plan("br_stocks", 50, 40, 45), plan("fixed_income", 50, 60, 55.2)])).toBe(
      "O aporte aproxima 2 classes da meta; Renda Fixa segue 5,2 p.p. acima",
    );
    expect(planTitle([plan("br_stocks", 50, 40, 45), plan("fixed_income", 50, 60, 60)])).toBe(
      "O aporte aproxima 1 classe da meta; Renda Fixa segue 10,0 p.p. acima",
    );
  });

  it("nenhuma mais perto, ou todas na meta depois", () => {
    expect(planTitle([plan("br_stocks", 50, 40, 40), plan("fixed_income", 50, 60, 60)])).toBe(
      "Este aporte não aproxima nenhuma classe da meta; Ações Nacionais segue 10,0 p.p. abaixo",
    );
    expect(planTitle([plan("br_stocks", 50, 45, 50.2), plan("fixed_income", 50, 55, 49.8)])).toBe(
      "Com este aporte, todas as classes ficam na meta",
    );
  });

  it("sem meta, sem conclusão", () => {
    expect(planTitle([plan("br_stocks", 0, 40, 45)])).toBeNull();
    expect(planTitle([])).toBeNull();
  });
});

describe("shareTitle", () => {
  it("a maior parte da carteira, com o momento quando há", () => {
    const shares = [
      { assetClass: "br_stocks" as const, share: 23.3 },
      { assetClass: "fixed_income" as const, share: 70.8 },
    ];
    expect(shareTitle(shares)).toBe("Renda Fixa é 70,8% da carteira");
    expect(shareTitle(shares, "depois do aporte")).toBe("Renda Fixa é 70,8% da carteira depois do aporte");
    expect(shareTitle([{ assetClass: "br_stocks", share: 0 }])).toBeNull();
    expect(shareTitle([])).toBeNull();
  });
});

describe("sectorTitle", () => {
  const slice = (label: string, percent: number, kind: SectorSlice["kind"] = "sector"): SectorSlice => ({
    key: label,
    label,
    value: percent,
    percent,
    color: "",
    kind,
  });

  it("o maior setor e a parte dele na classe; 'Sem setor' e 'Outros' não são setor", () => {
    expect(sectorTitle([slice("Tijolo", 55.4), slice("Papel", 30), slice("Sem setor", 14.6, "none")], "br_reits")).toBe(
      "Tijolo é 55,4% dos Fundos Imobiliários",
    );
    expect(sectorTitle([slice("Financeiro", 100)], "br_stocks")).toBe("Financeiro é 100,0% das Ações Nacionais");
    expect(sectorTitle([slice("Sem setor", 100, "none")], "br_stocks")).toBeNull();
  });

  it("o subtítulo diz o que se mede", () => {
    expect(sectorSubtitle("br_reits")).toBe("Parte de cada tipo de fundo no valor dos Fundos Imobiliários");
    expect(sectorSubtitle("br_stocks")).toBe("Parte de cada setor no valor das Ações Nacionais");
  });
});

describe("compositionTitle", () => {
  const node = (id: string, label: string, column: number, value: number, kind: CompositionNode["kind"] = "asset"): CompositionNode => ({
    id,
    label,
    value,
    percent: value,
    column,
    parent: null,
    assetClass: null,
    kind,
    assets: 1,
  });

  it("o maior item do último nível, sem 'Outros' nem 'Sem setor'", () => {
    expect(
      compositionTitle([
        node("root", "Carteira", 0, 100, "root"),
        node("c", "Renda Fixa", 1, 70, "class"),
        node("s", "Sem setor", 2, 70, "group"),
        node("o", "Outros (3)", 2, 10, "others"),
        node("f", "Financeiro", 2, 20, "group"),
      ]),
    ).toBe("Financeiro é 20,0% da carteira");
  });

  it("sem item, nada", () => {
    expect(compositionTitle([node("root", "Carteira", 0, 100, "root")])).toBeNull();
    expect(compositionTitle([])).toBeNull();
  });
});

describe("classOrder", () => {
  const summary = (asset_class: ClassSummary["asset_class"], current_percent: number, target_percent: number, asset_count: number) =>
    ({ asset_class, current_percent, target_percent, asset_count, current_value: current_percent, eligible: true }) as ClassSummary;

  it("da mais longe para a mais perto; com meta e sem ativo, no fim; sem meta e sem ativo, fora", () => {
    const order = classOrder([
      summary("br_stocks", 23, 30, 1),
      summary("intl_stocks", 0, 20, 0),
      summary("us_reits", 0, 0, 0),
      summary("fixed_income", 70, 35, 1),
      summary("br_reits", 7, 10, 3),
    ]);
    expect(order.map((c) => c.asset_class)).toEqual(["fixed_income", "br_stocks", "br_reits", "intl_stocks"]);
  });
});
