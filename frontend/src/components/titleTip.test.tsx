import { render } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { PageHeader, Panel } from "./Layout";

/*
 * O título e o ⓘ dele, com o CSS de verdade aplicado ao componente de verdade
 * (o vitest roda com `css: false`). O navegador dá ao bloco do título a largura
 * natural dele: o texto, o recheio e o que o ⓘ soma (margem e largura). Se essa
 * soma fica menor que o texto com o recheio, a última palavra cai para a linha
 * de baixo com espaço de sobra ao lado ("O" | "dia").
 */

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const css = ["tokens", "base", "components", "layout", "glossary"].map((name) => read(`../styles/${name}.css`)).join("\n");

/** Uma medida já sem `var()`, em px: "20px", "calc(8px + 20px)", "calc((20px - 44px) / 2)". */
function px(value: string): number {
  const inner = /^calc\((.*)\)$/.exec(value)?.[1] ?? value;
  const group = /\(([^()]*)\)/.exec(inner);
  if (group) {
    const solved = px(`calc(${group[1]})`);
    const flat = inner.replace(group[0], `${solved}px`);
    return px(`calc(${flat})`);
  }
  const terms = inner.trim().split(/\s+/);
  let total = Number.parseFloat(terms[0] ?? "");
  for (let at = 1; at < terms.length; at += 2) {
    const next = Number.parseFloat(terms[at + 1] ?? "");
    if (terms[at] === "+") total += next;
    else if (terms[at] === "-") total -= next;
    else if (terms[at] === "*") total *= next;
    else total /= next;
  }
  expect(Number.isFinite(total), value).toBe(true);
  return total;
}

function part(root: Element, selector: string): HTMLElement {
  const node = root.querySelector<HTMLElement>(selector);
  if (!node) throw new Error(`${selector} não está no título`);
  return node;
}

const HEADINGS = [
  ["Panel", ".panel__heading", <Panel key="panel" title="O dia" info="dica" />],
  ["PageHeader", ".page-header__heading", <PageHeader key="page" title="O dia" info="dica" />],
] as const;

let sheet: HTMLStyleElement;
const touchPoints = Object.getOwnPropertyDescriptor(window.navigator, "maxTouchPoints");

beforeEach(() => {
  sheet = document.createElement("style");
  sheet.textContent = css;
  document.head.append(sheet);
});
afterEach(() => {
  sheet.remove();
  if (touchPoints) Object.defineProperty(window.navigator, "maxTouchPoints", touchPoints);
  else Reflect.deleteProperty(window.navigator, "maxTouchPoints");
});

describe.each([
  ["mouse", 0],
  ["toque", 5],
])("o título e o ⓘ, com %s", (_, points) => {
  beforeEach(() => {
    Object.defineProperty(window.navigator, "maxTouchPoints", { configurable: true, value: points });
    expect(window.matchMedia("(pointer: coarse)").matches).toBe(points > 0);
  });

  it.each(HEADINGS)("%s: a largura natural do bloco nunca é menor que o título com o recheio", (_name, selector, ui) => {
    const { container } = render(ui);
    const heading = part(container, selector);
    const title = getComputedStyle(part(heading, "h1, h2"));
    const tip = getComputedStyle(part(heading, ".toggletip"));
    const trigger = getComputedStyle(part(heading, ".info-tip"));
    const added = px(tip.marginInlineStart) + px(trigger.width);
    expect(added).toBeGreaterThanOrEqual(0);
    // E não sobra: o ⓘ ocupa o lugar que o título guardou, depois do vão.
    expect(added).toBeLessThan(1);
    expect(px(title.paddingInlineEnd)).toBeGreaterThan(px(trigger.width));
    expect(title.display).toBe("inline");
  });

  it("a caixa do ⓘ é a do ícone com o recheio, e o alvo de toque chega a 44 px", () => {
    const { container } = render(<Panel title="O dia" info="dica" />);
    const trigger = part(container, ".info-tip");
    const style = getComputedStyle(trigger);
    const icon = Number(part(trigger, "svg").getAttribute("width"));
    expect(px(style.width)).toBe(icon + px(style.paddingLeft) + px(style.paddingRight));
    // O alvo é o `::after`, que passa da caixa dos quatro lados.
    const inset = /\.info-tip::after \{[^}]*inset: ([^;]+);/.exec(css)?.[1] ?? "";
    const token = (name: string) => new RegExp(`${name}: ([^;]+);`).exec(css)?.[1] ?? "";
    expect(px(style.width) - 2 * px(inset.replace(/var\((--[\w-]+)\)/g, (_match, name: string) => token(name)))).toBe(44);
  });
});
