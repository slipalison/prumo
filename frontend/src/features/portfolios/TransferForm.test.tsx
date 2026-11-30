import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { MASK_QUANTITY } from "../../lib/money";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { getDb } from "../../test/handlers";
import { renderScopedApp } from "../../test/render";
import { SECOND_PORTFOLIO_ID, useTwoPortfolios } from "../../test/scope";
import { holdingShare, taxLine, taxpayerOption, transferProblem } from "./portfoliosText";

const MONEY = /R\$\s*\d/;

async function openItsa(path = "carteira") {
  const view = renderScopedApp(path);
  await view.user.click(await screen.findByRole("button", { name: /ITSA4/ }));
  const sheet = await screen.findByRole("dialog", { name: "ITSA4" });
  return { ...view, sheet };
}

describe("transferir para outra carteira", () => {
  it("com uma carteira só, a ação não aparece", async () => {
    const { sheet } = await openItsa();
    await within(sheet).findByRole("heading", { name: "Lançamentos" });
    expect(within(sheet).queryByRole("button", { name: /Transferir para outra carteira/ })).not.toBeInTheDocument();
  });

  it("leva a quantidade com o custo médio para a carteira escolhida", async () => {
    useTwoPortfolios();
    const { user, sheet } = await openItsa();
    await user.click(await within(sheet).findByRole("button", { name: /Transferir para outra carteira/ }));
    const form = within(sheet).getByRole("form", { name: "Transferir para outra carteira" });
    expect(within(form).getByRole("combobox", { name: "Para a carteira" })).toHaveValue(SECOND_PORTFOLIO_ID);
    expect(form).toHaveTextContent("Vai pelo preço médio de R$ 10,00");
    expect(form).toHaveTextContent("Disponível: 2.500 ações.");

    // Sem quantidade, e acima da posição: o formulário diz o que falta.
    await user.click(within(form).getByRole("button", { name: "Transferir" }));
    expect(within(form).getByRole("alert")).toHaveTextContent("Informe a quantidade.");
    await user.type(within(form).getByRole("textbox", { name: "Quantidade" }), "3000");
    await user.click(within(form).getByRole("button", { name: "Transferir" }));
    expect(within(form).getByRole("alert")).toHaveTextContent("A quantidade passa da posição da carteira.");

    const quantity = within(form).getByRole("textbox", { name: "Quantidade" });
    await user.clear(quantity);
    await user.type(quantity, "500");
    expect(form).toHaveTextContent("(R$ 5.000,00 de custo)");
    await user.click(within(form).getByRole("button", { name: "Transferir" }));

    expect(await screen.findByText("500 ações para Reserva.")).toBeInTheDocument();
    await waitFor(() => expect(within(sheet).queryByRole("form", { name: "Transferir para outra carteira" })).not.toBeInTheDocument());
    expect(getDb().assets.find((a) => a.id === "a-itsa")?.quantity).toBe(2000);
    const moved = getDb(SECOND_PORTFOLIO_ID).assets.find((a) => a.symbol === "ITSA4");
    expect(moved?.quantity).toBe(500);
    expect(moved?.cost_basis).toBe(5000);
    expect(getDb(SECOND_PORTFOLIO_ID).transactions.map((t) => t.kind)).toEqual(["transfer_in"]);

    // A perna de saída entra no livro sem editar nem apagar: desfaz-se transferindo de volta.
    const leg = await within(sheet).findByText("Transferência para outra carteira");
    const row = leg.closest("li") as HTMLElement;
    expect(row).toHaveTextContent("entre carteiras");
    expect(within(row).queryByRole("button", { name: /Editar|Apagar/ })).not.toBeInTheDocument();
  });

  it("cancelar fecha sem transferir; com o olho fechado, nem a quantidade nem o custo aparecem", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    useTwoPortfolios();
    const { user, sheet } = await openItsa();
    await user.click(await within(sheet).findByRole("button", { name: /Transferir para outra carteira/ }));
    const form = within(sheet).getByRole("form", { name: "Transferir para outra carteira" });
    expect(form.textContent).not.toMatch(MONEY);
    expect(form).toHaveTextContent(`Disponível: ${MASK_QUANTITY}`);
    await user.click(within(form).getByRole("button", { name: "Cancelar" }));
    expect(within(sheet).queryByRole("form", { name: "Transferir para outra carteira" })).not.toBeInTheDocument();
    expect(getDb(SECOND_PORTFOLIO_ID).assets).toHaveLength(0);
  });
});

describe("texto das carteiras", () => {
  it("fatia da posição, IR da carteira e o porquê de não transferir", () => {
    const holding = { portfolio_id: "p", portfolio_name: "P", asset_id: "a", quantity: 1, current_value: 25, average_price: null, cost_basis: null };
    expect(holdingShare(holding, 100)).toBe(25);
    expect(holdingShare(holding, 0)).toBe(0);

    const self = { id: "t1", name: "Eu", is_self: true };
    const ana = { id: "t2", name: "Ana", is_self: false };
    expect(taxpayerOption(self)).toBe("Conta no meu IR");
    expect(taxpayerOption(ana)).toBe("IR de Ana (à parte)");
    const portfolio = { id: "p", name: "P", position: 1, first: false, archived: false, taxpayer_id: "t2" };
    expect(taxLine(portfolio, [self, ana])).toBe("IR de Ana, à parte");
    expect(taxLine({ ...portfolio, taxpayer_id: "t1" }, [self, ana])).toBe("Conta no meu IR");
    expect(taxLine({ ...portfolio, taxpayer_id: null }, [])).toBe("Fora do IR");
    expect(taxLine(portfolio, [])).toBe("Conta no IR");

    expect(transferProblem(null, 10, false)).toBe("Informe a quantidade.");
    expect(transferProblem(0, 10, true)).toBe("Informe o valor.");
    expect(transferProblem(11, 10, true)).toBe("O valor passa do saldo da carteira.");
    expect(transferProblem(10, 10, false)).toBeNull();
  });
});
