/*
 * A entrada do histórico em que a pessoa está, e o ponto da página em que ela
 * parou em cada uma (docs/layout.md, "Rolagem na troca de tela"). A entrada nova
 * abre do topo; o Voltar, o Avançar e o recarregar devolvem o ponto de antes.
 *
 * O navegador não serve para isto (`scrollRestoration = "auto"`): ele rola na
 * hora, uma vez só, e nessa hora a tela ainda é a que sai. A pessoa via a
 * página velha pular, e a nova chegava sem o ponto. Por isso `manual`.
 */

/** O nome da entrada, dentro de `history.state`: sobrevive ao recarregar e à troca do endereço (`replaceHash`). */
const ENTRY = "prumoEntry";
/** Os pontos, para depois de um recarregamento da página. */
const STORAGE_ID = "prumo.scroll.v1";
/** Quantas entradas se guardam: as mais novas. */
const KEPT = 50;
/** Até quando o ponto espera a página crescer, se a pessoa não mexer nela. */
const SETTLE_MS = 4000;

type Entry = { id: string; isReturn: boolean };

let named = 0;
let entry: Entry | null = null;
/** O endereço dela, como está agora. */
let address = "";
let positions: Map<string, number> | null = null;
/** O ponto que ainda espera a página crescer: é ele que vale, e não o topo em que ela está. */
let awaited: number | null = null;
let stopFollowing: () => void = () => {};

/** Os pontos guardados; texto que não é nosso, ou o armazenamento bloqueado, é nenhum. */
function stored(): Map<string, number> {
  try {
    const saved: unknown = JSON.parse(window.sessionStorage.getItem(STORAGE_ID) ?? "[]");
    if (!Array.isArray(saved)) return new Map();
    return new Map(saved.filter((pair): pair is [string, number] => Array.isArray(pair) && typeof pair[0] === "string" && typeof pair[1] === "number"));
  } catch {
    return new Map();
  }
}

function known(): Map<string, number> {
  positions ??= stored();
  return positions;
}

/** O nome desta entrada do histórico; `null` na que acabou de nascer. */
function currentId(): string | null {
  const state = window.history.state as Record<string, unknown> | null;
  const id = state?.[ENTRY];
  return typeof id === "string" ? id : null;
}

/** Dá nome à entrada nova, sem mexer no resto do estado nem no endereço. */
function nameEntry(): string {
  named += 1;
  const id = `${Date.now().toString(36)}-${named}`;
  window.history.replaceState({ ...(window.history.state as Record<string, unknown> | null), [ENTRY]: id }, "");
  return id;
}

/**
 * Troca o endereço sem entrada nova no histórico e sem avisar a tela: é a
 * própria tela contando onde está (o filtro, a folha aberta). O estado da
 * entrada fica: um `replaceState(null, …)` apagaria o nome dela, e o Voltar não
 * acharia o ponto (o ESLint só deixa trocar por aqui).
 */
export function replaceHash(hash: string): void {
  window.history.replaceState(window.history.state, "", hash);
  address = window.location.hash;
}

/** Guarda o ponto da entrada de agora. */
function remember(): void {
  if (entry === null) return;
  const all = known();
  all.delete(entry.id);
  all.set(entry.id, awaited ?? window.scrollY);
  for (const oldest of [...all.keys()].slice(0, -KEPT)) all.delete(oldest);
}

/** Antes de a página sair (recarregar, fechar, outra aba no celular): os pontos vão para a aba. */
function persist(): void {
  remember();
  try {
    window.sessionStorage.setItem(STORAGE_ID, JSON.stringify([...known()]));
  } catch {
    // Armazenamento bloqueado: os pontos valem até recarregar.
  }
}

/** Sem animação, mesmo onde a folha de estilo pede rolagem suave. */
const goTo = (top: number) => window.scrollTo({ top, left: 0, behavior: "instant" });

/** Um gesto que rola ou que mexe na página. O deslize de lado do Voltar no trackpad continua depois da troca e não conta; Alt+← também não. */
function isTakingOver(event: Event): boolean {
  if (event instanceof WheelEvent) return Math.abs(event.deltaY) > Math.abs(event.deltaX);
  if (event instanceof KeyboardEvent) return !event.altKey && !event.metaKey;
  return true;
}

/**
 * Leva a página ao ponto `y` e a mantém nele enquanto ela cresce: a lista
 * chega depois dos dados, e o que cresce acima do ponto o empurraria. Enquanto
 * não há altura para ele, a página espera no topo; a meia tela dele, já vale (o
 * fim de uma página que encurtou um pouco). Para no primeiro gesto da pessoa, na
 * primeira rolagem que não é daqui e, no máximo, em 4 s.
 */
function returnTo(y: number): void {
  const root = document.documentElement;
  const room = () => root.scrollHeight - window.innerHeight;
  const fits = () => room() >= y - window.innerHeight / 2;
  let at = 0;
  const place = () => {
    if (!fits()) return;
    at = y;
    awaited = null;
    goTo(y);
  };
  const follow = () => {
    // Abaixo do ponto só chega quem rolou. Acima dele, a página encurtou por um
    // instante e o navegador a segurou no fim: o gesto de subir já teria parado isto.
    if (window.scrollY > at + 1) stopFollowing();
    else place();
  };
  const onGesture = (event: Event) => {
    if (isTakingOver(event)) stopFollowing();
  };

  const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(follow);
  const gestures = ["wheel", "pointerdown", "keydown"] as const;
  const timer = window.setTimeout(() => stopFollowing(), SETTLE_MS);
  // Sem a âncora de rolagem do navegador: ela moveria a página e se passaria pela pessoa.
  root.style.overflowAnchor = "none";
  for (const name of gestures) window.addEventListener(name, onGesture, { passive: true, capture: true });
  stopFollowing = () => {
    observer?.disconnect();
    window.clearTimeout(timer);
    root.style.overflowAnchor = "";
    for (const name of gestures) window.removeEventListener(name, onGesture, { capture: true });
    awaited = null;
    stopFollowing = () => {};
  };

  awaited = y;
  if (!fits()) goTo(0);
  place();
  observer?.observe(document.body);
}

/**
 * A tela de um endereço acabou de montar. Entrada que já existia (Voltar,
 * Avançar, recarregar): o ponto de antes. Entrada nova: o topo, se a tela é outra
 * (`isNewPlace`); a mesma tela com outro recorte fica onde está. O endereço
 * trocado sem entrada nova não mexe em nada.
 */
export function arrive(isNewPlace: boolean): void {
  // Por entrada, e não uma vez só: no Safari a entrada nova nasce em "auto".
  window.history.scrollRestoration = "manual";
  address = window.location.hash;
  const id = currentId();
  const isSameEntry = id !== null && id === entry?.id;
  if (isSameEntry && !isNewPlace) return;
  stopFollowing();
  const before = id === null || isSameEntry ? undefined : known().get(id);
  if (id === null || before === undefined) {
    entry = { id: nameEntry(), isReturn: false };
    if (isNewPlace) goTo(0);
    return;
  }
  entry = { id, isReturn: true };
  if (before > 0) returnTo(before);
  else goTo(0);
}

/**
 * Se a tela de agora veio do Voltar, do Avançar ou do recarregar. Quem salta
 * até uma seção pelo endereço (`?secao=`) pergunta antes: o ponto em que a
 * pessoa estava vale mais que o do link por onde ela chegou da primeira vez.
 */
export const isReturning = () => entry?.isReturn ?? false;

/** O histórico andou. Duas entradas seguidas com o mesmo endereço (a folha que abriu e fechou) não trocam a tela, e ninguém mais avisa. */
function onHistoryMove(): void {
  remember();
  if (window.location.hash === address) arrive(false);
}

/** Acompanha o histórico; devolve o que desliga. */
export function followHistory(): () => void {
  // Na captura, antes de o React trocar a tela: a rolagem ainda é a de quem sai.
  window.addEventListener("popstate", onHistoryMove, true);
  window.addEventListener("hashchange", remember, true);
  window.addEventListener("pagehide", persist);
  document.addEventListener("visibilitychange", persist);
  return () => {
    window.removeEventListener("popstate", onHistoryMove, true);
    window.removeEventListener("hashchange", remember, true);
    window.removeEventListener("pagehide", persist);
    document.removeEventListener("visibilitychange", persist);
  };
}

/** Esquece tudo: um teste não herda a rolagem do anterior. */
export function resetHistoryEntry(): void {
  stopFollowing();
  entry = null;
  address = "";
  positions = null;
  awaited = null;
}
