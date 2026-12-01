import { describe, expect, it } from "vitest";
import { linkedAlerts, sampleAlerts } from "../../test/alertsHandlers";
import { alertsSummary, CHOICES_LATER, telegramStage, WITHOUT_TELEGRAM } from "./alertsStory";

const noBot = () => sampleAlerts({ telegram: { configured: false, bot_username: null, linked: false, linked_at: null } });

describe("alertsStory", () => {
  it("diz em que ponto da ligação a tela está", () => {
    expect(telegramStage(noBot())).toBe("server-off");
    expect(telegramStage(sampleAlerts())).toBe("unlinked");
    expect(telegramStage(linkedAlerts())).toBe("linked");
  });

  it("a frase do topo informa, sem mandar a pessoa fazer nada", () => {
    expect(alertsSummary(noBot())).toBe("Os alertas estão desligados: o servidor ainda não tem o bot do Telegram.");
    expect(alertsSummary(sampleAlerts())).toBe("O Telegram não está ligado, então nada é enviado por enquanto.");
    expect(alertsSummary({ ...linkedAlerts(), send_at: "07:30" })).toBe("Um resumo por dia, às 07:30, no Telegram, só quando há algo a dizer.");
  });

  it("os avisos da tela não insistem nem aconselham", () => {
    for (const text of [CHOICES_LATER, WITHOUT_TELEGRAM, alertsSummary(sampleAlerts()), alertsSummary(noBot())]) {
      expect(text).not.toMatch(/\b(deve|precisa ligar|recomend|compre|venda)/i);
    }
  });
});
