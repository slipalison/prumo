import type { Ceiling, MarketRates, ReferenceGap } from "../../api/ceilingTypes";
import type { DividendWindow, FundReferences, PageReferenceGap } from "../../api/priceReferencesTypes";
import { GAP_TEXT, METHOD_LABEL, pointsText } from "../../lib/ceilingText";
import { MONTH_SHORT } from "../../lib/dates";
import { formatPercent, joinNames } from "../../lib/format";
import { dayText } from "./profileText";

/*
 * Os textos de "Referências de preço" na Página do ativo (ativo/designer.md
 * § 1.7, D1.12 a D1.19): funções puras, testadas. O preço é o sujeito, a
 * distância tem uma casa e as palavras são "acima" e "abaixo"; nenhuma frase diz
 * barato, caro, desconto, oportunidade, upside, preço justo nem margem de
 * segurança (o teste de conselho varre).
 */

export const REFERENCES_SECTION_ID = "referencias-de-preco";

/** O aviso fixo (D1.13), o mesmo da Análise. */
export const REFERENCE_NOTE = "Referência pública, não é recomendação: não diz se o ativo está barato, caro ou se vale comprar.";

/** O ⓘ do título: como a distância é calculada. */
export const DISTANCE_TIP =
  "A distância é (preço de hoje − referência) ÷ referência. Acima quer dizer que o preço de hoje passa da referência; abaixo, que fica antes dela.";

/** A referência de uma linha: o nome como a tela escreve e o valor de hoje (`null` sem valor). */
export type NamedRef = { name: string; value: number | null };

/** `(preço − referência) ÷ referência`, em %. `null` sem preço ou sem referência positiva. */
export function distance(price: number | null, reference: number | null): number | null {
  if (price === null || reference === null || reference <= 0) return null;
  return ((price - reference) / reference) * 100;
}

/** Abaixo de 0,05% a distância arredonda a zero: "no valor". */
const AT_VALUE = 0.05;

/** "18,2% acima", "6,1% abaixo" ou "no valor". */
export function distanceText(gap: number): string {
  if (Math.abs(gap) < AT_VALUE) return "no valor";
  return `${formatPercent(Math.abs(gap), 1)} ${gap > 0 ? "acima" : "abaixo"}`;
}

/** A seta que acompanha a palavra (forma, nunca cor): ▲ acima, ▼ abaixo, = no valor. */
export function distanceArrow(gap: number): string {
  if (Math.abs(gap) < AT_VALUE) return "=";
  return gap > 0 ? "▲" : "▼";
}

/** "18,2% acima do Bazin", "no valor do Graham". */
function versus(gap: number, name: string): string {
  return `${distanceText(gap)} do ${name}`;
}

type TitleInput = {
  symbol: string;
  price: number | null;
  refs: readonly [NamedRef, NamedRef];
  /** As duas referências estão em leitura (o servidor pediu agora). */
  reading?: boolean;
  /** A frase no lugar da segunda referência quando ela não vale para o papel ("Graham não vale para REIT"). */
  notApplicable?: string;
};

/**
 * O título-conclusão do painel (D1.12): "FORT3 está 18,2% acima do Bazin e
 * 6,1% abaixo do Graham". Sem preço de hoje, o título não compara: só nomeia.
 */
export function referencesTitle({ symbol, price, refs, reading = false, notApplicable }: TitleInput): string {
  const [first, second] = refs;
  const known = refs.filter((ref) => ref.value !== null);
  if (known.length === 0) {
    if (reading) return `Referências de preço de ${symbol} em leitura`;
    if (notApplicable) return `${symbol} sem ${first.name} hoje; ${notApplicable}`;
    return `${symbol} sem ${first.name} e sem ${second.name} hoje`;
  }
  if (price === null) return `Referências de preço de ${symbol}`;
  const parts = known.map((ref) => versus(distance(price, ref.value) ?? 0, ref.name));
  const sentence = `${symbol} está ${parts.join(" e ")}`;
  if (known.length === 2) return sentence;
  const missing = refs.find((ref) => ref.value === null);
  if (missing === second && notApplicable) return `${sentence}; ${notApplicable}`;
  return `${sentence}; sem ${missing?.name ?? ""}`;
}

/** O resumo do leitor de tela da régua: o preço, cada referência com a distância e a escala. */
export function scaleSummary(input: {
  price: number | null;
  priceText: string;
  refs: ReadonlyArray<{ name: string; value: number; text: string }>;
  maxText: string;
  zeroText: string;
}): string {
  const { price, priceText, refs, maxText, zeroText } = input;
  const pieces = refs.map((ref) => {
    const gap = distance(price, ref.value);
    return gap === null ? `${ref.name} ${ref.text}` : `${versus(gap, ref.name)} (${ref.text})`;
  });
  const scale = `Escala de ${zeroText} a ${maxText}.`;
  if (price === null) return `Sem preço de hoje para comparar. ${joinNames(pieces)}. ${scale}`;
  if (pieces.length === 0) return `Hoje ${priceText}. ${scale}`;
  return `Hoje ${priceText}: ${joinNames(pieces)}. ${scale}`;
}

/** A distância na linha do método: "hoje 18,2% acima", ou a frase sem preço. */
export function gapLine(price: number | null, reference: number | null): string | null {
  if (reference === null) return null;
  const gap = distance(price, reference);
  return gap === null ? "sem preço de hoje para comparar" : `hoje ${distanceText(gap)}`;
}

/** O valor de uma referência sem número: "sem valor", "em leitura" ou "não vale". */
export function missingValueText(gap: PageReferenceGap | null): string {
  if (gap === "dividends_pending" || gap === "fundamentals_pending") return "em leitura";
  if (gap === "not_for_reit") return "não vale";
  return "sem valor";
}

type GapContext = {
  symbol: string;
  /** O formatador de dinheiro da tela (mascara com o olho fechado). */
  money: (value: number) => string;
  /** O LPA e o VPA, para dizer o número que causou o "não". */
  eps?: number | null;
  bvps?: number | null;
  /** Onde estão os balanços: "na CVM" (B3) ou "na SEC" (EUA). */
  filings?: "CVM" | "SEC";
  /** A data do informe do FII (`AAAA-MM-DD`). */
  reportDate?: string | null;
  /** Nenhuma janela de dividendos tem dado: o Yahoo não tem o histórico. */
  noHistory?: boolean;
};

/** Graham sem valor: o motivo, com o número que causou o "não" (D1.17 e D1.19). */
export function grahamGapText(gap: PageReferenceGap | null, ctx: GapContext): string {
  const filings = ctx.filings ?? "CVM";
  switch (gap) {
    case "loss":
      return ctx.eps === null || ctx.eps === undefined
        ? "A empresa teve prejuízo nos últimos 12 meses: a raiz de um número negativo não existe."
        : `A empresa teve prejuízo nos últimos 12 meses (LPA de ${ctx.money(ctx.eps)}): a raiz de um número negativo não existe.`;
    case "negative_equity":
      return ctx.bvps === null || ctx.bvps === undefined
        ? "Patrimônio líquido zero ou negativo."
        : `Patrimônio líquido negativo (VPA de ${ctx.money(ctx.bvps)}).`;
    case "unit":
      return "O preço da unit é de uma cesta de ações (por exemplo, 1 ON e 2 PN), e o lucro por ação não se compara a ele.";
    case "fundamentals_pending":
      return `Lendo os balanços de ${ctx.symbol} na ${filings}; aparece na próxima leitura.`;
    case "not_for_reit":
      return "O lucro contábil desconta a depreciação dos imóveis, e o patrimônio fica pelo custo histórico. Para REIT, o Prumo mostra o P/FFO em Fundamentos.";
    case "foreign_issuer":
      return "Emissor estrangeiro: o balanço (20-F ou 40-F) vem em outra moeda ou em outro padrão, e o lucro por ação não se compara ao preço em dólar.";
    case "share_classes":
      return "A empresa tem mais de uma classe de ação, e o lucro por ação da SEC não separa o desta classe.";
    default:
      return `O Prumo ainda não tem os balanços de ${ctx.symbol} na ${filings}.`;
  }
}

/** Bazin sem valor (D1.17). */
export function bazinGapText(gap: PageReferenceGap | null, ctx: GapContext): string {
  if (gap === "dividends_pending") return `Lendo o histórico de dividendos de ${ctx.symbol}; aparece em alguns minutos.`;
  if (ctx.noHistory) return `O Yahoo não tem o histórico de dividendos de ${ctx.symbol}.`;
  return `${ctx.symbol} não pagou dividendos nos últimos 5 anos.`;
}

/** VP sem valor (D1.17). */
export function navGapText(gap: PageReferenceGap | null, ctx: GapContext): string {
  if (gap === "negative_equity") {
    return ctx.reportDate ? `Patrimônio zero ou negativo no informe de ${dayText(ctx.reportDate)}.` : "Patrimônio zero ou negativo no último informe.";
  }
  return `O informe mensal da CVM de ${ctx.symbol} ainda não foi lido.`;
}

/** Rendimento sem valor (D1.17). */
export function fundYieldGapText(gap: PageReferenceGap | null, ctx: GapContext): string {
  switch (gap) {
    case "unknown_fund_type":
      return "O tipo do fundo (tijolo, papel, híbrido) ainda é desconhecido: ele não está no informe da CVM.";
    case "no_composition":
      return "Falta a composição da carteira do fundo, que pondera o alvo.";
    case "no_market_rate":
      return "Falta o juro real do Tesouro (alvo do tijolo) ou o CDI de 12 meses (alvo do papel).";
    case "non_positive_target":
      return "O alvo de rendimento ficou zero ou negativo.";
    case "fundamentals_pending":
      return `O informe mensal da CVM de ${ctx.symbol} ainda não foi lido.`;
    default:
      return `${ctx.symbol} não pagou proventos nos últimos 12 meses.`;
  }
}

/** "Pelas duas" sem nenhuma, ou com uma só (D1.17): o complemento sob o valor. */
export function combinedNote(input: { lowest: NamedRef | null; other: NamedRef; notApplicable?: string }): string {
  const { lowest, other, notApplicable } = input;
  if (!lowest) return "Nenhuma das duas referências tem valor hoje.";
  if (other.value === null) return notApplicable ? `Só o ${lowest.name} (${notApplicable}).` : `Só o ${lowest.name} (sem ${other.name}).`;
  return `O menor dos dois: o ${lowest.name}. Abaixo dele, o preço fica abaixo das duas referências.`;
}

/** `{ from: 2025-11-27, to: 2026-11-27 }` → `nov/26`: a janela pelo mês em que termina (P-b). */
export function windowLabel(window: DividendWindow): string {
  const [year, month] = window.to.split("-");
  const index = Number(month);
  if (!year || !Number.isInteger(index) || index < 1 || index > 12) return window.to;
  return `${MONTH_SHORT[index - 1]}/${year.slice(2)}`;
}

/** O mesmo, por extenso para o leitor de tela: "12 meses até nov/2026". */
export function windowSpoken(window: DividendWindow): string {
  const [year, month] = window.to.split("-");
  const index = Number(month);
  if (!year || !Number.isInteger(index) || index < 1 || index > 12) return window.to;
  return `12 meses até ${MONTH_SHORT[index - 1]}/${year}`;
}

/** "6%" ou "6,5%": o rendimento-alvo como a pessoa o digitou. */
export function targetText(percent: number): string {
  return formatPercent(percent, Number.isInteger(percent) ? 0 : 2);
}

/* ---------- Como ler (D1.18) ---------- */

export const HOW_TO_READ_STOCK = {
  measures:
    "Duas fórmulas públicas: o preço em que a média de dividendos renderia o seu alvo (Bazin) e o preço em que P/L × P/VP dá 22,5 (Graham).",
  scale:
    "Preço acima da referência quer dizer rendimento menor que o alvo (Bazin) ou múltiplos maiores que os de Graham; abaixo, o contrário. Não diz o que o preço vai fazer.",
};

export const HOW_TO_READ_FUND = {
  measures: "O preço de P/VP 1 (VP) e o preço em que os proventos de 12 meses renderiam o alvo do tipo do fundo (Rendimento).",
  scale:
    "Preço acima do VP é pagar mais que o patrimônio por cota; acima do Rendimento, receber menos que o alvo. Não diz o que o preço vai fazer.",
};

const pct2 = (value: number) => formatPercent(value, 2);

/**
 * "O seu número" da ação: a distância traduzida em rendimento e em múltiplo ao
 * preço de hoje ("a média de dividendos rende 5,07% ao ano (o seu alvo é 6%),
 * e P/L × P/VP dá 25,9 (a fórmula usa 22,5)"). Só percentuais e múltiplos: com
 * o olho fechado não muda. `undefined` sem nada para dizer.
 */
export function stockYours(input: {
  price: number | null;
  average: number | null;
  target: number;
  eps: number | null;
  bvps: number | null;
  /** "o seu alvo" (B3) ou "o seu alvo dos EUA". */
  targetName?: string;
}): string | undefined {
  const { price, average, target, eps, bvps, targetName = "o seu alvo" } = input;
  if (price === null || price <= 0) return undefined;
  const parts: string[] = [];
  if (average !== null && average > 0) parts.push(`a média de dividendos rende ${pct2((average / price) * 100)} ao ano (${targetName} é ${targetText(target)})`);
  if (eps !== null && bvps !== null && eps > 0 && bvps > 0) {
    const multiple = (price * price) / (eps * bvps);
    parts.push(`P/L × P/VP dá ${formatPercent(multiple, 1).replace("%", "")} (a fórmula usa 22,5)`);
  }
  return parts.length > 0 ? `Ao preço de hoje, ${parts.join(", e ")}.` : undefined;
}

const FUND_TARGET_NAME: Record<NonNullable<FundReferences["fund_type"]>, string> = {
  brick: "o alvo do tijolo",
  paper: "o alvo do papel",
  hybrid: "o alvo do híbrido",
  fund_of_funds: "o alvo do fundo de fundos",
};

/** "O seu número" do FII: o rendimento dos proventos ao preço de hoje e o P/VP. */
export function fundYours(input: { price: number | null; fund: FundReferences }): string | undefined {
  const { price, fund } = input;
  if (price === null || price <= 0) return undefined;
  const parts: string[] = [];
  const dividends = fund.fund_yield.dividends_12m;
  const target = fund.fund_yield.target;
  if (dividends !== null && dividends > 0) {
    const rate = `os proventos de 12 meses rendem ${pct2((dividends / price) * 100)} ao ano`;
    parts.push(target && fund.fund_type ? `${rate} (${FUND_TARGET_NAME[fund.fund_type]} é ${pct2(target.percent)})` : rate);
  }
  if (fund.nav.value !== null && fund.nav.value > 0) parts.push(`o P/VP é ${formatPercent(price / fund.nav.value, 2).replace("%", "")}`);
  return parts.length > 0 ? `Ao preço de hoje, ${parts.join(", e ")}.` : undefined;
}

/* ---------- O teto (D1.16) ---------- */

/** Por que o método do teto está sem valor, curto ("prejuízo"). */
const CEILING_GAP: Partial<Record<ReferenceGap, string>> = {
  loss: "prejuízo",
  negative_equity: "patrimônio negativo",
  no_dividends: "sem dividendos",
  no_fundamentals: "sem balanço",
  unit: "Graham não vale para unit",
  unknown_fund_type: "tipo do fundo desconhecido",
};

export type CeilingLine = { text: string; action: "change" | "choose" | null };

/**
 * A linha do teto no fim do painel (D1.16): referência é pública; teto é
 * escolha da pessoa, e só de ativo da carteira. Nunca impõe.
 */
export function ceilingLine(input: {
  symbol: string;
  inPortfolio: boolean;
  /** A visão "Todas": o teto é de cada carteira. */
  allScope: boolean;
  ceiling: Ceiling | null;
  money: (value: number) => string;
  us?: boolean;
}): CeilingLine {
  const { symbol, inPortfolio, allScope, ceiling, money, us = false } = input;
  if (!inPortfolio) {
    return {
      text: us
        ? "Teto: só para ativo da carteira, e só se você quiser (nos EUA, por um valor seu)."
        : "Teto: só para ativo da carteira, e só se você quiser (sem teto, um destes métodos ou um valor seu).",
      action: null,
    };
  }
  if (allScope) return { text: "Escolha a carteira para mudar o teto.", action: null };
  if (!ceiling) return { text: "Sem teto.", action: "choose" };
  if (ceiling.method === "manual") {
    const value = ceiling.value === null ? "" : ` · ${money(ceiling.value)}`;
    const usNote = us ? ". Nos EUA o teto é por valor próprio; Bazin e Graham aparecem aqui só como referência." : "";
    return { text: `Seu teto: valor próprio${value}${usNote}`, action: "change" };
  }
  const label = METHOD_LABEL[ceiling.method];
  if (ceiling.value !== null) return { text: `Seu teto: ${label} · ${money(ceiling.value)}`, action: "change" };
  const reason = ceiling.unavailable_reason;
  const why = reason ? (CEILING_GAP[reason] ?? GAP_TEXT[reason]) : "sem valor";
  return {
    text: `Seu teto: ${label}, sem valor hoje (${why}). ${symbol} fica fora do aporte até o método voltar a ter valor ou você trocar o teto.`,
    action: "change",
  };
}

/* ---------- Contas abertas ---------- */

/** "1,2 bi", "11,2 mi", "850 mil": quantidade de ações ou cotas na conta. */
export function countText(count: number): string {
  const one = (value: number) => formatPercent(value, 1).replace("%", "").replace(",0", "");
  if (count >= 1e9) return `${one(count / 1e9)} bi`;
  if (count >= 1e6) return `${one(count / 1e6)} mi`;
  if (count >= 1e4) return `${one(count / 1e3)} mil`;
  return count.toLocaleString("pt-BR");
}

const FUND_TYPE_NAME: Record<NonNullable<FundReferences["fund_type"]>, string> = {
  brick: "tijolo",
  paper: "papel",
  hybrid: "híbrido",
  fund_of_funds: "fundo de fundos",
};

/** "alvo do tijolo 9,62%": o divisor da conta do Rendimento. */
export function fundTargetName(fund: Pick<FundReferences, "fund_type">): string {
  return fund.fund_type ? `alvo do ${FUND_TYPE_NAME[fund.fund_type]}` : "alvo";
}

const weight = (value: number) => formatPercent(value * 100, 0);

/**
 * De onde vem o alvo do tipo do fundo, com os números de hoje (D1.15): o juro
 * real do Tesouro mais o prêmio da pessoa (tijolo), o CDI líquido mais o
 * prêmio (papel), a ponderação pela carteira (híbrido) ou a média (fundo de
 * fundos). `null` sem alvo.
 */
export function fundTargetText(fund: Pick<FundReferences, "fund_type" | "composition" | "fund_yield">, market: MarketRates): string | null {
  const target = fund.fund_yield.target;
  if (!target) return null;
  const brick = target.brick ?? market.brick_target;
  const paper = target.paper ?? market.paper_target;
  switch (fund.fund_type) {
    case "brick": {
      const real = market.real_rate;
      const base = real ? `juro real ${pct2(real.percent)} (${real.bond}, em ${dayText(real.base_date)})` : "juro real do Tesouro";
      return `Alvo do tijolo: ${base} + o seu prêmio de ${pointsText(market.brick_premium)} = ${pct2(target.percent)}.`;
    }
    case "paper": {
      const cdi = market.cdi_12m;
      const base = cdi ? `CDI de 12 meses ${pct2(cdi.percent)} × 0,85 = ${pct2(cdi.net_percent)}` : "CDI de 12 meses líquido";
      return `Alvo do papel: ${base} + o seu prêmio de ${pointsText(market.paper_premium)} = ${pct2(target.percent)}.`;
    }
    case "hybrid": {
      const mix = fund.composition
        ? `, pela carteira do fundo (${weight(fund.composition.brick)} imóveis, ${weight(fund.composition.paper)} recebíveis, ${weight(fund.composition.funds)} cotas de FII; as cotas contam metade para cada lado)`
        : "";
      return `Alvo do híbrido: ${weight(target.brick_weight)} tijolo (${pct2(brick ?? 0)}) + ${weight(target.paper_weight)} papel (${pct2(paper ?? 0)}) = ${pct2(target.percent)}${mix}.`;
    }
    case "fund_of_funds":
      return `Alvo do fundo de fundos: a média do tijolo (${pct2(brick ?? 0)}) e do papel (${pct2(paper ?? 0)}) = ${pct2(target.percent)}; os fundos de baixo não são conhecidos.`;
    default:
      return null;
  }
}

/** A base do Graham, em uma frase: de onde vêm o LPA e o VPA. */
export function grahamSourceText(input: {
  periodEnd: string | null;
  shares: number | null;
  market: "b3" | "us";
  epsBasis?: "ttm" | "annual" | null;
}): string {
  const { periodEnd, shares, market, epsBasis } = input;
  const when = periodEnd ? ` até ${dayText(periodEnd)}` : "";
  const sharesPart = shares === null ? "" : `, divididos por ${countText(shares)} de ações`;
  if (market === "us") {
    const eps = epsBasis === "annual" ? `LPA diluído do último ano fiscal${when} (a SEC não tem os quatro trimestres)` : `LPA diluído dos últimos 12 meses${when}`;
    return `${eps} e patrimônio dos acionistas${sharesPart} (relatórios da SEC). 22,5 é 15 × 1,5: o preço em que P/L × P/VP dá 22,5.`;
  }
  const b3Shares = shares === null ? "" : `${sharesPart} (B3)`;
  return `Lucro e patrimônio dos controladores dos últimos 12 meses${when} (balanços da CVM)${b3Shares}. 22,5 é 15 × 1,5: o preço em que P/L × P/VP dá 22,5.`;
}
