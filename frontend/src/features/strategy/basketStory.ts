import type { BasketSettings, Candidate, CandidatesPage, CriteriaScale, StudyMember } from "../../api/basketTypes";
import type { BasketMemberCounts } from "../../api/strategyTypes";
import type { AssetClass } from "../../api/types";
import { formatPercent, joinNames, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { answeredOf, basketState, SCALE_NOUN } from "../market/criteriaStory";
import { pathClassName } from "./strategyStory";

/*
 * O texto da cesta pelos critérios (telas-f2-h §§ 1 e 2): a linha do quadro,
 * o cabeçalho e os títulos da visão 7, o "O seu número" e "Para estudar".
 * Funções puras, testadas. A ordem é a regra da cesta, nunca um juízo: nenhum
 * "melhor", posição ou "top".
 */

/** `FIIs: 5 · Ações Nacionais: 5, em partes iguais`: os membros por classe, na linha do quadro. */
export function boardClassesLine(basket: readonly BasketMemberCounts[]): string {
  const classes = basket.map((b) => pathClassName(b.asset_class) + ": " + String(b.members)).join(" · ");
  return `${classes}, em partes iguais`;
}

/**
 * `3 de 10 fora da carteira: o cenário conta com eles; no Aportar, só os 7 da
 * carteira recebem.` (`null` sem membro nenhum: a medida já diz "sem membros").
 */
export function boardOutsideLine(basket: readonly BasketMemberCounts[]): string | null {
  const members = basket.reduce((sum, b) => sum + b.members, 0);
  const outside = basket.reduce((sum, b) => sum + b.outside, 0);
  if (members === 0) return null;
  if (outside === 0) return members === 1 ? "O membro já está na sua carteira." : `Os ${members} membros já estão na sua carteira.`;
  const inside = members - outside;
  const who = inside === 0 ? "no Aportar, nenhum recebe até você cadastrar e avaliar" : onlyInside(inside);
  return `${outside} de ${members} fora da carteira: o cenário conta com ${plural(outside, ["ele", "eles"])}; ${who}.`;
}

/** "no Aportar, só os 7 da carteira recebem" (ou "só o 1 … recebe"). */
function onlyInside(inside: number): string {
  const who = inside === 1 ? "o 1" : "os " + String(inside);
  return `no Aportar, só ${who} da carteira ${plural(inside, ["recebe", "recebem"])}`;
}

/** O resumo do cabeçalho da visão 7. */
export function basketSummary(pages: readonly CandidatesPage[]): string {
  const members = pages.reduce((sum, p) => sum + p.members, 0);
  const outside = pages.reduce((sum, p) => sum + p.rows.filter((r) => r.selected && !r.in_portfolio).length, 0);
  const classes = pages.length;
  if (members === 0) return classes === 1 ? "A classe da cesta está sem membro." : "Nenhuma classe da cesta tem membro.";
  if (outside === 0) return members === 1 ? "O membro já está na sua carteira." : `Os ${members} membros já estão na sua carteira.`;
  const head = `${members} ${plural(members, ["membro", "membros"])} em ${classes} ${plural(classes, ["classe", "classes"])}`;
  return `${head}; ${outside} ${plural(outside, ["está", "estão"])} fora da sua carteira e ${plural(outside, ["fica", "ficam"])} para estudar.`;
}

/** O nome do universo de uma classe: "FIIs", "ativos de Ações Nacionais". */
function universeNoun(assetClass: AssetClass, total: number): string {
  if (assetClass === "br_reits") return plural(total, ["FII", "FIIs"]);
  return `${plural(total, ["ativo", "ativos"])} de ${pathClassName(assetClass)}`;
}

/** As réguas de uma classe, na ordem em que aparecem: `9 critérios de ação`, `6 de ETF`. */
function scalesOf(rows: readonly Candidate[]): Array<{ scale: CriteriaScale; rules: number }> {
  const seen = new Map<CriteriaScale, number>();
  for (const r of rows) {
    const { rules } = answeredOf(r);
    if (rules > 0) seen.set(r.scale, Math.max(seen.get(r.scale) ?? 0, rules));
  }
  return [...seen].map(([scale, rules]) => ({ scale, rules }));
}

const EXCLUSION_SHORT: Record<string, string> = {
  no_calculable_score: "sem parte calculável",
  insufficient_data: "dado insuficiente",
  negative_calculable_score: "parte calculável negativa",
  negative_full_score: "nota completa sua negativa",
  above_ceiling: "acima do teto",
  ceiling_unavailable: "teto sem cálculo agora",
  no_price: "sem fechamento recente",
  low_liquidity: "liquidez abaixo do mínimo",
  judicial_recovery: "em recuperação judicial",
  stopped: "não pagou em 12 meses",
  insufficient_history: "paga há menos de 12 meses",
  no_income_data: "sem dado de provento",
  sec_disabled: "leitura da SEC desligada",
  pending: "régua em leitura",
};

/** O nome curto de um motivo de fora ("liquidez abaixo do mínimo"); o código, se o servidor mandar um novo. */
export function exclusionLabel(key: string): string {
  return EXCLUSION_SHORT[key] ?? key;
}

/** A chave do motivo de fora de uma linha (o estado da leitura vence o motivo do servidor). */
export function exclusionKey(row: Candidate): string | null {
  if (row.selected || row.skipped) return null;
  if (row.reading === "sec_disabled") return "sec_disabled";
  if (row.reading === "pending" && row.market === "us") return "pending";
  return row.excluded_reason;
}

/** Os motivos de fora com a contagem, do mais comum ao menos (empate: a ordem da regra). */
export function exclusionCounts(rows: readonly Candidate[]): Array<{ key: string; label: string; count: number }> {
  const counts = new Map<string, number>();
  for (const r of rows) {
    const key = exclusionKey(r);
    if (key) counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  const order = Object.keys(EXCLUSION_SHORT);
  return [...counts]
    .map(([key, count]) => ({ key, label: EXCLUSION_SHORT[key] ?? key, count }))
    .sort((a, b) => b.count - a.count || order.indexOf(a.key) - order.indexOf(b.key));
}

/**
 * O título de um painel de classe: "5 de 278 FIIs entram na cesta pelos seus 7
 * critérios calculáveis", com réguas misturadas, incompleta e vazia.
 */
export function basketClassTitle(page: CandidatesPage): string {
  const { total, members, settings, rows, asset_class: assetClass } = page;
  const noun = universeNoun(assetClass, total);
  if (members === 0) {
    // Com a página cortada, o motivo mais comum sai das contagens da classe inteira.
    const [common] = page.facets ? page.facets.reasons.map((r) => ({ ...r, label: exclusionLabel(r.key) })) : exclusionCounts(rows);
    const why = common ? `; o motivo mais comum é ${common.label} (${common.count})` : "";
    if (total === 0) return `Nenhum ativo de ${pathClassName(assetClass)} para medir pela régua dos seus critérios.`;
    return `Nenhum dos ${total} ${noun} passa nas regras da cesta${why}.`;
  }
  if (members < settings.basket_size) {
    return `Só ${members} de ${total} ${noun} ${plural(members, ["passa", "passam"])} nas regras da cesta: ela sai com ${members} dos ${settings.basket_size}.`;
  }
  const scales = scalesOf(rows);
  const [only] = scales;
  if (scales.length === 1 && only) {
    return `${members} de ${total} ${noun} entram na cesta pelos seus ${only.rules} ${plural(only.rules, ["critério calculável", "critérios calculáveis"])}`;
  }
  const named = scales.map((s, i) => (i === 0 ? `${s.rules} ${plural(s.rules, ["critério", "critérios"])} de ${SCALE_NOUN[s.scale]}` : `${s.rules} de ${SCALE_NOUN[s.scale]}`));
  const joined = named.length > 1 ? `${named.slice(0, -1).join(", ")} e ${named.at(-1)}` : named.join("");
  return `${members} de ${total} ${noun} entram na cesta, medidos por ${scales.length === 2 ? "duas" : scales.length} réguas: ${joined}.`;
}

/** A lista "Membros:" de um painel: "KNRI11 (na carteira) · HGLG11 (na carteira) · XPLG11". */
export function membersLine(rows: readonly Candidate[]): string {
  const members = rows.filter((r) => r.selected).sort((a, b) => (a.rank ?? 0) - (b.rank ?? 0));
  return members.map((r) => (r.in_portfolio ? `${r.symbol} (na carteira)` : r.symbol)).join(" · ");
}

/** A régua da linha: "7 critérios de FII", "EUA: 8 de empresa dos EUA", "sem régua". */
export function scaleCell(row: Candidate): string {
  const { rules } = answeredOf(row);
  if (rules === 0) return "sem régua";
  return `${rules} ${plural(rules, ["critério", "critérios"])} de ${SCALE_NOUN[row.scale]}`;
}

/** A nota completa da linha: "+12 (sua)" na carteira; "de −10 a +18 possível" fora. */
export function fullScoreCell(row: Pick<Candidate, "in_portfolio" | "full_score" | "full_score_range">, signed: (n: number) => string): string {
  if (row.in_portfolio) return row.full_score === null ? "ainda sem nota sua" : `${signed(row.full_score)} (sua)`;
  if (!row.full_score_range) return "—";
  return `de ${signed(row.full_score_range[0])} a ${signed(row.full_score_range[1])} possível`;
}

/** A ordem da regra: membros e pulados pela posição, os elegíveis além do tamanho, depois os de fora pelo ticker. */
export function ruleOrder(rows: readonly Candidate[]): Candidate[] {
  const ranked = rows.filter((r) => r.rank !== null).sort((a, b) => (a.rank ?? 0) - (b.rank ?? 0));
  const rest = rows.filter((r) => r.rank === null).sort((a, b) => a.symbol.localeCompare(b.symbol));
  return [...ranked, ...rest];
}

/** O estado de cada linha, para a coluna "Na cesta" (a mesma frase de `criteriaStory`). */
export function stateCell(row: Candidate, settings: BasketSettings, money: Money): string {
  return basketState(row, settings, money);
}

/**
 * O seu número de um painel (§ 1.2): quanto cada R$ 100 em partes iguais nos
 * membros pagou por mês, pela média de até 5 anos e pelos 12 meses. Olho
 * fechado: o mesmo em % ao ano.
 */
export function basketYours(page: CandidatesPage, money: Money): string | null {
  const members = page.rows.filter((r) => r.selected && r.yield_percent !== null);
  if (members.length === 0) return null;
  const avg = members.reduce((s, r) => s + (r.yield_percent ?? 0), 0) / members.length;
  const last = members.reduce((s, r) => s + (r.yield_12m_percent ?? 0), 0) / members.length;
  const name = pathClassName(page.asset_class);
  if (money.hidden) {
    return `A cesta de ${name} rende ${formatPercent(avg, 2)} ao ano em proventos pela média de até 5 anos; ${formatPercent(last, 2)} pelos 12 meses.`;
  }
  const monthly = (rate: number) => money.brl(Math.round(rate * 100) / 1200);
  return `Em partes iguais, cada ${money.brl(100)} na cesta de ${name} pagou ${monthly(avg)} por mês pela média de até 5 anos (12 meses: ${monthly(last)}).`;
}

/** O título de "Para estudar". */
export function studyTitle(study: readonly StudyMember[]): string {
  const n = study.length;
  if (n === 1) return "1 membro da cesta está fora da sua carteira: para estudar antes de qualquer aporte.";
  return `${n} membros da cesta estão fora da sua carteira: para estudar antes de qualquer aporte.`;
}

/** "Para estudar" vazio: todos os membros já estão na carteira. */
export function studyEmpty(members: number): string {
  if (members <= 0) return "A cesta não tem membro fora da sua carteira: nada para estudar neste aporte.";
  if (members === 1) return "O membro da cesta já está na sua carteira: nada para estudar neste aporte.";
  return `Os ${members} membros da cesta já estão na sua carteira: nada para estudar neste aporte.`;
}

/** "A cesta de hoje: FIIs 5 (2 na carteira) · Ações Nacionais 5 (5 na carteira)." */
export function basketTodayLine(basket: readonly BasketMemberCounts[]): string {
  const classes = basket
    .map((b) => pathClassName(b.asset_class) + " " + String(b.members) + " (" + String(b.members - b.outside) + " na carteira)")
    .join(" · ");
  return `A cesta de hoje: ${classes}.`;
}

/** De onde vem o membro, em "Para estudar": "FIIs · B3", "Ações Internacionais · EUA, lista de estudo". */
export function studyOrigin(member: Pick<StudyMember, "asset_class" | "origin">): string {
  const where = member.origin.startsWith("us_") ? "EUA, lista de estudo" : "B3";
  return `${pathClassName(member.asset_class)} · ${where}`;
}

/** A âncora da visão 7 (o "Ver a cesta ↓" do quadro e do Aportar). */
export const BASKET_ANCHOR = "estrategias-cesta";

/** As classes que têm régua (questionário com regra automática). */
export const BASKET_CLASSES: readonly AssetClass[] = ["br_stocks", "br_reits", "intl_stocks", "us_reits"];

/** O tamanho da cesta vale de 3 a 10 por classe (`null` quando vale). */
export function sizeProblem(text: string): string | null {
  const value = Number(text);
  return Number.isInteger(value) && value >= 3 && value <= 10 ? null : "O tamanho vai de 3 a 10.";
}

/** O teto por segmento vale de 1 a 10. */
export function segmentProblem(text: string): string | null {
  const value = Number(text);
  return Number.isInteger(value) && value >= 1 && value <= 10 ? null : "O teto por segmento vai de 1 a 10.";
}

/**
 * O plano da cesta sem compra (telas-f2-h § 2.2): nenhum membro passa nas
 * regras, ou todos estão fora da carteira (e ficam em "Para estudar").
 */
export function basketEmptyPlan(classes: readonly AssetClass[], study: number): { title: string; detail: string } {
  const names = joinNames(classes.map(pathClassName));
  if (study === 0) {
    return { title: "A cesta não tem membro para receber", detail: "Nenhum ativo passa nas regras da cesta nas classes escolhidas." };
  }
  const who = study === 1 ? "O membro está em Para estudar, logo abaixo." : `Os ${study} estão em Para estudar, logo abaixo.`;
  return {
    title: "A cesta não tem membro para receber",
    detail: `Nenhum membro da cesta de ${names} está na sua carteira com nota sua: este caminho não põe dinheiro em papel nenhum agora. ${who}`,
  };
}

/** A linha que o cadastro vindo de "Para estudar" mostra no topo da nota. */
export const STUDY_RATE_INTRO = "Responda as perguntas para ele entrar no plano; depois, Calcular de novo.";
