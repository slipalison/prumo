import { motion } from "motion/react";
import { useId, useState, type SubmitEvent, type PointerEvent } from "react";
import { errorMessage } from "../../api/client";
import { useIncomeProjection } from "../../api/projection";
import type {
  IncomeProjection,
  PathSource,
  ProjectedAsset,
  ProjectedGroup,
  ProjectedMonth,
  ProjectionDriver,
  ProjectionGroup,
  ProjectionPremises,
  ProjectionQuery,
} from "../../api/projectionTypes";
import { ChartTooltip, type ChartTooltipRow } from "../../components/chart/ChartTooltip";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { niceScale } from "../../lib/chartScale";
import { cx } from "../../lib/cx";
import { isoDay, isoMonthLabel } from "../../lib/dates";
import { formatPercent, parseDecimal } from "../../lib/format";
import type { Money } from "../../lib/money";
import { chartGrow } from "../../lib/motion";
import { formatPoints } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { sortRows, type SortField, type SortSpec } from "../../lib/sort";
import { useSort } from "../../lib/useSort";
import { useEntrance } from "../../lib/useEntrance";
import { peakMonth, projectionReading, projectionSubtitle, projectionTitle } from "./incomeStory";
import { TermText } from "../../components/TermText";
import { INCOME_TERMS } from "./incomeTerms";
import { useBarPointer } from "./useBarPointer";
import "../objectives/projection.css";
import "./incomeProjection.css";

const GROUP_LABEL: Record<ProjectionGroup, string> = {
  paper_reits: "FII de papel",
  brick_reits: "FII de tijolo",
  other_reits: "FII híbrido ou de fundos",
  br_stocks: "Ações",
  foreign: "Exterior",
  us_treasuries: "Treasury americano",
};

const DRIVER_LABEL: Record<ProjectionDriver, string> = {
  cdi: "acompanha o CDI esperado",
  ipca: "reajuste pelo IPCA esperado",
  flat: "a média, sem crescimento",
};

type Overrides = Omit<ProjectionQuery, "months">;

type Horizon = "12" | "24";

const HORIZONS: ReadonlyArray<{ id: Horizon; label: string }> = [
  { id: "12", label: "12 meses" },
  { id: "24", label: "24 meses" },
];

/** O "como ler" da projeção: o que mede e como se lê a faixa (docs/design.md, "Como ler"). */
const PROJECTION_MEASURES =
  "Quanto a carteira de hoje pagaria por mês nos próximos 12 ou 24 meses se cada tipo de ativo seguir a premissa dele: o CDI esperado, o IPCA esperado ou a média do que pagou.";
const PROJECTION_SCALE =
  "O cenário base usa as premissas do Focus; o pessimista e o otimista tiram e somam a amplitude por ano. É cenário, não promessa: não conta compras, vendas nem cortes que ainda não aconteceram.";

/**
 * A renda dos próximos 12 ou 24 meses em três cenários, por tipo de ativo: o
 * FII de papel acompanha o CDI esperado (Selic do Focus), o de tijolo o
 * reajuste pelo IPCA do Focus e o resto fica na média do que pagou. É o
 * conteúdo da página Renda › Projeção, em três blocos com título, todos
 * abertos:
 *
 * 1. o cenário: o título é o cenário base, o subtítulo traz os outros dois, as
 *    barras mostram o mês a mês (o mês mais alto escrito), embaixo vêm a conta
 *    por tipo e o "como ler" (o seu número ao lado da estimativa de hoje);
 * 2. por ativo: a conta de cada um;
 * 3. premissas: as que a conta usou, com a data do Focus, e o formulário que
 *    refaz a conta com as da pessoa (sem gravar nada).
 */
export function IncomeProjectionPanel() {
  const money = useMoney();
  const [months, setMonths] = useState<12 | 24>(12);
  const [overrides, setOverrides] = useState<Overrides>({});
  const projection = useIncomeProjection({ months, ...overrides });
  const data = projection.data;
  const ready = data !== undefined && data.assets.length > 0;
  const subtitle = data ? projectionSubtitle(data, money) : undefined;

  return (
    <>
      <Panel
        title={data ? projectionTitle(data, money) : "Renda projetada"}
        subtitle={subtitle === undefined ? undefined : <TermText text={subtitle} marks={INCOME_TERMS} />}
        className="income-projection"
        infoLabel="Como a renda é projetada"
        info="Parte da estimativa da carteira de hoje (Renda › Proventos: o que cada cota pagou em 12 meses, líquido do IR retido, vezes as cotas de hoje) e leva para a frente mês a mês, no mesmo calendário dos últimos 12 meses. FII de papel: a renda × o CDI esperado ÷ o CDI médio dos 12 meses que passaram. FII de tijolo: a renda × o IPCA esperado acumulado (o reajuste dos aluguéis). Ações e o resto: a média do que pagou (até 5 anos), sem crescimento. O pessimista e o otimista tiram e somam a amplitude por ano. É um cenário com premissas, não uma promessa; os pagamentos já anunciados estão em Próximos pagamentos."
        actions={
          <Segmented
            label="Horizonte da projeção"
            options={HORIZONS}
            value={String(months) as Horizon}
            onChange={(value) => setMonths(Number(value) as 12 | 24)}
          />
        }
      >
        {projection.isPending && <Skeleton height={160} radius={16} />}
        {projection.isError && (
          <div className="income-projection__error" role="alert">
            <p className="field__hint">Não consegui carregar a projeção agora. {errorMessage(projection.error)}</p>
            <MagneticButton variant="ghost" magnetic={false} onClick={() => void projection.refetch()}>
              Tentar de novo
            </MagneticButton>
          </div>
        )}
        {data && !ready && (
          <p className="field__hint">
            Nenhum ativo com estimativa de renda ainda: não há o que projetar. A projeção aparece quando os ativos que pagam proventos, cadastrados em{" "}
            <a className="link-btn" href="#/carteira">
              Carteira
            </a>
            , tiverem histórico de proventos.
          </p>
        )}
        {data && ready && <Scenario data={data} money={money} />}
      </Panel>

      {data && ready && (
        <Panel
          title="Por ativo"
          subtitle={`A conta de cada um dos ${data.assets.length} ativos nos três cenários, com o ponto de partida por mês`}
          className="income-projection-assets"
        >
          <AssetTable data={data} money={money} />
        </Panel>
      )}

      {data && ready && (
        <Panel title="Premissas" subtitle="O que a conta usou e, embaixo, outras taxas para refazê-la" className="income-projection-premises">
          <PremisesLine premises={data.premises} months={data.months} />
          <PremisesForm premises={data.premises} overrides={overrides} onOverrides={setOverrides} />
        </Panel>
      )}
    </>
  );
}

/** O cenário: as barras, a conta por tipo, quem ficou de fora e o "como ler". */
function Scenario({ data, money }: Readonly<{ data: IncomeProjection; money: Money }>) {
  return (
    <div className="income-projection__body">
      {/* Trocar o horizonte (12 ↔ 24 meses) desenha as barras de novo, do zero. */}
      <ProjectedBars key={data.months.length} months={data.months} conclusion={projectionTitle(data, money)} />
      <div className="income-projection__account">
        <Reconciliation data={data} money={money} />
        <GroupTable data={data} money={money} />
      </div>
      {data.missing.length > 0 && <p className="field__hint">Sem estimativa, fora da conta: {data.missing.join(", ")}.</p>}
      <HowToRead measures={PROJECTION_MEASURES} scale={PROJECTION_SCALE} yours={projectionReading(data, money)} />
    </div>
  );
}

/** O traço da faixa e o valor do mês mais alto chegam quando as barras terminam de crescer. */
const LATE = { animationDelay: "var(--chart-dur-grow)" };

/** O balão do mês: o base (com o desenho da barra), a faixa do pessimista ao otimista e cada tipo. */
function projectedRows(month: ProjectedMonth, money: Money): ChartTooltipRow[] {
  return [
    { key: "base", label: "Base", value: money.brl(month.base), color: "var(--series-context)", active: true },
    { key: "range", label: "Faixa", value: `${money.brl(month.low)} a ${money.brl(month.high)}`, color: "var(--text-muted)" },
    ...(Object.entries(month.by_group) as Array<[ProjectionGroup, number]>).map(([group, value]) => ({
      key: group,
      label: GROUP_LABEL[group],
      value: money.brl(value),
    })),
  ];
}

const H = 150;
const W = 640;

/**
 * As barras do cenário base, mês a mês, com o traço do pessimista ao otimista.
 * Cinza (cenário não é a carteira de hoje); o mês mais alto leva o valor
 * escrito, e o eixo marca números redondos.
 */
function ProjectedBars({ months, conclusion }: Readonly<{ months: ProjectedMonth[]; conclusion: string }>) {
  const money = useMoney();
  const enter = useEntrance();
  const count = months.length;
  const { active: hover, setActive: setHover, plotProps } = useBarPointer(count);
  const scale = niceScale(
    months.map((m) => m.high),
    { includeZero: true, count: 3 },
  );
  const max = scale.max || 1;
  const slot = W / Math.max(count, 1);
  const barW = Math.min(slot * 0.6, 40);
  const y = (v: number) => H - (Math.max(v, 0) / max) * H;
  const onMove = (event: PointerEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || count === 0) return;
    const index = Math.floor(((event.clientX - rect.left) / rect.width) * count);
    setHover(Math.min(Math.max(index, 0), count - 1));
  };
  const hovered = hover === null ? undefined : months[hover];
  const left = hover === null ? 0 : ((hover + 0.5) / count) * 100;
  const first = months[0];
  const last = months[count - 1];
  const peakIndex = peakMonth(months);
  const peak = peakIndex === null ? undefined : months[peakIndex];
  const peakLeft = peakIndex === null ? 0 : ((peakIndex + 0.5) / count) * 100;
  let peakSide = "";
  if (peakLeft < 12) peakSide = " is-start";
  else if (peakLeft > 88) peakSide = " is-end";
  const summary =
    first && last
      ? `${conclusion}. Renda projetada no cenário base, de ${isoMonthLabel(first.month)} a ${isoMonthLabel(last.month)}: de ${money.brl(first.base)} a ${money.brl(last.base)} por mês.`
      : "Renda projetada: sem meses.";

  return (
    <figure className="proj-bars">
      <div className="proj-bars__grid">
        <div className="proj-bars__axis" aria-hidden="true">
          {scale.ticks.map((tick) => (
            <span key={tick} style={{ top: `${(y(tick) / H) * 100}%` }}>
              {tick === 0 ? "0" : money.axis(tick)}
            </span>
          ))}
        </div>
        <div
          className="proj-bars__plot"
          onPointerMove={onMove}
          onPointerDown={onMove}
          data-testid="projection-bars"
        >
          <svg // NOSONAR: gráfico em SVG; role="img" com aria-label é o que o nomeia, não há tag nativa equivalente
            viewBox={`0 0 ${W} ${H}`}
            preserveAspectRatio="none"
            role="img"
            aria-label={summary}
            className="chart-marks"
            {...plotProps}
          >
            {scale.ticks
              .filter((tick) => tick > 0)
              .map((tick) => (
                <line key={tick} className="proj-bars__gridline" x1={0} x2={W} y1={y(tick)} y2={y(tick)} />
              ))}
            {months.map((m, i) => {
              const x = i * slot + (slot - barW) / 2;
              const mid = i * slot + slot / 2;
              return (
                <g key={m.month} className={cx("chart-mark", hover === i && "is-active")}>
                  <motion.rect
                    className="proj-bars__bar"
                    x={x}
                    width={barW}
                    rx={2}
                    initial={enter({ height: 0, y: H })}
                    animate={{ height: Math.max(H - y(m.base), 0), y: y(m.base) }}
                    transition={chartGrow(i)}
                  />
                  <line className="proj-bars__range chart-fade" style={LATE} x1={mid} x2={mid} y1={y(m.high)} y2={y(m.low)} />
                </g>
              );
            })}
          </svg>
          {peak && (
            <span
              className={`proj-bars__peak chart-fade${peakSide}`}
              style={{ left: `${peakLeft}%`, top: `${(y(peak.high) / H) * 100}%`, ...LATE }}
              aria-hidden="true"
            >
              {money.compact(peak.base)} em {isoMonthLabel(peak.month)}
            </span>
          )}
          {hovered && hover !== null && (
            <ChartTooltip title={isoMonthLabel(hovered.month)} rows={projectedRows(hovered, money)} left={left} flip={left > 55} />
          )}
        </div>
        {first && last && (
          <div className="proj-bars__dates" aria-hidden="true">
            <span>{isoMonthLabel(first.month)}</span>
            <span>{isoMonthLabel(last.month)}</span>
          </div>
        )}
      </div>
      <figcaption className="proj-chart__legend">
        <span className="proj-chart__key proj-bars__key--bar">Cenário base</span>
        <span className="proj-chart__key proj-bars__key--range">Pessimista a otimista</span>
      </figcaption>
      <div className="sr-only">
        <table>
          <caption>Renda projetada por mês</caption>
          <thead>
            <tr>
              <th scope="col">Mês</th>
              <th scope="col">Pessimista</th>
              <th scope="col">Base</th>
              <th scope="col">Otimista</th>
            </tr>
          </thead>
          <tbody>
            {months.map((m) => (
              <tr key={m.month}>
                <th scope="row">{isoMonthLabel(m.month)}</th>
                <td>{money.brl(m.low)}</td>
                <td>{money.brl(m.base)}</td>
                <td>{money.brl(m.high)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </figure>
  );
}

type Scenarios = { totals: { low: number; base: number; high: number } };

function scenarioColumns<T extends Scenarios>(money: Money): DataColumn<T>[] {
  return [
    { key: "low", label: "Pessimista", align: "end", sortBy: "low", cell: (row) => money.brl(row.totals.low) },
    { key: "base", label: "Base", align: "end", sortBy: "base", cell: (row) => <strong>{money.brl(row.totals.base)}</strong> },
    { key: "high", label: "Otimista", align: "end", sortBy: "high", cell: (row) => money.brl(row.totals.high) },
  ];
}

const START_LABEL = "Ponto de partida, por mês";

/** Os três cenários, como campos de ordem (os mesmos nas duas tabelas). */
function scenarioFields<T extends Scenarios>(): SortField<T>[] {
  return [
    { key: "low", label: "Pessimista", kind: "number", value: (row) => row.totals.low },
    { key: "base", label: "Base", kind: "number", value: (row) => row.totals.base },
    { key: "high", label: "Otimista", kind: "number", value: (row) => row.totals.high },
  ];
}

/** Por tipo: o padrão é o que mais rende no cenário base primeiro. */
const GROUPS_SORT: SortSpec<ProjectedGroup> = {
  id: "renda.projecao.tipos",
  defaultIs: { by: "base", dir: "desc" },
  fields: [
    { key: "group", label: "Tipo", kind: "text", value: (g) => GROUP_LABEL[g.group] },
    { key: "driver", label: "Como anda", kind: "text", value: (g) => DRIVER_LABEL[g.driver] },
    { key: "start", label: START_LABEL, kind: "number", value: (g) => g.monthly_start },
    ...scenarioFields<ProjectedGroup>(),
  ],
};

/** Por ativo: o padrão é o que mais rende no cenário base primeiro. */
const ASSETS_SORT: SortSpec<ProjectedAsset> = {
  id: "renda.projecao.ativos",
  defaultIs: { by: "base", dir: "desc" },
  fields: [
    { key: "name", label: "Ativo", kind: "text", value: (a) => a.symbol ?? a.display_name },
    { key: "group", label: "Tipo", kind: "text", value: (a) => GROUP_LABEL[a.group] },
    { key: "start", label: START_LABEL, kind: "number", value: (a) => a.monthly_start },
    ...scenarioFields<ProjectedAsset>(),
  ],
};

/** De onde sai a partida de um ativo: os 12 meses da estimativa ou a média do habitual. */
function basisText(asset: Pick<ProjectedAsset, "basis" | "usual_years">): string {
  return asset.basis === "usual" ? `média de ${asset.usual_years ?? 2} anos` : "12 meses";
}

/** De onde veio a taxa que move a partida: informada pela pessoa, do Focus ou medida. */
function sourceWord(source: PathSource): string {
  if (source === "informed") return "informado";
  if (source === "focus") return "do Focus";
  return "medido";
}

/** O que move a partida depois: o CDI ou o IPCA (do Focus, ou o que a pessoa informou). */
function driverSource(driver: ProjectionDriver, premises: ProjectionPremises): string | null {
  if (driver === "cdi") return `anda com o CDI ${sourceWord(premises.cdi.source)}`;
  if (driver === "ipca") return `anda com o IPCA ${sourceWord(premises.ipca.source)}`;
  return null;
}

/** De onde sai a partida de um tipo: junta a base de cada ativo dele ("média de até 5 anos (3), 12 meses (1)"). */
function groupBasisText(group: ProjectedGroup, assets: ProjectedAsset[]): string {
  const mine = assets.filter((a) => a.group === group.group);
  const usual = mine.filter((a) => a.basis === "usual");
  const trailing = mine.length - usual.length;
  const years = Math.max(...usual.map((a) => a.usual_years ?? 2), 0);
  const average = `média de ${usual.length > 1 ? "até " : ""}${years} anos`;
  if (usual.length === 0) return "12 meses";
  if (trailing === 0) return average;
  return `${average} (${usual.length}), 12 meses (${trailing})`;
}

function StartCell({ value, hint, money }: Readonly<{ value: number; hint: string; money: Money }>) {
  return (
    <span className="income-projection__start">
      {money.brl(value)}
      <span className="income-projection__origin">{hint}</span>
    </span>
  );
}

/** As colunas da tabela por tipo: a partida diz de onde sai e o que a move. */
function groupColumns(data: IncomeProjection, money: Money): DataColumn<ProjectedGroup>[] {
  return [
    { key: "group", label: "Tipo", rowHeader: true, sortBy: "group", cell: (g) => GROUP_LABEL[g.group] },
    { key: "driver", label: "Como anda", sortBy: "driver", cell: (g) => DRIVER_LABEL[g.driver] },
    {
      key: "start",
      label: START_LABEL,
      align: "end",
      sortBy: "start",
      cell: (g) => (
        <StartCell
          value={g.monthly_start}
          money={money}
          hint={[groupBasisText(g, data.assets), driverSource(g.driver, data.premises)].filter(Boolean).join("; ")}
        />
      ),
    },
    ...scenarioColumns<ProjectedGroup>(money),
  ];
}

function GroupTable({ data, money }: Readonly<{ data: IncomeProjection; money: Money }>) {
  const sort = useSort(GROUPS_SORT, { count: data.groups.length });
  return (
    <DataTable
      caption="Renda projetada por tipo"
      columns={groupColumns(data, money)}
      rows={sortRows(data.groups, GROUPS_SORT, sort.state)}
      rowKey={(g) => g.group}
      sorting={sort}
    />
  );
}

/** As colunas da tabela por ativo: a partida diz a base (com os 12 meses, se ela é a média) e o que a move. */
function assetColumns(data: IncomeProjection, money: Money): DataColumn<ProjectedAsset>[] {
  return [
    { key: "asset", label: "Ativo", rowHeader: true, sortBy: "name", cell: (a) => a.symbol ?? a.display_name },
    { key: "group", label: "Tipo", sortBy: "group", cell: (a) => GROUP_LABEL[a.group] },
    {
      key: "start",
      label: START_LABEL,
      align: "end",
      sortBy: "start",
      cell: (a) => (
        <StartCell
          value={a.monthly_start}
          money={money}
          hint={[
            a.basis === "usual" ? `${basisText(a)} (12 meses: ${money.brl(a.estimate_monthly)})` : basisText(a),
            driverSource(a.driver, data.premises),
          ]
            .filter(Boolean)
            .join("; ")}
        />
      ),
    },
    ...scenarioColumns<ProjectedAsset>(money),
  ];
}

function AssetTable({ data, money }: Readonly<{ data: IncomeProjection; money: Money }>) {
  const sort = useSort(ASSETS_SORT, { count: data.assets.length });
  return (
    <DataTable
      caption="Renda projetada por ativo"
      columns={assetColumns(data, money)}
      rows={sortRows(data.assets, ASSETS_SORT, sort.state)}
      rowKey={(a) => a.asset_id}
      sorting={sort}
    />
  );
}

/** Onde a média do habitual entra: nas ações, no exterior ou nos dois. */
function usualWhere(assets: ProjectedAsset[]): string {
  const groups = new Set(assets.filter((a) => a.basis === "usual").map((a) => a.group));
  if (groups.has("br_stocks") && groups.has("foreign")) return "nas ações e no exterior";
  return groups.has("foreign") ? "no exterior" : "nas ações";
}

/**
 * A conta que liga a estimativa da Renda (logo acima, 12 meses) à partida da
 * projeção: as duas diferem quando ações e exterior partem da média do
 * habitual, ou quando um ativo sem tipo de renda fica de fora. Tudo calculado
 * pelo servidor e escrito pelo `useMoney`.
 */
function Reconciliation({ data, money }: Readonly<{ data: IncomeProjection; money: Money }>) {
  const r = data.reconciliation;
  const estimate = money.brl(data.estimate_monthly);
  if (Math.abs(r.start_monthly - data.estimate_monthly) < 0.005) {
    return (
      <p className="income-projection__reconcile">
        A projeção parte da estimativa de hoje: {estimate} por mês (12 meses).
      </p>
    );
  }
  const parts: string[] = [];
  if (Math.abs(r.usual_difference) >= 0.005) {
    const spans = new Set(data.assets.filter((a) => a.basis === "usual").map((a) => a.usual_years));
    const years = `média de ${spans.size > 1 ? "até " : ""}${r.usual_years ?? 2} anos`;
    parts.push(
      r.usual_difference < 0
        ? `${usualWhere(data.assets)} usa a ${years}, sem o que veio acima do habitual (${money.brl(-r.usual_difference)} por mês a menos)`
        : `${usualWhere(data.assets)} usa a ${years}, acima dos 12 meses, que vieram abaixo do habitual (${money.brl(r.usual_difference)} por mês a mais)`,
    );
  }
  if (Math.abs(r.unprojected_monthly) >= 0.005) {
    parts.push(`deixa de fora ${money.brl(r.unprojected_monthly)} por mês de ativos sem tipo de renda na projeção`);
  }
  return (
    <p className="income-projection__reconcile">
      A estimativa de hoje é {estimate} por mês (12 meses). A projeção parte de {money.brl(r.start_monthly)}
      {parts.length > 0 ? `: ${parts.join("; e ")}.` : "."}
    </p>
  );
}

const pct = (value: number | null) => (value === null ? "—" : formatPercent(value, 2));

/** As premissas que a conta usou, em frases curtas, com a data do Focus. */
function PremisesLine({ premises, months }: Readonly<{ premises: ProjectionPremises; months: ProjectedMonth[] }>) {
  const { cdi, ipca, focus } = premises;
  const last = months.at(-1)?.month;
  const end = last ? isoMonthLabel(last) : "";
  const cdiText = {
    focus: `CDI de ${pct(cdi.now_percent)} hoje a ${pct(cdi.end_percent)} em ${end} (meta Selic do Focus menos 0,10 ponto)`,
    informed: `CDI informado por você: ${pct(cdi.end_percent)} ao ano`,
    measured: `CDI de hoje, parado: ${pct(cdi.now_percent)} (sem Focus no banco)`,
    fallback: `CDI de hoje, parado: ${pct(cdi.now_percent)}`,
    missing: "Sem CDI no banco: a renda de papel fica parada",
  }[cdi.source];
  const ipcaText = {
    focus: `IPCA esperado de ${pct(ipca.annual_percent)} ao ano (Focus)`,
    informed: `IPCA informado por você: ${pct(ipca.annual_percent)} ao ano`,
    measured: `IPCA dos últimos 12 meses: ${pct(ipca.annual_percent)} ao ano (sem Focus no banco)`,
    fallback: `IPCA na meta de inflação: ${pct(ipca.annual_percent)} ao ano (sem Focus nem IPCA no banco)`,
    missing: `IPCA de ${pct(ipca.annual_percent)} ao ano`,
  }[ipca.source];
  return (
    <ul className="income-projection__premises" aria-label="Premissas da projeção">
      <li><TermText text={`${cdiText}.`} marks={[{ word: "CDI", id: "cdi" }, { word: "Focus", id: "focus" }]} /></li>
      {cdi.trailing_percent !== null && <li>Base do FII de papel: o CDI médio dos 12 meses que passaram, {pct(cdi.trailing_percent)}.</li>}
      <li><TermText text={`${ipcaText}.`} marks={[{ word: "IPCA", id: "ipca" }]} /></li>
      <li>
        Cenários: {formatPoints(premises.scenario_spread_percent)} ao ano para cada lado
        {premises.spread_source === "informed" ? " (seu)" : " (padrão)"}.
      </li>
      <li>{focus ? `Focus do Banco Central, pesquisa de ${isoDay(focus.survey_date, true)}.` : "Ainda sem Focus no banco: a busca é diária."}</li>
    </ul>
  );
}

type Fields = { cdi: string; ipca: string; spread: string };

const LIMITS = { cdi: [0, 50], ipca: [-10, 50], spread: [0, 20] } as const;

function parseField(key: keyof Fields, text: string): { value: number | undefined; error: string | null } {
  if (text.trim() === "") return { value: undefined, error: null };
  const value = parseDecimal(text);
  const [min, max] = LIMITS[key];
  if (value === null || value < min || value > max) return { value: undefined, error: `Use um número de ${min} a ${max}.` };
  return { value, error: null };
}

const toField = (value: number | undefined) => (value === undefined ? "" : String(value).replace(".", ","));

/** Trocar o CDI, o IPCA ou a amplitude da conta, sem gravar nada. */
function PremisesForm({
  premises,
  overrides,
  onOverrides,
}: Readonly<{ premises: ProjectionPremises; overrides: Overrides; onOverrides: (next: Overrides) => void }>) {
  const ids = { title: useId(), cdi: useId(), ipca: useId(), spread: useId() };
  const [fields, setFields] = useState<Fields>({
    cdi: toField(overrides.cdi),
    ipca: toField(overrides.ipca),
    spread: toField(overrides.spread),
  });
  const checks = {
    cdi: parseField("cdi", fields.cdi),
    ipca: parseField("ipca", fields.ipca),
    spread: parseField("spread", fields.spread),
  };
  const valid = !checks.cdi.error && !checks.ipca.error && !checks.spread.error;
  const changed = Object.keys(overrides).length > 0;

  const apply = (event: SubmitEvent) => {
    event.preventDefault();
    if (!valid) return;
    const next: Overrides = {};
    if (checks.cdi.value !== undefined) next.cdi = checks.cdi.value;
    if (checks.ipca.value !== undefined) next.ipca = checks.ipca.value;
    if (checks.spread.value !== undefined) next.spread = checks.spread.value;
    onOverrides(next);
  };

  const reset = () => {
    setFields({ cdi: "", ipca: "", spread: "" });
    onOverrides({});
  };

  const field = (key: keyof Fields, label: string, placeholder: string) => (
    <div className="field">
      <label htmlFor={ids[key]} className="field__label">
        {label}
      </label>
      <input
        id={ids[key]}
        className="text-input"
        inputMode="decimal"
        placeholder={placeholder}
        value={fields[key]}
        aria-invalid={checks[key].error ? true : undefined}
        onChange={(event) => setFields((current) => ({ ...current, [key]: event.target.value }))}
      />
      {checks[key].error && (
        <span className="rule-row__error" role="alert">
          {checks[key].error}
        </span>
      )}
    </div>
  );

  return (
    <form className="income-projection__form" onSubmit={apply} noValidate aria-labelledby={ids.title}>
      <h3 id={ids.title} className="section-title">
        Trocar premissas{changed && <span className="income-tag"> trocadas</span>}
      </h3>
      <p className="field__hint">Em branco, vale o Focus (ou o padrão). Uma taxa só para o período inteiro, em % ao ano. Nada é gravado.</p>
      <div className="objective-form__grid">
        {field("cdi", "CDI (% ao ano)", premises.cdi.end_percent === null ? "sem CDI" : `agora: ${pct(premises.cdi.end_percent)}`)}
        {field("ipca", "IPCA (% ao ano)", `agora: ${pct(premises.ipca.annual_percent)}`)}
        {field("spread", "Amplitude (pontos ao ano)", "padrão: 2")}
      </div>
      <div className="income-projection__actions">
        <MagneticButton type="submit" magnetic={false} disabled={!valid}>
          Refazer a conta
        </MagneticButton>
        {changed && (
          <MagneticButton type="button" variant="ghost" magnetic={false} onClick={reset}>
            Voltar ao Focus
          </MagneticButton>
        )}
      </div>
    </form>
  );
}
