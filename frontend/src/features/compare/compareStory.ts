import type { CompareAsset, CompareCurve, ComparePeriod, CompareReturns } from "../../api/compareTypes";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatSignedPercent, joinNames, plural } from "../../lib/format";

/*
 * O título-conclusão da rentabilidade comparada (docs/design.md, "Gráficos e
 * números"): a faixa em que os ativos ficaram e a referência. Nunca nomeia o
 * "melhor" nem ordena os ativos: o Prumo informa, não recomenda.
 */

const PERIOD_PHRASE: Record<Exclude<ComparePeriod, "max">, string> = {
  "1m": "em 1 mês",
  "3m": "em 3 meses",
  "6m": "em 6 meses",
  ytd: "no ano",
  "12m": "em 12 meses",
  "3y": "em 3 anos",
  "5y": "em 5 anos",
};

/** Como a frase diz o período: pelo chip ("em 12 meses"); em "Máximo" e com o início igualado, "desde 15/03/2026". */
export function spanPhrase(data: CompareReturns): string {
  if (data.align_start || data.period === "max") return `desde ${isoDay(data.from, true)}`;
  return PERIOD_PHRASE[data.period];
}

/** O retorno de uma curva desenhada (com linha e número); `null` se ela não está no gráfico. */
function drawnReturn(curve: CompareCurve | undefined): number | null {
  if (curve?.reason !== null) return null;
  return curve.return_percent;
}

/** A referência do título: o CDI quando está no gráfico; sem ele, a carteira. */
function referenceOf(data: CompareReturns): { label: string; value: number } | null {
  const cdi = drawnReturn(data.series.find((curve) => curve.key === "cdi"));
  if (cdi !== null) return { label: "o CDI", value: cdi };
  const portfolio = drawnReturn(data.series.find((curve) => curve.kind === "portfolio"));
  return portfolio === null ? null : { label: "a sua carteira", value: portfolio };
}

/** O que um ativo só fez: "rendeu +7,50%", "caiu 3,20%". */
function moved(value: number): string {
  const text = formatSignedPercent(value, 2);
  return text.startsWith("−") ? `caiu ${formatPercent(Math.abs(value), 2)}` : `rendeu ${text}`;
}

/**
 * O título do gráfico: a faixa dos ativos no período e a referência ("Em 12
 * meses, os 3 ativos ficaram entre +7,50% e +17,50%; o CDI, +14,20%"). Um
 * ativo só: "ITSA4 rendeu +7,50% em 12 meses; o CDI, +14,20%". Sem ativo com
 * linha, só o rótulo.
 */
export function returnsTitle(data: CompareReturns): string {
  const assets = data.series.flatMap((curve) => {
    const value = curve.kind === "asset" ? drawnReturn(curve) : null;
    return value === null ? [] : [{ name: curve.name, value }];
  });
  const values = assets.map((asset) => asset.value);
  const [only] = assets;
  if (!only) return "Rentabilidade comparada";
  const reference = referenceOf(data);
  const tail = reference ? `; ${reference.label}, ${formatSignedPercent(reference.value, 2)}` : "";
  const span = spanPhrase(data);
  if (assets.length === 1) return `${only.name} ${moved(only.value)} ${span}${tail}`;
  const low = formatSignedPercent(Math.min(...values), 2);
  const high = formatSignedPercent(Math.max(...values), 2);
  const range = low === high ? `renderam ${high}` : `ficaram entre ${low} e ${high}`;
  return `${span.charAt(0).toUpperCase()}${span.slice(1)}, os ${assets.length} ativos ${range}${tail}`;
}

/** O que o gráfico mede, sob o título: as datas e o que entra na conta. */
export function returnsSubtitle(data: CompareReturns): string {
  const parts = [
    `Retorno acumulado de ${isoDay(data.from, true)} a ${isoDay(data.to, true)}`,
    data.align_start ? "com o início igualado" : null,
    data.total_return ? "com proventos brutos reinvestidos na data ex" : "só o preço dos ativos",
  ];
  return parts.filter(Boolean).join(", ");
}

const FAMILY_WORD: Record<CompareAsset["family"], [string, string]> = {
  company: ["empresa", "empresas"],
  fund: ["fundo imobiliário", "fundos imobiliários"],
  other: ["outro ativo", "outros ativos"],
};

/**
 * A resposta do cabeçalho do comparador: quem está lado a lado e de que tipo
 * ("ITSA4, KNRI11 e HGLG11 lado a lado: 1 empresa e 2 fundos imobiliários").
 * Os tipos importam porque o destaque só compara empresa com empresa e fundo
 * com fundo. Sem ativo, nada (`undefined`).
 */
export function compareSummary(assets: readonly CompareAsset[]): string | undefined {
  if (assets.length === 0) return undefined;
  const names = joinNames(assets.map((asset) => asset.symbol));
  if (assets.length === 1) return `${names} sozinho: escolha mais um para ver o maior e o menor valor de cada linha.`;
  const kinds = (["company", "fund", "other"] as const)
    .map((family) => ({ family, count: assets.filter((asset) => asset.family === family).length }))
    .filter((kind) => kind.count > 0)
    .map((kind) => `${kind.count} ${plural(kind.count, FAMILY_WORD[kind.family])}`);
  return `${names} lado a lado: ${joinNames(kinds)}.`;
}
