import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { screen, waitFor, within } from "@testing-library/react";
import { delay, http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { BenchmarkObjective } from "../../api/benchmarkTypes";
import { MASK_BRL } from "../../lib/money";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { emptyWindow, fakeBenchmarks, sampleBenchmark, sampleBenchmarkList, sampleWindow, WINDOW_KEYS } from "../../test/benchmarkHandlers";
import { samplePlan } from "../../test/fixtures";
import { fakeObjectives, sampleIncomeObjective } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { addMonths, todayIso } from "./benchmarkStory";
import { server } from "../../test/server";

/*
 * O objetivo "ganhar de um índice" nas três telas (telas-e): a faixa e a
 * conquista em Objetivos, a folha de criar e editar, e a visão 8 em
 * Estratégias. Os números vêm do exemplo de benchmarkHandlers.
 */

const achievement = { at: "2026-09-01", index_code: "ipca" as const, index_label: "IPCA", rule: "spread" as const, value: 6, window: "36m" as const, from: "2023-08-31", to: "2026-08-31", portfolio_return_percent: 41.8, target_return_percent: 40.6, excess_percent: 0.85 };

function ipcaAchieved(): BenchmarkObjective {
  return sampleBenchmark({
    id: "b-ipca",
    index_code: "ipca",
    index_label: "IPCA",
    rule: "spread",
    value: 6,
    main_window: "36m",
    status: "achieved",
    achieved_at: "2026-09-01",
    achievement,
  });
}

function setup(benchmarks: BenchmarkObjective[], path = "planejar/objetivos") {
  const fake = fakeBenchmarks(benchmarks);
  server.use(...fakeObjectives([]).handlers, ...fake.handlers);
  const rendered = renderApp(path);
  return { ...rendered, fake };
}

async function openObjectives(benchmarks: BenchmarkObjective[]) {
  const out = setup(benchmarks);
  await screen.findByRole("heading", { name: "Para onde a carteira vai?", level: 1 });
  return out;
}

describe("Ganhar de um índice em Objetivos", () => {
  it("a faixa traz o placar, a sombra, a conta para frente e as seis janelas", async () => {
    await openObjectives([sampleBenchmark()]);
    const band = await screen.findByRole("article", { name: "Ganhar de 110% do CDI" });
    expect(within(band).getByText("2,16% abaixo")).toBeInTheDocument();
    expect(within(band).getByText(/R\$\s2\.708,43 a menos/)).toBeInTheDocument();
    expect(within(band).getByText(/a carteira precisa render \+15,08% nos próximos 12 meses/)).toBeInTheDocument();
    const table = within(band).getByRole("table", { name: /^As seis janelas/ });
    const [first, , , sixty, start, ...rest] = within(table).getAllByRole("row").slice(1);
    expect(rest).toHaveLength(WINDOW_KEYS.length - 5);
    expect(within(first as HTMLElement).getByRole("rowheader")).toHaveTextContent("12 meses (principal)");
    expect(within(sixty as HTMLElement).getByText(/A carteira começa em 10\/03\/2023/)).toBeInTheDocument();
    expect(within(start as HTMLElement).getByText("empate")).toBeInTheDocument();
    const strategies = within(band).getByRole("link", { name: /Estratégias deste objetivo/ });
    expect(strategies).toHaveAttribute("href", "#/planejar/estrategias?objetivo=b-1");
    expect(strategies).toHaveClass("btn--ghost");
    expect(screen.getByText(/Contra os índices, a carteira está acima de 0 de 1 alvo/)).toBeInTheDocument();
  });

  it("o objetivo conquistado vira conquista, com aquele dia e hoje lado a lado", async () => {
    await openObjectives([ipcaAchieved()]);
    const card = await screen.findByRole("article", { name: "Conquista: Ganhar do IPCA + 6% ao ano" });
    expect(within(card).getByText("Naquele dia")).toBeInTheDocument();
    expect(within(card).getByText("0,85% acima")).toBeInTheDocument();
    expect(within(card).getByText("Hoje")).toBeInTheDocument();
    expect(within(card).getByText(/A conquista fica/)).toBeInTheDocument();
    expect(screen.queryByRole("article", { name: "Ganhar do IPCA + 6% ao ano" })).not.toBeInTheDocument();
    expect(within(card).getByText(/conquistado no fechamento de ago\/2026/)).toBeInTheDocument();
  });

  it("trocar o alvo de uma conquista apaga a conquista e volta para em andamento (E-1)", async () => {
    const { user, fake } = await openObjectives([ipcaAchieved()]);
    const card = await screen.findByRole("article", { name: "Conquista: Ganhar do IPCA + 6% ao ano" });
    await user.click(within(card).getByRole("button", { name: "Editar objetivo: Ganhar do IPCA + 6% ao ano" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/Trocar o valor ou a janela apaga a conquista/)).toBeInTheDocument();
    const value = within(dialog).getByRole("textbox", { name: "Acima do índice" });
    await user.clear(value);
    await user.type(value, "15");
    await user.click(within(dialog).getByRole("button", { name: "Salvar alterações" }));
    await waitFor(() => expect(fake.requests.find((r) => r.method === "PATCH")?.body).toEqual({ value: 15, main_window: "36m" }));
    expect(await screen.findByRole("article", { name: "Ganhar do IPCA + 15% ao ano" })).toBeInTheDocument();
    expect(screen.queryByRole("article", { name: /^Conquista:/ })).not.toBeInTheDocument();
  });

  it("carteira nova: diz quando cada janela fecha, sem número inventado", async () => {
    const young = sampleBenchmark({
      series_start: "2026-03-10",
      windows: [
        emptyWindow("12m", "short", "2025-12-06"),
        emptyWindow("24m", "short", "2024-12-06"),
        emptyWindow("36m", "short", "2023-12-06"),
        emptyWindow("60m", "short", "2021-12-06"),
        sampleWindow({ window: "since_start", from: "2026-03-10", days: 271 }),
        emptyWindow("since_created", "short"),
      ],
    });
    await openObjectives([young]);
    const band = await screen.findByRole("article", { name: "Ganhar de 110% do CDI" });
    expect(within(band).getByText(/A janela de 12 meses fecha em 10\/03\/2027\./)).toBeInTheDocument();
    expect(within(band).getByText(/Até agora, desde o começo/)).toBeInTheDocument();
  });

  it("índice sem dado na janela: diz o motivo e até quando há dado", async () => {
    const sp = sampleBenchmark({
      id: "b-sp",
      index_code: "sp500_brl",
      index_label: "S&P 500 em reais",
      rule: "spread",
      value: 0,
      main_window: "since_start",
      windows: WINDOW_KEYS.map((key) => (key === "since_start" ? { ...emptyWindow(key, "no_index"), index_as_of: "2026-12-04" } : sampleWindow({ window: key }))),
      break_even: { ...sampleBenchmark().break_even, reason: "no_forward_path", rest_needed_percent: null, target_12m_percent: null },
    });
    await openObjectives([sp]);
    const band = await screen.findByRole("article", { name: "Ganhar do S&P 500 em reais" });
    expect(within(band).getByText("Sem placar desde o começo da carteira:")).toBeInTheDocument();
    expect(within(band).getByText(/não existe projeção pública dele/)).toBeInTheDocument();
  });

  it("cria pela folha: escolhe o índice, a regra, o valor e a janela", async () => {
    const { user, fake } = await openObjectives([]);
    await user.click(await screen.findByRole("button", { name: "Novo objetivo" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo objetivo" });
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "O que medir" }), "benchmark");
    expect(within(dialog).getByText(/Compara a rentabilidade da carteira com a de um índice/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("radio", { name: /O CDI mais uma taxa ao ano/ }));
    expect(within(dialog).getByRole("textbox", { name: "Acima do índice" })).toHaveValue("0");
    await user.click(within(dialog).getByRole("radio", { name: /Um percentual do CDI/ }));
    const value = within(dialog).getByRole("textbox", { name: "Percentual do CDI" });
    await user.clear(value);
    await user.click(within(dialog).getByRole("button", { name: "Criar objetivo" }));
    expect(within(dialog).getByRole("alert")).toHaveTextContent("Diga o percentual, por exemplo 110.");
    await user.type(value, "400");
    expect(within(dialog).getByRole("alert")).toHaveTextContent("Use um percentual entre 1% e 300% do CDI.");
    await user.clear(value);
    await user.type(value, "110");
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Janela principal" }), "since_start");
    expect(within(dialog).getByText(/Você vai acompanhar a carteira contra/).closest("output")).toHaveTextContent(
      "Você vai acompanhar a carteira contra 110% do CDI, olhando desde o começo da carteira.",
    );
    await user.click(within(dialog).getByRole("button", { name: "Criar objetivo" }));
    await waitFor(() => expect(fake.requests.find((r) => r.method === "POST")?.body).toEqual({ index_code: "cdi", rule: "percent_of", value: 110, main_window: "since_start" }));
    expect(await screen.findByRole("article", { name: "Ganhar de 110% do CDI" })).toBeInTheDocument();
  });

  it("outro índice: a regra fica fixa em taxa ao ano e o valor começa no próprio índice", async () => {
    // A carteira tem um mês de cota: a janela de 60 meses ainda não fecha (aviso, não bloqueia).
    const { user, fake } = await openObjectives([sampleBenchmark({ series_start: addMonths(todayIso(), -1) })]);
    await user.click(await screen.findByRole("button", { name: "Novo objetivo" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo objetivo" });
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "O que medir" }), "benchmark");
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Índice" }), "ipca");
    expect(within(dialog).queryByRole("radio")).not.toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Acima do índice" })).toHaveValue("6");
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Índice" }), "ibov");
    expect(within(dialog).getByRole("textbox", { name: "Acima do índice" })).toHaveValue("0");
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Janela principal" }), "60m");
    expect(within(dialog).getByText(/a janela de 60 meses só fecha em/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Criar objetivo" }));
    await waitFor(() => expect(fake.requests.find((r) => r.method === "POST")?.body).toEqual({ index_code: "ibov", rule: "spread", value: 0, main_window: "60m" }));
  });

  it("edita só o valor e a janela; remove com confirmação", async () => {
    const { user, fake } = await openObjectives([sampleBenchmark()]);
    const band = await screen.findByRole("article", { name: "Ganhar de 110% do CDI" });
    await user.click(within(band).getByRole("button", { name: "Editar objetivo: Ganhar de 110% do CDI" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/O índice e a regra não mudam/)).toBeInTheDocument();
    const value = within(dialog).getByRole("textbox", { name: "Percentual do CDI" });
    await user.clear(value);
    await user.type(value, "120");
    await user.click(within(dialog).getByRole("button", { name: "Salvar alterações" }));
    await waitFor(() => expect(fake.requests.find((r) => r.method === "PATCH")?.body).toEqual({ value: 120, main_window: "12m" }));
    const renamed = await screen.findByRole("article", { name: "Ganhar de 120% do CDI" });
    await user.click(within(renamed).getByRole("button", { name: "Remover objetivo: Ganhar de 120% do CDI" }));
    const confirm = within(renamed).getByRole("group", { name: "Confirmar remoção: Ganhar de 120% do CDI" });
    await user.click(within(confirm).getByRole("button", { name: "Manter" }));
    expect(within(renamed).queryByRole("group")).not.toBeInTheDocument();
    await user.click(within(renamed).getByRole("button", { name: "Remover objetivo: Ganhar de 120% do CDI" }));
    await user.click(within(renamed).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(fake.requests.some((r) => r.method === "DELETE")).toBe(true));
    await waitFor(() => expect(screen.queryByRole("article", { name: "Ganhar de 120% do CDI" })).not.toBeInTheDocument());
  });

  it("com o olho fechado, nenhum R$ da sombra aparece", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    await openObjectives([sampleBenchmark(), ipcaAchieved()]);
    const band = await screen.findByRole("article", { name: "Ganhar de 110% do CDI" });
    expect(band.textContent ?? "").not.toMatch(/R\$\s*\d/);
    expect(within(band).getAllByText(MASK_BRL).length).toBeGreaterThan(0);
    const card = screen.getByRole("article", { name: "Conquista: Ganhar do IPCA + 6% ao ano" });
    expect(card.textContent ?? "").not.toMatch(/R\$\s*\d/);
  });
});

describe("As seis janelas: ordenar (inventário 38)", () => {
  const STORAGE_ID = "prumo.sort.v1.objetivos.janelas";
  const ipca = () => sampleBenchmark({ id: "b-2", index_code: "ipca", index_label: "IPCA", rule: "spread", value: 6, main_window: "36m" });
  /** As janelas na ordem da tabela, pela chave de cada linha. */
  const windowsOf = (table: HTMLElement) => [...table.querySelectorAll("tbody tr")].map((row) => row.getAttribute("data-key"));
  const tableOf = (name: string) => within(screen.getByRole("article", { name })).getByRole("table", { name: /^As seis janelas/ });
  const DEFAULT = ["12m", "24m", "36m", "60m", "since_start", "since_created"];

  it("abre da janela mais curta à mais longa; ordenar uma faixa reordena a outra, e a principal se move com a ordem", async () => {
    const { user } = await openObjectives([sampleBenchmark(), ipca()]);
    const cdi = await screen.findByRole("article", { name: "Ganhar de 110% do CDI" });
    expect(windowsOf(tableOf("Ganhar de 110% do CDI"))).toEqual(DEFAULT);
    expect(within(cdi).getByRole("combobox", { name: "Ordenar por" })).toHaveDisplayValue("Janela (padrão)");
    expect(within(cdi).getByRole("button", { name: /^Sentido: Da mais curta à mais longa/ })).toBeInTheDocument();

    await user.click(within(cdi).getByRole("button", { name: "Ordenar por Excesso" }));
    expect(windowsOf(tableOf("Ganhar de 110% do CDI"))).toEqual(["36m", "since_start", "since_created", "24m", "12m", "60m"]);
    expect(windowsOf(tableOf("Ganhar do IPCA + 6% ao ano"))).toEqual(["36m", "since_start", "since_created", "24m", "12m", "60m"]);
    expect(window.localStorage.getItem(STORAGE_ID)).toBe('{"by":"excess","dir":"desc"}');
    // A principal (12 meses) continua marcada pelo nome, no lugar que a ordem deu.
    const main = tableOf("Ganhar de 110% do CDI").querySelector('tr[data-key="12m"]') as HTMLElement;
    expect(main).toHaveClass("is-marked");
    expect(within(main).getByRole("rowheader")).toHaveTextContent("12 meses (principal)");
  });

  it("um Ordenar por só, na primeira faixa de índice, com os campos de todas; o cabeçalho de qualquer faixa muda a mesma ordem", async () => {
    const { user } = await openObjectives([sampleBenchmark(), ipca()]);
    const cdi = await screen.findByRole("article", { name: "Ganhar de 110% do CDI" });
    const other = screen.getByRole("article", { name: "Ganhar do IPCA + 6% ao ano" });
    expect(within(other).queryByRole("combobox", { name: "Ordenar por" })).not.toBeInTheDocument();
    const select = within(cdi).getByRole("combobox", { name: "Ordenar por" });
    // O alvo e o índice mudam de nome de uma faixa para a outra: no seletor, o nome comum.
    expect(within(select).getAllByRole("option").map((o) => o.textContent)).toEqual([
      "Janela (padrão)",
      "Período",
      "Carteira",
      "Alvo",
      "Índice",
      "Excesso",
      "Ao ano",
      "% do CDI",
      "Resultado",
      "Em reais",
    ]);
    await user.click(within(other).getByRole("button", { name: "Ordenar por Excesso" }));
    expect(select).toHaveDisplayValue("Excesso");
    expect(within(cdi).getByText("Ordenado por Excesso, maior primeiro.")).toBeInTheDocument();
    expect(windowsOf(tableOf("Ganhar de 110% do CDI"))).toEqual(["36m", "since_start", "since_created", "24m", "12m", "60m"]);
    // Cada tabela diz a ordem com o nome da sua coluna.
    await user.selectOptions(select, "Alvo");
    expect(tableOf("Ganhar do IPCA + 6% ao ano")).toHaveAccessibleName(/Ordenada por IPCA \+ 6% ao ano, maior primeiro\./);
    expect(tableOf("Ganhar de 110% do CDI")).toHaveAccessibleName(/Ordenada por 110% do CDI, maior primeiro\./);
  });

  it("% do CDI só existe no CDI: a faixa do IPCA fica no padrão e a ordem continua lembrada", async () => {
    const { user } = await openObjectives([sampleBenchmark(), ipca()]);
    const cdi = await screen.findByRole("article", { name: "Ganhar de 110% do CDI" });
    await user.click(within(cdi).getByRole("button", { name: "Ordenar por % do CDI" }));
    expect(windowsOf(tableOf("Ganhar de 110% do CDI"))).toEqual(["36m", "since_start", "24m", "since_created", "12m", "60m"]);
    expect(windowsOf(tableOf("Ganhar do IPCA + 6% ao ano"))).toEqual(DEFAULT);
    expect(window.localStorage.getItem(STORAGE_ID)).toBe('{"by":"percent_of_index","dir":"desc"}');
  });

  it("Resultado ordena pelo veredito escrito, sem cor sozinha; nenhuma opção leva R$", async () => {
    const { user } = await openObjectives([sampleBenchmark()]);
    const cdi = await screen.findByRole("article", { name: "Ganhar de 110% do CDI" });
    await user.selectOptions(within(cdi).getByRole("combobox", { name: "Ordenar por" }), "Resultado");
    expect(windowsOf(tableOf("Ganhar de 110% do CDI"))).toEqual(["12m", "24m", "since_created", "since_start", "36m", "60m"]);
    expect(within(cdi).getByRole("button", { name: /^Sentido: Abaixo do alvo primeiro/ })).toBeInTheDocument();
    const options = within(within(cdi).getByRole("combobox", { name: "Ordenar por" })).getAllByRole("option").map((o) => o.textContent);
    expect(options.some((o) => o?.includes("R$"))).toBe(false);
    expect(options).toContain("Em reais");
  });

  it("a ordem vale também em Estratégias › Placar, visão Tabela", async () => {
    window.localStorage.setItem(STORAGE_ID, '{"by":"shadow","dir":"asc"}');
    const { user } = setup([sampleBenchmark()], "planejar/estrategias?objetivo=b-1");
    await screen.findByRole("heading", { name: "Como chegar lá?", level: 1 });
    await user.click(await screen.findByRole("button", { name: "Tabela" }));
    const table = screen.getByRole("table", { name: /^As seis janelas\. Ordenada por Em reais, menor primeiro\./ });
    expect(windowsOf(table)).toEqual(["12m", "24m", "since_created", "since_start", "36m", "60m"]);
  });
});

describe("Ganhar de um índice em Estratégias (visão 8)", () => {
  async function openStrategies(benchmarks: BenchmarkObjective[], id = "b-1") {
    const out = setup(benchmarks, `planejar/estrategias?objetivo=${id}`);
    await screen.findByRole("heading", { name: "Como chegar lá?", level: 1 });
    return out;
  }

  it("os quatro painéis, com o placar em gráfico ou tabela", async () => {
    const { user } = await openStrategies([sampleBenchmark()]);
    expect(await screen.findByText("A carteira ficou 2,16% abaixo de 110% do CDI nos últimos 12 meses.")).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: /^Acima de 110% do CDI em 1 das 5 janelas com placar/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: /você tem R\$\s2,7\smil a menos/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: /o resto da carteira \(Treasuries incluídos\) precisa render \+14,83%/ })).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: /os outros índices ficaram acima de 110% do CDI/ })).toBeInTheDocument();
    expect(screen.getByText(/Não é recomendação/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Tabela" }));
    expect(screen.getByRole("table", { name: /^As seis janelas/ })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Por janela" }));
    expect(screen.getAllByRole("rowheader").some((cell) => cell.textContent?.startsWith("12 meses"))).toBe(true);
  });

  it("carteira-sombra, retorno para empatar e frequência ordenam pela coluna, cada uma com a sua ordem (inventário 39 a 41)", async () => {
    const { user } = await openStrategies([sampleBenchmark()]);
    const keys = (table: HTMLElement) => [...table.querySelectorAll("tbody tr")].map((row) => row.getAttribute("data-key"));

    const shadow = await screen.findByRole("table", { name: /^Patrimônio na base, carteira-sombra e patrimônio hoje, por janela\. Ordenada por Janela, da mais curta à mais longa\./ });
    expect(keys(shadow)).toEqual(["12m", "24m", "36m", "since_start", "since_created"]);
    await user.click(within(shadow).getByRole("button", { name: "Patrimônio na base" }));
    expect(keys(shadow)).toEqual(["since_created", "12m", "24m", "36m", "since_start"]);
    expect(window.localStorage.getItem("prumo.sort.v1.estrategias.sombra")).toBe('{"by":"start","dir":"desc"}');

    const catchUp = screen.getByRole("table", { name: /^Retorno para empatar, por janela/ });
    await user.click(within(catchUp).getByRole("button", { name: "Precisa render nos próximos 12 meses" }));
    // A janela sem conta (60 meses, curta) fica no fim nos dois sentidos; o empate mantém a ordem das janelas.
    expect(keys(catchUp)).toEqual(["12m", "24m", "36m", "since_start", "since_created", "60m"]);
    await user.click(within(catchUp).getByRole("button", { name: "Precisa render nos próximos 12 meses" }));
    expect(keys(catchUp)).toEqual(["since_created", "12m", "24m", "36m", "since_start", "60m"]);
    expect(window.localStorage.getItem("prumo.sort.v1.estrategias.empatar")).toBe('{"by":"catch_up","dir":"asc"}');
    // A ordem da sombra não mudou com a outra tabela.
    expect(keys(shadow)).toEqual(["since_created", "12m", "24m", "36m", "since_start"]);

    const history = await screen.findByRole("table", { name: /^Frequência histórica dos outros índices/ });
    const panel = history.closest(".panel") as HTMLElement;
    expect(within(panel).getByRole("combobox", { name: "Ordenar por" })).toHaveDisplayValue("Padrão: na ordem do grupo");
    const before = keys(history);
    const groups = (list: Array<string | null>) => list.map((key) => key?.split("-")[0]);
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "Acima do alvo");
    const after = keys(history);
    // Agrupar é estrutura: os grupos ficam no lugar, e a ordem vale dentro de cada um.
    expect(groups(after)).toEqual(groups(before));
    const first = before[0]?.split("-")[0];
    expect(after.slice(0, 3)).toEqual([`${first}-60`, `${first}-36`, `${first}-12`]);
    expect(window.localStorage.getItem("prumo.sort.v1.estrategias.frequencia")).toBe('{"by":"above","dir":"desc"}');
  });

  it("a taxa da Renda Fixa em % do CDI vira taxa ao ano no pedido", async () => {
    const { user, fake } = await openStrategies([sampleBenchmark()]);
    const field = await screen.findByRole("textbox", { name: "Taxa da Renda Fixa" });
    await user.clear(field);
    await user.type(field, "400{Enter}");
    expect(screen.getByText("Use entre 0% e 300% do CDI.")).toBeInTheDocument();
    await user.clear(field);
    await user.type(field, "90{Enter}");
    await waitFor(() => expect(fake.requests.some((r) => r.method === "GET" && r.body === "11.34")).toBe(true));
    await user.click(await screen.findByRole("button", { name: "Voltar ao padrão" }));
    await waitFor(() => expect(field).toHaveValue("100"));
  });

  it("o Ibovespa não tem conta para frente; o conquistado aparece no seletor", async () => {
    const ibov = sampleBenchmark({
      id: "b-ibov",
      index_code: "ibov",
      index_label: "Ibovespa",
      rule: "spread",
      value: 0,
      break_even: { ...sampleBenchmark().break_even, reason: "no_forward_path", rest_needed_percent: null, target_12m_percent: null },
      windows: sampleBenchmark().windows.map((w) => ({ ...w, catch_up_12m_percent: null })),
    });
    const { user } = await openStrategies([ibov, ipcaAchieved()], "b-ibov");
    expect(await screen.findByText(/Não há conta para frente contra o Ibovespa/)).toBeInTheDocument();
    const picker = screen.getByRole("group", { name: "Objetivo" });
    await user.click(within(picker).getByRole("button", { name: "Ganhar do IPCA + 6% ao ano (conquistado)" }));
    expect(window.location.hash).toBe("#/planejar/estrategias?objetivo=b-ipca");
    expect(await screen.findByText(/A carteira ficou 0,49% acima do IPCA \+ 6% ao ano nos últimos 36 meses\./)).toBeInTheDocument();
  });
});

describe("Ganhar de um índice pelo endereço, com objetivo de renda na lista", () => {
  it("abre no objetivo de índice do endereço mesmo quando a lista de índice chega depois", async () => {
    const fake = fakeBenchmarks([sampleBenchmark(), ipcaAchieved()]);
    const late = http.get("/api/v1/benchmark-objectives", async () => {
      await delay(300);
      return HttpResponse.json(sampleBenchmarkList([sampleBenchmark(), ipcaAchieved()]));
    });
    server.use(late, ...fakeObjectives([sampleIncomeObjective({ id: "g-1" })]).handlers, ...fake.handlers);
    renderApp("planejar/estrategias?objetivo=b-ipca");
    expect(await screen.findByText(/A carteira ficou 0,49% acima do IPCA \+ 6% ao ano nos últimos 36 meses\./)).toBeInTheDocument();
    const picker = screen.getByRole("group", { name: "Objetivo" });
    expect(within(picker).getByRole("button", { name: "Ganhar do IPCA + 6% ao ano (conquistado)" })).toHaveAttribute("aria-pressed", "true");
  });
});

describe("Ganhar de um índice no Aportar", () => {
  it("o aporte não mexe no placar; a conta de empate mostra antes e depois", async () => {
    const before = { ...sampleBenchmark().break_even, fixed_share_percent: 40, rest_needed_percent: 14.83 };
    const after = { ...before, fixed_share_percent: 35, rest_needed_percent: 14.5 };
    server.use(
      ...fakeObjectives([]).handlers,
      ...fakeBenchmarks([sampleBenchmark()]).handlers,
      http.post("/api/v1/plans", async ({ request }) => {
        const { amount } = (await request.json()) as { amount: number };
        const effect = { objective_id: "b-1", scope: "portfolio", index_code: "cdi", index_label: "CDI", rule: "percent_of", value: 110, break_even_before: before, break_even_after: after };
        return HttpResponse.json({ ...samplePlan(amount), benchmark_effects: [effect] });
      }),
    );
    const { user } = renderApp("aportar");
    await user.type(await screen.findByRole("textbox", { name: "Quanto você vai aportar?" }), "600000");
    await user.click(screen.getByRole("button", { name: /Calcular/ }));
    const card = await screen.findByRole("region", { name: "Seus objetivos" });
    expect(await within(card).findByText("O aporte não muda o placar: −2,16% contra 110% do CDI em 12 meses (a cota não mexe com aporte).")).toBeInTheDocument();
    expect(within(card).getByText("Renda Fixa vai de 40,0% para 35,0% da carteira; para empatar em 12 meses, o resto precisa render +14,83% → +14,50%.")).toBeInTheDocument();
  });
});

describe("Ganhar de um índice: as seis janelas não alargam a página", () => {
  it("a tabela montada à mão rola por dentro quando não cabe (a 1024 px, a do CDI passava 46 px da faixa)", () => {
    const css = readFileSync(resolve(__dirname, "benchmark.css"), "utf8");
    expect(css).toMatch(/\.benchmark-table__wrap\s*\{\s*overflow-x:\s*auto;\s*\}/);
  });
});
