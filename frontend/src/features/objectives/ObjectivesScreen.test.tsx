import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";
import { formatBRL } from "../../lib/format";
import {
  achievedObjective,
  fakeObjectives,
  noPremises,
  sampleAssumptions,
  sampleDefaults,
  sampleIncomeCapacity,
  sampleIncomeObjective,
  sampleObjective,
  sampleScenarios,
} from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { repeatedMarks } from "../../test/termMarks";
import { HOW_TO_READ_KEY } from "../../lib/howToRead";
import { server } from "../../test/server";
import { ADVICE } from "../../test/riskPages";

/** Troca o texto de um campo de taxa de uma vez (colar é o mesmo evento de digitar, sem uma volta por tecla). */
async function fill(user: { clear: (e: Element) => Promise<void>; click: (e: Element) => Promise<void>; paste: (t: string) => Promise<void> }, input: HTMLElement, text: string) {
  await user.clear(input);
  await user.click(input);
  await user.paste(text);
}

async function openObjectives(initial = [sampleObjective(), achievedObjective()]) {
  const fake = fakeObjectives(initial);
  server.use(...fake.handlers);
  const rendered = renderApp("ajustes/objetivos");
  await screen.findByRole("heading", { name: "Para onde a carteira vai?", level: 1 });
  return { ...rendered, fake };
}

describe("Objetivos (Planejar)", () => {
  it("é a primeira página de Planejar: saiu de Ajustes", async () => {
    const { user } = renderApp();
    await screen.findByRole("heading", { name: "Quanto você vai aportar?" });
    const main = screen.getByRole("navigation", { name: "Principal" });
    await user.click(within(main).getByRole("link", { name: "Planejar" }));
    const pages = await screen.findByRole("navigation", { name: "Páginas de Planejar" });
    expect(within(pages).getByRole("link", { name: "Objetivos" })).toHaveAttribute("aria-current", "page");
    expect(await screen.findByRole("heading", { name: "Para onde a carteira vai?", level: 1 })).toBeInTheDocument();
    expect(window.location.hash).toBe("#/planejar");
    expect(document.title).toBe("Objetivos · Planejar · Prumo");
    expect(within(screen.getByText(/A meta de renda também aparece em/)).getByRole("link", { name: "Renda" })).toHaveAttribute(
      "href",
      "#/renda",
    );
  });

  it("separa o que está em andamento do que foi concluído, com as datas dos três cenários", async () => {
    await openObjectives();
    const active = await screen.findByRole("article", { name: "Patrimônio total" });
    expect(within(active).getByText(/R\$\s1\.000\.000,00/, { selector: "strong" })).toBeInTheDocument();
    const bar = within(active).getByRole("progressbar", { name: "Progresso: Patrimônio total" });
    expect(bar).toHaveAttribute("aria-valuenow", "25");
    expect(bar.getAttribute("aria-valuetext")).toMatch(/R\$\s250\.000,00 de R\$\s1\.000\.000,00, 25,0%/);
    // Quanto falta é o ponto focal, em reais de hoje.
    const missing = within(active).getByRole("region", { name: "Quanto falta" });
    expect(missing).toHaveTextContent(/Faltam\s*R\$\s750\.000,00\s*em reais de hoje/);
    // O título do cartão é a leitura em reais de hoje (decisão 5); as outras datas, uma lista de definição com a da época.
    expect(
      within(active).getByRole("heading", { name: "Cenário base: a meta chega em mai/2032 (daqui a 5 anos e 6 meses).", level: 4 }),
    ).toBeInTheDocument();
    const dates = within(active).getByLabelText("Outras datas: Patrimônio total");
    expect(dates).toHaveTextContent("Otimistajan/2031");
    expect(dates).toHaveTextContent("Pessimistanov/2034");
    expect(dates).toHaveTextContent("Em reais da épocamar/2031 no base");

    const done = screen.getByRole("article", { name: "Conquista: Valor em Fundos Imobiliários" });
    expect(within(done).getByLabelText("Sobre a conquista: Valor em Fundos Imobiliários")).toHaveTextContent("Conquistada em15/10/2026");
    expect(within(done).queryByRole("region", { name: "Quanto falta" })).not.toBeInTheDocument();
    expect(within(done).queryByRole("img")).not.toBeInTheDocument();

    expect(screen.getByRole("heading", { name: "Em andamento" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Conquistas" })).toBeInTheDocument();
  });

  it("vários objetivos de renda são degraus do menor para o maior; o conquistado diz a data, o tempo, o recebido e o próximo", async () => {
    await openObjectives([
      sampleIncomeObjective({ id: "r-1000", target: 1_000, missing: 120, income_received_closed: 880, created_at: "2026-03-01T12:00:00Z" }),
      achievedObjective({
        id: "r-500",
        kind: "monthly_income",
        asset_class: null,
        income_mode: "average",
        target: 500,
        received_at_achievement: 512.4,
        created_at: "2025-08-10T12:00:00Z",
        achieved_at: "2026-10-15T15:00:00Z",
      }),
      sampleIncomeObjective({ id: "r-2000", target: 2_000, missing: 1_120, income_received_closed: 880, created_at: "2026-01-01T12:00:00Z" }),
    ]);
    const bands = await screen.findAllByRole("article", { name: "Renda mensal (média)" });
    // Do menor para o maior, cada um com o seu "faltam" e o lugar entre os degraus.
    expect(bands.map((b) => within(b).getByRole("heading", { level: 3 }).textContent)).toEqual([
      "Renda mensal (média) Degrau 2 de 3",
      "Renda mensal (média) Degrau 3 de 3",
    ]);
    const [first, second] = bands.map((b) => within(b).getByRole("region", { name: "Quanto falta" }));
    expect(first).toHaveTextContent(/Faltam R\$\s120,00 por mês/);
    expect(second).toHaveTextContent(/Faltam R\$\s1\.120,00 por mês/);
    const conquest = screen.getByRole("article", { name: "Conquista: Renda mensal (média)" });
    expect(within(conquest).getByText(/conquistada/)).toHaveTextContent(/Meta de R\$\s500,00 por mês conquistada/);
    const rows = within(conquest).getByLabelText("Sobre a conquista: Renda mensal (média)");
    expect(rows).toHaveTextContent("Conquistada em15/10/2026");
    expect(rows).toHaveTextContent("Levou1 ano e 2 meses desde a criação");
    expect(rows).toHaveTextContent(/Recebido por mês, naquele diaR\$\s512,40/);
    expect(rows).toHaveTextContent(/Próximo degrauR\$\s1\.000,00 por mês, faltam R\$\s120,00 por mês/);
  });

  it("as premissas ficam numa linha à vista, e todas, com o número e a origem, no ⓘ", async () => {
    const beyond = { state: "beyond", months: null, month: null, ceiling: null } as const;
    const { user } = await openObjectives([
      sampleObjective(),
      sampleObjective({
        id: "o-2",
        kind: "class_value",
        asset_class: "crypto",
        premises: { ...noPremises, monthly_contribution: 500, real_return: 12, reinvest_income: false },
        assumptions: {
          ...sampleAssumptions,
          monthly_contribution: 500,
          contribution_source: "informed",
          real_return_percent: 12,
          return_source: "informed",
          reinvest_income: false,
          reinvest_source: "informed",
        },
        projection: beyond,
        scenarios: { ...sampleScenarios, base: { nominal: beyond, today: beyond } },
      }),
    ]);
    const first = await screen.findByRole("article", { name: "Patrimônio total" });
    const premises = within(first).getByRole("group", { name: "Premissas da conta: Patrimônio total" });
    // Uma linha: o aporte, a rentabilidade acima da inflação e o destino dos proventos
    // (depois da legenda do grupo, que só o leitor de tela lê, como nome do grupo).
    expect(premises).toHaveTextContent(
      /^Premissas da conta: Patrimônio total\s*Premissas\s*R\$\s2\.400,00 por mês · 5,10% ao ano acima da inflação · proventos reinvestidos · inflação de 4,25% ao ano$/,
    );
    // O resto, com o número e de onde vem cada uma, no ⓘ (todas continuam editáveis em "Editar").
    await user.click(within(first).getByRole("button", { name: "Todas as premissas e de onde vem cada uma: Patrimônio total" }));
    const tip = within(premises).getByRole("status");
    expect(tip).toHaveTextContent(/Aporte:\s*R\$\s2\.400,00 por mês\./);
    expect(tip).toHaveTextContent("Rentabilidade real: 5,10% ao ano.");
    expect(tip).toHaveTextContent("Inflação: 4,25% ao ano.");
    expect(tip).toHaveTextContent("Proventos: reinvestidos.");
    expect(tip).toHaveTextContent("Rendimento do dinheiro novo: 7,90% ao ano.");
    expect(tip).toHaveTextContent("Cenários: 2 pontos ao ano para cada lado.");
    expect(tip).not.toHaveTextContent("(sua)");
    expect(tip).toHaveTextContent(/O IPCA esperado pelo Focus do Banco Central de 2027 a 2030, pesquisa de 19\/11\/2026/);
    expect(tip).toHaveTextContent(/A da sua carteira em Desempenho nos últimos 12 meses, menos o IPCA do período/);

    const second = screen.getByRole("article", { name: "Valor em Criptomoedas" });
    const mine = within(second).getByRole("group", { name: "Premissas da conta: Valor em Criptomoedas" });
    expect(mine).toHaveTextContent(/R\$\s500,00 por mês · 12,00% ao ano acima da inflação · proventos retirados todo mês · inflação/);
    await user.click(within(second).getByRole("button", { name: "Todas as premissas e de onde vem cada uma: Valor em Criptomoedas" }));
    const own = within(mine).getByRole("status");
    expect(own).toHaveTextContent(/Aporte:\s*R\$\s500,00 por mês \(sua\)/);
    expect(own).toHaveTextContent("Rentabilidade real: 12,00% ao ano (sua).");
    expect(own).toHaveTextContent("Proventos: retirados todo mês (sua).");
    expect(within(second).getByRole("heading", { level: 4, name: /mais de 100 anos/ })).toBeInTheDocument();
  });

  it("a leitura da curva tem o termo de reais da época e de hoje, e um \"como ler\" por desenho vale para todas as faixas", async () => {
    const { user } = await openObjectives([sampleObjective(), sampleIncomeObjective()]);
    const card = await screen.findByRole("article", { name: "Patrimônio total" });
    const term = within(card).getByRole("button", { name: "Leitura da curva" });
    await user.click(term);
    expect(within(card).getByText(/Reais de hoje descontam a inflação/)).toBeInTheDocument();
    expect(repeatedMarks()).toEqual([]);
    // Um "como ler" por desenho (as curvas e o "e se"), embaixo das faixas: é o mesmo em todas.
    const readings = document.querySelectorAll(".how-to-read");
    expect(readings).toHaveLength(2);
    expect(readings[0]).toHaveTextContent(/O que mede.*Como ler.*traço em pé, o seu prazo/);
    expect(readings[1]).toHaveTextContent(/O que mede.*Quanto aportar por mês.*Como ler.*a sua está marcada/);
    for (const reading of readings) expect(reading.textContent).not.toMatch(ADVICE);
    // Desligado pelo botão do cabeçalho, some (não há "O seu número": o título do cartão já diz a data).
    await user.click(screen.getByRole("button", { name: "Como ler" }));
    expect(document.querySelectorAll(".how-to-read")).toHaveLength(0);
    expect(window.localStorage.getItem(HOW_TO_READ_KEY)).toBe("off");
  });

  it("a meta de renda aparece com o modo, a base do número e as premissas dela", async () => {
    const { user } = await openObjectives([
      sampleIncomeObjective(),
      sampleIncomeObjective({
        id: "o-renda-2",
        income_mode: "floor",
        target: 1_350,
        missing: 52.3,
        income_received_closed: 1_297.7,
        income_capacity: sampleIncomeCapacity({ missing: -50 }),
        received_eta: { month: "2027-05", month_12m: "2027-02" },
        projection: { state: "reached", months: null, month: null, ceiling: null },
      }),
    ]);
    const card = await screen.findByRole("article", { name: "Renda mensal (média)" });
    expect(within(card).getByText(/R\$\s3\.000,00 por mês/, { selector: "strong" })).toBeInTheDocument();
    expect(within(card).getByText("estimativa", { exact: false })).toBeInTheDocument();
    expect(within(card).getByRole("progressbar").getAttribute("aria-valuetext")).toMatch(/pela estimativa/);
    const premises = within(card).getByRole("group", { name: "Premissas da conta: Renda mensal (média)" });
    expect(premises).toHaveTextContent(/proventos reinvestidos, crescendo 0,00% ao ano acima da inflação · inflação de 4,25% ao ano$/);
    await user.click(within(card).getByRole("button", { name: "Todas as premissas e de onde vem cada uma: Renda mensal (média)" }));
    expect(within(premises).getByRole("status")).toHaveTextContent("Crescimento dos proventos: 0,00% ao ano, acima da inflação.");
    expect(premises).not.toHaveTextContent("Rentabilidade real");

    // Quanto falta na renda: pelo recebido no título (decisão do dono, 2026-12-04); a previsão nas duas bases embaixo.
    const missing = within(card).getByRole("region", { name: "Quanto falta" });
    expect(missing).toHaveTextContent(/Faltam R\$\s1\.598,00 por mês/);
    expect(missing).toHaveTextContent(/pelo recebido nos 12 meses fechados \(R\$\s1\.402,00 por mês\)/);
    expect(missing).toHaveTextContent(/Os ativos de hoje, pelo que pagaram por cota, pagariam R\$\s1\.645,83 por mês pela média de até 5 anos \(12 meses: R\$\s1\.700,00\)\./);
    expect(within(card).getByLabelText("Quanto falta em outras bases: Renda mensal (média)")).toHaveTextContent(
      /Previsão pela média de até 5 anosfaltariam R\$\s1\.354,17Previsão se repetir os 12 mesesfaltariam R\$\s1\.300,00/,
    );
    // O dinheiro novo rende o do caminho pela meta da carteira: aviso à vista, com os 12 meses ao lado.
    expect(within(card).getByLabelText("Avisos das premissas: Renda mensal (média)")).toHaveTextContent(
      "O dinheiro novo rende 7,90% ao ano: é o rendimento do caminho pela meta da carteira, pela média de até 5 anos (12 meses: 8,20%).",
    );

    // A previsão passa da meta e o recebido não: faltam pelo recebido, a data é a do recebido, e nada diz que chegou.
    const floor = screen.getByRole("article", { name: "Renda mensal (todo mês)" });
    expect(within(floor).getByRole("region", { name: "Quanto falta" })).toHaveTextContent(/Faltam R\$\s52,30 no menor mês/);
    expect(within(floor).getByText(/nenhum capital a mais é preciso\. O recebido ainda não chegou lá/)).toBeInTheDocument();
    expect(within(floor).getByRole("heading", { name: /^Pelo recebido, a meta chega em mai\/2027 só com os ativos de hoje, sem aporte/ })).toBeInTheDocument();
    expect(floor).not.toHaveTextContent(/já paga|já atingiu|meta alcançada/);
    expect(within(floor).queryByRole("region", { name: "Para chegar no prazo" })).not.toBeInTheDocument();
  });

  it("a curva troca de leitura e mostra os três cenários ao passar o ponteiro", async () => {
    const { user } = await openObjectives([sampleObjective()]);
    const card = await screen.findByRole("article", { name: "Patrimônio total" });
    const chart = within(card).getByRole("img");
    // Reais de hoje é a primeira opção e a aberta (decisão 5).
    const options = within(within(card).getByRole("group", { name: "Leitura da curva: Patrimônio total" })).getAllByRole("button");
    expect(options.map((o) => o.textContent)).toEqual(["Reais de hoje", "Reais da época"]);
    expect(options[0]).toHaveAttribute("aria-pressed", "true");
    // O resumo começa pela conclusão: a data que o ponto marca.
    expect(chart.getAttribute("aria-label")).toMatch(
      /em reais de hoje: no cenário base, a meta de R\$\s1\smi chega em mai\/2032\. A curva vai de R\$\s250\smil hoje/,
    );
    expect(card.querySelector(".proj-chart__cross-label")).toHaveTextContent("mai/2032");
    // A tabela de ano em ano, para o leitor de tela.
    expect(within(card).getByRole("table", { name: /de ano em ano/ })).toBeInTheDocument();

    await user.click(within(card).getByRole("button", { name: "Reais da época" }));
    expect(within(card).getByRole("button", { name: "Reais da época" })).toHaveAttribute("aria-pressed", "true");
    expect(within(card).getByRole("img").getAttribute("aria-label")).toMatch(/em reais da época: no cenário base, a meta de R\$\s1\smi chega em mar\/2031/);
    expect(card.querySelector(".proj-chart__cross-label")).toHaveTextContent("mar/2031");
    // O título segue a leitura; a lista traz a outra.
    expect(within(card).getByRole("heading", { level: 4, name: /a meta chega em mar\/2031/ })).toBeInTheDocument();
    expect(within(card).getByLabelText("Outras datas: Patrimônio total")).toHaveTextContent("Em reais de hojemai/2032 no base");

    const plot = within(card).getByTestId("projection-plot");
    vi.spyOn(plot, "getBoundingClientRect").mockReturnValue({ left: 0, width: 200, top: 0, height: 150, right: 200, bottom: 150, x: 0, y: 0, toJSON: () => ({}) });
    fireEvent.pointerMove(plot, { clientX: 190 });
    expect(card.querySelector(".chart__tooltip")).toHaveTextContent(/set\/2033.*Otimista.*Base.*Pessimista/);
    fireEvent.pointerLeave(plot);
    expect(card.querySelector(".chart__tooltip")).toBeNull();
  });

  it("diz quando a conta não chega à meta, sem ponto de cruzamento no desenho", async () => {
    const unreachable = { state: "unreachable", months: null, month: null, ceiling: null } as const;
    await openObjectives([
      sampleObjective({
        projection: unreachable,
        scenarios: {
          pessimistic: { nominal: unreachable, today: unreachable },
          base: { nominal: unreachable, today: unreachable },
          optimistic: { nominal: unreachable, today: unreachable },
        },
      }),
    ]);
    expect(await screen.findByText(/nada leva a conta até a meta\. Informe um aporte mensal/)).toBeInTheDocument();
    const card = screen.getByRole("article", { name: "Patrimônio total" });
    expect(card.querySelector(".proj-chart__cross")).toBeNull();
    expect(within(card).getByRole("img").getAttribute("aria-label")).toMatch(/a curva não chega à meta de R\$\s1\smi no período do gráfico/);
    expect(within(card).getByLabelText("Outras datas: Patrimônio total")).toHaveTextContent(
      "Otimista e pessimistanão chegaEm reais da épocanão chega",
    );
  });

  it("sem objetivo, convida a criar o primeiro", async () => {
    await openObjectives([]);
    expect(await screen.findByRole("heading", { name: "Nenhum objetivo ainda" })).toBeInTheDocument();
  });

  it("cria um objetivo de patrimônio no padrão das premissas", async () => {
    const { user, fake } = await openObjectives([]);
    await user.click(await screen.findByRole("button", { name: "Novo objetivo" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo objetivo" });
    expect(within(dialog).getByRole("button", { name: "Criar objetivo" })).toBeDisabled();
    expect(within(dialog).getByText(/A conta usa a média do dinheiro novo dos últimos 12 meses, do livro: compras menos vendas e menos os proventos/)).toBeInTheDocument();
    expect(within(dialog).getByText(/Padrão: 5,10%: a da sua carteira em Desempenho/)).toBeInTheDocument();
    expect(within(dialog).getByText(/Padrão: 4,25%: o IPCA esperado pelo Focus/)).toBeInTheDocument();
    await user.type(within(dialog).getByRole("textbox", { name: "Meta" }), "100000000");
    await user.click(within(dialog).getByRole("button", { name: "Criar objetivo" }));

    await waitFor(() => expect(fake.requests.find((r) => r.method === "POST")?.body).toEqual({ kind: "net_worth", target: 1_000_000 }));
    expect(await screen.findByText("Objetivo criado.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByRole("article", { name: "Patrimônio total" })).toBeInTheDocument();
  });

  it("cria um objetivo por classe com as premissas próprias", async () => {
    const { user, fake } = await openObjectives([]);
    await user.click(await screen.findByRole("button", { name: "Novo objetivo" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo objetivo" });
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "O que medir" }), "class_value");
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Classe" }), "crypto");
    await user.type(within(dialog).getByRole("textbox", { name: "Meta" }), "5000000");

    await user.click(within(dialog).getByRole("switch", { name: /Retirar os proventos/ }));
    await fill(user, within(dialog).getByRole("textbox", { name: "Rentabilidade acima da inflação (% ao ano)" }), "6,5");
    await fill(user, within(dialog).getByRole("textbox", { name: "Inflação (% ao ano)" }), "4");
    await fill(user, within(dialog).getByRole("textbox", { name: "Amplitude dos cenários (pontos ao ano)" }), "3");
    // A meta de renda não tem crescimento aqui: o campo é só dela.
    expect(within(dialog).queryByRole("textbox", { name: /Crescimento dos proventos/ })).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Criar objetivo" }));

    await waitFor(() =>
      expect(fake.requests.find((r) => r.method === "POST")?.body).toEqual({
        kind: "class_value",
        asset_class: "crypto",
        target: 50_000,
        reinvest_income: false,
        real_return: 6.5,
        inflation: 4,
        scenario_spread: 3,
      }),
    );
  });

  it("cria com o aporte informado no lugar da média do livro", async () => {
    const { user, fake } = await openObjectives([]);
    await user.click(await screen.findByRole("button", { name: "Novo objetivo" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo objetivo" });
    await user.type(within(dialog).getByRole("textbox", { name: "Meta" }), "500000");
    await user.click(within(dialog).getByRole("switch", { name: /Informar o meu aporte/ }));
    expect(within(dialog).getByText(/corrigido pela inflação a cada mês/)).toBeInTheDocument();
    await user.type(within(dialog).getByRole("textbox", { name: "Aporte por mês" }), "75000");
    await user.click(within(dialog).getByRole("button", { name: "Criar objetivo" }));
    await waitFor(() =>
      expect(fake.requests.find((r) => r.method === "POST")?.body).toEqual({ kind: "net_worth", target: 5000, monthly_contribution: 750 }),
    );
  });

  it("cria a meta de renda pelo piso; com uma já criada, a segunda vira outro degrau", async () => {
    const { user, fake } = await openObjectives([]);
    await user.click(await screen.findByRole("button", { name: "Novo objetivo" }));
    let dialog = await screen.findByRole("dialog", { name: "Novo objetivo" });
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "O que medir" }), "monthly_income");
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Como a renda conta" }), "floor");
    expect(within(dialog).getByText(/o pior mês de 12 seguidos/)).toBeInTheDocument();
    expect(within(dialog).queryByRole("textbox", { name: /Rentabilidade acima/ })).not.toBeInTheDocument();
    await user.type(within(dialog).getByRole("textbox", { name: "Meta por mês" }), "300000");
    await fill(user, within(dialog).getByRole("textbox", { name: /Crescimento dos proventos/ }), "1,5");
    await user.click(within(dialog).getByRole("button", { name: "Criar objetivo" }));
    await waitFor(() =>
      expect(fake.requests.find((r) => r.method === "POST")?.body).toEqual({
        kind: "monthly_income",
        target: 3000,
        income_mode: "floor",
        income_growth: 1.5,
      }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await user.click(await screen.findByRole("button", { name: "Novo objetivo" }));
    dialog = await screen.findByRole("dialog", { name: "Novo objetivo" });
    // Uma segunda meta de renda é aceita: vira mais um degrau, e a folha diz isso.
    expect(within(dialog).getByRole("option", { name: "Renda mensal" })).toBeEnabled();
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "O que medir" }), "monthly_income");
    expect(within(dialog).getByText(/esta vira mais um degrau/)).toBeInTheDocument();
  });

  it("taxa fora da faixa trava o botão e explica", async () => {
    const { user } = await openObjectives([]);
    await user.click(await screen.findByRole("button", { name: "Novo objetivo" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo objetivo" });
    await user.type(within(dialog).getByRole("textbox", { name: "Meta" }), "100000");
    const rate = within(dialog).getByRole("textbox", { name: "Rentabilidade acima da inflação (% ao ano)" });
    await fill(user, rate, "300");
    expect(within(dialog).getByRole("alert")).toHaveTextContent("Use um número de -50 a 50.");
    expect(within(dialog).getByRole("button", { name: "Criar objetivo" })).toBeDisabled();
    await fill(user, rate, "abc");
    expect(within(dialog).getByRole("button", { name: "Criar objetivo" })).toBeDisabled();
    await user.clear(rate);
    expect(within(dialog).getByRole("button", { name: "Criar objetivo" })).toBeEnabled();
  });

  it("mostra o erro do servidor sem fechar a folha", async () => {
    const { user } = await openObjectives([]);
    server.use(
      http.post("/api/v1/objectives", () =>
        HttpResponse.json(
          { type: "urn:prumo:error:validation_failed", title: "Dado inválido", status: 422, code: "validation_failed", detail: "A meta precisa ser maior que zero." },
          { status: 422, headers: { "Content-Type": "application/problem+json" } },
        ),
      ),
    );
    await user.click(await screen.findByRole("button", { name: "Novo objetivo" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo objetivo" });
    await user.type(within(dialog).getByRole("textbox", { name: "Meta" }), "100");
    await user.click(within(dialog).getByRole("button", { name: "Criar objetivo" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("maior que zero");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("edita a meta e as premissas; campo vazio e chave desligada voltam ao padrão", async () => {
    const { user, fake } = await openObjectives([
      sampleObjective({
        premises: { ...noPremises, monthly_contribution: 3000, real_return: 8, inflation: 4.5 },
        assumptions: { ...sampleAssumptions, monthly_contribution: 3000, contribution_source: "informed", real_return_percent: 8, return_source: "informed" },
      }),
    ]);
    await user.click(await screen.findByRole("button", { name: "Editar objetivo: Patrimônio total" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar objetivo" });
    expect(within(dialog).getByText(/O tipo e a classe não mudam/)).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Meta" })).toHaveValue(formatBRL(1_000_000));
    expect(within(dialog).getByRole("textbox", { name: "Aporte por mês" })).toHaveValue(formatBRL(3000));
    const rate = within(dialog).getByRole("textbox", { name: "Rentabilidade acima da inflação (% ao ano)" });
    expect(rate).toHaveValue("8");
    const inflation = within(dialog).getByRole("textbox", { name: "Inflação (% ao ano)" });
    expect(inflation).toHaveValue("4,5");

    await user.click(within(dialog).getByRole("switch", { name: /Informar o meu aporte/ }));
    await fill(user, rate, "10,25");
    await user.clear(inflation);
    const target = within(dialog).getByRole("textbox", { name: "Meta" });
    await user.clear(target);
    await user.type(target, "150000000");
    await user.click(within(dialog).getByRole("button", { name: "Salvar objetivo" }));

    await waitFor(() =>
      expect(fake.requests.find((r) => r.method === "PATCH")).toEqual({
        method: "PATCH",
        path: "/api/v1/objectives/o-1",
        body: {
          target: 1_500_000,
          monthly_contribution: null,
          reinvest_income: null,
          real_return: 10.25,
          inflation: null,
          income_yield: null,
          scenario_spread: null,
          target_date: null,
        },
      }),
    );
    expect(await screen.findByText("Objetivo salvo.")).toBeInTheDocument();
  });

  it("na edição da meta de renda, o modo vai junto", async () => {
    const { user, fake } = await openObjectives([sampleIncomeObjective()]);
    await user.click(await screen.findByRole("button", { name: "Editar objetivo: Renda mensal (média)" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar objetivo" });
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Como a renda conta" }), "floor");
    await user.click(within(dialog).getByRole("button", { name: "Salvar objetivo" }));
    await waitFor(() => expect(fake.requests.find((r) => r.method === "PATCH")?.body).toMatchObject({ income_mode: "floor", income_growth: null }));
  });

  it("remove só depois de confirmar", async () => {
    const { user, fake } = await openObjectives();
    await user.click(await screen.findByRole("button", { name: "Remover objetivo: Patrimônio total" }));
    const confirm = screen.getByRole("group", { name: "Confirmar remoção: Patrimônio total" });
    await user.click(within(confirm).getByRole("button", { name: "Manter" }));
    expect(fake.requests.some((r) => r.method === "DELETE")).toBe(false);

    await user.click(screen.getByRole("button", { name: "Remover objetivo: Patrimônio total" }));
    await user.click(
      within(screen.getByRole("group", { name: "Confirmar remoção: Patrimônio total" })).getByRole("button", { name: "Remover" }),
    );
    await waitFor(() => expect(fake.requests.find((r) => r.method === "DELETE")?.path).toBe("/api/v1/objectives/o-1"));
    expect(await screen.findByText("Objetivo removido.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("article", { name: "Patrimônio total" })).not.toBeInTheDocument());
  });

  it("falha ao carregar: mostra o erro e tenta de novo", async () => {
    let calls = 0;
    server.use(
      http.get("/api/v1/objectives", () => {
        calls += 1;
        return calls === 1
          ? new HttpResponse(null, { status: 500 })
          : HttpResponse.json({ defaults: sampleDefaults, objectives: [] });
      }),
    );
    const { user } = renderApp("ajustes/objetivos");
    expect(await screen.findByRole("heading", { name: "Não consegui carregar os objetivos" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { name: "Nenhum objetivo ainda" })).toBeInTheDocument();
  });
});
