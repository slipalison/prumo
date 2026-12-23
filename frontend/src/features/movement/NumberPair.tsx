import "./movement.css";

/** O número e, embaixo, o normal dele: nas colunas de número, os dois encostam na direita. */
export function NumberPair({ value, detail }: Readonly<{ value: string; detail?: string }>) {
  return (
    <span className="number-pair">
      <span>{value}</span>
      {detail && (
        <span className="number-pair__detail">
          <span className="sr-only">, </span>
          {detail}
        </span>
      )}
    </span>
  );
}
