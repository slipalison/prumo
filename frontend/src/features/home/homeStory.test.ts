import { describe, expect, it } from "vitest";
import { createMoney } from "../../lib/money";
import type { DayTotal } from "../../lib/panel";
import { sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { scoreProgress } from "../objectives/scoreboardStory";
import type { DayMoment } from "../portfolio/dayMoment";
import { closingText, conquestCount, dayAnswer, extremesText, marketRule, objectiveLine } from "./homeStory";

const SHOWN = createMoney(false);
const HIDDEN = createMoney(true);
const ONE = { all: false, portfolios: 1 };
/** Os espaços do formatador de moeda são inseparáveis: aqui eles viram comuns. */
const plain = (text: string) => text.replaceAll("\u00a0", " ");
const total = (percent: number, delta: number): DayTotal => ({ percent, delta }) as DayTotal;
const LIVE: DayMoment = { kind: "today", pace: "live", today: "2026-12-23" };
const CLOSED: DayMoment = { kind: "today", pace: "closed", today: "2026-12-23" };
const FRIDAY: DayMoment = { kind: "past", day: "2026-12-18", ownHours: false, today: "2026-12-19", holiday: false };
const COIN_TODAY: DayMoment = { kind: "today", pace: "quote", today: "2026-12-23" };
const COIN_FRIDAY: DayMoment = { ...FRIDAY, ownHours: true };

describe("O fechamento da bolsa", () => {
  it("leva sempre a data", () => {
    expect(closingText("2026-12-22", "2026-12-23")).toBe("Fechamento de terça, 22/12");
  });
});

describe("A frase do dia", () => {
  const say = (percent: number, delta: number, moment: DayMoment, money = SHOWN, subject = ONE, counting = "") =>
    plain(dayAnswer(total(percent, delta), moment, subject, money, counting));

  it("com o pregão aberto, no presente; depois dele, no passado", () => {
    expect(say(1.51, 496.6, LIVE)).toBe("Hoje a carteira sobe R$ 496,60 (+1,51%).");
    expect(say(-1.51, -496.6, LIVE)).toBe("Hoje a carteira cai R$ 496,60 (−1,51%).");
    expect(say(1.51, 496.6, CLOSED)).toBe("Hoje a carteira subiu R$ 496,60 (+1,51%).");
    expect(say(-1.51, -496.6, CLOSED)).toBe("Hoje a carteira caiu R$ 496,60 (−1,51%).");
  });

  it("com os preços de outro dia leva a data do pregão, sem a palavra hoje", () => {
    expect(say(1.51, 496.6, FRIDAY)).toBe("No pregão de sexta, 18/12, a carteira subiu R$ 496,60 (+1,51%).");
  });

  it("sem papel da B3, fala da cotação, e não de um pregão que não houve", () => {
    expect(say(1.51, 496.6, COIN_TODAY)).toBe("Hoje a carteira subiu R$ 496,60 (+1,51%).");
    expect(say(-1.51, -496.6, COIN_FRIDAY)).toBe("Na cotação de sexta, 18/12, a carteira caiu R$ 496,60 (−1,51%).");
  });

  it("o que aparece como zero é estável", () => {
    expect(say(0.004, 1.2, LIVE)).toBe("Hoje a carteira está estável (0,00%).");
    expect(say(-0.004, -1.2, CLOSED)).toBe("Hoje a carteira ficou estável (0,00%).");
  });

  it("com o olho fechado fica só o percentual", () => {
    expect(say(1.51, 496.6, LIVE, HIDDEN)).toBe("Hoje a carteira sobe 1,51%.");
    expect(say(-1.51, -496.6, LIVE, HIDDEN)).toBe("Hoje a carteira cai 1,51%.");
  });

  it("em Todas, conta a soma e quantas carteiras são", () => {
    expect(say(1.51, 496.6, LIVE, SHOWN, { all: true, portfolios: 2 })).toBe("Hoje a soma das 2 carteiras sobe R$ 496,60 (+1,51%).");
  });

  it("a oração de quem conta com preço de depois fica junto do número que ela qualifica", () => {
    const coin = ", contando a cripto de hoje";
    expect(say(1.3, 976.86, FRIDAY, SHOWN, ONE, coin)).toBe("No pregão de sexta, 18/12, a carteira subiu R$ 976,86 (+1,30%), contando a cripto de hoje.");
    expect(say(-0.14, -210, FRIDAY, SHOWN, ONE, coin)).toBe("No pregão de sexta, 18/12, a carteira caiu R$ 210,00 (−0,14%), contando a cripto de hoje.");
    expect(say(0.004, 1.2, FRIDAY, SHOWN, ONE, coin)).toBe("No pregão de sexta, 18/12, a carteira ficou estável (0,00%), contando a cripto de hoje.");
    expect(say(1.3, 976.86, FRIDAY, HIDDEN, ONE, coin)).toBe("No pregão de sexta, 18/12, a carteira subiu 1,30%, contando a cripto de hoje.");
    expect(say(1.3, 976.86, FRIDAY, SHOWN, { all: true, portfolios: 3 }, coin)).toBe(
      "No pregão de sexta, 18/12, a soma das 3 carteiras subiu R$ 976,86 (+1,30%), contando a cripto de hoje.",
    );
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

  it("conta as conquistas", () => {
    expect(conquestCount(1)).toBe("1 conquista");
    expect(conquestCount(3)).toBe("3 conquistas");
  });
});
