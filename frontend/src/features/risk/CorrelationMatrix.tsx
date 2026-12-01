import type { CSSProperties } from "react";
import type { RiskPair } from "../../api/riskTypes";
import { cx } from "../../lib/cx";
import { staggerIndex } from "../../lib/motion";
import { describeCoefficient, formatCoefficient } from "./riskFormat";

type CorrelationMatrixProps = {
  /** O nome de cada linha e coluna, na ordem da matriz. */
  labels: string[];
  ids: string[];
  values: Array<Array<number | null>>;
  /** Os pares destacados (os que mais andam juntos). */
  pairs: ReadonlyArray<Pick<RiskPair, "a" | "b">>;
  caption: string;
};

/**
 * A tinta da célula: a força da correlação vira a intensidade do cinza; o
 * sinal vira o padrão (liso quando andam juntos, listrado quando andam em
 * sentidos opostos).
 */
function heat(value: number | null): { className?: string; style?: CSSProperties } {
  if (value === null) return { className: "is-empty" };
  // No máximo 70% de tinta: o número continua com contraste de texto (≥ 4,5:1) nos dois temas.
  const strength = `${Math.round(Math.min(Math.abs(value), 1) * 70)}%`;
  return {
    className: value >= 0 ? "is-pos" : "is-neg",
    style: { ["--heat" as string]: strength },
  };
}

/** Com mais ativos que isto, a matriz fica densa: letra menor e o nome das colunas na vertical. */
export const DENSE_FROM = 10;

/**
 * A matriz de correlação é uma tabela de verdade (`<th scope>` nas duas
 * pontas): o leitor de tela anda por linha e coluna e ouve o número; quem vê
 * tem a tinta por trás de cada número, num cinza só (cor de índice nenhum):
 * mais forte quanto mais perto de 1 ou de −1, lisa quando andam juntos e
 * listrada quando andam em sentidos opostos. O número está sempre escrito,
 * com o sinal, então a tinta nunca é a única pista. Os pares de
 * destaque levam um contorno e estão listados ao lado, em texto. Com muitos
 * ativos, a matriz rola por dentro numa altura limitada, com o nome das linhas
 * e das colunas fixo nas bordas.
 */
export function CorrelationMatrix({ labels, ids, values, pairs, caption }: Readonly<CorrelationMatrixProps>) {
  const highlighted = new Set(pairs.flatMap((p) => [`${p.a}|${p.b}`, `${p.b}|${p.a}`]));
  const dense = labels.length > DENSE_FROM;
  return (
    // Com muitos ativos o bloco rola por dentro; contêiner rolável já recebe
    // foco pelo teclado no Chrome e no Firefox atuais (como a tabela mês a mês).
    <div className="corr__scroll">
      <table className={cx("corr", dense && "corr--dense")}>
        <caption className="sr-only">{caption}</caption>
        <thead>
          <tr>
            <td className="corr__corner" />
            {labels.map((label, j) => (
              <th key={ids[j]} scope="col" className="corr__col">
                <span className="corr__col-text">{label}</span>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {labels.map((label, i) => (
            <tr key={ids[i]} className="chart-fade" style={staggerIndex(i)}>
              <th scope="row" className="corr__row">
                {label}
              </th>
              {labels.map((other, j) => {
                const value = values[i]?.[j] ?? null;
                const tint = heat(value);
                const marked = i !== j && highlighted.has(`${ids[i]}|${ids[j]}`);
                return (
                  <td
                    key={ids[j]}
                    className={cx("corr__cell", tint.className, i === j && "is-self", marked && "is-top")}
                    style={tint.style}
                    title={
                      value === null || i === j
                        ? undefined
                        : `${label} e ${other}: ${formatCoefficient(value)}, ${describeCoefficient(value)}`
                    }
                  >
                    {value === null ? (
                      <>
                        <span aria-hidden="true">—</span>
                        <span className="sr-only">poucos pregões em comum</span>
                      </>
                    ) : (
                      formatCoefficient(value)
                    )}
                    {marked && <span className="sr-only"> (entre os que mais andam juntos)</span>}
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** A régua da tinta: −1 (listrado), 0 e 1 (liso), com o que cada ponta quer dizer. */
export function CorrelationScale() {
  return (
    <div className="corr-scale" aria-hidden="true">
      <span className="corr-scale__bar" />
      <span className="corr-scale__labels">
        <span>−1 sentidos opostos</span>
        <span>0 sem relação</span>
        <span>1 juntos</span>
      </span>
    </div>
  );
}
