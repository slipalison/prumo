import type { ReactNode } from "react";
import type { MovementRow, PeriodDays } from "../../api/movementTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { TermById } from "../../components/TermText";
import { cx } from "../../lib/cx";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import type { SortControl } from "../../lib/useSort";
import { WideTable } from "../market/WideTable";
import { movementHref } from "./movementLinks";
import { changeText, countText, formatTimes, ISSUED_GAP_SHORT, issuedText, KIND_TAG, shortDay, signedPointsText, timesText, timesWord, tradesText } from "./movementText";
import { NumberPair } from "./NumberPair";
import type { PeriodChoice } from "./pageStory";
import { ReadingLabel } from "./ReadingLabel";
import "../market/market.css";
import "./movements.css";

const MISSING = "—";
const percent = (value: number | null | undefined) => (value === null || value === undefined ? MISSING : changeText(value));

/** O que só a linha do celular diz, porque lá não há cabeçalho: "8.412 negócios". */
function InLine({ children }: Readonly<{ children: ReactNode }>) {
  return <span className="movements-table__unit">{children}</span>;
}

function Paper({ row, session }: Readonly<{ row: MovementRow; session: string }>) {
  const about = [row.name, KIND_TAG[row.kind], row.in_portfolio ? "na carteira" : null].filter(Boolean).join(" · ");
  return (
    <span className="market-asset market-asset--icon">
      <AssetIcon symbol={row.symbol} name={row.name ?? row.symbol} assetClass={row.group === "funds" ? "br_reits" : "br_stocks"} size="sm" />
      <a className="market-asset__symbol movements-table__link" href={movementHref(row.symbol, session)}>
        {row.symbol}
      </a>
      <span className="market-asset__name">{about}</span>
    </span>
  );
}

/** `brief`: no celular, embaixo da variação, só "5,6 vezes" à vista; o resto da frase é o nome da ordem, logo acima da lista. */
function Times({ value, brief = false }: Readonly<{ value: number | null | undefined; brief?: boolean }>) {
  if (value === null || value === undefined) return MISSING;
  return (
    <>
      {formatTimes(value)}
      <InLine>
        {" "}
        {timesWord(value)}
        <span className={brief ? "sr-only" : undefined}> o que costuma</span>
      </InLine>
    </>
  );
}

function Trades({ row }: Readonly<{ row: MovementRow }>) {
  if (row.trades === null) return MISSING;
  return (
    <>
      <NumberPair value={countText(row.trades)} detail={row.normal_trades === null ? undefined : `normal ${countText(row.normal_trades)}`} />
      <InLine>{tradesText(row.trades)}</InLine>
    </>
  );
}

function Volume({ row, money }: Readonly<{ row: MovementRow; money: Money }>) {
  if (row.volume === null) return MISSING;
  const reais = money.compact(row.volume);
  if (row.volume_ratio === null) return <NumberPair value={reais} />;
  return <NumberPair value={timesText(row.volume_ratio)} detail={reais} />;
}

function Issued({ row }: Readonly<{ row: MovementRow }>) {
  if (row.issued_share_percent === null) return row.issued_gap === null ? MISSING : <span className="movements-table__gap">{ISSUED_GAP_SHORT[row.issued_gap]}</span>;
  return <NumberPair value={issuedText(row.issued_share_percent)} detail={row.normal_issued_share_percent === null ? undefined : `normal ${issuedText(row.normal_issued_share_percent)}`} />;
}

type Column = DataColumn<MovementRow>;

const paperColumn = (session: string): Column => ({ key: "symbol", label: "Ativo", rowHeader: true, sortBy: "symbol", cell: (row) => <Paper row={row} session={session} /> });

const readingColumn = (label: string): Column => ({ key: "reading", label, sortBy: "reading", cell: (row) => <ReadingLabel reading={row.reading} /> });

const TIMES_HEAD = <TermById id="o-que-costuma">Vezes o que costuma</TermById>;
const VOLUME_HEAD = <TermById id="volume">Volume</TermById>;

function dayColumns(session: string, money: Money): Column[] {
  return [
    paperColumn(session),
    readingColumn("Leitura"),
    { key: "change", label: "No dia", align: "end", sortBy: "change", cell: (row) => <b>{percent(row.change_percent)}</b> },
    {
      key: "average",
      label: "Média do dia",
      header: <TermById id="preco-medio-dia">Média do dia</TermById>,
      align: "end",
      wideOnly: true,
      sortBy: "average_change",
      cell: (row) => percent(row.average_change_percent),
    },
    { key: "times", label: "Vezes o que costuma", header: TIMES_HEAD, align: "end", wideOnly: true, sortBy: "times_usual", cell: (row) => <Times value={row.times_usual} brief /> },
    { key: "trades", label: "Negócios", header: <TermById id="numero-negocios">Negócios</TermById>, align: "end", sortBy: "trades", cell: (row) => <Trades row={row} /> },
    { key: "volume", label: "Volume", header: VOLUME_HEAD, align: "end", sortBy: "volume_ratio", cell: (row) => <Volume row={row} money={money} /> },
    {
      key: "issued",
      label: "Dos emitidos",
      header: <TermById id="titulos-emitidos">Dos emitidos</TermById>,
      align: "end",
      wideOnly: true,
      sortBy: "issued_share",
      cell: (row) => <Issued row={row} />,
    },
  ];
}

function periodColumns(session: string, days: PeriodDays, today: string): Column[] {
  const of = (row: MovementRow) => row.periods[days];
  return [
    paperColumn(session),
    { key: "change", label: "Variação", align: "end", sortBy: "change", cell: (row) => <b>{percent(of(row)?.change_percent)}</b> },
    {
      key: "beyond",
      label: "Além do mercado",
      headerSub: "em pontos",
      align: "end",
      wideOnly: true,
      sortBy: "beyond_market",
      cell: (row) => {
        const beyond = of(row)?.beyond_market_percent;
        return beyond === null || beyond === undefined ? MISSING : signedPointsText(beyond);
      },
    },
    { key: "times", label: "Vezes o que costuma", header: TIMES_HEAD, align: "end", sortBy: "times_usual", cell: (row) => <Times value={of(row)?.times_usual} /> },
    {
      key: "volume",
      label: "Volume",
      header: VOLUME_HEAD,
      headerSub: "média por pregão",
      align: "end",
      sortBy: "volume_ratio",
      cell: (row) => {
        const ratio = of(row)?.volume_ratio;
        return ratio === null || ratio === undefined ? MISSING : timesText(ratio);
      },
    },
    { ...readingColumn(`Leitura em ${shortDay(session, today)}`), wideOnly: true },
  ];
}

type MovementsTableProps = {
  rows: readonly MovementRow[];
  session: string;
  today: string;
  period: PeriodChoice;
  caption: string;
  sort: SortControl<MovementRow>;
  busy: boolean;
};

const keyOf = (row: MovementRow) => row.symbol;

/**
 * Os papéis do pregão que a lista mostra agora, já na ordem dela inteira. No
 * celular, duas linhas por papel, e a linha inteira é o caminho para ele.
 */
export function MovementsTable({ rows, session, today, period, caption, sort, busy }: Readonly<MovementsTableProps>) {
  const money = useMoney();
  return (
    <WideTable>
      <DataTable
        caption={caption}
        columns={period === "day" ? dayColumns(session, money) : periodColumns(session, period, today)}
        rows={rows}
        rowKey={keyOf}
        sorting={sort}
        sortBar={false}
        busy={busy}
        className={cx("market-table movements-table", period !== "day" && "movements-table--period")}
      />
    </WideTable>
  );
}
