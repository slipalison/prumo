import { useRef, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import type { AbroadAsset, TaxAbroad } from "../../api/taxAbroadTypes";
import type { Irpf, IrpfProgram, ProgramAsset, ProgramDarf, ProgramMonth } from "../../api/taxTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { InfoTip } from "../../components/InfoTip";
import { SortBar } from "../../components/SortBar";
import { useToast } from "../../components/toastContext";
import { isoDay } from "../../lib/dates";
import { formatDay } from "../../lib/format";
import type { Money } from "../../lib/money";
import { staggerIndex } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { orderKey, sortRows, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort } from "../../lib/useSort";
import { DoubtTip } from "./DoubtTip";
import {
  assetFields,
  assetsCsv,
  type ComputedTable,
  darfsCsv,
  fieldAmount,
  type Field,
  type Formatters,
  incomeCsv,
  incomeFields,
  incomeRows,
  type IncomeRow,
  paidExchangeDarf,
  variableBlocks,
  variableIncomeCsv,
} from "./programFields";
import { abroadAssetFields, abroadCsv, abroadFormatters, type AbroadFormatters, financialFields, summaryRows } from "./abroadFields";
import { CopyButton } from "../../components/CopyButton";
import { downloadText, printSheets } from "./programExport";
import { monthName } from "./taxText";
import { ABROAD_FIRST_YEAR, useTaxAbroad } from "./useTax";

/** Leva o texto para a área de transferência e diz o que foi (nunca o valor). */
type CopyFn = (text: string, what: string) => Promise<boolean>;

type DarfRow = { month: number; darf: ProgramDarf };

/*
 * As ordens das fichas (docs/design.md, "Ordenar tabelas e listas"). O CSV, a
 * impressão e o "Copiar" seguem a ordem do programa da Receita; a ordem
 * escolhida é a da tela.
 */

/** Bens e Direitos, ficha a ficha (`impostos.fichas.bens`): o padrão é o do servidor, pelo símbolo. */
const ASSET_CARDS_SORT: SortSpec<ProgramAsset> = {
  id: "impostos.fichas.bens",
  defaultIs: { by: "symbol", dir: "asc" },
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: (asset) => asset.symbol },
    { key: "sheet", label: "Grupo e código", kind: "text", value: (asset) => `${asset.group} ${asset.code}` },
    // Vendido no ano não tem situação em 31/12: vai para o fim.
    { key: "current", label: "Situação em 31/12", kind: "number", value: (asset) => asset.current?.total_cost ?? null },
  ],
};

/** Rendimentos, ficha a ficha (`impostos.fichas.rendimentos`): as duas folhas ficam, e a ordem vale dentro de cada uma. */
const INCOME_CARDS_SORT: SortSpec<IncomeRow> = {
  id: "impostos.fichas.rendimentos",
  defaultLabel: "pela ordem dos códigos da Receita",
  fields: [
    { key: "code", label: "Código", kind: "text", value: (row) => row.code },
    { key: "name", label: "Fonte pagadora", kind: "text", value: (row) => row.name },
    { key: "value", label: "Valor", kind: "number", value: (row) => row.value },
  ],
};

/** Bens no exterior, ficha a ficha (`impostos.fichas.exterior`): pelo símbolo, que é o padrão daqui para a frente. */
const ABROAD_CARDS_SORT: SortSpec<AbroadAsset> = {
  id: "impostos.fichas.exterior",
  defaultIs: { by: "symbol", dir: "asc" },
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: (asset) => asset.symbol },
    { key: "current", label: "Situação em 31/12", kind: "number", value: (asset) => asset.current.cost },
    { key: "result", label: "Rendimento ou perda", kind: "number", value: (asset) => asset.result },
  ],
};

/** Os DARFs do ano (`impostos.darfs`): o padrão é o período, de janeiro a dezembro. */
const DARFS_SORT: SortSpec<DarfRow> = {
  id: "impostos.darfs",
  defaultIs: { by: "period", dir: "asc" },
  fields: [
    { key: "period", label: "Período de apuração", kind: "ordinal", value: ({ month }) => month },
    { key: "code", label: "Código", kind: "text", value: ({ darf }) => darf.code },
    { key: "due", label: "Vencimento", kind: "date", when: "future", value: ({ darf }) => darf.due_date },
    { key: "amount", label: "Valor", kind: "number", value: ({ darf }) => darf.amount },
    { key: "paid", label: "Pago", kind: "status", rank: ["unpaid", "paid"], value: ({ darf }) => (darf.paid ? "paid" : "unpaid") },
  ],
};

/** A grade de cartões de uma ficha: o deslize quando a ordem muda (os cartões levam `data-key`). */
function useCardGlide(id: string, enabled: boolean, order: string) {
  const grid = useRef<HTMLDivElement>(null);
  useReorderGlide(grid, enabled ? id : "", order);
  return grid;
}

/**
 * Uma lista de campos de ficha: o rótulo do programa, o valor (mascarado com
 * o olho fechado) e o "Copiar", que leva o valor de verdade só quando a pessoa
 * clica. O nome do botão diz o campo e de quem é, nunca o valor.
 */
function FieldList({ fields, context, onCopy }: Readonly<{ fields: Field[]; context: string; onCopy: CopyFn }>) {
  return (
    <dl className="tax-fields">
      {fields.map((field) => (
        <div key={field.label} className={field.long ? "tax-field tax-field--long" : "tax-field"}>
          <dt>{field.label}</dt>
          <dd>
            <span className={field.nowrap ? "tax-field__value tax-field__value--nowrap" : "tax-field__value"}>{field.shown}</span>
            {field.copy === null && (
              <span className="link-btn tax-field__copy tax-field__copy--none" aria-hidden="true">
                Copiar
              </span>
            )}
            {field.copy !== null && (
              <CopyButton
                className="tax-field__copy"
                label={`Copiar ${field.label}, ${context}`}
                onCopy={() => onCopy(field.copy ?? "", `${field.label}, ${context}`)}
              >
                Copiar
              </CopyButton>
            )}
          </dd>
          {field.hint && <dd className="tax-field__hint">{field.hint}</dd>}
        </div>
      ))}
    </dl>
  );
}

function SheetHeader({
  title,
  file,
  onDownload,
  children,
}: Readonly<{ title: string; file: string; onDownload: () => void; children?: ReactNode }>) {
  return (
    <h3 className="tax-subtitle">
      {title}
      {children}
      <button type="button" className="link-btn tax-subtitle__action" onClick={onDownload} aria-label={`Baixar ${file} em CSV`}>
        Baixar CSV
      </button>
    </h3>
  );
}

function AssetCard({ asset, year, fmt, onCopy, index }: Readonly<{ asset: ProgramAsset; year: number; fmt: Formatters; onCopy: CopyFn; index: number }>) {
  return (
    <article className="tax-fill-card m-enter" style={staggerIndex(index)} aria-label={`Bem: ${asset.symbol}`} data-key={asset.symbol}>
      <header className="tax-fill-card__head">
        <AssetIcon symbol={asset.symbol} assetClass={asset.instrument === "crypto" ? "crypto" : null} size="sm" />
        <strong>{asset.symbol}</strong>
        {asset.current === null && <span className="tax-payers">vendido no ano</span>}
        {asset.previous === null && <span className="tax-payers">novo no ano</span>}
      </header>
      <FieldList fields={assetFields(asset, year, fmt)} context={asset.symbol} onCopy={onCopy} />
    </article>
  );
}

function incomeContext(row: IncomeRow): string {
  const who = row.symbols.length > 0 ? `, ${row.name ?? row.symbols.join(", ")}` : "";
  return `código ${row.code}${who}`;
}

const incomeCardKey = (row: IncomeRow) => `${row.code}-${row.cnpj ?? row.symbols.join(",")}`;

function IncomeCard({ row, fmt, onCopy, index }: Readonly<{ row: IncomeRow; fmt: Formatters; onCopy: CopyFn; index: number }>) {
  return (
    <article
      className="tax-fill-card m-enter"
      style={staggerIndex(index)}
      aria-label={`Rendimento: código ${row.code}, ${row.name ?? (row.symbols.join(", ") || "suas vendas")}`}
      data-key={incomeCardKey(row)}
    >
      <header className="tax-fill-card__head">
        <strong>Código {row.code}</strong>
        <span className="tax-payers">{row.symbols.length > 0 ? row.symbols.join(", ") : "lucro das suas vendas"}</span>
      </header>
      <FieldList fields={incomeFields(row, fmt)} context={incomeContext(row)} onCopy={onCopy} />
      {row.sheet === "exclusiva" && (
        <p className="tax-field__hint">
          Bruto {fmt.brl(row.gross)}, IR retido {fmt.brl(row.withheld)}.
        </p>
      )}
    </article>
  );
}

function MonthCard({ month, money, fmt, onCopy, index }: Readonly<{ month: ProgramMonth; money: Money; fmt: Formatters; onCopy: CopyFn; index: number }>) {
  const name = monthName(month.month);
  const paid = paidExchangeDarf(month);
  const exchange = month.darfs.find((d) => d.code === "6015");
  const crypto = month.darfs.find((d) => d.code === "4600");
  return (
    <article className="tax-fill-card m-enter" style={staggerIndex(index)} aria-label={`Renda variável: ${name}`}>
      <header className="tax-fill-card__head">
        <strong className="tax-fill-card__month">{name}</strong>
      </header>
      {variableBlocks(month, fmt).map((block) => (
        <section key={block.key} className="tax-fill-block" aria-label={`${block.title}, ${name}`}>
          <h4 className="tax-fill-block__title">{block.title}</h4>
          <p className="tax-fill-block__part">Você digita</p>
          <FieldList fields={block.entries} context={`${block.title}, ${name}`} onCopy={onCopy} />
          <ComputedValues table={block.computed} caption={`O programa calcula (confira): ${block.title}, ${name}`} />
        </section>
      ))}
      {exchange && (
        <section className="tax-fill-block" aria-label={`Imposto pago, ${name}`}>
          <FieldList
            fields={[
              paid === null
                ? {
                    label: "Imposto pago (DARF 6015)",
                    shown: "Não marcado como pago",
                    copy: null,
                    hint: `DARF de ${money.brl(exchange.amount)}, vencimento ${isoDay(exchange.due_date, true)}.`,
                  }
                : { ...paidField(paid, fmt), hint: `Marcado como pago. Vencimento ${isoDay(exchange.due_date, true)}.` },
            ]}
            context={name}
            onCopy={onCopy}
          />
        </section>
      )}
      {crypto && (
        <p className="tax-field__hint">
          Cripto: DARF 4600 de {money.brl(crypto.amount)}. O ganho de capital vai no GCAP, não neste demonstrativo.
        </p>
      )}
    </article>
  );
}

/** O que o programa calcula sozinho, para conferir: uma linha por campo, uma coluna por grupo. */
function ComputedValues({ table, caption }: Readonly<{ table: ComputedTable; caption: string }>) {
  return (
    <table className="tax-computed">
      <caption>
        <span className="tax-fill-block__part">O programa calcula (confira)</span>
        <span className="sr-only">{caption}</span>
      </caption>
      {table.columns.length > 1 && (
        <thead>
          <tr>
            <td />
            {table.columns.map((column) => (
              <th key={column} scope="col">
                {column}
              </th>
            ))}
          </tr>
        </thead>
      )}
      <tbody>
        {table.rows.map((row) => (
          <tr key={row.label}>
            <th scope="row">{row.label}</th>
            {row.cells.map((cell) => (
              <td key={cell.label}>{cell.shown}</td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function paidField(amount: number, fmt: Formatters): Field {
  return { label: "Imposto pago (DARF 6015)", shown: fmt.brl(amount), copy: fieldAmount(amount), nowrap: true };
}

function darfColumns(money: Money, year: number): DataColumn<DarfRow>[] {
  return [
    { key: "period", label: "Período de apuração", rowHeader: true, sortBy: "period", cell: ({ month }) => `${monthName(month)} de ${year}` },
    { key: "code", label: "Código", sortBy: "code", cell: ({ darf }) => darf.code },
    { key: "due", label: "Vencimento", sortBy: "due", cell: ({ darf }) => isoDay(darf.due_date, true) },
    { key: "amount", label: "Valor", align: "end", sortBy: "amount", cell: ({ darf }) => money.brl(darf.amount) },
    {
      key: "paid",
      label: "Pago",
      sortBy: "paid",
      cell: ({ darf }) =>
        darf.paid ? (
          <>
            Sim, marcado em {formatDay(darf.paid.paid_at)}
            {!darf.paid.same_amount && <span className="tax-payers">marcado com {money.brl(darf.paid.amount)}; o valor mudou depois</span>}
          </>
        ) : (
          "Não marcado"
        ),
    },
  ];
}

/**
 * A declaração ficha a ficha, para preencher o programa IRPF: Bens e
 * Direitos, Rendimentos Isentos e de Tributação Exclusiva, Renda Variável mês
 * a mês e os DARFs do ano, cada campo com o valor e o "Copiar", cada ficha em
 * CSV, e a impressão (ou PDF) de tudo. Diz por que não há arquivo para
 * importar (docs/ir.md § 9).
 */
export function ProgramSheets({ irpf, program }: Readonly<{ irpf: Irpf; program: IrpfProgram }>) {
  const money = useMoney();
  const toast = useToast();
  const fmt: Formatters = { brl: money.brl, quantity: money.quantity };
  const { year, exercise } = program;
  const rows = incomeRows(irpf.exempt_income, irpf.exclusive_income);
  const months = program.months.filter((m) => m.has_entries);
  const darfs: DarfRow[] = program.months.flatMap((m) => m.darfs.map((darf) => ({ month: m.month, darf })));
  const assetSort = useSort(ASSET_CARDS_SORT, { count: program.assets.length });
  const incomeSort = useSort(INCOME_CARDS_SORT, { count: rows.length });
  const darfSort = useSort(DARFS_SORT, { count: darfs.length });
  const assetGrid = useCardGlide(ASSET_CARDS_SORT.id, assetSort.enabled, orderKey(assetSort.state));
  const assets = sortRows(program.assets, ASSET_CARDS_SORT, assetSort.state);

  const copy: CopyFn = async (text, what) => {
    try {
      await navigator.clipboard.writeText(text);
      toast({ tone: "success", message: `Copiado: ${what}.` });
      return true;
    } catch {
      toast({ tone: "error", message: "Não consegui copiar. Selecione o texto e copie à mão." });
      return false;
    }
  };
  const download = (name: string, text: string) => {
    try {
      downloadText(`prumo-irpf-${exercise}-${name}.csv`, text);
    } catch {
      toast({ tone: "error", message: "Não consegui baixar o arquivo." });
    }
  };

  return (
    <div className="tax-program">
      <aside className="tax-program__why" role="note" aria-label="Por que não há arquivo para importar">
        <p>
          <strong>Sem arquivo para importar.</strong> O programa da Receita só importa o que vem da própria Receita, e um arquivo
          feito por fora poderia entrar com erro sem aviso. Aqui vai cada ficha, campo a campo, para copiar.
        </p>
        <InfoTip label="Por que o Prumo não gera o arquivo da declaração" align="end" placement="bottom">
          O programa IRPF importa a declaração do ano anterior, a pré-preenchida (pela conta gov.br prata ou ouro, com o que
          bancos, corretoras e empresas mandam à Receita) e os dados do Carnê-Leão e do GCAP. A Receita não publica formato para
          outro programa entregar bens e rendimentos: o único leiaute publicado é o do arquivo da declaração inteira (o último, de
          2023), com campos de controle cujo cálculo não é publicado. Fontes: gov.br/receitafederal, “Declaração pré-preenchida” e
          “Documentos técnicos › DIRPF”.
        </InfoTip>
        <button type="button" className="link-btn tax-program__print" onClick={printSheets}>
          Imprimir ou salvar em PDF
        </button>
      </aside>
      {money.hidden && <p className="tax-field__hint">Com os valores ocultos, a impressão sai mascarada. O “Copiar” e o CSV levam os valores de verdade.</p>}

      <section className="tax-block" aria-label="Passo a passo">
        <h3 className="tax-subtitle">Passo a passo no IRPF {exercise}</h3>
        <ol className="tax-steps">
          <li>
            Comece pela declaração de {exercise - 1} ou pela pré-preenchida: elas já trazem os bens de 31/12/{year - 1}.
          </li>
          <li>
            <strong>Bens e Direitos</strong>: em cada item abaixo, se ele já veio, atualize a situação em 31/12/{year}; se não,
            clique em Novo e preencha os campos nesta ordem. O vendido no ano fica com zero em 31/12/{year}.
          </li>
          <li>
            <strong>Rendimentos Isentos e Não Tributáveis</strong> e <strong>Sujeitos à Tributação Exclusiva</strong>: escolha o
            tipo pelo código e faça uma linha por fonte pagadora.
          </li>
          <li>
            <strong>Renda Variável</strong>: em cada mês listado, digite os campos de “Você digita” e confira os que o programa
            calcula. O FII tem a ficha própria.
          </li>
          {year >= ABROAD_FIRST_YEAR && (
            <li>
              <strong>Exterior</strong> (Lei 14.754/2023): cada ação, REIT, ETF ou título nos EUA é um bem com país 249 e o quadro
              “Aplicação Financeira” preenchido; o programa soma o imposto de 15% da ficha das aplicações no exterior.
            </li>
          )}
          <li>Confira tudo com os informes de rendimentos das empresas, dos fundos e da corretora antes de entregar.</li>
        </ol>
      </section>

      <section className="tax-block" aria-label="Bens e Direitos">
        <SheetHeader title="Bens e Direitos" file="Bens e Direitos" onDownload={() => download("bens-e-direitos", assetsCsv(program.assets, year))}>
          {program.doubts.includes("irpf_codes") && <DoubtTip doubt="irpf_codes" />}
        </SheetHeader>
        {program.assets.length === 0 ? (
          <p className="tax-facts">Nenhuma posição em 31/12/{year - 1} nem em 31/12/{year} dentro do IR do Prumo.</p>
        ) : (
          <>
            <SortBar sort={assetSort} />
            <div ref={assetGrid} className="tax-fill-grid">
              {assets.map((asset, index) => (
                <AssetCard key={asset.symbol} asset={asset} year={year} fmt={fmt} onCopy={copy} index={index} />
              ))}
            </div>
          </>
        )}
      </section>

      <section className="tax-block" aria-label="Rendimentos">
        <SheetHeader title="Rendimentos" file="Rendimentos" onDownload={() => download("rendimentos", incomeCsv(rows))}>
          {irpf.doubts.includes("interest_on_equity_net") && <DoubtTip doubt="interest_on_equity_net" />}
        </SheetHeader>
        {rows.length === 0 ? (
          <p className="tax-facts">Nenhum rendimento neste ano.</p>
        ) : (
          <>
            <SortBar sort={incomeSort} />
            {(["isentos", "exclusiva"] as const).map((sheet) => (
              <IncomeSheet
                key={sheet}
                sheet={sheet}
                rows={sortRows(
                  rows.filter((row) => row.sheet === sheet),
                  INCOME_CARDS_SORT,
                  incomeSort.state,
                )}
                enabled={incomeSort.enabled}
                order={orderKey(incomeSort.state)}
                fmt={fmt}
                onCopy={copy}
              />
            ))}
          </>
        )}
      </section>

      <section className="tax-block" aria-label="Renda variável">
        <SheetHeader title="Renda Variável, mês a mês" file="Renda Variável" onDownload={() => download("renda-variavel", variableIncomeCsv(program.months))}>
          {program.doubts
            .filter((d) => d === "spot_stocks_line" || d === "agribusiness_separate_from_real_estate" || d === "fund_day_trade_withholding")
            .map((d) => (
              <DoubtTip key={d} doubt={d} />
            ))}
        </SheetHeader>
        {months.length === 0 ? (
          <p className="tax-facts">Nenhum mês com operação em bolsa nem prejuízo a levar em {year}.</p>
        ) : (
          <div className="tax-fill-grid">
            {months.map((month, index) => (
              <MonthCard key={month.month} month={month} money={money} fmt={fmt} onCopy={copy} index={index} />
            ))}
          </div>
        )}
      </section>

      <section className="tax-block" aria-label="DARFs do ano">
        <SheetHeader title="DARFs do ano" file="DARFs" onDownload={() => download("darfs", darfsCsv(program.months, year))}>
          {program.doubts.includes("darf_paid_sheet") && <DoubtTip doubt="darf_paid_sheet" />}
        </SheetHeader>
        <DataTable
          caption="DARFs do ano"
          columns={darfColumns(money, year)}
          rows={sortRows(darfs, DARFS_SORT, darfSort.state)}
          rowKey={({ month, darf }) => `${month}-${darf.code}`}
          sorting={darfSort}
          empty={`Nenhum DARF a pagar em ${year}.`}
        />
        <p className="field__hint">“Pago” é a marca que você pôs na tabela dos meses; o comprovante do banco é o que vale.</p>
      </section>

      {year >= ABROAD_FIRST_YEAR && <AbroadSheets year={year} onCopy={copy} onDownload={(text) => download("exterior", text)} />}
    </div>
  );
}

/** Uma folha de rendimentos (isentos ou exclusiva), com os cartões na ordem escolhida. */
function IncomeSheet({
  sheet,
  rows,
  enabled,
  order,
  fmt,
  onCopy,
}: Readonly<{ sheet: IncomeRow["sheet"]; rows: IncomeRow[]; enabled: boolean; order: string; fmt: Formatters; onCopy: CopyFn }>) {
  const grid = useCardGlide(INCOME_CARDS_SORT.id, enabled, order);
  if (rows.length === 0) return null;
  return (
    <div className="tax-block">
      <h4 className="tax-fill-block__title">
        {sheet === "isentos" ? "Rendimentos Isentos e Não Tributáveis" : "Rendimentos Sujeitos à Tributação Exclusiva"}
      </h4>
      <div ref={grid} className="tax-fill-grid">
        {rows.map((row, index) => (
          <IncomeCard key={incomeCardKey(row)} row={row} fmt={fmt} onCopy={onCopy} index={index} />
        ))}
      </div>
    </div>
  );
}

function AbroadAssetCard({ asset, year, fmt, onCopy, index }: Readonly<{ asset: AbroadAsset; year: number; fmt: AbroadFormatters; onCopy: CopyFn; index: number }>) {
  return (
    <article className="tax-fill-card m-enter" style={staggerIndex(index)} aria-label={`Bem no exterior: ${asset.symbol}`} data-key={asset.symbol}>
      <header className="tax-fill-card__head">
        <AssetIcon symbol={asset.symbol} assetClass={asset.kind === "reit" ? "us_reits" : "intl_stocks"} size="sm" />
        <strong>{asset.symbol}</strong>
        {asset.current.quantity === 0 && asset.previous.quantity > 0 && <span className="tax-payers">vendido no ano</span>}
        {asset.previous.quantity === 0 && asset.current.quantity > 0 && <span className="tax-payers">novo no ano</span>}
      </header>
      <FieldList fields={abroadAssetFields(asset, year, fmt)} context={asset.symbol} onCopy={onCopy} />
      <section className="tax-fill-block" aria-label={`Aplicação Financeira, ${asset.symbol}`}>
        <h4 className="tax-fill-block__title">Aplicação Financeira (R$)</h4>
        <FieldList fields={financialFields(asset, fmt)} context={`Aplicação Financeira, ${asset.symbol}`} onCopy={onCopy} />
      </section>
    </article>
  );
}

/**
 * O exterior na declaração (Lei 14.754/2023, docs/ir.md § 10): os bens com
 * país 249 e o quadro "Aplicação Financeira" de cada um, e a ficha das
 * aplicações financeiras e lucros e dividendos no exterior, que o programa
 * soma (o Prumo mostra para conferir).
 */
function AbroadSheets({ year, onCopy, onDownload }: Readonly<{ year: number; onCopy: CopyFn; onDownload: (text: string) => void }>) {
  const money = useMoney();
  const abroad = useTaxAbroad(year);
  const fmt = abroadFormatters(money);
  const report: TaxAbroad | undefined = abroad.data;
  const sort = useSort(ABROAD_CARDS_SORT, { count: report?.assets.length ?? 0 });
  const grid = useCardGlide(ABROAD_CARDS_SORT.id, sort.enabled, orderKey(sort.state));
  return (
    <>
      <section className="tax-block" aria-label="Bens e Direitos no exterior">
        <SheetHeader title="Bens e Direitos no exterior" file="Bens no exterior" onDownload={() => report && onDownload(abroadCsv(report.assets, year))}>
          {report?.doubts.includes("abroad_codes") && <DoubtTip doubt="abroad_codes" />}
          {report?.doubts.includes("abroad_foreign_tax_field") && <DoubtTip doubt="abroad_foreign_tax_field" />}
        </SheetHeader>
        {abroad.isError && (
          <p role="alert" className="tax-facts">
            Não consegui montar o exterior: {errorMessage(abroad.error)}
          </p>
        )}
        {report && report.assets.length === 0 && <p className="tax-facts">Nenhum bem nos EUA em 31/12/{year - 1} nem em 31/12/{year}.</p>}
        {report && report.assets.length > 0 && (
          <>
            <SortBar sort={sort} />
            <div ref={grid} className="tax-fill-grid">
              {sortRows(report.assets, ABROAD_CARDS_SORT, sort.state).map((asset, index) => (
                <AbroadAssetCard key={asset.symbol} asset={asset} year={year} fmt={fmt} onCopy={onCopy} index={index} />
              ))}
            </div>
          </>
        )}
      </section>

      {report && (
        <section className="tax-block" aria-label="Aplicações financeiras e lucros e dividendos no exterior">
          <h3 className="tax-subtitle">
            Aplicações financeiras e lucros e dividendos no exterior
            {report.doubts.includes("abroad_credit_with_loss") && <DoubtTip doubt="abroad_credit_with_loss" />}
          </h3>
          <p className="tax-field__hint">
            O programa soma o “Rendimento ou Perda” e o “Imposto pago no Exterior” de cada bem acima e calcula o imposto de 15%. Nada a
            digitar aqui: confira com o que o programa mostrar.
          </p>
          <table className="tax-computed">
            <caption>
              <span className="tax-fill-block__part">O programa calcula (confira)</span>
              <span className="sr-only">Aplicações financeiras no exterior, {year}</span>
            </caption>
            <tbody>
              {summaryRows(report.summary, year, fmt).map((row) => (
                <tr key={row.label}>
                  <th scope="row">{row.label}</th>
                  <td>{row.pending ? <strong>{row.shown}</strong> : row.shown}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}
    </>
  );
}
