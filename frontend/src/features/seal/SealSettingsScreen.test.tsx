import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { followSymbols, marketSuggestions, unfollowSymbols } from "../../test/marketHandlers";
import { renderApp } from "../../test/render";
import { fakeSeal, patchSeal, setSealGrade } from "../../test/sealFake";
import { failSeal, sealRequests } from "../../test/sealHandlers";
import { getDb, server } from "../../test/server";
import { GRADE_ANSWERS_TITLE, GRADE_KEY, GRADE_OPINION, GRADE_QUESTIONS, GRADE_QUESTIONS_TITLE } from "./sealText";

/*
 * Ajustes › Selo Prumo. A carteira do banco falso tem TAEE11 e ITSA4 (ações) e
 * cinco FIIs; os seguidos entram pelo teste. Números e papéis inventados.
 */

const picker = (name: string) => screen.getByRole("group", { name: `Nota de segmento: ${name}` });
const pill = (row: string, grade: string) => within(picker(row)).getByRole("button", { name: grade });
const lineOf = (row: string) => picker(row).parentElement?.querySelector(".seal-line") as HTMLElement;
const live = () => document.querySelector("[aria-live='polite'].sr-only");
const task = () => document.querySelector("#notas-de-segmento h2")?.textContent;
const rowNames = (panel: string) => {
  const region = screen.getByRole("region", { name: panel });
  return [...region.querySelectorAll(".grade-rows > .grade-row > .grade-row__main > .grade-row__name")].map((n) => n.textContent);
};
/** As linhas de setor e de segmento que dizem, em repouso, que falta a nota. */
const missingLines = () => [...document.querySelectorAll(".seal-settings__grades .seal-line")].filter((line) => line.textContent?.includes("Falta a sua nota"));
const field = (name: RegExp | string) => screen.getByRole<HTMLInputElement>("textbox", { name });
const DEBT_MET = "Dívida líquida/EBITDA, atende até, em vezes";
const DEBT_CAUTION = "Dívida líquida/EBITDA, atenção até, em vezes";

async function open(path = "ajustes/selo") {
  const rendered = renderApp(path);
  await screen.findByRole("region", { name: "Empresas, por setor" });
  await waitFor(() => expect(screen.getByRole("region", { name: "Como sai o nível" })).toBeInTheDocument());
  return rendered;
}

function leave(input: HTMLElement) {
  fireEvent.blur(input);
}

function type(input: HTMLInputElement, text: string) {
  fireEvent.change(input, { target: { value: text } });
}

beforeEach(() => {
  followSymbols(["FORT3", "ALFA4", "GAMA11", "TIJO11"]);
  getDb().assets = getDb().assets.filter((a) => a.symbol !== "TAEE11");
});

describe("Ajustes › Selo Prumo: as notas", () => {
  it("N setores e segmentos, N toques: o título diz quanto falta a cada um e, no fim, só a frase", async () => {
    const { user } = await open();
    const groups = screen.getAllByRole("heading", { level: 3, name: "Da sua carteira e dos seguidos" });
    expect(groups).toHaveLength(2);
    const rows = groups.flatMap((heading) => [...(heading.nextElementSibling?.querySelectorAll<HTMLElement>(".grade-picker") ?? [])]);
    expect(missingLines()).toHaveLength(rows.length);
    expect(task()).toMatch(new RegExp(`^Faltam ${rows.length} notas de segmento para os seus \\d+ ativos$`));
    for (const [i, row] of rows.entries()) {
      await user.click(within(row).getByRole("button", { name: "Estável" }));
      const left = rows.length - i - 1;
      const title = { 0: /^Os seus \d+ ativos têm nota de segmento$/, 1: /^Falta 1 nota de segmento para os seus/ }[left] ?? new RegExp(`^Faltam ${left} notas de segmento para os seus`);
      await waitFor(() => expect(task()).toMatch(title));
      expect(missingLines()).toHaveLength(left);
    }
    await waitFor(() => expect(sealRequests.patches).toHaveLength(rows.length));
    for (const symbol of ["FORT3", "ALFA4", "GAMA11", "TIJO11", "ITSA4", "KNRI11"]) {
      expect(fakeSeal(symbol).criteria.at(-1)?.state, symbol).toBe("met");
    }
    // Sem botão de salvar nem diálogo.
    expect(screen.queryByRole("button", { name: /salvar/i })).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("a linha que falta diz que falta; a que tem nota e a que não é da pessoa ficam vazias, e o Desfazer a traz de volta", async () => {
    setSealGrade("sector", "Bens Industriais", "perennial");
    setSealGrade("asset", "ITSA4", "unstable");
    const { user } = await open();
    expect(lineOf("Utilidade Pública")).toHaveTextContent(/^Falta a sua nota$/);
    expect(lineOf("Bens Industriais")).toHaveTextContent(/^$/);
    expect(lineOf("Saúde")).toHaveTextContent(/^$/);
    // ITSA4 tem nota só dele: o setor não falta, e a linha diz por quê.
    expect(lineOf("Financeiro")).toHaveTextContent(/^$/);
    expect(screen.getByText(/seus: ITSA4 \(nota própria\)/)).toBeInTheDocument();
    await user.click(pill("Utilidade Pública", "Estável"));
    await within(lineOf("Utilidade Pública")).findByText(/Gravado/);
    expect(lineOf("Utilidade Pública")).not.toHaveTextContent("Falta a sua nota");
    await user.click(within(lineOf("Utilidade Pública")).getByRole("button", { name: "Desfazer" }));
    await waitFor(() => expect(lineOf("Utilidade Pública")).toHaveTextContent("Desfeito.Falta a sua nota"));
  });

  it("os da pessoa vêm primeiro, com os códigos na linha, e a ordem fica congelada", async () => {
    const { user } = await open();
    const before = rowNames("Empresas, por setor");
    expect(before.slice(0, 3)).toEqual(["Bens Industriais", "Financeiro", "Utilidade Pública"]);
    expect(screen.getByText(/seus: ALFA4, GAMA11/)).toBeInTheDocument();
    await user.click(pill("Bens Industriais", "Instável"));
    await within(lineOf("Bens Industriais")).findByText(/Gravado/);
    expect(rowNames("Empresas, por setor")).toEqual(before);
    // O FII que não declara o segmento é da pessoa (TRXF11): a linha dele fecha o primeiro grupo.
    const [mine] = [...screen.getByRole("region", { name: "FIIs, por segmento" }).querySelectorAll(".grade-rows")];
    expect(mine?.lastElementChild?.querySelector(".grade-row__name")).toHaveTextContent("Sem segmento declarado");
  });

  it("grava no toque, com o valor de antes, o Desfazer na linha e o anúncio uma vez", async () => {
    const { user } = await open();
    await user.click(pill("Financeiro", "Estável"));
    expect(pill("Financeiro", "Estável")).toHaveAttribute("aria-pressed", "true");
    await within(lineOf("Financeiro")).findByText(/Gravado · antes: sem nota/);
    await waitFor(() => expect(live()).toHaveTextContent(/^Gravado\. Faltam \d notas de segmento para os seus \d+ ativos\.$/));
    expect(sealRequests.patches).toEqual([{ grades: [{ scope: "sector", key: "Financeiro", grade: "perennial" }] }]);

    await user.click(within(lineOf("Financeiro")).getByRole("button", { name: "Desfazer" }));
    await within(lineOf("Financeiro")).findByText("Desfeito.");
    expect(pill("Financeiro", "Estável")).toHaveAttribute("aria-pressed", "false");
    // O botão sumiu com o toque: o foco fica na linha, não no começo da página.
    expect(lineOf("Financeiro")).toHaveFocus();
    expect(sealRequests.patches.at(-1)).toEqual({ grades: [{ scope: "sector", key: "Financeiro", grade: null }] });
    await waitFor(() => expect(live()).toHaveTextContent(/^Desfeito\./));
  });

  it("tocar na nota marcada a tira", async () => {
    setSealGrade("sector", "Financeiro", "intermediate");
    const { user } = await open();
    await user.click(pill("Financeiro", "Intermediário"));
    await within(lineOf("Financeiro")).findByText(/antes: Intermediário/);
    expect(sealRequests.patches.at(-1)).toEqual({ grades: [{ scope: "sector", key: "Financeiro", grade: null }] });
  });

  it("toques rápidos em linhas diferentes gravam todos, sem um desfazer o outro", async () => {
    await open();
    act(() => {
      fireEvent.click(pill("Bens Industriais", "Estável"));
      fireEvent.click(pill("Financeiro", "Instável"));
      fireEvent.click(pill("Utilidade Pública", "Intermediário"));
      fireEvent.click(pill("Lajes Corporativas", "Estável"));
    });
    await waitFor(() => expect(sealRequests.patches).toHaveLength(4));
    for (const row of ["Bens Industriais", "Financeiro", "Utilidade Pública", "Lajes Corporativas"]) await within(lineOf(row)).findByText(/Gravado/);
    expect(pill("Bens Industriais", "Estável")).toHaveAttribute("aria-pressed", "true");
    expect(pill("Financeiro", "Instável")).toHaveAttribute("aria-pressed", "true");
    expect(pill("Utilidade Pública", "Intermediário")).toHaveAttribute("aria-pressed", "true");
    expect(pill("Lajes Corporativas", "Estável")).toHaveAttribute("aria-pressed", "true");
  });

  it("na falha o controle volta e a linha oferece tentar de novo", async () => {
    failSeal({ save: true });
    const { user } = await open();
    await user.click(pill("Financeiro", "Estável"));
    await within(lineOf("Financeiro")).findByText("Não consegui gravar agora.");
    expect(pill("Financeiro", "Estável")).toHaveAttribute("aria-pressed", "false");
    await waitFor(() => expect(live()).toHaveTextContent("Não consegui gravar agora."));
    failSeal({ save: false });
    await user.click(within(lineOf("Financeiro")).getByRole("button", { name: "Tentar de novo" }));
    await within(lineOf("Financeiro")).findByText(/Gravado/);
    expect(pill("Financeiro", "Estável")).toHaveAttribute("aria-pressed", "true");
  });

  it("a gravação que demora diz “Gravando…”", async () => {
    let release = () => undefined as void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.patch("/api/v1/seal/settings", async () => {
        await gate;
        return undefined;
      }),
    );
    await open();
    fireEvent.click(pill("Financeiro", "Estável"));
    // A linha para de dizer que falta no próprio toque; o "Gravando…" só vem se demorar.
    await waitFor(() => expect(lineOf("Financeiro")).toHaveTextContent(/^$/));
    await within(lineOf("Financeiro")).findByText("Gravando…");
    release();
    await within(lineOf("Financeiro")).findByText(/Gravado/);
  });

  it("os segmentos do setor abrem a pedido, herdam a nota dele e podem ter a própria", async () => {
    setSealGrade("sector", "Financeiro", "perennial");
    const { user } = await open();
    const toggle = screen.getByRole("button", { name: /Dar nota por segmento de Financeiro$/ });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("group", { name: "Nota de segmento: Bancos" })).toBeNull();
    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    expect(document.getElementById(toggle.getAttribute("aria-controls") ?? "")).toContainElement(picker("Bancos"));
    // A herdada é anunciada como herdada e não conta como marcada.
    expect(pill("Bancos", "Estável")).toHaveAttribute("aria-pressed", "false");
    expect(pill("Bancos", "Estável")).toHaveAccessibleDescription("Igual ao setor: Estável sim nas três: a receita se mantém em qualquer fase da economia");
    await user.click(pill("Bancos", "Instável"));
    await within(lineOf("Bancos")).findByText(/Gravado · antes: sem nota/);
    expect(screen.getByText(/1 segmento com nota própria/)).toBeInTheDocument();
    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "false");
  });

  it("“Usar a do setor” tira a nota própria do segmento", async () => {
    setSealGrade("segment", "Financeiro|Intermediários Financeiros|Bancos", "unstable");
    const { user } = await open();
    await user.click(screen.getByRole("button", { name: /Dar nota por segmento de Financeiro$/ }));
    await user.click(within(lineOf("Bancos")).getByRole("button", { name: "Usar a do setor" }));
    await within(lineOf("Bancos")).findByText(/antes: Instável/);
    expect(sealRequests.patches.at(-1)?.grades).toEqual([{ scope: "segment", key: "Financeiro|Intermediários Financeiros|Bancos", grade: null }]);
  });

  it("um ativo só: a busca abre a linha, a nota vale no lugar das outras, e a linha fica depois de tirar", async () => {
    setSealGrade("asset", "ALFA4", "unstable");
    setSealGrade("sector", "Bens Industriais", "perennial");
    const { user } = await open();
    const list = screen.getByRole("list", { name: "Notas só para um ativo" });
    const known = within(list).getByRole("group", { name: "Nota de segmento: só ALFA4" });
    // Aqui não há segmentos para abrir: a linha não guarda a coluna do botão deles.
    expect(known.closest(".grade-row__main")).toHaveClass("grade-row__main--single");
    server.use(http.get("/api/v1/symbols", () => HttpResponse.json(marketSuggestions("FORT"))));
    await user.type(screen.getByRole("combobox", { name: "Ativo da B3" }), "FORT");
    await user.click(await within(await screen.findByRole("listbox", { name: "Sugestões" })).findByRole("option", { name: /FORT3/ }));
    const row = await within(list).findByRole("group", { name: "Nota de segmento: só FORT3" });
    expect(row.closest("li")).toHaveTextContent("hoje: Estável, pelo setor");
    await user.click(within(row).getByRole("button", { name: "Instável" }));
    await within(row.parentElement as HTMLElement).findByText(/Gravado/);
    await user.click(within(row).getByRole("button", { name: "Instável" }));
    await within(row.parentElement as HTMLElement).findByText(/antes: Instável/);
    expect(within(list).getByRole("group", { name: "Nota de segmento: só FORT3" })).toBeInTheDocument();
  });
});

describe("Ajustes › Selo Prumo: a ajuda para dar a nota", () => {
  it("as perguntas e o que cada nota quer dizer ficam escritos no painel do topo, antes das listas", async () => {
    await open();
    const top = document.getElementById("notas-de-segmento") as HTMLElement;
    expect(within(top).getAllByRole("heading", { level: 3 }).map((title) => title.textContent)).toEqual([GRADE_QUESTIONS_TITLE, GRADE_ANSWERS_TITLE]);
    expect([...top.querySelectorAll(".grade-guide li")].map((item) => item.textContent)).toEqual(GRADE_QUESTIONS);
    expect([...top.querySelectorAll("dt")].map((name) => name.textContent)).toEqual(["Estável", "Intermediário", "Instável"]);
    expect(within(top).getByText(GRADE_OPINION)).toBeInTheDocument();
    // Só orientam: nada ali se toca nem se marca.
    expect(top.querySelectorAll("button, input, a")).toHaveLength(0);
    expect(pill("Saúde", "Intermediário")).toHaveAccessibleDescription("sim em uma ou duas: a receita varia com a economia");
  });

  it("perto de cada lista, o ⓘ traz as mesmas perguntas", async () => {
    const { user } = await open();
    const tips = screen.getAllByRole("button", { name: GRADE_QUESTIONS_TITLE });
    expect(tips.map((tip) => tip.closest("section")?.querySelector("h2")?.textContent)).toEqual(["Empresas, por setor", "FIIs, por segmento", "Nota só para um ativo"]);
    const [first] = tips;
    if (!first) throw new Error("nenhum ⓘ");
    await user.click(first);
    const bubble = document.getElementById(first.getAttribute("aria-controls") ?? "");
    for (const [i, question] of GRADE_QUESTIONS.entries()) expect(bubble).toHaveTextContent(`${i + 1} ${question}`);
    expect(bubble).toHaveTextContent(GRADE_KEY);
  });

  it("o nome antigo da nota não aparece na página, nem em rótulo ou descrição, com um setor aberto", async () => {
    setSealGrade("sector", "Financeiro", "perennial");
    await open(`ajustes/selo?setor=${encodeURIComponent("Financeiro")}`);
    expect(lineOf("Bancos")).toHaveTextContent("Igual ao setor: Estável");
    expect(document.querySelector("main")?.innerHTML).not.toMatch(/perene/i);
  });
});

describe("Ajustes › Selo Prumo: os limites", () => {
  it("o padrão está sempre escrito; “Voltar ao padrão” só aparece quando o limite mudou", async () => {
    const { user } = await open();
    expect(screen.getByText("Padrão: 2× e 3×")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Voltar ao padrão" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Voltar todos os limites ao padrão" })).toBeNull();
    type(field(DEBT_MET), "1,5");
    leave(field(DEBT_MET));
    await waitFor(() => expect(sealRequests.patches).toEqual([{ limits: { debt_met_max: 1.5 } }]));
    await screen.findByText(/Gravado · antes: 2× e 3×/);
    await user.click(await screen.findByRole("button", { name: "Voltar ao padrão" }));
    await waitFor(() => expect(sealRequests.patches.at(-1)).toEqual({ limits: { debt_met_max: null } }));
    await waitFor(() => expect(field(DEBT_MET)).toHaveValue("2"));
    expect(screen.queryByRole("button", { name: "Voltar ao padrão" })).toBeNull();
  });

  it("par invertido não grava, diz qual falta ajustar, e os dois vão num pedido só", async () => {
    await open();
    type(field(DEBT_MET), "4");
    leave(field(DEBT_MET));
    expect(await screen.findByRole("alert")).toHaveTextContent("Falta ajustar a Atenção: ela precisa ser 4× ou mais. Só grava quando os dois combinam.");
    expect(field(DEBT_MET)).toHaveAttribute("aria-invalid", "true");
    expect(field(DEBT_MET)).toHaveAccessibleDescription(/Falta ajustar a Atenção/);
    expect(sealRequests.patches).toEqual([]);
    type(field(DEBT_CAUTION), "5");
    fireEvent.keyDown(field(DEBT_CAUTION), { key: "Enter" });
    await waitFor(() => expect(sealRequests.patches).toEqual([{ limits: { debt_met_max: 4, debt_caution_max: 5 } }]));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(field(DEBT_MET)).toHaveValue("4");
  });

  it("fora da faixa diz o que cabe, sem gravar; sair sem mudar também não grava", async () => {
    await open();
    leave(field(DEBT_MET));
    type(field(DEBT_MET), "abc");
    leave(field(DEBT_MET));
    expect(await screen.findByRole("alert")).toHaveTextContent("Digite um número, ou volte ao padrão.");
    type(field(DEBT_MET), "2");
    leave(field(DEBT_MET));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(sealRequests.patches).toEqual([]);
  });

  it("limites iguais: a linha de atenção diz que não é usada", async () => {
    patchSeal({ limits: { debt_met_max: 3 } });
    await open();
    expect(screen.getByText("não usada: os dois limites são iguais")).toBeInTheDocument();
  });

  it("o Desfazer volta ao limite de antes, e “todos” volta tudo de uma vez", async () => {
    patchSeal({ limits: { debt_met_max: 1, vacancy_met_max: 3 } });
    const { user } = await open();
    await user.click(screen.getByRole("button", { name: "Voltar todos os limites ao padrão" }));
    await screen.findByText(/Gravado · antes: 2 limites seus/);
    expect(sealRequests.patches.at(-1)).toEqual({ limits: { debt_met_max: null, vacancy_met_max: null } });
    await user.click(within(document.querySelector(".seal-settings__all") as HTMLElement).getByRole("button", { name: "Desfazer" }));
    await waitFor(() => expect(sealRequests.patches.at(-1)).toEqual({ limits: { debt_met_max: 1, vacancy_met_max: 3 } }));
    await waitFor(() => expect(field(DEBT_MET)).toHaveValue("1"));
  });

  it("a recusa do servidor pelo valor mostra a mensagem dele, sem tentar de novo", async () => {
    server.use(http.patch("/api/v1/seal/settings", () => HttpResponse.json({ code: "validation_failed", title: "", detail: "Os limites se inverteram.", status: 422 }, { status: 422 })));
    await open();
    type(field(DEBT_MET), "1");
    leave(field(DEBT_MET));
    const block = field(DEBT_MET).closest(".limit-block") as HTMLElement;
    await within(block).findByText("Os limites se inverteram.");
    expect(within(block).queryByRole("button", { name: "Tentar de novo" })).toBeNull();
    await waitFor(() => expect(field(DEBT_MET)).toHaveValue("2"));
  });
});

describe("Ajustes › Selo Prumo: chegar e falhar", () => {
  it("?secao=notas e ?secao=limites põem o foco na seção; ?setor= abre o setor com o foco na primeira pílula", async () => {
    const first = await open("ajustes/selo?secao=limites");
    await waitFor(() => expect(document.getElementById("limites-do-selo")).toHaveFocus());
    first.unmount();
    const second = await open("ajustes/selo?secao=notas");
    await waitFor(() => expect(document.getElementById("notas-de-segmento")).toHaveFocus());
    second.unmount();
    await open(`ajustes/selo?setor=${encodeURIComponent("Saúde")}`);
    await waitFor(() => expect(pill("Saúde", "Estável")).toHaveFocus());
    expect(screen.getByRole("button", { name: /Dar nota por segmento de Saúde$/ })).toHaveAttribute("aria-expanded", "true");
  });

  it("setor que não existe no endereço não quebra nem abre nada", async () => {
    await open("ajustes/selo?setor=Extinto");
    expect(document.querySelectorAll("[aria-expanded='true'].grade-row__toggle")).toHaveLength(0);
  });

  it("sem ativo da B3: um grupo só, e o topo diz quantas notas cobrem a B3", async () => {
    unfollowSymbols(["FORT3", "ALFA4", "GAMA11", "TIJO11"]);
    getDb().assets = getDb().assets.filter((a) => a.asset_class !== "br_stocks" && a.asset_class !== "br_reits");
    await open();
    expect(task()).toBe("Dê a nota de cada setor e de cada segmento");
    expect(screen.queryByRole("heading", { name: "Da sua carteira e dos seguidos" })).toBeNull();
    expect(screen.getByText(/notas cobrem a B3 inteira/)).toBeInTheDocument();
    // Sem símbolo nenhum, nenhum pedido.
    expect(sealRequests.many).toEqual([]);
  });

  it("a leitura dos ativos falha: a página segue, com um grupo só e o nome dele", async () => {
    failSeal({ read: true });
    await open();
    expect(screen.getByRole("heading", { level: 3, name: "Todos os setores" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: "Todos os segmentos" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Os outros setores" })).toBeNull();
  });

  it("a leitura dos ajustes falha: o porquê e a nova tentativa", async () => {
    failSeal({ settings: true });
    const { user } = renderApp("ajustes/selo");
    const panel = await screen.findByRole("region", { name: "Não consegui ler os seus ajustes do selo agora" });
    failSeal({ settings: false });
    await user.click(within(panel).getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("region", { name: "Como sai o nível" })).toBeInTheDocument();
  });

  it("um pedido de selos por tela, com símbolos únicos, inclusive os que só têm nota própria", async () => {
    setSealGrade("asset", "BETA3", "unstable");
    followSymbols(["ITSA4", "FORT3"]);
    await open();
    expect(sealRequests.many).toHaveLength(1);
    const [asked = []] = sealRequests.many;
    expect(new Set(asked).size).toBe(asked.length);
    expect(asked).toEqual(expect.arrayContaining(["BETA3", "FORT3", "ITSA4", "KNRI11"]));
    // BETA3 não é da pessoa: o setor dele não sobe.
    expect(rowNames("Empresas, por setor")[0]).toBe("Bens Industriais");
    expect(screen.queryByText(/seus: .*BETA3/)).toBeNull();
  });
});
