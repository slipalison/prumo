import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { renderApp, renderWithProviders } from "../../test/render";
import { server } from "../../test/server";
import { AGENDA_VIEW_KEY } from "../agenda/AgendaScreen";
import { NewsSection } from "./NewsSection";

beforeEach(() => {
  window.localStorage.removeItem(VIEW_CHOICE_PREFIX + AGENDA_VIEW_KEY);
});

describe("Notícias na Agenda", () => {
  it("é mais uma visão do seletor, com a conclusão no título e as manchetes como links externos", async () => {
    const { user } = renderApp("agenda");
    await screen.findByRole("heading", { name: "Agenda da carteira" });
    await user.click(screen.getByRole("button", { name: "Notícias" }));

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
    // A Agenda de eventos sai de cena: o filtro de tipos não está mais lá.
    expect(screen.queryByRole("group", { name: "Tipos de evento" })).not.toBeInTheDocument();
    // A escolha é lembrada.
    expect(window.localStorage.getItem(VIEW_CHOICE_PREFIX + AGENDA_VIEW_KEY)).toBe("news");
  });

  it("filtra por ativo e muda a conclusão", async () => {
    const { user } = renderApp("agenda");
    await screen.findByRole("heading", { name: "Agenda da carteira" });
    await user.click(screen.getByRole("button", { name: "Notícias" }));
    await screen.findByRole("region", { name: /5 notícias dos seus ativos/ });

    await user.selectOptions(screen.getByLabelText("Ativo"), "ITSA4");
    expect(await screen.findByRole("region", { name: "1 notícia de ITSA4 nos últimos 30 dias" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Itaúsa \(ITSA4\) divulga resultado/ })).toBeInTheDocument();
  });

  it("sem notícia guardada, diz como a fonte funciona", async () => {
    server.use(http.get("/api/v1/news", () => HttpResponse.json({ days: 30, updated: null, items: [] })));
    const { user } = renderApp("agenda");
    await screen.findByRole("heading", { name: "Agenda da carteira" });
    await user.click(screen.getByRole("button", { name: "Notícias" }));
    expect(await screen.findByRole("region", { name: "Nenhuma notícia dos seus ativos nos últimos 30 dias" })).toBeInTheDocument();
    expect(screen.getByText(/conferida a cada 6 horas/)).toBeInTheDocument();
  });

  it("erro do servidor mostra o motivo e deixa tentar de novo", async () => {
    server.use(http.get("/api/v1/news", () => HttpResponse.json({ code: "x", title: "x", detail: "falhou" }, { status: 500 })));
    const { user } = renderApp("agenda");
    await screen.findByRole("heading", { name: "Agenda da carteira" });
    await user.click(screen.getByRole("button", { name: "Notícias" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Não consegui carregar as notícias");
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("com o olho fechado, a manchete segue legível: é texto da fonte, não valor da pessoa", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { user } = renderApp("agenda");
    await screen.findByRole("heading", { name: "Agenda da carteira" });
    await user.click(screen.getByRole("button", { name: "Notícias" }));
    const panel = await screen.findByRole("region", { name: /5 notícias dos seus ativos/ });
    expect(within(panel).getByRole("link", { name: /KNRI11 anuncia o rendimento/ })).toBeInTheDocument();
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
          items: Array.from({ length: 9 }, (_, i) => ({
            published_at: `2026-11-${String(20 + i).padStart(2, "0")}T12:00:00Z`,
            title: `Manchete ${i + 1}`,
            outlet: null,
            url: `https://noticias.example/${i}`,
            symbols: ["MXRF11"],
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
    server.use(http.get("/api/v1/news", () => HttpResponse.json({ days: 30, updated: null, items: [] })));
    renderWithProviders(<NewsSection symbol="WEGE3" />);
    expect(await screen.findByText("Nenhuma notícia de WEGE3 nos últimos 30 dias")).toBeInTheDocument();
  });
});
