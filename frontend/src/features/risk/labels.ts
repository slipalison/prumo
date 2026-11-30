/** De que lado da marca o nome fica. */
export type Side = "right" | "left" | "top" | "bottom";

/** Uma marca do gráfico, em pixels do desenho. */
export type Mark = {
  key: string;
  label: string;
  kind: "asset" | "portfolio" | "benchmark";
  /** Peso na carteira (só os ativos): o maior escolhe o lugar primeiro. */
  weight?: number;
  /**
   * `true`: destaque, leva o nome sempre (pode passar por cima de uma bolha);
   * `false`: a marca só ocupa o lugar (o nome dela não aparece à vista).
   * Padrão: leva o nome se couber.
   */
  named?: boolean;
  cx: number;
  cy: number;
  r: number;
};

/** Um retângulo em pixels do desenho. */
export type Box = { x0: number; y0: number; x1: number; y1: number };

/**
 * Onde o nome ficou. Colado na marca, `side` diz o lado (o CSS posiciona); longe
 * dela, `leader` é o fio da borda da marca até o nome, e `box` é onde o nome
 * mora (o texto começa em `box.x0` e fica centrado na altura).
 */
export type Spot = {
  side: Side;
  box: Box;
  leader?: { x1: number; y1: number; x2: number; y2: number };
};

type Options = {
  /**
   * Com fio: quem não cabe colado na marca procura lugar mais longe, ligado a
   * ela por um fio, e todo ativo que não é `named: false` tenta levar o nome.
   */
  leaders?: boolean;
};

/** O rótulo: 12 px, seminegrito (≈ 7 px por letra), 16 px de altura. */
const LABEL_H = 16;
const CHAR_W = 7;
/** A folga entre o fio e o nome, e entre a marca e o nome colado. */
const GAP = 4;
/** Distâncias (além do raio) e direções em que o nome com fio é procurado. */
const RINGS = [12, 22, 34, 48, 64, 82, 104, 130, 160, 200];
const DIRECTIONS = 24;

const overlaps = (a: Box, b: Box) => a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;

/** Se o segmento de (x1, y1) a (x2, y2) corta o retângulo (Liang–Barsky). */
function crosses(x1: number, y1: number, x2: number, y2: number, box: Box): boolean {
  const dx = x2 - x1;
  const dy = y2 - y1;
  let t0 = 0;
  let t1 = 1;
  const edges: Array<[number, number]> = [
    [-dx, x1 - box.x0],
    [dx, box.x1 - x1],
    [-dy, y1 - box.y0],
    [dy, box.y1 - y1],
  ];
  for (const [p, q] of edges) {
    if (p === 0) {
      if (q < 0) return false;
      continue;
    }
    const t = q / p;
    if (p < 0) t0 = Math.max(t0, t);
    else t1 = Math.min(t1, t);
    if (t0 > t1) return false;
  }
  return true;
}

/** A ordem de escolha do lugar do nome: a carteira, o Ibovespa, os destaques e então os ativos. */
function rank(mark: Mark): number {
  if (mark.kind === "portfolio") return 0;
  if (mark.kind === "benchmark") return 1;
  return mark.named === true ? 2 : 3;
}

const boxOf = ({ cx, cy, r }: Mark): Box => ({ x0: cx - r, y0: cy - r, x1: cx + r, y1: cy + r });

/** As quatro posições coladas na marca: direita, esquerda, em cima e embaixo. */
function besideOptions({ cx, cy, r }: Mark, w: number): Array<[Side, Box]> {
  return [
    ["right", { x0: cx + r + GAP, y0: cy - LABEL_H / 2, x1: cx + r + GAP + w, y1: cy + LABEL_H / 2 }],
    ["left", { x0: cx - r - GAP - w, y0: cy - LABEL_H / 2, x1: cx - r - GAP, y1: cy + LABEL_H / 2 }],
    ["top", { x0: cx - w / 2, y0: cy - r - 2 - LABEL_H, x1: cx + w / 2, y1: cy - r - 2 }],
    ["bottom", { x0: cx - w / 2, y0: cy + r + 2, x1: cx + w / 2, y1: cy + r + 2 + LABEL_H }],
  ];
}

/**
 * As posições com fio, da mais perto para a mais longe: em cada distância,
 * as direções começam pela direita e alternam em volta. O nome fica do lado
 * para onde o fio aponta (à direita do fim do fio quando ele vai para a
 * direita, à esquerda quando vai para a esquerda, centrado quando sobe ou
 * desce).
 */
function leaderOptions({ cx, cy, r }: Mark, w: number): Spot[] {
  // Direita, esquerda, e então se afastando da horizontal dos dois lados
  // (o nome é largo e baixo: perto da horizontal ele encosta menos).
  const unit = (2 * Math.PI) / DIRECTIONS;
  const angles: number[] = [];
  for (let step = 0; step <= DIRECTIONS / 4; step += 1) {
    const around = step === 0 ? [0] : [step, -step];
    for (const k of around) angles.push(k * unit, Math.PI - k * unit);
  }
  const spots: Spot[] = [];
  for (const ring of RINGS) {
    for (const angle of angles) {
      const cos = Math.cos(angle);
      const sin = Math.sin(angle);
      const x1 = cx + r * cos;
      const y1 = cy + r * sin;
      const x2 = cx + (r + ring) * cos;
      const y2 = cy + (r + ring) * sin;
      let box: Box;
      let side: Side;
      if (cos > 0.35) {
        side = "right";
        box = { x0: x2 + GAP, y0: y2 - LABEL_H / 2, x1: x2 + GAP + w, y1: y2 + LABEL_H / 2 };
      } else if (cos < -0.35) {
        side = "left";
        box = { x0: x2 - GAP - w, y0: y2 - LABEL_H / 2, x1: x2 - GAP, y1: y2 + LABEL_H / 2 };
      } else if (sin < 0) {
        side = "top";
        box = { x0: x2 - w / 2, y0: y2 - LABEL_H, x1: x2 + w / 2, y1: y2 };
      } else {
        side = "bottom";
        box = { x0: x2 - w / 2, y0: y2, x1: x2 + w / 2, y1: y2 + LABEL_H };
      }
      spots.push({ side, box, leader: { x1, y1, x2, y2 } });
    }
  }
  return spots;
}

/**
 * Onde vai o nome de cada marca, sem encostar em outro nome: a carteira e o
 * Ibovespa primeiro, depois os destaques e então os outros ativos, do maior
 * peso para o menor. Cada um tenta colado à direita, à esquerda, em cima e
 * embaixo, sem sair do desenho e sem cobrir outra marca.
 *
 * - A carteira, o Ibovespa e os destaques (`named: true`) sempre levam o nome:
 *   sem lugar livre, ele pode passar por cima de uma bolha (nunca de outro
 *   nome, e o de um ativo nunca da carteira nem do Ibovespa).
 * - Sem fio (padrão), o outro ativo que não cabe colado fica sem nome à vista
 *   (aparece no ponteiro e está na tabela por ativo).
 * - Com fio (`leaders`), os outros ativos vão em rodadas: primeiro todos os
 *   que cabem colados; depois, quem sobrou procura um lugar livre mais longe,
 *   ligado à marca por um fio que não corta outro nome; por fim, quem ainda
 *   sobrou aceita passar por cima de uma bolha. Só fica sem nome quem não acha
 *   lugar nem assim, ou quem é `named: false`.
 */
export function placeLabels(marks: Mark[], width: number, height: number, options: Options = {}): Map<string, Spot> {
  const placed = new Map<string, Spot>();
  const labels: Box[] = [];
  const leaders: Array<NonNullable<Spot["leader"]>> = [];
  const order = marks
    .filter((mark) => mark.kind !== "asset" || mark.named !== false)
    .sort((a, b) => rank(a) - rank(b) || (b.weight ?? 0) - (a.weight ?? 0));
  const inside = (box: Box) =>
    box.x0 >= 0 && box.x1 <= width && box.y0 >= -LABEL_H / 2 && box.y1 <= height + LABEL_H / 2;
  // O nome novo não passa por cima de um fio já desenhado.
  const cutsLeader = (box: Box) => leaders.some((l) => crosses(l.x1, l.y1, l.x2, l.y2, box));

  type Kind = "beside" | "far";
  type Rule = "free" | "loose";
  /** Tenta pôr o nome da marca, na ordem das tentativas; devolve se conseguiu. */
  const tryPlace = (mark: Mark, tries: Array<[Kind, Rule]>): boolean => {
    const w = mark.label.length * CHAR_W + 2;
    const others = marks.filter((other) => other !== mark);
    const bubbles = others.map(boxOf);
    // Por cima de uma bolha, sim; o nome de um ativo nunca por cima da carteira nem do Ibovespa.
    const references = others.filter((other) => other.kind !== "asset").map(boxOf);
    const blocked = mark.kind === "asset" ? [...labels, ...references] : labels;
    // O fio não corta outro nome (nem, o de um ativo, a carteira e o Ibovespa).
    const clearLeader = (spot: Spot) =>
      !spot.leader || !blocked.some((wall) => crosses(spot.leader?.x1 ?? 0, spot.leader?.y1 ?? 0, spot.leader?.x2 ?? 0, spot.leader?.y2 ?? 0, wall));
    const tests: Record<Rule, (spot: Spot) => boolean> = {
      free: (spot) =>
        inside(spot.box) &&
        !cutsLeader(spot.box) &&
        !labels.some((o) => overlaps(spot.box, o)) &&
        !bubbles.some((o) => overlaps(spot.box, o)) &&
        clearLeader(spot),
      loose: (spot) => inside(spot.box) && !cutsLeader(spot.box) && !blocked.some((o) => overlaps(spot.box, o)) && clearLeader(spot),
    };
    const lists: Record<Kind, () => Spot[]> = {
      beside: () => besideOptions(mark, w).map(([side, box]) => ({ side, box })),
      far: () => (options.leaders ? leaderOptions(mark, w) : []),
    };
    for (const [kind, rule] of tries) {
      const fit = lists[kind]().find(tests[rule]);
      if (fit) {
        placed.set(mark.key, fit);
        labels.push(fit.box);
        if (fit.leader) leaders.push(fit.leader);
        return true;
      }
    }
    return false;
  };

  // A carteira e o Ibovespa preferem o nome colado, mesmo por cima de uma bolha, a um fio.
  for (const mark of order.filter((m) => m.kind !== "asset")) {
    tryPlace(mark, [["beside", "free"], ["beside", "loose"], ["far", "free"], ["far", "loose"]]);
  }
  // Os destaques: livre antes de cobrir uma bolha, um de cada vez.
  for (const mark of order.filter((m) => m.kind === "asset" && m.named === true)) {
    tryPlace(mark, [["beside", "free"], ["far", "free"], ["beside", "loose"], ["far", "loose"]]);
  }
  // Os outros, em rodadas. Com fio, quem está cercado de bolhas (nenhum lado
  // livre delas) vai primeiro, enquanto o caminho para fora ainda não tem
  // nome no meio; depois, todos os que cabem colados; depois, com fio; por
  // fim, por cima de uma bolha.
  let rest = order.filter((m) => m.kind === "asset" && m.named !== true);
  if (options.leaders) {
    const boxed = (mark: Mark) => {
      const w = mark.label.length * CHAR_W + 2;
      const bubbles = marks.filter((other) => other !== mark).map(boxOf);
      return besideOptions(mark, w).every(([, box]) => !inside(box) || bubbles.some((o) => overlaps(box, o)));
    };
    const cornered = new Set(rest.filter(boxed));
    for (const mark of cornered) if (tryPlace(mark, [["far", "free"]])) rest = rest.filter((m) => m !== mark);
  }
  const rounds: Array<Array<[Kind, Rule]>> = options.leaders
    ? [[["beside", "free"]], [["far", "free"]], [["beside", "loose"], ["far", "loose"]]]
    : [[["beside", "free"]]];
  for (const round of rounds) {
    rest = rest.filter((mark) => !tryPlace(mark, round));
  }
  return placed;
}
