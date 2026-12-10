import { http, HttpResponse, type HttpHandler } from "msw";
import type { IconEntry } from "../api/iconsTypes";

/*
 * Logos fictícios da demonstração, um de cada encaixe: o da B3 com fundo
 * próprio até a borda (`bleed`, como todo SVG da brapi), o dos EUA
 * transparente numa placa (`inset`, clara para marca escura e escura para
 * marca clara). Desenhos geométricos sem marca de ninguém; os outros ativos
 * ficam com as iniciais na cor da classe.
 */
const LOGOS: Record<string, { entry: IconEntry; svg: string }> = {
  FORT3: {
    entry: { symbol: "FORT3", version: "demo1", fit: "bleed", plate: null },
    svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 56 56"><rect width="56" height="56" fill="#1F4E79"/><path d="M14 40V16h28v7H22v4h16v6H22v7z" fill="#F4F1EA"/></svg>',
  },
  TIJO11: {
    entry: { symbol: "TIJO11", version: "demo1", fit: "bleed", plate: null },
    svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 56 56"><rect width="56" height="56" fill="#8A3B12"/><path d="M12 38h32v4H12zm4-8h10v6H16zm14 0h10v6H30zm-7-8h10v6H23z" fill="#F7E7D6"/></svg>',
  },
  XMPL: {
    entry: { symbol: "XMPL", version: "demo1", fit: "inset", plate: "light" },
    svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 56 56"><circle cx="28" cy="28" r="22" fill="#14213D"/><path d="M19 19l18 18M37 19L19 37" stroke="#FCA311" stroke-width="5" stroke-linecap="round"/></svg>',
  },
  XREIT: {
    entry: { symbol: "XREIT", version: "demo1", fit: "inset", plate: "dark" },
    svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 56 56"><path d="M8 46V24L28 10l20 14v22H34V32H22v14z" fill="#E9F1F7"/></svg>',
  },
};

export const demoIconsHandlers: HttpHandler[] = [
  http.get("/api/v1/icons", () => HttpResponse.json({ icons: Object.values(LOGOS).map((logo) => logo.entry) })),
  http.get("/api/v1/icons/:symbol", ({ params }) => {
    const logo = LOGOS[String(params.symbol)];
    return logo ? new HttpResponse(logo.svg, { headers: { "Content-Type": "image/svg+xml" } }) : new HttpResponse(null, { status: 404 });
  }),
];
