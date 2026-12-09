import { describe, expect, it } from "vitest";
import type { BasketExclusion, Candidate } from "../../api/basketTypes";
import { ASSET_CLASSES } from "../../api/types";
import { createMoney } from "../../lib/money";
import { offending } from "../../test/bannedWords";
import { CANDIDATE_SEEDS, DEFAULT_SETTINGS, assetCriteriaOf, candidatesPage, rowCriteriaOf } from "../../test/basketFake";
import * as story from "./criteriaStory";

const money = createMoney(false);
const counts = (yes: number, no: number, noData = 0, out = 0) => ({ yes, no, no_data: noData, out_of_scale: out });
const evidence = (reason: "missing_figure" | "no_cvm_data" | null) => ({ source: "none" as const, period: null, facts: [], reason });

describe("criteriaStory: a régua dos seus critérios", () => {
  it("aviso fixo de quem está fora, no texto exato da proposta § 1.4", () => {
    expect(story.outsideNotice(6, 18)).toBe(
      "Fora da sua carteira. Esta nota é só a parte que o dado público responde: 6 de 18 perguntas dos seus critérios. Antes de qualquer aporte, estude o ativo e responda todas as perguntas dele; só depois de cadastrado e avaliado por você ele entra no plano.",
    );
    expect(story.shortOutside(0, 1)).toBe("Fora da carteira: só a parte calculável (0 de 1 pergunta)");
  });

  it("contagem, aderência com uma casa e o estado de dado insuficiente", () => {
    expect(story.countsText(counts(5, 1, 1, 2))).toBe("5 sim · 1 não · 1 sem dado · 2 fora da régua");
    expect(story.countsParts(counts(3, 0))).toEqual(["3 sim", "0 não"]);
    expect(story.formatAdherence(84.615)).toBe("84,6%");
    expect(story.formatAdherence(100)).toBe("100,0%");
    expect(story.adherenceText({ ...counts(6, 0, 1), adherence_percent: 84.6, sufficient: true })).toBe("84,6% da régua · 6 de 7 respondidas");
    expect(story.adherenceText({ ...counts(1, 0, 8), adherence_percent: 56.3, sufficient: false })).toBe("dado insuficiente (1 de 9)");
    expect(story.adherenceText({ ...counts(0, 0), adherence_percent: null, sufficient: false })).toBe("nenhuma pergunta ligada");
    expect(story.isSufficient(counts(3, 0, 3))).toBe(true);
    expect(story.isSufficient(counts(2, 0, 0))).toBe(false);
    expect(story.isSufficient(counts(3, 0, 4))).toBe(false);
  });

  it("sinal escrito com o menos de verdade (U+2212)", () => {
    expect(story.signed(-3)).toBe("−3");
    expect(story.signed(12)).toBe("+12");
    expect(story.rangeText([-10, 18])).toBe("de −10 a +18");
    expect(story.portfolioBadge(9)).toBe("na carteira · nota completa +9");
    expect(story.portfolioBadge(null)).toBe("na carteira");
    expect(story.insideLine(null)).toBe("Na sua carteira, ainda sem nota sua.");
    expect(story.insideLine(-2)).toBe("Na sua carteira: nota completa −2, com as suas respostas.");
  });

  it("título da seção: todas respondidas, parte, sem regra e sem questionário", () => {
    expect(story.criteriaHeadline(counts(6, 0, 1), "real_estate")).toBe("O dado público responde 6 das suas 7 perguntas ligadas de FII: 6 sim e 0 não.");
    expect(story.criteriaHeadline(counts(5, 2), "stocks")).toBe("O dado público responde as suas 7 perguntas ligadas de ação: 5 sim e 2 não.");
    expect(story.criteriaHeadline(counts(0, 0), "etf")).toBe("Nenhuma pergunta sua de ETF tem regra automática: não há parte calculável.");
    expect(story.criteriaHeadline(counts(0, 0), null)).toMatch(/^Nenhuma pergunta sua ligada/);
    expect(story.rangeFooter([-6, 18], 12)).toBe("Nota completa possível: de −6 a +18. Faltam 12 perguntas que só você responde.");
    expect(story.rangeFooter([0, 2], 1)).toBe("Nota completa possível: de 0 a +2. Falta 1 pergunta que só você responde.");
  });

  it("evidência sem dado: a fonte é a CVM na B3 e a SEC nos EUA", () => {
    expect(story.blankEvidenceText(evidence("missing_figure"))).toBe("Sem dado: a CVM não traz o número de algum dos anos. Conta zero na parte calculável.");
    expect(story.blankEvidenceText(evidence("missing_figure"), "us")).toBe("Sem dado: a SEC não traz o número de algum dos anos. Conta zero na parte calculável.");
    expect(story.outEvidenceText(evidence("no_cvm_data"), "us")).toBe("A SEC não tem dado deste ativo.");
    expect(story.blankEvidenceText(evidence(null))).toMatch(/^Sem dado: .+\. Conta zero na parte calculável\.$/);
    expect(story.outEvidenceText(evidence(null))).toMatch(/^[A-ZÀ-Ú]/);
  });

  it("estado da leitura, B3 e EUA", () => {
    expect(story.readingText("ready")).toBeNull();
    expect(story.readingText("pending")).toMatch(/^Dado em leitura/);
    expect(story.readingText("pending", "us")).toMatch(/SEC e o Yahoo/);
    expect(story.readingText("sec_disabled")).toMatch(/desligada/);
    expect(story.readingText("no_sec_data")).toMatch(/não tem balanço/);
  });

  it("endereço de estudar chega na seção da Página do ativo", () => {
    expect(story.studyHref("FAKE11")).toBe("#/mercado/ativo/FAKE11?secao=seus-criterios");
    expect(story.tickKind(true)).toBe("yes");
    expect(story.tickKind(false)).toBe("no");
    expect(story.tickKind(null)).toBe("none");
  });

  it("o seu número do Rastreador: um, vários e nenhum papel da carteira", () => {
    const held = (symbol: string, adherence: number) => ({ symbol, criteria: { ...counts(5, 1, 1), adherence_percent: adherence, coverage_percent: 85, sufficient: true, in_portfolio: true, full_score: 8 } });
    expect(story.screenerYours([held("ITSA4", 85.7)])).toBe("No papel da sua carteira nesta tabela, ITSA4, a régua dos seus critérios está em 85,7%.");
    expect(story.screenerYours([held("ITSA4", 85.7), held("KNRI11", 70)])).toBe("Nos 2 papéis da sua carteira nesta tabela, a régua dos seus critérios vai de 70,0% a 85,7%.");
    expect(story.screenerYours([{ symbol: "X", criteria: null }])).toBeNull();
  });

  it("resumo de quem está dentro e a linha de quem está fora", () => {
    expect(story.insideSummary({ ...counts(6, 1, 1), full_score: 9 })).toBe("Na sua carteira, a nota completa é +9, com as suas respostas. A parte calculável: 6 sim · 1 não · 1 sem dado.");
    expect(story.insideSummary({ ...counts(0, 0), full_score: null })).toBe("Na sua carteira, ainda sem nota sua.");
    expect(story.outsideSubline({ ...counts(6, 0, 1), adherence_percent: 100, sufficient: true, full_score_range: [-6, 18] })).toBe("100,0% da régua · nota completa possível de −6 a +18");
    expect(story.outsideSubline({ ...counts(1, 0, 8), adherence_percent: 56, sufficient: false, full_score_range: null })).toBe("dado insuficiente (1 de 9)");
  });

  it("estado de cada linha da cesta em todas as classes, sem palavra banida", () => {
    const texts: string[] = [];
    for (const c of ASSET_CLASSES) {
      for (const income of [false, true]) {
        const page = candidatesPage(c, CANDIDATE_SEEDS[c], DEFAULT_SETTINGS, "o-1", income);
        for (const row of page.rows) texts.push(story.basketState(row, DEFAULT_SETTINGS, money), story.scaleText(row, row.scale), story.liquidityText(row.liquidity, money));
      }
      for (const seed of CANDIDATE_SEEDS[c]) {
        const sheet = assetCriteriaOf(seed);
        texts.push(story.criteriaHeadline(sheet, sheet.scale), story.adherenceText({ ...rowCriteriaOf(seed) }));
        for (const item of sheet.items) texts.push(story.blankEvidenceText(item.evidence, sheet.market), story.outEvidenceText(item.evidence, sheet.market));
      }
    }
    expect(texts.length).toBeGreaterThan(50);
    expect(texts).toContain("na cesta");
    expect(texts.some((t) => t.startsWith("fora: "))).toBe(true);
    texts.push(story.SCREEN_NOTICE, story.TABLE_OUTSIDE_NOTICE, story.SEC_OFF_PANEL, story.EMPTY_STUDY_LIST, ...Object.values(story.CRITERIA_HOW));
    expect(offending(texts)).toEqual([]);
  });

  it("todo motivo de fora e de pulado tem frase própria", () => {
    const [row] = candidatesPage("br_stocks", CANDIDATE_SEEDS.br_stocks, DEFAULT_SETTINGS, null, false).rows as [Candidate];
    const base: Candidate = { ...row, selected: false, skipped: null, reading: "ready", market: "b3" };
    // Um por código do contrato: código novo sem entrada aqui não compila.
    const every: Record<BasketExclusion, true> = {
      no_calculable_score: true,
      insufficient_data: true,
      negative_calculable_score: true,
      negative_full_score: true,
      above_ceiling: true,
      ceiling_unavailable: true,
      no_price: true,
      low_liquidity: true,
      judicial_recovery: true,
      stopped: true,
      insufficient_history: true,
      no_income_data: true,
    };
    const reasons = Object.keys(every) as BasketExclusion[];
    const texts = reasons.map((excluded_reason) => story.exclusionText({ ...base, excluded_reason }, DEFAULT_SETTINGS, money));
    expect(new Set(texts).size).toBe(reasons.length);
    // Nenhum motivo cai no "fora" sem frase.
    expect(texts.filter((t) => t === "fora")).toEqual([]);
    // Objetivo de renda: quem não tem dado de provento sai da cesta (decisão do dono 3).
    expect(story.exclusionText({ ...base, excluded_reason: "no_income_data" }, DEFAULT_SETTINGS, money)).toBe("fora: sem dado de provento ainda");
    expect(story.exclusionText({ ...base, excluded_reason: null }, DEFAULT_SETTINGS, money)).toBe("fora");
    expect(story.exclusionText({ ...base, reading: "sec_disabled" }, DEFAULT_SETTINGS, money)).toBe("fora: a leitura da SEC está desligada");
    expect(story.exclusionText({ ...base, reading: "pending", market: "us" }, DEFAULT_SETTINGS, money)).toBe("fora: régua em leitura (lista de estudo)");
    expect(story.skipText({ code: "same_issuer", as: "ALFA4" }, DEFAULT_SETTINGS)).toBe("pulado: mesmo emissor que ALFA4");
    expect(story.skipText({ code: "segment_full", segment: "Tijolo · Logística" }, DEFAULT_SETTINGS)).toBe("pulado: já há 2 de Tijolo · Logística (seu teto por segmento)");
    expect(story.skipText({ code: "index_taken", as: "BOVX11" }, DEFAULT_SETTINGS)).toBe("pulado: mesmo índice que BOVX11");
    expect(story.skipText({ code: "basket_full" }, DEFAULT_SETTINGS)).toBe("elegível: a cesta já tem 5");
    expect(offending(texts)).toEqual([]);
  });
});
