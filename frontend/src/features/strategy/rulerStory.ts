import type { AnswersOut, BasketFacets, Candidate, CandidatePayer, CandidatesPage, RulerFilter } from "../../api/basketTypes";
import { mixParam } from "../../api/strategy";
import type { StrategyClassShare, StrategyParams, YieldMark } from "../../api/strategyTypes";
import { ASSET_CLASSES, type AssetClass } from "../../api/types";
import { formatPercent, joinNames, plural } from "../../lib/format";
import { answeredOf, formatAdherence, isSufficient, signed } from "../market/criteriaStory";
import { BASKET_ANCHOR, basketSummary } from "./basketStory";
import { pathClassName } from "./strategyStory";

/*
 * O texto da página Cesta (brief de 2026-12-09, decisões do dono 2 e 3; texto
 * do designer, § 2.4): os chips com contagem, a frase de quantos ficaram fora,
 * a paginação nomeada e as marcas curtas da linha de 40 px. Funções puras,
 * testadas. Nada some sem contagem, e a tela diz "tem ao menos um Não",
 * nunca "nota negativa" (um Não vale −1 e não deixa a nota negativa sozinho).
 */

/** O endereço da página Cesta. */
const BASKET_PAGE = "planejar/cesta";

/** A consulta comum dos dois endereços: o objetivo e, quando a pessoa escolheu outras, as classes da cesta. */
function addressQuery(objectiveId: string | null, shares: readonly StrategyClassShare[] | null): string {
  const query = new URLSearchParams();
  if (objectiveId) query.set("objetivo", objectiveId);
  if (shares && shares.length > 0) query.set("cesta", mixParam(shares));
  const search = query.toString();
  return search ? `?${search}` : "";
}

/** O endereço da página Cesta para um objetivo (`?objetivo=`), com as classes da cesta quando a pessoa escolheu outras. */
export function basketPageHref(objectiveId: string | null, shares: readonly StrategyClassShare[] | null = null): string {
  return `#/${BASKET_PAGE}${addressQuery(objectiveId, shares)}`;
}

/** O caminho de volta: Estratégias do mesmo objetivo, com a mesma cesta. */
export function strategiesHref(objectiveId: string, shares: readonly StrategyClassShare[] | null): string {
  return `#/planejar/estrategias${addressQuery(objectiveId, shares)}`;
}

/**
 * "Aportar por este caminho" (I3 da revisão do designer): o Aportar abre com o
 * objetivo e o caminho, `#/aportar?objetivo=<id>&caminho=<balanced|directed|basket>&cesta=<classes>`.
 * As classes (do direcionado ou da cesta) vão em `cesta`, no formato do
 * `mixParam`, só quando o caminho tem classes.
 */
export function contributeHref(objectiveId: string, params: StrategyParams): string {
  const query = new URLSearchParams({ objetivo: objectiveId, caminho: params.kind });
  if (params.kind !== "balanced" && params.classes.length > 0) query.set("cesta", mixParam(params.classes));
  return `#/aportar?${query.toString()}`;
}

/** As classes da cesta escritas no endereço (`br_stocks:60,br_reits:40`); `null` sem nenhuma válida. */
export function parseShares(text: string | null): StrategyClassShare[] | null {
  if (!text) return null;
  const shares = text.split(",").flatMap((part) => {
    const [assetClass, share] = part.split(":");
    const found = ASSET_CLASSES.find((c) => c === assetClass);
    const value = Number(share);
    return found && share !== undefined && Number.isFinite(value) && value > 0 ? [{ asset_class: found, share: value }] : [];
  });
  return shares.length > 0 ? shares : null;
}

/**
 * O endereço antigo da cesta (`#/planejar/estrategias?secao=estrategias-cesta`,
 * o "Ver a cesta" do Aportar) leva à página nova, com o objetivo e as classes;
 * `null` para qualquer outro endereço.
 */
export function legacyBasketHref(hash: string): string | null {
  const [path, search = ""] = hash.replace(/^#\/?/, "").split("?");
  if (path !== "planejar/estrategias") return null;
  const query = new URLSearchParams(search);
  if (query.get("secao") !== BASKET_ANCHOR) return null;
  return basketPageHref(query.get("objetivo"), parseShares(query.get("cesta")));
}

/** O resumo do topo da página: os membros e quanto a régua mediu ("A régua mediu 873 ativos."). */
export function rulerSummary(memberPages: readonly CandidatesPage[]): string {
  const total = memberPages.reduce((sum, p) => sum + p.total, 0);
  return `${basketSummary(memberPages)} A régua mediu ${total} ${plural(total, ["ativo", "ativos"])}.`;
}

/** "Ver a régua inteira: 873 ativos em 3 classes" (o link de Estratégias para a página Cesta). */
export function rulerLinkText(total: number, classes: number): string {
  return `Ver a régua inteira: ${total} ${plural(total, ["ativo", "ativos"])} em ${classes} ${plural(classes, ["classe", "classes"])}`;
}

/** O padrão da régua: sem nenhum Não sempre; pagam proventos só no objetivo de renda (decisões do dono 2 e 3). */
export function defaultFilter(income: boolean): Pick<RulerFilter, "answers" | "payer" | "holding"> {
  return { answers: "without_no", payer: income ? "paying" : "all", holding: "all" };
}

/** O filtro que vai ao servidor: a busca e o motivo passam por cima dos chips (o ativo buscado aparece, marcado). */
export function effectiveFilter(filter: RulerFilter): RulerFilter {
  if (filter.q.trim() !== "" || filter.reason !== null) return { ...filter, answers: "all", payer: "all" };
  return filter;
}

/** O que esconde linhas, além da busca: respostas, proventos, carteira e motivo. */
function narrows(filter: RulerFilter): boolean {
  return filter.answers !== "all" || filter.payer !== "all" || filter.holding !== "all" || filter.reason !== null;
}

/** "Ações Nacionais 61 de 458": o seletor de classe, o primeiro número segue o filtro. */
export function classCountLabel(page: Pick<CandidatesPage, "matched" | "total">): string {
  return `${page.matched} de ${page.total}`;
}

/** As contagens dos chips, da classe inteira. */
export function chipCounts(facets: BasketFacets) {
  return {
    withoutNo: facets.without_no,
    paying: facets.paying,
    inPortfolio: facets.in_portfolio,
    outside: facets.total - facets.in_portfolio,
  };
}

/**
 * O que o filtro de respostas tirou, separado (I5 da revisão do designer):
 * "39 com algum Não" e "6 sem parte calculável". Sem a faceta (servidor de
 * antes), um número só, com as duas coisas no nome.
 */
function answersParts(out: AnswersOut | undefined, left: number, matched: number): string[] {
  if (!out) {
    const gone = left - matched;
    return gone > 0 ? [`${gone} com algum Não ou sem parte calculável`] : [];
  }
  const parts: string[] = [];
  if (out.with_no > 0) parts.push(`${out.with_no} com algum Não`);
  if (out.no_criteria > 0) parts.push(`${out.no_criteria} sem parte calculável`);
  return parts;
}

/**
 * A frase de quem ficou fora pelos chips padrão, com os números em sequência
 * (primeiro proventos, depois respostas). "Não pagam" diz o que conta (I6):
 * nada em 12 meses ou sem dado, que é mais que o motivo "não pagou em 12
 * meses" dos chips de baixo.
 */
function hiddenParts(page: CandidatesPage, filter: RulerFilter, facets: BasketFacets): string[] {
  const parts: string[] = [];
  let left = facets.total;
  let out = facets.answers_out;
  if (filter.payer === "paying") {
    const notPaying = facets.total - facets.paying;
    if (notPaying > 0) parts.push(`${notPaying} não ${plural(notPaying, ["paga", "pagam"])} proventos (nada em 12 meses ou sem dado de provento)`);
    left = facets.paying;
    out = facets.answers_out_paying;
  }
  if (filter.answers === "without_no") parts.push(...answersParts(out, left, page.matched));
  return parts;
}

/** A linha de status acima da tabela: a frase e o que o link faz (`all`: tudo à vista; `reset`: volta ao padrão; `clear`: tira busca ou motivo). */
export type RulerStatus = { text: string; action: { kind: "all" | "reset" | "clear"; label: string } | null };

/**
 * "326 com algum Não ficaram fora · Ver todos os 458" (decisão do dono 2);
 * no objetivo de renda, primeiro os que não pagam. Busca e motivo dizem o que
 * fazem; com tudo desligado, "Mostrando os 458 · Voltar ao padrão".
 */
export function rulerStatus(page: CandidatesPage, filter: RulerFilter, isDefault: boolean, reasonLabel: string | null): RulerStatus {
  const facets = page.facets;
  const total = facets?.total ?? page.total;
  const q = filter.q.trim();
  if (q !== "") {
    const what = `${page.matched} ${plural(page.matched, ["resultado", "resultados"])} para "${q}" em todos os ${total}`;
    return { text: what, action: { kind: "clear", label: "Limpar busca" } };
  }
  if (filter.reason !== null) {
    const why = reasonLabel ?? filter.reason;
    return { text: `${page.matched} fora da cesta por ${why}, com ou sem Não`, action: { kind: "clear", label: "Tirar o motivo" } };
  }
  if (!narrows(filter)) {
    return { text: `Mostrando ${plural(total, ["o", "os"])} ${total}`, action: isDefault ? null : { kind: "reset", label: "Voltar ao padrão" } };
  }
  const all = { kind: "all" as const, label: `Ver todos os ${total}` };
  if (filter.holding !== "all" || !facets) return { text: `Mostrando ${page.matched} de ${total}`, action: all };
  const parts = hiddenParts(page, filter, facets);
  if (parts.length === 0) return { text: `Nenhum ficou fora: ${plural(total, ["o", "os"])} ${total} passam`, action: null };
  return { text: `${joinNames(parts)} ${plural(total - page.matched, ["ficou", "ficaram"])} fora`, action: all };
}

/** "Objetivo de renda: a lista traz só quem pagou proventos nos últimos 12 meses." (só com o chip ligado). */
export const INCOME_LIST_LINE = "Objetivo de renda: a lista traz só quem pagou proventos nos últimos 12 meses.";

/** "Membros da cesta e ativos da carteira aparecem sempre, marcados." (abaixo da frase, com o chip de respostas ligado). */
export const ALWAYS_SHOWN = "Membros da cesta e ativos da sua carteira aparecem sempre, mesmo com algum Não, marcados.";

/** "51–100 de 103": a faixa da página. */
export function pageRange(page: number, pageSize: number, matched: number): string {
  if (matched === 0) return "0 de 0";
  const first = (page - 1) * pageSize + 1;
  const last = Math.min(matched, page * pageSize);
  return `${first}–${last} de ${matched}`;
}

/** Quantas páginas a régua filtrada tem (ao menos uma). */
export function pageCount(matched: number, pageSize: number): number {
  return Math.max(1, Math.ceil(matched / pageSize));
}

/** "tem 1 Não": a marca de quem aparece com o filtro de respostas ligado (membro, carteira ou busca). */
export function hasNoMark(row: Pick<Candidate, "no">, filter: RulerFilter): string | null {
  if (filter.answers !== "without_no" || row.no === 0) return null;
  return `tem ${row.no} ${plural(row.no, ["Não", "Nãos"])}`;
}

/** Por que não paga (`null` para quem paga): o motivo vai junto da marca. */
const NOT_PAYING_REASON: Record<CandidatePayer, string | null> = {
  pays: null,
  young: null,
  stopped: "Parou de pagar: nada nos últimos 12 meses",
  never_paid: "Nunca pagou proventos",
  unknown: "Sem dado de provento para dizer se paga",
};

/** "não paga", com o motivo, para quem não paga e está à vista (o chip de proventos desligado, ou pela busca). */
export function notPayingMark(row: Pick<Candidate, "payer">): { label: string; reason: string } | null {
  const reason = row.payer === null ? null : NOT_PAYING_REASON[row.payer];
  return reason ? { label: "não paga", reason } : null;
}

/** "91,7%" e "5 de 7": a aderência da linha compacta; com cobertura curta, "dado curto" e "1 de 9". */
export function adherenceCell(row: Candidate): { value: string; detail: string } {
  const { answered, rules } = answeredOf(row);
  if (rules === 0 || row.adherence_percent === null) return { value: "—", detail: "sem régua" };
  if (!isSufficient(row)) return { value: "dado curto", detail: `${answered} de ${rules}` };
  return { value: formatAdherence(row.adherence_percent), detail: `${answered} de ${rules}` };
}

/** "−10 a +20" fora da carteira; "+9 (sua)" na carteira; "sem nota sua" na carteira sem nota. */
export function fullScoreShort(row: Pick<Candidate, "in_portfolio" | "full_score" | "full_score_range">): string {
  if (row.in_portfolio) return row.full_score === null ? "sem nota sua" : `${signed(row.full_score)} (sua)`;
  if (!row.full_score_range) return "—";
  return `${signed(row.full_score_range[0])} a ${signed(row.full_score_range[1])}`;
}

/** "7,20% · 7,80%": o rendimento pela média e pelos 12 meses (o par sobe para o cabeçalho). */
export function yieldPair(row: Pick<Candidate, "yield_percent" | "yield_12m_percent">): string {
  if (row.yield_percent === null) return "—";
  return `${formatPercent(row.yield_percent, 2)} · ${formatPercent(row.yield_12m_percent ?? 0, 2)}`;
}

/** A marca curta da linha ("Cortou 47%", "Parou"); a frase inteira vai no balão. */
export function markShort(mark: YieldMark): string {
  const value = mark.value ?? null;
  switch (mark.code) {
    case "cut":
      return value === null ? "Cortou" : `Cortou ${formatPercent(value, 0)}`;
    case "grew":
      return value === null ? "Cresceu" : `Cresceu ${formatPercent(value, 0)}`;
    case "falling":
      return "Caindo";
    case "rising":
      return "Subindo";
    case "stopped":
      return "Parou";
    case "never_paid":
      return "Nunca pagou";
    case "short_history":
      return value === null || value <= 1 ? "Média 1 ano" : `Média ${value} anos`;
    case "insufficient_history":
      return "Paga há < 1 ano";
    case "history_pending":
      return "Em leitura";
    default:
      return "Ver marca";
  }
}

/** O estado curto da linha na cesta ("Na cesta", "Elegível", "Pulado", "Fora"); o motivo inteiro vai no balão. */
export function stateShort(row: Pick<Candidate, "selected" | "skipped">): { label: string; tone: "in" | "eligible" | "out" } {
  if (row.selected) return { label: "Na cesta", tone: "in" };
  if (row.skipped?.code === "basket_full") return { label: "Elegível", tone: "eligible" };
  if (row.skipped) return { label: "Pulado", tone: "eligible" };
  return { label: "Fora", tone: "out" };
}

/** "Régua de Ações Nacionais, 61 linhas": o nome da tabela para o leitor de tela. */
export function rulerCaption(assetClass: AssetClass, matched: number, range: string): string {
  return `Régua de ${pathClassName(assetClass)}: ${range} (${matched} ${plural(matched, ["linha", "linhas"])} com o filtro)`;
}
