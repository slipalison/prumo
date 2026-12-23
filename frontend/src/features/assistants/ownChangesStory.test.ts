import { describe, expect, it } from "vitest";
import type { AssistantChange, ChangeAction, ChangeSeal } from "../../api/assistantsTypes";
import { KNOWN_CHANGE_ACTIONS } from "../../api/assistantsTypes";
import { createMoney } from "../../lib/money";
import { offending } from "../../test/bannedWords";
import { assistantChange } from "../../test/assistantsHandlers";
import { blockedText, changeHref, changeLine, changeSubject, isInForce, pageChangeText, undoContext, undoResultText } from "./changesStory";
import { incomeDetail, OWN_HREF } from "./ownChangesStory";

/*
 * As mudanças da migração 0089 (objetivos, proventos lançados à mão, IR,
 * titulares, ajustes, filtros guardados e perguntas): o assunto, a frase, o
 * link, o "mudou depois", o que trava e o retorno do Desfazer. Dados fictícios.
 */

const money = createMoney(false);
const hidden = createMoney(true);
/** O espaço que o Intl põe depois do símbolo da moeda vira espaço comum, para comparar. */
const plain = (text: string) => text.replaceAll("\u00a0", " ");

const RENDA = { id: "22222222-2222-4222-8222-222222222222", name: "Renda" };

/** Uma mudança sem ativo nem carteira (o assistente mexeu em algo da pessoa). */
const own = (action: ChangeAction, overrides: Partial<AssistantChange> = {}) =>
  assistantChange({ action, market: null, symbol: null, asset_class: null, ...overrides });

const income = {
  symbol: "FAKE11",
  name: "Fundo Fictício",
  kind: "reit_income",
  ex_date: "2026-03-02",
  pay_date: "2026-03-15",
  gross: "12.34",
  withholding: "0",
  net: "12.34",
} as const;

/** Um exemplo de cada ação nova, com o antes e o depois que o servidor grava. */
const SAMPLES: Record<string, AssistantChange> = {
  create_objective: own("create_objective", { after: { name: "Casa própria", kind: "net_worth", target: "500000" } }),
  update_objective: own("update_objective", { before: { name: "Casa própria", target: "500000" }, after: { name: "Casa própria", target: "600000" } }),
  delete_objective: own("delete_objective", { before: { name: "Casa própria", kind: "net_worth" } }),
  set_objective_strategy: own("set_objective_strategy", { portfolio: RENDA, after: { objective: "Renda de R$ 5 mil", kind: "balanced", params: {} } }),
  add_income: own("add_income", { market: "b3", symbol: "FAKE11", portfolio: RENDA, after: income }),
  update_income: own("update_income", { market: "b3", symbol: "FAKE11", portfolio: RENDA, before: income, after: { ...income, net: "13.00", gross: "13.00" } }),
  delete_income: own("delete_income", { market: "b3", symbol: "FAKE11", portfolio: RENDA, before: income }),
  set_darf_paid: own("set_darf_paid", {
    before: { taxpayer: "Eu", year: 2026, month: 3, code: "6015", paid: false, amount: null },
    after: { taxpayer: "Eu", year: 2026, month: 3, code: "6015", paid: true, amount: "45.10" },
  }),
  set_withholding: own("set_withholding", {
    before: { taxpayer: "Eu", year: 2026, month: 4, amount: null },
    after: { taxpayer: "Eu", year: 2026, month: 4, amount: "1.20" },
  }),
  set_carryforward: own("set_carryforward", { before: { taxpayer: "Eu", year: 2025, common_loss: "0" }, after: { taxpayer: "Eu", year: 2025, common_loss: "300" } }),
  create_taxpayer: own("create_taxpayer", { after: { name: "Ana" } }),
  rename_taxpayer: own("rename_taxpayer", { before: { name: "Ana" }, after: { name: "Ana Lima" } }),
  set_asset_limit: own("set_asset_limit", { portfolio: RENDA, before: { max_asset_percent: null }, after: { max_asset_percent: "15" } }),
  set_analysis_rules: own("set_analysis_rules", { before: { rules: { concentration: { enabled: true } } }, after: { rules: { concentration: { enabled: false } } } }),
  set_income_auto: own("set_income_auto", { before: { enabled: true }, after: { enabled: false, deleted: 3 } }),
  set_alerts: own("set_alerts", { before: { send_at: "08:00" }, after: { send_at: "09:00" } }),
  set_basket_settings: own("set_basket_settings", { before: { basket_size: 5 }, after: { basket_size: 7 } }),
  set_seal: own("set_seal", {
    before: { "limit:debt_met_max": null, "grade:sector:Financeiro": null },
    after: { "limit:debt_met_max": "1.5", "grade:sector:Financeiro": "perennial" },
  }),
  save_screen: own("save_screen", { after: { name: "Pagadoras", criteria: { universe: "stocks" } } }),
  delete_screen: own("delete_screen", { before: { name: "Tijolo", criteria: { universe: "funds" } } }),
  add_question: own("add_question", { after: { checklist: "stocks", prompt: "Tem dívida baixa?", auto_rule: null } }),
  update_question: own("update_question", {
    before: { checklist: "stocks", prompt: "Paga dividendos?", auto_rule: null },
    after: { checklist: "stocks", prompt: "Paga dividendos todo ano?", auto_rule: null },
  }),
  delete_question: own("delete_question", { before: { checklist: "real_estate", prompt: "Tem vacância baixa?", auto_rule: null, answers: 2 } }),
};

const NEW_ACTIONS = KNOWN_CHANGE_ACTIONS.slice(KNOWN_CHANGE_ACTIONS.indexOf("create_objective"));
const sample = (action: string): AssistantChange => {
  const found = SAMPLES[action];
  if (!found) throw new Error(`sem exemplo de ${action}`);
  return found;
};

describe("as mudanças da 0089", () => {
  it("cada ação nova tem exemplo, frase, link e retorno, sem palavra proibida", () => {
    expect(NEW_ACTIONS).toHaveLength(23);
    const texts: string[] = [];
    for (const action of NEW_ACTIONS) {
      const change = sample(action);
      const line = changeLine(change, money);
      expect(line.text, action).not.toMatch(/undefined|null|Mudou\.$/);
      expect(changeHref(change), action).toBe(OWN_HREF[action]);
      expect(changeSubject(change), action).not.toBe("Carteira");
      const undone = undoResultText({ undone: true, reason: null, change }, money);
      expect(undone, action).toMatch(/^Desfeito: /);
      const later = blockedText({ ...change, can_undo: false, blocked: "changed_later" });
      expect(later?.text, action).toMatch(/^Não dá para desfazer: /);
      expect(later?.text, action).not.toContain("o que ela mudou já está diferente agora");
      expect(isInForce(change), action).toBe(true);
      texts.push(line.text, line.strong ?? "", undone, later?.text ?? "", undoContext(change));
    }
    expect(offending(texts)).toEqual([]);
  });

  it("o selo diz o que mudou: os limites, as notas de estabilidade ou os dois", () => {
    const line = (after: ChangeSeal) => changeLine(own("set_seal", { before: {}, after }), money).text;
    expect(changeLine(sample("set_seal"), money).text).toBe("Mudou os limites do selo. Deu 1 nota de estabilidade.");
    expect(line({ "limit:debt_met_max": null })).toBe("Mudou os limites do selo.");
    expect(line({ "grade:sector:Saúde": "perennial", "grade:asset:FORT3": "unstable", "grade:fund_segment:none": "perennial" })).toBe("Deu 3 notas de estabilidade.");
    expect(line({ "grade:sector:Saúde": "perennial", "grade:sector:Outros": null })).toBe("Deu 1 nota de estabilidade. Tirou 1 nota de estabilidade.");
    expect(line({})).toBe("Mudou o Selo Prumo.");
    expect(changeSubject(sample("set_seal"))).toBe("Selo Prumo");
    expect(undoResultText({ undone: true, reason: null, change: sample("set_seal") }, money)).toBe("Desfeito: o Selo Prumo voltou ao de antes.");
  });

  it("o assunto é o que a ação mexeu", () => {
    expect(changeSubject(sample("create_objective"))).toBe("Casa própria");
    expect(changeSubject(sample("set_objective_strategy"))).toBe("Renda de R$ 5 mil");
    expect(changeSubject(sample("add_income"))).toBe("FAKE11");
    expect(changeSubject(sample("set_darf_paid"))).toBe("DARF 6015");
    expect(changeSubject(sample("set_withholding"))).toBe("IR retido de 04/2026");
    expect(changeSubject(sample("set_carryforward"))).toBe("Saldo de antes do Prumo");
    expect(changeSubject(sample("rename_taxpayer"))).toBe("Ana Lima");
    expect(changeSubject(sample("set_asset_limit"))).toBe("Renda");
    expect(changeSubject(sample("set_income_auto"))).toBe("Proventos automáticos");
    expect(changeSubject(sample("delete_screen"))).toBe("Tijolo");
    expect(changeSubject(sample("update_question"))).toBe("Paga dividendos todo ano?");
    // Sem o antes nem o depois, um nome genérico.
    expect(changeSubject(own("create_objective"))).toBe("Objetivo");
    expect(changeSubject(own("set_objective_strategy"))).toBe("Objetivo");
    expect(changeSubject(own("create_taxpayer"))).toBe("Titular");
    expect(changeSubject(own("save_screen"))).toBe("Filtro");
    expect(changeSubject(own("add_question"))).toBe("Pergunta");
    expect(changeSubject(own("set_darf_paid"))).toBe("DARF");
    expect(changeSubject(own("set_withholding"))).toBe("IR retido de um mês");
    // A renda fixa por valor adicionada pelo assistente aparece pelo nome.
    const byValue = own("add_asset", { market: "manual", portfolio: RENDA, after: { quantity: "1", average_price: null, ceiling: null, name: "CDB Banco Fictício" } });
    expect(changeSubject(byValue)).toBe("CDB Banco Fictício");
  });

  it("as frases da linha dizem o antes e o depois, com o dinheiro pelo olho", () => {
    expect(changeLine(sample("create_objective"), money).text).toBe("Criou o objetivo Casa própria.");
    expect(changeLine(sample("set_objective_strategy"), money)).toEqual({ text: "Escolheu a estratégia de Renda de R$ 5 mil: ", strong: "Pela meta da carteira" });
    const removed = own("set_objective_strategy", { before: { objective: "Casa própria", kind: "basket", params: {} } });
    expect(changeLine(removed, money).text).toBe("Tirou a estratégia de Casa própria.");
    const added = changeLine(sample("add_income"), money);
    expect(added.text).toBe("Lançou um provento de FAKE11 na carteira Renda: ");
    expect(plain(added.strong ?? "")).toBe("Rendimento · R$ 12,34 · pago em 15/03/2026");
    expect(changeLine(sample("add_income"), hidden).strong).not.toContain("12,34");
    const edited = changeLine(sample("update_income"), money);
    expect(plain(edited.text)).toBe("Editou um provento de FAKE11: Rendimento · R$ 12,34 · pago em 15/03/2026 → ");
    expect(plain(changeLine(sample("delete_income"), money).text)).toBe("Apagou um provento de FAKE11 na carteira Renda: Rendimento · R$ 12,34 · pago em 15/03/2026.");
    const darf = changeLine(sample("set_darf_paid"), money);
    expect(darf.text).toBe("Marcou como pago o DARF 6015 de 03/2026: ");
    expect(plain(darf.strong ?? "")).toBe("R$ 45,10");
    expect(changeLine({ ...sample("set_darf_paid"), after: { taxpayer: "Eu", year: 2026, month: 3, code: "6015", paid: true, amount: null } }, money).text).toBe(
      "Marcou como pago o DARF 6015 de 03/2026.",
    );
    const unmarked = own("set_darf_paid", { before: { taxpayer: "Eu", year: 2026, month: 3, code: "4600", paid: true, amount: "10" }, after: { taxpayer: "Eu", year: 2026, month: 3, code: "4600", paid: false, amount: null } });
    expect(changeLine(unmarked, money).text).toBe("Desmarcou como pago o DARF 4600 de 03/2026.");
    expect(plain(changeLine(sample("set_withholding"), money).strong ?? "")).toBe("R$ 1,20");
    const toRule = own("set_withholding", { before: { taxpayer: "Eu", year: 2026, month: 4, amount: "1.20" }, after: { taxpayer: "Eu", year: 2026, month: 4, amount: null } });
    expect(changeLine(toRule, money).text).toBe("Voltou o IR retido de 04/2026 para a regra.");
    expect(changeLine(sample("rename_taxpayer"), money)).toEqual({ text: "Renomeou o titular para ", strong: "Ana Lima" });
    expect(changeLine(sample("set_asset_limit"), money)).toEqual({ text: "Mudou o limite por ativo na carteira Renda: sem limite → ", strong: "15%" });
    const fraction = own("set_asset_limit", { portfolio: RENDA, before: { max_asset_percent: "12.5" }, after: { max_asset_percent: null } });
    expect(changeLine(fraction, money).text).toBe("Mudou o limite por ativo na carteira Renda: 12,50% → ");
    expect(changeLine(sample("set_income_auto"), money).text).toBe("Desligou os proventos automáticos: 3 automáticos saíram.");
    expect(changeLine(own("set_income_auto", { after: { enabled: false, deleted: 1 } }), money).text).toBe("Desligou os proventos automáticos: 1 automático saiu.");
    expect(changeLine(own("set_income_auto", { after: { enabled: false } }), money).text).toBe("Desligou os proventos automáticos.");
    expect(changeLine(own("set_income_auto", { after: { enabled: true } }), money).text).toBe("Ligou os proventos automáticos.");
    expect(changeLine(sample("save_screen"), money).text).toBe("Guardou o filtro Pagadoras.");
    expect(changeLine(sample("add_question"), money).text).toBe("Criou a pergunta “Tem dívida baixa?”.");
    expect(changeLine(sample("delete_question"), money).text).toBe("Apagou a pergunta “Tem vacância baixa?”, com 2 respostas.");
    expect(changeLine(own("delete_question", { before: { checklist: "stocks", prompt: "Tem lucro?", auto_rule: null } }), money).text).toBe("Apagou a pergunta “Tem lucro?”.");
  });

  it("o detalhe do provento sem o provento diz que não tem", () => {
    expect(incomeDetail(null, money)).toBe("sem detalhe");
  });

  it("o retorno do Desfazer diz o que voltou", () => {
    const undo = (action: string) => undoResultText({ undone: true, reason: null, change: sample(action) }, money);
    expect(undo("delete_objective")).toBe("Desfeito: o objetivo Casa própria voltou, com a estratégia e os aportes ligados a ele.");
    expect(undo("add_income")).toBe("Desfeito: o provento lançado de FAKE11 saiu da carteira Renda.");
    expect(undo("delete_income")).toBe("Desfeito: o provento apagado de FAKE11 voltou para a carteira Renda.");
    expect(undo("set_darf_paid")).toBe("Desfeito: a marca de pago do DARF 6015 voltou a como estava.");
    expect(undo("set_withholding")).toBe("Desfeito: o IR retido de 04/2026 voltou a como estava.");
    expect(undo("rename_taxpayer")).toBe("Desfeito: o titular voltou a se chamar Ana.");
    expect(undo("set_income_auto")).toBe("Desfeito: os proventos automáticos voltaram a ficar ligados.");
    expect(undoResultText({ undone: true, reason: null, change: own("set_income_auto", { before: { enabled: false }, after: { enabled: true } }) }, money)).toBe(
      "Desfeito: os proventos automáticos voltaram a ficar desligados.",
    );
    expect(undo("delete_screen")).toBe("Desfeito: o filtro Tijolo voltou.");
    expect(undo("delete_question")).toBe("Desfeito: a pergunta “Tem vacância baixa?” voltou, com as respostas dela.");
    expect(undoResultText({ undone: true, reason: null, change: { ...sample("add_income"), portfolio: null } }, money)).toBe(
      "Desfeito: o provento lançado de FAKE11 saiu de uma carteira já apagada.",
    );
  });

  it("o que trava o Desfazer aponta onde resolver", () => {
    const records = (action: string) => blockedText({ ...sample(action), can_undo: false, blocked: "has_records" });
    expect(records("create_objective")).toEqual({
      text: "Não dá para desfazer: o objetivo Casa própria já tem estratégia escolhida ou aporte ligado. Se não for usar, apague em Planejar › Objetivos.",
      link: { label: "Abrir Objetivos", href: "#/planejar/objetivos" },
    });
    expect(records("create_taxpayer")?.link?.href).toBe("#/carteira/gerenciar");
    expect(records("add_question")?.text).toContain("a pergunta já tem resposta");
    // Registro em ação que não cria cai no texto genérico.
    expect(records("set_alerts")?.text).toBe("Não dá para desfazer: o que ela mudou já está diferente agora.");
    const full = blockedText({ ...sample("delete_screen"), can_undo: false, blocked: "limit" });
    expect(full?.text).toContain("passaria do limite de 50 filtros guardados");
    expect(full?.link).toEqual({ label: "Abrir o Rastreador", href: "#/mercado/rastreador" });
    // O limite em outra ação daqui não tem caminho próprio.
    expect(blockedText({ ...sample("save_screen"), can_undo: false, blocked: "limit" })?.link).toBeNull();
  });

  it("a faixa da Página do ativo fala dos proventos; o resto pelo assunto", () => {
    expect(pageChangeText(sample("add_income"))).toBe("O assistente lançou um provento de FAKE11 na carteira Renda em 10/12/2026 às 13:32");
    expect(pageChangeText(sample("update_income"))).toContain("editou um provento de FAKE11");
    expect(pageChangeText(sample("delete_income"))).toContain("apagou um provento de FAKE11");
    expect(pageChangeText(sample("save_screen"))).toBe("O assistente mudou Pagadoras em 10/12/2026 às 13:32");
  });

  it("o provento e o limite por ativo são de uma carteira: sem ela, deixam de valer", () => {
    expect(isInForce({ ...sample("add_income"), portfolio: null })).toBe(false);
    expect(isInForce({ ...sample("set_asset_limit"), portfolio: null })).toBe(false);
    expect(isInForce({ ...sample("create_objective"), portfolio: null })).toBe(true);
    expect(blockedText({ ...sample("add_income"), portfolio: null, can_undo: false, blocked: "has_records" })?.text).toBe("Não dá para desfazer: a carteira foi apagada.");
  });
});
