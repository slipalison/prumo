import type { AbroadAsset, AbroadHolding, AbroadKind, AbroadSummary, TaxAbroad } from "../../api/taxAbroadTypes";
import { formatUSD, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { ASSET_GROUP, csvText, fieldAmount, type Field, type Formatters, REAL } from "./programFields";
import { rateText } from "./taxText";

/*
 * O exterior (Lei 14.754/2023, docs/ir.md § 10) na declaração, campo a campo:
 * Bens e Direitos no exterior com o quadro "Aplicação Financeira" e o resumo
 * que o programa calcula. Função pura, como `programFields`: a tela passa os
 * formatadores do olho; o "Copiar" e o CSV, os de verdade.
 */

/** O dólar mascarado com o olho fechado. */
export const MASK_USD = "US$ ••••";

/** Os formatadores da tela com o dólar. */
export type AbroadFormatters = Formatters & { usd: (value: number) => string };

/** `US$ 1.234,56` com espaço comum (o texto vai para outro programa). */
function plainUSD(value: number): string {
  return formatUSD(value).replaceAll(" ", " ").replace("−", "-");
}

/** Os de verdade: o que vai para a área de transferência e o CSV. */
export const REAL_ABROAD: AbroadFormatters = { ...REAL, usd: plainUSD };

/** Os formatadores do olho: com ele fechado, o dólar também sai mascarado. */
export function abroadFormatters(money: Money): AbroadFormatters {
  return { brl: money.brl, quantity: money.quantity, usd: money.hidden ? () => MASK_USD : formatUSD };
}

/** O nome do país na ficha (código 249). */
export const COUNTRY_NAME: Record<string, string> = { "249": "Estados Unidos" };

/** O nome de cada código de Bens e Direitos usado no exterior (dúvida § 5.16). */
export const ABROAD_CODE_LABEL: Record<string, string> = {
  "03/01": "Ações (inclusive as listadas em bolsa)",
  "07/09": "Demais fundos de índice (ETF)",
  "04/02": "Títulos públicos e privados sujeitos à tributação",
};

export const KIND_LABEL: Record<AbroadKind, string> = {
  stock: "Ação nos EUA",
  etf: "ETF nos EUA",
  reit: "REIT",
  treasury: "Título do Tesouro americano",
};

const UNIT: Record<AbroadKind, [string, string]> = {
  stock: ["ação", "ações"],
  etf: ["cota de ETF", "cotas de ETF"],
  reit: ["cota de REIT", "cotas de REIT"],
  treasury: ["título", "títulos"],
};

/** Quanto a pessoa tem: no Treasury, o valor de face (a quantidade é em lotes de US$ 100); no resto, as unidades. */
function amountText(asset: AbroadAsset, holding: AbroadHolding, fmt: AbroadFormatters): string {
  if (asset.kind === "treasury") return `${fmt.usd(holding.quantity * 100)} de valor de face`;
  return `${fmt.quantity(holding.quantity, false)} ${plural(holding.quantity, UNIT[asset.kind])}`;
}

function holdingText(asset: AbroadAsset, holding: AbroadHolding, fmt: AbroadFormatters): string {
  const code = asset.kind === "treasury" ? "CUSIP" : "código";
  const what = `${amountText(asset, holding, fmt)} (${asset.name}, ${code} ${asset.symbol}, ${COUNTRY_NAME[asset.country_code] ?? asset.country_code})`;
  const foreign =
    holding.foreign_cost !== null && asset.currency !== "BRL"
      ? `Custo de aquisição em dólar: ${fmt.usd(holding.foreign_cost)}; em reais: ${fmt.brl(holding.cost)}`
      : `Custo de aquisição: ${fmt.brl(holding.cost)}`;
  return `${what}. ${foreign}, pela PTAX de venda do dia de cada compra (Lei 14.754/2023, art. 15).`;
}

/**
 * O campo "Discriminação" do bem no exterior: quantidade, nome, código e país,
 * o custo em dólar e em reais e a regra da cotação (P&R 474 pede o valor em
 * moeda estrangeira e a cotação usada). Sem posição no fim do ano, diz isso e
 * a posição do ano anterior.
 */
export function abroadDiscrimination(asset: AbroadAsset, year: number, fmt: AbroadFormatters): string {
  if (asset.current.quantity > 0) return holdingText(asset, asset.current, fmt);
  const before = asset.previous.quantity > 0 ? ` Em 31/12/${year - 1}: ${holdingText(asset, asset.previous, fmt)}` : "";
  return `Sem posição em 31/12/${year}.${before}`;
}

/** Os campos de um bem no exterior, na ordem da ficha, com o quadro "Aplicação Financeira". */
export function abroadAssetFields(asset: AbroadAsset, year: number, fmt: AbroadFormatters): Field[] {
  const groupName = ASSET_GROUP[asset.group];
  const codeName = ABROAD_CODE_LABEL[`${asset.group}/${asset.code}`];
  return [
    { label: "Grupo", shown: groupName ? `${asset.group} – ${groupName}` : asset.group, copy: asset.group },
    { label: "Código", shown: codeName ? `${asset.code} – ${codeName}` : asset.code, copy: asset.code },
    {
      label: "Localização (país)",
      shown: `${asset.country_code} – ${COUNTRY_NAME[asset.country_code] ?? "exterior"}`,
      copy: asset.country_code,
    },
    {
      label: "Discriminação",
      shown: abroadDiscrimination(asset, year, fmt),
      copy: abroadDiscrimination(asset, year, REAL_ABROAD),
      long: true,
    },
    { label: `Situação em 31/12/${year - 1} (R$)`, shown: fmt.brl(asset.previous.cost), copy: fieldAmount(asset.previous.cost), nowrap: true },
    { label: `Situação em 31/12/${year} (R$)`, shown: fmt.brl(asset.current.cost), copy: fieldAmount(asset.current.cost), nowrap: true },
  ];
}

/** O quadro "Aplicação Financeira (R$)" do bem: rendimento ou perda e o imposto pago lá fora. */
export function financialFields(asset: AbroadAsset, fmt: AbroadFormatters): Field[] {
  const fields: Field[] = [
    { label: "Rendimento ou Perda", shown: fmt.brl(asset.result), copy: fieldAmount(asset.result), nowrap: true },
  ];
  if (asset.foreign_tax > 0) {
    fields.push({
      label: "Imposto pago no Exterior",
      shown: fmt.brl(asset.foreign_tax),
      copy: fieldAmount(asset.foreign_tax),
      nowrap: true,
      hint: `Retido nos EUA. Deduz até ${fmt.brl(asset.foreign_tax_deductible)} (15% de cada rendimento): confirme se o campo leva o retido ou só o que deduz.`,
    });
  }
  return fields;
}

/** Uma linha do que o programa calcula sozinho no exterior. */
export type SummaryRow = { label: string; shown: string; pending?: boolean };

/** A apuração do ano, como o programa calcula (confira). */
export function summaryRows(summary: AbroadSummary, year: number, fmt: Formatters): SummaryRow[] {
  const rows: SummaryRow[] = [
    { label: "Ganhos nas vendas e resgates", shown: fmt.brl(summary.gains) },
    { label: "Dividendos e juros", shown: fmt.brl(summary.income) },
    { label: "Perdas nas vendas e resgates", shown: fmt.brl(summary.losses) },
  ];
  if (summary.carried_in > 0) rows.push({ label: `Prejuízo de antes de ${year}`, shown: fmt.brl(summary.carried_in) });
  rows.push(
    { label: "Base de cálculo", shown: fmt.brl(summary.base) },
    { label: `Imposto (${rateText(summary.rate)})`, shown: fmt.brl(summary.tax_before_credit) },
  );
  if (summary.foreign_tax_paid > 0 || summary.credit === null) {
    rows.push({
      label: "Dedução do imposto pago no exterior",
      shown: summary.credit === null ? "Pendente" : fmt.brl(summary.credit),
      pending: summary.credit === null,
    });
  }
  rows.push({
    label: "Imposto devido",
    shown: summary.tax_due === null ? "Pendente" : fmt.brl(summary.tax_due),
    pending: summary.tax_due === null,
  });
  if (summary.carried_out > 0) rows.push({ label: `Prejuízo que passa para ${year + 1}`, shown: fmt.brl(summary.carried_out) });
  return rows;
}

/** Houve alguma coisa no exterior no ano (venda, provento, bem ou pendência). */
export function hasAbroad(report: TaxAbroad): boolean {
  return report.assets.length > 0 || report.incomes.length > 0 || report.realizations.length > 0 || report.skipped.length > 0;
}

/**
 * O título-conclusão do bloco: quanto vai de imposto na declaração, ou por que
 * não vai (prejuízo, nada no ano), ou que fica pendente.
 */
export function abroadTitle(report: TaxAbroad, money: Money): string {
  const s = report.summary;
  const head = `Exterior em ${report.year}`;
  if (!hasAbroad(report)) return `${head}: nenhuma venda, provento ou bem nos EUA`;
  if (s.tax_due === null) return `${head}: imposto pendente, falta confirmar a dedução do imposto pago lá`;
  if (s.tax_due > 0) return `${head}: ${money.brl(s.tax_due)} de imposto na declaração (${rateText(s.rate)} sobre ${money.brl(s.base)})`;
  if (s.carried_out > 0) return `${head}: sem imposto; ${money.brl(s.carried_out)} de prejuízo passam para ${report.year + 1}`;
  if (s.tax_before_credit > 0) return `${head}: sem imposto, o pago nos EUA cobre os ${rateText(s.rate)}`;
  return `${head}: sem imposto a pagar`;
}

/** O CSV dos bens no exterior, para o Excel em português. */
export function abroadCsv(assets: AbroadAsset[], year: number): string {
  return csvText([
    [
      "Ativo",
      "Grupo",
      "Código",
      "Localização (país)",
      "Discriminação",
      `Situação em 31/12/${year - 1} (R$)`,
      `Situação em 31/12/${year} (R$)`,
      "Rendimento ou Perda (R$)",
      "Imposto pago no Exterior (R$)",
    ],
    ...assets.map((asset) => [
      asset.symbol,
      asset.group,
      asset.code,
      asset.country_code,
      abroadDiscrimination(asset, year, REAL_ABROAD),
      asset.previous.cost,
      asset.current.cost,
      asset.result,
      asset.foreign_tax,
    ]),
  ]);
}
