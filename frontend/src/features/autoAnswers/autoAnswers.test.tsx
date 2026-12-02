import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { AdoptResult, AutoChange, Evidence } from "../../api/autoAnswersTypes";
import type { Asset } from "../../api/types";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { createMoney } from "../../lib/money";
import { autoAnswer, blankEvidence, roeChange, roeEvidence } from "../../test/autoAnswersFixtures";
import { renderApp } from "../../test/render";
import { getDb } from "../../test/server";
import {
  adoptSummary,
  blankLine,
  changeLine,
  countingAutomatics,
  divergences,
  divergenceTitle,
  evidenceDetail,
  evidenceHeadline,
  factValue,
  noticeSince,
  periodText,
  scoreChanges,
} from "./autoAnswersStory";

const money = createMoney(false);
const hidden = createMoney(true);

const leverage: Evidence = {
  source: "cvm_annual",
  period: { from: "2025", to: "2025" },
  facts: [{ label: "Dív. líquida/EBITDA", value: "0.8", unit: "multiple", key: true }],
  reason: null,
};

const growth: Evidence = {
  source: "cvm_annual",
  period: { from: "2021", to: "2025" },
  facts: [
    { label: "crescimento anual do lucro", value: "0.124", unit: "percent", key: true },
    { label: "lucro 2021", value: "1500000000", unit: "brl", key: false },
    { label: "lucro 2025", value: "2500", unit: "brl", key: false },
  ],
  reason: null,
};

const lastRequest = (method: string, path: string) =>
  getDb().requests.filter((r) => r.method === method && r.path === path).at(-1);

describe("o texto das respostas automáticas", () => {
  it("formata cada número pela unidade, com R$ pela máscara do olho", () => {
    expect(factValue({ label: "x", value: "0.112", unit: "percent", key: true }, money)).toBe("11,2%");
    expect(factValue({ label: "x", value: "2.1", unit: "multiple", key: true }, money)).toBe("2,10×");
    expect(factValue({ label: "x", value: "2500", unit: "brl", key: true }, money)).toMatch(/R\$\s2\.500,00/);
    expect(factValue({ label: "x", value: "2500000", unit: "brl", key: true }, money)).toMatch(/mi/);
    expect(factValue({ label: "x", value: "2500", unit: "brl", key: true }, hidden)).toBe("R$ ••••");
    expect(factValue({ label: "x", value: "1961-09-16", unit: "date", key: true }, money)).toBe("16/09/1961");
    expect(factValue({ label: "x", value: "-3", unit: "count", key: true }, money)).toBe("−3");
    expect(factValue({ label: "x", value: "PRIVADO", unit: "text", key: true }, money)).toBe("PRIVADO");
    expect(factValue({ label: "x", value: "abc", unit: "percent", key: true }, money)).toBe("abc");
  });

  it("a linha curta e a linha inteira dizem o número, o período e a fonte", () => {
    const roe = roeEvidence([0.124, 0.098, 0.11, 0.12, 0.108], 0.112);
    expect(evidenceHeadline(roe, money)).toBe("ROE médio de 11,2% em 2021–2025");
    expect(evidenceDetail(roe, money)).toBe(
      "2021: 12,4% · 2022: 9,8% · 2023: 11,0% · 2024: 12,0% · 2025: 10,8% · ROE médio de 11,2% · 2021–2025 · balanços anuais da CVM",
    );
    expect(evidenceHeadline(leverage, money)).toBe("Dív. líquida/EBITDA de 0,80× em 2025");
    const pvp: Evidence = {
      source: "cvm_fund_monthly",
      period: { from: "2026-11-24", to: "2026-11-24" },
      facts: [{ label: "P/VP", value: "0.97", unit: "multiple", key: true }],
      reason: null,
    };
    expect(evidenceHeadline(pvp, money)).toBe("P/VP de 0,97× (24/11/2026)");
    expect(evidenceDetail(growth, hidden)).toContain("lucro 2021 de R$ ••••");
    expect(periodText({ from: "2026-09-30", to: "2026-09-30" })).toBe("30/09/2026");
    expect(periodText(null)).toBe("");
    const date: Evidence = { source: "cvm_registry", period: { from: "1961-09-16", to: "1961-09-16" }, facts: [], reason: null };
    expect(evidenceHeadline(date, money)).toBe("dado de 16/09/1961");
    expect(evidenceHeadline({ ...date, period: null }, money)).toBe("");
    const control: Evidence = {
      source: "cvm_registry",
      period: null,
      facts: [{ label: "controle acionário", value: "ESTATAL", unit: "text", key: true }],
      reason: null,
    };
    expect(evidenceHeadline(control, money)).toBe("controle acionário: ESTATAL");
  });

  it("o branco diz o motivo e, sem regra, que só a pessoa responde", () => {
    expect(blankLine(null)).toBe("Sem resposta — o Prumo não tem dado público para esta pergunta: só você responde.");
    expect(blankLine(blankEvidence("young_registration", "cvm_registry"))).toMatch(
      /^Sem resposta — a constituição na CVM tem menos de 30 anos.*reorganização.*Só você responde esta\.$/,
    );
    expect(blankLine(blankEvidence("not_listed_on_b3", "none"))).toContain("fora da B3");
  });

  it("a mudança diz a data, de → para e o dado de cada lado", () => {
    const change = roeChange("s2", "2026-11-28T12:00:00Z");
    expect(changeLine(change, money)).toBe(
      "Mudou em 28/11/2026: de Sim para Não — ROE médio de 10,8% em 2021–2025 → ROE médio de 9,6% em 2021–2025.",
    );
    const blankToYes: AutoChange = { ...change, previous: null, answer: true, previous_evidence: blankEvidence("pending", "none") };
    expect(changeLine(blankToYes, money)).toBe("Mudou em 28/11/2026: de sem resposta para Sim.");
  });

  it("a nota de antes é a de agora desfeitas as mudanças do dado", () => {
    const base = {
      id: "x",
      symbol: "XPTO3",
      display_name: "Xpto",
      score: 3,
      score_override: null,
      answers: {},
      auto_answers: {},
    } as unknown as Asset;
    const recent = { ...base, auto_changes: [roeChange("s2", "2026-11-28T12:00:00Z")] };
    const old = { ...base, id: "y", auto_changes: [roeChange("s2", "2026-09-01T12:00:00Z")] };
    const manual = { ...recent, id: "z", score_override: 7 } as Asset;
    const since = noticeSince(new Date("2026-12-01T12:00:00Z"), null);
    const changes = scoreChanges([recent, old, manual], since);
    expect(changes).toHaveLength(1);
    expect(changes[0]).toMatchObject({ from: 5, to: 3, at: "2026-11-28T12:00:00Z" });
    // Visto depois da mudança: o aviso some até a próxima.
    expect(scoreChanges([recent], noticeSince(new Date("2026-12-01T12:00:00Z"), new Date("2026-11-30T00:00:00Z")))).toHaveLength(0);
  });

  it("conta as automáticas que pesam e as divergências da carteira", () => {
    const asset = {
      score_override: null,
      answers: { a: true, b: false },
      auto_answers: {
        a: autoAnswer("r", false, leverage),
        b: autoAnswer("r", false, leverage),
        c: autoAnswer("r", true, leverage),
        d: autoAnswer("r", null, blankEvidence("pending")),
      },
    } as unknown as Asset;
    expect(countingAutomatics(asset)).toBe(1);
    expect(countingAutomatics({ ...asset, score_override: 5 })).toBe(0);
    expect(divergences([asset])).toEqual({ answers: 1, assets: 1 });
    expect(divergenceTitle({ answers: 1, assets: 1 })).toBe("1 resposta sua diverge do dado em 1 ativo");
    expect(divergenceTitle({ answers: 4, assets: 2 })).toBe("4 respostas suas divergem do dado em 2 ativos");
    expect(divergenceTitle({ answers: 0, assets: 0 })).toBe("Nenhuma resposta sua diverge do dado");
  });

  it("a prévia do lote resume o que muda", () => {
    const result: AdoptResult = { applied: false, handed_over: 5, changed: 4, scores_changed: 1, assets: [] };
    expect(adoptSummary(result)).toBe(
      "5 respostas passam a acompanhar o dado; 4 mudam de valor. A nota de 1 ativo muda, e o aporte muda com a nota.",
    );
    expect(adoptSummary({ ...result, handed_over: 1, changed: 0, scores_changed: 0 })).toBe(
      "1 resposta passa a acompanhar o dado; nenhuma muda de valor. Nenhuma nota muda.",
    );
    expect(adoptSummary({ ...result, handed_over: 0 })).toMatch(/nada muda/);
  });
});

/**
 * ITSA4 (fictícia) com as três perguntas de ações ligadas a regras e uma de
 * julgamento: s1 respondida e o dado concorda; s2 respondida e o dado
 * diverge; s3 em branco e o dado responde; s4 sem regra, em branco.
 */
function seedItsa(answers: Record<string, boolean> = { s1: true, s2: true }) {
  const db = getDb();
  db.checklists.stocks.push({ id: "s4", position: 4, prompt: "É líder do setor em que atua?", auto_rule: null });
  const itsa = db.assets.find((a) => a.id === "a-itsa");
  if (!itsa) throw new Error("ITSA4 nos fixtures");
  itsa.answers = answers;
  itsa.auto_answers = {
    s1: autoAnswer("profit_4_of_5_years", true, growth),
    s2: autoAnswer("roe_average_5y_above_10", false, roeEvidence([0.1, 0.12, 0.1, 0.11, 0.05], 0.096)),
    s3: autoAnswer("net_debt_ebitda_below_2", true, leverage),
  };
  return itsa;
}

async function openItsaScore() {
  const rendered = renderApp("carteira");
  await screen.findByRole("heading", { name: "A carteira está na meta?" });
  const stocks = screen.getByRole("region", { name: "Ações Nacionais" });
  await rendered.user.click(within(stocks).getByRole("button", { name: /ITSA4/ }));
  const dialog = await screen.findByRole("dialog", { name: "ITSA4" });
  await rendered.user.click(within(dialog).getByRole("tab", { name: "Nota" }));
  return { ...rendered, dialog };
}

describe("aba Nota com respostas automáticas", () => {
  it("mostra cada estado: sua, automática com o dado, divergência e sem resposta", async () => {
    seedItsa();
    const { dialog } = await openItsaScore();
    expect(within(dialog).getByText("3 de 4 respondidas: 2 suas, 1 automática")).toBeInTheDocument();
    expect(within(dialog).getByText(/dado público aplicado à sua pergunta, não uma opinião/)).toBeInTheDocument();

    const s3 = within(dialog).getByRole("group", { name: "Dívida líquida/EBITDA abaixo de 2?" });
    expect(within(s3).getByText("Automática")).toBeInTheDocument();
    expect(within(s3).getByRole("button", { name: "Sim" })).toHaveAttribute("aria-pressed", "true");
    expect(s3).toHaveTextContent("Dív. líquida/EBITDA de 0,80× · 2025 · balanços anuais da CVM");

    const s2 = within(dialog).getByRole("group", { name: "ROE médio acima de 10% nos últimos 5 anos?" });
    expect(s2).toHaveTextContent("Pelo dado: Não — ROE médio de 9,6% em 2021–2025");
    expect(within(s2).queryByText("Automática")).toBeNull();

    // O dado concorda: nada a mais na linha.
    const s1 = within(dialog).getByRole("group", { name: "Lucro líquido positivo em pelo menos 4 dos últimos 5 anos?" });
    expect(within(s1).queryByRole("button", { name: "Usar o dado" })).toBeNull();

    const s4 = within(dialog).getByRole("group", { name: "É líder do setor em que atua?" });
    expect(s4).toHaveTextContent("Sem resposta — o Prumo não tem dado público para esta pergunta: só você responde.");
  });

  it("usar o dado apaga a resposta à mão e a automática passa a contar", async () => {
    seedItsa();
    const { dialog, user } = await openItsaScore();
    const s2 = within(dialog).getByRole("group", { name: "ROE médio acima de 10% nos últimos 5 anos?" });
    await user.click(within(s2).getByRole("button", { name: "Usar o dado" }));
    expect(within(s2).getByText("Automática")).toBeInTheDocument();
    expect(within(dialog).getByText("3 de 4 respondidas: 1 sua, 2 automáticas")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("ITSA4 atualizado.")).toBeInTheDocument();
    expect(lastRequest("PATCH", "/api/v1/assets/a-itsa")?.body).toEqual({ answers: { s2: null } });
  });

  it("responder por cima de uma automática faz dela a sua resposta", async () => {
    seedItsa();
    const { dialog, user } = await openItsaScore();
    const s3 = within(dialog).getByRole("group", { name: "Dívida líquida/EBITDA abaixo de 2?" });
    await user.click(within(s3).getByRole("button", { name: "Não" }));
    expect(within(s3).queryByText("Automática")).toBeNull();
    expect(within(dialog).getByText("3 de 4 respondidas")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await screen.findByText("ITSA4 atualizado.");
    expect(lastRequest("PATCH", "/api/v1/assets/a-itsa")?.body).toEqual({ answers: { s3: false } });
  });

  it("tocar na pílula marcada pelo dado grava a mesma resposta como sua", async () => {
    seedItsa();
    const { dialog, user } = await openItsaScore();
    const s3 = within(dialog).getByRole("group", { name: "Dívida líquida/EBITDA abaixo de 2?" });
    await user.click(within(s3).getByRole("button", { name: "Sim" }));
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await screen.findByText("ITSA4 atualizado.");
    expect(lastRequest("PATCH", "/api/v1/assets/a-itsa")?.body).toEqual({ answers: { s3: true } });
  });

  it("com o olho fechado, o R$ da evidência sai mascarado", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    seedItsa({ s2: true, s3: true });
    const { dialog } = await openItsaScore();
    const s1 = within(dialog).getByRole("group", { name: "Lucro líquido positivo em pelo menos 4 dos últimos 5 anos?" });
    expect(s1).toHaveTextContent("lucro 2021 de R$ ••••");
    expect(s1).not.toHaveTextContent("2.500");
    expect(s1).toHaveTextContent("crescimento anual do lucro de 12,4%");
  });

  it("a mudança da automática aparece na pergunta", async () => {
    const itsa = seedItsa({ s1: true });
    itsa.auto_changes = [roeChange("s2", "2026-11-28T12:00:00Z")];
    const { dialog } = await openItsaScore();
    const s2 = within(dialog).getByRole("group", { name: "ROE médio acima de 10% nos últimos 5 anos?" });
    expect(s2).toHaveTextContent("Mudou em 28/11/2026: de Sim para Não");
  });

  it("usar o dado em todas mostra a prévia e só grava ao confirmar", async () => {
    seedItsa({ s1: false, s2: true });
    const { dialog, user } = await openItsaScore();
    await user.click(within(dialog).getByRole("button", { name: "Usar o dado em todas as perguntas que ele responde" }));
    const preview = await within(dialog).findByRole("region", { name: "O que muda ao usar o dado" });
    // Sai um "não" dela e entra um "não" do dado: a nota fica igual.
    expect(preview).toHaveTextContent("2 respostas passam a acompanhar o dado; 2 mudam de valor. Nenhuma nota muda.");
    expect(preview).toHaveTextContent("ITSA4: nota 1 → 1");
    expect(preview).toHaveTextContent("Não → Sim");
    expect(getDb().assets.find((a) => a.id === "a-itsa")?.answers).toEqual({ s1: false, s2: true });
    await user.click(within(preview).getByRole("button", { name: "Confirmar" }));
    expect(await screen.findByText("2 respostas passaram a acompanhar o dado.")).toBeInTheDocument();
    expect(getDb().assets.find((a) => a.id === "a-itsa")?.answers).toEqual({});
    // A folha acompanha: as duas viram automáticas.
    await waitFor(() => expect(within(dialog).getByText("3 de 4 respondidas: 0 suas, 3 automáticas")).toBeInTheDocument());
  });

  it("o lote espera salvar o rascunho, e cancelar não grava", async () => {
    seedItsa({ s1: false });
    const { dialog, user } = await openItsaScore();
    const s4 = within(dialog).getByRole("group", { name: "É líder do setor em que atua?" });
    await user.click(within(s4).getByRole("button", { name: "Sim" }));
    expect(within(dialog).getByText("Salve ou desfaça as respostas mudadas antes de usar o dado em todas.")).toBeInTheDocument();
    await user.click(within(s4).getByRole("button", { name: "Sim" }));
    await user.click(within(dialog).getByRole("button", { name: "Usar o dado em todas as perguntas que ele responde" }));
    const preview = await within(dialog).findByRole("region", { name: "O que muda ao usar o dado" });
    await user.click(within(preview).getByRole("button", { name: "Cancelar" }));
    expect(within(dialog).queryByRole("region", { name: "O que muda ao usar o dado" })).toBeNull();
    expect(getDb().assets.find((a) => a.id === "a-itsa")?.answers).toEqual({ s1: false });
  });
});

describe("Critérios com regras", () => {
  it("cada pergunta diz quem responde, e a pessoa troca ou tira a regra", async () => {
    const { user } = renderApp("criterios");
    await screen.findByRole("heading", { name: "As perguntas que dão a nota" });
    const stocks = screen.getByRole("region", { name: "Ações" });
    await waitFor(() => expect(stocks).toHaveTextContent("Responde sozinha: Lucro em pelo menos 4 dos últimos 5 exercícios"));
    const reits = screen.getByRole("region", { name: "Imobiliário" });
    await waitFor(() => expect(within(reits).getAllByText("Só você responde").length).toBeGreaterThan(0));
    await user.click(within(reits).getByRole("button", { name: "Trocar quem responde a pergunta 1" }));
    await user.selectOptions(within(reits).getByLabelText("Quem responde a pergunta 1"), "vacancy_below_10");
    await waitFor(() => expect(lastRequest("PATCH", "/api/v1/checklist-questions/r1")?.body).toEqual({ auto_rule: "vacancy_below_10" }));
    await waitFor(() =>
      expect(reits).toHaveTextContent("Responde sozinha: Vacância física abaixo de 10% no informe trimestral mais novo da CVM"),
    );
    await user.click(within(stocks).getByRole("button", { name: "Trocar quem responde a pergunta 1" }));
    await user.selectOptions(within(stocks).getByLabelText("Quem responde a pergunta 1"), "");
    await waitFor(() => expect(lastRequest("PATCH", "/api/v1/checklist-questions/s1")?.body).toEqual({ auto_rule: null }));
  });

  it("acompanhar o dado na carteira: o título diz as divergências e a prévia vem antes", async () => {
    seedItsa({ s1: true, s2: true });
    const { user } = renderApp("criterios");
    const panel = await screen.findByRole("region", { name: "1 resposta sua diverge do dado em 1 ativo" });
    await user.click(within(panel).getByRole("button", { name: "Usar o dado na carteira toda" }));
    const preview = await within(panel).findByRole("region", { name: "O que muda ao usar o dado" });
    expect(preview).toHaveTextContent("ITSA4: nota 3 → 1");
    expect(preview).toHaveTextContent("Sim (igual ao dado)");
    await user.click(within(preview).getByRole("button", { name: "Confirmar" }));
    await waitFor(() => expect(getDb().assets.find((a) => a.id === "a-itsa")?.answers).toEqual({}));
  });
});

describe("Carteira com respostas automáticas", () => {
  it("a linha diz quantas automáticas a nota usa, e o aviso conta a nota que mudou", async () => {
    const itsa = seedItsa({ s1: true, s2: true });
    const recently = new Date(Date.now() - 2 * 24 * 60 * 60 * 1000).toISOString();
    itsa.auto_changes = [{ ...roeChange("s3", recently), rule: "net_debt_ebitda_below_2", previous: false, answer: true }];
    const { user } = renderApp("carteira");
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    const stocks = screen.getByRole("region", { name: "Ações Nacionais" });
    expect(within(stocks).getByRole("button", { name: /ITSA4/ })).toHaveTextContent("1 automática");
    const notice = screen.getByRole("region", { name: "Notas que mudaram com o dado" });
    // Nota 3 hoje (2 sins dela + 1 sim do dado); antes, o dado dizia Não: 1.
    expect(notice).toHaveTextContent("A nota de ITSA4 foi de 1 para 3 com o dado novo");
    expect(notice).toHaveTextContent("a nota muda o peso no aporte");
    await user.click(within(notice).getByRole("button", { name: "Entendi" }));
    expect(screen.queryByRole("region", { name: "Notas que mudaram com o dado" })).toBeNull();
    expect(window.localStorage.getItem("prumo.auto-changes-seen")).not.toBeNull();
  });
});
