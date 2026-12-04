import { request } from "./client";
import { scoped } from "./scope";
import type {
  CreateObjectiveRequest,
  ImpactItem,
  ImpactResponse,
  NeedResponse,
  Objective,
  ObjectivesResponse,
  UpdateObjectiveRequest,
} from "./objectivesTypes";

/**
 * As chaves do cache. Moram aqui (e não em `objectivesQueries`) porque a
 * Renda também invalida os objetivos: a meta de renda é um deles.
 */
export const objectivesKeys = {
  all: ["objectives"] as const,
  list: ["objectives", "list"] as const,
  impact: (items: ImpactItem[]) => ["objectives", "impact", items] as const,
  need: (id: string, deadline: string | null) => ["objectives", "need", id, deadline] as const,
};

/** `?deadline=AAAA-MM` do "só para ver"; nada sem ele (vale o prazo guardado). */
function deadlineQuery(deadline: string | null): string {
  return deadline ? `?deadline=${encodeURIComponent(deadline)}` : "";
}

export const objectivesApi = {
  list: () => request<ObjectivesResponse>("GET", scoped("/objectives")),
  create: (body: CreateObjectiveRequest) => request<Objective>("POST", scoped("/objectives"), body),
  update: (id: string, body: UpdateObjectiveRequest) =>
    request<Objective>("PATCH", scoped(`/objectives/${encodeURIComponent(id)}`), body),
  remove: (id: string) => request<undefined>("DELETE", scoped(`/objectives/${encodeURIComponent(id)}`)),
  impact: (items: ImpactItem[]) => request<ImpactResponse>("POST", scoped("/objectives/impact"), { items }),
  /** O aporte para o prazo; `deadline` (`AAAA-MM`) faz a conta "só para ver", sem gravar. */
  need: (id: string, deadline: string | null) =>
    request<NeedResponse>(
      "GET",
      scoped(`/objectives/${encodeURIComponent(id)}/need${deadlineQuery(deadline)}`),
    ),
};
