import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { pagePath } from "../../app/navigation";
import { NAV_AREAS } from "../../app/routes";
import { fold, GLOSSARY, GLOSSARY_GROUPS, searchGlossary } from "../../lib/glossary";
import { HOW_TO_READ_KEY } from "../../lib/howToRead";
import { renderApp } from "../../test/render";
import { areaFeatures, INNER_FEATURES, searchFeatures, searchStems } from "./featureMap";

const labelsOf = (query: string) => searchFeatures(query, NAV_AREAS).map((result) => result.label);

describe("featureMap", () => {
  it("toda página de NAV_AREAS vira uma função do mapa, com o endereço dela", () => {
    for (const area of NAV_AREAS) {
      expect(areaFeatures(area).map((feature) => feature.href)).toEqual(area.pages.map((page) => `#/${pagePath(area, page)}`));
    }
    // Página com o nome da área não repete a área em "onde fica".
    const [inicio, aportar, carteira] = NAV_AREAS;
    expect(areaFeatures(inicio)[0]?.where).toBe("");
    expect(areaFeatures(aportar)[0]?.where).toBe("");
    expect(areaFeatures(carteira)[0]?.where).toBe("Carteira");
  });

  it("o que mora dentro de uma folha ou de um botão também tem nome e diz como chegar", () => {
    const inner = INNER_FEATURES.flatMap((group) => group.features);
    const keys = inner.map((feature) => feature.key);
    expect(new Set(keys).size).toBe(keys.length);
    for (const feature of inner) {
      expect(feature.where, feature.key).not.toBe("");
      expect(feature.href, feature.key).toMatch(/^#\//);
      expect(feature.description.endsWith("."), feature.key).toBe(true);
    }
    expect(inner.map((feature) => feature.label)).toEqual(
      expect.arrayContaining(["Lançamentos", "Transferir para outra carteira", "Imóveis do fundo", "Ocultar valores", "Compartilhar a carteira"]),
    );
  });

  it("cada grupo diz a verdade sobre onde as funções ficam: toda tela, folha do ativo ou botão de uma tela", () => {
    const byId = new Map(INNER_FEATURES.map((group) => [group.id, group.features.map((feature) => feature.label)]));
    expect([...byId.keys()]).toEqual(["ativo", "sempre", "botoes"]);
    // "Em toda tela" é só o que está mesmo em toda tela.
    expect(byId.get("sempre")).toEqual([
      "Trocar de carteira e ver “Todas”",
      "Ocultar valores",
      "Tema claro, escuro ou do sistema",
      "Buscar uma função ou um termo",
      "Mostrar ou esconder o “Como ler”",
    ]);
    expect(byId.get("botoes")).toEqual(
      expect.arrayContaining(["Adicionar ativo", "Registrar o aporte", "Compartilhar a carteira", "Lançar provento à mão", "Meta de renda mensal", "Multa e juros do DARF em atraso"]),
    );
  });

  it("nenhuma função de dentro repete uma página: o que é página responde pelo próprio nome", () => {
    const pages = NAV_AREAS.flatMap((area) => areaFeatures(area));
    for (const feature of INNER_FEATURES.flatMap((group) => group.features)) {
      // Repetir é apontar para a página e ainda levar o nome dela ("Declaração anual para copiar" em Impostos › Declaração anual).
      const repeats = pages.some((page) => page.href === feature.href && fold(feature.label).startsWith(fold(page.label)));
      expect(repeats, feature.label).toBe(false);
    }
  });

  it("toda página tem a descrição pela pergunta de quem usa e palavras para a busca", () => {
    for (const area of NAV_AREAS) {
      expect(area.question.endsWith("?"), area.id).toBe(true);
      for (const page of area.pages) {
        expect(page.description.length, `${area.id}/${page.id}`).toBeGreaterThan(40);
        expect(page.description.endsWith("."), `${area.id}/${page.id}`).toBe(true);
        expect(page.keywords.length, `${area.id}/${page.id}`).toBeGreaterThan(2);
      }
    }
  });

  it("a busca acha pelo nome, pelo sinônimo, pelo que a função faz e pelo termo", () => {
    expect(labelsOf("reserva")[0]).toBe("Reserva de emergência");
    expect(labelsOf("Risco")[0]).toBe("Risco");
    // Sem acento e sem caixa.
    expect(labelsOf("CALCULADORA")).toEqual(expect.arrayContaining(["Juros compostos", "Reserva de emergência", "Renda com proventos", "Número mágico"]));
    expect(labelsOf("correlacao")).toEqual(expect.arrayContaining(["Risco", "Correlação"]));
    // As tarefas do percurso: filtrar ação, declarar o IR, comparar, imóveis do FII, transferir.
    expect(labelsOf("filtro")[0]).toBe("Rastreador");
    // A página da declaração responde sozinha: a linha "para copiar", que só repetia a página, saiu do mapa.
    expect(labelsOf("declaração")[0]).toBe("Declaração anual");
    expect(labelsOf("declaração")).not.toContain("Declaração anual para copiar");
    expect(labelsOf("comparar")[0]).toBe("Comparar ativos");
    expect(labelsOf("imóveis")).toEqual(expect.arrayContaining(["Imóveis do fundo", "Página do ativo"]));
    expect(labelsOf("transferir")[0]).toBe("Transferir para outra carteira");
    expect(labelsOf("CDI")).toEqual(expect.arrayContaining(["Rentabilidade", "CDI"]));
    // As funções vêm antes dos termos.
    const dy = searchFeatures("dy", NAV_AREAS);
    expect(dy.at(-1)?.where).toBe("Glossário");
    expect(dy.find((result) => result.label === "DY")?.href).toBe("#/tudo/glossario?termo=dy");
    expect(labelsOf("xyzzy")).toEqual([]);
    expect(labelsOf("   ")).toEqual([]);
  });
});

describe("a busca de Tudo acha pela tarefa, com as palavras de quem não sabe o nome", () => {
  it("“mediana” acha o termo (depois das funções que a citam)", () => {
    expect(labelsOf("mediana")).toContain("Mediana");
  });

  it.each([
    ["reserva", "Reserva de emergência"],
    ["risco", "Risco"],
    ["DARF", "Imposto do mês"],
    ["rastreador", "Rastreador"],
    ["calculadora", "Juros compostos"],
    ["tema", "Tema claro, escuro ou do sistema"],
    ["olho", "Ocultar valores"],
    ["telegram", "Alertas"],
    ["glossário", "Glossário"],
    ["meta", "Metas por classe"],
    ["nota", "Critérios"],
  ])("“%s” traz %s entre os três primeiros", (query, expected) => {
    expect(labelsOf(query).slice(0, 3)).toContain(expected);
  });

  it.each(["selo", "estável", "estabilidade", "perene", "alavancagem", "nota de segmento"])("“%s” acha a página do Selo Prumo", (query) => {
    expect(labelsOf(query)).toContain("Selo Prumo");
  });

  it("“volume” acha o movimento do preço, e “volume do setor”, o verbete do papel do meio", () => {
    expect(labelsOf("volume")).toEqual(expect.arrayContaining(["Movimento do preço", "Volume", "Volume do papel do meio"]));
    expect(labelsOf("volume").indexOf("Volume")).toBeLessThan(labelsOf("volume").indexOf("Volume do papel do meio"));
    for (const query of ["volume do setor", "volume do mercado", "mediana do volume"]) expect(labelsOf(query), query).toContain("Volume do papel do meio");
    expect(searchGlossary("volume do setor").map((entry) => entry.id)).toEqual(["volume-do-meio"]);
  });

  it("“perene”, o nome antigo da nota, ainda acha a página e o verbete, sem aparecer em nenhum dos dois", () => {
    expect(labelsOf("perene")).toEqual(expect.arrayContaining(["Selo Prumo", "Nota de estabilidade"]));
    expect(searchGlossary("perene").map((entry) => entry.id)).toEqual(["nota-segmento"]);
    const shown = [...NAV_AREAS.flatMap((area) => area.pages.flatMap((page) => [page.label, page.description])), ...GLOSSARY.flatMap((entry) => [entry.term, entry.what, entry.how])];
    expect(shown.filter((text) => /perene/i.test(text))).toEqual([]);
  });

  // As palavras do pedido do dono e as páginas que as frentes criaram.
  it.each([
    ["reserva de emergência", "Reserva de emergência"],
    ["calculadoras", "Juros compostos"],
    ["rastreadores", "Rastreador"],
    ["onde vejo o risco", "Risco"],
    ["correlação", "Risco: o que anda junto"],
    ["matriz", "Risco: o que anda junto"],
    ["parte do risco", "Risco: de onde vem"],
    ["sigla", "Glossário"],
    ["siglas", "Glossário"],
    ["o que significa", "Glossário"],
    ["PV", "P/VP"],
    ["a/a", "a/a e t/t"],
    ["sankey", "Composição"],
    ["setores", "Composição"],
    ["mapa de calor", "Histórico"],
    ["cenários", "Projeção"],
    ["manchetes", "Notícias"],
    ["notícias dos seus ativos", "Notícias"],
    ["Bazin", "Referências de preço"],
    ["IRPF", "Declaração anual"],
    ["quanto devo de imposto", "Imposto do mês"],
    ["aposentadoria", "Objetivos"],
    ["folha do ativo", "Posições"],
    ["preço ao vivo", "Posições"],
    ["adicionar ativo", "Adicionar ativo"],
    ["DARF atrasado", "Multa e juros do DARF em atraso"],
    // Termos que a varredura final achou na tela fora do glossário.
    ["custódia", "Custódia"],
    ["P&R", "P&R e IN RFB"],
    ["DIRPF", "P&R e IN RFB"],
  ])("“%s” traz %s em primeiro", (query, expected) => {
    expect(labelsOf(query)[0]).toBe(expected);
  });

  it("“calculadora” traz as quatro, e cada uma diz que é calculadora", () => {
    const found = searchFeatures("calculadora", NAV_AREAS).filter((result) => result.where === "Planejar");
    expect(found.map((result) => result.label)).toEqual(["Juros compostos", "Reserva de emergência", "Renda com proventos", "Número mágico"]);
    for (const result of found) expect(result.description).toMatch(/^Calculadora: /);
  });

  it("as abas da folha do ativo respondem pelo nome", () => {
    for (const [query, label] of [
      ["lançamentos", "Lançamentos"],
      ["fundamentos", "Fundamentos e histórico anual"],
      ["notícias do ativo", "Notícias do ativo"],
      ["imóveis", "Imóveis do fundo"],
      ["checklist", "Nota e checklist"],
      ["teto", "Teto de preço"],
    ] as const) {
      const found = searchFeatures(query, NAV_AREAS).find((result) => result.label === label);
      expect(found?.where, query).toMatch(/^Carteira › toque no ativo › aba /);
    }
  });

  it("a sigla acha o termo e a função que a usa", () => {
    const pvp = searchFeatures("P/VP", NAV_AREAS);
    expect(pvp.some((result) => result.label === "Rastreador")).toBe(true);
    expect(pvp.find((result) => result.label === "P/VP")?.href).toBe("#/tudo/glossario?termo=pvp");
    expect(labelsOf("DARF")).toContain("DARF");
  });

  it.each([
    ["calcular minha reserva de emergência", "Reserva de emergência"],
    ["achar uma ação por filtro", "Rastreador"],
    ["comparar dois ativos", "Comparar ativos"],
    ["ver o que um FII tem de imóveis", "Imóveis do fundo"],
    ["declarar o IR", "Declaração anual"],
    ["transferir um ativo de carteira", "Transferir para outra carteira"],
    ["trocar de tema", "Tema claro, escuro ou do sistema"],
    ["esconder os valores", "Ocultar valores"],
  ])("a frase “%s” abre %s entre os três primeiros", (query, expected) => {
    expect(labelsOf(query).slice(0, 3)).toContain(expected);
  });

  it("as palavras de ligação não contam e a raiz acha a flexão", () => {
    expect(searchStems(fold("como declarar o IR"))).toEqual(["declar", "ir"]);
    expect(searchStems(fold("calcular a minha reserva"))).toEqual(["calcul", "reser"]);
    expect(searchStems(fold("de o a"))).toEqual([]);
    // A pergunta de quem procura ("onde fica", "onde vejo", "quanto") não é o que se procura.
    expect(searchStems(fold("onde fica a calculadora"))).toEqual(["calculado"]);
    expect(searchStems(fold("quanto devo de imposto"))).toEqual(["devo", "impos"]);
  });
});

describe("Tudo (o mapa das funções)", () => {
  it("lista todas as áreas, com a pergunta de cada uma, e todas as páginas pelo nome", async () => {
    renderApp("tudo");
    expect(await screen.findByRole("heading", { level: 1, name: "O que você quer ver?" })).toBeInTheDocument();
    expect(document.title).toBe("Todas as funções · Tudo · Prumo");
    for (const area of NAV_AREAS) {
      const group = screen.getByRole("region", { name: area.label });
      expect(within(group).getByText(area.question)).toBeInTheDocument();
      for (const page of area.pages) {
        expect(within(group).getByRole("link", { name: page.label })).toHaveAttribute("href", `#/${pagePath(area, page)}`);
        expect(within(group).getByText(page.description)).toBeInTheDocument();
      }
    }
    const inAsset = screen.getByRole("region", { name: "Em cada ativo" });
    expect(within(inAsset).getByRole("link", { name: "Lançamentos" })).toHaveAttribute("href", "#/carteira?aba=lancamentos");
    const everywhere = screen.getByRole("region", { name: "Em toda tela" });
    expect(within(everywhere).getByText("O olho, junto do tema")).toBeInTheDocument();
    const buttons = screen.getByRole("region", { name: "Dentro das telas" });
    expect(within(buttons).getByText("Carteira › Posições, botão Compartilhar")).toBeInTheDocument();
  });

  it("o índice do alto leva a cada grupo: o nome é um link, e o título do grupo recebe o foco", async () => {
    const { user } = renderApp("tudo");
    const index = await screen.findByRole("navigation", { name: "Grupos do mapa" });
    const names = within(index)
      .getAllByRole("link")
      .map((link) => link.textContent);
    expect(names).toEqual([...NAV_AREAS.map((area) => area.label), ...INNER_FEATURES.map((group) => group.label)]);
    expect(within(index).getByRole("link", { name: "Planejar" })).toHaveAttribute("href", "#/tudo?grupo=planejar");
    await user.click(within(index).getByRole("link", { name: "Planejar" }));
    expect(screen.getByRole("heading", { level: 2, name: "Planejar" })).toHaveFocus();
    // A busca troca o mapa e o índice pelos resultados.
    await user.type(screen.getByRole("searchbox", { name: "Buscar função ou termo" }), "risco");
    expect(screen.queryByRole("navigation", { name: "Grupos do mapa" })).not.toBeInTheDocument();
  });

  it("?grupo= abre no grupo (o endereço que o índice escreve)", async () => {
    renderApp("tudo?grupo=impostos");
    const title = await screen.findByRole("heading", { level: 2, name: "Impostos" });
    await waitFor(() => expect(title).toHaveFocus());
  });

  it("do mapa, qualquer função está a um clique", async () => {
    const { user } = renderApp("tudo");
    await screen.findByRole("heading", { level: 1, name: "O que você quer ver?" });
    await user.click(within(screen.getByRole("region", { name: "Desempenho" })).getByRole("link", { name: "Risco" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Sua carteira oscila mais que o Ibovespa?" })).toBeInTheDocument();
  });

  it("a busca troca o mapa pelos resultados, diz quantos são e volta ao mapa com Esc", async () => {
    const { user } = renderApp("tudo");
    const search = await screen.findByRole("searchbox", { name: "Buscar função ou termo" });
    await user.type(search, "darf");
    const results = screen.getByRole("region", { name: "Resultado da busca" });
    expect(within(results).getByRole("link", { name: "Imposto do mês" })).toHaveAttribute("href", "#/impostos");
    expect(within(results).getByRole("link", { name: "DARF" })).toHaveAttribute("href", "#/tudo/glossario?termo=darf");
    // Os termos dizem de onde vêm: o glossário.
    expect(within(results).getAllByText("Glossário").length).toBeGreaterThan(0);
    expect(screen.queryByRole("region", { name: "Desempenho" })).not.toBeInTheDocument();
    expect(screen.getByText(/resultados\. Enter abre o primeiro\./)).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(search).toHaveValue("");
    expect(screen.getByRole("region", { name: "Desempenho" })).toBeInTheDocument();
  });

  it("sem resultado, diz o que fazer e oferece limpar", async () => {
    const { user } = renderApp("tudo");
    const search = await screen.findByRole("searchbox", { name: "Buscar função ou termo" });
    await user.type(search, "xyzzy");
    expect(screen.getByText(/Nada com “xyzzy”/)).toBeInTheDocument();
    // Enter sem resultado não leva a lugar nenhum.
    await user.keyboard("{Enter}");
    expect(window.location.hash).toBe("#/tudo");
    await user.click(screen.getByRole("button", { name: "Limpar a busca" }));
    expect(screen.getByRole("region", { name: "Carteira" })).toBeInTheDocument();
  });
});

describe("Glossário", () => {
  beforeEach(() => {
    window.localStorage.removeItem(HOW_TO_READ_KEY);
  });

  it("traz todos os termos, por grupo, com o que é e como ler", async () => {
    renderApp("tudo/glossario");
    expect(await screen.findByRole("heading", { level: 1, name: "Glossário" })).toBeInTheDocument();
    expect(document.title).toBe("Glossário · Tudo · Prumo");
    for (const group of GLOSSARY_GROUPS) {
      const section = screen.getByRole("region", { name: group.label });
      const terms = GLOSSARY.filter((entry) => entry.group === group.id);
      expect(within(section).getAllByRole("term")).toHaveLength(terms.length);
    }
    const risk = screen.getByRole("region", { name: "Risco" });
    expect(within(risk).getByText("Volatilidade")).toBeInTheDocument();
    expect(within(risk).getByText(/O tamanho do sobe e desce do preço de um dia para o outro/)).toBeInTheDocument();
    expect(within(risk).getAllByText("Como ler:").length).toBeGreaterThan(0);
  });

  it("a busca e o índice dos grupos vêm antes dos termos; a explicação de como funciona, depois", async () => {
    const { user } = renderApp("tudo/glossario");
    const search = await screen.findByRole("searchbox", { name: "Buscar termo" });
    const index = screen.getByRole("navigation", { name: "Grupos do glossário" });
    const names = within(index)
      .getAllByRole("link")
      .map((link) => link.textContent);
    expect(names).toEqual([...GLOSSARY_GROUPS.map((group) => group.label), "Onde as explicações aparecem"]);
    const first = screen.getByRole("region", { name: GLOSSARY_GROUPS[0]?.label });
    const how = screen.getByRole("region", { name: "Onde as explicações aparecem" });
    const follows = (a: Element, b: Element) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
    expect(follows(search, index)).toBe(true);
    expect(follows(index, first)).toBe(true);
    expect(follows(first, how)).toBe(true);
    await user.click(within(index).getByRole("link", { name: "Impostos" }));
    expect(screen.getByRole("heading", { level: 2, name: "Impostos" })).toHaveFocus();
    await user.click(within(index).getByRole("link", { name: "Onde as explicações aparecem" }));
    expect(how).toHaveFocus();
    // Buscando, o índice sai: a lista já é só o que foi achado.
    await user.type(search, "dy");
    expect(screen.queryByRole("navigation", { name: "Grupos do glossário" })).not.toBeInTheDocument();
  });

  it("?grupo= abre no grupo", async () => {
    renderApp("tudo/glossario?grupo=risco");
    const title = await screen.findByRole("heading", { level: 2, name: "Risco" });
    await waitFor(() => expect(title).toHaveFocus());
  });

  it("?termo= abre no termo: ele recebe o foco e a marca", async () => {
    renderApp("tudo/glossario?termo=dy");
    await screen.findByRole("heading", { level: 1, name: "Glossário" });
    const entry = document.getElementById("termo-dy");
    expect(entry).toHaveTextContent("dividend yield");
    expect(entry).toHaveAttribute("data-focused");
    await waitFor(() => expect(entry).toHaveFocus());
  });

  it("a busca filtra os termos e diz quando não há", async () => {
    const { user } = renderApp("tudo/glossario");
    const search = await screen.findByRole("searchbox", { name: "Buscar termo" });
    await user.type(search, "ao ano");
    const list = document.querySelector<HTMLElement>(".glossary");
    if (!list) throw new Error("a lista de termos sumiu");
    expect(within(list).getAllByRole("term")[0]).toHaveTextContent("a.a.");
    expect(screen.queryByRole("region", { name: "Impostos" })).not.toBeInTheDocument();
    await user.clear(search);
    await user.type(search, "xyzzy");
    expect(screen.getByText(/Nenhum termo com “xyzzy”/)).toBeInTheDocument();
  });

  it("mostra onde as explicações aparecem, com o termo marcado e o “como ler” que liga e desliga", async () => {
    const { user } = renderApp("tudo/glossario");
    const how = await screen.findByRole("region", { name: "Onde as explicações aparecem" });
    await user.click(within(how).getByRole("button", { name: "P/VP" }));
    expect(within(how).getAllByRole("status").some((bubble) => bubble.textContent?.includes("preço sobre valor patrimonial"))).toBe(true);
    expect(within(how).getByText("O que mede")).toBeInTheDocument();
    await user.click(within(how).getByRole("button", { name: "Como ler" }));
    expect(within(how).queryByText("O que mede")).not.toBeInTheDocument();
    expect(within(how).getByText("O seu número")).toBeInTheDocument();
  });
});
