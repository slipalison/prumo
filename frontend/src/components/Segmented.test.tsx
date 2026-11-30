import { act, render, renderHook, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { readViewChoice, saveViewChoice, useViewChoice, VIEW_CHOICE_PREFIX } from "../lib/viewChoice";
import { Segmented } from "./Segmented";

const VIEWS = ["bars", "donut"] as const;
type View = (typeof VIEWS)[number];

afterEach(() => {
  window.localStorage.clear();
  vi.restoreAllMocks();
});

describe("Segmented", () => {
  it("marca a opção escolhida e avisa a troca", async () => {
    const onChange = vi.fn();
    render(
      <Segmented<View>
        label="Visão de quem pagou"
        options={[
          { id: "bars", label: "Barras" },
          { id: "donut", label: "Rosca" },
        ]}
        value="bars"
        onChange={onChange}
        className="extra"
      />,
    );
    const group = screen.getByRole("group", { name: "Visão de quem pagou" });
    expect(group).toHaveClass("segmented", "extra");
    expect(screen.getByRole("button", { name: "Barras" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Rosca" })).toHaveAttribute("aria-pressed", "false");
    await userEvent.click(screen.getByRole("button", { name: "Rosca" }));
    expect(onChange).toHaveBeenCalledWith("donut");
  });
});

describe("useViewChoice", () => {
  it("abre na visão principal e lembra a escolha", () => {
    const first = renderHook(() => useViewChoice<View>("renda.pagadores", VIEWS, "bars"));
    expect(first.result.current[0]).toBe("bars");
    act(() => first.result.current[1]("donut"));
    expect(first.result.current[0]).toBe("donut");
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}renda.pagadores`)).toBe("donut");

    const again = renderHook(() => useViewChoice<View>("renda.pagadores", VIEWS, "bars"));
    expect(again.result.current[0]).toBe("donut");
  });

  it("ignora o que está guardado e não é mais uma opção", () => {
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}renda.pagadores`, "pizza");
    expect(readViewChoice("renda.pagadores", VIEWS)).toBeUndefined();
    const { result } = renderHook(() => useViewChoice<View>("renda.pagadores", VIEWS, "bars"));
    expect(result.current[0]).toBe("bars");
  });

  it("com o armazenamento bloqueado, a escolha vale só na visita", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("bloqueado");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("bloqueado");
    });
    expect(readViewChoice("renda.pagadores", VIEWS)).toBeUndefined();
    expect(() => saveViewChoice("renda.pagadores", "donut")).not.toThrow();
    const { result } = renderHook(() => useViewChoice<View>("renda.pagadores", VIEWS, "bars"));
    act(() => result.current[1]("donut"));
    expect(result.current[0]).toBe("donut");
  });
});
