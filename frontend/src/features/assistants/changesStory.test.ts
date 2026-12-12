import { describe, expect, it } from "vitest";
import type { AssistantChange, ChangeBlock } from "../../api/assistantsTypes";
import { createMoney } from "../../lib/money";
import { offending } from "../../test/bannedWords";
import { assistantChange } from "../../test/assistantsHandlers";
import {
  addDetail,
  addUndoConfirm,
  addUndoLabel,
  blockedText,
  ceilingOrigin,
  ceilingTrail,
  ceilingWord,
  changeHref,
  changeLine,
  changeSubject,
  NEWER_VERSION_LINE,
  isInForce,
  isRecent,
  noticeRows,
  pageChangeDetail,
  pageChangeText,
  undoContext,
  undoneText,
  undoResultText,
} from "./changesStory";

/*
 * As datas levam o fuso explícito (-03:00): o texto sai sempre no horário de
 * Brasília, rode o teste em UTC (CI) ou em São Paulo.
 */

const money = createMoney(false);
const hidden = createMoney(true);
/** O espaço que o Intl põe depois do símbolo da moeda vira espaço comum, para comparar. */
const plain = (text: string) => text.replaceAll(" ", " ");

const RETIREMENT = { id: "11111111-1111-4111-8111-111111111111", name: "Aposentadoria" };

const added = (overrides: Partial<AssistantChange> = {}) =>
  assistantChange({
    action: "add_asset",
    portfolio: RETIREMENT,
    after: { quantity: "100", average_price: "38.50", ceiling: { method: "bazin", value: null } },
    ...overrides,
  });

const ceiling = (overrides: Partial<AssistantChange> = {}) =>
  assistantChange({
    action: "set_ceiling",
    symbol: "FAKE11",
    asset_class: "br_reits",
    portfolio: RETIREMENT,
    before: { method: "manual", value: 92 },
    after: { method: "fund_yield", value: null },
    ...overrides,
  });

const usFollow = (overrides: Partial<AssistantChange> = {}) => assistantChange({ market: "us", symbol: "XREIT", asset_class: "us_reits", ...overrides });

describe("a frase da mudança em Ajustes", () => {
  it("seguir e deixar de seguir, na B3 e nos EUA", () => {
    expect(changeLine(assistantChange(), money)).toEqual({ text: "Entrou nos seus seguidos.", strong: null });
    expect(changeLine(usFollow(), money).text).toBe("Entrou na sua lista de estudo, como REITs.");
    expect(changeLine(usFollow({ asset_class: null }), money).text).toBe("Entrou na sua lista de estudo.");
    expect(changeLine(assistantChange({ action: "unfollow" }), money).text).toBe("Saiu dos seus seguidos.");
    expect(changeLine(usFollow({ action: "unfollow", symbol: "XETF", asset_class: "intl_stocks" }), money).text).toBe("Saiu da sua lista de estudo.");
  });

  it("a entrada na carteira com a classe e o detalhe; carteira apagada", () => {
    expect(plain(changeLine(added(), money).text)).toBe("Entrou na carteira Aposentadoria (Ações Nacionais): 100 ações · PM R$ 38,50 · teto pelo Bazin.");
    expect(plain(changeLine(added({ portfolio: null }), money).text)).toBe(
      "Entrou numa carteira já apagada (Ações Nacionais): 100 ações · PM R$ 38,50 · teto pelo Bazin.",
    );
  });

  it("o teto, com o depois em negrito; carteira apagada", () => {
    const line = changeLine(ceiling(), money);
    expect(plain(line.text)).toBe("Teto na carteira Aposentadoria: Valor próprio · R$ 92,00 → ");
    expect(line.strong).toBe("Rendimento");
    expect(changeLine(ceiling({ portfolio: null, before: { method: "nav", value: null } }), money)).toEqual({
      text: "Teto numa carteira já apagada: VP → ",
      strong: "Rendimento",
    });
  });
});

describe("o detalhe da entrada na carteira", () => {
  it("quantidade, PM e teto, no singular e no plural, em real e em dólar", () => {
    expect(plain(addDetail(added(), money))).toBe("100 ações · PM R$ 38,50 · teto pelo Bazin");
    expect(plain(addDetail(added({ after: { quantity: "1", average_price: "38.50", ceiling: null } }), money))).toBe("1 ação · PM R$ 38,50 · sem teto");
    expect(addDetail(added({ after: { quantity: "0", average_price: null, ceiling: null } }), money)).toBe("sem quantidade · sem teto");
    expect(addDetail(added({ symbol: "TIJO11", asset_class: "br_reits", after: { quantity: "8", average_price: null, ceiling: null } }), money)).toBe(
      "8 cotas · sem PM · sem teto",
    );
    expect(plain(addDetail(added({ after: { quantity: "5", average_price: "40", ceiling: { method: "manual", value: 92 } } }), money))).toBe(
      "5 ações · PM R$ 40,00 · teto de R$ 92,00",
    );
    expect(plain(addDetail(added({ after: { quantity: "5", average_price: "40", ceiling: { method: "combined", value: null } } }), money))).toBe(
      "5 ações · PM R$ 40,00 · teto pelas duas referências",
    );
    const us = added({ market: "us", symbol: "XMPL", asset_class: "intl_stocks", after: { quantity: "3", average_price: "120", ceiling: { method: "manual", value: 110 } } });
    expect(plain(addDetail(us, money))).toBe("3 ações · PM US$ 120,00 · teto de US$ 110,00");
  });

  it("com o olho fechado, nenhum algarismo do valor, e o plural mesmo com uma unidade", () => {
    const one = added({ after: { quantity: "1", average_price: "38.50", ceiling: { method: "manual", value: 92 } } });
    const text = addDetail(one, hidden);
    expect(text).toBe("•• ações · PM R$ •••• · teto de R$ ••••");
    expect(text).not.toMatch(/\d/);
    const us = added({ market: "us", symbol: "XMPL", asset_class: "intl_stocks", after: { quantity: "3", average_price: "120", ceiling: { method: "manual", value: 110 } } });
    expect(addDetail(us, hidden)).toBe("•• ações · PM US$ •••• · teto de US$ ••••");
    expect(changeLine(ceiling(), hidden).text).toBe("Teto na carteira Aposentadoria: Valor próprio · R$ •••• → ");
  });

  it("o lado da seta do teto: vazio em minúscula, método só pelo nome", () => {
    const cash = money.brl;
    expect(ceilingWord(null, cash)).toBe("sem teto");
    expect(ceilingWord({ method: "none", value: null }, cash)).toBe("sem teto");
    expect(ceilingWord({ method: "bazin", value: 41.2 }, cash)).toBe("Bazin");
    expect(ceilingWord({ method: "combined", value: null }, cash)).toBe("Pelas duas");
    expect(plain(ceilingWord({ method: "manual", value: 92 }, cash))).toBe("Valor próprio · R$ 92,00");
  });
});

describe("a frase da faixa na Página do ativo", () => {
  it("cada ação, com a data no horário de Brasília", () => {
    expect(pageChangeText(assistantChange())).toBe("O assistente passou a seguir FORT3 em 10/12/2026 às 13:32");
    expect(pageChangeText(usFollow())).toBe("O assistente pôs XREIT na sua lista de estudo, como REITs, em 10/12/2026 às 13:32");
    expect(pageChangeText(assistantChange({ action: "unfollow", symbol: "BETA3" }))).toBe("O assistente deixou de seguir BETA3 em 10/12/2026 às 13:32");
    expect(pageChangeText(usFollow({ action: "unfollow", symbol: "XETF" }))).toBe("O assistente tirou XETF da sua lista de estudo em 10/12/2026 às 13:32");
    expect(pageChangeText(added())).toBe("O assistente adicionou FORT3 à carteira Aposentadoria em 10/12/2026 às 13:32");
    expect(pageChangeText(added({ portfolio: null }))).toBe("O assistente adicionou FORT3 a uma carteira já apagada em 10/12/2026 às 13:32");
  });

  it("o teto: escolheu quando não havia, mudou quando havia", () => {
    expect(pageChangeText(ceiling({ before: null }))).toBe("O assistente escolheu o teto de FAKE11 na carteira Aposentadoria em 10/12/2026 às 13:32");
    expect(pageChangeText(ceiling({ before: { method: "none", value: null } }))).toContain("escolheu o teto");
    expect(pageChangeText(ceiling())).toBe("O assistente mudou o teto de FAKE11 na carteira Aposentadoria em 10/12/2026 às 13:32");
    expect(pageChangeDetail(ceiling({ before: null }), money)).toEqual({ text: "sem teto → ", strong: "Rendimento" });
    expect(pageChangeDetail(assistantChange(), money)).toBeNull();
  });

  it("nenhuma palavra que soe como recomendação", () => {
    const changes = [assistantChange(), usFollow(), added(), ceiling(), assistantChange({ action: "unfollow" })];
    const texts = changes.flatMap((c) => [pageChangeText(c), changeLine(c, money).text, undoResultText({ undone: true, reason: null, change: c }, money)]);
    expect(offending(texts)).toEqual([]);
  });
});

describe("o bloqueio, o retorno e o estado desfeito", () => {
  const blocked = (change: AssistantChange, reason: ChangeBlock) => blockedText({ ...change, can_undo: false, blocked: reason });

  it("cada motivo com o link que resolve", () => {
    expect(blocked(added({ symbol: "TIJO11" }), "has_records")).toEqual({
      text: "Não dá para desfazer: TIJO11 já tem lançamento na carteira Aposentadoria depois de entrar. Para tirar, use Remover da carteira na folha do ativo.",
      link: { label: "Abrir na Carteira", href: "#/carteira?ativo=TIJO11" },
    });
    expect(blocked(added(), "changed_later")?.text).toBe("Não dá para desfazer: FORT3 já saiu da carteira Aposentadoria depois.");
    expect(blocked(assistantChange(), "changed_later")?.text).toBe("Não dá para desfazer: FORT3 já saiu dos seguidos depois.");
    expect(blocked(usFollow(), "changed_later")?.text).toBe("Não dá para desfazer: XREIT já saiu da lista de estudo depois.");
    expect(blocked(assistantChange({ action: "unfollow" }), "changed_later")?.text).toBe("Não dá para desfazer: FORT3 já voltou para os seguidos depois.");
    expect(blocked(usFollow({ action: "unfollow" }), "changed_later")?.text).toBe("Não dá para desfazer: XREIT já voltou para a lista de estudo depois.");
    expect(blocked(assistantChange({ action: "unfollow", symbol: "DELT3" }), "limit")).toEqual({
      text: "Não dá para desfazer: os seus seguidos estão no limite. Deixe de seguir algum em Mercado › Seguidos para abrir uma vaga.",
      link: { label: "Abrir Seguidos", href: "#/mercado/seguidos" },
    });
    expect(blocked(usFollow({ action: "unfollow" }), "limit")?.text).toBe(
      "Não dá para desfazer: a lista de estudo está cheia. Tire um papel em Mercado › Seguidos para abrir uma vaga.",
    );
    expect(blocked(ceiling(), "changed_later")?.text).toBe("Não dá para desfazer: o teto já mudou depois, e o de agora fica.");
  });

  it("sem motivo: a carteira apagada ou o genérico; aberta ou desfeita, nada", () => {
    expect(blockedText({ ...added({ portfolio: null }), can_undo: false })?.text).toBe("Não dá para desfazer: a carteira foi apagada.");
    expect(blockedText({ ...assistantChange(), can_undo: false })?.text).toBe("Não dá para desfazer: o que ela mudou já está diferente agora.");
    expect(blockedText(assistantChange())).toBeNull();
    expect(blockedText(assistantChange({ can_undo: false, undone: { at: "2026-12-10T14:00:00-03:00", origin: "app" } }))).toBeNull();
  });

  it("quem desfez e quando", () => {
    expect(undoneText({ at: "2026-12-08T15:02:00-03:00", origin: "app" })).toBe("desfeita por você em 08/12 às 15:02");
    expect(undoneText({ at: "2026-12-07T14:40:00-03:00", origin: "mcp" })).toBe("desfeita pelo assistente em 07/12 às 14:40");
  });

  it("o retorno de cada desfazer que deu certo", () => {
    const ok = (change: AssistantChange) => plain(undoResultText({ undone: true, reason: null, change }, money));
    expect(ok(assistantChange({ symbol: "HOLD4" }))).toBe("Desfeito: HOLD4 saiu dos seus seguidos.");
    expect(ok(usFollow())).toBe("Desfeito: XREIT saiu da sua lista de estudo.");
    expect(ok(assistantChange({ action: "unfollow", symbol: "BETA3" }))).toBe("Desfeito: BETA3 voltou para os seus seguidos.");
    expect(ok(usFollow({ action: "unfollow", symbol: "XETF" }))).toBe("Desfeito: XETF voltou para a sua lista de estudo.");
    expect(ok(added())).toBe("Desfeito: FORT3 saiu da carteira Aposentadoria.");
    expect(ok(ceiling({ before: null }))).toBe("Desfeito: FAKE11 ficou sem teto na carteira Aposentadoria.");
    expect(ok(ceiling())).toBe("Desfeito: o teto de FAKE11 na carteira Aposentadoria voltou para o seu valor, R$ 92,00.");
    expect(ok(ceiling({ before: { method: "bazin", value: null } }))).toBe("Desfeito: o teto de FAKE11 na carteira Aposentadoria voltou a ser pelo Bazin.");
    expect(undoResultText({ undone: true, reason: null, change: ceiling() }, hidden)).toBe(
      "Desfeito: o teto de FAKE11 na carteira Aposentadoria voltou para o seu valor, R$ ••••.",
    );
  });

  it("o retorno de quando não deu", () => {
    const undone = { at: "2026-12-10T15:02:00-03:00", origin: "mcp" as const };
    expect(undoResultText({ undone: false, reason: "already_undone", change: assistantChange({ undone }) }, money)).toBe(
      "Já estava desfeita, pelo assistente em 10/12 às 15:02.",
    );
    expect(undoResultText({ undone: false, reason: "already_undone", change: assistantChange({ undone: { ...undone, origin: "app" } }) }, money)).toBe(
      "Já estava desfeita, por você em 10/12 às 15:02.",
    );
    expect(undoResultText({ undone: false, reason: "has_records", change: added() }, money)).toMatch(/^Não deu para desfazer: FORT3 já tem lançamento/);
    expect(undoResultText({ undone: false, reason: "limit", change: assistantChange({ action: "unfollow" }) }, money)).toMatch(
      /^Não deu para desfazer: os seus seguidos estão no limite/,
    );
  });

  it("a confirmação da entrada na carteira e o contexto do botão", () => {
    expect(addUndoLabel(added())).toBe("Desfazer a entrada de FORT3 na carteira Aposentadoria");
    expect(addUndoConfirm(added())).toBe("Desfazer remove FORT3 da carteira Aposentadoria, com a quantidade e o preço médio que o assistente pôs.");
    expect(addUndoConfirm(added({ after: { quantity: "0", average_price: null, ceiling: null } }))).toBe("Desfazer remove FORT3 da carteira Aposentadoria.");
    expect(undoContext(assistantChange())).toBe(" a mudança de FORT3 de 10/12 às 13:32");
  });

  it("o link do ativo; no teto, direto às referências de preço", () => {
    expect(changeHref(assistantChange())).toBe("#/mercado/ativo/FORT3");
    expect(changeHref(ceiling())).toBe("#/mercado/ativo/FAKE11?secao=referencias-de-preco");
  });
});

describe("a mudança de uma versão mais nova do Prumo", () => {
  /** Como `readChange` a deixa: ação desconhecida, sem antes nem depois, e sem Desfazer. */
  const newer = (overrides: Partial<AssistantChange> = {}) =>
    assistantChange({ action: "unknown", can_undo: false, blocked: "newer_version", ...overrides });
  const noAsset = newer({ market: null, symbol: null });

  it("a linha diz só que veio de uma versão mais nova, com ou sem ativo", () => {
    expect(changeLine(newer(), money)).toEqual({ text: NEWER_VERSION_LINE, strong: null });
    expect(changeLine(noAsset, hidden).text).toBe("Mudança feita por uma versão mais nova do Prumo.");
    expect(pageChangeText(newer())).toBe("O assistente fez uma mudança em FORT3 em 10/12/2026 às 13:32, por uma versão mais nova do Prumo");
    expect(pageChangeDetail(newer(), money)).toBeNull();
  });

  it("o assunto: o ativo, a carteira ou Sem ativo; o link só com ativo", () => {
    expect(changeSubject(newer())).toBe("FORT3");
    expect(changeSubject(newer({ symbol: null, portfolio: RETIREMENT }))).toBe("Aposentadoria");
    expect(changeSubject(noAsset)).toBe("Sem ativo");
    expect(changeHref(noAsset)).toBeNull();
    expect(changeHref(newer())).toBe("#/mercado/ativo/FORT3");
    expect(undoContext(noAsset)).toBe(" a mudança de Sem ativo de 10/12 às 13:32");
  });

  it("sem Desfazer, com o motivo claro; desfazer pelo servidor recusa com o mesmo motivo", () => {
    const reason = "Não dá para desfazer: ela foi feita por uma versão mais nova do Prumo e só se desfaz nela.";
    expect(blockedText(newer())).toEqual({ text: reason, link: null });
    expect(blockedText(newer({ blocked: null }))?.text).toBe(reason);
    expect(blockedText(noAsset)?.text).toBe(reason);
    expect(undoResultText({ undone: false, reason: "newer_version", change: noAsset }, money)).toBe(
      "Não deu para desfazer: ela foi feita por uma versão mais nova do Prumo e só se desfaz nela.",
    );
    // Uma ação conhecida que o servidor recusa pelo mesmo motivo diz o mesmo.
    expect(undoResultText({ undone: false, reason: "newer_version", change: assistantChange() }, money)).toBe(
      "Não deu para desfazer: ela foi feita por uma versão mais nova do Prumo e só se desfaz nela.",
    );
  });

  it("vale na faixa enquanto não for desfeita, e nenhuma palavra soa como recomendação", () => {
    expect(isInForce(newer())).toBe(true);
    expect(isInForce(noAsset)).toBe(true);
    const texts = [newer(), noAsset].flatMap((c) => [pageChangeText(c), changeLine(c, money).text, blockedText(c)?.text ?? ""]);
    expect(offending(texts)).toEqual([]);
  });
});

describe("o que ainda vale, o recente e o rastro do teto", () => {
  it("desfeita, superada e carteira apagada ficam fora", () => {
    expect(isInForce(assistantChange())).toBe(true);
    expect(isInForce(assistantChange({ undone: { at: "2026-12-10T14:00:00-03:00", origin: "app" } }))).toBe(false);
    expect(isInForce(ceiling({ can_undo: false, blocked: "changed_later" }))).toBe(false);
    expect(isInForce(added({ portfolio: null }))).toBe(false);
    expect(isInForce(added({ can_undo: false, blocked: "has_records" }))).toBe(true);
    expect(isInForce(assistantChange({ action: "unfollow", can_undo: false, blocked: "limit" }))).toBe(true);
  });

  it("7 dias exatos ainda contam; um minuto a mais, não", () => {
    const now = new Date("2026-12-17T13:32:00-03:00");
    expect(isRecent({ at: "2026-12-10T13:32:00-03:00" }, now)).toBe(true);
    expect(isRecent({ at: "2026-12-10T13:31:00-03:00" }, now)).toBe(false);
  });

  it("o rastro: a mudança de teto mais nova da carteira, só se ainda vale", () => {
    const newer = ceiling({ id: "n", at: "2026-12-10T11:32:00-03:00" });
    const older = ceiling({ id: "o", at: "2026-12-04T14:32:00-03:00", before: { method: "nav", value: null }, after: { method: "manual", value: 92 }, can_undo: false, blocked: "changed_later" });
    expect(ceilingTrail([older, newer], RETIREMENT.id)?.id).toBe("n");
    expect(ceilingTrail([older, newer], null)).toBeNull();
    expect(ceilingTrail([older, newer], "22222222-2222-4222-8222-222222222222")).toBeNull();
    expect(ceilingTrail([older, { ...newer, can_undo: false, blocked: "changed_later" }], RETIREMENT.id)).toBeNull();
    expect(ceilingTrail([{ ...newer, undone: { at: "2026-12-10T12:00:00-03:00", origin: "app" } }], RETIREMENT.id)).toBeNull();
    // O teto que veio junto com o ativo não conta.
    expect(ceilingTrail([added()], RETIREMENT.id)).toBeNull();
    expect(ceilingOrigin(newer)).toEqual({ tag: "via MCP · Claude", when: "10/12/2026 11:32" });
  });

  it("as linhas da faixa: recentes em vigor da mais nova, mais as desfeitas nesta visita", () => {
    const now = new Date("2026-12-10T15:00:00-03:00");
    const follow = assistantChange({ id: "f", at: "2026-12-10T13:20:00-03:00" });
    const add = added({ id: "a", at: "2026-12-10T13:32:00-03:00" });
    const old = assistantChange({ id: "x", at: "2026-12-01T10:00:00-03:00" });
    const gone = assistantChange({ id: "g", at: "2026-12-10T10:00:00-03:00", undone: { at: "2026-12-10T10:30:00-03:00", origin: "mcp" } });
    expect(noticeRows([follow, add, old, gone], {}, now).map((row) => row.change.id)).toEqual(["a", "f"]);
    const undoneFollow = { ...follow, undone: { at: "2026-12-10T14:59:00-03:00", origin: "app" as const }, can_undo: false };
    const rows = noticeRows([undoneFollow, add], { f: { text: "Desfeito: FORT3 saiu dos seus seguidos.", change: undoneFollow } }, now);
    expect(rows.map((row) => [row.change.id, row.result])).toEqual([
      ["a", null],
      ["f", "Desfeito: FORT3 saiu dos seus seguidos."],
    ]);
  });
});

describe("as mudanças de carteira, de metas e do livro", () => {
  const RESERVE = { id: "33333333-3333-4333-8333-333333333333", name: "Reserva" };
  const book = { id: "44444444-4444-4444-8444-444444444444", kind: "buy" as const, trade_date: "2026-12-01", quantity: "10", unit_price: "20", fees: "0", currency: "BRL", fx_rate: null, name: "Fort Ficticia" };
  const at = (action: AssistantChange["action"], overrides: Partial<AssistantChange> = {}) =>
    assistantChange({ action, portfolio: RETIREMENT, ...overrides });
  const portfolio = (action: AssistantChange["action"], overrides: Partial<AssistantChange> = {}) =>
    at(action, { market: null, symbol: null, asset_class: null, ...overrides });

  it("a carteira criada e editada: a carteira no cabeçalho, o que mudou na frase", () => {
    const created = portfolio("create_portfolio", { portfolio: RESERVE, after: { name: "Reserva", taxpayer_id: null } });
    expect(changeSubject(created)).toBe("Reserva");
    expect(changeLine(created, money)).toEqual({ text: "Carteira criada, sem titular no IR.", strong: null });
    expect(changeHref(created)).toBe("#/carteira/gerenciar");
    // Desfeita, a carteira some; o nome vem do que o assistente criou.
    expect(changeSubject({ ...created, portfolio: null })).toBe("Reserva");
    const edited = portfolio("update_portfolio", { portfolio: RESERVE, before: { name: "Caixa", archived: false }, after: { name: "Reserva", archived: true } });
    expect(changeLine(edited, money).text).toBe("Carteira editada: nome Caixa → Reserva; arquivada.");
    expect(undoResultText({ undone: true, reason: null, change: edited }, money)).toBe("Desfeito: a carteira Reserva voltou a como estava.");
    expect(blockedText({ ...edited, can_undo: false, blocked: "changed_later" })?.text).toBe("Não dá para desfazer: a carteira já mudou depois, e o de agora fica.");
    const records = blockedText({ ...created, can_undo: false, blocked: "has_records" });
    expect(records?.text).toContain("já tem registros");
    expect(records?.link).toEqual({ label: "Abrir Gerenciar carteiras", href: "#/carteira/gerenciar" });
  });

  it("as metas por classe: o antes → depois, em percentual", () => {
    const targets = portfolio("set_class_targets", { before: { br_stocks: 100, fixed_income: 0 }, after: { br_stocks: 60, fixed_income: 40 } });
    const line = changeLine(targets, money);
    expect(line.text).toBe("Metas por classe na carteira Aposentadoria: Ações Nacionais 100% → ");
    expect(line.strong).toBe("Ações Nacionais 60% · Renda Fixa 40%");
    expect(changeHref(targets)).toBe("#/ajustes/metas");
    expect(changeLine({ ...targets, after: {} }, money).strong).toBe("sem metas");
  });

  it("os lançamentos: o tipo, a quantidade, o preço e o dia, com o olho fechado escondendo os números", () => {
    const added = at("add_transaction", { after: book });
    expect(plain(changeLine(added, money).text)).toBe("Lançamento na carteira Aposentadoria: Compra · 10 ações a R$ 20,00 · 01/12/2026.");
    expect(changeLine(added, hidden).text).toBe("Lançamento na carteira Aposentadoria: Compra · •• ações a R$ •••• · 01/12/2026.");
    expect(changeHref(added)).toBe("#/carteira?ativo=FORT3");
    const edited = at("update_transaction", { before: book, after: { ...book, quantity: "12" } });
    const line = changeLine(edited, money);
    expect(plain(line.text)).toBe("Lançamento editado na carteira Aposentadoria: Compra · 10 ações a R$ 20,00 · 01/12/2026 → ");
    expect(plain(line.strong ?? "")).toBe("Compra · 12 ações a R$ 20,00 · 01/12/2026");
    const deleted = at("delete_transaction", { before: { ...book, kind: "split", unit_price: null, quantity: "2" } });
    expect(changeLine(deleted, money).text).toBe("Lançamento apagado na carteira Aposentadoria: Desdobramento · 2 ações · 01/12/2026.");
    expect(pageChangeText(deleted)).toBe("O assistente apagou um lançamento de FORT3 na carteira Aposentadoria em 10/12/2026 às 13:32");
    expect(pageChangeDetail(deleted, money)?.text).toBe("Desdobramento · 2 ações · 01/12/2026");
    expect(undoResultText({ undone: true, reason: null, change: deleted }, money)).toBe("Desfeito: o lançamento de FORT3 voltou para a carteira Aposentadoria.");
    expect(blockedText({ ...edited, can_undo: false, blocked: "has_records" })?.text).toContain("um lançamento posterior de FORT3 depende deste");
    // Renda fixa sem código: o nome do lançamento é o assunto.
    expect(changeSubject(at("add_transaction", { symbol: null, market: "manual", asset_class: "fixed_income", after: { ...book, name: "CDB Ficticio" } }))).toBe("CDB Ficticio");
  });

  it("o aporte registrado e a transferência", () => {
    const contribution = portfolio("register_contribution", {
      after: { contribution_id: "c", amount: "500", cash_used: "100", items: [{ symbol: "FORT3", name: "Fort", quantity: "5", unit_price: "100", value: "500" }] },
    });
    expect(changeSubject(contribution)).toBe("Aporte");
    expect(plain(changeLine(contribution, money).text)).toBe("Aporte registrado na carteira Aposentadoria: R$ 500,00 · 1 compra · R$ 100,00 do caixa.");
    expect(changeHref(contribution)).toBe("#/carteira");
    expect(undoResultText({ undone: true, reason: null, change: contribution }, money)).toBe("Desfeito: o aporte e as compras saíram da carteira Aposentadoria.");
    const transfer = at("transfer_position", {
      after: { transfer_id: "t", to_portfolio_id: RESERVE.id, to_portfolio: "Reserva", trade_date: "2026-12-10", quantity: "2", created_asset: true },
    });
    expect(changeLine(transfer, money).text).toBe("Transferido da carteira Aposentadoria para a carteira Reserva: 2 ações.");
    expect(pageChangeText(transfer)).toBe("O assistente transferiu FORT3 da carteira Aposentadoria para a carteira Reserva em 10/12/2026 às 13:32");
    expect(isInForce(transfer)).toBe(true);
    expect(isInForce({ ...transfer, portfolio: null })).toBe(false);
  });

  it("a importação da B3: o que ela gravou em contagens, o porquê de não desfazer e o retorno", () => {
    const after = {
      portfolios: 1,
      assets_created: 1,
      assets_updated: 1,
      transactions: 2,
      adopted: 1,
      replaced_entries: 1,
      income: 0,
      income_replaced: 1,
      linked_institutions: 1,
      created_symbols: ["BOVA11"],
    };
    const imported = portfolio("b3_import", { market: "b3", after });
    expect(changeSubject(imported)).toBe("Importação da B3");
    expect(changeLine(imported, money).text).toBe(
      "Extrato da B3 importado na carteira Aposentadoria: 2 lançamentos novos · 1 lançamento reconhecido · 1 saldo inicial ou ajuste trocado · 1 provento atualizado · 1 ativo criado (BOVA11) · 1 corretora ligada.",
    );
    // São contagens de registros, não valores: o olho fechado não as esconde.
    expect(changeLine(imported, hidden).text).toBe(changeLine(imported, money).text);
    expect(changeHref(imported)).toBe("#/carteira");
    expect(pageChangeText(imported)).toBe("O assistente importou o extrato da B3 na carteira Aposentadoria em 10/12/2026 às 13:32");
    expect(pageChangeDetail(imported, money)?.text).toContain("2 lançamentos novos");
    expect(undoContext(imported)).toBe(" a importação da B3 de 10/12 às 13:32");
    // Em mais de uma carteira (corretoras ligadas a carteiras diferentes), e com mais ativos criados que a lista.
    const spread = portfolio("b3_import", { after: { ...after, portfolios: 2, assets_created: 4, created_symbols: ["BOVA11", "HASH11"], adopted: 0 } });
    expect(changeLine(spread, money).text).toBe(
      "Extrato da B3 importado em 2 carteiras: 2 lançamentos novos · 1 saldo inicial ou ajuste trocado · 1 provento atualizado · 4 ativos criados (BOVA11, HASH11 e 2 outros) · 1 corretora ligada.",
    );
    expect(undoResultText({ undone: true, reason: null, change: imported }, money)).toBe(
      "Desfeito: a importação da B3 na carteira Aposentadoria saiu, com os ativos, lançamentos e proventos que ela gravou; o que ela trocou voltou ao que era.",
    );
    const later = blockedText({ ...imported, can_undo: false, blocked: "changed_later" });
    expect(later?.text).toBe("Não dá para desfazer: algo que a importação gravou mudou depois (um lançamento, um provento ou um ativo criado), e o de agora fica.");
    expect(isInForce({ ...imported, blocked: "changed_later" })).toBe(false);
    const records = blockedText({ ...imported, can_undo: false, blocked: "has_records" });
    expect(records?.text).toContain("depende do que a importação gravou");
    expect(records?.link).toEqual({ label: "Abrir na Carteira", href: "#/carteira" });
    expect(changeLine(portfolio("b3_import", { after: null }), money).text).toBe("Extrato da B3 importado na carteira Aposentadoria: sem detalhe.");
  });

  it("cada ação na faixa da Página do ativo: a frase com o quando e o detalhe embaixo", () => {
    const when = "em 10/12/2026 às 13:32";
    const contribution = { contribution_id: "c", amount: "300", cash_used: "0", items: [{ symbol: "FORT3", name: "Fort", quantity: "3", unit_price: "100", value: "300" }] };
    const transfer = { transfer_id: "t", to_portfolio_id: RESERVE.id, to_portfolio: "Reserva", trade_date: "2026-12-10", quantity: "2", created_asset: false };
    const cases: Array<[AssistantChange, string, string | null]> = [
      [portfolio("create_portfolio", { portfolio: RESERVE, after: { name: "Reserva", taxpayer_id: null } }), `O assistente criou a carteira Reserva ${when}`, null],
      [portfolio("update_portfolio", { portfolio: RESERVE, after: { position: 2 } }), `O assistente editou a carteira Reserva ${when}`, null],
      [portfolio("set_class_targets", { after: { br_stocks: 100 } }), `O assistente mudou as metas por classe na carteira Aposentadoria ${when}`, null],
      [at("add_transaction", { after: book }), `O assistente lançou em FORT3 na carteira Aposentadoria ${when}`, "Compra · 10 ações a R$ 20,00 · 01/12/2026"],
      [at("update_transaction", { before: book, after: { ...book, unit_price: "21" } }), `O assistente editou um lançamento de FORT3 na carteira Aposentadoria ${when}`, "Compra · 10 ações a R$ 20,00 · 01/12/2026 → "],
      [at("register_contribution", { after: contribution }), `O assistente registrou um aporte com FORT3 na carteira Aposentadoria ${when}`, "R$ 300,00 · 1 compra"],
      [at("transfer_position", { after: transfer }), `O assistente transferiu FORT3 da carteira Aposentadoria para a carteira Reserva ${when}`, "2 ações"],
    ];
    for (const [change, text, detail] of cases) {
      expect(pageChangeText(change)).toBe(text);
      const shown = pageChangeDetail(change, money);
      expect(shown ? plain(shown.text) : null).toBe(detail);
    }
    // A edição de um lançamento: o antes → o depois, com o depois em negrito.
    expect(plain(pageChangeDetail(at("update_transaction", { before: book, after: { ...book, unit_price: "21" } }), money)?.strong ?? "")).toBe("Compra · 10 ações a R$ 21,00 · 01/12/2026");
    // O aporte sem o detalhe gravado não inventa um; a transferência sem destino diz "outra carteira".
    expect(pageChangeDetail(at("register_contribution", { after: null }), money)).toBeNull();
    expect(pageChangeText(at("transfer_position", { after: null }))).toBe(`O assistente transferiu FORT3 da carteira Aposentadoria para outra carteira ${when}`);
    expect(pageChangeDetail(at("transfer_position", { after: transfer }), hidden)?.text).toBe("•• ações");
  });

  it("o lançamento em dólar e em outra moeda: o preço na moeda dele, escondido com o olho fechado", () => {
    const usd = at("add_transaction", { market: "us", symbol: "XREIT", asset_class: "us_reits", after: { ...book, currency: "USD", unit_price: "1012.5", quantity: "1" } });
    expect(plain(changeLine(usd, money).text)).toBe("Lançamento na carteira Aposentadoria: Compra · 1 cota a US$ 1.012,50 · 01/12/2026.");
    expect(changeLine(usd, hidden).text).toBe("Lançamento na carteira Aposentadoria: Compra · •• cotas a US$ •••• · 01/12/2026.");
    const eur = at("add_transaction", { market: "manual", symbol: "EUFUND", asset_class: "intl_stocks", after: { ...book, currency: "EUR", unit_price: "1250.5", quantity: "4" } });
    expect(changeLine(eur, money).text).toBe("Lançamento na carteira Aposentadoria: Compra · 4 ações a EUR 1.250,50 · 01/12/2026.");
    expect(changeLine(eur, hidden).text).toBe("Lançamento na carteira Aposentadoria: Compra · •• ações a EUR •••• · 01/12/2026.");
  });

  it("o porquê de não desfazer e o retorno do desfazer, de cada ação", () => {
    const later = (change: AssistantChange) => blockedText({ ...change, can_undo: false, blocked: "changed_later" })?.text;
    const undone = (change: AssistantChange) => undoResultText({ undone: true, reason: null, change }, money);
    const created = portfolio("create_portfolio", { portfolio: RESERVE, after: { name: "Reserva", taxpayer_id: null } });
    expect(later(created)).toBe("Não dá para desfazer: a carteira Reserva mudou depois (nome, titular ou arquivada), e fica.");
    expect(undone(created)).toBe("Desfeito: a carteira Reserva saiu.");
    const targets = portfolio("set_class_targets", { after: { br_stocks: 100 } });
    expect(later(targets)).toBe("Não dá para desfazer: as metas por classe já mudaram depois, e as de agora ficam.");
    expect(undone(targets)).toBe("Desfeito: as metas por classe na carteira Aposentadoria voltaram às de antes.");
    const added = at("add_transaction", { after: book });
    expect(later(added)).toBe("Não dá para desfazer: o lançamento de FORT3 já mudou depois, e o de agora fica.");
    expect(undone(added)).toBe("Desfeito: o lançamento de FORT3 saiu da carteira Aposentadoria.");
    const edited = at("update_transaction", { before: book, after: book });
    expect(later(edited)).toBe("Não dá para desfazer: o lançamento de FORT3 já mudou depois, e o de agora fica.");
    expect(undone(edited)).toBe("Desfeito: o lançamento de FORT3 voltou a como estava.");
    const deleted = at("delete_transaction", { before: book });
    expect(later(deleted)).toBe("Não dá para desfazer: o livro de FORT3 mudou depois, e o lançamento não volta sem passar por cima.");
    // A carteira do lançamento apagado já não existe: o lançamento volta para "uma carteira já apagada".
    expect(undone({ ...deleted, portfolio: null })).toBe("Desfeito: o lançamento de FORT3 voltou para uma carteira já apagada.");
    const contribution = portfolio("register_contribution", { after: null });
    expect(later(contribution)).toBe("Não dá para desfazer: as compras do aporte já mudaram depois, e as de agora ficam.");
    const transfer = at("transfer_position", { after: null });
    expect(later(transfer)).toBe("Não dá para desfazer: a transferência de FORT3 já mudou depois, e a de agora fica.");
    expect(undone(transfer)).toBe("Desfeito: a transferência de FORT3 saiu, e as cotas voltaram para a carteira Aposentadoria.");
    expect(offending([later(created), undone(created), later(deleted), undone(transfer)].filter((t): t is string => t !== undefined))).toEqual([]);
  });

  it("nenhuma frase nova usa palavra proibida", () => {
    const all = [
      changeLine(portfolio("create_portfolio", { after: { name: "Reserva", taxpayer_id: "x" } }), money).text,
      changeLine(at("add_transaction", { after: book }), money).text,
      undoResultText({ undone: false, reason: "changed_later", change: at("delete_transaction", { before: book, can_undo: false, blocked: "changed_later" }) }, money),
      undoResultText({ undone: false, reason: "changed_later", change: portfolio("b3_import", { can_undo: false, blocked: "changed_later" }) }, money),
    ];
    expect(offending(all)).toEqual([]);
  });
});
