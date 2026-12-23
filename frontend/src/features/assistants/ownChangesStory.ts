import type {
  AssistantChange,
  ChangeAction,
  ChangeAssetLimit,
  ChangeDarf,
  ChangeIncome,
  ChangeIncomeAuto,
  ChangeObjective,
  ChangeQuestion,
  ChangeScreen,
  ChangeSeal,
  ChangeStrategy,
  ChangeTaxpayer,
  ChangeValue,
  ChangeWithholding,
} from "../../api/assistantsTypes";
import { formatPercent, plural } from "../../lib/format";
import { KIND_LABEL } from "../../lib/income";
import type { Money } from "../../lib/money";
import { BASKET_NAME } from "../strategy/strategyStory";

/*
 * O texto das mudanças do assistente da migração 0089, fora de um ativo e do
 * livro: os objetivos e a estratégia de cada um, os proventos lançados à mão,
 * os dados do IR, os titulares, os ajustes, os filtros guardados e as
 * perguntas do questionário. Funções e tabelas puras que `changesStory` junta
 * às dele; o dinheiro passa sempre pelo olho (`Money`).
 */

/** Uma frase com a parte final em negrito (a mesma forma de `changesStory`). */
type Phrase = { text: string; strong: string | null };
type LineText = (change: AssistantChange, money: Money) => Phrase;
/** Um motivo de bloqueio, com o link que resolve (a mesma forma de `changesStory`). */
type BlockedText = { text: string; link: { label: string; href: string } | null };

const OBJECTIVES = ["create_objective", "update_objective", "delete_objective"] as const;
const INCOME = ["add_income", "update_income", "delete_income"] as const;
const TAXPAYERS = ["create_taxpayer", "rename_taxpayer"] as const;
const SCREENS = ["save_screen", "delete_screen"] as const;
const QUESTIONS = ["add_question", "update_question", "delete_question"] as const;

/** As que valem sem carteira: tudo daqui menos os proventos e o limite por ativo (esses são de uma carteira). */
export const OWN_WITHOUT_PORTFOLIO: readonly ChangeAction[] = [
  ...OBJECTIVES,
  "set_objective_strategy",
  "set_darf_paid",
  "set_withholding",
  "set_carryforward",
  ...TAXPAYERS,
  "set_analysis_rules",
  "set_income_auto",
  "set_alerts",
  "set_basket_settings",
  "set_seal",
  ...SCREENS,
  ...QUESTIONS,
];

/** O antes ou o depois na forma da ação; de outra ação, ou nulo, `null`. */
function side<T extends ChangeValue>(change: AssistantChange, which: "before" | "after", actions: readonly ChangeAction[]): T | null {
  const value = change[which];
  return value !== null && actions.includes(change.action) ? (value as T) : null;
}

/** O lado que existe: o depois ou, se a ação apagou, o antes. */
function either<T extends ChangeValue>(change: AssistantChange, actions: readonly ChangeAction[]): T | null {
  return side<T>(change, "after", actions) ?? side<T>(change, "before", actions);
}

const objectiveOf = (change: AssistantChange) => either<ChangeObjective>(change, OBJECTIVES);
const strategyOf = (change: AssistantChange, which: "before" | "after") => side<ChangeStrategy>(change, which, ["set_objective_strategy"]);
const incomeOf = (change: AssistantChange, which: "before" | "after") => side<ChangeIncome>(change, which, INCOME);
const darfOf = (change: AssistantChange) => either<ChangeDarf>(change, ["set_darf_paid"]);
const withholdingOf = (change: AssistantChange, which: "before" | "after") => side<ChangeWithholding>(change, which, ["set_withholding"]);
const taxpayerOf = (change: AssistantChange, which: "before" | "after") => side<ChangeTaxpayer>(change, which, TAXPAYERS);
const limitOf = (change: AssistantChange, which: "before" | "after") => side<ChangeAssetLimit>(change, which, ["set_asset_limit"]);
const autoOf = (change: AssistantChange, which: "before" | "after") => side<ChangeIncomeAuto>(change, which, ["set_income_auto"]);
const sealOf = (change: AssistantChange, which: "before" | "after") => side<ChangeSeal>(change, which, ["set_seal"]);
const screenOf = (change: AssistantChange) => either<ChangeScreen>(change, SCREENS);
const questionOf = (change: AssistantChange, which: "before" | "after") => side<ChangeQuestion>(change, which, QUESTIONS);
const questionEither = (change: AssistantChange) => questionOf(change, "after") ?? questionOf(change, "before");

/** O nome do objetivo da estratégia: o de qualquer lado (sem estratégia, o lado é nulo). */
function strategyObjective(change: AssistantChange): string | null {
  return (strategyOf(change, "after") ?? strategyOf(change, "before"))?.objective ?? null;
}

/** "03/2026": o mês do IR. */
function taxMonth(value: { year: number; month: number } | null): string {
  return value ? `${String(value.month).padStart(2, "0")}/${value.year}` : "um mês";
}

/** Os assuntos fixos, no cabeçalho da mudança. */
const FIXED_SUBJECT: Partial<Record<ChangeAction, string>> = {
  set_carryforward: "Saldo de antes do Prumo",
  set_analysis_rules: "Regras da análise",
  set_income_auto: "Proventos automáticos",
  set_alerts: "Alertas",
  set_basket_settings: "Ajustes da cesta",
  set_seal: "Selo Prumo",
};

/** O assunto de uma ação daqui que tem nome: o objetivo, o DARF, o titular, o filtro, a pergunta. */
const NAMED_SUBJECT: Partial<Record<ChangeAction, (change: AssistantChange) => string | null>> = {
  create_objective: (change) => objectiveOf(change)?.name ?? "Objetivo",
  update_objective: (change) => objectiveOf(change)?.name ?? "Objetivo",
  delete_objective: (change) => objectiveOf(change)?.name ?? "Objetivo",
  set_objective_strategy: (change) => strategyObjective(change) ?? "Objetivo",
  set_darf_paid: (change) => `DARF ${darfOf(change)?.code ?? ""}`.trim(),
  set_withholding: (change) => `IR retido de ${taxMonth(withholdingOf(change, "after") ?? withholdingOf(change, "before"))}`,
  create_taxpayer: (change) => taxpayerOf(change, "after")?.name ?? "Titular",
  rename_taxpayer: (change) => taxpayerOf(change, "after")?.name ?? "Titular",
  save_screen: (change) => screenOf(change)?.name ?? "Filtro",
  delete_screen: (change) => screenOf(change)?.name ?? "Filtro",
  add_question: (change) => questionEither(change)?.prompt ?? "Pergunta",
  update_question: (change) => questionEither(change)?.prompt ?? "Pergunta",
  delete_question: (change) => questionEither(change)?.prompt ?? "Pergunta",
};

/**
 * O assunto de uma ação daqui, no cabeçalho e no Desfazer; `null` nas outras
 * (o provento e o limite por ativo seguem a regra de sempre: o ativo, a
 * carteira).
 */
export function ownSubject(change: AssistantChange): string | null {
  return FIXED_SUBJECT[change.action] ?? NAMED_SUBJECT[change.action]?.(change) ?? null;
}

const plainPhrase = (text: string): Phrase => ({ text, strong: null });

/** "na carteira Renda" ou "numa carteira já apagada". */
function inPortfolio(change: AssistantChange): string {
  return change.portfolio ? `na carteira ${change.portfolio.name}` : "numa carteira já apagada";
}

/** O papel do provento: o código ou o nome. */
function incomeName(change: AssistantChange): string {
  const income = incomeOf(change, "after") ?? incomeOf(change, "before");
  return change.symbol ?? income?.symbol ?? income?.name ?? "um ativo";
}

/** "01/12/2026", da data AAAA-MM-DD (sem passar por fuso). */
function day(date: string): string {
  const [year, month, dayOfMonth] = date.split("-");
  return [dayOfMonth, month, year].join("/");
}

/** "Dividendo · R$ 12,34 · pago em 15/03/2026": o tipo, o líquido e o pagamento. */
export function incomeDetail(income: ChangeIncome | null, money: Money): string {
  if (income === null) return "sem detalhe";
  const kind = KIND_LABEL[income.kind] ?? income.kind;
  return [kind, money.brl(Number(income.net)), `pago em ${day(income.pay_date)}`].join(" · ");
}

/** "15%" ou "sem limite". */
function limitText(limit: ChangeAssetLimit | null): string {
  if (limit?.max_asset_percent == null) return "sem limite";
  const percent = Number(limit.max_asset_percent);
  return formatPercent(percent, Number.isInteger(percent) ? 0 : 2);
}

/** O nome do caminho escolhido, como a tela de Estratégias chama. */
const STRATEGY_NAME: Record<ChangeStrategy["kind"], string> = {
  balanced: "Pela meta da carteira",
  directed: "Direcionado",
  basket: BASKET_NAME,
};

function strategyLine(change: AssistantChange): Phrase {
  const name = strategyObjective(change) ?? "o objetivo";
  const after = strategyOf(change, "after");
  if (after === null) return plainPhrase(`Tirou a estratégia de ${name}.`);
  return { text: `Escolheu a estratégia de ${name}: `, strong: STRATEGY_NAME[after.kind] ?? after.kind };
}

function darfLine(change: AssistantChange, money: Money): Phrase {
  const darf = darfOf(change);
  const code = darf?.code ? ` ${darf.code}` : "";
  const what = `o DARF${code} de ${taxMonth(darf)}`;
  const after = side<ChangeDarf>(change, "after", ["set_darf_paid"]);
  if (!after?.paid) return plainPhrase(`Desmarcou como pago ${what}.`);
  if (after.amount === null) return plainPhrase(`Marcou como pago ${what}.`);
  return { text: `Marcou como pago ${what}: `, strong: money.brl(Number(after.amount)) };
}

function withholdingLine(change: AssistantChange, money: Money): Phrase {
  const after = withholdingOf(change, "after");
  const month = taxMonth(after ?? withholdingOf(change, "before"));
  if (after?.amount == null) return plainPhrase(`Voltou o IR retido de ${month} para a regra.`);
  return { text: `Informou o IR retido de ${month}: `, strong: money.brl(Number(after.amount)) };
}

function incomeAutoLine(change: AssistantChange): Phrase {
  const after = autoOf(change, "after");
  if (after?.enabled !== false) return plainPhrase("Ligou os proventos automáticos.");
  const deleted = after.deleted ?? 0;
  if (deleted === 0) return plainPhrase("Desligou os proventos automáticos.");
  return plainPhrase(`Desligou os proventos automáticos: ${deleted} ${plural(deleted, ["automático saiu", "automáticos saíram"])}.`);
}

/** "Mudou os limites do selo. Deu 3 notas de estabilidade.": só as partes que a mudança tem. */
function sealLine(change: AssistantChange): Phrase {
  const moved = Object.entries(sealOf(change, "after") ?? {});
  const grades = moved.filter(([key]) => key.startsWith("grade:"));
  const given = grades.filter(([, grade]) => grade !== null).length;
  const taken = grades.length - given;
  const count = (n: number) => `${n} ${plural(n, ["nota", "notas"])} de estabilidade.`;
  const parts = [
    moved.some(([key]) => key.startsWith("limit:")) ? "Mudou os limites do selo." : "",
    given > 0 ? `Deu ${count(given)}` : "",
    taken > 0 ? `Tirou ${count(taken)}` : "",
  ].filter(Boolean);
  return plainPhrase(parts.length > 0 ? parts.join(" ") : "Mudou o Selo Prumo.");
}

function questionLine(change: AssistantChange, verb: string): Phrase {
  const question = questionEither(change);
  const answers = questionOf(change, "before")?.answers ?? 0;
  const tail = change.action === "delete_question" && answers > 0 ? `, com ${answers} ${plural(answers, ["resposta", "respostas"])}` : "";
  return plainPhrase(`${verb} a pergunta “${question?.prompt ?? ""}”${tail}.`);
}

/** A frase da linha em Ajustes › Mudanças, pela ação (o assunto já está no cabeçalho). */
export const OWN_LINE: Partial<Record<ChangeAction, LineText>> = {
  create_objective: (change) => plainPhrase(`Criou o objetivo ${objectiveOf(change)?.name ?? ""}.`),
  update_objective: (change) => plainPhrase(`Mudou o objetivo ${objectiveOf(change)?.name ?? ""}.`),
  delete_objective: (change) => plainPhrase(`Apagou o objetivo ${objectiveOf(change)?.name ?? ""}.`),
  set_objective_strategy: strategyLine,
  add_income: (change, money) => ({ text: `Lançou um provento de ${incomeName(change)} ${inPortfolio(change)}: `, strong: incomeDetail(incomeOf(change, "after"), money) }),
  update_income: (change, money) => ({
    text: `Editou um provento de ${incomeName(change)}: ${incomeDetail(incomeOf(change, "before"), money)} → `,
    strong: incomeDetail(incomeOf(change, "after"), money),
  }),
  delete_income: (change, money) => plainPhrase(`Apagou um provento de ${incomeName(change)} ${inPortfolio(change)}: ${incomeDetail(incomeOf(change, "before"), money)}.`),
  set_darf_paid: darfLine,
  set_withholding: withholdingLine,
  set_carryforward: () => plainPhrase("Mudou o saldo de antes do Prumo."),
  create_taxpayer: (change) => plainPhrase(`Criou o titular ${taxpayerOf(change, "after")?.name ?? ""}.`),
  rename_taxpayer: (change) => ({ text: "Renomeou o titular para ", strong: taxpayerOf(change, "after")?.name ?? "" }),
  set_asset_limit: (change) => ({ text: `Mudou o limite por ativo ${inPortfolio(change)}: ${limitText(limitOf(change, "before"))} → `, strong: limitText(limitOf(change, "after")) }),
  set_analysis_rules: () => plainPhrase("Mudou as regras da análise."),
  set_income_auto: incomeAutoLine,
  set_alerts: () => plainPhrase("Mudou os alertas."),
  set_basket_settings: () => plainPhrase("Mudou os ajustes da cesta."),
  set_seal: sealLine,
  save_screen: (change) => plainPhrase(`Guardou o filtro ${screenOf(change)?.name ?? ""}.`),
  delete_screen: (change) => plainPhrase(`Apagou o filtro ${screenOf(change)?.name ?? ""}.`),
  add_question: (change) => questionLine(change, "Criou"),
  update_question: (change) => questionLine(change, "Editou"),
  delete_question: (change) => questionLine(change, "Apagou"),
};

/** A frase da faixa da Página do ativo: só os proventos são de um ativo. */
export const OWN_PAGE: Partial<Record<ChangeAction, (change: AssistantChange, s: string) => string>> = {
  add_income: (change, s) => `O assistente lançou um provento de ${s} ${inPortfolio(change)}`,
  update_income: (change, s) => `O assistente editou um provento de ${s} ${inPortfolio(change)}`,
  delete_income: (change, s) => `O assistente apagou um provento de ${s} ${inPortfolio(change)}`,
};

/** O "mudou depois", neutro de propósito: quem mudou pode ter sido a pessoa ou outro assistente. */
export const OWN_CHANGED_LATER: Partial<Record<ChangeAction, (s: string) => string>> = {
  create_objective: (s) => `o objetivo ${s} já mudou depois, e o de agora fica.`,
  update_objective: (s) => `o objetivo ${s} já mudou depois, e o de agora fica.`,
  delete_objective: (s) => `o objetivo ${s} não volta sem passar por cima do que mudou depois.`,
  set_objective_strategy: (s) => `a estratégia de ${s} já mudou depois, e a de agora fica.`,
  add_income: (s) => `o provento de ${s} já mudou depois, e o de agora fica.`,
  update_income: (s) => `o provento de ${s} já mudou depois, e o de agora fica.`,
  delete_income: (s) => `o provento de ${s} não volta: o ativo saiu da carteira ou o provento mudou depois.`,
  set_darf_paid: (s) => `a marca de pago do ${s} já mudou depois, e a de agora fica.`,
  set_withholding: () => "o IR retido desse mês já mudou depois, e o de agora fica.",
  set_carryforward: () => "o saldo de antes do Prumo já mudou depois, e o de agora fica.",
  create_taxpayer: (s) => `o titular ${s} já mudou depois, e o de agora fica.`,
  rename_taxpayer: () => "o titular já foi renomeado depois, ou o nome de antes já é de outro titular.",
  set_asset_limit: () => "o limite por ativo já mudou depois, e o de agora fica.",
  set_analysis_rules: () => "as regras da análise já mudaram depois, e as de agora ficam.",
  set_income_auto: () => "a chave dos proventos automáticos já mudou depois, e a de agora fica.",
  set_alerts: () => "os alertas já mudaram depois, e os de agora ficam.",
  set_basket_settings: () => "os ajustes da cesta já mudaram depois, e os de agora ficam.",
  set_seal: () => "os limites ou as notas do selo já mudaram depois, e os de agora ficam.",
  save_screen: (s) => `o filtro ${s} já saiu depois.`,
  delete_screen: (s) => `já existe outro filtro ${s}, e o apagado não volta sem passar por cima.`,
  add_question: () => "a pergunta já mudou depois, e a de agora fica.",
  update_question: () => "a pergunta já mudou depois, e a de agora fica.",
  delete_question: () => "a pergunta não volta sem passar por cima do que mudou depois.",
};

/** O que voltou com o Desfazer. */
export const OWN_UNDONE: Partial<Record<ChangeAction, (change: AssistantChange, s: string) => string>> = {
  create_objective: (_, s) => `Desfeito: o objetivo ${s} saiu.`,
  update_objective: (_, s) => `Desfeito: o objetivo ${s} voltou a como estava.`,
  delete_objective: (_, s) => `Desfeito: o objetivo ${s} voltou, com a estratégia e os aportes ligados a ele.`,
  set_objective_strategy: (_, s) => `Desfeito: a estratégia de ${s} voltou à de antes.`,
  add_income: (change, s) => `Desfeito: o provento lançado de ${s} saiu ${fromPortfolio(change)}.`,
  update_income: (_, s) => `Desfeito: o provento de ${s} voltou a como estava.`,
  delete_income: (change, s) => `Desfeito: o provento apagado de ${s} voltou ${toPortfolio(change)}.`,
  set_darf_paid: (_, s) => `Desfeito: a marca de pago do ${s} voltou a como estava.`,
  set_withholding: (_, s) => `Desfeito: o ${s} voltou a como estava.`,
  set_carryforward: () => "Desfeito: o saldo de antes do Prumo voltou a como estava.",
  create_taxpayer: (_, s) => `Desfeito: o titular ${s} saiu.`,
  rename_taxpayer: (change) => `Desfeito: o titular voltou a se chamar ${taxpayerOf(change, "before")?.name ?? "como antes"}.`,
  set_asset_limit: (change) => `Desfeito: o limite por ativo ${inPortfolio(change)} voltou ao de antes.`,
  set_analysis_rules: () => "Desfeito: as regras da análise voltaram às de antes.",
  set_income_auto: (change) =>
    `Desfeito: os proventos automáticos voltaram a ficar ${autoOf(change, "before")?.enabled === false ? "desligados" : "ligados"}.`,
  set_alerts: () => "Desfeito: os alertas voltaram a como estavam.",
  set_basket_settings: () => "Desfeito: os ajustes da cesta voltaram aos de antes.",
  set_seal: () => "Desfeito: o Selo Prumo voltou ao de antes.",
  save_screen: (_, s) => `Desfeito: o filtro ${s} saiu.`,
  delete_screen: (_, s) => `Desfeito: o filtro ${s} voltou.`,
  add_question: (_, s) => `Desfeito: a pergunta “${s}” saiu.`,
  update_question: () => "Desfeito: a pergunta voltou a como estava.",
  delete_question: (_, s) => `Desfeito: a pergunta “${s}” voltou, com as respostas dela.`,
};

/** "da carteira Renda" ou "de uma carteira já apagada". */
function fromPortfolio(change: AssistantChange): string {
  return change.portfolio ? `da carteira ${change.portfolio.name}` : "de uma carteira já apagada";
}

/** "para a carteira Renda" ou "para uma carteira já apagada". */
function toPortfolio(change: AssistantChange): string {
  return change.portfolio ? `para a carteira ${change.portfolio.name}` : "para uma carteira já apagada";
}

const OBJECTIVES_HREF = "#/planejar/objetivos";
const TAX_HREF = "#/impostos/ir";
const MANAGE_HREF = "#/carteira/gerenciar";
const SCREENER_HREF = "#/mercado/rastreador";
const CRITERIA_HREF = "#/ajustes/criterios";

/** A página onde cada coisa daqui mora, para o link do cabeçalho. */
export const OWN_HREF: Partial<Record<ChangeAction, string>> = {
  create_objective: OBJECTIVES_HREF,
  update_objective: OBJECTIVES_HREF,
  delete_objective: OBJECTIVES_HREF,
  set_objective_strategy: OBJECTIVES_HREF,
  add_income: "#/renda/proventos",
  update_income: "#/renda/proventos",
  delete_income: "#/renda/proventos",
  set_darf_paid: TAX_HREF,
  set_withholding: TAX_HREF,
  set_carryforward: TAX_HREF,
  create_taxpayer: MANAGE_HREF,
  rename_taxpayer: MANAGE_HREF,
  set_asset_limit: "#/ajustes/metas",
  set_analysis_rules: "#/ajustes/analise",
  set_income_auto: "#/ajustes/proventos-automaticos",
  set_alerts: "#/ajustes/alertas",
  set_basket_settings: "#/planejar/cesta",
  set_seal: "#/ajustes/selo",
  save_screen: SCREENER_HREF,
  delete_screen: SCREENER_HREF,
  add_question: CRITERIA_HREF,
  update_question: CRITERIA_HREF,
  delete_question: CRITERIA_HREF,
};

/**
 * Por que uma ação daqui não se desfaz, quando o motivo pede um caminho: o que
 * ela criou já tem registro da pessoa (`has_records`), ou recriar o apagado
 * passaria do limite (`limit`). Nas outras, `null`.
 */
export function ownBlock(change: AssistantChange, reason: string | null, s: string): BlockedText | null {
  if (reason === "limit" && change.action === "delete_screen") {
    return {
      text: "voltar o filtro passaria do limite de 50 filtros guardados. Apague um no Rastreador para abrir uma vaga.",
      link: { label: "Abrir o Rastreador", href: SCREENER_HREF },
    };
  }
  if (reason !== "has_records") return null;
  return OWN_RECORDS[change.action]?.(s) ?? null;
}

const OWN_RECORDS: Partial<Record<ChangeAction, (s: string) => BlockedText>> = {
  create_objective: (s) => ({
    text: `o objetivo ${s} já tem estratégia escolhida ou aporte ligado. Se não for usar, apague em Planejar › Objetivos.`,
    link: { label: "Abrir Objetivos", href: OBJECTIVES_HREF },
  }),
  create_taxpayer: (s) => ({
    text: `o titular ${s} já tem carteira ou dado de IR.`,
    link: { label: "Abrir Gerenciar carteiras", href: MANAGE_HREF },
  }),
  add_question: () => ({
    text: "a pergunta já tem resposta. Para tirar, apague em Ajustes › Critérios: as respostas saem junto.",
    link: { label: "Abrir Critérios", href: CRITERIA_HREF },
  }),
};
