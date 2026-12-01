import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { renderApp } from "../../test/render";
import { repeatedMarks } from "../../test/termMarks";

/* As siglas e o jargão da Receita explicados no lugar, nas duas páginas de Impostos (docs/design.md, "Glossário e `Term`"). */

describe("Impostos: termos com a explicação no lugar", () => {
  it("Imposto do mês marca DARF, prejuízo a compensar, isentômetro, operação comum, day trade e IR retido, uma vez por bloco", async () => {
    const user = userEvent.setup();
    renderApp("impostos");
    await screen.findByRole("heading", { level: 1, name: "Quanto devo de imposto?" });
    const months = await screen.findByRole("table", { name: /^DARF por mês/ });
    // O cabeçalho da coluna leva a marca, nunca cada valor.
    expect(within(months).getByRole("button", { name: "DARF" })).toBeInTheDocument();
    expect(within(months).getByRole("button", { name: "Prejuízo a compensar" })).toBeInTheDocument();
    const meter = screen.getByRole("meter").closest("section") as HTMLElement;
    expect(within(meter).getByRole("button", { name: "Isentômetro" })).toBeInTheDocument();
    expect(within(meter).getByRole("button", { name: "operação comum" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "day trade" })).toBeInTheDocument();
    // O IR retido mora na apuração de cada mês (método, recolhido): um por mês aberto.
    await user.click(screen.getByText("Como cada mês foi apurado"));
    await user.click(screen.getByText("Maio"));
    const may = screen.getByRole("group", { name: "IR retido na fonte em maio" });
    expect(within(may).getByRole("button", { name: "IR retido na fonte" })).toBeInTheDocument();
    expect(repeatedMarks()).toEqual([]);
  });

  it("a marca abre a explicação do glossário no toque", async () => {
    const user = userEvent.setup();
    renderApp("impostos");
    const meter = (await screen.findByRole("meter")).closest("section") as HTMLElement;
    await user.click(within(meter).getByRole("button", { name: "Isentômetro" }));
    expect(within(meter).getByText(/limite de isenção de R\$ 20 mil/)).toBeInTheDocument();
  });

  it("Declaração anual marca IRPF e Bens e Direitos no resumo da página", async () => {
    renderApp("impostos/declaracao");
    await screen.findByRole("heading", { level: 1, name: "O que vai na declaração?" });
    const irpf = await screen.findByRole("button", { name: "IRPF" });
    const summary = document.querySelector(".page-header__summary") as HTMLElement;
    expect(summary).toContainElement(irpf);
    expect(within(summary).getByRole("button", { name: "Bens e Direitos" })).toBeInTheDocument();
    await screen.findByRole("heading", { name: /^Declaração de 2026: / });
    expect(repeatedMarks()).toEqual([]);
  });

  it("os dois \"como ler\" de Imposto do mês dizem o que se mede e como se lê, sem conselho", async () => {
    renderApp("impostos");
    await screen.findByRole("meter");
    const readings = document.querySelectorAll(".how-to-read");
    expect(readings).toHaveLength(2);
    for (const reading of readings) {
      expect(reading).toHaveTextContent("O que mede");
      expect(reading).toHaveTextContent("Como ler");
      expect(reading.textContent).not.toMatch(/\b(compre|evite|reduza|deveria|recomend|melhor|vale a pena|aproveite)/i);
    }
  });
});
