import { describe, expect, it } from "vitest";
import type { SessionState } from "../../api/movementTypes";
import { createMoney } from "../../lib/money";
import type { DayTotal } from "../../lib/panel";
import { MOVEMENT_SCENARIOS } from "../../test/movementHandlers";
import { sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { scoreProgress } from "../objectives/scoreboardStory";
import {
  closingText,
  conquestCount,
  dayAnswer,
  dayMoment,
  extremesText,
  marketRule,
  momentText,
  objectiveLine,
  ownHoursText,
  staleText,
  type DayMoment,
} from "./homeStory";

const SHOWN = createMoney(false);
const HIDDEN = createMoney(true);
const ONE = { all: false, portfolios: 1 };
/** Os espaços do formatador de moeda são inseparáveis: aqui eles viram comuns. */
const plain = (text: string) => text.replaceAll("\u00a0", " ");
const total = (percent: number, delta: number): DayTotal => ({ percent, delta }) as DayTotal;
const at = (name: keyof typeof MOVEMENT_SCENARIOS): DayMoment => dayMoment(MOVEMENT_SCENARIOS[name].session_state);

describe("De quando é a variação do dia", () => {
  it.each([
    ["andamento", "Hoje, ao vivo"],
    ["a-caminho", "Hoje, no fechamento"],
    ["calmo", "Pregão de terça, 22/12"],
    ["sabado", "Pregão de sexta, 18/12"],
    ["feriado", "Bolsa fechada hoje, feriado. Pregão de quarta, 23/12"],
    ["primeiro-uso", "Último pregão"],
  ] as const)("%s: %s", (name, text) => {
    expect(momentText(at(name))).toBe(text);
  });

  it("o pregão de hoje já lido continua sendo hoje, no fechamento", () => {
    const read: SessionState = { ...MOVEMENT_SCENARIOS.calmo.session_state, last_session: "2026-12-23" };
    expect(momentText(dayMoment(read))).toBe("Hoje, no fechamento");
  });

  it("sem resposta do servidor, nunca diz hoje", () => {
    expect(momentText(dayMoment(undefined))).toBe("Último pregão");
  });

  it("a bolsa leva sempre a data do fechamento", () => {
    expect(closingText("2026-12-22", "2026-12-23")).toBe("Fechamento de terça, 22/12");
  });
});

describe("A frase do dia", () => {
  const say = (percent: number, delta: number, name: keyof typeof MOVEMENT_SCENARIOS, money = SHOWN, subject = ONE) =>
    plain(dayAnswer(total(percent, delta), at(name), subject, money));

  it("com o pregão aberto, no presente; depois dele, no passado", () => {
    expect(say(1.51, 496.6, "andamento")).toBe("Hoje a carteira sobe R$ 496,60 (+1,51%).");
    expect(say(-1.51, -496.6, "andamento")).toBe("Hoje a carteira cai R$ 496,60 (−1,51%).");
    expect(say(1.51, 496.6, "a-caminho")).toBe("Hoje a carteira subiu R$ 496,60 (+1,51%).");
    expect(say(-1.51, -496.6, "a-caminho")).toBe("Hoje a carteira caiu R$ 496,60 (−1,51%).");
  });

  it("no sábado e no feriado leva a data do pregão, sem a palavra hoje", () => {
    expect(say(1.51, 496.6, "sabado")).toBe("No pregão de sexta, 18/12, a carteira subiu R$ 496,60 (+1,51%).");
    expect(say(1.51, 496.6, "feriado")).toBe("No pregão de quarta, 23/12, a carteira subiu R$ 496,60 (+1,51%).");
    expect(say(1.51, 496.6, "primeiro-uso")).toBe("No último pregão, a carteira subiu R$ 496,60 (+1,51%).");
  });

  it("o que aparece como zero é estável", () => {
    expect(say(0.004, 1.2, "andamento")).toBe("Hoje a carteira está estável (0,00%).");
    expect(say(-0.004, -1.2, "a-caminho")).toBe("Hoje a carteira ficou estável (0,00%).");
  });

  it("com o olho fechado fica só o percentual", () => {
    expect(say(1.51, 496.6, "andamento", HIDDEN)).toBe("Hoje a carteira sobe 1,51%.");
    expect(say(-1.51, -496.6, "andamento", HIDDEN)).toBe("Hoje a carteira cai 1,51%.");
  });

  it("em Todas, conta a soma e quantas carteiras são", () => {
    expect(say(1.51, 496.6, "andamento", SHOWN, { all: true, portfolios: 2 })).toBe("Hoje a soma das 2 carteiras sobe R$ 496,60 (+1,51%).");
  });

  it("diz a maior alta e a maior baixa; a que não existe sai da frase", () => {
    const up = { symbol: "FORT3", percent: 3.1 };
    const down = { symbol: "GAMA11", percent: -1.94 };
    expect(extremesText(up, down)).toBe("Maior alta: FORT3, +3,10%. Maior baixa: GAMA11, −1,94%.");
    expect(extremesText(up, undefined)).toBe("Maior alta: FORT3, +3,10%.");
    expect(extremesText(undefined, down)).toBe("Maior baixa: GAMA11, −1,94%.");
    expect(extremesText(undefined, undefined)).toBe("");
  });
});

describe("Cripto e papéis dos EUA têm outro horário", () => {
  const btc = { asset_class: "crypto" as const, listed_on_b3: false };
  const cryptoFund = { asset_class: "crypto" as const, listed_on_b3: true };

  it("com a B3 fechada, avisa quem tem um deles; o fundo de cripto da B3 segue a B3", () => {
    expect(ownHoursText(at("sabado"), [btc])).toContain("Cripto e papéis dos EUA");
    expect(ownHoursText(at("sabado"), [cryptoFund])).toBeNull();
    expect(ownHoursText(at("andamento"), [btc])).toBeNull();
  });
});

describe("A linha de um objetivo", () => {
  it("o percentual é o do placar de Planejar, com os dois números em reais e o prazo", () => {
    const objective = sampleObjective({ target_date: "2034-12" });
    const line = objectiveLine(objective, SHOWN);
    expect(line.percentText).toBe(scoreProgress(objective).text);
    expect(plain(line.amounts)).toBe("R$ 250.000,00 de R$ 1.000.000,00");
    expect(line.notes.join(" · ")).toBe("prazo dez/2034");
  });

  it("na renda, os dois números e o percentual são do recebido, e a linha diz isso", () => {
    const objective = sampleIncomeObjective({ current: 900, income_received_closed: 402 });
    const line = objectiveLine(objective, SHOWN);
    expect(line.percentText).toBe(scoreProgress(objective).text);
    expect(plain(line.amounts)).toContain("R$ 402,00 de ");
    expect(line.notes).toContain(scoreProgress(objective).note);
  });

  it("com o olho fechado, nenhum valor em reais; o percentual fica", () => {
    const line = objectiveLine(sampleObjective(), HIDDEN);
    expect(line.amounts).not.toMatch(/\d/);
    expect(line.percentText).toMatch(/\d+,\d%/);
  });
});

describe("As frases curtas", () => {
  it("a regra da bolsa escreve o corte por extenso", () => {
    expect(marketRule(1_000_000)).toBe("Só papéis que costumam negociar R$ 1 milhão ou mais por dia.");
    expect(marketRule(2_500_000)).toBe("Só papéis que costumam negociar R$ 2,5 milhões ou mais por dia.");
  });

  it("os sem preço de hoje vêm pelo nome, e nada quando não há", () => {
    expect(staleText(["HOLD4", "NOVA3"])).toBe("Sem preço de hoje: HOLD4 e NOVA3.");
    expect(staleText([])).toBeNull();
  });

  it("conta as conquistas", () => {
    expect(conquestCount(1)).toBe("1 conquista");
    expect(conquestCount(3)).toBe("3 conquistas");
  });
});
