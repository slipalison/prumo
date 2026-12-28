import { renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { NewsItem } from "../../api/newsTypes";
import { newsCover, newsItem } from "../../test/newsHandlers";
import { FRONT_FILLERS, FRONT_SHOWN, pickFront } from "./frontNews";
import { useSteadyFront } from "./useSteadyFront";

const from = (items: NewsItem[]) => ({ items, readAt: Date.now() });
const story = (hoursAgo: number, slug: string, hasCover = false) =>
  newsItem(hoursAgo, `Título ${slug}`, "Veículo Alfa", [], slug, hasCover ? newsCover(slug) : null);
const list = (...slugs: string[]) => from(slugs.map((slug, index) => story(index + 1, slug)));
const slugs = (picked: ReturnType<typeof pickFront>[number] | undefined) => picked?.map((item) => item.url.split("/").at(-1));

describe("As matérias do Início", () => {
  it("até quatro por lista, na ordem em que chegam", () => {
    const [first] = pickFront([list("a", "b", "c", "d", "e")]);
    expect(slugs(first)).toEqual(["a", "b", "c", "d"]);
    expect(first).toHaveLength(FRONT_SHOWN);
  });

  it("a que já saiu numa lista não volta na seguinte, e a próxima ocupa o lugar", () => {
    const [own, follows, market] = pickFront([list("a", "b"), list("b", "c"), list("a", "c", "d")]);
    expect(slugs(own)).toEqual(["a", "b"]);
    expect(slugs(follows)).toEqual(["c"]);
    expect(slugs(market)).toEqual(["d"]);
  });

  it("a lista do mercado leva duas a mais, só ao lado de uma cheia", () => {
    const market = list("m", "n", "o", "p", "q", "r", "s");
    const [, , beside] = pickFront([list("a", "b", "c", "d"), list("e"), market], { filling: 2 });
    expect(beside).toHaveLength(FRONT_SHOWN + FRONT_FILLERS);
    const [, , alone] = pickFront([list("a", "b"), list("e"), market], { filling: 2 });
    expect(alone).toHaveLength(FRONT_SHOWN);
  });

  it("a mesma matéria por outro endereço, com o mesmo título e veículo, conta como repetida", () => {
    const direct = newsItem(1, "Bolsa fecha em alta", "Diário Fictício", [], "direta");
    const relayed = { ...newsItem(1, "BOLSA fecha em alta", "Diário Fictício", [], "de-outro-caminho") };
    const [, market] = pickFront([from([direct]), from([relayed])]);
    expect(market).toEqual([]);
  });

  it("uma lista espera as anteriores; a que falhou conta como vazia e não segura as outras", () => {
    expect(pickFront([null, list("a")])).toEqual([null, null]);
    const [own, follows] = pickFront([from([]), list("a")]);
    expect(own).toEqual([]);
    expect(slugs(follows)).toEqual(["a"]);
  });
});

describe("O destaque de cada lista", () => {
  it("é a mais nova com capa, e as compactas seguem da mais nova, sem ele", () => {
    const [own] = pickFront([from([story(1, "a"), story(2, "b"), story(3, "c", true), story(4, "d", true), story(5, "e")])]);
    expect(slugs(own)).toEqual(["c", "a", "b", "d"]);
  });

  it("a com capa sobe mesmo quando estava fora das quatro mais novas", () => {
    const [own] = pickFront([from([story(1, "a"), story(2, "b"), story(3, "c"), story(4, "d"), story(5, "e", true)])]);
    expect(slugs(own)).toEqual(["e", "a", "b", "c"]);
  });

  it.each([
    ["com capa há 23 horas passa na frente", 23, ["b", "a"]],
    ["com capa há 25 horas não: fica a mais nova", 25, ["a", "b"]],
  ])("%s", (_, hoursAgo, expected) => {
    const [own] = pickFront([from([story(1, "a"), story(hoursAgo, "b", true)])]);
    expect(slugs(own)).toEqual(expected);
  });

  it("sem nenhuma capa, é a mais nova", () => {
    const [own] = pickFront([list("a", "b", "c")]);
    expect(slugs(own)).toEqual(["a", "b", "c"]);
  });

  it("a capa que já saiu na lista de cima não vira destaque na de baixo", () => {
    const shared = story(2, "x", true);
    const [own, follows] = pickFront([from([shared]), from([story(1, "a"), shared, story(3, "b", true)])]);
    expect(slugs(own)).toEqual(["x"]);
    expect(slugs(follows)).toEqual(["b", "a"]);
  });
});

describe("O destaque numa atualização em segundo plano", () => {
  const front = (items: NewsItem[]) => renderHook(({ source }) => useSteadyFront([source], -1), { initialProps: { source: from(items) } });

  it("fica, mesmo que chegue outra com capa mais nova", () => {
    const { result, rerender } = front([story(1, "a"), story(2, "b", true)]);
    rerender({ source: from([story(0.1, "nova", true), story(1, "a"), story(2, "b", true)]) });
    expect(slugs(result.current[0])).toEqual(["b", "nova", "a"]);
  });

  it("troca quando sai da lista", () => {
    const { result, rerender } = front([story(1, "a"), story(2, "b", true)]);
    rerender({ source: from([story(0.1, "nova", true), story(1, "a")]) });
    expect(slugs(result.current[0])).toEqual(["nova", "a"]);
  });

  it("a mesma matéria por outro endereço continua sendo ele", () => {
    const { result, rerender } = front([story(1, "a"), story(2, "b", true)]);
    rerender({ source: from([story(1, "a"), { ...story(2, "b"), url: "https://noticias.example/materia/direto" }]) });
    expect(slugs(result.current[0])).toEqual(["direto", "a"]);
  });
});
