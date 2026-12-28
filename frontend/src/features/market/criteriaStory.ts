import type {
  BasketSettings,
  BasketSkip,
  Candidate,
  CandidateOrigin,
  CriteriaCounts,
  CriteriaMarket,
  CriteriaReading,
  CriteriaScale,
  OffClass,
  RowCriteria,
} from "../../api/basketTypes";
import type { Evidence, EvidenceReason } from "../../api/autoAnswersTypes";
import { assetPath } from "../../lib/assetPage";
import { formatPercent, formatSignedQuantity, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { ONLY_YOU, REASON_TEXT } from "../autoAnswers/autoAnswersStory";

/*
 * O texto da régua da pessoa ("Seus critérios", proposta §§ 1.4 e 4.3.7;
 * telas-f2-h §§ 0 e 3): a célula, a folha "De onde vem", o aviso fixo de quem
 * está fora da carteira e os motivos da cesta. Funções puras, testadas; nunca
 * "nota do Prumo", ordem como juízo ou conselho. A régua é dos critérios da
 * pessoa, aplicados a dado público.
 */

/** O endereço da seção "Seus critérios" da Página do ativo (onde "Estudar" chega). */
export function studyHref(symbol: string): string {
  return `#/${assetPath(symbol)}?secao=${SECTION_ID}`;
}

/** O desenho do traço de uma resposta: cheio no Sim, vazado no Não, pontilhado sem dado. */
export function tickKind(answer: boolean | null): "yes" | "no" | "none" {
  if (answer === null) return "none";
  return answer ? "yes" : "no";
}

/**
 * Os motivos que nomeiam a fonte: nos EUA o balanço vem da SEC, não da CVM
 * (os textos de REASON_TEXT são os da B3, do autopreenchimento).
 */
const US_REASON_TEXT: Partial<Record<EvidenceReason, string>> = {
  no_cvm_data: "a SEC não tem dado deste ativo",
  insufficient_history: "a SEC tem menos anos de histórico do que a pergunta pede",
  stale_data: "o relatório mais novo na SEC é antigo demais",
  missing_figure: "a SEC não traz o número de algum dos anos",
};

/** O motivo de uma resposta em branco, pela fonte do mercado (sem motivo: só a pessoa responde). */
export function reasonOf(evidence: Evidence, market: CriteriaMarket): string {
  if (!evidence.reason) return ONLY_YOU;
  return (market === "us" ? US_REASON_TEXT[evidence.reason] : undefined) ?? REASON_TEXT[evidence.reason];
}

/** A pergunta sem resposta do dado público: o motivo, e que conta zero. */
export function blankEvidenceText(evidence: Evidence, market: CriteriaMarket = "b3"): string {
  return `Sem dado: ${reasonOf(evidence, market)}. Conta zero na parte calculável.`;
}

/** A pergunta fora da régua do ativo: só o motivo (ela não conta). */
export function outEvidenceText(evidence: Evidence, market: CriteriaMarket = "b3"): string {
  const why = reasonOf(evidence, market);
  return `${why.charAt(0).toLocaleUpperCase("pt-BR")}${why.slice(1)}.`;
}

/** A âncora da seção na Página do ativo. */
export const SECTION_ID = "seus-criterios";

/** O nome da coluna e da seção, sempre o mesmo. */
export const CRITERIA_NAME = "Seus critérios";

/** O aviso fixo acima da tabela do Rastreador (§ 4.3.7, texto exato). */
export const SCREEN_NOTICE =
  "A coluna Seus critérios mostra o que o dado público responde das suas perguntas. É informação para estudar, não recomendação: a ordem é a que você escolher, e nenhum papel entra no seu aporte sem estar na carteira e avaliado por você.";

/** O nome do questionário que mediu, para "7 critérios de FII". */
export const SCALE_NOUN: Record<CriteriaScale, string> = {
  stocks: "ação",
  real_estate: "FII",
  etf: "ETF",
  us_stocks: "empresa dos EUA",
  us_reits: "REIT",
  us_etf: "ETF dos EUA",
};

/** De onde vem o papel, curto (embaixo do nome na cesta). */
export const ORIGIN_LABEL: Record<CandidateOrigin, string> = {
  b3_stock: "B3 · ação",
  b3_unit: "B3 · unit",
  b3_fund: "B3 · FII",
  b3_etf: "B3 · ETF",
  us_stock: "EUA · lista de estudo",
  us_reit: "EUA · lista de estudo",
  us_etf: "EUA · lista de estudo",
};

/** Respondidas pelo dado público e regras na régua (as fora da régua não contam). */
export function answeredOf(counts: CriteriaCounts): { answered: number; rules: number } {
  return { answered: counts.yes + counts.no, rules: counts.yes + counts.no + counts.no_data };
}

/** `9 critérios de ação`: quantas regras a régua tem e de que questionário. */
export function scaleText(counts: CriteriaCounts, scale: CriteriaScale): string {
  const { rules } = answeredOf(counts);
  return `${rules} ${plural(rules, ["critério", "critérios"])} de ${SCALE_NOUN[scale]}`;
}

/** `5 sim · 1 não · 1 sem dado · 2 fora da régua`: a contagem, com a palavra (nunca só cor). */
export function countsText(counts: CriteriaCounts): string {
  return countsParts(counts).join(" · ");
}

/** As partes da contagem, para a célula quebrar entre elas e nunca no meio de uma. */
export function countsParts(counts: CriteriaCounts): string[] {
  const parts = [`${counts.yes} sim`, `${counts.no} não`];
  if (counts.no_data > 0) parts.push(`${counts.no_data} sem dado`);
  if (counts.out_of_scale > 0) parts.push(`${counts.out_of_scale} fora da régua`);
  return parts;
}

/** `84,6%`: a aderência sempre com uma casa (com zero, apareceriam empates que não existem). */
export function formatAdherence(value: number): string {
  return formatPercent(value, 1);
}

type Measured = CriteriaCounts & Pick<RowCriteria, "adherence_percent" | "sufficient">;

/**
 * A segunda linha da célula: "84,6% da régua · 6 de 7 respondidas"; com
 * cobertura abaixo do mínimo, "dado insuficiente (2 de 9)"; sem pergunta
 * ligada, "nenhuma pergunta ligada".
 */
export function adherenceText(criteria: Measured): string {
  const { answered, rules } = answeredOf(criteria);
  if (rules === 0 || criteria.adherence_percent === null) return "nenhuma pergunta ligada";
  if (!criteria.sufficient) return `dado insuficiente (${answered} de ${rules})`;
  return `${formatAdherence(criteria.adherence_percent)} da régua · ${answered} de ${rules} ${plural(answered, ["respondida", "respondidas"])}`;
}

/** `+12`, `0`, `−3`: nota com o sinal escrito. */
export function signed(score: number): string {
  return formatSignedQuantity(score, false);
}

/** O selo de quem está na carteira: "na carteira · nota completa +12". */
export function portfolioBadge(fullScore: number | null): string {
  return fullScore === null ? "na carteira" : `na carteira · nota completa ${signed(fullScore)}`;
}

/** `de −10 a +18`: o intervalo da nota completa possível de quem está fora. */
export function rangeText(range: readonly [number, number]): string {
  return `de ${signed(range[0])} a ${signed(range[1])}`;
}

/**
 * O aviso fixo de quem está fora da carteira (proposta § 1.4, texto exato; N
 * = respondidas pelo dado público, M = perguntas do questionário), junto de
 * cada linha de fora nas listas curtas, nunca só no rodapé.
 */
export function outsideNotice(answered: number, questions: number): string {
  return `Fora da sua carteira. Esta nota é só a parte que o dado público responde: ${answered} de ${questions} ${plural(questions, ["pergunta", "perguntas"])} dos seus critérios. Antes de qualquer aporte, estude o ativo e responda todas as perguntas dele; só depois de cadastrado e avaliado por você ele entra no plano.`;
}

/** A forma curta do aviso, na linha das tabelas de universo (o inteiro fica acima da tabela). */
export function shortOutside(answered: number, questions: number): string {
  return `Fora da carteira: só a parte calculável (${answered} de ${questions} ${plural(questions, ["pergunta", "perguntas"])})`;
}

/**
 * A frase do topo da folha e da seção: "O dado público responde 6 das suas 7
 * perguntas ligadas de FII: 5 sim e 1 não."
 */
export function criteriaHeadline(counts: CriteriaCounts, scale: CriteriaScale | null): string {
  const { answered, rules } = answeredOf(counts);
  if (scale === null) return "Nenhuma pergunta sua ligada a uma regra automática tem resposta no dado público para este ativo.";
  if (rules === 0) return `Nenhuma pergunta sua de ${SCALE_NOUN[scale]} tem regra automática: não há parte calculável.`;
  const of = `${answered === rules ? "as" : "das"} suas ${rules} ${plural(rules, ["pergunta ligada", "perguntas ligadas"])} de ${SCALE_NOUN[scale]}`;
  const head = answered === rules ? `O dado público responde ${of}` : `O dado público responde ${answered} ${of}`;
  return `${head}: ${counts.yes} sim e ${counts.no} não.`;
}

/** O rodapé da folha: o intervalo possível e quantas perguntas só a pessoa responde. */
export function rangeFooter(range: readonly [number, number], unanswered: number): string {
  const left = unanswered === 1 ? "Falta 1 pergunta que só você responde." : `Faltam ${unanswered} perguntas que só você responde.`;
  return `Nota completa possível: ${rangeText(range)}. ${left}`;
}

/** A linha de quem já está na carteira: a nota é a dela, com as respostas dela. */
export function insideLine(fullScore: number | null): string {
  return fullScore === null ? "Na sua carteira, ainda sem nota sua." : `Na sua carteira: nota completa ${signed(fullScore)}, com as suas respostas.`;
}

const OFF_CLASS_WHAT: Record<OffClass, string> = {
  precious_metal: "ETF de ouro ou prata",
  commodity: "ETF de futuro de commodity (boi gordo, milho, petróleo)",
  currency: "ETF de dólar",
};

/**
 * O ETF da B3 que não cabe em classe nenhuma: o que ele segue e por que fica
 * fora da cesta e da régua das classes (o Prumo não tem classe para metal,
 * commodity nem moeda).
 */
export function offClassText(offClass: OffClass): string {
  return `${OFF_CLASS_WHAT[offClass]}: não é ação, FII, renda fixa nem cripto, e o Prumo não tem classe para ele. Fica fora da cesta e da régua das classes; a parte calculável abaixo é pela régua de ETF.`;
}

/** O estado da leitura, quando não está pronta (`null` com a régua pronta). */
export function readingText(reading: CriteriaReading, market: "b3" | "us" = "b3"): string | null {
  switch (reading) {
    case "pending":
      return market === "us"
        ? "A SEC e o Yahoo ainda estão lendo este papel; a régua aparece quando a leitura terminar."
        : "Dado em leitura: a régua se completa quando a leitura terminar.";
    case "sec_disabled":
      return "A leitura da SEC está desligada neste servidor: sem as respostas que vêm dos balanços.";
    case "no_sec_data":
      return "A SEC não tem balanço deste papel: as respostas que vêm dos balanços ficam sem dado.";
    default:
      return null;
  }
}

/** `R$ 4,2 mi por dia`: a liquidez média de 30 pregões pela máscara do olho. */
export function liquidityText(value: number | null, money: Money): string {
  return value === null ? "sem dado" : `${money.compact(value)} por dia`;
}

/** Por que o papel ficou fora da cesta, com o número que a frase cita (§ 4.3.4). */
export function exclusionText(row: Candidate, settings: BasketSettings, money: Money): string {
  const { answered, rules } = answeredOf(row);
  if (row.reading === "sec_disabled") return "fora: a leitura da SEC está desligada";
  if (row.reading === "pending" && row.market === "us") return "fora: régua em leitura (lista de estudo)";
  switch (row.excluded_reason) {
    case "no_calculable_score":
      return "fora: sem parte calculável (nenhuma regra responde aqui)";
    case "insufficient_data":
      return `fora: dado insuficiente (${answered} de ${rules}; o mínimo é metade e 3)`;
    case "negative_calculable_score":
      return `fora: parte calculável negativa (${signed(row.calculable_score)})`;
    case "negative_full_score":
      return `fora: sua nota completa é ${signed(row.full_score ?? 0)}`;
    case "above_ceiling":
      return "fora: acima do teto que você escolheu";
    case "ceiling_unavailable":
      return "fora: o teto que você escolheu não tem como ser calculado agora";
    case "no_price":
      return "fora: sem fechamento nos últimos 10 dias";
    case "low_liquidity":
      return `fora: liquidez de ${liquidityText(row.liquidity, money)}, abaixo do seu mínimo de ${money.compact(settings.min_liquidity)}`;
    case "judicial_recovery":
      return "fora: em recuperação judicial (cadastro da CVM)";
    case "stopped":
      return "fora: não pagou nada em 12 meses";
    case "insufficient_history":
      return "fora: paga há menos de 12 meses";
    case "no_income_data":
      return "fora: sem dado de provento ainda";
    default:
      return "fora";
  }
}

/** Por que um elegível ficou de fora na diversificação (§ 4.3.4, passo 4). */
export function skipText(skip: BasketSkip, settings: BasketSettings): string {
  switch (skip.code) {
    case "same_issuer":
      return `pulado: mesmo emissor que ${skip.as}`;
    case "segment_full":
      return `pulado: já há ${settings.max_per_segment} de ${skip.segment} (seu teto por segmento)`;
    case "index_taken":
      return `pulado: mesmo índice que ${skip.as}`;
    case "basket_full":
      return `elegível: a cesta já tem ${settings.basket_size}`;
  }
}

/** O estado da linha na cesta: "na cesta", "pulado: …", "elegível: …" ou "fora: …". */
export function basketState(row: Candidate, settings: BasketSettings, money: Money): string {
  if (row.selected) return "na cesta";
  if (row.skipped) return skipText(row.skipped, settings);
  return exclusionText(row, settings, money);
}

/**
 * "O seu número" do Rastreador: a régua nos papéis da carteira que estão na
 * tabela (`null` sem nenhum com régua suficiente).
 */
export function screenerYours(rows: ReadonlyArray<{ symbol: string; criteria?: RowCriteria | null }>): string | null {
  const held = rows.filter((r) => r.criteria?.in_portfolio && r.criteria.sufficient && r.criteria.adherence_percent !== null);
  const values = held.map((r) => r.criteria?.adherence_percent ?? 0);
  const [only] = held;
  if (!only) return null;
  if (held.length === 1) return `No papel da sua carteira nesta tabela, ${only.symbol}, a régua dos seus critérios está em ${formatAdherence(values[0] ?? 0)}.`;
  const low = Math.min(...values);
  const high = Math.max(...values);
  return `Nos ${held.length} papéis da sua carteira nesta tabela, a régua dos seus critérios vai de ${formatAdherence(low)} a ${formatAdherence(high)}.`;
}

/** O que a régua mede e como ler (o mesmo texto no Rastreador, na cesta e na Página do ativo). */
export const CRITERIA_HOW = {
  measures:
    "Das suas perguntas ligadas a uma regra automática, quanto o dado público responde a favor, em cada ativo, com a evidência de cada resposta.",
  scale:
    "100% é a régua toda a favor; dado faltando puxa para o meio. É limiar, não qualidade: 84% de um FII não se compara a 84% de uma ação, e a parte calculável cobre só parte das perguntas: o intervalo ao lado diz até onde a nota completa pode ir.",
  tableInfo:
    "Seus critérios: das suas perguntas ligadas a uma regra automática, quantas o dado público responde Sim e quantas Não. Sem dado conta zero; fora da régua (a regra não se aplica ao papel) não conta.",
} as const;

type Summed = CriteriaCounts & Pick<RowCriteria, "adherence_percent" | "sufficient"> & { full_score_range: readonly [number, number] | null };

/** Embaixo do título da seção, fora da carteira: "84,6% da régua · nota completa possível de −10 a +18". */
export function outsideSubline(data: Summed): string {
  const head = data.sufficient && data.adherence_percent !== null ? `${formatAdherence(data.adherence_percent)} da régua` : adherenceText(data);
  return data.full_score_range ? `${head} · nota completa possível ${rangeText(data.full_score_range)}` : head;
}

type InsideData = CriteriaCounts & { full_score: number | null };

/** O resumo de quem está na carteira, sem repetir a evidência (ela vive na aba Nota). */
export function insideSummary(data: InsideData): string {
  const calc = answeredOf(data).rules > 0 ? ` A parte calculável: ${countsText(data)}.` : "";
  if (data.full_score === null) return `Na sua carteira, ainda sem nota sua.${calc}`;
  return `Na sua carteira, a nota completa é ${signed(data.full_score)}, com as suas respostas.${calc}`;
}

/**
 * O aviso inteiro, uma vez acima de uma tabela de universo (a régua da página Cesta): as
 * linhas de fora levam só a forma curta (telas-f2-h § 0).
 */
export const TABLE_OUTSIDE_NOTICE =
  "Nesta tabela, quem está fora da sua carteira mostra só a parte que o dado público responde das suas perguntas. Antes de qualquer aporte, estude o ativo e responda todas as perguntas dele; só depois de cadastrado e avaliado por você ele entra no plano.";

/** A régua vale (cobertura de metade e ao menos 3 respondidas, proposta § 4.3.2). */
export function isSufficient(counts: CriteriaCounts): boolean {
  const { answered, rules } = answeredOf(counts);
  return rules > 0 && answered >= 3 && answered * 2 >= rules;
}

/** O aviso do painel de uma classe dos EUA com a SEC desligada. */
export const SEC_OFF_PANEL =
  "A leitura da SEC está desligada neste servidor: os papéis dos EUA da sua lista ficam sem parte calculável e fora da cesta.";

/** A lista de estudo dos EUA vazia, no painel das classes dos EUA (o link vai junto). */
export const EMPTY_STUDY_LIST = "Sua lista de estudo dos EUA está vazia: aqui entram só os ETFs da B3 e a sua carteira. Ponha papéis em";
