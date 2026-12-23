import type { SealCalculated, SealGrade, SealSegmentStability } from "../../api/sealTypes";
import { formatPercent, joinNames, plural } from "../../lib/format";
import { counted, GRADE_TEXT } from "./sealText";

/*
 * A nota de estabilidade calculada, em frases (docs/selo.md, "A nota
 * calculada"). Funções puras: o caso sai de `segment_grade`, `essential` e
 * `history`, que o servidor já decidiu; aqui só se escolhe a frase. A única
 * conta da tela é a do segmento contra metade da média da bolsa, para dizer se
 * foi o serviço essencial que decidiu.
 *
 * "Prejuízo" vem sempre com "da operação": o critério Lucro mostra o lucro
 * final, e os dois podem divergir no mesmo ano.
 */

/** O período da conta em `/seal/settings`, que não o traz. */
export const SINCE = "desde 2010";

/* ---------- Os números ---------- */

/** O servidor manda até quatro casas. */
const MAX_DIGITS = 4;

const rounded = (value: number, digits: number) => Number(value.toFixed(digits));

/**
 * Quantas casas mostrar para o número à vista ficar do mesmo lado das
 * referências que o número de verdade: 20,24% contra 20,16% sai "20,24% … mais
 * que a média da bolsa (20,16%)", nunca "20,2% … mais que 20,2%". Vale para os
 * dois números da frase.
 */
function lossDigits(value: number, references: readonly number[]): number {
  let digits = 1;
  const contradicts = (reference: number) => (rounded(value, digits) <= rounded(reference, digits)) !== (value <= reference);
  while (digits < MAX_DIGITS && references.some(contradicts)) digits += 1;
  return digits;
}

/** A parte dos anos de um segmento contra a bolsa, escrita sem contradizer a nota ("14,2%", "20,24%"). */
export function lossText(loss: number, market: number): string {
  return formatPercent(loss, lossDigits(loss, [market, market / 2]));
}

/* ---------- A conta do segmento ---------- */

/** O que a conta diz de um segmento, venha do critério de um ativo ou do catálogo. */
export type SegmentAccount = {
  grade: SealGrade;
  loss: number;
  market: number;
  companies: number;
  essential: boolean;
};

export const accountOf = (c: SealCalculated): SegmentAccount => ({
  grade: c.segment_grade,
  loss: c.segment_loss_percent,
  market: c.market_loss_percent,
  companies: c.segment_companies,
  essential: c.essential,
});

export const segmentAccount = (s: SealSegmentStability, market: number): SegmentAccount => ({
  grade: s.grade,
  loss: s.loss_percent,
  market,
  companies: s.companies,
  essential: s.essential,
});

/** Estável só por ser essencial: o segmento passa da metade da média, e sem isso seria Intermediário. */
const decidedByEssential = ({ essential, grade, loss, market }: SegmentAccount) => essential && grade === "perennial" && loss > market / 2;

/* ---------- O porquê, em três linhas ---------- */

export type WhyStep = {
  key: "segment" | "essential" | "history";
  label: string;
  /** A nota que a linha mostra com o desenho (só a do segmento). */
  grade?: SealGrade;
  /** O resultado, à direita: lendo só ele, a conta fecha. */
  result: string;
  text: string;
  /** Quem entrou na conta (só a do segmento). */
  note?: string;
};

function segmentText(account: SegmentAccount, own: boolean): string {
  const { grade, loss, market } = account;
  const digits = lossDigits(loss, [market, market / 2]);
  const average = `média da bolsa (${formatPercent(market, digits)})`;
  const where = own ? "Nas empresas do segmento" : "Nos níveis acima do segmento";
  const lead = `${where}, a operação deu prejuízo em ${formatPercent(loss, digits)} dos anos`;
  if (grade === "unstable") return `${lead}, mais que a ${average}.`;
  if (grade === "intermediate") return `${lead}: mais da metade da ${average}, sem passar dela.`;
  return decidedByEssential(account) ? `${lead}, sem passar da ${average}.` : `${lead}, até metade da ${average}.`;
}

/** Com cinco empresas ou menos, os números do setor pesam junto. */
const FEW = 5;

function companiesText(companies: number, sectorOnly: boolean): string {
  if (sectorOnly) return "A B3 diz só o setor desta empresa: o número é o dele.";
  if (companies === 0) return "Nenhuma empresa deste segmento tem histórico para entrar na conta. O número vem do subsetor, do setor ou da bolsa inteira.";
  if (companies === 1) return "1 empresa na conta; com uma só, os números do setor pesam junto.";
  if (companies <= FEW) return `${companies} empresas na conta; com tão poucas, os números do setor pesam junto.`;
  return `${companies} empresas na conta, com as que saíram da bolsa.`;
}

function essentialText(account: SegmentAccount): string {
  if (!account.essential) return "Pelas pesquisas do IBGE.";
  if (account.grade === "unstable") return "Mesmo assim, o prejuízo passa da média da bolsa.";
  if (decidedByEssential(account)) return "Por isso a nota é Estável até a média da bolsa, e não só até a metade dela.";
  return "A nota já seria Estável sem isso.";
}

/** As duas linhas que valem para o segmento inteiro (a comparação dos segmentos mostra só elas). */
export function segmentSteps(account: SegmentAccount, sectorOnly = false): WhyStep[] {
  return [
    {
      key: "segment",
      label: "O segmento",
      grade: account.grade,
      result: GRADE_TEXT[account.grade],
      text: segmentText(account, account.companies > 0 && !sectorOnly),
      note: companiesText(account.companies, sectorOnly),
    },
    { key: "essential", label: "Serviço essencial", result: account.essential ? "Sim" : "Não", text: essentialText(account) },
  ];
}

/** O que o histórico fez com a nota do segmento, em palavras: "Sobe um degrau", "Continua Instável". */
export function historyEffect({ history, grade, segment_grade }: SealCalculated): string {
  if (history === "short") return "Não entra na conta";
  if (history === "mixed") return "Não muda a nota";
  if (grade === segment_grade) return `Continua ${GRADE_TEXT[grade]}`;
  return history === "clean" ? "Sobe um degrau" : "Desce um degrau";
}

const YEAR_FORMS: [string, string] = ["ano", "anos"];
/** Mais anos que isso na frase viram uma lista para ler, não um dado para conferir. */
const LISTED_YEARS = 4;

/** Os anos no prejuízo, quando são poucos: "2015 e 2020". */
function yearsNamed({ loss_year_list: list }: SealCalculated): string {
  return list.length > 0 && list.length <= LISTED_YEARS ? joinNames(list.map(String)) : "";
}

/** "2 de 16 anos: 2015 e 2020. São 12,5%, sem passar da média da bolsa (20,2%)." */
function lossYearsText(calculated: SealCalculated): string {
  const { loss_years: losses, measured_years: measured, market_loss_percent: market, history } = calculated;
  const share = (losses / measured) * 100;
  const digits = lossDigits(share, [market]);
  const against = history === "worse" ? "mais que a" : "sem passar da";
  const average = `${against} média da bolsa (${formatPercent(market, digits)})`;
  const lead = `Prejuízo da operação em ${losses} de ${counted(measured, YEAR_FORMS)}`;
  const named = yearsNamed(calculated);
  if (named) return `${lead}: ${named}. São ${formatPercent(share, digits)} dos anos, ${average}.`;
  return `${lead} (${formatPercent(share, digits)}), ${average}.`;
}

/** Quantos anos o histórico precisa ter para contar. */
const NEEDED = 10;

function shortText({ loss_years: losses, measured_years: measured }: SealCalculated): string {
  const needs = "São precisos 10, com os das crises de 2015, 2016 e 2020.";
  if (measured === 0) return `Nenhum ano medido desta empresa. ${needs}`;
  const lead = `${counted(measured, ["ano medido", "anos medidos"])}, ${losses === 0 ? "nenhum" : losses} com prejuízo da operação`;
  return measured < NEEDED ? `${lead}. ${needs}` : `${lead}, mas falta o de alguma das crises: 2015, 2016 ou 2020.`;
}

function historyText(calculated: SealCalculated): string {
  const { history, grade, segment_grade, measured_years: measured } = calculated;
  const same = grade === segment_grade;
  if (history === "short") return shortText(calculated);
  if (history === "clean") {
    const text = `Nenhum ano com prejuízo da operação em ${counted(measured, YEAR_FORMS)}.`;
    return same ? `${text} Não há degrau acima de Estável.` : text;
  }
  const text = lossYearsText(calculated);
  return history === "worse" && same ? `${text} Não há degrau abaixo de Instável.` : text;
}

/** A conta inteira de uma empresa: o segmento, o serviço essencial e o histórico dela. */
export function whySteps(calculated: SealCalculated, symbol: string, sectorOnly = false): WhyStep[] {
  return [
    ...segmentSteps(accountOf(calculated), sectorOnly),
    { key: "history", label: `O histórico de ${symbol}`, result: historyEffect(calculated), text: historyText(calculated) },
  ];
}

/** O título da conta: com a nota da pessoa valendo, ela explica a calculada, não a nota do alto. */
export function whyTitle(calculated: SealGrade, ownGrade: boolean): string {
  return `Por que ${ownGrade ? "a calculada é " : ""}${GRADE_TEXT[calculated]}`;
}

/* ---------- Na linha de uma tabela ---------- */

/** Na linha da tabela, o que o histórico conta e, embaixo, o que ele faz com a nota do segmento: "2 de 16 anos" e "não muda". */
export function historyParts(calculated: SealCalculated): { count: string; effect: string } {
  const { history, loss_years: losses, measured_years: measured } = calculated;
  const what = history === "mixed" ? "Não muda" : historyEffect(calculated);
  const effect = what.charAt(0).toLowerCase() + what.slice(1);
  if (history !== "short") return { count: `${losses} de ${counted(measured, YEAR_FORMS)}`, effect };
  return { count: measured === 0 ? "nenhum ano" : counted(measured, YEAR_FORMS), effect };
}

/** A parte dos anos no prejuízo, para ordenar; `null` quando o histórico não entra na conta (vai para o fim). */
export function historyShare({ history, loss_years: losses, measured_years: measured }: SealCalculated): number | null {
  return history === "short" ? null : losses / measured;
}

/** A calculada ao lado do segmento, numa frase: o que a linha empilhada do celular diz no lugar das duas colunas. */
export function besideSegment(calculated: SealCalculated): string {
  const { grade, segment_grade, history } = calculated;
  if (history === "short") return "A mesma do segmento: o histórico não entra na conta";
  if (grade === segment_grade) return "A mesma do segmento";
  return `Um degrau ${history === "clean" ? "acima" : "abaixo"} do segmento (${GRADE_TEXT[segment_grade]}), pelo histórico`;
}

/* ---------- A régua do segmento ---------- */

export type ScaleZone = { grade: SealGrade; from: number; to: number; here: boolean };
export type ScaleModel = {
  /** As zonas da esquerda para a direita, em % do eixo; no serviço essencial são só duas. */
  zones: ScaleZone[];
  ticks: Array<{ at: number; text: string; side: "start" | "end" }>;
  marker: { at: number; beyond: boolean };
  summary: string;
};

/**
 * Onde o segmento cai entre os cortes: do zero ao dobro da média da bolsa. A
 * empresa não entra: os cortes do histórico são outros, e um ponto dela aqui
 * contaria uma regra que não existe.
 */
export function scaleModel(account: SegmentAccount): ScaleModel {
  const { loss, market, essential } = account;
  const digits = lossDigits(loss, [market, market / 2]);
  const top = market * 2;
  const at = (value: number) => Math.min(Math.max((value / top) * 100, 0), 100);
  const cuts: Array<[SealGrade, number]> = essential
    ? [["perennial", market], ["unstable", top]]
    : [["perennial", market / 2], ["intermediate", market], ["unstable", top]];
  const zones = cuts.map(([grade, to], i) => ({ grade, from: at(cuts[i - 1]?.[1] ?? 0), to: at(to), here: grade === account.grade }));
  const [half, whole, here] = [market / 2, market, loss].map((value) => formatPercent(value, digits));
  const marketTick = { at: at(market), text: `bolsa: ${whole}`, side: "start" as const };
  const halfTick = { at: at(market / 2), text: `metade: ${half}`, side: "end" as const };
  const rule = essential
    ? `Por ser essencial, Estável até ${whole} e Instável acima.`
    : `Estável até ${half}, Intermediário até ${whole}, Instável acima.`;
  return {
    zones,
    ticks: essential ? [marketTick] : [halfTick, marketTick],
    marker: { at: at(loss), beyond: loss > top },
    summary: `${rule} O segmento está em ${here}.`,
  };
}

/* ---------- Comparar segmentos ---------- */

/** O eixo das barras: do zero ao segmento com mais anos no prejuízo, o mesmo em todas as linhas. */
export type LossAxis = { market: number; top: number };

/** O fim do eixo com folga: a linha da média nunca encosta na borda, mesmo com todos os segmentos abaixo dela. */
export function lossAxis(losses: readonly number[], market: number): LossAxis {
  return { market, top: Math.max(market * 1.25, ...losses) };
}

/** O que a barra de um segmento diz ao leitor de tela, que não vê a linha da bolsa. */
export function lossAgainstMarket(loss: number, market: number): string {
  const text = lossText(loss, market);
  if (loss > market) return `${text}, mais que a média da bolsa`;
  return loss > market / 2 ? `${text}, até a média da bolsa` : `${text}, até metade da média da bolsa`;
}

/** O título da comparação: em quantos segmentos a operação dá prejuízo com mais frequência que na média. */
export function compareTitle(grades: readonly SealGrade[], market: number): string {
  const above = grades.filter((grade) => grade === "unstable").length;
  const many = plural(grades.length, ["segmento", "segmentos"]);
  const where = above === 0 ? `Em nenhum dos ${grades.length} ${many}` : `Em ${above} dos ${grades.length} ${many}`;
  return `${where}${above === 0 ? "" : ","} a operação deu prejuízo em mais anos que a média da bolsa (${formatPercent(market)})`;
}

/** Contagem por nota, sem as zeradas: "2 Estável · 3 Intermediário · 1 Instável". */
export function gradeCounts(grades: readonly SealGrade[]): string[] {
  return (Object.keys(GRADE_TEXT) as SealGrade[])
    .map((grade) => ({ grade, count: grades.filter((g) => g === grade).length }))
    .filter(({ count }) => count > 0)
    .map(({ grade, count }) => `${count} ${GRADE_TEXT[grade]}`);
}

/* ---------- Como a nota é calculada ---------- */

/** Os cortes do passo 3, com os números de agora ou, sem eles, só em palavras. */
export function cutsText(market: number | null): string {
  const half = market === null ? "" : ` (hoje, até ${formatPercent(market / 2)} dos anos)`;
  const whole = market === null ? "" : ` (${formatPercent(market)})`;
  return `Até metade da média da bolsa${half}: Estável. Até a média${whole}: Intermediário. Acima dela: Instável. Num serviço essencial, é Estável até a média.`;
}
