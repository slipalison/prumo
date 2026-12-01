import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { HOW_TO_READ_KEY } from "../../lib/howToRead";
import { emptySummary, sampleEvent, sampleSummary } from "../../test/incomeHandlers";
import { historyHandlers, sampleBase, sampleIncomes } from "../../test/incomeHistoryHandlers";
import { sampleProjectionHandler } from "../../test/projectionHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { typicalAsset, typicalMonthsHandlers } from "../../test/typicalMonthsHandlers";

/*
 * Renda em três páginas (Proventos | Histórico | Projeção) e a Agenda com as
 * notícias numa página própria: a hierarquia da primeira dobra, nada recolhido,
 * os termos marcados uma vez por bloco e o "como ler" das análises.
 */

const PAYING = [typicalAsset("FICT11", "monthly", 0, "a-fict"), typicalAsset("SEMI3", "half_yearly", 0, "a-semi")];

function serveIncome() {
  server.use(
    http.get("/api/v1/income/summary", () => HttpResponse.json(sampleSummary())),
    ...historyHandlers(sampleIncomes(), sampleBase),
    ...typicalMonthsHandlers(PAYING),
    sampleProjectionHandler,
    http.get("/api/v1/income", () => HttpResponse.json([sampleEvent()])),
  );
}

const main = () => screen.getByRole("main");

/** Os nomes dos termos marcados num bloco, para conferir que nenhum se repete. */
const termNames = (root: HTMLElement) => Array.from(root.querySelectorAll(".term"), (term) => (term.textContent ?? "").toLowerCase());

/** Cada bloco (painel) da página marca cada termo uma vez só. */
function expectOneMarkPerBlock() {
  for (const block of main().querySelectorAll<HTMLElement>("section.panel")) {
    const names = termNames(block);
    expect(new Set(names).size, `termos repetidos em "${block.getAttribute("aria-label") ?? block.className}": ${names.join(", ")}`).toBe(names.length);
  }
}

beforeEach(() => window.localStorage.clear());

describe("Renda › Proventos: um número por papel na primeira dobra", () => {
  it("o recebido é o único número dourado; a estimativa e o cenário vêm menores e com o nome escrito", async () => {
    serveIncome();
    renderApp("renda");
    const strip = await screen.findByRole("region", { name: "Resumo dos últimos 12 meses" });
    // A primeira dobra: a meta e os números, o mês a mês e os próximos pagamentos.
    const fold = [main().querySelector(".income-top"), main().querySelector(".income-mid")] as HTMLElement[];
    const golds = fold.flatMap((row) => Array.from(row.querySelectorAll(".stat--gold")));
    expect(golds).toHaveLength(1);
    expect(within(strip).getByText("Recebido em 12 meses").closest(".stat")).toBe(golds[0]);
    // O número da meta é contexto: não é número de destaque.
    const goal = screen.getByRole("region", { name: "Meta de renda mensal" });
    expect(goal.querySelector(".stat--gold")).toBeNull();
    // A estimativa diz que é estimativa, no título e na etiqueta.
    const estimate = await screen.findByRole("region", { name: /com a carteira de hoje$/ });
    expect(within(estimate).getByText("estimativa")).toBeInTheDocument();
    expect(estimate).toHaveAccessibleName(/^~/);
  });

  it("o livro de proventos lançados fica aberto, no fim da página, e nada da Renda é recolhido", async () => {
    serveIncome();
    renderApp("renda");
    const ledger = await screen.findByRole("region", { name: "Proventos lançados" });
    expect(ledger.closest("details")).toBeNull();
    expect(await within(ledger).findAllByRole("button", { name: /Apagar provento de/ })).not.toHaveLength(0);
    expect(main().querySelector("details")).toBeNull();
    for (const path of ["renda/historico", "renda/projecao"]) {
      window.location.hash = `#/${path}`;
      await waitFor(() => expect(main().querySelector(".income")).not.toBeNull());
      await waitFor(() => expect(screen.queryAllByLabelText(/Carregando/)).toHaveLength(0));
      expect(main().querySelector("details"), path).toBeNull();
    }
  });

  it("as siglas e o jargão da página têm a explicação no lugar, uma vez por bloco", async () => {
    serveIncome();
    renderApp("renda");
    const monthly = await screen.findByRole("region", { name: /meses fechados/ });
    expect(within(monthly).getByRole("button", { name: "Proventos" })).toBeInTheDocument();
    expect(within(monthly).getByRole("button", { name: "líquidos" })).toBeInTheDocument();
    const payers = screen.getByRole("region", { name: /pagou/ });
    expect(within(payers).getByRole("button", { name: "Yield on cost" })).toBeInTheDocument();
    const estimate = screen.getByRole("region", { name: /com a carteira de hoje$/ });
    expect(within(estimate).getByRole("button", { name: "líquido" })).toBeInTheDocument();
    expect(within(estimate).getByRole("button", { name: "IR retido" })).toBeInTheDocument();
    // O yield on cost da faixa tem o ⓘ da conta dele: só o ⓘ (dois gatilhos lado a lado seriam ruído).
    expect(screen.getByRole("button", { name: /^Sobre Yield on cost/ })).toBeInTheDocument();
    expectOneMarkPerBlock();
  });
});

describe("Renda › Histórico", () => {
  it("responde desde quando há provento e o ano que mais rendeu, com o histórico e os meses típicos", async () => {
    serveIncome();
    renderApp("renda/historico");
    expect(await screen.findByRole("heading", { level: 1, name: "Como a renda evoluiu?" })).toBeInTheDocument();
    expect(document.title).toBe("Histórico · Renda · Prumo");
    await waitFor(() => expect(document.querySelector(".page-header__summary")?.textContent).toMatch(/^Desde \d{4} entraram R\$\s/));
    expect(await screen.findByRole("group", { name: "Visão do histórico" })).toBeInTheDocument();
    const typical = await screen.findByRole("region", { name: /costuma pagar/ });
    expect(within(typical).getByRole("button", { name: "data com" })).toBeInTheDocument();
    // O "como ler" dos meses típicos, com o seu número.
    const reading = within(typical).getByText("O seu número").closest("dl") as HTMLElement;
    expect(reading).toHaveTextContent("O que mede");
    expect(reading).toHaveTextContent("Como ler");
    expect(screen.getByRole("button", { name: "Como ler" })).toHaveAttribute("aria-pressed", "true");
    expectOneMarkPerBlock();
  });

  it("com o \"Como ler\" desligado, só \"O seu número\" fica", async () => {
    window.localStorage.setItem(HOW_TO_READ_KEY, "off");
    serveIncome();
    renderApp("renda/historico");
    const typical = await screen.findByRole("region", { name: /costuma pagar/ });
    const reading = within(typical).getByText("O seu número").closest("dl") as HTMLElement;
    expect(reading).not.toHaveTextContent("O que mede");
    expect(reading).not.toHaveTextContent("Como ler");
  });

  it("sem provento no livro, diz o que fazer, com o caminho, e os meses típicos seguem", async () => {
    server.use(http.get("/api/v1/income/summary", () => HttpResponse.json(emptySummary())), ...typicalMonthsHandlers(PAYING));
    renderApp("renda/historico");
    const empty = await screen.findByRole("region", { name: "Histórico de proventos" });
    expect(within(empty).getByRole("link", { name: "Renda › Proventos" })).toHaveAttribute("href", "#/renda");
    expect(within(empty).getByRole("link", { name: "Carteira › Importar da B3" })).toHaveAttribute("href", "#/carteira/importar-b3");
    expect(await screen.findByRole("region", { name: /costuma pagar/ })).toBeInTheDocument();
    expect(document.querySelector(".page-header__summary")).toBeNull();
  });

  it("se o resumo não carrega, diz o que houve e deixa tentar de novo", async () => {
    server.use(http.get("/api/v1/income/summary", () => HttpResponse.json({ detail: "falhou" }, { status: 500 })));
    renderApp("renda/historico");
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Não consegui carregar o histórico");
    expect(within(alert).getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});

describe("Renda › Projeção", () => {
  it("o cenário é a resposta; por ativo e as premissas ficam abertos, cada um com título; o como ler compara com a estimativa", async () => {
    serveIncome();
    renderApp("renda/projecao");
    expect(await screen.findByRole("heading", { level: 1, name: "Quanto a carteira pode pagar daqui para a frente?" })).toBeInTheDocument();
    const scenario = await screen.findByRole("region", { name: /^Cenário base:/ });
    const reading = within(scenario).getByText("O seu número").closest("dl") as HTMLElement;
    expect(reading).toHaveTextContent(/No cenário base, a renda média por mês fica (\d+% (acima|abaixo)|no nível) da estimativa de hoje/);
    expect(screen.getByRole("region", { name: "Por ativo" })).toBeInTheDocument();
    const premises = screen.getByRole("region", { name: "Premissas" });
    expect(within(premises).getByRole("textbox", { name: "CDI (% ao ano)" })).toBeVisible();
    for (const term of ["CDI", "IPCA", "Focus"]) expect(within(premises).getByRole("button", { name: term })).toBeInTheDocument();
    expect(within(scenario).getByRole("button", { name: "Proventos" })).toBeInTheDocument();
    // Uma ação primária: refazer a conta.
    expect(main().querySelectorAll(".btn--primary")).toHaveLength(1);
    expect(within(premises).getByRole("button", { name: "Refazer a conta" })).toHaveClass("btn--primary");
    expectOneMarkPerBlock();
  });
});
