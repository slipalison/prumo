import { cx } from "../../lib/cx";
import { staggerIndex } from "../../lib/motion";

export type MiniBar = {
  key: string;
  /** O rótulo curto do eixo ("3T26", "out/26"). */
  label: string;
  /** `null`: sem número (uma marca baixa e vazada, com o motivo no `title`). */
  value: number | null;
  /** O que aparece ao passar o mouse: o período e o número (já mascarado). */
  title: string;
};

type MiniBarsProps = {
  bars: MiniBar[];
  /** O resumo para o leitor de tela (com os números já mascarados). */
  label: string;
  /** Destaca a última barra (o período mais novo). */
  highlightLast?: boolean;
};

/**
 * Barras pequenas de uma série curta (oito trimestres, doze meses), cinza com
 * o período mais novo em destaque. Barra negativa desce da linha do zero, com
 * outra cor **e** outro desenho (listrada), para a cor não ser a única pista;
 * período sem número fica como uma marca baixa e vazada (o buraco não parece
 * zero). O número de cada uma está no `title` e no resumo do leitor de tela.
 * As barras crescem da linha do zero em cascata; sob o ponteiro, a coluna
 * apontada fica e as outras recuam (docs/design.md, "Efeitos de gráfico").
 */
export function MiniBars({ bars, label, highlightLast = true }: Readonly<MiniBarsProps>) {
  const known = bars.map((b) => b.value).filter((v): v is number => v !== null);
  const top = Math.max(0, ...known);
  const bottom = Math.max(0, ...known.map((v) => -v));
  const span = top + bottom || 1;
  const upShare = (top / span) * 100;
  const downShare = 100 - upShare;
  return (
    <div className="mini-bars">
      <div // NOSONAR: barras desenhadas com elementos; <img> pediria um arquivo, e o role="img" com aria-label é o que as nomeia
        className="mini-bars__plot chart-marks"
        role="img"
        aria-label={label}
      >
        {bars.map((bar, index) => {
          const value = bar.value;
          const height = value === null ? 0 : (Math.abs(value) / span) * 100;
          const last = highlightLast && index === bars.length - 1;
          return (
            <div key={bar.key} className="mini-bars__col chart-mark" title={bar.title} style={staggerIndex(index)}>
              <div className="mini-bars__up" style={{ height: `${upShare}%` }}>
                {value === null && <span className="mini-bars__gap" data-testid="mini-bars-gap" />}
                {value !== null && value > 0 && (
                  <span className={cx("mini-bars__bar", "chart-grow-y", last && "is-last")} style={{ height: `${(height / upShare) * 100}%` }} />
                )}
              </div>
              {downShare > 0 && (
                <div className="mini-bars__down" style={{ height: `${downShare}%` }}>
                  {value !== null && value < 0 && (
                    <span
                      className={cx("mini-bars__bar", "is-negative", "chart-grow-y", "chart-grow-y--down", last && "is-last")}
                      style={{ height: `${(height / downShare) * 100}%` }}
                    />
                  )}
                </div>
              )}
            </div>
          );
        })}
      </div>
      {bars.length > 0 && (
        <div className="mini-bars__axis" aria-hidden="true">
          <span>{bars[0]?.label}</span>
          <span>{bars.at(-1)?.label}</span>
        </div>
      )}
    </div>
  );
}
