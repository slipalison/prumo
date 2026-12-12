import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";
import type { IncomeEvent, IncomePayer, IncomeYear } from "../../api/incomeTypes";
import { KIND_LABEL } from "../../lib/income";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { estimateAsset, estimateOf, incomeListResponse, knownYield, sampleEvent, sampleSummary } from "../../test/incomeHandlers";
import { sampleProjection } from "../../test/projectionHandlers";
import { renderApp, renderWithProviders } from "../../test/render";
import { server } from "../../test/server";
import { typicalAsset, typicalMonthsHandlers } from "../../test/typicalMonthsHandlers";
import { EstimateCard } from "./EstimateCard";
import { INCOME_KIND_RANK, LEDGER_SORT, ledgerSubtitle, UPCOMING_SORT, upcomingSubtitle } from "./incomeListSort";
import { PayerExplorer } from "./PayerExplorer";
import { YearTable } from "./YearTable";

/*
 * Ordenar na Renda (docs/design.md, "Ordenar tabelas e listas"): as tabelas
 * que ordenam no navegador e as duas listas que o servidor ordena antes de
 * cortar (Próximos pagamentos e Proventos lançados).
 */

const stored = (id: string) => window.localStorage.getItem(`prumo.sort.v1.${id}`);

/** Os nomes das linhas na ordem da tela: o texto do cabeçalho da linha leva o ícone, então vale o símbolo que ele contém. */
function orderIn(container: HTMLElement, symbols: readonly string[]): string[] {
  return within(container)
    .getAllByRole("rowheader")
    .map((th) => symbols.find((symbol) => (th.textContent ?? "").includes(symbol)) ?? th.textContent ?? "");
}

describe("Renda: as chaves de ordem que o servidor entende", () => {
  it("o tipo segue a ordem A–Z dos nomes, como o servidor", () => {
    const collator = new Intl.Collator("pt-BR", { sensitivity: "base", numeric: true });
    const byName = [...INCOME_KIND_RANK].sort((a, b) => collator.compare(KIND_LABEL[a], KIND_LABEL[b]));
    expect(INCOME_KIND_RANK).toEqual(byName);
    expect([...INCOME_KIND_RANK].sort()).toEqual(Object.keys(KIND_LABEL).sort());
  });

  it("Próximos pagamentos abre pelo mais próximo, e Proventos lançados pelo mais novo", () => {
    expect(UPCOMING_SORT.defaultIs).toEqual({ by: "pay_date", dir: "asc" });
    expect(LEDGER_SORT.defaultIs).toEqual({ by: "pay_date", dir: "desc" });
  });
});

describe("Renda: o subtítulo diz o recorte da ordem", () => {
  it("Proventos lançados, no teto e abaixo dele, com e sem filtro", () => {
    expect(ledgerSubtitle({ by: "pay_date", dir: "desc" }, 30)).toBe("Os 30 mais recentes");
    expect(ledgerSubtitle({ by: "pay_date", dir: "asc" }, 30)).toBe("Os 30 mais antigos");
    expect(ledgerSubtitle({ by: "value", dir: "desc" }, 30)).toBe("Os 30 maiores proventos");
    expect(ledgerSubtitle({ by: "value", dir: "asc" }, 30)).toBe("Os 30 menores proventos");
    expect(ledgerSubtitle({ by: "name", dir: "desc" }, 30)).toBe("Os 30 primeiros pelo ativo, de Z a A");
    expect(ledgerSubtitle({ by: "kind", dir: "asc" }, 30)).toBe("Os 30 primeiros pelo tipo, de A a Z");
    expect(ledgerSubtitle({ by: "status", dir: "asc" }, 30)).toBe("Os 30 primeiros, a receber antes dos recebidos");
    expect(ledgerSubtitle({ by: "status", dir: "desc" }, 30)).toBe("Os 30 primeiros, recebidos antes");
    expect(ledgerSubtitle({ by: "value", dir: "desc" }, 30, "PETR4")).toBe("Os 30 maiores proventos de PETR4");
    expect(ledgerSubtitle({ by: "value", dir: "desc" }, 12, "PETR4")).toBe("12 proventos de PETR4, do maior para o menor");
    expect(ledgerSubtitle({ by: "pay_date", dir: "desc" }, 1)).toBe("1 provento, do mais novo para o mais velho");
    expect(ledgerSubtitle({ by: "status", dir: "asc" }, 4)).toBe("4 proventos, a receber primeiro");
    expect(ledgerSubtitle({ by: "pay_date", dir: "desc" }, 0)).toBeUndefined();
  });

  it("Próximos pagamentos, no teto e abaixo dele, com e sem filtro", () => {
    expect(upcomingSubtitle({ by: "pay_date", dir: "asc" }, 20)).toBe("Os 20 mais próximos");
    expect(upcomingSubtitle({ by: "pay_date", dir: "desc" }, 20)).toBe("Os 20 mais distantes");
    expect(upcomingSubtitle({ by: "value", dir: "desc" }, 20)).toBe("Os 20 maiores a receber");
    expect(upcomingSubtitle({ by: "value", dir: "asc" }, 20, "KNRI11")).toBe("Os 20 menores a receber de KNRI11");
    expect(upcomingSubtitle({ by: "name", dir: "asc" }, 20)).toBe("Os 20 primeiros pelo ativo, de A a Z");
    expect(upcomingSubtitle({ by: "pay_date", dir: "asc" }, 3)).toBe("3 pagamentos, do mais próximo para o mais distante");
    expect(upcomingSubtitle({ by: "kind", dir: "desc" }, 2, "KNRI11")).toBe("2 pagamentos de KNRI11, pelo tipo, de Z a A");
  });

  it("nenhuma frase numera, destaca a primeira ou julga", () => {
    const texts = [
      ...(["pay_date", "name", "kind", "status", "value"] as const).flatMap((by) =>
        (["asc", "desc"] as const).flatMap((dir) => [ledgerSubtitle({ by, dir }, 30), ledgerSubtitle({ by, dir }, 5), upcomingSubtitle({ by, dir }, 20)]),
      ),
    ].join(" ");
    expect(texts).not.toMatch(/melhor|pior|1º|primeiro lugar/i);
  });
});

// ---- As listas que o servidor ordena ----

const day = (offset: number) => new Date(Date.UTC(2026, 10, 24 - offset)).toISOString().slice(0, 10);

/** 31 proventos recentes e pequenos e um antigo, maior que todos: fora dos 30 mais recentes. */
function bigLedger(): IncomeEvent[] {
  const recent = Array.from({ length: 31 }, (_, i) =>
    sampleEvent({ id: `rec-${i}`, asset_id: `a-rec-${i}`, symbol: `REC${i}`, display_name: `REC${i}`, pay_date: day(i), net: 10 + i, gross: 10 + i }),
  );
  const old = sampleEvent({ id: "old", asset_id: "a-old", symbol: "VELHO3", display_name: "VELHO3", pay_date: "2025-01-10", net: 999, gross: 999 });
  return [...recent, old];
}

type Served = { urls: URL[]; hold: () => () => void; fail: (on: boolean) => void };

/**
 * `GET /income` do servidor falso, com o registro dos pedidos, um portão que
 * segura a lista de Proventos lançados (para ver o meio da troca) e a falha
 * dela quando a ordem é por Valor.
 */
function serveIncome(events: IncomeEvent[]): Served {
  const urls: URL[] = [];
  let gate: Promise<void> | null = null;
  let failing = false;
  server.use(
    http.get("/api/v1/income/summary", () => HttpResponse.json(sampleSummary())),
    http.get("/api/v1/income", async ({ request }) => {
      const url = new URL(request.url);
      urls.push(url);
      const ledger = url.searchParams.get("status") === null;
      if (ledger && url.searchParams.get("sort") === "value") {
        if (gate) await gate;
        if (failing) return HttpResponse.json({ code: "internal", title: "x", detail: "falhou" }, { status: 500 });
      }
      return incomeListResponse(events, url);
    }),
  );
  return {
    urls,
    hold: () => {
      let release = () => {};
      gate = new Promise<void>((resolve) => {
        release = resolve;
      });
      return () => {
        gate = null;
        release();
      };
    },
    fail: (on) => {
      failing = on;
    },
  };
}

const lastLedgerUrl = (urls: URL[]) => urls.filter((u) => u.searchParams.get("status") === null).at(-1);
const lastUpcomingUrl = (urls: URL[]) => urls.filter((u) => u.searchParams.get("status") === "upcoming").at(-1);
const itemsOf = (region: HTMLElement) => within(region).getAllByRole("listitem");
const sortStatus = (region: HTMLElement) => region.querySelector(".sort-bar output");

async function openLedger() {
  const rendered = renderApp("renda");
  const region = await screen.findByRole("region", { name: "Proventos lançados" });
  await waitFor(() => expect(itemsOf(region)).toHaveLength(30));
  return { ...rendered, region };
}

describe("Renda › Proventos lançados: ordem no servidor, antes do corte", () => {
  it("por Valor pede a ordem ao servidor e mostra os 30 maiores de todos; a lista anterior fica, ocupada, até a nova chegar", async () => {
    const served = serveIncome(bigLedger());
    const { user, region } = await openLedger();
    expect(lastLedgerUrl(served.urls)?.search).toBe("?limit=30&sort=pay_date&direction=desc");
    expect(region).toHaveAccessibleDescription("Os 30 mais recentes");
    expect(itemsOf(region)[0]).toHaveTextContent("REC0");
    expect(within(region).queryByText("VELHO3")).not.toBeInTheDocument();

    const release = served.hold();
    const pick = within(region).getByRole("combobox", { name: "Ordenar por" });
    await user.selectOptions(pick, "Valor");
    // O controle já mostra a ordem nova; a lista de antes fica, um tom abaixo, e nada é dito nem lembrado.
    expect(pick).toHaveValue("value");
    const list = region.querySelector(".income-list") as HTMLElement;
    await waitFor(() => expect(list).toHaveAttribute("aria-busy", "true"));
    // O tom abaixo vem do `aria-busy` numa `sort-list` (sort.css): o mesmo estado para o olho e para o leitor de tela.
    expect(list).toHaveClass("sort-list");
    expect(itemsOf(region)[0]).toHaveTextContent("REC0");
    expect(sortStatus(region)).toHaveTextContent("");
    expect(stored("renda.lancados")).toBeNull();

    release();
    await waitFor(() => expect(itemsOf(region)[0]).toHaveTextContent("VELHO3"));
    expect(itemsOf(region)[1]).toHaveTextContent("REC30");
    expect(list).not.toHaveAttribute("aria-busy");
    expect(lastLedgerUrl(served.urls)?.search).toBe("?limit=30&sort=value&direction=desc");
    expect(sortStatus(region)).toHaveTextContent("Ordenado por Valor, maior primeiro.");
    expect(stored("renda.lancados")).toBe('{"by":"value","dir":"desc"}');
    expect(region).toHaveAccessibleDescription("Os 30 maiores proventos");
  });

  it("a ordem que falha: a lista fica, o controle volta, e dá para tentar de novo; nada é lembrado", async () => {
    const served = serveIncome(bigLedger());
    const { user, region } = await openLedger();
    served.fail(true);
    await user.selectOptions(within(region).getByRole("combobox", { name: "Ordenar por" }), "Valor");
    expect(await within(region).findByText(/Não deu para ordenar agora/)).toBeInTheDocument();
    expect(itemsOf(region)).toHaveLength(30);
    expect(itemsOf(region)[0]).toHaveTextContent("REC0");
    expect(within(region).getByRole("combobox", { name: "Ordenar por" })).toHaveValue("pay_date");
    expect(stored("renda.lancados")).toBeNull();
    expect(screen.queryByText("Não consegui carregar os proventos agora.")).not.toBeInTheDocument();

    served.fail(false);
    await user.click(within(region).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(itemsOf(region)[0]).toHaveTextContent("VELHO3"));
    expect(within(region).queryByText(/Não deu para ordenar agora/)).not.toBeInTheDocument();
    expect(stored("renda.lancados")).toBe('{"by":"value","dir":"desc"}');
  });

  it("abre na ordem lembrada, e o Padrão volta ao mais novo e apaga a escolha", async () => {
    window.localStorage.setItem("prumo.sort.v1.renda.lancados", '{"by":"status","dir":"asc"}');
    const events = [...bigLedger().slice(0, 3), sampleEvent({ id: "up", symbol: "AREC11", display_name: "AREC11", status: "upcoming", pay_date: "2026-12-10" })];
    const served = serveIncome(events);
    const { user } = renderApp("renda");
    const region = await screen.findByRole("region", { name: "Proventos lançados" });
    await waitFor(() => expect(itemsOf(region)).toHaveLength(4));
    expect(lastLedgerUrl(served.urls)?.searchParams.get("sort")).toBe("status");
    expect(itemsOf(region)[0]).toHaveTextContent("AREC11");
    expect(region).toHaveAccessibleDescription("4 proventos, a receber primeiro");
    await user.click(within(region).getByRole("button", { name: "Sentido: A receber primeiro" }));
    await waitFor(() => expect(itemsOf(region)[3]).toHaveTextContent("AREC11"));
    expect(region).toHaveAccessibleDescription("4 proventos, recebidos primeiro");
    await user.selectOptions(within(region).getByRole("combobox", { name: "Ordenar por" }), "Data (padrão)");
    await waitFor(() => expect(stored("renda.lancados")).toBeNull());
    expect(lastLedgerUrl(served.urls)?.search).toBe("?limit=30&sort=pay_date&direction=desc");
  });

  it("com o olho fechado, ordenar por Valor funciona e nenhuma opção mostra R$", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serveIncome(bigLedger());
    const { user, region } = await openLedger();
    const pick = within(region).getByRole("combobox", { name: "Ordenar por" });
    for (const option of within(pick).getAllByRole("option")) expect(option.textContent).not.toMatch(/R\$/);
    await user.selectOptions(pick, "Valor");
    await waitFor(() => expect(itemsOf(region)[0]).toHaveTextContent("VELHO3"));
    expect(region.textContent).not.toMatch(/R\$\s*\d/);
  });
});

/** Três pagamentos a receber, fora da ordem de data e de valor. */
function threeUpcoming(): IncomeEvent[] {
  return [
    sampleEvent({ id: "u-3", asset_id: "a-mxrf", symbol: "MXRF11", display_name: "MXRF11", status: "upcoming", pay_date: "2026-12-20", net: 50 }),
    sampleEvent({ id: "u-1", asset_id: "a-knri", symbol: "KNRI11", display_name: "KNRI11", status: "upcoming", pay_date: "2026-11-30", net: 5 }),
    sampleEvent({ id: "u-2", asset_id: "a-itsa", symbol: "ITSA4", display_name: "ITSA4", kind: "jcp", status: "upcoming", pay_date: "2026-12-05", net: 30 }),
  ];
}

const namesOf = (region: HTMLElement) => itemsOf(region).map((li) => ["KNRI11", "ITSA4", "MXRF11", "OTHR3"].find((s) => li.textContent?.includes(s)));

describe("Renda › Próximos pagamentos: a lista do servidor", () => {
  it("pede os 20 mais próximos e ordena por Valor no servidor, com o subtítulo do recorte", async () => {
    const served = serveIncome(threeUpcoming());
    const { user } = renderApp("renda");
    const region = await screen.findByRole("region", { name: "Próximos pagamentos" });
    await waitFor(() => expect(namesOf(region)).toEqual(["KNRI11", "ITSA4", "MXRF11"]));
    expect(lastUpcomingUrl(served.urls)?.search).toBe("?status=upcoming&limit=20&sort=pay_date&direction=asc");
    expect(region).toHaveAccessibleDescription("3 pagamentos, do mais próximo para o mais distante");
    const pick = within(region).getByRole("combobox", { name: "Ordenar por" });
    expect(within(pick).getAllByRole("option").map((o) => o.textContent)).toEqual(["Data (padrão)", "Ativo", "Tipo", "Valor"]);

    await user.selectOptions(pick, "Valor");
    await waitFor(() => expect(namesOf(region)).toEqual(["MXRF11", "ITSA4", "KNRI11"]));
    expect(lastUpcomingUrl(served.urls)?.search).toBe("?status=upcoming&limit=20&sort=value&direction=desc");
    expect(region).toHaveAccessibleDescription("3 pagamentos, do maior para o menor");
    expect(stored("renda.proximos")).toBe('{"by":"value","dir":"desc"}');

    await user.click(within(region).getByRole("button", { name: "Sentido: Maior primeiro" }));
    await waitFor(() => expect(namesOf(region)).toEqual(["KNRI11", "ITSA4", "MXRF11"]));
    expect(region).toHaveAccessibleDescription("3 pagamentos, do menor para o maior");
  });

  it("com o filtro de um pagador, traz até 20 dele (asset=), e não os dele entre os 20 mais próximos de todos", async () => {
    const others = Array.from({ length: 20 }, (_, i) =>
      sampleEvent({ id: `o-${i}`, asset_id: "a-othr", symbol: "OTHR3", display_name: "OTHR3", status: "upcoming", pay_date: day(-1 - i), net: 1 }),
    );
    const knri = [0, 1].map((i) =>
      sampleEvent({ id: `k-${i}`, asset_id: "a-knri", symbol: "KNRI11", display_name: "KNRI11", status: "upcoming", pay_date: `2027-02-0${i + 1}`, net: 9 }),
    );
    const served = serveIncome([...others, ...knri]);
    const { user } = renderApp("renda");
    const region = await screen.findByRole("region", { name: "Próximos pagamentos" });
    await waitFor(() => expect(itemsOf(region)).toHaveLength(20));
    expect(namesOf(region)).not.toContain("KNRI11");
    expect(region).toHaveAccessibleDescription("Os 20 mais próximos");

    const payers = screen.getByRole("region", { name: /pagou/ });
    await user.click(within(payers.querySelector(".payers__table") as HTMLElement).getByRole("button", { name: /^KNRI11/ }));
    await waitFor(() => expect(namesOf(region)).toEqual(["KNRI11", "KNRI11"]));
    expect(lastUpcomingUrl(served.urls)?.searchParams.get("asset")).toBe("a-knri");
    expect(region).toHaveAccessibleDescription("2 pagamentos de KNRI11, do mais próximo para o mais distante");
    // O "Ordenar por" continua: conta a lista sem filtro.
    expect(within(region).getByRole("combobox", { name: "Ordenar por" })).toBeInTheDocument();
    // O "A receber" do topo segue contando pelo resumo.
    expect(within(screen.getByRole("region", { name: "Resumo dos últimos 12 meses" })).getByText("1 pagamento")).toBeInTheDocument();
  });
});

// ---- As tabelas que ordenam no navegador ----

describe("Renda › Estimativa por ativo (a folha)", () => {
  it("abre do que mais rende ao que menos, e ordena pelas Cotas; o painel, um recorte, não ordena", async () => {
    const assets = [
      { symbol: "AAA3", quantity: 10, monthly: 40 },
      { symbol: "BBB3", quantity: 500, monthly: 5 },
      { symbol: "CCC11", quantity: 80, monthly: 20 },
      { symbol: "DDD4", quantity: 300, monthly: 30 },
      { symbol: "EEE3", quantity: 1, monthly: 12 },
    ].map((a, i) => estimateAsset({ asset_id: `e-${i}`, symbol: a.symbol, display_name: a.symbol, quantity: a.quantity, per_unit_12m: 1, monthly: a.monthly }));
    const symbols = assets.map((a) => a.symbol ?? "");
    const { user } = renderWithProviders(<EstimateCard estimate={estimateOf(assets)} today="2026-11-25" />);
    const panelTable = screen.getByRole("table", { name: "Os ativos que mais rendem na estimativa" });
    expect(within(panelTable).queryByRole("button")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Ver todos os 5 ativos/ }));
    const sheet = await screen.findByRole("dialog", { name: "Estimativa por ativo" });
    expect(sheet).toHaveAccessibleDescription(/^Líquido do IR retido na fonte/);
    const table = within(sheet).getByRole("table", { name: /^Estimativa de renda por ativo/ });
    expect(orderIn(table, symbols)).toEqual(["AAA3", "DDD4", "CCC11", "EEE3", "BBB3"]);
    expect(within(table).getByRole("columnheader", { name: "Por mês" })).toHaveAttribute("aria-sort", "descending");

    await user.click(within(table).getByRole("button", { name: "Cotas" }));
    expect(orderIn(table, symbols)).toEqual(["BBB3", "DDD4", "CCC11", "AAA3", "EEE3"]);
    expect(within(table).getByRole("columnheader", { name: "Cotas" })).toHaveAttribute("aria-sort", "descending");
    expect(within(table).getByRole("columnheader", { name: "Por mês" })).not.toHaveAttribute("aria-sort");
    expect(stored("renda.estimativa")).toBe('{"by":"quantity","dir":"desc"}');
  });
});

describe("Renda › Projeção: por tipo e por ativo", () => {
  it("abre pelo cenário base, do maior para o menor, e ordena pelo nome", async () => {
    server.use(http.get("/api/v1/income/projection", () => HttpResponse.json(sampleProjection())));
    const { user } = renderApp("renda/projecao");
    const page = await screen.findByRole("region", { name: "Por ativo" });
    const assets = within(page).getByRole("table", { name: /^Renda projetada por ativo/ });
    const expected = [...sampleProjection().assets].sort((a, b) => b.totals.base - a.totals.base).map((a) => a.symbol ?? "");
    expect(orderIn(assets, expected)).toEqual(expected);
    await user.click(within(assets).getByRole("button", { name: "Ativo" }));
    expect(orderIn(assets, expected)).toEqual(["ACAO3", "PAPL11", "TIJL11"]);

    const types = screen.getByRole("table", { name: /^Renda projetada por tipo/ });
    await user.click(within(types).getByRole("button", { name: "Tipo" }));
    expect(within(types).getAllByRole("rowheader").map((th) => th.textContent)).toEqual(["Ações", "FII de papel", "FII de tijolo"]);
    expect(stored("renda.projecao.tipos")).toBe('{"by":"group","dir":"asc"}');
    // Cada tabela tem a sua ordem.
    expect(stored("renda.projecao.ativos")).toBe('{"by":"name","dir":"asc"}');
  });
});

describe("Renda › Ano por mês", () => {
  const years: IncomeYear[] = [
    { year: 2026, months: new Array<number>(12).fill(0), total: 100 },
    { year: 2025, months: new Array<number>(12).fill(0), total: 300 },
    { year: 2024, months: new Array<number>(12).fill(0), total: 200 },
  ];
  const rowYears = () => within(screen.getByRole("table")).getAllByRole("rowheader").map((th) => th.textContent);

  it("abre do ano mais recente; ordena por Total e volta pelo Ano; os meses não ordenam", async () => {
    const { user } = renderWithProviders(<YearTable years={years} caption="Proventos por ano e por mês" />);
    expect(rowYears()).toEqual(["2026", "2025", "2024"]);
    expect(screen.getByRole("table")).toHaveAccessibleName(/^Proventos por ano e por mês\. Ordenada por Ano, mais recente primeiro\. Os cabeçalhos com botão ordenam\.$/);
    expect(screen.queryByRole("button", { name: "jan" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Total" }));
    expect(rowYears()).toEqual(["2025", "2024", "2026"]);
    expect(screen.getByRole("columnheader", { name: "Total" })).toHaveAttribute("aria-sort", "descending");
    expect(screen.getByRole("columnheader", { name: "Ano" })).not.toHaveAttribute("aria-sort");
    expect(stored("renda.ano-por-mes")).toBe('{"by":"total","dir":"desc"}');

    await user.click(screen.getByRole("button", { name: "Ano" }));
    expect(rowYears()).toEqual(["2026", "2025", "2024"]);
    expect(stored("renda.ano-por-mes")).toBeNull();
  });
});

describe("Renda › Quem pagou", () => {
  /** Nove pagadores: seis à vista e "Outros (3)". O yield on cost cresce do maior pagador para o menor (5% a 13%). */
  const payers: IncomePayer[] = Array.from({ length: 9 }, (_, i) => ({
    asset_id: `a-${i}`,
    label: `PAG${i}`,
    total: 900 - i * 100,
    percent: 20 - i,
    yield_on_cost: knownYield(100 * (5 + i), 10000),
  }));
  const names = () => Array.from(document.querySelectorAll(".payers__name"), (el) => el.textContent);

  it("ordena dentro dos seis à vista, com Outros sempre no fim; dentro de Outros, a mesma ordem; a rosca fica como é", async () => {
    const { user } = renderWithProviders(<PayerExplorer payers={payers} total={3600} selected={null} onSelect={vi.fn()} />);
    expect(names()).toEqual(["PAG0", "PAG1", "PAG2", "PAG3", "PAG4", "PAG5", "Outros (3)"]);

    // O yield on cost é termo do glossário: o nome explica, a seta ao lado ordena (nada de botão dentro de botão).
    await user.click(screen.getByRole("button", { name: "Ordenar por Yield on cost" }));
    expect(names()).toEqual(["PAG5", "PAG4", "PAG3", "PAG2", "PAG1", "PAG0", "Outros (3)"]);
    expect(document.querySelector("button button")).toBeNull();

    await user.selectOptions(screen.getByRole("combobox", { name: "Ordenar por" }), "Pagador");
    await user.click(screen.getByRole("button", { name: "Sentido: De A a Z" }));
    expect(names()).toEqual(["PAG5", "PAG4", "PAG3", "PAG2", "PAG1", "PAG0", "Outros (3)"]);
    expect(stored("renda.pagadores")).toBe('{"by":"label","dir":"desc"}');

    // A rosca segue a ordem do servidor: as fatias por tamanho.
    await user.click(screen.getByRole("button", { name: "Rosca" }));
    expect(Array.from(document.querySelectorAll("[data-segment]"), (el) => el.getAttribute("data-segment"))).toEqual([
      "a-0",
      "a-1",
      "a-2",
      "a-3",
      "a-4",
      "a-5",
      "others",
    ]);

    await user.click(within(document.querySelector(".payers__table") as HTMLElement).getByRole("button", { name: /^Outros/ }));
    await waitFor(() => expect(names()).toEqual(["PAG8", "PAG7", "PAG6"]));
  });
});

describe("Renda › Meses em que os ativos costumam pagar", () => {
  it("o padrão é quem paga em mais meses; por Ativo, de A a Z, com o total sempre no fim", async () => {
    server.use(...typicalMonthsHandlers([typicalAsset("ZETA11", "monthly", 2, "a-zeta"), typicalAsset("BETA3", "half_yearly", 1, "a-beta")]));
    const { user } = renderApp("renda/historico");
    const table = await screen.findByRole("table", { name: /Em quantos dos últimos 5 anos cada ativo teve data com em cada mês/ });
    const rows = () => within(table).getAllByRole("row").slice(1).map((row) => within(row).getAllByRole("rowheader")[0]?.textContent);
    expect(rows()).toEqual(["ZETA11", "BETA3", "Costumam pagar"]);
    expect(table).toHaveAccessibleName(/Na ordem padrão: quem paga em mais meses primeiro\./);

    await user.click(within(table).getByRole("button", { name: "Ativo" }));
    expect(rows()).toEqual(["BETA3", "ZETA11", "Costumam pagar"]);
    expect(within(table).getByRole("columnheader", { name: "Ativo" })).toHaveAttribute("aria-sort", "ascending");
    await user.click(within(table).getByRole("button", { name: "Ativo" }));
    expect(rows()).toEqual(["ZETA11", "BETA3", "Costumam pagar"]);
    expect(stored("renda.meses-tipicos")).toBe('{"by":"symbol","dir":"desc"}');

    const panel = table.closest("section") as HTMLElement;
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "Padrão: quem paga em mais meses primeiro");
    expect(rows()).toEqual(["ZETA11", "BETA3", "Costumam pagar"]);
    expect(stored("renda.meses-tipicos")).toBeNull();
  });
});
