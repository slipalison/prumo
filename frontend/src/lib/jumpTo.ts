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

/** Quanto tempo depois do salto a seção-alvo ainda é realinhada se a página acima dela mudar de altura. */
const SETTLE_MS = 2500;

/**
 * O salto de um índice "Nesta página" numa página cujas seções montam perto da
 * tela: as do meio podem crescer depois que o salto começou (o dado chega e o
 * lugar reservado vira a seção pronta) e empurrar o alvo. Depois que a rolagem
 * para, se o alvo saiu do lugar, um realinhamento sem animação (no máximo dois,
 * por até 2,5 s). Qualquer gesto da pessoa (roda, toque, tecla) cancela.
 */
export function jumpToSection(id: string): boolean {
  if (!jumpTo(id)) return false;
  const target = document.getElementById(id);
  if (!target || typeof window.requestAnimationFrame !== "function") return true;
  const started = performance.now();
  const margin = Number.parseFloat(getComputedStyle(target).scrollMarginTop) || 0;
  let lastY = window.scrollY;
  let still = 0;
  let realigned = 0;
  let cancelled = false;
  const cancel = () => {
    cancelled = true;
  };
  const events = ["wheel", "touchstart", "keydown"] as const;
  for (const name of events) window.addEventListener(name, cancel, { once: true, passive: true });
  const stop = () => {
    for (const name of events) window.removeEventListener(name, cancel);
  };
  const tick = () => {
    if (cancelled || realigned >= 2 || performance.now() - started > SETTLE_MS) {
      stop();
      return;
    }
    still = window.scrollY === lastY ? still + 1 : 0;
    lastY = window.scrollY;
    // Parada há uns 10 quadros e o alvo fora do topo: volta ao lugar, sem animação.
    if (still >= 10 && Math.abs(target.getBoundingClientRect().top - margin) > 8) {
      target.scrollIntoView({ behavior: "auto", block: "start" });
      realigned += 1;
      still = 0;
    }
    window.requestAnimationFrame(tick);
  };
  window.requestAnimationFrame(tick);
  return true;
}
