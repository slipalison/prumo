import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { followSymbols } from "../../test/marketHandlers";
import { newsHandler, newsResponse } from "../../test/newsHandlers";
import { renderApp, renderWithProviders } from "../../test/render";
import { server } from "../../test/server";
import { AGENDA_VIEW_KEY } from "../agenda/AgendaScreen";
import { defaultChecklists, defaultGoals, toPortfolio } from "../../test/fixtures";
import { NewsPanel } from "./NewsPanel";
import { NewsSection } from "./NewsSection";

beforeEach(() => {
  window.localStorage.removeItem(VIEW_CHOICE_PREFIX + AGENDA_VIEW_KEY);
});

/** Agenda › Notícias, pela subnavegação da Agenda. */
async function openNews() {
  const rendered = renderApp("agenda");
  await screen.findByRole("heading", { name: "O que vem para os seus ativos?" });
  const pages = screen.getByRole("navigation", { name: "Páginas de Agenda" });
  await rendered.user.click(within(pages).getByRole("link", { name: "Notícias" }));
  await screen.findByRole("heading", { level: 1, name: "O que saiu nas notícias?" });
  return rendered;
}

describe("Agenda › Notícias", () => {
  it("é uma página da Agenda, com nome na subnavegação, a conclusão no título e as manchetes como links externos", async () => {
    await openNews();
    expect(window.location.hash).toBe("#/agenda/noticias");
    expect(document.title).toBe("Notícias · Agenda · Prumo");

    // A conclusão: quantas, e qual ativo aparece mais (destaque neutro).
    const panel = await screen.findByRole("region", {
      name: "5 notícias dos seus ativos nos últimos 30 dias; KNRI11 aparece mais (3)",
    });
    const link = within(panel).getByRole("link", { name: /KNRI11 anuncia o rendimento de dezembro/ });
    expect(link).toHaveAttribute("href", "https://noticias.example/materia/knri-rendimento");
    expect(link).toHaveAttribute("target", "_blank");
    expect(link.getAttribute("rel")).toBe("noopener noreferrer");
    expect(within(panel).getAllByRole("listitem")).toHaveLength(5);
    // Só título, veículo, data e tickers: o veículo aparece.
    expect(within(panel).getAllByText("Veículo Alfa")).toHaveLength(2);
    // A agenda de eventos fica na outra página: nem o filtro de tipos nem o seletor de visão estão aqui.
    expect(screen.queryByRole("group", { name: "Tipo de evento" })).not.toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Como ver a agenda" })).not.toBeInTheDocument();
  });

  it("a Agenda não tem mais a visão Notícias no seletor; a escolha antiga lembrada abre na linha do tempo", async () => {
    window.localStorage.setItem(VIEW_CHOICE_PREFIX + AGENDA_VIEW_KEY, "news");
    renderApp("agenda");
    await screen.findByRole("heading", { name: "O que vem para os seus ativos?" });
    const views = screen.getByRole("group", { name: "Como ver a agenda" });
    expect(within(views).getAllByRole("button").map((b) => b.textContent)).toEqual(["Linha do tempo", "Calendário"]);
    expect(within(views).getByRole("button", { name: "Linha do tempo" })).toHaveAttribute("aria-pressed", "true");
  });

  it("filtra por ativo e muda a conclusão", async () => {
    const { user } = await openNews();
    await screen.findByRole("region", { name: /5 notícias dos seus ativos/ });

    await user.selectOptions(screen.getByLabelText("Ativo"), "ITSA4");
    expect(await screen.findByRole("region", { name: "1 notícia de ITSA4 nos últimos 30 dias" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Itaúsa \(ITSA4\) divulga resultado/ })).toBeInTheDocument();
  });

  it("sem notícia guardada, diz como a fonte funciona", async () => {
    server.use(http.get("/api/v1/news", () => HttpResponse.json({ days: 30, updated: "2026-11-27T09:00:00Z", items: [], total: 0, by_symbol: [], uncovered: [] })));
    await openNews();
    expect(await screen.findByRole("region", { name: "Nenhuma notícia dos seus ativos nos últimos 30 dias" })).toBeInTheDocument();
    expect(screen.getByText(/conferida a cada 6 horas/)).toBeInTheDocument();
  });

  it("sem ativo da B3 na carteira, diz onde cadastrar", async () => {
    server.use(http.get("/api/v1/news", () => HttpResponse.json({ days: 30, updated: "2026-11-27T09:00:00Z", items: [], total: 0, by_symbol: [], uncovered: [] })));
    renderWithProviders(<NewsPanel portfolio={toPortfolio([], defaultGoals(), defaultChecklists())} />);
    expect(await screen.findByText(/Você ainda não tem ativos da B3 na carteira/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Carteira" })).toHaveAttribute("href", "#/carteira");
  });

  it("erro do servidor mostra o motivo e deixa tentar de novo", async () => {
    server.use(http.get("/api/v1/news", () => HttpResponse.json({ code: "x", title: "x", detail: "falhou" }, { status: 500 })));
    await openNews();
    expect(await screen.findByRole("alert")).toHaveTextContent("Não consegui carregar as notícias");
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("com o olho fechado, a manchete segue legível: é texto da fonte, não valor da pessoa", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    await openNews();
    const panel = await screen.findByRole("region", { name: /5 notícias dos seus ativos/ });
    expect(within(panel).getByRole("link", { name: /KNRI11 anuncia o rendimento/ })).toBeInTheDocument();
  });
});

/** Agenda › Notícias pelo endereço. */
async function openList(address = "agenda/noticias") {
  const rendered = renderApp(address);
  const lists = await screen.findByRole("group", { name: "De quem são as notícias" });
  return { ...rendered, lists };
}

describe("Agenda › Notícias: as três listas", () => {
  it("tem as três, com os nomes da pessoa, abre nas posições e lembra a última escolhida", async () => {
    const { user, lists, unmount } = await openList();
    expect(within(lists).getAllByRole("button").map((b) => b.textContent)).toEqual(["Minhas posições", "Títulos que sigo", "Mercado em geral"]);
    expect(within(lists).getByRole("button", { name: "Minhas posições" })).toHaveAttribute("aria-pressed", "true");

    await user.click(within(lists).getByRole("button", { name: "Mercado em geral" }));
    const market = await screen.findByRole("region", { name: "3 notícias do mercado nos últimos 30 dias" });
    expect(within(market).getByRole("link", { name: /Bolsa fecha em alta/ })).toBeInTheDocument();
    // O papel citado leva à página dele, e no mercado não há filtro por ativo.
    expect(within(market).getByRole("link", { name: "GAMA11" })).toHaveAttribute("href", "#/mercado/ativo/GAMA11");
    expect(screen.queryByLabelText("Ativo")).not.toBeInTheDocument();
    expect(window.location.hash).toBe("#/agenda/noticias?lista=mercado");

    unmount();
    const again = await openList();
    expect(within(again.lists).getByRole("button", { name: "Mercado em geral" })).toHaveAttribute("aria-pressed", "true");
  });

  it("o endereço abre na lista pedida, e o filtro por ativo vai sem a lista", async () => {
    followSymbols(["FORT3", "NOVA3"]);
    const asked: string[] = [];
    server.use(
      http.get("/api/v1/news", ({ request }) => {
        asked.push(new URL(request.url).search);
      }),
    );
    const { user } = await openList("agenda/noticias?lista=seguidos");
    await screen.findByRole("region", { name: "2 notícias do que você segue nos últimos 30 dias" });
    expect(asked).toEqual(["?list=follows&sort=published_at&direction=desc"]);
    const filter = await screen.findByLabelText("Ativo");
    expect(within(filter).getAllByRole("option").map((o) => o.textContent)).toEqual(["Todos", "FORT3", "NOVA3"]);
    await user.selectOptions(filter, "FORT3");
    expect(await screen.findByRole("region", { name: "1 notícia de FORT3 nos últimos 30 dias" })).toBeInTheDocument();
    expect(asked.at(-1)).toBe("?symbol=FORT3&sort=published_at&direction=desc");
  });

  it("sem seguir nada, diz como começar", async () => {
    server.use(newsHandler(undefined, { follows: () => [] }));
    await openList("agenda/noticias?lista=seguidos");
    expect(await screen.findByText(/Você não segue nenhum papel fora da sua carteira/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir o Rastreador" })).toHaveAttribute("href", "#/mercado/rastreador");
  });

  it("os papéis sem fonte aparecem pelo nome no fim da lista", async () => {
    server.use(newsHandler(undefined, {}, ["XYZ", "ABC"]));
    await openList();
    expect(await screen.findByText("Sem fonte de notícia para XYZ e ABC: são papéis de fora da B3.")).toBeInTheDocument();
  });

  it("na primeira busca, diz que as notícias estão a caminho, e não que não há", async () => {
    server.use(http.get("/api/v1/news", () => HttpResponse.json({ ...newsResponse([]), updated: null })));
    await openList();
    expect(await screen.findByRole("region", { name: "Buscando as notícias" })).toHaveTextContent("Elas aparecem aqui em alguns minutos.");
  });
});

describe("NewsSection (a seção da folha do ativo)", () => {
  it("recebe só o ticker e lista as manchetes dele", async () => {
    renderWithProviders(<NewsSection symbol="KNRI11" />);
    expect(await screen.findByText("3 notícias de KNRI11 nos últimos 30 dias")).toBeInTheDocument();
    const links = screen.getAllByRole("link");
    expect(links).toHaveLength(3);
    for (const link of links) {
      expect(link).toHaveAttribute("rel", "noopener noreferrer");
      expect(link).toHaveAttribute("target", "_blank");
    }
    // Na folha de um ticker, o ticker não se repete em cada linha.
    expect(screen.queryByText("HGLG11")).not.toBeInTheDocument();
  });

  it("mostra só as seis mais novas", async () => {
    server.use(
      http.get("/api/v1/news", () =>
        HttpResponse.json({
          days: 30,
          updated: null,
          total: 9,
          by_symbol: [],
          uncovered: [],
          items: Array.from({ length: 9 }, (_, i) => ({
            published_at: `2026-11-${String(20 + i).padStart(2, "0")}T12:00:00Z`,
            title: `Manchete ${i + 1}`,
            outlet: null,
            url: `https://noticias.example/${i}`,
            symbols: ["MXRF11"],
            cover: null,
          })),
        }),
      ),
    );
    renderWithProviders(<NewsSection symbol="MXRF11" />);
    expect(await screen.findByText("9 notícias de MXRF11 nos últimos 30 dias")).toBeInTheDocument();
    expect(screen.getAllByRole("link")).toHaveLength(6);
  });

  it("falha na fonte não vira erro da folha", async () => {
    server.use(http.get("/api/v1/news", () => HttpResponse.json({ code: "x", title: "x", detail: "falhou" }, { status: 500 })));
    renderWithProviders(<NewsSection symbol="KNRI11" />);
    await waitFor(() => expect(screen.getByText("Não consegui carregar as notícias agora.")).toBeInTheDocument());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("ticker sem notícia diz que não há", async () => {
    server.use(http.get("/api/v1/news", () => HttpResponse.json({ days: 30, updated: "2026-11-27T09:00:00Z", items: [], total: 0, by_symbol: [], uncovered: [] })));
    renderWithProviders(<NewsSection symbol="WEGE3" />);
    expect(await screen.findByText("Nenhuma notícia de WEGE3 nos últimos 30 dias")).toBeInTheDocument();
  });
});
