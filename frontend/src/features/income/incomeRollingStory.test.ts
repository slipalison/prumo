import { describe, expect, it } from "vitest";
import { shiftMonth } from "../../lib/incomeHistory";
import type { RollingPoint } from "../../lib/incomeRolling";
import { createMoney } from "../../lib/money";
import { rollingSubtitle, rollingTitle } from "./incomeStory";

/** O espaço inseparável que o `Intl` põe depois do "R$". */
const NBSP = String.fromCharCode(160);
const plain = (text: string) => text.split(NBSP).join(" ");

const money = createMoney(false);
const hidden = createMoney(true);

/** `n` meses terminando em nov/2026, com o valor de cada índice. */
const upTo = (n: number, total: (index: number) => number): RollingPoint[] =>
  Array.from({ length: n }, (_, index) => ({ month: shiftMonth("2026-11", index - (n - 1)), total: total(index) }));

/** Do ponto de 12 meses atrás (3.900) ao de hoje (4.600): 18%. */
const grown = () => upTo(13, (i) => (i === 0 ? 3900 : i === 12 ? 4600 : 4000));

describe("rollingTitle", () => {
  it("diz quanto a renda de 12 meses cresceu em um ano", () => {
    expect(plain(rollingTitle(grown(), null, money))).toBe("A renda de 12 meses cresceu 18% em um ano: de R$ 3,9 mil para R$ 4,6 mil");
  });

  it("diz quanto ela caiu", () => {
    const points = upTo(13, (i) => (i === 0 ? 4600 : 3900));
    expect(plain(rollingTitle(points, null, money))).toBe("A renda de 12 meses caiu 15% em um ano: de R$ 4,6 mil para R$ 3,9 mil");
  });

  it("diz que ficou no mesmo nível quando a variação é de menos de meio ponto", () => {
    const points = upTo(13, (i) => (i === 0 ? 4000 : 4010));
    expect(plain(rollingTitle(points, null, money))).toBe("A renda de 12 meses ficou no mesmo nível em um ano: de R$ 4 mil para R$ 4 mil");
  });

  it("com a meta × 12 acima, diz quanto ela pede", () => {
    expect(plain(rollingTitle(grown(), 500, money))).toBe(
      "A renda de 12 meses cresceu 18% em um ano: de R$ 3,9 mil para R$ 4,6 mil; a meta pede R$ 6 mil",
    );
  });

  it("com a meta já passada, diz desde quando", () => {
    const points = upTo(13, (i) => 4000 + i * 100);
    expect(plain(rollingTitle(points, 300, money))).toBe(
      "A renda de 12 meses cresceu 30% em um ano: de R$ 4 mil para R$ 5,2 mil; está acima da meta de R$ 3,6 mil desde nov/2025",
    );
  });

  it("sem o ponto de um ano atrás, diz só o valor de hoje", () => {
    expect(plain(rollingTitle(upTo(5, () => 4600), null, money))).toBe("A renda de 12 meses é de R$ 4,6 mil");
  });

  it("partindo de zero não inventa percentual", () => {
    const points = upTo(13, (i) => (i === 0 ? 0 : 1200));
    expect(plain(rollingTitle(points, null, money))).toBe("A renda de 12 meses foi de R$ 0,00 para R$ 1,2 mil em um ano");
  });

  it("sem nenhuma janela completa, diz só o que o gráfico é", () => {
    expect(plain(rollingTitle([], 500, money))).toBe("Renda de 12 meses, mês a mês");
  });

  it("meta zerada ou ausente não aparece", () => {
    expect(plain(rollingTitle(grown(), 0, money))).not.toContain("meta");
    expect(plain(rollingTitle(grown(), null, money))).not.toContain("meta");
  });

  it("com o olho fechado, o R$ sai mascarado e o percentual fica", () => {
    expect(plain(rollingTitle(grown(), 500, hidden))).toBe(
      "A renda de 12 meses cresceu 18% em um ano: de R$ •••• para R$ ••••; a meta pede R$ ••••",
    );
  });
});

describe("rollingSubtitle", () => {
  it("diz o que a soma é, o período, a escolha de cima e a meta", () => {
    expect(plain(rollingSubtitle(grown(), "pela data de pagamento, líquidos", 500, money))).toBe(
      "Soma dos proventos recebidos nos 12 meses até cada mês, de nov/2025 a nov/2026, pela data de pagamento, líquidos; a meta é R$ 500,00 por mês × 12",
    );
  });

  it("sem meta e sem ponto, só o nome", () => {
    expect(plain(rollingSubtitle([], "pela data com, brutos", null, money))).toBe("Soma dos proventos dos 12 meses até cada mês, pela data com, brutos");
    expect(plain(rollingSubtitle(grown(), "pela data com, brutos", null, money))).not.toContain("meta");
  });
});
