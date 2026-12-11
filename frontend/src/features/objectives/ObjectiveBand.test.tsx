import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { NeedResponse, Objective } from "../../api/objectivesTypes";
import { formatMonth } from "../../lib/objectives";
import {
  fakeObjectives,
  needWithoutDeadline,
  sampleAssumptions,
  sampleIncomeObjective,
  sampleNeed,
  sampleObjective,
} from "../../test/objectivesHandlers";
import { renderApp } from "../../test/render";
import { ADVICE } from "../../test/riskPages";
import { server } from "../../test/server";
import { repeatedMarks } from "../../test/termMarks";
import { currentMonth } from "./needStory";

async function openBand(initial: Objective[], need?: (objective: Objective | undefined, deadline: string | null) => NeedResponse) {
  const fake = fakeObjectives(initial, [], need);
  server.use(...fake.handlers);
  const rendered = renderApp("planejar/objetivos");
  const name = initial[0]?.kind === "monthly_income" ? "Renda mensal (média)" : "Patrimônio total";
  const band = await screen.findByRole("article", { name });
  return { ...rendered, fake, band };
}

const timed = (overrides: Partial<Objective> = {}) => sampleObjective({ target_date: "2032-12", ...overrides });

/** O texto visível da faixa, sem os balões fechados. */
const visibleText = (element: HTMLElement) => element.textContent ?? "";

describe("Objetivos: quanto falta e o aporte para o prazo", () => {
  it("o cabeçalho leva às Estratégias deste objetivo, ao lado de Editar e Remover", async () => {
    const { band } = await openBand([timed()]);
    const link = within(band).getByRole("link", { name: "Estratégias deste objetivo" });
    expect(link).toHaveAttribute("href", "#/planejar/estrategias?objetivo=o-1");
    // Neutro: o dourado da faixa é do "Faltam" (dinheiro); repetido em cada faixa, deixaria de dizer algo (frente C, 2026-12-09).
    expect(link).toHaveClass("btn--ghost");
    expect(link).not.toHaveClass("btn--soft");
    expect(band).toHaveAttribute("id", "objetivo-o-1");
  });

  it("livro curto: o aviso das premissas diz de quantos meses sai a média do aporte", async () => {
    const assumptions = { ...sampleAssumptions, return_source: "informed" as const, contribution_months: 7 };
    const { band } = await openBand([timed({ assumptions })]);
    expect(within(band).getByLabelText("Avisos das premissas: Patrimônio total")).toHaveTextContent(
      /O aporte de R\$\s2\.400,00 é a média do dinheiro novo de 7 meses do livro; com pouco histórico, essa média muda rápido\./,
    );
  });

  it("com prazo guardado: quanto falta nas duas leituras, a data contra o prazo, o aporte nos três cenários e o traço na curva", async () => {
    const { band } = await openBand([timed()]);
    expect(within(band).getByText(/em reais de hoje ·/)).toHaveTextContent(/Meta de R\$\s1\.000\.000,00 em reais de hoje · prazo dez\/2032/);

    const deadline = within(band).getByRole("region", { name: "Para chegar no prazo" });
    expect(
      await within(deadline).findByRole("heading", {
        level: 4,
        name: /^Para chegar em dez\/2032, a conta pede R\$\s5\.335,64 por mês no cenário base: R\$\s2\.935,64 a mais que a premissa\.$/,
      }),
    ).toBeInTheDocument();
    expect(within(deadline).getByText("guardado")).toBeInTheDocument();
    expect(within(deadline).getByLabelText("Prazo")).toHaveValue("2032-12");
    const scenarios = within(deadline).getByLabelText(/^Aporte por mês para o prazo nos três cenários/);
    expect(scenarios).toHaveTextContent(/Otimista \(7,10% ao ano\)R\$\s4\.447,72/);
    expect(scenarios).toHaveTextContent(/Base \(5,10%\)R\$\s5\.335,64/);
    expect(scenarios).toHaveTextContent(/Pessimista \(3,10%\)R\$\s6\.269,20/);
    expect(scenarios).toHaveTextContent(/Em reais da época \(a meta como número fixo\)R\$\s3\.290,93 no base/);

    // A leitura da época do quanto falta só aparece com o prazo (o mês de referência).
    expect(within(band).getByLabelText("Quanto falta em outras bases: Patrimônio total")).toHaveTextContent(
      /Em reais da época, até dez\/2032R\$\s509\.411,56/,
    );

    // A data do base contra o prazo, e o traço em pé com o nome.
    expect(within(band).getByRole("heading", { level: 4, name: "Cenário base: a meta chega em mai/2032, 7 meses antes do seu prazo." })).toBeInTheDocument();
    expect(within(band).getByTestId("projection-deadline")).toHaveTextContent("Prazo dez/2032");
    expect(within(band).getByRole("img").getAttribute("aria-label")).toMatch(/O traço em pé marca o seu prazo, dez\/2032\.$/);

    // O "e se": duas tabelas com título-conclusão e a linha da premissa marcada por escrito e em negrito.
    const whatIf = within(band).getByRole("region", { name: "E se as premissas forem outras?" });
    expect(
      within(whatIf).getByRole("heading", { level: 4, name: "Entre 0% e 8% ao ano acima da inflação, a meta chega entre abr/2037 e jan/2053." }),
    ).toBeInTheDocument();
    const rates = within(whatIf).getByRole("table", { name: /^Se a rentabilidade for outra/ });
    expect(within(rates).getByRole("columnheader", { name: "Aporte por mês para dez/2032" })).toBeInTheDocument();
    expect(within(rates).getByRole("columnheader", { name: /Chega com R\$\s2\.400,00 por mês/ })).toBeInTheDocument();
    const premise = within(rates).getByRole("rowheader", { name: "5,10% (sua premissa)" });
    expect(premise.querySelector("strong")).not.toBeNull();
    expect(within(rates).getAllByRole("row")).toHaveLength(7);
    expect(
      within(whatIf).getByRole("heading", { level: 4, name: "Com o dobro do aporte de hoje, a meta chega em ago/2035, 4 anos e 4 meses antes." }),
    ).toBeInTheDocument();
    const amounts = within(whatIf).getByRole("table", { name: /^Se o aporte for outro/ });
    expect(within(amounts).getByRole("rowheader", { name: /R\$\s2\.400,00 \(o de hoje\)/ }).querySelector("strong")).not.toBeNull();
    expect(amounts).toHaveTextContent(/R\$\s4\.800,00 \(o dobro\)ago\/2035/);

    // Avisos das premissas, à vista; um termo por bloco; nenhuma palavra de conselho.
    expect(within(band).getByLabelText("Avisos das premissas: Patrimônio total")).toHaveTextContent(
      /A rentabilidade de 5,10% foi medida em 12 meses da carteira; um ano não é premissa de longo prazo\./,
    );
    expect(repeatedMarks()).toEqual([]);
    expect(visibleText(band)).not.toMatch(ADVICE);
    expect(screen.getByText(/objetivo com prazo/)).toHaveTextContent("Com o aporte de hoje, o objetivo com prazo chega a tempo no cenário base.");
  });

  it("trocar o mês recalcula só para ver; voltar e guardar", async () => {
    const { user, band, fake } = await openBand([timed()]);
    const deadline = within(band).getByRole("region", { name: "Para chegar no prazo" });
    await within(deadline).findByRole("heading", { level: 4, name: /^Para chegar em dez\/2032/ });

    fireEvent.change(within(deadline).getByLabelText("Prazo"), { target: { value: "2036-06" } });
    expect(await within(deadline).findByRole("heading", { level: 4, name: /^Para chegar em jun\/2036/ })).toBeInTheDocument();
    expect(fake.needs).toContainEqual({ id: "o-1", deadline: "2036-06" });
    expect(within(deadline).getByText("só para ver")).toBeInTheDocument();
    // Nada foi gravado: o cabeçalho segue no prazo guardado, e a data se mede contra o mês que está na tela.
    expect(within(band).getByText(/em reais de hoje ·/)).toHaveTextContent("prazo dez/2032");
    expect(within(band).getByRole("heading", { level: 4, name: /a meta chega em mai\/2032, 4 anos e 1 mês antes do seu prazo\./ })).toBeInTheDocument();
    expect(fake.requests.some((r) => r.method === "PATCH")).toBe(false);

    await user.click(within(deadline).getByRole("button", { name: "Voltar a dez/2032" }));
    expect(within(deadline).getByLabelText("Prazo")).toHaveValue("2032-12");
    expect(within(deadline).getByText("guardado")).toBeInTheDocument();

    fireEvent.change(within(deadline).getByLabelText("Prazo"), { target: { value: "2036-06" } });
    await user.click(within(deadline).getByRole("button", { name: /^Guardar este prazo/ }));
    await waitFor(() => expect(fake.requests.find((r) => r.method === "PATCH")).toEqual({ method: "PATCH", path: "/api/v1/objectives/o-1", body: { target_date: "2036-06" } }));
    expect(await screen.findByText("Prazo guardado.")).toBeInTheDocument();
    await waitFor(() => expect(within(band).getByText(/em reais de hoje ·/)).toHaveTextContent("prazo jun/2036"));
    expect(within(deadline).getByText("guardado")).toBeInTheDocument();
  });

  it("mês de hoje ou passado: diz o mês e não pergunta ao servidor", async () => {
    const { band, fake } = await openBand([timed()]);
    const deadline = within(band).getByRole("region", { name: "Para chegar no prazo" });
    await within(deadline).findByRole("heading", { level: 4, name: /^Para chegar em/ });
    const today = currentMonth();
    fireEvent.change(within(deadline).getByLabelText("Prazo"), { target: { value: today } });
    expect(within(deadline).getByRole("alert")).toHaveTextContent(`Escolha um mês depois de ${formatMonth(today)}.`);
    expect(within(deadline).getByLabelText("Prazo")).toHaveAttribute("aria-invalid", "true");
    expect(within(deadline).queryByRole("heading", { level: 4 })).not.toBeInTheDocument();
    expect(fake.needs.some((n) => n.deadline === today)).toBe(false);
  });

  it("sem prazo: convida a escolher, e o \"e se\" fica só com a data", async () => {
    const { user, band } = await openBand([sampleObjective()]);
    expect(within(band).getByText(/em reais de hoje ·/)).toHaveTextContent("sem prazo");
    const deadline = within(band).getByRole("region", { name: "Para chegar no prazo" });
    expect(await within(deadline).findByText(/^Sem prazo escolhido\. Escolha um mês no campo acima/)).toBeInTheDocument();
    expect(within(deadline).queryByText("guardado")).not.toBeInTheDocument();
    const rates = await within(band).findByRole("table", { name: /^Se a rentabilidade for outra/ });
    expect(within(rates).queryByRole("columnheader", { name: /Aporte por mês para/ })).not.toBeInTheDocument();
    expect(within(band).queryByTestId("projection-deadline")).not.toBeInTheDocument();
    expect(within(band).queryByLabelText("Quanto falta em outras bases: Patrimônio total")).not.toBeInTheDocument();

    fireEvent.change(within(deadline).getByLabelText("Prazo"), { target: { value: "2032-06" } });
    expect(await within(deadline).findByRole("heading", { level: 4, name: /^Para chegar em jun\/2032/ })).toBeInTheDocument();
    await user.click(within(deadline).getByRole("button", { name: "Voltar a sem prazo" }));
    expect(await within(deadline).findByText(/^Sem prazo escolhido/)).toBeInTheDocument();
  });

  it("falha no /need: só o prazo e o \"e se\" dizem, e tentam de novo", async () => {
    let calls = 0;
    const fake = fakeObjectives([timed()]);
    // O primeiro que casa responde: a falha vem antes do `/need` do objetivo em memória.
    server.use(
      http.get("/api/v1/objectives/:id/need", () => {
        calls += 1;
        return calls === 1 ? new HttpResponse(null, { status: 500 }) : HttpResponse.json(sampleNeed({ deadline: "2032-12" }));
      }),
      ...fake.handlers,
    );
    const { user } = renderApp("planejar/objetivos");
    const band = await screen.findByRole("article", { name: "Patrimônio total" });
    const deadline = within(band).getByRole("region", { name: "Para chegar no prazo" });
    expect(await within(deadline).findByRole("alert")).toHaveTextContent("Não consegui calcular o aporte para o prazo agora.");
    expect(within(band).getByRole("region", { name: "E se as premissas forem outras?" })).toHaveTextContent(/Não consegui calcular/);
    // O resto da faixa segue.
    expect(within(band).getByRole("region", { name: "Quanto falta" })).toHaveTextContent(/R\$\s750\.000,00/);
    await user.click(within(deadline).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(deadline).findByRole("heading", { level: 4, name: /^Para chegar em dez\/2032/ })).toBeInTheDocument();
  });

  it("o 422 do servidor vira a mensagem do campo", async () => {
    const fake = fakeObjectives([timed()]);
    server.use(
      http.get("/api/v1/objectives/:id/need", () =>
        HttpResponse.json(
          { type: "urn:prumo:error:deadline_in_the_past", title: "O prazo precisa ser depois do mes de hoje", status: 422, code: "deadline_in_the_past", detail: "O prazo precisa ser depois de 12/2026." },
          { status: 422, headers: { "Content-Type": "application/problem+json" } },
        ),
      ),
      ...fake.handlers,
    );
    renderApp("planejar/objetivos");
    const band = await screen.findByRole("article", { name: "Patrimônio total" });
    const deadline = within(band).getByRole("region", { name: "Para chegar no prazo" });
    expect(await within(deadline).findByRole("alert")).toHaveTextContent(`Escolha um mês depois de ${formatMonth(currentMonth())}.`);
  });

  it("prazo guardado que já passou: diz, sem conta", async () => {
    const { band } = await openBand([timed({ target_date: "2026-01" })], () => ({
      ...needWithoutDeadline(),
      deadline: "2026-01",
      deadline_source: "saved",
      saved_deadline: "2026-01",
      deadline_passed: true,
    }));
    const deadline = within(band).getByRole("region", { name: "Para chegar no prazo" });
    expect(await within(deadline).findByRole("status")).toHaveTextContent(/O prazo guardado, jan\/2026, já passou\. Escolha um mês depois de/);
    expect(within(deadline).queryByRole("heading", { level: 4 })).not.toBeInTheDocument();
  });

  it("prazo que pede muito: o número, os cenários e quantas vezes o aporte médio", async () => {
    const { band } = await openBand([timed()], (_o, deadline) => sampleNeed({ deadline: deadline ?? "2032-12", times_average: 6.4 }));
    expect(await within(band).findByRole("heading", { level: 4, name: /no cenário base: 6,4 vezes o seu aporte médio\.$/ })).toBeInTheDocument();
  });

  it("na renda, a tabela varia o rendimento do dinheiro novo e traz o capital à vista", async () => {
    const income = sampleIncomeObjective({ target_date: "2030-12" });
    const base = sampleNeed();
    const { band } = await openBand([income], () => ({
      ...base,
      objective_id: income.id,
      measure: "income_average",
      deadline: "2030-12",
      sensitivity: {
        lever: "income_yield",
        rows: [4, 6, 7.9, 8, 10, 12].map((rate) => ({
          rate_percent: rate,
          premise: rate === 7.9,
          required_contribution: { amount: 9000 - rate * 500, already_enough: false, reason: null },
          eta: { state: "eta", months: 60, month: "2031-12", ceiling: null },
          capital: Math.round((12 * 1354.17) / (rate / 100)),
        })),
      },
    }));
    const rates = await within(band).findByRole("table", { name: /^Se o rendimento for outro/ });
    expect(within(rates).getByRole("columnheader", { name: "Capital à vista para a meta" })).toBeInTheDocument();
    // Na renda, a data é previsão: a coluna diz (revisão do designer, C1).
    expect(within(rates).getByRole("columnheader", { name: "Previsão com o aporte de hoje" })).toBeInTheDocument();
    expect(within(rates).getByRole("rowheader", { name: "7,90% (sua premissa)" })).toBeInTheDocument();
    expect(
      within(band).getByRole("heading", { level: 4, name: "Entre 4% e 12% ao ano de rendimento do dinheiro novo, pela previsão, a renda chegaria à meta em dez/2031." }),
    ).toBeInTheDocument();
    expect(await within(band).findByRole("heading", { level: 4, name: /^Para chegar em dez\/2030, a conta pede/ })).toBeInTheDocument();
    expect(within(band).getByLabelText(/^Aporte por mês para o prazo/)).toHaveTextContent("Otimista (proventos crescendo 2,00% ao ano)");
  });
});

/** As linhas de uma tabela, pelo nome da linha (o `<th scope="row">`). */
const rowNames = (table: HTMLElement) => within(table).getAllByRole("rowheader").map((cell) => (cell.textContent ?? "").replaceAll("\u00a0", " "));

describe("Objetivos: ordenar as tabelas \"e se\"", () => {
  it("se a taxa for outra: da menor taxa para a maior; a data ordena da mais cedo e a premissa vai junto", async () => {
    const { user, band } = await openBand([timed()]);
    const rates = await within(band).findByRole("table", { name: /^Se a rentabilidade for outra/ });
    expect(rates).toHaveAccessibleName(/Ordenada por Rentabilidade real ao ano, menor primeiro\. Os cabeçalhos com botão ordenam\.$/);
    expect(within(rates).getByRole("columnheader", { name: "Rentabilidade real ao ano" })).toHaveAttribute("aria-sort", "ascending");
    expect(rowNames(rates)).toEqual(["0%", "2%", "4%", "5,10% (sua premissa)", "6%", "8%"]);
    // Nenhuma opção leva o aporte em reais: a coluna da data entra pelo nome.
    const whatIf = within(band).getByRole("region", { name: "E se as premissas forem outras?" });
    const select = within(whatIf).getAllByRole("combobox", { name: "Ordenar por" })[0] as HTMLSelectElement;
    expect([...select.options].map((option) => option.textContent)).toEqual([
      "Rentabilidade real ao ano (padrão)",
      "Aporte por mês para dez/2032",
      "Chega com o aporte de hoje",
    ]);

    await user.click(within(rates).getByRole("button", { name: /^Chega com R\$\s2\.400,00 por mês$/ }));
    expect(within(rates).getByRole("columnheader", { name: /^Chega com/ })).toHaveAttribute("aria-sort", "ascending");
    expect(rowNames(rates)).toEqual(["8%", "6%", "5,10% (sua premissa)", "4%", "2%", "0%"]);
    expect(within(whatIf).getByRole("button", { name: "Sentido: Mais cedo primeiro" })).toBeInTheDocument();
    expect(window.localStorage.getItem("prumo.sort.v1.objetivos.e-se-taxa")).toBe('{"by":"eta","dir":"asc"}');

    await user.click(within(rates).getByRole("button", { name: "Aporte por mês para dez/2032" }));
    expect(rowNames(rates)).toEqual(["0%", "2%", "4%", "5,10% (sua premissa)", "6%", "8%"]);
    expect(within(rates).getByRole("columnheader", { name: "Aporte por mês para dez/2032" })).toHaveAttribute("aria-sort", "descending");
  });

  it("se o aporte for outro: do menor aporte para o maior; a data inverte, e o aporte de hoje vai junto", async () => {
    const { user, band } = await openBand([timed()]);
    const amounts = await within(band).findByRole("table", { name: /^Se o aporte for outro/ });
    const names = () => rowNames(amounts).map((name) => name.replace(/^R\$\s?[\d.,]+ /, ""));
    expect(names()).toEqual(["(metade)", "(o de hoje)", "(1,5 vez)", "(o dobro)"]);
    await user.click(within(amounts).getByRole("button", { name: "Chega em (base)" }));
    expect(names()).toEqual(["(o dobro)", "(1,5 vez)", "(o de hoje)", "(metade)"]);
    await user.click(within(amounts).getByRole("button", { name: "Chega em (base)" }));
    expect(names()).toEqual(["(metade)", "(o de hoje)", "(1,5 vez)", "(o dobro)"]);
    expect(within(amounts).getByRole("columnheader", { name: "Chega em (base)" })).toHaveAttribute("aria-sort", "descending");
    expect(window.localStorage.getItem("prumo.sort.v1.objetivos.e-se-aporte")).toBe('{"by":"eta","dir":"desc"}');
  });

  it("as faixas dividem a ordem: ordenar numa reordena a outra; a coluna que falta numa abre no padrão sem perder a escolha", async () => {
    const classGoal = sampleObjective({ id: "o-2", kind: "class_value", asset_class: "br_stocks", target: 300_000 });
    const fake = fakeObjectives([timed(), classGoal]);
    server.use(...fake.handlers);
    const { user } = renderApp("planejar/objetivos");
    const first = await screen.findByRole("article", { name: "Patrimônio total" });
    const second = await screen.findByRole("article", { name: "Valor em Ações Nacionais" });
    const firstRates = await within(first).findByRole("table", { name: /^Se a rentabilidade for outra/ });
    const secondRates = await within(second).findByRole("table", { name: /^Se a rentabilidade for outra/ });

    await user.click(within(firstRates).getByRole("button", { name: /^Chega com/ }));
    expect(rowNames(secondRates)[0]).toBe("8%");
    expect(within(secondRates).getByRole("columnheader", { name: /^Chega com/ })).toHaveAttribute("aria-sort", "ascending");

    // Só a faixa com prazo tem "Aporte por mês para…": na outra, a tabela abre no padrão e a escolha fica guardada.
    await user.click(within(firstRates).getByRole("button", { name: "Aporte por mês para dez/2032" }));
    expect(within(secondRates).getByRole("columnheader", { name: "Rentabilidade real ao ano" })).toHaveAttribute("aria-sort", "ascending");
    expect(window.localStorage.getItem("prumo.sort.v1.objetivos.e-se-taxa")).toBe('{"by":"required","dir":"desc"}');
    // O anúncio sai uma vez, na faixa onde a pessoa ordenou.
    expect(screen.getAllByText("Ordenado por Aporte por mês para dez/2032, maior primeiro.")).toHaveLength(1);
  });
});

describe("Objetivos: o prazo na folha", () => {
  it("cria com prazo; mês passado trava o botão e explica ao sair do campo", async () => {
    const { user, fake } = await openBand([sampleObjective()]);
    await user.click(screen.getByRole("button", { name: "Novo objetivo" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo objetivo" });
    expect(within(dialog).getByText("Em reais de hoje: o poder de compra de agora. A leitura em reais da época aparece ao lado, na tela.")).toBeInTheDocument();
    expect(within(dialog).getByText(/Com um prazo, o Prumo mostra quanto aportar por mês para chegar lá, em três cenários\./)).toBeInTheDocument();
    await user.type(within(dialog).getByRole("textbox", { name: "Meta" }), "100000000");
    const field = within(dialog).getByLabelText("Prazo (opcional)");
    fireEvent.change(field, { target: { value: "2020-01" } });
    fireEvent.blur(field);
    expect(within(dialog).getByRole("alert")).toHaveTextContent(`Escolha um mês depois de ${formatMonth(currentMonth())}.`);
    expect(within(dialog).getByRole("button", { name: "Criar objetivo" })).toBeDisabled();
    fireEvent.change(field, { target: { value: "2035-06" } });
    await user.click(within(dialog).getByRole("button", { name: "Criar objetivo" }));
    await waitFor(() =>
      expect(fake.requests.find((r) => r.method === "POST")?.body).toEqual({ kind: "net_worth", target: 1_000_000, target_date: "2035-06" }),
    );
  });

  it("na edição, o prazo vem preenchido; vazio tira o prazo", async () => {
    const { user, fake } = await openBand([timed()]);
    await user.click(screen.getByRole("button", { name: "Editar objetivo: Patrimônio total" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar objetivo" });
    const field = within(dialog).getByLabelText("Prazo (opcional)");
    expect(field).toHaveValue("2032-12");
    fireEvent.change(field, { target: { value: "" } });
    await user.click(within(dialog).getByRole("button", { name: "Salvar objetivo" }));
    await waitFor(() => expect(fake.requests.find((r) => r.method === "PATCH")?.body).toMatchObject({ target_date: null }));
  });

  it("na renda, cada modo diz como a renda conta", async () => {
    const { user } = await openBand([sampleIncomeObjective()]);
    await user.click(screen.getByRole("button", { name: "Editar objetivo: Renda mensal (média)" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar objetivo" });
    expect(within(dialog).getByText(/^Média por mês: a soma do ano ÷ 12\./)).toBeInTheDocument();
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Como a renda conta" }), "floor");
    expect(within(dialog).getByText(/^Todo mês: o menor mês do ano precisa chegar à meta\./)).toBeInTheDocument();
  });
});
