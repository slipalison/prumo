import type { AssetAttribution, AttributionShare } from "../../api/performanceTypes";
import { isoDay } from "../../lib/dates";

/*
 * As linhas das barras de "De onde veio o retorno" (AttributionPanel): o que
 * entra com barra própria, o que vai somado em "outros N" e a nota de quem
 * não mediu o período inteiro.
 */

/** Por ativo, quantos de cada lado (os que mais trouxeram e os que mais tiraram) ganham barra própria. */
export const BARS_PER_SIDE = 10;

export type Range = { from: string; to: string };

/** Quando a linha não mede o período inteiro: entrou ou zerou no meio dele. */
export function partialNote(share: AttributionShare, range: Range, withYear: boolean): string | null {
  if (share.from && share.from > range.from) return `desde ${isoDay(share.from, withYear)}`;
  if (share.to && share.to < range.to) return `até ${isoDay(share.to, withYear)}`;
  if (!share.from) return "só proventos";
  return null;
}

export type BarRow = {
  key: string;
  label: string;
  value: number;
  /** A linha de verdade (peso médio, rentabilidade); "outros N" não tem. */
  share?: AttributionShare;
  note?: string | null;
  /** "Outros N": a soma dos que não ganharam barra própria. */
  rest?: boolean;
};

const round2 = (value: number) => Math.round(value * 100) / 100;

/**
 * Por ativo: os `BARS_PER_SIDE` que mais trouxeram e os que mais tiraram, cada
 * um com a barra dele, e os outros somados em "outros N" (a soma continua
 * fechando). Da maior contribuição para a menor.
 */
export function assetBars(assets: readonly AssetAttribution[], range: Range, withYear: boolean): BarRow[] {
  const sorted = [...assets].sort((a, b) => b.contribution_pp - a.contribution_pp);
  const gave = sorted.filter((a) => a.contribution_pp > 0).slice(0, BARS_PER_SIDE);
  const took = sorted.filter((a) => a.contribution_pp < 0).slice(-BARS_PER_SIDE);
  const shown = new Set([...gave, ...took].map((a) => a.asset_id));
  const others = sorted.filter((a) => !shown.has(a.asset_id));
  const row = (a: AssetAttribution): BarRow => ({
    key: a.asset_id,
    label: a.label,
    value: a.contribution_pp,
    share: a,
    note: partialNote(a, range, withYear),
  });
  const rest: BarRow[] =
    others.length > 0
      ? [
          {
            key: "others",
            label: `Outros ${others.length}`,
            value: round2(others.reduce((acc, a) => acc + a.contribution_pp, 0)),
            rest: true,
          },
        ]
      : [];
  // Os outros ficam entre os que trouxeram e os que tiraram: é onde a soma deles costuma cair.
  return [...gave.map(row), ...rest, ...took.map(row)];
}

