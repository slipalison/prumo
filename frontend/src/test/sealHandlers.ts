import { http, HttpResponse, type HttpHandler } from "msw";
import type { SealPatch } from "../api/sealTypes";
import { fakeSeal, fakeSealSettings, patchSeal, resetSealFake } from "./sealFake";

/*
 * As rotas do Selo Prumo no banco falso (docs/selo.md, "API"), com o que o
 * teste precisa conferir: cada pedido que chegou e as falhas pedidas.
 */

type SealRequests = {
  /** Os símbolos de cada `POST /seals`, na ordem de chegada. */
  many: string[][];
  one: string[];
  patches: SealPatch[];
};

export const sealRequests: SealRequests = { many: [], one: [], patches: [] };

const HEALTHY = { read: false, settings: false, save: false };
const failing = { ...HEALTHY };

/** Faz falhar a leitura dos selos, a dos ajustes ou a gravação (500, até `resetSeal`). */
export function failSeal(over: Partial<typeof failing>) {
  Object.assign(failing, over);
}

export function resetSeal() {
  resetSealFake();
  sealRequests.many = [];
  sealRequests.one = [];
  sealRequests.patches = [];
  Object.assign(failing, HEALTHY);
}

const problem = (status: number, code: string, detail: string) => HttpResponse.json({ code, title: "", detail, status }, { status });

export const sealHandlers: HttpHandler[] = [
  http.get("/api/v1/seal/settings", () => (failing.settings ? problem(500, "internal", "falha") : HttpResponse.json(fakeSealSettings()))),
  http.patch("/api/v1/seal/settings", async ({ request }) => {
    const patch = (await request.json()) as SealPatch;
    sealRequests.patches.push(patch);
    if (failing.save) return problem(500, "internal", "falha");
    const refusal = patchSeal(patch);
    return refusal ? problem(422, "validation_failed", refusal) : HttpResponse.json(fakeSealSettings());
  }),
  http.post("/api/v1/seals", async ({ request }) => {
    const { symbols } = (await request.json()) as { symbols: string[] };
    sealRequests.many.push(symbols);
    if (failing.read) return problem(500, "internal", "falha");
    if (symbols.length === 0 || symbols.length > 200) return problem(422, "validation_failed", "De 1 a 200 símbolos.");
    const seals = symbols.map(fakeSeal);
    return HttpResponse.json({ computed_at: "2026-12-22T21:00:00Z", seals: Object.fromEntries(seals.map((seal) => [seal.symbol, seal])) });
  }),
  http.get("/api/v1/seals/:symbol", ({ params }) => {
    const symbol = String(params.symbol).toUpperCase();
    sealRequests.one.push(symbol);
    return failing.read ? problem(500, "internal", "falha") : HttpResponse.json(fakeSeal(symbol));
  }),
];
