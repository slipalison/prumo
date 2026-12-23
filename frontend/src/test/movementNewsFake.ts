import type { MovementDocument, MovementHeadline, MovementNews, NewsScope, NewsWindow } from "../api/movementTypes";
import { paperOf, shiftSession } from "./movementFake";

/*
 * As manchetes e os comunicados do banco falso, perto de um pregão: veículos,
 * empresas e títulos inventados, com o endereço de exemplo.
 */

export type NewsMode = "ready" | "none" | "many" | "searching" | "documents-searching" | "failed" | "old";

const OUTLETS = ["Jornal Fictício", "Portal Fictício", "Agência de Exemplo", "Diário Inventado"];

const capital = (name: string) => name.toLowerCase().replace(/(^|\s)\p{L}/gu, (letter) => letter.toUpperCase());

function headline(title: string, session: string, distance: number, symbol: string, index: number): MovementHeadline {
  const day = distance === 0 ? session : shiftSession(session, distance);
  const hour = String(9 + (index % 9)).padStart(2, "0");
  return {
    title,
    outlet: OUTLETS[index % OUTLETS.length] ?? "",
    url: `https://example.com/noticia-${symbol.toLowerCase()}-${index + 1}`,
    published_at: `${day}T${hour}:${index % 2 === 0 ? "40" : "05"}:00-03:00`,
    symbols: [symbol],
    sessions_from: distance,
  };
}

/** Da mais perto do pregão para a mais longe, como o servidor manda; no mesmo passo, o dia antes do depois. */
function nearestFirst<T extends { sessions_from: number }>(items: readonly T[]): T[] {
  return [...items].sort((a, b) => Math.abs(a.sessions_from) - Math.abs(b.sessions_from) || a.sessions_from - b.sessions_from);
}

/** Nos últimos 30 dias, do mais novo para o mais velho. */
const newestFirst = <T extends { sessions_from: number }>(items: readonly T[]): T[] => [...items].sort((a, b) => b.sessions_from - a.sessions_from);

function assetHeadlines(symbol: string, session: string, many: boolean): MovementHeadline[] {
  const company = capital(paperOf(symbol).name);
  const titles = [`${company} muda a data da reunião com investidores`, `${company} (${symbol}) anuncia novo diretor financeiro`, `O que muda para ${company} com a nova tarifa`];
  // A segunda manchete da BETA3 veio sem o veículo, como a fonte às vezes manda.
  const outletOf = (item: MovementHeadline, index: number) => (symbol === "BETA3" && index === 1 ? null : item.outlet);
  if (!many) {
    return titles.slice(0, 2).map((title, index) => {
      const item = headline(title, session, index === 0 ? 0 : -1, symbol, index);
      return { ...item, outlet: outletOf(item, index) };
    });
  }
  return Array.from({ length: 22 }, (_, index) => headline(`${titles[index % titles.length] ?? ""} · parte ${index + 1}`, session, (index % 5) - 1, symbol, index));
}

function sectorHeadlines(peers: readonly string[], session: string, many: boolean): MovementHeadline[] {
  return peers.slice(0, many ? 5 : 2).map((peer, index) => headline(`${capital(paperOf(peer).name)} fecha contrato de fornecimento`, session, -1 + index, peer, index));
}

function companyDocuments(symbol: string, session: string, many: boolean): MovementDocument[] {
  const issuer = capital(paperOf(symbol).name);
  const base = { symbol, issuer, is_clarification: false };
  const list: MovementDocument[] = [
    { ...base, date: session, sessions_from: 0, type: "material_fact", title: "Fato relevante", subject: "Mudança na diretoria", url: `https://example.com/doc-${symbol.toLowerCase()}-1` },
  ];
  if (!many) return list;
  return [
    ...list,
    { ...base, date: shiftSession(session, 1), sessions_from: 1, type: "market_notice", title: "Comunicado ao mercado", subject: "Esclarecimento sobre oscilação atípica", url: `https://example.com/doc-${symbol.toLowerCase()}-2`, is_clarification: true },
    { ...base, date: shiftSession(session, -1), sessions_from: -1, type: "meeting", title: null, subject: "Edital de convocação", url: null },
  ];
}

function sectorDocuments(peers: readonly string[], session: string, many: boolean): MovementDocument[] {
  if (!many) return [];
  return Array.from({ length: 14 }, (_, index) => {
    const peer = peers[index % peers.length] ?? "";
    const distance = (index % 4) - 1;
    return {
      date: distance === 0 ? session : shiftSession(session, distance),
      sessions_from: distance,
      type: index % 3 === 0 ? ("results" as const) : ("material_fact" as const),
      title: index % 3 === 0 ? "Resultado do trimestre" : "Fato relevante",
      subject: index % 3 === 0 ? "3º trimestre de 2026" : "Aquisição de participação",
      symbol: peer,
      issuer: capital(paperOf(peer).name),
      url: `https://example.com/doc-${peer.toLowerCase()}-${index}`,
      is_clarification: false,
    };
  });
}

/** Os cinco papéis do setor que a busca consulta. */
function peersOf(symbol: string): string[] {
  const { group, sector } = paperOf(symbol);
  if (sector === null) return [];
  return group === "funds" ? ["HIBR11", "FOFS11", "PAPL11"].filter((peer) => peer !== symbol) : ["AERF3", "CURT3", "ALFA4", "GAMA11", "DELT3"].filter((peer) => peer !== symbol);
}

export type NewsRequest = { symbol: string; session: string; scope: NewsScope; window: NewsWindow };

/** A resposta de `GET /market/assets/{symbol}/movement/news`. */
export function fakeMovementNews({ symbol, session, scope, window }: NewsRequest, mode: NewsMode): MovementNews {
  const fund = paperOf(symbol).group === "funds";
  const many = mode === "many";
  const peers = scope === "sector" ? peersOf(symbol) : [];
  const silent = mode === "none" || mode === "old" || mode === "searching" || mode === "failed";
  const ordered = <T extends { sessions_from: number }>(items: readonly T[]) => (window === "near" ? nearestFirst(items) : newestFirst(items));
  const headlines = ordered(scope === "sector" ? sectorHeadlines(peers, session, many) : assetHeadlines(symbol, session, many));
  const documents = ordered(scope === "sector" ? sectorDocuments(peers, session, many) : companyDocuments(symbol, session, many));
  // O arquivo da CVM sai uma vez por semana: no dia a dia ele ainda não alcança o pregão.
  const reaches = mode === "none" || many;
  const through = shiftSession(session, reaches ? 3 : -1);
  return {
    from: window === "near" ? shiftSession(session, -1) : shiftSession(session, -20),
    to: shiftSession(session, 3),
    headlines: {
      status: statusOf(mode),
      kept_since: mode === "old" ? shiftSession(session, 6) : "2026-11-08",
      checked_at: "2026-12-23T09:30:00-03:00",
      peers,
      items: silent ? [] : headlines,
    },
    documents: {
      status: mode === "documents-searching" ? "searching" : "ready",
      source: fund ? "fundosnet" : "cvm",
      published_through: fund ? null : through,
      items: hasDocuments(mode, fund) ? documents.filter((doc) => many || doc.date <= through) : [],
    },
  };
}

/** O FII do dia a dia não tem comunicado perto do pregão; em busca, ninguém tem ainda. */
function hasDocuments(mode: NewsMode, fund: boolean): boolean {
  return mode === "many" || (!fund && mode !== "documents-searching");
}

function statusOf(mode: NewsMode): MovementNews["headlines"]["status"] {
  return mode === "searching" || mode === "failed" ? mode : "ready";
}
