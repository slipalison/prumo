import type { News, NewsItem } from "../../api/newsTypes";

/** Uma em destaque e três compactas. */
export const FRONT_SHOWN = 4;
/**
 * As compactas a mais da lista do mercado. As matérias dela não citam papel, e
 * sem essa linha a coluna fica mais curta que as duas ao lado: estas enchem o vão.
 */
export const FRONT_FILLERS = 2;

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
 * senão a matéria apareceria e sumiria. `null`: ainda não dá para decidir. A lista
 * de posição `filling` leva `FRONT_FILLERS` a mais se alguma antes dela está
 * cheia: ao lado de duas curtas, não há vão para encher.
 */
export function pickFront(sources: readonly FrontSource[], filling = -1): (NewsItem[] | null)[] {
  const shown = new Set<string>();
  let waiting = false;
  let isAnyFull = false;
  return sources.map((source, position) => {
    if (waiting || source === null) {
      waiting = true;
      return null;
    }
    const limit = position === filling && isAnyFull ? FRONT_SHOWN + FRONT_FILLERS : FRONT_SHOWN;
    const picked = source.items.filter((item) => !marksOf(item).some((mark) => shown.has(mark))).slice(0, limit);
    isAnyFull ||= picked.length === FRONT_SHOWN;
    for (const mark of picked.flatMap(marksOf)) shown.add(mark);
    return picked;
  });
}
