import { screen, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import type { Diversification, Risk } from "../api/riskTypes";
import { renderApp } from "./render";
import { sampleDiversification } from "./riskHandlers";
import { server } from "./server";

/*
 * O que os testes das três páginas do Risco dividem: o servidor falso que
 * anota o que foi pedido, as três páginas com o endereço e a pergunta de cada
 * uma, e o que conferir em todas (o que se vê e se ouve, as marcas de termo).
 */

/** As três páginas do Risco, na ordem da subnavegação. */
export const RISK_PAGES = [
  { label: "Risco", path: "desempenho/risco", heading: "Sua carteira oscila mais que o Ibovespa?" },
  { label: "Risco: o que anda junto", path: "desempenho/risco-anda-junto", heading: "Seus ativos sobem e caem juntos?" },
  { label: "Risco: de onde vem", path: "desempenho/risco-de-onde-vem", heading: "De onde vem o risco da carteira?" },
] as const;

export type RiskPagePath = (typeof RISK_PAGES)[number]["path"];

/** Os caminhos pedidos ao servidor falso, na ordem (zerados a cada `serveRisk`). */
export const asked: string[] = [];

/** Responde `GET /risk` (por janela, se for função) e `GET /risk/diversification`, anotando os pedidos. */
export function serveRisk(
  risk: Risk | ((window: string) => Risk),
  diversification: Diversification | "error" = sampleDiversification(),
): void {
  asked.length = 0;
  server.use(
    http.get("/api/v1/risk", ({ request }) => {
      const url = new URL(request.url);
      asked.push(url.pathname + url.search);
      const window = url.searchParams.get("window") ?? "12m";
      return HttpResponse.json(typeof risk === "function" ? risk(window) : risk);
    }),
    http.get("/api/v1/risk/diversification", ({ request }) => {
      asked.push(new URL(request.url).pathname);
      return diversification === "error"
        ? HttpResponse.json({ code: "internal", title: "Erro", detail: "A conta falhou." }, { status: 500 })
        : HttpResponse.json(diversification);
    }),
  );
}

/** Abre uma das três páginas e espera a pergunta dela. */
export async function openRisk(path: RiskPagePath = "desempenho/risco") {
  const page = RISK_PAGES.find((one) => one.path === path) ?? RISK_PAGES[0];
  const rendered = renderApp(path);
  await screen.findByRole("heading", { level: 1, name: page.heading });
  return rendered;
}

/** A resposta da página, no resumo do cabeçalho; `null` quando ela não aparece. */
export function answer(): HTMLElement | null {
  return document.querySelector<HTMLElement>(".page-header__summary");
}

/** Tudo o que se vê e se ouve dentro de um bloco: o texto e os atributos que o leitor de tela lê no lugar dele. */
export function heardIn(root: HTMLElement): string[] {
  const heard = [root.textContent ?? ""];
  for (const element of root.querySelectorAll("*")) {
    for (const attribute of ["aria-label", "aria-valuetext", "title", "alt"]) {
      const value = element.getAttribute(attribute);
      if (value) heard.push(value);
    }
  }
  return heard;
}

/** As três linhas do "como ler" de um painel, pelo rótulo; a que não está na tela vem `null`. */
export function howToRead(panel: HTMLElement): { yours: string | null; measures: string | null; scale: string | null } {
  const list = panel.querySelector<HTMLElement>(".how-to-read");
  const line = (label: string) => {
    if (!list) return null;
    const term = within(list).queryByText(label, { selector: "dt" });
    return term?.nextElementSibling?.textContent ?? null;
  };
  return { yours: line("O seu número"), measures: line("O que mede"), scale: line("Como ler") };
}

/** Os termos do glossário marcados dentro de um bloco, pelo texto de cada marca. */
export function termsIn(block: HTMLElement): string[] {
  return [...block.querySelectorAll<HTMLElement>("button.term")].map((trigger) => trigger.textContent ?? "");
}

/**
 * Palavras de conselho ou de juízo que o Risco não pode usar (docs/design.md,
 * "Como ler": o Prumo informa, não recomenda): mandar fazer, dizer que é muito
 * ou pouco, bom ou ruim, seguro ou perigoso. "Pior momento" é a única exceção:
 * é o fundo da queda, não um juízo sobre o ativo.
 */
export const ADVICE =
  /(?<![\p{L}])(?:compr\p{L}*|vend\p{L}*|reduz\p{L}*|aument\p{L}*|diversifi(?:que|car|quem)|evit\p{L}*|dev(?:e|em|eria|eriam)|recomend\p{L}*|suger\p{L}*|sugest\p{L}*|alt[oa]s?|baix[oa]s?|demais|excess\p{L}*|exager\p{L}*|arrisc\p{L}*|perig\p{L}*|segur[oa]s?|saudáve(?:l|is)|ideal|ideais|bo(?:m|ns|a|as)|ruim|ruins|ótim\p{L}*|péssim\p{L}*|melhor(?:es)?|pior(?:es)?(?!\s+momento)|barat\p{L}*|car[oa]s?|oportunidade\p{L}*|cuidado|atenção|preocup\p{L}*|proteg\p{L}*|proteç\p{L}*)(?![\p{L}])/iu;
