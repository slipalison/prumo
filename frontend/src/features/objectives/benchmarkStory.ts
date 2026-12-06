import type {
  BenchmarkBreakEven,
  BenchmarkEffect,
  BenchmarkHistoryRow,
  BenchmarkIndex,
  BenchmarkObjective,
  BenchmarkRule,
  BenchmarkVerdict,
  BenchmarkWindow,
  BenchmarkWindowKey,
} from "../../api/benchmarkTypes";
import { isoDay, isoMonthLabel } from "../../lib/dates";
import { formatPercent, formatSignedPercent, parseDecimal, plural } from "../../lib/format";
import { signedMoney, type Money } from "../../lib/money";

/*
 * As frases do objetivo "ganhar de um índice" (telas-e; método em
 * docs/estrategias.md § "Ganhar de um índice"): o nome, o título-conclusão de
 * cada janela, os estados de borda, a carteira-sombra e as contas de empate.
 * Funções puras, testadas em benchmarkStory.test.ts. O Prumo informa: nenhuma
 * frase diz o que comprar, e todo número traz a janela e a base.
 */

/** A base do placar, escrita perto do número. */
export const BASE_TEXT =
  "Cota (TWR), bruta do IR sobre ganho não vendido e líquida do IR retido nos proventos; CDI bruto. Passado não garante futuro.";

/** O rótulo de estudo da visão 8 (o das estratégias fala dos caminhos de aporte, que aqui não se aplicam). */
export const INDEX_STUDY_LABEL = "Para estudo: o que a carteira e os índices fizeram, pela cota, e uma conta para os próximos 12 meses com as premissas à vista. Não é recomendação.";

/** A descrição da folha para este tipo. */
export const BENCHMARK_SHEET_DESCRIPTION = "Compara a rentabilidade da carteira com a de um índice, janela por janela. Não tem prazo nem valor em reais.";

/** O dia de hoje em Brasília (`AAAA-MM-DD`), a régua das datas do placar. */
export function todayIso(): string {
  return new Date().toLocaleDateString("sv-SE", { timeZone: "America/Sao_Paulo" });
}

/** Os índices na ordem da tela, com o nome e o que é cada um. */
export const INDEX_OPTIONS: ReadonlyArray<{ id: BenchmarkIndex; label: string; hint: string }> = [
  { id: "cdi", label: "CDI", hint: "A taxa dos depósitos entre bancos, a régua da renda fixa." },
  { id: "ipca", label: "IPCA", hint: "A inflação oficial; sai com um mês de atraso." },
  { id: "ibov", label: "Ibovespa", hint: "As ações mais negociadas da B3." },
  { id: "ifix", label: "IFIX", hint: "Os fundos imobiliários da B3." },
  { id: "sp500_brl", label: "S&P 500 em reais", hint: "As 500 maiores empresas dos EUA, convertido pelo dólar do dia." },
];

const INDEX_ORDER: readonly BenchmarkIndex[] = INDEX_OPTIONS.map((o) => o.id);

export function indexLabel(code: BenchmarkIndex): string {
  return INDEX_OPTIONS.find((o) => o.id === code)?.label ?? code;
}

/** As janelas na ordem da tela. */
export const WINDOW_OPTIONS: ReadonlyArray<{ id: BenchmarkWindowKey; label: string; months: number | null }> = [
  { id: "12m", label: "12 meses", months: 12 },
  { id: "24m", label: "24 meses", months: 24 },
  { id: "36m", label: "36 meses", months: 36 },
  { id: "60m", label: "60 meses", months: 60 },
  { id: "since_start", label: "Desde o começo", months: null },
  { id: "since_created", label: "Desde que criou", months: null },
];

export function windowLabel(key: BenchmarkWindowKey): string {
  return WINDOW_OPTIONS.find((o) => o.id === key)?.label ?? key;
}

function windowMonths(key: BenchmarkWindowKey): number | null {
  return WINDOW_OPTIONS.find((o) => o.id === key)?.months ?? null;
}

/** A janela no meio de uma frase: "nos últimos 12 meses", "desde o começo da carteira". */
export function windowPhrase(key: BenchmarkWindowKey): string {
  const months = windowMonths(key);
  if (months !== null) return `nos últimos ${months} meses`;
  return key === "since_start" ? "desde o começo da carteira" : "desde que criou o objetivo";
}

/** Um número do objetivo sem zeros à toa: `110`, `2,5`. */
function amount(value: number): string {
  if (Number.isInteger(value)) return formatPercent(value, 0).replace("%", "");
  return formatPercent(value, 2).replace("%", "").replace(/0$/, "");
}

/** O alvo em palavras: "110% do CDI", "IPCA + 6% ao ano", "Ibovespa", "CDI − 1% ao ano". */
export function targetName(index: BenchmarkIndex, rule: BenchmarkRule, value: number): string {
  const label = indexLabel(index);
  if (rule === "percent_of") return `${amount(value)}% do ${label}`;
  if (value === 0) return label;
  const sign = value > 0 ? "+" : "−";
  return `${label} ${sign} ${amount(Math.abs(value))}% ao ano`;
}

type Target = Pick<BenchmarkObjective, "index_code" | "rule" | "value">;

export function objectiveTarget(objective: Target): string {
  return targetName(objective.index_code, objective.rule, objective.value);
}

/** O alvo com o artigo, para "contra", "com", "rendido": "110% do CDI", "o Ibovespa", "o IPCA + 6% ao ano". */
export function theTarget(objective: Target): string {
  const target = objectiveTarget(objective);
  return objective.rule === "percent_of" ? target : `o ${target}`;
}

/** O alvo com "de": "de 110% do CDI", "do Ibovespa". */
export function ofTarget(objective: Target): string {
  const target = objectiveTarget(objective);
  return objective.rule === "percent_of" ? `de ${target}` : `do ${target}`;
}

/** O nome do objetivo: "Ganhar de 110% do CDI", "Ganhar do IPCA + 6% ao ano", "Ganhar do Ibovespa". */
export function benchmarkName(objective: Target): string {
  return `Ganhar ${ofTarget(objective)}`;
}

/** O alvo da conquista (o guardado naquele dia) ou, sem conquista, o de agora. */
export function achievedGoal(objective: BenchmarkObjective): Target {
  const a = objective.achievement;
  return a ? { index_code: a.index_code, rule: a.rule, value: a.value } : objective;
}

export function mainWindow(objective: BenchmarkObjective): BenchmarkWindow | undefined {
  return objective.windows.find((w) => w.window === objective.main_window);
}

/** A palavra do veredito (a cor vai nela, nunca sozinha). */
export function verdictWord(verdict: BenchmarkVerdict): string {
  return { above: "acima", tie: "empate", below: "abaixo" }[verdict];
}

/** `AAAA-MM-DD` mais `n` meses, no último dia do mês quando o dia não existe. */
export function addMonths(iso: string, months: number): string {
  const [y, m, d] = iso.split("-").map(Number);
  const total = (y ?? 0) * 12 + (m ?? 1) - 1 + months;
  const year = Math.floor(total / 12);
  const month = (total % 12) + 1;
  const last = new Date(Date.UTC(year, month, 0)).getUTCDate();
  const day = Math.min(d ?? 1, last);
  return `${year}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

/** `AAAA-MM-DD` mais `n` dias. */
export function addDays(iso: string, days: number): string {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(Date.UTC(y ?? 0, (m ?? 1) - 1, (d ?? 1) + days)).toISOString().slice(0, 10);
}

/** Os meses inteiros de `from` a `to` (datas `AAAA-MM-DD`). */
export function monthsBetween(from: string, to: string): number {
  const [fy, fm, fd] = from.split("-").map(Number);
  const [ty, tm, td] = to.split("-").map(Number);
  const months = ((ty ?? 0) - (fy ?? 0)) * 12 + (tm ?? 0) - (fm ?? 0);
  return (td ?? 0) < (fd ?? 0) ? months - 1 : months;
}

/** "8 meses", "1 ano", "3 anos e 8 meses". */
export function durationText(months: number): string {
  const years = Math.floor(months / 12);
  const rest = months % 12;
  const yearText = years > 0 ? `${years} ${plural(years, ["ano", "anos"])}` : "";
  const monthText = rest > 0 || years === 0 ? `${rest} ${plural(rest, ["mês", "meses"])}` : "";
  return [yearText, monthText].filter(Boolean).join(" e ");
}

/** A data em que uma janela de meses fecha para a carteira (a primeira cota mais a janela). */
export function closesOn(objective: BenchmarkObjective, key: BenchmarkWindowKey): string | null {
  const months = windowMonths(key);
  if (months === null || !objective.series_start) return null;
  return addMonths(objective.series_start, months);
}

/** O título-conclusão em três peças, como o "Quanto falta": o começo, o número (o ponto focal) e o fim. */
export type Lead = { lead: string; amount: string | null; note: string };

/** O placar de uma janela em três peças; sem placar, a frase do motivo inteira no `amount`. */
export function windowLead(objective: BenchmarkObjective, w: BenchmarkWindow, today: string): Lead {
  if (w.state !== "scored" || w.verdict === null || w.excess_percent === null) return stateLead(objective, w, today);
  const period = periodText(w);
  if (w.verdict === "tie") {
    return { lead: "A carteira", amount: "empatou", note: `com ${theTarget(objective)}, ${period}: a diferença arredonda a zero.` };
  }
  const word = verdictWord(w.verdict);
  return { lead: "A carteira ficou", amount: `${formatPercent(Math.abs(w.excess_percent), 2)} ${word}`, note: `${ofTarget(objective)}, ${period}.` };
}

/** O título-conclusão de uma janela numa frase só (cabeçalho, resumo, leitor de tela). */
export function windowTitle(objective: BenchmarkObjective, w: BenchmarkWindow, today: string): string {
  const phrase = windowPhrase(w.window);
  if (w.state !== "scored" || w.verdict === null || w.excess_percent === null) {
    const state = stateLead(objective, w, today);
    return [state.amount, state.note].filter(Boolean).join(" ");
  }
  if (w.verdict === "tie") return `A carteira empatou com ${theTarget(objective)} ${phrase}: a diferença arredonda a zero.`;
  const portfolio = w.portfolio_return_percent ?? 0;
  const index = w.index_return_percent ?? 0;
  const size = `${formatPercent(Math.abs(w.excess_percent), 2)} ${verdictWord(w.verdict)}`;
  if (portfolio < 0 && index < 0) {
    return `A carteira caiu ${formatPercent(-portfolio, 2)} e o ${indexLabel(objective.index_code)} caiu ${formatPercent(-index, 2)}: ficou ${size} ${ofTarget(objective)} ${phrase}.`;
  }
  return `A carteira ficou ${size} ${ofTarget(objective)} ${phrase}.`;
}

/** Por que a janela não tem placar, com a data que falta. */
function stateLead(objective: BenchmarkObjective, w: BenchmarkWindow, today: string): Lead {
  const label = indexLabel(objective.index_code);
  if (w.state === "no_index") {
    const why = w.index_as_of ? `não há dado do ${label} no começo desta janela; o guardado vai até ${isoDay(w.index_as_of, true)}.` : `falta dado do ${label} para esta janela.`;
    return { lead: "", amount: `Sem placar ${windowPhrase(w.window)}:`, note: why };
  }
  if (w.state === "short" && w.window === "since_created") {
    return { lead: "", amount: "O placar começa amanhã.", note: "Esta janela conta a partir de hoje." };
  }
  if (w.state === "short") {
    const closes = closesOn(objective, w.window);
    const age = objective.series_start ? ` A carteira tem ${durationText(Math.max(monthsBetween(objective.series_start, today), 0))} de cota.` : "";
    const amountText = closes ? `A janela de ${windowLabel(w.window)} fecha em ${isoDay(closes, true)}.` : "A carteira ainda não cobre esta janela.";
    return { lead: "", amount: amountText, note: age.trim() };
  }
  return { lead: "", amount: "Sem placar ainda:", note: "a carteira não tem histórico de cota." };
}

/** A frase da linha sem placar na tabela das seis janelas. */
export function rowStateText(objective: BenchmarkObjective, w: BenchmarkWindow): string {
  const label = indexLabel(objective.index_code);
  if (w.state === "no_index") {
    return w.index_as_of ? `Sem dado do ${label} no começo desta janela.` : `Sem dado do ${label} para esta janela.`;
  }
  if (w.state === "no_series") return "Sem histórico de cota.";
  if (w.window === "since_created") return "O placar começa amanhã.";
  const closes = closesOn(objective, w.window);
  if (!objective.series_start || !closes || !w.asked_from) return "A carteira ainda não cobre esta janela.";
  return `A carteira começa em ${isoDay(objective.series_start, true)}, depois do começo desta janela (${isoDay(w.asked_from, true)}). Fecha em ${isoDay(closes, true)}.`;
}

/** O período de uma janela com placar: "de 05/12/2025 a 05/12/2026". */
export function periodText(w: BenchmarkWindow): string {
  if (!w.from || !w.to) return "";
  return `de ${isoDay(w.from, true)} a ${isoDay(w.to, true)}`;
}

/** O índice atrasado (o IPCA sai um mês depois): a janela parou nele, dos dois lados. */
export function indexAsOfText(objective: BenchmarkObjective, w: BenchmarkWindow): string | null {
  if (w.state === "scored" && w.cut_to_index && w.to) {
    return `${indexLabel(objective.index_code)} publicado até ${isoMonthLabel(w.to)}: carteira e índice param em ${isoDay(w.to, true)}.`;
  }
  // O CDI de hoje só sai amanhã: um dia de atraso é o normal e não ganha aviso; o IPCA, um mês.
  if (w.state !== "scored" || !w.index_as_of || !w.to || w.index_as_of >= addDays(w.to, -7)) return null;
  return `${indexLabel(objective.index_code)} publicado até ${isoMonthLabel(w.index_as_of)}: a janela do índice vai até ${isoDay(w.index_as_of, true)}.`;
}

/** Uma linha de rótulo e valor. */
export type Row = { id: string; label: string; value: string };

/** O alvo com o CDI líquido de 15%: a leitura ao lado, o alvo não muda. */
export function netCdi(w: BenchmarkWindow): { target: number; excess: number } | null {
  if (w.state !== "scored" || w.target_return_percent === null || w.portfolio_return_percent === null) return null;
  const target = w.target_return_percent * 0.85;
  const excess = ((1 + w.portfolio_return_percent / 100) / (1 + target / 100) - 1) * 100;
  return { target, excess };
}

/** As linhas do placar da janela principal. */
export function scoreRows(objective: BenchmarkObjective, w: BenchmarkWindow): Row[] {
  if (w.state !== "scored") return [];
  const target = objectiveTarget(objective);
  const rows: Row[] = [
    { id: "portfolio", label: "Carteira", value: formatSignedPercent(w.portfolio_return_percent ?? 0, 2) },
    { id: "target", label: target, value: formatSignedPercent(w.target_return_percent ?? 0, 2) },
  ];
  if (target !== indexLabel(objective.index_code) && w.index_return_percent !== null) {
    rows.push({ id: "index", label: indexLabel(objective.index_code), value: formatSignedPercent(w.index_return_percent, 2) });
  }
  if (w.excess_annual_percent !== null) rows.push({ id: "annual", label: "Excesso ao ano", value: formatSignedPercent(w.excess_annual_percent, 2) });
  if (w.percent_of_index !== null) rows.push({ id: "percent", label: "% do CDI", value: formatPercent(w.percent_of_index, 0) });
  const net = objective.index_code === "cdi" ? netCdi(w) : null;
  if (net) {
    rows.push({ id: "net", label: "Com o CDI líquido de 15%", value: `alvo ${formatSignedPercent(net.target, 2)}, excesso ${formatSignedPercent(net.excess, 2)}` });
  }
  return rows;
}

/** A carteira-sombra da janela: a frase, o número em destaque e as linhas. */
export type ShadowStory = { sentence: string; amount: string | null; rows: Row[] };

export function shadowStory(objective: BenchmarkObjective, w: BenchmarkWindow, money: Money): ShadowStory {
  const s = w.shadow;
  if (w.state !== "scored" || !s) return { sentence: "Sem placar nesta janela, sem conta em reais.", amount: null, rows: [] };
  if (s.exhausted_on) {
    return {
      sentence: `As retiradas passaram do que a carteira-sombra teria em ${isoDay(s.exhausted_on, true)}. Depois disso não há comparação em reais; o placar em % segue valendo.`,
      amount: null,
      rows: [],
    };
  }
  const base = w.from ? isoDay(w.from, true) : "";
  const rows: Row[] = [
    { id: "start", label: `Patrimônio em ${base}`, value: money.brl(s.start_value) },
    { id: "shadow", label: "Carteira-sombra hoje", value: money.brl(s.value) },
    { id: "market", label: "Patrimônio hoje", value: money.brl(s.market_value) },
  ];
  if (money.hidden) return { sentence: `Se cada aporte tivesse rendido ${theTarget(objective)}, a carteira valeria outro valor.`, amount: null, rows };
  const diff = s.difference ?? 0;
  const sentence = `Se cada aporte tivesse rendido ${theTarget(objective)}, você teria ${money.brl(s.value)}; tem ${money.brl(s.market_value)}.`;
  if (Math.abs(diff) < 0.005) return { sentence, amount: "O mesmo valor", rows };
  return { sentence, amount: `${money.brl(Math.abs(diff))} ${diff > 0 ? "a mais" : "a menos"}`, rows };
}

/** A diferença da sombra numa célula: "+R$ 1.150,00", "esgotou em 12/08/2026" ou "—". */
export function shadowCell(w: BenchmarkWindow, money: Money): string {
  const s = w.shadow;
  if (!s) return "—";
  if (s.exhausted_on) return `esgotou em ${isoDay(s.exhausted_on, true)}`;
  return signedMoney(money, s.difference ?? 0);
}

/** O retorno para empatar nos próximos 12 meses (só CDI e IPCA). */
export function catchUpText(objective: BenchmarkObjective, w: BenchmarkWindow): string | null {
  if (w.state !== "scored" || w.catch_up_12m_percent === null || !w.from || !w.to) return null;
  const end = addMonths(w.to, 12);
  return `Para empatar com ${theTarget(objective)} de ${isoDay(w.from, true)} a ${isoDay(end, true)}, a carteira precisa render ${formatSignedPercent(w.catch_up_12m_percent, 2)} nos próximos 12 meses.`;
}

/** A taxa da renda fixa em palavras: "100% do CDI (+12,60%)". */
export function fixedRateText(b: BenchmarkBreakEven, cdi12m: number | null): string {
  const rate = b.fixed_rate_percent ?? 0;
  const ofCdi = cdi12m && cdi12m > 0 ? Math.round((rate / cdi12m) * 100) : null;
  const label = ofCdi === null ? `${formatPercent(rate, 2)} ao ano` : `${ofCdi}% do CDI`;
  return `${label} (${formatSignedPercent(rate, 2)})`;
}

/** Sem conta de empate: por quê. `null` quando a conta sai. */
export function breakEvenGap(objective: Target, b: BenchmarkBreakEven): string | null {
  if (b.reason === "no_forward_path") {
    return `Não há conta para frente contra o ${indexLabel(objective.index_code)}: não existe projeção pública dele, como o Focus faz para o CDI e o IPCA.`;
  }
  if (b.reason === "no_forward_cdi") return "A projeção do CDI no Focus não chegou hoje; a conta volta quando ela chegar.";
  if (b.all_fixed) return "A carteira toda está em Renda Fixa: ela rende a taxa da Renda Fixa da conta.";
  if (b.rest_needed_percent === null || b.target_12m_percent === null) return "Sem número para a conta de empate.";
  return null;
}

/** A conta de empate em uma frase. */
export function breakEvenText(objective: Target, b: BenchmarkBreakEven, cdi12m: number | null): string {
  const gap = breakEvenGap(objective, b);
  if (gap) return gap;
  return `Com ${formatPercent(b.fixed_share_percent, 1)} em Renda Fixa rendendo ${fixedRateText(b, cdi12m)}, o resto (tudo fora da Renda Fixa, Treasuries incluídos) precisa render ${formatSignedPercent(b.rest_needed_percent ?? 0, 2)} em 12 meses para empatar.`;
}

/** A conta à vista, numa linha só: "35,0% × +12,00% + 65,0% × +13,92% = +13,25% (110% do CDI pelo Focus)". */
export function breakEvenEquation(objective: Target, b: BenchmarkBreakEven): string | null {
  if (breakEvenGap(objective, b)) return null;
  const rest = 100 - b.fixed_share_percent;
  return `${formatPercent(b.fixed_share_percent, 1)} × ${formatSignedPercent(b.fixed_rate_percent ?? 0, 2)} + ${formatPercent(rest, 1)} × ${formatSignedPercent(b.rest_needed_percent ?? 0, 2)} = ${formatSignedPercent(b.target_12m_percent ?? 0, 2)} (${objectiveTarget(objective)} pelo Focus)`;
}

/** O título-conclusão do painel da conta de empate. */
export function breakEvenTitle(objective: Target, b: BenchmarkBreakEven, cdi12m: number | null): string {
  if (breakEvenGap(objective, b)) return "Daqui para frente";
  return `Com ${formatPercent(b.fixed_share_percent, 1)} em Renda Fixa a ${fixedRateText(b, cdi12m).replace(/ \(.*\)$/, "")}, o resto da carteira (Treasuries incluídos) precisa render ${formatSignedPercent(b.rest_needed_percent ?? 0, 2)} em 12 meses para empatar com ${theTarget(objective)}`;
}

/** O título-conclusão do placar por janela: "Acima de 110% do CDI em 2 das 5 janelas com placar; abaixo nos últimos 12 meses (−2,16%)". */
export function scoreboardTitle(objective: BenchmarkObjective): string {
  const scored = objective.windows.filter((w) => w.state === "scored" && w.verdict !== null);
  if (scored.length === 0) return `Ainda sem placar contra ${theTarget(objective)}`;
  const above = scored.filter((w) => w.verdict === "above").length;
  const head = `Acima ${ofTarget(objective)} em ${above} das ${scored.length} ${plural(scored.length, ["janela", "janelas"])} com placar`;
  const main = mainWindow(objective);
  if (main?.state !== "scored" || main.verdict === null || main.excess_percent === null) return head;
  return `${head}; ${verdictWord(main.verdict)} ${windowPhrase(main.window)} (${formatSignedPercent(main.excess_percent, 2)})`;
}

/** O título-conclusão do painel em reais. */
export function shadowTitle(objective: BenchmarkObjective, money: Money): string {
  const main = mainWindow(objective);
  const s = main?.shadow;
  if (money.hidden || !main || !s || s.exhausted_on || s.difference === null) return "Carteira e carteira-sombra por janela";
  const phrase = windowPhrase(main.window);
  const lead = phrase.charAt(0).toUpperCase() + phrase.slice(1);
  if (Math.abs(s.difference) < 0.005) return `${lead}, você tem o mesmo que teria se cada aporte tivesse rendido ${theTarget(objective)}`;
  const side = s.difference > 0 ? "a mais" : "a menos";
  return `${lead}, você tem ${money.compact(Math.abs(s.difference))} ${side} do que se cada aporte tivesse rendido ${theTarget(objective)}`;
}

/** "O seu número" do placar: de cada R$ 100,00, quanto a régua e a carteira fizeram. */
export function scoreYours(objective: BenchmarkObjective, money: Money): string | null {
  const main = mainWindow(objective);
  if (main?.state !== "scored" || main.portfolio_return_percent === null || main.target_return_percent === null || main.excess_percent === null) return null;
  const span = windowPhrase(main.window).replace(/^nos últimos /, "em ");
  if (money.hidden) {
    const word = main.excess_percent >= 0 ? "mais" : "menos";
    return `A carteira rendeu ${formatPercent(Math.abs(main.excess_percent), 2)} ${word} que ${theTarget(objective)} ${span}.`;
  }
  return `De cada R$ 100,00 que ${theTarget(objective)} fez virar ${money.brl(100 + main.target_return_percent)} ${span}, a carteira fez ${money.brl(100 + main.portfolio_return_percent)}.`;
}

/** Uma linha da frequência histórica: "69 (41%)". */
export function historyAbove(row: BenchmarkHistoryRow): string {
  if (row.windows === 0) return "—";
  return `${row.above} (${Math.round((row.above / row.windows) * 100)}%)`;
}

/** Linha sem janela inteira: por quê. */
export function historyGap(row: BenchmarkHistoryRow): string | null {
  if (row.windows > 0) return null;
  return row.since ? `Sem janela de ${row.months} meses inteira desde ${isoDay(row.since, true)}.` : `Sem dado do ${row.label}.`;
}

/** Mínimo, mediana e máximo do excesso ao ano: "−9,10% · −4,20% · +1,80%". */
export function historySpread(row: BenchmarkHistoryRow): string {
  if (row.min_percent === null || row.median_percent === null || row.max_percent === null) return "—";
  return [row.min_percent, row.median_percent, row.max_percent].map((v) => formatSignedPercent(v, 2)).join(" · ");
}

/** O título-conclusão da frequência histórica, neutro (sem ranking). */
export function historyTitle(objective: BenchmarkObjective, rows: readonly BenchmarkHistoryRow[], months = 12): string {
  const shares = rows.filter((r) => r.months === months && r.windows > 0).map((r) => Math.round((r.above / r.windows) * 100));
  if (shares.length === 0) return `Os outros índices contra ${theTarget(objective)}, em janelas móveis`;
  const low = Math.min(...shares);
  const high = Math.max(...shares);
  const range = low === high ? `${low}%` : `entre ${low}% e ${high}%`;
  return `Em janelas de ${months} meses desde 2011, os outros índices ficaram acima ${ofTarget(objective)} ${range} das vezes`;
}

/** "O seu número" da frequência: a primeira linha com janelas, em palavras. */
export function historyYours(objective: BenchmarkObjective, rows: readonly BenchmarkHistoryRow[]): string | null {
  const row = rows.find((r) => r.windows > 0);
  if (!row) return null;
  return `Nas ${row.windows} janelas de ${row.months} meses do ${row.label}, ${row.above} ficaram acima ${ofTarget(objective)}.`;
}

/** O período de uma linha: o fim da primeira e da última janela. */
export function historyPeriod(row: BenchmarkHistoryRow): string {
  if (!row.first_end || !row.last_end) return "";
  return `${isoMonthLabel(row.first_end)} a ${isoMonthLabel(row.last_end)}`;
}

/** A conquista: a janela daquele dia e os dois números. */
export type ConquestColumn = { heading: string; period: string; rows: Row[]; result: string };

export function conquestThen(objective: BenchmarkObjective): ConquestColumn | null {
  const a = objective.achievement;
  if (!a) return null;
  return {
    heading: "Naquele dia",
    period: `${windowLabel(a.window)}, de ${isoDay(a.from, true)} a ${isoDay(a.to, true)}`,
    rows: [
      { id: "portfolio", label: "Carteira", value: formatSignedPercent(a.portfolio_return_percent, 2) },
      { id: "target", label: objectiveTarget(achievedGoal(objective)), value: formatSignedPercent(a.target_return_percent, 2) },
    ],
    result: `${formatPercent(Math.abs(a.excess_percent), 2)} acima`,
  };
}

/** "conquistado no fechamento de nov/2026": a conquista é sempre de um fim de mês fechado. */
export function conquestWhen(objective: BenchmarkObjective): string {
  const a = objective.achievement;
  return a ? ` no fechamento de ${isoMonthLabel(a.to)}` : "";
}

export function conquestNow(objective: BenchmarkObjective, today: string): ConquestColumn {
  const w = mainWindow(objective);
  if (w?.state !== "scored" || w.verdict === null || w.excess_percent === null) {
    const reason = w ? windowLead(objective, w, today) : { amount: "Sem placar hoje.", note: "" };
    return { heading: "Hoje", period: windowLabel(objective.main_window), rows: [], result: [reason.amount, reason.note].filter(Boolean).join(" ") };
  }
  const result = w.verdict === "tie" ? "empate" : `${formatPercent(Math.abs(w.excess_percent), 2)} ${verdictWord(w.verdict)}`;
  return {
    heading: "Hoje",
    period: `${windowLabel(w.window)}, ${periodText(w)}`,
    rows: [
      { id: "portfolio", label: "Carteira", value: formatSignedPercent(w.portfolio_return_percent ?? 0, 2) },
      { id: "target", label: objectiveTarget(objective), value: formatSignedPercent(w.target_return_percent ?? 0, 2) },
    ],
    result,
  };
}

/** O placar curto de uma janela para o Aportar: "−2,16% contra 110% do CDI em 12 meses". */
function shortScore(objective: BenchmarkObjective, today: string): string {
  const w = mainWindow(objective);
  if (w?.state !== "scored" || w.excess_percent === null) {
    const reason = w ? windowLead(objective, w, today) : null;
    return reason ? [reason.amount, reason.note].filter(Boolean).join(" ") : "";
  }
  const span = windowPhrase(w.window).replace(/^nos últimos /, "em ");
  return `O aporte não muda o placar: ${formatSignedPercent(w.excess_percent, 2)} contra ${theTarget(objective)} ${span} (a cota não mexe com aporte).`;
}

/** As duas linhas do efeito de um aporte num objetivo de índice, no Aportar. */
export function effectLines(effect: BenchmarkEffect, objective: BenchmarkObjective | undefined, today: string): string[] {
  const score = objective ? shortScore(objective, today) : "O aporte não muda o placar (a cota não mexe com aporte).";
  const before = effect.break_even_before;
  const after = effect.break_even_after;
  const gap = breakEvenGap(effect, after);
  if (gap) return [score, gap];
  const move = `Renda Fixa vai de ${formatPercent(before.fixed_share_percent, 1)} para ${formatPercent(after.fixed_share_percent, 1)} da carteira; para empatar em 12 meses, o resto precisa render ${formatSignedPercent(before.rest_needed_percent ?? 0, 2)} → ${formatSignedPercent(after.rest_needed_percent ?? 0, 2)}.`;
  return [score, move];
}

/** O resumo da página para os objetivos de índice. */
export function benchmarkSummary(objectives: readonly BenchmarkObjective[]): string {
  if (objectives.length === 0) return "";
  const scored = objectives.map(mainWindow).filter((w): w is BenchmarkWindow => w?.state === "scored" && w.verdict !== null);
  if (scored.length === 0) return "Contra os índices, ainda sem placar nas janelas principais.";
  const above = scored.filter((w) => w.verdict === "above").length;
  return `Contra os índices, a carteira está acima de ${above} de ${scored.length} ${plural(scored.length, ["alvo", "alvos"])} nas janelas principais.`;
}

/** A ordem da lista: por índice (CDI, IPCA, Ibovespa, IFIX, S&P) e, no mesmo índice e regra, do menor valor ao maior. */
export function orderedBenchmarks(objectives: readonly BenchmarkObjective[]): BenchmarkObjective[] {
  return [...objectives].sort(
    (a, b) => INDEX_ORDER.indexOf(a.index_code) - INDEX_ORDER.indexOf(b.index_code) || a.rule.localeCompare(b.rule) || a.value - b.value || a.id.localeCompare(b.id),
  );
}

/** "Degrau 2 de 3" quando há outros do mesmo índice e regra. */
export function benchmarkStep(objective: BenchmarkObjective, all: readonly BenchmarkObjective[]): string | null {
  const same = orderedBenchmarks(all).filter((o) => o.index_code === objective.index_code && o.rule === objective.rule);
  if (same.length < 2) return null;
  return `Degrau ${same.findIndex((o) => o.id === objective.id) + 1} de ${same.length}`;
}

/** O próximo degrau de uma conquista: o menor valor acima dela, no mesmo índice e regra. */
export function nextStep(objective: BenchmarkObjective, all: readonly BenchmarkObjective[]): string | null {
  const next = orderedBenchmarks(all).find((o) => o.index_code === objective.index_code && o.rule === objective.rule && o.value > objective.value);
  return next ? objectiveTarget(next) : null;
}

/** As faixas da folha (mais estreitas que as do servidor, que aceita de 0 a 500% e de −50 a 50 pontos). */
const VALUE_LIMITS: Record<BenchmarkRule, { min: number; max: number; error: string; empty: string }> = {
  percent_of: { min: 1, max: 300, error: "Use um percentual entre 1% e 300% do CDI.", empty: "Diga o percentual, por exemplo 110." },
  spread: { min: -10, max: 30, error: "Use uma taxa entre −10% e 30% ao ano.", empty: "Diga a taxa ao ano; 0 compara com o próprio índice." },
};

/** Texto do campo → número, ou o motivo de não servir. */
export function checkValue(rule: BenchmarkRule, text: string): { value: number | null; error: string | null } {
  const limits = VALUE_LIMITS[rule];
  if (text.trim() === "") return { value: null, error: limits.empty };
  const value = parseDecimal(text.replace("−", "-"));
  if (value === null || value < limits.min || value > limits.max) return { value: null, error: limits.error };
  return { value, error: null };
}

/** A janela principal é maior que a carteira: quando ela fecha (aviso, não bloqueia). */
export function windowWarning(key: BenchmarkWindowKey, seriesStart: string | null, today: string): string | null {
  const months = WINDOW_OPTIONS.find((o) => o.id === key)?.months ?? null;
  if (months === null || !seriesStart) return null;
  const closes = addMonths(seriesStart, months);
  if (closes <= today) return null;
  const age = durationText(Math.max(monthsBetween(seriesStart, today), 0));
  return `A carteira tem ${age} de cota: a janela de ${windowLabel(key)} só fecha em ${isoDay(closes, true)}. Até lá, a tela mostra as outras.`;
}

