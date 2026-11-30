import { describe, expect, it } from "vitest";
import type { Performance } from "../../../api/performanceTypes";
import type { Portfolio } from "../../../api/types";
import { createMoney } from "../../../lib/money";
import { samplePerformance } from "../../../test/performanceHandlers";
import { defaultAssets, defaultChecklists, defaultGoals, toPortfolio } from "../../../test/fixtures";
import { buildShareCard, DEFAULT_SHARE_OPTIONS, MAX_TITLE_LENGTH, type ShareInput, type ShareOptions } from "./shareCard";
import { renderShareCardSvg } from "./shareCardSvg";

/** A carteira FICTÍCIA dos testes (~R$ 120 mil; Renda Fixa 70,8% contra a meta de 35%). */
const portfolio = (): Portfolio => toPortfolio(defaultAssets(), defaultGoals(), defaultChecklists());

const NOW = new Date("2026-11-30T15:00:00Z");

function input(overrides: Partial<Omit<ShareInput, "options">> & { options?: Partial<ShareOptions> } = {}): ShareInput {
  const { options, ...rest } = overrides;
  return {
    portfolio: portfolio(),
    performance: samplePerformance(),
    money: createMoney(false),
    now: NOW,
    ...rest,
    options: { ...DEFAULT_SHARE_OPTIONS, ...options },
  };
}

/** Tudo que o cartão diz, em texto: o modelo e o SVG, para provar que um R$ não escapa por nenhum dos dois. */
function everything(card: ReturnType<typeof buildShareCard>): string {
  return JSON.stringify(card) + renderShareCardSvg(card, "").svg;
}

describe("buildShareCard: o que o cartão diz", () => {
  it("o título da composição é a distância da meta, a mesma conclusão da tela", () => {
    const card = buildShareCard(input());
    expect(card.classes.title).toBe("Renda Fixa está 35,8 p.p. acima da meta; Ações Internacionais, 20,0 p.p. abaixo");
    expect(card.reference).toBe("Posição em 25/11/2026");
  });

  it("uma linha por classe, da mais longe da meta para a mais perto, com fatia, meta e distância escritas", () => {
    const { rows } = buildShareCard(input()).classes;
    expect(rows.map((r) => r.label)).toEqual([
      "Renda Fixa",
      "Ações Nacionais",
      "Fundos Imobiliários",
      "Criptomoedas",
      "Ações Internacionais",
    ]);
    expect(rows[0]).toMatchObject({ currentText: "70,8%", targetText: "Meta 35,0%", gapText: "35,8 p.p. acima", valueText: null });
    expect(rows.at(-1)).toMatchObject({ currentText: "0,0%", gapText: "20,0 p.p. abaixo" });
  });

  it("por padrão só percentuais: nenhum R$ no modelo nem no SVG", () => {
    const card = buildShareCard(input());
    expect(card.showsValues).toBe(false);
    expect(card.patrimony).toBeNull();
    expect(everything(card)).not.toContain("R$");
  });

  it("com os valores ligados e o olho aberto, o patrimônio e o valor de cada classe entram", () => {
    const card = buildShareCard(input({ options: { showValues: true } }));
    expect(card.showsValues).toBe(true);
    expect(card.patrimony).toMatch(/^R\$\s120\.132,23$/);
    expect(card.classes.rows[0]?.valueText).toMatch(/^R\$/);
    expect(everything(card)).toContain("R$");
    expect(card.description).toContain("Patrimônio R$");
  });

  it("com o olho fechado R$ nunca sai, nem com a opção ligada, e a máscara também não", () => {
    const card = buildShareCard(input({ money: createMoney(true), options: { showValues: true, showAssets: true } }));
    expect(card.showsValues).toBe(false);
    const all = everything(card);
    expect(all).not.toContain("R$");
    expect(all).not.toContain("•");
    expect(card.description).not.toContain("R$");
  });

  it("os ativos, quando pedidos: só os que a pessoa tem, do maior para o menor, em % da carteira", () => {
    const base = portfolio();
    const card = buildShareCard(input({ options: { showAssets: true } }));
    const fiis = card.classes.rows.find((r) => r.assetClass === "br_reits");
    const owned = base.assets.filter((a) => a.asset_class === "br_reits" && a.current_value > 0);
    expect(fiis?.assets).toHaveLength(owned.length);
    const percents = fiis?.assets.map((a) => a.percent) ?? [];
    expect(percents).toEqual([...percents].sort((a, b) => b - a));
    expect(fiis?.assets[0]?.text).toMatch(/^\d+,\d%$/);
    expect(card.classes.subtitle).toContain("ativos em % da carteira");
    expect(buildShareCard(input()).classes.rows.every((r) => r.assets.length === 0)).toBe(true);
  });

  it("ativo sem valor (ainda não comprado) fica fora da lista, e nome comprido é cortado", () => {
    const base = portfolio();
    const [first, ...rest] = base.assets;
    if (!first) throw new Error("a carteira de teste tem ativos");
    const long = {
      ...first,
      asset_class: "crypto" as const,
      symbol: null,
      display_name: "Fundo de Investimento com um Nome Muito Comprido",
      current_value: 900,
    };
    const wish = { ...first, asset_class: "crypto" as const, symbol: "ZERO", current_value: 0 };
    const card = buildShareCard(input({ portfolio: { ...base, assets: [long, wish, ...rest] }, options: { showAssets: true } }));
    const names = card.classes.rows.find((r) => r.assetClass === "crypto")?.assets.map((a) => a.name) ?? [];
    expect(names).not.toContain("ZERO");
    const cut = names.find((n) => n.startsWith("Fundo"));
    expect(cut).toHaveLength(22);
    expect(cut).toMatch(/…$/);
  });

  it("sem meta em nenhuma classe, o título é a maior classe e as linhas não falam de meta", () => {
    const base = portfolio();
    const noGoals = { ...base, classes: base.classes.map((c) => ({ ...c, target_percent: 0 })) };
    const card = buildShareCard(input({ portfolio: noGoals }));
    expect(card.classes.title).toBe("Renda Fixa é 70,8% da carteira");
    expect(card.classes.showTargets).toBe(false);
    expect(card.classes.subtitle).toBe("Fatia de cada classe na carteira");
    expect(card.classes.rows.every((r) => r.targetText === "" && r.gapText === "")).toBe(true);
  });

  it("classe sem meta, entre classes com meta, diz 'Sem meta' e não leva a marca da meta", () => {
    const base = portfolio();
    const classes = base.classes.map((c) => (c.asset_class === "crypto" ? { ...c, target_percent: 0 } : c));
    const row = buildShareCard(input({ portfolio: { ...base, classes } })).classes.rows.find((r) => r.assetClass === "crypto");
    expect(row).toMatchObject({ targetText: "Sem meta", gapText: "", hasTarget: false });
  });

  it("todas as classes na meta: a conclusão diz isso", () => {
    const base = portfolio();
    const onTarget = { ...base, classes: base.classes.map((c) => ({ ...c, target_percent: c.current_percent })) };
    expect(buildShareCard(input({ portfolio: onTarget })).classes.title).toBe("Todas as classes estão na meta");
  });

  it("sem classe nenhuma para contar, o título só diz o que o cartão mostra", () => {
    const base = portfolio();
    const empty = { ...base, classes: base.classes.map((c) => ({ ...c, target_percent: 0, current_percent: 0, asset_count: 0 })) };
    expect(buildShareCard(input({ portfolio: empty })).classes.title).toBe("Composição da carteira por classe");
  });

  it("a rentabilidade de 12 meses contra o CDI: título-conclusão e duas barras com o sinal escrito", () => {
    const card = buildShareCard(input());
    expect(card.returns?.title).toBe("A carteira rendeu 1.215% do CDI desde 23/11/2026");
    expect(card.returns?.subtitle).toBe("Rentabilidade acumulada, de 23/11/2026 a 25/11/2026");
    expect(card.returns?.bars).toEqual([
      { key: "portfolio", label: "Carteira", value: 1.2345, text: "+1,23%" },
      { key: "cdi", label: "CDI", value: 0.1016, text: "+0,10%" },
    ]);
  });

  it("carteira no negativo: a queda com o CDI ao lado, sem razão sobre o CDI", () => {
    const card = buildShareCard(input({ performance: samplePerformance({ return_percent: -2.5 }) }));
    expect(card.returns?.title).toBe("A carteira caiu 2,50% desde 23/11/2026; o CDI rendeu +0,10%");
    expect(card.returns?.bars[0]?.text).toBe("−2,50%");
  });

  it("sem CDI publicado, só a barra da carteira", () => {
    const perf: Performance = samplePerformance({ benchmarks: [{ code: "cdi", label: "CDI", return_percent: null, as_of: null }] });
    expect(buildShareCard(input({ performance: perf })).returns?.bars.map((b) => b.key)).toEqual(["portfolio"]);
  });

  it("sem série para medir (vazia, sendo refeita, um fechamento só), a parte da rentabilidade some", () => {
    expect(buildShareCard(input({ performance: null })).returns).toBeNull();
    expect(buildShareCard(input({ performance: samplePerformance({ rebuilding_since: "2026-11-20" }) })).returns).toBeNull();
    expect(buildShareCard(input({ performance: samplePerformance({ return_percent: null }) })).returns).toBeNull();
    expect(buildShareCard(input({ performance: samplePerformance({ window: null }) })).returns).toBeNull();
    const oneDay = samplePerformance({ window: { from: "2026-11-25", to: "2026-11-25" } });
    expect(buildShareCard(input({ performance: oneDay })).returns).toBeNull();
  });

  it("o título próprio é aparado e cortado; sem ele não há linha de título", () => {
    expect(buildShareCard(input({ options: { title: "   Carteira de longo prazo  " } })).customTitle).toBe("Carteira de longo prazo");
    expect(buildShareCard(input({ options: { title: "x".repeat(80) } })).customTitle).toHaveLength(MAX_TITLE_LENGTH);
    expect(buildShareCard(input()).customTitle).toBe("");
  });

  it("a data de referência é a das cotações; sem cotação, a de hoje", () => {
    const base = portfolio();
    expect(buildShareCard(input({ portfolio: { ...base, quotes_updated_at: null } })).reference).toBe("Posição em 30/11/2026");
  });

  it("nada de nome nem e-mail: o cartão só carrega o que a carteira e a pessoa escreveram", () => {
    const text = JSON.stringify(buildShareCard(input({ options: { showAssets: true, showValues: true } })));
    expect(text).not.toMatch(/@|e-mail|email/i);
  });

  it("o texto alternativo conta o cartão inteiro, começando pela conclusão", () => {
    const { description } = buildShareCard(input({ options: { title: "Minha carteira" } }));
    expect(description.startsWith("Minha carteira. Posição em 25/11/2026. Renda Fixa está 35,8 p.p. acima da meta")).toBe(true);
    expect(description).toContain("Renda Fixa: 70,8% da carteira, Meta 35,0%, 35,8 p.p. acima");
    expect(description).toContain("Carteira +1,23%; CDI +0,10%");
    expect(description.endsWith("compra nem venda.")).toBe(true);
  });
});
