import type { CSSProperties } from "react";
import { errorMessage } from "../../api/client";
import { useSeals } from "../../api/sealQueries";
import { COMPANY_CRITERIA, FUND_CRITERIA, type Seal, type SealCriterionCode, type SealKind } from "../../api/sealTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { TermById } from "../../components/TermText";
import { cx } from "../../lib/cx";
import { LevelMark, StateMark } from "./SealIcons";
import { sealHref } from "./sealLinks";
import { compareCell, compareLimit, incompleteShort, segmentOf } from "./sealStory";
import { awaitsPerson, COMPARE_INFO, criterionInfo, CRITERION_NAME, CRITERION_TERM, levelText, noneText } from "./sealText";
import "./seal.css";

type RowId = "level" | SealCriterionCode;
type Block = { kind: SealKind | null; title: string; rows: RowId[] };

const COMPANY_BLOCK: Block = { kind: "company", title: "Empresas", rows: [...COMPANY_CRITERIA] };
const FUND_BLOCK: Block = { kind: "fund", title: "Fundos imobiliários", rows: [...FUND_CRITERIA] };
const LEVEL_BLOCK: Block = { kind: null, title: "Nível do selo", rows: ["level"] };

/**
 * O Selo Prumo dos ativos escolhidos em Comparar: o nível e, por tipo de
 * ativo, cada critério com o estado e o número. É uma matriz com unidade por
 * linha: sem ordem, sem coluna destacada e sem "maior" ou "menor".
 */
export function SealCompare({ symbols }: Readonly<{ symbols: readonly string[] }>) {
  const query = useSeals(symbols);
  const seals = query.data ? symbols.flatMap((symbol) => query.data.seals[symbol.toUpperCase()] ?? []) : [];
  return (
    <Panel title={symbols.length > 1 ? "Selo Prumo lado a lado" : "Selo Prumo"} info={COMPARE_INFO} infoLabel="Como ler o Selo Prumo lado a lado" className="seal-compare">
      {query.isPending && <Skeleton height={260} radius={16} />}
      {query.isError && !query.data && (
        <div role="alert" className="compare__error">
          <p>Não consegui ler o selo agora. {errorMessage(query.error)}</p>
          <MagneticButton variant="ghost" magnetic={false} onClick={() => void query.refetch()}>
            Tentar de novo
          </MagneticButton>
        </div>
      )}
      {query.data && <SealMatrix seals={seals} refreshing={query.isPlaceholderData} />}
    </Panel>
  );
}

function SealMatrix({ seals, refreshing }: Readonly<{ seals: readonly Seal[]; refreshing: boolean }>) {
  const withSeal = seals.filter((seal) => seal.criteria.length > 0);
  if (withSeal.length === 0) return <OnlyNone seals={seals} />;
  const has = (kind: SealKind) => withSeal.some((seal) => seal.kind === kind);
  const blocks = [LEVEL_BLOCK, ...(has("company") ? [COMPANY_BLOCK] : []), ...(has("fund") ? [FUND_BLOCK] : [])];
  return (
    <div className={cx("compare-table", refreshing && "is-refreshing")} style={{ "--compare-cols": seals.length } as CSSProperties}>
      {blocks.map((block, index) => {
        const columns = columnsOf(block, seals);
        // Os nomes dos ativos ficam à vista só no primeiro bloco (o mesmo desenho dos Indicadores lado a lado).
        const continued = columns.map((column) => ({ ...column, header: <span className="sr-only">{column.label}</span> }));
        return (
          <section key={block.title} aria-label={`Selo Prumo: ${block.title}`}>
            {block.kind && <h3 className="section-title compare-table__group">{block.title}</h3>}
            <DataTable
              caption={`Selo Prumo: ${block.title}`}
              columns={index === 0 ? columns : continued}
              rows={block.rows}
              rowKey={(row) => row}
              className={cx("compare-table__table", "seal-compare__table", index > 0 && "compare-table__table--continued")}
            />
          </section>
        );
      })}
    </div>
  );
}

/** Nenhum dos escolhidos tem selo: o porquê de cada um no lugar da tabela. */
function OnlyNone({ seals }: Readonly<{ seals: readonly Seal[] }>) {
  return (
    <ul className="compare-table__notes">
      {seals.map((seal) => (
        <li key={seal.symbol}>
          <strong>{seal.symbol}:</strong> <span>{noneText(seal.reason).sentence}</span>
        </li>
      ))}
    </ul>
  );
}

function columnsOf(block: Block, seals: readonly Seal[]): Array<DataColumn<RowId>> {
  const own = block.kind ? seals.filter((seal) => seal.kind === block.kind) : seals;
  return [
    { key: "criterion", label: "Critério", rowHeader: true, width: "15rem", cell: (row) => <RowName row={row} seals={own} kind={block.kind} /> },
    ...seals.map(
      (seal): DataColumn<RowId> => ({
        key: seal.symbol,
        label: seal.symbol,
        cell: (row) => (row === "level" ? <LevelCell seal={seal} /> : <CriterionCell seal={seal} criterion={row} kind={block.kind} />),
      }),
    ),
  ];
}

/** O critério com o limite da pessoa embaixo, uma vez por linha; a estabilidade explica de quem é a nota neste tipo de ativo. */
function RowName({ row, seals, kind }: Readonly<{ row: RowId; seals: readonly Seal[]; kind: SealKind | null }>) {
  if (row === "level") return <>Nível</>;
  const limit = compareLimit(seals, row);
  const info = row === "segment" ? criterionInfo(row, kind) : null;
  return (
    <span className="seal-compare__name">
      <TermById id={CRITERION_TERM[row]}>{CRITERION_NAME[row]}</TermById>
      {info && <InfoTip label={info.label}>{info.text}</InfoTip>}
      {limit && <span className="compare-row-label__context">{limit}</span>}
    </span>
  );
}

function LevelCell({ seal }: Readonly<{ seal: Seal }>) {
  const { level, reason } = seal;
  const why = level === "none" ? noneText(reason).short : incompleteShort(seal);
  return (
    <span className="seal-compare__cell">
      <span className="seal-compare__state">
        <LevelMark level={level} size={16} />
        {levelText(level, reason)}
      </span>
      {why && <span className="seal-compare__detail">{why}</span>}
    </span>
  );
}

const OTHER_KIND: Record<SealKind, string> = { company: "não é empresa", fund: "não é fundo imobiliário" };

type CriterionCellProps = { seal: Seal; criterion: SealCriterionCode; kind: SealKind | null };

function CriterionCell({ seal, criterion, kind }: Readonly<CriterionCellProps>) {
  const cell = seal.kind === kind ? compareCell(seal, criterion) : null;
  // A coluna é do ativo em todos os blocos: no do outro tipo ela fica vazia, com o porquê para o leitor de tela.
  if (!cell) return <span className="sr-only seal-compare__other">{seal.level === "none" || !kind ? "sem selo" : OTHER_KIND[kind]}</span>;
  const segment = criterion === "segment" ? segmentOf(seal) : undefined;
  const missingGrade = segment !== undefined && awaitsPerson(segment);
  return (
    <span className="seal-compare__cell">
      <span className="seal-compare__state">
        <StateMark state={cell.state} size={16} />
        {cell.label}
      </span>
      {cell.detail && <span className="seal-compare__detail">{cell.detail}</span>}
      {missingGrade && (
        <a className="link-btn seal-compare__grade" href={sealHref(seal.symbol)}>
          Dar a nota<span className="sr-only"> de estabilidade de {seal.symbol}</span>
        </a>
      )}
    </span>
  );
}
