import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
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
});
