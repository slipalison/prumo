import "./seal.css";

/** A falha ao ler os selos de uma lista: uma frase só, para a lista inteira, com a nova tentativa. */
export function SealReadError({ onRetry }: Readonly<{ onRetry: () => void }>) {
  return (
    <p className="seal-read-error" role="alert">
      Não consegui ler o selo agora.{" "}
      <button type="button" className="link-btn seal-line__action" onClick={onRetry}>
        Tentar de novo
      </button>
    </p>
  );
}
