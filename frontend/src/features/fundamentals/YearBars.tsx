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

/** Quantas barras de cada lado o número escrito pode alcançar numa coluna estreita. */
const REACH = 2;

/**
 * O número não cabe em cima da barra dele: ela desce do zero, ou há uma mais alta
 * ao alcance. Em cima da vizinha, ele pareceria dela.
 */
function needsLane(bars: readonly YearBar[], at: number): boolean {
  const own = bars[at]?.value ?? 0;
  if (own < 0) return true;
  return bars.slice(Math.max(at - REACH, 0), at + REACH + 1).some(({ value }) => value !== null && value > own);
}

/**
 * Um indicador ano a ano: uma barra por ano, do mais velho ao mais novo,
 * cinza com o ano mais novo em destaque e o número dele escrito sobre a barra
 * (docs/design.md, "Cor" e "Rótulo direto"). Quando ali ele cairia numa vizinha,
 * vai para uma faixa entre as barras e os anos, colado no ano dele, que fica em
 * destaque também. As barras partem do zero; a negativa desce da linha do zero,
 * listrada (a cor não é a única pista); o ano sem número é uma marca baixa e
 * vazada, para o buraco não parecer zero.
 */
export function YearBars({ bars, label, indicator }: Readonly<YearBarsProps>) {
  const known = bars.map((b) => b.value).filter((v): v is number => v !== null && Number.isFinite(v));
  const top = Math.max(0, ...known);
  const bottom = Math.max(0, ...known.map((v) => -v));
  const upShare = (top / (top + bottom || 1)) * 100;
  const focused = bars.map((b) => b.value !== null).lastIndexOf(true);
  const lane = needsLane(bars, focused);
  // Na coluna estreita aparece um ano sim, um não, a partir do ano em destaque: o do número nunca some.
  const shown = focused < 0 ? bars.length - 1 : focused;
  return (
    <figure className="year-bars">
      <div // NOSONAR: barras desenhadas com elementos; o role="img" com aria-label é o que as nomeia
        className={cx("year-bars__plot", "chart-marks", lane && "has-lane")}
        role="img"
        aria-label={label}
      >
        {bars.map((bar, index) => {
          const focus = index === focused;
          const minor = Math.abs(shown - index) % 2 === 1;
          return (
            <div key={bar.year} className={cx("year-bars__col", "chart-mark", minor && "is-minor")} title={bar.title} style={staggerIndex(index)}>
              <UpBar bar={bar} top={top} share={upShare} focus={focus} labelled={focus && !lane} />
              {bottom > 0 && <DownBar value={bar.value} bottom={bottom} share={100 - upShare} focus={focus} />}
              {/* Em todas as colunas, para a linha do zero ser uma só. */}
              {lane && (
                <span className="year-bars__lane" aria-hidden="true">
                  {focus && <span className="year-bars__value chart-fade">{bar.text}</span>}
                </span>
              )}
              <span className={cx("year-bars__year", lane && focus && "is-focus")} aria-hidden="true">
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

type UpBarProps = { bar: YearBar; top: number; share: number; focus: boolean; labelled: boolean };

/** A parte de cima da coluna: a barra do zero para o alto (ou a marca do ano sem número) e o número em cima dela. */
function UpBar({ bar: { value, text }, top, share, focus, labelled }: Readonly<UpBarProps>) {
  const positive = value !== null && value >= 0;
  const height = positive && top > 0 ? (value / top) * 100 : 0;
  return (
    <div className="year-bars__up" style={{ height: `${share}%` }}>
      {value === null && <span className="year-bars__gap" data-testid="year-bars-gap" />}
      {positive && <span className={cx("year-bars__bar", "chart-rise", focus && "is-focus")} style={{ height: `${height}%` }} />}
      {positive && labelled && (
        <span className="year-bars__value chart-fade" style={{ bottom: `${height}%` }} aria-hidden="true">
          {text}
        </span>
      )}
    </div>
  );
}

type DownBarProps = { value: number | null; bottom: number; share: number; focus: boolean };

/** A parte de baixo da coluna: a barra negativa, que desce da linha do zero. */
function DownBar({ value, bottom, share, focus }: Readonly<DownBarProps>) {
  return (
    <div className="year-bars__down" style={{ height: `${share}%` }}>
      {value !== null && value < 0 && (
        <span className={cx("year-bars__bar", "is-negative", "chart-rise", "chart-rise--down", focus && "is-focus")} style={{ height: `${(-value / bottom) * 100}%` }} />
      )}
    </div>
  );
}
