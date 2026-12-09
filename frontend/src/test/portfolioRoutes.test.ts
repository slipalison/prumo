import { describe, expect, it } from "vitest";
import source from "../../../backend/src/http/portfolios.rs?raw";
import { ALL_ROUTES, allowedInAll, isPersonPath, PENDING_ALL_ROUTES, PENDING_PERSON_ROUTES, PERSON_ROUTES } from "./portfolioRoutes";

/** O corpo de `pub const NAME: … = &[ … ];` no arquivo do servidor. */
function constBody(name: string): string {
  const start = source.indexOf(`pub const ${name}`);
  if (start < 0) throw new Error(`${name} sumiu de portfolios.rs`);
  const open = source.indexOf("&[", start);
  const close = source.indexOf("];", open);
  return source.slice(open + 2, close);
}

const quoted = (text: string) => [...text.matchAll(/"([^"]+)"/g)].map((m) => m[1]);

describe("listas de rota do servidor", () => {
  it("as rotas da pessoa são as do servidor, mais as que ele ainda vai ganhar", () => {
    expect(PERSON_ROUTES).toEqual(quoted(constBody("PERSON_ROUTES")));
    // Rota pendente que o servidor já ganhou sai da lista de pendentes.
    for (const route of PENDING_PERSON_ROUTES) expect(PERSON_ROUTES).not.toContain(route);
  });

  it("as rotas de \"Todas\" são as do servidor, com o método", () => {
    const pairs = [...constBody("ALL_ROUTES").matchAll(/\("([A-Z]+)",\s*"([^"]+)"\)/g)].map((m) => [m[1], m[2]]);
    expect(ALL_ROUTES).toEqual(pairs);
    // Rota pendente que o servidor já ganhou sai da lista de pendentes.
    for (const [method, route] of PENDING_ALL_ROUTES) expect(pairs).not.toContainEqual([method, route]);
  });

  it("casa caminho com parâmetro e o HEAD vale como GET", () => {
    expect(isPersonPath("/checklists/stocks/questions")).toBe(true);
    expect(isPersonPath("/market/assets/ITSA4")).toBe(true);
    expect(isPersonPath("/compare")).toBe(true);
    expect(isPersonPath("/compare/returns")).toBe(false);
    expect(isPersonPath("/assets/a-1")).toBe(false);
    expect(allowedInAll("HEAD", "/portfolio")).toBe(true);
    expect(allowedInAll("GET", "/assets/a-1/references")).toBe(true);
    expect(allowedInAll("POST", "/transactions")).toBe(false);
    expect(allowedInAll("GET", "/settings/allocation")).toBe(false);
  });
});
