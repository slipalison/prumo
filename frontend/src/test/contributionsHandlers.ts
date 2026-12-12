import { http, HttpResponse, type HttpHandler } from "msw";
import type { ContributionReference } from "../api/contributionsTypes";
import { objectiveName } from "../lib/objectives";
import { QUOTES_AT } from "./fixtures";
import { daysOfRequest, entriesOfRequest, overviewOf, type ContributionSources, type FakeContext } from "./contributionsFake";
import { validationProblem } from "./sortQuery";

/*
 * As rotas de Carteira › Aportes no banco falso (docs/api.md § Aportes do
 * livro). As contas moram em `contributionsFake.ts` e leem o livro de cada
 * carteira: lançar uma compra no teste já muda a página.
 */

const DEFAULT_TODAY = QUOTES_AT.slice(0, 10);

/** Os pedidos que chegaram (para o teste conferir filtros e ordem). */
export const contributionRequests: URL[] = [];

let context: FakeContext = { today: DEFAULT_TODAY, references: [] };

/** O dia de hoje do servidor e as referências dos objetivos (o padrão: nenhum objetivo). */
export function setContributionsContext(next: Partial<FakeContext>) {
  context = { ...context, ...next };
}

export function resetContributions() {
  context = { today: DEFAULT_TODAY, references: [] };
  contributionRequests.length = 0;
}

/**
 * Uma referência de objetivo (o teste e a demonstração), como o servidor manda:
 * com o nome pronto pelo tipo e a classe (a renda "todo mês" passa o `label`).
 */
export function objectiveReference(objectiveId: string, monthly: number | null, overrides: Partial<ContributionReference> = {}): ContributionReference {
  const reference: Omit<ContributionReference, "label"> = {
    kind: "objective_need",
    objective_id: objectiveId,
    objective_kind: "net_worth",
    asset_class: null,
    target: 1_000_000,
    monthly,
    deadline: "2036-12",
    already_enough: false,
    reason: monthly === null ? "out_of_reach" : null,
    ...overrides,
  };
  return { ...reference, label: overrides.label ?? objectiveName({ kind: reference.objective_kind, asset_class: reference.asset_class }) };
}

function answer<T extends object>(result: T | { error: string }) {
  return "error" in result ? validationProblem(result.error) : HttpResponse.json(result);
}

export function contributionsHandlers(sourcesOf: (request: Request) => ContributionSources): HttpHandler[] {
  const read = (request: Request) => {
    const url = new URL(request.url);
    contributionRequests.push(url);
    return url.searchParams;
  };
  return [
    http.get("/api/v1/contributions/overview", ({ request }) => answer(overviewOf(sourcesOf(request), read(request), context))),
    http.get("/api/v1/contributions/days", ({ request }) => answer(daysOfRequest(sourcesOf(request), read(request), context))),
    http.get("/api/v1/contributions/entries", ({ request }) => answer(entriesOfRequest(sourcesOf(request), read(request), context))),
  ];
}
