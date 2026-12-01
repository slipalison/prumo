import { render, renderHook, screen } from "@testing-library/react";
import { useReducedMotion } from "motion/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ClassBar } from "../components/ClassBar";
import { Donut } from "../components/Donut";
import { LineChart } from "../components/chart/LineChart";
import { useEntrance } from "./useEntrance";

vi.mock("motion/react", async (original) => ({
  ...(await original<typeof import("motion/react")>()),
  useReducedMotion: vi.fn(() => false),
}));

afterEach(() => vi.mocked(useReducedMotion).mockReturnValue(false));

describe("useEntrance", () => {
  it("sem pedido de menos movimento, a marca parte do estado fechado", () => {
    const { result } = renderHook(() => useEntrance());
    const from = { width: 0 };
    expect(result.current(from)).toBe(from);
  });

  it("com menos movimento pedido no sistema, a marca nasce no estado final", () => {
    vi.mocked(useReducedMotion).mockReturnValue(true);
    const { result } = renderHook(() => useEntrance());
    expect(result.current({ width: 0 })).toBe(false);
    expect(result.current({ strokeDasharray: "0 100" })).toBe(false);
  });

  it("os gráficos comuns desenham o estado final com menos movimento", () => {
    vi.mocked(useReducedMotion).mockReturnValue(true);
    const { container } = render(
      <>
        <LineChart
          dates={["2026-01-30", "2026-02-27"]}
          series={[{ key: "a", label: "A", color: "var(--series-context)", values: [1, 2] }]}
          format={(v) => String(v)}
          label="Linha"
        />
        <Donut label="Rosca" segments={[{ key: "a", value: 1, color: "red", label: "A" }]} />
        <ClassBar assetClass="br_stocks" current={20} target={30} after={25} />
      </>,
    );
    // O recorte da linha nasce aberto, a máscara da rosca cheia e a barra na largura dela.
    expect(Number.parseFloat(container.querySelector("clipPath rect")?.getAttribute("width") ?? "0")).toBeGreaterThan(600);
    expect(container.querySelector("mask circle")?.getAttribute("stroke-dasharray")).not.toMatch(/^0 /);
    expect(container.querySelector<HTMLElement>(".class-bar__fill")?.style.width).not.toBe("0%");
    expect(screen.getByRole("img", { name: "Linha" })).toBeInTheDocument();
  });
});
