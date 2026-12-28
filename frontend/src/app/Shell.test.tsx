import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { followsView, marketHandlers } from "../test/marketHandlers";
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

  describe("a tela que não sabe desenhar um dado", () => {
    /** Um seguido que chega vazio: a tela deles cai ao desenhar. */
    let asked = 0;
    const oddFollows = () =>
      http.get("/api/v1/market/follows", () => {
        asked += 1;
        return HttpResponse.json({ ...followsView(), follows: [null] });
      });
    const main = () => within(screen.getByRole("main"));
    const warning = () => main().findByRole("alert");
    const retryButton = () => main().findByRole("button", { name: "Tentar de novo" });

    beforeEach(() => {
      // O React escreve no console o erro que a barreira segurou.
      vi.spyOn(console, "error").mockImplementation(() => undefined);
      asked = 0;
      server.use(oddFollows());
    });
    afterEach(() => vi.restoreAllMocks());

    it("a navegação fica de pé, e no lugar do conteúdo ficam o nome, o aviso e o caminho para o Início", async () => {
      const { user } = renderApp("mercado/seguidos");
      expect(await warning()).toHaveTextContent("Não consegui carregar “Seguidos” agora.");
      expect(main().getByRole("heading", { level: 1, name: "Seguidos" })).toBeInTheDocument();
      expect(within(screen.getByRole("navigation", { name: "Principal" })).getByRole("link", { name: "Carteira" })).toBeInTheDocument();
      expect(main().getByRole("link", { name: "Rastreador" })).toBeInTheDocument();
      await user.click(main().getByRole("link", { name: "Ir para o Início" }));
      expect(await screen.findByRole("heading", { level: 1, name: "Como está a carteira hoje?" })).toBeInTheDocument();
    });

    it("trocar de tela limpa o erro, na mesma área também", async () => {
      const { user } = renderApp("mercado/seguidos");
      await warning();
      await user.click(main().getByRole("link", { name: "Comparar ativos" }));
      expect(await main().findByRole("heading", { level: 1, name: /compara/ })).toBeInTheDocument();
      expect(main().queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
    });

    it("Tentar de novo busca o dado outra vez: com o mesmo, o aviso continua; com o certo, a tela volta", async () => {
      const { user } = renderApp("mercado/seguidos");
      await user.click(await retryButton());
      await waitFor(() => expect(asked).toBe(2));
      expect(await warning()).toHaveTextContent("Não consegui carregar “Seguidos” agora.");

      server.use(...marketHandlers);
      await user.click(await retryButton());
      expect(await main().findByRole("heading", { level: 1, name: "Como estão os ativos que você segue?" })).toBeInTheDocument();
      expect(main().queryByRole("alert")).not.toBeInTheDocument();
      expect(document.activeElement?.tagName).toBe("MAIN");
    });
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
