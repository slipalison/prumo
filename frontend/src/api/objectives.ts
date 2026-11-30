import { request } from "./client";
import { scoped } from "./scope";
import type {
  CreateObjectiveRequest,
  ImpactItem,
  ImpactResponse,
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
};

export const objectivesApi = {
  list: () => request<ObjectivesResponse>("GET", scoped("/objectives")),
  create: (body: CreateObjectiveRequest) => request<Objective>("POST", scoped("/objectives"), body),
  update: (id: string, body: UpdateObjectiveRequest) =>
    request<Objective>("PATCH", scoped(`/objectives/${encodeURIComponent(id)}`), body),
  remove: (id: string) => request<undefined>("DELETE", scoped(`/objectives/${encodeURIComponent(id)}`)),
  impact: (items: ImpactItem[]) => request<ImpactResponse>("POST", scoped("/objectives/impact"), { items }),
};
