import { act, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { typicalAsset, typicalMonthsHandlers } from "../../test/typicalMonthsHandlers";
import { renderApp, renderWithProviders } from "../../test/render";
import { server } from "../../test/server";
import { TypicalMonthsSection } from "./TypicalMonthsSection";

/** O espaço inseparável que o `Intl` põe depois do "R$". */
const NBSP = String.fromCharCode(160);
const plain = (text: string | null) => (text ?? "").split(NBSP).join(" ");

/** Uma carteira fictícia com um de cada jeito de pagar. */
const portfolio = () => [
  typicalAsset("SEMI3", "half_yearly", 1, "a-semi"),
  typicalAsset("FICT11", "monthly", 2, "a-fict"),
  typicalAsset("NOVA3", "young", 3, "a-nova"),
  typicalAsset("MUDA11", "changed", 4, "a-muda"),
  typicalAsset("XPTO3", "pending", 0, "a-xpto"),
  typicalAsset("SEMPAG3", "no_payments", 0, "a-sempag"),
];

beforeEach(() => window.localStorage.clear());

/** O calendário da Renda, pela tabela dele. */
async function calendar() {
  const rendered = renderApp("renda/historico");
  const table = await screen.findByRole("table", { name: /Em quantos dos últimos 5 anos cada ativo teve data com em cada mês/ });
  return { ...rendered, table, panel: table.closest("section") as HTMLElement };
}

describe("Renda: calendário típico da carteira", () => {
  it("põe cada ativo numa linha, do que mais meses costuma pagar ao que menos, e conta os que costumam pagar em cada mês", async () => {
    server.use(...typicalMonthsHandlers(portfolio()));
    const { table } = await calendar();
    const rows = within(table).getAllByRole("row");
    const names = rows.slice(1).map((row) => within(row).getAllByRole("rowheader")[0]?.textContent);
    // Quem paga em mais meses primeiro (empate: pelo símbolo); sem histórico ainda e sem pagamento ficam fora da grade.
    expect(names).toEqual(["FICT11", "MUDA11", "NOVA3", "SEMI3", "Costumam pagar"]);
    const fict = within(table).getByRole("row", { name: /FICT11/ });
    expect(within(fict).getAllByRole("cell").map((c) => c.querySelector("[aria-hidden]")?.textContent)).toEqual(Array(12).fill("5/5"));
    const semi = within(table).getByRole("row", { name: /SEMI3/ });
    const ratios = within(semi).getAllByRole("cell").map((c) => c.querySelector("[aria-hidden]")?.textContent);
    expect(ratios).toEqual(["–", "–", "–", "–", "–", "5/5", "–", "–", "–", "–", "–", "5/5"]);
    // Três ativos pagam em todos os meses (o que mudou de ritmo, em 4 dos 5 anos); o semestral soma junho e dezembro.
    const counts = within(within(table).getByRole("row", { name: /Costumam pagar/ }))
      .getAllByRole("cell")
      .map((c) => c.querySelector("[aria-hidden]")?.textContent);
    expect(counts).toEqual(["3", "3", "3", "3", "3", "4", "3", "3", "3", "3", "3", "4"]);
  });

  it("cada célula tem o histórico por extenso, o valor típico e o ritmo de agora, para o leitor de tela e o balão", async () => {
    server.use(...typicalMonthsHandlers(portfolio()));
    const { table } = await calendar();
    const june = within(within(table).getByRole("row", { name: /SEMI3/ })).getAllByRole("cell")[5] as HTMLElement;
    expect(plain(june.getAttribute("title"))).toMatch(/^junho: pagou em 5 dos últimos 5 anos; valor típico de R\$ \d+,\d\d por cota, bruto; data com por volta do dia \d+; pagou nos últimos 12 meses$/);
    expect(plain(june.querySelector(".sr-only")?.textContent ?? "")).toBe(plain(june.getAttribute("title")));
    expect(june).toHaveClass("is-recent");
    const march = within(within(table).getByRole("row", { name: /MUDA11/ })).getAllByRole("cell")[2] as HTMLElement;
    // Pagou em 4 dos 5 anos, mas não nos últimos 12 meses: o ritmo mudou.
    expect(march.querySelector("[aria-hidden]")?.textContent).toBe("4/5");
    expect(march).not.toHaveClass("is-recent");
    expect(march.getAttribute("title")).toContain("não pagou nos últimos 12 meses");
  });

  it("o título é a conclusão e a legenda diz de onde vem a cor", async () => {
    server.use(...typicalMonthsHandlers(portfolio()));
    const { panel } = await calendar();
    expect(plain(panel.querySelector(".panel__title")?.textContent ?? "")).toBe(
      "Algum ativo costuma pagar em todos os meses; junho reúne mais: 4 de 4 ativos",
    );
    expect(panel).toHaveTextContent(/Em quantos dos últimos 5 anos cada ativo teve data com em cada mês; cor mais forte/);
    // "data com" ganha a explicação no subtítulo.
    expect(within(panel).getAllByRole("button", { name: "data com" })).toHaveLength(1);
    expect(within(panel).getByText(/pagou também nos últimos 12 meses/)).toBeInTheDocument();
    expect(within(panel).getByText("Mês da data com; é o histórico, não promessa.")).toBeInTheDocument();
  });

  it("as notas dizem o histórico curto, a mudança de ritmo, quem ainda não tem histórico e quem não pagou", async () => {
    server.use(...typicalMonthsHandlers(portfolio()));
    const { panel } = await calendar();
    const notes = within(panel).getByRole("region", { name: "Notas sobre o histórico" });
    expect(within(notes).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
      "NOVA3: o histórico tem 2 anos e 8 meses: cada mês conta só os anos que existem.",
      "MUDA11: pagava em 12 meses por ano; nos últimos 12 meses, em 2.",
      "XPTO3: o histórico ainda não chegou; o Prumo o busca em segundo plano.",
      "SEMPAG3: não pagou provento nos últimos 5 anos, pela fonte.",
    ]);
  });

  it("com o olho fechado, o valor típico sai mascarado no balão e no texto do leitor de tela", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    server.use(...typicalMonthsHandlers(portfolio()));
    const { panel } = await calendar();
    const texts = [
      panel.textContent ?? "",
      ...Array.from(panel.querySelectorAll("[title]"), (el) => el.getAttribute("title") ?? ""),
      ...Array.from(panel.querySelectorAll("[aria-label]"), (el) => el.getAttribute("aria-label") ?? ""),
    ];
    for (const text of texts) expect(text).not.toMatch(/R\$\s*\d/);
    expect(panel.textContent).toContain("R$ ••••");
  });

  it("sem ativo que pague, o painel não aparece", async () => {
    server.use(...typicalMonthsHandlers([]));
    renderApp("renda/historico");
    await screen.findByRole("heading", { name: "Como a renda evoluiu?" });
    await waitFor(() => expect(screen.queryByRole("progressbar")).toBeNull());
    expect(screen.queryByRole("table", { name: /data com em cada mês/ })).toBeNull();
    expect(screen.queryByText("Meses em que os ativos costumam pagar")).toBeNull();
  });

  it("se o histórico não carrega, diz o que houve", async () => {
    server.use(http.get("/api/v1/income/typical-months", () => HttpResponse.json({ detail: "falhou" }, { status: 500 })));
    renderApp("renda/historico");
    expect(await screen.findByText(/Não consegui carregar o histórico de proventos dos ativos/)).toBeInTheDocument();
  });

  it("só ativos sem histórico: o painel diz o que falta, sem grade", async () => {
    server.use(...typicalMonthsHandlers([typicalAsset("XPTO3", "pending", 0, "a-xpto")]));
    renderApp("renda/historico");
    expect(await screen.findByText("XPTO3", { selector: "strong" })).toBeInTheDocument();
    expect(screen.getByText("Meses em que os ativos costumam pagar")).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: /data com em cada mês/ })).toBeNull();
  });
});

describe("Folha do ativo: meses em que costuma pagar", () => {
  const known = () => [typicalAsset("SEMI3", "half_yearly", 1), typicalAsset("NOVA3", "young", 3), typicalAsset("SEMPAG3", "no_payments")];

  it("recebe o símbolo e a classe (não um ativo da carteira) e pede só esse ativo", async () => {
    const asked: string[] = [];
    server.use(
      http.get("/api/v1/income/typical-months", ({ request }) => {
        asked.push(new URL(request.url).search);
      }),
      ...typicalMonthsHandlers([], known()),
    );
    renderWithProviders(<TypicalMonthsSection symbol="SEMI3" assetClass="br_stocks" />);
    const region = await screen.findByRole("region", { name: "Meses em que costuma pagar" });
    expect(asked).toEqual(["?symbol=SEMI3&asset_class=br_stocks"]);
    expect(await within(region).findByText("Costuma pagar em jun e dez")).toBeInTheDocument();
    const cells = within(region).getAllByRole("listitem");
    expect(cells).toHaveLength(12);
    expect(plain(cells[5]?.textContent ?? "")).toMatch(/^jun5\/5R\$ \d+,\d\ddia \d+/);
    expect(cells[0]?.textContent).toMatch(/^jan–/);
    expect(region).toHaveTextContent("Mês da data com; é o histórico, não promessa.");
    expect(within(region).getByRole("button", { name: "data com" })).toBeInTheDocument();
  });

  it("manda listed_on_b3 quando o ativo é um ETF ou BDR da B3", async () => {
    const asked: string[] = [];
    server.use(
      http.get("/api/v1/income/typical-months", ({ request }) => {
        asked.push(new URL(request.url).search);
      }),
      ...typicalMonthsHandlers([], known()),
    );
    renderWithProviders(<TypicalMonthsSection symbol="NOVA3" assetClass="crypto" listedOnB3 />);
    await screen.findByRole("region", { name: "Meses em que costuma pagar" });
    expect(asked).toEqual(["?symbol=NOVA3&asset_class=crypto&listed_on_b3=true"]);
  });

  it("ativo com menos de 5 anos diz quantos tem, e cada mês diz de quantos anos", async () => {
    server.use(...typicalMonthsHandlers([], known()));
    renderWithProviders(<TypicalMonthsSection symbol="NOVA3" assetClass="br_stocks" />);
    const region = await screen.findByRole("region", { name: "Meses em que costuma pagar" });
    expect(await within(region).findByText("O histórico tem 2 anos e 8 meses: cada mês conta só os anos que existem.")).toBeInTheDocument();
    // Março aparece em 3 anos; janeiro, em 2.
    const cells = within(region).getAllByRole("listitem");
    expect(cells[2]?.querySelector(".typical-strip__ratio")?.textContent).toBe("3/3");
    expect(cells[0]?.querySelector(".typical-strip__ratio")?.textContent).toBe("2/2");
  });

  it("ativo que não pagou diz isso, sem grade", async () => {
    server.use(...typicalMonthsHandlers([], known()));
    renderWithProviders(<TypicalMonthsSection symbol="SEMPAG3" assetClass="br_stocks" />);
    expect(await screen.findByText("Não pagou provento nos últimos 5 anos, pela fonte.")).toBeInTheDocument();
    expect(screen.queryByRole("list")).toBeNull();
  });

  it("ativo sem histórico ainda diz que o Prumo busca em segundo plano", async () => {
    server.use(...typicalMonthsHandlers([], known()));
    renderWithProviders(<TypicalMonthsSection symbol="DESCONH3" assetClass="br_stocks" />);
    expect(await screen.findByText(/o Prumo o busca em segundo plano/)).toBeInTheDocument();
  });

  it("classe que não paga provento não monta nada nem pede nada", async () => {
    const asked: string[] = [];
    server.use(
      http.get("/api/v1/income/typical-months", ({ request }) => {
        asked.push(request.url);
      }),
      ...typicalMonthsHandlers([], known()),
    );
    const { container } = renderWithProviders(<TypicalMonthsSection symbol="BTC" assetClass="crypto" />);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(container.querySelector(".typical-section")).toBeNull();
    expect(asked).toEqual([]);
  });

  it("se a fonte diz que a classe não é suportada, a seção some", async () => {
    server.use(
      http.get("/api/v1/income/typical-months", () =>
        HttpResponse.json({ today: "2026-11-25", window_months: 60, assets: [{ ...typicalAsset("X", "pending"), status: "unsupported" }] }),
      ),
    );
    const { container } = renderWithProviders(<TypicalMonthsSection symbol="X" assetClass="br_stocks" />);
    await waitFor(() => expect(container.querySelector(".typical-section")).toBeNull());
  });

  it("se o histórico não carrega, diz o que houve", async () => {
    server.use(http.get("/api/v1/income/typical-months", () => HttpResponse.json({ detail: "falhou" }, { status: 500 })));
    renderWithProviders(<TypicalMonthsSection symbol="SEMI3" assetClass="br_stocks" />);
    expect(await screen.findByText(/Não consegui carregar o histórico de proventos/)).toBeInTheDocument();
  });

  it("com o olho fechado, o valor típico por cota sai mascarado", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    server.use(...typicalMonthsHandlers([], known()));
    renderWithProviders(<TypicalMonthsSection symbol="SEMI3" assetClass="br_stocks" />);
    const region = await screen.findByRole("region", { name: "Meses em que costuma pagar" });
    await within(region).findByText("Costuma pagar em jun e dez");
    const texts = [region.textContent ?? "", ...Array.from(region.querySelectorAll("[title]"), (el) => el.getAttribute("title") ?? "")];
    for (const text of texts) expect(text).not.toMatch(/R\$\s*\d/);
    expect(region.textContent).toContain("R$ ••••");
  });

  it("monta na folha do ativo da carteira, ao lado dos fundamentos", async () => {
    server.use(...typicalMonthsHandlers([], [typicalAsset("KNRI11", "monthly", 2)]));
    const { user } = renderApp("carteira");
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    await user.click(screen.getByRole("button", { name: /KNRI11/ }));
    const dialog = await screen.findByRole("dialog", { name: "KNRI11" });
    await user.click(within(dialog).getByRole("tab", { name: "Proventos" }));
    const region = await within(dialog).findByRole("region", { name: "Meses em que costuma pagar" });
    expect(await within(region).findByText("Costuma pagar todos os meses")).toBeInTheDocument();
  });
});

describe("Folha do ativo: histórico que chega em segundo plano", () => {
  beforeEach(() => vi.useFakeTimers({ shouldAdvanceTime: true }));
  afterEach(() => vi.useRealTimers());

  it("pergunta de novo a cada 5 segundos enquanto o ativo está pendente e mostra a grade quando chega", async () => {
    let calls = 0;
    server.use(
      http.get("/api/v1/income/typical-months", () => {
        calls += 1;
        const asset = calls < 3 ? typicalAsset("NOVO3", "pending") : typicalAsset("NOVO3", "quarterly");
        return HttpResponse.json({ today: "2026-11-25", window_months: 60, assets: [asset] });
      }),
    );
    renderWithProviders(<TypicalMonthsSection symbol="NOVO3" assetClass="br_stocks" />);
    expect(await screen.findByText(/o Prumo o busca em segundo plano/)).toBeInTheDocument();
    await act(() => vi.advanceTimersByTimeAsync(5100));
    await act(() => vi.advanceTimersByTimeAsync(5100));
    expect(await screen.findByText("Costuma pagar em jan, abr, jul e out")).toBeInTheDocument();
    expect(calls).toBe(3);
    // Chegou: não pergunta mais.
    await act(() => vi.advanceTimersByTimeAsync(20_000));
    expect(calls).toBe(3);
  });

  it("desiste depois de seis perguntas", async () => {
    let calls = 0;
    server.use(
      http.get("/api/v1/income/typical-months", () => {
        calls += 1;
        return HttpResponse.json({ today: "2026-11-25", window_months: 60, assets: [typicalAsset("NUNCA3", "pending")] });
      }),
    );
    renderWithProviders(<TypicalMonthsSection symbol="NUNCA3" assetClass="br_stocks" />);
    await screen.findByText(/o Prumo o busca em segundo plano/);
    for (let i = 0; i < 10; i += 1) await act(() => vi.advanceTimersByTimeAsync(5100));
    expect(calls).toBe(6);
  });
});
