import { screen, waitFor, within } from "@testing-library/react";
import { HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";
import { formatBRL } from "../../lib/format";
import { analysisState } from "../../test/analysisHandlers";
import { assetPageRequests, sampleMarketProfile, sampleUsProfile, setMarketProfile, setMarketReferences, setUsProfile } from "../../test/assetPageHandlers";
import { offending, pageTexts } from "../../test/bannedWords";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/** Os ids dos blocos na ordem em que estão no documento. */
function orderOf(ids: readonly string[]): string[] {
  return ids
    .map((id) => document.getElementById(id))
    .filter((node): node is HTMLElement => node !== null)
    .sort((a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1))
    .map((node) => node.id);
}

const B3_ORDER = ["a-empresa", "o-fundo", "referencias-de-preco", "selo-prumo", "seus-criterios", "indicadores", "historico-anual", "proventos", "noticias", "imoveis", "rentabilidade"];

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
    expect(orderOf(B3_ORDER)).toEqual(["a-empresa", "referencias-de-preco", "selo-prumo", "seus-criterios", "indicadores", "historico-anual", "proventos", "noticias", "rentabilidade"]);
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
    expect(orderOf(B3_ORDER)).toEqual(["o-fundo", "referencias-de-preco", "selo-prumo", "seus-criterios", "indicadores", "historico-anual", "proventos", "noticias", "imoveis", "rentabilidade"]);
  });

  it("EUA: A empresa, referências, critérios, fundamentos, proventos, histórico e rentabilidade", async () => {
    renderApp("mercado/ativo/XMPL");
    await screen.findByRole("region", { name: "A empresa" });
    const index = screen.getByRole("navigation", { name: "Nesta página" });
    expect(within(index).getAllByRole("button").map((button) => button.textContent)).toEqual([
      "A empresa",
      "Referências de preço",
      "Seus critérios",
      "Fundamentos",
      "Proventos",
      "Histórico anual",
      "Rentabilidade",
    ]);
    await waitFor(() => expect(document.getElementById("rentabilidade")).not.toBeNull());
    expect(orderOf(["a-empresa", "referencias-de-preco", "selo-prumo", "seus-criterios", "fundamentos", "proventos", "historico-anual", "rentabilidade"])).toEqual([
      "a-empresa",
      "referencias-de-preco",
      "seus-criterios",
      "fundamentos",
      "proventos",
      "historico-anual",
      "rentabilidade",
    ]);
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

  it("fato que a fonte não traz fica com o rótulo; sem a B3, a CVM diz", async () => {
    const profile = sampleMarketProfile("FORT3");
    if (!profile?.company) throw new Error("FORT3 sem cadastro falso");
    setMarketProfile("FORT3", {
      ...profile,
      company: { ...profile.company, website: null, registrar: null },
      sources: [
        { name: "b3", status: "missing", as_of: null },
        { name: "cvm", status: "found", as_of: "2026-12-08T06:00:00Z" },
      ],
    });
    renderApp("mercado/ativo/FORT3");
    const company = await screen.findByRole("region", { name: "A empresa" });
    expect(await within(company).findByText("A B3 não tem o cadastro de FORT3; os dados abaixo vêm da CVM.")).toBeInTheDocument();
    expect(within(company).getAllByText("Não informado pela B3").length).toBeGreaterThanOrEqual(2);
  });

  it("buscando pela primeira vez, e erro com Tentar de novo", async () => {
    renderApp("mercado/ativo/NOVA3");
    // `<output>`: o leitor de tela ouve o aviso pelo papel implícito de status.
    const pending = await screen.findByText("Buscando o cadastro de NOVA3 na B3 e na CVM; aparece em alguns segundos.");
    expect(screen.getAllByRole("status")).toContain(pending);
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

  it("EUA com a SEC desligada no servidor", async () => {
    setUsProfile("XMPL", { ...sampleUsProfile("XMPL"), sec_disabled: true });
    renderApp("mercado/ativo/XMPL");
    expect(
      await screen.findByText("A leitura da SEC está desligada neste servidor: sem o cadastro oficial. A descrição abaixo é do Yahoo."),
    ).toBeInTheDocument();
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
