import { screen, within } from "@testing-library/react";
import { http } from "msw";
import { describe, expect, it } from "vitest";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/*
 * Ordenar a lista de ativos da Carteira (`carteira.ativos`, caso B): a ordem
 * vale dentro de cada classe, a ordem das classes não muda, e a coluna "No
 * dia" usa as referências do dia do banco falso (ITSA4 e KNRI11 em alta,
 * HGLG11 e MXRF11 em baixa, BTLG11 parado, TRXF11 sem fechamento anterior).
 */

async function openPortfolio() {
  const rendered = renderApp("carteira");
  await screen.findByRole("heading", { name: "A carteira está na meta?" });
  return rendered;
}

const fiis = () => screen.getByRole("region", { name: "Fundos Imobiliários" });
const symbolsIn = (region: HTMLElement) =>
  within(region)
    .getAllByRole("listitem")
    .map((item) => /[A-Z]{4}\d{1,2}/.exec(item.textContent ?? "")?.[0]);
const classOrder = () =>
  screen
    .getAllByRole("region")
    .map((region) => region.getAttribute("aria-labelledby"))
    .filter((id): id is string => id?.startsWith("class-") ?? false);

describe("Carteira › ordenar os ativos", () => {
  it("ordena dentro de cada classe sem mudar a ordem das classes, e o Padrão devolve a ordem do cadastro", async () => {
    const { user } = await openPortfolio();
    await within(fiis()).findByText(/alta de/);
    const before = symbolsIn(fiis());
    const classes = classOrder();
    const select = screen.getByRole("combobox", { name: "Ordenar por" });
    expect(select).toHaveDisplayValue("Padrão: na ordem em que foram cadastrados");
    expect(screen.queryByRole("button", { name: /^Sentido:/ })).not.toBeInTheDocument();

    await user.selectOptions(select, "No dia");
    expect(symbolsIn(fiis())).toEqual(["KNRI11", "BTLG11", "MXRF11", "HGLG11", "TRXF11"]);
    expect(classOrder()).toEqual(classes);
    expect(window.localStorage.getItem("prumo.sort.v1.carteira.ativos")).toBe('{"by":"day","dir":"desc"}');

    // O inverso: a maior baixa primeiro, e quem não tem variação do dia continua no fim.
    await user.click(screen.getByRole("button", { name: "Sentido: Maior primeiro" }));
    expect(symbolsIn(fiis())).toEqual(["HGLG11", "MXRF11", "BTLG11", "KNRI11", "TRXF11"]);

    await user.selectOptions(select, "Padrão: na ordem em que foram cadastrados");
    expect(symbolsIn(fiis())).toEqual(before);
    expect(screen.queryByRole("button", { name: /^Sentido:/ })).not.toBeInTheDocument();
    expect(window.localStorage.getItem("prumo.sort.v1.carteira.ativos")).toBeNull();
  });

  it("No dia lembrado: a lista espera as referências do dia e se refaz uma vez quando chegam", async () => {
    window.localStorage.setItem("prumo.sort.v1.carteira.ativos", '{"by":"day","dir":"desc"}');
    let release = () => {};
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    // Segura as referências; depois, a resposta de sempre (o handler de baixo).
    server.use(http.get("/api/v1/portfolio/day-reference", async () => {
      await gate;
    }));
    await openPortfolio();
    // Carregando, ninguém tem o número: a ordem do cadastro desempata.
    expect(symbolsIn(fiis())).toEqual(["KNRI11", "HGLG11", "BTLG11", "TRXF11", "MXRF11"]);
    release();
    await within(fiis()).findByText(/alta de/);
    expect(symbolsIn(fiis())).toEqual(["KNRI11", "BTLG11", "MXRF11", "HGLG11", "TRXF11"]);
  });

  it("No dia: o mesmo percentual de Altas e baixas, a seta desenhada e o “—” de quem não tem fechamento", async () => {
    await openPortfolio();
    const knri = (await within(fiis()).findByText(/alta de/)).closest("li") as HTMLElement;
    expect(knri).toHaveTextContent(/KNRI11/);
    expect(knri).toHaveTextContent("alta de +1,4%");
    const trxf = within(fiis())
      .getAllByRole("listitem")
      .find((item) => item.textContent?.includes("TRXF11")) as HTMLElement;
    expect(trxf).toHaveTextContent("sem variação do dia");
    for (const item of within(fiis()).getAllByRole("listitem")) expect(item.textContent).not.toMatch(/[▲▼]/);
  });

  it("o cabeçalho No dia é um termo: o nome explica, a seta ao lado ordena", async () => {
    const { user } = await openPortfolio();
    await within(fiis()).findByText(/alta de/);
    await user.click(within(fiis()).getByRole("button", { name: "No dia" }));
    expect(await screen.findByText(/Fora do pregão, vale a última cotação contra o fechamento antes dela/)).toBeInTheDocument();
    expect(window.localStorage.getItem("prumo.sort.v1.carteira.ativos")).toBeNull();
    await user.keyboard("{Escape}");
    await user.click(within(fiis()).getByRole("button", { name: "Ordenar por No dia" }));
    expect(symbolsIn(fiis())[0]).toBe("KNRI11");
    expect(window.localStorage.getItem("prumo.sort.v1.carteira.ativos")).toBe('{"by":"day","dir":"desc"}');
  });

  it("com o olho fechado, ordenar por Valor funciona e nenhuma opção mostra R$", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { user } = await openPortfolio();
    const select = screen.getByRole("combobox", { name: "Ordenar por" });
    for (const option of within(select).getAllByRole("option")) expect(option.textContent).not.toMatch(/R\$/);
    await user.selectOptions(select, "Valor");
    expect(window.localStorage.getItem("prumo.sort.v1.carteira.ativos")).toBe('{"by":"value","dir":"desc"}');
    expect(fiis().textContent).not.toMatch(/R\$\s*\d/);
  });
});
