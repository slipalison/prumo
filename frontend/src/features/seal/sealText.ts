import {
  SEAL_LEVELS,
  type SealCriterion,
  type SealCriterionCode,
  type SealGrade,
  type SealKind,
  type SealLevelCode,
  type SealLimitKey,
  type SealState,
  type SealUnit,
} from "../../api/sealTypes";
import { periodText } from "../autoAnswers/autoAnswersStory";
import { isoDay } from "../../lib/dates";
import { formatDay, formatMultiple, formatPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";

/*
 * O texto do Selo Prumo (docs/selo.md): cada nível, estado, motivo, observação
 * e fonte com a sua frase, e uma de reserva para código que esta versão da tela
 * não conhece. O selo informa: nenhuma frase diz bom, ruim, melhor nem o que
 * fazer. "Nota", aqui, é sempre "nota de estabilidade": a outra nota do Prumo é
 * a do checklist, que reparte o aporte. "Segmento" é só o lugar da empresa na B3.
 */

/* ---------- Níveis ---------- */

export const LEVEL_TEXT: Record<SealLevelCode, string> = {
  all_met: "Atende a tudo",
  caveat: "Atende com ressalva",
  attention: "Pede atenção",
  not_met: "Não atende",
  incomplete: "Incompleto",
  none: "Sem selo",
};

/** O nível na linha de uma lista: `lead` é o que só o leitor de tela ouve antes. */
export const LEVEL_LIST: Record<SealLevelCode, { lead: string; text: string }> = {
  all_met: { lead: "", text: "Atende a tudo" },
  caveat: { lead: "Atende ", text: "Com ressalva" },
  attention: { lead: "", text: "Pede atenção" },
  not_met: { lead: "", text: "Não atende" },
  incomplete: { lead: "", text: "Incompleto" },
  none: { lead: "", text: "Sem selo" },
};

/** A regra de cada nível ("Como sai o nível" e o ⓘ do filtro). */
export const LEVEL_RULE: Record<Exclude<SealLevelCode, "none">, string> = {
  all_met: "todos os critérios que valem para o ativo atendem",
  caveat: "um critério em atenção e nenhum que não atende",
  attention: "dois ou mais em atenção, ou um que não atende",
  not_met: "dois ou mais que não atendem",
  incomplete: "falta um critério que pode mudar o nível",
};

/** Os níveis que têm regra (todos menos "Sem selo"), na ordem dos níveis. */
export const ruledLevels = SEAL_LEVELS.filter((level): level is Exclude<SealLevelCode, "none"> => level !== "none");

const PENDING_LEVEL = "Selo em cálculo";

/** O nível por extenso; o `none` à espera da conta tem nome próprio. */
export function levelText(level: SealLevelCode, reason: string | null): string {
  return level === "none" && reason === "pending" ? PENDING_LEVEL : LEVEL_TEXT[level];
}

/** O nível como a lista o escreve. */
export function levelListText(level: SealLevelCode, reason: string | null): { lead: string; text: string } {
  return level === "none" && reason === "pending" ? { lead: "", text: PENDING_LEVEL } : LEVEL_LIST[level];
}

/* ---------- Estados ---------- */

export const STATE_TEXT: Record<SealState, string> = {
  met: "Atende",
  caution: "Atenção",
  unmet: "Não atende",
  missing: "Sem dado",
  not_applicable: "Não se aplica",
};

export const GRADE_MISSING = "Falta a sua nota";

/** Quem falta é a pessoa (FII e empresa sem classificação), e não a leitura do Prumo? */
export const awaitsPerson = ({ criterion, state, reason }: Pick<SealCriterion, "criterion" | "state" | "reason">) =>
  criterion === "segment" && state === "missing" && reason === "segment_not_graded";

/** O estado de um critério; a estabilidade que só a pessoa responde não é falta de dado, é a vez dela. */
export function stateText(criterion: Pick<SealCriterion, "criterion" | "state" | "reason">): string {
  return awaitsPerson(criterion) ? GRADE_MISSING : STATE_TEXT[criterion.state];
}

/* ---------- Critérios ---------- */

export const CRITERION_NAME: Record<SealCriterionCode, string> = {
  profit: "Lucro",
  debt: "Dívida líquida/EBITDA",
  tag_along: "Tag along",
  segment: "Estabilidade",
  vacancy: "Vacância física",
  properties: "Imóveis",
  leverage: "Alavancagem",
};

/** O nome no meio de uma frase: minúscula, menos as siglas. */
export const CRITERION_IN_TEXT: Record<SealCriterionCode, string> = {
  profit: "lucro",
  debt: "dívida líquida/EBITDA",
  tag_along: "tag along",
  segment: "estabilidade",
  vacancy: "vacância",
  properties: "imóveis",
  leverage: "alavancagem",
};

/** O verbete do glossário de cada nome, quando há (o nome de "Lucro" e "Imóveis" se explica sozinho). */
export const CRITERION_TERM: Partial<Record<SealCriterionCode, string>> = {
  debt: "divida-liquida",
  tag_along: "tag-along",
  vacancy: "vacancia",
  leverage: "alavancagem-fii",
};

/** O ⓘ de cada critério: como se calcula, com o nome do botão. */
export const CRITERION_INFO: Record<SealCriterionCode, { label: string; text: string }> = {
  profit: {
    label: "Como se calcula: Lucro",
    text: "Conta em quantos dos últimos 10 exercícios a empresa teve lucro (a parte dos controladores) e há quantos anos ela está em bolsa: a data mais antiga entre o cadastro da CVM e o primeiro pregão na B3.",
  },
  debt: {
    label: "Como se calcula: Dívida líquida/EBITDA",
    text: "Vale o maior dos últimos 5 exercícios. Ano com EBITDA zero ou negativo não atende se havia dívida líquida e atende se havia mais caixa que dívida.",
  },
  tag_along: {
    label: "Como se calcula: Tag along",
    text: "Primeiro, o nível de governança do papel na B3: Novo Mercado e Nível 2 garantem 100%. Fora deles, a ação ON tem pelo menos 80%, pela lei; a PN e a unit têm o que a empresa declarou em 2022, o último ano em que a CVM publicou o percentual. O Prumo só usa esse número se o informe de governança mais novo combina com ele, e o que passa de 100% conta como 100%.",
  },
  vacancy: {
    label: "Como se calcula: Vacância física",
    text: "A parte da área dos imóveis sem inquilino, no informe trimestral mais novo.",
  },
  properties: {
    label: "Como se calcula: Imóveis",
    text: "Quantos imóveis o fundo declara no informe trimestral mais novo.",
  },
  leverage: {
    label: "Como se calcula: Alavancagem",
    text: "O que o fundo ainda deve pelos imóveis a prazo e pelos recebíveis que antecipou (securitização), dividido pelo patrimônio líquido, no informe mensal.",
  },
  segment: {
    label: "Como funciona a nota de estabilidade",
    text: "O Prumo calcula a nota com os balanços desde 2010: em quantos anos a operação das empresas do segmento deu prejuízo, se o segmento é um serviço essencial e o histórico da própria empresa. Se você der a sua, ela vale no lugar: primeiro a do ativo, depois a do segmento, depois a do setor.",
  },
};

/** No FII a estabilidade é só da pessoa: o ⓘ é outro. */
const FUND_STABILITY_INFO = {
  label: CRITERION_INFO.segment.label,
  text: "No FII, a nota é sua: os dados públicos não bastam para calcular uma. Vale primeiro a do ativo, depois a do segmento. As três perguntas ajudam a pensar.",
};

/** O ⓘ do critério neste tipo de ativo. */
export function criterionInfo(criterion: SealCriterionCode, kind: SealKind | null): { label: string; text: string } {
  return criterion === "segment" && kind === "fund" ? FUND_STABILITY_INFO : CRITERION_INFO[criterion];
}

/* ---------- Sem selo ---------- */

export const NONE_TEXT: Record<string, { sentence: string; short: string }> = {
  paper_fund: {
    sentence: "O selo vale para FII de tijolo e híbrido. Este é de papel: a renda vem de títulos de crédito, e os critérios de imóvel não se aplicam.",
    short: "FII de papel",
  },
  fund_of_funds: {
    sentence: "O selo vale para FII de tijolo e híbrido. Este é um fundo de fundos: ele tem cotas de outros FIIs, não imóveis.",
    short: "fundo de fundos",
  },
  unknown_fund_type: {
    sentence: "O balanço deste fundo na CVM ainda não diz se ele é de tijolo, de papel ou híbrido.",
    short: "tipo do fundo desconhecido",
  },
  etf: { sentence: "O selo vale para ações e FIIs. ETF tem o questionário próprio, na aba Nota.", short: "ETF" },
  not_b3: { sentence: "O selo vale só para ações e FIIs da B3.", short: "fora da B3" },
  no_data: { sentence: "A CVM não tem companhia nem fundo com este código.", short: "sem dado na CVM" },
  pending: { sentence: "O Prumo ainda está calculando o selo deste ativo. A conta roda a cada 30 minutos.", short: "em cálculo" },
};

const NONE_FALLBACK = { sentence: "Este ativo não tem selo.", short: "sem selo" };

export function noneText(reason: string | null): { sentence: string; short: string } {
  return NONE_TEXT[reason ?? ""] ?? NONE_FALLBACK;
}

/* ---------- Números ---------- */

const LIMIT = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 4 });

/** Um limite como a pessoa o escreveu: "2×", "2,5×", "15%", "10". */
export function limitText(value: number, unit: SealUnit | null): string {
  const number = LIMIT.format(value);
  if (unit === "multiple") return `${number}×`;
  return unit === "percent" ? `${number}%` : number;
}

/** Em que direção o critério atende: até o limite (`max`) ou a partir dele (`min`). */
export function boundOf(criterion: SealCriterionCode): "max" | "min" {
  return criterion === "debt" || criterion === "vacancy" || criterion === "leverage" ? "max" : "min";
}

const meets = (value: number, limit: number, bound: "max" | "min") => (bound === "max" ? value <= limit : value >= limit);

/** Quantas casas mostrar para o número à vista ficar do mesmo lado dos limites que o número de verdade. */
function digitsFor(value: number, base: number, limits: readonly number[], bound: "max" | "min"): number {
  let digits = base;
  while (digits < 6 && limits.some((limit) => meets(Number(value.toFixed(digits)), limit, bound) !== meets(value, limit, bound))) digits += 1;
  return digits;
}

const BASE_DIGITS: Record<SealUnit, number> = { multiple: 2, percent: 1, count: 0, years: 0 };

/** "1 ano", "28 anos". */
export const counted = (count: number, forms: [string, string]) => `${count} ${plural(count, forms)}`;

/** O número escrito, sem olhar limite nenhum. */
function plainValue(value: number, unit: SealUnit | null, digits: number): string {
  if (unit === "multiple") return formatMultiple(value, digits);
  return unit === "percent" ? formatPercent(value, digits) : LIMIT.format(value);
}

/**
 * O número de um critério. Nunca contradiz o estado por arredondamento: 2,004×
 * com limite 2× sai "2,004×", não "2,00×".
 */
export function valueText(criterion: SealCriterion): string | null {
  const { value, unit } = criterion;
  if (value === null) return null;
  // O tag along é redondo na lei (100%, 80%) e sai como a empresa declarou: as casas só aparecem se houver.
  if (criterion.criterion === "tag_along") return limitText(value, unit);
  const base = BASE_DIGITS[unit ?? "count"];
  const limits = criterion.limits ? [criterion.limits.met, criterion.limits.caution] : [];
  return plainValue(value, unit, digitsFor(value, base, limits, boundOf(criterion.criterion)));
}

/** O fato pelo rótulo do contrato. */
export function factOf(criterion: SealCriterion, label: string) {
  return criterion.facts.find((fact) => fact.label === label);
}

/** O número de um fato, ou `null` sem ele. */
export function factNumber(criterion: SealCriterion, label: string): number | null {
  const text = factOf(criterion, label)?.value ?? null;
  const number = text === null ? Number.NaN : Number(text);
  return Number.isFinite(number) ? number : null;
}

export const brlText = (value: number, money: Money) => (Math.abs(value) >= 1_000_000 ? money.compact(value) : money.brl(value));

const yearsText = (years: number) => (years < 1 ? "menos de 1 ano" : counted(Math.floor(years), ["ano", "anos"]));

/** "28 anos em bolsa"; menos de um ano tem o próprio jeito de dizer. */
export function listedText(years: number | null | undefined): string {
  if (years === null || years === undefined) return "";
  return `${yearsText(years)} em bolsa`;
}

/* ---------- Motivos ---------- */

/** O último exercício que a CVM tem do critério: o fim do período ou o fato mais novo. */
function lastYear(criterion: SealCriterion): string | null {
  const to = criterion.period?.to ?? criterion.facts.at(-1)?.label ?? "";
  return /^\d{4}/.exec(to)?.[0] ?? null;
}

function staleText(criterion: SealCriterion): string {
  const year = lastYear(criterion);
  const base = "A empresa parou de entregar balanço à CVM.";
  return year ? `${base} O último é de ${year}.` : base;
}

/** A alavancagem com e sem os "outros valores a pagar": os dois números à vista, porque o estado depende deles. */
function elsewhereText(criterion: SealCriterion, money: Money): string {
  const without = factNumber(criterion, "without_other_payables");
  const withThem = factNumber(criterion, "with_other_payables");
  const other = factNumber(criterion, "other_payables");
  if (without === null || withThem === null || other === null) {
    return "O fundo tem “outros valores a pagar” que podem ser dívida, e eles mudam o estado.";
  }
  const limits = criterion.limits ? [criterion.limits.met, criterion.limits.caution] : [];
  const show = (value: number) => formatPercent(value, digitsFor(value, 1, limits, "max"));
  return `O fundo tem ${brlText(other, money)} em “outros valores a pagar”, que podem ser dívida. Sem eles, a alavancagem é ${show(without)}; com eles, ${show(withThem)}, e o estado muda.`;
}

/** O percentual que a empresa declarou, como veio ("80%"); sem ele, só que houve um. */
function declaredText(criterion: SealCriterion): string {
  const declared = factNumber(criterion, "declared");
  return declared === null ? "um percentual" : limitText(declared, "percent");
}

/** O ano em que a empresa respondeu ao informe de governança; vazio sem a data. */
export function reportYear(criterion: SealCriterion): string {
  return factOf(criterion, "governance_report")?.date?.slice(0, 4) ?? "";
}

/** O que não combina com o percentual declarado: a resposta do informe antes da lista da B3; vazio quando os fatos não dizem. */
function clashText(criterion: SealCriterion): string {
  const declared = factNumber(criterion, "declared");
  if (declared === null) return "";
  const report = factOf(criterion, "governance_report")?.value;
  const year = reportYear(criterion);
  const answer = year ? `a resposta da empresa em ${year}` : "a resposta mais nova da empresa";
  if (report === "yes" && declared < 100) return `${answer}: “Sim” seria 100%`;
  if (report === "partially" && declared === 0) return `${answer}: “Parcialmente” é mais que zero`;
  if (report === "no" && declared >= 100) return `${answer}: “Não” é menos que 100%`;
  const index = factOf(criterion, "itag");
  if (index?.value !== "listed" || declared !== 0) return "";
  const list = index.date ? `a lista da B3 de ${isoDay(index.date, true)}` : "a lista da B3";
  return `${list}, que traz este papel`;
}

function conflictText(criterion: SealCriterion): string {
  const clash = clashText(criterion);
  if (!clash) return "O percentual declarado em 2022 não combina com o que se leu depois.";
  return `O percentual de 2022 (${declaredText(criterion)}) não combina com ${clash}.`;
}

function noReportText(criterion: SealCriterion): string {
  const lead = `A empresa declarou ${declaredText(criterion)} em 2022`;
  const year = reportYear(criterion);
  return year
    ? `${lead}, mas o informe de governança de ${year} veio sem a resposta que diria se ainda vale.`
    : `${lead}, mas não há informe de governança recente na CVM para conferir se ainda vale.`;
}

/** Não lido não é não ter: sem o formulário, a frase não diz nada do papel. */
function notReadText(criterion: SealCriterion): string {
  if (factNumber(criterion, "declared") === null) return "O Prumo ainda não leu, na CVM, os documentos de onde sai o tag along de PN e unit.";
  return `A empresa declarou ${declaredText(criterion)} em 2022, mas o Prumo ainda não leu, na CVM, o informe de governança que diria se ainda vale.`;
}

type ReasonText = string | ((criterion: SealCriterion, money: Money) => string);

export const REASON_TEXT: Record<string, ReasonText> = {
  insufficient_history: "A CVM tem menos exercícios do que a conta pede, e os que faltam podem mudar a resposta.",
  stale_data: staleText,
  missing_figure: "Falta o número de algum dos 5 exercícios, e ele pode mudar a resposta.",
  no_listing_date: "O Prumo não tem a data em que a empresa entrou em bolsa, e ela pode mudar a resposta.",
  no_governance_data: "Este papel não está na série histórica da B3, e é dela que sai o nível de governança.",
  // Selo calculado antes de o Prumo ler o declarado: os três fatos ainda não vêm.
  no_tag_along_data: (criterion) =>
    readsDeclared(criterion)
      ? "O Formulário de Referência de 2022, o último com esse percentual na CVM, não traz um para este papel."
      : "Em ação PN e unit fora do Novo Mercado e do Nível 2, o tag along está no estatuto da empresa. O Prumo não tem esse número.",
  tag_along_conflict: conflictText,
  no_governance_report: noReportText,
  tag_along_not_read: notReadText,
  // A estabilidade sem nota diz o porquê na coluna do meio da seção, por extenso (`WhyNoGrade`).
  segment_not_graded: "Aqui a nota de estabilidade é sua.",
  stability_not_read: "O Prumo ainda não leu os balanços de todos os anos desde 2010.",
  debt_may_be_elsewhere: elsewhereText,
  no_quarterly_report: "Não há informe trimestral recente deste fundo na CVM.",
  no_properties: (criterion) =>
    criterion.criterion === "vacancy"
      ? "O informe trimestral não traz nenhum imóvel para renda, e sem ele não há vacância a medir."
      : "O informe trimestral não traz nenhum imóvel. O fundo pode ter os imóveis dentro de empresas, que o informe não lista.",
  implausible: "O informe trimestral traz um valor fora do possível (erro de preenchimento).",
  no_monthly_report: "Não há informe mensal recente com o balanço deste fundo na CVM.",
  no_net_assets: "O balanço do fundo não traz o patrimônio líquido.",
  financial_template: "Banco e seguradora: a dívida faz parte do negócio. Fica fora da conta do nível.",
  holding: "Holding: o lucro vem das empresas em que ela tem participação. Fica fora da conta do nível.",
};

const REASON_FALLBACK = "O Prumo não tem este número agora.";

/** O motivo no lugar do número; nunca um traço sozinho. */
export function reasonText(criterion: SealCriterion, money: Money): string {
  const text = REASON_TEXT[criterion.reason ?? ""] ?? REASON_FALLBACK;
  return typeof text === "string" ? text : text(criterion, money);
}

/** O motivo numa palavra ou duas, para a célula de Comparar. */
export const REASON_SHORT: Record<string, string> = {
  insufficient_history: "faltam exercícios",
  stale_data: "balanço antigo",
  missing_figure: "falta um exercício",
  no_listing_date: "sem a data em bolsa",
  no_governance_data: "fora da série da B3",
  no_tag_along_data: "sem percentual de 2022",
  tag_along_conflict: "fontes não combinam",
  no_governance_report: "sem informe para conferir",
  tag_along_not_read: "ainda não lido",
  stability_not_read: "ainda não lido",
  debt_may_be_elsewhere: "pode haver dívida em “outros valores a pagar”",
  no_quarterly_report: "sem informe trimestral",
  no_properties: "sem imóvel no informe",
  implausible: "valor fora do possível",
  no_monthly_report: "sem informe mensal",
  no_net_assets: "sem patrimônio líquido",
  financial_template: "banco ou seguradora",
  holding: "holding",
};

/* ---------- Observações ---------- */

function negativeEbitdaText(criterion: SealCriterion): string {
  const year = criterion.facts.find((fact) => fact.key)?.label;
  const lead = year ? `O EBITDA de ${year} foi zero ou negativo` : "O EBITDA de um dos anos foi zero ou negativo";
  return criterion.state === "met" ? `${lead}, e a empresa tinha mais caixa que dívida.` : `${lead}: não houve geração de caixa para pagar a dívida.`;
}

function otherPayablesText(criterion: SealCriterion, money: Money): string {
  const other = factNumber(criterion, "other_payables");
  const amount = other === null ? "" : `${brlText(other, money)} em `;
  return `O fundo também tem ${amount}“outros valores a pagar”; com eles, o estado é o mesmo.`;
}

type NoteText = string | ((criterion: SealCriterion, money: Money) => string);

export const NOTE_TEXT: Record<string, NoteText> = {
  legal_minimum: "Pelo menos 80%, o mínimo da lei para ação ON.",
  recently_listed: (criterion) => {
    const years = criterion.listed_years ?? null;
    if (years === null) return "O estado saiu do tempo em bolsa.";
    return `O estado saiu do tempo em bolsa: ${yearsText(years)}.`;
  },
  negative_ebitda: negativeEbitdaText,
  other_payables: otherPayablesText,
};

/** Onde está a resposta que falta, sem dizer o que fazer. */
export const STATUTE_NOTE = "Vale o que está no estatuto da empresa, que o Prumo não lê.";

/**
 * O tag along que a empresa declarou e não se confirmou depende do estatuto. No
 * que ainda não foi lido, não: ali falta a leitura, e ela vem sozinha.
 */
function dependsOnStatute(criterion: SealCriterion): boolean {
  const { reason } = criterion;
  return reason === "tag_along_conflict" || reason === "no_governance_report" || (reason === "no_tag_along_data" && readsDeclared(criterion));
}

/** A observação do critério; código desconhecido não inventa frase (o estado e o número continuam à vista). */
export function noteText(criterion: SealCriterion, money: Money): string {
  if (dependsOnStatute(criterion)) return STATUTE_NOTE;
  const text = NOTE_TEXT[criterion.note ?? ""];
  if (text === undefined) return "";
  return typeof text === "string" ? text : text(criterion, money);
}

/* ---------- Fonte e período ---------- */

export const SEAL_SOURCE_TEXT: Record<string, string> = {
  cvm_annual: "balanços anuais da CVM",
  b3_governance: "nível de governança na B3",
  cvm_reference_form: "Formulário de Referência de 2022, na CVM",
  cvm_fund_quarterly: "informe trimestral do fundo na CVM",
  cvm_fund_monthly: "informe mensal do fundo na CVM",
  person: "sua nota",
  calculated: "balanços anuais da CVM e IBGE",
};

/** "2021–2025 · balanços anuais da CVM"; fonte desconhecida deixa só o período. */
export function sourceLine(criterion: SealCriterion): string {
  const { source } = criterion;
  if (criterion.criterion === "segment") return stabilitySource(criterion);
  const base = SEAL_SOURCE_TEXT[source ?? ""] ?? "";
  const text = source === "cvm_annual" && criterion.criterion === "profit" ? `${base}; tempo em bolsa, CVM e B3` : base;
  return [periodText(criterion.period), text].filter(Boolean).join(" · ");
}

/** A estabilidade: com a calculada, a fonte é a conta dela, valha qual valer; sem nota nenhuma, nenhuma fonte. */
function stabilitySource({ calculated, grade }: SealCriterion): string {
  if (calculated) return `${periodText(calculated.period)} · ${SEAL_SOURCE_TEXT.calculated}`;
  return grade ? (SEAL_SOURCE_TEXT.person ?? "") : "";
}

/* ---------- Limites por extenso ---------- */

/** De quantos exercícios sai a conta do lucro: o maior limite possível. */
const PROFIT_YEARS = 10;

/**
 * A linha do limite de cada critério, na unidade dele e com os números da
 * pessoa. O mínimo é "a partir de", como em Ajustes: "com 10" pode ser lido como
 * exatamente 10. Só o lucro em 10 de 10 não tem o que passar.
 */
export function limitLine(criterion: SealCriterion): string {
  if (criterion.criterion === "segment") return "Estável atende; intermediário, atenção; instável, não atende";
  const { limits, unit } = criterion;
  if (!limits) return "";
  const met = limitText(limits.met, unit);
  const caution = limitText(limits.caution, unit);
  if (criterion.criterion === "profit") {
    const listed = limits.listed_met ?? 0;
    const lead = limits.met >= PROFIT_YEARS ? "com" : "a partir de";
    return `Atende ${lead} ${met} de ${PROFIT_YEARS} e ${counted(listed, ["ano", "anos"])} em bolsa`;
  }
  const bound = boundOf(criterion.criterion) === "max" ? "até" : "a partir de";
  return `Atende ${bound} ${met}; atenção ${bound} ${caution}`;
}

/* ---------- Tag along ---------- */

/** O nível de governança da B3, com o verbete quando ele aparece no glossário. */
export const GOVERNANCE_TEXT: Record<string, string> = {
  novo_mercado: "Novo Mercado",
  level_2: "Nível 2",
  level_1: "Nível 1",
  basic: "fora dos níveis de governança da B3",
};

export const SHARE_TYPE_TEXT: Record<string, string> = { common: "ação ON", preferred: "ação PN", unit: "unit" };

/** "Novo Mercado · ação ON"; vazio sem o dado. */
export function governanceText(criterion: SealCriterion): string {
  const level = GOVERNANCE_TEXT[factOf(criterion, "governance")?.value ?? ""];
  const share = SHARE_TYPE_TEXT[factOf(criterion, "share_type")?.value ?? ""];
  return [level, share].filter(Boolean).join(" · ");
}

/**
 * O tag along sai do que a empresa declarou? É a presença do fato que diz (com o
 * número ou sem ele): PN e unit fora do Novo Mercado e do Nível 2.
 */
export function readsDeclared(criterion: SealCriterion): boolean {
  return factOf(criterion, "declared") !== undefined;
}

/** De quando é o número declarado. O ano é o do formulário, sempre 2022: a versão que valeu pode ter sido entregue depois. */
export const DECLARED_IN = "declarado em 2022";

/** Uma resposta: a palavra que se lê primeiro e o resto da frase, com a pontuação dele. */
export type ReadingAnswer = { word: string; rest: string };

export const FORM_READING = "Formulário de Referência de 2022";
export const REPORT_READING = "Informe de governança";
export const INDEX_READING = "Lista da B3 (ITAG)";

/** O que o formulário traz quando não traz o número. */
export const NO_PERCENT: ReadingAnswer = { word: "Sem percentual", rest: " para este papel" };

/** A resposta do informe: a oferta por venda do controle vai a todos, pelo mesmo preço? */
export const REPORT_ANSWER: Record<string, ReadingAnswer> = {
  yes: { word: "Sim", rest: ": a oferta vai a todas as ações, pelo mesmo preço" },
  partially: { word: "Parcialmente", rest: ": a empresa segue a prática em parte, e o informe não separa ON de PN" },
  no: { word: "Não", rest: ": a oferta não vai a todas as ações pelo mesmo preço" },
  not_read: { word: "Ainda não lido", rest: " na CVM" },
};

/** O informe sem resposta (`null`): entregue sem o item, ou nenhum recente. */
export const REPORT_SILENT: ReadingAnswer = { word: "Sem resposta", rest: ": o informe foi entregue sem esse item" };
export const REPORT_NONE: ReadingAnswer = { word: "Sem informe recente", rest: " na CVM" };

/** Fora da lista vem sempre com a ressalva: a ausência não conta contra o papel. */
export const INDEX_ANSWER: Record<string, ReadingAnswer> = {
  listed: { word: "Está na lista", rest: ": tem mais tag along do que a lei obriga; a lista não diz quanto" },
  not_listed: { word: "Não está na lista", rest: ": não prova nada, porque nem todo papel com tag along entra nela" },
  not_read: { word: "Ainda não lida", rest: "" },
};

/* ---------- Nota de estabilidade ---------- */

/*
 * Os nomes, as respostas, os significados e as perguntas são os mesmos no
 * assistente (`backend/src/domain/seal/grades.rs`) e em docs/selo.md: um teste
 * do servidor confere os três.
 */

export const GRADE_TEXT: Record<SealGrade, string> = { perennial: "Estável", intermediate: "Intermediário", unstable: "Instável" };

export const GRADE_QUESTIONS_TITLE = "Para pensar na sua nota";

/** As perguntas que ajudam a escolher; "sim" puxa sempre para Estável. Só orientam: nada guarda a resposta. */
export const GRADE_QUESTIONS: readonly string[] = [
  "Na crise, os clientes continuam comprando ou alugando?",
  "A receita vem de contrato longo ou de conta de todo mês?",
  "Juros, dólar e matéria-prima pesam pouco no resultado?",
];

export const GRADE_ANSWERS_TITLE = "O que cada nota quer dizer";

/** As respostas às perguntas que costumam levar a cada nota. */
export const GRADE_ANSWERS: Record<SealGrade, string> = {
  perennial: "sim nas três",
  intermediate: "sim em uma ou duas",
  unstable: "não nas três",
};

/** O que cada nota quer dizer: a definição, não uma sugestão. */
export const GRADE_MEANING: Record<SealGrade, string> = {
  perennial: "o negócio dá resultado em qualquer fase da economia",
  intermediate: "o resultado varia com a economia",
  unstable: "o resultado muda muito de uma fase da economia para outra",
};

/** As respostas e a nota a que costumam levar, numa frase só. */
export const GRADE_KEY = "Sim nas três: Estável. Sim em uma ou duas: Intermediário. Não nas três: Instável.";

export const GRADE_OPINION = "As perguntas só ajudam a pensar: o Prumo não guarda as respostas nem muda a nota por elas.";

/** Por que o FII não tem calculada: na seção dele e no painel dos segmentos. */
export const FUND_GRADE_NOTE = "O FII não tem nota calculada: os dados públicos não bastam para uma. Vale só a sua.";

export const NO_SEGMENT = "Sem segmento declarado";

/** "Sem nota" quando não há: o que a linha diz depois de "antes:". */
export function gradeWord(grade: SealGrade | null | undefined): string {
  return grade ? GRADE_TEXT[grade] : "sem nota";
}

/* ---------- O que vale nas telas todas ---------- */

export const PANEL_INFO =
  "Quatro critérios, cada um com o seu limite, todos de dado público. Nos FIIs, a estabilidade é a sua nota. É outra coisa que os Seus critérios, que são as perguntas do checklist.";

export const COMPARE_INFO =
  "Cada coluna é um ativo e cada linha, um critério do selo, com os seus limites. Não há ordem nem destaque: a tabela não diz qual escolher.";

export const NOT_A_RECOMMENDATION = "O selo não olha o preço e não é recomendação. Não entra na nota do ativo, no aporte nem na cesta.";

/** O rodapé da seção: o que o selo não faz e de quando são os números. */
export function footerText(computedAt: string | null): string {
  if (!computedAt) return NOT_A_RECOMMENDATION;
  return `${NOT_A_RECOMMENDATION} Números de ${stampText(computedAt)}.`;
}

const TIME = new Intl.DateTimeFormat("pt-BR", { hour: "2-digit", minute: "2-digit", timeZone: "America/Sao_Paulo" });

/** "22/12/2026 18:00", na hora de Brasília como as outras datas do app. */
function stampText(iso: string): string {
  return `${formatDay(iso)} ${TIME.format(new Date(iso))}`;
}

/* ---------- O quanto a nota calculada acerta ---------- */

/**
 * A conferência da regra, fixa: a nota calculada só com 2010 a 2017 e os anos
 * no prejuízo de 2018 a 2025, em % dos anos. São os números de docs/selo.md
 * ("O quanto ela acerta"), e um teste compara os dois.
 */
export const GRADE_CHECK: {
  companies: number;
  operation: Record<SealGrade, number>;
  net: Record<SealGrade, number>;
} = {
  companies: 291,
  operation: { perennial: 5, intermediate: 17, unstable: 30 },
  net: { perennial: 15, intermediate: 24, unstable: 40 },
};

/** Os dois limites de um critério, pela chave (`listed_*` e `profit_*` são os do lucro). */
export const LIMIT_PAIRS: ReadonlyArray<{ criterion: SealCriterionCode; kind: SealKind; met: SealLimitKey; caution: SealLimitKey }> = [
  { criterion: "profit", kind: "company", met: "profit_met_years", caution: "profit_caution_years" },
  { criterion: "profit", kind: "company", met: "listed_met_years", caution: "listed_caution_years" },
  { criterion: "debt", kind: "company", met: "debt_met_max", caution: "debt_caution_max" },
  { criterion: "tag_along", kind: "company", met: "tag_along_met_min", caution: "tag_along_caution_min" },
  { criterion: "vacancy", kind: "fund", met: "vacancy_met_max", caution: "vacancy_caution_max" },
  { criterion: "properties", kind: "fund", met: "properties_met_min", caution: "properties_caution_min" },
  { criterion: "leverage", kind: "fund", met: "leverage_met_max", caution: "leverage_caution_max" },
];
