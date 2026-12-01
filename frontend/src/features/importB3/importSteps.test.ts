import { describe, expect, it } from "vitest";
import { importSteps, type ImportProgress } from "./importSteps";

const base: ImportProgress = { several: false, previewed: false, waiting: 0, ready: false, dirty: false, writes: 0, done: false };

const states = (progress: ImportProgress) => importSteps(progress).map((step) => `${step.number} ${step.label}: ${step.state}`);

describe("os passos da importação", () => {
  it("com uma carteira só são três, e abre no Enviar", () => {
    expect(states(base)).toEqual(["1 Enviar: current", "2 Conferir: upcoming", "3 Importar: upcoming"]);
  });

  it("com várias carteiras, o passo Carteiras vem antes do Conferir e é o de agora enquanto falta corretora", () => {
    expect(states({ ...base, several: true, previewed: true, waiting: 2 })).toEqual([
      "1 Enviar: done",
      "2 Carteiras: current",
      "3 Conferir: upcoming",
      "4 Importar: upcoming",
    ]);
  });

  it("conflito, classe por confirmar, escolha mudada ou nada novo deixam no Conferir", () => {
    const previewed = { ...base, previewed: true, ready: true, writes: 3 };
    expect(importSteps({ ...previewed, ready: false }).find((s) => s.state === "current")?.id).toBe("review");
    expect(importSteps({ ...previewed, dirty: true }).find((s) => s.state === "current")?.id).toBe("review");
    expect(importSteps({ ...previewed, writes: 0 }).find((s) => s.state === "current")?.id).toBe("review");
  });

  it("pronta para gravar, o passo de agora é o Importar; gravada, todos feitos", () => {
    const ready = { ...base, several: true, previewed: true, ready: true, writes: 3 };
    expect(importSteps(ready).find((s) => s.state === "current")?.id).toBe("import");
    expect(importSteps({ ...ready, done: true, previewed: false }).every((s) => s.state === "done")).toBe(true);
  });
});
