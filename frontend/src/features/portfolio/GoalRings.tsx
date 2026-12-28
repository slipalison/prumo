import { motion } from "motion/react";
import { useId, type ReactNode } from "react";
import { CountUp } from "../../components/CountUp";
import { Term } from "../../components/Term";
import type { AssetClass } from "../../api/types";
import { CLASS_META, classColor } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { formatPercent, plural } from "../../lib/format";
import { chartDraw, SPRING } from "../../lib/motion";
import { useEntrance } from "../../lib/useEntrance";
import { GoalCells } from "./GoalCells";
import { classGaps, goalLeads, hasTargets, points, summedGap, type ClassGap, type ClassShare } from "./portfolioStory";
import { innerSector, OUTER_TURN, outerDash, RING, ringRows, type RingRow } from "./ringLayout";
import { useClassTrace, type ClassTrace } from "./useClassTrace";

const CENTER = RING.size / 2;
/** O traço começa às três horas; a volta, ao meio-dia. */
const FROM_TOP = `rotate(-90 ${CENTER} ${CENTER})`;

type SweepProps = { id: string; radius: number; thickness: number; order?: number };

/** A varredura da entrada, por máscara: o anel aparece no sentido do relógio, a partir do topo. */
function Sweep({ id, radius, thickness, order = 0 }: Readonly<SweepProps>) {
  const enter = useEntrance();
  const turn = 2 * Math.PI * radius;
  return (
    <mask id={id} maskUnits="userSpaceOnUse" x={0} y={0} width={RING.size} height={RING.size}>
      <motion.circle
        cx={CENTER}
        cy={CENTER}
        r={radius}
        fill="none"
        stroke="#fff"
        strokeWidth={thickness + 6}
        transform={FROM_TOP}
        initial={enter({ strokeDasharray: `0 ${turn}` })}
        animate={{ strokeDasharray: `${turn} ${turn}` }}
        transition={chartDraw(order)}
      />
    </mask>
  );
}

/** O anel vazio, tracejado: o lugar da meta que ainda não existe, ou da carteira sem valor. */
function EmptyRing({ from, to }: Readonly<{ from: number; to: number }>) {
  return (
    <>
      <circle className="goal-ring--empty" cx={CENTER} cy={CENTER} r={from} />
      <circle className="goal-ring--empty" cx={CENTER} cy={CENTER} r={to} />
    </>
  );
}

type DrawingProps = {
  rows: readonly RingRow[];
  trace: ClassTrace;
  /** O anel de dentro: a divisão da meta, vazio (tracejado) sem metas, ou nenhum em "Todas". */
  inside: "goal" | "empty" | "none";
};

/** Os dois anéis: por fora, cheio, a carteira de hoje; por dentro, em contorno, a divisão da meta. */
function RingDrawing({ rows, trace, inside }: Readonly<DrawingProps>) {
  const sweep = useId();
  const { outer, inner } = RING;
  const held = rows.filter((row) => row.current > 0);
  const state = (assetClass: AssetClass) => trace.active === assetClass && "is-active";

  return (
    <svg className="goal-rings__drawing" viewBox={`0 0 ${RING.size} ${RING.size}`} aria-hidden="true" {...trace.drawing}>
      <defs>
        <Sweep id={sweep} radius={outer.radius} thickness={outer.thickness} />
        <Sweep id={`${sweep}-goal`} radius={(inner.from + inner.to) / 2} thickness={inner.to - inner.from} order={5} />
      </defs>
      {/* O miolo não é de classe nenhuma: apontar para ele devolve o total. */}
      <circle className="goal-rings__hole" data-class="" cx={CENTER} cy={CENTER} r={inner.from} />
      {held.length === 0 && <EmptyRing from={outer.radius - outer.thickness / 2} to={outer.radius + outer.thickness / 2} />}
      <g mask={`url(#${sweep})`}>
        <g transform={FROM_TOP}>
          {held.map((row) => {
            const { length, offset } = outerDash(row.today);
            return (
              <motion.circle
                key={row.assetClass}
                className={cx("goal-ring", state(row.assetClass))}
                data-class={row.assetClass}
                cx={CENTER}
                cy={CENTER}
                r={outer.radius}
                fill="none"
                stroke={classColor(row.assetClass)}
                strokeWidth={outer.thickness}
                initial={false}
                animate={{ strokeDasharray: `${length} ${OUTER_TURN}`, strokeDashoffset: offset }}
                transition={SPRING.value}
              />
            );
          })}
        </g>
      </g>
      {inside === "empty" && <EmptyRing from={inner.from} to={inner.to} />}
      {inside === "goal" && (
        <g mask={`url(#${sweep}-goal)`}>
          {rows
            .filter((row) => row.target > 0)
            .map((row) => (
              <path
                key={row.assetClass}
                className={cx("goal-ring goal-ring--goal", state(row.assetClass))}
                data-class={row.assetClass}
                style={{ ["--class-color" as string]: classColor(row.assetClass) }}
                d={innerSector(row.goal)}
              />
            ))}
        </g>
      )}
    </svg>
  );
}

/** O número da distância, com a unidade menor ao lado: ele cabe folgado no miolo. */
const bareNumber = (value: number) => points(value).replace(" p.p.", "");

/** O número do centro, com a palavra ou a frase dele embaixo. */
function CenterNumber({ children, caption }: Readonly<{ children: ReactNode; caption?: ReactNode }>) {
  return (
    <>
      <strong className="goal-rings__number">{children}</strong>
      {caption && <span className="goal-rings__caption">{caption}</span>}
    </>
  );
}

type CenterProps = { shares: readonly ClassShare[]; assetCount: number; pointed: ClassGap | undefined };

/**
 * O centro dos anéis: a distância da meta da carteira inteira; sem metas, quantos
 * ativos ela tem. Com uma classe apontada, os números dela, que a célula já diz
 * ao leitor de tela.
 */
function RingCenter({ shares, assetCount, pointed }: Readonly<CenterProps>) {
  const goals = hasTargets(shares);
  if (pointed) {
    return (
      <div className="goal-rings__center" aria-hidden="true">
        <span className="goal-rings__caption">{CLASS_META[pointed.assetClass].shortLabel}</span>
        <CenterNumber caption={goals && `de ${formatPercent(pointed.target)}`}>{formatPercent(pointed.current)}</CenterNumber>
      </div>
    );
  }
  let total = <CenterNumber caption={plural(assetCount, ["ativo", "ativos"])}>{assetCount}</CenterNumber>;
  if (goals) {
    total = (
      <CenterNumber caption={<Term id="distancia-meta">distância da meta</Term>}>
        <CountUp value={summedGap(shares)} format={bareNumber} />
        <small className="goal-rings__unit"> p.p.</small>
      </CenterNumber>
    );
    // Oito décimos espalhados por seis classes contradiriam o título: na meta é na meta.
    if (goalLeads(shares).length === 0) total = <strong className="goal-rings__phrase">na meta</strong>;
    if (shares.every((share) => share.current <= 0)) total = <strong className="goal-rings__phrase">sem valor</strong>;
  }
  return <div className="goal-rings__center">{total}</div>;
}

type GoalRingsProps = {
  shares: readonly ClassShare[];
  assetCount: number;
  /** `false` em "Todas": sem o anel de dentro. */
  canSetGoals: boolean;
};

/**
 * Os Anéis: a carteira de hoje por fora, a divisão da meta por dentro e a
 * distância entre as duas no centro. Ao lado, as classes escritas, da mais longe
 * para a mais perto da meta; os anéis seguem a ordem do tamanho.
 */
export function GoalRings({ shares, assetCount, canSetGoals }: Readonly<GoalRingsProps>) {
  const gaps = classGaps(shares);
  const trace = useClassTrace(gaps.map((row) => row.assetClass));
  const leads = new Set(goalLeads(shares).map((lead) => lead.assetClass));
  const place = (row: ClassGap) => trace.order.indexOf(row.assetClass);
  const listed = [...gaps].sort((a, b) => place(a) - place(b)).map((row) => ({ ...row, lead: leads.has(row.assetClass) }));
  const goals = hasTargets(shares);
  const missing = canSetGoals ? "empty" : "none";

  return (
    <div className={cx("goal-rings", trace.active && "is-tracing", !goals && !canSetGoals && "goal-rings--plain")}>
      <div className="goal-rings__figure">
        <RingDrawing rows={ringRows(shares)} trace={trace} inside={goals ? "goal" : missing} />
        <RingCenter shares={shares} assetCount={assetCount} pointed={gaps.find((row) => row.assetClass === trace.active)} />
      </div>
      <GoalCells rows={listed} trace={trace} withGoals={goals} />
    </div>
  );
}
