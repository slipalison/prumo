import type { AdoptResult, AutoChange, Evidence, EvidenceFact, EvidenceReason, EvidenceSource } from "../../api/autoAnswersTypes";
import type { Asset } from "../../api/types";
import { isoDay } from "../../lib/dates";
import { formatDay, formatMultiple, formatPercent, formatScore, plural } from "../../lib/format";
import { moneyIn } from "../../lib/currency";
import type { Money } from "../../lib/money";

/*
 * O texto das respostas automáticas (docs/respostas-automaticas.md): de onde
 * veio cada uma, por que ficou em branco, o que mudou. É o dado aplicado à
 * pergunta da pessoa, nunca uma opinião: nada de "bom", "boa empresa",
 * "compre".
 */

/** Por que a regra ficou sem resposta, em uma frase. */
export const REASON_TEXT: Record<EvidenceReason, string> = {
  not_listed_on_b3: "o ativo é de fora da B3 (exterior, cripto, ETF ou BDR) e não tem dado público no Prumo",
  no_cvm_data: "a CVM não tem dado deste ativo",
  pending: "o Prumo ainda está buscando os dados deste ativo",
  insufficient_history: "a CVM tem menos anos de histórico do que a pergunta pede",
  stale_data: "o documento mais novo na CVM é antigo demais",
  not_applicable: "o indicador não se aplica a este ativo (banco, seguradora, holding, prejuízo ou EBITDA negativo, fundo sem imóvel para renda)",
  missing_figure: "a CVM não traz o número de algum dos anos",
  young_registration:
    "a constituição na CVM tem menos de 30 anos, mas ela é a da empresa de hoje e pode ser mais nova que a fundação real (reorganização), então o Prumo não diz Não",
  no_registration_date: "o cadastro da CVM não traz a data de constituição",
  private_control: "o controle é privado pela CVM, mas não há dado público sobre concentração em cliente único",
  no_control_data: "o cadastro da CVM não traz a espécie de controle",
  mixed_dividends: "pagou proventos em alguns dos últimos 5 anos e não em outros",
  no_dividend_data: "não há histórico de proventos suficiente para dizer",
  no_quote: "não há fechamento recente na B3",
  no_traded_value: "não há volume negociado guardado",
  wrong_kind: "a regra é de outro tipo de ativo",
  no_fund_type: "o fundo não tem tipo pelo balanço (tijolo, papel, híbrido, fundo de fundos) ou não está no rastreador",
  small_group: "há menos de 10 fundos do mesmo tipo com DY para comparar",
  no_tenant_data: "não há dado público sobre a concentração em inquilino, e nenhum imóvel tem quase toda a receita",
  sec_disabled: "a leitura da SEC (os balanços das empresas dos EUA) está desligada neste servidor",
  no_sec_data: "a SEC não tem balanço deste papel",
  no_founding_data_us: "a SEC não publica a data de fundação, e o EDGAR só vai até os anos 1990",
  no_control_data_us: "controle estatal e cliente único só aparecem no texto do relatório anual (10-K), não no dado estruturado da SEC",
  no_occupancy_data: "a SEC não traz a vacância do REIT em dado estruturado (a ocupação está no texto do 10-K)",
  gaap_book_value:
    "o patrimônio do REIT em US GAAP é custo menos depreciação, não o valor dos imóveis a mercado como no FII: P/VP abaixo de 1 não quer dizer o mesmo",
  no_us_universe: "não há um universo de REITs com DY e tipo no Prumo para comparar",
  etf_data_pending: "dado ainda não disponível: o registro e a carteira do ETF (CVM e SEC) ainda não estão no Prumo",
  not_an_etf: "o papel não está na lista de ETFs da B3 nem na lista de fundos da SEC",
  index_not_open:
    "o índice do ETF não tem série aberta (IMA-B e IRF-M da ANBIMA, por exemplo) ou o nome do fundo não diz um índice que o Prumo tenha",
  confidential_portfolio: "a CVM tem parte da carteira do fundo como confidencial no mês, então a conta ficaria incompleta",
  no_ledger_data: "o balancete da CVM não tem 12 meses seguidos do fundo para estimar a taxa",
  estimate_near_threshold:
    "a taxa estimada fica a até 0,05 p.p. do limite: a diferença do método pode virar o lado da resposta, confira no regulamento",
  not_an_index_fund: "o fundo informa à SEC (N-CEN) que não segue índice",
  no_open_data: "não há dado aberto para esta pergunta neste mercado",
  unadjusted_price:
    "o preço do ETF salta mais de 25% num pregão (desdobramento ou grupamento sem ajuste na fonte): a distância para o índice sairia errada",
  feeder_fund:
    "a carteira do ETF está em cotas de outro fundo (quase sempre um ETF no exterior): a concentração e a composição de verdade são as do fundo de fora",
};

/** A fonte, como se lê na linha do dado. */
export const SOURCE_TEXT: Record<EvidenceSource, string> = {
  cvm_annual: "balanços anuais da CVM",
  cvm_registry: "cadastro da CVM",
  dividends: "proventos com data ex e balanços da CVM",
  cvm_fund_quarterly: "informe trimestral do fundo na CVM",
  cvm_fund_monthly: "informe mensal do fundo na CVM e fechamento da B3",
  b3_trading: "volume negociado na B3",
  fund_types: "proventos de 12 meses da B3 e tipo do fundo pelo balanço da CVM",
  sec_annual: "balanços anuais da SEC (10-K)",
  sec_registry: "cadastro da empresa na SEC",
  sec_filing: "relatório anual do REIT na SEC (10-K)",
  us_trading: "volume negociado nos EUA (Yahoo), em reais pelo câmbio do dia",
  yahoo_chart: "primeiro pregão do papel no Yahoo Finance",
  cvm_fund_registry: "registro de fundos da CVM",
  cvm_portfolio: "carteira mensal do fundo na CVM (CDA)",
  cvm_expense_estimate: "estimativa pela despesa contábil (balancete do fundo na CVM)",
  b3_price_tracking: "fechamento do ETF e série do índice (B3; S&P 500 pelo Yahoo e a PTAX)",
  sec_ncen: "relatório anual do fundo na SEC (N-CEN)",
  sec_risk_return: "prospecto do fundo na SEC (Risk/Return)",
  sec_nport: "carteira trimestral do fundo na SEC (N-PORT)",
  none: "sem fonte",
};

/** A pergunta sem regra: só a pessoa sabe. */
export const ONLY_YOU = "o Prumo não tem dado público para esta pergunta: só você responde";

export function answerWord(answer: boolean | null): string {
  if (answer === null) return "sem resposta";
  return answer ? "Sim" : "Não";
}

/** Um número da evidência, formatado (R$ pela máscara do olho). */
export function factValue(fact: EvidenceFact, money: Money): string {
  const n = Number(fact.value);
  switch (fact.unit) {
    case "percent":
      return Number.isFinite(n) ? formatPercent(n * 100) : fact.value;
    case "multiple":
      return Number.isFinite(n) ? formatMultiple(n) : fact.value;
    case "brl":
      if (!Number.isFinite(n)) return fact.value;
      return Math.abs(n) >= 1_000_000 ? money.compact(n) : money.brl(n);
    case "usd": {
      if (!Number.isFinite(n)) return fact.value;
      const cash = moneyIn(money, "USD");
      return Math.abs(n) >= 1_000_000 ? cash.compact(n) : cash.perShare(n);
    }
    case "count":
    case "years":
      return Number.isFinite(n) ? formatScore(n) : fact.value;
    case "date":
      return isoDay(fact.value, true);
    default:
      return fact.value;
  }
}

/** `ROE médio de 13,5%` / `anos com provento (de 5): 3`. */
function factPhrase(fact: EvidenceFact, money: Money): string {
  const value = factValue(fact, money);
  // O número de um ano ("2021: 12,4%").
  if (/^\d{4}$/.test(fact.label)) return `${fact.label}: ${value}`;
  if (fact.unit === "percent" || fact.unit === "multiple" || fact.unit === "brl" || fact.unit === "usd") return `${fact.label} de ${value}`;
  return `${fact.label}: ${value}`;
}

/** `2021–2025`, `30/09/2026` ou vazio. */
export function periodText(period: Evidence["period"]): string {
  if (!period) return "";
  const show = (text: string) => (text.length === 4 ? text : isoDay(text, true));
  return period.from === period.to ? show(period.from) : `${show(period.from)}–${show(period.to)}`;
}

/**
 * A linha curta: os números que decidem e o período ("ROE médio de 3,2% em
 * 2021–2025"). Vai ao lado da resposta da pessoa quando o dado diverge.
 */
export function evidenceHeadline(evidence: Evidence, money: Money): string {
  const key = evidence.facts.filter((f) => f.key).map((f) => factPhrase(f, money));
  const period = periodText(evidence.period);
  const text = key.join(", ");
  if (!text) return period ? `dado de ${period}` : "";
  if (!period) return text;
  // Anos: "em 2021–2025"; um dia (o fechamento, o informe): "(24/11/2026)".
  return evidence.period?.from.length === 4 ? `${text} em ${period}` : `${text} (${period})`;
}

/**
 * A linha inteira: cada número com o rótulo, o período e a fonte ("2021:
 * 12,4% · 2022: 9,8% · ROE médio de 11,2% · 2021–2025 · balanços anuais da
 * CVM").
 */
export function evidenceDetail(evidence: Evidence, money: Money): string {
  const facts = evidence.facts.map((f) => factPhrase(f, money));
  const period = periodText(evidence.period);
  const parts = [...facts, period, evidence.source === "none" ? "" : SOURCE_TEXT[evidence.source]].filter(Boolean);
  return parts.join(" · ");
}

/** "Sem resposta — <motivo>. Só você responde esta." */
export function blankLine(evidence: Evidence | null): string {
  if (!evidence?.reason) return `Sem resposta — ${ONLY_YOU}.`;
  return `Sem resposta — ${REASON_TEXT[evidence.reason]}. Só você responde esta.`;
}

/** "Mudou em 05/03/2027: de Sim para Não — ROE médio de 6,1% → ROE médio de 4,8%." */
export function changeLine(change: AutoChange, money: Money): string {
  const before = evidenceHeadline(change.previous_evidence, money);
  const after = evidenceHeadline(change.evidence, money);
  const data = before && after && before !== after ? ` — ${before} → ${after}` : "";
  return `Mudou em ${formatDay(change.changed_at)}: de ${answerWord(change.previous)} para ${answerWord(change.answer)}${data}.`;
}

/** O que cada resposta vale na nota. */
const worth = (answer: boolean | null) => {
  if (answer === null) return 0;
  return answer ? 1 : -1;
};

/** Quantas automáticas contam na nota do ativo hoje (o selo da linha da Carteira). */
export function countingAutomatics(asset: Pick<Asset, "auto_answers" | "answers" | "score_override">): number {
  if (asset.score_override !== null) return 0;
  return Object.entries(asset.auto_answers).filter(
    ([id, auto]) => typeof auto.answer === "boolean" && typeof asset.answers[id] !== "boolean",
  ).length;
}

export type ScoreChange = { asset: Asset; from: number; to: number; at: string; changes: AutoChange[] };

/**
 * A nota de cada ativo que mudou porque o dado mudou, desde `since` (os últimos
 * 30 dias, ou a última vez que a pessoa viu o aviso): a de agora e a de antes
 * (a de agora desfeitas as mudanças, com as respostas da pessoa como estão
 * hoje). Só a nota do checklist; o mais recente primeiro.
 */
export function scoreChanges(assets: readonly Asset[], since: Date): ScoreChange[] {
  const out: ScoreChange[] = [];
  for (const asset of assets) {
    if (asset.score_override !== null) continue;
    const recent = asset.auto_changes.filter((c) => new Date(c.changed_at).getTime() >= since.getTime());
    if (recent.length === 0) continue;
    const delta = recent.reduce((acc, c) => acc + worth(c.answer) - worth(c.previous), 0);
    const at = recent[0]?.changed_at;
    if (delta === 0 || !at) continue;
    out.push({ asset, from: asset.score - delta, to: asset.score, at, changes: recent });
  }
  return out.sort((a, b) => b.at.localeCompare(a.at));
}

/** "A nota de RESP3 foi de 5 para 3 com o dado novo, em 28/11/2026." */
export function scoreChangeLine(change: ScoreChange, label: string): string {
  return `A nota de ${label} foi de ${formatScore(change.from)} para ${formatScore(change.to)} com o dado novo, em ${formatDay(change.at)}.`;
}

/** Respostas da pessoa que o dado responde diferente, na carteira (o título do lote em Critérios). */
export function divergences(assets: readonly Asset[]): { answers: number; assets: number } {
  let answers = 0;
  let touched = 0;
  for (const asset of assets) {
    if (asset.score_override !== null) continue;
    const here = Object.entries(asset.auto_answers).filter(
      ([id, auto]) => typeof auto.answer === "boolean" && typeof asset.answers[id] === "boolean" && asset.answers[id] !== auto.answer,
    ).length;
    answers += here;
    if (here > 0) touched += 1;
  }
  return { answers, assets: touched };
}

/** O título-conclusão do lote: "4 respostas suas divergem do dado em 2 ativos". */
export function divergenceTitle({ answers, assets }: { answers: number; assets: number }): string {
  if (answers === 0) return "Nenhuma resposta sua diverge do dado";
  return `${answers} ${plural(answers, ["resposta sua diverge", "respostas suas divergem"])} do dado em ${assets} ${plural(assets, ["ativo", "ativos"])}`;
}

/** O que o lote faz, em uma frase (a prévia, antes de confirmar). */
export function adoptSummary(result: AdoptResult): string {
  if (result.handed_over === 0) return "Nenhuma resposta sua está numa pergunta que o dado responde: nada muda.";
  const handed = `${result.handed_over} ${plural(result.handed_over, ["resposta passa", "respostas passam"])} a acompanhar o dado`;
  const changed =
    result.changed === 0
      ? "nenhuma muda de valor"
      : `${result.changed} ${plural(result.changed, ["muda", "mudam"])} de valor`;
  const scores =
    result.scores_changed === 0
      ? "Nenhuma nota muda."
      : `A nota de ${result.scores_changed} ${plural(result.scores_changed, ["ativo muda", "ativos mudam"])}, e o aporte muda com a nota.`;
  return `${handed}; ${changed}. ${scores}`;
}

/** Onde fica, neste navegador, a última vez que a pessoa viu o aviso da Carteira. */
export const SEEN_KEY = "prumo.auto-changes-seen";
/** O aviso olha no máximo os últimos 30 dias. */
const WINDOW_DAYS = 30;

/** Desde quando o aviso conta: 30 dias atrás ou a última vez que a pessoa o viu, o que vier depois. */
export function noticeSince(now: Date, seen: Date | null): Date {
  const window = new Date(now.getTime() - WINDOW_DAYS * 24 * 60 * 60 * 1000);
  return seen && seen > window ? seen : window;
}
