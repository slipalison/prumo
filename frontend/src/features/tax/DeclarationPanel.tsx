import { errorMessage } from "../../api/client";
import { Term } from "../../components/Term";
import type { Irpf, IrpfAsset } from "../../api/taxTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { useToast } from "../../components/toastContext";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { sortRows, type SortSpec } from "../../lib/sort";
import { useSort } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { CopyButton } from "../../components/CopyButton";
import { DoubtTip } from "./DoubtTip";
import { BalanceText } from "./MonthsPanel";
import { IncomeReport } from "./IncomeReport";
import { incomeRows } from "./programFields";
import { ProgramSheets } from "./ProgramSheets";
import { declarationTitle } from "./taxStory";
import { INSTRUMENT_LABEL, irpfLabel } from "./taxText";
import { useIrpfProgram } from "./useTax";

type DeclarationView = "sheets" | "summary";
const VIEWS = ["sheets", "summary"] as const;
/** A visão lembrada da declaração (`useViewChoice`, chave `<tela>.<painel>`). */
export const DECLARATION_VIEW_KEY = "impostos.declaracao";

/** Bens e Direitos no resumo (`impostos.bens`): o padrão é o do servidor, pelo símbolo. */
const ASSETS_SORT: SortSpec<IrpfAsset> = {
  id: "impostos.bens",
  defaultIs: { by: "symbol", dir: "asc" },
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: (asset) => asset.symbol },
    // "03 01" antes de "03 02" e de "08 01": a comparação numérica lê os números do grupo e do código.
    { key: "sheet", label: "Ficha", kind: "text", value: (asset) => `${asset.group} ${asset.code}` },
    { key: "quantity", label: "Quantidade", kind: "number", value: (asset) => asset.quantity },
    { key: "cost", label: "Situação em 31/12", kind: "number", value: (asset) => asset.total_cost },
    { key: "average", label: "Preço médio", kind: "number", value: (asset) => asset.average_price },
  ],
};

function assetText(asset: IrpfAsset, quantity: string, cost: string, average: string): string {
  return `${asset.symbol} (${INSTRUMENT_LABEL[asset.instrument]}): ${quantity} unidades. Grupo ${asset.group}, código ${asset.code}. Situação em 31/12: ${cost} (custo de aquisição, preço médio ${average}).`;
}

/**
 * A declaração do ano, em duas visões no seletor do painel: **ficha a ficha**
 * (a principal: cada campo do programa IRPF com o valor e o "Copiar", CSV e
 * impressão; `ProgramSheets`) e o **resumo** (Bens e Direitos numa tabela, os
 * rendimentos por fonte pagadora e o saldo da renda variável). O título diz
 * quanto há para preencher. Cada dúvida jurídica fica no ⓘ azul do bloco que
 * ela toca.
 */
export function DeclarationPanel({ irpf }: Readonly<{ irpf: Irpf }>) {
  const [view, setView] = useViewChoice<DeclarationView>(DECLARATION_VIEW_KEY, VIEWS, "sheets");
  const program = useIrpfProgram(irpf.year);
  const months = program.data ? program.data.months.filter((m) => m.has_entries).length : null;
  const title = declarationTitle({
    year: irpf.year,
    assets: program.data?.assets.length ?? irpf.assets.length,
    incomes: incomeRows(irpf.exempt_income, irpf.exclusive_income).length,
    months,
  });

  return (
    <Panel
      title={title}
      info={`O ano-calendário ${irpf.year}, na declaração entregue em ${irpf.year + 1}. Ficha a ficha traz cada campo do programa da Receita na ordem dele, para copiar; o resumo junta tudo em tabelas.`}
      infoLabel="Como usar a declaração"
      actions={
        <Segmented
          label="Visão da declaração"
          options={[
            { id: "sheets", label: "Ficha a ficha" },
            { id: "summary", label: "Resumo" },
          ]}
          value={view}
          onChange={setView}
        />
      }
    >
      {view === "sheets" ? (
        <>
          {program.isPending && (
            <output className="tax__loading" aria-label="Carregando as fichas">
              <Skeleton height={200} radius={16} />
            </output>
          )}
          {program.isError && (
            <p role="alert" className="tax-facts">
              Não consegui montar as fichas: {errorMessage(program.error)}
            </p>
          )}
          {program.data && <ProgramSheets irpf={irpf} program={program.data} />}
        </>
      ) : (
        <DeclarationSummary irpf={irpf} />
      )}
    </Panel>
  );
}

/** O resumo: Bens e Direitos numa tabela, os rendimentos e a renda variável do ano. */
function DeclarationSummary({ irpf }: Readonly<{ irpf: Irpf }>) {
  const money = useMoney();
  const pending = (irpf.year_end.pending_darf.exchange_net_gain ?? 0) + (irpf.year_end.pending_darf.capital_gain ?? 0);

  return (
    <>
      <section className="tax-block">
        <h3 className="tax-subtitle">
          Bens e Direitos (situação em 31/12)
          {irpf.doubts.includes("irpf_codes") && <DoubtTip doubt="irpf_codes" />}
        </h3>
        <AssetsTable assets={irpf.assets} />
      </section>

      <IncomeReport exempt={irpf.exempt_income} exclusive={irpf.exclusive_income} doubts={irpf.doubts} />

      <section className="tax-block">
        <h3 className="tax-subtitle">
          Renda variável
          {irpf.doubts.includes("withholding_leftover") && <DoubtTip doubt="withholding_leftover" />}
        </h3>
        <p className="tax-facts">
          <Term id="darf">DARF</Term> do ano: {money.brl(irpf.darf_total)}. Prejuízo que passa para {irpf.year + 1}:{" "}
          <BalanceText balance={irpf.year_end} empty="nenhum" />.
          {pending > 0 && <> DARF abaixo do mínimo que fica para janeiro: {money.brl(pending)}.</>}
          {irpf.withholding_left > 0 && <> IR retido que sobrou: {money.brl(irpf.withholding_left)}.</>}
        </p>
      </section>
    </>
  );
}

/** As colunas de Bens e Direitos; `onCopy` leva a linha do ativo para a área de transferência. */
function assetColumns(money: Money, onCopy: (asset: IrpfAsset) => Promise<boolean>): DataColumn<IrpfAsset>[] {
  return [
    {
      key: "asset",
      label: "Ativo",
      rowHeader: true,
      sortBy: "symbol",
      cell: (asset) => (
        <span className="tax-asset">
          <AssetIcon symbol={asset.symbol} assetClass={asset.instrument === "crypto" ? "crypto" : null} size="sm" />
          {asset.symbol}
        </span>
      ),
    },
    {
      key: "sheet",
      label: "Ficha",
      sortBy: "sheet",
      cell: (asset) => (
        <span className="tax-sheet">
          Grupo {asset.group} · Código {asset.code} · {irpfLabel(asset.group, asset.code, asset.label)}
        </span>
      ),
    },
    {
      key: "quantity",
      label: "Quantidade",
      align: "end",
      sortBy: "quantity",
      cell: (asset) => `${money.quantity(asset.quantity, asset.instrument === "crypto")} unidades`,
    },
    { key: "cost", label: "Situação em 31/12", align: "end", sortBy: "cost", cell: (asset) => money.brl(asset.total_cost) },
    { key: "average", label: "Preço médio", align: "end", wideOnly: true, sortBy: "average", cell: (asset) => money.brl(asset.average_price) },
    {
      key: "copy",
      label: "Copiar",
      align: "end",
      cell: (asset) => (
        <CopyButton onCopy={() => onCopy(asset)} label={`Copiar a linha de ${asset.symbol}`}>
          Copiar
        </CopyButton>
      ),
    },
  ];
}

function AssetsTable({ assets }: Readonly<{ assets: IrpfAsset[] }>) {
  const money = useMoney();
  const toast = useToast();
  const sort = useSort(ASSETS_SORT, { count: assets.length });

  const copy = async (asset: IrpfAsset): Promise<boolean> => {
    // O que vai para a área de transferência é o valor de verdade: copiar é
    // o que a pessoa pediu, e a tela continua mascarada.
    const real = assetText(
      asset,
      asset.quantity.toLocaleString("pt-BR", { maximumFractionDigits: 8 }),
      asset.total_cost.toLocaleString("pt-BR", { style: "currency", currency: "BRL" }),
      asset.average_price.toLocaleString("pt-BR", { style: "currency", currency: "BRL", maximumFractionDigits: 8 }),
    );
    try {
      await navigator.clipboard.writeText(real);
      toast({ tone: "success", message: `Linha de ${asset.symbol} copiada.` });
      return true;
    } catch {
      toast({ tone: "error", message: "Não consegui copiar. Selecione o texto e copie à mão." });
      return false;
    }
  };

  return (
    <DataTable
      caption="Bens e Direitos"
      columns={assetColumns(money, copy)}
      rows={sortRows(assets, ASSETS_SORT, sort.state)}
      rowKey={(asset) => asset.symbol}
      sorting={sort}
      empty="Nenhuma posição em 31/12 dentro do IR do Prumo."
    />
  );
}
