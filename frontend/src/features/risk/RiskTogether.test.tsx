import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, describe, expect, it } from "vitest";
import type { Risk } from "../../api/riskTypes";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { answer, asked, howToRead, openRisk, serveRisk } from "../../test/riskPages";
import { largeRisk, sampleDiversification, sampleRisk } from "../../test/riskHandlers";
import { server } from "../../test/server";
import { resetRiskWindow } from "./riskWindow";

afterEach(resetRiskWindow);

const open = () => openRisk("desempenho/risco-anda-junto");

/** O painel da matriz: aberto, sem recolher; `order` escolhe a ordem dela pelo seletor. */
async function matrixPanel(user?: ReturnType<typeof userEvent.setup>, order?: "Por grupo" | "Por peso") {
  const panel = await screen.findByRole("region", { name: "Correlação entre os ativos" });
  expect(panel.querySelector("details")).toBeNull();
  if (user && order) await user.click(within(within(panel).getByRole("group", { name: "Ordem da matriz" })).getByRole("button", { name: order }));
  return panel;
}

const averagePanel = () => screen.findByRole("region", { name: /^Em média, os pares/ });
const pairsPanel = () => screen.findByRole("region", { name: /par que mais anda junto|Nenhum par anda junto|^Os pares que mais andam juntos$/ });
const oppositePanel = () =>
  screen.findByRole("region", { name: /par que mais anda em sentido oposto|Nenhum par anda em sentido oposto|^Os pares que mais andam em sentido oposto$/ });

const follows = (a: HTMLElement, b: HTMLElement) => Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);

describe("Risco › o que anda junto", () => {
  it("do geral ao particular: a média, os pares mais juntos, os opostos e a matriz, todos abertos", async () => {
    serveRisk(sampleRisk());
    await open();
    const average = await averagePanel();
    const pairs = await pairsPanel();
    const opposite = await oppositePanel();
    const matrix = await matrixPanel();
    expect(follows(average, pairs)).toBe(true);
    expect(follows(pairs, opposite)).toBe(true);
    expect(follows(opposite, matrix)).toBe(true);
    for (const panel of [average, pairs, opposite, matrix]) {
      expect(panel.querySelector("details")).toBeNull();
      expect(panel.querySelector("[hidden]")).toBeNull();
      // Cada painel apresenta a correlação uma vez, com o termo.
      expect(within(panel).getAllByRole("button", { name: /^correlação$/i })).toHaveLength(1);
    }
    expect(within(answer() as HTMLElement).getByRole("button", { name: "correlação" })).toBeInTheDocument();
  });

  it("a média por janela, a escolhida em destaque, com a leitura dela", async () => {
    serveRisk(sampleRisk());
    await open();
    const panel = await screen.findByRole("region", { name: "Em média, os pares andam juntos 0,30 em 12 meses; em 5 anos, 0,24" });
    const rows = within(within(panel).getByRole("list", { name: "Correlação média por janela" })).getAllByRole("listitem");
    expect(rows.map((r) => r.querySelector(".risk-avg__label")?.textContent)).toEqual([
      "6 meses",
      "12 meses",
      "2 anos",
      "3 anos",
      "5 anos",
    ]);
    // Só a janela do topo da tela está marcada.
    expect(rows.filter((r) => r.getAttribute("aria-current") === "true")).toHaveLength(1);
    expect(rows[1]).toHaveAttribute("aria-current", "true");
    expect(rows[1]).toHaveTextContent("7 ativos, 21 pares");
    const reading = howToRead(panel);
    expect(reading.yours).toBe(
      "Em média, os ativos andam em parte juntos: num pregão em que um sobe ou cai, os outros tendem a ir para o mesmo lado, mas nem sempre. Em 12 meses andam mais juntos do que em 5 anos (0,30 contra 0,24).",
    );
    expect(reading.scale).toMatch(/^Vai de −1 a 1\./);
  });

  it("os pares que mais andam juntos, em texto, com a força em palavras e a leitura do primeiro", async () => {
    serveRisk(sampleRisk());
    await open();
    const panel = await screen.findByRole("region", { name: "HGLG11 e BTLG11 são o par que mais anda junto (0,71)" });
    expect(panel).toHaveAccessibleDescription("Os pares com a maior correlação em 12 meses");
    const pairs = within(within(panel).getByRole("list")).getAllByRole("listitem");
    expect(pairs).toHaveLength(8);
    expect(pairs[0]).toHaveTextContent("HGLG11 e BTLG110,71andam juntos fortemente");
    expect(pairs[6]).toHaveTextContent("KNRI11 e MXRF110,35andam juntos fracamente");
    expect(pairs[7]).toHaveTextContent("HGLG11 e MXRF110,33andam juntos fracamente");
    const reading = howToRead(panel);
    expect(reading.yours).toBe(
      "HGLG11 e BTLG11 vão para o mesmo lado na grande maioria dos pregões (0,71): no sobe e desce, contam quase como um ativo só.",
    );
    // O "como ler" explica as palavras que a lista usa.
    expect(reading.scale).toMatch(/de 0,7 para cima, fortemente; de 0,4 a 0,7, moderadamente; de 0,2 a 0,4, fracamente/);
  });

  it("os pares opostos da janela, e a leitura diz quando nenhum anda em sentido oposto de fato", async () => {
    serveRisk(sampleRisk());
    await open();
    const lowest = sampleDiversification().windows[1]?.lowest_pairs ?? [];
    const panel = await screen.findByRole("region", { name: "Nenhum par anda em sentido oposto: o menor valor é −0,04" });
    expect(panel).toHaveAccessibleDescription("Os pares com a menor correlação em 12 meses; abaixo de zero, andam em sentido oposto");
    const pairs = within(within(panel).getByRole("list")).getAllByRole("listitem");
    expect(pairs).toHaveLength(lowest.length);
    expect(pairs[0]).toHaveTextContent(`${lowest[0]?.a_label} e ${lowest[0]?.b_label}`);
    expect(howToRead(panel).yours).toBe(
      "Nenhum par anda em sentido oposto de forma clara: o menor valor, −0,04 (TRXF11 e BTC), fica perto de zero, que é andar sem relação.",
    );
  });

  it("trocar a janela do topo muda o destaque e os pares, sem pedir de novo a diversificação", async () => {
    serveRisk((window) => sampleRisk(window as Risk["window"]));
    const { user } = await open();
    await screen.findByRole("list", { name: "Correlação média por janela" });
    await user.click(screen.getByRole("button", { name: "5 anos" }));
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: /^Em média, os pares andam juntos .* em 5 anos; em 12 meses, / })).toBeInTheDocument(),
    );
    const rows = within(screen.getByRole("list", { name: "Correlação média por janela" })).getAllByRole("listitem");
    expect(rows[4]).toHaveAttribute("aria-current", "true");
    expect(asked.filter((path) => path === "/api/v1/risk/diversification")).toHaveLength(1);
    expect(asked).toContain("/api/v1/risk?window=60m");
    // A resposta do topo acompanha a janela.
    expect(answer()).toHaveTextContent(/^Em 5 anos, os ativos andam em parte juntos: a correlação média dos pares é 0,24/);
  });

  it("sem par com pregões bastantes, diz do que precisa", async () => {
    const data = sampleDiversification();
    const base = sampleRisk();
    serveRisk(
      { ...base, correlation: { asset_ids: [], values: [], top_pairs: [] } },
      { ...data, windows: data.windows.map((w) => ({ ...w, average: null, assets: 1, pairs: 0, lowest_pairs: [] })) },
    );
    await open();
    const panel = await screen.findByRole("region", { name: "A correlação média dos pares, por janela" });
    expect(within(panel).getByText(/dois ativos que tenham pelo menos 60 pregões em comum/)).toBeInTheDocument();
    const opposite = screen.getByRole("region", { name: "Os pares que mais andam em sentido oposto" });
    expect(within(opposite).getByText(/dois ativos que tenham pelo menos 60 pregões em comum/)).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: "Os pares que mais andam juntos" })).toHaveTextContent(
      "Aparecem com dois ativos que tenham pelo menos 60 pregões",
    );
    const correlation = await matrixPanel();
    expect(correlation).toHaveTextContent("A correlação precisa de dois ativos com pelo menos 60 pregões");
    // Sem número, nenhum painel inventa "O seu número"; o que mede e como ler continuam.
    for (const one of [panel, opposite, correlation]) {
      const reading = howToRead(one);
      expect(reading.yours).toBeNull();
      expect(reading.measures).not.toBeNull();
    }
    expect(answer()).toBeNull();
  });

  it("ativo com poucos pregões fica fora da matriz, e ela diz qual", async () => {
    const base = sampleRisk();
    const btc = base.assets[7];
    if (!btc) throw new Error("fixture");
    serveRisk({
      ...base,
      assets: [...base.assets.slice(0, 7), { ...btc, in_correlation: false }],
    });
    await open();
    expect(await matrixPanel()).toHaveTextContent("Fora da matriz, com menos de 60 pregões na janela: BTC");
  });

  it("par sem relação: o título diz que nenhum anda em sentido oposto e o menor valor", async () => {
    const data = sampleDiversification();
    serveRisk(sampleRisk(), {
      ...data,
      windows: data.windows.map((w) => ({
        ...w,
        lowest_pairs: w.lowest_pairs.map((p, i) => ({ ...p, value: 0.02 + i / 10 })),
      })),
    });
    await open();
    await screen.findByRole("region", { name: "Nenhum par anda em sentido oposto: o menor valor é 0,02" });
  });

  it("erro da diversificação: diz e deixa tentar de novo, sem derrubar os pares nem a matriz", async () => {
    serveRisk(sampleRisk(), "error");
    const { user } = await open();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByRole("heading", { name: "Não consegui carregar a diversificação" })).toBeInTheDocument();
    // Os pares e a matriz, que vêm do risco da janela, seguem na tela; a resposta do topo diz só o par.
    expect(await pairsPanel()).toBeInTheDocument();
    expect(await matrixPanel()).toBeInTheDocument();
    expect(answer()).toHaveTextContent("Em 12 meses, o par que mais anda junto é HGLG11 e BTLG11 (0,71).");
    server.use(http.get("/api/v1/risk/diversification", () => HttpResponse.json(sampleDiversification())));
    await user.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    await screen.findByRole("list", { name: "Correlação média por janela" });
    await waitFor(() => expect(answer()).toHaveTextContent(/a correlação média dos pares é 0,30/));
  });

  it("nenhum dos painéis usa cor de bom ou ruim: o sinal e a palavra dizem", async () => {
    serveRisk(sampleRisk());
    await open();
    for (const panel of [await averagePanel(), await pairsPanel(), await oppositePanel()]) {
      expect(panel.innerHTML).not.toMatch(/--success|--danger|is-up|is-down|tone-/);
    }
  });
});

describe("Risco › a matriz de correlação", () => {
  it("é uma tabela com os números, aberta, e destaca os pares que mais andam juntos", async () => {
    serveRisk(sampleRisk());
    const { user } = await open();
    // Na ordem do peso (a do servidor), as colunas ficam onde estavam.
    const panel = await matrixPanel(user, "Por peso");
    expect(panel).toHaveAccessibleDescription("7 ativos, do maior peso para o menor");
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}risco.correlacao`)).toBe("peso");
    const table = within(panel).getByRole("table", { name: /Correlação dos retornos diários entre os ativos/ });
    expect(within(table).getAllByRole("columnheader")).toHaveLength(7);
    const row = within(table).getByRole("row", { name: /^HGLG11/ });
    const cells = within(row).getAllByRole("cell");
    expect(cells[0]).toHaveTextContent("0,31");
    expect(cells[1]).toHaveTextContent("1");
    expect(cells[3]).toHaveTextContent("0,71");
    expect(cells[3]).toHaveTextContent("entre os que mais andam juntos");
    expect(cells[3]).toHaveClass("is-pos", "is-top");
    expect(cells[3]).toHaveAttribute("title", "HGLG11 e BTLG11: 0,71, andam juntos fortemente");
    const btc = within(table).getByRole("row", { name: /^BTC/ });
    expect(within(btc).getAllByRole("cell")[4]).toHaveTextContent("−0,04");
    expect(within(btc).getAllByRole("cell")[4]).toHaveClass("is-neg");
    // A tinta é um cinza só (cor de índice nenhuma): liso quando andam juntos, listrado no sentido oposto.
    expect((cells[3] as HTMLElement).style.getPropertyValue("--heat")).toBe("50%");
    // Os oito pares do painel de cima levam o contorno na matriz.
    expect(table.querySelectorAll(".corr__cell.is-top")).toHaveLength(16);
    // A matriz pequena não é densa.
    expect(table).not.toHaveClass("corr--dense");
  });

  it("abre por grupo: quem anda junto fica lado a lado, e a escolha da ordem é lembrada", async () => {
    serveRisk(sampleRisk());
    const { user } = await open();
    const panel = await matrixPanel();
    expect(panel).toHaveAccessibleDescription(
      "7 ativos; quem anda junto fica lado a lado, e os grupos viram blocos perto da diagonal",
    );
    const group = within(panel).getByRole("group", { name: "Ordem da matriz" });
    expect(within(group).getByRole("button", { name: "Por grupo" })).toHaveAttribute("aria-pressed", "true");
    const table = within(panel).getByRole("table", { name: /Correlação dos retornos diários/ });
    const rows = within(table).getAllByRole("rowheader").map((cell) => cell.textContent);
    // Os FIIs, que andam juntos, num trecho só; o BTC, que não anda com ninguém, numa ponta.
    const fiis = ["HGLG11", "KNRI11", "BTLG11", "TRXF11", "MXRF11"].map((name) => rows.indexOf(name));
    expect(Math.max(...fiis) - Math.min(...fiis)).toBe(4);
    expect([0, rows.length - 1]).toContain(rows.indexOf("BTC"));
    // O par mais forte fica colado.
    expect(Math.abs(rows.indexOf("HGLG11") - rows.indexOf("BTLG11"))).toBe(1);
    // As colunas seguem a mesma ordem das linhas, e o número continua o do par.
    const columns = within(table).getAllByRole("columnheader").map((cell) => cell.textContent);
    expect(columns).toEqual(rows);
    const hglg = within(table).getByRole("row", { name: /^HGLG11/ });
    expect(within(hglg).getAllByRole("cell")[columns.indexOf("BTLG11")]).toHaveTextContent("0,71");
    await user.click(within(group).getByRole("button", { name: "Por peso" }));
    expect(within(within(table).getAllByRole("row")[1] as HTMLElement).getByRole("rowheader")).toHaveTextContent("ITSA4");
  });

  it("a régua da tinta fica em cima da matriz, sempre à vista, e “O seu número” conta os pares por faixa", async () => {
    serveRisk(sampleRisk());
    const { user } = await open();
    const panel = await matrixPanel();
    const reading = howToRead(panel);
    expect(reading.yours).toBe(
      "Dos 21 pares, 14 andam juntos (0,2 ou mais), 1 deles fortemente (0,7 ou mais); 7 não têm relação clara e nenhum anda em sentido oposto (−0,2 ou menos).",
    );
    // A régua é a legenda da matriz: uma só, antes da tabela (junto do dado), fora do "Como ler".
    const scale = panel.querySelector(".corr-scale");
    const table = within(panel).getByRole("table");
    expect(scale).toHaveAttribute("aria-hidden", "true");
    expect(panel.querySelectorAll(".corr-scale")).toHaveLength(1);
    expect(scale?.closest(".how-to-read")).toBeNull();
    expect((scale as Element).compareDocumentPosition(table) & Node.DOCUMENT_POSITION_FOLLOWING).not.toBe(0);
    expect(scale).toHaveTextContent("−1 sentidos opostos0 sem relação1 juntos");
    expect(reading.scale).toMatch(/lisa quando os dois andam juntos, listrada quando andam em sentidos opostos/);
    // Desligado o "Como ler", a frase sai e a régua fica: legenda não é explicação. O método continua no ⓘ.
    await user.click(screen.getByRole("button", { name: "Como ler" }));
    expect(panel.querySelector(".corr-scale")).not.toBeNull();
    expect(panel.querySelector(".how-to-read")).not.toHaveTextContent("A tinta fica mais forte");
    await user.click(within(panel).getByRole("button", { name: "Como se calcula a correlação" }));
    expect(within(panel).getAllByRole("status").some((tip) => /listrada quando andam em sentidos opostos/.test(tip.textContent ?? ""))).toBe(true);
  });

  it("carteira grande: a matriz fica densa, com o nome das colunas inteiro", async () => {
    serveRisk((window) => largeRisk(window as Risk["window"]));
    const { user } = await open();
    await matrixPanel(user, "Por peso");
    const table = await screen.findByRole("table", { name: /Correlação dos retornos diários/ });
    expect(table).toHaveClass("corr--dense");
    expect(within(table).getAllByRole("columnheader")).toHaveLength(34);
    expect(within(table).getByRole("columnheader", { name: "Tesouro Prefixado 2031" })).toBeInTheDocument();
    expect(within(table).getByRole("rowheader", { name: "Tesouro IPCA+ 2045" })).toBeInTheDocument();
    // Simétrica, com 1 na diagonal.
    const rows = within(table).getAllByRole("row").slice(1);
    const cell = (r: number, c: number) => within(rows[r] as HTMLElement).getAllByRole("cell")[c];
    expect(cell(3, 3)).toHaveTextContent("1");
    expect(cell(2, 17)?.textContent).toBe(cell(17, 2)?.textContent);
  });

  it("o leitor de tela anda pela matriz com o nome das duas pontas", async () => {
    serveRisk(sampleRisk());
    await open();
    await matrixPanel();
    const table = await screen.findByRole("table", { name: /Correlação dos retornos diários/ });
    expect(within(table).getByRole("rowheader", { name: "ITSA4" })).toBeInTheDocument();
    expect(within(table).getByRole("columnheader", { name: "BTC" })).toBeInTheDocument();
  });
});
