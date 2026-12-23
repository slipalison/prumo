import type { ReactNode } from "react";
import type { MovementDay, MovementPeriod } from "../../api/movementTypes";
import { InfoTip } from "../../components/InfoTip";
import { beyondShown, periodWord } from "./movementStory";
import { changeText, hasReading, isUnusual, PERIOD_DAYS, PERIOD_GAP_TEXT, signedPointsNumber, timesText } from "./movementText";
import "./movement.css";

/** O que cada coluna mostra: o dia, 5 e 20 pregões. */
type Column = Pick<MovementPeriod, "change_percent" | "beyond_market_percent" | "volume_ratio" | "unusual" | "gap"> & { id: string; label: string };

function columnsOf(day: MovementDay): Column[] {
  const today: Column = {
    id: "day",
    label: "No dia",
    change_percent: day.change_percent,
    beyond_market_percent: beyondShown(day),
    volume_ratio: day.volume_ratio,
    unusual: hasReading(day.reading) ? isUnusual(day.reading) : null,
    gap: null,
  };
  const periods = PERIOD_DAYS.map((days): Column => {
    const period = day.periods[days];
    const empty = { change_percent: null, beyond_market_percent: null, volume_ratio: null, unusual: null, gap: "short_history" as const };
    return { id: days, label: `${days} pregões`, ...(period ?? empty) };
  });
  return [today, ...periods];
}

const ROWS: ReadonlyArray<{ id: string; label: string; value: (column: Column) => string | null }> = [
  { id: "change", label: "Variação", value: (c) => (c.change_percent === null ? null : changeText(c.change_percent)) },
  // A unidade fica no nome da linha: junto do número, "p.p." quebrava no celular.
  { id: "beyond", label: "Além do mercado, em p.p.", value: (c) => (c.beyond_market_percent === null ? null : signedPointsNumber(c.beyond_market_percent)) },
  { id: "volume", label: "Volume", value: (c) => (c.volume_ratio === null ? null : timesText(c.volume_ratio)) },
  { id: "word", label: "Para ele", value: (c) => (c.unusual === null ? null : periodWord(c.unusual)) },
];

/** O traço do período sem número; o motivo, uma vez por coluna, na primeira linha. */
function Missing({ column, first }: Readonly<{ column: Column; first: boolean }>): ReactNode {
  return (
    <span className="movement-periods__missing">
      —
      {first && column.gap && (
        <InfoTip label={`Por que ${column.label} está sem número`} align="end">
          {PERIOD_GAP_TEXT[column.gap]}
        </InfoTip>
      )}
    </span>
  );
}

/** O dia, 5 e 20 pregões lado a lado; cada linha tem a sua unidade, por isso não se ordena. */
export function MovementPeriods({ day, label }: Readonly<{ day: MovementDay; label: string }>) {
  const columns = columnsOf(day);
  return (
    <table className="movement-periods" aria-label={label}>
      <thead>
        <tr>
          <td />
          {columns.map((column) => (
            <th key={column.id} scope="col">
              {column.label}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {ROWS.map((row, index) => (
          <tr key={row.id} data-row={row.id}>
            <th scope="row">{row.label}</th>
            {columns.map((column) => (
              <td key={column.id} data-unusual={(row.id === "word" && column.unusual) || undefined}>
                {row.value(column) ?? <Missing column={column} first={index === 0} />}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}
