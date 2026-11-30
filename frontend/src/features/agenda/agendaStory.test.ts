import { describe, expect, it } from "vitest";
import type { AgendaEvent, AgendaEventType } from "../../api/agendaTypes";
import { createMoney, MASK_BRL } from "../../lib/money";
import { income, ITSA } from "../../test/agendaHandlers";
import { agendaAnswer, eventsSentence } from "./agendaStory";

const shown = createMoney(false);
const hidden = createMoney(true);

const event = (type: AgendaEventType, fields: Partial<AgendaEvent> = {}): AgendaEvent => ({
  date: "2026-12-01",
  type,
  assets: [ITSA],
  income: null,
  unusual: null,
  document: null,
  closure: null,
  ...fields,
});

const payment = (net: number, state: "upcoming" | "undated" = "upcoming") => event("income_payment", { income: income({ net, state }) });

describe("a resposta do topo da Agenda", () => {
  it("conta por tipo, o dinheiro primeiro, com a soma dos pagamentos", () => {
    const events = [event("results"), payment(94), event("income_record"), payment(51), event("income_record")];
    expect(eventsSentence(events, shown)).toMatch(/^2 pagamentos \(R\$\s145,00\), 2 datas com e 1 resultado$/);
    expect(agendaAnswer(events, "Nos próximos 30 dias", shown, false)).toMatch(
      /^Nos próximos 30 dias: 2 pagamentos \(R\$\s145,00\), 2 datas com e 1 resultado\.$/,
    );
  });

  it("usa o singular, e o compacto acima de mil reais", () => {
    expect(eventsSentence([payment(1234.5)], shown)).toMatch(/^1 pagamento \(R\$\s1,2\smil\)$/);
    expect(eventsSentence([event("material_fact")], shown)).toBe("1 fato relevante");
    expect(eventsSentence([event("notice"), event("notice")], shown)).toBe("2 comunicados e avisos");
  });

  it("marca com ~ a soma que ainda tem valor estimado", () => {
    expect(eventsSentence([payment(10), payment(5, "undated")], shown)).toMatch(/^2 pagamentos \(~R\$\s15,00\)$/);
  });

  it("com mais de quatro tipos, cita três e junta o resto", () => {
    const events = [
      payment(10),
      event("income_record"),
      event("unusual_income"),
      event("results"),
      event("material_fact"),
      event("market_closed", { assets: [] }),
      event("market_closed", { assets: [] }),
    ];
    expect(eventsSentence(events, shown)).toMatch(/^1 pagamento \(R\$\s10,00\), 1 data com, 1 provento fora do padrão e mais 4 eventos$/);
  });

  it("sem evento diz que não há nada, e se é com os filtros", () => {
    expect(agendaAnswer([], "Nos próximos 30 dias", shown, false)).toBe("Nada na agenda nos próximos 30 dias.");
    expect(agendaAnswer([], "Em dezembro de 2026", shown, true)).toBe("Nada na agenda em dezembro de 2026 com esses filtros.");
    expect(agendaAnswer([event("results")], "Em dezembro de 2026", shown, true)).toBe("Em dezembro de 2026 com esses filtros: 1 resultado.");
  });

  it("com o olho fechado a soma vira máscara e a contagem fica", () => {
    expect(eventsSentence([payment(94), payment(51)], hidden)).toBe(`2 pagamentos (${MASK_BRL})`);
  });
});
