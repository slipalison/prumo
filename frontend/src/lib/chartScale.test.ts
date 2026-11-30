import { describe, expect, it } from "vitest";
import { niceScale, signedPercentTick, spreadLabels, tickDigits } from "./chartScale";

describe("niceScale", () => {
  it("marca o eixo em números redondos que cobrem os valores", () => {
    const scale = niceScale([-1.2, 6.6, 14.4]);
    expect(scale.ticks).toEqual([-5, 0, 5, 10, 15]);
    expect(scale.min).toBe(-5);
    expect(scale.max).toBe(15);
    expect(scale.step).toBe(5);
  });

  it("põe o zero na escala quando o desenho pede", () => {
    expect(niceScale([90_000, 117_000], { includeZero: true }).ticks).toEqual([0, 50_000, 100_000, 150_000]);
    expect(niceScale([2, 9], { includeZero: true }).ticks[0]).toBe(0);
  });

  it("usa passos de 2,5 e casas decimais sem ruído de ponto flutuante", () => {
    expect(niceScale([0, 7.3]).ticks).toEqual([0, 2.5, 5, 7.5]);
    expect(niceScale([0.1, 0.7]).ticks).toEqual([0, 0.2, 0.4, 0.6, 0.8]);
  });

  it("abre em volta de uma linha reta e de série vazia", () => {
    const flat = niceScale([10, 10, 10]);
    expect(flat.min).toBeLessThan(10);
    expect(flat.max).toBeGreaterThan(10);
    expect(niceScale([])).toEqual({ min: 0, max: 1, ticks: [0, 1], step: 1 });
    expect(niceScale([Number.NaN, Number.POSITIVE_INFINITY]).ticks).toEqual([0, 1]);
  });

  it("uma linha reta no zero com zero na escala não desce abaixo dele", () => {
    expect(niceScale([0, 0], { includeZero: true }).min).toBe(0);
  });
});

describe("tickDigits", () => {
  it("diz quantas casas o passo pede", () => {
    expect(tickDigits(5)).toBe(0);
    expect(tickDigits(2.5)).toBe(1);
    expect(tickDigits(0.25)).toBe(2);
    expect(tickDigits(0)).toBe(0);
    expect(tickDigits(Number.NaN)).toBe(0);
  });
});

describe("spreadLabels", () => {
  it("deixa no lugar quem não encosta", () => {
    expect(spreadLabels([10, 50, 90], 16, 0, 100)).toEqual([10, 50, 90]);
  });

  it("afasta vizinhos mantendo a ordem de entrada", () => {
    expect(spreadLabels([50, 40, 45], 16, 0, 200)).toEqual([72, 40, 56]);
  });

  it("sobe a fila quando o último passaria do fim", () => {
    expect(spreadLabels([95, 98, 99], 10, 0, 100)).toEqual([80, 90, 100]);
  });

  it("prende ao intervalo e aceita lista vazia", () => {
    expect(spreadLabels([-20], 10, 0, 100)).toEqual([0]);
    expect(spreadLabels([], 10, 0, 100)).toEqual([]);
  });
});

describe("signedPercentTick", () => {
  it("escreve a marca com o sinal e as casas do passo", () => {
    expect(signedPercentTick(5, 5)).toBe("+5%");
    expect(signedPercentTick(-2.5, 2.5)).toBe("−2,5%");
    expect(signedPercentTick(0, 5)).toBe("0%");
    expect(signedPercentTick(0.125, 0.125)).toBe("+0,13%");
  });
});
