import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, onTestFinished } from "vitest";
import type { AccessEntry } from "../../api/assistantsTypes";
import { demoChanges } from "../../demo/demoAssistants";
import { simulateMcpAnswers } from "../../test/answersHandlers";
import {
  assistantClient,
  failActivitySort,
  setAssistantAccesses,
  setAssistantChanges,
  setAssistantClients,
  setAssistantsAccess,
  setAssistantsNow,
} from "../../test/assistantsHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/*
 * Ordenar em Ajustes › Assistentes de IA (docs/design.md, "Ordenar tabelas e
 * listas"): quem já entrou ordena no navegador; as três visões da atividade
 * têm teto e ordenam no servidor, antes do corte (`sort` + `direction`), com
 * o subtítulo dizendo o recorte. O agora é fixo, com fuso explícito.
 */

const NOW = new Date("2026-12-10T14:32:00-03:00");
const hoursAgo = (hours: number) => new Date(NOW.getTime() - hours * 3600 * 1000).toISOString();

/** Os endereços da atividade pedidos ao banco falso durante o teste. */
function activityRequests(): URL[] {
  const seen: URL[] = [];
  const listener = ({ request }: { request: Request }) => {
    const url = new URL(request.url);
    if (url.pathname === "/api/v1/assistants/activity") seen.push(url);
  };
  server.events.on("request:start", listener);
  onTestFinished(() => {
    server.events.removeListener("request:start", listener);
  });
  return seen;
}

function access(overrides: Partial<AccessEntry>): AccessEntry {
  return { at: hoursAgo(1), client_name: "Claude", tool: "get_portfolio", market: null, symbol: null, outcome: "ok", count: null, ...overrides };
}

async function openActivity() {
  const rendered = renderApp("ajustes/assistentes");
  await screen.findByRole("heading", { level: 1, name: "Assistentes de IA" });
  return rendered;
}

describe("Ordenar: assistentes que já entraram", () => {
  it("abre pelo último uso, ordena pelo nome com o ⓘ fora do botão, e lembra", async () => {
    setAssistantsAccess(true);
    setAssistantClients([
      assistantClient({ id: "oauth:b", name: "ChatGPT", last_seen: hoursAgo(1), first_seen: hoursAgo(40), answers: 2 }),
      assistantClient({ id: "oauth:a", name: "Claude", last_seen: hoursAgo(5), first_seen: hoursAgo(90), answers: 9 }),
      assistantClient({ id: "unknown", name: null, last_seen: hoursAgo(30), first_seen: hoursAgo(30), answers: 0 }),
    ]);
    const { user } = await openActivity();
    const table = await screen.findByRole("table", { name: /^Assistentes que já entraram/ });
    const names = () => within(table).getAllByRole("rowheader").map((cell) => cell.querySelector(".mcp-client__name")?.textContent);
    // Padrão (caso A): Último uso, do mais recente; a coluna aparece ativa.
    expect(names()).toEqual(["ChatGPT", "Claude", "assistente via MCP"]);
    expect(within(table).getByRole("columnheader", { name: /Último uso/ })).toHaveAttribute("aria-sort", "descending");
    expect(table.querySelectorAll("th[aria-sort]")).toHaveLength(1);
    // O nome ordena; o ⓘ continua sendo o seu botão, ao lado (um botão não vai dentro do outro).
    expect(table.querySelectorAll("button button")).toHaveLength(0);
    expect(within(table).getByRole("button", { name: "Sobre o nome do assistente" })).toBeInTheDocument();
    await user.click(within(table).getByRole("button", { name: "Assistente" }));
    expect(names()).toEqual(["assistente via MCP", "ChatGPT", "Claude"]);
    expect(localStorage.getItem("prumo.sort.v1.assistentes.clientes")).toBe('{"by":"name","dir":"asc"}');
    await user.click(within(table).getByRole("button", { name: "Respostas" }));
    expect(names()).toEqual(["Claude", "ChatGPT", "assistente via MCP"]);
    // Volta ao padrão pelo "Ordenar por", e a chave some.
    await user.selectOptions(screen.getByRole("combobox", { name: "Ordenar por" }), "Último uso (padrão)");
    expect(names()).toEqual(["ChatGPT", "Claude", "assistente via MCP"]);
    expect(localStorage.getItem("prumo.sort.v1.assistentes.clientes")).toBeNull();
  });

  it("com um assistente só, nem setas nem Ordenar por", async () => {
    setAssistantsAccess(true);
    setAssistantClients([assistantClient()]);
    await openActivity();
    const table = await screen.findByRole("table", { name: "Assistentes que já entraram" });
    expect(within(table).queryByRole("button", { name: "Assistente" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Ordenar por" })).not.toBeInTheDocument();
  });
});

describe("Ordenar: a atividade dos assistentes, no servidor", () => {
  it("Todos os acessos por Resultado pede ao servidor, põe recusas e falhas antes, e o desconhecido logo antes do ok", async () => {
    setAssistantsAccess(true);
    setAssistantsNow(() => NOW);
    setAssistantAccesses([
      access({ at: hoursAgo(1), tool: "get_portfolio", outcome: "ok" }),
      access({ at: hoursAgo(2), tool: "follow_asset", symbol: "FORT3", market: "b3", outcome: "refused_blocked" }),
      access({ at: hoursAgo(3), tool: "get_income", outcome: "refused_from_the_future" }),
      access({ at: hoursAgo(4), tool: "get_taxes", outcome: "failed" }),
    ]);
    const requests = activityRequests();
    const { user } = await openActivity();
    await user.click(await screen.findByRole("button", { name: /^Todos os acessos/ }));
    const panel = await screen.findByRole("region", { name: "4 acessos de assistentes nos últimos 7 dias" });
    const table = await within(panel).findByRole("table", { name: /^Todos os acessos de assistentes/ });
    // A ordem padrão vai por escrito ao servidor, e o subtítulo diz a ordem.
    expect(requests.at(-1)?.searchParams.get("sort")).toBe("at");
    expect(requests.at(-1)?.searchParams.get("direction")).toBe("desc");
    expect(within(panel).getByText(/^4 acessos, do mais novo para o mais velho\./)).toBeInTheDocument();
    // "O que fez" é uma frase montada aqui: o cabeçalho não ordena.
    expect(within(table).queryByRole("button", { name: "O que fez" })).not.toBeInTheDocument();

    await user.click(within(table).getByRole("button", { name: "Resultado" }));
    await waitFor(() => expect(requests.at(-1)?.searchParams.get("sort")).toBe("outcome"));
    expect(requests.at(-1)?.searchParams.get("direction")).toBe("asc");
    await waitFor(() => expect(within(panel).getByText(/^4 acessos, recusas e falhas primeiro\./)).toBeInTheDocument());
    const outcomes = within(table)
      .getAllByRole("row")
      .slice(1)
      .map((row) => row.querySelectorAll("td")[2]?.textContent);
    expect(outcomes[0]).toMatch(/falh/i);
    expect(outcomes[1]).toMatch(/bloque/i);
    expect(outcomes[2]).toMatch(/refused_from_the_future/);
    expect(outcomes[3]).toBe("Feito");
    expect(screen.getByText("Ordenado por Resultado, pede atenção primeiro.")).toBeInTheDocument();
    expect(localStorage.getItem("prumo.sort.v1.assistentes.acessos")).toBe('{"by":"outcome","dir":"asc"}');
  });

  it("o período filtra: o Ordenar por conta a lista de todo o período guardado e não some com uma linha só nos 7 dias", async () => {
    setAssistantsAccess(true);
    setAssistantsNow(() => NOW);
    setAssistantAccesses([access({ at: hoursAgo(1), tool: "get_portfolio" }), access({ at: hoursAgo(24 * 10), tool: "get_income" })]);
    const { user } = await openActivity();
    await user.click(await screen.findByRole("button", { name: /^Todos os acessos/ }));
    const panel = await screen.findByRole("region", { name: "1 acesso de assistentes nos últimos 7 dias" });
    const table = await within(panel).findByRole("table", { name: /^Todos os acessos de assistentes/ });
    expect(within(table).getAllByRole("row")).toHaveLength(2);
    expect(within(panel).getByRole("combobox", { name: "Ordenar por" })).toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: /^Tudo/ }));
    await waitFor(() => expect(within(table).getAllByRole("row")).toHaveLength(3));
    expect(within(panel).getByRole("combobox", { name: "Ordenar por" })).toBeInTheDocument();
  });

  it("Respostas: cada lote é de um ativo, então dois ativos respondidos fora do período já dão o Ordenar por", async () => {
    setAssistantsAccess(true);
    const fort = { market: "b3", symbol: "FORT3", assetClass: "br_stocks", followed: true, held: false, assetId: null } as const;
    const hold = { market: "b3", symbol: "HOLD4", assetClass: "br_stocks", followed: true, held: false, assetId: null } as const;
    simulateMcpAnswers(fort, [{ questionId: "q-s1", answer: true }], "Claude", new Date(Date.now() - 3600_000).toISOString());
    simulateMcpAnswers(hold, [{ questionId: "q-s1", answer: true }], "Claude", new Date(Date.now() - 20 * 24 * 3600_000).toISOString());
    await openActivity();
    const panel = await screen.findByRole("region", { name: /^1 resposta via MCP nos últimos 7 dias/ });
    expect(within(panel).getAllByRole("link", { name: /^(FORT3|HOLD4)$/ })).toHaveLength(1);
    expect(within(panel).getByRole("combobox", { name: "Ordenar por" })).toBeInTheDocument();
  });

  it("no teto, o subtítulo diz quais entraram: os 200 mais antigos de 201", async () => {
    setAssistantsAccess(true);
    setAssistantsNow(() => NOW);
    setAssistantAccesses(Array.from({ length: 201 }, (_, n) => access({ at: hoursAgo(n / 10), tool: "get_portfolio" })));
    const { user } = await openActivity();
    await user.click(await screen.findByRole("button", { name: /^Todos os acessos/ }));
    const panel = await screen.findByRole("region", { name: "201 acessos de assistentes nos últimos 7 dias" });
    expect(await within(panel).findByText(/^Os 200 acessos mais recentes do período\./)).toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: "Sentido: Mais recente primeiro" }));
    expect(await within(panel).findByText(/^Os 200 acessos mais antigos do período\./)).toBeInTheDocument();
    // O mais antigo de todos (o 201º) entrou: a ordem vale antes do corte.
    const table = within(panel).getByRole("table", { name: /^Todos os acessos de assistentes/ });
    expect(within(table).getAllByRole("row")).toHaveLength(201);
  });

  it("Respostas ordena os lotes por quantas respostas; as mudanças de cada lote ficam na ordem dele", async () => {
    setAssistantsAccess(true);
    const fort = { market: "b3", symbol: "FORT3", assetClass: "br_stocks", followed: true, held: false, assetId: null } as const;
    const hold = { market: "b3", symbol: "HOLD4", assetClass: "br_stocks", followed: true, held: false, assetId: null } as const;
    simulateMcpAnswers(fort, [{ questionId: "q-s1", answer: true }], "Claude", new Date(Date.now() - 3600_000).toISOString());
    simulateMcpAnswers(
      hold,
      ["q-s1", "q-s2", "q-s3"].map((questionId) => ({ questionId, answer: true })),
      "ChatGPT",
      new Date(Date.now() - 7200_000).toISOString(),
    );
    const { user } = await openActivity();
    const panel = await screen.findByRole("region", { name: /respostas via MCP nos últimos 7 dias/ });
    const lots = () => within(panel).getAllByRole("link", { name: /^(FORT3|HOLD4)$/ }).map((link) => link.textContent);
    expect(lots()).toEqual(["FORT3", "HOLD4"]);
    expect(within(panel).getByText(/^2 lotes, do mais novo para o mais velho\./)).toBeInTheDocument();
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "Respostas");
    await waitFor(() => expect(lots()).toEqual(["HOLD4", "FORT3"]));
    expect(within(panel).getByText(/^2 lotes, do maior para o menor\./)).toBeInTheDocument();
    expect(localStorage.getItem("prumo.sort.v1.assistentes.respostas")).toBe('{"by":"count","dir":"desc"}');
  });

  it("Mudanças pelo tipo: a entrada na carteira primeiro, depois seguir, deixar de seguir e o teto", async () => {
    setAssistantsAccess(true);
    setAssistantsNow(() => NOW);
    setAssistantChanges(demoChanges(hoursAgo));
    const { user } = await openActivity();
    await user.click(await screen.findByRole("button", { name: /^Mudanças · \d+$/ }));
    const panel = await screen.findByRole("region", { name: /mudanças via MCP/ });
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "O que mudou");
    expect(await within(panel).findByRole("button", { name: "Sentido: Pelo tipo de mudança" })).toBeInTheDocument();
    await waitFor(() => expect(within(panel).getByText(/mudanças, pelo tipo de mudança\./)).toBeInTheDocument());
    const list = within(panel).getByRole("list", { name: "Mudanças dos assistentes" });
    const phrases = within(list)
      .getAllByRole("listitem")
      .map((item) => item.querySelector(".answer-history__changes")?.textContent ?? "");
    const firstCeiling = phrases.findIndex((text) => /teto/i.test(text));
    const lastAdd = phrases.findLastIndex((text) => /carteira/i.test(text) && !/teto/i.test(text));
    expect(lastAdd).toBeLessThan(firstCeiling);
  });

  it("o servidor falha ao ordenar: a lista fica, o controle volta, nada é lembrado; Tentar de novo aplica", async () => {
    setAssistantsAccess(true);
    setAssistantsNow(() => NOW);
    setAssistantAccesses([
      access({ at: hoursAgo(1), client_name: "Claude" }),
      access({ at: hoursAgo(2), client_name: "ChatGPT" }),
    ]);
    const { user } = await openActivity();
    await user.click(await screen.findByRole("button", { name: /^Todos os acessos/ }));
    const panel = await screen.findByRole("region", { name: "2 acessos de assistentes nos últimos 7 dias" });
    const table = await within(panel).findByRole("table", { name: /^Todos os acessos de assistentes/ });
    const clients = () => within(table).getAllByRole("rowheader").map((cell) => cell.textContent);
    expect(clients()).toEqual(["Claude", "ChatGPT"]);
    failActivitySort(true);
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "Assistente");
    expect(await within(panel).findByText("Não deu para ordenar agora.")).toBeInTheDocument();
    expect(clients()).toEqual(["Claude", "ChatGPT"]);
    expect(within(panel).getByRole("combobox", { name: "Ordenar por" })).toHaveValue("at");
    expect(localStorage.getItem("prumo.sort.v1.assistentes.acessos")).toBeNull();
    expect(within(panel).queryByRole("alert")).not.toBeInTheDocument();
    failActivitySort(false);
    await user.click(within(panel).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(clients()).toEqual(["ChatGPT", "Claude"]));
    expect(localStorage.getItem("prumo.sort.v1.assistentes.acessos")).toBe('{"by":"client","dir":"asc"}');
  });
});

describe("Ordenar: o contrato da atividade no banco falso", () => {
  it("chave de outra visão, sentido desconhecido ou sentido sem chave dão 422", async () => {
    const status = async (query: string) => (await fetch(`/api/v1/assistants/activity?period=7d&${query}`)).status;
    expect(await status("view=changes&sort=outcome")).toBe(422);
    expect(await status("view=access&sort=outcome&direction=up")).toBe(422);
    expect(await status("view=access&direction=asc")).toBe(422);
    expect(await status("view=access&sort=outcome")).toBe(200);
  });
});
