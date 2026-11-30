import type { FundProperties, FundProperty, PropertyKind, VacancyPoint } from "../../api/fundPropertiesTypes";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatPoints, joinNames, plural } from "../../lib/format";
import { direction } from "../../lib/story";
import { KIND_ORDER, stateName } from "./fundPropertiesText";

/*
 * Os títulos-conclusão da seção "Imóveis" da folha do ativo (docs/design.md,
 * "Gráficos e números"): cada um é uma regra pura sobre o que o fundo declarou,
 * fato com número, nunca conselho. O estado de cada imóvel é lido do endereço
 * (a CVM não tem coluna de UF), então os títulos dizem quantos imóveis o têm.
 */

/** O que mede a barra de cada estado: a parte da receita (quando o fundo a informa de modo usável) ou os imóveis. */
export type StateMeasure = "revenue" | "count";

/** Os imóveis de um estado (ou os sem estado, `state: null`). */
export type StateGroup = {
  key: string;
  state: string | null;
  label: string;
  count: number;
  /** Soma das áreas, só quando todos os imóveis do grupo têm área. */
  area: number | null;
  /** Soma das partes da receita (fração de 0 a 1), só quando o fundo as informa de modo usável. */
  revenue: number | null;
};

const percent = (fraction: number, digits = 0) => formatPercent(fraction * 100, digits);

const sum = (values: readonly number[]) => values.reduce((total, value) => total + value, 0);

export const isRental = (property: FundProperty) => property.kind === "rental";

/** Os imóveis que respondem à pergunta: os para renda acabados, ou todos quando o fundo não tem nenhum. */
export function mainProperties(properties: readonly FundProperty[]): FundProperty[] {
  const rental = properties.filter(isRental);
  return rental.length > 0 ? rental : [...properties];
}

/** Se a parte da receita de cada imóvel dá para usar (a soma faz sentido). */
export const revenueUsable = (data: Pick<FundProperties, "revenue">): boolean => data.revenue.value !== null;

/** A quantidade por tipo, em palavras: "2 para renda em construção, 1 para venda e 1 terreno". */
export function describeKinds(properties: readonly FundProperty[], skip: PropertyKind | null = "rental"): string {
  const phrases = KIND_ORDER.filter((kind) => kind !== skip).flatMap((kind) => {
    const count = properties.filter((p) => p.kind === kind).length;
    if (count === 0) return [];
    switch (kind) {
      case "rental":
        return [`${count} para renda`];
      case "rental_construction":
        return [`${count} para renda em construção`];
      case "sale":
        return [`${count} para venda`];
      case "sale_construction":
        return [`${count} para venda em construção`];
      case "land":
        return [`${count} ${plural(count, ["terreno", "terrenos"])}`];
    }
  });
  return joinNames(phrases);
}

/** Os estados distintos dos imóveis que têm estado no endereço. */
function distinctStates(properties: readonly FundProperty[]): string[] {
  return [...new Set(properties.flatMap((p) => (p.state === null ? [] : [p.state])))];
}

/** Quantos dos imóveis têm o estado lido do endereço. */
export const locatedCount = (properties: readonly FundProperty[]) => properties.filter((p) => p.state !== null).length;

/** " em 5 estados", " em SP", ", 9 deles em 4 estados" ou nada quando nenhum endereço diz o estado. */
function placesPhrase(properties: readonly FundProperty[]): string {
  const states = distinctStates(properties);
  if (states.length === 0) return "";
  const where = states.length === 1 ? `em ${states[0]}` : `em ${states.length} estados`;
  return locatedCount(properties) === properties.length ? ` ${where}` : `, ${locatedCount(properties)} deles ${where}`;
}

/** O trecho sobre o maior imóvel: pela parte da receita, ou pela área quando o fundo não informa a receita. */
function largestPhrase(base: readonly FundProperty[], data: Pick<FundProperties, "revenue">): string {
  if (revenueUsable(data)) {
    const top = Math.max(...base.map((p) => p.revenue_share ?? 0));
    if (top > 0) return base.length === 1 ? `; responde por ${percent(top)} da receita` : `; o maior responde por ${percent(top)} da receita`;
  }
  const areas = base.map((p) => p.area);
  if (base.length > 1 && areas.every((area): area is number => area !== null)) {
    return `; o maior tem ${percent(Math.max(...areas) / sum(areas))} da área`;
  }
  return "";
}

/**
 * O título da lista: quantos imóveis, em quantos estados e quanto pesa o maior
 * ("12 imóveis em 5 estados; o maior responde por 18% da receita"). Sem receita
 * informada, o maior é pela área; sem imóvel para renda acabado, o título diz o
 * que o fundo tem.
 */
export function listTitle(data: Pick<FundProperties, "properties" | "revenue">): string {
  const { properties } = data;
  if (properties.length === 0) return "Imóveis do fundo";
  const rental = properties.filter(isRental);
  if (rental.length === 0) return `Nenhum imóvel para renda acabado: ${describeKinds(properties)}`;
  return `${rental.length} ${plural(rental.length, ["imóvel", "imóveis"])}${placesPhrase(rental)}${largestPhrase(rental, data)}`;
}

/** O que a lista é: o informe, os outros tipos de imóvel e a unidade. */
export function listSubtitle(data: Pick<FundProperties, "properties" | "reference_date">): string {
  const date = data.reference_date ? ` de ${isoDay(data.reference_date, true)}` : "";
  const others = data.properties.some(isRental) ? describeKinds(data.properties) : "";
  const more = others === "" ? "" : `; mais ${others}`;
  return `Informe trimestral${date}${more}. Área em m²; o resto como o fundo declarou`;
}

/**
 * A ordem da lista: os imóveis para renda primeiro, depois os outros tipos; em
 * cada tipo, do que mais pesa na receita (quando o fundo a informa de modo
 * usável) ou, sem ela, do maior em área. Estável: o que empata fica na ordem do
 * informe.
 */
export function sortedProperties(properties: readonly FundProperty[], usable: boolean): FundProperty[] {
  const weight = (p: FundProperty) => (usable ? (p.revenue_share ?? 0) : (p.area ?? 0));
  return properties
    .map((property, index) => ({ property, index }))
    .sort(
      (a, b) =>
        KIND_ORDER.indexOf(a.property.kind) - KIND_ORDER.indexOf(b.property.kind) ||
        weight(b.property) - weight(a.property) ||
        a.index - b.index,
    )
    .map(({ property }) => property);
}

/** Os grupos por estado, do maior para o menor (pela receita, ou pela quantidade); os sem estado ficam por último. */
export function stateGroups(base: readonly FundProperty[], usable: boolean): StateGroup[] {
  const make = (state: string | null, members: FundProperty[]): StateGroup => {
    const areas = members.map((p) => p.area);
    return {
      key: state ?? "none",
      state,
      label: state === null ? "Sem estado no endereço" : stateName(state),
      count: members.length,
      area: areas.every((area): area is number => area !== null) ? sum(areas) : null,
      revenue: usable ? sum(members.map((p) => p.revenue_share ?? 0)) : null,
    };
  };
  const located = distinctStates(base).map((state) =>
    make(
      state,
      base.filter((p) => p.state === state),
    ),
  );
  const measure = (group: StateGroup) => group.revenue ?? group.count;
  located.sort((a, b) => measure(b) - measure(a) || b.count - a.count || a.key.localeCompare(b.key, "pt-BR"));
  const unlocated = base.filter((p) => p.state === null);
  return unlocated.length > 0 ? [...located, make(null, unlocated)] : located;
}

export const measureOf = (data: Pick<FundProperties, "revenue">): StateMeasure => (revenueUsable(data) ? "revenue" : "count");

/** O título da visão por estado, ou `null` quando nenhum endereço diz o estado. */
export function stateTitle(data: Pick<FundProperties, "properties" | "revenue">): string | null {
  const base = mainProperties(data.properties);
  const groups = stateGroups(base, revenueUsable(data));
  const located = groups.filter((g) => g.state !== null);
  const top = located[0];
  if (!top) return null;
  const missing = base.length - locatedCount(base);
  const tail = missing > 0 ? `; ${missing} sem estado no endereço` : "";
  if (revenueUsable(data) && (top.revenue ?? 0) > 0) {
    return `${top.label} responde por ${percent(top.revenue ?? 0)} da receita do fundo${tail}`;
  }
  if (located.length === 1 && missing === 0) {
    return base.length === 1 ? `O imóvel fica em ${top.label}` : `Os ${base.length} imóveis ficam em ${top.label}`;
  }
  const leaders = located.filter((g) => g.count === top.count);
  if (leaders.length > 1) {
    return `${joinNames(leaders.map((g) => g.state ?? g.label))} reúnem ${top.count} ${plural(top.count, ["imóvel", "imóveis"])} cada${tail}`;
  }
  return `${top.label} reúne ${top.count} dos ${base.length} ${plural(base.length, ["imóvel", "imóveis"])}${tail}`;
}

/** O que a visão por estado mede. */
export function stateSubtitle(data: Pick<FundProperties, "revenue">): string {
  return revenueUsable(data)
    ? "Parte da receita do fundo que vem dos imóveis de cada estado, como o fundo declarou; estado lido do endereço"
    : "Imóveis por estado, lido do endereço que o fundo declarou (o fundo não informa a receita por imóvel de modo usável)";
}

/** "Estado lido do endereço em 9 dos 12 imóveis.", ou `null` quando todos têm estado. */
export function locationNote(properties: readonly FundProperty[]): string | null {
  const base = mainProperties(properties);
  const located = locatedCount(base);
  if (base.length === 0 || located === base.length) return null;
  if (located === 0) return "Os endereços que o fundo declarou não dizem o estado.";
  return `A CVM não tem coluna de estado: o Prumo o lê do endereço, e ele aparece em ${located} dos ${base.length} imóveis.`;
}

/** Por que a parte da receita de cada imóvel não aparece, ou `null` quando aparece. */
export function revenueNote(data: Pick<FundProperties, "revenue" | "properties">): string | null {
  if (revenueUsable(data) || !data.properties.some(isRental)) return null;
  return data.revenue.gap === "implausible"
    ? "A soma da receita por imóvel que o fundo declarou passa de 100% (ou tem parte negativa): erro de preenchimento, então não a usei."
    : "O fundo não informou a receita por imóvel neste informe.";
}

/** O aviso de quando o informe deste fundo é mais velho que o mais novo da CVM, ou `null`. */
export function staleNote(data: Pick<FundProperties, "reference_date" | "newest_reference_date">): string | null {
  const { reference_date: own, newest_reference_date: newest } = data;
  if (!own || !newest || own >= newest) return null;
  return `O informe mais novo deste fundo é de ${isoDay(own, true)}; o de ${isoDay(newest, true)} já chegou à CVM para outros fundos e este ainda não.`;
}

/**
 * O aviso dos trimestres em que o servidor deixou a vacância sem número porque
 * três ou mais imóveis declaram, quase todos, 100% vagos (`implausible`: o campo costuma
 * vir preenchido com "sim"). Na lista só importa o último informe; na linha, os
 * que aparecem nela. `null` quando nenhum trimestre foi deixado de fora.
 */
export function vacancyNote(points: readonly VacancyPoint[], scope: "latest" | "all"): string | null {
  const flagged = (scope === "latest" ? points.slice(-1) : points).filter((p) => p.vacancy.gap === "implausible");
  if (flagged.length === 0) return null;
  const when = (p: VacancyPoint) => `${isoDay(p.reference_date, true)} (${p.properties} imóveis)`;
  return `Em ${joinNames(flagged.map(when))}, quase todos os imóveis declaram vacância de 100%, o que costuma ser o campo preenchido com "sim": o Prumo não usa ${flagged.length === 1 ? "esse trimestre" : "esses trimestres"} na linha da vacância.`;
}

/** Quantos trimestres há entre duas datas de fim de trimestre. */
function quartersBetween(from: string, to: string): number {
  const [fromYear, fromMonth] = from.split("-").map(Number);
  const [toYear, toMonth] = to.split("-").map(Number);
  if (!fromYear || !fromMonth || !toYear || !toMonth) return 0;
  return Math.round(((toYear - fromYear) * 12 + (toMonth - fromMonth)) / 3);
}

/** Os pontos da linha que têm vacância, do mais velho ao mais novo. */
export function knownVacancy(points: readonly VacancyPoint[]): Array<VacancyPoint & { value: number }> {
  return points.flatMap((p) => (p.vacancy.value === null ? [] : [{ ...p, value: p.vacancy.value }]));
}

/**
 * O título da vacância: de quanto a quanto, em quantos trimestres ("A vacância
 * caiu 2,1 p.p. em 3 trimestres, de 6,2% para 4,1%"). Com um ponto só, o
 * número e a data; sem nenhum, só o que o gráfico é.
 */
export function vacancyTitle(points: readonly VacancyPoint[]): string {
  const known = knownVacancy(points);
  const first = known[0];
  const last = known.at(-1);
  if (!first || !last) return "Vacância do fundo por trimestre";
  if (first === last) return `Vacância de ${percent(last.value, 1)} no informe de ${isoDay(last.reference_date, true)}`;
  const diff = (last.value - first.value) * 100;
  const quarters = quartersBetween(first.reference_date, last.reference_date);
  const span = `${quarters} ${plural(quarters, ["trimestre", "trimestres"])}`;
  const dir = direction(diff, 0.05);
  if (dir === "flat") return `A vacância ficou em ${percent(last.value, 1)} em ${span}`;
  const verb = dir === "up" ? "subiu" : "caiu";
  return `A vacância ${verb} ${formatPoints(Math.abs(diff))} em ${span}, de ${percent(first.value, 1)} para ${percent(last.value, 1)}`;
}

/** O que a linha mede: a vacância física, a unidade e o período. */
export function vacancySubtitle(points: readonly VacancyPoint[]): string {
  const first = points[0];
  const last = points.at(-1);
  const span = first && last && first !== last ? `, de ${isoDay(first.reference_date, true)} a ${isoDay(last.reference_date, true)}` : "";
  return `Vacância física: % da área vaga dos imóveis para renda acabados, no fim de cada trimestre${span}`;
}

/** Como a seção se mostra: a lista, só um aviso (fundo de tijolo sem imóvel no informe) ou nada. */
export type SectionMode = "list" | "notice" | "hidden";

/**
 * Fundo de papel ou de fundos que não lista imóvel não ganha seção (sem seção
 * vazia); o de tijolo ou híbrido sem imóvel no informe ganha o aviso do porquê.
 */
export function sectionMode(data: Pick<FundProperties, "status" | "fund_type">): SectionMode {
  if (data.status === "ok") return "list";
  if (data.status === "unknown_fund") return "hidden";
  return data.fund_type === "brick" || data.fund_type === "hybrid" ? "notice" : "hidden";
}

/** O aviso de um fundo de tijolo ou híbrido sem imóvel no informe. */
export function noticeText(data: Pick<FundProperties, "status" | "reference_date">): string {
  if (data.status === "no_properties" && data.reference_date) {
    return `O informe trimestral de ${isoDay(data.reference_date, true)} não lista imóveis deste fundo.`;
  }
  return "Este fundo não aparece nos informes trimestrais da CVM que o Prumo leu.";
}

/** Os dados de cada visão existem? A linha pede dois trimestres com vacância; o estado, um endereço que o diga. */
export function availableViews(data: Pick<FundProperties, "properties" | "vacancy_history">): Array<"list" | "states" | "vacancy"> {
  const views: Array<"list" | "states" | "vacancy"> = ["list"];
  if (locatedCount(mainProperties(data.properties)) > 0) views.push("states");
  if (knownVacancy(data.vacancy_history).length >= 2) views.push("vacancy");
  return views;
}
