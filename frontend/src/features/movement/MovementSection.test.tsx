import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NEWS_SLOW_POLL_MS, newsPoll, SEARCH_POLL_LIMIT, SEARCH_POLL_MS } from "../../api/movement";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { failMovement, MOVEMENT_SCENARIOS, movementRequests, setMovementScenario } from "../../test/movementHandlers";
import { daysOf, LAST_SESSION } from "../../test/movementFake";
import { fakeMovementNews } from "../../test/movementNewsFake";
import { offendingMovement } from "../../test/movementWords";
import { renderApp, renderWithProviders } from "../../test/render";
import { MovementPeriods } from "./MovementPeriods";
import { MovementSection } from "./MovementSection";

const section = () => screen.getByRole("region", { name: "Movimento do preço" });
const steps = () => [...section().querySelectorAll<HTMLElement>(".movement-why__step, .movement-why li")];
const picker = () => within(section()).getByRole<HTMLSelectElement>("combobox", { name: "Pregão" });
const spoken = () => within(section()).getAllByRole("status").map((node) => node.textContent);
const SYMBOLS = ["FORT3", "DELT3", "GAMA11", "FAKE11", "BETA3", "CURT3", "ALFA4", "HOLD4", "AERF3", "SOLO3", "NOVA3", "TIJO11", "RECU3", "PAPL11", "BOVX11", "QBTC11"];

async function open(symbol: string) {
  const rendered = renderWithProviders(<MovementSection symbol={symbol} />);
  await waitFor(() => expect(section().querySelector(".movement-section__loading")).toBeNull());
  return rendered;
}

/** Tudo o que se lê e o que só o leitor de tela ouve. */
function texts(): string[] {
  const labels = [...section().querySelectorAll("[aria-label],[title]")].flatMap((node) => [node.getAttribute("aria-label") ?? "", node.getAttribute("title") ?? ""]);
  return [section().textContent ?? "", ...labels];
}

beforeEach(() => {
  window.localStorage.clear();
  window.location.hash = "";
});
afterEach(() => {
  vi.restoreAllMocks();
  window.localStorage.clear();
});

describe("Movimento do preço: a leitura e o porquê", () => {
  it("a frase, o nome da leitura, o limite e as cinco linhas", async () => {
    await open("BETA3");
    expect(within(section()).getByRole("heading", { name: "BETA3 caiu 8,40% na terça, 22/12, com 14 negócios." })).toBeInTheDocument();
    expect(section()).toHaveTextContent("Preço frágil");
    expect(section()).toHaveTextContent(/não diz se o preço volta/i);
    expect(steps()).toHaveLength(5);
    const questions = ["Mexeu mais do que costuma?", "O preço médio do dia foi junto?", "Saiu de quantos negócios?", "Quanto volume?", "Quanto das ações emitidas?"];
    questions.forEach((question, index) => expect(steps()[index]).toHaveTextContent(question));
  });

  it("sem leitura não há porquê, origem nem período: só o motivo e os 60 pregões", async () => {
    await open("NOVA3");
    expect(section()).toHaveTextContent("NOVA3 tem 12.");
    expect(steps()).toHaveLength(0);
    expect(section()).not.toHaveTextContent("De onde veio");
  });

  it("ETF e cripto: diz que fica de fora, sem pedir o que não existe", async () => {
    await open("QBTC11");
    expect(section()).not.toHaveTextContent("Pregão");
    expect(section().querySelector(".movement-section__out")).not.toBeNull();
  });

  it("tipo sem leitura e primeira leitura por fazer não pedem notícias", async () => {
    for (const symbol of ["BOVX11", "QBTC11"]) {
      const { unmount } = await open(symbol);
      unmount();
    }
    setMovementScenario("primeiro-uso");
    await open("FORT3");
    expect(movementRequests.asset).toEqual(["BOVX11", "QBTC11", "FORT3"]);
    expect(movementRequests.news).toEqual([]);
  });

  it("falhou: diz e tenta de novo", async () => {
    failMovement({ asset: true });
    const { user } = renderWithProviders(<MovementSection symbol="BETA3" />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Não consegui ler o movimento de BETA3 agora.");
    failMovement({ asset: false });
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(section()).toHaveTextContent("BETA3 caiu 8,40%"));
  });
});

describe("Movimento do preço: trocar de pregão", () => {
  it("pela seta, a frase troca, o leitor ouve e o foco fica", async () => {
    const { user } = await open("BETA3");
    const back = within(section()).getByRole("button", { name: "Ver o pregão de 21/12" });
    await user.click(back);
    await waitFor(() => expect(picker()).toHaveValue("2026-12-21"));
    expect(spoken().some((text) => /^Pregão de 21\/12\/2026: /.test(text ?? ""))).toBe(true);
    expect(section()).toHaveTextContent("Pregão escolhido");
    expect(section().querySelector(".session-picker__step")).toHaveFocus();
    await user.click(within(section()).getByRole("button", { name: "Voltar ao último pregão" }));
    await waitFor(() => expect(picker()).toHaveValue("2026-12-22"));
  });

  it("o endereço escolhe o pregão, e um link novo vence a escolha", async () => {
    window.location.hash = "#/mercado/ativo/BETA3?secao=movimento&pregao=2026-12-18";
    await open("BETA3");
    expect(picker()).toHaveValue("2026-12-18");
    act(() => {
      window.location.hash = "#/mercado/ativo/BETA3?secao=movimento&pregao=2026-12-16";
      window.dispatchEvent(new Event("hashchange"));
    });
    await waitFor(() => expect(picker()).toHaveValue("2026-12-16"));
  });

  it("tocar no desenho escolhe o pregão, apontar só lê, arrastar não faz nada", async () => {
    await open("BETA3");
    const plot = section().querySelector(".timeline__plot");
    const readout = () => section().querySelector(".timeline__readout")?.textContent ?? "";
    if (!plot) throw new Error("O desenho dos 60 pregões não montou");
    expect(readout()).toMatch(/^ter\., 22\/12 · Preço frágil · −8,40% · 14 negócios/);
    fireEvent.pointerMove(plot, { clientX: 50, clientY: 10 });
    expect(readout()).not.toMatch(/22\/12/);
    expect(picker()).toHaveValue("2026-12-22");
    fireEvent.pointerLeave(plot);
    expect(readout()).toMatch(/22\/12/);
    fireEvent.pointerDown(plot, { clientX: 50, clientY: 10 });
    fireEvent.pointerUp(plot, { clientX: 50, clientY: 90 });
    expect(picker()).toHaveValue("2026-12-22");
    fireEvent.pointerDown(plot, { clientX: 50, clientY: 10 });
    fireEvent.pointerUp(plot, { clientX: 52, clientY: 12 });
    const first = picker().options[picker().options.length - 1]?.value;
    await waitFor(() => expect(picker()).toHaveValue(first));
  });

  it("os dias fora do comum e a tabela escolhem o mesmo pregão", async () => {
    const { user } = await open("FORT3");
    const days = within(section()).getByRole("group", { name: "Dias fora do comum" });
    const buttons = within(days).getAllByRole("button");
    expect(buttons[0]).toHaveAttribute("aria-pressed", "true");
    const other = buttons[1];
    if (!other) throw new Error("FORT3 precisa de dois dias fora do comum");
    await user.click(other);
    await waitFor(() => expect(picker()).not.toHaveValue("2026-12-22"));
    const chosen = picker().value;
    await user.click(within(section()).getByRole("button", { name: "Tabela" }));
    const table = await within(section()).findByRole("table", { name: /^Os 60 pregões de FORT3/ });
    expect(within(table).getAllByRole("row")).toHaveLength(61);
    expect(within(table).getAllByRole("button", { pressed: true })).toHaveLength(1);
    await user.click(within(table).getByRole("button", { name: /^Fechamento/ }));
    await user.click(within(table).getAllByRole("button", { pressed: false })[0] ?? table);
    await waitFor(() => expect(picker()).not.toHaveValue(chosen));
  });

  it("cada pregão pede as notícias dele", async () => {
    const { user } = await open("BETA3");
    await waitFor(() => expect(movementRequests.news.some((url) => url.includes("session=2026-12-22"))).toBe(true));
    await user.selectOptions(picker(), "2026-12-17");
    await waitFor(() => expect(movementRequests.news.some((url) => url.includes("session=2026-12-17"))).toBe(true));
  });
});

describe("Movimento do preço: os comunicados do FII", () => {
  it("ainda buscando no Fundos.NET, a tela diz e pergunta de novo até chegar", async () => {
    setMovementScenario("comunicado-buscando");
    await open("FAKE11");
    const column = await screen.findByRole("region", { name: "Notícias e comunicados: FAKE11" });
    await waitFor(() => expect(column).toHaveTextContent("Buscando comunicados de FAKE11…"));
    expect(within(column).getByRole("list", { name: "Manchetes de FAKE11" })).toBeInTheDocument();
    setMovementScenario("muitas-noticias");
    await waitFor(() => expect(within(column).getByRole("list", { name: "Comunicados de FAKE11" })).toBeInTheDocument(), { timeout: 6_000 });
    expect(column).not.toHaveTextContent("Buscando comunicados");
  }, 15_000);

  it("a busca que demora é perguntada com calma, e a que terminou não é mais", () => {
    const news = fakeMovementNews({ symbol: "FAKE11", session: "2026-12-22", scope: "asset", window: "near" }, "documents-searching");
    expect(newsPoll(news, 1)).toBe(SEARCH_POLL_MS);
    expect(newsPoll(news, SEARCH_POLL_LIMIT)).toBe(NEWS_SLOW_POLL_MS);
    expect(newsPoll({ ...news, documents: { ...news.documents, status: "ready" } }, 1)).toBe(false);
    expect(newsPoll(undefined, 0)).toBe(false);
  });
});

describe("Movimento do preço: o papel que ninguém segue", () => {
  it("pergunta de novo até o preço chegar, e o leitor de tela ouve a frase dele uma vez", async () => {
    setMovementScenario("comecou-agora");
    await open("FORT3");
    const block = section().querySelector(".movement-live");
    expect(block).toHaveTextContent("Buscando o preço de hoje de FORT3…");
    expect(spoken().join("")).toBe("");
    await waitFor(() => expect(block?.querySelector(".movement-live__wait")).toBeNull(), { timeout: 9_000 });
    expect(movementRequests.asset).toEqual(["FORT3", "FORT3", "FORT3"]);
    expect(block?.querySelector(".movement-live__price")).toHaveTextContent(/^FORT3 sobe 1,35% agora/);
    expect(spoken().filter((text) => /^FORT3 sobe 1,35% agora/.test(text ?? ""))).toHaveLength(1);
  }, 15_000);
});

describe("Movimento do preço: o que a seção diz", () => {
  it("o bloco de hoje nunca leva o nome de uma leitura", async () => {
    for (const name of ["andamento", "andamento-acima", "sem-negocio-hoje", "sem-conexao", "comecou-agora", "preco-nao-chega", "a-caminho", "atrasado"] as const) {
      for (const symbol of ["FORT3", "FAKE11", "DELT3"]) {
        setMovementScenario(name);
        const { unmount } = await open(symbol);
        const block = section().querySelector(".movement-live");
        expect(block, `${name} ${symbol}`).not.toBeNull();
        expect(block?.textContent, `${name} ${symbol}`).not.toMatch(/Euforia|Pânico|Com lastro|Poucos negócios|Preço frágil|Com o mercado|Dia comum/);
        unmount();
      }
    }
  }, 60_000);

  it("o provento de hoje aparece no bloco de hoje, e só nele", async () => {
    setMovementScenario("andamento");
    const { unmount } = await open("FAKE11");
    const NOTE = /Ficou sem direito ao provento de R\$\s0,80 hoje\. A variação daqui já desconta isso\./;
    expect(section().querySelector(".movement-live")).toHaveTextContent(NOTE);
    expect(section().querySelector(".movement-why")).not.toHaveTextContent(/provento/);
    unmount();
    await open("FORT3");
    expect(section().querySelector(".movement-live")).not.toHaveTextContent(/provento/);
  });

  it("período sem pregão de partida: o traço, com o motivo na dica", async () => {
    const day = daysOf("FORT3", LAST_SESSION).at(-1);
    if (!day) throw new Error("FORT3 ficou sem pregão");
    const empty = { from: null, change_percent: null, beyond_market_percent: null, times_usual: null, unusual: null, volume_ratio: null, gap: "few_sessions" as const };
    const { user } = renderWithProviders(<MovementPeriods day={{ ...day, periods: { ...day.periods, "20": empty } }} label="Períodos de FORT3" />);
    const rows = within(screen.getByRole("table", { name: "Períodos de FORT3" })).getAllByRole("row").slice(1);
    for (const row of rows) expect(row.querySelector("td:last-child")).toHaveTextContent(/^—/);
    await user.click(screen.getByRole("button", { name: "Por que 20 pregões está sem número" }));
    expect(screen.getByText("Negociou em poucos desses pregões.")).toBeInTheDocument();
  });

  it("a diferença para o mercado leva a unidade no nome da linha", async () => {
    await open("FORT3");
    const table = section().querySelector<HTMLElement>(".movement-periods");
    const beyond = table?.querySelector('[data-row="beyond"]');
    expect(beyond?.querySelector("th")).toHaveTextContent("Além do mercado, em p.p.");
    // O número vai sozinho, para não quebrar no celular.
    for (const cell of beyond?.querySelectorAll("td") ?? []) expect(cell.textContent).toMatch(/^([+−]?\d+,\d{2}|—.*)$/);
  });

  it("o teto das barras fica na coluna dos números, à esquerda, longe da linha do pregão escolhido", async () => {
    const { user } = await open("DELT3");
    for (const view of ["Negócios", "Volume", "Emitidas"]) {
      await user.click(within(section()).getByRole("button", { name: view }));
      const ticks = [...section().querySelectorAll<SVGTextElement>(".timeline__tick")];
      expect(ticks.length).toBeGreaterThan(2);
      const line = section().querySelector(".timeline__chosen")?.getAttribute("d") ?? "";
      const chosen = Number(/^M([\d.]+) /.exec(line)?.[1]);
      for (const tick of ticks) {
        expect(tick.getAttribute("text-anchor"), view).toBe("end");
        expect(Number(tick.getAttribute("x")), view).toBeLessThan(60);
        expect(Number(tick.getAttribute("x")), view).toBeLessThan(chosen);
      }
      expect(ticks.map((tick) => tick.textContent).join(" ")).not.toContain("R$");
      // E a linha para no vão entre os dois desenhos: não risca o nome do de baixo.
      const [, upperEnd, lowerStart] = (/V([\d.]+)M[\d.]+ ([\d.]+)V/.exec(line) ?? []).map(Number);
      const name = Number([...section().querySelectorAll(".timeline__name")][1]?.getAttribute("y"));
      expect(name - 10, view).toBeGreaterThan(upperEnd ?? Infinity);
      expect(name, view).toBeLessThan(lowerStart ?? 0);
    }
  });

  it("a manchete sem veículo começa pela data, sem separador solto", async () => {
    await open("BETA3");
    await waitFor(() => expect(section().querySelectorAll(".movement-news__meta").length).toBeGreaterThan(2));
    const metas = [...section().querySelectorAll(".movement-news__meta")].map((node) => node.textContent ?? "");
    expect(metas.filter((meta) => /^\d{2}\/\d{2} \d+h\d*$/.test(meta))).toHaveLength(1);
    expect(metas.some((meta) => /^Jornal Fictício · \d{2}\/\d{2} /.test(meta))).toBe(true);
    for (const meta of metas) expect(meta).not.toMatch(/null|undefined|^ ?·|· ?·|· ?$/);
  });

  it("o desenho dos 60 pregões não é lido: a legenda diz os dias fora do comum, com a leitura", async () => {
    await open("BETA3");
    const figure = section().querySelector<HTMLElement>(".timeline");
    expect(figure?.querySelectorAll(".timeline__mark svg").length).toBeGreaterThan(0);
    expect(figure?.querySelectorAll('svg:not([aria-hidden="true"])')).toHaveLength(0);
    expect(figure?.querySelector("figcaption")).toHaveTextContent(/22\/12, −8,40%, Preço frágil/);
  });

  it("nenhum papel e nenhum momento tem palavra proibida, nem “preço médio” sozinho", async () => {
    for (const symbol of SYMBOLS) {
      const { unmount } = await open(symbol);
      await waitFor(() => expect(section().querySelector(".skeleton")).toBeNull());
      expect(offendingMovement(texts()), symbol).toEqual([]);
      expect(section().textContent, symbol).not.toMatch(/preço médio(?! do dia)/i);
      unmount();
    }
    for (const name of Object.keys(MOVEMENT_SCENARIOS) as Array<keyof typeof MOVEMENT_SCENARIOS>) {
      setMovementScenario(name);
      const { unmount } = await open("FORT3");
      expect(offendingMovement(texts()), name).toEqual([]);
      unmount();
    }
  }, 90_000);

  it("com o olho fechado, nenhum R$ com número e nenhuma seta", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    setMovementScenario("andamento");
    await open("FORT3");
    const text = texts().join(" ");
    expect(text).toMatch(/R\$\s*•/);
    expect(text).not.toMatch(/R\$\s*\d/);
    expect(text).not.toMatch(/[▲▼]/);
  });

  it("a frase das quedas sem comunicado aparece na ação, nunca no FII", async () => {
    const { unmount } = await open("BETA3");
    await waitFor(() => expect(section()).toHaveTextContent("3 em cada 4 quedas fortes não têm fato relevante nem resultado"));
    unmount();
    await open("FAKE11");
    await waitFor(() => expect(section()).toHaveTextContent("Não achar nada aqui não diz nada sobre o preço."));
    expect(section()).not.toHaveTextContent("em cada");
  });
});

describe("Movimento do preço: na Página do ativo e na busca", () => {
  it("a caixa do topo leva à seção, com o dia", async () => {
    renderApp("mercado/ativo/FORT3");
    const reading = await screen.findByText((_, node) => node?.classList.contains("movement-stat__value") === true || node?.classList.contains("movement-stat") === true);
    expect(reading.closest(".stat, li, div")).toHaveTextContent("Euforia");
  });

  it("Tudo acha a página por euforia e por pânico, e a seção por volume", async () => {
    const { user } = renderApp("tudo");
    const field = await screen.findByRole("searchbox");
    for (const word of ["euforia", "pânico"]) {
      await user.clear(field);
      await user.type(field, word);
      await waitFor(() => expect(screen.getAllByRole("link", { name: /Movimentos/ }).length, word).toBeGreaterThan(0));
    }
    await user.clear(field);
    await user.type(field, "volume");
    await waitFor(() => expect(document.querySelector("main")).toHaveTextContent("Movimento do preço"));
  });
});
