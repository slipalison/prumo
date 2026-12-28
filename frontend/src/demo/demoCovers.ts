/*
 * As capas da demonstração: fotos de mentira, desenhadas por código em SVG (uma
 * cidade, um porto, um parque eólico, um pregão, uma fábrica e um prédio
 * público), com as cores tiradas do nome da matéria. Nenhuma imagem de fora e
 * nenhuma marca de ninguém: servem para olhar o cartão com foto de verdade.
 */

type Palette = { sky: string; low: string; near: string; far: string; light: string };

const DUSK: Palette = { sky: "#1d2b53", low: "#f08a5d", near: "#0f1730", far: "#34406e", light: "#ffd9a0" };

const PALETTES: readonly Palette[] = [
  DUSK,
  { sky: "#3a7ca5", low: "#d9e8f0", near: "#16425b", far: "#81a9c4", light: "#ffffff" },
  { sky: "#40513b", low: "#e5d9b6", near: "#24331f", far: "#7a9a6b", light: "#fff4cf" },
  { sky: "#2b2d42", low: "#8d99ae", near: "#14151f", far: "#4a4e69", light: "#edf2f4" },
  { sky: "#7b2d26", low: "#f0c987", near: "#3a1310", far: "#a8534a", light: "#ffe9c2" },
  { sky: "#0b3954", low: "#64c9b5", near: "#06202f", far: "#1f6f78", light: "#d7fff1" },
];

/** Um número de 0 a 1 por chamada, sempre os mesmos para o mesmo nome. */
function randomOf(name: string): () => number {
  let seed = [...name].reduce((total, letter) => (total * 31 + (letter.codePointAt(0) ?? 0)) >>> 0, 7);
  return () => {
    seed = (seed * 1_664_525 + 1_013_904_223) >>> 0;
    return seed / 4_294_967_296;
  };
}

type Scene = (random: () => number, colors: Palette) => string;

const box = (x: number, y: number, width: number, height: number, fill: string, opacity = 1) =>
  `<rect x="${x.toFixed(0)}" y="${y.toFixed(0)}" width="${width.toFixed(0)}" height="${height.toFixed(0)}" fill="${fill}" opacity="${opacity}"/>`;

const times = <T>(count: number, make: (index: number) => T): T[] => Array.from({ length: count }, (_, index) => make(index));

/** Uma fileira de prédios, com janelas acesas. */
function row(random: () => number, fill: string, light: string, floor: number, tall: number): string {
  return times(12, (index) => {
    const height = tall * (0.45 + random() * 0.55);
    const x = index * 56 - 14;
    const windows = times(8, () => box(x + 8 + Math.floor(random() * 4) * 11, floor - height + 14 + Math.floor(random() * 9) * 16, 5, 8, light, 0.55));
    return box(x, floor - height, 50, height, fill) + windows.join("");
  }).join("");
}

const city: Scene = (random, { near, far, light }) =>
  `<circle cx="${430 + random() * 120}" cy="${120 + random() * 60}" r="46" fill="${light}" opacity="0.85"/>${row(random, far, light, 360, 210)}${row(random, near, light, 360, 140)}`;

const hills: Scene = (random, { near, far, light }) => {
  const mill = (x: number, y: number, size: number) =>
    `<g transform="translate(${x} ${y})" stroke="${light}" stroke-width="${size / 18}" stroke-linecap="round"><path d="M0 0V${size}"/><g transform="rotate(${random() * 110})"><path d="M0 0V-${size * 0.62}"/><path d="M0 0V-${size * 0.62}" transform="rotate(120)"/><path d="M0 0V-${size * 0.62}" transform="rotate(240)"/></g></g>`;
  return `<path d="M0 250Q160 170 330 236T640 200V360H0z" fill="${far}"/>${mill(150, 130, 96)}${mill(330, 104, 130)}${mill(520, 138, 84)}<path d="M0 316Q190 236 390 300T640 276V360H0z" fill="${near}"/>`;
};

const port: Scene = (random, { near, far, light, low }) => {
  const paints = [far, "#c8553d", "#e0a458", "#5b8e7d", light];
  const stack = times(33, (index) => box(70 + (index % 11) * 48, 262 - Math.floor(index / 11) * 30, 45, 27, paints[Math.floor(random() * paints.length)] ?? far));
  return `${box(0, 292, 640, 68, near)}${stack.join("")}<path d="M96 292V84h20v208M96 96h250M116 84l90 12M320 96v46" stroke="${near}" stroke-width="9" fill="none"/>${box(0, 306, 640, 3, low, 0.4)}`;
};

const board: Scene = (random, { near, light, low }) => {
  let level = 210;
  const candles = times(30, (index) => {
    const move = (random() - 0.46) * 46;
    const top = Math.min(level, level - move);
    const body = `<path d="M${30 + index * 20} ${top - 14}V${top + Math.abs(move) + 14}" stroke="${light}" stroke-width="2" opacity="0.6"/>${box(24 + index * 20, top, 12, Math.max(4, Math.abs(move)), move > 0 ? "#5ad1b4" : "#e4806f")}`;
    level = Math.min(290, Math.max(80, level - move));
    return body;
  });
  return `${box(0, 0, 640, 360, near, 0.86)}${times(5, (index) => box(0, 60 + index * 60, 640, 1, low, 0.25)).join("")}${candles.join("")}`;
};

const factory: Scene = (random, { near, far, light }) => {
  const saw = times(6, (index) => `M${60 + index * 84} 292V206l84 -44v130`).join("");
  return `<circle cx="${110 + random() * 60}" cy="96" r="40" fill="${light}" opacity="0.8"/>${box(520, 92, 26, 200, far)}${box(562, 120, 26, 172, far)}<path d="${saw}z" fill="${near}"/>${times(6, (index) => box(82 + index * 84, 236, 40, 26, light, 0.7)).join("")}${box(0, 292, 640, 68, far)}`;
};

const palace: Scene = (random, { near, far, light }) =>
  `${box(0, 300, 640, 60, near)}<path d="M120 150L320 ${76 + random() * 18} 520 150z" fill="${light}"/>${box(130, 150, 380, 20, light)}${times(7, (index) => box(150 + index * 53, 170, 22, 116, light, 0.92)).join("")}${box(140, 170, 360, 116, far, 0.35)}${box(110, 286, 420, 16, light)}`;

const SCENES: Readonly<Record<string, Scene>> = { city, hills, port, board, factory, palace };

/** A capa de uma matéria, pelo nome da cena e da matéria (`city-bolsa-alta`). */
export function drawCover(id: string): string {
  const random = randomOf(id);
  const scene = SCENES[id.split("-")[0] ?? ""] ?? city;
  const colors = PALETTES[Math.floor(random() * PALETTES.length)] ?? DUSK;
  const sky = `<linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${colors.sky}"/><stop offset="1" stop-color="${colors.low}"/></linearGradient>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 360" width="640" height="360"><defs>${sky}</defs><rect width="640" height="360" fill="url(#sky)"/>${scene(random, colors)}</svg>`;
}
