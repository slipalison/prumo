import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { CoverageMeter, SplitMeter } from "./ResultMeter";

describe("barras do resultado das calculadoras", () => {
  it("a cobertura é só desenho (a conta já está escrita no número) e a fração é limitada a 0–1", () => {
    const { container, rerender } = render(<CoverageMeter covered={0.4} />);
    const meter = container.querySelector(".calc-meter") as HTMLElement;
    expect(meter).toHaveAttribute("aria-hidden", "true");
    expect(meter.style.getPropertyValue("--p")).toBe("0.4");
    rerender(<CoverageMeter covered={7} />);
    expect(meter.style.getPropertyValue("--p")).toBe("1");
    rerender(<CoverageMeter covered={Number.NaN} />);
    expect(meter.style.getPropertyValue("--p")).toBe("0");
  });

  it("a composição diz a proporção em palavras, nunca um valor em reais", () => {
    render(<SplitMeter put={25} total={100} />);
    expect(screen.getByRole("img", { name: "Do saldo, 25% é o que você pôs e 75% são os juros" })).toBeInTheDocument();
  });

  it("saldo zero não divide por zero", () => {
    render(<SplitMeter put={0} total={0} />);
    expect(screen.getByRole("img").getAttribute("aria-label")).toBe("Do saldo, 0% é o que você pôs e 0% são os juros");
  });
});
