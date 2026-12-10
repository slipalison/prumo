import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SheetTabPanel, SheetTabs } from "../../components/SheetTabs";
import { useSheetHeightGlide } from "./useSheetHeightGlide";

type Tab = "a" | "b" | "c";
const TABS = [
  { id: "a", label: "Posição" },
  { id: "b", label: "Nota" },
  { id: "c", label: "Lançamentos" },
] as const;

/** Uma folha de mentira com as abas e a altura de cada painel (100, 300, 200 px). */
function FakeSheet() {
  const [tab, setTab] = useState<Tab>("a");
  const glide = useSheetHeightGlide(tab);
  return (
    <div className="sheet" data-height={{ a: 100, b: 300, c: 200 }[tab]}>
      <div ref={glide}>
        <SheetTabs label="Partes" idBase="t" tabs={TABS} value={tab} onChange={setTab} />
        {TABS.map((t) => (
          <SheetTabPanel key={t.id} idBase="t" tab={t.id} active={tab === t.id}>
            {t.label}
          </SheetTabPanel>
        ))}
      </div>
    </div>
  );
}

function stubLayout() {
  const animate = vi.fn<(frames: Keyframe[], options: KeyframeAnimationOptions) => Animation>(
    () => ({ cancel: vi.fn(), onfinish: null, oncancel: null }) as unknown as Animation,
  );
  // Cada aba mede 100 px de largura, uma ao lado da outra; a linha de abas, 300.
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const tab = this.closest<HTMLElement>("[role='tab']");
    const index = tab ? TABS.findIndex((t) => t.label === tab.textContent) : 0;
    const left = this.getAttribute("role") === "tablist" ? 0 : index * 100;
    return { left, top: 0, width: 80, height: 2, right: left + 80, bottom: 2, x: left, y: 0, toJSON: () => ({}) };
  });
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) {
    return Number(this.dataset.height ?? 0);
  });
  Object.defineProperty(HTMLElement.prototype, "animate", { configurable: true, writable: true, value: animate });
  return animate;
}

function stubReducedMotion(reduce: boolean) {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: reduce && query.includes("reduced-motion"),
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  }));
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  delete (HTMLElement.prototype as { animate?: unknown }).animate;
});

describe("abas da folha: movimento", () => {
  it("o traço mora na aba aberta e desliza da antiga para a nova; a folha vai da altura antiga à nova", () => {
    const animate = stubLayout();
    stubReducedMotion(false);
    render(<FakeSheet />);
    expect(screen.getByRole("tab", { name: "Posição" }).querySelector(".sheet-tabs__indicator")).not.toBeNull();
    expect(animate).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("tab", { name: "Lançamentos" }));

    expect(screen.getByRole("tab", { name: "Lançamentos" }).querySelector(".sheet-tabs__indicator")).not.toBeNull();
    expect(screen.getByRole("tab", { name: "Posição" }).querySelector(".sheet-tabs__indicator")).toBeNull();
    const frames = animate.mock.calls.map(([keyframes]) => keyframes);
    // O traço: parte 200 px à esquerda (de onde estava a aba Posição), só por transform.
    expect(frames).toContainEqual([{ transform: "translate(-200px, 0px) scale(1, 1)" }, { transform: "none" }]);
    // A folha: da altura da aba Posição (100) à de Lançamentos (200).
    expect(frames).toContainEqual([{ height: "100px" }, { height: "200px" }]);
  });

  it("com menos movimento, o traço salta e a folha muda de altura sem animar", () => {
    const animate = stubLayout();
    stubReducedMotion(true);
    render(<FakeSheet />);
    fireEvent.click(screen.getByRole("tab", { name: "Nota" }));
    expect(animate).not.toHaveBeenCalled();
    expect(screen.getByRole("tabpanel", { name: "Nota" })).toBeVisible();
  });
});
