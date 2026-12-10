import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NearViewport } from "../components/NearViewport";
import { VisibleIntersectionObserver } from "../test/intersection";

/** Um observador que o teste dirige: guarda quem observa e avisa quando o teste mandar. */
class DrivenObserver {
  static readonly all: DrivenObserver[] = [];
  readonly targets: Element[] = [];
  disconnected = false;

  constructor(
    private readonly callback: IntersectionObserverCallback,
    readonly options: IntersectionObserverInit = {},
  ) {
    DrivenObserver.all.push(this);
  }

  observe(target: Element) {
    this.targets.push(target);
  }

  unobserve() {}

  disconnect() {
    this.disconnected = true;
  }

  takeRecords() {
    return [];
  }

  /** O elemento entrou (ou não) na margem de "perto da tela". */
  fire(isIntersecting: boolean) {
    const entries = this.targets.map((target) => ({ isIntersecting, target }) as IntersectionObserverEntry);
    this.callback(entries, this as unknown as IntersectionObserver);
  }
}

describe("NearViewport: a seção que só monta perto da tela", () => {
  beforeEach(() => {
    DrivenObserver.all.length = 0;
    vi.stubGlobal("IntersectionObserver", DrivenObserver);
  });

  afterEach(() => {
    vi.stubGlobal("IntersectionObserver", VisibleIntersectionObserver);
  });

  it("guarda o lugar na altura típica e só monta quando chega a uma tela de distância", () => {
    const { container } = render(
      <NearViewport id="historico-anual" height={480}>
        <p>Histórico anual pronto</p>
      </NearViewport>,
    );
    expect(screen.queryByText("Histórico anual pronto")).not.toBeInTheDocument();
    expect(container.querySelector(".skeleton")).toHaveStyle({ height: "480px" });
    const observer = DrivenObserver.all[0];
    expect(observer?.options.rootMargin).toBe("100% 0px");

    act(() => observer?.fire(false));
    expect(screen.queryByText("Histórico anual pronto")).not.toBeInTheDocument();

    act(() => observer?.fire(true));
    expect(screen.getByText("Histórico anual pronto")).toBeInTheDocument();
    // Uma vez montada, para de observar: rolar para longe não desmonta.
    expect(observer?.disconnected).toBe(true);
  });

  it("não observa antes de a primeira tela chegar (ready)", () => {
    const { rerender } = render(
      <NearViewport height={300} ready={false}>
        <p>Notícias</p>
      </NearViewport>,
    );
    expect(DrivenObserver.all).toHaveLength(0);
    rerender(
      <NearViewport height={300} ready>
        <p>Notícias</p>
      </NearViewport>,
    );
    expect(DrivenObserver.all).toHaveLength(1);
  });

  it("o salto do índice (foco na âncora) monta na hora, sem esperar a rolagem", () => {
    render(
      <NearViewport id="rentabilidade" height={400}>
        <p>Rentabilidade comparada</p>
      </NearViewport>,
    );
    const anchor = document.getElementById("rentabilidade");
    expect(anchor).toHaveAttribute("tabindex", "-1");
    act(() => anchor?.focus());
    expect(screen.getByText("Rentabilidade comparada")).toBeInTheDocument();
  });

  it("sem IntersectionObserver (navegador antigo), monta como sempre", () => {
    vi.stubGlobal("IntersectionObserver", undefined);
    render(
      <NearViewport height={200}>
        <p>Imóveis</p>
      </NearViewport>,
    );
    expect(screen.getByText("Imóveis")).toBeInTheDocument();
  });
});
