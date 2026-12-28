import { motion } from "motion/react";
import { useId } from "react";
import { classColor } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { SPRING, staggerIndex } from "../../lib/motion";
import { useWidth } from "../../lib/useElementSize";
import { bandLabel, bandOrder, goalBands, type BandSpan, type GoalBand } from "./bandLayout";
import { GoalCells } from "./GoalCells";
import { hasTargets, type ClassShare } from "./portfolioStory";
import { useClassTrace, type ClassTrace } from "./useClassTrace";

/** A altura do desenho das fitas; na tela ela é a de `--goal-ribbon`, em goal.css, e o desenho estica até lá. */
const RIBBON = 34;
const GAP = 3;

const spanStyle = ({ start, size }: BandSpan) => ({ left: `${start}%`, width: `${size}%` });

/** O peso do prumo, dourado: a marca da meta no app inteiro. */
function PlumbMark() {
  return (
    <svg className="goal-plumb" viewBox="0 0 8 10" width="8" height="10" aria-hidden="true">
      <path d="M0.6 1 H7.4 L4 9.4 Z" />
    </svg>
  );
}

type SegmentProps = { band: GoalBand; row: "today" | "goal"; width: number; active: boolean };

/** O trecho de uma classe numa das faixas: cheio é o que ela tem, contorno é a meta. */
function Segment({ band, row, width, active }: Readonly<SegmentProps>) {
  const span = band[row];
  if (span.size <= 0) return null;
  const share = row === "today" ? band.current : band.target;
  const text = bandLabel(band.assetClass, share, (span.size / 100) * width, row === "goal");
  return (
    <motion.div
      className={cx("goal-band", `goal-band--${row}`, band.lead && "is-lead", active && "is-active")}
      data-class={band.assetClass}
      style={{ ["--class-color" as string]: classColor(band.assetClass) }}
      initial={false}
      animate={spanStyle(span)}
      transition={SPRING.value}
    >
      {text.name && <span className="goal-band__name">{text.name}</span>}
      {text.percent && <span className="goal-band__percent">{text.percent}</span>}
    </motion.div>
  );
}

/** As fitas: cada classe ligada a ela mesma, da faixa de hoje à da meta. */
function Ribbons({ bands, active }: Readonly<{ bands: readonly GoalBand[]; active: ClassTrace["active"] }>) {
  const paint = useId();
  return (
    <svg className="goal-ribbons" viewBox={`0 0 100 ${RIBBON}`} preserveAspectRatio="none" aria-hidden="true">
      <defs>
        {bands.map((band) => (
          <linearGradient
            key={band.assetClass}
            id={`${paint}-${band.assetClass}`}
            style={{ ["--class-color" as string]: classColor(band.assetClass) }}
            x1="0"
            y1="0"
            x2="0"
            y2="1"
          >
            <stop className="goal-ribbon__from" offset="0" />
            <stop className="goal-ribbon__to" offset="1" />
          </linearGradient>
        ))}
      </defs>
      {bands.map((band, index) => (
        <motion.path
          key={band.assetClass}
          className={cx("goal-ribbon", band.lead && "is-lead", active === band.assetClass && "is-active")}
          data-class={band.assetClass}
          fill={`url(#${paint}-${band.assetClass})`}
          style={staggerIndex(index)}
          initial={false}
          animate={{ d: band.ribbon }}
          transition={SPRING.value}
        />
      ))}
    </svg>
  );
}

type GoalBandsProps = {
  shares: readonly ClassShare[];
  /** `false` em "Todas": sem metas ali, e sem o convite para definir. */
  canSetGoals: boolean;
};

/**
 * As Faixas: em cima a carteira de hoje, embaixo a divisão que a pessoa definiu,
 * e uma fita ligando cada classe a ela mesma. A fita que afina é classe acima da
 * meta; a que abre, abaixo. As duas do título ficam nas pontas (`bandOrder`).
 *
 * O desenho é `aria-hidden`: quem se lê e se aponta pelo teclado são as células
 * embaixo, com tudo escrito.
 */
export function GoalBands({ shares, canSetGoals }: Readonly<GoalBandsProps>) {
  const { ref, width } = useWidth(760);
  const trace = useClassTrace(bandOrder(shares).map((row) => row.assetClass));
  const bands = goalBands(shares, { width, gap: GAP, ribbonHeight: RIBBON, order: trace.order });
  const goals = hasTargets(shares);
  const held = bands.some((band) => band.today.size > 0);
  const row = (name: "today" | "goal") =>
    bands.map((band) => <Segment key={band.assetClass} band={band} row={name} width={width} active={trace.active === band.assetClass} />);

  return (
    <div className={cx("goal-bands", trace.active && "is-tracing", !goals && "goal-bands--plain")}>
      {/* Uma classe só, de 100% para 100%: não há o que comparar, e a célula diz tudo. */}
      {bands.length > 1 && (
        <div className="goal-bands__drawing" aria-hidden="true" {...trace.drawing}>
          <span className="goal-bands__label">Hoje</span>
          <div ref={ref} className="goal-bands__track goal-bands__track--today">
            {held ? row("today") : <span className="goal-bands__empty">Nenhum valor ainda</span>}
          </div>
          {goals && (
            <>
              {held && <Ribbons bands={bands} active={trace.active} />}
              <span className="goal-bands__label goal-bands__label--goal">
                <PlumbMark />
                Meta
              </span>
              <div className="goal-bands__track goal-bands__track--goal">{row("goal")}</div>
            </>
          )}
        </div>
      )}
      {/* No lugar exato da faixa que falta; o convite inteiro está no cabeçalho da página. */}
      {bands.length > 1 && canSetGoals && !goals && (
        <a className="goal-bands__invite" href="#/ajustes/metas">
          <span>Definir as metas</span>
        </a>
      )}
      <GoalCells rows={bands} trace={trace} withGoals={goals} />
    </div>
  );
}
