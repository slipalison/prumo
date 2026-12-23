import { describe, expect, it } from "vitest";
import {
  captionOrder,
  compareValues,
  directionParts,
  directionPhrase,
  firstDirection,
  lowerFirst,
  orderParams,
  orderPhrase,
  orderSentence,
  sortRows,
  stateAfterChoose,
  stateAfterFlip,
  stateAfterToggle,
  statusSentence,
  type SortField,
  type SortSpec,
} from "./sort";

type Row = { id: string; name: string; value: number | null; date: string | null; status: string | null; currency: string };

const rows: Row[] = [
  { id: "a", name: "Bova11", value: 300, date: "2026-03-01", status: "ok", currency: "BRL" },
  { id: "b", name: "ação", value: null, date: null, status: "Não", currency: "BRL" },
  { id: "c", name: "BOVA9", value: 100, date: "2026-01-10", status: "Sim", currency: "USD" },
  { id: "d", name: "Ação", value: 300, date: "2026-02-15", status: null, currency: "BRL" },
];

const fields: SortField<Row>[] = [
  { key: "name", label: "Ativo", kind: "text", value: (row) => row.name },
  { key: "value", label: "Valor", kind: "number", value: (row) => row.value },
  { key: "date", label: "Data", kind: "date", value: (row) => row.date },
  { key: "status", label: "Situação", kind: "status", value: (row) => row.status, rank: ["Não", "Sim"] },
];

const caseB: SortSpec<Row> = { id: "teste.b", fields, defaultLabel: "na ordem em que foram cadastrados" };
const caseA: SortSpec<Row> = { id: "teste.a", fields, defaultIs: { by: "date", dir: "desc" } };
const ids = (list: Row[]) => list.map((row) => row.id).join("");

describe("primeira direção e frases", () => {
  it("vem do tipo do dado, não do que seria bom", () => {
    expect(firstDirection({ kind: "number" })).toBe("desc");
    expect(firstDirection({ kind: "date" })).toBe("desc");
    expect(firstDirection({ kind: "date", when: "future" })).toBe("asc");
    expect(firstDirection({ kind: "text" })).toBe("asc");
    expect(firstDirection({ kind: "status" })).toBe("asc");
    expect(firstDirection({ kind: "ordinal" })).toBe("asc");
    expect(firstDirection({ kind: "number", first: "asc" })).toBe("asc");
  });

  it("diz o sentido em palavras, por tipo", () => {
    expect(directionPhrase({ kind: "number" }, "desc")).toBe("Maior primeiro");
    expect(directionPhrase({ kind: "number" }, "asc")).toBe("Menor primeiro");
    expect(directionPhrase({ kind: "date" }, "desc")).toBe("Mais recente primeiro");
    expect(directionPhrase({ kind: "date", when: "future" }, "asc")).toBe("Mais próximo primeiro");
    expect(directionPhrase({ kind: "date", when: "future" }, "desc")).toBe("Mais distante primeiro");
    expect(directionPhrase({ kind: "text" }, "asc")).toBe("De A a Z");
    expect(directionPhrase({ kind: "text" }, "desc")).toBe("De Z a A");
    expect(directionPhrase({ kind: "status" }, "asc")).toBe("Pede atenção primeiro");
    expect(directionPhrase({ kind: "ordinal" }, "desc")).toBe("Na ordem inversa");
    expect(directionPhrase({ kind: "number", phrases: ["Mais perto primeiro", "Mais longe primeiro"] }, "asc")).toBe("Mais perto primeiro");
  });

  it("parte a frase em curta e resto para o botão estreito; frase própria e texto não encurtam", () => {
    expect(directionParts({ kind: "number" }, "desc")).toEqual(["Maior", " primeiro"]);
    expect(directionParts({ kind: "date" }, "asc")).toEqual(["Mais antigo", " primeiro"]);
    expect(directionParts({ kind: "date", when: "future" }, "asc")).toEqual(["Mais próximo", " primeiro"]);
    expect(directionParts({ kind: "text" }, "asc")).toEqual(["De A a Z", ""]);
    expect(directionParts({ kind: "status" }, "asc")).toEqual(["Pede atenção primeiro", ""]);
    expect(directionParts({ kind: "number", phrases: ["Mais perto primeiro", "Mais longe primeiro"] }, "asc")).toEqual(["Mais perto primeiro", ""]);
    // A frase própria encurta só com o começo escrito para isso.
    const own = { kind: "number", phrases: ["Mais perto do comum primeiro", "Mais longe do comum primeiro"], shortPhrases: ["Mais perto", "Mais longe"] } as const;
    expect(directionParts(own, "desc")).toEqual(["Mais longe", " do comum primeiro"]);
  });
});

describe("compareValues", () => {
  it("põe o sem dado no fim nos dois sentidos", () => {
    expect(compareValues(null, 1, "asc")).toBeGreaterThan(0);
    expect(compareValues(null, 1, "desc")).toBeGreaterThan(0);
    expect(compareValues(1, null, "desc")).toBeLessThan(0);
    expect(compareValues(null, null, "asc")).toBe(0);
  });

  it("compara texto em pt-BR, sem acento nem caixa, com número natural", () => {
    expect(compareValues("Ação", "acao", "asc", "text")).toBe(0);
    expect(compareValues("BOVA9", "BOVA11", "asc", "text")).toBeLessThan(0);
    expect(compareValues("b", "A", "asc", "text")).toBeGreaterThan(0);
  });

  it("compara data pelo ISO", () => {
    expect(compareValues("2026-01-10", "2026-02-01", "asc", "date")).toBeLessThan(0);
    expect(compareValues("2026-01-10", "2026-02-01", "desc", "date")).toBeGreaterThan(0);
  });
});

describe("sortRows", () => {
  it("na ordem padrão do caso B, devolve uma cópia como entrou", () => {
    const sorted = sortRows(rows, caseB, null);
    expect(ids(sorted)).toBe("abcd");
    expect(sorted).not.toBe(rows);
  });

  it("no caso A sem escolha, ordena pelo campo padrão", () => {
    expect(ids(sortRows(rows, caseA, null))).toBe("adcb");
  });

  it("empate mantém a ordem de entrada nos dois sentidos, e o sem dado vai para o fim", () => {
    expect(ids(sortRows(rows, caseB, { by: "value", dir: "desc" }))).toBe("adcb");
    expect(ids(sortRows(rows, caseB, { by: "value", dir: "asc" }))).toBe("cadb");
  });

  it("ordena texto sem acento nem caixa (empate fica na ordem de entrada)", () => {
    expect(ids(sortRows(rows, caseB, { by: "name", dir: "asc" }))).toBe("bdca");
  });

  it("ordena estado pela posição na rank; fora dela conta como sem dado", () => {
    expect(ids(sortRows(rows, caseB, { by: "status", dir: "asc" }))).toBe("bcad");
    expect(ids(sortRows(rows, caseB, { by: "status", dir: "desc" }))).toBe("cbad");
  });

  it("agrupa por moeda (reais primeiro) quando o campo mistura moedas", () => {
    const withCurrency: SortSpec<Row> = {
      id: "teste.moeda",
      defaultLabel: "padrão",
      fields: [{ key: "value", label: "Valor", kind: "number", value: (row) => row.value, currency: (row) => row.currency }],
    };
    expect(ids(sortRows(rows, withCurrency, { by: "value", dir: "desc" }))).toBe("adcb");
    expect(ids(sortRows(rows, withCurrency, { by: "value", dir: "asc" }))).toBe("adcb");
  });

  it("campo que não existe cai na ordem de entrada", () => {
    expect(ids(sortRows(rows, caseB, { by: "sumiu", dir: "asc" }))).toBe("abcd");
  });
});

describe("ciclo do clique", () => {
  it("coluna inativa ordena na primeira direção; a ativa inverte; não volta sozinha ao padrão (caso B)", () => {
    const first = stateAfterToggle(caseB, null, "value");
    expect(first).toEqual({ by: "value", dir: "desc" });
    const second = stateAfterToggle(caseB, first, "value");
    expect(second).toEqual({ by: "value", dir: "asc" });
    expect(stateAfterToggle(caseB, second, "value")).toEqual({ by: "value", dir: "desc" });
  });

  it("no caso A, voltar ao campo padrão na direção padrão é a ordem padrão (null)", () => {
    const flipped = stateAfterToggle(caseA, null, "date");
    expect(flipped).toEqual({ by: "date", dir: "asc" });
    expect(stateAfterToggle(caseA, flipped, "date")).toBeNull();
    const other = stateAfterToggle(caseA, null, "name");
    expect(stateAfterToggle(caseA, other, "date")).toBeNull();
  });

  it("o seletor escolhe na primeira direção; a opção padrão volta ao padrão", () => {
    expect(stateAfterChoose(caseB, "name")).toEqual({ by: "name", dir: "asc" });
    expect(stateAfterChoose(caseB, "")).toBeNull();
    expect(stateAfterChoose(caseA, "date")).toBeNull();
  });

  it("o botão de sentido inverte a ordem em vigor", () => {
    expect(stateAfterFlip(caseA, null)).toEqual({ by: "date", dir: "asc" });
    expect(stateAfterFlip(caseB, { by: "value", dir: "desc" })).toEqual({ by: "value", dir: "asc" });
    expect(stateAfterFlip(caseB, null)).toBeNull();
  });
});

describe("frases da ordem", () => {
  it("diz a ordem na legenda e na região de status", () => {
    expect(orderSentence(caseB, { by: "value", dir: "desc" })).toBe("Ordenada por Valor, maior primeiro.");
    expect(orderSentence(caseB, null)).toBe("Na ordem padrão: na ordem em que foram cadastrados.");
    expect(orderSentence(caseA, null)).toBe("Ordenada por Data, mais recente primeiro.");
    expect(statusSentence(caseB, { by: "name", dir: "desc" })).toBe("Ordenado por Ativo, de Z a A.");
  });

  it("fecha a frase da legenda antes de somar a ordem, sem ponto dobrado", () => {
    expect(captionOrder("Ativos seguidos", caseA, null)).toBe(". Ordenada por Data, mais recente primeiro. Os cabeçalhos com botão ordenam.");
    expect(captionOrder("Agrupado por ativo. Quem confirma é você.", caseA, null)).toBe(" Ordenada por Data, mais recente primeiro. Os cabeçalhos com botão ordenam.");
    expect(captionOrder("Rentabilidade em cada mês. ", caseB, null)).toBe(" Na ordem padrão: na ordem em que foram cadastrados. Os cabeçalhos com botão ordenam.");
  });

  it("diz a ordem num pedaço de frase, sem baixar sigla", () => {
    expect(orderPhrase(caseB, { by: "value", dir: "desc" })).toBe("por Valor, maior primeiro");
    expect(orderPhrase(caseB, null)).toBe("na ordem padrão: na ordem em que foram cadastrados");
    expect(lowerFirst("Maior primeiro")).toBe("maior primeiro");
    expect(lowerFirst("P/L")).toBe("P/L");
    expect(lowerFirst("DY 12m")).toBe("DY 12m");
  });

  it("manda sempre os dois parâmetros ao servidor no caso A", () => {
    expect(orderParams(caseA, null)).toEqual({ sort: "date", direction: "desc" });
    expect(orderParams(caseB, null)).toBeNull();
  });
});
