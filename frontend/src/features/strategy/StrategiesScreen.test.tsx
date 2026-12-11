import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { Objective } from "../../api/objectivesTypes";
import { fakeObjectives, sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { CANDIDATE_SEEDS, DEFAULT_SETTINGS, basketMembersOf } from "../../test/basketFake";
import { buildStrategies, exampleModel, reachedModel, type FakeModel } from "../../test/strategyFake";
import { deadlineHandler, fakeStrategies, parseMix, withDeadlines } from "../../test/strategyHandlers";
import { toServer } from "../../test/strategyWire";
import { pathName, STUDY_LABEL } from "./strategyStory";

const income = () => sampleIncomeObjective({ id: "g-1" });

async function openStrategies(objectives: Objective[], models: FakeModel[], options: { fail?: boolean; hash?: string } = {}) {
  const strategies = fakeStrategies(models, options);
  const fake = fakeObjectives(withDeadlines(objectives, models));
  server.use(deadlineHandler(strategies, fake), ...strategies.handlers, ...fake.handlers);
  const rendered = renderApp(options.hash ?? "planejar/estrategias");
  await screen.findByRole("heading", { name: "Como chegar lá?", level: 1 });
  return { ...rendered, strategies };
}

/** A linha de um caminho no quadro, pelo nome. */
async function pathRow(name: string) {
  const table = await screen.findByRole("table", { name: /lado a lado/ });
  const header = within(table).getByRole("rowheader", { name: new RegExp(`^${name}`) });
  return header.closest("tr") as HTMLElement;
}

describe("Planejar › Estratégias com a meta prevista e ainda não recebida", () => {
  const goal = () =>
    sampleIncomeObjective({
      id: "g-1",
      target: 7000,
      missing: 500,
      income_received_closed: 6500,
      received_eta: { month: "2027-05", month_12m: "2027-09" },
    });

  it("o resumo e o quadro falam do recebido e da previsão, sem capital e sem dizer que chegou", async () => {
    const { user } = await openStrategies([goal()], [reachedModel()]);
    expect(await screen.findByText(/^Para R\$\s7\.000,00 por mês, pelo recebido nos 12 meses fechados faltam R\$\s500,00\. A previsão dos ativos de hoje já cobre a meta/)).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: /^Nenhum caminho precisa de capital a mais: a previsão dos ativos de hoje já cobre a meta, e o recebido chega à meta em 5 meses/ })).toBeInTheDocument();
    // I1: "já coberta" uma vez só, e Cripto e Renda Fixa fora da conta com o motivo, não como caminhos de renda.
    const pair = screen.getByRole("region", { name: "Valor e Tempo, iguais em todos os caminhos" });
    expect(pair).toHaveTextContent(/Nenhum capital a mais/);
    expect(pair).toHaveTextContent(/Iguais nos 4 caminhos: a previsão dos ativos de hoje já cobre a meta/);
    expect(pair).toHaveTextContent("Fora da conta deste objetivo: Direcionado a Criptomoedas e Direcionado a Renda Fixa (a classe não paga proventos).");
    expect(screen.queryByRole("table", { name: /^Valor e Tempo de cada caminho/ })).toBeNull();
    // O caminho que mexe menos de 0,05 p.p. diz o lado e o tamanho.
    const balanced = await pathRow("Pela meta da carteira");
    expect(balanced).toHaveTextContent(/(afasta|aproxima) 0,0\d p\.p\./);
    // Quem nunca pagou e quem paga há menos de 1 ano têm marca própria, sem "fora da conta".
    const notices = screen.getByRole("list", { name: "Avisos das premissas" });
    expect(notices).toHaveTextContent("ACUM11");
    expect(notices).toHaveTextContent("NOVO11");
    // O aviso leva à seção do rendimento sem sair de Estratégias (o hash é a rota).
    const hash = window.location.hash;
    const [toYields] = within(notices).getAllByRole("button", { name: "De onde vem o rendimento" });
    if (!toYields) throw new Error("sem o atalho do aviso");
    await user.click(toYields);
    expect(window.location.hash).toBe(hash);
    expect(document.getElementById("estrategias-rendimento")).toHaveFocus();
    expect(document.body).not.toHaveTextContent(/fora da conta/);
    // No tempo: todos partem acima pela previsão, e a data do recebido.
    expect(await screen.findByRole("heading", { name: /todos os caminhos partem acima da meta pela previsão.*o recebido passa da meta em mai\/2027/ })).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/já paga|já atingiu|meta alcançada|nenhum caminho chega/);
  });
});

describe("Planejar › Estratégias", () => {
  it("tem nome na navegação, logo depois de Objetivos", async () => {
    await openStrategies([income()], [exampleModel()]);
    const pages = screen.getByRole("navigation", { name: "Páginas de Planejar" });
    const links = within(pages).getAllByRole("link").map((link) => link.textContent);
    expect(links.slice(0, 2)).toEqual(["Objetivos", "Estratégias"]);
    expect(within(pages).getByRole("link", { name: "Estratégias" })).toHaveAttribute("aria-current", "page");
    expect(document.title).toBe("Estratégias · Planejar · Prumo");
  });

  it("sem objetivo em andamento: diz para que serve e leva a Objetivos", async () => {
    await openStrategies([], []);
    expect(await screen.findByRole("heading", { name: "Nenhum objetivo em andamento" })).toBeInTheDocument();
    expect(screen.getByText("Estratégias comparam caminhos de aporte para um objetivo. Crie um em Objetivos.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Criar um objetivo/ })).toBeInTheDocument();
  });

  it("mostra todos os caminhos lado a lado, com o rótulo de estudo e o motivo de quem não fecha", async () => {
    const { user } = await openStrategies([income()], [exampleModel()]);
    expect(await screen.findByText(STUDY_LABEL)).toHaveAttribute("role", "note");
    for (const name of ["Pela meta da carteira", "Direcionado a Ações Nacionais", "Direcionado a FIIs", "Direcionado a Ações Internacionais", "Direcionado a Renda Fixa"]) {
      expect(await pathRow(name)).toBeInTheDocument();
    }
    // A linha que não fecha a conta fica, com o porquê escrito.
    expect(within(await pathRow("Direcionado a Renda Fixa")).getByText("a classe não paga proventos")).toBeInTheDocument();
    // O resumo, os avisos e todas as visões com nome.
    // I12: o resumo é uma frase com a meta e o que falta; o título do quadro fala de Valor e Tempo.
    expect(screen.getByText(/^Para R\$\s500,00 por mês, pelo recebido nos 12 meses fechados faltam R\$\s98,00\. Abaixo, quanto cada caminho pede e quando chega\.$/)).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: /^Os caminhos pedem de R\$\s13,6\smil a R\$\s62,4\smil; aportando R\$\s1\.500,00 por mês, o recebido chega à meta entre / })).toBeInTheDocument();
    const notices = screen.getByRole("list", { name: "Avisos das premissas" });
    expect(within(notices).getByText(/XPTO3/)).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: /^Depois de um aporte de R\$\s1\.500,00, a distância da meta vai de 4,41 a 5,89 p\.p\./ })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "No fim do caminho" }));
    expect(screen.getByRole("heading", { name: /^No fim do caminho, a distância da meta vai de/ })).toBeInTheDocument();
    expect(screen.getByRole("table", { name: /^De onde vem o rendimento de cada ativo/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: /^Hoje: \d+ de 12 meses$/ })).toBeInTheDocument();
    expect(screen.getByRole("table", { name: /E se o rendimento for outro/ })).toBeInTheDocument();
  });

  it("escolher um caminho guarda no objetivo e marca a linha: ele vem selecionado no Aportar", async () => {
    const { user, strategies } = await openStrategies([income()], [exampleModel()]);
    const row = await pathRow("Direcionado a FIIs");
    await user.click(within(row).getByRole("button", { name: "Escolher para o Aportar: Direcionado a FIIs" }));
    await waitFor(() =>
      expect(strategies.requests.find((r) => r.method === "PUT")?.body).toEqual({ kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] }),
    );
    expect(await within(await pathRow("Direcionado a FIIs")).findByText("Vem escolhida no Aportar")).toBeInTheDocument();
    await user.click(within(await pathRow("Direcionado a FIIs")).getByRole("button", { name: "Tirar a escolha: Direcionado a FIIs" }));
    await waitFor(() => expect(strategies.requests.some((r) => r.method === "DELETE")).toBe(true));
  });

  it("o prazo troca a conta só para ver; guardar grava no objetivo", async () => {
    const { user, strategies } = await openStrategies([income()], [exampleModel()]);
    const field = await screen.findByLabelText("Prazo");
    await waitFor(() => expect(field).toHaveValue("2028-12"));
    expect(screen.getByText("guardado")).toBeInTheDocument();
    fireEvent.change(field, { target: { value: "2030-06" } });
    await waitFor(() => expect(strategies.requests.some((r) => r.url.includes("deadline=2030-06"))).toBe(true));
    expect(await screen.findByText(/só para ver/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Voltar a dez/2028" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /^Guardar este prazo/ }));
    await waitFor(() => expect(strategies.requests.find((r) => r.method === "PATCH")?.body).toEqual({ target_date: "2030-06" }));
    expect(await screen.findByText("guardado")).toBeInTheDocument();
  });

  it("o prazo guardado vai pelo servidor: a primeira consulta não manda `deadline`, e voltar ao guardado também não", async () => {
    const { user, strategies } = await openStrategies([income()], [exampleModel()]);
    const field = await screen.findByLabelText("Prazo");
    await waitFor(() => expect(field).toHaveValue("2028-12"));
    const gets = () => strategies.requests.filter((r) => r.method === "GET");
    expect(gets().every((r) => !r.url.includes("deadline="))).toBe(true);
    fireEvent.change(field, { target: { value: "2031-01" } });
    await waitFor(() => expect(gets().at(-1)?.url).toContain("deadline=2031-01"));
    await user.click(await screen.findByRole("button", { name: "Voltar a dez/2028" }));
    expect(field).toHaveValue("2028-12");
    expect(screen.getByText("guardado", { selector: ".deadline-field__state" })).toBeInTheDocument();
    // Mês de hoje ou passado não vai para a conta: o campo diz qual mês vale.
    fireEvent.change(field, { target: { value: "2020-01" } });
    expect(await screen.findByRole("alert")).toHaveTextContent(/^Escolha um mês depois de/);
    expect(gets().some((r) => r.url.includes("deadline=2020-01"))).toBe(false);
  });

  it("prazo guardado que passou: a frase diz, e o aporte por mês espera um mês depois de hoje", async () => {
    await openStrategies([income()], [exampleModel({ saved_deadline: "2026-10" })]);
    expect(await screen.findByText(/^O prazo guardado, out\/2026, já passou/)).toBeInTheDocument();
    expect(within(await pathRow("Pela meta da carteira")).getByText("sem prazo")).toBeInTheDocument();
  });

  it("a data de cada caminho traz a faixa do otimista ao pessimista, e o aporte para o prazo diz quando o de hoje já basta", async () => {
    await openStrategies([income()], [exampleModel()]);
    const row = await pathRow("Pela meta da carteira");
    expect(within(row).getByText(/^faixa: .+ a .+/)).toBeInTheDocument();
    expect(within(row).getByText("o aporte de hoje já basta")).toBeInTheDocument();
  });

  it("o cabeçalho ordena sem botão dentro de botão: com termo, a seta ao lado é o botão", async () => {
    const { user } = await openStrategies([income()], [exampleModel()]);
    const table = await screen.findByRole("table", { name: /lado a lado/ });
    expect(table.querySelectorAll("button button")).toHaveLength(0);
    // Na ordem padrão nenhuma coluna leva `aria-sort` (nem `none`).
    expect(table.querySelectorAll("th[aria-sort]")).toHaveLength(0);
    expect(table.querySelector("caption")).toHaveTextContent("Na ordem padrão: na ordem fixa dos caminhos. Os cabeçalhos com botão ordenam.");
    // Número abre do maior; o segundo clique inverte, e não há terceiro estado.
    await user.click(within(table).getByRole("button", { name: "Ordenar por Aporte de volta no fim" }));
    expect(within(table).getByRole("columnheader", { name: /Aporte de volta/ })).toHaveAttribute("aria-sort", "descending");
    await user.click(within(table).getByRole("button", { name: "Ordenar por Aporte de volta no fim" }));
    expect(within(table).getByRole("columnheader", { name: /Aporte de volta/ })).toHaveAttribute("aria-sort", "ascending");
    await user.click(within(table).getByRole("button", { name: "Ordenar por Aporte de volta no fim" }));
    expect(within(table).getByRole("columnheader", { name: /Aporte de volta/ })).toHaveAttribute("aria-sort", "descending");
    expect(table.querySelectorAll("th[aria-sort]")).toHaveLength(1);
    expect(window.localStorage.getItem("prumo.sort.v1.estrategias.caminhos")).toBe('{"by":"back","dir":"desc"}');
  });

  it("uma ordem para o quadro e a faixa de Valor e Tempo, e o padrão volta pelo Ordenar por", async () => {
    const { user } = await openStrategies([income()], [exampleModel()]);
    const board = await screen.findByRole("table", { name: /lado a lado/ });
    const strip = await screen.findByRole("table", { name: /^Valor e Tempo de cada caminho/ });
    const names = (table: HTMLElement) => within(table).getAllByRole("rowheader").map((cell) => cell.querySelector(".paths-table__title, .vt-row__title")?.textContent);
    const before = names(board);
    // O "Ordenar por" dos caminhos (a página tem outros, um por tabela).
    const panel = board.closest<HTMLElement>(".panel");
    if (!panel) throw new Error("o quadro saiu do painel");
    expect(names(strip)).toEqual(before);
    // Pelo Ordenar por: o Caminho, de A a Z, vale para as duas tabelas.
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "Caminho");
    const sorted = [...before].sort((a, b) => (a ?? "").localeCompare(b ?? "", "pt-BR"));
    expect(names(board)).toEqual(sorted);
    expect(names(strip)).toEqual(sorted);
    expect(within(panel).getByRole("button", { name: "Sentido: De A a Z" })).toBeInTheDocument();
    expect(within(strip).getByRole("columnheader", { name: /^Caminho/ })).toHaveAttribute("aria-sort", "ascending");
    // Os pequenos múltiplos seguem a mesma ordem; no Mês a mês, "Hoje" fica fixo no começo.
    const multiples = [...document.querySelectorAll(".goal-multiple__title")].map((title) => title.firstChild?.textContent);
    expect(multiples).toEqual(sorted);
    const strips = [...document.querySelectorAll(".months-strip__title")].map((title) => title.textContent ?? "");
    if (strips.length > 0) expect(strips[0]).toMatch(/^Hoje: /);
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Ordenar por" }), "Padrão: na ordem fixa dos caminhos");
    expect(names(board)).toEqual(before);
    expect(within(panel).queryByRole("button", { name: /^Sentido:/ })).not.toBeInTheDocument();
    expect(window.localStorage.getItem("prumo.sort.v1.estrategias.caminhos")).toBeNull();
  });

  it("trocar o prazo refaz a conta e a ordem: o quadro, a faixa e os pequenos múltiplos seguem o que o Ordenar por diz", async () => {
    window.localStorage.setItem("prumo.sort.v1.estrategias.caminhos", '{"by":"required","dir":"asc"}');
    const model = exampleModel();
    await openStrategies([income()], [model]);
    const board = await screen.findByRole("table", { name: /lado a lado/ });
    const names = () => within(board).getAllByRole("rowheader").map((cell) => cell.querySelector(".paths-table__title")?.textContent ?? "");
    await waitFor(() => expect(within(board).getAllByRole("rowheader").length).toBeGreaterThan(2));
    // Com o prazo mais longo, quem pedia menos por mês passa a pedir mais: a ordem pelo aporte vira.
    let served: string[] = [];
    server.use(
      http.get("/api/v1/objectives/:id/strategies", ({ request }) => {
        const url = new URL(request.url);
        const data = buildStrategies(model, { deadline: url.searchParams.get("deadline"), mix: parseMix(url.searchParams.get("mix")), basket: parseMix(url.searchParams.get("basket")) });
        const priced = data.strategies.filter((e) => e.required_note !== null && (e.required_contribution ?? 0) > 0);
        const amounts = priced.map((e) => e.required_contribution ?? 0).sort((a, b) => b - a);
        const ranked = [...priced].sort((a, b) => (a.required_contribution ?? 0) - (b.required_contribution ?? 0));
        ranked.forEach((entry, index) => {
          entry.required_contribution = amounts[index] ?? null;
        });
        served = [...priced].sort((a, b) => (a.required_contribution ?? 0) - (b.required_contribution ?? 0)).map((e) => pathName(e.params));
        return HttpResponse.json(toServer(data));
      }),
    );
    const before = names();
    const panel = board.closest<HTMLElement>(".panel");
    if (!panel) throw new Error("o quadro saiu do painel");
    expect(within(panel).getByRole("button", { name: "Sentido: Menor primeiro" })).toBeInTheDocument();

    const field = await screen.findByLabelText("Prazo");
    await waitFor(() => expect(field).toHaveValue("2028-12"));
    fireEvent.change(field, { target: { value: "2030-06" } });
    await waitFor(() => expect(served.length).toBeGreaterThan(1));
    // A ordem nova é a do aporte recalculado, do menor para o maior, como o controle diz.
    await waitFor(() => expect(names().filter((name) => served.includes(name))).toEqual(served));
    expect(names()).not.toEqual(before);
    expect(within(panel).getByRole("button", { name: "Sentido: Menor primeiro" })).toBeInTheDocument();
    // Quem segue o quadro segue a ordem nova.
    const multiples = [...document.querySelectorAll(".goal-multiple__title")].map((title) => title.firstChild?.textContent);
    expect(multiples).toEqual(names());
    const stripNames = within(await strip()).getAllByRole("rowheader").map((cell) => cell.querySelector(".vt-row__title")?.textContent ?? "");
    expect(stripNames).toEqual(names());
  });

  it("E se as premissas forem outras: da menor taxa para a maior; o capital ordena, e as linhas com nome vão junto", async () => {
    const { user } = await openStrategies([income()], [exampleModel()]);
    const table = await screen.findByRole("table", { name: /^E se o rendimento for outro/ });
    const rates = () =>
      within(table)
        .getAllByRole("rowheader")
        .map((cell) => Number((cell.textContent ?? "").split("%")[0]?.replace(",", ".")));
    expect(table).toHaveAccessibleName(/Ordenada por Rendimento do dinheiro novo, menor primeiro\. Os cabeçalhos com botão ordenam\.$/);
    expect(rates()).toEqual([...rates()].sort((a, b) => a - b));
    const named = table.querySelectorAll(".sensitivity-table__name").length;
    expect(named).toBeGreaterThan(0);

    const capital = within(table).getByRole("button", { name: "Capital à vista para a meta" });
    await user.click(capital);
    await user.click(capital);
    // Menos capital pede quem rende mais: do menor capital para o maior é a taxa ao contrário.
    expect(rates()).toEqual([...rates()].sort((a, b) => b - a));
    expect(table.querySelectorAll(".sensitivity-table__name")).toHaveLength(named);
    expect(within(table).getByRole("columnheader", { name: "Capital à vista para a meta" })).toHaveAttribute("aria-sort", "ascending");
    expect(window.localStorage.getItem("prumo.sort.v1.estrategias.e-se")).toBe('{"by":"capital","dir":"asc"}');
    // Nenhuma opção do "Ordenar por" leva R$: a data entra pelo nome.
    const select = table.closest(".data-table-block")?.querySelector("select");
    expect([...(select?.options ?? [])].map((option) => option.textContent)).toContain("Chega com o aporte de hoje");
    expect([...(select?.options ?? [])].some((option) => /R\$/.test(option.textContent ?? ""))).toBe(false);
  });

  it("sem prazo: o aporte por mês espera um mês no campo", async () => {
    await openStrategies([income()], [exampleModel({ saved_deadline: null })]);
    expect(await screen.findByText("Sem prazo escolhido: o aporte por mês aparece quando houver um mês no campo Prazo.")).toBeInTheDocument();
    expect(screen.getByText("sem prazo", { selector: ".deadline-field__state" })).toBeInTheDocument();
    expect(screen.getByLabelText("Prazo")).toHaveValue("");
  });

  it("sem metas por classe: o balanceado diz por que não divide e a distância não aparece", async () => {
    const model = exampleModel();
    for (const c of model.classes) c.target_percent = 0;
    await openStrategies([income()], [model]);
    expect(within(await pathRow("Pela meta da carteira")).getByText("sem metas por classe: não há como dividir")).toBeInTheDocument();
    expect(screen.getByText(/^Sem metas por classe, não há distância para medir\./)).toBeInTheDocument();
    // Os direcionados seguem com capital e prazo.
    expect(within(await pathRow("Direcionado a FIIs")).getAllByText(/R\$\s[\d.]+,\d{2}/).length).toBeGreaterThan(0);
  });

  it("sem dado de rendimento de um ativo: a janela diz que é antes do primeiro provento, e a marca diz quantos anos conta", async () => {
    await openStrategies([income()], [exampleModel()]);
    const yields = await screen.findByRole("table", { name: /^De onde vem o rendimento de cada ativo/ });
    const voo = within(yields).getByRole("rowheader", { name: /VOO/ }).closest("tr") as HTMLElement;
    expect(within(voo).getAllByLabelText("antes do primeiro provento").length).toBeGreaterThanOrEqual(2);
    expect(within(voo).getByText("Média de 3 anos")).toBeInTheDocument();
  });

  it("a conta falha: diz o que houve e tenta de novo sem recarregar", async () => {
    await openStrategies([income()], [exampleModel()], { fail: true });
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("Não consegui calcular os caminhos agora.")).toBeInTheDocument();
    expect(within(alert).getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("monta um direcionado de duas classes e o põe no quadro", async () => {
    const { user, strategies } = await openStrategies([income()], [exampleModel()]);
    const builder = await screen.findByRole("region", { name: "Montar um direcionado com mais de uma classe" });
    const put = within(builder).getByRole("button", { name: "Pôr no quadro" });
    expect(put).toBeDisabled();
    await user.click(within(builder).getByRole("button", { name: /^FIIs/ }));
    await user.click(within(builder).getByRole("button", { name: /^Ações Nacionais/ }));
    expect(put).toBeEnabled();
    await user.click(put);
    await waitFor(() => expect(strategies.requests.some((r) => r.url.includes("mix="))).toBe(true));
    const custom = await pathRow("Direcionado: Ações Nacionais");
    // A âncora é um botão: leva à seção sem trocar o hash (que é a rota da tela).
    const hash = window.location.hash;
    await user.click(within(custom).getByRole("button", { name: "Editar divisão" }));
    expect(window.location.hash).toBe(hash);
    expect(document.getElementById("estrategias-mix")).toHaveFocus();
  });

  it("patrimônio: o mesmo valor e o mesmo tempo em todo caminho, e o título diz o que muda", async () => {
    const objective = sampleObjective({ id: "o-1" });
    await openStrategies([objective], [exampleModel({ id: "o-1", kind: "net_worth", income_mode: null, target: 1_000_000, monthly_contribution: 2400 })]);
    expect(await screen.findByRole("heading", { name: /^Com o mesmo valor e o mesmo tempo, muda a renda no fim: de R\$\s390,83 a R\$\s7\.590,83 por mês/ })).toBeInTheDocument();
    // Sem renda, sem o mês a mês.
    expect(screen.queryByRole("heading", { name: /de 12 meses/ })).toBeNull();
  });
});

/** A faixa de Valor e Tempo e a linha de um caminho nela. */
async function strip() {
  return screen.findByRole("table", { name: /^Valor e Tempo de cada caminho/ });
}

function stripRow(table: HTMLElement, name: string): HTMLElement {
  return within(table).getByRole("rowheader", { name: new RegExp(`^${name}`) }).closest("tr") as HTMLElement;
}

const worth = () => exampleModel({ id: "o-1", kind: "net_worth", income_mode: null, target: 1_000_000, monthly_contribution: 2400 });

describe("Planejar › Estratégias › Valor e Tempo (decisão do dono 1, 2026-12-09)", () => {
  it("renda: o Valor é o capital do caminho e o Tempo conta pelo recebido, com a previsão menor e com nome", async () => {
    await openStrategies([income()], [exampleModel()]);
    const table = await strip();
    expect(within(table).getByRole("columnheader", { name: "Capital para a meta" })).toBeInTheDocument();
    expect(within(table).getByRole("columnheader", { name: "Chega pelo recebido" })).toBeInTheDocument();
    const reits = stripRow(table, "Direcionado a FIIs");
    expect(reits).toHaveTextContent(/R\$\s13\.645,21/);
    expect(reits).toHaveTextContent(/pelo recebido em [a-z]{3}\/\d{4} · previsão dos ativos em [a-z]{3}\/\d{4}/);
    // Quem não fecha fica, com o motivo no lugar dos números.
    expect(stripRow(table, "Direcionado a Renda Fixa")).toHaveTextContent("a classe não paga proventos");
  });

  it("com prazo, o aporte por mês até ele aparece ao lado; sem prazo, a coluna some", async () => {
    await openStrategies([income()], [exampleModel()]);
    expect(within(await strip()).getByRole("columnheader", { name: "Aporte por mês até dez/2028" })).toBeInTheDocument();
  });

  it("sem prazo, nenhuma coluna de aporte até o prazo", async () => {
    await openStrategies([income()], [exampleModel({ saved_deadline: null })]);
    expect(within(await strip()).queryByRole("columnheader", { name: /^Aporte por mês até/ })).toBeNull();
  });

  it("patrimônio: o par aparece uma vez, com o motivo escrito", async () => {
    await openStrategies([sampleObjective({ id: "o-1" })], [worth()]);
    const pair = await screen.findByRole("region", { name: "Valor e Tempo, iguais em todos os caminhos" });
    expect(pair).toHaveTextContent(/Falta investirR\$\s900\.000,00/);
    expect(pair).toHaveTextContent(/^.*Iguais nos 5 caminhos: a conta usa a rentabilidade das suas premissas \(5,10% ao ano acima da inflação\), não a dos ativos\./);
    expect(screen.queryByRole("table", { name: /^Valor e Tempo de cada caminho/ })).toBeNull();
  });

  it("valor numa classe: cada caminho pede um capital, nunca \"em qualquer caminho\"", async () => {
    const objective = sampleObjective({ id: "o-fii", kind: "class_value", asset_class: "br_reits", target: 200_000 });
    await openStrategies([objective], [exampleModel({ id: "o-fii", kind: "class_value", income_mode: null, asset_class: "br_reits", target: 200_000, monthly_contribution: 800 })]);
    expect(await screen.findByRole("heading", { name: /^Os caminhos que somam a FIIs pedem de R\$\s178\smil a R\$\s700\smil/ })).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/em qualquer caminho/);
    expect(stripRow(await strip(), "Direcionado a Ações Nacionais")).toHaveTextContent("não soma a este objetivo");
  });

  it("I3: cada caminho que fecha leva ao Aportar com objetivo, caminho e classes; quem não fecha, não", async () => {
    await openStrategies([income()], [exampleModel()]);
    const go = (name: string) => screen.queryByRole("link", { name: `Aportar por este caminho: ${name}` });
    await pathRow("Pela meta da carteira");
    expect(go("Pela meta da carteira")?.getAttribute("href")).toBe("#/aportar?objetivo=g-1&caminho=balanced");
    expect(go("Direcionado a FIIs")?.getAttribute("href")).toBe("#/aportar?objetivo=g-1&caminho=directed&cesta=br_reits%3A100");
    expect(go("Direcionado a Renda Fixa")).toBeNull();
  });

  it("I8: a coluna do prazo diz que é previsão; I13: o chip da Renda Fixa avisa que não paga proventos", async () => {
    await openStrategies([income()], [exampleModel()]);
    const table = await screen.findByRole("table", { name: /lado a lado/ });
    expect(within(table).getByRole("columnheader", { name: /^Previsão com o aporte de hoje \(hoje · época\)/ })).toBeInTheDocument();
    const chips = screen.getByRole("group", { name: "Classes do direcionado" });
    expect(chips).toHaveTextContent(/Renda Fixa.*não paga proventos/);
    expect(within(chips).getAllByText(/não paga proventos/)).toHaveLength(1);
  });

  it("Escolher é botão neutro: o dourado fica com o dinheiro e a ação principal", async () => {
    await openStrategies([income()], [exampleModel()]);
    const button = within(await pathRow("Direcionado a FIIs")).getByRole("button", { name: "Escolher para o Aportar: Direcionado a FIIs" });
    expect(button).toHaveClass("btn--ghost");
    expect(button).not.toHaveClass("btn--soft");
  });
});

describe("Planejar › Estratégias › De onde vem o rendimento: ordenar (inventário 45)", () => {
  const symbolsOf = (table: HTMLElement) => [...table.querySelectorAll("tbody:not(.yield-table__group) .yield-table__symbol")].map((cell) => cell.textContent ?? "");
  const tableAndPanel = async () => {
    const table = await screen.findByRole("table", { name: /^De onde vem o rendimento de cada ativo/ });
    return { table, panel: within(table.closest(".panel") as HTMLElement) };
  };

  it("abre por classe; qualquer coluna de dado ordena, e a diferença entre as bases é campo do Ordenar por, sem o seletor antigo", async () => {
    const { user } = await openStrategies([income()], [exampleModel()]);
    const { table, panel } = await tableAndPanel();
    expect(panel.queryByRole("button", { name: "Pela diferença entre as bases" })).toBeNull();
    const pick = panel.getByRole("combobox", { name: "Ordenar por" });
    expect(pick).toHaveDisplayValue("Classe (padrão)");
    const options = within(pick).getAllByRole("option").map((o) => o.textContent);
    expect(options).toEqual(expect.arrayContaining(["Rendimento, média", "Rendimento, 12 meses", "Diferença entre as bases", "12 meses", "49–60"]));
    expect(options.some((o) => o?.includes("R$"))).toBe(false);

    await user.click(within(table).getByRole("button", { name: "Ativo" }));
    const symbols = symbolsOf(table);
    expect(symbols).toEqual([...symbols].sort((a, b) => a.localeCompare(b, "pt-BR", { numeric: true })));
    expect(window.localStorage.getItem("prumo.sort.v1.estrategias.rendimento")).toBe('{"by":"symbol","dir":"asc"}');

    await user.selectOptions(pick, "Diferença entre as bases");
    expect(panel.getByRole("button", { name: /^Sentido: Maior primeiro/ })).toBeInTheDocument();
    expect(table).toHaveAccessibleName(/Ordenada por Diferença entre as bases, maior primeiro\./);
    expect(window.localStorage.getItem("prumo.sort.v1.estrategias.rendimento")).toBe('{"by":"base_gap","dir":"desc"}');
  });

  it("a escolha antiga \"Pela diferença entre as bases\" abre como a ordem nova, e a chave antiga sai", async () => {
    window.localStorage.setItem("prumo.view.estrategias.rendimento", "gap");
    await openStrategies([income()], [exampleModel()]);
    const { panel } = await tableAndPanel();
    expect(panel.getByRole("combobox", { name: "Ordenar por" })).toHaveDisplayValue("Diferença entre as bases");
    expect(window.localStorage.getItem("prumo.sort.v1.estrategias.rendimento")).toBe('{"by":"base_gap","dir":"desc"}');
    expect(window.localStorage.getItem("prumo.view.estrategias.rendimento")).toBeNull();
  });

  it("o grupo dos que não pagam continua no fim, com a mesma ordem dentro dele", async () => {
    const { user } = await openStrategies([income()], [exampleModel()]);
    const { table } = await tableAndPanel();
    await user.click(within(table).getByRole("button", { name: "Ativo" }));
    await user.click(within(table).getByRole("button", { name: "Ativo" }));
    const group = within(table).getByRole("rowheader", { name: /^Não paga proventos/ });
    await user.click(within(group).getByRole("button", { name: "ver" }));
    const bodies = table.querySelectorAll("tbody");
    expect(bodies[bodies.length - 1]).toHaveClass("yield-table__group");
    expect(within(bodies[bodies.length - 1] as HTMLElement).getByRole("rowheader", { name: /^XPTO3/ })).toBeInTheDocument();
    const symbols = symbolsOf(table);
    expect(symbols).toEqual([...symbols].sort((a, b) => b.localeCompare(a, "pt-BR", { numeric: true })));
  });
});

describe("Planejar › Estratégias › renda só com quem paga (decisão do dono 3)", () => {
  it("quem não paga sai dos caminhos: o aviso diz, e De onde vem o rendimento agrupa com nome, contagem e ver", async () => {
    const { user } = await openStrategies([income()], [exampleModel()]);
    const notices = await screen.findByRole("list", { name: "Avisos das premissas" });
    expect(notices).toHaveTextContent("1 ativo não pagou nada em 12 meses e fica fora dos caminhos deste objetivo de renda: XPTO3.");
    const yields = screen.getByRole("table", { name: /^De onde vem o rendimento de cada ativo/ });
    expect(within(yields).queryByRole("rowheader", { name: /^XPTO3/ })).toBeNull();
    const group = within(yields).getByRole("rowheader", { name: /^Não paga proventos, fora dos caminhos deste objetivo de renda: 1 \(XPTO3\)/ });
    await user.click(within(group).getByRole("button", { name: "ver" }));
    expect(within(yields).getByRole("rowheader", { name: /^XPTO3/ })).toBeInTheDocument();
    expect(within(group).getByRole("button", { name: "esconder" })).toHaveAttribute("aria-expanded", "true");
  });

  it("no patrimônio, quem parou continua na tabela e conta zero", async () => {
    await openStrategies([sampleObjective({ id: "o-1" })], [worth()]);
    const notices = await screen.findByRole("list", { name: "Avisos das premissas" });
    expect(notices).toHaveTextContent("1 ativo não pagou nada em 12 meses e conta zero: XPTO3.");
    const yields = screen.getByRole("table", { name: /^De onde vem o rendimento de cada ativo/ });
    expect(within(yields).getByRole("rowheader", { name: /^XPTO3/ })).toBeInTheDocument();
  });
});

describe("Planejar › Estratégias › a cesta de hoje", () => {
  const withBasket = (): FakeModel => ({
    ...exampleModel(),
    basket: (["br_stocks", "br_reits"] as const).map((c) => basketMembersOf(c, CANDIDATE_SEEDS[c], DEFAULT_SETTINGS, true)),
  });

  it("fica a cesta de hoje e o link com contagem para a régua inteira, com objetivo e classes", async () => {
    await openStrategies([income()], [withBasket()]);
    const today = await screen.findByRole("region", { name: "A cesta pelos seus critérios" });
    expect(today).toHaveTextContent(/^A cesta pelos seus critériosA cesta de hoje: Ações Nacionais 5 \(1 na carteira\) · FIIs 5/);
    const total = CANDIDATE_SEEDS.br_stocks.length + CANDIDATE_SEEDS.br_reits.length;
    const link = within(today).getByRole("link", { name: `Ver a régua inteira: ${total} ativos em 2 classes` });
    expect(link.getAttribute("href")).toMatch(/^#\/planejar\/cesta\?objetivo=g-1&cesta=br_stocks%3A[\d.]+%2Cbr_reits%3A[\d.]+$/);
    // A régua não está mais aqui.
    expect(screen.queryByRole("region", { name: "A régua inteira" })).toBeNull();
    // A linha da cesta no quadro leva à mesma página.
    expect(within(await pathRow("Cesta pelos seus critérios")).getByRole("link", { name: "Ver a cesta" }).getAttribute("href")).toMatch(/^#\/planejar\/cesta\?objetivo=g-1&cesta=/);
  });

  it("C2: a faixa diz quantos membros a conta da cesta supõe comprar fora da carteira, com o aviso de estudar", async () => {
    await openStrategies([income()], [withBasket()]);
    const table = await strip();
    const note = within(table).getByText(/^Conta com \d+ membros? fora da sua carteira/).closest("td") as HTMLElement;
    expect(note).toHaveTextContent(
      "Conta com 8 membros fora da sua carteira: no Aportar, só os da carteira recebem (hoje, 2). Estude e responda as perguntas de cada um antes de qualquer aporte. Ver a cesta",
    );
    expect(within(note).getByRole("link", { name: "Ver a cesta" }).getAttribute("href")).toMatch(/^#\/planejar\/cesta\?objetivo=g-1&cesta=br_stocks%3A/);
  });

  it("as classes escolhidas na página Cesta chegam pelo endereço e vão para a conta", async () => {
    const { strategies } = await openStrategies([income()], [withBasket()], { hash: "planejar/estrategias?objetivo=g-1&cesta=br_reits:100" });
    await waitFor(() => expect(strategies.requests.some((r) => r.url.includes("basket=br_reits"))).toBe(true));
  });
});
