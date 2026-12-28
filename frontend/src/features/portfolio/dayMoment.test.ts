import { describe, expect, it } from "vitest";
import type { SessionState } from "../../api/movementTypes";
import type { DayMover, OwnCalendar, ShownDay } from "../../lib/panel";
import {
  countingDates,
  countingText,
  dayMoment,
  dayNoteCount,
  dayNotes,
  isCounting,
  isLive,
  momentText,
  onMoment,
  ownHoursText,
  staleText,
  whenText,
  type DayMoment,
} from "./dayMoment";

const clock = (over: Partial<SessionState>): SessionState => ({ state: "idle", today: "2026-12-21", closure: null, last_session: "2026-12-18", computing: null, ...over });
const onB3 = (day: string): ShownDay => ({ day, ownHours: false });
const own = (day: string): ShownDay => ({ day, ownHours: true });

/** O momento que existe: a cotação está sempre lá nestes casos. */
function moment(state: SessionState | undefined, shown: ShownDay): DayMoment {
  const found = dayMoment(state, shown);
  if (found === null) throw new Error("há cotação, então há momento");
  return found;
}

type MoverSeed = { day: string; change?: number | null; timing?: DayMover["timing"]; calendar?: OwnCalendar | null };

/** Quem conta no dia: por padrão, com preço de depois do dia mostrado. */
const mover = (label: string, { day, change = 1, timing = "after", calendar = "crypto" }: MoverSeed): DayMover => ({
  id: label,
  label,
  assetClass: "crypto",
  calendar,
  day,
  timing,
  changePercent: change,
  delta: 1,
  base: 100,
  since: null,
});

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
    // No meio da frase, sem maiúscula e sem vírgula.
    expect(onMoment(moment(clock({ state: "open" }), onB3("2026-12-21")))).toBe("hoje");
    expect(onMoment(moment(clock({}), onB3("2026-12-18")))).toBe("no pregão de sexta, 18/12");
  });
});

describe("A soma que leva preço de depois do dia mostrado", () => {
  const saturday = moment(clock({ today: "2026-12-19", closure: "weekend" }), onB3("2026-12-18"));
  // Sexta, 20/11: feriado só daqui, com Nova York aberta.
  const holiday = moment(clock({ today: "2026-11-20", closure: "black_consciousness", last_session: "2026-11-19" }), onB3("2026-11-19"));
  // Natal: o pregão de quarta, os EUA de quinta e a cripto de hoje.
  const christmas = moment(clock({ today: "2026-12-25", closure: "christmas", last_session: "2026-12-23" }), onB3("2026-12-23"));
  const coin = (day: string) => mover("BTC", { day });
  const us = (day: string, label = "ACME") => mover(label, { day, calendar: "us" });
  const bond = (day: string) => mover("Tesouro Selic 2029", { day, calendar: "treasury" });
  const paper = mover("AAA3", { day: "2026-12-18", timing: "day", calendar: null });

  it.each([
    ["sábado, com cripto", [paper, coin("2026-12-19")], saturday, "a cripto de hoje", "a cripto de 19/12"],
    ["feriado daqui, com papel dos EUA", [us("2026-11-20")], holiday, "os papéis dos EUA de hoje", "os papéis dos EUA de 20/11"],
    ["cripto e EUA no mesmo dia", [us("2026-11-20"), coin("2026-11-20")], holiday, "a cripto e os papéis dos EUA de hoje", "a cripto e os papéis dos EUA de 20/11"],
    [
      "cripto e EUA em dias diferentes",
      [coin("2026-12-25"), us("2026-12-24")],
      christmas,
      "a cripto de hoje e os papéis dos EUA de quinta, 24/12",
      "a cripto de 25/12 e os papéis dos EUA de 24/12",
    ],
    ["título com preço de um dia sem B3", [bond("2026-12-24")], christmas, "os títulos do Tesouro de quinta, 24/12", "os títulos do Tesouro de 24/12"],
    ["o tipo com mais de um dia vale pelo mais novo", [us("2026-12-24"), us("2026-12-25", "BETA")], christmas, "os papéis dos EUA de hoje", "os papéis dos EUA de 25/12"],
  ])("%s", (_case, movers, when, phrase, dated) => {
    expect(isCounting(movers)).toBe(true);
    expect(countingText(movers, when)).toBe(`, contando ${phrase}`);
    expect(countingDates(movers)).toBe(`, contando ${dated}`);
  });

  it("com o relógio fora do ar, a data vai inteira", () => {
    expect(countingText([coin("2026-12-19")], moment(undefined, onB3("2026-12-18")))).toBe(", contando a cripto de sábado, 19/12/2026");
  });

  it("sem ninguém de depois, não há oração: nem pelo título atrasado, nem pelo papel parado", () => {
    const late = mover("Tesouro Selic 2029", { day: "2026-12-17", timing: "late", calendar: "treasury" });
    const stopped = mover("HOLD4", { day: "2026-12-16", timing: "stale", calendar: null, change: null });
    expect(isCounting([paper, late, stopped])).toBe(false);
    expect(countingText([paper, late, stopped], saturday)).toBe("");
    expect(countingDates([paper, late, stopped])).toBe("");
  });
});

describe("As linhas embaixo das altas e baixas", () => {
  const saturday = moment(clock({ today: "2026-12-19", closure: "weekend" }), onB3("2026-12-18"));
  const open = moment(clock({ state: "open", today: "2026-12-23" }), onB3("2026-12-23"));
  const coin = mover("BTC", { day: "2026-12-19", change: -1.94 });
  const note = "Treasury Note 4,5% 15/06/2029";
  const late = (day: string) => mover(note, { day, change: 0.92, timing: "late", calendar: "treasury" });

  const out = (movers: DayMover[]) => ({ movers, stale: [], unmeasured: [] });

  it("um ativo e vários no mesmo dia, com as casas da tela", () => {
    const acme = mover("ACME", { day: "2026-12-19", change: 0.8, calendar: "us" });
    expect(dayNotes(out([coin]), saturday, 2)).toEqual(["Também no resultado do dia, com o preço de hoje: BTC, −1,94%."]);
    expect(dayNotes(out([coin]), saturday, 1)).toEqual(["Também no resultado do dia, com o preço de hoje: BTC, −1,9%."]);
    expect(dayNotes(out([acme, coin]), saturday, 2)).toEqual(["Também no resultado do dia, com o preço de hoje: BTC, −1,94%; ACME, +0,80%."]);
  });

  it("uma linha por dia, do mais novo para o mais antigo, e no fim os sem preço e os sem fechamento anterior", () => {
    const movers = [late("2026-12-17"), coin, mover("HOLD4", { day: "2026-12-16", timing: "stale", calendar: null, change: null })];
    const notes = dayNotes({ movers, stale: ["HOLD4"], unmeasured: ["NOVA3"] }, saturday, 2);
    expect(notes).toEqual([
      "Também no resultado do dia, com o preço de hoje: BTC, −1,94%.",
      `Também no resultado do dia, com o preço de quinta, 17/12: ${note}, +0,92%.`,
      "Sem preço de sexta, 18/12: HOLD4.",
      "Sem fechamento anterior: NOVA3.",
    ]);
    // O lugar delas é contado antes de o número chegar; quem não tem fechamento só se sabe com ele.
    expect(dayNoteCount(movers)).toBe(notes.length - 1);
  });

  it("com o pregão aberto, o título leva o dia do último preço", () => {
    expect(dayNotes(out([late("2026-12-22")]), open, 2)).toEqual([`Também no resultado do dia, com o preço de terça, 22/12: ${note}, +0,92%.`]);
  });

  it("do sexto em diante, só quantos são: ficam os cinco que mais andaram", () => {
    const six = [0.1, -6, 2, -3, 4, 5].map((change, index) => mover(`COIN${index}`, { day: "2026-12-19", change }));
    expect(dayNotes(out(six), saturday, 2)).toEqual([
      "Também no resultado do dia, com o preço de hoje: COIN1, −6,00%; COIN5, +5,00%; COIN4, +4,00%; COIN3, −3,00%; COIN2, +2,00%; e mais 1, na lista da Carteira.",
    ]);
  });

  it("quem foi comprado depois do fechamento não tem variação a dizer; e sem ninguém, nenhuma linha", () => {
    expect(dayNotes(out([mover("BTC", { day: "2026-12-19", change: null })]), saturday, 2)).toEqual([]);
    expect(dayNotes(out([mover("AAA3", { day: "2026-12-18", timing: "day", calendar: null })]), saturday, 2)).toEqual([]);
    expect(dayNoteCount([])).toBe(0);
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
  const stock = { calendar: null };
  const coin = { calendar: "crypto" as const };
  const treasury = { calendar: "treasury" as const };

  it("com a B3 fechada, diz por que a cripto sai das listas e onde ela aparece", () => {
    expect(ownHoursText(closed, [stock, coin])).toBe(
      "Cripto e papéis dos EUA seguem o próprio horário: quando o preço já é de depois do pregão, eles saem das listas e aparecem embaixo delas, com o dia.",
    );
    expect(ownHoursText(closed, [stock])).toBeNull();
    expect(ownHoursText(live, [stock, coin])).toBeNull();
    // Sem papel da B3 o dia já é o da cripto: não há "depois".
    expect(ownHoursText(moment(clock({}), own("2026-12-19")), [coin])).toBeNull();
  });

  it("o título do Tesouro tem o preço um dia depois, com o pregão aberto ou fechado", () => {
    for (const when of [live, closed]) expect(ownHoursText(when, [stock, treasury])).toBe(
        "O preço dos títulos do Tesouro sai um dia depois. Enquanto o do dia não sai, eles ficam fora das listas e aparecem embaixo delas, com o dia do último preço.",
      );
  });
});
