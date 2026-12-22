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
const picker = (name: string) => within(section()).getByRole("group", { name: `Nota de segmento: ${name}` });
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
    expect(section()).toHaveTextContent("Falta a sua nota de segmento. Até aqui, 2 critérios atendem e 1 fica em atenção: dívida líquida/EBITDA.");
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
    expect(criterion("segment")).toHaveTextContent("Falta a sua nota");
    expect(criterion("segment")).toHaveTextContent("Utilidade Pública › Energia Elétrica");
  });

  it("a fonte fecha o critério, logo abaixo do limite; sem fonte, não sobra linha vazia", async () => {
    const seal = fakeSeal("KNRI11");
    const criteria = seal.criteria.map((c) => (c.criterion === "properties" ? { ...c, source: "fonte_nova", period: null } : c));
    server.use(http.get("/api/v1/seals/:symbol", () => HttpResponse.json({ ...seal, criteria })));
    await open("KNRI11");
    for (const code of ["vacancy", "leverage", "segment"]) {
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
    for (const [symbol, level] of [["FORT3", "Atende a tudo"], ["KNRI11", "Atende com ressalva"], ["ALFA4", "Pede atenção"], ["TIJO11", "Não atende"], ["HOLD4", "Incompleto"]] as const) {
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
    expect(section()).toHaveTextContent("Faltam a sua nota de segmento e os dados de");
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

describe("Selo Prumo na página do ativo: a nota de segmento", () => {
  it("abre no setor, diz quantas ações alcança, grava no toque e o nível muda na mesma tela", async () => {
    const { user } = await open("FORT3");
    expect(within(section()).getByRole("button", { name: "Setor" })).toHaveAttribute("aria-pressed", "true");
    expect(section()).toHaveTextContent(/Bens Industriais: vale para \d+ ações do setor\./);
    await user.click(pill("Bens Industriais", "Estável"));
    await waitFor(() => expect(section().querySelector(".seal-summary .seal-level")).toHaveTextContent("Atende a tudo"));
    expect(section()).toHaveTextContent("Gravado · antes: sem nota ·");
    expect(section()).toHaveTextContent("Sua nota, pelo setor Bens Industriais");
    expect(live()).toHaveTextContent("Gravado. O selo de FORT3 agora: Atende a tudo.");
    expect(sealRequests.patches).toEqual([{ grades: [{ scope: "sector", key: "Bens Industriais", grade: "perennial" }] }]);

    await user.click(within(section()).getByRole("button", { name: "Desfazer" }));
    await waitFor(() => expect(live()).toHaveTextContent("Desfeito. O selo de FORT3 agora: Incompleto."));
    expect(fakeSeal("FORT3").level).toBe("incomplete");
  });

  it("trocar para onde a nota vale não grava; o escopo mais específico herda a nota de cima", async () => {
    setSealGrade("sector", "Financeiro", "perennial");
    const { user } = await open("DELT3");
    await user.click(within(section()).getByRole("button", { name: "Só DELT3" }));
    expect(section()).toHaveTextContent("Vale só para DELT3.");
    expect(sealRequests.patches).toEqual([]);
    expect(pill("só DELT3", "Estável")).toHaveAttribute("aria-pressed", "false");
    expect(pill("só DELT3", "Estável")).toHaveAccessibleDescription("Igual ao setor: Estável sim nas três: a receita se mantém em qualquer fase da economia");
    await user.click(pill("só DELT3", "Instável"));
    await waitFor(() => expect(section()).toHaveTextContent("Sua nota, só para DELT3"));
    // O escopo escolhido fica onde estava depois de gravar.
    expect(within(section()).getByRole("button", { name: "Só DELT3" })).toHaveAttribute("aria-pressed", "true");
  });

  it("quando uma nota mais específica vence, a linha diz qual e a tira", async () => {
    setSealGrade("asset", "DELT3", "unstable");
    const { user } = await open("DELT3");
    // Sem escolha, abre onde está a nota que vale.
    expect(within(section()).getByRole("button", { name: "Só DELT3" })).toHaveAttribute("aria-pressed", "true");
    await user.click(within(section()).getByRole("button", { name: "Setor" }));
    expect(section()).toHaveTextContent("Vale agora: Instável, a nota só de DELT3.");
    await user.click(within(section()).getByRole("button", { name: "Tirar essa nota" }));
    await waitFor(() => expect(sealRequests.patches).toEqual([{ grades: [{ scope: "asset", key: "DELT3", grade: null }] }]));
    await waitFor(() => expect(section()).not.toHaveTextContent("Vale agora"));
  });

  it("empresa que a B3 não classifica: sem escolha de escopo, a nota é só dela", async () => {
    const seal = fakeSeal("FORT3");
    const criteria = seal.criteria.map((c) => (c.criterion === "segment" ? { ...c, sector: null, subsector: null, segment: null, segment_key: null } : c));
    server.use(http.get("/api/v1/seals/:symbol", () => HttpResponse.json({ ...seal, criteria })));
    await open("FORT3");
    expect(section()).toHaveTextContent("A B3 não classifica esta empresa. A nota vale só para FORT3.");
    expect(within(section()).queryByRole("button", { name: "Setor" })).toBeNull();
    expect(picker("só FORT3")).toBeInTheDocument();
  });

  it("as três perguntas vêm antes das pílulas, depois do caminho do segmento, e ficam depois de dar a nota", async () => {
    const { user } = await open("FORT3");
    const questions = within(criterion("segment")).getByRole("list", { name: GRADE_QUESTIONS_TITLE });
    expect(within(questions).getAllByRole("listitem").map((item) => item.textContent)).toEqual(GRADE_QUESTIONS);
    const before = (a: Element, b: Element) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
    expect(before(within(criterion("segment")).getByText(/Bens Industriais ›/), questions)).toBe(true);
    expect(before(questions, picker("Bens Industriais"))).toBe(true);
    // Só no segmento: os outros três são dado público.
    expect(section().querySelectorAll(".grade-guide")).toHaveLength(1);
    await user.click(pill("Bens Industriais", "Instável"));
    await waitFor(() => expect(section()).toHaveTextContent("Sua nota, pelo setor Bens Industriais"));
    expect(questions).toBeInTheDocument();
    // Uma região viva só na seção, e o nome antigo em lugar nenhum dela (texto, rótulo ou descrição).
    expect(section().querySelectorAll("[aria-live]")).toHaveLength(1);
    expect(section().innerHTML).not.toMatch(/perene/i);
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
  ])("“Dar a nota de segmento” põe o foco na primeira pílula; %s", async (_, height, expected) => {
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
    const { user } = await open("FORT3");
    await user.click(within(section()).getByRole("button", { name: "Dar a nota de segmento" }));
    expect({ guideTop: GUIDE.top - scrollY, pillsBottom: PILLS.bottom - scrollY }).toEqual(expected);
    // Salto seco: não há rolagem animada para quem pede menos movimento.
    expect(asked.map((options) => options.behavior)).toEqual(["instant", "instant"]);
    expect(pill("Bens Industriais", "Estável")).toHaveFocus();
  });

  it("as notas não chegaram: o critério continua à vista e a linha tenta de novo", async () => {
    failSeal({ settings: true });
    const { user } = await open("FORT3");
    await waitFor(() => expect(criterion("segment")).toHaveTextContent("Não consegui ler as suas notas agora."));
    // As perguntas são texto fixo: não dependem dessa leitura.
    expect(within(criterion("segment")).getByRole("list", { name: GRADE_QUESTIONS_TITLE })).toBeInTheDocument();
    failSeal({ settings: false });
    await user.click(within(criterion("segment")).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(picker("Bens Industriais")).toBeInTheDocument());
  });
});

describe("Selo Prumo: onde ele mora", () => {
  it("página do ativo: o nível na faixa de números leva à seção; ?secao=selo chega nela com o foco", async () => {
    const { user } = renderApp("mercado/ativo/FORT3?secao=selo");
    await waitFor(() => expect(document.getElementById("selo-prumo")).toHaveFocus());
    const stats = document.querySelector("[data-stat='seal'], .stat-strip");
    await waitFor(() => expect(stats).toHaveTextContent("Incompleto"));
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
    const group = await within(dialog).findByRole("group", { name: "Nota de segmento: Multicategoria" });
    await user.click(within(group).getByRole("button", { name: "Estável" }));
    await waitFor(() => expect(dialog.querySelector(".seal-summary .seal-level")).toHaveTextContent("Atende a tudo"));
  });

  it("o ativo sem selo possível (renda fixa) não tem a aba", async () => {
    renderApp("carteira?ativo=BTC&aba=selo");
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByRole("tab", { name: "Selo" })).toBeNull();
  });
});
