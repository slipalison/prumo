import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { pageTexts } from "../../test/bannedWords";
import { failMovement, MOVEMENT_SCENARIOS, movementRequests, setMovementScenario } from "../../test/movementHandlers";
import { offendingMovement } from "../../test/movementWords";
import { renderApp } from "../../test/render";

const PATH = "mercado/movimentos";
/** Um pedaço da página que já montou. */
function part(selector: string): HTMLElement {
  const node = document.querySelector<HTMLElement>(selector);
  if (!node) throw new Error(`${selector} ainda não montou`);
  return node;
}
const list = () => part("#movimentos-papeis");
const rowsOf = (region: HTMLElement) => [...region.querySelectorAll("tbody tr")] as HTMLElement[];
/** Quantos papéis a lista tem, à vista ou não: o número do título dela. */
const total = () => Number(/^\d+/.exec(within(list()).getByRole("heading", { level: 2 }).textContent ?? "")?.[0]);
const symbols = () => rowsOf(list()).map((row) => row.querySelector(".market-asset__symbol")?.textContent ?? "");
const answer = () => document.querySelector(".movements-answer")?.textContent ?? "";

async function open(path = PATH) {
  const rendered = renderApp(path);
  await waitFor(() => expect(document.getElementById("movimentos-papeis")).not.toBeNull());
  return rendered;
}

beforeEach(() => window.localStorage.clear());
afterEach(() => {
  vi.restoreAllMocks();
  window.localStorage.clear();
});

describe("Movimentos: a página", () => {
  it("a resposta em cima, o índice, os três contextos, a lista e as leituras", async () => {
    await open();
    expect(screen.getByRole("heading", { level: 1, name: "O que se mexeu fora do comum na bolsa?" })).toBeInTheDocument();
    expect(answer()).toMatch(/^\d+ de \d+ papéis se mexeram fora do comum na terça, 22\/12/);
    const index = screen.getByRole("navigation", { name: "Nesta página" });
    expect(within(index).getAllByRole("button").map((button) => button.textContent)).toEqual(["O dia", "60 pregões", "Por setor", "Os papéis", "Como a leitura é feita"]);
    for (const id of ["movimentos-dia", "movimentos-pregoes", "movimentos-setores", "movimentos-papeis", "movimentos-leitura"]) expect(document.getElementById(id), id).not.toBeNull();
  });

  it("a lista abre fora do comum e diz quem ficou de fora; Ver todos mostra", async () => {
    const { user } = await open();
    const before = total();
    expect(list()).toHaveTextContent(/Fora desta lista: .*de dia comum/);
    await user.click(within(list()).getByRole("button", { name: "Ver todos" }));
    await waitFor(() => expect(total()).toBeGreaterThan(before));
    expect(window.location.hash).toContain("ver=todos");
    expect(within(list()).getByRole("button", { name: "Limpar filtros" })).toBeInTheDocument();
  });

  it("a maior página ordena por qualquer coluna, sem perder linha", async () => {
    const { user } = await open(`${PATH}?ver=todos&grupo=acoes`);
    const count = total();
    expect(count).toBeGreaterThan(300);
    const heads = within(list()).getAllByRole("columnheader");
    expect(heads).toHaveLength(8);
    for (const head of heads) expect(within(head).getAllByRole("button").length, head.textContent ?? "").toBeGreaterThan(0);
    await user.click(within(list()).getByRole("button", { name: /^Ativo/ }));
    await waitFor(() => expect(symbols()[0]).toBe("AERF3"));
    // A ordem é a da lista inteira: o trecho à vista continua igual quando o resto aparece.
    const first = symbols();
    expect(first).toHaveLength(30);
    await user.click(within(list()).getByRole("button", { name: "Mostrar todos" }));
    await waitFor(() => expect(symbols()).toHaveLength(count));
    const everyone = symbols();
    expect(everyone.slice(0, 30)).toEqual(first);
    expect(everyone).toEqual([...everyone].sort((a, b) => a.localeCompare(b, "pt-BR")));
  }, 20_000);

  it("a lista comprida aparece de 30 em 30, com a conta e o foco na primeira linha nova", async () => {
    const { user } = await open(`${PATH}?ver=todos&grupo=acoes`);
    const count = total();
    const more = (left: number) => within(list()).getByRole("button", { name: `Mostrar mais 30 · faltam ${left}` });
    expect(rowsOf(list())).toHaveLength(30);
    expect(within(list()).getByRole("table", { name: /: os 30 primeiros da ordem/ })).toBeInTheDocument();
    await user.click(more(count - 30));
    await waitFor(() => expect(rowsOf(list())).toHaveLength(60));
    expect(within(rowsOf(list())[30] as HTMLElement).getByRole("link")).toHaveFocus();
    expect(more(count - 60)).toBeInTheDocument();
  }, 20_000);

  it("filtro, ordem e período voltam a lista ao começo", async () => {
    const { user } = await open(`${PATH}?ver=todos&grupo=acoes`);
    const button = (name: string | RegExp) => within(list()).getByRole("button", { name });
    const gestures: ReadonlyArray<[string, () => Promise<void>]> = [
      ["ordem", () => user.click(button(/^Ativo/))],
      ["filtro", () => user.click(button(/^Quedas · /))],
      ["período", () => user.click(button("5 pregões"))],
    ];
    for (const [name, gesture] of gestures) {
      await user.click(button(/^Mostrar mais 30/));
      await waitFor(() => expect(rowsOf(list()), name).toHaveLength(60));
      await gesture();
      await waitFor(() => expect(rowsOf(list()), name).toHaveLength(30));
    }
  }, 30_000);

  it("no celular, de 15 em 15", async () => {
    const narrow = (query: string) => ({ matches: query === "(max-width: 640px)", media: query, addEventListener: () => undefined, removeEventListener: () => undefined }) as unknown as MediaQueryList;
    vi.spyOn(window, "matchMedia").mockImplementation(narrow);
    await open(`${PATH}?ver=todos&grupo=acoes`);
    expect(rowsOf(list())).toHaveLength(15);
    expect(within(list()).getByRole("button", { name: `Mostrar mais 15 · faltam ${total() - 15}` })).toBeInTheDocument();
  }, 20_000);

  it("a lista que cabe não tem pé", async () => {
    await open(`${PATH}?meus=1&ver=todos`);
    expect(rowsOf(list()).length).toBeGreaterThan(1);
    expect(within(list()).queryByRole("button", { name: /^Mostrar/ })).toBeNull();
  });

  it("a ficha de leitura filtra, com a contagem dela", async () => {
    const { user } = await open();
    const chips = within(list()).getByRole("group", { name: "Filtrar por leitura" });
    const panic = within(chips).getByRole("button", { name: /^Pânico/ });
    const count = Number(/\d+/.exec(panic.textContent ?? "")?.[0]);
    await user.click(panic);
    expect(panic).toHaveAttribute("aria-pressed", "true");
    await waitFor(() => expect(rowsOf(list())).toHaveLength(count));
    for (const row of rowsOf(list())) expect(row).toHaveTextContent("Pânico");
    expect(list()).toHaveTextContent(/Os filtros deixaram \d+ de \d+\./);
  });

  it("altas, só os meus e o setor somam no endereço, e Limpar filtros tira tudo", async () => {
    const { user } = await open();
    await user.click(within(list()).getByRole("button", { name: /^Altas · / }));
    await user.click(within(list()).getByRole("button", { name: /^Todos · / }));
    await user.click(within(list()).getByRole("button", { name: /^Só os meus ativos/ }));
    await waitFor(() => expect(window.location.hash).toContain("meus=1"));
    expect(window.location.hash).toContain("lado=altas");
    expect(window.location.hash).toContain("ver=todos");
    for (const row of rowsOf(list())) expect(row).toHaveTextContent("na carteira");
    await user.click(within(list()).getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(window.location.hash).toBe(`#/${PATH}`));
  });

  it("voltar a Fora do comum solta as fichas que só existem em Todos", async () => {
    const { user } = await open(`${PATH}?ver=todos`);
    await user.click(within(list()).getByRole("button", { name: /^Dia comum/ }));
    await waitFor(() => expect(window.location.hash).toContain("leitura=common"));
    await user.click(within(list()).getByRole("button", { name: /^Fora do comum · / }));
    await waitFor(() => expect(window.location.hash).not.toContain("leitura"));
    expect(rowsOf(list()).length).toBeGreaterThan(0);
  });

  it("no período, a faixa de volume filtra; o grupo escolhido fica no aparelho", async () => {
    const { user } = await open(`${PATH}?periodo=20`);
    const bands = within(list()).getByRole("group", { name: "Filtrar pelo volume no período" });
    const above = within(bands).getByRole("button", { name: /^Acima/ });
    const count = Number(/\d+/.exec(above.textContent ?? "")?.[0]);
    await user.click(above);
    await waitFor(() => expect(total()).toBe(count));
    await user.click(screen.getByRole("button", { name: "FIIs" }));
    await waitFor(() => expect(answer()).toMatch(/FIIs/));
    expect(window.location.hash).not.toContain("grupo");
  });

  it("a busca procura em todas as leituras e, sem ninguém, diz o quê", async () => {
    const { user } = await open();
    const field = within(list()).getByRole("searchbox", { name: "Buscar papel" });
    await user.type(field, "alfa4");
    await waitFor(() => expect(symbols()).toEqual(["ALFA4"]));
    await user.clear(field);
    await user.type(field, "zzz");
    await waitFor(() => expect(list()).toHaveTextContent("Nenhum papel com “zzz” entre as ações, units e FIIs desse pregão."));
  });

  it("no período não há leitura: as fichas viram faixas de volume", async () => {
    const { user } = await open();
    await user.click(within(list()).getByRole("button", { name: "5 pregões" }));
    await waitFor(() => expect(within(list()).getByRole("group", { name: "Filtrar pelo volume no período" })).toBeInTheDocument());
    expect(within(list()).queryByRole("group", { name: "Filtrar por leitura" })).toBeNull();
    expect(list()).toHaveTextContent("No período não há Euforia nem Pânico: essas leituras são de um dia.");
  });

  it("o setor tocado abre a lista em Todos, só com ele", async () => {
    const { user } = await open();
    const [sector] = within(part("#movimentos-setores")).getAllByRole("button", { name: /Financeiro/ });
    if (!sector) throw new Error("Sem o setor Financeiro");
    await user.click(sector);
    await waitFor(() => expect(window.location.hash).toContain("setor=Financeiro"));
    expect(window.location.hash).toContain("ver=todos");
    expect(rowsOf(list()).length).toBeGreaterThan(1);
  });

  it("trocar de pregão pede o outro, escreve no endereço e fala a resposta", async () => {
    const { user } = await open();
    await user.click(screen.getByRole("button", { name: "Ver o pregão de 21/12" }));
    await waitFor(() => expect(answer()).toContain("21/12"));
    expect(movementRequests.market).toContain("2026-12-21");
    expect(window.location.hash).toContain("pregao=2026-12-21");
    expect(screen.getAllByRole("status").map((node) => node.textContent)).toContain(answer());
  });

  it("um link com outro pregão e outro grupo troca a página que já está aberta", async () => {
    await open();
    act(() => {
      window.location.hash = `#/${PATH}?pregao=2026-12-18&grupo=fiis`;
      window.dispatchEvent(new Event("hashchange"));
    });
    await waitFor(() => expect(answer()).toMatch(/FIIs .*18\/12/));
  });

  it("Só os meus: sem nenhum fora do comum, quantos foram olhados e o caminho para vê-los", async () => {
    setMovementScenario("meus-nenhum");
    const { user } = await open(`${PATH}?meus=1`);
    expect(list()).toHaveTextContent("Nenhum dos seus 9 ativos com leitura se mexeu fora do comum em 22/12.");
    expect(list()).toHaveTextContent("ficam fora desta leitura");
    await user.click(within(list()).getByRole("button", { name: "Ver os 9" }));
    await waitFor(() => expect(rowsOf(list()).length).toBeGreaterThan(0));
  });

  it("sem carteira, o filtro dos meus fica à vista, desligado e com o motivo", async () => {
    setMovementScenario("sem-carteira");
    await open();
    const mine = within(list()).getByRole("button", { name: /^Só os meus ativos/ });
    expect(mine).toBeDisabled();
    expect(mine).toHaveAccessibleDescription("Você ainda não tem ações nem FIIs na carteira.");
  });
});

describe("Movimentos: o dia em palavras", () => {
  const details = () => [...part("#movimentos-dia").querySelectorAll<HTMLElement>(".day-histogram__detail")];

  it("o volume diz que é o do papel do meio, e o termo leva a marca só no primeiro desenho", async () => {
    const { user } = await open();
    expect(details()).toHaveLength(2);
    for (const detail of details()) expect(detail).toHaveTextContent(/^Metade (subiu|caiu) [\d,]+% ou mais · volume do papel do meio: [\d,]+ vez(es)? o normal dele · alta forte com volume \d+%, queda \d+%$/);
    const terms = within(part("#movimentos-dia")).getAllByRole("button", { name: "volume do papel do meio" });
    expect(terms).toHaveLength(1);
    expect(details()[0]).toContainElement(terms[0] ?? null);
    await user.click(terms[0] as HTMLElement);
    expect(part("#movimentos-dia")).toHaveTextContent("um negócio enorme num papel só quase não mexe no número.");
  });

  it("o ⓘ fica colado na última palavra da frase dele", async () => {
    await open();
    for (const detail of details()) {
      const glue = within(detail).getByRole("button", { name: "O que é alta forte com volume" }).closest(".term-glue");
      expect(glue?.textContent).toMatch(/^\d+%$/);
    }
  });

  it("apontar uma coluna fala por cima do detalhe, que continua no lugar", async () => {
    await open();
    const [histogram] = [...part("#movimentos-dia").querySelectorAll<HTMLElement>(".day-histogram")];
    if (!histogram) throw new Error("Sem o desenho das ações");
    const slider = within(histogram).getByRole("slider");
    const text = histogram.querySelector(".day-histogram__text");
    expect(text).not.toHaveAttribute("data-away");
    act(() => slider.focus());
    const readout = histogram.querySelector(".day-histogram__readout");
    expect(readout).toHaveTextContent(/pap(el|éis) (subiu|subiram) 10% ou mais/);
    expect(slider).toHaveAttribute("aria-valuetext", readout?.textContent ?? "");
    expect(text).toHaveAttribute("data-away");
    expect(text).toHaveTextContent("volume do papel do meio");
    act(() => slider.blur());
    expect(histogram.querySelector(".day-histogram__readout")).toBeNull();
    expect(text).not.toHaveAttribute("data-away");
  });

  it("a legenda do desenho concorda: um papel caiu, dois caíram, e ninguém “ficou igual”", async () => {
    await open();
    for (const caption of part("#movimentos-dia").querySelectorAll("figcaption")) {
      expect(caption).toHaveTextContent(/papéis não mudaram de preço/);
      expect(caption).not.toHaveTextContent(/igual|papéis (caiu|subiu|não mudou)|1 papel (caíram|subiram|não mudaram)|(^|\. )Nenhum/);
    }
  });
});

describe("Movimentos: o volume por setor", () => {
  const NOTE = "Volume com “—”: menos de 5 papéis do setor têm um volume normal para comparar.";

  it("a coluna e o ⓘ do painel dizem que é o do papel do meio", async () => {
    const { user } = await open();
    const sectors = within(part("#movimentos-setores"));
    await user.click(sectors.getAllByRole("button", { name: "Volume" })[0] as HTMLElement);
    expect(part("#movimentos-setores")).toHaveTextContent("Volume do papel do meio");
    expect(sectors.getByRole("button", { name: "Como se calcula o número do setor" })).toBeInTheDocument();
    expect(part("#movimentos-setores")).not.toHaveTextContent(NOTE);
  });

  it("setor com variação e sem volume: o traço, com o motivo embaixo só do grupo dele", async () => {
    setMovementScenario("setor-sem-volume");
    await open();
    const [stocks, funds] = [...part("#movimentos-setores").querySelectorAll<HTMLElement>(".sector-moves__group")];
    const row = [...(stocks?.querySelectorAll("tbody tr") ?? [])].find((node) => node.textContent?.includes("Comunicações"));
    expect(row?.querySelector('td[data-label="Andou"]')).toHaveTextContent(/^[+−]\d+,\d{2}%$/);
    expect(row?.querySelector('td[data-label="Volume"]')).toHaveTextContent("—");
    // No celular, a linha do setor só perde o trecho do volume.
    expect(row?.querySelector(".sector-moves__line")).toHaveTextContent(/^(\d+|nenhum) fora do comum/);
    expect(stocks).toHaveTextContent(NOTE);
    expect(funds).not.toHaveTextContent(NOTE);
  });
});

describe("Movimentos: os setores no celular", () => {
  it("cada setor diz o volume e os fora do comum; as fortes, só quando há, sem o lado que é zero", async () => {
    setMovementScenario("extremo");
    await open();
    const lines = [...part("#movimentos-setores").querySelectorAll(".sector-moves__line")].map((line) => (line.textContent ?? "").trim());
    expect(lines.length).toBeGreaterThan(10);
    for (const line of lines) {
      expect(line).toMatch(/^volume [\d,]+ vez(es)? · (\d+|nenhum) fora do comum( · \d+ altas? fortes?)?( · \d+ quedas? fortes?)?$/);
      expect(line).not.toMatch(/(^|\D)0 (altas|quedas|fora)/);
    }
    expect(lines.some((line) => line.includes("queda"))).toBe(true);
  });
});

describe("Movimentos: os momentos", () => {
  it("em andamento, a página é a do último pregão e diz onde está o de hoje", async () => {
    setMovementScenario("andamento");
    await open();
    const moment = part(".movements-moment");
    expect(moment).toHaveTextContent("O pregão de hoje está em andamento: a leitura dele sai à noite.");
    expect(within(moment).getByRole("link", { name: "Carteira" })).toHaveAttribute("href", "#/carteira");
    expect(answer()).toContain("22/12");
  });

  it("no sábado, diz que pregão é este", async () => {
    setMovementScenario("sabado");
    await open();
    expect(document.querySelector(".movements-moment")).toHaveTextContent("Hoje não tem pregão (sábado). Este é o de sexta, 18/12.");
  });

  it("a primeira leitura mostra o progresso, sem lista e com a regra", async () => {
    setMovementScenario("primeiro-uso");
    renderApp(PATH);
    expect(await screen.findByText(/34 de 60 até agora/)).toBeInTheDocument();
    expect(document.getElementById("movimentos-papeis")).toBeNull();
    expect(document.getElementById("movimentos-leitura")).not.toBeNull();
  });

  it("ninguém fora do comum: a lista vazia diz, e Todos continua a um toque", async () => {
    setMovementScenario("ninguem");
    await open();
    expect(answer()).toMatch(/^Nenhum de \d+ papéis se mexeu fora do comum/);
    expect(within(list()).getAllByRole("button", { name: "Ver todos" }).length).toBeGreaterThan(0);
  });

  it("falhou: diz, tenta de novo e volta", async () => {
    failMovement({ market: true });
    const { user } = renderApp(PATH);
    const card = await screen.findByRole("alert");
    expect(card).toHaveTextContent("Não consegui carregar os movimentos");
    expect(within(card).queryByRole("button", { name: "Ver o último pregão" })).toBeNull();
    failMovement({ market: false });
    await user.click(within(card).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(document.getElementById("movimentos-papeis")).not.toBeNull());
  });

  it("um pregão que saiu dos 60 falha com a saída para o último", async () => {
    const { user } = renderApp(`${PATH}?pregao=2020-01-02`);
    const card = await screen.findByRole("alert");
    await user.click(within(card).getByRole("button", { name: "Ver o último pregão" }));
    await waitFor(() => expect(document.getElementById("movimentos-papeis")).not.toBeNull());
    expect(window.location.hash).not.toContain("pregao");
  });
});

describe("Movimentos: o que a tela diz", () => {
  it("em nenhum momento há palavra de juízo, de previsão ou de recomendação", async () => {
    for (const name of Object.keys(MOVEMENT_SCENARIOS) as Array<keyof typeof MOVEMENT_SCENARIOS>) {
      setMovementScenario(name);
      const { unmount } = renderApp(PATH);
      await waitFor(() => expect(document.getElementById("movimentos-leitura"), name).not.toBeNull());
      expect(offendingMovement(pageTexts()), name).toEqual([]);
      unmount();
    }
  }, 60_000);

  it("com o olho fechado, nenhum R$ com número e nenhuma seta", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    await open();
    const text = pageTexts().join(" ");
    expect(rowsOf(list()).length).toBeGreaterThan(0);
    expect(text).not.toMatch(/R\$\s*\d/);
    expect(text).not.toMatch(/[▲▼]/);
  });
});
