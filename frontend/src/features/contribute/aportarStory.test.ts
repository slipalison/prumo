import { describe, expect, it } from "vitest";
import { outsideNotice } from "../market/criteriaStory";
import { STUDY_NOTICE, basketTodayClasses, basketTodayLine, basketTodayTotal, studyLineNotice } from "./aportarStory";

/* "A cesta de hoje" por classe e o aviso de "Para estudar" (frente C, 2026-12-09). FICTÍCIO. */

describe("A cesta de hoje, uma linha por classe", () => {
  const pages = [
    {
      asset_class: "br_stocks" as const,
      rows: [
        { selected: true, in_portfolio: true },
        { selected: true, in_portfolio: false },
        { selected: false, in_portfolio: true },
      ],
    },
    { asset_class: "br_reits" as const, rows: [{ selected: true, in_portfolio: true }] },
    { asset_class: "intl_stocks" as const, rows: [{ selected: false, in_portfolio: false }] },
  ];

  it("conta só os membros, da régua inteira ou da resposta só com os membros", () => {
    expect(basketTodayClasses(pages)).toEqual([
      { asset_class: "br_stocks", members: 2, inPortfolio: 1 },
      { asset_class: "br_reits", members: 1, inPortfolio: 1 },
      { asset_class: "intl_stocks", members: 0, inPortfolio: 0 },
    ]);
    // `status=members`: as linhas já vêm só com os membros, e a conta é a mesma.
    const onlyMembers = pages.map((p) => ({ ...p, rows: p.rows.filter((r) => r.selected) }));
    expect(basketTodayClasses(onlyMembers)).toEqual(basketTodayClasses(pages));
  });

  it("a soma numa frase e cada classe numa linha, com quantos já estão na carteira", () => {
    const classes = basketTodayClasses(pages);
    expect(basketTodayTotal(classes)).toBe("3 membros em 3 classes");
    expect(basketTodayTotal(classes.slice(1, 2))).toBe("1 membro em 1 classe");
    expect(classes.map(basketTodayLine)).toEqual([
      "Ações Nacionais: 2 membros, 1 na sua carteira",
      "FIIs: 1 membro, todos na sua carteira",
      "Ações Internacionais: nenhum membro",
    ]);
  });
});

describe("Para estudar: o aviso inteiro uma vez, a parte de cada ativo na linha dele", () => {
  it("a linha leva a parte do aviso que muda de ativo para ativo, com o mesmo começo do aviso fixo", () => {
    expect(studyLineNotice(7, 20)).toBe("Fora da sua carteira. Esta nota é só a parte que o dado público responde: 7 de 20 perguntas dos seus critérios.");
    expect(studyLineNotice(1, 1)).toBe("Fora da sua carteira. Esta nota é só a parte que o dado público responde: 1 de 1 pergunta dos seus critérios.");
    expect(outsideNotice(7, 20).startsWith(studyLineNotice(7, 20))).toBe(true);
  });

  it("o aviso de cima traz a regra inteira: estudar e responder todas as perguntas antes de qualquer aporte", () => {
    const rest = outsideNotice(7, 20).slice(studyLineNotice(7, 20).length).trim();
    expect(STUDY_NOTICE.endsWith(rest)).toBe(true);
    expect(STUDY_NOTICE).toMatch(/^Todos aqui estão fora da sua carteira/);
  });
});
