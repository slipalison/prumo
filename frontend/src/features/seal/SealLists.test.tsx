import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { followSymbols, marketWithoutSeal, savedScreens, screenRequests } from "../../test/marketHandlers";
import { renderApp } from "../../test/render";
import { gradeEverything, setSealGrade, setSealScenario } from "../../test/sealFake";
import { failSeal, sealRequests } from "../../test/sealHandlers";
import { getDb } from "../../test/server";

/*
 * O selo nas listas: Carteira, Seguidos, Comparar e Rastreador. Fica sob o nome
 * do ativo, num pedido só por tela, e nenhuma lista ordena por ele.
 */

const STORAGE_ID = "prumo.seal.notice-hidden";

const levelIn = (element: Element | null | undefined) => element?.querySelector(".seal-level");
/** As opções de "Ordenar por" e os cabeçalhos que ordenam. */
const sortNames = () => [
  ...[...document.querySelectorAll(".sort-bar option, .sort-bar button, [role='option']")].map((n) => n.textContent ?? ""),
  ...screen.getAllByRole("button", { name: /^Ordenar por/ }).map((b) => b.getAttribute("aria-label") ?? b.textContent ?? ""),
];

describe("Carteira", () => {
  const notice = () => screen.queryByRole("region", { name: "Notas de estabilidade que faltam" });
  const row = (symbol: string) => screen.getByRole("button", { name: new RegExp(symbol) });

  async function open(level = "Incompleto") {
    const rendered = renderApp("carteira");
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    await waitFor(() => expect(levelIn(row("KNRI11"))).toHaveTextContent(level));
    return rendered;
  }

  it("o selo sob o nome, só nas duas classes da B3, num pedido só com símbolos únicos", async () => {
    await open();
    expect(row("KNRI11")).toHaveAccessibleName(/Selo Prumo: Incompleto/);
    expect(levelIn(row("BTC"))).toBeNull();
    expect(sealRequests.many).toHaveLength(1);
    const [asked = []] = sealRequests.many;
    expect(new Set(asked).size).toBe(asked.length);
    expect(asked).toEqual(expect.arrayContaining(["ITSA4", "HGLG11", "KNRI11"]));
    expect(asked).not.toContain("BTC");
    // O cabeçalho apresenta o selo nas classes que o têm, e só nelas.
    const heads = [...document.querySelectorAll(".asset-list__head")].map((h) => h.textContent ?? "");
    expect(heads.filter((h) => h.includes("Selo"))).toHaveLength(2);
    expect(heads.some((h) => !h.includes("Selo"))).toBe(true);
    expect(sortNames().filter((name) => /selo/i.test(name))).toEqual([]);
  });

  it("o aviso diz o que falta e leva às notas; “Agora não” some de vez", async () => {
    const { user, unmount } = await open();
    expect(notice()).toHaveTextContent(/^Selo Prumo: faltam \d notas de estabilidade na sua carteira, em \d segmentos de FII\./);
    expect(within(notice() as HTMLElement).getByRole("link", { name: "Dar as notas" })).toHaveAttribute("href", "#/ajustes/selo?secao=fiis");
    await user.click(within(notice() as HTMLElement).getByRole("button", { name: "Agora não" }));
    expect(notice()).toBeNull();
    expect(window.localStorage.getItem(STORAGE_ID)).toBe("1");
    unmount();
    await open();
    expect(notice()).toBeNull();
  });

  it("falta uma nota só: o aviso diz qual, e o link está no singular", async () => {
    gradeEverything();
    setSealGrade("fund_segment", "Logística", null);
    await open("Com ressalva");
    expect(notice()).toHaveTextContent(/^Selo Prumo: falta 1 nota de estabilidade na sua carteira, a de Logística, nos FIIs\./);
    expect(within(notice() as HTMLElement).getByRole("link", { name: "Dar a nota" })).toHaveAttribute("href", "#/ajustes/selo?secao=fiis");
  });

  it("carteira só de ações nunca mostra o aviso, com a calculada pronta ou ainda não lida", async () => {
    getDb().assets = getDb().assets.filter((a) => a.asset_class !== "br_reits");
    const first = renderApp("carteira");
    await waitFor(() => expect(levelIn(row("ITSA4"))).toHaveTextContent("Incompleto"));
    expect(notice()).toBeNull();
    first.unmount();
    setSealScenario("stability-not-read");
    renderApp("carteira");
    await waitFor(() => expect(levelIn(row("ITSA4"))).toHaveTextContent("Incompleto"));
    expect(notice()).toBeNull();
  });

  it("sem nota faltando, não há aviso", async () => {
    gradeEverything();
    renderApp("carteira");
    await waitFor(() => expect(levelIn(row("KNRI11"))).toHaveTextContent("Com ressalva"));
    expect(row("KNRI11")).toHaveAccessibleName(/Selo Prumo: Atende Com ressalva/);
    expect(notice()).toBeNull();
  });

  it("carteira sem ativo da B3: nenhum pedido, nenhum aviso, nenhum cabeçalho", async () => {
    getDb().assets = getDb().assets.filter((a) => a.asset_class !== "br_stocks" && a.asset_class !== "br_reits");
    renderApp("carteira");
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    await waitFor(() => expect(row("BTC")).toBeInTheDocument());
    expect(sealRequests.many).toEqual([]);
    expect(notice()).toBeNull();
    expect(document.querySelector(".asset-list__label--seal")).toBeNull();
  });

  it("a leitura falha: uma frase para a lista inteira, o lugar guardado em cada linha, e a nova tentativa", async () => {
    failSeal({ read: true });
    const { user } = renderApp("carteira");
    const alert = await screen.findByText(/Não consegui ler o selo agora\./);
    expect(document.querySelectorAll(".seal-read-error")).toHaveLength(1);
    expect(levelIn(row("KNRI11"))).toHaveClass("is-empty");
    failSeal({ read: false });
    await user.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(levelIn(row("KNRI11"))).toHaveTextContent(/Incompleto/));
    expect(document.querySelector(".seal-read-error")).toBeNull();
  });
});

describe("Seguidos", () => {
  it("o selo diz o que falta e leva à seção do selo na página do ativo", async () => {
    followSymbols(["ALFA4", "BETA3", "FAKE11"]);
    renderApp("mercado/seguidos");
    const link = await screen.findByRole("link", { name: /^FAKE11: ver o Selo Prumo\. Selo Prumo: Incompleto · falta a estabilidade$/ });
    expect(link).toHaveAttribute("href", "#/mercado/ativo/FAKE11?secao=selo");
    // A ação já tem a calculada: nenhuma pede nota.
    expect(screen.getByRole("link", { name: /^ALFA4: ver o Selo Prumo\. Selo Prumo: Atende Com ressalva$/ })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /^BETA3: ver o Selo Prumo\. Selo Prumo: Não atende$/ })).toBeInTheDocument();
    expect(sealRequests.many).toHaveLength(1);
    expect(screen.getByRole("columnheader", { name: /Ativo/ })).toHaveTextContent("Ativo · Selo");
    expect(sortNames().filter((name) => /selo/i.test(name))).toEqual([]);
  });

  it("a leitura falha: a lista continua, com uma frase só", async () => {
    followSymbols(["ALFA4", "BETA3"]);
    failSeal({ read: true });
    const { user } = renderApp("mercado/seguidos");
    await screen.findByText(/Não consegui ler o selo agora\./);
    expect(screen.queryByRole("link", { name: /ver o Selo Prumo/ })).toBeNull();
    failSeal({ read: false });
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: /^ALFA4: ver o Selo Prumo/ })).toBeInTheDocument();
  });
});

describe("Comparar", () => {
  const panel = (name: string) => screen.findByRole("region", { name });
  const cells = (table: HTMLElement, row: RegExp) =>
    [...(within(table).getByRole("rowheader", { name: row }).closest("tr")?.querySelectorAll("td") ?? [])].map((td) => td.textContent);

  it("empresa e FII em blocos separados, com o limite no nome da linha e sem maior nem menor", async () => {
    setSealGrade("asset", "DELT3", "unstable");
    renderApp("mercado/comparar?ativos=ALFA4,DELT3,KNRI11");
    const seal = await panel("Selo Prumo lado a lado");
    const company = await within(seal).findByRole("region", { name: "Selo Prumo: Empresas" });
    expect(cells(within(seal).getByRole("region", { name: "Selo Prumo: Nível do selo" }), /^Nível/)).toEqual([
      "Atende com ressalva",
      "Pede atenção",
      "Incompletofalta a estabilidade",
    ]);
    expect(within(company).getByRole("rowheader", { name: /Dívida líquida\/EBITDA/ })).toHaveTextContent("atende até 2×; atenção até 3×");
    expect(cells(company, /Dívida líquida/)).toEqual(["Atenção2,40×", "Não se aplicabanco ou seguradora", "não é empresa"]);
    expect(cells(company, /^Estabilidade/)).toEqual(["AtendeEstável, calculada", "Não atendeInstável, sua (calculada: Estável)", "não é empresa"]);
    expect(within(company).queryByRole("link", { name: /^Dar a nota/ })).toBeNull();
    expect(within(company).getByRole("rowheader", { name: /^Estabilidade/ })).toHaveTextContent("estável atende; intermediário, atenção; instável, não atende");
    expect(seal.innerHTML).not.toMatch(/perene|nota de segmento/i);
    const funds = within(seal).getByRole("region", { name: "Selo Prumo: Fundos imobiliários" });
    expect(cells(funds, /^Estabilidade/)[2]).toBe("Falta a sua notaDar a nota de estabilidade de KNRI11");
    expect(within(funds).getByRole("link", { name: "Dar a nota de estabilidade de KNRI11" })).toHaveAttribute("href", "#/mercado/ativo/KNRI11?secao=selo");
    expect(cells(funds, /Vacância/)).toEqual(["não é fundo imobiliário", "não é fundo imobiliário", "Atende4,2%"]);
    expect(seal).not.toHaveTextContent(/\bmaior(?! dos)|\bmenor\b/);
    expect(sealRequests.many).toHaveLength(1);
  });

  it("a estabilidade que o Prumo ainda não leu é falta de dado: ninguém é chamado a dar a nota", async () => {
    setSealScenario("stability-not-read");
    renderApp("mercado/comparar?ativos=ALFA4,SOLO3");
    const seal = await panel("Selo Prumo lado a lado");
    const company = await within(seal).findByRole("region", { name: "Selo Prumo: Empresas" });
    expect(cells(company, /^Estabilidade/)).toEqual(["Sem dadoainda não lido", "Falta a sua notaDar a nota de estabilidade de SOLO3"]);
  });

  it("um ativo só: o título sem “lado a lado”; só o bloco do tipo dele", async () => {
    renderApp("mercado/comparar?ativos=KNRI11");
    const seal = await panel("Selo Prumo");
    await within(seal).findByRole("region", { name: "Selo Prumo: Fundos imobiliários" });
    expect(within(seal).queryByRole("region", { name: "Selo Prumo: Empresas" })).toBeNull();
  });

  it("sem selo em nenhum: a frase do motivo no lugar da tabela", async () => {
    renderApp("mercado/comparar?ativos=PAPL11");
    const seal = await panel("Selo Prumo");
    await waitFor(() => expect(seal).toHaveTextContent("PAPL11: O selo vale para FII de tijolo e híbrido."));
    expect(within(seal).queryByRole("table")).toBeNull();
  });

  it("com um sem selo entre os outros, o Nível diz o porquê", async () => {
    renderApp("mercado/comparar?ativos=KNRI11,PAPL11");
    const seal = await panel("Selo Prumo lado a lado");
    await waitFor(() => expect(within(seal).getAllByRole("table").length).toBeGreaterThan(0));
    expect(cells(within(seal).getByRole("region", { name: "Selo Prumo: Nível do selo" }), /^Nível/)[1]).toBe("Sem seloFII de papel");
  });

  it("a falha fica no painel do selo e tenta de novo", async () => {
    failSeal({ read: true });
    const { user } = renderApp("mercado/comparar?ativos=ALFA4");
    const seal = await panel("Selo Prumo");
    await within(seal).findByText(/Não consegui ler o selo agora\./);
    failSeal({ read: false });
    await user.click(within(seal).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(seal).findByRole("region", { name: "Selo Prumo: Empresas" })).toBeInTheDocument();
  });
});

describe("Rastreador", () => {
  const filter = () => screen.getByRole("group", { name: "Pelo Selo Prumo" });
  const chip = (name: RegExp) => within(filter()).getByRole("button", { name });
  const last = () => screenRequests.at(-1);
  const symbols = () => [...document.querySelectorAll(".market-table tbody .market-asset__symbol")].map((n) => n.textContent);
  const settled = (match: Record<string, unknown>) => waitFor(() => expect(last()).toMatchObject(match));

  async function open() {
    const rendered = renderApp("mercado/rastreador");
    await waitFor(() => expect(symbols().length).toBeGreaterThan(3));
    return rendered;
  }

  const link = () => within(filter()).queryByRole("link");

  it("ações: a nota é calculada, com o caminho para ver; os que a B3 não classifica são contados", async () => {
    await open();
    await waitFor(() => expect(filter()).toHaveTextContent("A nota de estabilidade é calculada; a sua, quando há, vale no lugar. 2 não têm segmento na B3 e dependem da sua nota. Ver as notas"));
    expect(link()).toHaveAttribute("href", "#/ajustes/selo?secao=comparar");
    expect(within(filter()).getAllByRole("button", { name: /papé(is|l)$|papel$/ })).toHaveLength(6);
  });

  it("ações com a conta ainda não lida: diz por que quase tudo está Incompleto, sem pedir nota", async () => {
    setSealScenario("stability-not-read");
    await open();
    await waitFor(() => expect(filter()).toHaveTextContent("A nota de estabilidade das ações ainda está em cálculo: sem ela, o selo só chega a Incompleto ou a Não atende."));
    expect(link()).toBeNull();
    expect(chip(/^Atende a tudo, 0 papéis$/)).toBeDisabled();
  });

  it("FIIs: a nota é da pessoa, com o caminho para dar; com todas dadas, só o que se conta", async () => {
    const first = await open();
    await first.user.click(screen.getByRole("button", { name: /^FIIs/ }));
    await waitFor(() => expect(filter()).toHaveTextContent("Sem a sua nota de estabilidade, o selo do FII só chega a Incompleto ou a Não atende."));
    expect(link()).toHaveAttribute("href", "#/ajustes/selo?secao=fiis");
    first.unmount();
    gradeEverything();
    const second = await open();
    await second.user.click(screen.getByRole("button", { name: /^FIIs/ }));
    await waitFor(() => expect(filter()).toHaveTextContent(/em todos os FIIs, antes dos outros filtros\.$/));
    expect(link()).toBeNull();
  });

  it("várias fichas ao mesmo tempo filtram; “Limpar os critérios” limpa", async () => {
    gradeEverything();
    const { user } = await open();
    expect(filter()).toHaveTextContent("Quantos papéis em todas as ações, antes dos outros filtros.");
    expect(last()).not.toHaveProperty("seals");
    await user.click(chip(/^Atende a tudo/));
    await settled({ seals: ["all_met"] });
    await waitFor(() => expect(symbols()).toContain("FORT3"));
    expect(symbols()).not.toContain("BETA3");
    await user.click(chip(/^Não atende/));
    await settled({ seals: ["all_met", "not_met"] });
    await waitFor(() => expect(symbols()).toEqual(expect.arrayContaining(["FORT3", "BETA3"])));
    expect(chip(/^Não atende/)).toHaveAttribute("aria-pressed", "true");
    // Voltar a um pedido já feito sai do cache: o que se confere é a tabela.
    await user.click(chip(/^Não atende/));
    await waitFor(() => expect(symbols()).not.toContain("BETA3"));
    await user.click(screen.getByRole("button", { name: "Limpar os critérios" }));
    await waitFor(() => expect(symbols()).toEqual(expect.arrayContaining(["ALFA4", "BETA3", "FORT3"])));
    expect(chip(/^Atende a tudo/)).toHaveAttribute("aria-pressed", "false");
  });

  it("o filtro guardado guarda e aplica o selo", async () => {
    gradeEverything();
    savedScreens([]);
    const { user } = await open();
    await user.click(chip(/^Atende a tudo/));
    await settled({ seals: ["all_met"] });
    await user.type(screen.getByRole("textbox", { name: /^Guardar os critérios de agora/ }), "Em dia");
    await user.click(screen.getByRole("button", { name: "Guardar" }));
    await waitFor(() => expect(savedScreens()[0]?.criteria).toMatchObject({ seals: ["all_met"] }));
    await user.click(screen.getByRole("button", { name: "Limpar os critérios" }));
    await waitFor(() => expect(symbols()).toContain("BETA3"));
    const saved = screen.getByRole("combobox", { name: "Filtros guardados" });
    await user.selectOptions(saved, await within(saved).findByRole("option", { name: /^Em dia/ }));
    await waitFor(() => expect(symbols()).not.toContain("BETA3"));
    expect(chip(/^Atende a tudo/)).toHaveAttribute("aria-pressed", "true");
  });

  it("sem resultado, a frase lembra do selo", async () => {
    gradeEverything();
    const { user } = await open();
    await user.click(chip(/^Atende a tudo/));
    await user.type(screen.getByRole("textbox", { name: "ROE mínimo (%)" }), "9000");
    expect(await screen.findByText(/^Nenhum papel passa nos critérios de agora\. Marque outro nível do selo, afrouxe uma faixa/)).toBeInTheDocument();
  });

  it("o selo não ordena: sem opção, sem seta, sem aria-sort, e o pedido nunca leva sort: seal", async () => {
    const { user } = await open();
    const head = screen.getByRole("columnheader", { name: /Ativo/ });
    expect(head).toHaveTextContent("Ativo · Selo");
    // Dois botões: "Ativo", que ordena e leva a seta, e "Selo", que só explica o que é.
    expect(within(head).getAllByRole("button").map((button) => button.textContent)).toEqual(["Ativo", "Selo"]);
    expect(head.querySelectorAll(".sort-head__arrow")).toHaveLength(1);
    expect(within(head).getByRole("button", { name: "Ativo" }).querySelector(".sort-head__arrow")).not.toBeNull();
    await user.click(within(head).getByRole("button", { name: "Ativo" }));
    await waitFor(() => expect(last()?.sort).toBe("symbol"));
    expect(sortNames().filter((name) => /selo/i.test(name))).toEqual([]);
    expect(screenRequests.map((r) => r.sort as string)).not.toContain("seal");
    expect(levelIn(document.querySelector(".market-table tbody th"))).not.toBeNull();
  });

  it("servidor de antes do selo: sem filtro e com o cabeçalho de antes", async () => {
    marketWithoutSeal(true);
    await open();
    expect(screen.queryByRole("group", { name: "Pelo Selo Prumo" })).toBeNull();
    expect(screen.getByRole("columnheader", { name: /Ativo/ })).not.toHaveTextContent("Selo");
    expect(levelIn(document.querySelector(".market-table"))).toBeNull();
  });
});
