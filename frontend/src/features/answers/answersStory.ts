import type { AnswerAction, AnswerCounts, AnswerEvent, AnswerMarket, AnswerOrigin, AssetAnswers, CalculablePart, McpBatch, QuestionnaireProgress } from "../../api/answersTypes";
import type { Evidence, EvidenceReason } from "../../api/autoAnswersTypes";
import { formatSignedQuantity, plural } from "../../lib/format";
import { reasonOf } from "../market/criteriaStory";

/*
 * O texto das respostas do questionário fora da carteira, do histórico e do
 * lote do assistente (designer.md §§ 2 e 3; docs/design.md, "Seus critérios").
 * Funções puras, testadas. As palavras fixas: "Sim", "Não", "sem resposta";
 * origens "na tela", "via MCP · <cliente>", "desfeito na tela", "limpas na
 * tela", "veio da carteira", "veio do estudo". Nunca o texto de uma pergunta
 * real: elas só existem no banco da pessoa.
 */

/**
 * Os motivos **estruturais** (a regra não se aplica ao ativo): o mesmo `match`
 * de `backend/src/domain/strategy/basket.rs::structural`. O resto é falta de
 * dado, que pode chegar.
 */
const STRUCTURAL: ReadonlySet<EvidenceReason> = new Set<EvidenceReason>([
  "not_applicable",
  "young_registration",
  "private_control",
  "no_tenant_data",
  "wrong_kind",
  "not_listed_on_b3",
  "no_founding_data_us",
  "no_control_data_us",
  "no_occupancy_data",
  "gaap_book_value",
  "no_us_universe",
  "not_an_etf",
  "index_not_open",
  "not_an_index_fund",
  "no_open_data",
  "feeder_fund",
  "sec_disabled",
]);

export function isStructural(reason: EvidenceReason | null): boolean {
  return reason !== null && STRUCTURAL.has(reason);
}

const BRT = "America/Sao_Paulo";
const dayFmt = new Intl.DateTimeFormat("pt-BR", { day: "2-digit", month: "2-digit", year: "numeric", timeZone: BRT });
const shortFmt = new Intl.DateTimeFormat("pt-BR", { day: "2-digit", month: "2-digit", timeZone: BRT });
const timeFmt = new Intl.DateTimeFormat("pt-BR", { hour: "2-digit", minute: "2-digit", hourCycle: "h23", timeZone: BRT });

/** `09/12/2026`, no dia de Brasília. */
export function day(iso: string): string {
  return dayFmt.format(new Date(iso));
}

/** `09/12/2026 14:32`, no horário de Brasília. */
export function dayTime(iso: string): string {
  return `${day(iso)} ${timeFmt.format(new Date(iso))}`;
}

/** `09/12/2026 às 14:32`. */
export function dayAtTime(iso: string): string {
  return `${day(iso)} às ${timeFmt.format(new Date(iso))}`;
}

/** `09/12`. */
export function shortDay(iso: string): string {
  return shortFmt.format(new Date(iso));
}

/** `09/12 às 14:32`. */
export function shortDayAtTime(iso: string): string {
  return `${shortDay(iso)} às ${timeFmt.format(new Date(iso))}`;
}

/** `+6`, `0`, `−2`: a nota com o sinal escrito. */
export function signedScore(score: number): string {
  return formatSignedQuantity(score, false);
}

/** "Sim", "Não" ou "sem resposta". */
export function answerValueWord(value: boolean | null): string {
  if (value === null) return "sem resposta";
  return value ? "Sim" : "Não";
}

/** A origem de uma resposta: "na tela", "via MCP · Claude" ou só "via MCP" (o assistente não se identificou). */
export function originLabel(origin: AnswerOrigin, clientName: string | null): string {
  if (origin === "app") return "na tela";
  return clientName ? `via MCP · ${clientName}` : "via MCP";
}

/** A origem de uma mudança do histórico, com o que ela foi. */
export function eventOriginLabel(event: { origin: AnswerOrigin; action: AnswerAction; client_name: string | null }): string {
  const by = event.origin === "app" ? "na tela" : "via MCP";
  switch (event.action) {
    case "answer":
      return originLabel(event.origin, event.client_name);
    case "undo":
      return `desfeito ${by}`;
    case "clear":
      return `limpas ${by}`;
    case "from_portfolio":
      return "veio da carteira";
    case "from_study":
      return "veio do estudo";
  }
}

/** O nome do questionário, para "perguntas ligadas de ação". */
export function questionnaireNoun(questionnaire: string, market: AnswerMarket): string {
  if (questionnaire === "stocks") return market === "us" ? "empresa dos EUA" : "ação";
  if (questionnaire === "real_estate") return market === "us" ? "REIT" : "FII";
  return "ETF";
}

const perguntas = (n: number) => plural(n, ["pergunta", "perguntas"]);

/** "(4 por você, 8 pelo dado)": só as partes que existem. */
function byWhom(counts: AnswerCounts): string {
  const parts = [counts.mine > 0 ? `${counts.mine} por você` : "", counts.by_data > 0 ? `${counts.by_data} pelo dado` : ""].filter(Boolean);
  return parts.length > 0 ? ` (${parts.join(", ")})` : "";
}

/**
 * A frase-resposta da seção (designer.md D2.6): sem resposta da pessoa, o que
 * o dado público responde (a frase de antes); com alguma, quantas de quantas
 * e por quem; com todas, a nota completa.
 */
export function studyHeadline(data: Pick<AssetAnswers, "counts" | "calculable" | "questionnaire" | "market" | "score_so_far">): string {
  const { counts, calculable } = data;
  const noun = questionnaireNoun(data.questionnaire, data.market);
  if (counts.total === 0) return `Nenhuma pergunta no seu questionário de ${noun}: crie as suas em Critérios.`;
  if (counts.answered === 0) return `Nenhuma das ${counts.total} ${perguntas(counts.total)} respondida ainda.`;
  if (counts.answered === counts.total) {
    const all = counts.total === 1 ? "A pergunta respondida" : `As ${counts.total} perguntas respondidas`;
    return `${all}: ${counts.yes} sim e ${counts.no} não. Nota completa ${signedScore(data.score_so_far)}.`;
  }
  if (counts.mine === 0 && calculable.rules > 0) {
    const answered = calculable.yes + calculable.no;
    const linked = plural(calculable.rules, ["pergunta ligada", "perguntas ligadas"]);
    const of = answered === calculable.rules ? `as suas ${calculable.rules} ${linked}` : `${answered} das suas ${calculable.rules} ${linked}`;
    return `O dado público responde ${of} de ${noun}: ${calculable.yes} sim e ${calculable.no} não.`;
  }
  return `${counts.answered} de ${counts.total} ${perguntas(counts.total)} respondidas${byWhom(counts)}: ${counts.yes} sim e ${counts.no} não.`;
}

/** "nota até agora +6": a nota com parte das perguntas respondida. */
function scoreSoFarText(score: number): string {
  return `nota até agora ${signedScore(score)}`;
}

/** "pode ir de −2 a +14 com as 8 que faltam". */
function scoreRangeText(range: { min: number; max: number }, unanswered: number): string {
  const left = unanswered === 1 ? "com a que falta" : `com as ${unanswered} que faltam`;
  return `pode ir de ${signedScore(range.min)} a ${signedScore(range.max)} ${left}`;
}

/** "nota até agora +6", "pode ir de −2 a +14 com as 8 que faltam" (as partes quebram entre si, nunca no meio). */
export function scoreParts(data: Pick<AssetAnswers, "counts" | "score_so_far" | "full_score_range">): string[] {
  const { counts } = data;
  if (counts.answered === 0 || counts.unanswered === 0) return [];
  return [scoreSoFarText(data.score_so_far), scoreRangeText(data.full_score_range, counts.unanswered)];
}

/** "7 sim · 1 não · 1 sem dado": a parte calculável, com a palavra (nunca só o traço). */
export function calculableParts(part: CalculablePart): string[] {
  const parts = [`${part.yes} sim`, `${part.no} não`];
  if (part.no_data > 0) parts.push(`${part.no_data} sem dado`);
  return parts;
}

/** Onde as respostas de fora ficam guardadas: os seguidos (B3) ou a lista de estudo (EUA). */
function keptIn(market: AnswerMarket): string {
  return market === "us" ? "a sua lista de estudo" : "os seus seguidos";
}

/** O aviso fixo com resposta da pessoa (designer.md D2.7). */
export function studyNotice(symbol: string, market: AnswerMarket): string {
  return `Fora da sua carteira: estas respostas ficam com ${keptIn(market)} e não entram no aporte. Ao adicionar ${symbol} à carteira, elas vão junto e viram a nota dele.`;
}

/** Antes do primeiro toque num ativo que a pessoa não segue (designer.md D2.4). */
export function autoFollowNotice(symbol: string, market: AnswerMarket): string {
  const where = market === "us" ? "entra na sua lista de estudo" : "entra nos seus seguidos";
  return `Ao responder, ${symbol} ${where}: as respostas ficam guardadas lá.`;
}

/** Depois do primeiro toque. */
export function followedNowText(symbol: string, market: AnswerMarket): string {
  return market === "us" ? `${symbol} entrou na sua lista de estudo.` : `${symbol} entrou nos seus seguidos.`;
}

/** O ativo que a pessoa deixou de seguir, com respostas guardadas. */
export function unfollowedText(symbol: string, market: AnswerMarket): string {
  if (market === "us") return `${symbol} saiu da sua lista de estudo: as respostas continuam guardadas. Responder de novo o põe de volta na lista.`;
  return `Você deixou de seguir ${symbol}: as respostas continuam guardadas. Responder de novo volta a seguir.`;
}

/** O aviso do lote do assistente: "O assistente respondeu 6 perguntas de FORT3 em 09/12/2026 às 14:32". */
export function batchNotice(batch: Pick<McpBatch, "count" | "at">, symbol: string): string {
  return `O assistente respondeu ${batch.count} ${perguntas(batch.count)} de ${symbol} em ${dayAtTime(batch.at)}`;
}

/** "Desfazer as 6"; de uma só, "Desfazer". */
export function undoCountLabel(count: number): string {
  return count > 1 ? `Desfazer as ${count}` : "Desfazer";
}

/** Depois de desfazer o lote: "As 6 respostas de 09/12 às 14:32 foram desfeitas." */
export function batchUndoneText(batch: Pick<McpBatch, "count" | "at">): string {
  const when = shortDayAtTime(batch.at);
  return batch.count === 1 ? `A resposta de ${when} foi desfeita.` : `As ${batch.count} respostas de ${when} foram desfeitas.`;
}

/** "6 respostas", "1 resposta". */
export function answersCount(count: number): string {
  return `${count} ${plural(count, ["resposta", "respostas"])}`;
}

/** O título do histórico: "Mudanças nas suas respostas · 9". */
export function historyTitle(total: number): string {
  return `Mudanças nas suas respostas · ${total}`;
}

export const NO_HISTORY = "Nenhuma resposta sua ainda.";

/**
 * O recorte do histórico, pela ordem na tela: com mais mudanças do que as que
 * vieram, quais entraram ("As 200 mudanças mais recentes, de 312"); com todas,
 * quantas e em que ordem ("12 mudanças, da mais nova para a mais velha").
 */
export function historyCut(dir: "asc" | "desc", shown: number, total: number): string | null {
  if (shown < 2) return null;
  if (total > shown) return `As ${shown} mudanças ${dir === "asc" ? "mais antigas" : "mais recentes"}, de ${total}`;
  return `${shown} mudanças, ${dir === "asc" ? "da mais velha para a mais nova" : "da mais nova para a mais velha"}`;
}

/** A pergunta de uma mudança, entre aspas; apagada em Critérios, "(pergunta apagada)". */
export function eventPrompt(event: Pick<AnswerEvent, "prompt">): string {
  return event.prompt === null ? "(pergunta apagada)" : `“${event.prompt}”`;
}

/** Os lotes do histórico, na ordem em que vieram (do mais novo), cada um com as suas mudanças. */
export function groupByBatch(events: readonly AnswerEvent[]): Array<{ batchId: string; events: AnswerEvent[] }> {
  const groups: Array<{ batchId: string; events: AnswerEvent[] }> = [];
  for (const event of events) {
    const last = groups.at(-1);
    if (last?.batchId === event.batch_id) last.events.push(event);
    else groups.push({ batchId: event.batch_id, events: [event] });
  }
  return groups;
}

/** Quando a resposta foi dada: "agora" no primeiro minuto; com hora pelo assistente; só o dia na tela. */
export function answerWhen(at: string | null, origin: AnswerOrigin, now: Date = new Date()): string | null {
  if (at === null) return null;
  const elapsed = now.getTime() - new Date(at).getTime();
  if (elapsed >= 0 && elapsed < 60_000) return "agora";
  return origin === "mcp" ? dayTime(at) : day(at);
}

export const ONLY_YOU_LINE = "Só você responde.";

/** A pergunta com regra que o dado não responde: falta de dado, ou a regra não vale para o ativo. */
export function blankDataLine(evidence: Evidence, reason: EvidenceReason | null, symbol: string, market: AnswerMarket): string {
  const why = reasonOf({ ...evidence, reason: reason ?? evidence.reason }, market);
  if (isStructural(reason ?? evidence.reason)) return `O dado não se aplica a ${symbol}: ${why}. ${ONLY_YOU_LINE}`;
  return `Sem dado: ${why}. Responda você, ou espere o dado.`;
}

/** O link do fim do histórico. */
export function clearLinkText(symbol: string): string {
  return `Limpar todas as respostas de ${symbol}`;
}

/** A confirmação de limpar (nada apaga histórico: o lote se desfaz). */
export function clearConfirmText(symbol: string, count: number): string {
  const what = count === 1 ? "a resposta" : `as ${count} respostas`;
  return `Limpar ${what} de ${symbol}? Dá para desfazer pelo histórico.`;
}

/** A coluna "Questionário" de Seguidos e da lista de estudo: "12 de 20". */
export function progressMain(progress: QuestionnaireProgress): string {
  return `${progress.answered} de ${progress.total}`;
}

/** O andamento como número que ordena (a coluna "Questionário"): a fração respondida; sem questionário, nenhum. */
export function answeredShare(progress: QuestionnaireProgress | null | undefined): number | null {
  return progress && progress.total > 0 ? progress.answered / progress.total : null;
}

/** Embaixo, a última resposta: "via MCP 09/12", "na tela 08/12" ou "nenhuma resposta". */
export function progressDetail(progress: QuestionnaireProgress): string {
  const last = progress.last_answer;
  if (!last) return "nenhuma resposta";
  return `${last.origin === "mcp" ? "via MCP" : "na tela"} ${shortDay(last.at)}`;
}

/** O papel da carteira, na coluna "Questionário". */
export const IN_PORTFOLIO_PROGRESS = "na carteira: aba Nota";

/** O papel da carteira, na coluna "Nota": a nota dele mora na Carteira. */
export const IN_PORTFOLIO_SCORE = "ver na aba Nota";

/** O ⓘ da coluna "Nota": de onde vem o número, nas palavras da página do ativo. */
export const SCORE_COLUMN_INFO =
  "A nota do seu questionário para o ativo: os sins menos os nãos das perguntas respondidas, por você ou pelo dado público. Com todas respondidas, é a nota completa; com parte, a nota até agora e até onde ela pode ir com as que faltam. É a mesma da página do ativo.";

/** A nota de um papel nas listas: o número e as palavras da página do ativo, e embaixo até onde pode ir. */
export type ListScore = { main: string; detail: string | null };

/**
 * A coluna "Nota" de Seguidos e da lista de estudo: o mesmo número e o mesmo
 * nome da página do ativo (`studyHeadline`, `scoreParts`). Com todas
 * respondidas, "nota completa +6"; com parte, "nota até agora +6" e "pode ir
 * de −2 a +14 com as 8 que faltam"; sem resposta, "sem respostas", escrito.
 * `null`: servidor de antes da nota.
 */
export function listScore(progress: QuestionnaireProgress): ListScore | null {
  const score = progress.score_so_far;
  if (score === undefined) return null;
  if (progress.total === 0) return { main: "sem perguntas", detail: null };
  if (progress.answered === 0) return { main: "sem respostas", detail: null };
  if (progress.answered >= progress.total) return { main: `nota completa ${signedScore(score)}`, detail: null };
  const unanswered = progress.unanswered ?? progress.total - progress.answered;
  const range = progress.full_score_range;
  return { main: scoreSoFarText(score), detail: range ? scoreRangeText(range, unanswered) : null };
}

/** A nota como número que ordena (a coluna "Nota"): sem resposta (ou sem a nota), nenhum, e vai para o fim. */
export function listScoreValue(progress: QuestionnaireProgress | null | undefined): number | null {
  if (!progress || progress.answered === 0 || progress.score_so_far === undefined) return null;
  return progress.score_so_far;
}

/** O interruptor do cadastro: "Levar as minhas 12 respostas do questionário". */
export function bringLabel(count: number): string {
  return count === 1 ? "Levar a minha resposta do questionário" : `Levar as minhas ${count} respostas do questionário`;
}

/** A consequência, embaixo do interruptor, com a nota que o ativo teria. */
export function bringHint(symbol: string, score: number): string {
  const without = "Sem elas, entra sem nota e fica fora do aporte até você responder.";
  if (score < 0) return `Com elas, ${symbol} entra com nota ${signedScore(score)} e fica fora do aporte (nota negativa). ${without}`;
  return `Com elas, ${symbol} entra com nota ${signedScore(score)} e já recebe aporte pela nota. ${without}`;
}

/** O aviso depois de adicionar com as respostas. */
export function broughtText(symbol: string, count: number): string {
  return count === 1 ? `${symbol} entrou na carteira com a sua resposta.` : `${symbol} entrou na carteira com as suas ${count} respostas.`;
}

/** O resumo de quem está na carteira: quantas respondidas e onde se responde (a nota muda o aporte). */
export function insideAnswersText(counts: AnswerCounts): string {
  const head = counts.answered === 0 ? "Na sua carteira, ainda sem resposta." : `Na sua carteira: ${counts.answered} de ${counts.total} ${perguntas(counts.total)} respondidas${byWhom(counts)}.`;
  return `${head} Aqui a resposta muda a nota do aporte: responda e mude na aba Nota.`;
}

/** A linha do assistente no rodapé da seção (designer.md D2.12), antes do link. */
export const ASSISTANT_LINE = "Também dá para responder por um assistente de IA:";

/**
 * A leitura do dado ainda não pronta, pelo motivo das respostas em branco:
 * SEC desligada, tudo em leitura ou a SEC sem balanço (`null` com o dado pronto).
 */
export function readingOf(questions: ReadonlyArray<{ auto: { answer: boolean | null; reason: EvidenceReason | null } | null }>): "pending" | "sec_disabled" | "no_sec_data" | null {
  const ruled = questions.flatMap((q) => (q.auto ? [q.auto] : []));
  if (ruled.length === 0) return null;
  if (ruled.some((a) => a.answer === null && a.reason === "sec_disabled")) return "sec_disabled";
  if (ruled.every((a) => a.answer === null && a.reason === "pending")) return "pending";
  if (ruled.every((a) => a.answer === null && a.reason === "no_sec_data")) return "no_sec_data";
  return null;
}

/** O rótulo do botão de um lote do histórico: Refazer (lote de desfeito), "Desfazer as 6" ou "Desfazer". */
export function batchActionLabel(events: ReadonlyArray<Pick<AnswerEvent, "action" | "undone">>): string | null {
  const open = events.filter((e) => !e.undone);
  if (open.length === 0) return null;
  if (open.every((e) => e.action === "undo")) return "Refazer";
  return undoCountLabel(open.length);
}

/** Depois de desfazer um lote pelo histórico: quantas voltaram e quantas já tinham mudado de novo. */
export function undoneResultText(undone: number, skipped: number): string {
  const head = undone === 1 ? "1 resposta desfeita." : `${undone} respostas desfeitas.`;
  if (skipped === 0) return head;
  const kept = skipped === 1 ? "1 já tinha mudado de novo e ficou como está." : `${skipped} já tinham mudado de novo e ficaram como estão.`;
  return `${head} ${kept}`;
}

/** A filtragem "Faltam": sem resposta que valha (nem da pessoa, nem do dado). */
export function isMissing(question: { effective: boolean | null }): boolean {
  return question.effective === null;
}

/** O seletor do questionário: "Todas · 20" e "Faltam · 8". */
export function filterLabels(counts: Pick<AnswerCounts, "total" | "unanswered">): { all: string; missing: string } {
  return { all: `Todas · ${counts.total}`, missing: `Faltam · ${counts.unanswered}` };
}

export const NOTHING_MISSING = "Nenhuma pergunta falta: todas têm resposta.";
