import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { fakeObjectives, sampleIncomeObjective } from "../../test/objectivesHandlers";
import { rulerQueries } from "../../test/basketHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { parseShares } from "../strategy/rulerStory";
import { STUDY_NOTICE } from "./aportarStory";

/*
 * "Para estudar" e "A cesta de hoje" no Aportar, reorganizados pela frente C
 * (2026-12-09): o aviso de estudar inteiro uma vez, uma linha por membro; a
 * cesta de hoje com uma linha por classe. Nada sai: cada membro continua com a
 * parte do aviso que é dele e o caminho para estudar e cadastrar. FICTÍCIO.
 */

const LINE = /^Fora da sua carteira\. Esta nota é só a parte que o dado público responde: \d+ de \d+ perguntas? dos seus critérios\.$/;

async function calculateBasket() {
  const rendered = renderApp("aportar");
  const { user } = rendered;
  await user.type(await screen.findByRole("textbox", { name: "Quanto você vai aportar?" }), "100000");
  await user.click(within(screen.getByRole("group", { name: "Como este aporte entra?" })).getByRole("button", { name: "Cesta pelos seus critérios" }));
  await user.click(screen.getByRole("button", { name: /Calcular/ }));
  const result = await screen.findByRole("region", { name: "Resultado do aporte" });
  return { ...rendered, result };
}

describe("Aportar › Para estudar", () => {
  it("o aviso inteiro aparece uma vez, acima da lista; cada membro é uma linha com a parte dele, Estudar e Adicionar", async () => {
    await calculateBasket();
    const study = await screen.findByRole("region", { name: /membros da cesta estão fora da sua carteira/ });
    expect(within(study).getAllByText(STUDY_NOTICE)).toHaveLength(1);
    const items = within(study).getAllByRole("listitem");
    expect(items.length).toBeGreaterThan(1);
    for (const item of items) {
      expect(within(item).getByText(LINE)).toBeInTheDocument();
      expect(within(item).queryByText(/Antes de qualquer aporte/)).toBeNull();
      expect(within(item).getByRole("link", { name: "Estudar" })).toHaveAttribute("href", expect.stringMatching(/\?secao=seus-criterios$/));
      expect(within(item).getByRole("button", { name: "Adicionar à carteira" })).toBeInTheDocument();
      expect(within(item).getByText(/^nota completa possível de [−+]?\d+ a [−+]?\d+$/)).toBeInTheDocument();
    }
    // Nada dourado repetido por membro: as ações da linha são caminhos neutros, não botões dourados.
    expect(study.querySelectorAll(".btn--soft, .btn--primary")).toHaveLength(0);
    // O aviso já diz que só entram no plano depois de cadastrados e avaliados: sem subtítulo repetindo (P7).
    expect(within(study).getAllByText(/depois de cadastrados? e avaliados? por você/)).toHaveLength(1);
  });

  it("vem no fim do resultado, depois da comparação dos caminhos: ninguém compra a partir dele", async () => {
    await calculateBasket();
    const study = await screen.findByRole("region", { name: /membros da cesta estão fora da sua carteira/ });
    const paths = await screen.findByRole("table", { name: /^Caminhos para o mesmo valor/ });
    const notices = screen.getByRole("region", { name: /^Avisos/ });
    expect(notices.compareDocumentPosition(paths) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(paths.compareDocumentPosition(study) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});

describe("Aportar › A cesta de hoje", () => {
  it("a soma numa frase, com o caminho para a cesta, e uma linha por classe escolhida", async () => {
    const { user } = renderApp("aportar");
    await screen.findByRole("textbox", { name: "Quanto você vai aportar?" });
    await user.click(within(screen.getByRole("group", { name: "Como este aporte entra?" })).getByRole("button", { name: "Cesta pelos seus critérios" }));
    const lead = await screen.findByText(/^A cesta de hoje: \d+ membros em 3 classes/);
    expect(within(lead).getByRole("link", { name: "Ver a cesta" })).toHaveAttribute("href", expect.stringMatching(/^#\/planejar\/cesta(\?|$)/));
    const list = screen.getByRole("list", { name: "A cesta de hoje, por classe" });
    expect(within(list).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
      expect.stringMatching(/^Ações Nacionais: (\d+ membros?, (\d+ na sua carteira|todos na sua carteira)|nenhum membro)$/),
      expect.stringMatching(/^FIIs: (\d+ membros?, (\d+ na sua carteira|todos na sua carteira)|nenhum membro)$/),
      expect.stringMatching(/^Ações Internacionais: (\d+ membros?, (\d+ na sua carteira|todos na sua carteira)|nenhum membro)$/),
    ]);
    // Só os membros de cada classe (`status=members`), sem baixar a régua inteira.
    expect(rulerQueries().length).toBeGreaterThan(0);
    expect(rulerQueries().map((q) => new URLSearchParams(q).get("status"))).toEqual(rulerQueries().map(() => "members"));
  });

  it("o caminho para a cesta leva o objetivo e as classes do seletor: a página abre na mesma cesta (revisão do designer, I2)", async () => {
    server.use(...fakeObjectives([sampleIncomeObjective({ id: "g-1" })]).handlers);
    const { user } = renderApp("aportar");
    await user.selectOptions(await screen.findByRole("combobox", { name: "Para qual objetivo?" }), "g-1");
    await user.click(within(screen.getByRole("group", { name: "Como este aporte entra?" })).getByRole("button", { name: "Cesta pelos seus critérios" }));
    const lead = await screen.findByText(/^A cesta de hoje: \d+ membros em 3 classes/);
    const linkQuery = () => new URLSearchParams((within(lead).getByRole("link", { name: "Ver a cesta" }).getAttribute("href") ?? "").split("?")[1]);
    expect(linkQuery().get("objetivo")).toBe("g-1");
    const shares = parseShares(linkQuery().get("cesta"));
    expect(shares?.map((s) => s.asset_class)).toEqual(["br_stocks", "br_reits", "intl_stocks"]);
    expect(shares?.reduce((sum, s) => sum + s.share, 0)).toBeCloseTo(100, 6);
    // Tirar uma classe no seletor tira a classe do link.
    await user.click(screen.getByRole("button", { name: /^Ações Internacionais/ }));
    await waitFor(() => expect(parseShares(linkQuery().get("cesta"))?.map((s) => s.asset_class)).toEqual(["br_stocks", "br_reits"]));
    expect(rulerQueries().every((q) => new URLSearchParams(q).get("status") === "members")).toBe(true);
  });
});
