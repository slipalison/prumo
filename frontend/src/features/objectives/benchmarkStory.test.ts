import { describe, expect, it } from "vitest";
import type { BenchmarkEffect, BenchmarkObjective } from "../../api/benchmarkTypes";
import { createMoney, MASK_BRL } from "../../lib/money";
import { emptyWindow, sampleBenchmark, sampleBreakEven, sampleHistory, sampleWindow } from "../../test/benchmarkHandlers";
import * as story from "./benchmarkStory";

const money = createMoney(false);
const hidden = createMoney(true);
const TODAY = "2026-12-06";

function ibov(overrides: Partial<BenchmarkObjective> = {}): BenchmarkObjective {
  return sampleBenchmark({ id: "b-ibov", index_code: "ibov", index_label: "Ibovespa", rule: "spread", value: 0, ...overrides });
}

function effect(overrides: Partial<BenchmarkEffect> = {}): BenchmarkEffect {
  return {
    objective_id: "b-1",
    scope: "portfolio",
    index_code: "cdi",
    index_label: "CDI",
    rule: "percent_of",
    value: 110,
    break_even_before: sampleBreakEven({ fixed_share_percent: 40, rest_needed_percent: 14.83 }),
    break_even_after: sampleBreakEven({ fixed_share_percent: 35, rest_needed_percent: 14.5 }),
    ...overrides,
  };
}

describe("nomes e alvo", () => {
  it("escreve o alvo com e sem artigo", () => {
    expect(story.targetName("cdi", "percent_of", 110)).toBe("110% do CDI");
    expect(story.targetName("cdi", "percent_of", 102.5)).toBe("102,5% do CDI");
    expect(story.targetName("ipca", "spread", 6)).toBe("IPCA + 6% ao ano");
    expect(story.targetName("cdi", "spread", -1)).toBe("CDI − 1% ao ano");
    expect(story.targetName("ibov", "spread", 0)).toBe("Ibovespa");
    expect(story.benchmarkName(sampleBenchmark())).toBe("Ganhar de 110% do CDI");
    expect(story.benchmarkName(ibov())).toBe("Ganhar do Ibovespa");
    expect(story.theTarget(ibov())).toBe("o Ibovespa");
    expect(story.theTarget(sampleBenchmark())).toBe("110% do CDI");
    expect(story.ofTarget(ibov({ index_code: "ipca", value: 6 }))).toBe("do IPCA + 6% ao ano");
    expect(story.indexLabel("sp500_brl")).toBe("S&P 500 em reais");
    expect(story.indexLabel("xyz" as never)).toBe("xyz");
    expect(story.windowLabel("since_created")).toBe("Desde que criou");
    expect(story.windowLabel("xyz" as never)).toBe("xyz");
    expect(story.windowPhrase("12m")).toBe("nos últimos 12 meses");
    expect(story.windowPhrase("since_start")).toBe("desde o começo da carteira");
    expect(story.windowPhrase("since_created")).toBe("desde que criou o objetivo");
    expect(story.verdictWord("tie")).toBe("empate");
    expect(story.todayIso()).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });
});

describe("datas", () => {
  it("soma meses e dias e mede a idade", () => {
    expect(story.addMonths("2024-01-31", 1)).toBe("2024-02-29");
    expect(story.addMonths("2025-11-15", 14)).toBe("2027-01-15");
    expect(story.addDays("2026-12-05", -7)).toBe("2026-11-28");
    expect(story.monthsBetween("2023-03-10", "2026-12-06")).toBe(44);
    expect(story.monthsBetween("2026-06-10", "2026-07-09")).toBe(0);
    expect(story.durationText(0)).toBe("0 meses");
    expect(story.durationText(1)).toBe("1 mês");
    expect(story.durationText(12)).toBe("1 ano");
    expect(story.durationText(44)).toBe("3 anos e 8 meses");
    expect(story.closesOn(sampleBenchmark(), "60m")).toBe("2028-03-10");
    expect(story.closesOn(sampleBenchmark(), "since_start")).toBeNull();
    expect(story.closesOn(sampleBenchmark({ series_start: null }), "12m")).toBeNull();
  });
});

describe("o placar de uma janela", () => {
  const objective = sampleBenchmark();

  it("abaixo, acima e empate", () => {
    expect(story.windowLead(objective, sampleWindow(), TODAY)).toEqual({
      lead: "A carteira ficou",
      amount: "2,16% abaixo",
      note: "de 110% do CDI, de 05/12/2025 a 05/12/2026.",
    });
    expect(story.windowTitle(objective, sampleWindow(), TODAY)).toBe("A carteira ficou 2,16% abaixo de 110% do CDI nos últimos 12 meses.");
    const above = sampleWindow({ verdict: "above", excess_percent: 0.49 });
    expect(story.windowTitle(objective, above, TODAY)).toBe("A carteira ficou 0,49% acima de 110% do CDI nos últimos 12 meses.");
    const tie = sampleWindow({ verdict: "tie", excess_percent: 0.001 });
    expect(story.windowLead(objective, tie, TODAY).amount).toBe("empatou");
    expect(story.windowTitle(objective, tie, TODAY)).toBe("A carteira empatou com 110% do CDI nos últimos 12 meses: a diferença arredonda a zero.");
  });

  it("as duas caindo: diz que caíram antes de dizer acima", () => {
    const w = sampleWindow({ window: "24m", portfolio_return_percent: -3.1, index_return_percent: -8.4, target_return_percent: -8.4, excess_percent: 5.79, verdict: "above" });
    expect(story.windowTitle(ibov(), w, TODAY)).toBe("A carteira caiu 3,10% e o Ibovespa caiu 8,40%: ficou 5,79% acima do Ibovespa nos últimos 24 meses.");
  });

  it("estados sem placar", () => {
    const noIndex = { ...emptyWindow("since_start", "no_index"), index_as_of: "2026-12-04" };
    expect(story.windowTitle(ibov({ index_code: "sp500_brl" }), noIndex, TODAY)).toBe(
      "Sem placar desde o começo da carteira: não há dado do S&P 500 em reais no começo desta janela; o guardado vai até 04/12/2026.",
    );
    expect(story.windowLead(objective, emptyWindow("12m", "no_index"), TODAY).note).toBe("falta dado do CDI para esta janela.");
    expect(story.windowLead(objective, emptyWindow("since_created", "short"), TODAY).amount).toBe("O placar começa amanhã.");
    const young = sampleBenchmark({ series_start: "2026-03-10" });
    expect(story.windowLead(young, emptyWindow("12m", "short"), TODAY)).toEqual({
      lead: "",
      amount: "A janela de 12 meses fecha em 10/03/2027.",
      note: "A carteira tem 8 meses de cota.",
    });
    expect(story.windowLead(sampleBenchmark({ series_start: null }), emptyWindow("12m", "short"), TODAY).amount).toBe("A carteira ainda não cobre esta janela.");
    expect(story.windowTitle(objective, emptyWindow("12m", "no_series"), TODAY)).toBe("Sem placar ainda: a carteira não tem histórico de cota.");
  });

  it("a frase da linha sem placar", () => {
    expect(story.rowStateText(objective, { ...emptyWindow("36m", "no_index"), index_as_of: "2026-12-04" })).toBe("Sem dado do CDI no começo desta janela.");
    expect(story.rowStateText(objective, emptyWindow("36m", "no_index"))).toBe("Sem dado do CDI para esta janela.");
    expect(story.rowStateText(objective, emptyWindow("36m", "no_series"))).toBe("Sem histórico de cota.");
    expect(story.rowStateText(objective, emptyWindow("since_created", "short"))).toBe("O placar começa amanhã.");
    expect(story.rowStateText(objective, emptyWindow("60m", "short", "2021-12-06"))).toBe(
      "A carteira começa em 10/03/2023, depois do começo desta janela (06/12/2021). Fecha em 10/03/2028.",
    );
    expect(story.rowStateText(objective, emptyWindow("60m", "short"))).toBe("A carteira ainda não cobre esta janela.");
  });

  it("período e índice atrasado", () => {
    expect(story.periodText(sampleWindow())).toBe("de 05/12/2025 a 05/12/2026");
    expect(story.periodText(emptyWindow("12m", "short"))).toBe("");
    // Um dia de atraso é o normal do CDI: sem aviso.
    expect(story.indexAsOfText(objective, sampleWindow())).toBeNull();
    const ipca = sampleBenchmark({ index_code: "ipca", rule: "spread", value: 6 });
    expect(story.indexAsOfText(ipca, sampleWindow({ index_as_of: "2026-10-31" }))).toBe("IPCA publicado até out/2026: a janela do índice vai até 31/10/2026.");
    expect(story.indexAsOfText(ipca, emptyWindow("12m", "short"))).toBeNull();
    // E-2: a janela parou no último IPCA publicado, dos dois lados.
    expect(story.indexAsOfText(ipca, sampleWindow({ to: "2026-10-31", index_as_of: "2026-10-31", cut_to_index: true }))).toBe(
      "IPCA publicado até out/2026: carteira e índice param em 31/10/2026.",
    );
  });
});

describe("as linhas do placar", () => {
  it("CDI: % do CDI e a leitura com o CDI líquido", () => {
    const rows = story.scoreRows(sampleBenchmark(), sampleWindow());
    expect(rows.map((r) => r.label)).toEqual(["Carteira", "110% do CDI", "CDI", "% do CDI", "Com o CDI líquido de 15%"]);
    expect(rows.at(-1)?.value).toBe("alvo +11,60%, excesso −0,36%");
    const net = story.netCdi(sampleWindow());
    expect(net?.target).toBeCloseTo(11.6025, 4);
    expect(story.netCdi(emptyWindow("12m", "short"))).toBeNull();
  });

  it("índice puro: sem linha repetida do índice, com o excesso ao ano", () => {
    const rows = story.scoreRows(ibov(), sampleWindow({ excess_annual_percent: 2.85, percent_of_index: null }));
    expect(rows.map((r) => r.id)).toEqual(["portfolio", "target", "annual"]);
    expect(story.scoreRows(ibov(), emptyWindow("12m", "short"))).toEqual([]);
  });
});

describe("a carteira-sombra", () => {
  const objective = sampleBenchmark();

  it("a menos, a mais, igual, com olho fechado e esgotada", () => {
    const below = story.shadowStory(objective, sampleWindow(), money);
    expect(below.amount).toMatch(/^R\$\s2\.708,43 a menos$/);
    expect(below.sentence).toMatch(/Se cada aporte tivesse rendido 110% do CDI, você teria R\$\s139\.116,82; tem R\$\s136\.408,39\./);
    expect(below.rows.map((r) => r.label)).toEqual(["Patrimônio em 05/12/2025", "Carteira-sombra hoje", "Patrimônio hoje"]);
    const above = story.shadowStory(ibov(), sampleWindow({ shadow: { start_value: 1, value: 1, market_value: 2, difference: 500, exhausted_on: null } }), money);
    expect(above.amount).toMatch(/a mais$/);
    expect(above.sentence).toMatch(/^Se cada aporte tivesse rendido o Ibovespa/);
    const same = story.shadowStory(objective, sampleWindow({ shadow: { start_value: 1, value: 1, market_value: 1, difference: 0.001, exhausted_on: null } }), money);
    expect(same.amount).toBe("O mesmo valor");
    const masked = story.shadowStory(objective, sampleWindow(), hidden);
    expect(masked.amount).toBeNull();
    expect(masked.sentence).not.toMatch(/R\$\s*\d/);
    expect(masked.rows.every((r) => r.value === MASK_BRL)).toBe(true);
    const gone = story.shadowStory(objective, sampleWindow({ shadow: { start_value: 1, value: 0, market_value: 0, difference: null, exhausted_on: "2026-08-12" } }), money);
    expect(gone.sentence).toMatch(/^As retiradas passaram do que a carteira-sombra teria em 12\/08\/2026/);
    expect(story.shadowStory(objective, emptyWindow("12m", "short"), money).sentence).toBe("Sem placar nesta janela, sem conta em reais.");
  });

  it("a célula da tabela", () => {
    expect(story.shadowCell(sampleWindow(), money)).toMatch(/^−R\$\s2\.708,43$/);
    expect(story.shadowCell(sampleWindow(), hidden)).toBe(MASK_BRL);
    expect(story.shadowCell(emptyWindow("12m", "short"), money)).toBe("—");
    expect(story.shadowCell(sampleWindow({ shadow: { start_value: 1, value: 0, market_value: 0, difference: null, exhausted_on: "2026-08-12" } }), money)).toBe("esgotou em 12/08/2026");
  });

  it("o título do painel", () => {
    expect(story.shadowTitle(objective, money)).toMatch(/^Nos últimos 12 meses, você tem R\$\s2,7\smil a menos do que se cada aporte tivesse rendido 110% do CDI$/);
    expect(story.shadowTitle(objective, hidden)).toBe("Carteira e carteira-sombra por janela");
    const up = sampleBenchmark({ windows: [sampleWindow({ shadow: { start_value: 1, value: 1, market_value: 2, difference: 500, exhausted_on: null } })] });
    expect(story.shadowTitle(up, money)).toMatch(/a mais do que/);
    const same = sampleBenchmark({ windows: [sampleWindow({ shadow: { start_value: 1, value: 1, market_value: 1, difference: 0, exhausted_on: null } })] });
    expect(story.shadowTitle(same, money)).toBe("Nos últimos 12 meses, você tem o mesmo que teria se cada aporte tivesse rendido 110% do CDI");
  });
});

describe("daqui para frente", () => {
  const objective = sampleBenchmark();

  it("o retorno para empatar", () => {
    expect(story.catchUpText(objective, sampleWindow())).toBe(
      "Para empatar com 110% do CDI de 05/12/2025 a 05/12/2027, a carteira precisa render +15,08% nos próximos 12 meses.",
    );
    expect(story.catchUpText(objective, sampleWindow({ catch_up_12m_percent: null }))).toBeNull();
  });

  it("a conta de empate e os motivos de não sair", () => {
    const b = sampleBreakEven();
    expect(story.fixedRateText(b, 12.6)).toBe("100% do CDI (+12,60%)");
    expect(story.fixedRateText(b, null)).toBe("12,60% ao ano (+12,60%)");
    expect(story.breakEvenText(objective, b, 12.6)).toBe("Com 40,0% em Renda Fixa rendendo 100% do CDI (+12,60%), o resto (tudo fora da Renda Fixa, Treasuries incluídos) precisa render +14,83% em 12 meses para empatar.");
    expect(story.breakEvenEquation(objective, b)).toBe("40,0% × +12,60% + 60,0% × +14,83% = +13,94% (110% do CDI pelo Focus)");
    expect(story.breakEvenTitle(objective, b, 12.6)).toBe(
      "Com 40,0% em Renda Fixa a 100% do CDI, o resto da carteira (Treasuries incluídos) precisa render +14,83% em 12 meses para empatar com 110% do CDI",
    );
    const noPath = sampleBreakEven({ reason: "no_forward_path", rest_needed_percent: null, target_12m_percent: null });
    expect(story.breakEvenGap(ibov(), noPath)).toMatch(/^Não há conta para frente contra o Ibovespa/);
    expect(story.breakEvenEquation(ibov(), noPath)).toBeNull();
    expect(story.breakEvenTitle(ibov(), noPath, 12.6)).toBe("Daqui para frente");
    expect(story.breakEvenText(objective, sampleBreakEven({ reason: "no_forward_cdi" }), null)).toMatch(/Focus não chegou hoje/);
    expect(story.breakEvenGap(objective, sampleBreakEven({ all_fixed: true }))).toMatch(/toda está em Renda Fixa/);
    expect(story.breakEvenGap(objective, sampleBreakEven({ rest_needed_percent: null }))).toBe("Sem número para a conta de empate.");
  });
});

describe("os títulos da visão 8", () => {
  it("o placar por janela", () => {
    expect(story.scoreboardTitle(sampleBenchmark())).toBe("Acima de 110% do CDI em 1 das 5 janelas com placar; abaixo nos últimos 12 meses (−2,16%)");
    const none = sampleBenchmark({ windows: [emptyWindow("12m", "short")] });
    expect(story.scoreboardTitle(none)).toBe("Ainda sem placar contra 110% do CDI");
    const one = sampleBenchmark({ main_window: "60m", windows: [sampleWindow({ verdict: "above", excess_percent: 1 }), emptyWindow("60m", "short")] });
    expect(story.scoreboardTitle(one)).toBe("Acima de 110% do CDI em 1 das 1 janela com placar");
  });

  it("o seu número do placar", () => {
    expect(story.scoreYours(sampleBenchmark(), money)).toMatch(/^De cada R\$\s100,00 que 110% do CDI fez virar R\$\s113,65 em 12 meses, a carteira fez R\$\s111,20\.$/);
    expect(story.scoreYours(sampleBenchmark(), hidden)).toBe("A carteira rendeu 2,16% menos que 110% do CDI em 12 meses.");
    const up = sampleBenchmark({ windows: [sampleWindow({ excess_percent: 1.5, verdict: "above" })] });
    expect(story.scoreYours(up, hidden)).toBe("A carteira rendeu 1,50% mais que 110% do CDI em 12 meses.");
    expect(story.scoreYours(sampleBenchmark({ windows: [emptyWindow("12m", "short")] }), money)).toBeNull();
  });
});

describe("a frequência histórica", () => {
  const rows = sampleHistory("cdi");
  const ipca12 = rows.find((r) => r.other === "ipca" && r.months === 12) ?? rows[0];
  const sp36 = rows.find((r) => r.other === "sp500_brl" && r.months === 36) ?? rows[0];
  if (!ipca12 || !sp36) throw new Error("exemplo sem as linhas do IPCA e do S&P 500");

  it("linha a linha", () => {
    expect(story.historyAbove(ipca12)).toBe("20 (12%)");
    expect(story.historyAbove(sp36)).toBe("—");
    expect(story.historyGap(ipca12)).toBeNull();
    expect(story.historyGap(sp36)).toBe("Sem janela de 36 meses inteira desde 02/05/2024.");
    expect(story.historyGap({ ...sp36, since: null })).toBe("Sem dado do S&P 500 em reais.");
    expect(story.historySpread(ipca12)).toBe("−18,40% · −4,10% · +21,70%");
    expect(story.historySpread(sp36)).toBe("—");
    expect(story.historyPeriod(ipca12)).toBe("dez/2012 a nov/2026");
    expect(story.historyPeriod(sp36)).toBe("");
  });

  it("o título e o seu número, sem ranking", () => {
    expect(story.historyTitle(sampleBenchmark(), rows)).toMatch(/^Em janelas de 12 meses desde 2011, os outros índices ficaram acima de 110% do CDI entre \d+% e \d+% das vezes$/);
    expect(story.historyTitle(sampleBenchmark(), [ipca12])).toBe("Em janelas de 12 meses desde 2011, os outros índices ficaram acima de 110% do CDI 12% das vezes");
    expect(story.historyTitle(sampleBenchmark(), [])).toBe("Os outros índices contra 110% do CDI, em janelas móveis");
    expect(story.historyYours(sampleBenchmark(), rows)).toBe("Nas 168 janelas de 12 meses do IPCA, 20 ficaram acima de 110% do CDI.");
    expect(story.historyYours(sampleBenchmark(), [sp36])).toBeNull();
  });
});

describe("a conquista", () => {
  const achievement = { at: "2026-09-01", index_code: "cdi" as const, index_label: "CDI", rule: "percent_of" as const, value: 110, window: "12m" as const, from: "2023-09-01", to: "2026-09-01", portfolio_return_percent: 41.8, target_return_percent: 40.6, excess_percent: 0.85 };
  const objective = sampleBenchmark({ status: "achieved", achieved_at: "2026-09-01", achievement });

  it("naquele dia e hoje", () => {
    expect(story.conquestThen(sampleBenchmark())).toBeNull();
    expect(story.conquestThen(objective)).toEqual({
      heading: "Naquele dia",
      period: "12 meses, de 01/09/2023 a 01/09/2026",
      rows: [
        { id: "portfolio", label: "Carteira", value: "+41,80%" },
        { id: "target", label: "110% do CDI", value: "+40,60%" },
      ],
      result: "0,85% acima",
    });
    expect(story.conquestNow(objective, TODAY).result).toBe("2,16% abaixo");
    expect(story.conquestNow(sampleBenchmark({ windows: [sampleWindow({ verdict: "tie" })] }), TODAY).result).toBe("empate");
    expect(story.conquestNow(sampleBenchmark({ windows: [emptyWindow("12m", "no_series")] }), TODAY).result).toBe("Sem placar ainda: a carteira não tem histórico de cota.");
    expect(story.conquestNow(sampleBenchmark({ windows: [] }), TODAY).result).toBe("Sem placar hoje.");
    expect(story.conquestWhen(objective)).toBe(" no fechamento de set/2026");
    expect(story.conquestWhen(sampleBenchmark())).toBe("");
  });

  it("o cartão escreve o alvo guardado naquele dia, não o de agora (E-1)", () => {
    const stored = { ...achievement, index_code: "ipca" as const, index_label: "IPCA", rule: "spread" as const, value: 6, window: "36m" as const };
    const changed = sampleBenchmark({ status: "achieved", achievement: stored });
    expect(story.achievedGoal(changed)).toEqual({ index_code: "ipca", rule: "spread", value: 6 });
    expect(story.benchmarkName(story.achievedGoal(changed))).toBe("Ganhar do IPCA + 6% ao ano");
    const then = story.conquestThen(changed);
    expect(then?.period).toBe("36 meses, de 01/09/2023 a 01/09/2026");
    expect(then?.rows[1]?.label).toBe("IPCA + 6% ao ano");
    expect(story.achievedGoal(sampleBenchmark())).toMatchObject({ index_code: "cdi", value: 110 });
  });
});

describe("o efeito no Aportar", () => {
  it("o placar não muda; a conta de empate muda com a fatia da Renda Fixa", () => {
    expect(story.effectLines(effect(), sampleBenchmark(), TODAY)).toEqual([
      "O aporte não muda o placar: −2,16% contra 110% do CDI em 12 meses (a cota não mexe com aporte).",
      "Renda Fixa vai de 40,0% para 35,0% da carteira; para empatar em 12 meses, o resto precisa render +14,83% → +14,50%.",
    ]);
    expect(story.effectLines(effect(), undefined, TODAY)[0]).toBe("O aporte não muda o placar (a cota não mexe com aporte).");
    const ibovEffect = effect({ index_code: "ibov", index_label: "Ibovespa", rule: "spread", value: 0, break_even_after: sampleBreakEven({ reason: "no_forward_path" }) });
    expect(story.effectLines(ibovEffect, ibov({ windows: [emptyWindow("12m", "short")], series_start: null }), TODAY)).toEqual([
      "A carteira ainda não cobre esta janela.",
      "Não há conta para frente contra o Ibovespa: não existe projeção pública dele, como o Focus faz para o CDI e o IPCA.",
    ]);
    expect(story.effectLines(effect(), sampleBenchmark({ windows: [] }), TODAY)[0]).toBe("");
  });
});

describe("a lista", () => {
  const a = sampleBenchmark({ id: "a", value: 120 });
  const b = sampleBenchmark({ id: "b", value: 100 });
  const c = ibov({ id: "c" });
  const d = sampleBenchmark({ id: "d", index_code: "ipca", rule: "spread", value: 6 });

  it("ordena por índice e valor, com degraus e próximo degrau", () => {
    expect(story.orderedBenchmarks([c, a, d, b]).map((o) => o.id)).toEqual(["b", "a", "d", "c"]);
    expect(story.benchmarkStep(a, [a, b, c])).toBe("Degrau 2 de 2");
    expect(story.benchmarkStep(c, [a, b, c])).toBeNull();
    expect(story.nextStep(b, [a, b, c])).toBe("120% do CDI");
    expect(story.nextStep(a, [a, b, c])).toBeNull();
  });

  it("o resumo da página", () => {
    expect(story.benchmarkSummary([])).toBe("");
    expect(story.benchmarkSummary([a, c])).toBe("Contra os índices, a carteira está acima de 0 de 2 alvos nas janelas principais.");
    const up = sampleBenchmark({ windows: [sampleWindow({ verdict: "above", excess_percent: 1 })] });
    expect(story.benchmarkSummary([up])).toBe("Contra os índices, a carteira está acima de 1 de 1 alvo nas janelas principais.");
    expect(story.benchmarkSummary([sampleBenchmark({ windows: [emptyWindow("12m", "short")] })])).toBe("Contra os índices, ainda sem placar nas janelas principais.");
  });
});

describe("a folha", () => {
  it("valida o valor pela regra", () => {
    expect(story.checkValue("percent_of", "110")).toEqual({ value: 110, error: null });
    expect(story.checkValue("percent_of", "102,5")).toEqual({ value: 102.5, error: null });
    expect(story.checkValue("percent_of", "")).toEqual({ value: null, error: "Diga o percentual, por exemplo 110." });
    expect(story.checkValue("percent_of", "0")).toEqual({ value: null, error: "Use um percentual entre 1% e 300% do CDI." });
    expect(story.checkValue("percent_of", "abc").error).toBe("Use um percentual entre 1% e 300% do CDI.");
    expect(story.checkValue("spread", "−2")).toEqual({ value: -2, error: null });
    expect(story.checkValue("spread", "31").error).toBe("Use uma taxa entre −10% e 30% ao ano.");
    expect(story.checkValue("spread", " ").error).toBe("Diga a taxa ao ano; 0 compara com o próprio índice.");
  });

  it("avisa quando a janela principal é maior que a carteira", () => {
    expect(story.windowWarning("60m", "2023-03-10", TODAY)).toBe(
      "A carteira tem 3 anos e 8 meses de cota: a janela de 60 meses só fecha em 10/03/2028. Até lá, a tela mostra as outras.",
    );
    expect(story.windowWarning("12m", "2023-03-10", TODAY)).toBeNull();
    expect(story.windowWarning("since_start", "2026-11-10", TODAY)).toBeNull();
    expect(story.windowWarning("12m", null, TODAY)).toBeNull();
  });
});
