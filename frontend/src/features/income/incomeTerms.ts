import type { TermMark } from "../../lib/termPieces";

/** Os termos da renda que os subtítulos apresentam: o conjunto, o líquido e o bruto, a data com e o imposto retido. */
export const INCOME_TERMS: readonly TermMark[] = [
  { word: "Proventos", id: "proventos" },
  { word: "líquidos", id: "liquido-bruto" },
  { word: "brutos", id: "liquido-bruto" },
  { word: "líquido", id: "liquido-bruto" },
  { word: "data com", id: "data-com" },
  { word: "IR retido", id: "irrf" },
];
