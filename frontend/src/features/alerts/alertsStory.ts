import type { Alerts } from "../../api/alertsTypes";

/** Onde a tela está na ligação com o Telegram: o servidor sem bot, o bot sem chat ou tudo ligado. */
export type TelegramStage = "server-off" | "unlinked" | "linked";

export function telegramStage(alerts: Alerts): TelegramStage {
  if (!alerts.telegram.configured) return "server-off";
  return alerts.telegram.linked ? "linked" : "unlinked";
}

/**
 * A resposta no alto da tela: se os alertas chegam ou não, e o que falta. Sem o
 * Telegram a frase só informa (a pessoa pode preferir não usá-lo); o próximo
 * passo mora no painel logo abaixo.
 */
export function alertsSummary(alerts: Alerts): string {
  switch (telegramStage(alerts)) {
    case "server-off":
      return "Os alertas estão desligados: o servidor ainda não tem o bot do Telegram.";
    case "unlinked":
      return "O Telegram não está ligado, então nada é enviado por enquanto.";
    case "linked":
      return `Um resumo por dia, às ${alerts.send_at}, no Telegram, só quando há algo a dizer.`;
  }
}

/** O que a tela diz entre o painel do Telegram e as escolhas, quando ainda não há para onde enviar. */
export const CHOICES_LATER = "Estas escolhas valem a partir do dia em que o Telegram estiver ligado. Pode deixá-las prontas agora.";

/** Para quem não quer o Telegram: nada a fazer, e o resto do Prumo não depende dele. */
export const WITHOUT_TELEGRAM = "Se preferir não usar o Telegram, não precisa fazer nada: o resto do Prumo funciona igual.";
