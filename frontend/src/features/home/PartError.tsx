type PartErrorProps = {
  /** O que falhou, no fim da frase: "as altas e baixas", "os objetivos". */
  what: string;
  onRetry: () => void;
};

/** Uma parte do Início que não carregou: só ela diz isso, e o resto da tela segue. */
export function PartError({ what, onRetry }: Readonly<PartErrorProps>) {
  return (
    <p className="home-part-error" role="alert">
      <span>Não consegui carregar {what} agora.</span>
      <button type="button" className="link-btn" onClick={onRetry}>
        Tentar de novo
      </button>
    </p>
  );
}
