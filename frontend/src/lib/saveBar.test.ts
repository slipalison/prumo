import { describe, expect, it } from "vitest";
import { saveBarStatus } from "./saveBar";

describe("saveBarStatus", () => {
  it("diz o motivo do botão apagado e a contagem do que mudou", () => {
    expect(saveBarStatus(0, 0)).toBe("Nenhuma mudança por salvar.");
    expect(saveBarStatus(1, 0)).toBe("1 mudança por salvar.");
    expect(saveBarStatus(4, 0)).toBe("4 mudanças por salvar.");
  });

  it("campo com erro vem antes da contagem", () => {
    expect(saveBarStatus(2, 1)).toBe("Corrija 1 campo para salvar.");
    expect(saveBarStatus(0, 3)).toBe("Corrija 3 campos para salvar.");
  });
});
