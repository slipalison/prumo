import { describe, expect, it } from "vitest";
import type { MovementDay } from "../../api/movementTypes";
import { createMoney } from "../../lib/money";
import { CALM } from "../../test/movementHandlers";
import { daysOf, LAST_SESSION, movementOf } from "../../test/movementFake";
import {
  accumulated,
  binText,
  dateTicks,
  dayBins,
  diverging,
  measureTop,
  placeBandName,
  placePair,
  ratioMax,
  ratioRows,
  ratioWidth,
  rulerOf,
  showsStrongMark,
  sourceRows,
  stepPath,
} from "./movementDrawing";

const money = createMoney(false);
const lastOf = (symbol: string) => daysOf(symbol, LAST_SESSION).at(-1) as MovementDay;
const row = (change: number | null, reading: MovementDay["reading"] = "common") => ({ change_percent: change, reading }) as never;

describe("as barras contra o normal", () => {
  it("cada medida em vezes o normal, com o valor e o normal na ponta, e só a que decidiu em destaque", () => {
    const rows = ratioRows(lastOf("BETA3"), money);
    expect(rows.map((r) => r.name)).toEqual(["Negócios", "Volume", "Emitidas"]);
    expect(rows[0]).toMatchObject({ text: "14 de 35", decided: true });
    expect(rows[0]?.ratio).toBeCloseTo(0.4, 2);
    expect(rows.slice(1).map((r) => r.decided)).toEqual([false, false]);
  });

  it("emitidas sem número: o motivo no lugar da barra", () => {
    expect(ratioRows(lastOf("GAMA11"), money)[2]).toMatchObject({ ratio: null, text: "unit: não há total" });
  });

  it("o eixo mostra sempre o normal, e acima de 10 vezes a barra é cortada", () => {
    expect(ratioMax([0.2, 0.4, null])).toBeCloseTo(1.2);
    expect(ratioMax([2.5], true)).toBeCloseTo(3.36);
    expect(ratioMax([80])).toBe(10);
    expect(ratioWidth(80, 10)).toEqual({ width: 100, cut: true });
    expect(ratioWidth(5, 10)).toEqual({ width: 50, cut: false });
  });

  it("o traço das 3 vezes só onde ele ajuda: fora do comum, com o volume perto dele", () => {
    expect(showsStrongMark({ reading: "euphoria", volume_ratio: 5 })).toBe(true);
    expect(showsStrongMark({ reading: "backed", volume_ratio: 1.3 })).toBe(false);
    expect(showsStrongMark({ reading: "common", volume_ratio: 4 })).toBe(false);
  });
});

describe("a régua do dia", () => {
  it("o fechamento fora do comum cai fora da faixa, e tudo cabe na largura", () => {
    const ruler = rulerOf(lastOf("BETA3"));
    const close = ruler.marks.find((mark) => mark.id === "close");
    expect(close?.x).toBeLessThan(ruler.band?.left ?? 0);
    for (const mark of ruler.marks) {
      expect(mark.x).toBeGreaterThanOrEqual(0);
      expect(mark.x).toBeLessThanOrEqual(100);
    }
  });

  it("rótulos longe um do outro ficam centrados na marca", () => {
    expect(placePair(400, [{ id: "a", x: 80, width: 100 }, { id: "b", x: 300, width: 80 }])).toEqual({ a: { left: 30, lane: 0 }, b: { left: 260, lane: 0 } });
  });

  it("encostados, um para cada lado, e cada um continua na sua marca", () => {
    const placed = placePair(400, [{ id: "a", x: 190, width: 100 }, { id: "b", x: 210, width: 80 }]);
    expect(placed.a).toEqual({ left: 95, lane: 0 });
    expect(placed.b).toEqual({ left: 205, lane: 0 });
  });

  it("os dois na mesma ponta: o de fora sobe, e o fio dele passa ao lado do outro rótulo", () => {
    const left = placePair(300, [{ id: "a", x: 20, width: 110 }, { id: "b", x: 40, width: 90 }]);
    expect(left.a).toEqual({ left: 0, lane: 1 });
    expect(left.b).toEqual({ left: 27, lane: 0 });
    const right = placePair(300, [{ id: "a", x: 260, width: 110 }, { id: "b", x: 280, width: 90 }]);
    expect(right.b).toEqual({ left: 210, lane: 1 });
    expect(right.a).toEqual({ left: 163, lane: 0 });
  });

  it("o nome da faixa fica no maior vão entre os traços; na faixa estreita, ao lado dela", () => {
    expect(placeBandName(500, { left: 200, width: 200 }, [230, 300], 60)).toBe(320);
    expect(placeBandName(500, { left: 100, width: 40 }, [120], 60)).toBe(147);
    expect(placeBandName(500, { left: 440, width: 40 }, [460], 60)).toBe(373);
  });
});

describe("de onde veio", () => {
  it("o papel, o outro da empresa com a leitura dele, o setor e o mercado", () => {
    const movement = movementOf("BETA3", CALM.session_state, null);
    const rows = sourceRows(movement, lastOf("BETA3"));
    expect(rows.map((r) => r.id)).toEqual(["asset", "sibling", "sector", "market"]);
    expect(rows[1]?.name).toBe("BETA4, mesma empresa");
    expect(rows[1]?.reading).toBeTruthy();
  });

  it("tudo em queda: o zero fica na ponta, à vista, e as barras vão para a esquerda", () => {
    const scale = diverging([-10, -5]);
    expect(scale.zero).toBeCloseTo(98, 0);
    expect(scale.bar(-10).left).toBeCloseTo(0);
    expect(scale.bar(-5).width).toBeCloseTo(49, 0);
  });
});

describe("o histograma do dia", () => {
  it("colunas de 1 ponto, com quem fechou igual no meio e as pontas juntas", () => {
    const bins = dayBins([row(0), row(0.004), row(0.5), row(1), row(-9.99, "panic"), row(-10, "panic"), row(35, "euphoria"), row(null)]);
    const at = (value: number) => bins.find((bin) => bin.at === value);
    expect(bins).toHaveLength(23);
    expect(at(0)).toMatchObject({ common: 2, unusual: 0 });
    expect(at(1)?.total).toBe(1);
    expect(at(2)?.total).toBe(1);
    expect(at(-10)).toMatchObject({ unusual: 1 });
    expect(at(-11)).toMatchObject({ unusual: 1 });
    expect(at(11)).toMatchObject({ unusual: 1 });
  });

  it("cada coluna por extenso", () => {
    expect([-11, -2, 0, 1, 11].map(binText)).toEqual(["caiu 10% ou mais", "caiu de 1% a 2%", "ficou igual", "subiu até 1%", "subiu 10% ou mais"]);
  });
});

describe("os 60 pregões", () => {
  it("a variação acumulada começa em zero e pula o dia sem negócio", () => {
    const day = (adjusted_close: number | null) => ({ adjusted_close }) as MovementDay;
    const values = accumulated([day(10), day(null), day(11)]);
    expect(values[0]).toBe(0);
    expect(values[1]).toBeNull();
    expect(values[2]).toBeCloseTo(10);
  });

  it("um dia fora da curva não achata os outros: o teto é 10 vezes o normal", () => {
    expect(measureTop([{ value: 5000, normal: 10 }, { value: 8, normal: 12 }])).toBe(120);
    expect(measureTop([{ value: 20, normal: 10 }])).toBe(20);
    expect(measureTop([{ value: null, normal: null }])).toBe(1);
  });

  it("as datas do eixo: as duas pontas e passos iguais", () => {
    expect(dateTicks(60, 640)).toHaveLength(11);
    expect(dateTicks(60, 200)).toEqual([0, 20, 39, 59]);
    expect(dateTicks(1, 200)).toEqual([0]);
  });

  it("o degrau do normal para onde não há normal", () => {
    expect(stepPath([1, null, 2], 10, 0, (v) => v)).toBe("M0.0 1.0L10.0 1.0M20.0 2.0L30.0 2.0");
  });
});
