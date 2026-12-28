import type { News, NewsItem } from "../../api/newsTypes";

/** Uma em destaque e três compactas. */
export const FRONT_SHOWN = 4;

/** Uma lista a escolher: as matérias, ou `null` enquanto a resposta não chega. A que falhou conta como vazia. */
export type FrontSource = Pick<News, "items"> | null;

/**
 * Por onde uma matéria se reconhece em outra lista: o endereço, ou o título e o
 * veículo (a mesma matéria pode chegar por um caminho com o endereço direto e,
 * por outro, com o do Google).
 */
function marksOf({ url, title, outlet }: NewsItem): string[] {
  return [url, `${title}|${outlet ?? ""}`.toLocaleLowerCase("pt-BR")];
}

/**
 * As matérias de cada lista, na prioridade em que as listas vêm: a que já saiu
 * numa não volta na seguinte. Uma lista só se decide depois das anteriores:
 * senão a matéria apareceria e sumiria. `null`: ainda não dá para decidir.
 */
export function pickFront(sources: readonly FrontSource[]): (NewsItem[] | null)[] {
  const shown = new Set<string>();
  let waiting = false;
  return sources.map((source) => {
    if (waiting || source === null) {
      waiting = true;
      return null;
    }
    const picked = source.items.filter((item) => !marksOf(item).some((mark) => shown.has(mark))).slice(0, FRONT_SHOWN);
    for (const mark of picked.flatMap(marksOf)) shown.add(mark);
    return picked;
  });
}
