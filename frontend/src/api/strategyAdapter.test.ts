import { describe, expect, it } from "vitest";
import { buildStrategies, exampleModel, reachedModel, type FakeModel, type FakeQuery } from "../test/strategyFake";
import { toServer } from "../test/strategyWire";
import { fromServer, headlineOf, strategyId } from "./strategyAdapter";
import type { ServerStrategies } from "./strategyServer";

/*
 * A tela lê a forma de `fromServer`; o servidor manda a de docs/api.md. O
 * banco falso faz o caminho inverso (`toServer`): se a volta não devolve a
 * mesma coisa, a tela dos testes e da demonstração não seria a do servidor.
 */

/** O modelo com a cesta pelos critérios em FIIs e Ações Nacionais (frente H). */
function withBasket(members = 5): FakeModel {
  return {
    ...exampleModel(),
    basket: [
      { asset_class: "br_stocks", members, outside: Math.min(members, 2), total: 13 },
      { asset_class: "br_reits", members, outside: Math.min(members, 1), total: 10 },
    ],
  };
}

function cases(): Array<[string, FakeModel, FakeQuery]> {
  const noTargets = exampleModel();
  for (const c of noTargets.classes) c.target_percent = 0;
  return [
    ["renda pela média, sem prazo", exampleModel(), { deadline: null, mix: null }],
    ["renda todo mês, prazo e sob medida", exampleModel({ income_mode: "floor" }), { deadline: "2030-06", mix: [{ asset_class: "br_reits", share: 60 }, { asset_class: "br_stocks", share: 40 }] }],
    ["patrimônio com prazo", exampleModel({ kind: "net_worth", income_mode: null, target: 1_000_000, saved_deadline: "2036-12" }), { deadline: null, mix: null }],
    ["valor numa classe", exampleModel({ kind: "class_value", income_mode: null, asset_class: "br_reits", target: 200_000, saved_deadline: null }), { deadline: null, mix: null }],
    ["sem metas por classe", noTargets, { deadline: null, mix: null }],
    ["caminho guardado", exampleModel({}, { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] }), { deadline: null, mix: null }],
    ["meta prevista e ainda não recebida, com quem nunca pagou", reachedModel(), { deadline: null, mix: null }],
    ["meta prevista e recebida", reachedModel({ received: 7200, received_eta: null }), { deadline: "2030-06", mix: null }],
    ["com a cesta e o sob medida (o servidor manda a cesta no fim)", withBasket(), { deadline: null, mix: [{ asset_class: "br_reits", share: 60 }, { asset_class: "br_stocks", share: 40 }] }],
    ["cesta sem membros", withBasket(0), { deadline: null, mix: null }],
  ];
}

describe("fromServer: a resposta do servidor na forma da tela", () => {
  it.each(cases())("%s: a volta devolve a mesma coisa", (_name, model, query) => {
    const screen = buildStrategies(model, query);
    expect(fromServer(toServer(screen))).toEqual(screen);
  });

  it("Valor e Tempo: o dinheiro chega em número; faixa que não chega e capital sem conta ficam null; sem headline, null", () => {
    expect(
      headlineOf({
        basis: "average",
        capital: 180_000,
        monthly: 1000,
        time: { today: { months: 44, date: "2030-08", from: "2030-03", to: "2031-02" }, nominal: { months: 47, date: "2030-11", from: null, to: null } },
        received: { months: 52, date: "2031-04" },
        contributed: 44_000,
        deadline_monthly: 1500.5,
      }),
    ).toEqual({
      basis: "average",
      capital: 180_000,
      monthly: 1000,
      time: { today: { months: 44, date: "2030-08", from: "2030-03", to: "2031-02" }, nominal: { months: 47, date: "2030-11", from: null, to: null } },
      received: { months: 52, date: "2031-04" },
      contributed: 44_000,
      deadline_monthly: 1500.5,
    });
    // Renda Fixa direcionada no objetivo de renda: sem capital (o motivo vai em `capital.reason`) e sem prazo.
    const blocked = headlineOf({ basis: "average", capital: null, monthly: 1000, time: null, received: null, contributed: null, deadline_monthly: null });
    expect(blocked).toMatchObject({ capital: null, time: null, received: null, contributed: null, deadline_monthly: null });
    expect(headlineOf(null)).toBeNull();
    expect(headlineOf(undefined)).toBeNull();
    const old = toServer(buildStrategies(exampleModel(), { deadline: null, mix: null }));
    const withoutHeadline = { ...old, strategies: old.strategies.map((entry) => ({ ...entry, headline: undefined })) };
    expect(fromServer(withoutHeadline).strategies.every((e) => e.headline === null)).toBe(true);
  });

  it("objetivo de renda: o aviso class_blocked/excluded vira a classe que não paga; o payer chega em cada ativo", () => {
    const wire = toServer(buildStrategies(exampleModel(), { deadline: null, mix: null }));
    const fixed = wire.strategies.find((e) => e.kind === "directed" && e.classes.some((c) => c.asset_class === "fixed_income"));
    expect(fixed?.capital.reason).toBe("no_yield");
    expect(fixed?.notices).toEqual([{ code: "class_blocked", asset_class: "fixed_income", amount: 0, reason: "excluded" }]);
    const data = fromServer(wire);
    expect(data.strategies.find((e) => e.id === "directed:fixed_income")?.gap).toEqual({ code: "class_excluded" });
    // Sem o aviso, o mesmo motivo é só "não rende".
    const plain = fromServer({ ...wire, strategies: wire.strategies.map((e) => ({ ...e, notices: [] })) });
    expect(plain.strategies.find((e) => e.id === "directed:fixed_income")?.gap).toEqual({ code: "no_yield" });
    expect(data.buys.find((b) => b.symbol === "XPTO3")?.payer).toBe("stopped");
    expect(data.buys.find((b) => b.symbol === "XPTO3")?.paths).toEqual([]);
    // Servidor de antes do campo: `payer` null.
    const old = fromServer({ ...wire, assets: wire.assets.map((asset) => ({ ...asset, payer: undefined })) });
    expect(old.buys.every((b) => b.payer === null)).toBe(true);
  });

  it("no valor numa classe o capital é por caminho; no patrimônio, o mesmo em todos", () => {
    const fii = buildStrategies(exampleModel({ kind: "class_value", income_mode: null, asset_class: "br_reits", target: 200_000, saved_deadline: null }), { deadline: null, mix: null });
    const capitals = new Set(fii.strategies.filter((e) => e.gap === null).map((e) => e.capital));
    expect(capitals.size).toBeGreaterThan(1);
    expect(fii.strategies.find((e) => e.id === "directed:br_reits")?.capital).toBe(178_000);
    const worth = buildStrategies(exampleModel({ kind: "net_worth", income_mode: null, target: 1_000_000, saved_deadline: "2036-12" }), { deadline: null, mix: null });
    expect(new Set(worth.strategies.filter((e) => e.gap === null).map((e) => e.headline?.capital)).size).toBe(1);
    expect(worth.strategies.every((e) => e.headline?.deadline_monthly === e.required_contribution)).toBe(true);
  });

  it("o caminho tem chave estável pela estratégia", () => {
    expect(strategyId({ kind: "balanced", classes: [], custom: false })).toBe("balanced");
    expect(strategyId({ kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }], custom: false })).toBe("directed:br_reits");
    expect(
      strategyId({
        kind: "directed",
        classes: [
          { asset_class: "br_reits", share: 60 },
          { asset_class: "br_stocks", share: 40 },
        ],
        custom: true,
      }),
    ).toBe("mix:br_reits:60,br_stocks:40");
  });

  it("os motivos do servidor viram o motivo da linha", () => {
    const server = toServer(buildStrategies(exampleModel(), { deadline: null, mix: null }));
    const [first, second] = server.strategies;
    if (!first || !second) throw new Error("sem caminhos");
    const reasons: ServerStrategies = {
      ...server,
      strategies: [
        { ...first, capital: { ...first.capital, capital: null, reason: "not_reached", unallocated: 12 } },
        { ...second, capital: { ...second.capital, capital: 0, reason: "already_there" } },
      ],
    };
    const [notReached, there] = fromServer(reasons).strategies;
    expect(notReached?.gap).toEqual({ code: "not_reached" });
    expect(there?.gap).toBeNull();
    expect(there?.capital).toBe(0);
  });

  it("sem estimativa de renda, a página avisa e o quanto falta é a meta inteira", () => {
    const server = toServer(buildStrategies(exampleModel(), { deadline: null, mix: null }));
    const bare: ServerStrategies = { ...server, capacity: null, sources: { ...server.sources, quotes_updated_at: null } };
    const data = fromServer(bare);
    expect(data.notices[0]).toEqual({ code: "no_estimate" });
    expect(data.missing).toBe(data.target);
    expect(data.months_today).toBeNull();
    expect(data.sources.as_of).toBe(server.today);
  });

  it("a curva e a sensibilidade do servidor chegam à tela, com o índice do caminho virando a chave", () => {
    const screen = buildStrategies(exampleModel(), { deadline: "2028-12", mix: null });
    const server = toServer(screen);
    const marked = server.sensitivity.find((row) => row.path !== null);
    expect(marked).toBeDefined();
    expect(server.strategies.every((e) => e.curve.length > 1)).toBe(true);
    const data = fromServer(server);
    const row = data.sensitivity.find((r) => r.rate_percent === marked?.rate_percent && r.path_id !== null);
    expect(row?.path_id).toBe(data.strategies[marked?.path ?? -1]?.id);
    expect(data.strategies[0]?.eta_range?.pessimistic.today.state).toBeDefined();
    expect(data.strategies[0]?.required_note).toEqual(expect.objectContaining({ reason: null }));
  });

  it("prazo guardado que passou: sem conta e o servidor diz", () => {
    const model = exampleModel({ saved_deadline: "2026-10" });
    const data = fromServer(toServer(buildStrategies(model, { deadline: null, mix: null })));
    expect(data.deadline_passed).toBe(true);
    expect(data.deadline_source).toBe("saved");
    expect(data.strategies.every((e) => e.required_contribution === null && e.required_note === null)).toBe(true);
  });

  it("as marcas trazem o número que a frase cita", () => {
    const server = toServer(buildStrategies(exampleModel(), { deadline: null, mix: null }));
    const asset = server.assets[0];
    if (!asset) throw new Error("sem ativos");
    const base = { percent: null, years: null, window: null, amount: null, yahoo: null, b3: null };
    const marked: ServerStrategies = {
      ...server,
      assets: [
        {
          ...asset,
          marks: [
            // O servidor manda o corte negativo: a frase diz "47% abaixo", sem o sinal.
            { ...base, code: "cut", percent: -47.06 },
            { ...base, code: "short_history", years: 3 },
            { ...base, code: "amortization_excluded", amount: 0.8 },
            { ...base, code: "sources_disagree", yahoo: 1.1, b3: 1.2 },
          ],
        },
      ],
    };
    expect(fromServer(marked).buys[0]?.marks).toEqual([
      { code: "cut", value: 47.06 },
      { code: "short_history", value: 3 },
      { code: "amortization_excluded", value: 0.8 },
      { code: "sources_disagree" },
    ]);
  });
});
