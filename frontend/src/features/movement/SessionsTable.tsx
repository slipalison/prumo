import type { MovementDay } from "../../api/movementTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { TermById } from "../../components/TermText";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { useSort, useStableOrder } from "../../lib/useSort";
import { SESSIONS_SORT } from "./movementSort";
import { changeText, countText, formatTimes, issuedText, pickerDay } from "./movementText";
import { NumberPair } from "./NumberPair";
import { ReadingLabel } from "./ReadingLabel";
import "./movement.css";

const percent = (value: number | null) => (value === null ? "—" : changeText(value));
const keyOf = (day: MovementDay) => day.session;

function withNormal(value: number | null, normal: number | null, text: (value: number) => string) {
  if (value === null) return "—";
  return <NumberPair value={text(value)} detail={normal === null ? undefined : `normal ${text(normal)}`} />;
}

type Pick = Readonly<{ selected: string; onSelect: (session: string) => void }>;

/** O dia, como botão: escolhe o pregão que a seção inteira mostra. */
function SessionButton({ session, selected, onSelect }: Pick & Readonly<{ session: string }>) {
  return (
    <button type="button" className="link-btn sessions-table__day" aria-pressed={session === selected} onClick={() => onSelect(session)}>
      {pickerDay(session)}
    </button>
  );
}

function columnsFor(pick: Pick, money: Money): DataColumn<MovementDay>[] {
  return [
    { key: "session", label: "Pregão", rowHeader: true, sortBy: "session", cell: (day) => <SessionButton session={day.session} {...pick} /> },
    { key: "reading", label: "Leitura", sortBy: "reading", cell: (day) => <ReadingLabel reading={day.reading} /> },
    { key: "change", label: "Fechamento", align: "end", sortBy: "change", cell: (day) => percent(day.change_percent) },
    { key: "average", label: "Média do dia", align: "end", sortBy: "average_change", cell: (day) => percent(day.average_change_percent) },
    { key: "market", label: "Mercado", align: "end", sortBy: "market_change", cell: (day) => percent(day.market_change_percent) },
    { key: "times", label: "Vezes o que costuma", align: "end", sortBy: "times_usual", cell: (day) => (day.times_usual === null ? "—" : formatTimes(day.times_usual)) },
    { key: "trades", label: "Negócios", header: <TermById id="numero-negocios">Negócios</TermById>, align: "end", sortBy: "trades", cell: (day) => withNormal(day.trades, day.normal_trades, countText) },
    { key: "volume", label: "Volume", header: <TermById id="volume">Volume</TermById>, align: "end", sortBy: "volume", cell: (day) => withNormal(day.volume, day.normal_volume, money.compact) },
    { key: "issued", label: "Emitidas", header: <TermById id="titulos-emitidos">Emitidas</TermById>, align: "end", sortBy: "issued_share", cell: (day) => withNormal(day.issued_share_percent, day.normal_issued_share_percent, issuedText) },
  ];
}

/** Os 60 pregões, um por linha: o mesmo dado do gráfico, com os números. */
export function SessionsTable({ days, symbol, ...pick }: Pick & Readonly<{ days: readonly MovementDay[]; symbol: string }>) {
  const money = useMoney();
  const sort = useSort(SESSIONS_SORT, { count: days.length });
  const rows = useStableOrder(days, keyOf, SESSIONS_SORT, sort.state);
  return (
    <DataTable
      caption={`Os ${days.length} pregões de ${symbol}`}
      columns={columnsFor(pick, money)}
      rows={rows}
      rowKey={keyOf}
      sorting={sort}
      className="sessions-table"
      rowClassName={(day) => (day.session === pick.selected ? "is-chosen" : undefined)}
    />
  );
}
