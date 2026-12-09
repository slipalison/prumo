import { describe, expect, it } from "vitest";
import type { ContributionStrategy, GoalEffect, ObjectiveEffect } from "../../api/strategyTypes";
import type { Contribution } from "../../api/types";
import { createMoney, MASK_BRL } from "../../lib/money";
import { ADVICE } from "../../test/riskPages";
import { buildStrategies, exampleModel, reachedModel } from "../../test/strategyFake";
import {
  markText,
  markTone,
  etaRangeText,
  requiredText,
  samePathDistance,
  samePathsTitle,
  backLine,
  boardSubtitle,
  boardTitle,
  notPayingBuy,
  notPayingLine,
  contributionStrategyLine,
  defaultShares,
  directedLine,
  distanceText,
  effectLines,
  etaPairText,
  etaParts,
  formatDistance,
  gapText,
  goalTitle,
  monthsLeftText,
  noticeText,
  notPayingClasses,
  pageSummary,
  pathName,
  receivedLine,
  planGoalTitle,
  registeredLine,
  sameParams,
  sensitivityTitle,
  sharesProblem,
  timeTitle,
  turningText,
  yieldsTitle,
} from "./strategyStory";

const money = createMoney(false);
const hidden = createMoney(true);
const NO_QUERY = { deadline: null, mix: null };
/** O real formatado leva espaço sem quebra depois do "R$". */
const nb = (text: string) => text.replaceAll("R$ ", "R$ ");

const effect = (overrides: Partial<GoalEffect> = {}): GoalEffect => ({
  distance_before: 5,
  distance_after: 4.41,
  verdict: "closer",
  turning_point: null,
  back_to_target_before: 14_285.71,
  back_to_target_after: 18_000,
  needs_selling_after: [],
  ...overrides,
});

describe("nomes e distância (telas-f1 § 1)", () => {
  it("os nomes dos caminhos são fixos: FIIs pelo apelido, as partes sem casas à toa", () => {
    expect(pathName({ kind: "balanced" })).toBe("Pela meta da carteira");
    expect(pathName({ kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] })).toBe("Direcionado a FIIs");
    expect(
      pathName({
        kind: "directed",
        classes: [
          { asset_class: "br_reits", share: 60 },
          { asset_class: "br_stocks", share: 40 },
        ],
      }),
    ).toBe("Direcionado: FIIs 60% · Ações Nacionais 40%");
  });

  it("a distância tem sempre duas casas e a direção vai em palavra, sem seta de cor", () => {
    expect(formatDistance(5)).toBe("5,00 p.p.");
    // Os números e o "p.p." não se separam na quebra (E-I10: nada de "→ 0,00 p.p." órfão na linha de baixo).
    const nbsp = (text: string) => text.replaceAll(" → ", "\u00a0→\u00a0").replaceAll(" p.p.", "\u00a0p.p.");
    expect(distanceText(effect())).toBe(nbsp("aproxima: 5,00 → 4,41 p.p."));
    expect(distanceText(effect({ distance_after: 5.45, verdict: "farther" }))).toBe(nbsp("afasta: 5,00 → 5,45 p.p."));
    expect(distanceText(effect({ distance_after: 4.98, verdict: "unchanged" }))).toBe(nbsp("não muda: 5,00 → 4,98 p.p. (aproxima 0,02 p.p.)"));
    expect(distanceText(effect({ distance_after: 5.03, verdict: "unchanged" }))).toBe(nbsp("não muda: 5,00 → 5,03 p.p. (afasta 0,03 p.p.)"));
    expect(distanceText(effect({ distance_after: 5, verdict: "unchanged" }))).toBe(nbsp("não muda: 5,00 → 5,00 p.p."));
  });

  it("E-I10: o prazo vem em duas partes que não quebram por dentro", () => {
    const eta = (months: number) => ({ state: "eta" as const, months, month: "2027-01", ceiling: null });
    expect(etaParts({ today: eta(14), nominal: eta(12) })).toEqual(["14", "12 meses"]);
    expect(etaParts({ today: eta(40), nominal: eta(30) })).toEqual(["3 anos e 4 meses", "2 anos e 6 meses"]);
    expect(etaPairText({ today: eta(14), nominal: eta(12) })).toBe("14 · 12 meses");
  });

  it("I13: as classes que não pagam proventos saem dos direcionados de uma classe com esse motivo", () => {
    const data = buildStrategies(exampleModel(), NO_QUERY);
    expect(notPayingClasses(data.strategies)).toEqual(["fixed_income"]);
    expect(notPayingClasses(buildStrategies(exampleModel({ kind: "net_worth", income_mode: null, target: 1_000_000 }), NO_QUERY).strategies)).toEqual([]);
    expect(notPayingClasses(undefined)).toEqual([]);
  });

  it("dois caminhos com as mesmas partes em outra ordem são o mesmo", () => {
    const a = { kind: "directed" as const, classes: [{ asset_class: "br_reits" as const, share: 60 }, { asset_class: "br_stocks" as const, share: 40 }] };
    const b = { kind: "directed" as const, classes: [{ asset_class: "br_stocks" as const, share: 40 }, { asset_class: "br_reits" as const, share: 60 }] };
    expect(sameParams(a, b)).toBe(true);
    expect(sameParams(a, { kind: "balanced" })).toBe(false);
    expect(sameParams(a, { ...b, classes: [{ asset_class: "br_stocks", share: 50 }, { asset_class: "br_reits", share: 50 }] })).toBe(false);
  });
});

describe("o sob medida", () => {
  it("divide pela proporção das metas e a última classe leva o resto dos centavos", () => {
    expect(
      defaultShares([
        { asset_class: "br_reits", target_percent: 25 },
        { asset_class: "br_stocks", target_percent: 35 },
        { asset_class: "intl_stocks", target_percent: 20 },
      ]),
    ).toEqual([
      { asset_class: "br_reits", share: 31.25 },
      { asset_class: "br_stocks", share: 43.75 },
      { asset_class: "intl_stocks", share: 25 },
    ]);
    // Sem meta, partes iguais; a soma fecha 100 nos centavos.
    const equal = defaultShares([
      { asset_class: "br_reits", target_percent: 0 },
      { asset_class: "br_stocks", target_percent: 0 },
      { asset_class: "crypto", target_percent: 0 },
    ]);
    expect(equal.map((s) => s.share)).toEqual([33.33, 33.33, 33.34]);
  });

  it("a validação diz o que falta, em linha, e muda com o lugar", () => {
    expect(sharesProblem([], "board")).toBe("Escolha ao menos duas classes.");
    expect(sharesProblem([], "aportar")).toBe("Escolha ao menos uma classe para calcular.");
    expect(sharesProblem([{ asset_class: "br_reits", share: 100 }], "aportar")).toBeNull();
    expect(sharesProblem([{ asset_class: "br_reits", share: 100 }], "board")).toMatch(/o caminho já está no quadro/);
    const off = [
      { asset_class: "br_reits" as const, share: 60 },
      { asset_class: "br_stocks" as const, share: 30 },
    ];
    expect(sharesProblem(off, "board")).toBe("As partes somam 90%; faltam 10 p.p. para 100%.");
    expect(sharesProblem([...off.slice(0, 1), { asset_class: "br_stocks", share: 50 }], "board")).toBe("As partes somam 110%; passam 10 p.p. de 100%.");
    expect(sharesProblem(off, "aportar")).toBe("As partes somam 90%: ajuste para 100%.");
  });
});

describe("meta prevista e ainda não recebida (decisão do dono, 2026-12-04)", () => {
  const data = buildStrategies(reachedModel(), NO_QUERY);
  const both = buildStrategies(reachedModel({ received: 7200, received_eta: null }), NO_QUERY);
  const NEVER = /já paga|já atingiu|meta alcançada|meta é alcançada|já foi atingida/;

  it("o resumo diz o que falta pelo recebido, a previsão com a folga, que nenhum capital é preciso e quando o recebido chega", () => {
    // I12 da revisão do designer: uma frase com a meta e o que falta, sem o parágrafo de quatro números.
    expect(pageSummary(data, money)).toBe(
      nb(
        "Para R$ 7.000,00 por mês, pelo recebido nos 12 meses fechados faltam R$ 500,00. A previsão dos ativos de hoje já cobre a meta, então nenhum caminho precisa de capital a mais; o recebido passa da meta em mai/2027 só com os ativos de hoje, sem aporte.",
      ),
    );
    expect(pageSummary(both, money)).toMatch(/^Para R\$\s7\.000,00 por mês, o recebido nos 12 meses fechados \(R\$\s7\.200,00\) já passou da meta\. A previsão/);
    expect(pageSummary(both, money)).not.toMatch(/o recebido passa da meta em/);
  });

  it("o título do quadro: nenhum capital, a folga da previsão, o que falta pelo recebido e quantos afastam, com os que mexem pouco", () => {
    // O título fala de Valor e Tempo: nenhum capital a mais, e quando o recebido chega.
    expect(boardTitle(data, money)).toBe(
      "Nenhum caminho precisa de capital a mais: a previsão dos ativos de hoje já cobre a meta, e o recebido chega à meta em 5 meses; 2 dos 6 caminhos afastam a carteira da meta (2 por menos de 0,05 p.p.).",
    );
    // O recebido que já passou da meta não "chega em 12 meses".
    expect(nb(boardTitle(both, money))).toBe(
      nb("Nenhum caminho precisa de capital a mais: a previsão dos ativos de hoje já cobre a meta, e o recebido nos 12 meses fechados (R$ 7.200,00 por mês) já passou da meta; 2 dos 6 caminhos afastam a carteira da meta (2 por menos de 0,05 p.p.)."),
    );
  });

  it("no tempo, mês a mês e no e se: a meta cruza no mês de hoje pela previsão, sem faixa e sem capital, e nunca diz que chegou", () => {
    expect(timeTitle(data, "today", money)).toBe(
      nb("Com R$ 1.000,00 por mês, todos os caminhos partem acima da meta pela previsão: a conta cruza a meta no mês de hoje; o recebido passa da meta em mai/2027 só com os ativos de hoje, sem aporte."),
    );
    expect(timeTitle(both, "today", money)).not.toMatch(/recebido passa/);
    const months = monthsLeftText(data, money);
    // Cripto e Renda Fixa não pagam: ficam fora mesmo com a meta coberta (I1), com o motivo.
    expect(months).toHaveLength(2);
    expect(months[0]).toMatch(/^Pela média de até 5 anos, os ativos de hoje pagariam os R\$\s7\.000,00 por mês: 4 caminhos não precisam de capital a mais para a média/);
    expect(months[1]).toBe("Sem faixa, porque não fecham a conta: Direcionado a Criptomoedas: a classe não paga proventos; Direcionado a Renda Fixa: a classe não paga proventos.");
    expect(sensitivityTitle(data.sensitivity, data.kind, money)).toBe(
      "Entre 0,40% e 12% ao ano de rendimento do dinheiro novo, nenhuma taxa pede capital: pela média de até 5 anos, os ativos de hoje pagariam a meta.",
    );
    const texts = [pageSummary(data, money), boardTitle(data, money), timeTitle(data, "today", money), ...months, sensitivityTitle(data.sensitivity, data.kind, money) ?? ""];
    for (const text of [...texts, ...data.notices.map((n) => noticeText(n, data, money))]) {
      expect(text).not.toMatch(NEVER);
      expect(text).not.toMatch(ADVICE);
    }
  });

  it("o que nunca pagou e o que paga há menos de 1 ano têm aviso e marca próprios", () => {
    expect(data.notices.map((n) => noticeText(n, data, money))).toEqual([
      "1 ativo não pagou provento nenhum no histórico e fica fora dos caminhos deste objetivo de renda: ACUM11.",
      "1 ativo paga há menos de 1 ano: sem média, entra pelo que pagou nos 12 meses: NOVO11.",
    ]);
    expect(yieldsTitle(data.buys)).toMatch(/ACUM11 não pagou proventos no histórico e conta zero/);
  });
});

describe("Seus objetivos no Aportar: a renda é previsão até o recebido chegar", () => {
  const reached = { state: "reached" as const, months: null, month: null, ceiling: null };
  const eta = (month: string) => ({ state: "eta" as const, months: 6, month, ceiling: null });
  const income = (overrides: Partial<ObjectiveEffect> = {}): ObjectiveEffect => ({
    objective_id: "g-1",
    kind: "monthly_income",
    income_mode: "average",
    asset_class: null,
    target: 7000,
    before: 7600,
    after: 7612,
    missing_after: 0,
    before_12m: 6750,
    after_12m: 6760,
    projection_before: { today: reached, nominal: reached },
    projection_after: { today: reached, nominal: reached },
    ...overrides,
  });

  it("a primeira frase da renda é o recebido, com quanto falta, e o aporte não muda esse número", () => {
    const base = { income_mode: "average" as const, income_received_closed: 6500, missing: 500, percent: 92.86, target: 7000 };
    expect(nb(receivedLine(base, money))).toBe(
      nb("Pelo recebido nos 12 meses fechados, R$ 6.500,00 de R$ 7.000,00 por mês (92,9%): faltam R$ 500,00; este aporte entra no recebido quando os ativos comprados pagarem."),
    );
    expect(nb(receivedLine({ ...base, income_mode: "floor", income_received_closed: 300, missing: 200, percent: 60 }, money))).toMatch(
      /^Pelo recebido, o menor dos 12 meses fechados foi R\$\s300,00 de R\$\s7\.000,00 \(60,0%\): faltam R\$\s200,00;/,
    );
    expect(nb(receivedLine({ ...base, income_received_closed: null, missing: 7000, percent: 0 }, money))).toMatch(/R\$\s0,00 de R\$\s7\.000,00 por mês \(0,0%\): faltam R\$\s7\.000,00/);
    expect(receivedLine({ ...base, income_received_closed: 7100, missing: 0, percent: 101.43 }, money)).toMatch(/: o recebido já chegou à meta\.$/);
  });

  it("previsão já acima antes do aporte: folga da previsão e que o objetivo espera o recebido", () => {
    expect(effectLines(income(), money).map(nb)).toEqual(
      [
        "Pela média de até 5 anos, a renda vai de R$ 7.600,00 para R$ 7.612,00 por mês; a carteira pagaria os R$ 7.000,00 antes deste aporte, e a folga da previsão vai a R$ 612,00.",
        "Pelos 12 meses, de R$ 6.750,00 para R$ 6.760,00.",
        "Pela previsão, os ativos de hoje pagariam a meta antes deste aporte; o objetivo é marcado quando o recebido nos 12 meses fechados chegar lá.",
      ].map(nb),
    );
  });

  it("o aporte leva a previsão à meta: nunca diz que a meta é alcançada", () => {
    const lines = effectLines(income({ before: 6900, after: 7010, projection_before: { today: eta("2027-03"), nominal: eta("2027-02") } }), money);
    expect(lines[0]).toMatch(/com este aporte, a carteira pagaria os R\$\s7\.000,00, com folga de R\$\s10,00 na previsão\.$/);
    expect(lines.at(-1)).toBe("Com este aporte, a previsão passa da meta; o objetivo é marcado quando o recebido nos 12 meses fechados chegar lá.");
    for (const line of lines) expect(line).not.toMatch(/meta é alcançada|já paga|já atingiu/);
  });

  it("ainda abaixo: o que faltaria, no condicional; no todo mês, o menor mês", () => {
    const below = income({ before: 6000, after: 6100, missing_after: 900, projection_before: { today: eta("2028-03"), nominal: eta("2028-01") }, projection_after: { today: eta("2028-01"), nominal: eta("2027-12") } });
    expect(effectLines(below, money)[0]).toMatch(/faltariam R\$\s900,00 dos R\$\s7\.000,00\.$/);
    const floor = effectLines({ ...below, income_mode: "floor", floor_month: 2, months_reaching_after: 4 }, money);
    expect(floor[0]).toMatch(/^O menor mês vai de R\$\s6\.000,00 para R\$\s6\.100,00 \(fev\); faltariam R\$\s900,00 dos R\$\s7\.000,00\. 4 de 12 meses chegam à meta\.$/);
  });

  it("patrimônio continua dizendo que a meta é alcançada quando o valor chega", () => {
    const value = income({ kind: "net_worth", income_mode: null, target: 100_000, before: 90_000, after: 101_000, projection_before: { today: eta("2027-01"), nominal: eta("2027-01") } });
    expect(effectLines(value, money).at(-1)).toBe("Com este aporte, a meta é alcançada.");
  });
});

describe("o quadro (exemplo do § 4.0)", () => {
  const data = buildStrategies(exampleModel(), NO_QUERY);

  it("renda: o resumo diz quanto falta e quantos caminhos; o título, a faixa do capital e quantos afastam", () => {
    expect(pageSummary(data, money)).toBe(nb("Para R$ 500,00 por mês, pelo recebido nos 12 meses fechados faltam R$ 98,00. Abaixo, quanto cada caminho pede e quando chega."));
    // Valor e Tempo no título (I12): quanto os caminhos pedem, quando o recebido chega e quantos afastam.
    expect(boardTitle(data, money).replaceAll("\u00a0", " ")).toBe(
      "Os caminhos pedem de R$ 13,6 mil a R$ 62,4 mil; aportando R$ 1.500,00 por mês, o recebido chega à meta entre 20 meses e 3 anos e 9 meses; 4 dos 5 caminhos afastam a carteira da meta.",
    );
    expect(goalTitle(data, "once", money)).toBe(
      nb("Depois de um aporte de R$ 1.500,00, a distância da meta vai de 4,41 a 5,89 p.p. entre os caminhos; hoje é 5,00 p.p."),
    );
  });

  it("patrimônio: o capital e o aporte são os mesmos em todo caminho, e o resumo diz por quê", () => {
    const value = buildStrategies(exampleModel({ kind: "net_worth", income_mode: null, target: 1_000_000, monthly_contribution: 2400 }), NO_QUERY);
    // O par igual aparece uma vez, na faixa; o título diz o que muda de um caminho para outro.
    expect(pageSummary(value, money)).toBe(nb("Para R$ 1.000.000,00 faltam R$ 900.000,00."));
    expect(boardTitle(value, money)).toBe(
      nb("Com o mesmo valor e o mesmo tempo, muda a renda no fim: de R$ 390,83 a R$ 7.590,83 por mês; 4 dos 5 caminhos afastam a carteira da meta."),
    );
  });

  it("a linha que não fecha diz por quê, e nunca some", () => {
    const fixed = data.strategies.find((e) => e.id === "directed:fixed_income");
    // Objetivo de renda: o direcionado à Renda Fixa vem com o aviso `class_blocked`/`excluded` (contrato da frente A).
    expect(fixed?.gap).toEqual({ code: "class_excluded" });
    expect(gapText({ code: "class_excluded" })).toBe("a classe não paga proventos");
    expect(gapText({ code: "no_yield" })).toBe("não paga proventos: sem capital para renda");
    expect(gapText({ code: "no_targets" })).toBe("sem metas por classe: não há como dividir");
    expect(gapText({ code: "uncovered_months", months: [1, 2] })).toBe("não fecha: nada aqui paga em jan e fev");
  });

  it("sem metas por classe: só o balanceado não fecha e não há distância", () => {
    const model = exampleModel();
    for (const c of model.classes) c.target_percent = 0;
    const none = buildStrategies(model, NO_QUERY);
    expect(none.goal_distance).toBeNull();
    expect(none.strategies.find((e) => e.id === "balanced")?.gap).toEqual({ code: "no_targets" });
    expect(goalTitle(none, "path", money)).toBeNull();
    expect(boardTitle(none, money)).not.toMatch(/afastam/);
  });

  it("o prazo vem em reais de hoje e da época, lado a lado", () => {
    const eta = (months: number) => ({ state: "eta" as const, months, month: null, ceiling: null });
    expect(etaPairText({ today: eta(14), nominal: eta(12) })).toBe("14 · 12 meses");
    expect(etaPairText({ today: eta(40), nominal: eta(30) })).toBe("3 anos e 4 meses · 2 anos e 6 meses");
    expect(etaPairText({ today: { state: "reached", months: null, month: null, ceiling: null }, nominal: eta(0) })).toMatch(/^parte acima/);
  });

  it("o ponto de virada: só no direcionado de uma classe abaixo da meta", () => {
    const balanced = data.strategies.find((e) => e.id === "balanced");
    const reits = data.strategies.find((e) => e.id === "directed:br_reits");
    const stocks = data.strategies.find((e) => e.id === "directed:br_stocks");
    if (!balanced || !reits || !stocks) throw new Error("caminho sumiu do exemplo");
    expect(turningText(balanced, balanced.goal_effect_path, money)).toBe("Pela meta da carteira, nenhum real afasta.");
    expect(turningText(reits, reits.goal_effect_path, money)).toMatch(/^Os primeiros R\$\s[\d.]+,\d{2} em FIIs aproximam a carteira da meta; daí em diante, afastam\.$/);
    // Ações Nacionais já estão acima da meta no exemplo (40% contra 35%).
    expect(turningText(stocks, stocks.goal_effect_path, money)).toBe("Ações Nacionais já estão acima da meta: afasta desde o primeiro real.");
  });
});

describe("Aportar e histórico (telas-f1 § 3)", () => {
  it("o título do painel é a distância em todo caminho", () => {
    expect(planGoalTitle(effect())).toBe("Este aporte aproxima a carteira da meta: de 5,00 para 4,41 p.p.");
    expect(planGoalTitle(effect({ distance_after: 5.45, verdict: "farther" }))).toBe("Este aporte afasta a carteira da meta: de 5,00 para 5,45 p.p.");
    expect(planGoalTitle(effect({ distance_after: 4.98, verdict: "unchanged" }))).toBe(
      "Este aporte move a distância da meta menos de 0,05 p.p.: de 5,00 para 4,98 p.p. (aproxima 0,02 p.p.)",
    );
    expect(planGoalTitle(effect({ distance_after: 0.02 }))).toBe("Com este aporte, a carteira fica na meta");
  });

  it("a primeira linha do direcionado diz como a classe se move e até onde aproximava", () => {
    const line = directedLine(
      { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] },
      [{ asset_class: "br_reits", target_percent: 25, percent_before: 22, percent_after: 29.1 }],
      effect({ verdict: "farther", distance_after: 5.45, turning_point: 4000 }),
      money,
    );
    expect(line).toBe(nb("FIIs passam de 22,0% para 29,1% (meta 25,0%). Os primeiros R$ 4.000,00 ainda aproximavam."));
    expect(directedLine({ kind: "balanced" }, [], null, money)).toBeNull();
  });

  it("o aporte de volta: antes → depois, ou por que não volta sem vender", () => {
    expect(backLine(effect(), money)).toBe(nb("R$ 14.285,71 → R$ 18.000,00."));
    expect(backLine(effect({ needs_selling_after: ["us_reits"] }), money)).toBe("não volta sem vender, porque REITs tem meta zero e valor.");
    expect(backLine(effect(), hidden)).not.toMatch(/14\.285/);
  });

  it("a folha de registro diz o caminho e o objetivo", () => {
    expect(registeredLine({ kind: "balanced" }, null)).toBe("Caminho registrado: Pela meta da carteira · sem objetivo");
    expect(
      registeredLine({ kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] }, { kind: "monthly_income", asset_class: null, income_mode: "average" }),
    ).toBe("Caminho registrado: Direcionado a FIIs · objetivo: Renda mensal (média)");
  });

  it("a linha do histórico: caminho, objetivo, distância e a medida do objetivo; os de antes dizem que não têm", () => {
    const base = { id: "c-1", amount: 1500, invested: 1490, change: 10, created_at: "2026-12-01T12:00:00Z", items: [] } as unknown as Contribution;
    expect(contributionStrategyLine(base, null, money)).toBe("Sem caminho registrado");
    const recorded: ContributionStrategy = {
      kind: "directed",
      classes: [{ asset_class: "br_reits", share: 100 }],
      objective_id: "g-1",
      goal_distance_before: 5,
      goal_distance_after: 4.41,
      objective_before: 390.83,
      objective_after: 402.83,
    };
    const directed: Contribution = { ...base, strategy: recorded };
    const income = { kind: "monthly_income" as const, asset_class: null, income_mode: "average" as const };
    expect(contributionStrategyLine(directed, income, money)).toBe(
      nb("Direcionado a FIIs · Renda mensal (média) · distância 5,00 → 4,41 p.p. · renda R$ 390,83 → R$ 402,83"),
    );
    expect(contributionStrategyLine({ ...directed, strategy: { ...recorded, kind: "balanced", classes: [], objective_id: null } }, null, money)).toBe(
      "Pela meta da carteira · distância 5,00 → 4,41 p.p.",
    );
    // Olho fechado: o R$ some, o p.p. fica.
    const masked = contributionStrategyLine(directed, income, hidden);
    expect(masked).toContain("distância 5,00 → 4,41 p.p.");
    expect(masked).not.toMatch(/390,83/);
  });
});

describe("faixa do prazo, aporte para o prazo e o mesmo valor em cada caminho", () => {
  const at = (months: number) => ({ state: "eta" as const, months, month: null, ceiling: null });
  const pair = (months: number) => ({ today: at(months), nominal: at(months) });

  it("a faixa vai do otimista ao pessimista, em reais de hoje", () => {
    expect(etaRangeText({ optimistic: pair(13), pessimistic: pair(16) })).toBe("faixa: 13 a 16 meses");
    expect(etaRangeText({ optimistic: pair(14), pessimistic: pair(14) })).toBe("faixa: 14 meses");
    const never = { state: "unreachable" as const, months: null, month: null, ceiling: null };
    expect(etaRangeText({ optimistic: pair(30), pessimistic: { today: never, nominal: never } })).toBe("faixa: 2 anos e 6 meses a não chega");
  });

  it("o aporte para o prazo: o valor, sem aporte novo, ou o motivo de não haver conta (nunca um traço mudo)", () => {
    expect(requiredText(659.8, { already_enough: true, reason: null }, money)).toBe(nb("R$ 659,80"));
    expect(requiredText(0, { already_enough: true, reason: null }, money)).toBe("sem aporte novo");
    expect(requiredText(null, { already_enough: false, reason: "no_yield" }, money)).toBe("sem conta: o dinheiro novo deste caminho não rende proventos");
    expect(requiredText(null, { already_enough: false, reason: "uncovered_month" }, money)).toBe("sem conta: algum mês do ano fica sem provento");
    expect(requiredText(null, { already_enough: false, reason: "out_of_reach" }, money)).toBe("sem conta: passaria de um quatrilhão de reais por mês");
    expect(requiredText(null, null, money)).toBe("sem conta");
    expect(requiredText(10, null, createMoney(true))).toBe(MASK_BRL);
  });

  it("o título conta quantos caminhos aproximam; sem metas por classe, diz o que as linhas comparam", () => {
    const of = (verdict: GoalEffect["verdict"] | null) => ({ goal_effect: { verdict } });
    expect(samePathsTitle(1500, [of("closer"), of("farther"), of("closer")], money)).toBe(nb("Com R$ 1.500,00, 2 dos 3 caminhos aproximam a carteira da meta; 1 afasta."));
    expect(samePathsTitle(1500, [of("closer"), of("unchanged")], money)).toBe(
      nb("Com R$ 1.500,00, 1 dos 2 caminhos aproxima a carteira da meta; 1 não mexe na distância."),
    );
    // Os que o veredito chama de "não muda" contam com o lado e o tamanho dito.
    const slight = (distance_after: number) => ({ goal_effect: { verdict: "unchanged" as const, distance_before: 5, distance_after } });
    expect(samePathsTitle(1000, [slight(5.02), slight(5.01), slight(4.99), of("farther")], money)).toBe(
      nb("Com R$ 1.000,00, 0 dos 4 caminhos aproximam a carteira da meta; 1 afasta; 2 afastam e 1 aproxima menos de 0,05 p.p."),
    );
    expect(samePathsTitle(1500, [of(null), of(null)], money)).toBe(nb("Com R$ 1.500,00, o quanto cada um dos 2 caminhos investe e paga a mais por mês."));
  });

  it("a distância depois vem com a palavra, nunca com seta", () => {
    expect(samePathDistance({ distance_after: 4.41, verdict: "closer" })).toBe("4,41 p.p. · aproxima");
    expect(samePathDistance({ distance_after: 6.56, verdict: "farther" })).toBe("6,56 p.p. · afasta");
    expect(samePathDistance({ distance_after: null, verdict: null })).toBe("sem metas por classe");
  });
});

describe("as marcas do imposto do ETF da B3", () => {
  it("o ETF de renda fixa diz a faixa do IR e que a conta usa a maior", () => {
    const money = createMoney(false);
    expect(markText({ code: "etf_tax_by_duration" }, money)).toBe("ETF de renda fixa: IR de 15% a 25% pelo prazo; conta 25%");
    expect(markTone({ code: "etf_tax_by_duration" })).toBe("info");
    expect(markText({ code: "tax_not_deducted" }, money)).toBe("IR da declaração não descontado");
    expect(markText({ code: "no_source_history" }, money)).toBe("Sem histórico de proventos na fonte");
  });
});

describe("objetivo de renda só com quem paga e valor numa classe (2026-12-09)", () => {
  it("decisão 3: na renda, quem parou ou nunca pagou fica fora dos caminhos; fora da renda, conta zero", () => {
    const notice = { code: "stopped" as const, symbols: ["XPTO3"] };
    const base = { missing: 0, missing_12m: null };
    expect(noticeText(notice, { ...base, kind: "monthly_income" }, money)).toBe("1 ativo não pagou nada em 12 meses e fica fora dos caminhos deste objetivo de renda: XPTO3.");
    expect(noticeText(notice, { ...base, kind: "net_worth" }, money)).toBe("1 ativo não pagou nada em 12 meses e conta zero: XPTO3.");
    expect(noticeText({ code: "never_paid", symbols: ["A11", "B11"] }, { ...base, kind: "monthly_income" }, money)).toBe(
      "2 ativos não pagaram provento nenhum no histórico e ficam fora dos caminhos deste objetivo de renda: A11 e B11.",
    );
  });

  it("decisão 3: quem não paga vai para o grupo com nome e contagem; o novo que já paga fica", () => {
    // Vale o `payer` do servidor: só `pays` e `young` pagam, com ou sem caminho.
    expect(notPayingBuy({ marks: [], paths: [], payer: "stopped" })).toBe(true);
    expect(notPayingBuy({ marks: [], paths: [], payer: "never_paid" })).toBe(true);
    expect(notPayingBuy({ marks: [], paths: [], payer: "unknown" })).toBe(true);
    expect(notPayingBuy({ marks: [], paths: [], payer: "young" })).toBe(false);
    expect(notPayingBuy({ marks: [{ code: "stopped" }], paths: ["balanced"], payer: "pays" })).toBe(false);
    // Servidor de antes do `payer`: as marcas, ou nenhum caminho comprar sem ser o novo que já paga.
    expect(notPayingBuy({ marks: [{ code: "stopped" }], paths: ["balanced"], payer: null })).toBe(true);
    expect(notPayingBuy({ marks: [{ code: "never_paid" }], paths: [], payer: null })).toBe(true);
    expect(notPayingBuy({ marks: [], paths: [], payer: null })).toBe(true);
    expect(notPayingBuy({ marks: [{ code: "insufficient_history" }], paths: [], payer: null })).toBe(false);
    expect(notPayingBuy({ marks: [{ code: "cut", value: 47 }], paths: ["balanced"], payer: null })).toBe(false);
    expect(notPayingLine([{ symbol: "XPTO3" }])).toBe("Não paga proventos, fora dos caminhos deste objetivo de renda: 1 (XPTO3)");
    expect(notPayingLine([{ symbol: "A11" }, { symbol: "B3" }])).toBe("Não pagam proventos, fora dos caminhos deste objetivo de renda: 2 (A11 e B3)");
  });

  it("valor numa classe: o título e o resumo nunca dizem 'em qualquer caminho'", () => {
    const data = buildStrategies(exampleModel({ kind: "class_value", income_mode: null, asset_class: "br_reits", target: 200_000, monthly_contribution: 800 }), {
      deadline: null,
      mix: null,
    });
    expect(boardTitle(data, money)).toMatch(/^Os caminhos que somam a FIIs pedem de R\$\s178\smil a R\$\s700\smil; aportando R\$\s800,00 por mês, FIIs chega à meta entre /);
    expect(pageSummary(data, money)).toMatch(/^Para R\$\s200\.000,00 em FIIs faltam R\$\s178\.000,00\. Só o que entra em FIIs soma/);
    expect(`${boardTitle(data, money)} ${pageSummary(data, money)}`).not.toMatch(/qualquer caminho|mesmo capital/);
  });

  it("o subtítulo do quadro leva o aporte de hoje (saiu do cabeçalho da coluna do prazo)", () => {
    expect(boardSubtitle({ kind: "monthly_income", monthly_contribution: 1500 }, money)).toMatch(/aporte de hoje: R\$\s1\.500,00 por mês/);
    expect(boardSubtitle({ kind: "net_worth", monthly_contribution: 2400 }, money)).toMatch(/aporte de hoje: R\$\s2\.400,00 por mês/);
  });
});
