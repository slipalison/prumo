import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { renderApp, renderWithProviders } from "../../test/render";
import { fakeSeal, gradeEverything, setSealGrade, setSealScenario, setTagAlong, TAG_ALONG_CASES } from "../../test/sealFake";
import { failSeal, sealRequests } from "../../test/sealHandlers";
import { server } from "../../test/server";
import { ADVICE } from "../../test/riskPages";
import { SealSection } from "./SealSection";
import { GRADE_QUESTIONS, GRADE_QUESTIONS_TITLE } from "./sealText";

const section = () => screen.getByRole("region", { name: "Selo Prumo" });
const criterion = (code: string) => section().querySelector(`[data-criterion='${code}']`) as HTMLElement;
const picker = (name: string) => within(section()).getByRole("group", { name: `Nota de estabilidade: ${name}` });
const pill = (name: string, grade: string) => within(picker(name)).getByRole("button", { name: grade });
const live = () => section().querySelector("[aria-live='polite']");

async function open(symbol: string) {
  const rendered = renderWithProviders(<SealSection symbol={symbol} />);
  await waitFor(() => expect(section().querySelector(".seal-summary")).not.toBeNull());
  // As pílulas esperam as notas da pessoa.
  await waitFor(() => expect(section().querySelector(".seal-criterion .skeleton")).toBeNull());
  return rendered;
}

afterEach(() => vi.restoreAllMocks());

describe("Selo Prumo na página do ativo: a conta aberta", () => {
  it("os quatro critérios da empresa: estado, número, limite, período e fonte", async () => {
    await open("ALFA4");
    expect(section()).toHaveTextContent("3 critérios atendem e 1 fica em atenção: dívida líquida/EBITDA.");
    expect([...section().querySelectorAll(".seal-criterion")].map((c) => c.getAttribute("data-criterion"))).toEqual(["profit", "debt", "tag_along", "segment"]);
    const debt = criterion("debt");
    expect(debt).toHaveTextContent("Atenção");
    expect(debt).toHaveTextContent("2,40×");
    expect(debt).toHaveTextContent("o maior dos 5 exercícios (2024)");
    expect(debt).toHaveTextContent("Atende até 2×; atenção até 3×");
    expect(debt).toHaveTextContent("2021–2025 · balanços anuais da CVM");
    // Os cinco exercícios por extenso, com o que decide marcado: nada depende de passar o mouse.
    const years = within(debt).getByRole("list", { name: "Dívida líquida/EBITDA por exercício" });
    expect(within(years).getAllByRole("listitem")).toHaveLength(5);
    expect(years.querySelector(".is-key")).toHaveTextContent("2024 2,40×");
    expect(within(debt).getByText("2,40×: na faixa de atenção, de 2× a 3×.")).toBeInTheDocument();
    expect(criterion("profit")).toHaveTextContent("10 de 10 anos com lucro");
    expect(criterion("tag_along")).toHaveTextContent("100%");
    expect(criterion("segment")).toHaveTextContent("Calculada pelo Prumo");
    expect(criterion("segment")).toHaveTextContent("Utilidade Pública › Energia Elétrica");
  });

  it("a fonte fecha o critério, logo abaixo do limite; sem fonte, não sobra linha vazia", async () => {
    const seal = fakeSeal("KNRI11");
    const criteria = seal.criteria.map((c) => (c.criterion === "properties" ? { ...c, source: "fonte_nova", period: null } : c));
    server.use(http.get("/api/v1/seals/:symbol", () => HttpResponse.json({ ...seal, criteria })));
    await open("KNRI11");
    for (const code of ["vacancy", "leverage"]) {
      const last = criterion(code).querySelector(".seal-criterion__body")?.lastElementChild;
      expect(last, code).toHaveClass("seal-criterion__source");
      expect(last?.previousElementSibling, code).toHaveClass("seal-criterion__limit");
    }
    expect(criterion("properties").querySelector(".seal-criterion__source")).toBeNull();
  });

  it("os quatro do FII, com o percentual sem multiplicar por 100", async () => {
    await open("KNRI11");
    expect(criterion("vacancy")).toHaveTextContent("4,2%");
    expect(criterion("properties")).toHaveTextContent("21 imóveis");
    expect(criterion("leverage")).toHaveTextContent("3,0%");
    expect(criterion("leverage")).toHaveTextContent("do patrimônio líquido");
  });

  it("sem número, o motivo no lugar dele; um traço sozinho não existe", async () => {
    await open("DELT3");
    expect(criterion("debt")).toHaveTextContent("Não se aplica");
    expect(criterion("debt")).toHaveTextContent("Banco e seguradora: a dívida faz parte do negócio.");
    for (const element of section().querySelectorAll("p, li, span")) expect(element.textContent?.trim()).not.toBe("—");
  });

  it("todos os níveis dizem o nome e a frase, sem conselho", async () => {
    gradeEverything();
    for (const [symbol, level] of [["FORT3", "Atende a tudo"], ["KNRI11", "Atende com ressalva"], ["GAMA11", "Pede atenção"], ["TIJO11", "Não atende"], ["HOLD4", "Incompleto"]] as const) {
      const { unmount } = await open(symbol);
      expect(section().querySelector(".seal-summary .seal-level")).toHaveTextContent(level);
      // Fora da busca: o estado "atenção", as negações do Prumo, a pergunta sobre os clientes da empresa e o nome do segmento da B3 ("Compressores").
      const text = (section().textContent ?? "").replace(/atenção|não sugere|não é recomendação|clientes continuam comprando|compressores/gi, "");
      expect(ADVICE.exec(text)?.[0] ?? null, symbol).toBeNull();
      unmount();
    }
  });

  it("sem selo: a frase do motivo, sem os critérios", async () => {
    await open("PAPL11");
    expect(section()).toHaveTextContent("Sem selo");
    expect(section()).toHaveTextContent("Este é de papel");
    expect(section().querySelector(".seal-criteria")).toBeNull();
    // Sem critério, não há nota a dar nem pergunta a fazer.
    expect(section().querySelector(".grade-guide")).toBeNull();
  });

  it("em cálculo tem nome próprio", async () => {
    setSealScenario("pending");
    await open("FORT3");
    expect(section()).toHaveTextContent("Selo em cálculo");
    expect(section()).toHaveTextContent("A conta roda a cada 30 minutos.");
  });

  it("tudo sem dado: quatro motivos, e o nível continua Incompleto", async () => {
    setSealScenario("no-data");
    await open("FORT3");
    expect(section()).toHaveTextContent("Faltam os dados de");
    for (const code of ["profit", "debt", "tag_along"]) {
      expect(criterion(code)).toHaveTextContent("Sem dado");
      expect(criterion(code).querySelector(".seal-criterion__reason")?.textContent).not.toBe("");
    }
  });

  it("falha: diz o que falhou e tenta de novo", async () => {
    failSeal({ read: true });
    const { user } = renderWithProviders(<SealSection symbol="FORT3" />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Não consegui ler o selo de FORT3 agora.");
    failSeal({ read: false });
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(criterion("debt")).toHaveTextContent("Atende"));
  });

  it("com o olho fechado, o R$ some e os percentuais ficam", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    renderWithProviders(<SealSection symbol="HIBR11" />);
    await waitFor(() => expect(criterion("leverage")).toHaveTextContent("Sem eles, a alavancagem é 12,0%; com eles, 19,0%"));
    expect(section().textContent).toContain("R$ ••••");
    expect(section().textContent).not.toMatch(/R\$\s\d/);
  });
});

describe("Selo Prumo na página do ativo: o tag along declarado", () => {
  const readings = () => criterion("tag_along").querySelector("dl") as HTMLElement;

  it("a data colada no número, as leituras em pares de fonte e resposta, o limite e a fonte", async () => {
    setTagAlong("HOLD4", TAG_ALONG_CASES["1"]);
    await open("HOLD4");
    const column = criterion("tag_along");
    expect(column.querySelector(".seal-criterion__value")?.nextElementSibling).toHaveTextContent(/^declarado em 2022 e conferido em 2026$/);
    expect(readings()).toHaveAccessibleName("O que as outras fontes dizem");
    expect(within(readings()).getAllByRole("term").map((term) => term.textContent)).toEqual(["Informe de governança · 29/07/2026", "Lista da B3 (ITAG) · 22/12/2026"]);
    expect(within(readings()).getAllByRole("definition").map((answer) => answer.textContent)).toEqual([
      "Sim: a oferta vai a todas as ações, pelo mesmo preço",
      "Está na lista: tem mais tag along do que a lei obriga; a lista não diz quanto",
    ]);
    // O único ícone de estado da coluna é o do alto.
    expect(readings().querySelector("svg")).toBeNull();
    expect(column.querySelectorAll(".seal-mark")).toHaveLength(1);
    expect(column.querySelector(".seal-criterion__body")?.lastElementChild).toHaveTextContent("10/11/2022 · Formulário de Referência de 2022, na CVM");
  });

  it("no conflito, o motivo no lugar do número e o estatuto embaixo da lista", async () => {
    await open("HOLD4");
    const column = criterion("tag_along");
    expect(column).toHaveTextContent("Sem dado");
    expect(column.querySelector(".seal-criterion__figure")).toHaveTextContent("O percentual de 2022 (80%) não combina com a resposta da empresa em 2026: “Sim” seria 100%.");
    expect(readings()).toHaveAccessibleName("O que cada fonte diz");
    const body = [...(column.querySelector(".seal-criterion__body")?.children ?? [])].map((child) => child.className);
    expect(body).toEqual(["seal-readings", "seal-criterion__note", "seal-criterion__limit", "seal-criterion__source"]);
    expect(column.querySelector(".seal-criterion__note")).toHaveTextContent("Vale o que está no estatuto da empresa, que o Prumo não lê.");
  });

  it("cada termo com a marca uma vez, e os três novos abrem no toque", async () => {
    const { user } = await open("HOLD4");
    const column = criterion("tag_along");
    const terms = [...column.querySelectorAll(".term")].map((term) => term.textContent);
    expect(terms).toEqual(["Tag along", "Formulário de Referência", "Informe de governança", "ITAG"]);
    for (const [term, what] of [
      ["Formulário de Referência", "os direitos de cada tipo de ação"],
      ["Informe de governança", "quais práticas de governança segue"],
      ["ITAG", "dão mais tag along do que a lei obriga"],
    ] as const) {
      await user.click(within(column).getByRole("button", { name: new RegExp(term) }));
      expect(await screen.findByText(new RegExp(what))).toBeInTheDocument();
    }
  });

  it("quem não depende do declarado fica como era: sem lista e sem termo novo", async () => {
    await open("DELT3");
    expect(readings()).toBeNull();
    expect(criterion("tag_along")).toHaveTextContent("Pelo menos 80%, o mínimo da lei para ação ON.");
    expect(criterion("tag_along").querySelectorAll(".term")).toHaveLength(1);
  });
});

describe("Selo Prumo na página do ativo: a nota de estabilidade", () => {
  const segment = () => criterion("segment");
  const button = (name: string | RegExp) => within(segment()).getByRole("button", { name });
  const level = () => section().querySelector(".seal-summary .seal-level");
  const before = (a: Element, b: Element) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;

  it("a calculada: a nota, de quem ela é, o que quer dizer e a conta em três passos", async () => {
    await open("FORT3");
    expect(segment()).toHaveTextContent("Atende");
    expect(segment().querySelector(".seal-criterion__figure")).toHaveTextContent(/^EstávelCalculada pelo PrumoQuer dizer: o negócio dá resultado em qualquer fase da economia\./);
    const why = within(segment()).getByRole("list", { name: "Por que Estável" });
    expect(why.tagName).toBe("OL");
    expect(within(why).getAllByRole("listitem")).toHaveLength(3);
    expect(why).toHaveTextContent("a operação deu prejuízo em 14,2% dos anos: mais da metade da média da bolsa (20,2%), sem passar dela.");
    expect(why).toHaveTextContent("Nenhum ano com prejuízo da operação em 16 anos.");
    expect(segment()).toHaveTextContent("Estável até 10,1%, Intermediário até 20,2%, Instável acima. O segmento está em 14,2%.");
    expect(segment()).toHaveTextContent("2010–2025 · balanços anuais da CVM e IBGE");
    expect(within(segment()).getByRole("link", { name: "Como a nota é calculada" })).toHaveAttribute("href", "#/ajustes/selo?secao=calculo");
    expect(within(segment()).getByRole("link", { name: "Comparar os segmentos" })).toHaveAttribute("href", "#/ajustes/selo?secao=comparar");
  });

  it("a ação abre em “só ela”, com a calculada tracejada; dar a sua muda o nível na mesma tela, e o Desfazer devolve", async () => {
    const { user } = await open("FORT3");
    expect(button("Só FORT3")).toHaveAttribute("aria-pressed", "true");
    expect(segment()).toHaveTextContent("Vale só para FORT3, no lugar da calculada.");
    expect(pill("FORT3", "Estável")).toHaveAttribute("aria-pressed", "false");
    expect(pill("FORT3", "Estável")).toHaveAccessibleDescription(/^Calculada para FORT3: Estável sim nas três/);
    expect(pill("FORT3", "Instável")).toHaveAccessibleDescription(/^não nas três/);
    await user.click(pill("FORT3", "Instável"));
    await waitFor(() => expect(level()).toHaveTextContent("Pede atenção"));
    expect(segment()).toHaveTextContent("Gravado · antes: calculada ·");
    // As duas à vista: a que vale, de quem ela é, e a que o Prumo calculou.
    expect(segment().querySelector(".seal-criterion__figure")).toHaveTextContent(/^InstávelSua nota, só para FORT3A calculada é Estável\./);
    expect(within(segment()).getByRole("list", { name: "Por que a calculada é Estável" })).toBeInTheDocument();
    expect(live()).toHaveTextContent("Gravado. O selo de FORT3 agora: Pede atenção.");
    expect(sealRequests.patches).toEqual([{ grades: [{ scope: "asset", key: "FORT3", grade: "unstable" }] }]);

    await user.click(button("Desfazer"));
    await waitFor(() => expect(live()).toHaveTextContent("Desfeito. O selo de FORT3 agora: Atende a tudo."));
    expect(segment()).toHaveTextContent("Calculada pelo Prumo");
  });

  it("dar a mesma nota da calculada: a pílula fica cheia, e a tela diz que a calculada também é", async () => {
    const { user } = await open("FORT3");
    await user.click(pill("FORT3", "Estável"));
    await waitFor(() => expect(pill("FORT3", "Estável")).toHaveAttribute("aria-pressed", "true"));
    expect(segment()).toHaveTextContent("A calculada também é Estável.");
    expect(sealRequests.patches).toEqual([{ grades: [{ scope: "asset", key: "FORT3", grade: "perennial" }] }]);
  });

  it("“Voltar à calculada” tira a nota, diz para onde voltou e deixa o foco na pílula tracejada", async () => {
    setSealGrade("asset", "FORT3", "unstable");
    const { user } = await open("FORT3");
    await user.click(button("Voltar à calculada (Estável)"));
    expect(sealRequests.patches).toEqual([{ grades: [{ scope: "asset", key: "FORT3", grade: null }] }]);
    await waitFor(() => expect(pill("FORT3", "Estável")).toHaveFocus());
    await waitFor(() => expect(live()).toHaveTextContent("Gravado. FORT3 voltou à nota calculada, Estável. O selo agora: Atende a tudo."));
    expect(within(segment()).queryByRole("button", { name: /^Voltar/ })).toBeNull();
  });

  it("com a nota do setor no caminho, voltar não promete a calculada", async () => {
    setSealGrade("sector", "Bens Industriais", "intermediate");
    setSealGrade("asset", "FORT3", "unstable");
    const { user } = await open("FORT3");
    await user.click(button("Voltar à do setor (Intermediário)"));
    await waitFor(() => expect(live()).toHaveTextContent("Gravado. FORT3 voltou à nota do setor, Intermediário."));
    expect(pill("FORT3", "Intermediário")).toHaveAccessibleDescription(/^Igual ao setor: Intermediário/);
  });

  it("a nota de setor da pessoa abre no setor; trocar para onde ela vale não grava", async () => {
    setSealGrade("sector", "Financeiro", "perennial");
    const { user } = await open("DELT3");
    expect(button("Setor")).toHaveAttribute("aria-pressed", "true");
    expect(segment()).toHaveTextContent("Sua nota, pelo setor Financeiro");
    expect(segment()).toHaveTextContent("Financeiro: vale para 63 ações do setor, no lugar das calculadas. O histórico de cada empresa deixa de contar.");
    await user.click(button("Só DELT3"));
    expect(sealRequests.patches).toEqual([]);
    expect(pill("DELT3", "Estável")).toHaveAttribute("aria-pressed", "false");
    await user.click(pill("DELT3", "Instável"));
    await waitFor(() => expect(segment()).toHaveTextContent("Sua nota, só para DELT3"));
    // O escopo escolhido fica onde estava depois de gravar.
    expect(button("Só DELT3")).toHaveAttribute("aria-pressed", "true");
  });

  it("no setor, embaixo das pílulas, o que cada segmento tem agora: ali não há uma calculada só", async () => {
    const { user } = await open("DELT3");
    await user.click(button("Setor"));
    expect(segment()).toHaveTextContent("Calculadas neste setor: 2 Estável · 3 Intermediário · 1 Instável");
    expect(picker("Financeiro").querySelector(".is-inherited")).toBeNull();
    await user.click(button("Segmento"));
    expect(pill("Bancos", "Estável")).toHaveAccessibleDescription(/^Calculada para o segmento: Estável/);
  });

  it("quando uma nota mais específica vence, a linha diz qual e a tira", async () => {
    setSealGrade("asset", "DELT3", "unstable");
    const { user } = await open("DELT3");
    // Sem escolha, abre onde está a nota da pessoa que vale.
    expect(button("Só DELT3")).toHaveAttribute("aria-pressed", "true");
    await user.click(button("Setor"));
    expect(segment()).toHaveTextContent("Vale agora: Instável, a nota só de DELT3.");
    await user.click(button("Tirar essa nota"));
    await waitFor(() => expect(sealRequests.patches).toEqual([{ grades: [{ scope: "asset", key: "DELT3", grade: null }] }]));
    await waitFor(() => expect(segment()).not.toHaveTextContent("Vale agora"));
  });

  it("falha ao gravar: a pílula volta e a frase diz o que continua valendo", async () => {
    failSeal({ save: true });
    const { user } = await open("FORT3");
    await user.click(pill("FORT3", "Instável"));
    await waitFor(() => expect(segment()).toHaveTextContent("Não deu para gravar. Continua valendo a calculada (Estável)."));
    expect(pill("FORT3", "Instável")).toHaveAttribute("aria-pressed", "false");
    failSeal({ save: false });
    await user.click(button("Tentar de novo"));
    await waitFor(() => expect(segment()).toHaveTextContent("Sua nota, só para FORT3"));
  });

  it("empresa que a B3 não classifica: sem conta e sem escolha de escopo, a nota é da pessoa", async () => {
    await open("SOLO3");
    expect(segment()).toHaveTextContent("Falta a sua nota");
    expect(segment()).toHaveTextContent("A B3 não põe esta empresa em nenhum segmento, e a conta parte do segmento. Vale só a sua nota.");
    expect(within(segment()).queryByRole("button", { name: "Setor" })).toBeNull();
    expect(segment()).toHaveTextContent("Vale só para SOLO3.");
    expect(picker("SOLO3").querySelector(".is-inherited")).toBeNull();
    // Sem conta ao lado, as perguntas vêm antes das pílulas.
    expect(before(within(segment()).getByRole("list", { name: GRADE_QUESTIONS_TITLE }), picker("SOLO3"))).toBe(true);
  });

  it("a conta que ainda não chegou não é tarefa da pessoa: sem “Falta a sua nota” e sem o botão do alto", async () => {
    setSealScenario("stability-not-read");
    await open("FORT3");
    expect(section()).toHaveTextContent("Falta o dado de estabilidade.");
    expect(segment()).toHaveTextContent("Sem dado");
    expect(segment()).not.toHaveTextContent("Falta a sua nota");
    expect(segment()).toHaveTextContent("Por que ainda não há nota calculada");
    expect(segment()).toHaveTextContent("Você pode dar a sua já: ela vale no lugar da calculada quando ela chegar.");
    expect(within(section()).queryByRole("button", { name: "Dar a nota de estabilidade" })).toBeNull();
    expect(picker("FORT3")).toBeInTheDocument();
  });

  it("o FII abre no segmento, com as perguntas no lugar da conta e “Tirar a nota” no lugar de voltar", async () => {
    const { user } = await open("KNRI11");
    expect(button("Segmento")).toHaveAttribute("aria-pressed", "true");
    expect(segment()).toHaveTextContent("Falta a sua nota");
    expect(segment()).toHaveTextContent("O FII não tem nota calculada: os dados públicos não bastam para uma. Vale só a sua.");
    expect(within(segment()).queryByRole("link", { name: "Como a nota é calculada" })).toBeNull();
    const questions = within(segment()).getByRole("list", { name: GRADE_QUESTIONS_TITLE });
    expect(within(questions).getAllByRole("listitem").map((item) => item.textContent)).toEqual(GRADE_QUESTIONS);
    expect(before(questions, picker("Multicategoria"))).toBe(true);
    await user.click(pill("Multicategoria", "Estável"));
    await waitFor(() => expect(segment()).toHaveTextContent("Sua nota, pelo segmento Multicategoria"));
    await user.click(button("Tirar a nota"));
    await waitFor(() => expect(sealRequests.patches.at(-1)).toEqual({ grades: [{ scope: "fund_segment", key: "Multicategoria", grade: null }] }));
    await waitFor(() => expect(segment()).toHaveTextContent("Falta a sua nota"));
  });

  it("um guia só, uma região viva só, e os nomes antigos em lugar nenhum (texto, rótulo ou descrição)", async () => {
    for (const symbol of ["FORT3", "KNRI11", "SOLO3"]) {
      const { unmount } = await open(symbol);
      expect(section().querySelectorAll(".grade-guide"), symbol).toHaveLength(1);
      expect(section().querySelectorAll("[aria-live]"), symbol).toHaveLength(1);
      expect(section().innerHTML, symbol).not.toMatch(/perene|nota de segmento/i);
      unmount();
    }
  });

  /*
   * O happy-dom não tem layout: aqui a tela é uma janela que anda sobre a página,
   * com as duas regras do navegador que o salto usa (`start` e `nearest`) e o que
   * as barras cobrem no celular (os `scroll-margin` de seal.css, conferidos em
   * sealLayout.test.ts). As perguntas começam em 1.000 px e as pílulas terminam
   * 400 px abaixo, a medida de 390 px de largura.
   */
  it.each([
    ["cabem juntas: o título das perguntas para logo abaixo da barra", 844, { guideTop: 80, pillsBottom: 480 }],
    ["não cabem: as pílulas vencem, inteiras acima da navegação", 520, { guideTop: 24, pillsBottom: 424 }],
  ])("“Dar a nota de estabilidade” põe o foco na primeira pílula; %s", async (_, height, expected) => {
    const COVERED = { top: 80, bottom: 96 };
    const GUIDE = { top: 1000, bottom: 1240 };
    const PILLS = { top: 1356, bottom: 1400 };
    let scrollY = 0;
    const asked: ScrollIntoViewOptions[] = [];
    vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(function scroll(this: Element, options) {
      if (typeof options !== "object") return;
      asked.push(options);
      const box = this.matches(".grade-guide") ? GUIDE : PILLS;
      const start = box.top - COVERED.top;
      const end = box.bottom + COVERED.bottom - height;
      if (options.block === "start" || scrollY > start) scrollY = start;
      else if (scrollY < end) scrollY = end;
    });
    const { user } = await open("KNRI11");
    await user.click(within(section()).getByRole("button", { name: "Dar a nota de estabilidade" }));
    expect({ guideTop: GUIDE.top - scrollY, pillsBottom: PILLS.bottom - scrollY }).toEqual(expected);
    // Salto seco: não há rolagem animada para quem pede menos movimento.
    expect(asked.map((options) => options.behavior)).toEqual(["instant", "instant"]);
    expect(pill("Multicategoria", "Estável")).toHaveFocus();
  });

  it("as notas não chegaram: o critério continua à vista e a linha tenta de novo", async () => {
    failSeal({ settings: true });
    const { user } = await open("FORT3");
    await waitFor(() => expect(criterion("segment")).toHaveTextContent("Não deu para carregar as suas notas."));
    // A resposta e a conta vêm do selo; as perguntas são texto fixo: nada disso depende dessa leitura.
    expect(criterion("segment")).toHaveTextContent("Calculada pelo Prumo");
    expect(within(criterion("segment")).getByRole("list", { name: "Por que Estável" })).toBeInTheDocument();
    expect(within(criterion("segment")).getByRole("list", { name: GRADE_QUESTIONS_TITLE })).toBeInTheDocument();
    failSeal({ settings: false });
    await user.click(within(criterion("segment")).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(picker("FORT3")).toBeInTheDocument());
  });
});

describe("Selo Prumo: onde ele mora", () => {
  it("página do ativo: o nível na faixa de números leva à seção; ?secao=selo chega nela com o foco", async () => {
    const { user } = renderApp("mercado/ativo/FORT3?secao=selo");
    await waitFor(() => expect(document.getElementById("selo-prumo")).toHaveFocus());
    const stats = document.querySelector("[data-stat='seal'], .stat-strip");
    await waitFor(() => expect(stats).toHaveTextContent("Atende a tudo"));
    (document.activeElement as HTMLElement).blur();
    await user.click(screen.getByRole("button", { name: "ver os critérios" }));
    expect(document.getElementById("selo-prumo")).toHaveFocus();
    // Um pedido só para a faixa, a seção e o que mais ler o mesmo selo.
    expect(sealRequests.one).toEqual(["FORT3"]);
  });

  it("falha na faixa: o traço tem o porquê ao lado", async () => {
    failSeal({ read: true });
    renderApp("mercado/ativo/FORT3");
    expect(await screen.findByText("não consegui ler agora")).toBeInTheDocument();
  });

  it("folha do ativo: a aba Selo abre pelo endereço e grava ali", async () => {
    const { user } = renderApp("carteira?ativo=KNRI11&aba=selo");
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("tab", { name: "Selo" })).toHaveAttribute("aria-selected", "true");
    const group = await within(dialog).findByRole("group", { name: "Nota de estabilidade: Multicategoria" });
    await user.click(within(group).getByRole("button", { name: "Estável" }));
    await waitFor(() => expect(dialog.querySelector(".seal-summary .seal-level")).toHaveTextContent("Atende a tudo"));
  });

  it("o ativo sem selo possível (renda fixa) não tem a aba", async () => {
    renderApp("carteira?ativo=BTC&aba=selo");
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByRole("tab", { name: "Selo" })).toBeNull();
  });
});
