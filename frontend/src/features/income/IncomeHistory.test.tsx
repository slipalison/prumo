import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { sampleSummary } from "../../test/incomeHandlers";
import { historyHandlers, sampleBase, sampleIncomes, type FakeIncome } from "../../test/incomeHistoryHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/** O espaço inseparável que o `Intl` põe depois do "R$". */
const NBSP = String.fromCharCode(160);
const nbsp = (text: string | null) => (text ?? "").split(NBSP).join(" ");

/** Os endereços pedidos ao histórico e ao mapa, na ordem (o registro passa adiante sem responder). */
let asked: string[] = [];
const record = (path: string) =>
  http.get(path, ({ request }) => {
    const url = new URL(request.url);
    asked.push(url.pathname + url.search);
  });

function serveLedger(incomes: FakeIncome[] = sampleIncomes()) {
  asked = [];
  server.use(
    record("/api/v1/income/history"),
    record("/api/v1/income/heatmap"),
    http.get("/api/v1/income/summary", () => HttpResponse.json(sampleSummary())),
    ...historyHandlers(incomes, sampleBase),
  );
}

/** O painel do histórico, pelo seletor de visão (o título muda com a visão e com o dado). */
async function openHistory() {
  const rendered = renderApp("renda/historico");
  const views = await screen.findByRole("group", { name: "Visão do histórico" });
  const panel = views.closest("section") as HTMLElement;
  return { ...rendered, panel };
}

/** Dois anos e meio de um FII fictício: R$ 100 por mês até out/2025 e R$ 120 desde nov/2025. */
function twoYears(): FakeIncome[] {
  const list: FakeIncome[] = [];
  for (let n = 0; n < 31; n += 1) {
    const month = 5 + n; // de mai/2024 a nov/2026
    const year = 2024 + Math.floor((month - 1) / 12);
    const mm = String(((month - 1) % 12) + 1).padStart(2, "0");
    const net = `${year}-${mm}` >= "2025-12" ? 120 : 100;
    list.push({ pay: `${year}-${mm}-10`, record: `${year}-${mm}-01`, gross: net, net, asset: null, label: "FICT11" });
  }
  return list;
}

/** A tabela escondida do gráfico (a do leitor de tela), pela legenda dela. */
async function barsTable(panel: HTMLElement, caption: RegExp) {
  return within(panel).findByRole("table", { name: caption });
}

const rowNames = (table: HTMLElement) => within(table).getAllByRole("rowheader").map((th) => th.textContent);

const askedFor = (path: string) => asked.filter((p) => p.startsWith(path));

describe("Renda: histórico em barras", () => {
  it("começa por mês, pela data de pagamento, líquido, nos últimos 2 anos", async () => {
    serveLedger();
    const { panel } = await openHistory();
    const table = await barsTable(panel, /Proventos por mês, pela data de pagamento, líquidos, 2 anos/);
    expect(rowNames(table)[0]).toBe("dezembro de 2025");
    expect(rowNames(table).at(-1)).toBe("novembro de 2026");
    const november = within(table).getByRole("row", { name: /novembro de 2026/ });
    // Total e a receber: 150 recebidos e 90 a receber.
    expect(nbsp(november.textContent)).toContain("R$ 240,00");
    expect(nbsp(november.textContent)).toContain("R$ 90,00");
    const legend = within(panel).getByRole("list", { name: "Legenda" });
    expect(within(legend).getByText("Recebido")).toBeInTheDocument();
    expect(within(legend).getByText("A receber")).toBeInTheDocument();
    expect(nbsp(legend.textContent)).toContain("Total R$ 780,00");
    expect(askedFor("/api/v1/income/history").at(-1)).toBe("/api/v1/income/history?interval=month&basis=payment&group=total&value=net");
    // O livro começa em dez/2025: sem os 12 meses anteriores, o título só diz o recebido.
    expect(nbsp(panel.querySelector(".panel__title")?.textContent ?? "")).toBe("Nos últimos 12 meses entraram R$ 690,00");
    expect(panel).toHaveAccessibleDescription("Proventos líquidos por mês, pela data de pagamento, nos últimos 2 anos");
    // Os controles em dois grupos com nome: o que se vê e o recorte do dado.
    expect(within(panel).getByRole("group", { name: "Ver como" })).toContainElement(within(panel).getByRole("group", { name: "Visão do histórico" }));
    const cut = within(panel).getByRole("group", { name: "Recorte" });
    for (const control of ["Data do provento", "Valor"]) expect(within(cut).getByRole("group", { name: control })).toBeInTheDocument();
    for (const select of ["Intervalo", "Agrupar por", "Período"]) expect(within(cut).getByLabelText(select)).toBeInTheDocument();
    // Os termos: data com e líquido × bruto nos rótulos do recorte, "proventos" no subtítulo; um de cada.
    expect(within(cut).getByRole("button", { name: "Data" })).toBeInTheDocument();
    expect(within(cut).getByRole("button", { name: "Valor" })).toBeInTheDocument();
    expect(within(panel).getAllByRole("button", { name: "Proventos" })).toHaveLength(1);
    expect(within(legend).queryByText("Últimos 12 meses")).not.toBeInTheDocument();
    expect(panel.querySelector(".history-bars__window")).toBeNull();
  });

  it("com dois anos de livro, o título compara os últimos 12 meses com os 12 anteriores e os pinta de dourado", async () => {
    serveLedger(twoYears());
    const { panel } = await openHistory();
    await barsTable(panel, /Proventos por mês/);
    expect(nbsp(panel.querySelector(".panel__title")?.textContent ?? "")).toBe("Nos últimos 12 meses entraram R$ 1,4 mil, 20% acima dos 12 anteriores");
    const legend = within(panel).getByRole("list", { name: "Legenda" });
    expect(within(legend).getByText("Últimos 12 meses")).toBeInTheDocument();
    // A soma de cada janela fica escrita sobre ela, e o resumo do desenho começa pelo título.
    const labels = Array.from(panel.querySelectorAll(".history-bars__window-label"), (el) => nbsp(el.textContent));
    expect(labels).toEqual(["12 anteriores: R$ 1,2 mil", "Últimos 12 meses: R$ 1,4 mil"]);
    expect(within(panel).getByRole("img").getAttribute("aria-label")).toMatch(/^Nos últimos 12 meses entraram/);
    const focus = Array.from(panel.querySelectorAll<SVGRectElement>(".history-bars__received")).filter((r) => r.getAttribute("fill") === "var(--series-focus)");
    expect(focus).toHaveLength(12);
  });

  it("com o olho fechado, o título e as somas das janelas saem mascarados e o percentual fica", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serveLedger(twoYears());
    const { panel } = await openHistory();
    await barsTable(panel, /Proventos por mês/);
    expect(panel.querySelector(".panel__title")).toHaveTextContent("Nos últimos 12 meses entraram R$ ••••, 20% acima dos 12 anteriores");
    const texts = [panel.textContent ?? "", ...Array.from(panel.querySelectorAll("[aria-label]"), (el) => el.getAttribute("aria-label") ?? "")];
    for (const text of texts) expect(text).not.toMatch(/R\$\s*\d/);
  });

  it("agrupa por classe com o nome e o total de cada uma na legenda", async () => {
    serveLedger();
    const { panel, user } = await openHistory();
    await user.selectOptions(within(panel).getByLabelText("Agrupar por"), "class");
    const table = await barsTable(panel, /Proventos por mês/);
    await waitFor(() => expect(within(table).getByRole("columnheader", { name: "FIIs" })).toBeInTheDocument());
    const legend = within(panel).getByRole("list", { name: "Legenda" });
    const items = within(legend).getAllByRole("listitem").map((li) => nbsp(li.textContent));
    expect(items).toEqual(["FIIs R$ 605,00", "Ações BR R$ 130,00", "Ativos removidos R$ 45,00", " A receber", "Total R$ 780,00"]);
    // Agrupado, o título é o do maior grupo (o recebido, sem o a receber) e as cores ficam com as classes.
    expect(nbsp(panel.querySelector(".panel__title")?.textContent ?? "")).toBe("Maior classe nos últimos 12 meses: FIIs, com R$ 515,00");
    expect(within(legend).queryByText("Últimos 12 meses")).not.toBeInTheDocument();
  });

  it("agrupa por segmento e por ativo", async () => {
    serveLedger();
    const { panel, user } = await openHistory();
    await user.selectOptions(within(panel).getByLabelText("Agrupar por"), "segment");
    const legend = () => within(panel).getByRole("list", { name: "Legenda" });
    await waitFor(() => expect(within(legend()).getByText("FIIs · Tijolo")).toBeInTheDocument());
    expect(within(legend()).getByText("FIIs · Papel")).toBeInTheDocument();
    expect(within(legend()).getByText("Ações BR · Bancos")).toBeInTheDocument();
    expect(nbsp(panel.querySelector(".panel__title")?.textContent ?? "")).toBe("Maior segmento nos últimos 12 meses: FIIs · Tijolo, com R$ 375,00");
    await user.selectOptions(within(panel).getByLabelText("Agrupar por"), "asset");
    await waitFor(() => expect(within(legend()).getByText("KNRI11")).toBeInTheDocument());
    expect(within(legend()).getByText("OLDX11")).toBeInTheDocument();
    expect(nbsp(panel.querySelector(".panel__title")?.textContent ?? "")).toBe("Maior pagador nos últimos 12 meses: KNRI11, com R$ 375,00");
  });

  it("troca o intervalo, o período, a data e o valor", async () => {
    serveLedger();
    const { panel, user } = await openHistory();
    await user.selectOptions(within(panel).getByLabelText("Intervalo"), "quarter");
    let table = await barsTable(panel, /Proventos por trimestre/);
    expect(rowNames(table)).toContain("4º trimestre de 2026");
    // Por trimestre, os 4 fechados do último ano (o de hoje ainda está pela metade).
    expect(nbsp(panel.querySelector(".panel__title")?.textContent ?? "")).toBe("Nos 4 últimos trimestres fechados entraram R$ 540,00");

    await user.selectOptions(within(panel).getByLabelText("Período"), "all");
    await user.click(within(panel).getByRole("button", { name: "Data com" }));
    table = await barsTable(panel, /Proventos por trimestre, pela data com, líquidos, tudo/);
    // O rendimento pago em dezembro de 2025 é da data com de novembro.
    expect(rowNames(table)[0]).toBe("4º trimestre de 2025");

    await user.selectOptions(within(panel).getByLabelText("Intervalo"), "year");
    await user.click(within(panel).getByRole("button", { name: "Bruto" }));
    table = await barsTable(panel, /Proventos por ano, pela data com, brutos, tudo/);
    const year = within(table).getByRole("row", { name: /^2026/ });
    // 2026 bruto: 125 + 157,58 + 140 + 45 + 150 + 90.
    expect(nbsp(year.textContent)).toContain("R$ 707,58");
    // Por ano, o último ano fechado: 2025 (pela data com, o rendimento de dezembro é de novembro).
    expect(nbsp(panel.querySelector(".panel__title")?.textContent ?? "")).toBe("Em 2025 entraram R$ 100,00");
    expect(within(panel).getByRole("button", { name: "Bruto" })).toHaveAttribute("aria-pressed", "true");
    expect(askedFor("/api/v1/income/history").at(-1)).toBe("/api/v1/income/history?interval=year&basis=record&group=total&value=gross");
  });

  it("diz quando o período escolhido não tem provento", async () => {
    serveLedger([{ pay: "2023-03-10", record: "2023-02-27", gross: 50, net: 50, asset: null, label: "OLDX11" }]);
    const { panel, user } = await openHistory();
    expect(await within(panel).findByText("Nenhum provento nesse período.")).toBeInTheDocument();
    expect(panel.querySelector(".panel__title")).toHaveTextContent("Histórico de proventos");
    await user.selectOptions(within(panel).getByLabelText("Período"), "all");
    expect(await barsTable(panel, /Proventos por mês/)).toBeInTheDocument();
    expect(panel.querySelector(".panel__title")).toHaveTextContent("Nenhum provento nos últimos 12 meses");
  });

  it("mostra o erro do servidor sem quebrar a tela", async () => {
    serveLedger();
    server.use(
      http.get("/api/v1/income/history", () =>
        HttpResponse.json({ type: "urn:prumo:error:internal", title: "Erro", status: 500, code: "internal", detail: "falhou" }, { status: 500 }),
      ),
    );
    const { panel } = await openHistory();
    expect(await within(panel).findByText(/Não consegui carregar o histórico/)).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Como a renda evoluiu?" })).toBeInTheDocument();
  });
});

describe("Renda: mapa de calor", () => {
  async function openHeatmap() {
    serveLedger();
    const opened = await openHistory();
    await opened.user.click(within(opened.panel).getByRole("button", { name: "Mapa de calor" }));
    const table = await within(opened.panel).findByRole("table", { name: /por mês e ano/ });
    return { ...opened, table };
  }

  const cellOf = (table: HTMLElement, year: string, month: number) => {
    const row = within(table).getByRole("row", { name: new RegExp(`^${year}`) });
    return within(row).getAllByRole("cell")[month - 1] as HTMLElement;
  };

  it("mostra os reais de cada mês, com o a receber marcado e a conta para o leitor de tela", async () => {
    const { table } = await openHeatmap();
    expect(table).toHaveAccessibleName("Proventos em reais por mês e ano, pela data de pagamento, líquidos");
    const november = cellOf(table, "2026", 11);
    expect(november).toHaveClass("is-upcoming", "heat-5");
    expect(nbsp(november.textContent)).toContain("R$ 240,00, dos quais R$ 90,00 a receber");
    expect(cellOf(table, "2026", 1)).toHaveClass("heat-0");
    expect(cellOf(table, "2026", 1)).toHaveTextContent("–");
    // O total do ano não entra na escala.
    const total = within(within(table).getByRole("row", { name: /^2026/ })).getAllByRole("cell")[12] as HTMLElement;
    expect(total).toHaveClass("heatmap__total", "heat-0");
    expect(nbsp(total.textContent)).toContain("R$ 680,00");
    expect(within(table).getByRole("columnheader", { name: "Total" })).toBeInTheDocument();
  });

  it("troca para DY e yield on cost, com a base e o parcial à vista", async () => {
    const { panel, table, user } = await openHeatmap();
    await user.click(within(panel).getByRole("button", { name: "DY" }));
    await waitFor(() => expect(table).toHaveAccessibleName(/^DY/));
    expect(nbsp(cellOf(table, "2026", 11).textContent)).toContain("1,20%");
    expect(nbsp(cellOf(table, "2026", 11).textContent)).toContain("do patrimônio médio de R$ 20.000,00");
    // Junho: só o ativo apagado pagou, então o DY é parcial.
    const june = cellOf(table, "2026", 6);
    expect(within(june).getByText("*")).toBeInTheDocument();
    expect(june.textContent).toContain("parcial");
    // 2025 sem foto do patrimônio: sem DY.
    expect(cellOf(table, "2025", 12).textContent).toContain("sem foto do patrimônio no mês");
    expect(within(table).getByRole("columnheader", { name: "No ano" })).toBeInTheDocument();
    const key = panel.querySelector(".heatmap__key") as HTMLElement;
    expect(within(key).getByText(/parcial: parte do provento fica fora da conta/)).toBeInTheDocument();

    await user.click(within(panel).getByRole("button", { name: "Yield on cost" }));
    await waitFor(() => expect(table).toHaveAccessibleName(/^Yield on cost/));
    expect(nbsp(cellOf(table, "2025", 12).textContent)).toContain("0,63%");
    expect(nbsp(cellOf(table, "2025", 12).textContent)).toContain("do custo médio de R$ 16.000,00");
  });

  it("segue a data e o valor escolhidos para o histórico", async () => {
    const { panel, table, user } = await openHeatmap();
    await user.click(within(panel).getByRole("button", { name: "Data com" }));
    await user.click(within(panel).getByRole("button", { name: "Bruto" }));
    await waitFor(() => expect(table).toHaveAccessibleName(/pela data com, brutos/));
    // O JCP com data com em fevereiro, bruto.
    await waitFor(() => expect(nbsp(cellOf(table, "2026", 2).textContent)).toContain("R$ 157,58"));
    expect(askedFor("/api/v1/income/heatmap").at(-1)).toBe("/api/v1/income/heatmap?basis=record&value=gross");
  });

  it("o título vira o rótulo da consulta", async () => {
    const { panel } = await openHeatmap();
    expect(panel.querySelector(".panel__title")).toHaveTextContent("Proventos por mês e ano");
    expect(within(panel).getByText("Em reais, pela data de pagamento, líquidos")).toBeInTheDocument();
  });

  it("sem provento nenhum, diz isso", async () => {
    server.use(http.get("/api/v1/income/summary", () => HttpResponse.json(sampleSummary())));
    const { panel, user } = await openHistory();
    await user.click(within(panel).getByRole("button", { name: "Mapa de calor" }));
    expect(await within(panel).findByText("Nenhum provento lançado ainda.")).toBeInTheDocument();
  });

  it("com o olho fechado, nenhum real aparece, e o DY continua", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { panel, table, user } = await openHeatmap();
    const money = /R\$\s*\d/;
    const heard = () =>
      [panel.textContent ?? "", ...Array.from(panel.querySelectorAll("[title], [aria-label]")).flatMap((e) => [e.getAttribute("title") ?? "", e.getAttribute("aria-label") ?? ""])];
    for (const text of heard()) expect(text).not.toMatch(money);
    await user.click(within(panel).getByRole("button", { name: "DY" }));
    await waitFor(() => expect(nbsp(cellOf(table, "2026", 11).textContent)).toContain("1,20%"));
    for (const text of heard()) expect(text).not.toMatch(money);
    await user.click(within(panel).getByRole("button", { name: "Barras" }));
    await barsTable(panel, /Proventos por mês/);
    for (const text of heard()) expect(text).not.toMatch(money);
  });
});

describe("Renda: ano por mês (visão do histórico)", () => {
  it("é o mapa em reais, só com os números, e segue a data e o valor escolhidos", async () => {
    serveLedger();
    const { panel, user } = await openHistory();
    await user.click(within(panel).getByRole("button", { name: "Ano por mês" }));
    const table = await within(panel).findByRole("table", { name: /^Proventos por ano e por mês, em reais, pela data de pagamento, líquidos/ });
    const year = within(table).getByRole("row", { name: /^2026/ });
    expect(nbsp(year.textContent)).toContain("R$ 240,00");
    expect(nbsp(year.textContent)).toContain("R$ 680,00");
    expect(panel.querySelector(".panel__title")).toHaveTextContent("Proventos por mês e ano");
    // Sem as escolhas que só valem para as barras ou para o mapa.
    expect(within(panel).queryByLabelText("Intervalo")).not.toBeInTheDocument();
    expect(within(panel).queryByRole("button", { name: "DY" })).not.toBeInTheDocument();

    await user.click(within(panel).getByRole("button", { name: "Bruto" }));
    expect(await within(panel).findByRole("table", { name: /pela data de pagamento, brutos/ })).toBeInTheDocument();
  });

  it("a visão escolhida é lembrada na próxima visita", async () => {
    serveLedger();
    const first = await openHistory();
    expect(within(first.panel).getByRole("button", { name: "Barras" })).toHaveAttribute("aria-pressed", "true");
    await first.user.click(within(first.panel).getByRole("button", { name: "Ano por mês" }));
    first.unmount();

    const again = await openHistory();
    expect(within(again.panel).getByRole("button", { name: "Ano por mês" })).toHaveAttribute("aria-pressed", "true");
    expect(await within(again.panel).findByRole("table", { name: /Proventos por ano e por mês/ })).toBeInTheDocument();
  });

  it("com o olho fechado, nenhum real aparece", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serveLedger();
    const { panel, user } = await openHistory();
    await user.click(within(panel).getByRole("button", { name: "Ano por mês" }));
    await within(panel).findByRole("table", { name: /Proventos por ano e por mês/ });
    expect(panel.textContent).not.toMatch(/R\$\s*\d/);
  });
});
