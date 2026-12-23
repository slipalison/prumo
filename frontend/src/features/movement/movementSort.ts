import type { MovementDay, MovementRow, MovementSector, PeriodDays } from "../../api/movementTypes";
import type { SortField, SortSpec } from "../../lib/sort";
import { READINGS } from "./movementText";

/*
 * As ordens das listas de movimentos (docs/design.md, "Ordenar tabelas e
 * listas"). "Vezes o que costuma" ordena pelo tamanho, sem sinal: o fora do
 * comum não tem lado.
 */

const symbolField: SortField<MovementRow> = { key: "symbol", label: "Ativo", kind: "text", value: (row) => row.symbol };

const readingField: SortField<MovementRow> = {
  key: "reading",
  label: "Leitura",
  kind: "ordinal",
  rank: READINGS,
  value: (row) => row.reading,
  phrases: ["De mais para menos negócios", "De menos para mais negócios"],
  shortPhrases: ["De mais para menos", "De menos para mais"],
};

/** Do que mais se afastou do que costuma para o que menos. */
const AWAY: Pick<SortField<unknown>, "phrases" | "shortPhrases"> = {
  phrases: ["Mais perto do comum primeiro", "Mais longe do comum primeiro"],
  shortPhrases: ["Mais perto", "Mais longe"],
};

/** Os papéis de um pregão. */
export const DAY_SORT: SortSpec<MovementRow> = {
  id: "movimentos.dia",
  defaultIs: { by: "times_usual", dir: "desc" },
  fields: [
    symbolField,
    readingField,
    { key: "change", label: "No dia", kind: "number", value: (row) => row.change_percent },
    { key: "average_change", label: "Média do dia", kind: "number", value: (row) => row.average_change_percent },
    { key: "times_usual", label: "Vezes o que costuma", kind: "number", value: (row) => row.times_usual, ...AWAY },
    { key: "trades", label: "Negócios", kind: "number", value: (row) => row.trades },
    { key: "volume_ratio", label: "Volume contra o normal", kind: "number", value: (row) => row.volume_ratio },
    { key: "volume", label: "Volume em R$", kind: "number", value: (row) => row.volume },
    { key: "issued_share", label: "Dos emitidos", kind: "number", value: (row) => row.issued_share_percent },
  ],
};

/** Os papéis no período de 5 ou 20 pregões. */
export function periodSort(days: PeriodDays): SortSpec<MovementRow> {
  return {
    id: "movimentos.periodo",
    defaultIs: { by: "times_usual", dir: "desc" },
    fields: [
      symbolField,
      { key: "change", label: "Variação", kind: "number", value: (row) => row.periods[days]?.change_percent },
      { key: "beyond_market", label: "Além do mercado (p.p.)", kind: "number", value: (row) => row.periods[days]?.beyond_market_percent },
      { key: "times_usual", label: "Vezes o que costuma", kind: "number", value: (row) => row.periods[days]?.times_usual, ...AWAY },
      { key: "volume_ratio", label: "Volume contra o normal", kind: "number", value: (row) => row.periods[days]?.volume_ratio },
      readingField,
    ],
  };
}

/**
 * Os setores, dentro de cada grupo: do que mais andou para o que menos, para o
 * lado que for. O título do painel fala do que mais andou, e ele é a primeira
 * linha. Quem quer separar altas de quedas ordena por "Variação".
 */
export const SECTOR_SORT: SortSpec<MovementSector> = {
  id: "movimentos.setor",
  defaultIs: { by: "moved", dir: "desc" },
  fields: [
    { key: "name", label: "Setor", kind: "text", value: (sector) => sector.name },
    {
      key: "moved",
      label: "Andou",
      kind: "number",
      value: (sector) => (sector.change_percent === null ? null : Math.abs(sector.change_percent)),
      phrases: ["O que menos andou primeiro", "O que mais andou primeiro"],
      shortPhrases: ["O que menos andou", "O que mais andou"],
    },
    { key: "change", label: "Variação", kind: "number", value: (sector) => sector.change_percent, phrases: ["Quedas primeiro", "Altas primeiro"] },
    { key: "volume_ratio", label: "Volume contra o normal", kind: "number", value: (sector) => sector.volume_ratio },
    { key: "strong_up", label: "Altas fortes com volume", kind: "number", value: (sector) => sector.strong_up },
    { key: "strong_down", label: "Quedas fortes com volume", kind: "number", value: (sector) => sector.strong_down },
    { key: "unusual", label: "Fora do comum", kind: "number", value: (sector) => sector.unusual },
  ],
};

/** Os 60 pregões de um papel. */
export const SESSIONS_SORT: SortSpec<MovementDay> = {
  id: "movimento.pregoes",
  defaultIs: { by: "session", dir: "desc" },
  fields: [
    { key: "session", label: "Pregão", kind: "date", value: (day) => day.session },
    {
      key: "reading",
      label: "Leitura",
      kind: "ordinal",
      rank: READINGS,
      value: (day) => day.reading,
      phrases: ["De mais para menos negócios", "De menos para mais negócios"],
  shortPhrases: ["De mais para menos", "De menos para mais"],
    },
    { key: "change", label: "Fechamento", kind: "number", value: (day) => day.change_percent },
    { key: "average_change", label: "Média do dia", kind: "number", value: (day) => day.average_change_percent },
    { key: "market_change", label: "Mercado", kind: "number", value: (day) => day.market_change_percent },
    { key: "times_usual", label: "Vezes o que costuma", kind: "number", value: (day) => day.times_usual, ...AWAY },
    { key: "trades", label: "Negócios", kind: "number", value: (day) => day.trades },
    { key: "volume", label: "Volume", kind: "number", value: (day) => day.volume },
    { key: "issued_share", label: "Emitidas", kind: "number", value: (day) => day.issued_share_percent },
  ],
};
