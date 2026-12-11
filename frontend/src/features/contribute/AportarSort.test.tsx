import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { fakeObjectives, sampleIncomeObjective } from "../../test/objectivesHandlers";
import { openRegistration } from "../../test/purchase";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { exampleModel } from "../../test/strategyFake";
import { fakeStrategies } from "../../test/strategyHandlers";

/*
 * Ordenar no Aportar (docs/design.md, "Ordenar tabelas e listas"): o plano
 * (cartões) e a folha "Registrar aporte" que segue a ordem dele, "Para
 * estudar" e "O mesmo valor em cada caminho". Dados FICTÍCIOS.
 */

const byName = new Intl.Collator("pt-BR", { sensitivity: "base", numeric: true });
const sortedNames = (names: readonly string[]) => names.toSorted((a, b) => byName.compare(a, b));

async function calculate() {
  const rendered = renderApp("aportar");
  await rendered.user.type(await screen.findByRole("textbox", { name: "Quanto você vai aportar?" }), "600000");
  await rendered.user.click(screen.getByRole("button", { name: /Calcular/ }));
  const result = await screen.findByRole("region", { name: "Resultado do aporte" });
  return { ...rendered, result };
}

/** O painel do plano (o título começa por "O plano:"). */
const planPanel = () => screen.getByRole("region", { name: /^O plano:/ });
const cardNames = (root: HTMLElement) => [...root.querySelectorAll(".plan-card__symbol")].map((node) => node.textContent ?? "");

describe("Aportar: ordenar o plano", () => {
  it("abre na ordem do plano; pelo Ativo, os cartões vão de A a Z e a folha Registrar aporte segue a mesma ordem", async () => {
    const { user } = await calculate();
    const plan = planPanel();
    const original = cardNames(plan);
    expect(original.length).toBeGreaterThan(1);
    const select = within(plan).getByRole("combobox", { name: "Ordenar por" });
    expect(select).toHaveValue("");
    expect(within(select).getByRole("option", { name: "Padrão: na ordem do plano" })).toBeInTheDocument();
    // O padrão de caso B tem sentido fixo: o botão de sentido não aparece.
    expect(within(plan).queryByRole("button", { name: /^Sentido:/ })).not.toBeInTheDocument();

    await user.selectOptions(select, "Ativo");
    expect(cardNames(plan)).toEqual(sortedNames(original));
    expect(window.localStorage.getItem("prumo.sort.v1.aportar.plano")).toBe('{"by":"name","dir":"asc"}');
    expect(screen.getByText("Ordenado por Ativo, de A a Z.")).toBeInTheDocument();

    const sheet = await openRegistration(user);
    const rows = [...sheet.querySelectorAll(".contribution-form__row strong:first-child")].map((node) => node.textContent ?? "");
    expect(rows).toEqual(sortedNames(original));
  });

  it("voltar a Padrão: na ordem do plano devolve exatamente a ordem de antes e apaga a escolha", async () => {
    const { user } = await calculate();
    const plan = planPanel();
    const original = cardNames(plan);
    const select = within(plan).getByRole("combobox", { name: "Ordenar por" });
    await user.selectOptions(select, "Ativo");
    await user.click(within(plan).getByRole("button", { name: "Sentido: De A a Z" }));
    expect(cardNames(plan)).toEqual(sortedNames(original).toReversed());
    await user.selectOptions(select, "Padrão: na ordem do plano");
    expect(cardNames(plan)).toEqual(original);
    expect(window.localStorage.getItem("prumo.sort.v1.aportar.plano")).toBeNull();
  });
});

describe("Aportar: ordenar Para estudar", () => {
  it("pelo Ativo, de A a Z; a ordem padrão é a da cesta", async () => {
    const rendered = renderApp("aportar");
    const { user } = rendered;
    await user.type(await screen.findByRole("textbox", { name: "Quanto você vai aportar?" }), "100000");
    await user.click(within(screen.getByRole("group", { name: "Como este aporte entra?" })).getByRole("button", { name: "Cesta pelos seus critérios" }));
    await user.click(screen.getByRole("button", { name: /Calcular/ }));
    const study = await screen.findByRole("region", { name: /membros da cesta estão fora da sua carteira/ });
    const symbols = () => [...study.querySelectorAll(".study-line__symbol")].map((node) => node.textContent ?? "");
    const original = symbols();
    expect(original.length).toBeGreaterThan(1);
    const select = within(study).getByRole("combobox", { name: "Ordenar por" });
    expect(within(select).getByRole("option", { name: "Padrão: na ordem da cesta" })).toBeInTheDocument();
    await user.selectOptions(select, "Ativo");
    expect(symbols()).toEqual(sortedNames(original));
    await user.selectOptions(select, "Padrão: na ordem da cesta");
    expect(symbols()).toEqual(original);
  });
});

describe("Aportar: ordenar O mesmo valor em cada caminho", () => {
  const table = () => screen.findByRole("table", { name: /^Caminhos para o mesmo valor/ });
  const pathNames = (root: HTMLElement) =>
    within(root)
      .getAllByRole("row")
      .slice(1)
      .map((row) => within(row).getAllByRole("button")[0]?.textContent ?? "");

  it("abre na ordem do quadro; o caminho escolhido anda com a ordem e continua marcado", async () => {
    const { user } = await calculate();
    const paths = await table();
    const original = pathNames(paths);
    const select = within(paths.closest("section") as HTMLElement).getByRole("combobox", { name: "Ordenar por" });
    expect(within(select).getByRole("option", { name: "Padrão: na ordem do quadro de Estratégias" })).toBeInTheDocument();
    // A renda de 12 meses é um campo só do "Ordenar por".
    expect(within(select).getByRole("option", { name: "Renda a mais por mês, 12 meses" })).toBeInTheDocument();

    await user.click(within(paths).getByRole("button", { name: "Caminho" }));
    expect(pathNames(paths)).toEqual(sortedNames(original));
    expect(within(paths).getByRole("button", { name: "Pela meta da carteira" })).toHaveAttribute("aria-pressed", "true");
    expect(window.localStorage.getItem("prumo.sort.v1.aportar.mesmo-valor")).toBe('{"by":"path","dir":"asc"}');

    await user.click(within(paths).getByRole("button", { name: "Investido" }));
    expect(within(paths).getByRole("button", { name: "Investido" }).closest("th")).toHaveAttribute("aria-sort", "descending");
    await user.selectOptions(select, "Padrão: na ordem do quadro de Estratégias");
    expect(pathNames(paths)).toEqual(original);
  });

  it("Valor e Tempo: o caminho sem conta fica no fim nos dois sentidos", async () => {
    // FICTÍCIO: a carteira de exemplo das estratégias, como objetivo de renda.
    const model = exampleModel({ id: "g-1" });
    server.use(...fakeObjectives([sampleIncomeObjective({ id: "g-1" })]).handlers, ...fakeStrategies([model]).handlers);
    const rendered = renderApp("aportar");
    const { user } = rendered;
    await user.selectOptions(await screen.findByRole("combobox", { name: "Para qual objetivo?" }), "g-1");
    await user.type(screen.getByRole("textbox", { name: "Quanto você vai aportar?" }), "600000");
    await user.click(screen.getByRole("button", { name: /Calcular/ }));
    const paths = await table();
    await waitFor(() => expect(within(paths).getAllByRole("columnheader")).toHaveLength(6));
    /** A coluna Tempo de cima para baixo: "Sem conta" ou um número. */
    const times = () =>
      within(paths)
        .getAllByRole("row")
        .slice(1)
        .map((row) => (within(row).getAllByRole("cell").at(-1)?.textContent === "Sem conta" ? "sem" : "número"));
    const noAccountLast = (column: string[]) => {
      const first = column.indexOf("sem");
      return first > 0 && column.slice(first).every((cell) => cell === "sem");
    };
    const time = within(paths).getByRole("button", { name: "Chega pelo recebido" });
    await user.click(time);
    expect(time.closest("th")).toHaveAttribute("aria-sort", "ascending");
    expect(noAccountLast(times())).toBe(true);
    await user.click(time);
    expect(time.closest("th")).toHaveAttribute("aria-sort", "descending");
    expect(noAccountLast(times())).toBe(true);
  });
});
