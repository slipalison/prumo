import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { allocationHistoryKeys } from "../../api/allocationHistory";
import type { AllocationHistory } from "../../api/allocationHistoryTypes";
import { useSaveGoals } from "../../api/queries";
import type { Asset } from "../../api/types";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { sampleAllocationHistory } from "../../test/allocationHistoryHandlers";
import { defaultGoals, toPortfolio } from "../../test/fixtures";
import { renderApp, renderWithProviders, testClient } from "../../test/render";
import { getDb, server } from "../../test/server";
import { ConcentrationPanel } from "./ConcentrationPanel";
import { GoalHistoryPanel } from "./GoalHistoryPanel";
import { PositionsResultPanel } from "./PositionsResultPanel";

/** A carteira FICTÍCIA do banco falso, como a tela a recebe. */
function portfolio() {
  const db = getDb();
  return toPortfolio(db.assets, db.goals, db.checklists);
}

/** Troca o histórico servido (uma série pronta ou uma função da série de exemplo). */
function serve(history: (sample: AllocationHistory) => AllocationHistory) {
  server.use(
    http.get("/api/v1/history/allocation", () => HttpResponse.json(history(sampleAllocationHistory(portfolio())))),
  );
}

describe("Distância da meta ao longo do tempo", () => {
  it("a classe mais longe da meta no título; um gráfico por classe com meta, a mais longe primeiro", async () => {
    renderWithProviders(<GoalHistoryPanel />);
    const title = await screen.findByRole("heading", { name: /^Renda Fixa foi de \d+,\d% para 70,8% desde nov\/2025; a meta é 35,0%$/ });
    expect(title).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Fatia de cada classe com meta, mês a mês" });
    const items = within(list).getAllByRole("listitem");
    expect(items.map((item) => item.querySelector(".hist-multiple__name")?.textContent)).toEqual([
      "Renda Fixa",
      "Ações Internacionais",
      "Ações Nacionais",
      "Fundos Imobiliários",
      "Criptomoedas",
    ]);
    expect(items[0]).toHaveClass("is-focus");
    // A fatia de hoje, a meta e a distância escritas em cada um.
    expect(items[0]).toHaveTextContent("70,8%");
    expect(items[0]).toHaveTextContent("meta 35,0%");
    expect(items[0]).toHaveTextContent("35,8 p.p. acima");
    expect(items[1]).toHaveTextContent("0,0%");
    expect(items[1]).toHaveTextContent("20,0 p.p. abaixo");
    // O desenho tem nome e os números para o leitor de tela.
    const drawing = within(items[0] as HTMLElement).getByRole("img");
    expect(drawing).toHaveAccessibleName(/^Renda Fixa: \d+,\d% em 28\/11\/2025 e 70,8% em 25\/11\/2026; meta 35,0%, 35,8 p\.p\. acima\.$/);
  });

  it("o subtítulo diz até quando vai o histórico e de que meta ele fala", async () => {
    renderWithProviders(<GoalHistoryPanel />);
    await screen.findByRole("heading", { name: /^Renda Fixa foi de/ });
    expect(
      screen.getByText("Fatia de cada classe no fim de cada mês, em % da carteira, até 25/11/2026, contra a meta de cada mês desde 01/06/2026; antes, a de hoje"),
    ).toBeInTheDocument();
  });

  it("sem meta registrada, o histórico diz que compara com a meta de hoje", async () => {
    serve((h) => ({ ...h, targets_recorded_from: null }));
    renderWithProviders(<GoalHistoryPanel />);
    await screen.findByRole("heading", { name: /^Renda Fixa foi de/ });
    expect(screen.getByText(/, até 25\/11\/2026, contra a meta de hoje$/)).toBeInTheDocument();
  });

  it("a classe sem meta fica fora dos gráficos e é dita", async () => {
    serve((h) => ({
      ...h,
      points: h.points.map((p) => ({
        ...p,
        classes: p.classes.map((c) => (c.asset_class === "crypto" ? { ...c, target_percent: 0 } : c)),
      })),
    }));
    renderWithProviders(<GoalHistoryPanel />);
    await screen.findByRole("heading", { name: /^Renda Fixa foi de/ });
    const items = within(screen.getByRole("list", { name: "Fatia de cada classe com meta, mês a mês" })).getAllByRole("listitem");
    expect(items).toHaveLength(4);
    expect(screen.getByText(/^Sem meta, fora dos gráficos: Criptomoedas \(\d+,\d%\)\.$/)).toBeInTheDocument();
  });

  it("a soma é a outra visão, e a escolha fica lembrada", async () => {
    const { user } = renderWithProviders(<GoalHistoryPanel />);
    await screen.findByRole("heading", { name: /^Renda Fixa foi de/ });
    await user.click(screen.getByRole("button", { name: "Soma" }));
    const title = await screen.findByRole("heading", { name: /^A distância somada até as metas caiu de \d+,\d para \d+,\d p\.p\. desde nov\/2025$/ });
    expect(title).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "Fatia de cada classe com meta, mês a mês" })).toBeNull();
    expect(screen.getByRole("img", { name: /^A distância somada até as metas caiu/ })).toBeInTheDocument();
    expect(window.localStorage.getItem("prumo.view.carteira.distancia-tempo")).toBe("sum");
    expect(screen.getByRole("button", { name: "Soma" })).toHaveAttribute("aria-pressed", "true");
  });

  it("o período vai na consulta, e a escolha fica lembrada", async () => {
    const asked: string[] = [];
    server.use(
      http.get("/api/v1/history/allocation", ({ request }) => {
        const url = new URL(request.url);
        asked.push(`${url.searchParams.get("period")}/${url.searchParams.get("step")}`);
        return HttpResponse.json(sampleAllocationHistory(portfolio(), { period: url.searchParams.get("period") ?? "" }));
      }),
    );
    const { user } = renderWithProviders(<GoalHistoryPanel />);
    await screen.findByRole("heading", { name: /^Renda Fixa foi de/ });
    expect(asked).toEqual(["12m/month"]);
    await user.click(screen.getByRole("button", { name: "2 anos" }));
    await waitFor(() => expect(asked).toEqual(["12m/month", "2y/month"]));
    expect(window.localStorage.getItem("prumo.view.carteira.historico-periodo")).toBe("2y");
  });

  it("sem dois fins de mês de foto, diz quando o histórico aparece", async () => {
    serve((h) => ({ ...h, points: h.points.slice(0, 1) }));
    renderWithProviders(<GoalHistoryPanel />);
    expect(await screen.findByText(/^O histórico aparece quando a carteira tiver fotos de dois meses diferentes/)).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Distância da meta ao longo do tempo" })).toBeInTheDocument();
  });

  it("sem meta nenhuma, leva às Metas", async () => {
    serve((h) => ({
      ...h,
      points: h.points.map((p) => ({ ...p, classes: p.classes.map((c) => ({ ...c, target_percent: 0 })) })),
    }));
    renderWithProviders(<GoalHistoryPanel />);
    const link = await screen.findByRole("link", { name: "Defina em Metas" });
    expect(link).toHaveAttribute("href", "#/ajustes/metas");
  });

  it("com a API fora, diz que não carregou, sem derrubar a tela", async () => {
    server.use(http.get("/api/v1/history/allocation", () => HttpResponse.json({ title: "erro" }, { status: 500 })));
    renderWithProviders(<GoalHistoryPanel />);
    expect(await screen.findByText("Não consegui carregar o histórico agora.")).toBeInTheDocument();
  });

  it("salvar as metas manda reler o histórico, que agora tem a meta nova", async () => {
    const client = testClient();
    client.setQueryData(allocationHistoryKeys.history("12m"), sampleAllocationHistory(portfolio()));
    function Save() {
      const save = useSaveGoals();
      return (
        <button type="button" onClick={() => save.mutate(defaultGoals())}>
          Salvar
        </button>
      );
    }
    const { user } = renderWithProviders(<Save />, client);
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(client.getQueryState(allocationHistoryKeys.history("12m"))?.isInvalidated).toBe(true));
  });
});

describe("Concentração", () => {
  it("hoje: o número de ativos de mesmo peso, o maior ativo, os cinco maiores nomeados e o resto junto", () => {
    renderWithProviders(<ConcentrationPanel assets={portfolio().assets} />);
    expect(
      screen.getByRole("heading", { name: /^A carteira equivale a \d,\d ativos de mesmo peso; o maior, Tesouro IPCA\+ 2035, é 70,8%$/ }),
    ).toBeInTheDocument();
    const bar = screen.getByRole("img", { name: /^Peso de cada ativo na carteira: Tesouro IPCA\+ 2035 70,8%, ITSA4 .*, outros 3 \d+,\d%$/ });
    expect(bar).toBeInTheDocument();
    const legend = screen.getByRole("list", { name: "Os maiores ativos" });
    const rows = within(legend).getAllByRole("listitem");
    expect(rows).toHaveLength(6);
    expect(rows[0]).toHaveClass("is-focus");
    expect(rows[0]).toHaveTextContent("Tesouro IPCA+ 2035");
    expect(rows[1]).toHaveTextContent("ITSA4");
    expect(rows[5]).toHaveTextContent(/^Outros 3 ativos\d+,\d%$/);
    // Os números: efetivo, maior posição e cinco maiores.
    expect(screen.getByText("Ativos de mesmo peso")).toBeInTheDocument();
    expect(screen.getByText("Maior posição")).toBeInTheDocument();
    expect(screen.getByText("Os cinco maiores")).toBeInTheDocument();
  });

  it("hoje, contra o começo do histórico, em palavras e sem seta", async () => {
    renderWithProviders(<ConcentrationPanel assets={portfolio().assets} />);
    // A carteira de exemplo foi ficando mais concentrada na renda fixa: o maior ativo cresceu.
    expect(await screen.findByText(/p\.p\. (acima|abaixo) de nov\/2025$/)).toBeInTheDocument();
    expect(screen.getByText(/^\d,\d (acima|abaixo) de nov\/2025$/)).toBeInTheDocument();
    expect(screen.queryByText("▲")).toBeNull();
    expect(screen.queryByText("▼")).toBeNull();
  });

  it("no tempo: o que eram, e as duas linhas, cada uma na própria unidade", async () => {
    const { user } = renderWithProviders(<ConcentrationPanel assets={portfolio().assets} />);
    await user.click(screen.getByRole("button", { name: "No tempo" }));
    expect(
      await screen.findByRole("heading", { name: /^A carteira equivale a \d,\d ativos de mesmo peso; eram \d,\d em nov\/2025$/ }),
    ).toBeInTheDocument();
    expect(screen.getByText("Ativos de mesmo peso", { selector: "figcaption" })).toBeInTheDocument();
    expect(screen.getByText("Maior posição, % da carteira", { selector: "figcaption" })).toBeInTheDocument();
    expect(screen.getByRole("img", { name: /^Maior posição de 28\/11\/2025 a 25\/11\/2026: 70,8% \(Tesouro IPCA\+ 2035\) no último mês\.$/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "12 meses" })).toBeInTheDocument();
    expect(window.localStorage.getItem("prumo.view.carteira.concentracao")).toBe("time");
  });

  it("no tempo, sem dois fins de mês, diz quando o histórico aparece", async () => {
    serve((h) => ({ ...h, points: [] }));
    window.localStorage.setItem("prumo.view.carteira.concentracao", "time");
    renderWithProviders(<ConcentrationPanel assets={portfolio().assets} />);
    expect(await screen.findByText(/^O histórico aparece quando a carteira tiver fotos de dois meses diferentes/)).toBeInTheDocument();
  });

  it("sem posição, diz que a concentração aparece quando houver", () => {
    renderWithProviders(<ConcentrationPanel assets={[]} />);
    expect(screen.getByRole("heading", { name: "Concentração da carteira" })).toBeInTheDocument();
    expect(screen.getByText(/^Sem ativo com valor ainda/)).toBeInTheDocument();
  });

  it("um ativo só vira uma frase", () => {
    const [one] = portfolio().assets;
    renderWithProviders(<ConcentrationPanel assets={one ? [one] : []} />);
    expect(screen.getByRole("heading", { name: /^A carteira tem um ativo só: / })).toBeInTheDocument();
  });
});

/** O texto de uma linha, com o espaço do R$ (que não quebra) como espaço comum. */
const spoken = (row: HTMLElement) => (row.textContent ?? "").replace(/\s/g, " ");

/** Uma posição FICTÍCIA para o painel do lucro e do prejuízo. */
function position(id: string, over: Partial<Asset>): Asset {
  return {
    id,
    symbol: id.toUpperCase(),
    display_name: id,
    asset_class: "br_stocks",
    quantity: 10,
    price_source: "quote",
    return_percent: null,
    unrealized_gain: null,
    ...over,
  } as Asset;
}

const MIXED = [
  position("alfa", { return_percent: 12, unrealized_gain: 120 }),
  position("beta", { return_percent: 30, unrealized_gain: 60 }),
  position("gama", { return_percent: -8.5, unrealized_gain: -85 }),
  position("delta", { return_percent: -20, unrealized_gain: -40 }),
  position("sem-custo", { return_percent: null, unrealized_gain: null }),
  position("sem-preco", { price_source: "missing" }),
  position("so-cadastro", { quantity: 0 }),
];

describe("Posições no lucro e no prejuízo", () => {
  it("conta as posições no lucro e diz o que ficou de fora da conta", () => {
    renderWithProviders(<PositionsResultPanel assets={MIXED} />);
    expect(screen.getByRole("heading", { name: "2 de 4 posições estão no lucro; 1 sem preço médio; 1 sem cotação" })).toBeInTheDocument();
    const counts = screen.getAllByRole("term").map((term) => [term.textContent, term.parentElement?.querySelector(".stat__value")?.textContent]);
    expect(counts).toEqual([
      ["No lucro", "2"],
      ["No prejuízo", "2"],
      ["Sem preço médio", "1"],
      ["Sem cotação", "1"],
    ]);
  });

  it("as maiores variações, pela % e com o R$ ao lado, sem verde nem vermelho", () => {
    renderWithProviders(<PositionsResultPanel assets={MIXED} />);
    const gains = screen.getByRole("region", { name: "Maiores ganhos" });
    const rows = within(gains).getAllByRole("listitem");
    expect(rows.map(spoken)).toEqual(["BETA+30,0%+R$ 60,00", "ALFA+12,0%+R$ 120,00"]);
    const losses = screen.getByRole("region", { name: "Maiores perdas" });
    expect(within(losses).getAllByRole("listitem").map(spoken)).toEqual(["DELTA−20,0%−R$ 40,00", "GAMA−8,5%−R$ 85,00"]);
    // Destaque neutro: nada de classe de alta ou baixa.
    expect(document.querySelector(".is-up, .is-down, .day-change--above, .day-change--below")).toBeNull();
  });

  it("em R$ a ordem muda e a escolha fica lembrada", async () => {
    const { user } = renderWithProviders(<PositionsResultPanel assets={MIXED} />);
    await user.click(screen.getByRole("button", { name: "Em R$" }));
    const gains = within(screen.getByRole("region", { name: "Maiores ganhos" })).getAllByRole("listitem");
    expect(gains.map(spoken)).toEqual(["ALFA+R$ 120,00+12,0%", "BETA+R$ 60,00+30,0%"]);
    const losses = within(screen.getByRole("region", { name: "Maiores perdas" })).getAllByRole("listitem");
    expect(losses.map(spoken)).toEqual(["GAMA−R$ 85,00−8,5%", "DELTA−R$ 40,00−20,0%"]);
    expect(window.localStorage.getItem("prumo.view.carteira.posicoes")).toBe("money");
  });

  it("cada lista mostra as cinco maiores, e uma lista vazia diz isso", () => {
    const many = Array.from({ length: 7 }, (_, i) => position(`g${i}`, { return_percent: 5 + i, unrealized_gain: 50 + i }));
    renderWithProviders(<PositionsResultPanel assets={many} />);
    expect(within(screen.getByRole("region", { name: "Maiores ganhos" })).getAllByRole("listitem")).toHaveLength(5);
    expect(screen.getByText("Nenhuma posição no prejuízo.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Todas as 7 posições medidas estão no lucro" })).toBeInTheDocument();
  });

  it("com o olho fechado nenhum R$ aparece, nem para o leitor de tela", () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    renderWithProviders(<PositionsResultPanel assets={MIXED} />);
    const panel = screen.getByRole("region", { name: /posições estão no lucro/ });
    const heard = [panel.textContent ?? ""];
    for (const element of panel.querySelectorAll("*")) {
      for (const attribute of ["aria-label", "title"]) {
        const value = element.getAttribute(attribute);
        if (value) heard.push(value);
      }
    }
    for (const text of heard) expect(text).not.toMatch(/R\$\s*\d/);
    expect(panel).toHaveTextContent("R$ ••••");
    // O percentual não revela patrimônio: fica.
    expect(panel).toHaveTextContent("+30,0%");
  });

  it("sem posição nenhuma, o painel não aparece", () => {
    renderWithProviders(<PositionsResultPanel assets={[position("so-cadastro", { quantity: 0 })]} />);
    expect(screen.queryByRole("region")).toBeNull();
  });
});

describe("Em Carteira › Composição", () => {
  it("os três painéis ficam abertos, depois do diagrama e dos setores", async () => {
    renderApp("carteira/composicao");
    await screen.findByRole("heading", { name: "Do que a carteira é feita?" });
    expect(await screen.findByRole("region", { name: /^Renda Fixa foi de .* desde nov\/2025; a meta é 35,0%$/ })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: /^A carteira equivale a \d,\d ativos de mesmo peso/ })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: /posições estão no lucro|posições medidas estão no lucro/ })).toBeInTheDocument();
    // Nada recolhido: as visões estão à vista.
    expect(screen.getByRole("list", { name: "Fatia de cada classe com meta, mês a mês" })).toBeVisible();
  });
});
