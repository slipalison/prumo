import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { IncomeEvent, IncomeSummary } from "../../api/incomeTypes";
import { emptySummary, estimateOf, knownYield, sampleEvent, sampleSummary, serveIncomeEvents } from "../../test/incomeHandlers";
import { defaultChecklists, defaultGoals, toPortfolio, type StoredAsset } from "../../test/fixtures";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";

const problem = (status: number, code: string, detail: string) =>
  HttpResponse.json(
    { type: `urn:prumo:error:${code}`, title: "Dados inválidos", status, code, detail },
    { status, headers: { "Content-Type": "application/problem+json" } },
  );

function useSummary(summary: IncomeSummary) {
  server.use(http.get("/api/v1/income/summary", () => HttpResponse.json(summary)));
}

/** O livro do servidor: as duas listas (a receber e lançados) saem dele, filtradas e ordenadas. */
function useEvents(events: IncomeEvent[]) {
  server.use(serveIncomeEvents(events));
}

async function openIncome() {
  const rendered = renderApp("renda");
  await screen.findByRole("heading", { name: "Quanto sua carteira paga?" });
  return rendered;
}

/** Abre o ⓘ de nome `name` (a explicação só entra na tela quando a pessoa pede). */
async function openTip(user: ReturnType<typeof userEvent.setup>, root: HTMLElement, name: string) {
  await user.click(within(root).getByRole("button", { name }));
  // Os termos do glossário também abrem num balão de status: vale o que tem texto (o que acabou de abrir).
  const open = within(root)
    .getAllByRole("status")
    .filter((status) => (status.textContent ?? "") !== "");
  expect(open).toHaveLength(1);
  return open[0] as HTMLElement;
}

/** Abre a lista de proventos lançados, que fica recolhida. */
async function openLedger(user: ReturnType<typeof userEvent.setup>) {
  const ledger = await screen.findByRole("region", { name: "Proventos lançados" });
  await user.click(within(ledger).getByText("Proventos lançados"));
  return ledger;
}

const requestsTo = (method: string, path: string) =>
  getDb().requests.filter((r) => r.method === method && r.path === path);

describe("Renda: navegação", () => {
  it("tem a aba Renda e abre a tela", async () => {
    const { user } = renderApp("aportar");
    await screen.findByRole("heading", { name: "Quanto você vai aportar?" });
    await user.click(screen.getByRole("link", { name: "Renda" }));
    expect(await screen.findByRole("heading", { name: "Quanto sua carteira paga?" })).toBeInTheDocument();
    expect(document.title).toBe("Proventos · Renda · Prumo");
    // A Agenda é área própria, ao lado da Renda no primeiro nível.
    expect(within(screen.getByRole("navigation", { name: "Principal" })).getByRole("link", { name: "Agenda" })).toHaveAttribute("href", "#/agenda");
  });
});

describe("Renda: sem proventos", () => {
  it("convida a definir a meta e a lançar, sem tabela nem rosca", async () => {
    await openIncome();
    expect(await screen.findByRole("button", { name: "Definir meta" })).toBeInTheDocument();
    expect(await screen.findByText("Nenhum pagamento a receber lançado. Lance os proventos anunciados para vê-los aqui.")).toBeInTheDocument();
    // O livro está aberto, e vazio diz o que fazer, com o caminho.
    const ledger = await screen.findByRole("region", { name: "Proventos lançados" });
    expect(await within(ledger).findByText(/^Nenhum provento lançado ainda\. Lance um pelo botão/)).toBeInTheDocument();
    expect(within(ledger).getByRole("link", { name: "Carteira › Importar da B3" })).toHaveAttribute("href", "#/carteira/importar-b3");
    expect(screen.queryByRole("group", { name: "Visão do histórico" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: /pagou/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
    // A resposta da tela, sob a pergunta.
    expect(screen.getByText("Nenhum provento recebido em 12 meses.")).toBeInTheDocument();
    // O gráfico existe e diz que não há nada.
    expect(screen.getByRole("img", { name: /nenhum provento lançado/ })).toBeInTheDocument();
  });

  it("sem nada recebido, a renda mostrada é a estimativa e diz isso", async () => {
    const summary = emptySummary();
    summary.estimate = { ...estimateOf([]), monthly: 410.5, monthly_gross: 440 };
    useSummary(summary);
    const { user } = await openIncome();
    const goal = await screen.findByRole("region", { name: "Meta de renda mensal" });
    // O número estimado diz "estimativa" na tela; a explicação abre no ⓘ.
    expect(within(goal).getByText("estimativa")).toBeInTheDocument();
    expect(await openTip(user, goal, "Como a renda da meta é medida")).toHaveTextContent(/Estimativa pelo que cada cota pagou/);
    expect(within(goal).getByText(/R\$\s410,50/)).toBeInTheDocument();
    expect(screen.getByText(/^Nenhum provento recebido em 12 meses; pela estimativa, a carteira de hoje paga ~R\$\s410,50 por mês\.$/)).toBeInTheDocument();
  });

  it("com o histórico ainda sendo buscado, a estimativa está indisponível", async () => {
    const summary = emptySummary();
    summary.estimate = { ...estimateOf([], ["KNRI11"]), updated_at: null };
    useSummary(summary);
    await openIncome();
    const estimate = await screen.findByRole("region", { name: "Estimativa da carteira de hoje" });
    expect(within(estimate).getByText("Estimativa indisponível por enquanto.")).toBeInTheDocument();
    expect(estimate).not.toHaveAccessibleDescription();
    expect(within(estimate).getByText(/KNRI11/)).toBeInTheDocument();
  });

  it("estado de erro com tentar de novo", async () => {
    let fail = true;
    server.use(
      http.get("/api/v1/income/summary", () => (fail ? problem(500, "internal", "x") : HttpResponse.json(emptySummary()))),
    );
    const { user } = await openIncome();
    expect(await screen.findByRole("alert")).toHaveTextContent("Não consegui carregar a renda");
    fail = false;
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("button", { name: "Definir meta" })).toBeInTheDocument();
  });
});

describe("Renda: o recebido contra os 12 meses anteriores", () => {
  /** O número "Recebido em 12 meses" da faixa do topo. */
  async function receivedStat() {
    const stats = await screen.findByRole("region", { name: "Resumo dos últimos 12 meses" });
    const label = within(stats).getByText("Recebido em 12 meses");
    return label.closest(".stat") as HTMLElement;
  }

  it("com os 12 anteriores, o número ganha a seta, a palavra e o tom; o ⓘ diz a janela e o valor", async () => {
    // O exemplo recebeu R$ 1.175,00 em 12 meses; os 12 anteriores, R$ 940,00: 25% acima.
    useSummary({ ...sampleSummary(), total_prev_12m: 940 });
    const { user } = await openIncome();
    const stat = await receivedStat();
    const delta = stat.querySelector(".delta");
    expect(delta).toHaveTextContent("▲25% acima dos 12 anteriores");
    expect(delta).toHaveClass("delta--good");
    expect(await openTip(user, stat, "Sobre Recebido em 12 meses")).toHaveTextContent(
      /^Contra os 12 meses antes deles, de dez\/2024 a nov\/2025, quando entraram R\$\s940,00: líquido, pela data de pagamento\.$/,
    );
  });

  it("abaixo é ruim (vermelho), perto de zero é o mesmo nível", async () => {
    useSummary({ ...sampleSummary(), total_prev_12m: 1250 });
    await openIncome();
    const down = (await receivedStat()).querySelector(".delta");
    expect(down).toHaveTextContent("▼6% abaixo dos 12 anteriores");
    expect(down).toHaveClass("delta--bad");
  });

  it("no mesmo nível, sem seta", async () => {
    useSummary({ ...sampleSummary(), total_prev_12m: 1172 });
    await openIncome();
    const flat = (await receivedStat()).querySelector(".delta");
    expect(flat).toHaveTextContent("no mesmo nível dos 12 anteriores");
    expect(flat?.querySelector(".delta__arrow")).toBeNull();
  });

  it("sem os 12 anteriores (o livro não chega a eles), não compara nem explica", async () => {
    useSummary(sampleSummary());
    await openIncome();
    const stat = await receivedStat();
    expect(stat.querySelector(".delta")).toBeNull();
    expect(stat.querySelector(".stat__detail")).toBeNull();
    expect(within(stat).queryByRole("button", { name: "Sobre Recebido em 12 meses" })).toBeNull();
  });

  it("na meta pelo piso, a média vai embaixo do Delta", async () => {
    const base = sampleSummary();
    useSummary({ ...base, total_prev_12m: 940, goal: base.goal && { ...base.goal, mode: "floor" } });
    await openIncome();
    const detail = (await receivedStat()).querySelector(".stat__detail");
    expect(detail?.querySelector(".delta")).toHaveTextContent("25% acima dos 12 anteriores");
    expect(detail?.querySelector(".income-top__average")).toHaveTextContent(/por mês, em média$/);
  });

  it("os 12 anteriores zerados não dão percentual", async () => {
    useSummary({ ...sampleSummary(), total_prev_12m: 0 });
    await openIncome();
    const stat = await receivedStat();
    expect(stat.querySelector(".delta")).toBeNull();
    expect(within(stat).queryByRole("button", { name: "Sobre Recebido em 12 meses" })).toBeNull();
  });
});

describe("Renda: com proventos", () => {
  it("mostra os 12 meses, a barra da meta, os próximos pagamentos e a estimativa", async () => {
    const summary = sampleSummary();
    useSummary(summary);
    useEvents([
      ...summary.upcoming,
      sampleEvent(),
      sampleEvent({ id: "e-2", symbol: "ITSA4", kind: "jcp", gross: 100, withholding: 15, net: 85, pay_date: "2026-10-30" }),
    ]);
    const { user } = await openIncome();

    // Barra de progresso contra a meta, com texto para o leitor de tela.
    const bar = await screen.findByRole("progressbar", { name: "Progresso da meta de renda mensal" });
    expect(bar).toHaveAttribute("aria-valuemin", "0");
    expect(bar).toHaveAttribute("aria-valuemax", "100");
    expect(Number(bar.getAttribute("aria-valuenow"))).toBe(Math.round(summary.goal?.percent ?? -1));
    expect(bar.getAttribute("aria-valuetext")).toMatch(/de R\$\s500,00 por mês/);

    // A resposta da tela: o recebido de 12 meses (o fato) contra a meta.
    expect(screen.getByText(/^Em 12 meses entraram R\$\s[\d.,]+(\smil)? \(R\$\s[\d.,]+ por mês, em média\): \d+% da meta de R\$\s500,00 por mês\.$/)).toBeInTheDocument();
    // O número da meta diz que é o recebido.
    expect(within(screen.getByRole("region", { name: "Meta de renda mensal" })).getByText("recebidos por mês", { exact: false })).toBeInTheDocument();

    // Números do topo: a média já é o número da meta, então não se repete aqui.
    const stats = screen.getByRole("region", { name: "Resumo dos últimos 12 meses" });
    expect(within(stats).getByText("Recebido em 12 meses")).toBeInTheDocument();
    expect(within(stats).getByText("A receber")).toBeInTheDocument();
    expect(within(stats).getByText(/R\$\s90,00/)).toBeInTheDocument();
    expect(within(stats).getByText("1 pagamento")).toBeInTheDocument();
    expect(within(stats).queryByText("Média por mês")).not.toBeInTheDocument();

    // O gráfico: imagem descrita + tabela com os 12 meses.
    const chart = screen.getByRole("img", { name: /Renda dos últimos 12 meses: .* recebidos\. Maior mês: nov\/26/ });
    expect(chart).toBeInTheDocument();
    const monthsTable = screen.getByRole("table", { name: "Renda líquida por mês, últimos 12 meses" });
    expect(within(monthsTable).getAllByRole("row")).toHaveLength(13);
    const legend = screen.getByRole("list", { name: "Legenda" });
    expect(within(legend).getByText(/Recebido/)).toBeInTheDocument();
    expect(within(legend).getByText(/A receber/)).toBeInTheDocument();
    // A meta é referência: o rótulo vai na própria linha, não na legenda.
    expect(within(legend).queryByText(/Meta mensal/)).toBeNull();
    expect(document.querySelector(".income-bars__goal-label")).toHaveTextContent(/meta R\$\s500,00/);
    // O título é a conclusão; embaixo, o que o gráfico mede.
    const monthly = screen.getByRole("region", { name: /^Nenhum dos 11 meses fechados chegou à meta de R\$\s500,00$/ });
    expect(monthly).toHaveAccessibleDescription(/^Proventos líquidos por mês, de dez\/2025 a nov\/2026$/);

    // Próximos pagamentos.
    const upcoming = screen.getByRole("heading", { name: "Próximos pagamentos" }).closest("section");
    expect(upcoming).not.toBeNull();
    expect(await within(upcoming as HTMLElement).findByText("KNRI11")).toBeInTheDocument();
    expect(within(upcoming as HTMLElement).getByText("30/11")).toBeInTheDocument();

    // Estimativa, rotulada: o número é o título, com o bruto no subtítulo.
    const estimate = screen.getByRole("region", { name: /^~R\$\s410,50 por mês com a carteira de hoje$/ });
    expect(estimate).toHaveAccessibleDescription(/^Por mês, líquido do IR retido na fonte; bruto ~R\$\s422,50$/);
    expect(within(estimate).getByText("estimativa")).toBeInTheDocument();
    const how = await openTip(user, estimate, "Como a estimativa é feita");
    expect(how).toHaveTextContent(/Não é extrato/);
    // O cupom de Treasury: sem retenção nos EUA, mas com os 15% da declaração anual descontados.
    expect(how).toHaveTextContent(/O cupom de Treasury não tem retenção nos EUA, mas paga 15% na declaração anual/);
    expect(within(estimate).getByText(/ZZZZ3/)).toBeInTheDocument();
    expect(within(estimate).getByText("~R$ 10,50")).toBeInTheDocument();

    // Distribuição por pagador: o título diz quem mais pagou; a barra na linha, a parte.
    const payers = screen.getByRole("region", { name: "KNRI11 pagou 60,0% da renda dos últimos 12 meses" });
    expect(within(payers).getByText("KNRI11")).toBeInTheDocument();
    expect(within(payers).getByText("60,0%")).toBeInTheDocument();
    expect(payers.querySelectorAll(".payers__bar")).toHaveLength(3);

    // Lançados (recolhidos, com a contagem).
    const list = await openLedger(user);
    expect(await within(list).findByText("14/11/2026")).toBeInTheDocument();
    expect(within(list).getByText(/IR R\$\s15,00/)).toBeInTheDocument();
    expect(within(list).getAllByText("Recebido")).toHaveLength(2);
  });

  it("meta atingida mostra a data", async () => {
    const summary = sampleSummary();
    summary.goal = { id: "g", target: 100, mode: "average", achieved_at: "2026-10-05T15:00:00Z", current_monthly: 130, basis: "received", percent: 130, reached: true };
    useSummary(summary);
    await openIncome();
    expect(await screen.findByText(/Meta atingida em/)).toBeInTheDocument();
    const bar = screen.getByRole("progressbar");
    expect(bar).toHaveAttribute("aria-valuenow", "100");
    expect(bar.getAttribute("aria-valuetext")).toMatch(/130%/);
  });

  it("vários degraus de renda: todos à vista, do menor para o maior, com o próximo na barra", async () => {
    const summary = sampleSummary();
    summary.goal = { id: "g-2", target: 1000, mode: "average", achieved_at: null, current_monthly: 610, basis: "received", percent: 61, reached: false };
    summary.goal_steps = [
      { id: "g-1", target: 500, mode: "average", achieved_at: "2026-09-02T12:00:00Z" },
      { id: "g-2", target: 1000, mode: "average", achieved_at: null },
      { id: "g-3", target: 2000, mode: "floor", achieved_at: null },
    ];
    useSummary(summary);
    await openIncome();
    const steps = await screen.findByRole("list", { name: "Degraus da meta de renda" });
    expect(within(steps).getAllByRole("listitem").map((li) => li.textContent?.replaceAll(" ", " "))).toEqual([
      "R$ 500,00 por mês · conquistado em 02/09/2026",
      "R$ 1.000,00 por mês · o próximo, na barra",
      "R$ 2.000,00 todo mês · depois",
    ]);
  });

  it("um degrau só: sem a lista", async () => {
    const summary = sampleSummary();
    summary.goal_steps = summary.goal ? [{ id: summary.goal.id, target: summary.goal.target, mode: "average", achieved_at: null }] : [];
    useSummary(summary);
    await openIncome();
    await screen.findByRole("region", { name: "Meta de renda mensal" });
    expect(screen.queryByRole("list", { name: "Degraus da meta de renda" })).not.toBeInTheDocument();
  });

  it("a média recebida da meta é a dos 12 meses fechados", async () => {
    const summary = sampleSummary();
    summary.goal = { id: "g", target: 500, mode: "average", achieved_at: null, current_monthly: 410.5, basis: "received", percent: 82.1, reached: false };
    useSummary(summary);
    const { user } = await openIncome();
    await screen.findByRole("progressbar");
    const goal = screen.getByRole("region", { name: "Meta de renda mensal" });
    expect(await openTip(user, goal, "Como a renda da meta é medida")).toHaveTextContent(/Média do que você recebeu nos 12 meses fechados/);
  });

  it("a barra pela estimativa avisa que é estimativa", async () => {
    const summary = sampleSummary();
    summary.monthly_average = 0;
    summary.goal = { id: "g", target: 500, mode: "average", achieved_at: null, current_monthly: 410.5, basis: "estimate", percent: 82.1, reached: false };
    useSummary(summary);
    const { user } = await openIncome();
    const bar = await screen.findByRole("progressbar");
    expect(bar.getAttribute("aria-valuetext")).toMatch(/pela estimativa/);
    const goal = screen.getByRole("region", { name: "Meta de renda mensal" });
    expect(await openTip(user, goal, "Como a renda da meta é medida")).toHaveTextContent(/Ainda não há proventos recebidos nos 12 meses fechados/);
  });

  it("junta o que passa de seis pagadores em Outros", async () => {
    const summary = sampleSummary();
    summary.by_payer = Array.from({ length: 8 }, (_, i) => ({
      asset_id: `a-${i}`,
      label: `PAG${i}`,
      total: 100 - i,
      percent: 12.5,
      yield_on_cost: knownYield(100 - i, 1000),
    }));
    useSummary(summary);
    await openIncome();
    expect(await screen.findByText("Outros (2)")).toBeInTheDocument();
  });
});

describe("Renda: meta", () => {
  it("define a meta de renda", async () => {
    let body: unknown;
    server.use(
      http.put("/api/v1/income/goal", async ({ request }) => {
        body = await request.json();
        return HttpResponse.json({ id: "g", target: 800, mode: "average", achieved_at: null, current_monthly: 0, basis: "estimate", percent: 0, reached: false });
      }),
    );
    const { user } = await openIncome();
    await user.click(await screen.findByRole("button", { name: "Definir meta" }));
    const dialog = await screen.findByRole("dialog", { name: "Meta de renda mensal" });
    const input = within(dialog).getByRole("textbox", { name: "Meta por mês" });
    expect(within(dialog).getByRole("button", { name: "Salvar meta" })).toBeDisabled();
    await user.type(input, "80000");
    await user.click(within(dialog).getByRole("button", { name: "Salvar meta" }));
    await waitFor(() => expect(body).toEqual({ target: 800 }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Meta de renda salva.")).toBeInTheDocument();
    // O resumo é buscado de novo: a barra vem do servidor.
    await waitFor(() => expect(requestsTo("GET", "/api/v1/income/summary").length).toBeGreaterThan(1));
  });

  it("mostra o erro do servidor sem fechar a folha", async () => {
    server.use(http.put("/api/v1/income/goal", () => problem(422, "validation_failed", "A meta de renda precisa ser maior que zero.")));
    const { user } = await openIncome();
    await user.click(await screen.findByRole("button", { name: "Definir meta" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByRole("textbox"), "100");
    await user.click(within(dialog).getByRole("button", { name: "Salvar meta" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("maior que zero");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("edita a meta que existe, já com o valor salvo, e remove com confirmação", async () => {
    useSummary(sampleSummary());
    let removed = false;
    server.use(
      http.delete("/api/v1/income/goal", () => {
        removed = true;
        return new HttpResponse(null, { status: 204 });
      }),
    );
    const { user } = await openIncome();
    await user.click(await screen.findByRole("button", { name: "Editar meta" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("textbox", { name: "Meta por mês" })).toHaveValue("R$ 500,00");
    await user.click(within(dialog).getByRole("button", { name: "Remover meta" }));
    expect(removed).toBe(false);
    const confirm = within(dialog).getByRole("group", { name: "Confirmar remoção da meta" });
    await user.click(within(confirm).getByRole("button", { name: "Manter" }));
    expect(within(dialog).getByRole("button", { name: "Remover meta" })).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Remover meta" }));
    await user.click(within(screen.getByRole("group", { name: "Confirmar remoção da meta" })).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(removed).toBe(true));
    expect(await screen.findByText("Meta de renda removida.")).toBeInTheDocument();
  });
});

describe("Renda: lançar provento", () => {
  async function openSheet() {
    const rendered = await openIncome();
    await rendered.user.click(await screen.findByRole("button", { name: /Lançar provento/ }));
    const dialog = await screen.findByRole("dialog", { name: "Lançar provento" });
    return { ...rendered, dialog };
  }

  it("calcula a prévia e grava com o corpo certo", async () => {
    let body: unknown;
    server.use(
      http.post("/api/v1/income", async ({ request }) => {
        body = await request.json();
        return HttpResponse.json(sampleEvent(), { status: 201 });
      }),
    );
    const { user, dialog } = await openSheet();
    const submit = within(dialog).getByRole("button", { name: "Lançar provento" });
    expect(submit).toBeDisabled();

    // O primeiro ativo da carteira fictícia é a Itaúsa (ação): dividendo, 2.500 ações.
    expect(within(dialog).getByRole("combobox", { name: "Ativo" })).toHaveValue("a-itsa");
    expect(within(dialog).getByRole("radio", { name: "Dividendo" })).toBeChecked();
    await user.type(within(dialog).getByLabelText("Valor por cota (R$)"), "0,04");
    expect(within(dialog).getByText(/^Bruto/).parentElement).toHaveTextContent(/R\$\s100,00/);

    // JCP pago em 2026: 17,5% retido na fonte (LC 224/2025).
    await user.click(within(dialog).getByRole("radio", { name: "JCP" }));
    expect(within(dialog).getByText(/^IR retido/).parentElement).toHaveTextContent(/R\$\s17,50/);
    expect(within(dialog).getByText(/^Líquido/).parentElement).toHaveTextContent(/R\$\s82,50/);
    expect(within(dialog).getByText(/17,5% desde 2026/)).toBeInTheDocument();

    await user.clear(within(dialog).getByLabelText("Quantidade"));
    await user.type(within(dialog).getByLabelText("Quantidade"), "1000");
    expect(within(dialog).getByText(/^Bruto/).parentElement).toHaveTextContent(/R\$\s40,00/);

    await user.click(submit);
    await waitFor(() =>
      expect(body).toEqual({ asset_id: "a-itsa", kind: "jcp", pay_date: "2026-11-25", amount_per_unit: 0.04, quantity: 1000 }),
    );
    expect(await screen.findByText("Provento de ITSA4 lançado.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("FII sugere rendimento e deixa a quantidade para o livro na data com; data ex opcional vai junto", async () => {
    let body: unknown;
    server.use(
      http.post("/api/v1/income", async ({ request }) => {
        body = await request.json();
        return HttpResponse.json(sampleEvent(), { status: 201 });
      }),
    );
    const { user, dialog } = await openSheet();
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Ativo" }), "a-knri");
    expect(within(dialog).getByRole("radio", { name: "Rendimento" })).toBeChecked();
    await waitFor(() => expect(within(dialog).getByLabelText("Quantidade")).toHaveAttribute("placeholder", "10"));
    await user.type(within(dialog).getByLabelText("Valor por cota (R$)"), "1,10");
    expect(within(dialog).getByText(/^Líquido/).parentElement).toHaveTextContent(/R\$\s11,00/);
    await user.type(within(dialog).getByLabelText("Data ex (opcional)"), "2026-11-10");
    await user.click(within(dialog).getByRole("button", { name: "Lançar provento" }));
    await waitFor(() =>
      expect(body).toEqual({ asset_id: "a-knri", kind: "reit_income", pay_date: "2026-11-25", ex_date: "2026-11-10", amount_per_unit: 1.1 }),
    );
  });

  describe("imposto retido de ativo dos EUA", () => {
    const usAsset = (id: string, symbol: string, listedOnB3: boolean): StoredAsset => ({
      id,
      asset_class: "intl_stocks",
      symbol,
      display_name: symbol,
      quantity: 10,
      quote_price: 100,
      manual_price: null,
      currency: listedOnB3 ? "BRL" : "USD",
      score_override: null,
      answers: {},
      listed_on_b3: listedOnB3,
    });

    function usePortfolio() {
      const stored = [usAsset("a-us", "ABCD", false), usAsset("a-bdr", "WXYZ34", true)];
      server.use(http.get("/api/v1/portfolio", () => HttpResponse.json(toPortfolio(stored, defaultGoals(), defaultChecklists()))));
    }

    it("preenche 30% para ação dos EUA, editável, com o ⓘ", async () => {
      usePortfolio();
      let body: unknown;
      server.use(
        http.post("/api/v1/income", async ({ request }) => {
          body = await request.json();
          return HttpResponse.json(sampleEvent(), { status: 201 });
        }),
      );
      const { user, dialog } = await openSheet();
      expect(within(dialog).getByRole("combobox", { name: "Ativo" })).toHaveValue("a-us");
      await user.type(within(dialog).getByLabelText("Valor por cota (R$)"), "2");
      await user.type(within(dialog).getByLabelText("Quantidade"), "10");
      const withholding = within(dialog).getByLabelText("Imposto retido (R$)");
      await waitFor(() => expect(withholding).toHaveValue("6,00"));
      expect(within(dialog).getByText(/^Líquido/).parentElement).toHaveTextContent(/R\$\s14,00/);
      expect(within(dialog).getByRole("button", { name: "Por que 30% de IR retido" })).toBeInTheDocument();

      // Sem mexer, o corpo não leva a retenção: o servidor aplica o padrão.
      await user.click(within(dialog).getByRole("button", { name: "Lançar provento" }));
      await waitFor(() => expect(body).toEqual({ asset_id: "a-us", kind: "dividend", pay_date: "2026-11-25", amount_per_unit: 2, quantity: 10 }));
    });

    it("o valor digitado vale, inclusive 0", async () => {
      usePortfolio();
      let body: unknown;
      server.use(
        http.post("/api/v1/income", async ({ request }) => {
          body = await request.json();
          return HttpResponse.json(sampleEvent(), { status: 201 });
        }),
      );
      const { user, dialog } = await openSheet();
      await user.type(within(dialog).getByLabelText("Valor por cota (R$)"), "2");
      await user.type(within(dialog).getByLabelText("Quantidade"), "10");
      const withholding = within(dialog).getByLabelText("Imposto retido (R$)");
      await user.clear(withholding);
      await user.type(withholding, "0");
      expect(within(dialog).getByText(/^Líquido/).parentElement).toHaveTextContent(/R\$\s20,00/);
      await user.click(within(dialog).getByRole("button", { name: "Lançar provento" }));
      await waitFor(() =>
        expect(body).toEqual({ asset_id: "a-us", kind: "dividend", pay_date: "2026-11-25", amount_per_unit: 2, quantity: 10, withholding: 0 }),
      );
    });

    it("BDR e ação brasileira vêm sem retenção e sem ⓘ", async () => {
      usePortfolio();
      const { user, dialog } = await openSheet();
      await user.selectOptions(within(dialog).getByRole("combobox", { name: "Ativo" }), "a-bdr");
      await user.type(within(dialog).getByLabelText("Valor por cota (R$)"), "2");
      await user.type(within(dialog).getByLabelText("Quantidade"), "10");
      await waitFor(() => expect(within(dialog).getByLabelText("Imposto retido (R$)")).toHaveValue("0,00"));
      expect(within(dialog).queryByRole("button", { name: "Por que 30% de IR retido" })).not.toBeInTheDocument();
    });
  });

  it("renda fixa por valor não pede quantidade", async () => {
    let body: unknown;
    server.use(
      http.post("/api/v1/income", async ({ request }) => {
        body = await request.json();
        return HttpResponse.json(sampleEvent(), { status: 201 });
      }),
    );
    const { user, dialog } = await openSheet();
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Ativo" }), "a-ipca");
    expect(within(dialog).queryByLabelText("Quantidade")).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("radio", { name: "Outro" }));
    await user.type(within(dialog).getByLabelText("Valor recebido (R$)"), "250");
    await user.click(within(dialog).getByRole("button", { name: "Lançar provento" }));
    await waitFor(() => expect(body).toEqual({ asset_id: "a-ipca", kind: "other", pay_date: "2026-11-25", amount_per_unit: 250 }));
  });

  it("não deixa gravar com data ex depois do pagamento e mostra o erro do servidor", async () => {
    server.use(http.post("/api/v1/income", () => problem(422, "validation_failed", "O imposto retido precisa ficar entre 0 e o valor bruto.")));
    const { user, dialog } = await openSheet();
    await user.type(within(dialog).getByLabelText("Valor por cota (R$)"), "1");
    await user.type(within(dialog).getByLabelText("Data ex (opcional)"), "2026-12-01");
    expect(within(dialog).getByText("A data ex não pode ser depois do pagamento.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Lançar provento" })).toBeDisabled();

    await user.clear(within(dialog).getByLabelText("Data ex (opcional)"));
    await user.click(within(dialog).getByRole("button", { name: "Lançar provento" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("imposto retido");
  });

  it("sem ativo na carteira manda cadastrar um primeiro", async () => {
    server.use(http.get("/api/v1/portfolio", () => HttpResponse.json({ total_value: 0, quotes_updated_at: null, classes: [], assets: [], checklists: { stocks: [], real_estate: [] } })));
    const rendered = renderApp("renda");
    await rendered.user.click(await screen.findByRole("button", { name: /Lançar provento/ }));
    expect(await screen.findByText(/Cadastre um ativo na Carteira primeiro/)).toBeInTheDocument();
  });
});

describe("Renda: apagar provento", () => {
  it("pede confirmação na linha e apaga", async () => {
    useEvents([sampleEvent()]);
    let deleted: string | undefined;
    server.use(
      http.delete("/api/v1/income/:id", ({ params }) => {
        deleted = String(params.id);
        return new HttpResponse(null, { status: 204 });
      }),
    );
    const { user } = await openIncome();
    await user.click(await screen.findByRole("button", { name: "Apagar provento de KNRI11 de 14/11/2026" }));
    expect(deleted).toBeUndefined();
    const confirm = screen.getByRole("group", { name: "Apagar provento de KNRI11?" });
    await user.click(within(confirm).getByRole("button", { name: "Manter" }));
    await user.click(screen.getByRole("button", { name: "Apagar provento de KNRI11 de 14/11/2026" }));
    await user.click(within(screen.getByRole("group", { name: "Apagar provento de KNRI11?" })).getByRole("button", { name: "Apagar" }));
    await waitFor(() => expect(deleted).toBe("e-1"));
    expect(await screen.findByText("Provento de KNRI11 apagado.")).toBeInTheDocument();
  });

  it("mostra o erro quando o servidor recusa", async () => {
    useEvents([sampleEvent({ source: "b3_import" })]);
    server.use(http.delete("/api/v1/income/:id", () => problem(404, "not_found", "x")));
    const { user } = await openIncome();
    await user.click(await screen.findByRole("button", { name: /Apagar provento de KNRI11/ }));
    await user.click(within(screen.getByRole("group", { name: "Apagar provento de KNRI11?" })).getByRole("button", { name: "Apagar" }));
    expect(await screen.findByText(/Não encontrei esse item/)).toBeInTheDocument();
  });

  it("a lista de lançados mostra o que ainda vai cair como a receber", async () => {
    useEvents([sampleEvent({ status: "upcoming", pay_date: "2026-12-10", symbol: null, display_name: "CDB Banco X" })]);
    const { user } = await openIncome();
    const ledger = await openLedger(user);
    expect(await within(ledger).findByText("CDB Banco X")).toBeInTheDocument();
    expect(within(ledger).getByText("A receber")).toBeInTheDocument();
  });

  it("não consegue carregar a lista: avisa sem derrubar a tela", async () => {
    server.use(http.get("/api/v1/income", () => problem(500, "internal", "x")));
    await openIncome();
    expect(await screen.findByText("Não consegui carregar os proventos agora.")).toBeInTheDocument();
  });
});
