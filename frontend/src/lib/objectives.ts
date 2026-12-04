import type {
  Assumptions,
  ContributionSource,
  InflationSource,
  Objective,
  ObjectivesDefaults,
  Projection,
  ReturnSource,
  Scenarios,
} from "../api/objectivesTypes";
import { CLASS_META } from "./assetClasses";
import { formatPercent, plural } from "./format";
import type { Money } from "./money";
import { isoDay, MONTH_SHORT } from "./dates";


/** `2031-03` → `mar/2031`. Vazio se não for um mês. */
export function formatMonth(value: string | null): string {
  const match = /^(\d{4})-(\d{2})$/.exec(value ?? "");
  const name = match ? MONTH_SHORT[Number(match[2]) - 1] : undefined;
  return match && name ? `${name}/${match[1]}` : "";
}

/** `52` → `4 anos e 4 meses`; `1` → `1 mês`. */
export function formatDuration(months: number): string {
  const years = Math.floor(months / 12);
  const rest = months % 12;
  const parts: string[] = [];
  if (years > 0) parts.push(`${years} ${plural(years, ["ano", "anos"])}`);
  if (rest > 0 || years === 0) parts.push(`${rest} ${plural(rest, ["mês", "meses"])}`);
  return parts.join(" e ");
}

type Named = { kind: Objective["kind"]; asset_class: Objective["asset_class"]; income_mode?: Objective["income_mode"] };

/** O nome do objetivo, sem o valor da meta. */
export function objectiveName(objective: Named): string {
  if (objective.kind === "class_value" && objective.asset_class) return `Valor em ${CLASS_META[objective.asset_class].label}`;
  if (objective.kind === "monthly_income") {
    return objective.income_mode === "floor" ? "Renda mensal (todo mês)" : "Renda mensal (média)";
  }
  return "Patrimônio total";
}

/**
 * O nome do objetivo numa lista: com outro de mesmo nome na lista (degraus do
 * mesmo tipo), a meta vai junto, "Renda mensal (média) · R$ 500,00 por mês",
 * para nenhum ficar igual ao outro.
 */
export function listedName(objective: Named & Pick<Objective, "id" | "target">, all: ReadonlyArray<Named & Pick<Objective, "id">>, money: Money): string {
  const name = objectiveName(objective);
  const twin = all.some((o) => o.id !== objective.id && objectiveName(o) === name);
  return twin ? `${name} · ${targetText(objective, money)}` : name;
}

/** A meta escrita: "R$ 1 mi" ou "R$ 3.000 por mês". */
export function targetText(objective: Pick<Objective, "kind" | "target">, money: Money): string {
  return objective.kind === "monthly_income" ? `${money.brl(objective.target)} por mês` : money.brl(objective.target);
}

/**
 * Onde a conta estaciona, em reais de hoje: "R$ 346.601,30" ou "R$ 410,00 por
 * mês" na meta de renda. `null` sem teto.
 */
function stallText(projection: Projection, money: Money, income: boolean): string | null {
  if (projection.state !== "unreachable" || projection.ceiling === null) return null;
  const amount = money.brl(projection.ceiling);
  return income ? `${amount} por mês` : amount;
}

/**
 * A frase da data estimada (cenário base, meta em reais da época). `income`:
 * a meta é de renda (o teto é por mês).
 */
export function projectionText(projection: Projection, money: Money, income = false): string {
  switch (projection.state) {
    case "reached":
      // Na renda, a conta parte da previsão: o objetivo só chega com o recebido (decisão do dono, 2026-12-04).
      return income ? "Pela previsão, os ativos de hoje pagariam a meta; o objetivo é marcado quando o recebido chegar lá." : "A meta já foi atingida.";
    case "eta":
      return `No ritmo das premissas, a meta chega em ${formatMonth(projection.month)} (daqui a ${formatDuration(projection.months ?? 0)}).`;
    case "beyond":
      return "No ritmo das premissas, a meta leva mais de 100 anos. Revise o aporte ou a rentabilidade.";
    case "unreachable": {
      const stall = stallText(projection, money, income);
      return stall
        ? `Com estas premissas a conta estaciona em ${stall}, em reais de hoje, abaixo da meta: não chega nunca. Revise o aporte ou as premissas.`
        : "Com estas premissas nada leva a conta até a meta. Informe um aporte mensal ou revise as premissas.";
    }
  }
}

/** A frase do cenário base na tela de objetivos. */
export function baseText(projection: Projection, money: Money, income = false): string {
  switch (projection.state) {
    case "eta":
      return `Cenário base: a meta chega em ${formatMonth(projection.month)} (daqui a ${formatDuration(projection.months ?? 0)}).`;
    case "beyond":
      return "Cenário base: mais de 100 anos. Revise o aporte ou as premissas.";
    case "unreachable": {
      const stall = stallText(projection, money, income);
      return stall
        ? `Cenário base: a conta estaciona em ${stall}, em reais de hoje, abaixo da meta. Revise o aporte ou as premissas.`
        : projectionText(projection, money, income);
    }
    default:
      return projectionText(projection, money, income);
  }
}

/**
 * Uma data curta: `mar/2031`, "parte acima" (a conta começa acima da meta; na
 * renda é previsão, e o objetivo espera o recebido), "mais de 100 anos" ou "não chega".
 */
export function shortDate(projection: Projection): string {
  switch (projection.state) {
    case "reached":
      return "parte acima";
    case "eta":
      return formatMonth(projection.month);
    case "beyond":
      return "mais de 100 anos";
    case "unreachable":
      return "não chega";
  }
}

/** A faixa de datas entre o otimista e o pessimista, na leitura pedida. */
export function rangeText(scenarios: Scenarios, basis: "nominal" | "today"): string {
  const early = shortDate(scenarios.optimistic[basis]);
  const late = shortDate(scenarios.pessimistic[basis]);
  if (early === late) return `Nos três cenários: ${early}.`;
  return `Faixa: ${early} no otimista, ${late} no pessimista.`;
}

/** O CDI do Focus: "o CDI que o Focus do Banco Central espera para o fim de 2029 (…)". */
function focusCdi(year: number | null): string {
  const when = year === null ? "do último ano publicado" : `de ${year}`;
  return `o CDI que o Focus do Banco Central espera para o fim ${when} (a meta Selic menos 0,10 ponto)`;
}

/** De onde veio a rentabilidade real; `cdiYear` é o ano do Focus em `cdi_focus`. */
export function returnSourceText(source: ReturnSource, cdiYear: number | null): string {
  switch (source) {
    case "informed":
      return "informada por você";
    case "performance":
      return "a da sua carteira em Desempenho nos últimos 12 meses, menos o IPCA do período";
    case "cdi_focus":
      return `${focusCdi(cdiYear)} menos 15% de IR e a inflação, porque a carteira ainda não tem 6 meses de série`;
    case "cdi_net":
      return "o CDI de hoje menos 15% de IR e a inflação, porque a carteira ainda não tem 6 meses de série nem há Focus no banco";
    case "fallback":
      return "o padrão do Prumo, porque ainda não há série da carteira nem CDI";
  }
}

/** O padrão de rentabilidade, dito na folha antes de a pessoa escolher o seu. */
export function returnDefaultText(source: ReturnSource, cdiYear: number | null): string {
  switch (source) {
    case "informed":
      return "o seu";
    case "performance":
      return "a da sua carteira em Desempenho nos últimos 12 meses, menos o IPCA do período";
    case "cdi_focus":
      return `${focusCdi(cdiYear)} menos 15% de IR e a inflação`;
    case "cdi_net":
      return "o CDI de hoje menos 15% de IR e a inflação";
    case "fallback":
      return "o padrão do Prumo, sem série da carteira nem CDI";
  }
}

/**
 * De onde veio o aporte. O do livro é o dinheiro novo: compras menos vendas e,
 * com os proventos reinvestidos, menos os proventos (a rentabilidade já os conta).
 */
function contributionSourceText(source: ContributionSource, reinvest: boolean): string {
  if (source === "informed") return "informado por você";
  return reinvest
    ? "a média do dinheiro novo dos últimos 12 meses: compras menos vendas e menos os proventos, que a rentabilidade já conta"
    : "a média do dinheiro novo dos últimos 12 meses: compras menos vendas";
}

/** Os anos da inflação do Focus: " para 2027" ou " de 2027 a 2030". */
function yearSpan([first, last]: [number, number]): string {
  return first === last ? ` para ${first}` : ` de ${first} a ${last}`;
}

/** De onde veio a inflação, com os anos e a data da pesquisa do Focus quando há. */
export function inflationSourceText(
  source: InflationSource,
  defaults: Pick<ObjectivesDefaults, "inflation_years" | "focus"> | null,
): string {
  switch (source) {
    case "informed":
      return "informada por você";
    case "focus": {
      const years = defaults?.inflation_years;
      const span = years ? yearSpan(years) : "";
      const day = defaults?.focus ? `, pesquisa de ${isoDay(defaults.focus.survey_date, true)}` : "";
      return `o IPCA esperado pelo Focus do Banco Central${span}${day}`;
    }
    case "ipca_12m":
      return "o IPCA dos últimos 12 meses, porque ainda não há Focus no banco";
    case "target":
      return "a meta de inflação (3%), porque não há Focus nem IPCA no banco";
  }
}

/** As duas premissas principais em frase, para o ⓘ do Aportar. */
export function assumptionLines(
  assumptions: Assumptions,
  money: Money,
  cdiYear: number | null = null,
): { contribution: string; rate: string } {
  return {
    contribution: `Aporte de ${money.brl(assumptions.monthly_contribution)} por mês, em reais de hoje: ${contributionSourceText(assumptions.contribution_source, assumptions.reinvest_income)}.`,
    rate: `Rentabilidade de ${formatPercent(assumptions.real_return_percent, 2)} ao ano acima da inflação: ${returnSourceText(assumptions.return_source, cdiYear)}.`,
  };
}

export type PremiseRow = {
  /** Chave estável. */
  id: string;
  label: string;
  /** O número (ou o sim/não), sempre à vista. */
  value: string;
  /** De onde veio, em uma frase. */
  source: string;
  /** A pessoa informou (os outros são padrão). */
  informed: boolean;
};

/**
 * Cada premissa da conta: o que é, o número e de onde veio. A tela mostra o
 * número sempre e a origem ao lado; nada fica escondido.
 */
export function premiseRows(
  objective: Pick<Objective, "kind">,
  assumptions: Assumptions,
  money: Money,
  defaults: Pick<ObjectivesDefaults, "inflation_years" | "focus" | "cdi_year"> | null,
): PremiseRow[] {
  const income = objective.kind === "monthly_income";
  const rows: PremiseRow[] = [
    {
      id: "contribution",
      label: "Aporte",
      value: `${money.brl(assumptions.monthly_contribution)} por mês`,
      source: contributionSourceText(assumptions.contribution_source, assumptions.reinvest_income),
      informed: assumptions.contribution_source === "informed",
    },
  ];
  if (!income) {
    rows.push({
      id: "return",
      label: "Rentabilidade real",
      value: `${formatPercent(assumptions.real_return_percent, 2)} ao ano`,
      source: returnSourceText(assumptions.return_source, defaults?.cdi_year ?? null),
      informed: assumptions.return_source === "informed",
    });
  }
  rows.push(
    {
      id: "inflation",
      label: "Inflação",
      value: `${formatPercent(assumptions.inflation_percent, 2)} ao ano`,
      source: inflationSourceText(assumptions.inflation_source, defaults),
      informed: assumptions.inflation_source === "informed",
    },
    {
      id: "reinvest",
      label: "Proventos",
      value: assumptions.reinvest_income ? "reinvestidos" : "retirados todo mês",
      source: assumptions.reinvest_source === "informed" ? "escolhido por você" : "o padrão: reinvestir",
      informed: assumptions.reinvest_source === "informed",
    },
  );
  if (income) {
    rows.push({
      id: "growth",
      label: "Crescimento dos proventos",
      value: `${formatPercent(assumptions.income_growth_percent, 2)} ao ano, acima da inflação`,
      source: assumptions.income_growth_source === "informed" ? "informado por você" : "o padrão: sem crescimento real",
      informed: assumptions.income_growth_source === "informed",
    });
  }
  rows.push(
    {
      id: "yield",
      label: "Rendimento do dinheiro novo",
      value: `${formatPercent(assumptions.income_yield_percent, 2)} ao ano`,
      source:
        assumptions.income_yield_source === "informed"
          ? "informado por você"
          : `o da carteira de hoje: ${money.brl(assumptions.starting_income)} por mês de renda estimada sobre ${money.brl(assumptions.starting_value)}`,
      informed: assumptions.income_yield_source === "informed",
    },
    {
      id: "spread",
      label: "Cenários",
      value: `${formatPoints(assumptions.scenario_spread_percent)} ao ano para cada lado`,
      source:
        (assumptions.spread_source === "informed" ? "informado por você" : "o padrão") +
        (income ? ", no crescimento dos proventos" : ", na rentabilidade real"),
      informed: assumptions.spread_source === "informed",
    },
  );
  return rows;
}

/** `2` → `2 pontos`; `1,5` → `1,5 ponto` (pontos percentuais). */
export function formatPoints(value: number): string {
  const text = value.toLocaleString("pt-BR", { maximumFractionDigits: 2 });
  return `${text} ${Math.abs(value) >= 2 ? "pontos" : "ponto"}`;
}

/** `12.5` → `"12,5"`; os campos de taxa são texto em pt-BR. */
export function percentToField(value: number | null): string {
  return value === null ? "" : String(value).replace(".", ",");
}
