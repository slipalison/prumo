import { screen, waitFor, within } from "@testing-library/react";
import { http } from "msw";
import { describe, expect, it } from "vitest";
import type { NewsItem } from "../../api/newsTypes";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { newsHandler } from "../../test/newsHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { AGENDA_VIEW_KEY } from "../agenda/AgendaScreen";
import { newsSubtitle } from "./newsSort";

/*
 * Agenda › Notícias: o servidor junta a mesma notícia, ordena e só então
 * corta nas 100. O título (a conclusão) conta a janela inteira e não muda com
 * a ordem; o subtítulo diz o recorte.
 */

const HOUR_MS = 3_600_000;

const headline = (hoursAgo: number, title: string, outlet: string | null, symbols: string[], slug: string): NewsItem => ({
  published_at: new Date(Date.now() - hoursAgo * HOUR_MS).toISOString(),
  title,
  outlet,
  url: `https://noticias.example/materia/${slug}`,
  symbols,
});

/** 120 manchetes FICTÍCIAS: as 100 mais novas começam por "Zeta", as 20 mais velhas por "Alfa". */
function manyHeadlines(): NewsItem[] {
  return Array.from({ length: 120 }, (_, i) =>
    headline(i + 1, `${i < 100 ? "Zeta" : "Alfa"} manchete ${i}`, `Veículo ${i % 3}`, [i % 3 === 0 ? "ITSA4" : "KNRI11"], `m-${i}`),
  );
}

async function openNews() {
  window.localStorage.removeItem(VIEW_CHOICE_PREFIX + AGENDA_VIEW_KEY);
  const rendered = renderApp("agenda");
  await screen.findByRole("heading", { name: "O que vem para os seus ativos?" });
  const pages = screen.getByRole("navigation", { name: "Páginas de Agenda" });
  await rendered.user.click(within(pages).getByRole("link", { name: "Notícias dos seus ativos" }));
  await screen.findByRole("heading", { level: 1, name: "O que saiu sobre os seus ativos?" });
  return rendered;
}

const titles = (panel: HTMLElement) => within(panel).getAllByRole("listitem").map((li) => li.querySelector(".news-item__title")?.firstChild?.textContent);

describe("Notícias: o subtítulo do recorte", () => {
  it("cortada, inteira e com o filtro de um ativo", () => {
    expect(newsSubtitle({ by: "published_at", dir: "desc" }, 100, 240, null)).toBe("As 100 mais novas das 240 manchetes");
    expect(newsSubtitle({ by: "published_at", dir: "asc" }, 100, 240, null)).toBe("As 100 mais velhas das 240 manchetes");
    expect(newsSubtitle({ by: "title", dir: "asc" }, 100, 240, null)).toBe("As 100 primeiras pelo título, de A a Z, das 240");
    expect(newsSubtitle({ by: "outlet", dir: "desc" }, 100, 240, null)).toBe("As 100 primeiras pelo veículo, de Z a A, das 240");
    expect(newsSubtitle({ by: "published_at", dir: "desc" }, 100, 130, "VALE3")).toBe("As 100 mais novas manchetes de VALE3");
    expect(newsSubtitle({ by: "published_at", dir: "desc" }, 5, 5, null)).toBe("5 manchetes, da mais nova para a mais velha");
    expect(newsSubtitle({ by: "published_at", dir: "asc" }, 1, 1, "ITSA4")).toBe("1 manchete de ITSA4, da mais velha para a mais nova");
    expect(newsSubtitle({ by: "title", dir: "desc" }, 3, 3, null)).toBe("3 manchetes, pelo título, de Z a A");
    expect(newsSubtitle({ by: "published_at", dir: "desc" }, 0, 0, null)).toBeUndefined();
  });
});

describe("Agenda › Notícias: ordem no servidor, antes do corte", () => {
  it("por Título muda quais 100 aparecem, e o título do painel continua o da janela inteira", async () => {
    const asked: URL[] = [];
    server.use(
      http.get("/api/v1/news", ({ request }) => {
        asked.push(new URL(request.url));
      }),
      newsHandler(manyHeadlines),
    );
    const { user } = await openNews();
    const name = "120 notícias dos seus ativos nos últimos 30 dias; KNRI11 aparece mais (80)";
    const panel = await screen.findByRole("region", { name });
    await waitFor(() => expect(within(panel).getAllByRole("listitem")).toHaveLength(100));
    expect(asked.at(-1)?.search).toBe("?sort=published_at&direction=desc");
    expect(panel).toHaveAccessibleDescription("As 100 mais novas das 120 manchetes");
    expect(titles(panel)[0]).toBe("Zeta manchete 0");
    expect(within(panel).queryByText(/Alfa manchete/)).not.toBeInTheDocument();

    const pick = within(panel).getByRole("combobox", { name: "Ordenar por" });
    expect(within(pick).getAllByRole("option").map((o) => o.textContent)).toEqual(["Quando (padrão)", "Título", "Veículo"]);
    await user.selectOptions(pick, "Título");
    await waitFor(() => expect(titles(panel)[0]).toBe("Alfa manchete 100"));
    expect(asked.at(-1)?.search).toBe("?sort=title&direction=asc");
    // Os números em ordem natural: 100 antes de 101, e 119 antes das "Zeta".
    expect(titles(panel).slice(0, 3)).toEqual(["Alfa manchete 100", "Alfa manchete 101", "Alfa manchete 102"]);
    expect(titles(panel)[20]).toBe("Zeta manchete 0");
    expect(panel).toHaveAccessibleName(name);
    expect(panel).toHaveAccessibleDescription("As 100 primeiras pelo título, de A a Z, das 120");
    expect(window.localStorage.getItem("prumo.sort.v1.agenda.noticias")).toBe('{"by":"title","dir":"asc"}');

    // O filtro de um ativo mantém a ordem e pede de novo.
    await user.selectOptions(within(panel).getByLabelText("Ativo"), "ITSA4");
    const itsa = await screen.findByRole("region", { name: "40 notícias de ITSA4 nos últimos 30 dias" });
    expect(itsa).toHaveAccessibleDescription("40 manchetes de ITSA4, pelo título, de A a Z");
    expect(asked.at(-1)?.search).toBe("?symbol=ITSA4&sort=title&direction=asc");
    expect(within(itsa).getByRole("combobox", { name: "Ordenar por" })).toHaveValue("title");
  });

  it("Veículo sem nome fica no fim, nos dois sentidos", async () => {
    server.use(
      newsHandler(() => [
        headline(1, "Primeira", "Beta", ["KNRI11"], "a"),
        headline(2, "Segunda", null, ["KNRI11"], "b"),
        headline(3, "Terceira", "Alfa", ["ITSA4"], "c"),
      ]),
    );
    const { user } = await openNews();
    const panel = await screen.findByRole("region", { name: /^3 notícias dos seus ativos/ });
    await waitFor(() => expect(titles(panel)).toEqual(["Primeira", "Segunda", "Terceira"]));
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "Veículo");
    await waitFor(() => expect(titles(panel)).toEqual(["Terceira", "Primeira", "Segunda"]));
    await user.click(within(panel).getByRole("button", { name: "Sentido: De A a Z" }));
    await waitFor(() => expect(titles(panel)).toEqual(["Primeira", "Terceira", "Segunda"]));
    expect(panel).toHaveAccessibleDescription("3 manchetes, pelo veículo, de Z a A");
  });
});
