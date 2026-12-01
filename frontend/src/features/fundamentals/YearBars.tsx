import { cx } from "../../lib/cx";
import { staggerIndex } from "../../lib/motion";

export type YearBar = {
  year: number;
  /** `null`: sem número (uma marca baixa e vazada, com o motivo no `title`). */
  value: number | null;
  /** O número escrito (já mascarado quando é R$). */
  text: string;
  /** O que aparece ao passar o mouse: o ano e o número, ou o motivo. */
  title: string;
};

type YearBarsProps = {
  bars: YearBar[];
  /** O resumo para o leitor de tela: começa pela conclusão; os números estão na tabela escondida. */
  label: string;
  /** O nome do indicador, no cabeçalho da tabela escondida. */
  indicator: string;
};

/**
 * Um indicador ano a ano: uma barra por ano, do mais velho ao mais novo,
 * cinza com o ano mais novo em destaque e o número dele escrito sobre a barra
 * (docs/design.md, "Cor" e "Rótulo direto"). As barras partem do zero; a
 * negativa desce da linha do zero, listrada (a cor não é a única pista); o ano
 * sem número é uma marca baixa e vazada, para o buraco não parecer zero.
 */
export function YearBars({ bars, label, indicator }: Readonly<YearBarsProps>) {
  const known = bars.map((b) => b.value).filter((v): v is number => v !== null && Number.isFinite(v));
  const top = Math.max(0, ...known);
  const bottom = Math.max(0, ...known.map((v) => -v));
  const span = top + bottom || 1;
  const upShare = (top / span) * 100;
  const downShare = 100 - upShare;
  const lastKnown = [...bars].reverse().find((b) => b.value !== null)?.year;
  return (
    <figure className="year-bars">
      <div // NOSONAR: barras desenhadas com elementos; o role="img" com aria-label é o que as nomeia
        className="year-bars__plot chart-marks"
        role="img"
        aria-label={label}
      >
        {bars.map((bar, index) => {
          const value = bar.value;
          const height = value === null ? 0 : (Math.abs(value) / span) * 100;
          const focus = bar.year === lastKnown;
          const minor = (bars.length - 1 - index) % 2 === 1;
          return (
            <div key={bar.year} className={cx("year-bars__col", "chart-mark", minor && "is-minor")} title={bar.title} style={staggerIndex(index)}>
              <div className="year-bars__up" style={{ height: `${upShare}%` }}>
                {value === null && <span className="year-bars__gap" data-testid="year-bars-gap" />}
                {value !== null && value >= 0 && (
                  <span className={cx("year-bars__bar", "chart-rise", focus && "is-focus")} style={{ height: `${upShare > 0 ? (height / upShare) * 100 : 0}%` }}>
                    {focus && (
                      <span className="year-bars__value" aria-hidden="true">
                        {bar.text}
                      </span>
                    )}
                  </span>
                )}
              </div>
              {downShare > 0 && (
                <div className="year-bars__down" style={{ height: `${downShare}%` }}>
                  {value !== null && value < 0 && (
                    <span
                      className={cx("year-bars__bar", "is-negative", "chart-rise", "chart-rise--down", focus && "is-focus")}
                      style={{ height: `${(height / downShare) * 100}%` }}
                    >
                      {focus && (
                        <span className="year-bars__value is-below" aria-hidden="true">
                          {bar.text}
                        </span>
                      )}
                    </span>
                  )}
                </div>
              )}
              <span className="year-bars__year" aria-hidden="true">
                {bar.year}
              </span>
            </div>
          );
        })}
      </div>
      <table className="sr-only">
        <caption>{indicator} por ano</caption>
        <thead>
          <tr>
            <th scope="col">Ano</th>
            <th scope="col">{indicator}</th>
          </tr>
        </thead>
        <tbody>
          {bars.map((bar) => (
            <tr key={bar.year}>
              <th scope="row">{bar.year}</th>
              <td>{bar.text}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </figure>
  );
}
