import { render } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { MovementLive as Live, SessionState } from "../../api/movementTypes";
import { createMoney } from "../../lib/money";
import { LAST_SESSION, liveOf, movementOf } from "../../test/movementFake";
import { MovementLive } from "./MovementLive";

/*
 * O papel que ninguém segue, no bloco de hoje: a altura guardada enquanto o
 * preço vem, e o que o leitor de tela ouve (uma vez, e só o que entrou no lugar
 * de "Buscando…").
 */

const OPEN: SessionState = { state: "open", today: "2026-12-23", closure: null, last_session: LAST_SESSION, computing: null };
const money = createMoney(false);
const SEARCHING = "Buscando o preço de hoje de FORT3…";
const OVERDUE = "O preço de hoje de FORT3 ainda não chegou, e isso não quer dizer que ele não negociou. Esta página pergunta de novo a cada minuto.";

function block(status: Live["status"], { overdue = false, change = 1.35, state = OPEN } = {}) {
  const live = liveOf("FORT3", state, { status, as_of: "2026-12-23T14:32:00-03:00", change, ratio: 0.42 });
  return <MovementLive movement={movementOf("FORT3", state, live)} live={live} moment={state.state === "open" ? "open" : "closed"} money={money} overdue={overdue} />;
}

function part(selector: string): HTMLElement {
  const node = document.querySelector<HTMLElement>(selector);
  if (!node) throw new Error(`${selector} não está no bloco`);
  return node;
}
const heard = () => part("output").textContent;
/** O que há no corpo do bloco, peça a peça. */
const pieces = (selector: string) => [...part(selector).children].map((node) => node.className);

describe("o preço de hoje a caminho", () => {
  it("enquanto busca, o molde tem as mesmas peças do bloco com preço, sem algarismo inventado", () => {
    const { rerender } = render(block("not_tracked"));
    expect(part(".movement-live__wait > .movement-live__gap")).toHaveTextContent(SEARCHING);
    const mold = part(".movement-live__mold");
    expect(mold).toHaveAttribute("aria-hidden", "true");
    expect(mold.textContent).not.toMatch(/[1-9]/);
    const reserved = pieces(".movement-live__mold");
    expect(reserved).toEqual(expect.arrayContaining(["movement-live__price", "movement-live__bar", "movement-live__line"]));
    // A hora do preço é uma linha a mais no celular: o lugar dela também fica guardado.
    const head = pieces(".movement-live__head");
    expect(part(".movement-live__clock")).toHaveAttribute("aria-hidden", "true");
    rerender(block("live"));
    expect(pieces(".movement-live__head")).toEqual(head);
    expect(part(".movement-live__clock")).not.toHaveAttribute("aria-hidden");
    expect(part(".movement-live__clock")).toHaveTextContent("14h32, com 15 min de atraso");
    expect(document.querySelector(".movement-live__wait")).toBeNull();
    expect(pieces(".movement-live__body")).toEqual(reserved);
  });

  it("fechado à espera do arquivo, a altura guardada é a do bloco fechado", () => {
    const state = { ...OPEN, state: "awaiting_file" as const };
    const { rerender } = render(block("not_tracked", { state }));
    const reserved = pieces(".movement-live__mold");
    rerender(block("live", { state }));
    expect(pieces(".movement-live__body")).toEqual(reserved);
  });

  it("passado o limite, a segunda frase entra e a altura é solta", () => {
    const { rerender } = render(block("not_tracked"));
    rerender(block("not_tracked", { overdue: true }));
    expect(part(".movement-live__gap")).toHaveTextContent(OVERDUE);
    expect(document.querySelector(".movement-live__mold, .movement-live__clock")).toBeNull();
    expect(part(".movement-live")).not.toHaveTextContent("Buscando");
  });
});

describe("o que o leitor de tela ouve", () => {
  it("nada enquanto a tela pergunta, a frase do preço quando ele chega, e nada a cada minuto", () => {
    const { rerender } = render(block("not_tracked"));
    expect(heard()).toBe("");
    rerender(block("not_tracked"));
    expect(heard()).toBe("");
    rerender(block("live"));
    expect(heard()).toMatch(/^FORT3 sobe 1,35% agora, a R\$\s42,57\./);
    rerender(block("live", { change: 1.8 }));
    expect(heard()).toBe("");
    rerender(block("live"));
    expect(heard()).toBe("");
  });

  it("a segunda frase uma vez, e depois o preço", () => {
    const { rerender } = render(block("not_tracked"));
    rerender(block("not_tracked", { overdue: true }));
    expect(heard()).toBe(OVERDUE);
    rerender(block("live"));
    expect(heard()).toMatch(/^FORT3 sobe 1,35% agora/);
  });

  it("quem abre com o preço lá não ouve nada; se ele some e volta, ouve de novo", () => {
    const { rerender } = render(block("live"));
    expect(heard()).toBe("");
    rerender(block("not_tracked"));
    expect(heard()).toBe("");
    rerender(block("no_trade"));
    expect(heard()).toMatch(/^O Prumo não recebeu nenhum negócio de FORT3 hoje\./);
  });
});

describe("com o CSS de verdade", () => {
  let sheet: HTMLStyleElement;
  beforeEach(() => {
    sheet = document.createElement("style");
    sheet.textContent = ["../../styles/tokens.css", "./movement.css"].map((path) => readFileSync(new URL(path, import.meta.url), "utf8")).join("\n");
    document.head.append(sheet);
  });
  afterEach(() => sheet.remove());

  it("o molde guarda o lugar sem aparecer: à vista, só o trilho e a frase por cima", () => {
    render(block("not_tracked"));
    const mold = getComputedStyle(part(".movement-live__mold"));
    expect(mold.visibility).toBe("hidden");
    expect(mold.display).toBe("grid");
    expect(getComputedStyle(part(".movement-live__mold .movement-live__price")).visibility).toBe("hidden");
    expect(getComputedStyle(part(".movement-live__clock")).visibility).toBe("hidden");
    expect(getComputedStyle(part(".movement-live__mold .ratio-track")).visibility).toBe("visible");
    expect(getComputedStyle(part(".movement-live__mold .ratio-track__bar")).display).toBe("none");
    const [below, above] = [".movement-live__mold", ".movement-live__wait > .movement-live__gap"].map((selector) => getComputedStyle(part(selector)).gridArea);
    expect(above).toBe(below);
  });
});
