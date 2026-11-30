import { formatAxisBRL, formatBRL, formatCompactBRL, formatQuantity, formatSignedBRL, formatSignedQuantity } from "./format";

/** O que aparece no lugar de um valor em reais quando os valores estão ocultos. */
export const MASK_BRL = "R$ ••••";
/** O que aparece no lugar de uma quantidade. */
export const MASK_QUANTITY = "••";

/**
 * Os formatadores de dinheiro e quantidade da tela. Toda tela formata valor
 * por aqui, e nenhuma decide sozinha se mascara: com `hidden` ligado, o texto
 * que sai é a máscara — o mesmo que o olho vê e o leitor de tela lê.
 */
export type Money = {
  hidden: boolean;
  /** `R$ 1.234,56`. */
  brl: (value: number) => string;
  /** `R$ 136 mil`. */
  compact: (value: number) => string;
  /** A marca de um eixo: `R$ 750`, `R$ 2,5 mil`. */
  axis: (value: number) => string;
  /** `12` ou `0,0045`. */
  quantity: (value: number, fractional: boolean) => string;
};

const VISIBLE: Money = {
  hidden: false,
  brl: formatBRL,
  compact: formatCompactBRL,
  axis: formatAxisBRL,
  quantity: formatQuantity,
};

const HIDDEN: Money = {
  hidden: true,
  brl: () => MASK_BRL,
  compact: () => MASK_BRL,
  axis: () => MASK_BRL,
  quantity: () => MASK_QUANTITY,
};

export function createMoney(hidden: boolean): Money {
  return hidden ? HIDDEN : VISIBLE;
}

/**
 * `+R$ 10,00` / `−R$ 10,00` pelos formatadores da tela. Com o olho fechado sai
 * só a máscara, sem o sinal: o sentido também é informação sobre o valor (o
 * percentual, que fica à vista, diz se subiu).
 */
export function signedMoney(money: Money, value: number): string {
  return money.hidden ? money.brl(value) : formatSignedBRL(value);
}

/** Variação de quantidade com o sinal escrito; com o olho fechado, só a máscara (sem o sentido). */
export function signedQuantity(money: Money, value: number, fractional: boolean): string {
  return money.hidden ? money.quantity(value, fractional) : formatSignedQuantity(value, fractional);
}
