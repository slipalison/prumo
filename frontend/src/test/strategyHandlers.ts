import { http, HttpResponse, type HttpHandler } from "msw";
import type { Objective } from "../api/objectivesTypes";
import type { StrategyClassShare, StrategyParams } from "../api/strategyTypes";
import type { AssetClass } from "../api/types";
import { buildStrategies, exampleModel, type FakeModel } from "./strategyFake";
import { storedOf, toServer } from "./strategyWire";

/*
 * As rotas de estratégia do banco falso (`GET /objectives/{id}/strategies`,
 * `PUT`/`DELETE /objectives/{id}/strategy`, o prazo pelo `PATCH`). Os testes
 * montam o seu com `fakeStrategies`; o padrão serve o exemplo do § 4.0 da
 * proposta para qualquer objetivo.
 */

/** `br_reits:60,br_stocks:40` → as partes. */
export function parseMix(text: string | null): StrategyClassShare[] | null {
  if (!text) return null;
  return text.split(",").map((part) => {
    const [asset_class, share] = part.split(":");
    return { asset_class: asset_class as AssetClass, share: Number(share) };
  });
}

/** O que muda a conta, pela consulta: o prazo, o sob medida e as classes da cesta. */
function queryOf(url: URL) {
  return { deadline: url.searchParams.get("deadline"), mix: parseMix(url.searchParams.get("mix")), basket: parseMix(url.searchParams.get("basket")) };
}

export type FakeStrategies = {
  handlers: HttpHandler[];
  /** O modelo de cada objetivo, mudado pelas rotas (caminho guardado, prazo). */
  models: Map<string, FakeModel>;
  requests: Array<{ method: string; url: string; body: unknown }>;
};

/** Um banco de estratégias com um modelo por objetivo (o `id` do objetivo do modelo). */
export function fakeStrategies(models: FakeModel[], options: { fail?: boolean } = {}): FakeStrategies {
  const state: FakeStrategies = { handlers: [], models: new Map(models.map((m) => [m.objective.id, m])), requests: [] };
  state.handlers = [
    http.get("/api/v1/objectives/:id/strategies", ({ request, params }) => {
      state.requests.push({ method: "GET", url: request.url, body: null });
      if (options.fail) return HttpResponse.json({ code: "internal", status: 500, title: "Falhou" }, { status: 500 });
      const model = state.models.get(String(params.id));
      if (!model) return HttpResponse.json({ code: "not_found", status: 404 }, { status: 404 });
      const url = new URL(request.url);
      return HttpResponse.json(toServer(buildStrategies(model, queryOf(url))));
    }),
    http.put("/api/v1/objectives/:id/strategy", async ({ request, params }) => {
      const body = (await request.json()) as StrategyParams;
      state.requests.push({ method: "PUT", url: request.url, body });
      const model = state.models.get(String(params.id));
      if (model) model.chosen = body;
      return HttpResponse.json(storedOf(body, String(params.id)));
    }),
    http.delete("/api/v1/objectives/:id/strategy", ({ request, params }) => {
      state.requests.push({ method: "DELETE", url: request.url, body: null });
      const model = state.models.get(String(params.id));
      if (model) model.chosen = null;
      return new HttpResponse(null, { status: 204 });
    }),
  ];
  return state;
}

/**
 * O prazo guardado pelo `PATCH /objectives/{id}` (`target_date`, frente B),
 * para o fluxo "Guardar este prazo". Com a lista dos objetivos falsos, o
 * objetivo guardado ganha o prazo e volta inteiro, como no servidor.
 */
export function deadlineHandler(state: FakeStrategies, objectives?: { list: Objective[] }): HttpHandler {
  return http.patch("/api/v1/objectives/:id", async ({ request, params }) => {
    const body = (await request.json()) as { target_date?: string | null };
    state.requests.push({ method: "PATCH", url: request.url, body });
    const id = String(params.id);
    const model = state.models.get(id);
    if (model && body.target_date !== undefined) model.objective.saved_deadline = body.target_date;
    const index = objectives?.list.findIndex((o) => o.id === id) ?? -1;
    const current = objectives?.list[index];
    if (!objectives || !current) return HttpResponse.json({ id, target_date: model?.objective.saved_deadline ?? null });
    const next = { ...current, target_date: body.target_date ?? null };
    objectives.list[index] = next;
    return HttpResponse.json(next);
  });
}

/** Os objetivos com o prazo guardado de cada modelo, como o `GET /objectives` os traria. */
export function withDeadlines(objectives: readonly Objective[], models: readonly FakeModel[]): Objective[] {
  return objectives.map((o) => {
    const model = models.find((m) => m.objective.id === o.id);
    return model && o.target_date === undefined ? { ...o, target_date: model.objective.saved_deadline } : o;
  });
}

/** O padrão do banco falso: o exemplo do § 4.0 para qualquer objetivo, guardado por objetivo. */
const defaults = new Map<string, FakeModel>();

export function resetStrategies(): void {
  defaults.clear();
}

export const strategyHandlers: HttpHandler[] = [
  http.get("/api/v1/objectives/:id/strategies", ({ request, params }) => {
    const id = String(params.id);
    const model = defaults.get(id) ?? exampleModel({ id });
    defaults.set(id, model);
    const url = new URL(request.url);
    return HttpResponse.json(toServer(buildStrategies(model, queryOf(url))));
  }),
  http.put("/api/v1/objectives/:id/strategy", async ({ request, params }) => {
    const body = (await request.json()) as StrategyParams;
    const id = String(params.id);
    const model = defaults.get(id) ?? exampleModel({ id });
    model.chosen = body;
    defaults.set(id, model);
    return HttpResponse.json(storedOf(body, id));
  }),
  http.delete("/api/v1/objectives/:id/strategy", ({ params }) => {
    const model = defaults.get(String(params.id));
    if (model) model.chosen = null;
    return new HttpResponse(null, { status: 204 });
  }),
];
