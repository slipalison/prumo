import { CLASS_META, classColor } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { formatPercent } from "../../lib/format";
import { gapPhrase, type ClassGap } from "./portfolioStory";
import type { ClassTrace } from "./useClassTrace";

/** "Renda Fixa, 47,0% da carteira, meta 25,0%, 22,0 p.p. acima. Ir para os ativos." */
function spokenCell(row: ClassGap, withGoals: boolean): string {
  const goal = withGoals ? `, meta ${formatPercent(row.target)}, ${gapPhrase(row.gap)}` : "";
  return `${CLASS_META[row.assetClass].label}, ${formatPercent(row.current)} da carteira${goal}. Ir para os ativos.`;
}

/** "22,0 p.p. acima", com a unidade à parte: no estreito ela já está no título e no subtítulo, e sai da célula. */
function Gap({ gap }: Readonly<{ gap: number }>) {
  const [before, after] = gapPhrase(gap).split(" p.p.");
  return (
    <>
      {before}
      {after !== undefined && (
        <>
          <span className="goal-cell__unit"> p.p.</span>
          {after}
        </>
      )}
    </>
  );
}

/** "47,0% · meta 25,0%"; no celular, "47,0% de 25,0%"; onde nem isso cabe, a meta desce ("meta 25,0%"). */
function ShareLine({ row }: Readonly<{ row: ClassGap }>) {
  return (
    <span className="goal-cell__share" aria-hidden="true">
      <span className="goal-cell__now">{formatPercent(row.current)}</span>
      <span className="goal-cell__target">
        <span className="goal-cell__sep--wide"> · meta </span>
        <span className="goal-cell__sep--mid"> de </span>
        <span className="goal-cell__sep--slim">meta </span>
        {formatPercent(row.target)}
      </span>
    </span>
  );
}

type GoalCellsProps = {
  rows: readonly (ClassGap & { lead: boolean })[];
  trace: ClassTrace;
  withGoals: boolean;
};

/**
 * As classes escritas, embaixo ou ao lado do desenho, iguais nas duas visões:
 * tudo o que ele mostra está aqui em palavras. Cada uma é um botão que leva ao
 * painel dela, e o leitor de tela ouve a frase inteira.
 */
export function GoalCells({ rows, trace, withGoals }: Readonly<GoalCellsProps>) {
  return (
    <ul className="goal-cells" data-count={rows.length} aria-label={withGoals ? "Cada classe contra a meta" : "A parte de cada classe"}>
      {rows.map((row) => (
        <li key={row.assetClass}>
          <button
            type="button"
            className={cx("goal-cell", row.lead && "is-lead", trace.active === row.assetClass && "is-active")}
            style={{ ["--class-color" as string]: classColor(row.assetClass) }}
            {...trace.cell(row.assetClass)}
          >
            <span className="sr-only">{spokenCell(row, withGoals)}</span>
            <span className="goal-cell__name" aria-hidden="true">
              <span className="goal-cell__dot" />
              <span className="goal-cell__full">{CLASS_META[row.assetClass].label}</span>
              <span className="goal-cell__short">{CLASS_META[row.assetClass].shortLabel}</span>
            </span>
            <span className="goal-cell__value" aria-hidden="true">
              {withGoals ? <Gap gap={row.gap} /> : formatPercent(row.current)}
            </span>
            {withGoals && <ShareLine row={row} />}
          </button>
        </li>
      ))}
    </ul>
  );
}
