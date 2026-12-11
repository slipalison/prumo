import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { Cash, CashMovement } from "../../api/cashTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { cashResponse } from "../../test/cashHandlers";
import { sampleCash } from "../../test/incomeHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { movementsSubtitle } from "./cashOrder";

/*
 * Ordenar "De onde vem esse caixa" (docs/design.md, "Ordenar tabelas e
 * listas"; spec de ordenação, R6): o servidor ordena os movimentos antes do
 * teto de 30, e só `recent` muda. Dados FICTÍCIOS.
 */

const STORAGE_ID = "prumo.sort.v1.aportar.caixa";

/** A rota do caixa, guardando os endereços pedidos; `fail` faz o pedido ordenado falhar. */
function serveCash(cash: Cash, state = { fail: false }) {
  const urls: URL[] = [];
  server.use(
    http.get("/api/v1/cash", ({ request }) => {
      const url = new URL(request.url);
      urls.push(url);
      if (state.fail && url.searchParams.get("sort") !== "date") return HttpResponse.json({ title: "falhou" }, { status: 500 });
      return cashResponse(request, cash);
    }),
  );
  return urls;
}

/** Abre o Aportar e o detalhe do caixa. */
async function openDetail() {
  const rendered = renderApp("aportar");
  const offer = await screen.findByRole("group", { name: "Caixa disponível para aportar" });
  const toggle = within(offer).getByRole("button", { name: "De onde vem esse caixa" });
  await rendered.user.click(toggle);
  const detail = document.getElementById(toggle.getAttribute("aria-controls") ?? "") as HTMLElement;
  await within(detail).findByRole("list");
  return { ...rendered, detail };
}

const lines = (detail: HTMLElement) =>
  within(detail)
    .getAllByRole("listitem")
    .map((item) => item.textContent?.replaceAll(" ", " "));

describe("Aportar: ordenar os movimentos do caixa", () => {
  it("abre do mais novo para o mais velho; por Valor, o servidor manda as entradas maiores primeiro e os aportes no fim", async () => {
    const urls = serveCash(sampleCash());
    const { user, detail } = await openDetail();
    expect(within(detail).getByText("3 movimentos, do mais novo para o mais velho")).toBeInTheDocument();
    expect(lines(detail)[0]).toMatch(/^20\/11 · Venda · ITSA4/);
    // O saldo e as fontes, antes de ordenar.
    expect(detail).toHaveTextContent(/Proventos recebidos \(3 pagamentos\)\s*R\$\s612,00/);

    await user.selectOptions(within(detail).getByRole("combobox", { name: "Ordenar por" }), "Valor");
    await waitFor(() => expect(lines(detail)[0]).toMatch(/^20\/11 · Venda · ITSA4\s*\+ R\$ 300,00/));
    expect(lines(detail)[1]).toMatch(/KNRI11/);
    expect(lines(detail)[2]).toMatch(/Aporte · Aporte\s*− R\$ 100,00/);
    expect(urls.at(-1)?.searchParams.toString()).toBe("sort=amount&direction=desc");
    expect(within(detail).getByText("3 movimentos, do maior para o menor")).toBeInTheDocument();
    expect(window.localStorage.getItem(STORAGE_ID)).toBe('{"by":"amount","dir":"desc"}');
    // Saldo e fontes iguais.
    expect(detail).toHaveTextContent(/Proventos recebidos \(3 pagamentos\)\s*R\$\s612,00/);
    expect(detail).toHaveTextContent(/Já usado em aportes\s*− R\$\s100,00/);

    await user.click(within(detail).getByRole("button", { name: "Sentido: Maior primeiro" }));
    await waitFor(() => expect(lines(detail)[0]).toMatch(/Aporte · Aporte/));
    expect(urls.at(-1)?.searchParams.toString()).toBe("sort=amount&direction=asc");

    // Voltar pela opção padrão apaga a escolha.
    await user.selectOptions(within(detail).getByRole("combobox", { name: "Ordenar por" }), "Data (padrão)");
    await waitFor(() => expect(lines(detail)[0]).toMatch(/^20\/11 · Venda/));
    expect(window.localStorage.getItem(STORAGE_ID)).toBeNull();
  });

  it("no teto, o subtítulo diz o recorte: os 30 maiores de todos, não os maiores entre os 30 mais recentes", async () => {
    // 31 movimentos: o mais antigo é a maior entrada.
    const recent: CashMovement[] = Array.from({ length: 30 }, (_, day) => ({
      date: `2026-11-${String(30 - day).padStart(2, "0")}`,
      kind: "income",
      label: "KNRI11",
      amount: 10 + day,
    }));
    recent.push({ date: "2026-10-15", kind: "sale", label: "ITSA4", amount: 5000 });
    serveCash({ ...sampleCash(), recent });
    const { user, detail } = await openDetail();
    await user.selectOptions(within(detail).getByRole("combobox", { name: "Ordenar por" }), "Valor");
    await waitFor(() => expect(lines(detail)[0]).toMatch(/^15\/10 · Venda · ITSA4/));
    expect(within(detail).getByText("Os 30 maiores, com as saídas no fim")).toBeInTheDocument();
    expect(within(detail).getAllByRole("listitem")).toHaveLength(30);
  });

  it("ordem que falha: a lista fica, o controle volta, nada é gravado, e dá para tentar de novo", async () => {
    const state = { fail: false };
    serveCash(sampleCash(), state);
    const { user, detail } = await openDetail();
    state.fail = true;
    await user.selectOptions(within(detail).getByRole("combobox", { name: "Ordenar por" }), "Valor");
    expect(await within(detail).findByText(/Não deu para ordenar agora/)).toBeInTheDocument();
    expect(lines(detail)[0]).toMatch(/^20\/11 · Venda/);
    expect(within(detail).getByRole("combobox", { name: "Ordenar por" })).toHaveValue("date");
    expect(within(detail).getByRole("list")).not.toHaveAttribute("aria-busy");
    expect(window.localStorage.getItem(STORAGE_ID)).toBeNull();
    state.fail = false;
    await user.click(within(detail).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(lines(detail)[2]).toMatch(/Aporte · Aporte/));
    expect(within(detail).queryByText(/Não deu para ordenar agora/)).not.toBeInTheDocument();
  });

  it("com o olho fechado, ordenar por Valor funciona e nenhuma opção mostra R$", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    serveCash(sampleCash());
    const { user, detail } = await openDetail();
    const select = within(detail).getByRole("combobox", { name: "Ordenar por" });
    expect(select.textContent).not.toMatch(/R\$|melhor|pior/i);
    await user.selectOptions(select, "Valor");
    await waitFor(() => expect(lines(detail)[2]).toMatch(/Aporte · Aporte/));
  });

  it("a chave de cada movimento vai ao DOM sem o valor, é única e segue o movimento em qualquer ordem", async () => {
    // Dois rendimentos do mesmo ativo no mesmo dia: só o valor os separa.
    const cash = sampleCash();
    cash.recent = [...cash.recent, { date: "2026-11-14", kind: "income", label: "KNRI11", amount: 47 }];
    serveCash(cash);
    const { user, detail } = await openDetail();
    const rows = () => within(detail).getAllByRole("listitem");
    const byKey = () => new Map(rows().map((item) => [item.dataset.key ?? "", item.textContent?.replaceAll(" ", " ")]));
    const before = byKey();
    expect(before.size).toBe(4);
    for (const key of before.keys()) expect(key).not.toMatch(/\b(300|12|100|47)\b/);

    await user.selectOptions(within(detail).getByRole("combobox", { name: "Ordenar por" }), "Valor");
    await waitFor(() => expect(lines(detail)[0]).toMatch(/^20\/11 · Venda · ITSA4/));
    await waitFor(() => expect(lines(detail)[1]).toMatch(/KNRI11\s*\+ R\$ 47,00/));
    // A mesma chave, a mesma linha: o deslize e o React acompanham o movimento certo.
    expect(byKey()).toEqual(before);
  });

  it("a frase acima da lista, por ordem e por tamanho", () => {
    expect(movementsSubtitle(1, null)).toBe("1 movimento");
    expect(movementsSubtitle(30, null)).toBe("Os 30 movimentos mais recentes");
    expect(movementsSubtitle(30, { by: "date", dir: "asc" })).toBe("Os 30 movimentos mais antigos");
    expect(movementsSubtitle(30, { by: "amount", dir: "asc" })).toBe("Os 30 menores, com as saídas primeiro");
    expect(movementsSubtitle(12, { by: "kind", dir: "asc" })).toBe("12 movimentos, pelo tipo, de A a Z");
    expect(movementsSubtitle(30, { by: "label", dir: "desc" })).toBe("Os 30 primeiros pelo ativo, de Z a A");
  });
});
