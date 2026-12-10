/*
 * O happy-dom traz um `IntersectionObserver` que nunca avisa. Nos testes, todo
 * elemento observado já está na tela: as seções que montam perto da tela
 * (`useNearViewport`) montam logo, e a página se comporta como antes. O teste
 * do próprio gancho troca por um observador que ele dirige
 * (`lib/useNearViewport.test.tsx`).
 */
export class VisibleIntersectionObserver {
  readonly root = null;
  readonly rootMargin = "";
  readonly thresholds: readonly number[] = [];
  private live = true;

  constructor(private readonly callback: IntersectionObserverCallback) {}

  observe(target: Element): void {
    queueMicrotask(() => {
      if (!this.live) return;
      const entry = { isIntersecting: true, target, intersectionRatio: 1 } as IntersectionObserverEntry;
      this.callback([entry], this);
    });
  }

  unobserve(): void {}

  disconnect(): void {
    this.live = false;
  }

  takeRecords(): IntersectionObserverEntry[] {
    return [];
  }
}
