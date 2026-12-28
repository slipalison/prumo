import { fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AssetClass, ClassSummary } from "../../api/types";
import { Providers } from "../../app/Providers";
import { renderWithProviders, testClient } from "../../test/render";
import { ClassGoalPanel } from "./ClassGoalPanel";
import { classHeadingId } from "./useClassTrace";

const STORAGE_ID = "prumo.view.carteira.metas";
/** A chave do quadro antigo, das visões que saíram. */
const OLD_STORAGE_ID = "prumo.view.carteira.classes";

type Shares = Partial<Record<AssetClass, readonly [number, number]>>;

/** A carteira inventada do exemplo da especificação. */
const FAR: Shares = {
  fixed_income: [47, 25],
  br_stocks: [23, 20],
  br_reits: [13, 20],
  intl_stocks: [7, 24],
  us_reits: [4, 6],
  crypto: [6, 5],
};
const TITLE = "Renda Fixa está 22,0 p.p. acima da meta; Ações Internacionais, 17,0 p.p. abaixo";

const summaries = (shares: Shares): ClassSummary[] =>
  Object.entries(shares).map(([assetClass, [current, target]]) => ({
    asset_class: assetClass as AssetClass,
    current_value: current * 1000,
    current_percent: current,
    target_percent: target,
    asset_count: current > 0 ? 1 : 0,
  })) as ClassSummary[];

/** O quadro, com os títulos dos painéis das classes, que são o destino do toque. */
function open(shares: Shares, { withGoals = true, assetCount = 11 } = {}) {
  return renderWithProviders(
    <>
      <ClassGoalPanel classes={summaries(shares)} assetCount={assetCount} withGoals={withGoals} />
      {Object.keys(shares).map((assetClass) => (
        <h2 key={assetClass} id={classHeadingId(assetClass as AssetClass)} tabIndex={-1}>
          Painel de {assetClass}
        </h2>
      ))}
    </>,
  );
}

const panel = (name: string) => screen.getByRole("region", { name });
/** O que o leitor de tela ouve em cada célula, na ordem em que elas estão. */
const spoken = (region: HTMLElement) =>
  within(region)
    .getAllByRole("button", { name: /Ir para os ativos\.$/ })
    .map((cell) => cell.querySelector(".sr-only")?.textContent ?? "");
const marks = (region: HTMLElement, selector: string) => [...region.querySelectorAll(selector)].map((mark) => mark.getAttribute("data-class"));
const center = (region: HTMLElement) => region.querySelector(".goal-rings__center")?.textContent;
const showRings = async (user: ReturnType<typeof open>["user"]) => user.click(screen.getByRole("button", { name: "Anéis" }));

const scroll = vi.fn();
beforeEach(() => {
  scroll.mockClear();
  vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(scroll);
});
afterEach(() => vi.restoreAllMocks());

describe("o quadro da meta em Faixas", () => {
  it("abre primeiro: o título é a conclusão e o leitor de tela ouve uma classe por vez, inteira", () => {
    open(FAR);
    const region = panel(TITLE);
    expect(within(region).getByRole("button", { name: "Faixas", pressed: true })).toBeInTheDocument();
    expect(region).toHaveAccessibleDescription("Até 0,5 p.p. é na meta. Toque na classe para ver os ativos.");
    expect(within(region).getByRole("list", { name: "Cada classe contra a meta" })).toBeInTheDocument();
    expect(spoken(region)).toEqual([
      "Renda Fixa, 47,0% da carteira, meta 25,0%, 22,0 p.p. acima. Ir para os ativos.",
      "Ações Nacionais, 23,0% da carteira, meta 20,0%, 3,0 p.p. acima. Ir para os ativos.",
      "Criptomoedas, 6,0% da carteira, meta 5,0%, 1,0 p.p. acima. Ir para os ativos.",
      "REITs, 4,0% da carteira, meta 6,0%, 2,0 p.p. abaixo. Ir para os ativos.",
      "Fundos Imobiliários, 13,0% da carteira, meta 20,0%, 7,0 p.p. abaixo. Ir para os ativos.",
      "Ações Internacionais, 7,0% da carteira, meta 24,0%, 17,0 p.p. abaixo. Ir para os ativos.",
    ]);
  });

  it("o desenho tem as duas faixas e uma fita por classe, e fica fora do que o leitor de tela lê", () => {
    open(FAR);
    const drawing = panel(TITLE).querySelector<HTMLElement>(".goal-bands__drawing");
    expect(drawing).toHaveAttribute("aria-hidden", "true");
    for (const mark of [".goal-band--today", ".goal-band--goal", ".goal-ribbon"]) expect(marks(drawing as HTMLElement, mark)).toHaveLength(6);
    expect(marks(drawing as HTMLElement, ".goal-ribbon.is-lead")).toEqual(["fixed_income", "intl_stocks"]);
  });

  it("nada de setas nem de cor de bom ou ruim: acima e abaixo são palavras", () => {
    open(FAR);
    expect(panel(TITLE).textContent).not.toMatch(/[▲▼↑↓]/);
  });

  it("o ⓘ ao lado do título ensina a ler o desenho da visão aberta", async () => {
    const { user } = open(FAR);
    await user.click(screen.getByRole("button", { name: "Como ler o desenho" }));
    expect(screen.getByText(/A inclinação da fita não quer dizer nada/)).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await showRings(user);
    await user.click(screen.getByRole("button", { name: "Como ler o desenho" }));
    expect(screen.getByText(/A distância da meta, no centro, é quanto da carteira/)).toBeInTheDocument();
  });

  it("meta zero com dinheiro e meta com nada dentro: a fita existe, e só um dos lados tem faixa", () => {
    open({ fixed_income: [97, 80], crypto: [3, 0], us_reits: [0, 20] });
    const region = panel("REITs está 20,0 p.p. abaixo da meta; Renda Fixa, 17,0 p.p. acima");
    expect(marks(region, ".goal-band--today")).toEqual(["fixed_income", "crypto"]);
    expect(marks(region, ".goal-band--goal")).toEqual(["fixed_income", "us_reits"]);
    expect(marks(region, ".goal-ribbon")).toEqual(["fixed_income", "crypto", "us_reits"]);
  });
});

describe("o quadro da meta em Anéis", () => {
  it("diz os mesmos nomes e números, da mais longe para a mais perto, com a distância da carteira no centro", async () => {
    const { user } = open(FAR);
    const bands = spoken(panel(TITLE));
    await showRings(user);
    const region = panel(TITLE);
    expect(region).toHaveAccessibleDescription(
      "11 ativos; hoje por fora, meta por dentro; até 0,5 p.p. é na meta. Toque na classe para ver os ativos.",
    );
    const rings = spoken(region);
    expect([...rings].sort()).toEqual([...bands].sort());
    expect(rings.map((text) => text.split(",")[0])).toEqual([
      "Renda Fixa",
      "Ações Internacionais",
      "Fundos Imobiliários",
      "Ações Nacionais",
      "REITs",
      "Criptomoedas",
    ]);
    await vi.waitFor(() => expect(center(region)).toBe("26,0 p.p.distância da meta"));
    // O nome é o do glossário, com a explicação a um toque.
    await user.click(within(region).getByRole("button", { name: "distância da meta" }));
    expect(region.querySelector(".goal-rings__center output")).not.toBeEmptyDOMElement();
  });

  it("os anéis seguem o tamanho; classe sem meta fica só por fora, e classe vazia, só por dentro", async () => {
    const { user } = open({ crypto: [3, 0], us_reits: [0, 20], fixed_income: [97, 80] });
    await showRings(user);
    const region = screen.getAllByRole("region")[0] as HTMLElement;
    expect(marks(region, ".goal-ring:not(.goal-ring--goal)")).toEqual(["fixed_income", "crypto"]);
    expect(marks(region, ".goal-ring--goal")).toEqual(["fixed_income", "us_reits"]);
  });

  it("a classe apontada toma o centro e, ao sair, volta o total", async () => {
    const { user } = open(FAR);
    await showRings(user);
    const region = panel(TITLE);
    const cell = within(region).getByRole("button", { name: /^Fundos Imobiliários/ });
    await user.hover(cell);
    expect(center(region)).toBe("FIIs13,0%de 20,0%");
    expect(region.querySelector(".goal-rings__center")).toHaveAttribute("aria-hidden", "true");
    await user.unhover(cell);
    expect(center(region)).toContain("distância da meta");

    // Pelo desenho é igual, e o miolo não é de classe nenhuma.
    fireEvent.pointerOver(region.querySelector('.goal-ring[data-class="crypto"]') as Element);
    expect(center(region)).toBe("Cripto6,0%de 5,0%");
    fireEvent.pointerOver(region.querySelector(".goal-rings__hole") as Element);
    expect(center(region)).toContain("distância da meta");
  });

  it("tudo na meta: o centro diz isso, sem número que contradiga o título", async () => {
    const { user } = open({ fixed_income: [50.3, 50], br_stocks: [29.8, 30], crypto: [19.9, 20] });
    await showRings(user);
    const region = panel("Todas as classes estão na meta");
    expect(center(region)).toBe("na meta");
    expect(within(region).getAllByText("na meta", { selector: ".goal-cell__value" })).toHaveLength(3);
  });

  it("carteira sem valor, com metas: o anel de fora vazio, e nas Faixas o mesmo em palavras", async () => {
    const { user } = open({ fixed_income: [0, 60], crypto: [0, 40] });
    expect(screen.getByText("Nenhum valor ainda")).toBeInTheDocument();
    expect(document.querySelector(".goal-ribbon")).toBeNull();
    await showRings(user);
    const region = screen.getAllByRole("region")[0] as HTMLElement;
    expect(center(region)).toBe("sem valor");
    expect(marks(region, ".goal-ring:not(.goal-ring--goal)")).toEqual([]);
    expect(region.querySelectorAll(".goal-ring--empty")).toHaveLength(2);
  });
});

describe("tocar numa classe leva aos ativos dela", () => {
  it("pelo clique e pelo teclado na célula, com o foco no título do painel", async () => {
    const { user } = open(FAR);
    await user.click(screen.getByRole("button", { name: /^Criptomoedas/ }));
    expect(screen.getByRole("heading", { name: "Painel de crypto" })).toHaveFocus();
    expect(scroll).toHaveBeenCalledTimes(1);

    screen.getByRole("button", { name: /^REITs/ }).focus();
    await user.keyboard("{Enter}");
    expect(screen.getByRole("heading", { name: "Painel de us_reits" })).toHaveFocus();
  });

  it("e pelo desenho, nas duas visões; fora de uma classe, nada acontece", async () => {
    const { user } = open(FAR);
    fireEvent.click(document.querySelector('.goal-ribbon[data-class="br_reits"]') as Element);
    expect(screen.getByRole("heading", { name: "Painel de br_reits" })).toHaveFocus();
    await showRings(user);
    scroll.mockClear();
    fireEvent.click(document.querySelector(".goal-rings__hole") as Element);
    expect(scroll).not.toHaveBeenCalled();
    fireEvent.click(document.querySelector('.goal-ring--goal[data-class="br_stocks"]') as Element);
    expect(screen.getByRole("heading", { name: "Painel de br_stocks" })).toHaveFocus();
  });

  it("a ordem espera enquanto alguém aponta: o preço ao vivo não tira o alvo do lugar", async () => {
    const client = testClient();
    const { user, rerender } = renderWithProviders(<ClassGoalPanel classes={summaries(FAR)} assetCount={11} />, client);
    const order = () => marks(document.body, ".goal-band--goal");
    const before = order();
    expect(before.slice(2, 4)).toEqual(["crypto", "us_reits"]);

    const cell = screen.getByRole("button", { name: /^REITs/ });
    await user.hover(cell);
    // Os preços mudam: agora REITs passa à frente de Criptomoedas.
    rerender(
      <Providers client={client}>
        <ClassGoalPanel classes={summaries({ ...FAR, us_reits: [7, 6], crypto: [3, 5] })} assetCount={11} />
      </Providers>,
    );
    expect(order()).toEqual(before);
    expect(screen.getByRole("button", { name: /^REITs/ })).toHaveTextContent("1,0 p.p. acima");
    await user.unhover(cell);
    expect(order().slice(2, 4)).toEqual(["us_reits", "crypto"]);
  });
});

describe("a visão lembrada", () => {
  it("fica no aparelho, e a do quadro antigo não vale mais", async () => {
    window.localStorage.setItem(OLD_STORAGE_ID, "donut");
    const first = open(FAR);
    expect(screen.getByRole("button", { name: "Faixas", pressed: true })).toBeInTheDocument();
    await showRings(first.user);
    expect(window.localStorage.getItem(STORAGE_ID)).toBe("rings");
    first.unmount();

    open(FAR);
    expect(screen.getByRole("button", { name: "Anéis", pressed: true })).toBeInTheDocument();
  });

  it("uma visão que não existe abre em Faixas", () => {
    window.localStorage.setItem(STORAGE_ID, "bars");
    open(FAR);
    expect(screen.getByRole("button", { name: "Faixas", pressed: true })).toBeInTheDocument();
  });
});

describe("sem metas", () => {
  const SHARE_TITLE = "Renda Fixa é 47,0% da carteira";
  const PLAIN: Shares = { crypto: [3, 0], br_stocks: [50, 0], fixed_income: [47, 0] };

  it("a carteira sem metas: só a divisão de hoje, e o convite no lugar da faixa que falta", async () => {
    const { user } = open({ ...PLAIN, fixed_income: [47, 0], br_stocks: [30, 0], br_reits: [20, 0] });
    const region = panel(SHARE_TITLE);
    expect(region).toHaveAccessibleDescription("Parte de cada classe no patrimônio. Toque na classe para ver os ativos.");
    expect(within(region).getByRole("link", { name: "Definir as metas" })).toHaveAttribute("href", "#/ajustes/metas");
    expect(within(region).getByRole("list", { name: "A parte de cada classe" })).toBeInTheDocument();
    expect(spoken(region)[0]).toBe("Renda Fixa, 47,0% da carteira. Ir para os ativos.");
    expect(region.querySelector(".goal-ribbon")).toBeNull();
    expect(within(region).queryByText("Meta")).toBeNull();
    expect(within(region).queryByRole("button", { name: "Como ler o desenho" })).toBeNull();

    await showRings(user);
    expect(center(panel(SHARE_TITLE))).toBe("11ativos");
    expect(marks(panel(SHARE_TITLE), ".goal-ring--goal")).toEqual([]);
    expect(region.querySelectorAll(".goal-ring--empty")).toHaveLength(2);
  });

  it("em Todas, a meta de cada carteira não aparece, nem o convite para definir", async () => {
    const { user } = open(FAR, { withGoals: false, assetCount: 1 });
    const region = panel(SHARE_TITLE);
    expect(within(region).queryByRole("link")).toBeNull();
    expect(region.textContent).not.toMatch(/meta/i);
    await showRings(user);
    expect(center(region)).toBe("1ativo");
    expect(region.querySelector(".goal-ring--goal, .goal-ring--empty")).toBeNull();
  });
});

describe("quando não há o que comparar", () => {
  it.each([
    ["na meta", [100, 100], "Todas as classes estão na meta", "Renda Fixa, 100,0% da carteira, meta 100,0%, na meta. Ir para os ativos."],
    ["sem meta", [100, 0], "Renda Fixa é 100,0% da carteira", "Renda Fixa, 100,0% da carteira. Ir para os ativos."],
  ] as const)("uma classe só, %s: a célula diz tudo, sem desenho nem seletor", (_, share, title, text) => {
    window.localStorage.setItem(STORAGE_ID, "rings");
    open({ fixed_income: share });
    const region = panel(title);
    expect(spoken(region)).toEqual([text]);
    expect(region.querySelector("svg")).toBeNull();
    expect(within(region).queryByRole("group", { name: "Ver a carteira por classe como" })).toBeNull();
    // A escolha guardada continua a da pessoa.
    expect(window.localStorage.getItem(STORAGE_ID)).toBe("rings");
  });

  it("o dinheiro numa classe só, com meta em outras: as duas visões valem", async () => {
    const { user } = open({ fixed_income: [100, 40], br_stocks: [0, 60] });
    expect(marks(document.body, ".goal-ribbon")).toEqual(["fixed_income", "br_stocks"]);
    await showRings(user);
    expect(marks(document.body, ".goal-ring:not(.goal-ring--goal)")).toEqual(["fixed_income"]);
    expect(marks(document.body, ".goal-ring--goal")).toEqual(["fixed_income", "br_stocks"]);
  });

  it("sete classes: nenhuma fica sem nome", () => {
    open({ ...FAR, fixed_income: [41, 20], intl_fixed_income: [6, 5] });
    expect(screen.getAllByRole("button", { name: /Ir para os ativos/ })).toHaveLength(7);
    expect(screen.getByRole("list", { name: "Cada classe contra a meta" })).toHaveAttribute("data-count", "7");
  });
});
