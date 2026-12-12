import type { AssistantChange, ChangeAdded, ChangeBlock, ChangeCeiling, UndoChangeResult } from "../../api/assistantsTypes";
import type { AssetClass } from "../../api/types";
import { CLASS_META, nounOf } from "../../lib/assetClasses";
import { METHOD_LABEL, methodPhrase } from "../../lib/ceilingText";
import { formatUSD, plural } from "../../lib/format";
import { MASK_QUANTITY, type Money } from "../../lib/money";
import { assetPath } from "../market/marketText";
import { dayAtTime, dayTime, originLabel, shortDayAtTime } from "../answers/answersStory";

/*
 * O texto das mudanças que um assistente fez fora do questionário (seguir,
 * deixar de seguir, adicionar à carteira, escolher teto), em Ajustes ›
 * Assistentes de IA › Mudanças e na faixa da Página do ativo. Funções puras,
 * testadas. O símbolo da mudança é o sujeito da frase; o valor do dinheiro
 * passa sempre pelo olho (`Money`), e o nome do método fica à vista. A ação
 * de uma versão mais nova do Prumo (`unknown`) aparece com texto genérico e
 * sem Desfazer.
 */

/** A frase de uma ação que esta versão não conhece. */
export const NEWER_VERSION_LINE = "Mudança feita por uma versão mais nova do Prumo.";

const DAY_MS = 24 * 3600 * 1000;
const MASK_USD = "US$ ••••";

/** Uma frase com a parte final em negrito ("Valor próprio · R$ 92,00 → **Rendimento**"). */
export type Phrase = { text: string; strong: string | null };

/** Um motivo de bloqueio, com o link que resolve quando há. */
export type BlockedText = { text: string; link: { label: string; href: string } | null };

type Cash = (value: number) => string;

/** O dinheiro na moeda da praça: dólar nos EUA, real no resto (com a máscara do olho fechado). */
function cashOf(market: AssistantChange["market"], money: Money): Cash {
  if (market !== "us") return money.brl;
  return money.hidden ? () => MASK_USD : formatUSD;
}

/** O assunto da mudança no cabeçalho e nas frases: o ativo; sem ele (ação de versão mais nova), a carteira ou "Sem ativo". */
export function changeSubject(change: AssistantChange): string {
  return change.symbol ?? change.portfolio?.name ?? "Sem ativo";
}

function isClass(value: string | null): value is AssetClass {
  return value !== null && value in CLASS_META;
}

/** "Ações Nacionais", "REITs"; classe que a tela não conhece, `null`. */
export function classLabel(assetClass: string | null): string | null {
  return isClass(assetClass) ? CLASS_META[assetClass].label : null;
}

function isAdded(after: AssistantChange["after"]): after is ChangeAdded {
  return after !== null && "quantity" in after;
}

function ceilingAfter(change: AssistantChange): ChangeCeiling | null {
  const after = change.after;
  return after !== null && !isAdded(after) ? after : null;
}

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
  const added = isAdded(change.after) ? change.after : { quantity: "0", average_price: null, ceiling: null };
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
  return { text: `${ceilingWord(change.before, cash)} → `, strong: ceilingWord(ceilingAfter(change), cash) };
}

/** A frase da linha em Ajustes › Mudanças, com o ativo do cabeçalho como sujeito ("Entrou nos seus seguidos."). */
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
  }
}

/** O teto de antes era "sem teto": o assistente escolheu (não mudou). */
function choseFirst(change: AssistantChange): boolean {
  return change.before === null || change.before.method === "none";
}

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
  }
}

/** O detalhe embaixo da frase da faixa: a entrada na carteira ou o antes → depois do teto. */
export function pageChangeDetail(change: AssistantChange, money: Money): Phrase | null {
  if (change.action === "add_asset") return { text: addDetail(change, money), strong: null };
  if (change.action === "set_ceiling") return ceilingArrow(change, money);
  return null;
}

const FOLLOWS_HREF = "#/mercado/seguidos";

/** O núcleo do porquê de não dar para desfazer, pelo motivo (o mesmo na linha e no retorno). */
function blockedCore(change: AssistantChange, reason: ChangeBlock | null): BlockedText {
  if (reason === "newer_version" || change.action === "unknown") {
    return { text: "ela foi feita por uma versão mais nova do Prumo e só se desfaz nela.", link: null };
  }
  const s = changeSubject(change);
  const list = us(change) ? "a lista de estudo" : "os seguidos";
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
  const gone = change.portfolio === null && (change.action === "add_asset" || change.action === "set_ceiling");
  return { text: gone ? "a carteira foi apagada." : "o que ela mudou já está diferente agora.", link: null };
}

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
  }
}

/** O teto que voltou: sem teto, o valor da pessoa ou um método. */
function ceilingRestored(change: AssistantChange, money: Money): string {
  const s = changeSubject(change);
  const where = inPortfolio(change);
  const before = change.before;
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
  const s = changeSubject(change);
  const quantity = isAdded(change.after) ? quantityOf(change.after) : 0;
  if (quantity === 0) return `Desfazer remove ${s} ${from}.`;
  return `Desfazer remove ${s} ${from}, com a quantidade e o preço médio que o assistente pôs.`;
}

/** O complemento do "Desfazer" para o leitor de tela: " a mudança de FORT3 de 10/12 às 13:32". */
export function undoContext(change: AssistantChange): string {
  return ` a mudança de ${changeSubject(change)} de ${shortDayAtTime(change.at)}`;
}

/** O link do ativo: a página; no teto, direto às referências de preço. Sem ativo (ação de versão mais nova), nenhum. */
export function changeHref(change: AssistantChange): string | null {
  if (change.symbol === null) return null;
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
  const needsPortfolio = change.action === "add_asset" || change.action === "set_ceiling";
  return !needsPortfolio || change.portfolio !== null;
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
