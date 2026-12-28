import type { News, NewsItem } from "../../api/newsTypes";

/** Uma em destaque e três compactas. */
export const FRONT_SHOWN = 4;
/**
 * As compactas a mais da lista do mercado. As matérias dela não citam papel, e
 * sem essa linha a coluna fica mais curta que as duas ao lado: estas enchem o vão.
 */
export const FRONT_FILLERS = 2;

/** Até quando uma matéria com capa ainda passa na frente de uma mais nova sem capa. */
const LEAD_WINDOW_MS = 24 * 3_600_000;

/**
 * Uma lista a escolher: as matérias, da mais nova para a mais velha, e a hora em
 * que a resposta chegou; `null` enquanto não chega. A que falhou conta como vazia.
 */
export type FrontSource = (Pick<News, "items"> & { readAt: number }) | null;

/**
 * Por onde uma matéria se reconhece em outra lista: o endereço, ou o título e o
 * veículo (a mesma matéria pode chegar por um caminho com o endereço direto e,
 * por outro, com o do Google).
 */
function marksOf({ url, title, outlet }: NewsItem): string[] {
  return [url, `${title}|${outlet ?? ""}`.toLocaleLowerCase("pt-BR")];
}

/**
 * O destaque: a mais nova com capa das últimas 24 horas; sem nenhuma, a mais
 * nova. O que já estava em destaque (`kept`) fica enquanto está na lista: uma
 * atualização em segundo plano não troca o cartão grande embaixo do dedo.
 */
function leadOf(items: readonly NewsItem[], readAt: number, kept: NewsItem | null): NewsItem | undefined {
  if (kept !== null) {
    const marks = marksOf(kept);
    const same = items.find((item) => marksOf(item).some((mark) => marks.includes(mark)));
    if (same) return same;
  }
  const isFresh = (item: NewsItem) => readAt - Date.parse(item.published_at) <= LEAD_WINDOW_MS;
  return items.find((item) => item.cover !== null && isFresh(item)) ?? items[0];
}

type FrontRules = {
  /** A posição da lista que leva `FRONT_FILLERS` a mais se alguma antes dela está cheia: ao lado de duas curtas, não há vão para encher. */
  filling?: number;
  /** O destaque de agora de cada lista, na posição dela. */
  leads?: readonly (NewsItem | null)[];
};

/**
 * As matérias de cada lista, o destaque primeiro e as outras da mais nova para a
 * mais velha, na prioridade em que as listas vêm: a que já saiu numa não volta na
 * seguinte. Uma lista só se decide depois das anteriores: senão a matéria
 * apareceria e sumiria. `null`: ainda não dá para decidir.
 */
export function pickFront(sources: readonly FrontSource[], { filling = -1, leads = [] }: FrontRules = {}): (NewsItem[] | null)[] {
  const shown = new Set<string>();
  let waiting = false;
  let isAnyFull = false;
  return sources.map((source, position) => {
    if (waiting || source === null) {
      waiting = true;
      return null;
    }
    const limit = position === filling && isAnyFull ? FRONT_SHOWN + FRONT_FILLERS : FRONT_SHOWN;
    const left = source.items.filter((item) => !marksOf(item).some((mark) => shown.has(mark)));
    const lead = leadOf(left, source.readAt, leads[position] ?? null);
    const picked = lead ? [lead, ...left.filter((item) => item !== lead).slice(0, limit - 1)] : [];
    isAnyFull ||= picked.length === FRONT_SHOWN;
    for (const mark of picked.flatMap(marksOf)) shown.add(mark);
    return picked;
  });
}
