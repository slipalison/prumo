import { useState, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import { useRisk } from "../../api/risk";
import type { AssetRisk, Risk, RiskMetrics, RiskWindow } from "../../api/riskTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { GlassCard } from "../../components/GlassCard";
import { Grid, Page, PageHeader, Panel, StatStrip, type Stat } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { ASSET_CLASSES, CLASS_META, classColor } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatSignedPercent } from "../../lib/format";
import { useViewChoice } from "../../lib/viewChoice";
import { BubbleChart, type Bubble, type BubbleKey } from "./BubbleChart";
import { CorrelationMatrix, CorrelationScale } from "./CorrelationMatrix";
import { clusterOrder } from "./correlationOrder";
import { DiversificationRow } from "./DiversificationPanels";
import { DrawdownPanel } from "./DrawdownPanel";
import { RollingVolatilityPanel } from "./RollingVolatilityPanel";
import {
  describeCoefficient,
  drawdownDates,
  drawdownShort,
  formatCoefficient,
  formatVolatility,
  windowLabel,
  WINDOWS,
} from "./riskFormat";
import {
  byRiskShare,
  byWeight,
  pairsTitle,
  riskAnswer,
  riskReturnTitle,
  sharesTitle,
  strongestPairs,
  topShares,
} from "./riskStory";
import "../performance/performance.css";
import "./risk.css";

/** A subrota do Desempenho: `#/desempenho/risco`. */
export const RISK_SECTION = "risco";

/** Quantos ativos entram nas maiores partes do risco (e levam o nome na visão "Destaques"). */
const HIGHLIGHTS = 5;
/** Quantos pares que mais andam juntos o painel ao lado do gráfico lista (e a matriz contorna). */
const PAIRS = 8;

/**
 * As visões do risco × retorno (docs/design.md, "Mais de uma visão do mesmo
 * dado"): todos os ativos com o nome e a cor da classe (a principal: a pessoa
 * quer ver cada ativo), ou só os destaques, em cinza, para a leitura limpa.
 */
type ChartView = "todos" | "destaques";
const CHART_VIEWS: ReadonlyArray<{ id: ChartView; label: string }> = [
  { id: "todos", label: "Todos" },
  { id: "destaques", label: "Destaques" },
];

/** A ordem da matriz: os que andam juntos lado a lado (a principal) ou a do peso. */
type MatrixOrder = "grupos" | "peso";
const MATRIX_ORDERS: ReadonlyArray<{ id: MatrixOrder; label: string }> = [
  { id: "grupos", label: "Por grupo" },
  { id: "peso", label: "Por peso" },
];

/** A ordem da tabela por ativo: pela parte do risco (a pergunta da tela) ou pelo peso (como na Carteira). */
type TableOrder = "risco" | "peso";
const TABLE_ORDERS: ReadonlyArray<{ id: TableOrder; label: string }> = [
  { id: "risco", label: "Parte do risco" },
  { id: "peso", label: "Peso" },
];

/**
 * O link do Desempenho para esta tela, nas ações do cabeçalho (é navegação:
 * não ocupa o lugar da resposta da tela). A seta é desenho.
 */
export function RiskLink() {
  return (
    <a className="chip chip--quick risk-link" href={`#/desempenho/${RISK_SECTION}`}>
      Risco <span aria-hidden="true">→</span>
    </a>
  );
}

/**
 * Risco da carteira: quanto a carteira e cada ativo oscilaram, a maior queda,
 * quanto os ativos andam juntos e o risco × retorno. É retrato da janela
 * escolhida, nunca previsão nem recomendação. Método em `docs/risco.md`.
 */
export function RiskScreen() {
  const [selected, setSelected] = useState<RiskWindow>("12m");
  const risk = useRisk(selected);
  const answer = risk.data ? riskAnswer(risk.data) : null;

  return (
    <Page className="risk">
      <PageHeader
        eyebrow="Desempenho"
        title="Sua carteira oscila mais que o Ibovespa?"
        summary={answer ?? undefined}
        info={
          <>
            Quanto a carteira e cada ativo oscilaram na janela, a maior queda, quanto os ativos andam juntos e de onde vem
            a oscilação da carteira de hoje. É retrato do passado, com os retornos diários em reais e os proventos dentro:
            não é previsão nem recomendação.
          </>
        }
        infoLabel="Sobre a tela Risco"
        actions={
          <>
            <a className="chip chip--quick risk-link" href="#/desempenho">
              <span aria-hidden="true">←</span> Rentabilidade
            </a>
            <fieldset className="chips" aria-label="Janela">
              {WINDOWS.map((w) => (
                <button
                  key={w.id}
                  type="button"
                  className={cx("chip chip--quick", selected === w.id && "is-active")}
                  aria-pressed={selected === w.id}
                  onClick={() => setSelected(w.id)}
                >
                  {w.label}
                </button>
              ))}
            </fieldset>
          </>
        }
      />

      {risk.isPending && (
        <output className="risk__loading" aria-label="Carregando o risco">
          <Skeleton height={96} radius={22} />
          <Skeleton height={300} radius={22} />
        </output>
      )}
      {risk.isError && (
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">Não consegui carregar o risco</h2>
          <p className="state-card__text">{errorMessage(risk.error)}</p>
          <MagneticButton onClick={() => void risk.refetch()}>Tentar de novo</MagneticButton>
        </GlassCard>
      )}
      {risk.data && <Loaded risk={risk.data} />}
    </Page>
  );
}

function Loaded({ risk }: Readonly<{ risk: Risk }>) {
  const priced = risk.assets.filter((a) => a.status === "ok");
  if (risk.assets.length === 0 && !risk.portfolio) {
    return (
      <GlassCard as="section" className="state-card">
        <h2 className="state-card__title">Ainda não há o que medir</h2>
        <p className="state-card__text">
          O risco sai da série da carteira e do histórico de preço de cada ativo. Cadastre seus ativos na{" "}
          <a href="#/carteira">Carteira</a> ou importe o extrato da B3 em Ajustes.
        </p>
      </GlassCard>
    );
  }
  const top = topShares(risk.assets, HIGHLIGHTS);
  const pairs = strongestPairs(risk.correlation.asset_ids, risk.correlation.values, PAIRS);
  return (
    <>
      {risk.rebuilding_since && (
        <output className="risk__notice">
          Refazendo a série desde {isoDay(risk.rebuilding_since, true)}. Os números se acertam em instantes.
        </output>
      )}
      {risk.from && risk.to && (
        <p className="risk__window">
          {windowLabel(risk.window)}: do fechamento de {isoDay(risk.from, true)} ao último fechamento guardado,{" "}
          {isoDay(risk.to, true)} ({risk.trading_days} pregões; o de hoje entra depois do fechamento).
        </p>
      )}
      <section aria-label="Resumo do risco">
        <StatStrip items={summary(risk)} />
      </section>
      {/* Do resumo ao detalhe: a queda e a oscilação no tempo (as duas linhas da janela, lado a lado). */}
      <Grid cols={2}>
        <DrawdownPanel risk={risk} />
        <RollingVolatilityPanel risk={risk} />
      </Grid>
      {/* O gráfico divide a linha com os destaques, que repartem a altura dele;
          embaixo, a diversificação (média por janela e os pares opostos) e, na
          largura inteira e abertas, a matriz e a tabela por ativo. */}
      <Grid cols="main-aside">
        <RiskReturnPanel risk={risk} priced={priced} named={new Set(top.map((a) => a.asset_id))} />
        <div className="risk__aside">
          <PairsPanel risk={risk} pairs={pairs} />
          <SharesPanel risk={risk} top={top} />
        </div>
      </Grid>
      <DiversificationRow selected={risk.window} />
      <CorrelationPanel risk={risk} pairs={pairs} />
      <AssetsPanel risk={risk} />
    </>
  );
}

/** "a série começa em 10/02/2026" quando a série não cobre a janela inteira. */
function shortNote(metrics: RiskMetrics | null): ReactNode {
  if (!metrics || metrics.full_window) return null;
  return <span className="stat__note">a série começa em {isoDay(metrics.from, true)}</span>;
}

/** A queda máxima da carteira; sem queda só quando há retorno medido. */
function drawdownValue(p: RiskMetrics | null): string {
  if (p?.drawdown) return formatSignedPercent(p.drawdown.depth_percent, 2);
  return p?.return_percent != null ? "Sem queda" : "—";
}

/** As datas da queda da carteira; sem ela, a queda do Ibovespa, se houver. */
function drawdownDetail(p: RiskMetrics | null, b: RiskMetrics | null): string | undefined {
  if (p?.drawdown) return drawdownDates(p.drawdown);
  return b?.drawdown ? `Ibovespa ${formatSignedPercent(b.drawdown.depth_percent, 2)}` : undefined;
}

function summary(risk: Risk): Stat[] {
  const p = risk.portfolio;
  const b = risk.benchmark;
  const ibovVol = b?.volatility_percent ?? null;
  const ibovRet = b?.return_percent ?? null;
  const short = p?.volatility_percent === null;
  const items: Stat[] = [
    {
      id: "volatility",
      label: "Volatilidade da carteira",
      value: p?.volatility_percent != null ? formatVolatility(p.volatility_percent) : "—",
      detail: (
        <>
          {ibovVol !== null ? `Ibovespa ${formatVolatility(ibovVol)}` : "Ibovespa sem dado na janela"}
          {short && <span className="stat__note">histórico curto: {p.returns} pregões</span>}
          {shortNote(p)}
        </>
      ),
      info: "Quanto a cota da carteira sobe e desce de um pregão para o outro, levado para o ano (desvio-padrão dos retornos diários × √252). Diz o tamanho da oscilação, não o sentido.",
    },
    {
      id: "drawdown",
      label: "Queda máxima",
      value: drawdownValue(p),
      detail: drawdownDetail(p, b),
      info: "A maior queda da cota de um pico até o fundo seguinte, dentro da janela, e quando ela voltou ao pico.",
      ...(p?.drawdown ? { tone: "down" as const } : {}),
    },
    {
      id: "return",
      label: `Retorno em ${windowLabel(risk.window)}`,
      value: p?.return_percent != null ? formatSignedPercent(p.return_percent, 2) : "—",
      detail: ibovRet !== null ? `Ibovespa ${formatSignedPercent(ibovRet, 2)}` : undefined,
      info: "Pelo método de cotas, com os proventos recebidos: o aporte não conta como ganho.",
    },
    {
      id: "model",
      label: "Com os pesos de hoje",
      value: risk.model ? formatVolatility(risk.model.volatility_percent) : "—",
      detail: risk.model
        ? `${formatPercent(risk.model.covered_weight_percent, 1)} da carteira na conta`
        : `precisa de ${risk.limits.min_common} pregões em comum na janela inteira`,
      info: "Quanto a carteira de hoje teria oscilado na janela se os pesos fossem os de hoje o tempo todo. Renda fixa por valor e ativo sem histórico na janela inteira entram como se não oscilassem.",
    },
  ];
  return items;
}

/**
 * Risco × retorno. O título compara a oscilação da carteira com a do
 * Ibovespa. Duas visões, no seletor do painel: **Todos** (a principal) dá a
 * cada ativo o nome e a cor da classe dele, e o Ibovespa vira contexto
 * (cinza), porque o assunto passa a ser os ativos; **Destaques** deixa os
 * ativos em cinza, com o nome só nos cinco com a maior parte do risco (os
 * mesmos do painel ao lado), e o Ibovespa na cor dele. A carteira é sempre o
 * losango dourado.
 */
function RiskReturnPanel({
  risk,
  priced,
  named,
}: Readonly<{ risk: Risk; priced: AssetRisk[]; named: ReadonlySet<string> }>) {
  const [view, setView] = useViewChoice<ChartView>("risco.risco-retorno", ["todos", "destaques"], "todos");
  const all = view === "todos";
  const plotted = priced.filter((a) => a.metrics?.volatility_percent != null && a.metrics.return_percent != null);
  const bubbles: Bubble[] = plotted.map((a) => ({
    key: a.asset_id,
    label: a.label,
    x: a.metrics?.volatility_percent ?? 0,
    y: a.metrics?.return_percent ?? 0,
    weight: a.weight_percent,
    kind: "asset" as const,
    ...(all ? { color: classColor(a.asset_class) } : { named: named.has(a.asset_id) }),
  }));
  const assetCount = bubbles.length;
  const p = risk.portfolio;
  if (p?.volatility_percent != null && p.return_percent != null) {
    bubbles.push({ key: "portfolio", label: "Sua carteira", x: p.volatility_percent, y: p.return_percent, kind: "portfolio" });
  }
  const b = risk.benchmark;
  if (b?.volatility_percent != null && b.return_percent != null) {
    bubbles.push({
      key: "benchmark",
      label: b.label,
      x: b.volatility_percent,
      y: b.return_percent,
      kind: "benchmark",
      // Com os ativos coloridos, o Ibovespa é contexto: cinza, com o nome.
      ...(all ? { color: "var(--series-context)" } : {}),
    });
  }
  const present = new Set(plotted.map((a) => a.asset_class));
  const colorKey: BubbleKey[] = ASSET_CLASSES.filter((c) => present.has(c)).map((c) => ({
    key: c,
    label: CLASS_META[c].label,
    color: classColor(c),
  }));
  const title = riskReturnTitle(risk);
  const label = `${title}. Risco × retorno em ${windowLabel(risk.window)}: ${bubbles
    .map((x) => `${x.label}, volatilidade ${formatVolatility(x.x)}, retorno ${formatSignedPercent(x.y, 2)}`)
    .join("; ")}.`;
  const measure = `Volatilidade ao ano × retorno em ${windowLabel(risk.window)}; cada círculo é um ativo, e a área é o peso`;
  return (
    <Panel
      title={title}
      subtitle={all ? `${measure}; a cor é a classe` : `${measure}; com nome, os ${HIGHLIGHTS} com a maior parte do risco`}
      info="Cada círculo é um ativo: mais à direita, mais ele oscilou; mais acima, mais rendeu na janela (com proventos, em reais); a área é o peso na carteira. A carteira (losango) e o Ibovespa (quadrado) ficam de referência. Em Todos, cada ativo leva o nome (com um fio quando não cabe ao lado) e a cor da classe; em Destaques, só os cinco com a maior parte do risco levam o nome. Os números de todos estão na tabela por ativo."
      infoLabel="Como ler o risco × retorno"
      actions={assetCount > 0 ? <Segmented label="Ativos no gráfico" options={CHART_VIEWS} value={view} onChange={setView} /> : undefined}
    >
      {assetCount === 0 ? (
        <p className="field__hint">
          O gráfico aparece com um ativo que tenha pelo menos {risk.limits.min_returns} pregões de preço na janela.
        </p>
      ) : (
        <>
          <p className="bubble-chart__axis-name" aria-hidden="true">
            ↑ Retorno em {windowLabel(risk.window)}
          </p>
          <BubbleChart bubbles={bubbles} label={label} allNames={all} colorKey={all ? colorKey : undefined} />
        </>
      )}
    </Panel>
  );
}

type Pair = { a: string; b: string; value: number };

/** Os pares que mais andam juntos, em texto (na matriz, com contorno). */
function PairsPanel({ risk, pairs }: Readonly<{ risk: Risk; pairs: Pair[] }>) {
  const byId = new Map(risk.assets.map((a) => [a.asset_id, a.label]));
  const [first] = pairs;
  const title = pairsTitle(
    first ? { a: byId.get(first.a) ?? "?", b: byId.get(first.b) ?? "?", value: first.value } : null,
  );
  return (
    <Panel
      compact
      title={title}
      info="Os maiores valores da matriz de correlação, fora a diagonal: os ativos que mais subiram e caíram nos mesmos pregões da janela."
      infoLabel="De onde saem os pares"
    >
      {pairs.length === 0 ? (
        <p className="field__hint">
          Aparecem com dois ativos que tenham pelo menos {risk.limits.min_common} pregões em comum na janela.
        </p>
      ) : (
        <ol className="risk-list">
          {pairs.map((pair) => (
            <li key={`${pair.a}-${pair.b}`} className="risk-list__item">
              <span className="risk-list__name">
                {byId.get(pair.a)} e {byId.get(pair.b)}
              </span>
              <strong className="risk-list__value">{formatCoefficient(pair.value)}</strong>
              <span className="risk-list__note">{describeCoefficient(pair.value)}</span>
            </li>
          ))}
        </ol>
      )}
    </Panel>
  );
}

/**
 * As maiores partes do risco da carteira de hoje, em barras duplas: a parte
 * do risco (a mensagem, dourada) sobre o peso (cinza), na mesma escala; quem
 * tem a barra de cima maior que a de baixo pesa mais no risco do que na
 * carteira. A lista inteira está na tabela por ativo.
 */
function SharesPanel({ risk, top }: Readonly<{ risk: Risk; top: AssetRisk[] }>) {
  const largest = Math.max(...top.flatMap((a) => [a.risk_share_percent ?? 0, a.weight_percent]), 0);
  const width = (value: number) => `${largest > 0 ? Math.min(Math.max(value / largest, 0), 1) * 100 : 0}%`;
  return (
    <Panel
      compact
      title={sharesTitle(top)}
      info="De onde vem a oscilação da carteira de hoje: peso × o quanto o ativo anda com a carteira, dividido pela oscilação dela. As partes de todos somam 100%; a lista inteira está na tabela por ativo."
      infoLabel="Como se calcula a parte do risco"
    >
      {top.length === 0 ? (
        <p className="field__hint">
          Aparecem com ativos que tenham histórico na janela inteira (pelo menos {risk.limits.min_common} pregões).
        </p>
      ) : (
        <ol className="risk-shares">
          {top.map((asset) => {
            const share = asset.risk_share_percent ?? 0;
            return (
              <li key={asset.asset_id} className="risk-shares__item">
                <span className="risk-shares__name">{asset.label}</span>
                <span className="risk-shares__bars" aria-hidden="true">
                  <span className="risk-shares__bar risk-shares__bar--risk" style={{ width: width(share) }} />
                  <span className="risk-shares__bar risk-shares__bar--weight" style={{ width: width(asset.weight_percent) }} />
                </span>
                <span className="risk-shares__values">
                  <strong>{formatPercent(share, 1)} do risco</strong>
                  <span>{formatPercent(asset.weight_percent, 1)} do peso</span>
                </span>
              </li>
            );
          })}
        </ol>
      )}
    </Panel>
  );
}

/**
 * A matriz de correlação, aberta: a mensagem curta está no painel dos pares, e
 * aqui fica a consulta inteira. A ordem principal agrupa quem anda junto
 * (`clusterOrder`), para os grupos virarem blocos perto da diagonal; a outra é
 * a do peso, a mesma da Carteira.
 */
function CorrelationPanel({ risk, pairs }: Readonly<{ risk: Risk; pairs: Pair[] }>) {
  const [order, setOrder] = useViewChoice<MatrixOrder>("risco.correlacao", ["grupos", "peso"], "grupos");
  const byId = new Map(risk.assets.map((a) => [a.asset_id, a.label]));
  const all = risk.correlation.asset_ids;
  const sequence = order === "grupos" ? clusterOrder(risk.correlation.values) : all.map((_, i) => i);
  const ids = sequence.map((i) => all[i] ?? "");
  const values = sequence.map((i) => sequence.map((j) => risk.correlation.values[i]?.[j] ?? null));
  const labels = ids.map((id) => byId.get(id) ?? "?");
  const left = risk.assets.filter((a) => a.status === "ok" && !a.in_correlation).map((a) => a.label);
  const outside = left.length > 0 && (
    <p className="field__hint">
      Fora da matriz, com menos de {risk.limits.min_common} pregões na janela: {left.join(", ")}.
    </p>
  );
  if (all.length < 2) {
    return (
      <Panel compact title="Correlação entre os ativos">
        <p className="field__hint">
          A correlação precisa de dois ativos com pelo menos {risk.limits.min_common} pregões em comum na janela.
        </p>
        {outside}
      </Panel>
    );
  }
  return (
    <Panel
      compact
      className="corr-card"
      title="Correlação entre os ativos"
      subtitle={
        order === "grupos"
          ? `${ids.length} ativos; quem anda junto fica lado a lado, e os grupos viram blocos perto da diagonal`
          : `${ids.length} ativos, do maior peso para o menor`
      }
      info={
        <>
          Correlação dos retornos diários (com proventos, em reais; o ativo dos EUA já convertido), só nos pregões em que os
          dois têm preço, com pelo menos {risk.limits.min_common} em comum. Perto de 1: sobem e caem juntos; perto de 0: sem
          relação; perto de −1: um sobe quando o outro cai. Por grupo, a ordem junta os ativos mais parecidos (agrupamento
          pela média da distância 1 − correlação).
        </>
      }
      infoLabel="Como ler a correlação"
      actions={<Segmented label="Ordem da matriz" options={MATRIX_ORDERS} value={order} onChange={setOrder} />}
    >
      <CorrelationScale />
      <CorrelationMatrix
        labels={labels}
        ids={ids}
        values={values}
        pairs={pairs}
        caption={`Correlação dos retornos diários entre os ativos, em ${windowLabel(risk.window)}`}
      />
      {outside}
    </Panel>
  );
}

type Row =
  | { kind: "reference"; key: string; label: string; metrics: RiskMetrics | null }
  | { kind: "asset"; key: string; asset: AssetRisk };

/** Por que o ativo não tem número (ou tem só parte deles). */
function statusNote(asset: AssetRisk, risk: Risk): string | null {
  switch (asset.status) {
    case "no_series":
      return "Sem preço de mercado: na carteira de hoje, conta como se não oscilasse.";
    case "pays_along_the_way":
      return "Paga juros ou renda no caminho: o preço do Tesouro cai a cada pagamento e pareceria perda, então fica fora.";
    case "short":
      return `Histórico curto: ${asset.metrics?.returns ?? 0} pregões na janela (o mínimo é ${risk.limits.min_returns}).`;
    case "ok":
      return asset.metrics && !asset.metrics.full_window
        ? `Histórico desde ${isoDay(asset.metrics.from, true)}: fica fora da conta da carteira de hoje.`
        : null;
  }
}

function volatilityText(metrics: RiskMetrics | null): string {
  return metrics?.volatility_percent != null ? formatPercent(metrics.volatility_percent, 1) : "—";
}

function DrawdownCell({ metrics }: Readonly<{ metrics: RiskMetrics | null }>) {
  if (metrics?.return_percent == null) return <>—</>;
  if (!metrics.drawdown) return <>Sem queda</>;
  return (
    <span className="risk-dd" title={`Do pico ao fundo: ${drawdownDates(metrics.drawdown)}`}>
      <span>{formatSignedPercent(metrics.drawdown.depth_percent, 2)}</span>
      <span className="risk-dd__dates">{drawdownShort(metrics.drawdown)}</span>
    </span>
  );
}

const metricsOf = (row: Row) => (row.kind === "asset" ? row.asset.metrics : row.metrics);

/** A classe da linha: a carteira e o Ibovespa de referência, o ativo sem número esmaecido. */
function rowClass(row: Row): string | undefined {
  if (row.kind === "reference") return "risk-row--reference";
  return row.asset.status === "ok" ? undefined : "risk-row--muted";
}

/** As colunas da tabela por ativo; `risk` traz os limites e o modelo da carteira de hoje. */
function assetColumns(risk: Risk): DataColumn<Row>[] {
  return [
    {
      key: "label",
      label: "Ativo",
      rowHeader: true,
      cell: (row) => {
        if (row.kind === "reference") return <span className="risk-ref">{row.label}</span>;
        const note = statusNote(row.asset, risk);
        return (
          <span className="risk-asset">
            <span>{row.asset.label}</span>
            {note && <span className="risk-asset__note">{note}</span>}
          </span>
        );
      },
    },
    {
      key: "share",
      label: "Parte do risco",
      align: "end",
      cell: (row) => {
        if (row.kind === "reference") return row.key === "portfolio" && risk.model ? "100%" : "—";
        const share = row.asset.risk_share_percent;
        if (share === null) return "—";
        return (
          <span className="risk-share">
            <span className="risk-share__bar" aria-hidden="true">
              <span style={{ width: `${Math.min(Math.max(share, 0), 100)}%` }} />
            </span>
            {formatPercent(share, 1)}
          </span>
        );
      },
    },
    {
      key: "weight",
      label: "Peso",
      align: "end",
      cell: (row) => (row.kind === "asset" ? formatPercent(row.asset.weight_percent, 1) : "—"),
    },
    {
      key: "volatility",
      label: "Volatilidade",
      header: "Volatilidade ao ano",
      align: "end",
      cell: (row) => volatilityText(metricsOf(row)),
    },
    {
      key: "return",
      label: "Retorno",
      align: "end",
      cell: (row) => {
        const value = metricsOf(row)?.return_percent;
        return value == null ? "—" : formatSignedPercent(value, 2);
      },
    },
    {
      key: "drawdown",
      label: "Queda máxima",
      align: "end",
      cell: (row) => <DrawdownCell metrics={metricsOf(row)} />,
    },
  ];
}

/**
 * A tabela por ativo, inteira: todos os ativos, com a carteira e o Ibovespa de
 * referência no topo. A ordem principal é a da parte do risco (a pergunta da
 * tela); a outra, a do peso, é a da Carteira.
 */
function AssetsPanel({ risk }: Readonly<{ risk: Risk }>) {
  const [order, setOrder] = useViewChoice<TableOrder>("risco.por-ativo", ["risco", "peso"], "risco");
  const assets = order === "risco" ? byRiskShare(risk.assets) : byWeight(risk.assets);
  const rows: Row[] = [
    { kind: "reference", key: "portfolio", label: "Sua carteira", metrics: risk.portfolio },
    ...(risk.benchmark ? [{ kind: "reference" as const, key: "benchmark", label: risk.benchmark.label, metrics: risk.benchmark }] : []),
    ...assets.map((asset) => ({ kind: "asset" as const, key: asset.asset_id, asset })),
  ];
  const sorted = order === "risco" ? "da maior parte do risco para a menor" : "do maior peso para o menor";
  return (
    <Panel
      title="Por ativo"
      subtitle={`${risk.assets.length} ativos, ${sorted}`}
      flush
      info={
        <>
          Volatilidade, retorno e queda de cada ativo na janela, com os proventos e em reais. A parte do risco é quanto da
          oscilação da carteira de hoje vem de cada ativo: peso × o quanto ele anda com a carteira, dividido pela
          oscilação dela (as partes somam 100%; negativa quando o ativo anda contra o resto).
        </>
      }
      infoLabel="Como se calcula cada coluna"
      actions={<Segmented label="Ordem da tabela" options={TABLE_ORDERS} value={order} onChange={setOrder} />}
    >
      <DataTable
        className="risk-table"
        caption={`Risco por ativo em ${windowLabel(risk.window)}, ${sorted}, com a carteira e o Ibovespa de referência`}
        columns={assetColumns(risk)}
        rows={rows}
        rowKey={(row) => row.key}
        rowClassName={rowClass}
      />
    </Panel>
  );
}
