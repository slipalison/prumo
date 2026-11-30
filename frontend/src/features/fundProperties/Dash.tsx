/** O lugar de um número que o fundo não informou (ou que não se aplica ao tipo de imóvel): "—" com o motivo para o leitor de tela. */
export function Dash({ reason = "não informado" }: Readonly<{ reason?: string }>) {
  return (
    <>
      <span aria-hidden="true">—</span>
      <span className="sr-only">{reason}</span>
    </>
  );
}
