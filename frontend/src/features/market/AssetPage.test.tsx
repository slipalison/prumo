import type { QueryClient } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { assetProfileKeys, PROFILE_POLL_MS, PROFILE_POLLS } from "../../api/assetProfile";
import type { MarketProfile, SourceStatus, UsProfile } from "../../api/assetProfileTypes";
import { formatBRL } from "../../lib/format";
import { analysisState } from "../../test/analysisHandlers";
import {
  assetPageRequests,
  sampleMarketProfile,
  sampleUsProfile,
  setMarketProfile,
  setMarketReferences,
  setUsProfile,
  withoutB3,
} from "../../test/assetPageHandlers";
import { offending, pageTexts } from "../../test/bannedWords";
import type { StoredAsset } from "../../test/fixtures";
import { addMarketPaper } from "../../test/marketHandlers";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";

/** Os ids dos blocos na ordem em que estão no documento. */
function orderOf(ids: readonly string[]): string[] {
  return ids
    .map((id) => document.getElementById(id))
    .filter((node): node is HTMLElement => node !== null)
    .sort((a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1))
    .map((node) => node.id);
}

/** Uma seção que já montou. */
function sectionOf(id: string): HTMLElement {
  const section = document.getElementById(id);
  if (!section) throw new Error(`A seção ${id} ainda não montou`);
  return section;
}

const B3_ORDER = ["a-empresa", "o-fundo", "referencias-de-preco", "movimento", "selo-prumo", "seus-criterios", "indicadores", "historico-anual", "proventos", "noticias", "imoveis", "rentabilidade"];

describe("Página do ativo: a ordem do resumo para o detalhe", () => {
  it("ação da B3: logo no cabeçalho, índice Nesta página e os blocos na ordem do índice", async () => {
    renderApp("mercado/ativo/FORT3");
    const heading = await screen.findByRole("heading", { name: "FORT3 · FORTE INDÚSTRIA", level: 1 });
    // O logo é enfeite (o nome está ao lado), em 56 px, pedido já.
    const icon = heading.closest(".page-header__titles")?.querySelector(".asset-icon--xl");
    expect(icon).not.toBeNull();
    const index = screen.getByRole("navigation", { name: "Nesta página" });
    expect(within(index).getAllByRole("button").map((button) => button.textContent)).toEqual([
      "A empresa",
      "Referências de preço",
      "Movimento do preço",
      "Selo Prumo",
      "Seus critérios",
      "Indicadores",
      "Histórico anual",
      "Proventos",
      "Notícias",
      "Rentabilidade",
    ]);
    await screen.findByRole("region", { name: "A empresa" });
    await screen.findByRole("region", { name: /^FORT3 está/ });
    await waitFor(() => expect(document.getElementById("rentabilidade")).not.toBeNull());
    expect(orderOf(B3_ORDER)).toEqual(["a-empresa", "referencias-de-preco", "movimento", "selo-prumo", "seus-criterios", "indicadores", "historico-anual", "proventos", "noticias", "rentabilidade"]);
    // O setor e o segmento saíram dos indicadores: estão na classificação de A empresa.
    expect(within(screen.getByRole("region", { name: "Indicadores" })).queryByText("Setor da B3")).toBeNull();
  });

  it("FII: O fundo no lugar de A empresa e os imóveis depois das notícias", async () => {
    renderApp("mercado/ativo/TIJO11");
    await screen.findByRole("region", { name: "O fundo" });
    const index = screen.getByRole("navigation", { name: "Nesta página" });
    const labels = within(index).getAllByRole("button").map((button) => button.textContent);
    expect(labels[0]).toBe("O fundo");
    expect(labels.slice(-3)).toEqual(["Notícias", "Imóveis", "Rentabilidade"]);
    await waitFor(() => expect(document.getElementById("imoveis")).not.toBeNull());
    expect(orderOf(B3_ORDER)).toEqual(["o-fundo", "referencias-de-preco", "movimento", "selo-prumo", "seus-criterios", "indicadores", "historico-anual", "proventos", "noticias", "imoveis", "rentabilidade"]);
  });

  it("EUA: A empresa, referências, critérios, fundamentos, proventos, histórico e rentabilidade", async () => {
    renderApp("mercado/ativo/XMPL");
    await screen.findByRole("region", { name: "A empresa" });
    const index = screen.getByRole("navigation", { name: "Nesta página" });
    expect(within(index).getAllByRole("button").map((button) => button.textContent)).toEqual([
      "A empresa",
      "Referências de preço",
      "Movimento do preço",
      "Seus critérios",
      "Fundamentos",
      "Proventos",
      "Histórico anual",
      "Rentabilidade",
    ]);
    await waitFor(() => expect(document.getElementById("rentabilidade")).not.toBeNull());
    expect(orderOf(["a-empresa", "referencias-de-preco", "movimento", "selo-prumo", "seus-criterios", "fundamentos", "proventos", "historico-anual", "rentabilidade"])).toEqual([
      "a-empresa",
      "referencias-de-preco",
      "movimento",
      "seus-criterios",
      "fundamentos",
      "proventos",
      "historico-anual",
      "rentabilidade",
    ]);
  });

  it("papel com número no emissor (o formato de B3SA3) abre a página da B3, não a dos EUA", async () => {
    addMarketPaper({ symbol: "F4KE3", kind: "stock", name: "FALSA BOLSA", sector: null, segment: null, price: 10, previous: 10, liquidity: 900_000 });
    renderApp("mercado/ativo/F4KE3");
    expect(await screen.findByRole("heading", { name: "F4KE3 · FALSA BOLSA", level: 1 })).toBeInTheDocument();
  });

  it("o índice leva ao bloco e põe o foco nele", async () => {
    const { user } = renderApp("mercado/ativo/FORT3");
    const index = await screen.findByRole("navigation", { name: "Nesta página" });
    await user.click(within(index).getByRole("button", { name: "Histórico anual" }));
    expect(document.activeElement?.id).toBe("historico-anual");
  });

  it("de um ativo para outro pelos outros códigos, a página nova abre do topo", async () => {
    const scroll = vi.spyOn(window, "scrollTo");
    const { user } = renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    await user.click(await within(company).findByRole("link", { name: "FORT4" }));
    await waitFor(() => expect(scroll).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "instant" }));
    scroll.mockRestore();
  });

  it.each(["FORT3", "TIJO11", "XMPL"])("%s: nenhum aviso de chave repetida com a página inteira montada", async (symbol) => {
    const errors = vi.spyOn(console, "error").mockImplementation(() => undefined);
    renderApp(`mercado/ativo/${symbol}`);
    await screen.findByRole("region", { name: new RegExp(`^${symbol} está`) });
    await waitFor(() => expect(document.getElementById("rentabilidade")).not.toBeNull());
    const printed = errors.mock.calls.flat().join(" ");
    errors.mockRestore();
    expect(printed).not.toMatch(/same key/);
  });

  it("de um ativo para outro já lido, a página remonta: nada do que se abriu num passa para o outro", async () => {
    renderApp("mercado/ativo/BETA3");
    await screen.findByRole("heading", { name: /^BETA3/, level: 1 });
    window.location.hash = "#/mercado/ativo/FORT3";
    await screen.findByRole("heading", { name: /^FORT3/, level: 1 });
    const seal = await waitFor(() => sectionOf("selo-prumo"));
    // BETA3 já está guardado: sem remontar, a mesma seção só trocaria de texto.
    window.location.hash = "#/mercado/ativo/BETA3";
    await screen.findByRole("heading", { name: /^BETA3/, level: 1 });
    expect(seal).not.toBeInTheDocument();
    expect(sectionOf("selo-prumo")).toBeInTheDocument();
  });

  it("o cadastro e as referências saem na abertura, um pedido de cada", async () => {
    renderApp("mercado/ativo/FORT3");
    await screen.findByRole("region", { name: /^FORT3 está/ });
    expect(assetPageRequests().filter((request) => request === "profile FORT3")).toHaveLength(1);
    expect(assetPageRequests().filter((request) => request === "references FORT3")).toHaveLength(1);
  });
});

describe("A empresa e O fundo", () => {
  it("os fatos na ordem de quem estuda, com o segmento explicado à vista e o site para fora", async () => {
    renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    await within(company).findByText("Forte Indústria S.A.");
    const labels = [...company.querySelectorAll("dt")].map((dt) => dt.textContent);
    expect(labels.slice(0, 6)).toEqual(["O que faz", "Razão social", "Nome de pregão", "CNPJ", "Classificação na B3", "Segmento de listagem"]);
    expect(within(company).getByText("Novo Mercado")).toHaveClass("listing-badge");
    expect(company.textContent).toContain("quem compra o controle paga a todos o mesmo preço por ação");
    expect(within(company).getByText("Ativa, em fase operacional")).toBeInTheDocument();
    expect(within(company).getByRole("link", { name: "FORT4" })).toHaveAttribute("href", "#/mercado/ativo/FORT4");
    const site = within(company).getByRole("link", { name: /forteindustria\.example/ });
    expect(site).toHaveAttribute("target", "_blank");
    expect(site).toHaveAttribute("rel", "noopener noreferrer");
    expect(site).toHaveTextContent("(abre em outra aba)");
    expect(company.textContent).toContain("Fontes: cadastro de companhias da B3 (lido em 09/12/2026)");
  });

  it("copiar o CNPJ confirma no botão e avisa o leitor de tela", async () => {
    const { user } = renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    await user.click(await within(company).findByRole("button", { name: "Copiar CNPJ" }));
    expect(await navigator.clipboard.readText()).toBe("12.345.678/0001-90");
    expect(await within(company).findByText("CNPJ copiado.")).toBeInTheDocument();
  });

  it("buscando pela primeira vez, sem nada lido: a frase no lugar dos fatos", async () => {
    renderApp("mercado/ativo/NOVA3");
    // `<output>`: o leitor de tela ouve o aviso pelo papel implícito de status.
    const pending = await screen.findByText("Buscando o cadastro de NOVA3 na B3; costuma aparecer em até dois minutos.");
    expect(screen.getAllByRole("status")).toContain(pending);
    expect(labelsOf(await screen.findByRole("region", { name: "A empresa" }))).toEqual([]);
  });

  it("erro do cadastro: a frase e Tentar de novo, que pede de novo", async () => {
    let calls = 0;
    setMarketProfile("FORT3", () => {
      calls += 1;
      return HttpResponse.json({ title: "falha", status: 500 }, { status: 500 });
    });
    const { user } = renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    expect(await within(company).findByText("Não consegui ler o cadastro de FORT3 agora.")).toBeInTheDocument();
    const before = calls;
    await user.click(within(company).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(calls).toBe(before + 1));
  });

  it("FII: tipo, gestão, cotas e o rodapé do informe", async () => {
    renderApp("mercado/ativo/TIJO11");
    const fund = await screen.findByRole("region", { name: "O fundo" });
    expect(await within(fund).findByText("Tijolo pelo balanço · Segmento declarado: Lajes Corporativas")).toBeInTheDocument();
    expect(within(fund).getByText("Ativa")).toBeInTheDocument();
    expect(within(fund).getByText("Investidores em geral")).toBeInTheDocument();
    expect(fund.textContent).toContain("Fontes: informe mensal da CVM");
  });

  it("EUA: a descrição do Yahoo rotulada e em inglês; com a SEC desligada, o aviso", async () => {
    renderApp("mercado/ativo/XMPL");
    const company = await screen.findByRole("region", { name: "A empresa" });
    expect(await within(company).findByText("Descrição do Yahoo Finance, em inglês (a SEC não traz descrição).")).toBeInTheDocument();
    expect(company.querySelector('[lang="en"]')?.textContent).toMatch(/^Exemplo Corp is a fictional company/);
    expect(within(company).getByText("3571 · Electronic Computers")).toBeInTheDocument();
    expect(within(company).getByText("setembro")).toBeInTheDocument();
    expect(within(company).getByText("Califórnia")).toBeInTheDocument();
    expect(within(company).getByText("Exemplo City, CA")).toBeInTheDocument();
    expect(within(company).getByText("Grande emissor (large accelerated filer)")).toBeInTheDocument();
  });

  it("EUA com a SEC desligada depois de lida: o cadastro é o da última leitura", async () => {
    setUsProfile("XMPL", { ...sampleUsProfile("XMPL"), sec_disabled: true });
    renderApp("mercado/ativo/XMPL");
    const company = await screen.findByRole("region", { name: "A empresa" });
    expect(await within(company).findByText("A leitura da SEC está desligada neste servidor: o cadastro abaixo é o da última leitura.")).toBeInTheDocument();
    expect(within(company).getByText("3571 · Electronic Computers")).toBeInTheDocument();
  });

  it("consulta que falha com o cadastro já na tela: os fatos ficam", async () => {
    const { client } = renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    await within(company).findByText("Forte Indústria S.A.");
    setMarketProfile("FORT3", () => HttpResponse.json({ title: "falha", status: 500 }, { status: 500 }));
    await act(() => client.refetchQueries({ queryKey: assetProfileKeys.b3("FORT3") }));
    expect(client.getQueryState(assetProfileKeys.b3("FORT3"))?.status).toBe("error");
    expect(within(company).getByText("Forte Indústria S.A.")).toBeInTheDocument();
    expect(within(company).queryByRole("alert")).toBeNull();
  });
});

/** Os rótulos dos fatos, na ordem da tela. */
const labelsOf = (panel: HTMLElement) => [...panel.querySelectorAll("dt")].map((dt) => dt.textContent);

/** A região do aviso: a primeira do painel (as outras são as dos balões de ajuda dos rótulos). */
const noticeOf = (panel: HTMLElement) => within(panel).getAllByRole("status")[0];

/** O que a tela diz de um fato. */
function factOf(panel: HTMLElement, label: string): string | null | undefined {
  const term = [...panel.querySelectorAll("dt")].find((dt) => dt.textContent?.startsWith(label));
  return term?.nextElementSibling?.textContent;
}

/** FORT3 com a CVM no estado dado e a B3 sem o cadastro (fora `found`, em que ela tem tudo). */
function profileWith(b3: SourceStatus, cvm: SourceStatus): MarketProfile {
  const profile = sampleMarketProfile("FORT3");
  if (!profile?.company) throw new Error("FORT3 sem cadastro falso");
  const known = cvm === "found" || b3 === "found";
  const ready = known ? "ready" : "unavailable";
  return {
    ...profile,
    status: b3 === "pending" ? "pending" : ready,
    company: known ? withoutB3(profile.company) : null,
    sources: [
      { name: "b3", status: b3, as_of: null },
      { name: "cvm", status: cvm, as_of: cvm === "found" ? "2026-12-08T06:00:00Z" : null },
    ],
  };
}

const NO_FORT3_FROM_B3 = "A leitura do cadastro de FORT3 na B3 falhou. O Prumo tenta de novo sozinho, de hora em hora.";

describe("O cadastro que não foi lido: a tela fala da leitura, não da empresa", () => {
  it("B3 que falhou com a CVM lida: o porquê uma vez, cada fato com o seu estado e nada dito da empresa", async () => {
    renderApp("mercado/ativo/BETA3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    expect(await within(company).findAllByText("A leitura do cadastro de BETA3 na B3 falhou. O Prumo tenta de novo sozinho, de hora em hora.")).toHaveLength(1);
    expect(within(company).getAllByText("Não lido na B3")).toHaveLength(6);
    expect(company.textContent).not.toContain("Não informado pela B3");
    expect(company.textContent).not.toContain("Nenhum outro código na B3");
    expect(factOf(company, "Razão social")).toBe("Beta varejo S.A.");
    expect(factOf(company, "Controle acionário")).toBe("Privado");
    expect(factOf(company, "Constituição")).toBe("11/02/1998");
    expect(within(company).queryByRole("button", { name: "Tentar de novo" })).toBeNull();
    expect(within(company).getByText(/^Fontes:/).textContent).toBe("Fontes: cadastro de companhias abertas da CVM (de 08/12/2026).");
    // O aviso fala da leitura sem virar juízo sobre o papel.
    await screen.findByRole("region", { name: /^BETA3 está/ });
    expect(offending(pageTexts())).toEqual([]);
  });

  it("a estrutura é a mesma com e sem a leitura: os rótulos, na mesma ordem", async () => {
    const { unmount } = renderApp("mercado/ativo/FORT3");
    const full = await screen.findByRole("region", { name: "A empresa" });
    await within(full).findByText("Forte Indústria S.A.");
    const labels = labelsOf(full);
    expect(labels).toHaveLength(13);
    unmount();
    renderApp("mercado/ativo/BETA3");
    const failed = await screen.findByRole("region", { name: "A empresa" });
    await within(failed).findByText("Beta varejo S.A.");
    expect(labelsOf(failed)).toEqual(labels);
  });

  it("a região do aviso existe desde o carregamento e é a mesma até o fim", async () => {
    let answer = () => {};
    const answered = new Promise<void>((resolve) => {
      answer = resolve;
    });
    server.use(
      http.get("/api/v1/market/assets/:symbol/profile", async () => {
        await answered;
        return HttpResponse.json(profileWith("failed", "found"));
      }),
    );
    renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    const region = noticeOf(company);
    // Quem vê tem o esqueleto; quem ouve, a frase.
    expect(region).toHaveTextContent("Carregando o cadastro de FORT3");
    expect(region?.parentElement).toHaveClass("sr-only");
    answer();
    await waitFor(() => expect(region).toHaveTextContent(NO_FORT3_FROM_B3));
    expect(region?.parentElement).not.toHaveClass("sr-only");
    expect(noticeOf(company)).toBe(region);
  });

  it("B3 lida sem site nem outros códigos: aí, sim, é a B3 que não informa", async () => {
    setMarketProfile("FORT3", profileWith("found", "found"));
    renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    await within(company).findByText("Forte Indústria S.A.");
    expect(factOf(company, "Site")).toBe("Não informado pela B3");
    expect(factOf(company, "Outros códigos")).toBe("Nenhum outro código na B3");
    expect(noticeOf(company)).toBeEmptyDOMElement();
  });

  it("B3 que respondeu sem o papel: o aviso de sempre, e ela não informa os outros códigos", async () => {
    setMarketProfile("FORT3", profileWith("missing", "found"));
    renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    expect(await within(company).findByText("A B3 não tem o cadastro de FORT3; os dados abaixo vêm da CVM.")).toBeInTheDocument();
    expect(factOf(company, "Outros códigos")).toBe("Não informado pela B3");
    expect(within(company).getAllByText("Não informado pela B3")).toHaveLength(6);
  });

  it("B3 que falhou e CVM sem o papel: o que se sabe e o que falta ler, nunca 'Sem cadastro'", async () => {
    setMarketProfile("FORT3", profileWith("failed", "missing"));
    renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    expect(await within(company).findByText(`A CVM não tem o cadastro de FORT3. ${NO_FORT3_FROM_B3}`)).toBeInTheDocument();
    expect(company.textContent).not.toContain("Sem cadastro de");
    expect(within(company).queryByRole("button", { name: "Tentar de novo" })).toBeNull();
  });

  it("FII com a parte cadastral por ler: o aviso, os fatos dela e o gestor, que o informe nunca traz", async () => {
    const profile = sampleMarketProfile("TIJO11");
    if (!profile?.fund) throw new Error("TIJO11 sem cadastro falso");
    setMarketProfile("TIJO11", {
      ...profile,
      fund: { ...profile.fund, administrator: null, audience: null },
      sources: profile.sources.map((source) => (source.name === "cvm_fund" ? { ...source, status: "pending", as_of: null } : source)),
    });
    renderApp("mercado/ativo/TIJO11");
    const fund = await screen.findByRole("region", { name: "O fundo" });
    expect(await within(fund).findByText("A parte cadastral do informe mensal da CVM ainda não foi lida.")).toBeInTheDocument();
    expect(factOf(fund, "Administrador")).toBe("Ainda não lido na CVM");
    expect(factOf(fund, "Público-alvo")).toBe("Ainda não lido na CVM");
    expect(factOf(fund, "Gestor")).toBe("O informe mensal da CVM não traz o gestor");
    expect(within(fund).queryByRole("button", { name: "Tentar de novo" })).toBeNull();
  });

  it("FII sem o informe lido: o aviso fala do informe e o nome de pregão, da B3, continua", async () => {
    renderApp("mercado/ativo/NOVO11");
    const fund = await screen.findByRole("region", { name: "O fundo" });
    expect(await within(fund).findByText("O informe mensal da CVM de NOVO11 ainda não foi lido.")).toBeInTheDocument();
    expect(factOf(fund, "Nome de pregão")).toBe("NOVO");
    expect(factOf(fund, "Tipo e segmento")).toBe("Ainda não lido na CVM");
    expect(fund.textContent).toContain("Fontes: cadastro de fundos da B3 (lido em 09/12/2026).");
  });

  it("EUA, Yahoo que falhou: os funcionários não foram lidos, e o aviso diz o ritmo", async () => {
    setUsProfile("XMPL", usWith("found", "failed"));
    renderApp("mercado/ativo/XMPL");
    const company = await screen.findByRole("region", { name: "A empresa" });
    expect(
      await within(company).findByText("A leitura do cadastro de XMPL no Yahoo Finance falhou. O Prumo tenta de novo sozinho, de hora em hora."),
    ).toBeInTheDocument();
    for (const label of ["Funcionários", "O que faz", "Site"]) expect(factOf(company, label)).toBe("Não lido no Yahoo Finance");
  });

  it("EUA com a SEC desligada e nunca lida: o Yahoo na tela e o resto não lido", async () => {
    setUsProfile("XMPL", usWith("disabled", "found"));
    renderApp("mercado/ativo/XMPL");
    const company = await screen.findByRole("region", { name: "A empresa" });
    expect(await within(company).findByText("A leitura da SEC está desligada neste servidor.")).toBeInTheDocument();
    expect(within(company).getByText("Descrição do Yahoo Finance, em inglês.")).toBeInTheDocument();
    expect(factOf(company, "Nome na SEC")).toBe("Não lido na SEC");
    expect(within(company).queryByRole("button", { name: "Tentar de novo" })).toBeNull();
  });
});

/** XMPL com cada fonte no estado dado, e só os fatos das que foram lidas. */
function usWith(sec: SourceStatus, yahoo: SourceStatus): UsProfile {
  // XPEND é a mesma empresa só com o que o Yahoo traz.
  const base = sampleUsProfile(sec === "found" ? "XMPL" : "XPEND");
  if (!base.company) throw new Error("XMPL sem cadastro falso");
  return {
    ...base,
    symbol: "XMPL",
    sec_disabled: sec === "disabled",
    company: yahoo === "found" ? base.company : { ...base.company, description: null, employees: null, website: null },
    sources: [
      { name: "sec", status: sec, as_of: sec === "found" ? "2026-12-09T11:00:00Z" : null },
      { name: "yahoo", status: yahoo, as_of: yahoo === "found" ? "2026-12-09T12:00:00Z" : null },
    ],
  };
}

describe("A espera da leitura que a página pediu", () => {
  // Só os temporizadores são falsos, e andam junto com o relógio: a rede falsa responde no tempo dela.
  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true, toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  const asked = (request: string) => assetPageRequests().filter((one) => one === request).length;

  /** Passa os 5 s até a próxima consulta e espera a resposta dela. */
  async function nextPoll(request: string) {
    const before = asked(request);
    await act(() => vi.advanceTimersByTimeAsync(PROFILE_POLL_MS));
    await waitFor(() => expect(asked(request)).toBe(before + 1));
  }

  /** Passa o tempo de algumas consultas sem esperar nenhuma. */
  const quietFor = (polls: number) => act(() => vi.advanceTimersByTimeAsync(polls * PROFILE_POLL_MS));

  /**
   * O fim da espera: vai direto à última consulta e a deixa voltar. As 36, uma
   * a uma, são conferidas no hook (`api/assetProfile.test.tsx`), sem a página.
   */
  async function waitItOut(client: QueryClient, key: readonly unknown[], request: string) {
    client.getQueryCache().find({ queryKey: key, exact: true })?.setState({ dataUpdateCount: PROFILE_POLLS });
    await nextPoll(request);
  }

  it("com a CVM lida, os fatos ficam à vista durante a espera e depois dela; Tentar de novo pede outra vez", async () => {
    setMarketProfile("FORT3", profileWith("pending", "found"));
    const { user, client } = renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    expect(await within(company).findByText("Buscando o cadastro de FORT3 na B3; costuma aparecer em até dois minutos.")).toBeInTheDocument();
    expect(factOf(company, "Razão social")).toBe("Forte Indústria S.A.");
    expect(factOf(company, "Segmento de listagem")).toBe("Ainda não lido na B3");
    expect(within(company).queryByRole("button", { name: "Tentar de novo" })).toBeNull();

    await waitItOut(client, assetProfileKeys.b3("FORT3"), "profile FORT3");
    expect(await within(company).findByText("O cadastro de FORT3 na B3 ainda não foi lido.")).toBeInTheDocument();
    expect(factOf(company, "Razão social")).toBe("Forte Indústria S.A.");
    expect(within(company).queryByRole("alert")).toBeNull();
    // A espera acabou: ninguém pergunta mais sozinho.
    const before = asked("profile FORT3");
    await quietFor(3);
    expect(asked("profile FORT3")).toBe(before);

    await user.click(within(company).getByRole("button", { name: "Tentar de novo" }));
    expect(document.activeElement).toBe(company);
    expect(await within(company).findByText("Buscando o cadastro de FORT3 na B3; costuma aparecer em até dois minutos.")).toBeInTheDocument();
    expect(factOf(company, "Razão social")).toBe("Forte Indústria S.A.");
    await waitFor(() => expect(asked("profile FORT3")).toBe(before + 1));
    // A espera recomeça.
    await nextPoll("profile FORT3");
    await waitItOut(client, assetProfileKeys.b3("FORT3"), "profile FORT3");
    expect(await within(company).findByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("sem nada lido, a espera acaba no erro com Tentar de novo, que também devolve o foco ao painel", async () => {
    const { user, client } = renderApp("mercado/ativo/NOVA3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    await within(company).findByText(/^Buscando o cadastro de NOVA3/);
    await waitItOut(client, assetProfileKeys.b3("NOVA3"), "profile NOVA3");
    expect(await within(company).findByRole("alert")).toHaveTextContent("Não consegui ler o cadastro de NOVA3 agora.");
    await user.click(within(company).getByRole("button", { name: "Tentar de novo" }));
    expect(document.activeElement).toBe(company);
    expect(await within(company).findByText(/^Buscando o cadastro de NOVA3/)).toBeInTheDocument();
  });

  it("de ainda não lido para falhou, o leitor de tela ouve a troca na mesma região", async () => {
    setMarketProfile("FORT3", profileWith("pending", "found"));
    renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    const waiting = await within(company).findByText(/^Buscando o cadastro de FORT3/);
    const region = noticeOf(company);
    expect(region).toBe(waiting);

    setMarketProfile("FORT3", profileWith("failed", "found"));
    await nextPoll("profile FORT3");
    await waitFor(() => expect(region).toHaveTextContent(NO_FORT3_FROM_B3));
    expect(noticeOf(company)).toBe(region);
    expect(within(company).queryByRole("alert")).toBeNull();
    // Falhou agora: pedir de novo em menos de uma hora devolveria o mesmo.
    expect(within(company).queryByRole("button", { name: "Tentar de novo" })).toBeNull();
  });

  it("o botão fica fora da região anunciada", async () => {
    setMarketProfile("FORT3", profileWith("pending", "found"));
    const { client } = renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    await within(company).findByText(/^Buscando o cadastro de FORT3/);
    await waitItOut(client, assetProfileKeys.b3("FORT3"), "profile FORT3");
    const button = await within(company).findByRole("button", { name: "Tentar de novo" });
    expect(noticeOf(company)).toHaveTextContent("O cadastro de FORT3 na B3 ainda não foi lido.");
    expect(noticeOf(company)).not.toContainElement(button);
    expect(noticeOf(company)?.nextElementSibling).toBe(button);
  });

  it("FII não pergunta de novo: ninguém pediu a leitura ao abrir", async () => {
    renderApp("mercado/ativo/NOVO11");
    await screen.findByText("O informe mensal da CVM de NOVO11 ainda não foi lido.", { selector: "output" });
    await quietFor(3);
    expect(asked("profile NOVO11")).toBe(1);
  });

  it("EUA com o Yahoo já lido: a página pergunta até a SEC chegar, e aí o aviso some", async () => {
    setUsProfile("XMPL", usWith("pending", "found"));
    renderApp("mercado/ativo/XMPL");
    const company = await screen.findByRole("region", { name: "A empresa" });
    expect(await within(company).findByText("Buscando o cadastro de XMPL na SEC; costuma aparecer em até dois minutos.")).toBeInTheDocument();
    expect(factOf(company, "Nome na SEC")).toBe("Ainda não lido na SEC");
    await nextPoll("us-profile XMPL");

    setUsProfile("XMPL", usWith("found", "found"));
    await nextPoll("us-profile XMPL");
    await waitFor(() => expect(factOf(company, "Nome na SEC")).toBe("Exemplo Corp"));
    expect(noticeOf(company)).toBeEmptyDOMElement();
    const before = asked("us-profile XMPL");
    await quietFor(3);
    expect(asked("us-profile XMPL")).toBe(before);
  });

  it("EUA: a espera da SEC também acaba, com os fatos à vista e o botão", async () => {
    setUsProfile("XMPL", usWith("pending", "found"));
    const { client } = renderApp("mercado/ativo/XMPL");
    const company = await screen.findByRole("region", { name: "A empresa" });
    await within(company).findByText(/^Buscando o cadastro de XMPL/);
    await waitItOut(client, assetProfileKeys.us("XMPL"), "us-profile XMPL");
    expect(await within(company).findByText("O cadastro de XMPL na SEC ainda não foi lido.")).toBeInTheDocument();
    expect(within(company).getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    const before = asked("us-profile XMPL");
    await quietFor(3);
    expect(asked("us-profile XMPL")).toBe(before);
  });
});

describe("Referências de preço: a conta aberta e cada estado sem dado", () => {
  it("ação com as duas: título, aviso fixo, régua, as cinco janelas e a conta", async () => {
    renderApp("mercado/ativo/FORT3");
    const refs = await screen.findByRole("region", { name: "FORT3 está 18,3% acima do Bazin e 6,1% abaixo do Graham" });
    expect(within(refs).getByRole("note")).toHaveTextContent("Referência pública, não é recomendação");
    expect(within(refs).getByRole("img", { name: /^Hoje R\$\s42,00: 18,3% acima do Bazin/ })).toBeInTheDocument();
    expect(within(refs).getByRole("img", { name: /^Dividendos por ação em cada 12 meses/ })).toBeInTheDocument();
    expect(refs.textContent).toContain("média de 5 anos");
    expect(refs.textContent).toContain("6% ao ano (o seu rendimento-alvo)");
    expect(within(refs).getByRole("link", { name: "Mudar o rendimento-alvo" })).toHaveAttribute("href", "#/ajustes/analise?secao=referencias-de-preco");
    expect(refs.textContent).toContain(`LPA ${formatBRL(3.5)}`);
    expect(refs.textContent).toContain("o menor dos dois: o Bazin");
    expect(refs.textContent).toContain("Teto: só para ativo da carteira");
    // Informa, nunca recomenda: nenhuma palavra proibida na página, fora o aviso fixo.
    expect(offending(pageTexts())).toEqual([]);
  });

  it("prejuízo: Graham sem valor com o LPA à vista, e a régua só com o Bazin", async () => {
    renderApp("mercado/ativo/BETA3");
    const refs = await screen.findByRole("region", { name: /^BETA3 está .* do Bazin; sem Graham$/ });
    expect(refs.textContent).toContain(`(LPA de ${formatBRL(-0.42)}): a raiz de um número negativo não existe.`);
    expect(refs.querySelectorAll(".price-ref-scale__marker")).toHaveLength(1);
    expect(refs.textContent).toContain("Só o Bazin (sem Graham).");
  });

  it("nenhuma das duas: sem régua, com os motivos e os zeros de provento à vista", async () => {
    renderApp("mercado/ativo/RECU3");
    const refs = await screen.findByRole("region", { name: "RECU3 sem Bazin e sem Graham hoje" });
    expect(refs.querySelector(".price-ref-scale")).toBeNull();
    expect(refs.textContent).toContain("RECU3 não pagou dividendos nos últimos 5 anos.");
    expect(refs.textContent).toContain(`Patrimônio líquido negativo (VPA de ${formatBRL(-1.1)}).`);
    expect(refs.textContent).toContain("Nenhuma das duas referências tem valor hoje.");
  });

  it("em leitura: o título diz, e cada linha diz o que está sendo lido", async () => {
    renderApp("mercado/ativo/NOVA3");
    const refs = await screen.findByRole("region", { name: "Referências de preço de NOVA3 em leitura" });
    expect(refs.textContent).toContain("Lendo o histórico de dividendos de NOVA3; aparece em alguns minutos.");
    expect(refs.textContent).toContain("Lendo os balanços de NOVA3 na CVM; aparece na próxima leitura.");
    expect(within(refs).getAllByText("em leitura")).toHaveLength(2);
  });

  it("unit: Graham não se compara ao preço da cesta; o Bazin vale", async () => {
    renderApp("mercado/ativo/GAMA11");
    const refs = await screen.findByRole("region", { name: /^GAMA11 está .* do Bazin; sem Graham$/ });
    expect(refs.textContent).toContain("O preço da unit é de uma cesta de ações");
  });

  it("recém-listada: as janelas antes da listagem ficam vazias e a média é de 3 anos", async () => {
    renderApp("mercado/ativo/DELT3");
    const refs = await screen.findByRole("region", { name: /^DELT3 está/ });
    expect(within(refs).getAllByText("sem histórico")).toHaveLength(2);
    expect(refs.textContent).toContain("média de 3 anos");
  });

  it("FII: VP com o P/VP, Rendimento com o alvo do tijolo e o prêmio", async () => {
    renderApp("mercado/ativo/TIJO11");
    const refs = await screen.findByRole("region", { name: "TIJO11 está 28,0% abaixo do VP e 1,9% abaixo do Rendimento" });
    expect(refs.textContent).toContain("É o preço de P/VP 1.");
    expect(refs.textContent).toContain("Alvo do tijolo: juro real 7,12%");
    expect(within(refs).getByRole("link", { name: "Mudar o prêmio" })).toBeInTheDocument();
    expect(refs.textContent).toContain("O seu número");
  });

  it("FII sem informe nem tipo: cada linha com o motivo", async () => {
    renderApp("mercado/ativo/NOVO11");
    const refs = await screen.findByRole("region", { name: "Referências de preço de NOVO11 em leitura" });
    expect(refs.textContent).toContain("O informe mensal da CVM de NOVO11 ainda não foi lido.");
    expect(refs.textContent).toContain("O tipo do fundo (tijolo, papel, híbrido) ainda é desconhecido");
  });

  it("FII da carteira: a linha do teto mostra o teto e Mudar o teto abre a mesma folha da Análise", async () => {
    const { user } = renderApp("mercado/ativo/FAKE11");
    const refs = await screen.findByRole("region", { name: /^FAKE11 está/ });
    expect(refs.textContent).toContain(`Seu teto: VP · ${formatBRL(100)}`);
    await user.click(within(refs).getByRole("button", { name: "Mudar o teto" }));
    const sheet = await screen.findByRole("dialog", { name: "Teto de FAKE11" });
    expect(within(sheet).getByRole("radio", { name: /Sem teto/ })).toBeInTheDocument();
  });

  it("erro: a frase e Tentar de novo", async () => {
    setMarketReferences("FORT3", () => HttpResponse.json({ title: "falha", status: 500 }, { status: 500 }));
    renderApp("mercado/ativo/FORT3");
    const refs = await screen.findByRole("region", { name: "Referências de preço" });
    expect(await within(refs).findByText(/Não consegui calcular as referências de preço de FORT3 agora\./)).toBeInTheDocument();
    expect(within(refs).getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("com o olho fechado, R$ vira máscara; percentuais e o título ficam", async () => {
    window.localStorage.setItem("prumo.hide-values", "1");
    renderApp("mercado/ativo/FORT3");
    const refs = await screen.findByRole("region", { name: "FORT3 está 18,3% acima do Bazin e 6,1% abaixo do Graham" });
    expect(refs.textContent).not.toContain(formatBRL(35.5));
    expect(refs.textContent).toContain("R$ ••••");
  });
});

describe("EUA: Bazin e Graham em dólar", () => {
  it("REIT: Graham não vale e a linha fica, com o porquê; Pelas duas é só o Bazin", async () => {
    renderApp("mercado/ativo/XREIT");
    const refs = await screen.findByRole("region", { name: "XREIT está 45,6% abaixo do Bazin; Graham não vale para REIT" });
    const graham = refs.querySelector('.ref-method[data-ref="graham"]');
    expect(graham?.textContent).toContain("não vale");
    expect(graham?.textContent).toContain("O lucro contábil desconta a depreciação dos imóveis");
    expect(refs.textContent).toContain("Só o Bazin (Graham não vale para REIT).");
    expect(refs.textContent).toContain("3% ao ano (o seu rendimento-alvo dos EUA)");
    expect(refs.textContent).toContain("antes dos 30% retidos nos EUA");
  });

  it("ação dos EUA: os valores em US$ com o valor em reais embaixo", async () => {
    renderApp("mercado/ativo/XMPL");
    const refs = await screen.findByRole("region", { name: /^XMPL está/ });
    expect(refs.textContent).toContain("US$");
    expect(refs.textContent).toContain("≈ R$");
    expect(refs.textContent).toContain("LPA diluído dos últimos 12 meses");
  });

  it("o rendimento-alvo dos EUA é da pessoa: muda nas regras da análise e a página segue", async () => {
    analysisState().bazinYieldUs = 4;
    renderApp("mercado/ativo/XMPL");
    const refs = await screen.findByRole("region", { name: /^XMPL está/ });
    expect(refs.textContent).toContain("4% ao ano (o seu rendimento-alvo dos EUA)");
  });
});

describe("Regras da análise: o rendimento-alvo do Bazin nos EUA", () => {
  it("salva o campo novo e volta ao padrão de 3%", async () => {
    let body: Record<string, unknown> | null = null;
    server.events.on("request:start", async ({ request }) => {
      if (request.method === "PUT" && request.url.endsWith("/analysis/rules")) body = (await request.clone().json()) as Record<string, unknown>;
    });
    const { user } = renderApp("ajustes/analise");
    const field = await screen.findByRole("textbox", { name: "Rendimento-alvo do Bazin nos EUA" });
    expect(field).toHaveValue("3");
    await user.clear(field);
    await user.type(field, "4,5");
    expect(screen.getByRole("button", { name: "Voltar para 3%" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Salvar regras" }));
    await waitFor(() => expect(body).toEqual({ bazin_yield_us: 4.5 }));
    server.events.removeAllListeners();
  });
});

describe("Página que não abriu: o ativo está na carteira da pessoa", () => {
  const held = (asset: Partial<StoredAsset> & Pick<StoredAsset, "symbol" | "asset_class">): StoredAsset => ({
    id: "h-1",
    display_name: "Ativo Fictício",
    quantity: 10,
    quote_price: 100,
    manual_price: null,
    currency: "BRL",
    score_override: null,
    answers: {},
    cost_basis: 900,
    ...asset,
  });

  it("ETF na B3: diz que o tipo não tem página e leva à folha", async () => {
    getDb().assets = [held({ symbol: "INDX11", asset_class: "br_stocks", etf: { venue: "b3", evidence: "b3_list", suggested: "etf_broad" } })];
    renderApp("mercado/ativo/INDX11");
    await screen.findByRole("heading", { name: "Não encontrei INDX11 entre as ações e FIIs da B3" });
    const notice = (await screen.findByText("INDX11 está na sua carteira.")).closest("p");
    expect(notice).toHaveTextContent("INDX11 está na sua carteira. Este tipo de ativo não tem página no Prumo.");
    expect(screen.getByRole("link", { name: "Abrir a folha de INDX11" })).toHaveAttribute("href", "#/carteira?ativo=INDX11");
  });

  it("cripto na página dos EUA: o mesmo aviso", async () => {
    getDb().assets = [held({ symbol: "BTC", asset_class: "crypto" })];
    renderApp("mercado/ativo/BTC");
    await screen.findByRole("heading", { name: "Não encontrei BTC na B3 nem nos EUA" });
    expect(await screen.findByRole("link", { name: "Abrir a folha de BTC" })).toHaveAttribute("href", "#/carteira?ativo=BTC");
  });

  it("ação que não negociou e saiu da tabela: leva à folha sem culpar o tipo", async () => {
    getDb().assets = [held({ symbol: "SUMI3", asset_class: "br_stocks" })];
    renderApp("mercado/ativo/SUMI3");
    const notice = (await screen.findByText("SUMI3 está na sua carteira.")).closest("p");
    expect(notice).toHaveTextContent(/^SUMI3 está na sua carteira\.$/);
    expect(screen.getByRole("link", { name: "Abrir a folha de SUMI3" })).toBeInTheDocument();
  });

  it("quem não tem o ativo não vê o aviso", async () => {
    getDb().assets = [held({ symbol: "FORT3", asset_class: "br_stocks" })];
    renderApp("mercado/ativo/NADA3");
    await screen.findByRole("heading", { name: "Não encontrei NADA3 entre as ações e FIIs da B3" });
    expect(screen.queryByText(/está na sua carteira/)).toBeNull();
  });
});
