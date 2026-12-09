import type { CSSProperties } from "react";
import type { DividendWindow } from "../../api/priceReferencesTypes";
import { staggerIndex } from "../../lib/motion";
import { windowLabel, windowSpoken } from "./referencesText";

type DividendWindowsProps = {
  /** As janelas de 12 meses, da mais nova para a mais velha (como o servidor manda). */
  windows: readonly DividendWindow[];
  /** A média das janelas que entraram; `null` sem nenhuma. */
  average: number | null;
  /** "R$" ou "US$": sai de cima das barras quando o painel é estreito e fica na legenda. */
  unit: "R$" | "US$";
  /** O número sem a unidade ("1,90"); com o olho fechado, a máscara. */
  amount: (value: number) => string;
  hidden: boolean;
};

/** Sem valores à vista, o lugar do número fica com a máscara curta (a altura da barra é forma, não valor). */
const MASK = "••••";

/**
 * As cinco janelas do Bazin (ativo/design-engineer.md § 5.3): uma barra por 12
 * meses, desde o zero, em cinza de contexto (o dourado é do preço de hoje), com
 * o valor escrito em cada uma e a média tracejada com rótulo direto. Zero de
 * provento é um R$ 0,00 de verdade (toco sólido, entra na média); janela sem
 * histórico (o papel não existia) é um toco tracejado com "sem histórico".
 * Cada janela tem o nome do mês em que termina ("nov/26") e a legenda diz a
 * unidade.
 */
export function DividendWindows({ windows, average, unit, amount, hidden }: Readonly<DividendWindowsProps>) {
  const ordered = [...windows].reverse();
  const known = ordered.map((w) => w.amount).filter((value): value is number => value !== null);
  const top = Math.max(...known, average ?? 0, 0) || 1;
  const show = (value: number) => (hidden ? MASK : amount(value));
  const valueText = (value: number | null) => (value === null ? "sem histórico" : `${unit} ${show(value)}`);
  const spoken = ordered.map((w) => `${windowSpoken(w)}: ${valueText(w.amount)}`);
  const tail = average === null ? "" : `; média ${valueText(average)}`;
  const label = `Dividendos por ação em cada 12 meses. ${spoken.join("; ")}${tail}.`;
  const averageStyle = { ["--y" as string]: average === null ? 0 : average / top } as CSSProperties;
  return (
    <figure className="div-bars" role="img" aria-label={label}>
      {average !== null && <span className="div-bars__avg chart-fade" style={{ ...averageStyle, ...staggerIndex(ordered.length) }} aria-hidden="true" />}
      {ordered.map((w, index) => {
        const empty = w.amount === null;
        const zero = w.amount === 0;
        const height = empty ? 0 : (w.amount ?? 0) / top;
        return (
          <div key={w.to} className="div-bars__col chart-rise" style={staggerIndex(index)} aria-hidden="true">
            {empty ? (
              <span className="div-bars__value div-bars__value--none">sem histórico</span>
            ) : (
              <span className="div-bars__value">
                <span className="div-bars__unit">{unit} </span>
                {show(w.amount ?? 0)}
              </span>
            )}
            <span
              className="div-bars__bar"
              data-empty={empty || undefined}
              data-zero={zero || undefined}
              style={{ ["--h" as string]: height }}
            />
          </div>
        );
      })}
      {average !== null && (
        <span className="div-bars__avg-label chart-fade" style={{ ...averageStyle, ...staggerIndex(ordered.length) }} aria-hidden="true">
          média <span className="div-bars__unit">{unit} </span>
          {show(average)}
        </span>
      )}
      <div className="div-bars__axis" aria-hidden="true">
        {ordered.map((w) => (
          <span key={w.to}>{windowLabel(w)}</span>
        ))}
      </div>
      <figcaption className="div-bars__legend" aria-hidden="true">
        Cada barra: 12 meses até o mês indicado, em {unit} por ação.
      </figcaption>
    </figure>
  );
}
