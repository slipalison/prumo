import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Highlight } from "./highlight";
import { matchRanges } from "./matchRanges";

describe("matchRanges", () => {
  it("acha sem acento e sem caixa, devolvendo as posições do texto de origem", () => {
    expect(matchRanges("Reserva de Emergência", "emergencia")).toEqual([
      [11, 21],
    ]);
  });

  it("marca todas as ocorrências e junta as que se tocam", () => {
    expect(matchRanges("aa aa", "aa")).toEqual([
      [0, 2],
      [3, 5],
    ]);
  });

  it("numa frase que não aparece inteira, marca cada palavra que importa", () => {
    const ranges = matchRanges(
      "Calculadora de reserva de emergência",
      "calcular reserva",
    );
    expect(ranges.length).toBeGreaterThanOrEqual(2);
  });

  it("sem busca ou sem acerto, não marca nada", () => {
    expect(matchRanges("Glossário", "")).toEqual([]);
    expect(matchRanges("Glossário", "xyzzy")).toEqual([]);
  });
});

describe("Highlight", () => {
  it("sem busca é o texto puro, sem elemento em volta", () => {
    const { container } = render(
      <p>
        <Highlight text="Risco" query="" />
      </p>,
    );
    expect(container.querySelector("mark")).toBeNull();
    expect(container.textContent).toBe("Risco");
  });

  it("com busca, destaca o trecho e preserva o texto inteiro", () => {
    const { container } = render(
      <p>
        <Highlight text="Reserva de emergência" query="emergencia" />
      </p>,
    );
    expect(container.querySelector("mark")?.textContent).toBe("emergência");
    expect(container.textContent).toBe("Reserva de emergência");
  });
});
