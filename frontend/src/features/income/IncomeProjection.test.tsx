import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";
import type { IncomeProjection } from "../../api/projectionTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { sampleSummary } from "../../test/incomeHandlers";
import { fakeObjectives, sampleIncomeObjective } from "../../test/objectivesHandlers";
import { emptyProjection, sampleProjection, sampleProjectionHandler } from "../../test/projectionHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/** Qualquer R$ seguido de dígito é valor vazando. */
const MONEY = /R\$\s*\d/;

/**
 * Renda › Projeção. `panel` é o bloco do cenário ("Renda projetada" enquanto
 * carrega; com o dado, o título é o cenário base); `page` é a página inteira, com
 * os blocos "Por ativo" e "Premissas", abertos.
 */
async function openProjection() {
  const rendered = renderApp("renda/projecao");
  await screen.findByRole("heading", { level: 1, name: "Quanto a carteira pode pagar daqui para a frente?" });
  const panel = await screen.findByRole("region", { name: /^(Renda projetada|Cenário base)/ });
  const page = screen.getByRole("main");
  return { ...rendered, panel, page };
}

/** Renda › Proventos, onde fica o cartão da meta. */
async function openIncome() {
  const rendered = renderApp("renda");
  await screen.findByRole("heading", { name: "Quanto sua carteira paga?" });
  return rendered;
}

/** Espera a projeção chegar: o título passa a ser a conclusão do cenário base. */
const loaded = (panel: HTMLElement, months = 12) =>
  waitFor(() => expect(panel).toHaveAccessibleName(new RegExp(`^Cenário base: R\\$\\s[\\d.,]+(\\smil)? em ${months} meses, R\\$\\s[\\d.,]+ por mês em média$`)));

/** A conta por tipo está à vista: nada a abrir (nada da projeção fica recolhido). */
function accountInView(panel: HTMLElement) {
  expect(within(panel).queryByText("A conta, por tipo e por ativo")).not.toBeInTheDocument();
  const types = within(panel).getByRole("table", { name: /^Renda projetada por tipo/ });
  expect(types.closest("details")).toBeNull();
  return types;
}

/** As consultas que a tela fez à projeção, com os parâmetros. */
function trackProjection(body: (url: URL) => IncomeProjection = (url) => sampleProjection(url.searchParams.get("months") === "24" ? 24 : 12)) {
  const urls: URL[] = [];
  server.use(
    http.get("/api/v1/income/projection", ({ request }) => {
      const url = new URL(request.url);
      urls.push(url);
      return HttpResponse.json(body(url));
    }),
  );
  return urls;
}

const box = { left: 0, width: 240, top: 0, height: 150, right: 240, bottom: 150, x: 0, y: 0, toJSON: () => ({}) };

describe("Renda: renda projetada", () => {
  it("mostra os três cenários, o mês a mês, os tipos e as premissas com a data do Focus", async () => {
    server.use(sampleProjectionHandler);
    const { panel, page } = await openProjection();
    // O título é o cenário base; os outros dois cenários vão no subtítulo, com o período.
    await loaded(panel);
    expect(panel).toHaveAccessibleDescription(
      /^Proventos líquidos por mês, de dez\/2026 a nov\/2027\. Pessimista: R\$\s[\d.]+,\d{2}; otimista: R\$\s[\d.]+,\d{2}\.$/,
    );
    expect(within(panel).queryByText("Base, 12 meses")).not.toBeInTheDocument();
    // O mês mais alto leva o valor escrito sobre a barra.
    expect(panel.querySelector(".proj-bars__peak")).toHaveTextContent(/^R\$\s[\d.,]+ em [a-z]{3}\/\d{4}$/);
    // As barras são cinza (cenário) e o eixo marca números redondos.
    const ticks = Array.from(panel.querySelectorAll(".proj-bars__axis span"), (el) => el.textContent ?? "");
    expect(ticks[0]).toBe("0");
    for (const tick of ticks.slice(1)) expect(tick).toMatch(/^R\$\s\d+(,\d)?(\smil)?$/);

    // A conta por tipo fica à vista, embaixo das barras.
    const types = accountInView(panel);
    expect(within(types).getByRole("rowheader", { name: "FII de papel" })).toBeInTheDocument();
    expect(within(types).getByText("acompanha o CDI esperado")).toBeInTheDocument();
    expect(within(types).getByText("reajuste pelo IPCA esperado")).toBeInTheDocument();
    expect(within(types).getByText("a média, sem crescimento")).toBeInTheDocument();
    // A partida tem nome próprio e diz, em cada linha, de onde sai.
    expect(within(types).getByRole("columnheader", { name: "Ponto de partida, por mês" })).toBeInTheDocument();
    expect(within(types).queryByRole("columnheader", { name: /Hoje/ })).not.toBeInTheDocument();
    expect(within(types).getByText("12 meses; anda com o CDI do Focus")).toBeInTheDocument();
    expect(within(types).getByText("12 meses; anda com o IPCA do Focus")).toBeInTheDocument();
    expect(within(types).getByText("média de 5 anos")).toBeInTheDocument();

    // A conta que liga a estimativa da Renda à partida da projeção.
    expect(within(panel).getByText(/A estimativa de hoje é/)).toHaveTextContent(
      /A estimativa de hoje é R\$\s260,00 por mês \(12 meses\)\. A projeção parte de R\$\s250,00: nas ações usa a média de 5 anos, sem o que veio acima do habitual \(R\$\s10,00 por mês a menos\)\./,
    );

    const premises = within(page).getByRole("list", { name: "Premissas da projeção" });
    expect(premises).toHaveTextContent("CDI de 14,90% hoje a 13,40% em nov/2027 (meta Selic do Focus menos 0,10 ponto).");
    expect(premises).toHaveTextContent("Base do FII de papel: o CDI médio dos 12 meses que passaram, 14,60%.");
    expect(premises).toHaveTextContent("IPCA esperado de 4,25% ao ano (Focus).");
    expect(premises).toHaveTextContent("Cenários: 2 pontos ao ano para cada lado (padrão).");
    expect(premises).toHaveTextContent("Focus do Banco Central, pesquisa de 19/11/2026.");

    // Por ativo, com a base de cada um.
    const assets = within(page).getByRole("table", { name: /^Renda projetada por ativo/ });
    expect(within(assets).getByRole("rowheader", { name: "ACAO3" })).toBeInTheDocument();
    expect(within(assets).getByText(/média de 5 anos \(12 meses: R\$\s60,00\)/)).toBeInTheDocument();
    expect(within(assets).getByText("12 meses; anda com o CDI do Focus")).toBeInTheDocument();

    // O leitor de tela tem a tabela de cada mês; o desenho tem o resumo.
    expect(within(panel).getByRole("table", { name: "Renda projetada por mês" })).toBeInTheDocument();
    expect(within(panel).getByRole("img").getAttribute("aria-label")).toMatch(/de dez\/2026 a nov\/2027/);

    // O ponteiro sobre as barras mostra o mês, a faixa e cada tipo.
    const plot = within(panel).getByTestId("projection-bars");
    vi.spyOn(plot, "getBoundingClientRect").mockReturnValue(box);
    fireEvent.pointerMove(plot, { clientX: 230 });
    expect(within(panel).getByText("Faixa", { exact: false })).toBeInTheDocument();
    expect(within(panel).getAllByText("FII de tijolo", { exact: false }).length).toBeGreaterThan(1);
    fireEvent.pointerLeave(plot);
  });

  it("troca o horizonte para 24 meses", async () => {
    const urls = trackProjection();
    const { user, panel } = await openProjection();
    await loaded(panel);
    await user.click(within(panel).getByRole("button", { name: "24 meses" }));
    await loaded(panel, 24);
    expect(within(panel).getByRole("button", { name: "24 meses" })).toHaveAttribute("aria-pressed", "true");
    expect(urls.at(-1)?.searchParams.get("months")).toBe("24");
  });

  it("refaz a conta com o CDI, o IPCA e a amplitude da pessoa, e volta ao Focus", async () => {
    const urls = trackProjection();
    const { user, panel, page } = await openProjection();
    await loaded(panel);
    const cdi = within(page).getByRole("textbox", { name: "CDI (% ao ano)" });
    await user.click(cdi);
    await user.paste("abc");
    expect(within(page).getByRole("alert")).toHaveTextContent("Use um número de 0 a 50.");
    expect(within(page).getByRole("button", { name: "Refazer a conta" })).toBeDisabled();
    await user.clear(cdi);
    await user.paste("10,5");
    await user.click(within(page).getByRole("textbox", { name: "IPCA (% ao ano)" }));
    await user.paste("5");
    await user.click(within(page).getByRole("textbox", { name: "Amplitude (pontos ao ano)" }));
    await user.paste("3");
    await user.click(within(page).getByRole("button", { name: "Refazer a conta" }));
    await waitFor(() => expect(urls.at(-1)?.search).toBe("?months=12&spread=3&cdi=10.5&ipca=5"));
    expect(within(page).getByText("trocadas")).toBeInTheDocument();

    await user.click(within(page).getByRole("button", { name: "Voltar ao Focus" }));
    await waitFor(() => expect(urls.at(-1)?.search).toBe("?months=12"));
  });

  it("diz de onde vem cada premissa quando não é o Focus", async () => {
    trackProjection(() => {
      const p = sampleProjection();
      return {
        ...p,
        premises: {
          ...p.premises,
          spread_source: "informed",
          scenario_spread_percent: 1,
          cdi: { source: "missing", now_percent: null, trailing_percent: null, end_percent: null },
          ipca: { source: "fallback", annual_percent: 3 },
          focus: null,
        },
        missing: ["XPTO11"],
      };
    });
    const { panel, page } = await openProjection();
    const premises = await within(page).findByRole("list", { name: "Premissas da projeção" });
    expect(premises).toHaveTextContent("Sem CDI no banco: a renda de papel fica parada.");
    expect(premises).not.toHaveTextContent("Base do FII de papel");
    expect(premises).toHaveTextContent("IPCA na meta de inflação: 3,00% ao ano");
    expect(premises).toHaveTextContent("1 ponto ao ano para cada lado (seu)");
    expect(premises).toHaveTextContent("Ainda sem Focus no banco: a busca é diária.");
    expect(within(panel).getByText(/Sem estimativa, fora da conta: XPTO11/)).toBeInTheDocument();
  });

  it("a conta da partida cobre a média acima dos 12 meses, o ativo fora da projeção e a partida igual", async () => {
    let variant = 0;
    trackProjection(() => {
      const p = sampleProjection();
      const foreign = p.assets.map((a) => (a.group === "br_stocks" ? { ...a, group: "foreign" as const, usual_years: 3 } : a));
      const variants = [
        { ...p, assets: foreign, estimate_monthly: 247.5, reconciliation: { start_monthly: 250, usual_difference: 5, unprojected_monthly: 2.5, usual_years: 3 } },
        { ...p, estimate_monthly: 250, reconciliation: { start_monthly: 250, usual_difference: 0, unprojected_monthly: 0, usual_years: null } },
      ];
      return variants[Math.min(variant, 1)] ?? p;
    });
    const { user, panel } = await openProjection();
    await loaded(panel);
    accountInView(panel);
    expect(await within(panel).findByText(/A estimativa de hoje é/)).toHaveTextContent(
      /A projeção parte de R\$\s250,00: no exterior usa a média de 3 anos, acima dos 12 meses, que vieram abaixo do habitual \(R\$\s5,00 por mês a mais\); e deixa de fora R\$\s2,50 por mês de ativos sem tipo de renda na projeção\./,
    );
    variant = 1;
    await user.click(within(panel).getByRole("button", { name: "24 meses" }));
    expect(await within(panel).findByText(/A projeção parte da estimativa de hoje: R\$\s250,00 por mês \(12 meses\)\./)).toBeInTheDocument();
  });

  it("com o CDI e o IPCA trocados, a origem de cada linha diz que foram informados", async () => {
    trackProjection(() => {
      const p = sampleProjection();
      return { ...p, premises: { ...p.premises, cdi: { ...p.premises.cdi, source: "informed" }, ipca: { ...p.premises.ipca, source: "measured" } } };
    });
    const { panel } = await openProjection();
    const types = await within(panel).findByRole("table", { name: /^Renda projetada por tipo/ });
    expect(within(types).getByText("12 meses; anda com o CDI informado")).toBeInTheDocument();
    expect(within(types).getByText("12 meses; anda com o IPCA medido")).toBeInTheDocument();
  });

  it("sem ativo com estimativa, explica que não há o que projetar", async () => {
    server.use(http.get("/api/v1/income/projection", () => HttpResponse.json(emptyProjection())));
    const { panel } = await openProjection();
    expect(await within(panel).findByText(/não há o que projetar/)).toBeInTheDocument();
    // Sem cenário, sem conclusão inventada: o título diz só o que o painel é.
    expect(panel).toHaveAccessibleName("Renda projetada");
  });

  it("se a projeção falha, o painel diz e deixa tentar de novo", async () => {
    server.use(http.get("/api/v1/income/projection", () => new HttpResponse(null, { status: 500 })));
    const { panel } = await openProjection();
    expect(await within(panel).findByRole("alert")).toHaveTextContent("Não consegui carregar a projeção agora.");
    expect(within(panel).getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Quanto a carteira pode pagar daqui para a frente?" })).toBeInTheDocument();
  });

  it("com o olho fechado, nenhum valor aparece, nem no balão nem na tabela do leitor de tela", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    server.use(sampleProjectionHandler);
    const { panel, page } = await openProjection();
    await waitFor(() => expect(panel).toHaveAccessibleName("Cenário base: R$ •••• em 12 meses, R$ •••• por mês em média"));
    accountInView(panel);
    const plot = within(panel).getByTestId("projection-bars");
    vi.spyOn(plot, "getBoundingClientRect").mockReturnValue(box);
    fireEvent.pointerMove(plot, { clientX: 100 });
    expect(page.textContent).not.toMatch(MONEY);
    for (const element of page.querySelectorAll("[aria-label]")) {
      expect(element.getAttribute("aria-label")).not.toMatch(MONEY);
    }
    // Percentuais e datas continuam.
    expect(page).toHaveTextContent("14,90%");
  });
});

describe("Renda: a data da meta de renda", () => {
  it("o cartão da meta mostra o cenário base e leva às premissas", async () => {
    const summary = sampleSummary();
    server.use(
      http.get("/api/v1/income/summary", () => HttpResponse.json(summary)),
      ...fakeObjectives([sampleIncomeObjective({ id: summary.goal?.id ?? "g-1" })]).handlers,
    );
    await openIncome();
    const card = await screen.findByRole("region", { name: "Meta de renda mensal" });
    expect(await within(card).findByText(/Cenário base, em reais de hoje: mai\/2032\. Faixa: jan\/2031 no otimista, nov\/2034 no pessimista\./)).toBeInTheDocument();
    expect(within(card).getByRole("link", { name: "Ver projeção e premissas" })).toHaveAttribute("href", "#/planejar/objetivos");
  });

  it("previsão acima da meta e recebido abaixo: a linha diz quando o recebido chega, sem dizer que chegou", async () => {
    const summary = sampleSummary();
    const reached = { state: "reached" as const, months: null, month: null, ceiling: null };
    const pair = { today: reached, nominal: reached };
    server.use(
      http.get("/api/v1/income/summary", () => HttpResponse.json(summary)),
      ...fakeObjectives([
        sampleIncomeObjective({
          id: summary.goal?.id ?? "g-1",
          projection: reached,
          scenarios: { optimistic: pair, base: pair, pessimistic: pair },
          received_eta: { month: "2027-04", month_12m: null },
        }),
      ]).handlers,
    );
    await openIncome();
    const card = await screen.findByRole("region", { name: "Meta de renda mensal" });
    expect(
      await within(card).findByText(/^Pelo recebido, a meta chega em abr\/2027 só com os ativos de hoje, sem aporte \(pela média de até 5 anos\)\./),
    ).toBeInTheDocument();
    expect(card).not.toHaveTextContent(/já cobre|já paga|Meta atingida/);
  });

  it("no piso, o cartão diz que é o menor mês", async () => {
    const summary = sampleSummary();
    if (summary.goal) summary.goal = { ...summary.goal, mode: "floor" };
    server.use(
      http.get("/api/v1/income/summary", () => HttpResponse.json(summary)),
      ...fakeObjectives([
        sampleIncomeObjective({ id: "g-1", income_mode: "floor", projection: { state: "reached", months: null, month: null, ceiling: null } }),
      ]).handlers,
    );
    const { user } = await openIncome();
    const card = await screen.findByRole("region", { name: "Meta de renda mensal" });
    expect(within(card).getByText("no menor mês", { exact: false })).toBeInTheDocument();
    await user.click(within(card).getByRole("button", { name: "Como a renda da meta é medida" }));
    expect(within(card).getByRole("status")).toHaveTextContent(/O menor mês recebido nos 12 meses fechados/);
  });
});
