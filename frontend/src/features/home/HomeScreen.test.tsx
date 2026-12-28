import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PORTFOLIO_STORAGE_KEY } from "../../app/portfolioScope";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import type { SessionState } from "../../api/movementTypes";
import type { LivePrices } from "../../api/types";
import { offending, pageTexts } from "../../test/bannedWords";
import { fakeBenchmarks, sampleBenchmark } from "../../test/benchmarkHandlers";
import { FakeEventSource } from "../../test/eventSource";
import { emptyGoals } from "../../test/handlers";
import { followSymbols, unfollowSymbols, followedNow } from "../../test/marketHandlers";
import { failMovement, MOVEMENT_SCENARIOS, setMovementScenario } from "../../test/movementHandlers";
import { failMovers, marketMovers } from "../../test/moversHandlers";
import { newsCover, newsHandler, newsItem, sampleNewsItems } from "../../test/newsHandlers";
import { toPortfolio } from "../../test/fixtures";
import { NO_CHANGE_TEXT } from "../portfolio/dayMoment";
import { achievedObjective, fakeObjectives, sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { panelState } from "../../test/panelHandlers";
import { followsOn, quotePortfolioOn } from "../../test/quoteDays";
import { renderApp, renderScopedApp } from "../../test/render";
import { useTwoPortfolios } from "../../test/scope";
import { getDb, resetDb, server } from "../../test/server";
import { DAY_UNREAD, NO_FOLLOWS_MOVERS, NO_FOLLOWS_NEWS, NO_GOALS, NO_OBJECTIVES, NO_QUOTE_TEXT } from "./homeStory";

/** Qualquer R$ seguido de dígito é valor vazando. */
const MONEY = /R\$\s*\d/;
const TITLE = "Como está a carteira hoje?";

const region = (name: string | RegExp) => screen.findByRole("region", { name });
const main = () => screen.getByRole("main");

async function openHome() {
  const rendered = renderApp("inicio");
  await screen.findByRole("heading", { level: 1, name: TITLE });
  return rendered;
}

/** A tela com tudo carregado. */
async function openLoaded() {
  const rendered = await openHome();
  await waitFor(() => expect(within(main()).queryAllByRole("status", { name: /^Carregando/ })).toHaveLength(0));
  return rendered;
}

/** Os códigos de uma coluna de altas ou de baixas. */
function symbolsOf(block: HTMLElement, column: "Maiores altas" | "Maiores baixas"): (string | null | undefined)[] {
  const list = within(block).getByRole("region", { name: column });
  return within(list).queryAllByRole("link").map((link) => link.querySelector(".mover__symbol")?.textContent);
}

/** O texto e os atributos que o leitor de tela lê no lugar dele. */
function heardIn(root: HTMLElement): string[] {
  const attributes = [...root.querySelectorAll("*")].flatMap((element) =>
    ["aria-label", "aria-valuetext", "title"].flatMap((name) => element.getAttribute(name) ?? []),
  );
  return [root.textContent ?? "", ...attributes];
}

const fail = (path: string) => http.get(path, () => HttpResponse.json({ code: "internal", title: "", detail: "falha", status: 500 }, { status: 500 }));

/** O evento do stream depois de o preço de um papel andar. */
function livePrices(symbol: string, value: number): LivePrices {
  const db = getDb();
  const asset = db.assets.find((one) => one.symbol === symbol);
  if (asset) asset.quote_price = value;
  const { total_value, quotes_updated_at, classes, assets, profit } = toPortfolio(db.assets, db.goals, db.checklists);
  return { total_value, quotes_updated_at, classes, assets, profit };
}

/** Os preços da carteira e dos seguidos num dia; `others`, os que são de outro. */
function pricesOn(day: string, others?: Record<string, string>) {
  quotePortfolioOn(day, others);
  server.use(http.get("/api/v1/market/follows", () => HttpResponse.json(followsOn(day, others))));
}

/** O relógio do servidor na segunda, 21/12, com o pregão aberto; o último pregão lido é o de sexta. */
const MONDAY_OPEN: SessionState = { state: "open", today: "2026-12-21", closure: null, last_session: "2026-12-18", computing: null };
const setClock = (session_state: SessionState) => setMovementScenario({ session_state });

const LIVE_BLOCKS = ["Na sua carteira", "Dos que você segue"];
const answerText = () => main().querySelector(".home-answer")?.textContent?.replaceAll("\u00a0", " ") ?? "";

/** O que a tela diz sobre o dia, fora do título e do aviso do feriado. */
function saidOfTheDay(): string {
  const blocks = LIVE_BLOCKS.map((name) => screen.getByRole("region", { name }).textContent);
  return [answerText(), ...blocks].join(" ").replaceAll("Bolsa fechada hoje, feriado.", "");
}

beforeEach(() => {
  setMovementScenario("andamento");
  followSymbols(["FORT3", "GAMA11", "NOVA3"]);
  pricesOn("2026-12-23");
});

const realMatchMedia = window.matchMedia.bind(window);
afterEach(() => {
  window.matchMedia = realMatchMedia;
});

describe("Início: a resposta do dia", () => {
  it("responde na frase do alto, com os mesmos números do cartão e quem puxou", async () => {
    await openLoaded();
    const answer = main().querySelector<HTMLElement>(".home-answer");
    expect(answer).toHaveTextContent(/^Hoje a carteira sobe R\$\s496,60 \(\+1,51%\)\. Maior alta: ITSA4, \+1,82%\. Maior baixa: HGLG11, −1,19%\.$/);
    expect(await region("Resultado do dia")).toHaveTextContent(/\+R\$\s496,60/);
    const own = await region("Na sua carteira");
    expect(symbolsOf(own, "Maiores altas")).toEqual(["ITSA4", "KNRI11"]);
    expect(symbolsOf(own, "Maiores baixas")).toEqual(["HGLG11", "MXRF11"]);
  });

  it("cada número leva à tela que o explica; o dia, que está todo nesta, não é link", async () => {
    await openLoaded();
    const summary = await region("Resumo");
    const links = within(summary).getAllByRole("link").map((link) => [link.textContent, link.getAttribute("href")]);
    expect(links).toEqual([
      ["Patrimônio", "#/carteira"],
      ["Rentabilidade no mês", "#/desempenho"],
      ["Lucro total (parcial)", "#/carteira/composicao?secao=lucro-e-prejuizo"],
    ]);
  });

  it("o lucro total desce até quem está no lucro e no prejuízo, na Composição", async () => {
    const { user } = await openLoaded();
    await user.click(within(await region("Lucro total")).getByRole("link", { name: /^Lucro total/ }));
    await screen.findByRole("heading", { level: 1, name: "Do que a carteira é feita?" });
    await waitFor(() => expect(document.getElementById("lucro-e-prejuizo")).toHaveFocus());
  });

  it("os assuntos ficam nesta ordem, todos abertos", async () => {
    await openLoaded();
    const headings = within(main()).getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent);
    expect(headings[0]).toBe("Altas e baixas");
    expect(headings.at(-1)).toBe("Notícias");
    const blocks = ["Na sua carteira", "Dos que você segue", "Na bolsa", "Minhas posições", "Títulos que sigo", "Mercado em geral"];
    for (const name of blocks) expect(screen.getByRole("heading", { level: 3, name })).toBeVisible();
  });

  it("informa, sem palavra de recomendação", async () => {
    await openLoaded();
    expect(offending(pageTexts())).toEqual([]);
  });

  it("sem nenhum ativo cotado, diz por quê, na frase e nos dois lugares do dia", async () => {
    resetDb({ assets: getDb().assets.filter((asset) => asset.symbol === null) });
    await openLoaded();
    expect(main().querySelector(".home-answer")).toHaveTextContent(NO_QUOTE_TEXT);
    expect(await region("Na sua carteira")).toHaveTextContent(NO_QUOTE_TEXT);
    expect(await region("Resultado do dia")).toHaveTextContent("—");
  });
});

describe("Início: o que se chama de hoje", () => {
  it.each([
    ["segunda às 10h05, com todos os preços ainda de sexta", MONDAY_OPEN, "2026-12-18", "Pregão de sexta, 18/12", "Fechamento de sexta, 18/12"],
    ["sábado", MOVEMENT_SCENARIOS.sabado.session_state, "2026-12-18", "Pregão de sexta, 18/12", "Fechamento de sexta, 18/12"],
    ["feriado", MOVEMENT_SCENARIOS.feriado.session_state, "2026-12-23", "Bolsa fechada hoje, feriado. Pregão de quarta, 23/12", "Fechamento de quarta, 23/12"],
    // O arquivo de sexta não chegou: a bolsa fica em quinta, e os preços ao vivo são os de sexta.
    ["o arquivo da B3 atrasado", { ...MOVEMENT_SCENARIOS.sabado.session_state, last_session: "2026-12-17" }, "2026-12-18", "Pregão de sexta, 18/12", "Fechamento de quinta, 17/12"],
  ])("%s: a data é a das cotações, e nada é de hoje", async (_case, state, day, own, market) => {
    setClock(state);
    pricesOn(day);
    await openLoaded();
    for (const name of LIVE_BLOCKS) expect(await region(name)).toHaveTextContent(own);
    expect(await region("Na bolsa")).toHaveTextContent(market);
    expect(answerText()).toMatch(/^No pregão de (sexta, 18|quarta, 23)\/12, a carteira subiu R\$ 496,60 \(\+1,51%\)\./);
    expect(await region("Resultado do dia")).toHaveTextContent(/\+R\$\s496,60/);
    expect(saidOfTheDay()).not.toMatch(/\bhoje\b/i);
  });

  it("segunda às 11h, com um papel ainda em sexta: o dia é hoje, e ele sai das listas e da soma, pelo nome", async () => {
    setClock(MONDAY_OPEN);
    pricesOn("2026-12-21", { KNRI11: "2026-12-18" });
    await openLoaded();
    const own = await region("Na sua carteira");
    expect(own).toHaveTextContent("Hoje, ao vivo");
    expect(own).toHaveTextContent("Sem preço de hoje: KNRI11.");
    expect(symbolsOf(own, "Maiores altas")).toEqual(["ITSA4"]);
    // Os R$ 20,00 de sexta do KNRI11 não são de hoje: a frase e o cartão tiram os dois.
    expect(answerText()).toMatch(/^Hoje a carteira sobe R\$ 476,60 \(\+1,45%\)\. Maior alta: ITSA4/);
    const card = await region("Resultado do dia");
    expect(card).toHaveTextContent(/\+R\$\s476,60/);
    expect(card).toHaveTextContent("+1,45% desde o fechamento de 18/12");
  });

  it("os seguidos têm o dia dos preços deles: a carteira já é de hoje e eles, não", async () => {
    setClock(MONDAY_OPEN);
    quotePortfolioOn("2026-12-21");
    server.use(http.get("/api/v1/market/follows", () => HttpResponse.json(followsOn("2026-12-18"))));
    await openLoaded();
    expect(await region("Na sua carteira")).toHaveTextContent("Hoje, ao vivo");
    expect(await region("Dos que você segue")).toHaveTextContent("Pregão de sexta, 18/12");
  });

  it("com o pregão fechado, o seguido parado há dias sai do ranking e fica pelo nome", async () => {
    unfollowSymbols(followedNow());
    followSymbols(["FORT3", "GAMA11", "HOLD4"]);
    setMovementScenario("sabado");
    pricesOn("2026-12-18", { HOLD4: "2026-12-09" });
    await openLoaded();
    const follows = await region("Dos que você segue");
    expect(follows).toHaveTextContent("Sem preço de sexta, 18/12: HOLD4.");
    expect([...symbolsOf(follows, "Maiores altas"), ...symbolsOf(follows, "Maiores baixas")]).not.toContain("HOLD4");
  });

  it("só cripto, no sábado: fala da cotação de hoje, sem chamar de pregão", async () => {
    resetDb({ assets: getDb().assets.filter((asset) => asset.asset_class === "crypto") });
    panelState.references = { assets: [{ asset_id: "a-btc", previous_close: 340_000, date: "", previous_quantity: getDb().assets[0]?.quantity ?? 0, bought: 0, sold: 0 }] };
    setMovementScenario("sabado");
    pricesOn("2026-12-19");
    await openLoaded();
    expect(answerText()).toMatch(/^Hoje a carteira subiu R\$ [\d,.]+ \(\+1,64%\)\. Maior alta: BTC, \+1,64%\.$/);
    expect(await region("Na sua carteira")).toHaveTextContent("Hoje, na última cotação");
    expect(await region("Na sua carteira")).not.toHaveTextContent(/pregão/i);
  });

  describe("no sábado, com a cripto cotada hoje e o título ainda em quinta", () => {
    const BOND = "Tesouro Selic 2029";

    beforeEach(() => {
      const treasury = { id: "a-td", asset_class: "fixed_income" as const, symbol: "TD-SELIC-20290301", display_name: BOND, quantity: 1, quote_price: 101, manual_price: null, currency: "BRL" as const, score_override: 6, answers: {}, treasury: true };
      getDb().assets.push(treasury);
      const held = (asset_id: string, previous_close: number, previous_quantity: number) => ({ asset_id, previous_close, date: "", previous_quantity, bought: 0, sold: 0 });
      panelState.references = { assets: [...panelState.references.assets, held("a-btc", 360_000, 0.002), held("a-td", 100, 1)] };
      setMovementScenario("sabado");
      // Quem sai um dia depois já está em quinta: `quotePortfolioOn` atrasa o Tesouro.
      pricesOn("2026-12-18", { BTC: "2026-12-19" });
    });

    it("a frase diz que conta a cripto de hoje, com o valor do cartão, e a maior baixa é do pregão", async () => {
      await openLoaded();
      expect(answerText()).toBe(
        "No pregão de sexta, 18/12, a carteira subiu R$ 468,78 (+1,39%), contando a cripto de hoje. Maior alta: ITSA4, +1,82%. Maior baixa: HGLG11, −1,19%.",
      );
      const result = await region("Resultado do dia");
      expect(result).toHaveTextContent(/\+R\$\s468,78/);
      expect(result).toHaveTextContent("+1,39% desde o fechamento de 17/12, contando a cripto de 19/12");
    });

    it("quem tem preço de outro dia fica embaixo das listas, com o número e o dia, e em nenhum outro lugar", async () => {
      await openLoaded();
      const own = await region("Na sua carteira");
      const notes = [...own.querySelectorAll(".home-block__note")].map((note) => note.textContent);
      expect(notes).toEqual([
        "Também no resultado do dia, com o preço de hoje: BTC, −4,00%.",
        `Também no resultado do dia, com o preço de quinta, 17/12: ${BOND}, +1,00%.`,
        "Sem fechamento anterior: TRXF11.",
      ]);
      const listed = [...symbolsOf(own, "Maiores altas"), ...symbolsOf(own, "Maiores baixas")];
      expect(listed).toEqual(["ITSA4", "KNRI11", "HGLG11", "MXRF11"]);
    });

    it("com o olho fechado, a oração e as linhas ficam, sem nenhum valor em reais", async () => {
      window.localStorage.setItem(HIDE_VALUES_KEY, "1");
      await openLoaded();
      expect(answerText()).toMatch(/^No pregão de sexta, 18\/12, a carteira subiu 1,39%, contando a cripto de hoje\. /);
      const own = await region("Na sua carteira");
      expect(own).toHaveTextContent("BTC, −4,00%.");
      const result = await region("Resultado do dia");
      expect(result).toHaveTextContent("contando a cripto de 19/12");
      for (const text of [answerText(), ...heardIn(own), ...heardIn(result)]) expect(text).not.toMatch(MONEY);
    });

    it("com o pregão aberto, a cripto é do dia mostrado, e a frase não conta nada à parte", async () => {
      setMovementScenario("andamento");
      pricesOn("2026-12-23");
      await openLoaded();
      expect(answerText()).toMatch(/^Hoje a carteira sobe R\$ 468,78 \(\+1,39%\)\. Maior alta: ITSA4, \+1,82%\. Maior baixa: BTC, −4,00%\.$/);
      const own = await region("Na sua carteira");
      expect(own).toHaveTextContent(`Também no resultado do dia, com o preço de terça, 22/12: ${BOND}, +1,00%.`);
      expect(await region("Resultado do dia")).not.toHaveTextContent("contando");
    });
  });

  it("na aba aberta desde sexta, o primeiro preço de segunda troca o dia e o fechamento contra o qual se mede", async () => {
    setClock(MONDAY_OPEN);
    resetDb({ assets: getDb().assets.filter((asset) => asset.symbol === "ITSA4") });
    pricesOn("2026-12-18");
    const itsa = () => getDb().assets[0];
    // Como o servidor mede: contra o fechamento de antes do dia da cotação que ele tem.
    server.use(
      http.get("/api/v1/portfolio/day-reference", () => {
        const monday = itsa()?.quote_at?.startsWith("2026-12-21");
        const [previous_close, date] = monday ? [11.2, "2026-12-18"] : [11, "2026-12-17"];
        return HttpResponse.json({ assets: [{ asset_id: "a-itsa", previous_close, date, previous_quantity: 2500, bought: 0, sold: 0 }] });
      }),
    );
    await openLoaded();
    expect(answerText()).toMatch(/^No pregão de sexta, 18\/12, a carteira subiu R\$ 500,00/);
    quotePortfolioOn("2026-12-21");
    act(() => FakeEventSource.latest().emit("prices", livePrices("ITSA4", 11.31)));
    // 2.500 × (11,31 − 11,20), e não × (11,31 − 11,00).
    await waitFor(() => expect(answerText()).toMatch(/^Hoje a carteira sobe R\$ 275,00/));
    expect(await region("Resultado do dia")).toHaveTextContent("desde o fechamento de 18/12");
  });

  it("com o pregão aberto, os seus são ao vivo e a bolsa é a do último fechamento, com a data e a regra em texto", async () => {
    await openLoaded();
    expect(await region("Na sua carteira")).toHaveTextContent("Hoje, ao vivo");
    const market = await region("Na bolsa");
    expect(market).toHaveTextContent("Fechamento de terça, 22/12");
    expect(market).toHaveTextContent("Só papéis que costumam negociar R$ 1 milhão ou mais por dia.");
    expect(symbolsOf(market, "Maiores altas")).toHaveLength(3);
    expect(symbolsOf(market, "Maiores baixas")).toHaveLength(3);
  });

  it("antes da primeira leitura do mercado, diz que ela ainda não saiu", async () => {
    server.use(
      http.get("/api/v1/market/movers", () =>
        HttpResponse.json({ session: null, session_state: { state: "idle", today: "2026-12-23", closure: null, last_session: null, computing: null }, min_normal_volume: 1_000_000, papers: 0, up: [], down: [] }),
      ),
    );
    await openLoaded();
    expect(await region("Na bolsa")).toHaveTextContent("A leitura do mercado ainda não saiu.");
  });
});

describe("Início: quando não se sabe quanto um papel andou", () => {
  /** Os seguidos, com a variação do dia só de quem está em `known`. */
  function followsKnowing(...known: string[]) {
    const { follows, computed_at } = followsOn("2026-12-23");
    const unknown = { previous_close: null, previous_date: null, day_change: null };
    const view = follows.map(({ asset, ...rest }) => ({ ...rest, asset: asset && (known.includes(rest.symbol) ? asset : { ...asset, now: { ...asset.now, ...unknown } }) }));
    server.use(http.get("/api/v1/market/follows", () => HttpResponse.json({ computed_at, follows: view })));
  }

  /** Uma frase só, no lugar das duas colunas; nada diz que ninguém subiu nem caiu. */
  function expectOnePhrase(block: HTMLElement) {
    expect(within(block).getByText(NO_CHANGE_TEXT)).toBeInTheDocument();
    expect(within(block).queryByRole("region", { name: /^Maiores/ })).not.toBeInTheDocument();
    expect(block).not.toHaveTextContent(/Nenhum ativo em|Sem fechamento anterior/);
  }

  it("nenhum dos seguidos: uma frase no lugar das colunas", async () => {
    followsKnowing();
    await openLoaded();
    expectOnePhrase(await region("Dos que você segue"));
  });

  it("nenhum da carteira, com o dia medido só na compra de hoje: idem", async () => {
    const bought = { asset_id: "a-knri", previous_close: null, date: "", previous_quantity: 0, bought: 1300, sold: 0 };
    panelState.references = { assets: [bought] };
    pricesOn("2026-12-23");
    await openLoaded();
    expectOnePhrase(await region("Na sua carteira"));
  });

  it("nenhum da bolsa: idem, com a data do fechamento", async () => {
    server.use(http.get("/api/v1/market/movers", () => HttpResponse.json({ ...marketMovers(), up: [], down: [] })));
    await openLoaded();
    const market = await region("Na bolsa");
    expectOnePhrase(market);
    expect(market).toHaveTextContent("Fechamento de terça, 22/12");
  });

  it("só alguns: as colunas ficam, e quem não tem aparece pelo nome", async () => {
    followsKnowing("FORT3");
    await openLoaded();
    const follows = await region("Dos que você segue");
    expect(symbolsOf(follows, "Maiores altas")).toEqual(["FORT3"]);
    expect(follows).toHaveTextContent("Nenhum ativo em baixa.");
    expect(follows).toHaveTextContent("Sem fechamento anterior: GAMA11 e NOVA3.");
    expect(await region("Na sua carteira")).toHaveTextContent("Sem fechamento anterior: TRXF11 e BTC.");
  });
});

describe("Início: metas e objetivos", () => {
  it("as metas dizem a fatia, a meta e a distância de cada classe, com a conclusão no título", async () => {
    await openLoaded();
    const goals = await region(/^Metas por classe/);
    const line = within(goals).getAllByRole("listitem").map((item) => item.textContent);
    expect(line.length).toBeGreaterThan(1);
    expect(line.every((text) => /de \d+,\d%.*(p\.p\. (acima|abaixo)|na meta)/.test(text ?? ""))).toBe(true);
    expect(within(goals).getByRole("link", { name: "Ajustar as metas" })).toHaveAttribute("href", "#/ajustes/metas");
  });

  it("o percentual de cada objetivo é o do placar de Planejar, inclusive o da renda, que conta só o recebido", async () => {
    const list = [
      sampleObjective({ id: "o-total", target_date: "2034-12" }),
      sampleIncomeObjective({ id: "o-renda", current: 900, percent: 90, income_received_closed: 402 }),
      achievedObjective({ id: "o-antigo" }),
    ];
    server.use(...fakeObjectives(list).handlers, ...fakeBenchmarks([sampleBenchmark()]).handlers);
    const { unmount } = await openLoaded();
    const summary = await region(/^Objetivos/);
    await within(summary).findByRole("list", { name: "Objetivos em andamento" });
    const shown = [...summary.querySelectorAll(".home-objective__track")].map((track) => track.parentElement?.querySelector(".home-objective__figure")?.textContent);
    expect(shown).toHaveLength(2);
    expect(summary).toHaveTextContent(/R\$\s402,00 de /);
    expect(summary).toHaveTextContent("pelo recebido");
    expect(within(summary).getByRole("link", { name: "Ver as conquistas" })).toHaveAttribute("href", "#/planejar/objetivos?secao=conquistas");
    expect(summary).toHaveTextContent("1 conquista.");
    const names = [...summary.querySelectorAll<HTMLAnchorElement>(".home-objective__link")].map((link) => link.getAttribute("href"));
    expect(names).toContain("#/planejar/objetivos?objetivo=o-renda");
    unmount();

    renderApp("planejar/objetivos");
    await waitFor(() => expect(document.querySelectorAll(".objective-score__progress .objective-score__figure")).toHaveLength(2));
    const board = [...document.querySelectorAll(".objective-score__progress .objective-score__figure")].map((figure) => figure.textContent);
    expect([...shown].sort((a, b) => String(a).localeCompare(String(b)))).toEqual(board.sort((a, b) => String(a).localeCompare(String(b))));
  });

  it("o nome de um objetivo, no Início, desce até a faixa dele em Planejar", async () => {
    server.use(...fakeObjectives([sampleObjective({ id: "o-total" }), sampleObjective({ id: "o-outro", target: 2_000_000 })]).handlers);
    const { user } = await openLoaded();
    const summary = await region(/^Objetivos/);
    const links = await within(summary).findAllByRole("link", { name: /Patrimônio/ });
    await user.click(links[1] as HTMLElement);
    await screen.findByRole("heading", { level: 1, name: "Para onde a carteira vai?" });
    await waitFor(() => expect(document.activeElement?.id).toContain("o-outro"));
  });
});

describe("Início: notícias", () => {
  it("as três listas abertas, com até quatro matérias e sem repetir nenhuma", async () => {
    const follows = [...sampleNewsItems().slice(0, 1), newsItem(3, "FORT3 inaugura fábrica", "Diário Fictício", ["FORT3"], "fort-fabrica")];
    server.use(newsHandler(sampleNewsItems, { follows: () => follows }));
    await openLoaded();
    const lists = await Promise.all(["Minhas posições", "Títulos que sigo", "Mercado em geral"].map((name) => region(name)));
    const urls = lists.map((list) => within(list).getAllByRole("article").map((card) => card.querySelector<HTMLAnchorElement>(".news-card__link")?.href));
    expect(urls.map((list) => list.length)).toEqual([4, 1, 3]);
    expect(new Set(urls.flat()).size).toBe(urls.flat().length);
  });

  it("o cartão grande é da matéria com capa, e a mais nova sem capa vem logo embaixo", async () => {
    const items = () => [
      newsItem(1, "ITSA4 paga juros em janeiro", "Veículo Beta", ["ITSA4"], "itsa-juros"),
      newsItem(6, "KNRI11 compra um galpão", "Diário Fictício", ["KNRI11"], "knri-galpao", newsCover("knri-galpao")),
    ];
    server.use(newsHandler(items));
    await openLoaded();
    const [lead, next] = within(await region("Minhas posições")).getAllByRole("article");
    expect(lead).toHaveClass("news-card--feature");
    expect(lead).toHaveTextContent("KNRI11 compra um galpão");
    expect(next).toHaveClass("news-card--compact");
    expect(next).toHaveTextContent("ITSA4 paga juros em janeiro");
  });

  it("o título sai do app, o papel leva à página dele, e nenhum link está dentro de outro", async () => {
    await openLoaded();
    const own = await region("Minhas posições");
    const title = within(own).getByRole("link", { name: /KNRI11 anuncia o rendimento de dezembro/ });
    expect(title).toHaveAttribute("target", "_blank");
    expect(title).toHaveAttribute("rel", "noopener noreferrer");
    expect(within(own).getAllByRole("link", { name: "KNRI11" })[0]).toHaveAttribute("href", "#/mercado/ativo/KNRI11");
    expect(document.querySelectorAll("a a, a button, button a")).toHaveLength(0);
  });

  it.each([
    ["Minhas posições", "Ver todas as notícias de minhas posições"],
    ["Títulos que sigo", "Ver todas as notícias dos títulos que sigo"],
    ["Mercado em geral", "Ver todas as notícias do mercado em geral"],
  ])("%s: Ver todas abre Agenda › Notícias nesta lista", async (name, label) => {
    const { user } = await openLoaded();
    await user.click(within(await region(name)).getByRole("link", { name: label }));
    await screen.findByRole("heading", { level: 1, name: "O que saiu nas notícias?" });
    expect(screen.getByRole("button", { name, pressed: true })).toBeInTheDocument();
  });

  it("a lista cujas matérias já saíram nas de cima diz isso", async () => {
    server.use(newsHandler(() => sampleNewsItems().slice(0, 2), { follows: () => sampleNewsItems().slice(0, 2) }));
    await openLoaded();
    expect(await region("Títulos que sigo")).toHaveTextContent("As mais novas desta lista já estão nas outras.");
  });

  it("enquanto a primeira busca não termina, diz que está buscando", async () => {
    server.use(http.get("/api/v1/news", () => HttpResponse.json({ updated: null, days: 30, total: 0, by_symbol: [], items: [], uncovered: [] })));
    await openLoaded();
    expect(await region("Minhas posições")).toHaveTextContent("Buscando as notícias. Elas aparecem aqui em alguns minutos.");
  });
});

describe("Início: cada parte falha sozinha", () => {
  const PARTS = ["Resultado do dia", "Rentabilidade no mês", "Na sua carteira", "Dos que você segue", "Na bolsa", /^Objetivos/, "Minhas posições", "Títulos que sigo", "Mercado em geral"];
  const newsFails = (list: string) => () =>
    server.use(
      http.get("/api/v1/news", ({ request }) =>
        (new URL(request.url).searchParams.get("list") ?? "holdings") === list ? HttpResponse.json({ code: "internal", title: "", detail: "falha", status: 500 }, { status: 500 }) : undefined,
      ),
    );

  it.each([
    ["o dia", () => server.use(fail("/api/v1/portfolio/day-reference")), ["Resultado do dia", "Na sua carteira"]],
    ["o mês", () => server.use(fail("/api/v1/portfolio/month")), ["Rentabilidade no mês"]],
    ["os seguidos", () => server.use(fail("/api/v1/market/follows")), ["Dos que você segue"]],
    ["a bolsa", () => failMovers(), ["Na bolsa"]],
    ["os objetivos", () => server.use(fail("/api/v1/objectives")), [/^Objetivos/]],
    ["as notícias das posições", newsFails("holdings"), ["Minhas posições"]],
    ["as notícias dos seguidos", newsFails("follows"), ["Títulos que sigo"]],
    ["as notícias do mercado", newsFails("market"), ["Mercado em geral"]],
  ] as const)("%s fora do ar: só o lugar dele diz, com Tentar de novo", async (_what, breakIt, broken) => {
    breakIt();
    await openLoaded();
    for (const name of broken) {
      expect(within(await region(name)).getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    }
    for (const name of PARTS.filter((part) => !(broken as readonly (string | RegExp)[]).some((one) => String(one) === String(part)))) {
      expect(within(await region(name)).queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
    }
  });

  it("Tentar de novo busca só aquela parte", async () => {
    failMovers();
    const { user } = await openLoaded();
    const market = await region("Na bolsa");
    server.use(http.get("/api/v1/market/movers", () => HttpResponse.json({ session: "2026-12-22", session_state: { state: "idle", today: "2026-12-23", closure: null, last_session: "2026-12-22", computing: null }, min_normal_volume: 1_000_000, papers: 1, up: [{ symbol: "QXBD3", name: "Papel Fictício", kind: "stock", change_percent: 13.85, normal_volume: 2_000_000, in_portfolio: false, followed: false }], down: [] })));
    await user.click(within(market).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(symbolsOf(market, "Maiores altas")).toEqual(["QXBD3"]));
    expect(market).toHaveTextContent("Nenhum ativo em baixa.");
  });

  it("com o relógio do mercado fora do ar, a carteira mostra os números sem dizer que são de hoje", async () => {
    failMovers();
    failMovement({ portfolio: true, market: true });
    await openLoaded();
    const own = await region("Na sua carteira");
    expect(own).toHaveTextContent("Pregão de quarta, 23/12/2026");
    expect(own).not.toHaveTextContent(/hoje/i);
    expect(symbolsOf(own, "Maiores altas")).toEqual(["ITSA4", "KNRI11"]);
  });
});

describe("Início: um dado que a parte não sabe desenhar", () => {
  const PARTS = ["Patrimônio", "Resultado do dia", "Rentabilidade no mês", /^Lucro total/, "Na sua carteira", "Dos que você segue", "Na bolsa", /^Metas|meta/, /^Objetivos|objetivo/, "Minhas posições", "Títulos que sigo", "Mercado em geral"];
  /** A data como lista de números: o formato que já derrubou a tela inteira. */
  const DATE = [2026, 357, 17, 30];
  const json = (path: string, body: () => unknown) => http.get(path, () => HttpResponse.json(body() as Record<string, unknown>));

  const oddQuotes = () => json("/api/v1/portfolio", () => {
    const db = getDb();
    const portfolio = toPortfolio(db.assets, db.goals, db.checklists);
    return { ...portfolio, assets: portfolio.assets.map((asset) => ({ ...asset, quote_updated_at: DATE })) };
  });
  const oddFollows = () => json("/api/v1/market/follows", () => {
    const view = followsOn("2026-12-23");
    return { ...view, follows: view.follows.map(({ asset, ...rest }) => ({ ...rest, asset: asset && { ...asset, now: { ...asset.now, as_of: DATE } } })) };
  });
  const oddMovers = () => json("/api/v1/market/movers", () => ({ ...marketMovers(), session: DATE }));
  const oddObjectives = () => json("/api/v1/objectives", () => ({ objectives: [null] }));
  const oddNews = () => http.get("/api/v1/news", ({ request }) => {
    if (new URL(request.url).searchParams.get("list") !== "market") return undefined;
    return HttpResponse.json({ updated: "2026-12-23T12:00:00Z", days: 30, total: 1, by_symbol: [], uncovered: [], items: [{ ...newsItem(1, "Título", "Veículo Alfa", [], "a"), symbols: null }] });
  });

  beforeEach(() => {
    // O React escreve no console o erro que a barreira segurou.
    vi.spyOn(console, "error").mockImplementation(() => undefined);
  });
  afterEach(() => vi.restoreAllMocks());

  it.each([
    ["o preço da carteira", oddQuotes, ["Resultado do dia", "Na sua carteira"]],
    ["o preço dos seguidos", oddFollows, ["Dos que você segue"]],
    ["o pregão da bolsa", oddMovers, ["Na bolsa"]],
    ["um objetivo", oddObjectives, ["Objetivos"]],
    ["os papéis de uma matéria", oddNews, ["Mercado em geral"]],
  ] as const)("%s: só o lugar dele avisa, com o nome, e o resto fica de pé", async (_what, odd, broken) => {
    server.use(odd());
    await openLoaded();
    await waitFor(() => expect(within(main()).getAllByRole("button", { name: "Tentar de novo" })).toHaveLength(broken.length));
    for (const name of broken) expect(within(screen.getByRole("region", { name })).getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    for (const name of PARTS) expect(screen.getAllByRole("region", { name }).length).toBeGreaterThan(0);
  });

  it("a frase do alto diz que não mediu o dia", async () => {
    server.use(oddQuotes());
    await openLoaded();
    await waitFor(() => expect(answerText()).toBe(DAY_UNREAD));
  });

  it("Tentar de novo busca o dado outra vez e devolve a parte, sozinha ou dividindo a consulta com outra", async () => {
    server.use(oddFollows(), oddNews());
    const { user } = await openLoaded();
    const again = async (name: string) => user.click(within(await region(name)).getByRole("button", { name: "Tentar de novo" }));
    // Com o mesmo dado, continua avisando.
    await again("Mercado em geral");
    await waitFor(async () => expect(within(await region("Mercado em geral")).getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument());

    server.use(newsHandler());
    pricesOn("2026-12-23");
    await again("Mercado em geral");
    await waitFor(async () => expect(await region("Mercado em geral")).toHaveTextContent("Bolsa fecha em alta com exportadoras"));
    await again("Dos que você segue");
    await waitFor(async () => expect(symbolsOf(await region("Dos que você segue"), "Maiores altas")).toContain("FORT3"));
    expect(within(main()).queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
  });
});

describe("Início: quando ainda não há", () => {
  it("sem nenhum ativo: o convite de primeiro uso no lugar do resumo, e o que não é da carteira continua", async () => {
    resetDb({ assets: [] });
    const { user } = await openHome();
    expect(await screen.findByRole("heading", { level: 2, name: "Vamos colocar sua carteira no prumo" })).toBeInTheDocument();
    expect(main().querySelector(".home-answer")).toBeNull();
    expect(screen.queryByRole("region", { name: "Resumo" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Na sua carteira" })).not.toBeInTheDocument();
    expect(await region("Na bolsa")).toBeInTheDocument();
    expect(await region("Mercado em geral")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Montar minha carteira/ }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
  });

  it("sem seguidos: as duas listas deles dizem como seguir, com o caminho do Rastreador", async () => {
    unfollowSymbols(followedNow());
    server.use(newsHandler(sampleNewsItems, { follows: () => [] }));
    await openLoaded();
    const movers = await region("Dos que você segue");
    expect(movers).toHaveTextContent(NO_FOLLOWS_MOVERS);
    expect(within(movers).getByRole("link", { name: "Abrir o Rastreador" })).toHaveAttribute("href", "#/mercado/rastreador");
    const news = await region("Títulos que sigo");
    expect(news).toHaveTextContent(NO_FOLLOWS_NEWS);
    expect(within(news).getByRole("link", { name: "Abrir o Rastreador" })).toHaveAttribute("href", "#/mercado/rastreador");
  });

  it("segue só o que já tem: diz isso", async () => {
    unfollowSymbols(followedNow());
    followSymbols(["ITSA4"]);
    await openLoaded();
    expect(await region("Dos que você segue")).toHaveTextContent("Tudo o que você segue já está na sua carteira.");
  });

  it("sem metas: a divisão de hoje, sem distância, e o caminho para definir", async () => {
    resetDb({ goals: emptyGoals() });
    await openLoaded();
    const goals = await region(/^Metas por classe/);
    expect(goals).toHaveTextContent(NO_GOALS);
    expect(goals).not.toHaveTextContent(/p\.p\. (acima|abaixo)/);
    expect(within(goals).getByRole("link", { name: "Definir as metas" })).toHaveAttribute("href", "#/ajustes/metas");
  });

  it("sem objetivos: diz o que é um, e o caminho para criar", async () => {
    await openLoaded();
    const objectives = await region("Objetivos");
    expect(objectives).toHaveTextContent(NO_OBJECTIVES);
    expect(within(objectives).getByRole("link", { name: "Criar um objetivo" })).toHaveAttribute("href", "#/planejar/objetivos");
  });
});

describe("Início: olho fechado, Todas e a ordem parada", () => {
  it("com o olho fechado, nenhum valor em reais na tela nem para o leitor de tela; os percentuais ficam", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    server.use(...fakeObjectives([sampleObjective(), sampleIncomeObjective()]).handlers);
    await openLoaded();
    await region(/^Objetivos/);
    // A regra da bolsa é o corte de volume do mercado, e não um valor da pessoa.
    const heard = heardIn(main()).map((text) => text.replaceAll("R$ 1 milhão", ""));
    for (const text of heard) expect(text).not.toMatch(MONEY);
    expect(main().querySelector(".home-answer")).toHaveTextContent(/^Hoje a carteira sobe 1,51%\./);
    expect(await region("Resultado do dia")).toHaveTextContent("+1,51%");
    expect(await region(/^Objetivos/)).toHaveTextContent("25,0%");
  });

  it("em Todas: a soma das carteiras, sem meta nem distância, com os objetivos e as notícias", async () => {
    useTwoPortfolios();
    window.localStorage.setItem(PORTFOLIO_STORAGE_KEY, "all");
    renderScopedApp("inicio");
    await screen.findByRole("heading", { level: 1, name: "Como estão as carteiras hoje?" });
    await waitFor(() => expect(main().querySelector(".home-answer")).toHaveTextContent(/^Hoje a soma das 2 carteiras sobe/));
    expect(await region("Nas suas carteiras")).toBeInTheDocument();
    const goals = await region(/^Metas por classe/);
    expect(goals).not.toHaveTextContent(/p\.p\. (acima|abaixo)/);
    expect(within(goals).queryByRole("link", { name: "Ajustar as metas" })).not.toBeInTheDocument();
    expect(await region("Objetivos")).toBeInTheDocument();
    expect(await region("Mercado em geral")).toBeInTheDocument();
  });

  it("com o ponteiro ou o foco na lista, a ordem espera e os números andam; ao sair, ela vai para a de agora", async () => {
    await openLoaded();
    const own = await region("Na sua carteira");
    const columns = own.querySelector<HTMLElement>(".movers-columns");
    const push = (value: number) => act(() => FakeEventSource.latest().emit("prices", livePrices("KNRI11", value)));

    fireEvent.pointerEnter(columns as HTMLElement);
    push(160);
    await waitFor(() => expect(own).toHaveTextContent("+14,29%"));
    expect(symbolsOf(own, "Maiores altas")).toEqual(["ITSA4", "KNRI11"]);
    fireEvent.pointerLeave(columns as HTMLElement);
    expect(symbolsOf(own, "Maiores altas")).toEqual(["KNRI11", "ITSA4"]);

    act(() => within(own).getAllByRole("link")[0]?.focus());
    push(141);
    await waitFor(() => expect(own).toHaveTextContent("+0,71%"));
    expect(symbolsOf(own, "Maiores altas")).toEqual(["KNRI11", "ITSA4"]);
    act(() => within(own).getAllByRole("link")[0]?.blur());
    expect(symbolsOf(own, "Maiores altas")).toEqual(["ITSA4", "KNRI11"]);
  });
});
