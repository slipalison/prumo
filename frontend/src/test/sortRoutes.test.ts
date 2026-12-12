import { describe, expect, it } from "vitest";
import { scoped } from "../api/scope";
import type { IncomeEvent, IncomeKind } from "../api/incomeTypes";
import { cashRoute } from "./cashHandlers";
import { sampleCash, sampleEvent, serveIncomeEvents } from "./incomeHandlers";
import { server } from "./server";

/*
 * O banco falso ordena e recusa como o servidor (`domain::sorting`,
 * `http::sorting`, `http::income`): as mesmas mensagens, palavra por palavra,
 * o parâmetro desconhecido recusado (`deny_unknown_fields`), o tipo fora da
 * ordem fixa no fim e o mesmo empate. Dados FICTÍCIOS.
 */

type Refusal = { status: number; code?: string; detail?: string };

async function ask(path: string): Promise<Refusal> {
  const response = await fetch(`/api/v1${scoped(path)}`);
  const body = (await response.json()) as { code?: string; detail?: string };
  return response.ok ? { status: response.status } : { status: response.status, code: body.code, detail: body.detail };
}

async function ids(path: string): Promise<string[]> {
  const response = await fetch(`/api/v1${scoped(path)}`);
  return ((await response.json()) as IncomeEvent[]).map((event) => event.id);
}

describe("sort e direction no banco falso, como o servidor", () => {
  it.each(["/income", "/news", "/cash", "/contributions", "/contributions/days", "/contributions/entries"])("%s: as mensagens do servidor, e o sentido lido antes da chave", async (route) => {
    server.use(serveIncomeEvents([sampleEvent()]), cashRoute(sampleCash));
    expect(await ask(`${route}?direction=asc`)).toEqual({ status: 422, code: "validation_failed", detail: "direction vai junto com sort." });
    expect(await ask(`${route}?sort=preco`)).toEqual({ status: 422, code: "validation_failed", detail: "Valor desconhecido em sort: preco." });
    expect(await ask(`${route}?direction=up`)).toEqual({ status: 422, code: "validation_failed", detail: "Valor desconhecido em direction: up." });
    expect(await ask(`${route}?sort=preco&direction=up`)).toEqual({ status: 422, code: "validation_failed", detail: "Valor desconhecido em direction: up." });
  });

  it.each(["/income", "/news", "/cash", "/contributions", "/contributions/days", "/contributions/entries"])("%s: parâmetro que a rota não conhece dá 422", async (route) => {
    server.use(serveIncomeEvents([sampleEvent()]), cashRoute(sampleCash));
    const refused = await ask(`${route}?ordem=preco`);
    expect(refused).toMatchObject({ status: 422, code: "validation_failed" });
    expect(refused.detail).toMatch(/unknown field `ordem`/);
  });

  it("/income: o tipo fora da ordem fixa vai para o fim, nos dois sentidos", async () => {
    server.use(
      serveIncomeEvents([
        sampleEvent({ id: "e-new", pay_date: "2026-05-01", kind: "bonus" as IncomeKind }),
        sampleEvent({ id: "e-div", pay_date: "2026-04-01", kind: "dividend" }),
        sampleEvent({ id: "e-jcp", pay_date: "2026-03-01", kind: "jcp" }),
      ]),
    );
    expect(await ids("/income?sort=kind&direction=asc")).toEqual(["e-div", "e-jcp", "e-new"]);
    expect(await ids("/income?sort=kind&direction=desc")).toEqual(["e-jcp", "e-div", "e-new"]);
  });

  it("/income: o empate é pay_date, depois o cadastro, depois o id (crescente)", async () => {
    // Na ordem de cadastro: "e-b" entrou antes de "e-a", no mesmo dia.
    server.use(
      serveIncomeEvents([
        sampleEvent({ id: "e-b", pay_date: "2026-05-10", net: 10 }),
        sampleEvent({ id: "e-a", pay_date: "2026-05-10", net: 10 }),
        sampleEvent({ id: "e-c", pay_date: "2026-04-10", net: 10 }),
        sampleEvent({ id: "e-up-b", pay_date: "2026-12-20", net: 10, status: "upcoming" }),
        sampleEvent({ id: "e-up-a", pay_date: "2026-12-20", net: 10, status: "upcoming" }),
      ]),
    );
    // Sem `sort`: pay_date desc, created_at desc, id.
    expect(await ids("/income?status=received")).toEqual(["e-a", "e-b", "e-c"]);
    // Com `sort`, o empate do valor é o mesmo.
    expect(await ids("/income?status=received&sort=value")).toEqual(["e-a", "e-b", "e-c"]);
    // No "A receber": pay_date, created_at, id, todos crescentes.
    expect(await ids("/income?status=upcoming&sort=value")).toEqual(["e-up-b", "e-up-a"]);
  });
});
