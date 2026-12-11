import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { fakeObjectives, sampleIncomeObjective } from "../../test/objectivesHandlers";
import { server } from "../../test/server";
import { renderApp } from "../../test/render";

async function openCalculator() {
  const rendered = renderApp("aportar");
  const input = await screen.findByRole("textbox", { name: "Quanto você vai aportar?" });
  return { ...rendered, input };
}

/** As marcas de termo (`Term`) dentro de um bloco, pelo nome. */
const termsIn = (root: HTMLElement, name: string) => within(root).queryAllByRole("button", { name });

describe("Aportar: estrutura e explicações", () => {
  it("sem valor, a frase sob o campo diz por que Calcular está desligado; com valor, ela sai", async () => {
    const { user, input } = await openCalculator();
    const submit = screen.getByRole("button", { name: /Calcular/ });
    expect(submit).toBeDisabled();
    expect(submit).toHaveAccessibleDescription("Digite quanto vai aportar para ver o que comprar.");
    await user.type(input, "50000");
    expect(submit).toBeEnabled();
    expect(screen.queryByText("Digite quanto vai aportar para ver o que comprar.")).toBeNull();
  });

  it("a carteira por classe explica p.p. no subtítulo, uma vez", async () => {
    await openCalculator();
    const balance = await screen.findByRole("region", { name: /p\.p\. acima da meta/ });
    expect(termsIn(balance, "p.p.")).toHaveLength(1);
  });

  it("com o plano: p.p. no subtítulo das barras; teto e nota uma vez no subtítulo dos avisos, e os avisos ficam frases inteiras", async () => {
    const { user, input } = await openCalculator();
    await user.type(input, "600000");
    await user.click(screen.getByRole("button", { name: /Calcular/ }));
    const result = await screen.findByRole("region", { name: "Resultado do aporte" });
    const balance = within(result).getByRole("region", { name: /aporte/ });
    expect(termsIn(balance, "p.p.")).toHaveLength(1);
    const notices = within(result).getByRole("region", { name: /^Avisos/ });
    expect(termsIn(notices, "teto")).toHaveLength(1);
    expect(termsIn(notices, "nota")).toHaveLength(1);
    expect(within(notices).getByText(/Ações Internacionais precisa de/)).toBeInTheDocument();
    // Uma ação primária com o plano na tela: registrar o que foi comprado.
    expect([...document.querySelectorAll("main .btn--primary")].map((b) => b.textContent?.trim())).toEqual(["Registrar comprados"]);
  });

  it("o objetivo vem antes do caminho: primeiro para quê, depois como; e o lugar do Valor e Tempo fica vazio até o dado chegar", async () => {
    server.use(...fakeObjectives([sampleIncomeObjective({ id: "g-1" })]).handlers);
    await openCalculator();
    const objective = await screen.findByRole("combobox", { name: "Para qual objetivo?" });
    const kinds = screen.getByRole("group", { name: "Como este aporte entra?" });
    expect(objective.compareDocumentPosition(kinds) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // Sem objetivo escolhido, não há quadro de Estratégias: nada de linha vazia nem de número inventado.
    expect(document.querySelector(".path-headline")).toBeNull();
  });

  it("com o plano, a ordem da leitura: o plano, os avisos ao lado dos objetivos, os caminhos em largura inteira, o estudo no fim", async () => {
    const { user, input } = await openCalculator();
    await user.type(input, "600000");
    await user.click(screen.getByRole("button", { name: /Calcular/ }));
    const result = await screen.findByRole("region", { name: "Resultado do aporte" });
    const plan = within(result).getByRole("heading", { name: /O plano: 4 ativos/ });
    const notices = within(result).getByRole("region", { name: /^Avisos/ });
    const paths = await within(result).findByRole("table", { name: /^Caminhos para o mesmo valor/ });
    const follows = (a: Node, b: Node) => Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    expect(follows(plan, notices)).toBe(true);
    expect(follows(notices, paths)).toBe(true);
    // Avisos e objetivos dividem a linha; com os dois, os objetivos (frases longas) levam a parte maior.
    const css = readFileSync(resolve(__dirname, "../../styles/contribute.css"), "utf8");
    expect(css).toMatch(/\.plan-below:has\(> \.plan-notices\):has\(> \.plan-objectives\)\s*\{\s*grid-template-columns:\s*minmax\(0, 1fr\) minmax\(0, 2fr\)/);
  });
});
