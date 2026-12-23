import { describe, expect, it } from "vitest";
import type { MovementDay } from "../../api/movementTypes";
import { createMoney } from "../../lib/money";
import { CRASH, daysOf, LAST_SESSION, movementOf } from "../../test/movementFake";
import { CALM } from "../../test/movementHandlers";
import { marketMovements } from "../../test/movementMarket";
import {
  accumulated,
  binReadout,
  binText,
  dateTicks,
  dayBins,
  dayStep,
  diverging,
  measureTop,
  placeBandName,
  placeCounts,
  placePair,
  ratioMax,
  ratioRows,
  ratioWidth,
  rulerOf,
  sessionBar,
  sessionsTop,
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
    const bins = dayBins([row(0), row(0.004), row(0.5), row(1), row(-9.99, "panic"), row(-10, "panic"), row(35, "euphoria"), row(null)], 1);
    const at = (value: number) => bins.find((bin) => bin.at === value);
    expect(bins).toHaveLength(23);
    expect(at(0)).toMatchObject({ common: 2, unusual: 0 });
    expect(at(1)?.total).toBe(1);
    expect(at(2)?.total).toBe(1);
    expect(at(-10)).toMatchObject({ unusual: 1 });
    expect(at(-11)).toMatchObject({ unusual: 1 });
    expect(at(11)).toMatchObject({ unusual: 1 });
  });

  it.each([
    [-11, "1 papel caiu 10% ou mais", "3 papéis caíram 10% ou mais", "Nenhum papel caiu 10% ou mais"],
    [-2, "1 papel caiu de 1% a 2%", "3 papéis caíram de 1% a 2%", "Nenhum papel caiu de 1% a 2%"],
    [-1, "1 papel caiu até 1%", "3 papéis caíram até 1%", "Nenhum papel caiu até 1%"],
    [0, "1 papel não mudou de preço", "3 papéis não mudaram de preço", "Nenhum papel ficou no mesmo preço"],
    [1, "1 papel subiu até 1%", "3 papéis subiram até 1%", "Nenhum papel subiu até 1%"],
    [9, "1 papel subiu de 8% a 9%", "3 papéis subiram de 8% a 9%", "Nenhum papel subiu de 8% a 9%"],
    [11, "1 papel subiu 10% ou mais", "3 papéis subiram 10% ou mais", "Nenhum papel subiu 10% ou mais"],
  ])("a coluna %i por extenso, com um, vários e nenhum", (at, one, many, none) => {
    expect([1, 3, 0].map((count) => binText(at, 1, count))).toEqual([one, many, none]);
  });

  it("com o passo mais largo, os números da coluna andam com ele", () => {
    expect([-11, -7, 1].map((at) => binText(at, 3, 40))).toEqual(["40 papéis caíram 30% ou mais", "40 papéis caíram de 18% a 21%", "40 papéis subiram até 3%"]);
    expect(binText(-1, 1, 1_240)).toBe("1.240 papéis caíram até 1%");
  });

  it("o fim da frase: nenhum, um, todos ou parte fora do comum", () => {
    const bin = (at: number, total: number, unusual: number) => ({ at, total, unusual, common: total - unusual });
    expect(binReadout(bin(-6, 5, 0), 1)).toBe("5 papéis caíram de 5% a 6%");
    expect(binReadout(bin(-11, 1, 1), 1)).toBe("1 papel caiu 10% ou mais, fora do comum");
    expect(binReadout(bin(-11, 3, 3), 1)).toBe("3 papéis caíram 10% ou mais, todos fora do comum");
    expect(binReadout(bin(-9, 5, 2), 1)).toBe("5 papéis caíram de 8% a 9%; 2 fora do comum");
    expect(binReadout(bin(11, 0, 0), 1)).toBe("Nenhum papel subiu 10% ou mais");
  });

  it("dia comum, de 1 em 1 ponto; quando muita gente passa de 10%, o passo alarga para os dois grupos", () => {
    const group = (...changes: number[]) => changes.map((change) => row(change));
    const quiet = Array.from({ length: 40 }, (_, index) => row((index % 9) - 4));
    expect(dayStep([quiet, quiet])).toBe(1);
    // Um em cada dez na ponta ainda é um dia comum.
    expect(dayStep([[...quiet.slice(4), ...group(12, -14, 30, -11)], quiet])).toBe(1);
    expect(dayStep([Array.from({ length: 40 }, () => row(-12)), quiet])).toBe(2);
    expect(dayStep([quiet, Array.from({ length: 40 }, () => row(-90))])).toBe(10);
    expect(dayStep([[], []])).toBe(1);
  });

  it("no dia em que o mercado inteiro caiu, a ponta não junta a maioria", () => {
    const { rows } = marketMovements(CALM.session_state, CRASH, { last: LAST_SESSION, owned: [], covered: 0, uncovered: [] });
    const groups = (["stocks", "funds"] as const).map((group) => rows.filter((member) => member.group === group && member.change_percent !== null));
    const step = dayStep(groups);
    expect(step).toBeGreaterThan(1);
    for (const members of groups) {
      const bins = dayBins(members, step);
      expect(bins.reduce((total, bin) => total + bin.total, 0)).toBe(members.length);
      expect((bins[0]?.total ?? 0) / members.length).toBeLessThanOrEqual(0.1);
      expect(bins.filter((bin) => bin.total > 0).length).toBeGreaterThan(4);
    }
  });
});

describe("os 60 pregões do mercado", () => {
  /** 60 pregões comuns, de 19 a 34 por lado, com os extremos pedidos no fim. */
  const highs = (...extremes: number[]) => [...Array.from({ length: 60 - extremes.length }, (_, index) => 19 + (index % 16)), ...extremes];

  it("sem dia extremo, a escala vai até o maior; dia de poucos papéis nunca é extremo", () => {
    expect(sessionsTop(highs())).toBe(34);
    expect(sessionsTop(highs(41))).toBe(41);
    expect(sessionsTop([1, 2, 7, 2, 1])).toBe(7);
    expect(sessionsTop([0, 0])).toBe(1);
  });

  it.each([1, 2, 3])("com %i dia(s) extremo(s), a escala continua a dos dias comuns", (count) => {
    const extremes = [298, 240, 171].slice(0, count);
    const top = sessionsTop(highs(...extremes));
    // O dia comum mais alto passa da metade do desenho, e o extremo é cortado acima dele.
    expect(34 / top).toBeGreaterThan(0.7);
    expect(19 / top).toBeGreaterThan(0.35);
    for (const extreme of extremes) expect(sessionBar(extreme, 40, top)).toMatchObject({ full: 1, cut: true });
    expect(sessionBar(34, 4, top).cut).toBe(false);
  });

  it("a barra inteira mostra a parte de Euforia ou Pânico na escala; a cortada guarda a proporção", () => {
    expect(sessionBar(20, 5, 40)).toEqual({ full: 0.5, strong: 0.125, cut: false });
    expect(sessionBar(300, 75, 40)).toEqual({ full: 1, strong: 0.25, cut: true });
    expect(sessionBar(0, 0, 40)).toEqual({ full: 0, strong: 0, cut: false });
  });

  const WIDTH = 21;
  const mark = (x: number, value = 200) => ({ id: String(x), x, value, width: WIDTH });

  it("um dia extremo só: o número centrado na barra, sem passar da borda", () => {
    expect(placeCounts(480, [mark(200)])).toEqual([{ id: "200", left: 200 - WIDTH / 2, lane: 0 }]);
    expect(placeCounts(480, [mark(476)])).toEqual([{ id: "476", left: 480 - WIDTH, lane: 0 }]);
    expect(placeCounts(480, [mark(100), mark(300)]).map((place) => place.lane)).toEqual([0, 0]);
  });

  // 7 px por pregão no computador, 3,4 px no celular; no meio e na borda direita.
  it.each([
    ["dois vizinhos, no computador", 480, [300, 307.1]],
    ["três vizinhos, no computador", 480, [300, 307.1, 314.2]],
    ["três vizinhos, na borda direita", 480, [462.2, 469.3, 476.4]],
    ["dois vizinhos, no celular", 256, [180, 183.4]],
    ["três vizinhos, no celular", 256, [247, 250.4, 253.8]],
    ["um par e um perto", 256, [120, 148, 151.4]],
  ])("%s: nenhum número encosta no outro, nem cruza o fio dele", (_, width, xs) => {
    const places = placeCounts(width, xs.map((x) => mark(x)));
    expect(places).toHaveLength(xs.length);
    places.forEach((place, index) => {
      const x = xs[index] ?? 0;
      expect(place.left).toBeGreaterThanOrEqual(0);
      expect(place.left + WIDTH).toBeLessThanOrEqual(width);
      // Perto da própria barra: em cima dela ou logo ao lado, a menos de um número.
      expect(Math.abs(place.left + WIDTH / 2 - x)).toBeLessThan(WIDTH);
      places.slice(index + 1).forEach((other, ahead) => {
        const apart = place.lane !== other.lane || place.left + WIDTH + 2 <= other.left;
        expect(apart, `${place.id} e ${other.id}`).toBe(true);
        // O fio de quem está mais alto passa ao lado do número de baixo.
        if (other.lane > place.lane) expect(place.left + WIDTH).toBeLessThan(xs[index + 1 + ahead] ?? 0);
      });
    });
  });

  it("com mais de três juntos, os três maiores levam o número", () => {
    const places = placeCounts(480, [mark(300, 120), mark(307, 298), mark(314, 150), mark(321, 210), mark(328, 90)]);
    expect(places.map((place) => place.id)).toEqual(["307", "314", "321"]);
    expect(places.map((place) => place.lane)).toEqual([0, 1, 2]);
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
