import type { TypicalAsset } from "../../api/typicalMonthsTypes";
import { MONTH_NAMES, MONTH_SHORT } from "../../lib/dates";
import { joinNames } from "../../lib/format";
import { isUsual } from "../../lib/typicalMonths";

/*
 * Os títulos-conclusão dos meses em que costuma pagar (docs/design.md, "Gráficos e
 * números"): regras puras sobre o histórico que o servidor manda. Só descrevem o que
 * já aconteceu ("costuma" = pagou em pelo menos metade dos anos observados), nunca
 * dizem o que vai acontecer nem o que fazer.
 */

/** Os ativos com histórico para a conta (`ok`). */
export const withHistory = (assets: readonly TypicalAsset[]): TypicalAsset[] => assets.filter((a) => a.status === "ok");

/** Quantos ativos costumam pagar em cada mês, de janeiro a dezembro. */
export function usualCounts(assets: readonly TypicalAsset[]): number[] {
  return Array.from({ length: 12 }, (_, index) => withHistory(assets).filter((a) => a.months[index] && isUsual(a.months[index])).length);
}

/** Até quantos meses o título nomeia antes de só contar. */
const NAMED_LIMIT = 5;

/**
 * O título do calendário típico da carteira: em quantos meses algum ativo costuma
 * pagar e quais ficam sem pagamento habitual; com todos os meses cobertos, o mês que
 * mais ativos reúnem.
 */
export function calendarTitle(assets: readonly TypicalAsset[]): string {
  const ok = withHistory(assets);
  if (ok.length === 0) return "Meses em que os ativos costumam pagar";
  const counts = usualCounts(assets);
  const covered = counts.filter((c) => c > 0).length;
  const subject = ok.length === 1 ? "O ativo costuma" : "Algum ativo costuma";
  if (covered === 12) {
    if (ok.length === 1) return `${subject} pagar em todos os meses`;
    const top = Math.max(...counts);
    const topIndex = counts.indexOf(top);
    return `${subject} pagar em todos os meses; ${MONTH_NAMES[topIndex]} reúne mais: ${top} de ${ok.length} ativos`;
  }
  if (covered === 0) return `Nenhum mês se repete em metade dos anos ${ok.length === 1 ? "do ativo" : "dos ativos"}`;
  const empty = MONTH_SHORT.filter((_, index) => counts[index] === 0);
  const tail =
    empty.length <= NAMED_LIMIT
      ? `ficam sem pagamento habitual ${joinNames(empty)}`
      : `ficam ${empty.length} meses sem pagamento habitual`;
  return `${subject} pagar em ${covered} dos 12 meses; ${tail}`;
}

/** O "como ler" do calendário típico: o que mede e como se lê a escala (docs/design.md, "Como ler"). */
export const TYPICAL_MEASURES = "Em que meses do ano cada ativo costumou ter data com, nos últimos 5 anos fechados, e quantos ativos costumam pagar em cada mês.";
export const TYPICAL_SCALE =
  "Cada célula conta em quantos dos 5 anos o ativo pagou naquele mês: 5/5 foi todo ano, 1/5 uma vez só. É o padrão do passado, não um calendário garantido.";

/** O que a grade mede, sob o título. */
export const CALENDAR_SUBTITLE = "Em quantos dos últimos 5 anos cada ativo teve data com em cada mês; cor mais forte, mais anos";

/**
 * O título da seção de um ativo: em quais meses ele costuma pagar. Sem nenhum mês
 * que se repita, diz isso; com muitos, só conta.
 */
export function assetTitle(asset: Pick<TypicalAsset, "months">): string {
  const usual = asset.months.filter(isUsual);
  if (usual.length === 0) return "Nenhum mês se repete em metade dos anos";
  if (usual.length === 12) return "Costuma pagar todos os meses";
  if (usual.length > 6) return `Costuma pagar em ${usual.length} meses do ano`;
  return `Costuma pagar em ${joinNames(usual.map((m) => MONTH_SHORT[m.month - 1] ?? ""))}`;
}

/**
 * O "O seu número" do calendário típico (docs/design.md, "Como ler"): quantos
 * ativos costumam pagar num mês, em média, e o mês mais vazio, que é o que o
 * título não diz. Conta ativos, não reais. Sem ativo com histórico, `undefined`.
 */
export function typicalReading(assets: readonly TypicalAsset[]): string | undefined {
  const ok = withHistory(assets);
  if (ok.length === 0) return undefined;
  const counts = usualCounts(assets);
  const total = ok.length;
  const max = Math.max(...counts);
  const min = Math.min(...counts);
  if (max === 0) {
    return total === 1
      ? "O ativo não tem um mês de pagamento que se repita em metade dos anos."
      : `Nenhum dos ${total} ativos tem um mês de pagamento que se repita em metade dos anos.`;
  }
  if (total === 1) {
    const months = counts.filter((c) => c > 0).length;
    const rest = 12 - months;
    return rest === 0
      ? "Todo mês do ano tem pagamento habitual desse ativo."
      : `${months} dos 12 meses têm pagamento habitual desse ativo; nos outros ${rest}, o histórico não mostra pagamento que se repita.`;
  }
  if (max === min) return `Todo mês, ${min} dos ${total} ativos costumam pagar.`;
  const average = (counts.reduce((sum, c) => sum + c, 0) / 12).toLocaleString("pt-BR", { maximumFractionDigits: 1 });
  const emptiest = MONTH_NAMES[counts.indexOf(min)] ?? "";
  return `Em média, ${average} dos ${total} ativos costumam pagar em cada mês; o mês mais vazio, ${emptiest}, tem ${min === 0 ? "nenhum" : min}.`;
}
