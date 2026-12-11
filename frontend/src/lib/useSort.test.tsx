import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { sortRows, type SortField, type SortSpec, type SortState } from "./sort";
import { SORT_PREFIX } from "./sortStore";
import { useServerSort, useSort, useStableOrder } from "./useSort";

type Row = { id: string; weight: number; share: number | null; name: string };

const fields: SortField<Row>[] = [
  { key: "name", label: "Ativo", kind: "text", value: (row) => row.name },
  { key: "weight", label: "Peso", kind: "number", value: (row) => row.weight },
  { key: "share", label: "Parte do risco", kind: "number", value: (row) => row.share },
];

const risk: SortSpec<Row> = { id: "risco.ativos", fields, defaultIs: { by: "share", dir: "desc" } };
const list: SortSpec<Row> = { id: "teste.lista", fields, defaultLabel: "na ordem em que foram cadastrados" };

const stored = (id: string) => window.localStorage.getItem(SORT_PREFIX + id);

afterEach(() => vi.restoreAllMocks());

describe("useSort: lembrar neste aparelho", () => {
  it("grava a ordem escolhida e apaga a chave ao voltar ao padrão", () => {
    const { result } = renderHook(() => useSort(list, { count: 3 }));
    expect(result.current.state).toBeNull();
    act(() => result.current.toggle("weight"));
    expect(result.current.state).toEqual({ by: "weight", dir: "desc" });
    expect(stored("teste.lista")).toBe('{"by":"weight","dir":"desc"}');
    expect(result.current.announcement).toBe("Ordenado por Peso, maior primeiro.");
    act(() => result.current.choose(""));
    expect(result.current.state).toBeNull();
    expect(stored("teste.lista")).toBeNull();
    expect(result.current.announcement).toBe("Na ordem padrão: na ordem em que foram cadastrados.");
  });

  it("abre na ordem lembrada, sem anunciar", () => {
    window.localStorage.setItem(SORT_PREFIX + "teste.lista", '{"by":"name","dir":"desc"}');
    const { result } = renderHook(() => useSort(list, { count: 3 }));
    expect(result.current.state).toEqual({ by: "name", dir: "desc" });
    expect(result.current.announcement).toBe("");
  });

  it("JSON inválido ou sentido desconhecido: abre no padrão e apaga a chave", () => {
    window.localStorage.setItem(SORT_PREFIX + "teste.lista", "{quebrado");
    const first = renderHook(() => useSort(list, { count: 3 }));
    expect(first.result.current.state).toBeNull();
    expect(stored("teste.lista")).toBeNull();
    first.unmount();
    window.localStorage.setItem(SORT_PREFIX + "teste.lista", '{"by":"name","dir":"up"}');
    const second = renderHook(() => useSort(list, { count: 3 }));
    expect(second.result.current.state).toBeNull();
    expect(stored("teste.lista")).toBeNull();
  });

  it("campo que não existe agora: abre no padrão e não apaga (a coluna pode voltar)", () => {
    window.localStorage.setItem(SORT_PREFIX + "teste.lista", '{"by":"ideal","dir":"asc"}');
    const { result } = renderHook(() => useSort(list, { count: 3 }));
    expect(result.current.state).toBeNull();
    expect(stored("teste.lista")).toBe('{"by":"ideal","dir":"asc"}');
  });

  it("guarda null no caso A quando a escolha é o próprio padrão", () => {
    const { result } = renderHook(() => useSort(risk, { count: 3 }));
    act(() => result.current.toggle("share"));
    expect(stored("risco.ativos")).toBe('{"by":"share","dir":"asc"}');
    act(() => result.current.toggle("share"));
    expect(stored("risco.ativos")).toBeNull();
  });

  it("armazenamento bloqueado: ordena na sessão", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("bloqueado");
    });
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("bloqueado");
    });
    const { result } = renderHook(() => useSort(list, { count: 3 }));
    act(() => result.current.toggle("name"));
    expect(result.current.state).toEqual({ by: "name", dir: "asc" });
  });

  it("duas listas com o mesmo id mudam juntas", () => {
    const { result } = renderHook(() => ({ a: useSort(list, { count: 3 }), b: useSort(list, { count: 3 }) }));
    act(() => result.current.a.toggle("weight"));
    expect(result.current.b.state).toEqual({ by: "weight", dir: "desc" });
  });

  it("com menos de duas linhas, não há o que ordenar", () => {
    const { result } = renderHook(() => useSort(list, { count: 1 }));
    expect(result.current.enabled).toBe(false);
  });
});

describe("useSort: as escolhas antigas viram ordem", () => {
  it.each([
    ["risco.por-ativo", "peso", "risco.ativos", '{"by":"weight","dir":"desc"}'],
    ["estrategias.rendimento", "gap", "estrategias.rendimento", '{"by":"base_gap","dir":"desc"}'],
    ["estrategias.cesta", "ticker", "cesta.regua", '{"by":"symbol","dir":"asc"}'],
  ])("prumo.view.%s = %s vira a ordem de %s e a antiga sai", (oldKey, oldValue, id, expected) => {
    window.localStorage.setItem(`prumo.view.${oldKey}`, oldValue);
    const spec: SortSpec<Row> = { id, fields: [...fields, { key: "base_gap", label: "Falta", kind: "number", value: () => null }, { key: "symbol", label: "Ativo", kind: "text", value: (row) => row.name }], defaultLabel: "padrão" };
    renderHook(() => useSort(spec, { count: 3 }));
    expect(stored(id)).toBe(expected);
    expect(window.localStorage.getItem(`prumo.view.${oldKey}`)).toBeNull();
  });

  it("valor antigo que era o padrão só apaga a chave antiga", () => {
    window.localStorage.setItem("prumo.view.risco.por-ativo", "risco");
    renderHook(() => useSort(risk, { count: 3 }));
    expect(stored("risco.ativos")).toBeNull();
    expect(window.localStorage.getItem("prumo.view.risco.por-ativo")).toBeNull();
  });

  it("a chave nova que já existe vence a antiga, e a antiga sai", () => {
    window.localStorage.setItem("prumo.view.risco.por-ativo", "peso");
    window.localStorage.setItem(SORT_PREFIX + "risco.ativos", '{"by":"name","dir":"asc"}');
    const { result } = renderHook(() => useSort(risk, { count: 3 }));
    expect(result.current.state).toEqual({ by: "name", dir: "asc" });
    expect(window.localStorage.getItem("prumo.view.risco.por-ativo")).toBeNull();
  });

  it("voltar ao padrão não traz a escolha antiga de volta", () => {
    const { result } = renderHook(() => useSort(risk, { count: 3 }));
    // As duas convivendo depois da montagem (outra aba gravou a antiga, por exemplo).
    window.localStorage.setItem("prumo.view.risco.por-ativo", "peso");
    act(() => result.current.choose("name"));
    expect(window.localStorage.getItem("prumo.view.risco.por-ativo")).toBeNull();
    window.localStorage.setItem("prumo.view.risco.por-ativo", "peso");
    act(() => result.current.reset());
    expect(stored("risco.ativos")).toBeNull();
    expect(window.localStorage.getItem("prumo.view.risco.por-ativo")).toBeNull();
    expect(result.current.state).toBeNull();
  });
});

describe("useSort: no servidor", () => {
  it("mostra a ordem pedida no controle, mantém a da tela e só grava quando a lista chega", () => {
    // A consulta da ordem nova ainda sem dado: o `keepPreviousData` mostra a anterior.
    let query = { isSuccess: true, isError: false, isPlaceholderData: true };
    const { result, rerender } = renderHook(() => {
      const sort = useSort(list, { count: 3, server: true });
      useServerSort(sort, query);
      return sort;
    });
    act(() => result.current.toggle("weight"));
    expect(result.current.state).toEqual({ by: "weight", dir: "desc" });
    expect(result.current.displayed).toBeNull();
    expect(result.current.pending).toBe(true);
    expect(stored("teste.lista")).toBeNull();
    expect(result.current.announcement).toBe("");
    query = { isSuccess: true, isError: false, isPlaceholderData: false };
    rerender();
    expect(result.current.pending).toBe(false);
    expect(result.current.displayed).toEqual({ by: "weight", dir: "desc" });
    expect(stored("teste.lista")).toBe('{"by":"weight","dir":"desc"}');
    expect(result.current.announcement).toBe("Ordenado por Peso, maior primeiro.");
  });

  it("falha: o controle volta à ordem da tela, nada é gravado, e dá para tentar de novo", () => {
    let query = { isSuccess: true, isError: false, isPlaceholderData: true };
    const { result, rerender } = renderHook(() => {
      const sort = useSort(list, { count: 3, server: true });
      useServerSort(sort, query);
      return sort;
    });
    act(() => result.current.toggle("name"));
    query = { isSuccess: false, isError: true, isPlaceholderData: false };
    rerender();
    expect(result.current.state).toBeNull();
    expect(result.current.failed).toBe(true);
    expect(stored("teste.lista")).toBeNull();
    query = { isSuccess: true, isError: false, isPlaceholderData: true };
    act(() => result.current.retry());
    expect(result.current.state).toEqual({ by: "name", dir: "asc" });
    expect(result.current.failed).toBe(false);
  });
});

describe("useSort: onGesture", () => {
  it("é chamado em cada gesto da pessoa, nunca ao abrir nem quando a lista chega ou falha", () => {
    const gestures: unknown[] = [];
    let query = { isSuccess: true, isError: false, isPlaceholderData: false };
    const { result, rerender } = renderHook(() => {
      const sort = useSort(list, { count: 3, server: true, onGesture: (next) => gestures.push(next) });
      useServerSort(sort, query);
      return sort;
    });
    expect(gestures).toEqual([]);
    query = { isSuccess: true, isError: false, isPlaceholderData: true };
    act(() => result.current.toggle("weight"));
    expect(gestures).toEqual([{ by: "weight", dir: "desc" }]);
    query = { isSuccess: false, isError: true, isPlaceholderData: false };
    rerender();
    expect(result.current.failed).toBe(true);
    query = { isSuccess: true, isError: false, isPlaceholderData: true };
    act(() => result.current.retry());
    query = { isSuccess: true, isError: false, isPlaceholderData: false };
    rerender();
    expect(stored("teste.lista")).toBe('{"by":"weight","dir":"desc"}');
    act(() => result.current.flip());
    act(() => result.current.choose("name"));
    act(() => result.current.set({ by: "share", dir: "asc" }));
    act(() => result.current.reset());
    expect(gestures).toEqual([
      { by: "weight", dir: "desc" },
      { by: "weight", dir: "desc" },
      { by: "weight", dir: "asc" },
      { by: "name", dir: "asc" },
      { by: "share", dir: "asc" },
      null,
    ]);
  });
});

describe("useStableOrder", () => {
  const start: Row[] = [
    { id: "a", weight: 1, share: 10, name: "A" },
    { id: "b", weight: 2, share: 30, name: "B" },
    { id: "c", weight: 3, share: null, name: "C" },
  ];
  const keys = (rows: Row[]) => rows.map((row) => row.id).join("");

  it("não move a linha quando o valor muda ao vivo, e reordena na escolha", () => {
    let rows = start;
    let state: { by: string; dir: "asc" | "desc" } | null = null;
    const { result, rerender } = renderHook(() => useStableOrder(rows, (row) => row.id, risk, state));
    expect(keys(result.current)).toBe("bac");
    rows = [{ ...start[0], share: 99 } as Row, start[1] as Row, start[2] as Row];
    rerender();
    expect(keys(result.current)).toBe("bac");
    expect(result.current[1]?.share).toBe(99);
    state = { by: "name", dir: "desc" };
    rerender();
    expect(keys(result.current)).toBe("cba");
    state = null;
    rerender();
    expect(keys(result.current)).toBe("abc");
  });

  it("reordena quando entra ou sai uma linha, e quando o valor chega à linha que carregava", () => {
    let rows = start;
    let loading = true;
    const { result, rerender } = renderHook(() =>
      useStableOrder(rows, (row) => row.id, risk, null, { isLoading: (row, by) => by === "share" && loading && row.id === "c" }),
    );
    expect(keys(result.current)).toBe("bac");
    loading = false;
    rows = [start[0] as Row, start[1] as Row, { ...start[2], share: 50 } as Row];
    rerender();
    expect(keys(result.current)).toBe("cba");
    rows = [rows[0] as Row, rows[2] as Row];
    rerender();
    expect(keys(result.current)).toBe("ca");
  });

  it("usa o arranjo de quem chama (a árvore) e guarda a ordem dele enquanto o valor muda", () => {
    let rows = start;
    // Um arranjo próprio: a ordem pedida, com "a" sempre no fim (como o resto de um nível).
    const arrange = (list: readonly Row[], spec: SortSpec<Row>, order: SortState) => {
      const sorted = sortRows(list, spec, order);
      return [...sorted.filter((row) => row.id !== "a"), ...sorted.filter((row) => row.id === "a")];
    };
    const { result, rerender } = renderHook(() => useStableOrder(rows, (row) => row.id, risk, { by: "weight", dir: "desc" }, { arrange }));
    expect(keys(result.current)).toBe("cba");
    rows = [{ ...start[0], weight: 9 } as Row, start[1] as Row, start[2] as Row];
    rerender();
    expect(keys(result.current)).toBe("cba");
  });

  it("o valor dado a quem não tinha, sem carregar, não move a linha", () => {
    let rows = start;
    const marked = renderHook(() => useStableOrder(rows, (row) => row.id, risk, null, { isLoading: () => false }));
    // Sem `isLoading`, o mesmo: nenhuma linha espera.
    const plain = renderHook(() => useStableOrder(rows, (row) => row.id, risk, null));
    expect(keys(marked.result.current)).toBe("bac");
    rows = [start[0] as Row, start[1] as Row, { ...start[2], share: 50 } as Row];
    marked.rerender();
    plain.rerender();
    expect(keys(marked.result.current)).toBe("bac");
    expect(keys(plain.result.current)).toBe("bac");
    expect(marked.result.current[2]?.share).toBe(50);
  });
});
