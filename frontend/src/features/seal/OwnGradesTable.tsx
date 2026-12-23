import { useMemo, useState, type ReactNode } from "react";
import { SEAL_GRADES, type Seal, type SealGrade, type SealSettings } from "../../api/sealTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import type { SortSpec } from "../../lib/sort";
import { useSort, useStableOrder } from "../../lib/useSort";
import { SymbolCombobox } from "../portfolio/SymbolCombobox";
import { CellPair } from "./CellPair";
import { DetailToggle, GradeDetail } from "./GradeDetail";
import { GradeQuestionsTip } from "./GradeGuide";
import { GradeOrigin } from "./GradeOrigin";
import {
  backText,
  effectiveGrade,
  gradeAt,
  inheritedGrade,
  inheritedText,
  noGradeReason,
  ownAssets,
  ownTitle,
  personGrade,
  rowId,
  scopeReach,
  scopesOf,
  type GradeIndex,
  type OwnAsset,
  type ValidGrade,
} from "./sealGrades";
import { GradeMark, StateMark } from "./SealIcons";
import { sealHref } from "./sealLinks";
import { pickerIdOf } from "./sealRowIds";
import { GRADE_MISSING, GRADE_QUESTIONS_TITLE, GRADE_TEXT, noneText } from "./sealText";
import { StabilityWhy } from "./StabilityWhy";
import { accountOf, besideSegment, historyParts, historyShare, whySteps, whyTitle } from "./stabilityStory";
import type { SealFlow } from "./useSealFlow";
import { WhyNoGrade } from "./WhyNoGrade";
import "./sealSettings.css";

type OwnGradesTableProps = {
  id: string;
  settings: SealSettings;
  seals: Readonly<Record<string, Seal>>;
  /** Os ativos da carteira e dos seguidos que podem ter selo. */
  assets: readonly OwnAsset[];
  /** O nome de cada um, pelo código, quando a tela o tem. */
  names: Readonly<Record<string, string>>;
  /** Os da busca e os que perderam a nota nesta visita: continuam na tabela. */
  visited: readonly string[];
  onPick: (symbol: string) => void;
  index: GradeIndex;
  flow: SealFlow;
  onGrade: (asset: OwnAsset, grade: SealGrade | null) => void;
  /** As linhas abertas; um aberto não fecha o outro. */
  open: ReadonlySet<string>;
  onToggle: (symbol: string) => void;
  /** No lugar da tabela quando os ativos da pessoa não chegaram. */
  failed: ReactNode;
};

type OwnRow = { asset: OwnAsset; valid: ValidGrade | null; outside: boolean };

const SPEC: SortSpec<OwnRow> = {
  id: "selo.ativos",
  defaultIs: { by: "symbol", dir: "asc" },
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: ({ asset }) => asset.symbol },
    {
      key: "grade",
      label: "Nota que vale",
      kind: "ordinal",
      value: ({ valid }) => (valid ? GRADE_TEXT[valid.grade] : null),
      rank: SEAL_GRADES.map((grade) => GRADE_TEXT[grade]),
      phrases: ["Da Estável à Instável", "Da Instável à Estável"],
    },
    {
      key: "history",
      label: "O histórico",
      kind: "number",
      value: ({ asset }) => (asset.criterion.calculated ? historyShare(asset.criterion.calculated) : null),
    },
  ],
};

const keyOf = ({ asset }: OwnRow) => asset.symbol;
const detailIdOf = ({ asset }: OwnRow) => `${pickerIdOf(rowId("asset", asset.symbol))}-conta`;

/**
 * Os ativos da pessoa, cada um com a nota que vale, de quem ela é e o que o
 * histórico fez com a do segmento. A nota se troca na linha aberta, ao lado da
 * conta. A busca põe outro ativo no topo, já aberto; quem tem nota só dele e não
 * é da carteira continua na tabela.
 */
export function OwnGradesTable(props: Readonly<OwnGradesTableProps>) {
  const { id, settings, seals, assets, names, visited, onPick, index, flow, onGrade, open, onToggle, failed } = props;
  const [text, setText] = useState("");
  // O da busca entra no topo, já aberto, e fica lá até a pessoa ordenar: quem ordena quer a lista inteira na ordem.
  const [top, setTop] = useState<readonly string[]>([]);
  const rows = useMemo(() => {
    const mine = new Set(assets.map((a) => a.symbol));
    return ownAssets(seals)
      .filter(({ symbol }) => mine.has(symbol) || visited.includes(symbol) || gradeAt(index, "asset", symbol) !== null)
      .map((asset): OwnRow => {
        const { symbol, criterion, kind } = asset;
        return { asset, valid: effectiveGrade(scopesOf(symbol, criterion, kind), index, criterion.calculated), outside: !mine.has(symbol) };
      });
  }, [assets, seals, visited, index]);
  const sort = useSort(SPEC, { count: rows.length, onGesture: () => setTop([]) });
  const stable = useStableOrder(rows, keyOf, SPEC, sort.displayed);
  const ordered = [...top.flatMap((symbol) => stable.find((row) => row.asset.symbol === symbol) ?? []), ...stable.filter((row) => !top.includes(row.asset.symbol))];
  return (
    <Panel
      id={id}
      tabIndex={-1}
      className="own-grades"
      title={failed ? "Os seus ativos" : ownTitle(assets, index)}
      infoLabel={GRADE_QUESTIONS_TITLE}
      info={<GradeQuestionsTip />}
      subtitle="Da carteira e dos seguidos."
    >
      <div className="own-grades__search">
        <SymbolCombobox
          id="seal-asset-search"
          label="Dar nota a outro ativo"
          placeholder="Código ou nome"
          value={text}
          onChange={setText}
          onSelect={(suggestion) => {
            const symbol = suggestion.symbol.toUpperCase();
            setText("");
            setTop((current) => [symbol, ...current.filter((s) => s !== symbol)]);
            onPick(symbol);
          }}
        />
      </div>
      <PickedNotes picked={top} seals={seals} />
      {failed}
      {!(failed && rows.length === 0) && (
        <DataTable
          caption="A nota de estabilidade dos seus ativos"
          className="own-grades__table"
          cozy
          columns={columnsOf(names, open, onToggle)}
          rows={ordered}
          rowKey={keyOf}
          sorting={sort}
          empty="Você ainda não tem ativos na carteira nem seguidos. Busque um acima para ver ou trocar a nota dele."
          detailId={detailIdOf}
          detail={detailOf(open, { settings, index, flow, onGrade })}
        />
      )}
    </Panel>
  );
}

/** O ativo da busca que ainda não chegou ou que não tem selo, com o porquê. */
function PickedNotes({ picked, seals }: Readonly<{ picked: readonly string[]; seals: Readonly<Record<string, Seal>> }>) {
  const waiting = picked.filter((symbol) => !seals[symbol]);
  const none = picked.flatMap((symbol) => {
    const seal = seals[symbol];
    return seal?.criteria.length === 0 ? [{ symbol, text: noneText(seal.reason).short }] : [];
  });
  if (waiting.length === 0 && none.length === 0) return null;
  return (
    <div className="own-grades__notes" aria-live="polite">
      {waiting.map((symbol) => (
        <Skeleton key={symbol} height={24} />
      ))}
      {none.map(({ symbol, text }) => (
        <p key={symbol} className="seal-settings__note">
          {symbol} não tem selo: {text}.
        </p>
      ))}
    </div>
  );
}

function columnsOf(names: Readonly<Record<string, string>>, open: ReadonlySet<string>, onToggle: (symbol: string) => void): Array<DataColumn<OwnRow>> {
  return [
    {
      key: "symbol",
      label: "Ativo",
      rowHeader: true,
      sortBy: "symbol",
      cell: ({ asset, outside }) => <AssetName asset={asset} name={outside ? "fora da sua carteira" : (names[asset.symbol] ?? "")} />,
    },
    { key: "grade", label: "Nota que vale", sortBy: "grade", cell: (row) => <ValidCell row={row} /> },
    { key: "segment", label: "Do segmento", wideOnly: true, cell: ({ asset }) => <SegmentGradeCell asset={asset} /> },
    {
      key: "history",
      label: "O histórico",
      wideOnly: true,
      sortBy: "history",
      headerInfo: (
        <InfoTip label="O que é o histórico" align="end">
          Em quantos anos a operação da empresa deu prejuízo, dos que o Prumo mediu desde 2010, e o que isso faz com a nota do segmento.
        </InfoTip>
      ),
      cell: ({ asset }) => <HistoryCell calculated={asset.criterion.calculated} />,
    },
    {
      key: "action",
      label: "Nota",
      header: <span className="sr-only">Ver e trocar a nota</span>,
      align: "end",
      cell: (row) => (
        <DetailToggle open={open.has(row.asset.symbol)} detailId={detailIdOf(row)} subject={row.asset.symbol} onToggle={() => onToggle(row.asset.symbol)} action={needsPerson(row) ? "give" : "swap"} />
      ),
    },
  ];
}

/** A nota só pode vir da pessoa, e ela ainda não deu. */
const needsPerson = ({ asset, valid }: OwnRow) => valid === null && noGradeReason(asset.kind, asset.criterion) !== "waiting";

function AssetName({ asset, name }: Readonly<{ asset: OwnAsset; name: string }>) {
  return (
    <span className="own-grades__asset">
      <AssetIcon symbol={asset.symbol} assetClass={asset.kind === "fund" ? "br_reits" : "br_stocks"} size="sm" />
      <span className="own-grades__names">
        <a href={sealHref(asset.symbol)} className="own-grades__symbol">
          {asset.symbol}
        </a>
        {name && name !== asset.symbol && <span className="own-grades__name">{name}</span>}
      </span>
    </span>
  );
}

/** A nota e a origem; sem nenhuma, de quem é a falta. Empilhada, a linha diz também o que o histórico fez com a do segmento. */
function ValidCell({ row }: Readonly<{ row: OwnRow }>) {
  const { asset, valid } = row;
  const { calculated } = asset.criterion;
  if (!valid) {
    return (
      <span className="grade-origin grade-origin--row own-grades__missing">
        <StateMark state="missing" size={16} />
        <span>{needsPerson(row) ? GRADE_MISSING : "Ainda não lida"}</span>
      </span>
    );
  }
  return (
    <>
      <GradeOrigin valid={valid} calculated={calculated} size="row" />
      {calculated && <span className="own-grades__beside">{valid.scope === "calculated" ? besideSegment(calculated) : `A calculada é ${GRADE_TEXT[calculated.grade]}`}</span>}
    </>
  );
}

function SegmentGradeCell({ asset }: Readonly<{ asset: OwnAsset }>) {
  const { calculated } = asset.criterion;
  if (!calculated) return <>—</>;
  return (
    <span className="grade-origin grade-origin--row">
      <GradeMark grade={calculated.segment_grade} />
      <span>{GRADE_TEXT[calculated.segment_grade]}</span>
    </span>
  );
}

/** O que o histórico da empresa conta e o que ele faz com a nota do segmento. */
function HistoryCell({ calculated }: Readonly<{ calculated: OwnAsset["criterion"]["calculated"] }>) {
  if (!calculated) return <>—</>;
  const { count, effect } = historyParts(calculated);
  return <CellPair lead={count} detail={effect} spoken={`${count}, ${effect}`} />;
}

type OwnDetailShared = Pick<OwnGradesTableProps, "settings" | "index" | "flow" | "onGrade">;
type OwnDetailProps = { asset: OwnAsset } & OwnDetailShared;

/** A linha de baixo de cada ativo: a conta e as pílulas dos que estão abertos. */
function detailOf(open: ReadonlySet<string>, shared: OwnDetailShared): (row: OwnRow) => ReactNode {
  return ({ asset }) => (open.has(asset.symbol) ? <OwnDetail asset={asset} {...shared} /> : null);
}

function OwnDetail({ asset, settings, index, flow, onGrade }: Readonly<OwnDetailProps>) {
  const { symbol, criterion, kind } = asset;
  const { calculated } = criterion;
  const options = scopesOf(symbol, criterion, kind);
  const at = { scope: "asset", key: symbol } as const;
  const from = inheritedGrade(options, "asset", index, calculated);
  const id = rowId("asset", symbol);
  const reason = noGradeReason(kind, criterion);
  return (
    <GradeDetail
      why={
        <>
          {calculated && (
            <StabilityWhy
              title={whyTitle(calculated.grade, personGrade(options, index) !== null)}
              steps={whySteps(calculated, symbol, !criterion.segment)}
              account={accountOf(calculated)}
            />
          )}
          {reason && <WhyNoGrade reason={reason} />}
        </>
      }
      reach={scopeReach(settings, at, Boolean(calculated))}
      control={{
        id: pickerIdOf(id),
        name: symbol,
        own: gradeAt(index, "asset", symbol),
        inherited: from ? { grade: from.grade, text: inheritedText(from, at) } : null,
        back: backText(from, "asset", Boolean(calculated)),
        line: flow.lines[id],
        onChange: (grade) => onGrade(asset, grade),
      }}
    />
  );
}
