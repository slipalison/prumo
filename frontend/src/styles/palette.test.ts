import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { CHART, DURATION, STAGGER, STAGGER_MAX, chartDraw, chartGrow, listItem, popoverMotion, sheetMotion, staggerDelay, toastMotion } from "../lib/motion";

/*
 * A paleta conferida por conta, não por olho (docs/design.md, "Cor"): os pares
 * que importam — texto, marca de gráfico, borda de campo e anel de foco sobre
 * cada superfície — e a distância entre as cores que não podem se confundir.
 */

// O caminho vai por variável: com o texto fixo, o Vite trocaria o `new URL` por um endereço de recurso.
const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const tokens = read("./tokens.css");

function block(css: string, selector: string): string {
  const start = css.indexOf(`${selector} {`);
  expect(start, selector).toBeGreaterThanOrEqual(0);
  return css.slice(start, css.indexOf("}", start));
}

function declared(body: string): Map<string, string> {
  return new Map([...body.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((found) => [found[1] ?? "", (found[2] ?? "").trim()]));
}

type Rgb = [number, number, number];

function parseColor(color: string): { rgb: Rgb; alpha: number } {
  const hex = /^#([0-9a-f]{6})$/i.exec(color);
  if (hex?.[1]) {
    const h = hex[1];
    return { rgb: [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb, alpha: 1 };
  }
  const rgba = /^rgba\((\d+),\s*(\d+),\s*(\d+),\s*([\d.]+)\)$/.exec(color);
  if (rgba) return { rgb: [Number(rgba[1]), Number(rgba[2]), Number(rgba[3])], alpha: Number(rgba[4]) };
  throw new Error(`cor que o teste não lê: ${color}`);
}

const linear = (channel: number) => {
  const v = channel / 255;
  return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
};

function luminance([r, g, b]: Rgb): number {
  return 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
}

function contrast(a: Rgb, b: Rgb): number {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return ((light ?? 0) + 0.05) / ((dark ?? 0) + 0.05);
}

/** A cor em OKLab: a distância entre duas cores aqui acompanha a diferença que o olho vê. */
function oklab([r, g, b]: Rgb): Rgb {
  const [lr, lg, lb] = [linear(r), linear(g), linear(b)];
  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function distance(a: Rgb, b: Rgb): number {
  const [x, y] = [oklab(a), oklab(b)];
  return Math.hypot(x[0] - y[0], x[1] - y[1], x[2] - y[2]);
}

const dark = declared(block(tokens, ":root"));
/** O claro só redefine as cores: o resto herda do `:root`. */
const light = new Map([...dark, ...declared(block(tokens, '[data-theme="light"]'))]);
const THEMES = [
  { name: "escuro", vars: dark },
  { name: "claro", vars: light },
];

function color(vars: Map<string, string>, name: string): Rgb {
  const value = vars.get(name);
  expect(value, name).toBeDefined();
  return parseColor(value ?? "").rgb;
}

/** Uma superfície translúcida pousada sobre o fundo da página. */
function surface(vars: Map<string, string>, name: string): Rgb {
  const top = parseColor(vars.get(name) ?? "");
  const base = color(vars, "--bg");
  return top.rgb.map((c, i) => c * top.alpha + (base[i] ?? 0) * (1 - top.alpha)) as Rgb;
}

/** Camadas translúcidas pousadas uma sobre a outra, a partir do fundo da página. */
function stacked(vars: Map<string, string>, layers: readonly string[]): Rgb {
  return layers.reduce<Rgb>((under, name) => {
    const top = parseColor(vars.get(name) ?? "");
    return top.rgb.map((c, i) => c * top.alpha + (under[i] ?? 0) * (1 - top.alpha)) as Rgb;
  }, color(vars, "--bg"));
}

/** Onde uma marca ou um campo pousa: a página, o vidro do painel e o painel opaco. */
const SURFACES = ["--surface", "--surface-strong", "--surface-popover"];
const CLASSES = ["--c-br_stocks", "--c-br_reits", "--c-intl_stocks", "--c-us_reits", "--c-crypto", "--c-fixed_income", "--c-intl_fixed_income"];
const CATEGORIES = ["--cat-1", "--cat-2", "--cat-3", "--cat-4", "--cat-5", "--cat-6", "--cat-7"];

describe("marcas de gráfico sobre as superfícies (3:1, nos dois temas)", () => {
  for (const theme of THEMES) {
    it(`cor de classe e de categoria no tema ${theme.name}`, () => {
      for (const name of [...CLASSES, ...CATEGORIES, "--cat-other", "--cat-none"]) {
        for (const on of SURFACES) {
          expect(contrast(color(theme.vars, name), surface(theme.vars, on)), `${name} sobre ${on}`).toBeGreaterThanOrEqual(3);
        }
      }
    });

    it(`série de gráfico sobre o vidro do painel no tema ${theme.name}`, () => {
      for (const name of ["--series-portfolio", "--series-cdi", "--series-ipca", "--series-ibov", "--series-ifix", "--series-context"]) {
        expect(contrast(color(theme.vars, name), surface(theme.vars, "--surface")), name).toBeGreaterThanOrEqual(3);
      }
    });
  }
});

describe("componentes (3:1, nos dois temas)", () => {
  for (const theme of THEMES) {
    it(`o anel de foco aparece sobre a página e sobre cada superfície no tema ${theme.name}`, () => {
      const ring = color(theme.vars, "--focus-ring");
      expect(contrast(ring, color(theme.vars, "--bg")), "--bg").toBeGreaterThanOrEqual(3);
      for (const on of SURFACES) expect(contrast(ring, surface(theme.vars, on)), on).toBeGreaterThanOrEqual(3);
    });

    it(`a borda do campo se distingue da superfície onde ele está no tema ${theme.name}`, () => {
      const border = color(theme.vars, "--border-field");
      for (const on of SURFACES) expect(contrast(border, surface(theme.vars, on)), on).toBeGreaterThanOrEqual(3);
    });

    it(`a tinta do botão principal se lê em todo o degradê dourado no tema ${theme.name}`, () => {
      const ink = color(theme.vars, "--gold-ink");
      for (const stop of ["--gold-1", "--gold", "--gold-2"]) {
        expect(contrast(ink, color(theme.vars, stop)), stop).toBeGreaterThanOrEqual(4.5);
      }
    });
  }
});

describe("a resposta marcada do Sim e Não (styles/portfolio.css), 4,5:1 nos dois temas", () => {
  // A pílula escolhida pousa no botão neutro do segmentado (`--surface-raised`),
  // dentro do trilho afundado, num painel ou numa folha. A tinta vem do CSS de
  // verdade: com a tinta escura do dourado, o "Sim" escolhido sumia no escuro.
  const portfolioCss = read("./portfolio.css");
  const ink = /color:\s*var\((--[\w-]+)\)/.exec(block(portfolioCss, ".answer__pills .answer__pill.is-active"))?.[1] ?? "";

  it("a tinta é um token", () => {
    expect(ink).toMatch(/^--/);
  });

  for (const theme of THEMES) {
    it(`o texto da pílula escolhida sobre o botão, no painel e na folha, no tema ${theme.name}`, () => {
      for (const base of ["--surface-strong", "--surface-popover"]) {
        const knob = stacked(theme.vars, [base, "--surface-sunken", "--surface-raised"]);
        expect(contrast(color(theme.vars, ink), knob), `${ink} sobre o botão em ${base}`).toBeGreaterThanOrEqual(4.5);
      }
    });
  }
});

describe("cores que não podem se confundir", () => {
  // O dourado é a carteira e a mensagem: nenhuma classe e nenhuma categoria pode
  // parecer com ele (antes, os Fundos Imobiliários e a segunda categoria eram
  // quase o mesmo dourado). 0,08 em OKLab é uma diferença que se vê lado a lado.
  for (const theme of THEMES) {
    it(`a série da carteira não se confunde com classe nem com categoria no tema ${theme.name}`, () => {
      const message = color(theme.vars, "--series-portfolio");
      for (const name of [...CLASSES, ...CATEGORIES]) {
        expect(distance(message, color(theme.vars, name)), name).toBeGreaterThanOrEqual(0.08);
      }
    });

    it(`as classes se distinguem entre si no tema ${theme.name}`, () => {
      for (const [i, a] of CLASSES.entries()) {
        for (const b of CLASSES.slice(i + 1)) {
          expect(distance(color(theme.vars, a), color(theme.vars, b)), `${a} × ${b}`).toBeGreaterThanOrEqual(0.06);
        }
      }
    });

    it(`as categorias se distinguem entre si no tema ${theme.name}`, () => {
      for (const [i, a] of CATEGORIES.entries()) {
        for (const b of CATEGORIES.slice(i + 1)) {
          expect(distance(color(theme.vars, a), color(theme.vars, b)), `${a} × ${b}`).toBeGreaterThanOrEqual(0.06);
        }
      }
    });
  }

  // O selo "a ver" e o ícone de atenção usam o âmbar de aviso: ele não pode
  // parecer o dourado do dinheiro nem o vermelho do erro.
  for (const theme of THEMES) {
    it(`o âmbar de aviso se afasta do dourado e do vermelho no tema ${theme.name}`, () => {
      const warning = color(theme.vars, "--warning");
      for (const name of ["--gold", "--gold-text", "--danger"]) {
        expect(distance(warning, color(theme.vars, name)), name).toBeGreaterThanOrEqual(0.08);
      }
    });
  }

  it("no escuro, o dourado da interface também se afasta das classes e das categorias", () => {
    const gold = color(dark, "--gold");
    for (const name of [...CLASSES, ...CATEGORIES]) expect(distance(gold, color(dark, name)), name).toBeGreaterThanOrEqual(0.08);
  });
});

describe("as cinco cores do comparador (features/compare/compare.css)", () => {
  // Os ativos comparados têm cor própria (o assunto da tela): cada uma passa
  // de 3:1 sobre as superfícies, se distingue das outras quatro e das linhas
  // de referência que dividem o desenho com elas (a carteira, o CDI e o
  // Ibovespa, que é o cinza de contexto). Moram no CSS da tela, não em
  // tokens.css, e por isso o teste lê os dois arquivos.
  const compareCss = read("../features/compare/compare.css");
  const ASSETS = ["--cmp-1", "--cmp-2", "--cmp-3", "--cmp-4", "--cmp-5"];
  const compareThemes = [
    { name: "escuro", vars: new Map([...dark, ...declared(block(compareCss, ":root"))]) },
    { name: "claro", vars: new Map([...light, ...declared(block(compareCss, '[data-theme="light"]'))]) },
  ];

  it("o tema do sistema claro repete o claro, cor por cor", () => {
    const system = declared(block(compareCss, ":root:not([data-theme])"));
    const explicit = declared(block(compareCss, '[data-theme="light"]'));
    expect([...system]).toEqual([...explicit]);
  });

  for (const theme of compareThemes) {
    it(`cada ativo sobre as superfícies (3:1) no tema ${theme.name}`, () => {
      for (const name of ASSETS) {
        for (const on of SURFACES) {
          expect(contrast(color(theme.vars, name), surface(theme.vars, on)), `${name} sobre ${on}`).toBeGreaterThanOrEqual(3);
        }
      }
    });

    it(`os ativos se distinguem entre si e das referências no tema ${theme.name}`, () => {
      for (const [i, a] of ASSETS.entries()) {
        for (const b of [...ASSETS.slice(i + 1), "--series-portfolio", "--series-cdi", "--series-context"]) {
          expect(distance(color(theme.vars, a), color(theme.vars, b)), `${a} × ${b}`).toBeGreaterThanOrEqual(0.06);
        }
      }
    });
  }
});

describe("as cores dos eventos da Agenda (styles/agenda.css)", () => {
  // Cada tipo de evento tem cor própria (o ponto do calendário, a borda do
  // filtro), sempre com o nome escrito ao lado: marca, 3:1 sobre as
  // superfícies. "Corte" e "aumento" são texto do selo: 4,5:1.
  const agendaCss = read("./agenda.css");
  // Um token que aponta para outro (`var(--gold)`) vale a cor do outro.
  const resolve = (vars: Map<string, string>) =>
    new Map(
      [...vars].map(([name, value]) => {
        const ref = /^var\((--[\w-]+)\)$/.exec(value)?.[1];
        return [name, ref ? (vars.get(ref) ?? value) : value] as const;
      }),
    );
  const agendaThemes = [
    { name: "escuro", vars: resolve(new Map([...dark, ...declared(block(agendaCss, ":root"))])) },
    { name: "claro", vars: resolve(new Map([...light, ...declared(block(agendaCss, ":root")), ...declared(block(agendaCss, '[data-theme="light"]'))])) },
  ];
  const MARKS = ["--agenda-income_record", "--agenda-income_payment", "--agenda-unusual_income", "--agenda-results", "--agenda-material_fact", "--agenda-notice", "--agenda-maturity", "--agenda-market_closed"];

  it("o tema do sistema claro repete o claro, cor por cor", () => {
    const system = declared(block(agendaCss.slice(agendaCss.indexOf("@media (prefers-color-scheme: light)")), ":root:not([data-theme])"));
    expect([...system]).toEqual([...declared(block(agendaCss, '[data-theme="light"]'))]);
  });

  for (const theme of agendaThemes) {
    it(`o ponto de cada tipo de evento sobre as superfícies (3:1) no tema ${theme.name}`, () => {
      for (const name of MARKS) {
        for (const on of SURFACES) expect(contrast(color(theme.vars, name), surface(theme.vars, on)), `${name} sobre ${on}`).toBeGreaterThanOrEqual(3);
      }
    });

    it(`o texto de corte e de aumento (4,5:1) no tema ${theme.name}`, () => {
      for (const name of ["--agenda-cut", "--agenda-increase"]) {
        for (const on of SURFACES) expect(contrast(color(theme.vars, name), surface(theme.vars, on)), `${name} sobre ${on}`).toBeGreaterThanOrEqual(4.5);
      }
    });
  }
});

describe("movimento: cascata e entrada de gráfico", () => {
  const ms = (seconds: number) => `${Math.round(seconds * 1000)}ms`;

  it("o CSS e o motion usam os mesmos números de gráfico e de cascata", () => {
    expect(dark.get("--chart-dur-draw")).toBe(ms(CHART.draw));
    expect(dark.get("--chart-dur-grow")).toBe(ms(CHART.grow));
    expect(dark.get("--chart-dur-pop")).toBe(ms(CHART.pop));
    expect(dark.get("--stagger")).toBe(ms(STAGGER));
    expect(dark.get("--stagger-max")).toBe(String(STAGGER_MAX));
  });

  it("a cascata tem teto: do nono item em diante todos entram juntos", () => {
    expect(staggerDelay(0)).toBe(0);
    expect(staggerDelay(3)).toBeCloseTo(3 * STAGGER);
    expect(staggerDelay(200)).toBeCloseTo(STAGGER_MAX * STAGGER);
    expect(staggerDelay(-2)).toBe(0);
    expect(staggerDelay(2, 0.1)).toBeCloseTo(0.1 + 2 * STAGGER);
    expect(STAGGER_MAX * STAGGER).toBeLessThanOrEqual(0.3);
  });

  it("a entrada de um gráfico, com a cascata inteira, termina em até 0,75 s", () => {
    const longest = Math.max(...Object.values(CHART)) + STAGGER_MAX * STAGGER;
    expect(longest).toBeLessThanOrEqual(0.75);
    // E cada desenho sozinho fica em até meio segundo.
    for (const seconds of Object.values(CHART)) expect(seconds).toBeLessThanOrEqual(0.5);
  });

  it("as transições de gráfico e de lista saem dos tokens", () => {
    expect(chartDraw()).toMatchObject({ duration: CHART.draw, delay: 0 });
    expect(chartDraw(2).delay).toBeCloseTo(2 * STAGGER);
    expect(chartGrow(1, 0.1)).toMatchObject({ duration: CHART.grow });
    expect(chartGrow(1, 0.1).delay).toBeCloseTo(0.1 + STAGGER);
    expect(listItem(4).transition.delay).toBeCloseTo(4 * STAGGER);
    expect(listItem(0).transition.duration).toBe(DURATION.base);
  });

  it("o que sai de cena sai mais rápido do que entrou", () => {
    for (const preset of [sheetMotion, popoverMotion, toastMotion]) {
      expect(preset.exit.transition.duration).toBeLessThanOrEqual(DURATION.fast);
      expect(preset.exit.opacity).toBe(0);
      expect(preset.animate.opacity).toBe(1);
    }
  });
});
