import type { AssetClass } from "../../api/types";
import { plural } from "../../lib/format";
import { pathClassName } from "../strategy/strategyStory";

/*
 * Textos do Aportar que a frente C reorganizou (2026-12-09): "A cesta de hoje"
 * com uma linha por classe e "Para estudar" com o aviso inteiro uma vez e a
 * parte de cada ativo na linha dele. Funções puras.
 */

/** Uma linha da régua já carregada: membro da cesta e se está na carteira. */
type MemberRow = { selected: boolean; in_portfolio: boolean };

/** Uma classe da cesta, com os membros e quantos deles já estão na carteira. */
export type BasketTodayClass = { asset_class: AssetClass; members: number; inPortfolio: number };

/**
 * Os membros de cada classe a partir das linhas da régua. Serve tanto à régua
 * inteira (filtra os membros) quanto à resposta só com os membros
 * (`status=members`), que já vem filtrada.
 */
export function basketTodayClasses(pages: ReadonlyArray<{ asset_class: AssetClass; rows: readonly MemberRow[] }>): BasketTodayClass[] {
  return pages.map((page) => {
    const members = page.rows.filter((row) => row.selected);
    return { asset_class: page.asset_class, members: members.length, inPortfolio: members.filter((row) => row.in_portfolio).length };
  });
}

/** "13 membros em 3 classes": a soma, antes da linha de cada classe. */
export function basketTodayTotal(classes: readonly BasketTodayClass[]): string {
  const members = classes.reduce((sum, c) => sum + c.members, 0);
  const count = classes.length;
  return `${members} ${plural(members, ["membro", "membros"])} em ${count} ${plural(count, ["classe", "classes"])}`;
}

/** A linha de uma classe: "Ações Nacionais: 5 membros, 2 na sua carteira". */
export function basketTodayLine(item: BasketTodayClass): string {
  const outside = item.members - item.inPortfolio;
  const members = `${item.members} ${plural(item.members, ["membro", "membros"])}`;
  if (item.members === 0) return `${pathClassName(item.asset_class)}: nenhum membro`;
  if (outside === 0) return `${pathClassName(item.asset_class)}: ${members}, todos na sua carteira`;
  return `${pathClassName(item.asset_class)}: ${members}, ${item.inPortfolio} na sua carteira`;
}

/**
 * O aviso de estudar, inteiro, uma vez acima da lista de "Para estudar": o que
 * vale para todo ativo da lista. A parte de cada um (quantas perguntas o dado
 * público responde) fica na linha dele.
 */
export const STUDY_NOTICE =
  "Todos aqui estão fora da sua carteira: a nota de cada um é só a parte que o dado público responde das suas perguntas. Antes de qualquer aporte, estude o ativo e responda todas as perguntas dele; só depois de cadastrado e avaliado por você ele entra no plano.";

/** A parte do aviso que muda de ativo para ativo, na linha dele. */
export function studyLineNotice(answered: number, questions: number): string {
  return `Fora da sua carteira. Esta nota é só a parte que o dado público responde: ${answered} de ${questions} ${plural(questions, ["pergunta", "perguntas"])} dos seus critérios.`;
}
