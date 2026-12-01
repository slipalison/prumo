import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { getScope } from "../api/scope";
import { HIDE_VALUES_KEY } from "../lib/privacy";
import { FakeEventSource } from "../test/eventSource";
import type { StoredAsset } from "../test/fixtures";
import { getDb, seedDb } from "../test/handlers";
import { renderScopedApp } from "../test/render";
import {
  firstPortfolio,
  FIRST_PORTFOLIO_ID,
  getScopeState,
  secondPortfolio,
  SECOND_PORTFOLIO_ID,
  useTwoPortfolios,
} from "../test/scope";
import { server } from "../test/server";
import { PORTFOLIO_STORAGE_KEY } from "./portfolioScope";

/** Qualquer R$ seguido de dígito é valor vazando. */
const MONEY = /R\$\s*\d/;

const reserveAsset = (overrides: Partial<StoredAsset>): StoredAsset => ({
  id: "r-cdb",
  asset_class: "fixed_income",
  symbol: null,
  display_name: "CDB Reserva Fictício",
  quantity: 5000,
  quote_price: 1,
  manual_price: 1,
  currency: "BRL",
  score_override: 7,
  answers: {},
  cost_basis: 4800,
  ...overrides,
});

/** "Reserva": um CDB e 6 cotas de KNRI11 (o mesmo FII da carteira 1). */
function seedReserve(): void {
  seedDb(SECOND_PORTFOLIO_ID, {
    assets: [
      reserveAsset({}),
      reserveAsset({
        id: "r-knri",
        asset_class: "br_reits",
        symbol: "KNRI11",
        display_name: "Kinea Renda Imobiliária",
        quantity: 6,
        quote_price: 142,
        manual_price: null,
        score_override: null,
        cost_basis: 810,
      }),
    ],
  });
}

const switcher = () => screen.getByRole("button", { name: /Trocar de carteira/ });

async function choose(user: ReturnType<typeof renderScopedApp>["user"], name: string) {
  await user.click(await screen.findByRole("button", { name: /Trocar de carteira/ }));
  await user.click(screen.getByRole("menuitemradio", { name }));
}

describe("várias carteiras: a escolha da carteira", () => {
  it("com uma carteira só não há seletor, e os pedidos vão com o prefixo dela", async () => {
    renderScopedApp("carteira");
    expect(await screen.findByRole("button", { name: /ITSA4/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Trocar de carteira/ })).not.toBeInTheDocument();
    expect(getScope()).toBe(FIRST_PORTFOLIO_ID);
    await waitFor(() => expect(FakeEventSource.latest().url).toBe(`/api/v1/portfolios/${FIRST_PORTFOLIO_ID}/portfolio/stream`));
  });

  it("trocar de carteira troca os dados sem vazar cache, e a escolha fica guardada", async () => {
    useTwoPortfolios();
    seedReserve();
    const { user } = renderScopedApp("carteira");
    expect(await screen.findByRole("button", { name: /ITSA4/ })).toBeInTheDocument();
    expect(switcher()).toHaveAccessibleName("Carteira: Minha carteira. Trocar de carteira");

    await choose(user, "Reserva");
    expect(await screen.findByRole("button", { name: /CDB Reserva Fictício/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /ITSA4/ })).not.toBeInTheDocument();
    expect(switcher()).toHaveAccessibleName("Carteira: Reserva. Trocar de carteira");
    expect(window.localStorage.getItem(PORTFOLIO_STORAGE_KEY)).toBe(SECOND_PORTFOLIO_ID);

    // De volta: a carteira 1 abre com o cache dela, sem nada da Reserva.
    await choose(user, "Minha carteira");
    expect(await screen.findByRole("button", { name: /ITSA4/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /CDB Reserva Fictício/ })).not.toBeInTheDocument();
    expect(window.localStorage.getItem(PORTFOLIO_STORAGE_KEY)).toBe(FIRST_PORTFOLIO_ID);
  });

  it("o stream fecha e reabre com a carteira nova", async () => {
    useTwoPortfolios();
    seedReserve();
    const { user } = renderScopedApp("carteira");
    await screen.findByRole("button", { name: /ITSA4/ });
    const first = FakeEventSource.latest();
    expect(first.url).toContain(`/portfolios/${FIRST_PORTFOLIO_ID}/`);

    await choose(user, "Reserva");
    await screen.findByRole("button", { name: /CDB Reserva Fictício/ });
    expect(first.closed).toBe(true);
    expect(FakeEventSource.latest().url).toBe(`/api/v1/portfolios/${SECOND_PORTFOLIO_ID}/portfolio/stream`);
  });

  it("abre na carteira guardada; id que não existe, ou arquivada, cai na primeira pela ordem", async () => {
    useTwoPortfolios();
    seedReserve();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, SECOND_PORTFOLIO_ID);
    const view = renderScopedApp("carteira");
    expect(await screen.findByRole("button", { name: /CDB Reserva Fictício/ })).toBeInTheDocument();
    view.unmount();

    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "00000000-0000-4000-8000-000000000000");
    const again = renderScopedApp("carteira");
    expect(await screen.findByRole("button", { name: /ITSA4/ })).toBeInTheDocument();
    again.unmount();

    // A Reserva vem primeiro na ordem e a guardada foi arquivada: abre a Reserva.
    getScopeState().portfolios = [
      { ...firstPortfolio(), position: 2 },
      secondPortfolio("Reserva", { position: 1 }),
      { ...secondPortfolio("Antiga"), id: "33333333-3333-4333-8333-333333333333", position: 3, archived: true },
    ];
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "33333333-3333-4333-8333-333333333333");
    const { user } = renderScopedApp("carteira");
    expect(await screen.findByRole("button", { name: /CDB Reserva Fictício/ })).toBeInTheDocument();
    await user.click(switcher());
    const items = screen.getAllByRole("menuitemradio").map((item) => item.textContent);
    expect(items).toEqual(["Reserva", "Minha carteira", "Todas"]);
  });

  it("\"Todas\" guardada com uma carteira só abre a carteira (sem seletor, não haveria saída)", async () => {
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    renderScopedApp("carteira");
    expect(await screen.findByRole("button", { name: /Adicionar ativo/ })).toBeInTheDocument();
    expect(getScope()).toBe(FIRST_PORTFOLIO_ID);
  });

  it("o menu anda pelo teclado, fecha com Esc e leva a Gerenciar carteiras", async () => {
    useTwoPortfolios();
    const { user } = renderScopedApp("carteira");
    await screen.findByRole("button", { name: /ITSA4/ });
    switcher().focus();
    await user.keyboard("{ArrowDown}");
    const menu = screen.getByRole("menu", { name: "Carteiras" });
    expect(within(menu).getByRole("menuitemradio", { name: "Minha carteira" })).toHaveFocus();
    expect(within(menu).getByRole("menuitemradio", { name: "Minha carteira" })).toHaveAttribute("aria-checked", "true");
    await user.keyboard("{ArrowDown}");
    expect(within(menu).getByRole("menuitemradio", { name: "Reserva" })).toHaveFocus();
    await user.keyboard("{End}");
    expect(within(menu).getByRole("menuitem", { name: "Gerenciar carteiras…" })).toHaveFocus();
    await user.keyboard("{ArrowDown}");
    expect(within(menu).getByRole("menuitemradio", { name: "Minha carteira" })).toHaveFocus();
    await user.keyboard("{ArrowUp}");
    expect(within(menu).getByRole("menuitem", { name: "Gerenciar carteiras…" })).toHaveFocus();
    await user.keyboard("{Home}");
    expect(within(menu).getByRole("menuitemradio", { name: "Minha carteira" })).toHaveFocus();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
    expect(switcher()).toHaveFocus();

    // Escolher a carteira de agora só fecha; Tab também fecha.
    await user.click(switcher());
    await user.click(screen.getByRole("menuitemradio", { name: "Minha carteira" }));
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
    await user.click(switcher());
    await user.keyboard("{Tab}");
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());

    // Tocar fora fecha.
    await user.click(switcher());
    fireEvent.pointerDown(document.body);
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());

    await user.click(switcher());
    await user.click(screen.getByRole("menuitem", { name: "Gerenciar carteiras…" }));
    expect(window.location.hash).toBe("#/carteira/gerenciar");
    expect(await screen.findByRole("heading", { name: "Gerenciar carteiras", level: 1 })).toBeInTheDocument();
  });

  it("servidor de antes das carteiras: sem prefixo e sem seletor", async () => {
    server.use(http.get("/api/v1/portfolios", () => HttpResponse.json({ code: "not_found" }, { status: 404 })));
    renderScopedApp("carteira");
    expect(await screen.findByRole("button", { name: /ITSA4/ })).toBeInTheDocument();
    expect(getScope()).toBeNull();
    expect(FakeEventSource.latest().url).toBe("/api/v1/portfolio/stream");
    expect(screen.queryByRole("button", { name: /Trocar de carteira/ })).not.toBeInTheDocument();
  });

  it("lista que falha mostra o erro e tenta de novo", async () => {
    let fail = true;
    server.use(
      http.get("/api/v1/portfolios", () =>
        fail ? HttpResponse.json({ code: "internal" }, { status: 500 }) : HttpResponse.json({ portfolios: [firstPortfolio()] }),
      ),
    );
    const { user } = renderScopedApp("carteira");
    expect(await screen.findByRole("alert")).toHaveTextContent("Não consegui carregar sua carteira");
    fail = false;
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("button", { name: /ITSA4/ })).toBeInTheDocument();
  });
});

describe("várias carteiras: \"Todas\"", () => {
  it("a Carteira junta as posições, mostra a quebra por carteira e some com a escrita", async () => {
    useTwoPortfolios();
    seedReserve();
    const { user } = renderScopedApp("carteira");
    await screen.findByRole("button", { name: /ITSA4/ });
    await choose(user, "Todas");

    expect(await screen.findByRole("heading", { name: "Como está a soma das carteiras?" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Adicionar ativo/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Adicionar$/ })).not.toBeInTheDocument();
    expect(screen.getByRole("note")).toHaveTextContent("Em Todas você vê a soma das 2 carteiras");
    expect(screen.getByText(/1 ativo está em mais de uma/)).toBeInTheDocument();

    const knri = screen.getByRole("button", { name: /KNRI11/ });
    expect(knri).toHaveTextContent("em 2 carteiras");
    await user.click(knri);
    const sheet = await screen.findByRole("dialog", { name: "KNRI11" });
    expect(within(sheet).getByRole("row", { name: /Minha carteira/ })).toHaveTextContent("10");
    expect(within(sheet).getByRole("row", { name: /Reserva/ })).toHaveTextContent("6");
    expect(within(sheet).queryByRole("button", { name: /Salvar|Transferir/ })).not.toBeInTheDocument();

    // "Abrir" leva para a carteira, onde se edita.
    await user.click(within(sheet).getByRole("button", { name: "Abrir Reserva" }));
    expect(await screen.findByRole("button", { name: /CDB Reserva Fictício/ })).toBeInTheDocument();
    expect(switcher()).toHaveAccessibleName("Carteira: Reserva. Trocar de carteira");
  });

  it("Aportar em \"Todas\" pede a carteira", async () => {
    useTwoPortfolios();
    seedReserve();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    const { user } = renderScopedApp("aportar");
    expect(await screen.findByRole("heading", { name: "Aportar em qual carteira?" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Aportar em Reserva" }));
    await waitFor(() => expect(switcher()).toHaveAccessibleName("Carteira: Reserva. Trocar de carteira"));
    expect(screen.queryByRole("heading", { name: "Aportar em qual carteira?" })).not.toBeInTheDocument();
  });

  it("Renda e Ajustes ficam só de leitura, com a frase no lugar dos botões", async () => {
    useTwoPortfolios();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    renderScopedApp("renda");
    expect(await screen.findByRole("heading", { name: "Quanto sua carteira paga?" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Lançar provento/ })).not.toBeInTheDocument();
    expect(screen.getByRole("note")).toHaveTextContent("Para lançar ou apagar um provento, escolha uma");
    // O livro fica aberto também em "Todas", só para ler: sem lixeira.
    expect(await screen.findByRole("region", { name: "Proventos lançados" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Apagar provento/ })).not.toBeInTheDocument();

    act(() => {
      window.location.hash = "#/ajustes/metas";
    });
    expect(await screen.findByRole("region", { name: "Metas por classe" })).toHaveTextContent(
      "Para mudar as metas e o limite por ativo, escolha uma",
    );
    act(() => {
      window.location.hash = "#/ajustes/importar-b3";
    });
    expect(await screen.findByRole("region", { name: "Importar da B3" })).toHaveTextContent("Para importar da B3, escolha uma");
    // A seção da pessoa abre igual.
    act(() => {
      window.location.hash = "#/ajustes/carteiras";
    });
    expect(await screen.findByRole("heading", { name: "Gerenciar carteiras", level: 1 })).toBeInTheDocument();
  });

  it("a Análise em \"Todas\" mostra os fatos e só lê as regras; sem escolher teto", async () => {
    useTwoPortfolios();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    renderScopedApp("analise");
    expect(await screen.findByRole("heading", { name: "A carteira está dentro das suas regras?" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ajustar as regras" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver as regras" })).toHaveAttribute("href", "#/ajustes/analise");
    expect(screen.queryByRole("button", { name: /Escolher o teto/ })).not.toBeInTheDocument();
  });

  it.each([
    "agenda",
    "agenda/noticias",
    "renda/historico",
    "renda/projecao",
    "desempenho",
    "desempenho/risco",
    "analise/resultados",
    "ajustes/objetivos",
    "ajustes/impostos",
    "impostos/declaracao",
    "planejar/juros-compostos",
    "planejar/reserva-de-emergencia",
    "planejar/renda-com-proventos",
    "planejar/numero-magico",
    "carteira/gerenciar",
    "ajustes/criterios",
    "ajustes/analise",
  ])(
    "%s abre em \"Todas\" sem pedir rota que só vale numa carteira",
    async (path) => {
      useTwoPortfolios();
      seedReserve();
      window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
      renderScopedApp(path);
      expect(await screen.findByRole("heading", { level: 1 })).toBeInTheDocument();
      // Espera os pedidos da tela assentarem: o `setup.ts` falha o teste se algum errou o lado.
      await waitFor(() => expect(screen.queryAllByLabelText(/Carregando/)).toHaveLength(0));
    },
  );

  it("em \"Todas\" a distância da meta diz que cada carteira tem as suas", async () => {
    useTwoPortfolios();
    seedReserve();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    renderScopedApp("carteira/composicao");
    expect(await screen.findByText(/Em Todas não há meta: cada carteira tem as suas. Abra uma carteira/)).toBeInTheDocument();
  });

  it("Ajustes › Análise em \"Todas\": regras só para ler, o Bazin segue editável", async () => {
    useTwoPortfolios();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    const { user } = renderScopedApp("ajustes/analise");
    expect(await screen.findByText(/Em Todas, as regras são as da carteira 1, só para ler/)).toBeInTheDocument();
    const switches = await screen.findAllByRole("switch");
    expect(switches.length).toBeGreaterThan(0);
    for (const toggle of switches) expect(toggle).toBeDisabled();
    const bazin = screen.getByRole("textbox", { name: "Rendimento-alvo do Bazin" });
    expect(bazin).toBeEnabled();
    await user.clear(bazin);
    await user.type(bazin, "7");
    await user.click(screen.getByRole("button", { name: /Salvar/ }));
    expect(await screen.findByText("Regras salvas.")).toBeInTheDocument();
  });

  it("com o olho fechado, nada em reais aparece em \"Todas\", nem na quebra por carteira", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    useTwoPortfolios();
    seedReserve();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    const { user } = renderScopedApp("carteira");
    await user.click(await screen.findByRole("button", { name: /KNRI11/ }));
    const sheet = await screen.findByRole("dialog", { name: "KNRI11" });
    expect(document.body.textContent).not.toMatch(MONEY);
    for (const el of document.querySelectorAll("[aria-label], [title]")) {
      expect(el.getAttribute("aria-label") ?? "").not.toMatch(MONEY);
      expect(el.getAttribute("title") ?? "").not.toMatch(MONEY);
    }
    expect(within(sheet).getByRole("row", { name: /Reserva/ })).not.toHaveTextContent("6");
    expect(getDb(SECOND_PORTFOLIO_ID).assets).toHaveLength(2);
  });
});
