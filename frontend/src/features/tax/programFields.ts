import type {
  IrpfIncome,
  PoolSheet,
  ProgramAsset,
  ProgramMonth,
  ProgramPosition,
  WithholdingSheet,
} from "../../api/taxTypes";
import { formatBRL, formatQuantity, plural } from "../../lib/format";
import { irpfLabel, monthName, rateText } from "./taxText";

/*
 * As fichas do programa IRPF, campo a campo (docs/ir.md § 9). A Receita não
 * publica formato para outro programa entregar bens e rendimentos: o Prumo
 * mostra cada campo na ordem do programa, com o valor para digitar ou colar,
 * e baixa o mesmo em CSV. Tudo aqui é função pura: a tela passa os
 * formatadores (os do olho, mascarados quando ele está fechado) e a área de
 * transferência e o CSV recebem os de verdade.
 */

/** Como escrever dinheiro e quantidade: na tela, pelo `useMoney()`; no que se copia, pelos de verdade. */
export type Formatters = {
  brl: (value: number) => string;
  quantity: (value: number, fractional: boolean) => string;
};

/** `R$ 1.234,56` com espaço comum (o texto vai para outro programa). */
function plainBRL(value: number): string {
  return formatBRL(value).replaceAll("\u00a0", " ").replace("\u2212", "-");
}

/** Os formatadores de verdade: o que vai para a área de transferência e o CSV. */
export const REAL: Formatters = { brl: plainBRL, quantity: formatQuantity };

/**
 * O valor de um campo de dinheiro do programa: só dígitos e a vírgula, sem
 * "R$" nem ponto de milhar, com o hífen comum no negativo (`-1234,56`). É o
 * que o campo aceita colado, e o que o Excel em português lê como número.
 */
export function fieldAmount(value: number): string {
  const cents = Math.round(value * 100);
  const sign = cents < 0 ? "-" : "";
  const abs = Math.abs(cents);
  return `${sign}${Math.trunc(abs / 100)},${String(abs % 100).padStart(2, "0")}`;
}

/** O nome do grupo da ficha Bens e Direitos. */
export const ASSET_GROUP: Record<string, string> = {
  "03": "Participações societárias",
  "04": "Aplicações e investimentos",
  "07": "Fundos",
  "08": "Criptoativos",
};

/** O que é cada unidade, no singular e no plural. */
const UNIT: Record<ProgramAsset["instrument"], [string, string]> = {
  stock: ["ação", "ações"],
  etf: ["cota de ETF", "cotas de ETF"],
  bdr: ["BDR", "BDRs"],
  real_estate_fund: ["cota", "cotas"],
  agribusiness_fund: ["cota", "cotas"],
  crypto: ["unidade", "unidades"],
};

/** A discriminação tem até 512 caracteres no programa (leiaute da DIRPF, registro 27). */
export const MAX_DISCRIMINATION = 512;

function issuerText(asset: ProgramAsset, withName: boolean): string {
  const parts: string[] = [];
  if (withName && asset.name) parts.push(asset.name);
  if (asset.cnpj) parts.push(`CNPJ ${asset.cnpj}`);
  if (asset.listed) parts.push(`código de negociação ${asset.symbol}`);
  return parts.join(", ");
}

function positionText(asset: ProgramAsset, position: ProgramPosition, fmt: Formatters, withName: boolean): string {
  const fractional = asset.instrument === "crypto";
  const quantity = fmt.quantity(position.quantity, fractional);
  const [one, many] = UNIT[asset.instrument];
  const what =
    asset.instrument === "crypto"
      ? `${quantity} ${asset.symbol}`
      : `${quantity} ${plural(position.quantity, [one, many])}`;
  const issuer = issuerText(asset, withName);
  const unitName = asset.instrument === "crypto" ? "unidade" : one;
  const issuerNote = issuer ? ` (${issuer})` : "";
  return (
    `${what}${issuerNote}. ` +
    `Custo de aquisição: ${fmt.brl(position.total_cost)}, preço médio de ${fmt.brl(position.average_price)} por ${unitName}.`
  );
}

/**
 * O texto do campo "Discriminação", montado do dado: quantidade, emissor
 * (nome, CNPJ e código de negociação, quando o Prumo tem) e o custo em 31/12
 * do ano. Sem posição no fim do ano (vendeu tudo), diz isso e a posição do
 * ano anterior. Passando de 512 caracteres, o nome do emissor sai.
 */
export function discrimination(asset: ProgramAsset, year: number, fmt: Formatters): string {
  const build = (withName: boolean) => {
    if (asset.current) return positionText(asset, asset.current, fmt, withName);
    const before = asset.previous ? ` Em 31/12/${year - 1}: ${positionText(asset, asset.previous, fmt, withName)}` : "";
    return `Sem posição em 31/12/${year}.${before}`;
  };
  const full = build(true);
  return full.length <= MAX_DISCRIMINATION ? full : build(false).slice(0, MAX_DISCRIMINATION);
}

/** Um campo de ficha: o rótulo do programa, o valor como a tela mostra e o valor que se copia (`null` sem valor). */
export type Field = {
  label: string;
  shown: string;
  copy: string | null;
  hint?: string;
  /** Texto longo (a discriminação): o rótulo em cima, o texto embaixo. */
  long?: boolean;
  /** Valor que não quebra no meio (dinheiro, CNPJ). */
  nowrap?: boolean;
};

/** Os campos de um item de Bens e Direitos, na ordem da ficha. */
export function assetFields(asset: ProgramAsset, year: number, fmt: Formatters): Field[] {
  const groupName = ASSET_GROUP[asset.group];
  const groupSuffix = groupName ? ` – ${groupName}` : "";
  const fields: Field[] = [
    { label: "Grupo", shown: `${asset.group}${groupSuffix}`, copy: asset.group },
    {
      label: "Código",
      shown: `${asset.code} – ${irpfLabel(asset.group, asset.code, asset.label)}`,
      copy: asset.code,
    },
    { label: "Localização (país)", shown: `${asset.country_code} – Brasil`, copy: asset.country_code },
  ];
  if (asset.listed) {
    fields.push(
      asset.cnpj
        ? { label: "CNPJ", shown: asset.cnpj, copy: asset.cnpj, nowrap: true }
        : {
            label: "CNPJ",
            shown: "Não encontrado no cadastro da CVM",
            copy: null,
            hint: "Confira no informe da corretora ou no site da B3.",
          },
      { label: "Negociados em bolsa?", shown: "Sim", copy: null },
      { label: "Código de negociação", shown: asset.symbol, copy: asset.symbol },
    );
  }
  const text = discrimination(asset, year, fmt);
  fields.push(
    { label: "Discriminação", shown: text, copy: discrimination(asset, year, REAL), long: true },
    situation(`Situação em 31/12/${year - 1} (R$)`, asset.previous, fmt),
    situation(`Situação em 31/12/${year} (R$)`, asset.current, fmt),
  );
  return fields;
}

function situation(label: string, position: ProgramPosition | null, fmt: Formatters): Field {
  const value = position?.total_cost ?? 0;
  return { label, shown: fmt.brl(value), copy: fieldAmount(value), nowrap: true };
}

/** Uma linha das fichas de rendimentos: uma fonte pagadora num código, ou o código inteiro sem fonte (20 e 05). */
export type IncomeRow = {
  sheet: "isentos" | "exclusiva";
  code: string;
  label: string;
  cnpj: string | null;
  name: string | null;
  symbols: string[];
  /** O valor do campo: o líquido (no JCP, ver docs/ir.md § 5.8). */
  value: number;
  gross: number;
  withheld: number;
};

/** As linhas das duas fichas de rendimentos, na ordem dos códigos, sem código vazio. */
export function incomeRows(exempt: IrpfIncome[], exclusive: IrpfIncome[]): IncomeRow[] {
  const rows = (lines: IrpfIncome[], sheet: IncomeRow["sheet"]): IncomeRow[] =>
    lines.flatMap((line): IncomeRow[] => {
      const label = irpfLabel(line.group, line.code, line.label);
      if (line.by_payer.length > 0) {
        return line.by_payer.map((payer) => ({
          sheet,
          code: line.code,
          label,
          cnpj: payer.cnpj,
          name: payer.name,
          symbols: payer.symbols,
          value: payer.net,
          gross: payer.gross,
          withheld: payer.withheld,
        }));
      }
      return line.net > 0
        ? [{ sheet, code: line.code, label, cnpj: null, name: null, symbols: [], value: line.net, gross: line.gross, withheld: line.withheld }]
        : [];
    });
  const byCode = (a: IncomeRow, b: IncomeRow) => a.code.localeCompare(b.code);
  return [...rows(exempt, "isentos").sort(byCode), ...rows(exclusive, "exclusiva").sort(byCode)];
}

/** Os campos de uma linha de rendimento, na ordem da ficha. */
export function incomeFields(row: IncomeRow, fmt: Formatters): Field[] {
  const fields: Field[] = [{ label: "Tipo de rendimento", shown: `${row.code} – ${row.label}`, copy: row.code }];
  if (row.symbols.length > 0) {
    fields.push(
      row.cnpj
        ? { label: "CNPJ da fonte pagadora", shown: row.cnpj, copy: row.cnpj, nowrap: true }
        : {
            label: "CNPJ da fonte pagadora",
            shown: `Não encontrado (${row.symbols.join(", ")})`,
            copy: null,
            hint: "Confira no informe de rendimentos da empresa ou do fundo.",
          },
      { label: "Nome da fonte pagadora", shown: row.name ?? row.symbols.join(", "), copy: row.name },
    );
  }
  fields.push({ label: "Valor (R$)", shown: fmt.brl(row.value), copy: fieldAmount(row.value) });
  return fields;
}

/** O que o programa calcula num bloco: uma linha por campo, uma coluna por grupo (comuns e day trade, ou só o fundo). */
export type ComputedTable = { columns: string[]; rows: Array<{ label: string; cells: Field[] }> };

/** Um bloco da renda variável num mês: a ficha, o que se digita e o que o programa calcula. */
export type VariableBlock = { key: string; title: string; entries: Field[]; computed: ComputedTable };

function amountField(label: string, value: number, fmt: Formatters): Field {
  return { label, shown: fmt.brl(value), copy: fieldAmount(value), nowrap: true };
}

/** O IR retido de uma ficha: sem valor quando o total da nota não se separa. */
function withheldField(label: string, value: number | null, withholding: WithholdingSheet, fmt: Formatters): Field {
  if (value !== null) {
    const hint = withholding.origin === "rule" ? "Pela regra: confira na nota de corretagem." : "Da nota, como você informou.";
    return { ...amountField(label, value, fmt), hint };
  }
  return {
    label,
    shown: "Separe na nota",
    copy: null,
    hint: `Você informou ${fmt.brl(withholding.informed ?? 0)} para o mês inteiro, com vendas em mais de uma ficha: a nota diz a parte de cada uma.`,
  };
}

const COMPUTED: Array<[string, (pool: PoolSheet, fmt: Formatters, label: string) => Field]> = [
  ["Resultado negativo até o mês anterior", (p, fmt, label) => amountField(label, p.loss_before, fmt)],
  ["Base de cálculo do imposto", (p, fmt, label) => amountField(label, p.base, fmt)],
  ["Prejuízo a compensar", (p, fmt, label) => amountField(label, p.loss_after, fmt)],
  ["Alíquota do imposto", (p, _fmt, label) => ({ label, shown: rateText(p.rate), copy: null })],
  ["Imposto devido", (p, fmt, label) => amountField(label, p.tax, fmt)],
];

/** A tabela do que o programa calcula; com mais de um grupo, o rótulo de cada célula leva o grupo. */
function computedTable(groups: Array<[string, PoolSheet]>, fmt: Formatters): ComputedTable {
  const many = groups.length > 1;
  return {
    columns: groups.map(([name]) => name),
    rows: COMPUTED.map(([label, cell]) => ({
      label,
      cells: groups.map(([name, pool]) => cell(pool, fmt, many ? `${label} (${name.toLowerCase()})` : label)),
    })),
  };
}

const moved = (pool: PoolSheet) => pool.result !== 0 || pool.loss_before !== 0 || pool.loss_after !== 0;

/**
 * Os blocos de um mês da renda variável, na ordem do demonstrativo (leiaute da
 * DIRPF, registros 40 e 42): operações comuns e day trade, FII e Fiagro (cada
 * um só com movimento; o day trade também só aparece no mês que teve). O
 * resultado negativo até o mês anterior se digita só em janeiro, quando não
 * veio da declaração do ano anterior; nos outros meses o programa leva
 * sozinho.
 */
export function variableBlocks(month: ProgramMonth, fmt: Formatters): VariableBlock[] {
  const w = month.withholding;
  const blocks: VariableBlock[] = [];
  const january = month.month === 1;
  const dayTrade = moved(month.day_trade) || (w.day_trade ?? 0) > 0;
  if (moved(month.common) || dayTrade || (w.common ?? 0) > 0) {
    const entries: Field[] = [amountField("Mercado à vista – ações (operações comuns)", month.common.result, fmt)];
    if (dayTrade) entries.push(amountField("Mercado à vista – ações (day trade)", month.day_trade.result, fmt));
    if (january) {
      entries.push(amountField("Resultado negativo até o mês anterior (operações comuns)", month.common.loss_before, fmt));
      if (dayTrade) entries.push(amountField("Resultado negativo até o mês anterior (day trade)", month.day_trade.loss_before, fmt));
    }
    if (dayTrade) entries.push(withheldField("IR fonte de day trade no mês", w.day_trade, w, fmt));
    entries.push(withheldField("Imposto retido na fonte (Lei 11.033/2004) no mês", w.common, w, fmt));
    const groups: Array<[string, PoolSheet]> = [["Operações comuns", month.common]];
    if (dayTrade) groups.push(["Day trade", month.day_trade]);
    blocks.push({ key: "common", title: "Operações comuns e day trade", entries, computed: computedTable(groups, fmt) });
  }
  const fund = (key: "real_estate_fund" | "agribusiness_fund", title: string, short: string, withheld: number | null) => {
    const pool = month[key];
    if (!moved(pool) && (withheld ?? 0) === 0) return;
    const entries: Field[] = [amountField("Resultado líquido do mês", pool.result, fmt)];
    if (january) entries.push(amountField("Resultado negativo até o mês anterior", pool.loss_before, fmt));
    entries.push(withheldField("Imposto retido no mês (Lei 11.033/2004)", withheld, w, fmt));
    blocks.push({ key, title, entries, computed: computedTable([[short, pool]], fmt) });
  };
  fund("real_estate_fund", "Fundos imobiliários (FII)", "FII", w.real_estate_fund);
  fund("agribusiness_fund", "Fiagro", "Fiagro", w.agribusiness_fund);
  return blocks;
}

/** O DARF 6015 pago do mês: o "Imposto pago" do demonstrativo. */
export function paidExchangeDarf(month: ProgramMonth): number | null {
  const darf = month.darfs.find((d) => d.code === "6015");
  return darf?.paid ? darf.paid.amount : null;
}

// ---------------------------------------------------------------------- CSV --

/** O que cabe numa célula do CSV: texto, número ou vazio. */
type CsvValue = string | number | null;

/**
 * Uma célula de CSV: entre aspas quando tem separador, aspas, quebra ou
 * espaço na ponta; texto que começa com `=`, `+`, `-`, `@` ou tabulação ganha
 * um apóstrofo na frente, para o Excel não o ler como fórmula.
 */
export function csvCell(value: CsvValue): string {
  if (value === null) return "";
  if (typeof value === "number") return fieldAmount(value);
  const safe = /^[=+\-@\t\r]/.test(value) ? `'${value}` : value;
  return /[;"\r\n]|^\s|\s$/.test(safe) ? `"${safe.replaceAll('"', '""')}"` : safe;
}

/**
 * O arquivo CSV para o Excel em português: UTF-8 **com BOM** (sem ele o Excel
 * do Windows lê como ANSI e estraga o acento), separador `;` (a vírgula é o
 * decimal) e fim de linha CRLF. Número com vírgula decimal e sem milhar.
 */
export function csvText(rows: ReadonlyArray<ReadonlyArray<CsvValue>>): string {
  return `\uFEFF${rows.map((row) => row.map(csvCell).join(";")).join("\r\n")}\r\n`;
}

export function assetsCsv(assets: ProgramAsset[], year: number): string {
  const header = [
    "Ativo",
    "Grupo",
    "Código",
    "Localização (país)",
    "CNPJ",
    "Negociados em bolsa",
    "Código de negociação",
    "Discriminação",
    `Situação em 31/12/${year - 1} (R$)`,
    `Situação em 31/12/${year} (R$)`,
  ];
  return csvText([
    header,
    ...assets.map((asset) => [
      asset.symbol,
      asset.group,
      asset.code,
      asset.country_code,
      asset.cnpj,
      asset.listed ? "Sim" : null,
      asset.listed ? asset.symbol : null,
      discrimination(asset, year, REAL),
      asset.previous?.total_cost ?? 0,
      asset.current?.total_cost ?? 0,
    ]),
  ]);
}

const SHEET_NAME: Record<IncomeRow["sheet"], string> = {
  isentos: "Rendimentos Isentos e Não Tributáveis",
  exclusiva: "Rendimentos Sujeitos à Tributação Exclusiva",
};

export function incomeCsv(rows: IncomeRow[]): string {
  return csvText([
    ["Ficha", "Tipo de rendimento", "Descrição", "CNPJ da fonte pagadora", "Nome da fonte pagadora", "Tickers", "Valor (R$)", "Bruto (R$)", "IR retido (R$)"],
    ...rows.map((row) => [
      SHEET_NAME[row.sheet],
      row.code,
      row.label,
      row.cnpj,
      row.name,
      row.symbols.join(", ") || null,
      row.value,
      row.gross,
      row.withheld,
    ]),
  ]);
}

/** A renda variável em linhas: ficha, mês, campo, valor (o que é texto, como a alíquota, vai escrito). */
export function variableIncomeCsv(months: ProgramMonth[]): string {
  const rows: Array<Array<CsvValue>> = [["Ficha", "Mês", "Campo", "Valor (R$)", "Observação"]];
  for (const month of months.filter((m) => m.has_entries)) {
    for (const block of variableBlocks(month, REAL)) {
      for (const field of [...block.entries, ...block.computed.rows.flatMap((row) => row.cells)]) {
        rows.push([block.title, monthName(month.month), field.label, field.copy ?? field.shown, field.hint ?? null]);
      }
    }
    const paid = paidExchangeDarf(month);
    if (paid !== null) rows.push(["DARF 6015", monthName(month.month), "Imposto pago", fieldAmount(paid), null]);
  }
  return csvText(rows);
}

export function darfsCsv(months: ProgramMonth[], year: number): string {
  const rows: Array<Array<CsvValue>> = [
    ["Período de apuração", "Código", "Vencimento", "Valor (R$)", "Pago", "Valor marcado como pago (R$)"],
  ];
  for (const month of months) {
    for (const darf of month.darfs) {
      rows.push([
        `${String(month.month).padStart(2, "0")}/${year}`,
        darf.code,
        darf.due_date.split("-").reverse().join("/"),
        darf.amount,
        darf.paid ? "Sim" : "Não",
        darf.paid ? darf.paid.amount : null,
      ]);
    }
  }
  return csvText(rows);
}
