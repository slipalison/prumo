import { describe, expect, it } from "vitest";
import type { CandidatesPage } from "../../api/basketTypes";
import { createMoney } from "../../lib/money";
import { offending } from "../../test/bannedWords";
import { CANDIDATE_SEEDS, DEFAULT_SETTINGS, candidatesPage, studyOf } from "../../test/basketFake";
import { signed } from "../market/criteriaStory";
import * as story from "./basketStory";

/*
 * O texto da cesta (telas-f2-h §§ 1 e 2) com as sementes do banco falso:
 * réguas misturadas (ação e ETF), incompleta, vazia, só carteira, olho
 * fechado. Nenhuma frase pode ter palavra banida. FICTÍCIO.
 */

const money = createMoney(false);
const hidden = createMoney(true);

const page = (assetClass: keyof typeof CANDIDATE_SEEDS, seeds = CANDIDATE_SEEDS[assetClass], settings = DEFAULT_SETTINGS): CandidatesPage =>
  candidatesPage(assetClass, seeds, settings, "o-1", false);

describe("basketStory: a cesta pelos seus critérios", () => {
  it("linha do quadro: membros por classe e quem está fora", () => {
    const basket = [
      { asset_class: "br_stocks" as const, members: 5, outside: 4 },
      { asset_class: "br_reits" as const, members: 5, outside: 4 },
    ];
    expect(story.boardClassesLine(basket)).toBe("Ações Nacionais: 5 · FIIs: 5, em partes iguais");
    expect(story.boardOutsideLine(basket)).toBe("8 de 10 fora da carteira: o cenário conta com eles; no Aportar, só os 2 da carteira recebem.");
    expect(story.boardOutsideLine([{ asset_class: "br_reits", members: 3, outside: 3 }])).toBe(
      "3 de 3 fora da carteira: o cenário conta com eles; no Aportar, nenhum recebe até você cadastrar e avaliar.",
    );
    expect(story.boardOutsideLine([{ asset_class: "br_reits", members: 2, outside: 1 }])).toBe(
      "1 de 2 fora da carteira: o cenário conta com ele; no Aportar, só o 1 da carteira recebe.",
    );
    expect(story.boardOutsideLine([{ asset_class: "br_reits", members: 4, outside: 0 }])).toBe("Os 4 membros já estão na sua carteira.");
    expect(story.boardOutsideLine([{ asset_class: "br_reits", members: 1, outside: 0 }])).toBe("O membro já está na sua carteira.");
    expect(story.boardOutsideLine([{ asset_class: "br_reits", members: 0, outside: 0 }])).toBeNull();
    expect(story.basketTodayLine(basket)).toBe("A cesta de hoje: Ações Nacionais 5 (1 na carteira) · FIIs 5 (1 na carteira).");
  });

  it("cabeçalho e título de cada classe: duas réguas, uma régua, incompleta e vazia", () => {
    const stocks = page("br_stocks");
    const reits = page("br_reits");
    expect(story.basketSummary([stocks, reits])).toBe("10 membros em 2 classes; 8 estão fora da sua carteira e ficam para estudar.");
    expect(story.basketClassTitle(stocks)).toBe("5 de 13 ativos de Ações Nacionais entram na cesta, medidos por duas réguas: 9 critérios de ação e 5 de ETF.");
    expect(story.basketClassTitle(reits)).toBe("5 de 10 FIIs entram na cesta pelos seus 7 critérios calculáveis");
    const short = page("br_reits", CANDIDATE_SEEDS.br_reits.slice(0, 2));
    expect(story.basketClassTitle(short)).toMatch(/^Só \d de 2 FIIs? passam? nas regras da cesta: ela sai com \d dos 5\.$/);
    const empty = page("br_reits", []);
    expect(story.basketClassTitle(empty)).toBe("Nenhum ativo de FIIs para medir pela régua dos seus critérios.");
    expect(story.basketSummary([empty])).toBe("A classe da cesta está sem membro.");
    expect(story.basketSummary([empty, empty])).toBe("Nenhuma classe da cesta tem membro.");
    const unlinked = page("br_reits", CANDIDATE_SEEDS.br_reits.map((s) => ({ ...s, yes: 0, no: 0, noData: 0, canYes: 0, canNo: 0 })));
    expect(story.basketClassTitle(unlinked)).toBe("Nenhum dos 10 FIIs passa nas regras da cesta; o motivo mais comum é sem parte calculável (10).");
    const inside = page("br_reits", CANDIDATE_SEEDS.br_reits.filter((s) => s.inPortfolio));
    expect(story.basketSummary([inside])).toMatch(/^(O membro já está|Os \d+ membros já estão) na sua carteira\.$/);
  });

  it("membros, motivos de fora, ordem da regra e as células", () => {
    const stocks = page("br_stocks");
    expect(story.membersLine(stocks.rows)).toBe("DELT3 · BOVX11 · FORT3 · ITSA4 (na carteira) · ALFA4");
    const reasons = story.exclusionCounts(stocks.rows);
    expect(reasons.map((r) => r.label)).toEqual(["sem parte calculável", "dado insuficiente", "parte calculável negativa", "liquidez abaixo do mínimo"]);
    expect(reasons.every((r) => r.count === 1)).toBe(true);
    const ordered = story.ruleOrder(stocks.rows);
    expect(ordered.slice(0, 5).map((r) => r.symbol)).toEqual(["DELT3", "BOVX11", "FORT3", "ITSA4", "ALFA4"]);
    const unranked = ordered.filter((r) => r.rank === null).map((r) => r.symbol);
    expect(unranked).toEqual([...unranked].sort((a, b) => a.localeCompare(b)));
    const itsa = stocks.rows.find((r) => r.symbol === "ITSA4");
    const delt = stocks.rows.find((r) => r.symbol === "DELT3");
    expect(itsa && story.fullScoreCell(itsa, signed)).toBe("+9 (sua)");
    expect(delt && story.fullScoreCell(delt, signed)).toBe("de −10 a +20 possível");
    expect(story.fullScoreCell({ in_portfolio: true, full_score: null, full_score_range: null }, signed)).toBe("ainda sem nota sua");
    expect(story.fullScoreCell({ in_portfolio: false, full_score: null, full_score_range: null }, signed)).toBe("—");
    expect(delt && story.scaleCell(delt)).toBe("7 critérios de ação");
    expect(delt && story.stateCell(delt, DEFAULT_SETTINGS, money)).toBe("na cesta");
  });

  it("o seu número: em reais pela média e pelos 12 meses; olho fechado em %", () => {
    const reits = page("br_reits");
    expect(story.basketYours(reits, money)).toMatch(/^Em partes iguais, cada R\$\s100,00 na cesta de FIIs pagou R\$\s[\d,]+ por mês pela média de até 5 anos \(12 meses: R\$\s[\d,]+\)\.$/);
    expect(story.basketYours(reits, hidden)).toMatch(/^A cesta de FIIs rende [\d,]+% ao ano em proventos pela média de até 5 anos; [\d,]+% pelos 12 meses\.$/);
    expect(story.basketYours(page("br_reits", []), money)).toBeNull();
  });

  it("Para estudar: título, vazio, origem e o plano sem compra", () => {
    const study = studyOf(page("br_reits").rows);
    expect(story.studyTitle(study)).toBe(`${study.length} membros da cesta estão fora da sua carteira: para estudar antes de qualquer aporte.`);
    expect(story.studyTitle(study.slice(0, 1))).toBe("1 membro da cesta está fora da sua carteira: para estudar antes de qualquer aporte.");
    expect(story.studyEmpty(0)).toBe("A cesta não tem membro fora da sua carteira: nada para estudar neste aporte.");
    expect(story.studyEmpty(1)).toBe("O membro da cesta já está na sua carteira: nada para estudar neste aporte.");
    expect(story.studyEmpty(3)).toBe("Os 3 membros da cesta já estão na sua carteira: nada para estudar neste aporte.");
    expect(story.studyOrigin({ asset_class: "br_reits", origin: "b3_fund" })).toBe("FIIs · B3");
    expect(story.studyOrigin({ asset_class: "intl_stocks", origin: "us_stock" })).toBe("Ações Internacionais · EUA, lista de estudo");
    expect(story.basketEmptyPlan(["br_reits"], 0).detail).toBe("Nenhum ativo passa nas regras da cesta nas classes escolhidas.");
    expect(story.basketEmptyPlan(["br_reits", "br_stocks"], 1).detail).toMatch(/de FIIs e Ações Nacionais .+ O membro está em Para estudar, logo abaixo\.$/);
    expect(story.basketEmptyPlan(["br_reits"], 4).detail).toMatch(/Os 4 estão em Para estudar/);
  });

  it("validação da regra: tamanho de 3 a 10 e teto por segmento de 1 a 10", () => {
    expect(story.sizeProblem("5")).toBeNull();
    expect(story.sizeProblem("2")).toBe("O tamanho vai de 3 a 10.");
    expect(story.sizeProblem("4.5")).toBe("O tamanho vai de 3 a 10.");
    expect(story.segmentProblem("1")).toBeNull();
    expect(story.segmentProblem("11")).toBe("O teto por segmento vai de 1 a 10.");
  });

  it("nenhuma frase da cesta tem palavra banida", () => {
    const pages = (["br_stocks", "br_reits", "intl_stocks", "us_reits"] as const).map((c) => page(c));
    const texts = [
      story.basketSummary(pages),
      ...pages.flatMap((p) => [
        story.basketClassTitle(p),
        story.membersLine(p.rows),
        story.basketYours(p, money) ?? "",
        story.basketYours(p, hidden) ?? "",
        ...story.exclusionCounts(p.rows).map((r) => r.label),
        ...p.rows.flatMap((r) => [story.scaleCell(r), story.fullScoreCell(r, signed), story.stateCell(r, DEFAULT_SETTINGS, money)]),
      ]),
      story.studyTitle(studyOf(pages.flatMap((p) => p.rows))),
      story.basketEmptyPlan(["br_reits"], 0).title,
      story.basketEmptyPlan(["br_reits"], 0).detail,
      story.basketEmptyPlan(["br_reits"], 2).detail,
      story.STUDY_RATE_INTRO,
    ];
    expect(offending(texts)).toEqual([]);
  });
});
