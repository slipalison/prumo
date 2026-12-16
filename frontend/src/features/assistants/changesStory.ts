import type {
  AssistantChange,
  ChangeAction,
  ChangeAdded,
  ChangeBlock,
  ChangeCeiling,
  ChangeContribution,
  ChangeImport,
  ChangePortfolioFields,
  ChangeTargets,
  ChangeTransaction,
  ChangeTransfer,
  ChangeValue,
  UndoChangeResult,
} from "../../api/assistantsTypes";
import type { AssetClass } from "../../api/types";
import { CLASS_META, nounOf } from "../../lib/assetClasses";
import { METHOD_LABEL, methodPhrase } from "../../lib/ceilingText";
import { formatPercent, formatUSD, joinNames, plural } from "../../lib/format";
import { MASK_QUANTITY, type Money } from "../../lib/money";
import { assetPath } from "../market/marketText";
import { kindLabel } from "../ledger/kinds";
import { dayAtTime, dayTime, originLabel, shortDayAtTime } from "../answers/answersStory";
import { OWN_CHANGED_LATER, OWN_HREF, OWN_LINE, OWN_PAGE, OWN_UNDONE, OWN_WITHOUT_PORTFOLIO, ownBlock, ownSubject } from "./ownChangesStory";

/*
 * O texto das mudanças que um assistente fez fora do questionário (seguir,
 * deixar de seguir, adicionar à carteira, escolher teto, criar e editar
 * carteira, metas por classe, lançamentos, aporte, transferência, importação
 * da B3 e, desde a 0089, objetivos, proventos, IR, titulares, ajustes, filtros
 * e perguntas — o texto dessas mora em `ownChangesStory`), em Ajustes
 * › Assistentes de IA › Mudanças e na faixa da Página do ativo. Funções puras,
 * testadas. O ativo da mudança é o sujeito da frase (nas de carteira, a
 * carteira); o valor do dinheiro passa sempre pelo olho (`Money`), e o nome do
 * método fica à vista. A ação de uma versão mais nova do Prumo (`unknown`)
 * aparece com texto genérico e sem Desfazer.
 */

/** A frase de uma ação que esta versão não conhece. */
export const NEWER_VERSION_LINE = "Mudança feita por uma versão mais nova do Prumo.";

const DAY_MS = 24 * 3600 * 1000;
const MASK_USD = "US$ ••••";
/** Os mercados cotados em dólar; o resto (B3, Tesouro, cripto, manual) em real. */
const USD_MARKETS: ReadonlySet<string> = new Set(["us", "us_treasury"]);
/**
 * Valem sem carteira: seguir, deixar de seguir, a de uma versão mais nova (esta
 * não sabe se ela tinha carteira) e as da pessoa fora de uma carteira (objetivo,
 * IR, titular, ajustes, filtros, perguntas; o objetivo sem carteira é o de Todas).
 */
const WITHOUT_PORTFOLIO: ReadonlySet<ChangeAction> = new Set<ChangeAction>(["follow", "unfollow", "unknown", ...OWN_WITHOUT_PORTFOLIO]);
const BOOK_LINES: readonly ChangeAction[] = ["add_transaction", "update_transaction", "delete_transaction"];
/** As ações do livro: o link vai à folha do ativo na Carteira, onde os lançamentos estão. */
const BOOK_ACTIONS: ReadonlySet<ChangeAction> = new Set([...BOOK_LINES, "register_contribution", "transfer_position"]);
const PORTFOLIO_FIELDS: readonly ChangeAction[] = ["create_portfolio", "update_portfolio"];

/** Uma frase com a parte final em negrito ("Valor próprio · R$ 92,00 → **Rendimento**"). */
export type Phrase = { text: string; strong: string | null };

/** Um motivo de bloqueio, com o link que resolve quando há. */
export type BlockedText = { text: string; link: { label: string; href: string } | null };

type Cash = (value: number) => string;

/** O dinheiro na moeda da praça: dólar nos EUA, real no resto (com a máscara do olho fechado). */
function cashOf(market: AssistantChange["market"], money: Money): Cash {
  if (market === null || !USD_MARKETS.has(market)) return money.brl;
  return money.hidden ? () => MASK_USD : formatUSD;
}

/** O dinheiro na moeda do lançamento: real, dólar, ou o código da moeda antes do número. */
function currencyCash(currency: string, money: Money): Cash {
  if (currency === "BRL") return money.brl;
  if (currency === "USD") return money.hidden ? () => MASK_USD : formatUSD;
  if (money.hidden) return () => [currency, "••••"].join(" ");
  return (value) => [currency, value.toLocaleString("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 })].join(" ");
}

/** O antes ou o depois da mudança na forma da ação; de outra ação, `null`. */
function detail<T extends ChangeValue>(change: AssistantChange, side: "before" | "after", actions: readonly ChangeAction[]): T | null {
  const value = change[side];
  return value !== null && actions.includes(change.action) ? (value as T) : null;
}

const addedOf = (change: AssistantChange) => detail<ChangeAdded>(change, "after", ["add_asset"]);
const fieldsOf = (change: AssistantChange, side: "before" | "after") => detail<ChangePortfolioFields>(change, side, PORTFOLIO_FIELDS) ?? {};
const targetsOf = (change: AssistantChange, side: "before" | "after") => detail<ChangeTargets>(change, side, ["set_class_targets"]);
const lineOf = (change: AssistantChange, side: "before" | "after") => detail<ChangeTransaction>(change, side, BOOK_LINES);
const contributionOf = (change: AssistantChange) => detail<ChangeContribution>(change, "after", ["register_contribution"]);
const transferOf = (change: AssistantChange) => detail<ChangeTransfer>(change, "after", ["transfer_position"]);
const importOf = (change: AssistantChange) => detail<ChangeImport>(change, "after", ["b3_import"]);

/** "01/12/2026", da data AAAA-MM-DD do lançamento (sem passar por fuso). */
function tradeDay(date: string): string {
  const [year, month, day] = date.split("-");
  return [day, month, year].join("/");
}

/**
 * O assunto da mudança, no cabeçalho e no Desfazer: o ativo; sem código (renda
 * fixa), o nome do lançamento ou do ativo adicionado; nas de objetivo, IR,
 * ajustes, filtros e perguntas, o que ela mexeu; nas de carteira e metas, a
 * carteira. Na de uma versão mais nova, o ativo, a carteira ou "Sem ativo".
 */
export function changeSubject(change: AssistantChange): string {
  if (change.action === "unknown") return change.symbol ?? change.portfolio?.name ?? "Sem ativo";
  if (change.symbol !== null) return change.symbol;
  const named = (lineOf(change, "after") ?? lineOf(change, "before"))?.name ?? addedOf(change)?.name ?? ownSubject(change);
  if (named) return named;
  if (change.action === "register_contribution") return "Aporte";
  if (change.action === "b3_import") return "Importação da B3";
  return change.portfolio?.name ?? fieldsOf(change, "after").name ?? "Carteira";
}

function isClass(value: string | null): value is AssetClass {
  return value !== null && value in CLASS_META;
}

/** "Ações Nacionais", "REITs"; classe que a tela não conhece, `null`. */
export function classLabel(assetClass: string | null): string | null {
  return isClass(assetClass) ? CLASS_META[assetClass].label : null;
}

const ceilingAfter = (change: AssistantChange) => detail<ChangeCeiling>(change, "after", ["set_ceiling"]);
const ceilingBefore = (change: AssistantChange) => detail<ChangeCeiling>(change, "before", ["set_ceiling"]);

/** A quantidade que o assistente pôs (zero quando ele não mandou). */
function quantityOf(added: ChangeAdded): number {
  const value = Number(added.quantity);
  return Number.isFinite(value) ? value : 0;
}

/** "100 ações", "1 ação", "8 cotas"; com o olho fechado, "•• ações" (o plural não entrega o número). */
function quantityText(quantity: number, change: Pick<AssistantChange, "asset_class" | "market">, money: Money): string {
  const noun: [string, string] = isClass(change.asset_class) ? nounOf(change.asset_class, change.market === "b3") : ["unidade", "unidades"];
  if (money.hidden) return `${MASK_QUANTITY} ${noun[1]}`;
  return `${money.quantity(quantity, !Number.isInteger(quantity))} ${plural(quantity, noun)}`;
}

/** O teto que entrou junto: "sem teto", "teto de R$ 92,00" ou "teto pelo Bazin". */
export function ceilingPhrase(ceiling: ChangeCeiling | null, cash: Cash): string {
  if (ceiling === null || ceiling.method === "none") return "sem teto";
  if (ceiling.method === "manual") return ceiling.value === null ? "teto de valor próprio" : `teto de ${cash(Number(ceiling.value))}`;
  return `teto ${methodPhrase(ceiling.method)}`;
}

/** O teto de um lado da seta: "sem teto", "Valor próprio · R$ 92,00" ou o nome do método (o valor de um método é ignorado). */
export function ceilingWord(ceiling: ChangeCeiling | null, cash: Cash): string {
  if (ceiling === null || ceiling.method === "none") return "sem teto";
  if (ceiling.method === "manual") return ceiling.value === null ? METHOD_LABEL.manual : `${METHOD_LABEL.manual} · ${cash(Number(ceiling.value))}`;
  return METHOD_LABEL[ceiling.method];
}

/** "100 ações · PM R$ 38,50 · teto pelo Bazin"; sem quantidade, "sem quantidade · sem teto". */
export function addDetail(change: AssistantChange, money: Money): string {
  const added = addedOf(change) ?? { quantity: "0", average_price: null, ceiling: null };
  const cash = cashOf(change.market, money);
  const quantity = quantityOf(added);
  const ceiling = ceilingPhrase(added.ceiling, cash);
  if (quantity === 0) return ["sem quantidade", ceiling].join(" · ");
  const average = added.average_price === null ? "sem PM" : `PM ${cash(Number(added.average_price))}`;
  return [quantityText(quantity, change, money), average, ceiling].join(" · ");
}

/** "na carteira Aposentadoria" ou "numa carteira já apagada". */
function inPortfolio(change: AssistantChange): string {
  return change.portfolio ? `na carteira ${change.portfolio.name}` : "numa carteira já apagada";
}

/** "da carteira Aposentadoria" ou "de uma carteira já apagada". */
function fromPortfolio(change: AssistantChange): string {
  return change.portfolio ? `da carteira ${change.portfolio.name}` : "de uma carteira já apagada";
}

/** A lista do lugar onde o seguir guarda: seguidos (B3) ou lista de estudo (EUA). */
const us = (change: Pick<AssistantChange, "market">) => change.market === "us";

/** O antes → depois do teto, com o depois em negrito. */
function ceilingArrow(change: AssistantChange, money: Money): Phrase {
  const cash = cashOf(change.market, money);
  return { text: `${ceilingWord(ceilingBefore(change), cash)} → `, strong: ceilingWord(ceilingAfter(change), cash) };
}

/** "Compra · 10 ações a R$ 20,00 · 01/12/2026": o tipo, a quantidade, o preço e o dia. */
export function lineDetail(line: ChangeTransaction, change: AssistantChange, money: Money): string {
  const unit = isClass(change.asset_class) ? CLASS_META[change.asset_class].unit : "unit";
  const quantity = quantityText(Math.abs(Number(line.quantity)), change, money);
  const price = line.unit_price === null ? quantity : `${quantity} a ${currencyCash(line.currency, money)(Number(line.unit_price))}`;
  return [kindLabel(line.kind, unit), price, tradeDay(line.trade_date)].join(" · ");
}

/** "R$ 500,00 · 2 compras · R$ 100,00 do caixa": o valor do aporte, as compras e o caixa usado. */
export function contributionDetail(contribution: ChangeContribution, money: Money): string {
  const count = contribution.items.length;
  const parts = [money.brl(Number(contribution.amount)), `${count} ${plural(count, ["compra", "compras"])}`];
  const cashUsed = Number(contribution.cash_used);
  if (cashUsed > 0) parts.push(`${money.brl(cashUsed)} do caixa`);
  return parts.join(" · ");
}

/** "Ações Nacionais 60% · Renda Fixa 40%"; sem nenhuma meta, "sem metas". */
export function targetsText(targets: ChangeTargets | null): string {
  const set = Object.entries(targets ?? {}).filter(([, percent]) => percent > 0);
  if (set.length === 0) return "sem metas";
  return set.map(([klass, percent]) => [classLabel(klass) ?? klass, formatPercent(percent, Number.isInteger(percent) ? 0 : 2)].join(" ")).join(" · ");
}

/** O que mudou na carteira: "nome Reserva → Reserva 2; arquivada". */
export function portfolioEdits(change: AssistantChange): string {
  const before = fieldsOf(change, "before");
  const after = fieldsOf(change, "after");
  const parts: string[] = [];
  if (after.name !== undefined) parts.push(`nome ${before.name ?? "?"} → ${after.name}`);
  if (after.archived !== undefined) parts.push(after.archived ? "arquivada" : "desarquivada");
  if (after.position !== undefined) parts.push("mudou de lugar na ordem");
  if (after.taxpayer_id !== undefined) parts.push(after.taxpayer_id === null ? "saiu do IR" : "mudou de titular no IR");
  return parts.length === 0 ? "sem mudança" : parts.join("; ");
}

/** "para a carteira Reserva": o destino da transferência. */
function transferTarget(change: AssistantChange): string {
  const transfer = transferOf(change);
  return transfer ? `para a carteira ${transfer.to_portfolio}` : "para outra carteira";
}

/** "2 ações": as cotas transferidas. */
function transferAmount(change: AssistantChange, money: Money): string {
  const transfer = transferOf(change);
  return transfer ? quantityText(Number(transfer.quantity), change, money) : "";
}

/** Uma contagem com o nome no singular ou no plural ("1 provento novo", "3 proventos novos"). */
const counted = (count: number, words: [string, string]) => `${count} ${plural(count, words)}`;

/** Os códigos dos ativos criados, entre parênteses; os que não couberam na lista viram "e N outros". */
function createdSymbols(summary: ChangeImport): string {
  const listed = summary.created_symbols;
  if (listed.length === 0) return "";
  const rest = summary.assets_created - listed.length;
  const names = rest > 0 ? [...listed, counted(rest, ["outro", "outros"])] : listed;
  return ` (${joinNames(names)})`;
}

/**
 * O que a importação gravou: "2 lançamentos novos · 1 lançamento reconhecido ·
 * 1 saldo inicial ou ajuste trocado · 1 provento atualizado · 1 ativo criado
 * (BOVA11) · 1 corretora ligada". Só entra o que aconteceu; são contagens de
 * registros, não valores, e ficam à vista com o olho fechado.
 */
export function importDetail(summary: ChangeImport | null): string {
  if (summary === null) return "sem detalhe";
  const parts: string[] = [];
  if (summary.transactions > 0) parts.push(counted(summary.transactions, ["lançamento novo", "lançamentos novos"]));
  if (summary.adopted > 0) parts.push(counted(summary.adopted, ["lançamento reconhecido", "lançamentos reconhecidos"]));
  if (summary.replaced_entries > 0) parts.push(counted(summary.replaced_entries, ["saldo inicial ou ajuste trocado", "saldos iniciais ou ajustes trocados"]));
  if (summary.income > 0) parts.push(counted(summary.income, ["provento novo", "proventos novos"]));
  if (summary.income_replaced > 0) parts.push(counted(summary.income_replaced, ["provento atualizado", "proventos atualizados"]));
  if (summary.assets_created > 0) parts.push(counted(summary.assets_created, ["ativo criado", "ativos criados"]) + createdSymbols(summary));
  if (summary.linked_institutions > 0) parts.push(counted(summary.linked_institutions, ["corretora ligada", "corretoras ligadas"]));
  return parts.length === 0 ? "nada novo" : parts.join(" · ");
}

/** Onde a importação gravou: "na carteira Aposentadoria" ou, quando a B3 levou a mais de uma, "em 2 carteiras". */
function importWhere(change: AssistantChange): string {
  const portfolios = importOf(change)?.portfolios ?? 0;
  return portfolios > 1 ? `em ${portfolios} carteiras` : inPortfolio(change);
}

type LineText = (change: AssistantChange, money: Money) => Phrase;

const plainPhrase = (text: string): Phrase => ({ text, strong: null });

/** A frase da linha das ações de carteira, de metas e do livro, pela ação. */
const BOOK_LINE: Partial<Record<ChangeAction, LineText>> = {
  create_portfolio: (change) => plainPhrase(fieldsOf(change, "after").taxpayer_id === null ? "Carteira criada, sem titular no IR." : "Carteira criada."),
  update_portfolio: (change) => plainPhrase(`Carteira editada: ${portfolioEdits(change)}.`),
  set_class_targets: (change) => ({ text: `Metas por classe ${inPortfolio(change)}: ${targetsText(targetsOf(change, "before"))} → `, strong: targetsText(targetsOf(change, "after")) }),
  add_transaction: (change, money) => plainPhrase(`Lançamento ${inPortfolio(change)}: ${bookDetail(lineOf(change, "after"), change, money)}.`),
  update_transaction: (change, money) => ({
    text: `Lançamento editado ${inPortfolio(change)}: ${bookDetail(lineOf(change, "before"), change, money)} → `,
    strong: bookDetail(lineOf(change, "after"), change, money),
  }),
  delete_transaction: (change, money) => plainPhrase(`Lançamento apagado ${inPortfolio(change)}: ${bookDetail(lineOf(change, "before"), change, money)}.`),
  register_contribution: (change, money) => {
    const contribution = contributionOf(change);
    const detailText = contribution ? contributionDetail(contribution, money) : "sem detalhe";
    return plainPhrase(`Aporte registrado ${inPortfolio(change)}: ${detailText}.`);
  },
  transfer_position: (change, money) => plainPhrase(`Transferido ${fromPortfolio(change)} ${transferTarget(change)}: ${transferAmount(change, money)}.`),
  b3_import: (change) => plainPhrase(`Extrato da B3 importado ${importWhere(change)}: ${importDetail(importOf(change))}.`),
  ...OWN_LINE,
};

function bookDetail(line: ChangeTransaction | null, change: AssistantChange, money: Money): string {
  return line ? lineDetail(line, change, money) : "sem detalhe";
}

/** A frase da linha em Ajustes › Mudanças, com o assunto do cabeçalho como sujeito ("Entrou nos seus seguidos."). */
export function changeLine(change: AssistantChange, money: Money): Phrase {
  const klass = classLabel(change.asset_class);
  switch (change.action) {
    case "follow":
      if (!us(change)) return { text: "Entrou nos seus seguidos.", strong: null };
      return { text: klass ? `Entrou na sua lista de estudo, como ${klass}.` : "Entrou na sua lista de estudo.", strong: null };
    case "unfollow":
      return { text: us(change) ? "Saiu da sua lista de estudo." : "Saiu dos seus seguidos.", strong: null };
    case "add_asset": {
      const where = change.portfolio ? `Entrou na carteira ${change.portfolio.name}` : "Entrou numa carteira já apagada";
      const kind = klass ? ` (${klass})` : "";
      return { text: `${where}${kind}: ${addDetail(change, money)}.`, strong: null };
    }
    case "set_ceiling": {
      const where = change.portfolio ? `Teto na carteira ${change.portfolio.name}` : "Teto numa carteira já apagada";
      const arrow = ceilingArrow(change, money);
      return { text: `${where}: ${arrow.text}`, strong: arrow.strong };
    }
    case "unknown":
      return { text: NEWER_VERSION_LINE, strong: null };
    default:
      return BOOK_LINE[change.action]?.(change, money) ?? plainPhrase("Mudou.");
  }
}

/** O teto de antes era "sem teto": o assistente escolheu (não mudou). */
function choseFirst(change: AssistantChange): boolean {
  const before = ceilingBefore(change);
  return before === null || before.method === "none";
}

type PageText = (change: AssistantChange, s: string) => string;

/** A frase da faixa das ações de carteira, de metas e do livro, sem o "quando". */
const BOOK_PAGE: Partial<Record<ChangeAction, PageText>> = {
  create_portfolio: (_, s) => `O assistente criou a carteira ${s}`,
  update_portfolio: (_, s) => `O assistente editou a carteira ${s}`,
  set_class_targets: (change) => `O assistente mudou as metas por classe ${inPortfolio(change)}`,
  add_transaction: (change, s) => `O assistente lançou em ${s} ${inPortfolio(change)}`,
  update_transaction: (change, s) => `O assistente editou um lançamento de ${s} ${inPortfolio(change)}`,
  delete_transaction: (change, s) => `O assistente apagou um lançamento de ${s} ${inPortfolio(change)}`,
  register_contribution: (change, s) => `O assistente registrou um aporte com ${s} ${inPortfolio(change)}`,
  transfer_position: (change, s) => `O assistente transferiu ${s} ${fromPortfolio(change)} ${transferTarget(change)}`,
  b3_import: (change) => `O assistente importou o extrato da B3 ${importWhere(change)}`,
  ...OWN_PAGE,
};

/** A frase de uma linha da faixa da Página do ativo ("O assistente adicionou FORT3 à carteira Aposentadoria em 10/12/2026 às 13:32"). */
export function pageChangeText(change: AssistantChange): string {
  const s = changeSubject(change);
  const when = `em ${dayAtTime(change.at)}`;
  const klass = classLabel(change.asset_class);
  switch (change.action) {
    case "follow":
      if (!us(change)) return `O assistente passou a seguir ${s} ${when}`;
      return klass ? `O assistente pôs ${s} na sua lista de estudo, como ${klass}, ${when}` : `O assistente pôs ${s} na sua lista de estudo ${when}`;
    case "unfollow":
      return us(change) ? `O assistente tirou ${s} da sua lista de estudo ${when}` : `O assistente deixou de seguir ${s} ${when}`;
    case "add_asset":
      return change.portfolio ? `O assistente adicionou ${s} à carteira ${change.portfolio.name} ${when}` : `O assistente adicionou ${s} a uma carteira já apagada ${when}`;
    case "set_ceiling":
      return `O assistente ${choseFirst(change) ? "escolheu" : "mudou"} o teto de ${s} ${inPortfolio(change)} ${when}`;
    case "unknown":
      return `O assistente fez uma mudança em ${s} ${when}, por uma versão mais nova do Prumo`;
    default:
      return [BOOK_PAGE[change.action]?.(change, s) ?? `O assistente mudou ${s}`, when].join(" ");
  }
}

/** O detalhe da faixa nas ações do livro: o lançamento, o aporte ou as cotas transferidas. */
function bookPageDetail(change: AssistantChange, money: Money): Phrase | null {
  switch (change.action) {
    case "add_transaction":
      return plainPhrase(bookDetail(lineOf(change, "after"), change, money));
    case "delete_transaction":
      return plainPhrase(bookDetail(lineOf(change, "before"), change, money));
    case "update_transaction":
      return { text: `${bookDetail(lineOf(change, "before"), change, money)} → `, strong: bookDetail(lineOf(change, "after"), change, money) };
    case "register_contribution": {
      const contribution = contributionOf(change);
      return contribution ? plainPhrase(contributionDetail(contribution, money)) : null;
    }
    case "transfer_position":
      return plainPhrase(transferAmount(change, money));
    case "b3_import":
      return plainPhrase(importDetail(importOf(change)));
    default:
      return null;
  }
}

/** O detalhe embaixo da frase da faixa: a entrada na carteira, o antes → depois do teto ou o lançamento. */
export function pageChangeDetail(change: AssistantChange, money: Money): Phrase | null {
  if (change.action === "add_asset") return { text: addDetail(change, money), strong: null };
  if (change.action === "set_ceiling") return ceilingArrow(change, money);
  return bookPageDetail(change, money);
}

const FOLLOWS_HREF = "#/mercado/seguidos";

const MANAGE_HREF = "#/carteira/gerenciar";

/** O link da folha do ativo na Carteira (sem código, a Carteira). */
function holdingHref(change: AssistantChange): string {
  return change.symbol === null ? "#/carteira" : `#/carteira?ativo=${encodeURIComponent(change.symbol)}`;
}

/** Os registros que seguram o desfazer nas ações de carteira e do livro. */
function recordsBlock(change: AssistantChange): BlockedText | null {
  const s = changeSubject(change);
  if (change.action === "create_portfolio") {
    return {
      text: `a carteira ${s} já tem registros (ativos, lançamentos, metas ou aportes). Se não for usar, arquive em Gerenciar carteiras.`,
      link: { label: "Abrir Gerenciar carteiras", href: MANAGE_HREF },
    };
  }
  if (change.action === "b3_import") {
    return {
      text: "um lançamento posterior depende do que a importação gravou, e a posição ficaria impossível. Ajuste o posterior antes, na folha do ativo.",
      link: { label: "Abrir na Carteira", href: holdingHref(change) },
    };
  }
  if (!BOOK_ACTIONS.has(change.action)) return null;
  return {
    text: `um lançamento posterior de ${s} depende deste, e a posição ficaria impossível. Ajuste o posterior antes, na folha do ativo.`,
    link: { label: "Abrir na Carteira", href: holdingHref(change) },
  };
}

/** O núcleo do porquê de não dar para desfazer, pelo motivo (o mesmo na linha e no retorno). */
function blockedCore(change: AssistantChange, reason: ChangeBlock | null): BlockedText {
  if (reason === "newer_version" || change.action === "unknown") {
    return { text: "ela foi feita por uma versão mais nova do Prumo e só se desfaz nela.", link: null };
  }
  const s = changeSubject(change);
  const list = us(change) ? "a lista de estudo" : "os seguidos";
  const records = ownBlock(change, reason, s) ?? (reason === "has_records" ? recordsBlock(change) : null);
  if (records) return records;
  if (change.action === "add_asset" && reason === "has_records") {
    return {
      text: `${s} já tem lançamento ${inPortfolio(change)} depois de entrar. Para tirar, use Remover da carteira na folha do ativo.`,
      link: { label: "Abrir na Carteira", href: `#/carteira?ativo=${encodeURIComponent(s)}` },
    };
  }
  if (change.action === "unfollow" && reason === "limit") {
    const text = us(change)
      ? "a lista de estudo está cheia. Tire um papel em Mercado › Seguidos para abrir uma vaga."
      : "os seus seguidos estão no limite. Deixe de seguir algum em Mercado › Seguidos para abrir uma vaga.";
    return { text, link: { label: "Abrir Seguidos", href: FOLLOWS_HREF } };
  }
  if (reason === "changed_later") return { text: changedLater(change, list), link: null };
  const gone = change.portfolio === null && !WITHOUT_PORTFOLIO.has(change.action);
  return { text: gone ? "a carteira foi apagada." : "o que ela mudou já está diferente agora.", link: null };
}

/** O "mudou depois" das ações de carteira, de metas e do livro. */
const CHANGED_LATER: Partial<Record<ChangeAction, (s: string) => string>> = {
  create_portfolio: (s) => `a carteira ${s} mudou depois (nome, titular ou arquivada), e fica.`,
  update_portfolio: () => "a carteira já mudou depois, e o de agora fica.",
  set_class_targets: () => "as metas por classe já mudaram depois, e as de agora ficam.",
  add_transaction: (s) => `o lançamento de ${s} já mudou depois, e o de agora fica.`,
  update_transaction: (s) => `o lançamento de ${s} já mudou depois, e o de agora fica.`,
  delete_transaction: (s) => `o livro de ${s} mudou depois, e o lançamento não volta sem passar por cima.`,
  register_contribution: () => "as compras do aporte já mudaram depois, e as de agora ficam.",
  transfer_position: (s) => `a transferência de ${s} já mudou depois, e a de agora fica.`,
  b3_import: () => "algo que a importação gravou mudou depois (um lançamento, um provento ou um ativo criado), e o de agora fica.",
  ...OWN_CHANGED_LATER,
};

/** Neutro de propósito: quem mudou depois pode ter sido a pessoa ou outro assistente. */
function changedLater(change: AssistantChange, list: string): string {
  const s = changeSubject(change);
  switch (change.action) {
    case "add_asset":
      return `${s} já saiu ${fromPortfolio(change)} depois.`;
    case "follow":
      return `${s} já saiu ${us(change) ? "da lista de estudo" : "dos seguidos"} depois.`;
    case "unfollow":
      return `${s} já voltou para ${list} depois.`;
    case "set_ceiling":
      return "o teto já mudou depois, e o de agora fica.";
    case "unknown":
      return "o que ela mudou já está diferente agora.";
    default:
      return CHANGED_LATER[change.action]?.(s) ?? "o que ela mudou já está diferente agora.";
  }
}

/** Por que a mudança em vigor não se desfaz ("Não dá para desfazer: …"); `null` quando dá, ou já foi desfeita. */
export function blockedText(change: AssistantChange): BlockedText | null {
  if (change.undone !== null || change.can_undo) return null;
  const core = blockedCore(change, change.blocked);
  return { text: `Não dá para desfazer: ${core.text}`, link: core.link };
}

/** "desfeita por você em 08/12 às 15:02" ou "desfeita pelo assistente em 07/12 às 14:40". */
export function undoneText(undone: NonNullable<AssistantChange["undone"]>): string {
  return `desfeita ${undone.origin === "app" ? "por você" : "pelo assistente"} em ${shortDayAtTime(undone.at)}`;
}

/** O retorno do desfazer das ações de carteira, de metas e do livro. */
const BOOK_UNDONE: Partial<Record<ChangeAction, (change: AssistantChange, s: string) => string>> = {
  create_portfolio: (_, s) => `Desfeito: a carteira ${s} saiu.`,
  update_portfolio: (_, s) => `Desfeito: a carteira ${s} voltou a como estava.`,
  set_class_targets: (change) => `Desfeito: as metas por classe ${inPortfolio(change)} voltaram às de antes.`,
  add_transaction: (change, s) => `Desfeito: o lançamento de ${s} saiu ${fromPortfolio(change)}.`,
  update_transaction: (_, s) => `Desfeito: o lançamento de ${s} voltou a como estava.`,
  delete_transaction: (change, s) => `Desfeito: o lançamento de ${s} voltou ${toPortfolio(change)}.`,
  register_contribution: (change) => `Desfeito: o aporte e as compras saíram ${fromPortfolio(change)}.`,
  transfer_position: (change, s) => `Desfeito: a transferência de ${s} saiu, e as cotas voltaram ${toPortfolio(change)}.`,
  b3_import: (change) => `Desfeito: a importação da B3 ${importWhere(change)} saiu, com os ativos, lançamentos e proventos que ela gravou; o que ela trocou voltou ao que era.`,
  ...OWN_UNDONE,
};

/** "para a carteira Aposentadoria" ou "para uma carteira já apagada". */
function toPortfolio(change: AssistantChange): string {
  return change.portfolio ? `para a carteira ${change.portfolio.name}` : "para uma carteira já apagada";
}

/** O retorno de um desfazer que deu certo, pela ação. */
function undoneOk(change: AssistantChange, money: Money): string {
  const s = changeSubject(change);
  switch (change.action) {
    case "follow":
      return us(change) ? `Desfeito: ${s} saiu da sua lista de estudo.` : `Desfeito: ${s} saiu dos seus seguidos.`;
    case "unfollow":
      return us(change) ? `Desfeito: ${s} voltou para a sua lista de estudo.` : `Desfeito: ${s} voltou para os seus seguidos.`;
    case "add_asset":
      return change.portfolio ? `Desfeito: ${s} saiu da carteira ${change.portfolio.name}.` : `Desfeito: ${s} saiu da carteira.`;
    case "set_ceiling":
      return ceilingRestored(change, money);
    case "unknown":
      return "Desfeito.";
    default:
      return BOOK_UNDONE[change.action]?.(change, s) ?? `Desfeito: a mudança de ${s} saiu.`;
  }
}

/** O teto que voltou: sem teto, o valor da pessoa ou um método. */
function ceilingRestored(change: AssistantChange, money: Money): string {
  const s = changeSubject(change);
  const where = inPortfolio(change);
  const before = ceilingBefore(change);
  if (before === null || before.method === "none") return `Desfeito: ${s} ficou sem teto ${where}.`;
  if (before.method === "manual") {
    const value = before.value === null ? "" : `, ${cashOf(change.market, money)(Number(before.value))}`;
    return `Desfeito: o teto de ${s} ${where} voltou para o seu valor${value}.`;
  }
  return `Desfeito: o teto de ${s} ${where} voltou a ser ${methodPhrase(before.method)}.`;
}

/** O que o leitor de tela ouve (e a faixa escreve) depois do Desfazer. */
export function undoResultText(result: UndoChangeResult, money: Money): string {
  const change = result.change;
  if (result.undone) return undoneOk(change, money);
  if (result.reason === "already_undone") {
    const undone = change.undone;
    if (!undone) return "Já estava desfeita.";
    return `Já estava desfeita, ${undone.origin === "app" ? "por você" : "pelo assistente"} em ${shortDayAtTime(undone.at)}.`;
  }
  return `Não deu para desfazer: ${blockedCore(change, result.reason ?? change.blocked).text}`;
}

/** O nome do grupo da confirmação: "Desfazer a entrada de FORT3 na carteira Aposentadoria". */
export function addUndoLabel(change: AssistantChange): string {
  return `Desfazer a entrada de ${changeSubject(change)} ${inPortfolio(change)}`;
}

/** A confirmação de desfazer a entrada na carteira (o único desfazer que tira um ativo da carteira). */
export function addUndoConfirm(change: AssistantChange): string {
  const from = fromPortfolio(change);
  const added = addedOf(change);
  const s = changeSubject(change);
  const quantity = added ? quantityOf(added) : 0;
  if (quantity === 0) return `Desfazer remove ${s} ${from}.`;
  return `Desfazer remove ${s} ${from}, com a quantidade e o preço médio que o assistente pôs.`;
}

/** O complemento do "Desfazer" para o leitor de tela: " a mudança de FORT3 de 10/12 às 13:32" ou " a importação da B3 de 10/12 às 13:32". */
export function undoContext(change: AssistantChange): string {
  const what = change.action === "b3_import" ? "a importação da B3" : `a mudança de ${changeSubject(change)}`;
  return ` ${what} de ${shortDayAtTime(change.at)}`;
}

/** O link do cabeçalho: a página do ativo (no teto, direto às referências de preço), a folha dele na Carteira nas do livro, Gerenciar carteiras, as metas ou a página do que a ação mexeu (objetivos, proventos, IR, ajustes, Rastreador, critérios); sem ativo, na de uma versão mais nova, nenhum. */
export function changeHref(change: AssistantChange): string | null {
  if (change.action === "unknown") return change.symbol === null ? null : `#/${assetPath(change.symbol)}`;
  const own = OWN_HREF[change.action];
  if (own) return own;
  if (PORTFOLIO_FIELDS.includes(change.action)) return MANAGE_HREF;
  if (change.action === "set_class_targets") return "#/ajustes/metas";
  if (change.symbol === null || BOOK_ACTIONS.has(change.action)) return holdingHref(change);
  const page = `#/${assetPath(change.symbol)}`;
  return change.action === "set_ceiling" ? `${page}?secao=referencias-de-preco` : page;
}

/** O rastro do teto escolhido pelo assistente: "Escolhido" + etiqueta + data. */
export function ceilingOrigin(change: AssistantChange): { tag: string; when: string } {
  return { tag: originLabel("mcp", change.client_name), when: dayTime(change.at) };
}

/** Ainda vale: não foi desfeita, nada mudou depois e (carteira e teto) a carteira existe. */
export function isInForce(change: AssistantChange): boolean {
  if (change.undone !== null || change.blocked === "changed_later") return false;
  return WITHOUT_PORTFOLIO.has(change.action) || change.portfolio !== null;
}

/** Dos últimos 7 dias (a mesma janela do aviso do lote de respostas), pelo relógio do aparelho. */
export function isRecent(change: Pick<AssistantChange, "at">, now: Date = new Date()): boolean {
  return now.getTime() - new Date(change.at).getTime() <= 7 * DAY_MS;
}

/**
 * O teto de agora foi escolhido pelo assistente? A mudança de teto mais nova do
 * ativo nessa carteira, se ainda é a que vale (nem desfeita, nem superada).
 */
export function ceilingTrail(changes: readonly AssistantChange[], portfolioId: string | null): AssistantChange | null {
  if (portfolioId === null) return null;
  const newest = changes
    .filter((change) => change.action === "set_ceiling" && change.portfolio?.id === portfolioId)
    .reduce<AssistantChange | null>((best, change) => (best === null || Date.parse(change.at) > Date.parse(best.at) ? change : best), null);
  return newest?.undone === null && newest.blocked === null ? newest : null;
}

/** Uma linha da faixa: a mudança e, depois do Desfazer desta visita, a frase do retorno. */
export type NoticeRow = { change: AssistantChange; result: string | null };

/**
 * As linhas da faixa da Página do ativo: as mudanças recentes em vigor, da mais
 * nova, mais as que a pessoa desfez nesta visita (ficam com a frase do retorno
 * até sair da página, mesmo depois de deixarem de valer).
 */
export function noticeRows(
  changes: readonly AssistantChange[],
  results: Readonly<Record<string, { text: string; change: AssistantChange }>>,
  now: Date = new Date(),
): NoticeRow[] {
  const rows = new Map<string, NoticeRow>();
  for (const change of changes) {
    if (isInForce(change) && isRecent(change, now)) rows.set(change.id, { change, result: null });
  }
  for (const [id, outcome] of Object.entries(results)) rows.set(id, { change: outcome.change, result: outcome.text });
  return [...rows.values()].sort((a, b) => Date.parse(b.change.at) - Date.parse(a.change.at));
}
