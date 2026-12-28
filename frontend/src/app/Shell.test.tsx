import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakePageScroll, type PageScroll } from "../test/pageScroll";
import { renderApp } from "../test/render";
import { server } from "../test/server";

describe("Shell", () => {
  it("abre a tela do endereço com a pergunta principal e a navegação", async () => {
    renderApp();
    expect(await screen.findByRole("heading", { name: "Quanto você vai aportar?" })).toBeInTheDocument();
    const nav = screen.getByRole("navigation", { name: "Principal" });
    expect(within(nav).getByRole("link", { name: "Aportar" })).toHaveAttribute("aria-current", "page");
    expect(document.title).toBe("Aportar · Prumo");
    expect(await within(nav).findByText("pessoa@exemplo.com")).toBeInTheDocument();
    expect(within(nav).getByText("v0.1.0")).toBeInTheDocument();
  });

  it("troca de tela pelo hash", async () => {
    const { user } = renderApp();
    await screen.findByRole("heading", { name: "Quanto você vai aportar?" });
    await user.click(screen.getByRole("link", { name: "Ajustes" }));
    expect(await screen.findByRole("heading", { name: "Quanto você quer em cada classe?" })).toBeInTheDocument();
    expect(document.title).toBe("Metas por classe · Ajustes · Prumo");
    await user.click(screen.getByRole("link", { name: "Critérios" }));
    expect(await screen.findByRole("heading", { name: "As perguntas que dão a nota" })).toBeInTheDocument();
    await user.click(screen.getByRole("link", { name: "Carteira" }));
    expect(await screen.findByRole("heading", { name: "A carteira está na meta?" })).toBeInTheDocument();
  });

  it("mostra o esqueleto e depois o erro com tentar de novo", async () => {
    let fail = true;
    server.use(
      http.get("/api/v1/portfolio", () =>
        fail
          ? HttpResponse.json({ code: "internal", title: "x", status: 500 }, { status: 500, headers: { "Content-Type": "application/problem+json" } })
          : undefined,
      ),
    );
    const { user } = renderApp();
    expect(screen.getByRole("status", { name: "Carregando" })).toBeInTheDocument();
    const alert = await screen.findByRole("alert", {}, { timeout: 4000 });
    expect(within(alert).getByText(/Algo deu errado do nosso lado/)).toBeInTheDocument();
    fail = false;
    await user.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { name: "Quanto você vai aportar?" })).toBeInTheDocument();
  });

  it("o atalho de pular leva o foco ao conteúdo", async () => {
    const { user } = renderApp();
    await screen.findByRole("heading", { name: "Quanto você vai aportar?" });
    await user.click(screen.getByRole("button", { name: "Pular para o conteúdo" }));
    await waitFor(() => expect(document.activeElement?.tagName).toBe("MAIN"));
  });

  it("cada troca de tela volta ao topo, sem rolagem animada", async () => {
    const scrollTo = vi.spyOn(window, "scrollTo").mockImplementation(() => undefined);
    const { user } = renderApp();
    await screen.findByRole("heading", { name: "Quanto você vai aportar?" });
    expect(scrollTo).not.toHaveBeenCalled();
    await user.click(screen.getByRole("link", { name: "Carteira" }));
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    await waitFor(() => expect(scrollTo).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "instant" }));
    scrollTo.mockRestore();
  });

  describe("a página do ativo e a volta", () => {
    const portfolioTitle = () => screen.findByRole("heading", { name: "A carteira está na meta?" });
    let page: PageScroll;

    beforeEach(() => {
      page = fakePageScroll(3000);
    });
    afterEach(() => page.restore());

    /** Da Carteira rolada até KNRI11 para a página dele, e o Voltar do navegador, com a lista ainda a caminho. */
    async function goAndComeBack() {
      const { user } = renderApp("carteira");
      await portfolioTitle();
      page.scrollBy(1500);
      await user.click(await screen.findByRole("link", { name: "Abrir a página de KNRI11" }));
      await screen.findByRole("heading", { level: 1, name: /KNRI11/ });
      expect(window.scrollY).toBe(0);
      page.resize(900);
      window.history.back();
      await portfolioTitle();
      expect(window.scrollY).toBe(0);
    }

    it("o ativo abre do topo; o Voltar devolve a Carteira no ponto em que a pessoa estava, sem animação", async () => {
      await goAndComeBack();
      page.resize(3000);
      expect(window.scrollY).toBe(1500);
      expect(page.asked().every(({ behavior }) => behavior === "instant")).toBe(true);
    });

    it("quem rolou antes de a lista chegar não é puxado", async () => {
      await goAndComeBack();
      page.scrollBy(80, new WheelEvent("wheel", { deltaY: 80 }));
      page.resize(3000);
      expect(window.scrollY).toBe(80);
    });
  });

  it("voltar para Aportar põe o foco no campo de valor", async () => {
    const { user } = renderApp("carteira");
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    await user.click(screen.getByRole("link", { name: "Aportar" }));
    const input = await screen.findByRole("textbox", { name: "Quanto você vai aportar?" });
    await waitFor(() => expect(input).toHaveFocus());
  });
});
