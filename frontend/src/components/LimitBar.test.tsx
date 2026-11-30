import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { LimitBar } from "./LimitBar";

const fillOf = () => screen.getByRole("meter").querySelector(".class-bar__fill") as HTMLElement;

describe("LimitBar", () => {
  it("dentro do limite é cinza de contexto, com o fio neutro no limite", () => {
    render(<LimitBar current={30} limit={50} label="Vendas de ações: 30,0% do limite" />);
    const meter = screen.getByRole("meter", { name: "Vendas de ações: 30,0% do limite" });
    expect(meter).toHaveAttribute("aria-valuenow", "30");
    expect(fillOf().style.background).toBe("var(--series-context)");
    // A referência é só o fio, sem o prumo dourado da meta de classe.
    const target = meter.querySelector(".class-bar__target") as HTMLElement;
    expect(target).toHaveAttribute("aria-hidden", "true");
    expect(target.querySelector("svg")).toBeNull();
    // A escala acompanha a maior medida (o limite, com folga de 15%).
    expect(parseFloat(target.style.left)).toBeCloseTo((50 / 57.5) * 100, 5);
  });

  it("passou do limite: vermelho, e a escala acompanha a medida", () => {
    render(<LimitBar current={31} limit={15} label="ITUB4: 31% da carteira, limite 15%" />);
    expect(fillOf().style.background).toBe("var(--danger)");
    const target = screen.getByRole("meter").querySelector(".class-bar__target") as HTMLElement;
    expect(parseFloat(target.style.left)).toBeCloseTo((15 / (31 * 1.15)) * 100, 5);
  });

  it("no limite exato ainda não passou; a escala não passa de 100", () => {
    render(<LimitBar current={100} limit={100} label="No limite" />);
    expect(fillOf().style.background).toBe("var(--series-context)");
    const target = screen.getByRole("meter").querySelector(".class-bar__target") as HTMLElement;
    expect(target.style.left).toBe("100%");
  });
});
