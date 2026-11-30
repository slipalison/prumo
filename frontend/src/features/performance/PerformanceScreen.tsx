import { useState, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import { useNetWorth, usePerformance } from "../../api/performance";
import type { BenchmarkCode, NetWorth, Performance, PerformancePeriod, VersusCdi } from "../../api/performanceTypes";
import { Swatch } from "../../components/chart/Legend";
import { LineChart, type ChartSeries } from "../../components/chart/LineChart";
import { CountUp } from "../../components/CountUp";
import { Delta } from "../../components/Delta";
import { GlassCard } from "../../components/GlassCard";
import { Grid, Page, PageHeader, Panel, StatStrip, type Stat } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { signedPercentTick } from "../../lib/chartScale";
import { cx } from "../../lib/cx";
import { isoDay, spansYears } from "../../lib/dates";
import { formatPercent, formatSignedPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { parseSection, useHash } from "../../lib/route";
import { RISK_SECTION, RiskLink, RiskScreen } from "../risk/RiskScreen";
import { ClassReturnsPanel } from "./ClassReturnsPanel";
import { NetWorthPanel } from "./NetWorthPanel";
import "./performance.css";
import { direction } from "../../lib/story";
import { returnSubtitle, returnTitle } from "./performanceStory";
import { YearByYearPanel } from "./YearByYearPanel";

const PERIODS: Array<{ id: PerformancePeriod; label: string }> = [
  { id: "month", label: "Mês" },
  { id: "ytd", label: "Ano atual" },
  { id: "12m", label: "12 meses" },
  { id: "2y", label: "2 anos" },
  { id: "5y", label: "5 anos" },
  { id: "all", label: "Tudo" },
];

/**
 * Cor, tracejado e peso de cada linha (docs/design.md, "Gráficos e números"):
 * a carteira é a mensagem (dourado, traço grosso), o CDI é a referência da
 * pergunta da tela (a cor dele) e os outros índices são contexto (cinza, cada
 * um com o próprio tracejado e o nome na ponta). A cor nunca é a única pista.
 */
const LINE: Record<"portfolio" | BenchmarkCode, Pick<ChartSeries, "label" | "color" | "dash" | "weight">> = {
  portfolio: { label: "Sua carteira", color: "var(--series-portfolio)", weight: "focus" },
  cdi: { label: "CDI", color: "var(--series-cdi)", dash: "7 5" },
  ipca: { label: "IPCA", color: "var(--series-context)", dash: "2 5", weight: "context" },
  ibov: { label: "Ibovespa", color: "var(--series-context)", dash: "12 5 2 5", weight: "context" },
  ifix: { label: "IFIX", color: "var(--series-context)", dash: "12 4 2 4 2 4", weight: "context" },
  selic: { label: "Selic", color: "var(--series-context)", dash: "4 4", weight: "context" },
};

export function PerformanceScreen() {
  return parseSection(useHash()) === RISK_SECTION ? <RiskScreen /> : <PerformanceOverview />;
}

function PerformanceOverview() {
  const [period, setPeriod] = useState<PerformancePeriod>("12m");
  const worth = useNetWorth(period);
  const perf = usePerformance(period);

  return (
    <Page className="performance">
      <PageHeader
        title="Você está ganhando do CDI?"
        info="Rentabilidade pelo método de cotas: o aporte não conta como ganho, só o que o preço e os proventos fizeram."
        infoLabel="Sobre a tela Desempenho"
        summary={<RiskLink />}
        actions={
          <fieldset className="chips" aria-label="Período">
            {PERIODS.map((p) => (
              <button
                key={p.id}
                type="button"
                className={cx("chip chip--quick", period === p.id && "is-active")}
                aria-pressed={period === p.id}
                onClick={() => setPeriod(p.id)}
              >
                {p.label}
              </button>
            ))}
          </fieldset>
        }
      />

      {(worth.isPending || perf.isPending) && (
        <output className="performance__loading" aria-label="Carregando o desempenho">
          <Skeleton height={96} radius={22} />
          <Skeleton height={260} radius={22} />
        </output>
      )}
      {(worth.isError || perf.isError) && (
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">Não consegui carregar o desempenho</h2>
          <p className="state-card__text">{errorMessage(worth.error ?? perf.error)}</p>
          <MagneticButton
            onClick={() => {
              void worth.refetch();
              void perf.refetch();
            }}
          >
            Tentar de novo
          </MagneticButton>
        </GlassCard>
      )}
      {worth.data && perf.data && <Loaded worth={worth.data} perf={perf.data} period={period} />}
    </Page>
  );
}

function Loaded({ worth, perf, period }: Readonly<{ worth: NetWorth; perf: Performance; period: PerformancePeriod }>) {
  const money = useMoney();
  if (!perf.starts_on) {
    return (
      <GlassCard as="section" className="state-card">
        <h2 className="state-card__title">Ainda não há série</h2>
        <p className="state-card__text">
          A série do desempenho começa no primeiro lançamento da carteira. Cadastre seus ativos na{" "}
          <a href="#/carteira">Carteira</a> ou importe o extrato da B3 em Ajustes: o histórico aparece desde a
          primeira negociação.
        </p>
      </GlassCard>
    );
  }
  const since = perf.summary.since_start;
  const young = !since || since.from === since.to;
  const rebuilding = perf.rebuilding_since ?? worth.rebuilding_since;
  return (
    <>
      {rebuilding && (
        <output className="performance__notice">
          Refazendo a série desde {isoDay(rebuilding, true)} com os lançamentos novos. Os números se acertam em
          instantes.
        </output>
      )}
      {young && (
        <p className="performance__notice" role="note">
          A série começa em {isoDay(perf.starts_on, true)}. A rentabilidade aparece a partir do próximo fechamento:
          todo dia, às 19h, a carteira ganha uma foto.
        </p>
      )}
      <section aria-label="Resumo do desempenho">
        <StatStrip items={statsOf(perf, worth, money)} />
      </section>
      <Grid cols={2}>
        <NetWorthPanel worth={worth} />
        <ReturnCard perf={perf} period={period} />
      </Grid>
      <Grid cols="aside-main" alignStart>
        <ClassReturnsPanel period={period} />
        <YearByYearPanel perf={perf} />
      </Grid>
    </>
  );
}

/**
 * Os seis números do topo: a rentabilidade (12 meses e desde o início, cada uma
 * com a frase do CDI) e o patrimônio de hoje. Com o olho fechado, todo R$ sai
 * pela máscara e o sinal do ganho também, para não dizer o sentido; os
 * percentuais ficam, como na Carteira.
 */
function statsOf(perf: Performance, worth: NetWorth, money: Money): Stat[] {
  const items: Stat[] = [];
  const twelve = versusStat("twelve", "Últimos 12 meses", perf.summary.twelve_months, true);
  if (twelve) items.push(twelve);
  const since = versusStat("since", "Desde o início", perf.summary.since_start, false);
  if (since) items.push(since);
  const last = worth.points.at(-1);
  if (last) {
    items.push(
      { id: "worth", label: "Patrimônio", value: <CountUp value={last.market_value} />, tone: "gold" },
      { id: "invested", label: "Aplicado", value: money.brl(last.invested) },
      {
        id: "gain",
        label: "Ganho",
        value: `${money.hidden ? "" : gainSign(last.gain)}${money.brl(Math.abs(last.gain))}`,
        info: "O ganho é o do preço; os proventos recebidos ficam ao lado e entram na rentabilidade.",
        ...(money.hidden || direction(last.gain) === "flat" ? {} : { tone: direction(last.gain) as "up" | "down" }),
      },
      { id: "income", label: "Proventos", value: money.brl(last.income) },
    );
  }
  return items;
}

/** O sinal do ganho em R$: `+` na alta, `−` na baixa e nada no zero. */
function gainSign(gain: number): string {
  if (gain > 0) return "+";
  if (gain < 0) return "−";
  return "";
}

function versusStat(id: string, label: string, data: VersusCdi | null, twelveMonths: boolean): Stat | null {
  if (!data) return null;
  const started = data.from !== data.to;
  const when = started ? `De ${isoDay(data.from, true)} a ${isoDay(data.to, true)}.` : `Começa em ${isoDay(data.from, true)}.`;
  const short = twelveMonths && started && !data.full_window;
  let detail: ReactNode;
  if (started && data.excess_over_cdi !== null && data.cdi_percent !== null) {
    // A comparação com o CDI é a resposta da tela: ela leva a direção e o tom.
    // O número de cima fica sem cor (o sinal já está escrito), para "rendeu
    // +13,95%" em verde não brigar com "abaixo do CDI".
    detail = (
      <>
        <Delta
          value={data.excess_over_cdi}
          format={(v) => formatPercent(v, 2)}
          reference="do CDI"
          equal="igual ao CDI"
          note={data.percent_of_cdi === null ? undefined : `(${formatPercent(data.percent_of_cdi, 0)} do CDI)`}
        />
        {short && <span className="stat__note">a série ainda não tem 12 meses</span>}
      </>
    );
  } else {
    detail = started ? "O CDI do período ainda não foi publicado." : "Ainda não há dois fechamentos para comparar.";
  }
  return {
    id,
    label,
    value: started ? formatSignedPercent(data.return_percent, 2) : "—",
    detail,
    info:
      started && data.cdi_percent !== null
        ? `${when} O CDI rendeu ${formatSignedPercent(data.cdi_percent, 2)} no período.`
        : when,
  };
}

/**
 * Rentabilidade contra os índices. O título é a resposta da tela ("A carteira
 * rendeu 96% do CDI em 12 meses"), a carteira é a linha da mensagem, o CDI a
 * referência e os outros índices contexto; o nome e o valor de cada linha
 * ficam na ponta dela. Embaixo, a escolha de quais índices aparecem (no painel
 * estreito, onde os rótulos da ponta saem, ela também traz os valores).
 */
function ReturnCard({ perf, period }: Readonly<{ perf: Performance; period: PerformancePeriod }>) {
  const [hidden, setHidden] = useState<ReadonlySet<BenchmarkCode>>(new Set());
  const toggle = (code: BenchmarkCode) =>
    setHidden((current) => {
      const next = new Set(current);
      if (next.has(code)) next.delete(code);
      else next.add(code);
      return next;
    });
  const shown = perf.benchmarks.filter((b) => !hidden.has(b.code));
  const series: ChartSeries[] = [
    ...shown.map((b) => ({
      key: b.code,
      ...LINE[b.code],
      label: b.label,
      values: perf.points.map((p) => p.benchmarks[b.code] ?? null),
    })),
    { key: "portfolio", ...LINE.portfolio, values: perf.points.map((p) => p.portfolio) },
  ];
  const withYear = spansYears(perf.window?.from, perf.window?.to);
  const title = returnTitle(perf, period);
  const values = [
    `carteira ${perf.return_percent === null ? "sem dado" : formatSignedPercent(perf.return_percent, 2)}`,
    ...perf.benchmarks.map(
      (b) => `${b.label} ${b.return_percent === null ? "sem dado" : formatSignedPercent(b.return_percent, 2)}`,
    ),
  ].join(", ");
  const notes = indexNotes(perf);
  return (
    <Panel
      title={title}
      subtitle={returnSubtitle(perf)}
      info={notes ?? "Cada linha é a rentabilidade acumulada no período, a partir de zero no primeiro fechamento."}
      infoLabel="De quando é cada índice"
      className="return-card"
    >
      {perf.points.length > 1 ? (
        <LineChart
          dates={perf.points.map((p) => p.date)}
          series={series}
          format={(v) => formatSignedPercent(v, 2)}
          formatTick={signedPercentTick}
          zeroLine
          endLabels
          label={`${title}. Rentabilidade acumulada de ${isoDay(perf.window?.from ?? "", withYear)} a ${isoDay(
            perf.window?.to ?? "",
            withYear,
          )}: ${values}.`}
        />
      ) : (
        <p className="field__hint">A linha aparece com dois fechamentos no período.</p>
      )}
      <div className="return-legend">
        <span className="return-legend__label" aria-hidden="true">
          Índices no gráfico
        </span>
        <ul className="legend" aria-label="Linhas do gráfico">
          <li className="legend__item return-legend__portfolio">
            <Swatch color={LINE.portfolio.color} />
            <span>{LINE.portfolio.label}</span>
            <strong>{perf.return_percent === null ? "—" : formatSignedPercent(perf.return_percent, 2)}</strong>
          </li>
          {perf.benchmarks.map((b) => {
            const on = !hidden.has(b.code);
            return (
              <li key={b.code}>
                <button
                  type="button"
                  className={cx("legend__item legend__toggle", !on && "is-off")}
                  aria-pressed={on}
                  onClick={() => toggle(b.code)}
                >
                  <Swatch color={LINE[b.code].color} dash={LINE[b.code].dash} />
                  <span>{b.label}</span>
                  {b.return_percent === null ? (
                    <span className="return-legend__missing">sem dado</span>
                  ) : (
                    <strong className="return-legend__value">{formatSignedPercent(b.return_percent, 2)}</strong>
                  )}
                </button>
              </li>
            );
          })}
        </ul>
      </div>
    </Panel>
  );
}

/** De quando é cada índice: o IPCA sai uma vez por mês, o CDI no dia seguinte. */
function indexNotes(perf: Performance): ReactNode {
  const notes = perf.benchmarks
    .filter((b) => b.as_of && perf.window && b.as_of < perf.window.to)
    .map((b) => `${b.label} até ${isoDay(b.as_of ?? "", true)}`);
  const missing = perf.benchmarks.filter((b) => b.return_percent === null).map((b) => b.label);
  if (notes.length === 0 && missing.length === 0) return null;
  return (
    <>
      {notes.length > 0 && `Índices publicados: ${notes.join(" · ")}. `}
      {missing.length > 0 && `Ainda sem dado no período: ${missing.join(", ")}.`}
    </>
  );
}
