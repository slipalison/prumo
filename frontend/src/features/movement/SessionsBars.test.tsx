import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { MovementSession, SessionCount } from "../../api/movementTypes";
import { sessionsUntil } from "../../test/movementFake";
import { SessionsBars } from "./SessionsBars";

const count = (up: number, down: number, over: Partial<SessionCount> = {}): SessionCount => ({ unusual_up: up, unusual_down: down, unusual_flat: 0, euphoria: 2, panic: 2, ...over });

/** 60 pregões comuns, com as quedas dos dias pedidos (quantos pregões atrás) no lugar das de sempre. */
function sessionsWith(extremes: Readonly<Record<number, number>>): MovementSession[] {
  return sessionsUntil("2026-12-22").map((session, index) => {
    const extreme = extremes[59 - index];
    return { session, stocks: extreme === undefined ? count(19 + (index % 8), 18 + (index % 11)) : count(27, extreme, { panic: Math.round(extreme / 4) }) };
  });
}

function draw(sessions: MovementSession[]) {
  const { container } = render(<SessionsBars sessions={sessions} filter="all" selected="2026-12-22" onSelect={vi.fn()} today="2026-12-23" />);
  const number = (node: Element | null | undefined, name: string) => Number(node?.getAttribute(name));
  const pairs = [...container.querySelectorAll(".sessions-bars__pair")];
  const heights = pairs.map((pair) => [...pair.querySelectorAll("rect")].map((rect) => number(rect, "height")));
  return { container, number, pairs, heights };
}

describe("os 60 pregões do mercado", () => {
  it("sem dia extremo, nenhuma barra cortada nem número", () => {
    const { container } = draw(sessionsWith({}));
    expect(container.querySelectorAll(".timeline__cut, .sessions-bars__count")).toHaveLength(0);
  });

  it.each([
    ["um dia extremo", { 39: 298 }],
    ["dois, vizinhos", { 39: 298, 38: 204 }],
    ["três, vizinhos", { 39: 298, 38: 204, 37: 120 }],
    ["três, no fim", { 2: 298, 1: 204, 0: 120 }],
    ["três, separados", { 50: 298, 30: 204, 3: 120 }],
  ])("%s: cortado, com o número escrito, e os outros continuam legíveis", (_, extremes) => {
    const { container, number, pairs, heights } = draw(sessionsWith(extremes));
    const values = Object.values(extremes).sort((a, b) => b - a);
    expect(container.querySelectorAll(".timeline__cut")).toHaveLength(values.length);
    const texts = [...container.querySelectorAll(".sessions-bars__count")];
    expect(texts.map((text) => Number(text.textContent)).sort((a, b) => b - a)).toEqual(values);
    // Cada metade de um dia comum tem mais de 25 px: dá para comparar um dia com o outro.
    for (const [index, sizes] of heights.entries()) {
      const [up = 0, upStrong = 0, down = 0, downStrong = 0] = sizes;
      expect(up + upStrong, String(index)).toBeGreaterThan(25);
      expect(down + downStrong, String(index)).toBeGreaterThan(25);
    }
    // O número mora na ponta da barra cortada, embaixo dela, no mesmo par.
    for (const pair of pairs.filter((node) => node.querySelector(".sessions-bars__count"))) {
      const bar = pair.querySelectorAll("rect")[2];
      const text = pair.querySelector(".sessions-bars__count");
      expect(pair.querySelector(".timeline__cut")).not.toBeNull();
      expect(number(text, "y")).toBeGreaterThan(number(bar, "y") + number(bar, "height"));
      expect(Math.abs(number(text, "x") + 10.5 - (number(bar, "x") + number(bar, "width") / 2))).toBeLessThan(21);
    }
    // E fica entre a barra e a data.
    const dates = Math.min(...[...container.querySelectorAll(".timeline__date")].map((date) => number(date, "y")));
    for (const text of texts) expect(number(text, "y")).toBeLessThan(dates - 9);
  });
});
