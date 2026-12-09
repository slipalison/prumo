import { describe, expect, it } from "vitest";
import { OPEN_FILTER, type RulerFilter } from "../../api/basketTypes";
import { CANDIDATE_SEEDS, DEFAULT_SETTINGS, candidatesPage } from "../../test/basketFake";
import { offending } from "../../test/bannedWords";
import {
  basketPageHref,
  classCountLabel,
  contributeHref,
  defaultFilter,
  effectiveFilter,
  hasNoMark,
  legacyBasketHref,
  markShort,
  notPayingMark,
  pageCount,
  pageRange,
  parseShares,
  rulerLinkText,
  rulerStatus,
  stateShort,
  strategiesHref,
} from "./rulerStory";

/*
 * O texto da página Cesta (brief de 2026-12-09). FICTÍCIO: as sementes do
 * banco falso da cesta.
 */

const filterOf = (over: Partial<RulerFilter>): RulerFilter => ({ ...OPEN_FILTER, ...over });

/** A página de Ações Nacionais com um filtro (o banco falso aplica como o servidor). */
const pageWith = (filter: RulerFilter, income = false) =>
  candidatesPage("br_stocks", CANDIDATE_SEEDS.br_stocks, DEFAULT_SETTINGS, income ? "g-1" : "o-1", income, { filter, page: 1, pageSize: 50 });

describe("rulerStory", () => {
  it("decisões do dono 2 e 3: sem nenhum Não sempre; pagam proventos só no objetivo de renda", () => {
    expect(defaultFilter(false)).toEqual({ answers: "without_no", payer: "all", holding: "all" });
    expect(defaultFilter(true)).toEqual({ answers: "without_no", payer: "paying", holding: "all" });
  });

  it("busca e motivo passam por cima dos chips: o ativo buscado aparece, com a marca", () => {
    const chips = filterOf({ answers: "without_no", payer: "paying" });
    expect(effectiveFilter(chips)).toBe(chips);
    expect(effectiveFilter({ ...chips, q: "itsa" })).toMatchObject({ answers: "all", payer: "all", q: "itsa" });
    expect(effectiveFilter({ ...chips, reason: "liquidity" })).toMatchObject({ answers: "all", payer: "all" });
    expect(effectiveFilter({ ...chips, q: "   " })).toMatchObject({ answers: "without_no", payer: "paying" });
  });

  it("a frase de quem ficou fora conta primeiro os que não pagam, depois os com algum Não", () => {
    const income = filterOf({ answers: "without_no", payer: "paying" });
    const page = pageWith(income, true);
    const facets = page.facets;
    if (!facets) throw new Error("sem facets");
    const notPaying = facets.total - facets.paying;
    const out = facets.answers_out_paying;
    if (!out) throw new Error("sem answers_out_paying");
    // I5: quem não tem régua não é "com algum Não"; a soma fecha com quem ficou fora.
    expect(notPaying + out.with_no + out.no_criteria).toBe(facets.total - page.matched);
    const answers = [out.with_no > 0 ? `${out.with_no} com algum Não` : null, out.no_criteria > 0 ? `${out.no_criteria} sem parte calculável` : null].filter(Boolean);
    expect(rulerStatus(page, income, true, null)).toEqual({
      text: `${[`${notPaying} não pagam proventos (nada em 12 meses ou sem dado de provento)`, ...answers].join(", ").replace(/, ([^,]*)$/, " e $1")} ficaram fora`,
      action: { kind: "all", label: "Ver todos os 13" },
    });
    const worth = filterOf({ answers: "without_no" });
    const worthPage = pageWith(worth);
    const worthOut = worthPage.facets?.answers_out;
    expect(worthOut && worthOut.with_no + worthOut.no_criteria).toBe(13 - worthPage.matched);
    expect(worthOut?.no_criteria).toBeGreaterThan(0);
    expect(rulerStatus(worthPage, worth, true, null).text).toBe(`${worthOut?.with_no} com algum Não e ${worthOut?.no_criteria} sem parte calculável ficaram fora`);
    // Servidor de antes, sem a faceta: um número só, com as duas coisas no nome.
    const old = { ...worthPage, facets: worthPage.facets ? { ...worthPage.facets, answers_out: undefined } : null };
    expect(rulerStatus(old, worth, true, null).text).toBe(`${13 - worthPage.matched} com algum Não ou sem parte calculável ficaram fora`);
  });

  it("busca, motivo, tudo desligado e só a carteira dizem o que fazem", () => {
    const search = filterOf({ q: "varejo" });
    expect(rulerStatus(pageWith(search), search, false, null)).toEqual({
      text: '1 resultado para "varejo" em todos os 13',
      action: { kind: "clear", label: "Limpar busca" },
    });
    const reason = filterOf({ reason: "negative_calculable_score" });
    expect(rulerStatus(pageWith(reason), reason, false, "parte calculável negativa")).toEqual({
      text: "1 fora da cesta por parte calculável negativa, com ou sem Não",
      action: { kind: "clear", label: "Tirar o motivo" },
    });
    expect(rulerStatus(pageWith(OPEN_FILTER), OPEN_FILTER, false, null)).toEqual({ text: "Mostrando os 13", action: { kind: "reset", label: "Voltar ao padrão" } });
    expect(rulerStatus(pageWith(OPEN_FILTER), OPEN_FILTER, true, null).action).toBeNull();
    const held = filterOf({ holding: "in" });
    expect(rulerStatus(pageWith(held), held, false, null)).toEqual({ text: "Mostrando 1 de 13", action: { kind: "all", label: "Ver todos os 13" } });
  });

  it("I7: a ordem da regra ordena a régua inteira: membros, elegíveis que sobraram, pulados e os de fora, cada grupo pela caminhada", () => {
    const rows = pageWith(OPEN_FILTER).rows;
    const group = (r: (typeof rows)[number]) => {
      if (r.selected) return 0;
      if (r.skipped?.code === "basket_full") return 1;
      return r.skipped ? 2 : 3;
    };
    const page = candidatesPage("br_stocks", CANDIDATE_SEEDS.br_stocks, DEFAULT_SETTINGS, "o-1", false, { filter: OPEN_FILTER, page: 1, pageSize: 50 });
    const groups = page.rows.map(group);
    expect(groups).toEqual([...groups].sort((a, b) => a - b));
    // Dentro do grupo, a ordem da caminhada (a de selectBasket), não a do ticker.
    const walk = rows.map((r) => r.symbol);
    for (const g of [1, 2, 3]) {
      const inGroup = page.rows.filter((r) => group(r) === g).map((r) => r.symbol);
      expect(inGroup).toEqual(walk.filter((symbol) => inGroup.includes(symbol)));
    }
    const symbols = page.rows.map((r) => r.symbol);
    expect(symbols).not.toEqual([...symbols.slice(0, page.members), ...symbols.slice(page.members).sort((a, b) => a.localeCompare(b))]);
  });

  it("nada some sem contagem: quando o filtro não tira ninguém, a frase diz", () => {
    // Sem nenhum Não E com régua (quem não tem parte calculável sai pelo filtro de respostas).
    const seeds = CANDIDATE_SEEDS.br_stocks.filter((s) => s.no === 0 && s.yes + s.noData > 0 && s.symbol !== "BOVX11" && s.symbol !== "RECU3");
    const filter = filterOf({ answers: "without_no" });
    const page = candidatesPage("br_stocks", seeds, DEFAULT_SETTINGS, "o-1", false, { filter, page: 1, pageSize: 50 });
    expect(rulerStatus(page, filter, true, null)).toEqual({ text: `Nenhum ficou fora: os ${seeds.length} passam`, action: null });
  });

  it("a marca do Não diz quantos, só com o filtro ligado; nunca 'nota negativa'", () => {
    const on = filterOf({ answers: "without_no" });
    expect(hasNoMark({ no: 1 }, on)).toBe("tem 1 Não");
    expect(hasNoMark({ no: 2 }, on)).toBe("tem 2 Nãos");
    expect(hasNoMark({ no: 0 }, on)).toBeNull();
    expect(hasNoMark({ no: 3 }, OPEN_FILTER)).toBeNull();
    expect(offending([hasNoMark({ no: 1 }, on) ?? ""])).toEqual([]);
  });

  it("'não paga' com o motivo para quem parou, nunca pagou ou não tem dado; quem paga e o novo que paga não levam", () => {
    expect(notPayingMark({ payer: "pays" })).toBeNull();
    expect(notPayingMark({ payer: "young" })).toBeNull();
    expect(notPayingMark({ payer: null })).toBeNull();
    expect(notPayingMark({ payer: "stopped" })).toEqual({ label: "não paga", reason: "Parou de pagar: nada nos últimos 12 meses" });
    expect(notPayingMark({ payer: "never_paid" })?.reason).toBe("Nunca pagou proventos");
    expect(notPayingMark({ payer: "unknown" })?.reason).toBe("Sem dado de provento para dizer se paga");
  });

  it("a paginação nomeada e a contagem do seletor de classe", () => {
    expect(pageRange(1, 50, 103)).toBe("1–50 de 103");
    expect(pageRange(3, 50, 103)).toBe("101–103 de 103");
    expect(pageRange(1, 50, 0)).toBe("0 de 0");
    expect(pageCount(103, 50)).toBe(3);
    expect(pageCount(0, 50)).toBe(1);
    expect(classCountLabel({ matched: 61, total: 458 })).toBe("61 de 458");
    expect(rulerLinkText(873, 3)).toBe("Ver a régua inteira: 873 ativos em 3 classes");
    expect(rulerLinkText(1, 1)).toBe("Ver a régua inteira: 1 ativo em 1 classe");
  });

  it("os endereços levam objetivo e classes, e o antigo vai para a página nova", () => {
    const shares = [
      { asset_class: "br_stocks" as const, share: 60 },
      { asset_class: "br_reits" as const, share: 40 },
    ];
    expect(basketPageHref("g-1")).toBe("#/planejar/cesta?objetivo=g-1");
    expect(basketPageHref(null)).toBe("#/planejar/cesta");
    expect(basketPageHref("g-1", shares)).toBe("#/planejar/cesta?objetivo=g-1&cesta=br_stocks%3A60%2Cbr_reits%3A40");
    expect(strategiesHref("g-1", shares)).toBe("#/planejar/estrategias?objetivo=g-1&cesta=br_stocks%3A60%2Cbr_reits%3A40");
    // I3: o Aportar por um caminho, com as classes só quando o caminho tem (o formato do brief: mixParam).
    expect(contributeHref("g-1", { kind: "balanced" })).toBe("#/aportar?objetivo=g-1&caminho=balanced");
    expect(contributeHref("g-1", { kind: "directed", classes: shares })).toBe("#/aportar?objetivo=g-1&caminho=directed&cesta=br_stocks%3A60%2Cbr_reits%3A40");
    expect(contributeHref("g-1", { kind: "basket", classes: shares })).toBe("#/aportar?objetivo=g-1&caminho=basket&cesta=br_stocks%3A60%2Cbr_reits%3A40");
    expect(contributeHref("g-1", { kind: "basket", classes: [] })).toBe("#/aportar?objetivo=g-1&caminho=basket");
    expect(new URLSearchParams(contributeHref("g-1", { kind: "directed", classes: shares }).split("?")[1]).get("cesta")).toBe("br_stocks:60,br_reits:40");
    expect(parseShares("br_stocks:60,br_reits:40")).toEqual(shares);
    expect(parseShares("ouro:50,br_reits:x,br_stocks:0")).toBeNull();
    expect(parseShares(null)).toBeNull();
    expect(legacyBasketHref("#/planejar/estrategias?secao=estrategias-cesta&objetivo=g-1")).toBe("#/planejar/cesta?objetivo=g-1");
    expect(legacyBasketHref("#/planejar/estrategias?objetivo=g-1")).toBeNull();
    expect(legacyBasketHref("#/aportar?secao=estrategias-cesta")).toBeNull();
  });

  it("os selos curtos da linha de 40 px", () => {
    expect(markShort({ code: "cut", value: 47 })).toBe("Cortou 47%");
    expect(markShort({ code: "stopped" })).toBe("Parou");
    expect(markShort({ code: "short_history", value: 3 })).toBe("Média 3 anos");
    expect(stateShort({ selected: true, skipped: null })).toEqual({ label: "Na cesta", tone: "in" });
    expect(stateShort({ selected: false, skipped: { code: "basket_full" } })).toEqual({ label: "Elegível", tone: "eligible" });
    expect(stateShort({ selected: false, skipped: null })).toEqual({ label: "Fora", tone: "out" });
  });
});
