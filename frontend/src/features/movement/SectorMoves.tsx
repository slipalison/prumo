import { Fragment } from "react";
import type { MovementGroup, MovementSector } from "../../api/movementTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { SortBar } from "../../components/SortBar";
import { TermById } from "../../components/TermText";
import { TipText } from "../../components/TipText";
import { cx } from "../../lib/cx";
import { useSort, useStableOrder, type SortControl } from "../../lib/useSort";
import { diverging, type Diverging } from "./movementDrawing";
import { SECTOR_SORT } from "./movementSort";
import { changeText, countText, GROUP_LABEL, timesText, TIP } from "./movementText";
import { inGroup, MIDDLE_VOLUME, NO_SECTOR_VOLUME, sectorParts, type GroupFilter } from "./pageStory";
import "./movement.css";
import "./movements.css";

type Pick = (sector: string, group: MovementGroup) => void;
type Known = MovementSector & { change_percent: number };

const isKnown = (sector: MovementSector): sector is Known => sector.change_percent !== null;
const keyOf = (sector: MovementSector) => `${sector.group}|${sector.name}`;

/** O nome do setor, que filtra a lista; no celular, as outras medidas embaixo dele, na largura toda da linha. */
function SectorName({ sector, onPick }: Readonly<{ sector: MovementSector; onPick: Pick }>) {
  const parts = sectorParts(sector);
  return (
    <span className="sector-moves__name">
      <button type="button" className="link-btn sector-moves__pick" onClick={() => onPick(sector.name, sector.group)}>
        {sector.name}
        <span className="sr-only"> (ver os papéis)</span>
      </button>
      <span className="sector-moves__line">
        {parts.map((part, index) => (
          <Fragment key={part}>
            <span className="sector-moves__part">
              {part}
              {index < parts.length - 1 && " ·"}
            </span>{" "}
          </Fragment>
        ))}
      </span>
    </span>
  );
}

function Moved({ change, scale }: Readonly<{ change: number; scale: Diverging }>) {
  const { left, width } = scale.bar(change);
  return (
    <span className="sector-moves__moved">
      <span className="sector-moves__track" aria-hidden="true">
        <span className={cx("source-bars__bar chart-grow-x", change < 0 && "chart-grow-x--end")} style={{ left: `${left}%`, width: `${width}%` }} />
        <span className="source-bars__zero" style={{ left: `${scale.zero}%` }} />
      </span>
      <span className="sector-moves__number">{changeText(change)}</span>
    </span>
  );
}

function columnsFor(scale: Diverging, onPick: Pick): DataColumn<MovementSector>[] {
  return [
    { key: "name", label: "Setor", rowHeader: true, sortBy: "name", cell: (sector) => <SectorName sector={sector} onPick={onPick} /> },
    { key: "change", label: "Andou", align: "end", sortBy: "moved", cell: (sector) => <Moved change={sector.change_percent ?? 0} scale={scale} /> },
    {
      key: "volume",
      label: "Volume",
      header: <TermById id={MIDDLE_VOLUME.id}>Volume</TermById>,
      align: "end",
      wideOnly: true,
      sortBy: "volume_ratio",
      cell: (sector) => (sector.volume_ratio === null ? "—" : timesText(sector.volume_ratio)),
    },
    { key: "strong_up", label: "Altas fortes com volume", align: "end", wideOnly: true, sortBy: "strong_up", cell: (sector) => countText(sector.strong_up) },
    { key: "strong_down", label: "Quedas fortes com volume", align: "end", wideOnly: true, sortBy: "strong_down", cell: (sector) => countText(sector.strong_down) },
    { key: "unusual", label: "Fora do comum", align: "end", wideOnly: true, sortBy: "unusual", cell: (sector) => countText(sector.unusual) },
  ];
}

type GroupTableProps = Readonly<{ group: MovementGroup; sectors: readonly MovementSector[]; scale: Diverging; sort: SortControl<MovementSector>; onPick: Pick; busy: boolean }>;

function GroupTable({ group, sectors, scale, sort, onPick, busy }: GroupTableProps) {
  const known = sectors.filter((sector) => sector.group === group && isKnown(sector));
  const small = sectors.filter((sector) => sector.group === group && !isKnown(sector));
  const rows = useStableOrder(known, keyOf, SECTOR_SORT, sort.state);
  if (known.length === 0 && small.length === 0) return null;
  return (
    <div className="sector-moves__group">
      <h3 className="eyebrow">{GROUP_LABEL[group]}</h3>
      <DataTable
        caption={group === "funds" ? "FIIs por tipo" : "Ações por setor da B3"}
        columns={columnsFor(scale, onPick)}
        rows={rows}
        rowKey={keyOf}
        sorting={sort}
        sortBar={false}
        busy={busy}
        className="sector-moves__table"
        empty="Nenhum setor com papéis bastantes para comparar."
      />
      {known.some((sector) => sector.volume_ratio === null) && <p className="sector-moves__small sector-moves__small--volume">{NO_SECTOR_VOLUME}</p>}
      {small.length > 0 && (
        <p className="sector-moves__small">
          Outros setores, com menos de 5 papéis com leitura, ficam sem número:{" "}
          {small.map((sector) => (
            <button key={sector.name} type="button" className="link-btn sector-moves__pick" onClick={() => onPick(sector.name, group)}>
              {sector.name}
            </button>
          ))}
        </p>
      )}
    </div>
  );
}

type SectorMovesProps = { sectors: readonly MovementSector[]; filter: GroupFilter; onPick: Pick; busy: boolean };

/** Que setores andaram, em dois grupos com a mesma ordem e a mesma escala. Tocar num nome filtra a lista. */
export function SectorMoves({ sectors, filter, onPick, busy }: Readonly<SectorMovesProps>) {
  const shown = sectors.filter((sector) => inGroup(filter, sector.group));
  const sort = useSort(SECTOR_SORT, { count: shown.filter(isKnown).length });
  const scale = diverging(shown.map((sector) => sector.change_percent));
  return (
    <div className="sector-moves">
      <SortBar sort={sort} />
      {(["stocks", "funds"] as const).map((group) => (
        <GroupTable key={group} group={group} sectors={shown} scale={scale} sort={sort} onPick={onPick} busy={busy} />
      ))}
      <p className="sector-moves__foot">
        <TipText text="Toque num setor para ver os papéis dele. Alta e queda forte com volume" label={TIP.strong.label}>
          {TIP.strong.text}
        </TipText>
      </p>
    </div>
  );
}
