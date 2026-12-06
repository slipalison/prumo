/**
 * Leva até uma seção da tela e põe o foco nela (o teclado continua de lá). O
 * app usa o hash para as rotas: um `href="#id"` trocaria de tela, então a
 * âncora interna é um botão que chama isto. Com menos movimento, sem rolagem
 * suave.
 */
export function jumpTo(id: string): boolean {
  const target = document.getElementById(id);
  if (!target) return false;
  const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
  target.scrollIntoView?.({ behavior: reduced ? "auto" : "smooth", block: "start" });
  target.focus({ preventScroll: true });
  return true;
}
