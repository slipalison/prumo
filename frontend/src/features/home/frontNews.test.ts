import { describe, expect, it } from "vitest";
import { newsItem } from "../../test/newsHandlers";
import { FRONT_FILLERS, FRONT_SHOWN, pickFront } from "./frontNews";

const list = (...slugs: string[]) => ({ items: slugs.map((slug, index) => newsItem(index + 1, `Título ${slug}`, "Veículo Alfa", [], slug)) });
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
    const [, , beside] = pickFront([list("a", "b", "c", "d"), list("e"), market], 2);
    expect(beside).toHaveLength(FRONT_SHOWN + FRONT_FILLERS);
    const [, , alone] = pickFront([list("a", "b"), list("e"), market], 2);
    expect(alone).toHaveLength(FRONT_SHOWN);
  });

  it("a mesma matéria por outro endereço, com o mesmo título e veículo, conta como repetida", () => {
    const direct = newsItem(1, "Bolsa fecha em alta", "Diário Fictício", [], "direta");
    const relayed = { ...newsItem(1, "BOLSA fecha em alta", "Diário Fictício", [], "de-outro-caminho") };
    const [, market] = pickFront([{ items: [direct] }, { items: [relayed] }]);
    expect(market).toEqual([]);
  });

  it("uma lista espera as anteriores; a que falhou conta como vazia e não segura as outras", () => {
    expect(pickFront([null, list("a")])).toEqual([null, null]);
    const [own, follows] = pickFront([{ items: [] }, list("a")]);
    expect(own).toEqual([]);
    expect(slugs(follows)).toEqual(["a"]);
  });
});
