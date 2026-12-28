import { act } from "@testing-library/react";
import { vi } from "vitest";

/*
 * A rolagem da página nos testes: o happy-dom não mede nada. Aqui a página tem a
 * altura que o teste diz, `scrollTo` para no fim dela, como no navegador, e o
 * `ResizeObserver` avisa quando ela cresce.
 */

const observers = new Set<() => void>();

class PageResizeObserver implements ResizeObserver {
  #notify: () => void;

  constructor(callback: ResizeObserverCallback) {
    this.#notify = () => callback([], this);
  }

  observe(): void {
    observers.add(this.#notify);
  }

  unobserve(): void {
    observers.delete(this.#notify);
  }

  disconnect(): void {
    observers.delete(this.#notify);
  }
}

export type PageScroll = {
  /** A página passa a ter esta altura; encurtando, o navegador a segura no fim dela. */
  resize: (height: number) => void;
  /** A pessoa rola até um ponto; `by`, o gesto que o navegador conta. */
  scrollBy: (y: number, by?: Event) => void;
  /** Cada `scrollTo` que o app pediu. */
  asked: () => ScrollToOptions[];
  restore: () => void;
};

/** Uma janela de `viewport` px sobre uma página de `height` px. */
export function fakePageScroll(height: number, viewport = 800): PageScroll {
  let page = height;
  let y = 0;
  const asked: ScrollToOptions[] = [];
  const end = () => Math.max(0, page - viewport);
  const spies = [
    vi.spyOn(document.documentElement, "scrollHeight", "get").mockImplementation(() => page),
    vi.spyOn(window, "scrollY", "get").mockImplementation(() => y),
    vi.spyOn(window, "innerHeight", "get").mockImplementation(() => viewport),
    vi.spyOn(window, "scrollTo").mockImplementation((options?: ScrollToOptions | number) => {
      if (typeof options !== "object") return;
      asked.push(options);
      y = Math.min(options.top ?? 0, end());
    }),
  ];
  const RealObserver = window.ResizeObserver;
  vi.stubGlobal("ResizeObserver", PageResizeObserver);
  return {
    resize: (next) => {
      page = next;
      y = Math.min(y, end());
      act(() => {
        for (const notify of observers) notify();
      });
    },
    scrollBy: (to, by) => {
      if (by) window.dispatchEvent(by);
      y = Math.min(to, end());
    },
    asked: () => asked,
    restore: () => {
      for (const spy of spies) spy.mockRestore();
      vi.stubGlobal("ResizeObserver", RealObserver);
      observers.clear();
    },
  };
}
