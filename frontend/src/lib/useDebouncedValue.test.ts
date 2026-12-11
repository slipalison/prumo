import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useTypingValue } from "./useDebouncedValue";

describe("useTypingValue", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("espera só enquanto a pessoa digita; o clique vale na hora e leva junto o que esperava", () => {
    let value = "a";
    let typing = false;
    const { result, rerender } = renderHook(() => useTypingValue(value, typing, 350));
    expect(result.current).toBe("a");

    // Digitando: o valor de antes até a pausa.
    value = "ab";
    typing = true;
    rerender();
    expect(result.current).toBe("a");
    act(() => {
      vi.advanceTimersByTime(349);
    });
    expect(result.current).toBe("a");
    act(() => {
      vi.advanceTimersByTime(1);
    });
    expect(result.current).toBe("ab");

    // Digitou de novo e, antes da pausa, clicou: o clique leva a digitação junto, sem esperar.
    value = "abc";
    rerender();
    expect(result.current).toBe("ab");
    value = "abc+setor";
    typing = false;
    rerender();
    expect(result.current).toBe("abc+setor");

    // A próxima digitação começa do valor de agora.
    value = "abc+setor+d";
    typing = true;
    rerender();
    expect(result.current).toBe("abc+setor");
  });
});
