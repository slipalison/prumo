import { render, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { api, ApiError } from "../../api/client";
import { questionnaireApi } from "../../api/questionnaire";
import type { Asset, AssetQuestionnaire, ChecklistQuestion } from "../../api/types";
import { autoAnswer } from "../../test/autoAnswersFixtures";
import type { StoredAsset } from "../../test/fixtures";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";
import { GuaranteesBand } from "./EtfNotes";
import {
  etfScoreReading,
  guaranteesOf,
  isEtfKind,
  keyFact,
  layersOf,
  questionnaireOf,
  questionsOf,
  readingOf,
  whyText,
} from "./etfQuestionnaire";

const baseQ: AssetQuestionnaire = {
  kind: "etf_broad",
  checklists: ["etf_core", "etf_broad", "etf_foreign", "etf_feeder"],
  why: "etf",
  chosen: null,
  etf: { venue: "b3", evidence: "b3_list", fund_name: "FICTICIO", suggested: "etf_broad" },
  venue: "b3",
  options: ["stocks", "etf_broad", "etf_sector", "etf_fixed_income", "etf_crypto"],
  offer: false,
  lending: null,
};

/** Um ETF fictício na carteira 1 (o banco falso). */
function seedEtf(extra: Partial<StoredAsset> = {}): StoredAsset {
  const stored: StoredAsset = {
    id: "a-ficb",
    asset_class: "br_stocks",
    symbol: "FICB11",
    display_name: "Fictício Ibovespa Fundo de Índice",
    quantity: 40,
    quote_price: 128.4,
    manual_price: null,
    currency: "BRL",
    score_override: null,
    answers: {},
    etf: { venue: "b3", evidence: "b3_list", fund_name: "FICTICIO IBOVESPA FUNDO DE INDICE", suggested: "etf_broad" },
    ...extra,
  };
  getDb().assets.push(stored);
  return stored;
}

async function openNota(symbol = "FICB11", region = "Ações Nacionais") {
  const rendered = renderApp("carteira");
  await screen.findByRole("heading", { name: "A carteira está na meta?" });
  const panel = screen.getByRole("region", { name: region });
  await rendered.user.click(within(panel).getByRole("button", { name: new RegExp(symbol) }));
  const dialog = await screen.findByRole("dialog", { name: symbol });
  await rendered.user.click(within(dialog).getByRole("tab", { name: "Nota" }));
  return { ...rendered, dialog };
}

const lastPatch = () => getDb().requests.filter((r) => r.method === "PATCH").at(-1);

describe("o texto do questionário de ETF", () => {
  it("diz o tipo e por quê, de cada jeito que o Prumo sabe", () => {
    expect(whyText(baseQ)).toBe("ETF de índice amplo: está na lista de ETFs da B3.");
    expect(whyText({ ...baseQ, why: "chosen" })).toBe("ETF de índice amplo: você escolheu este tipo.");
    expect(whyText({ ...baseQ, kind: "stocks", why: "frozen" })).toMatch(/fica no de empresas porque você já respondeu lá/);
    expect(whyText({ ...baseQ, kind: "real_estate", why: "class", etf: null })).toBe("Imóveis: o questionário da classe.");
    expect(whyText({ ...baseQ, kind: null, why: "class", etf: null })).toBe("sem questionário: o questionário da classe.");
  });

  it("separa o veículo do que ele carrega", () => {
    expect(layersOf(baseQ)).toEqual({ vehicle: ["etf_core", "etf_feeder"], holdings: ["etf_broad", "etf_foreign"] });
    expect(isEtfKind("etf_crypto")).toBe(true);
    expect(isEtfKind("stocks")).toBe(false);
    expect(isEtfKind(null)).toBe(false);
  });

  it("a regra garante coisas diferentes na B3, no BDR e nos EUA, com a fonte", () => {
    const b3 = guaranteesOf("b3", "etf_broad");
    expect(b3.map((g) => g.source)).toContain("Resolução CVM 175, Anexo V, art. 3º");
    expect(b3.some((g) => g.text.includes("2 p.p."))).toBe(true);
    expect(guaranteesOf("b3", "etf_fixed_income").some((g) => g.text.includes("1 p.p.") && g.text.includes("2 p.p. num mês"))).toBe(true);
    expect(guaranteesOf("b3", "etf_fixed_income").at(-1)?.text).toMatch(/25% até 180 dias/);
    const bdr = guaranteesOf("bdr", "etf_broad");
    expect(bdr).toHaveLength(2);
    expect(bdr.at(1)?.source).toBe("Solução de Consulta Cosit 39/2022");
    const us = guaranteesOf("us", "etf_broad");
    expect(us.some((g) => g.text.includes("30% retidos"))).toBe(true);
    expect(us.some((g) => g.text.includes("US$ 60 mil") && g.url?.includes("irs.gov"))).toBe(true);
  });

  it("acha o como ler pela regra e o onde achar pelo texto padrão", () => {
    const rule: ChecklistQuestion = { id: "x", position: 1, prompt: "Outro texto", auto_rule: "etf_volume_30d_min" };
    expect(readingOf(rule)?.measures).toMatch(/30 pregões/);
    const own: ChecklistQuestion = { id: "y", position: 1, prompt: "O índice tem pelo menos 5 anos de vida real, desde o lançamento (sem contar simulação)?", auto_rule: null };
    expect(readingOf(own)).toMatchObject({ measures: "", read: "" });
    expect(readingOf(own)?.where).toMatch(/backtest/);
    expect(readingOf({ ...own, prompt: "Pergunta minha?" })).toBeNull();
    expect(keyFact(undefined)).toBeNull();
    const auto = autoAnswer("etf_volume_30d_min", true, {
      source: "b3_trading",
      period: null,
      facts: [{ label: "volume", value: "2000000", unit: "brl", key: true }],
      reason: null,
    });
    expect(keyFact(auto)?.label).toBe("volume");
  });

  it("o seu número conta Sim, Não e branco, com a nota e o peso na classe", () => {
    const qs: ChecklistQuestion[] = ["a", "b", "c", "d"].map((id, i) => ({ id, position: i + 1, prompt: id, auto_rule: null }));
    const auto = { c: { answer: true }, d: { answer: false } };
    expect(etfScoreReading({ a: true, b: true }, qs, auto, "Ações Nacionais")).toBe(
      "3 Sim, 1 Não, 0 sem resposta: nota 2, peso 3 entre os ativos de Ações Nacionais.",
    );
    expect(etfScoreReading({ a: false, b: false, c: false }, qs, {}, "Criptomoedas")).toBe(
      "0 Sim, 3 Não, 1 sem resposta: nota −3, peso 0 entre os ativos de Criptomoedas.",
    );
    expect(etfScoreReading({}, qs, {}, "Renda Fixa")).toBe("0 Sim, 0 Não, 4 sem resposta: sem nota, fora do aporte.");
  });

  it("servidor de antes do ETF: o questionário da classe", () => {
    const old = { asset_class: "br_reits" } as Asset;
    expect(questionnaireOf(old)).toMatchObject({ kind: "real_estate", checklists: ["real_estate"], offer: false });
    const crypto = { asset_class: "crypto" } as Asset;
    expect(questionnaireOf(crypto)).toMatchObject({ kind: null, checklists: [] });
    expect(questionsOf({ ...baseQ, checklists: ["etf_crypto"] }, { stocks: [], real_estate: [] })).toEqual([]);
  });
});

describe("aba Nota de um ETF", () => {
  it("mostra o tipo, a regra que garante, as duas camadas e o como ler de cada pergunta", async () => {
    seedEtf({
      auto_answers: {
        e5: autoAnswer("etf_volume_30d_min", true, {
          source: "b3_trading",
          period: { from: "2026-10-13", to: "2026-11-24" },
          facts: [{ label: "volume médio diário (30 pregões)", value: "2000000", unit: "brl", key: true }],
          reason: null,
        }),
        e1: autoAnswer("etf_fee_max", null, { source: "none", period: null, facts: [], reason: "etf_data_pending" }),
      },
    });
    const { dialog } = await openNota();
    const type = within(dialog).getByRole("region", { name: "Tipo do questionário" });
    expect(type).toHaveTextContent("ETF de índice amplo: está na lista de ETFs da B3. ETF da B3.");
    const band = within(dialog).getByRole("region", { name: "O que a regra garante" });
    expect(band).toHaveTextContent("Resolução CVM 175, Anexo V, art. 41");
    expect(band).toHaveTextContent("emprestado a terceiros: a carteira do fundo na CVM ainda não está no Prumo");
    const vehicle = within(dialog).getByRole("region", { name: "O veículo e o custo" });
    const holdings = within(dialog).getByRole("region", { name: "O que ele carrega" });
    expect(within(vehicle).getByRole("group", { name: /volume médio dos últimos 30 pregões/ })).toBeInTheDocument();
    expect(within(holdings).getByRole("group", { name: "A carteira tem pelo menos 50 ativos?" })).toBeInTheDocument();
    expect(vehicle).toHaveTextContent("O seu número");
    expect(vehicle).toHaveTextContent(/volume médio diário \(30 pregões\): R\$\s?2/);
    expect(vehicle).toHaveTextContent("dado ainda não disponível");
    expect(vehicle).toHaveTextContent("Onde achar:");
    expect(within(dialog).getByText("1 de 9 respondidas: 0 suas, 1 automática")).toBeInTheDocument();
    const how = within(dialog).getByRole("region", { name: "Como ler o questionário" });
    expect(how).toHaveTextContent("1 Sim, 0 Não, 8 sem resposta: nota 1, peso 2 entre os ativos de Ações Nacionais.");
    expect(how).toHaveTextContent("não a qualidade das empresas dentro dele");
  });

  it("a faixa da regra mostra o emprestado da carteira da CVM; fora da B3, sem dado aberto", async () => {
    seedEtf({
      etf: {
        venue: "b3",
        evidence: "b3_list",
        fund_name: "FICTICIO IBOVESPA FUNDO DE INDICE",
        suggested: "etf_broad",
        lending: { share: 0.042, reference: "2026-10-31" },
      },
    });
    const { dialog } = await openNota();
    const band = within(dialog).getByRole("region", { name: "O que a regra garante" });
    expect(band).toHaveTextContent("Emprestado a terceiros: 4,2% da carteira em 10/2026.");
    expect(band).toHaveTextContent("Fonte: carteira mensal do fundo na CVM (CDA)");
    const us = render(<GuaranteesBand q={{ ...baseQ, venue: "us", etf: null }} />);
    expect(us.container).toHaveTextContent("emprestado a terceiros: não há dado aberto para este mercado no Prumo");
  });

  it("o ETF respondido no de empresas avisa, mostra como fica e só troca ao confirmar", async () => {
    seedEtf({ answers: { s1: true, s3: false } });
    const { dialog, user } = await openNota();
    expect(within(dialog).getByRole("note")).toHaveTextContent("FICB11 é um ETF e tem um questionário próprio");
    await user.click(within(dialog).getByRole("button", { name: "Ver como fica" }));
    const status = await within(dialog).findByText(/Hoje: Empresas/);
    const preview = status.closest(".etf-preview") as HTMLElement;
    expect(preview).toHaveTextContent("Nota 0 · peso 1");
    expect(preview).toHaveTextContent("Depois: ETF de índice amplo");
    expect(preview).toHaveTextContent("Sem nota · fora do aporte");
    await user.click(within(dialog).getByRole("button", { name: "Confirmar a troca" }));
    await waitFor(() => expect(getDb().assets.find((a) => a.id === "a-ficb")?.questionnaire_choice).toBe("etf_broad"));
    expect(lastPatch()?.body).toEqual({ questionnaire: "etf_broad" });
    expect(getDb().assets.find((a) => a.id === "a-ficb")?.answers).toEqual({ s1: true, s3: false });
  });

  it("manter o de empresas grava a escolha e o aviso some", async () => {
    seedEtf({ answers: { s1: true } });
    const { dialog, user } = await openNota();
    await user.click(within(dialog).getByRole("button", { name: "Manter o de empresas" }));
    await waitFor(() => expect(getDb().assets.find((a) => a.id === "a-ficb")?.questionnaire_choice).toBe("stocks"));
    await waitFor(() => expect(within(dialog).queryByRole("note")).toBeNull());
  });

  it("trocar tipo mostra a prévia, volta ao do Prumo e espera salvar o rascunho", async () => {
    seedEtf({ questionnaire_choice: "etf_sector" });
    const { dialog, user } = await openNota();
    await user.click(within(dialog).getByRole("button", { name: "Trocar tipo" }));
    const chooser = within(dialog).getByRole("group", { name: "Qual questionário FICB11 responde?" });
    expect(within(chooser).getByText("o que o Prumo reconhece")).toBeInTheDocument();
    await user.click(within(chooser).getByRole("radio", { name: /ETF de renda fixa/ }));
    expect(await within(chooser).findByText(/Depois: ETF de renda fixa/)).toBeInTheDocument();
    await user.click(within(chooser).getByRole("button", { name: "Voltar ao do Prumo" }));
    await waitFor(() => expect(getDb().assets.find((a) => a.id === "a-ficb")?.questionnaire_choice).toBeUndefined());
    expect(lastPatch()?.body).toEqual({ questionnaire: null });

    // Com resposta mudada por salvar, a troca espera.
    const first = within(dialog).getByRole("group", { name: "A taxa total é de no máximo 0,30% ao ano?" });
    await user.click(within(first).getByRole("button", { name: "Sim" }));
    expect(within(dialog).getByRole("button", { name: "Trocar tipo" })).toBeDisabled();
    expect(within(dialog).getByText("Salve ou desfaça as respostas mudadas antes de trocar o tipo.")).toBeInTheDocument();
  });

  it("escolher e confirmar outro tipo grava; cancelar não", async () => {
    seedEtf();
    const { dialog, user } = await openNota();
    await user.click(within(dialog).getByRole("button", { name: "Trocar tipo" }));
    let chooser = within(dialog).getByRole("group", { name: "Qual questionário FICB11 responde?" });
    await user.click(within(chooser).getByRole("button", { name: "Cancelar" }));
    expect(within(dialog).queryByRole("group", { name: "Qual questionário FICB11 responde?" })).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Trocar tipo" }));
    chooser = within(dialog).getByRole("group", { name: "Qual questionário FICB11 responde?" });
    await user.click(within(chooser).getByRole("radio", { name: /setorial/ }));
    await user.click(within(chooser).getByRole("button", { name: "Confirmar a troca" }));
    await waitFor(() => expect(getDb().assets.find((a) => a.id === "a-ficb")?.questionnaire_choice).toBe("etf_sector"));
  });

  it("a prévia e a troca que o servidor recusa mostram o motivo e nada muda", async () => {
    seedEtf({ answers: { s1: true } });
    const refusal = (title: string) =>
      HttpResponse.json(
        { code: "validation", title, status: 422 },
        { status: 422, headers: { "Content-Type": "application/problem+json" } },
      );
    server.use(
      http.get("*/assets/:id/questionnaire-preview", () => refusal("Prévia indisponível agora.")),
      http.patch("*/assets/:id", () => refusal("Troca recusada agora.")),
    );
    const { dialog, user } = await openNota();
    await user.click(within(dialog).getByRole("button", { name: "Ver como fica" }));
    expect(await within(dialog).findByText("Prévia indisponível agora.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Confirmar a troca" }));
    expect(await screen.findByText("Troca recusada agora.")).toBeInTheDocument();
    expect(within(dialog).getByRole("note")).toHaveTextContent("FICB11 é um ETF e tem um questionário próprio");
    expect(getDb().assets.find((a) => a.id === "a-ficb")?.questionnaire_choice).toBeUndefined();
  });

  it("o servidor recusa, na prévia e na troca, o questionário fora das opções da classe", async () => {
    seedEtf({
      id: "a-hash",
      asset_class: "crypto",
      symbol: "HASH11",
      etf: { venue: "b3", evidence: "tax_instrument", suggested: "etf_crypto" },
    });
    const preview = await questionnaireApi.preview("a-hash", "stocks").catch((e: unknown) => e);
    expect(preview).toBeInstanceOf(ApiError);
    expect((preview as ApiError).status).toBe(422);
    const patch = await api.updateAsset("a-hash", { questionnaire: "stocks" }).catch((e: unknown) => e);
    expect((patch as ApiError).status).toBe(422);
    expect(getDb().assets.find((a) => a.id === "a-hash")?.questionnaire_choice).toBeUndefined();
  });

  it("o ETF de cripto com nota na mão mantém a nota e mostra o questionário", async () => {
    seedEtf({
      id: "a-hash",
      asset_class: "crypto",
      symbol: "HASH11",
      display_name: "Hashdex Nasdaq Crypto Index",
      listed_on_b3: true,
      score_override: 6,
      etf: { venue: "b3", evidence: "tax_instrument", suggested: "etf_crypto" },
    });
    const { dialog } = await openNota("HASH11", "Criptomoedas");
    expect(within(dialog).getByRole("region", { name: "Tipo do questionário" })).toHaveTextContent(
      "ETF de cripto: o instrumento do imposto dele é ETF.",
    );
    expect(within(dialog).getByRole("switch", { name: /Definir a nota na mão/ })).toBeChecked();
  });
});

describe("Carteira e Critérios", () => {
  it("um aviso só lista os ETFs que podem trocar e abre a aba Nota", async () => {
    seedEtf({ answers: { s1: true } });
    const { user } = renderApp("carteira");
    const notice = await screen.findByRole("region", { name: "ETFs que podem trocar de questionário" });
    expect(notice).toHaveTextContent("1 ativo é ETF e responde o questionário de empresas");
    await user.click(within(notice).getByRole("button", { name: "Ver como fica FICB11" }));
    const dialog = await screen.findByRole("dialog", { name: "FICB11" });
    expect(within(dialog).getByRole("tab", { name: "Nota" })).toHaveAttribute("aria-selected", "true");
  });

  it("Critérios tem o grupo de ETF com o núcleo, os blocos e o complemento, todos abertos", async () => {
    seedEtf();
    renderApp("criterios");
    const group = await screen.findByRole("region", { name: /Fundos de índice/ });
    const core = within(group).getByRole("region", { name: "Núcleo: todo ETF" });
    expect(core).toHaveTextContent("6 perguntas · entra em todo ETF, de qualquer tipo · 1 ativo usa");
    await waitFor(() => expect(core).toHaveTextContent("Responde sozinha: Volume médio acima de R$ 1 milhão"));
    for (const name of [
      "Bloco A: índice amplo",
      "Bloco B: setorial, fator ou tema",
      "Bloco C: renda fixa",
      "Bloco D: cripto",
      "Complemento internacional: o câmbio",
      "Complemento internacional: o custo em cascata",
    ]) {
      expect(within(group).getByRole("region", { name })).toBeInTheDocument();
    }
  });
});
