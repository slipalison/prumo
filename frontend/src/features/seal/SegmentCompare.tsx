import { useMemo, useState, type ReactNode } from "react";
import { SEAL_GRADES, type SealGrade } from "../../api/sealTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { InfoTip } from "../../components/InfoTip";
import { formatPercent } from "../../lib/format";
import type { SortSpec } from "../../lib/sort";
import { useSort, useStableOrder } from "../../lib/useSort";
import { DetailToggle, GradeDetail } from "./GradeDetail";
import { GradeOrigin } from "./GradeOrigin";
import { LossBar, LossScale } from "./LossBar";
import { gradeAt, inheritedText, reachText, backText, type GradeIndex, type GradeRow, type ValidGrade } from "./sealGrades";
import { pickerIdOf } from "./sealRowIds";
import { counted, GRADE_TEXT } from "./sealText";
import { StabilityWhy } from "./StabilityWhy";
import { compareTitle, lossAxis, segmentAccount, segmentSteps, whyTitle, type LossAxis } from "./stabilityStory";
import type { SealFlow } from "./useSealFlow";
import "./sealSettings.css";

type SegmentCompareProps = {
  /** As linhas dos setores, com os segmentos dentro. */
  sectors: readonly GradeRow[];
  /** A média da bolsa; `null` enquanto os balanços não chegam. */
  market: number | null;
  index: GradeIndex;
  flow: SealFlow;
  onGrade: (row: GradeRow, grade: SealGrade | null) => void;
};

/** Um segmento na tabela: a linha dele, o setor e a nota que vale agora. */
type Compared = { row: GradeRow; sector: string; valid: ValidGrade | null };

const GRADE_RANK = SEAL_GRADES.map((grade) => GRADE_TEXT[grade]);

const SPEC: SortSpec<Compared> = {
  id: "selo.segmentos",
  defaultIs: { by: "loss", dir: "desc" },
  fields: [
    { key: "segment", label: "Segmento", kind: "text", value: ({ row }) => row.name },
    { key: "loss", label: "Anos com prejuízo", kind: "number", value: ({ row }) => row.calculated?.loss_percent },
    {
      key: "grade",
      label: "Nota que vale",
      kind: "ordinal",
      value: ({ valid }) => (valid ? GRADE_TEXT[valid.grade] : null),
      rank: GRADE_RANK,
      phrases: ["Da Estável à Instável", "Da Instável à Estável"],
    },
    { key: "own", label: "Seus ativos", kind: "number", value: ({ row }) => row.own.length },
    { key: "companies", label: "Empresas na conta", kind: "number", value: ({ row }) => row.calculated?.companies },
    {
      key: "essential",
      label: "Serviço essencial",
      kind: "ordinal",
      value: ({ row }) => row.calculated && yesNo(row.calculated.essential),
      rank: ["Sim", "Não"],
      phrases: ["Sim primeiro", "Não primeiro"],
    },
    { key: "count", label: "Ações", kind: "number", value: ({ row }) => row.count },
  ],
};

const yesNo = (value: boolean) => (value ? "Sim" : "Não");
const keyOf = ({ row }: Compared) => row.id;
const detailIdOf = ({ row }: Compared) => `${pickerIdOf(row.id)}-conta`;

/** A nota que vale no segmento: a dele, a do setor ou a calculada. */
function validIn(sector: GradeRow, row: GradeRow, index: GradeIndex): ValidGrade | null {
  const own = gradeAt(index, "segment", row.key);
  return own ? { scope: "segment", key: row.key, grade: own } : aboveSegment(sector.key, row, index);
}

/** A que vale no segmento sem a nota própria dele. */
function aboveSegment(sector: string, row: GradeRow, index: GradeIndex): ValidGrade | null {
  const broad = gradeAt(index, "sector", sector);
  if (broad) return { scope: "sector", key: sector, grade: broad };
  return row.calculated ? { scope: "calculated", grade: row.calculated.grade } : null;
}

/**
 * Os segmentos da B3 lado a lado: em que parte dos anos a operação das empresas
 * de cada um deu prejuízo, contra a média da bolsa. A comparação e o valor exato
 * estão na mesma linha, e a nota se troca ali mesmo.
 */
export function SegmentCompare({ sectors, market, index, flow, onGrade }: Readonly<SegmentCompareProps>) {
  const [open, setOpen] = useState<ReadonlySet<string>>(() => new Set());
  const rows = useMemo(
    () => sectors.flatMap((sector) => sector.segments.map((row): Compared => ({ row, sector: sector.key, valid: validIn(sector, row, index) }))),
    [sectors, index],
  );
  const sort = useSort(SPEC, { count: rows.length });
  const ordered = useStableOrder(rows, keyOf, SPEC, sort.displayed);
  const measured = useMemo(() => rows.flatMap(({ row }) => (row.calculated ? [row.calculated] : [])), [rows]);
  if (market === null || measured.length === 0) {
    return <p className="seal-settings__note">A comparação aparece quando o Prumo terminar de ler os balanços de todos os anos desde 2010.</p>;
  }
  const axis = lossAxis(
    measured.map((m) => m.loss_percent),
    market,
  );
  const toggle = (id: string) =>
    setOpen((current) => {
      const next = new Set(current);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  const position = new Map(ordered.map(({ row }, i) => [row.id, i]));
  return (
    <div className="segment-compare">
      <div>
        <h3 className="segment-compare__title">
          {compareTitle(
            measured.map((m) => m.grade),
            market,
          )}
        </h3>
        <p className="seal-settings__note">Parte dos anos com prejuízo da operação, desde 2010. Em dourado, os segmentos com ativo seu.</p>
      </div>
      <DataTable
        caption={`Segmentos da B3 pela parte dos anos com prejuízo da operação. Média da bolsa: ${formatPercent(market)}.`}
        className="segment-compare__table"
        cozy
        columns={columnsOf(axis, open, position, toggle)}
        rows={ordered}
        rowKey={keyOf}
        sorting={sort}
        detailId={detailIdOf}
        detail={detailOf(open, { market, index, flow, onGrade })}
      />
    </div>
  );
}

function columnsOf(axis: LossAxis, open: ReadonlySet<string>, position: ReadonlyMap<string, number>, toggle: (id: string) => void): Array<DataColumn<Compared>> {
  return [
    {
      key: "segment",
      label: "Segmento",
      rowHeader: true,
      sortBy: "segment",
      cell: ({ row, sector }) => (
        <span className="segment-compare__name">
          {row.name}
          <span className="segment-compare__sector">
            {sector}
            {row.own.length > 0 && <span className="segment-compare__mine"> · {mineText(row.own)}</span>}
          </span>
        </span>
      ),
    },
    {
      key: "loss",
      label: "Anos com prejuízo da operação",
      sortBy: "loss",
      headerSub: <LossScale axis={axis} />,
      cell: ({ row }) =>
        row.calculated ? (
          <LossBar loss={row.calculated.loss_percent} axis={axis} own={row.own.length > 0} index={position.get(row.id) ?? 0} />
        ) : (
          "Ainda não lida"
        ),
    },
    {
      key: "grade",
      label: "Nota que vale",
      sortBy: "grade",
      cell: ({ valid }) => (valid ? <GradeOrigin valid={valid} calculated={null} size="row" at="segment" /> : "Ainda não lida"),
    },
    { key: "own", label: "Seus ativos", wideOnly: true, sortBy: "own", cell: ({ row }) => (row.own.length > 0 ? <strong>{row.own.join(", ")}</strong> : "—") },
    {
      key: "companies",
      label: "Empresas na conta",
      wideOnly: true,
      align: "end",
      sortBy: "companies",
      headerInfo: (
        <InfoTip label="O que são as empresas na conta" align="end">
          Quantas empresas do próprio segmento entraram na conta, com as que saíram da bolsa. Com 5 ou menos, os números do setor pesam junto.
        </InfoTip>
      ),
      cell: ({ row }) => row.calculated?.companies ?? "—",
    },
    { key: "essential", label: "Essencial", wideOnly: true, sortBy: "essential", cell: ({ row }) => (row.calculated ? yesNo(row.calculated.essential) : "—") },
    { key: "count", label: "Ações", wideOnly: true, align: "end", sortBy: "count", cell: ({ row }) => row.count },
    {
      key: "action",
      label: "Nota",
      header: <span className="sr-only">Ver e trocar a nota</span>,
      align: "end",
      cell: (compared) => (
        <DetailToggle open={open.has(compared.row.id)} detailId={detailIdOf(compared)} subject={compared.row.name} onToggle={() => toggle(compared.row.id)} action="swap" />
      ),
    },
  ];
}

const mineText = (own: readonly string[]) => `${own.length === 1 ? "seu" : "seus"}: ${own.join(", ")}`;

/** "14 empresas na conta · não é serviço essencial · 11 ações": o que some das colunas na tela estreita. */
function factsText(row: GradeRow): string {
  const count = counted(row.count, ["ação", "ações"]);
  if (!row.calculated) return count;
  const { companies, essential } = row.calculated;
  return `${counted(companies, ["empresa", "empresas"])} na conta · ${essential ? "serviço essencial" : "não é serviço essencial"} · ${count}`;
}

type SegmentDetailShared = { market: number } & Pick<SegmentCompareProps, "index" | "flow" | "onGrade">;
type SegmentDetailProps = { compared: Compared } & SegmentDetailShared;

/** A linha de baixo de cada segmento: a conta e as pílulas dos que estão abertos. */
function detailOf(open: ReadonlySet<string>, shared: SegmentDetailShared): (compared: Compared) => ReactNode {
  return (compared) => (open.has(compared.row.id) ? <SegmentDetail compared={compared} {...shared} /> : null);
}

function SegmentDetail({ compared: { row, sector }, market, index, flow, onGrade }: Readonly<SegmentDetailProps>) {
  const own = gradeAt(index, "segment", row.key);
  const from = aboveSegment(sector, row, index);
  const at = { scope: "segment", key: row.key } as const;
  const calculated = row.calculated !== null;
  return (
    <GradeDetail
      why={
        row.calculated ? (
          <StabilityWhy
            title={whyTitle(row.calculated.grade, from?.scope !== "calculated" || own !== null)}
            steps={segmentSteps(segmentAccount(row.calculated, market))}
            account={segmentAccount(row.calculated, market)}
          />
        ) : null
      }
      facts={factsText(row)}
      reach={reachText(at, row.count, calculated)}
      control={{
        id: pickerIdOf(row.id),
        name: row.name,
        own,
        inherited: from ? { grade: from.grade, text: inheritedText(from, at) } : null,
        back: backText(from, "segment", calculated),
        line: flow.lines[row.id],
        onChange: (grade) => onGrade(row, grade),
      }}
    />
  );
}
