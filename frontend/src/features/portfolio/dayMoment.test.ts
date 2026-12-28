import { describe, expect, it } from "vitest";
import type { SessionState } from "../../api/movementTypes";
import type { ShownDay } from "../../lib/panel";
import { dayMoment, isLive, momentText, ownHoursText, staleText, whenText, type DayMoment } from "./dayMoment";

const clock = (over: Partial<SessionState>): SessionState => ({ state: "idle", today: "2026-12-21", closure: null, last_session: "2026-12-18", computing: null, ...over });
const onB3 = (day: string): ShownDay => ({ day, ownHours: false });
const own = (day: string): ShownDay => ({ day, ownHours: true });

/** O momento que existe: a cotação está sempre lá nestes casos. */
function moment(state: SessionState | undefined, shown: ShownDay): DayMoment {
  const found = dayMoment(state, shown);
  if (found === null) throw new Error("há cotação, então há momento");
  return found;
}

describe("De quando é a variação do dia", () => {
  it.each([
    ["segunda às 10h05, com os preços ainda de sexta", clock({ state: "open" }), onB3("2026-12-18"), "Pregão de sexta, 18/12"],
    ["segunda às 11h, com o primeiro preço do dia", clock({ state: "open" }), onB3("2026-12-21"), "Hoje, ao vivo"],
    ["segunda antes da abertura", clock({}), onB3("2026-12-18"), "Pregão de sexta, 18/12"],
    ["à espera do arquivo do dia", clock({ state: "awaiting_file" }), onB3("2026-12-21"), "Hoje, no fechamento"],
    ["o arquivo do dia já lido", clock({ last_session: "2026-12-21" }), onB3("2026-12-21"), "Hoje, no fechamento"],
    ["sábado", clock({ today: "2026-12-19", closure: "weekend" }), onB3("2026-12-18"), "Pregão de sexta, 18/12"],
    ["feriado", clock({ today: "2026-12-25", closure: "christmas", last_session: "2026-12-23" }), onB3("2026-12-23"), "Bolsa fechada hoje, feriado. Pregão de quarta, 23/12"],
    ["o arquivo de sexta atrasado", clock({ today: "2026-12-19", closure: "weekend", last_session: "2026-12-17" }), onB3("2026-12-18"), "Pregão de sexta, 18/12"],
    ["a primeira leitura do mercado ainda não saiu", clock({ last_session: null }), onB3("2026-12-18"), "Pregão de sexta, 18/12"],
    ["o relógio fora do ar", undefined, onB3("2026-12-18"), "Pregão de sexta, 18/12/2026"],
  ])("%s", (_case, state, shown, text) => {
    expect(momentText(moment(state, shown))).toBe(text);
  });

  it("só cripto: a cotação de hoje num sábado, e nunca um pregão", () => {
    const saturday = clock({ today: "2026-12-19", closure: "weekend" });
    expect(momentText(moment(saturday, own("2026-12-19")))).toBe("Hoje, na última cotação");
    expect(momentText(moment(saturday, own("2026-12-18")))).toBe("Cotação de sexta, 18/12");
    expect(momentText(moment(clock({ state: "open" }), own("2026-12-21")))).toBe("Hoje, na última cotação");
    // O feriado da B3 não diz nada de quem não negocia nela.
    expect(momentText(moment(clock({ today: "2026-12-25", closure: "christmas" }), own("2026-12-24")))).toBe("Cotação de quinta, 24/12");
  });

  it("sem cotação nenhuma, não há dia a mostrar", () => {
    expect(dayMoment(clock({ state: "open" }), null)).toBeNull();
  });

  it("só o pregão aberto, com o preço dele, é no presente", () => {
    expect(isLive(moment(clock({ state: "open" }), onB3("2026-12-21")))).toBe(true);
    expect(isLive(moment(clock({ state: "open" }), onB3("2026-12-18")))).toBe(false);
    expect(isLive(moment(clock({ state: "awaiting_file" }), onB3("2026-12-21")))).toBe(false);
  });

  it("o começo da frase leva o dia das cotações", () => {
    expect(whenText(moment(clock({ state: "open" }), onB3("2026-12-21")))).toBe("Hoje");
    expect(whenText(moment(clock({ state: "open" }), onB3("2026-12-18")))).toBe("No pregão de sexta, 18/12,");
    expect(whenText(moment(clock({}), own("2026-12-19")))).toBe("Na cotação de sábado, 19/12,");
    expect(whenText(moment(undefined, onB3("2026-12-18")))).toBe("No pregão de sexta, 18/12/2026,");
  });
});

describe("Os papéis sem negócio no dia", () => {
  it("vêm pelo nome, com o dia que falta; nada quando não há", () => {
    expect(staleText(["HOLD4", "NOVA3"], moment(clock({ state: "open" }), onB3("2026-12-21")))).toBe("Sem preço de hoje: HOLD4 e NOVA3.");
    expect(staleText(["HOLD4"], moment(clock({}), onB3("2026-12-18")))).toBe("Sem preço de sexta, 18/12: HOLD4.");
    expect(staleText(["NOVA3"], null)).toBe("Sem preço: NOVA3.");
    expect(staleText([], moment(clock({}), onB3("2026-12-18")))).toBeNull();
  });
});

describe("Quem não segue o pregão da B3", () => {
  const live = moment(clock({ state: "open" }), onB3("2026-12-21"));
  const closed = moment(clock({}), onB3("2026-12-18"));
  const stock = { asset_class: "br_stocks" as const, listed_on_b3: true, treasury: false };
  const coin = { asset_class: "crypto" as const, listed_on_b3: false, treasury: false };
  const cryptoFund = { asset_class: "crypto" as const, listed_on_b3: true, treasury: false };
  const treasury = { asset_class: "fixed_income" as const, listed_on_b3: false, treasury: true };

  it("com a B3 fechada, avisa que cripto pode ter andado depois; o fundo de cripto da B3 segue a B3", () => {
    expect(ownHoursText(closed, [stock, coin])).toContain("Cripto e papéis dos EUA");
    expect(ownHoursText(closed, [stock, cryptoFund])).toBeNull();
    expect(ownHoursText(live, [stock, coin])).toBeNull();
    // Sem papel da B3 o dia já é o da cripto: não há "depois".
    expect(ownHoursText(moment(clock({}), own("2026-12-19")), [coin])).toBeNull();
  });

  it("o título do Tesouro tem o preço um dia depois, com o pregão aberto ou fechado", () => {
    for (const when of [live, closed]) expect(ownHoursText(when, [stock, treasury])).toContain("títulos do Tesouro");
  });
});
