import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { PlanItem } from "../../api/types";
import { offending, pageTexts } from "../../test/bannedWords";
import { onlyPortfolioSeeds } from "../../test/basketHandlers";
import { samplePlan } from "../../test/fixtures";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";

/*
 * A cesta pelos seus critérios nas telas de fora de Planejar (telas-f2-h):
 * "Para estudar" no Aportar e a coluna do Rastreador (a seção da Página do
 * ativo tem o próprio arquivo, features/answers/StudyAnswers.test.tsx). A página Cesta tem o próprio arquivo (BasketScreen.test.tsx). Regras que não podem quebrar: quem está fora leva o
 * aviso fixo e nunca recebe dinheiro; a ordem do Rastreador é a do ticker;
 * nenhuma palavra de conselho. FICTÍCIO.
 */

const OUTSIDE = /^Fora da sua carteira\. Esta nota é só a parte que o dado público responde: \d+ de \d+ perguntas? dos seus critérios\./;

/* ---------------------------------------------------------------- Aportar */

const plansBodies = () => getDb().requests.filter((r) => r.path === "/api/v1/plans").map((r) => r.body as { strategy?: { kind: string } });

async function calculateBasket() {
  const rendered = renderApp("aportar");
  const { user } = rendered;
  await user.type(await screen.findByRole("textbox", { name: "Quanto você vai aportar?" }), "600000");
  const kinds = screen.getByRole("group", { name: "Como este aporte entra?" });
  await user.click(within(kinds).getByRole("button", { name: "Cesta pelos seus critérios" }));
  await user.click(screen.getByRole("button", { name: /Calcular/ }));
  const result = await screen.findByRole("region", { name: "Resultado do aporte" });
  return { ...rendered, result };
}

describe("Aportar › Cesta pelos seus critérios", () => {
  it("manda a cesta, e quem está fora vai para Para estudar com o aviso, nunca para o plano", async () => {
    const { result } = await calculateBasket();
    await waitFor(() => expect(plansBodies().at(-1)?.strategy?.kind).toBe("basket"));
    expect(await screen.findByText(/A cesta de hoje: /)).toBeInTheDocument();
    const study = await screen.findByRole("region", { name: /membros da cesta estão fora da sua carteira: para estudar antes de qualquer aporte\./ });
    const items = within(study).getAllByRole("listitem");
    expect(items.length).toBeGreaterThan(1);
    for (const item of items) {
      expect(within(item).getByText(OUTSIDE)).toBeInTheDocument();
      expect(within(item).getByRole("link", { name: "Estudar" })).toBeInTheDocument();
      // O símbolo de quem está fora não aparece fora de Para estudar (nenhum R$ para ele).
      const symbol = within(item).getByRole("link", { name: /^[A-Z0-9]{4,6}$/ }).textContent ?? "";
      const elsewhere = within(result)
        .queryAllByText(symbol, { exact: true })
        .filter((el) => !study.contains(el));
      expect(elsewhere).toHaveLength(0);
    }
    expect(offending(pageTexts())).toEqual([]);
  });

  it("a parte de uma classe que não compra vai para as outras, com o aviso (caso de 06/12/2026, fictício)", async () => {
    // R$ 1.000 em Ações Nacionais 46,48%, FIIs 7,04% e Ações Internacionais
    // 46,48%: o único membro da carteira em Internacionais (TECX) custa
    // R$ 761,74, mais que os R$ 464,80 da classe, e a parte foi para as outras
    // duas. O servidor manda o aviso; a tela mostra o painel Avisos na cesta.
    const kinds: string[] = [];
    server.use(
      http.post("/api/v1/plans", async ({ request }) => {
        const { amount, strategy } = (await request.json()) as { amount: number; strategy?: { kind: string; classes: unknown[] } };
        kinds.push(strategy?.kind ?? "");
        const base = samplePlan(amount);
        const [itsa, btlg] = base.items as [PlanItem, PlanItem];
        return HttpResponse.json({
          ...base,
          invested: 956.95,
          change: 43.05,
          unallocated: 0,
          items: [
            { ...itsa, quantity: 77, value: 862.4 },
            { ...btlg, quantity: 1, value: 94.55 },
          ],
          notices: [
            {
              code: "basket_part_moved",
              asset_class: "intl_stocks",
              amount: 464.8,
              reason: "price_above_part",
              symbols: ["TECX"],
              unit_price: 761.74,
              to: ["br_stocks", "br_reits"],
            },
          ],
          strategy: { kind: "basket", classes: strategy?.classes ?? [], objective_id: null },
          study: [],
        });
      }),
    );
    const rendered = renderApp("aportar");
    const { user } = rendered;
    await user.type(await screen.findByRole("textbox", { name: "Quanto você vai aportar?" }), "100000");
    await user.click(within(screen.getByRole("group", { name: "Como este aporte entra?" })).getByRole("button", { name: "Cesta pelos seus critérios" }));
    await user.click(screen.getByRole("button", { name: /Calcular/ }));
    const result = await screen.findByRole("region", { name: "Resultado do aporte" });
    expect(kinds).toEqual(["basket"]);
    expect(within(result).getByRole("heading", { name: "Avisos (1)" })).toBeInTheDocument();
    expect(
      within(result).getByText(
        "Ações Internacionais: a parte de R$ 464,80 não compra nada — TECX custa R$ 761,74, mais que os R$ 464,80 da classe. O valor foi para Ações Nacionais e Fundos Imobiliários, na mesma proporção entre elas.",
      ),
    ).toBeInTheDocument();
    // O troco é o do arredondamento das cotas, não a parte inteira da classe.
    expect(within(result).getByText(/troco de R\$\s43,05/)).toBeInTheDocument();
    expect(within(result).queryByText(/troco de R\$\s4\d\d,/)).toBeNull();
    expect(offending(pageTexts())).toEqual([]);
  });

  it("classe sem membro da cesta na carteira: o aviso diz e a ação é adicionar na classe", async () => {
    server.use(
      http.post("/api/v1/plans", async ({ request }) => {
        const { amount, strategy } = (await request.json()) as { amount: number; strategy?: { classes: unknown[] } };
        return HttpResponse.json({
          ...samplePlan(amount),
          notices: [
            { code: "basket_part_moved", asset_class: "intl_stocks", amount: 464.8, reason: "no_member_in_portfolio", symbols: [], unit_price: null, to: ["br_stocks"] },
          ],
          strategy: { kind: "basket", classes: strategy?.classes ?? [], objective_id: null },
          study: [],
        });
      }),
    );
    const { result, user } = await calculateBasket();
    expect(within(result).getByText(/^Ações Internacionais: a parte de R\$\s464,80 não compra nada — nenhum membro da cesta está na sua carteira\. O valor foi para Ações Nacionais\.$/)).toBeInTheDocument();
    await user.click(within(result).getByRole("button", { name: /Adicionar em Ações EUA/ }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
  });

  it("só ativos da carteira: Para estudar diz que não há nada para estudar", async () => {
    onlyPortfolioSeeds();
    await calculateBasket();
    expect(await screen.findByText(/nada para estudar neste aporte\./)).toBeInTheDocument();
  });

  it("Adicionar à carteira abre o cadastro com o ticker", async () => {
    const { user } = await calculateBasket();
    const study = await screen.findByRole("region", { name: /membros da cesta estão fora/ });
    const [first] = within(study).getAllByRole("listitem");
    const symbol = within(first as HTMLElement).getByRole("link", { name: /^[A-Z0-9]{4,6}$/ }).textContent ?? "";
    await user.click(within(first as HTMLElement).getByRole("button", { name: "Adicionar à carteira" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByDisplayValue(symbol)).toBeInTheDocument();
  });

  it("a célula da régua abre a folha De onde vem, e o cadastro sai dela", async () => {
    const { user } = await calculateBasket();
    const study = await screen.findByRole("region", { name: /membros da cesta estão fora/ });
    const [first] = within(study).getAllByRole("listitem");
    const symbol = within(first as HTMLElement).getByRole("link", { name: /^[A-Z0-9]{4,6}$/ }).textContent ?? "";
    await user.click(within(first as HTMLElement).getByRole("button", { name: new RegExp(symbol) }));
    const sheet = await screen.findByRole("dialog", { name: new RegExp(`${symbol}: o que o dado público responde`) });
    expect(await within(sheet).findByText(OUTSIDE)).toBeInTheDocument();
    await user.click(within(sheet).getByRole("button", { name: "Adicionar à carteira" }));
    expect(await screen.findByDisplayValue(symbol)).toBeInTheDocument();
  });
});

/* ------------------------------------------------------------- Rastreador */

describe("Rastreador › Seus critérios", () => {
  it("a coluna aparece no fim, ordenar por ela não muda o título, e a folha mostra a evidência", async () => {
    const { user } = renderApp("mercado");
    const table = await screen.findByRole("table", { name: /Rastreador de/ });
    expect(screen.getByRole("heading", { name: "8 ações negociadas nos últimos pregões" })).toBeInTheDocument();
    const headers = within(table).getAllByRole("columnheader");
    expect(headers.at(-1)).toHaveTextContent(/Seus critérios/);
    expect(screen.getByText(/É informação para estudar, não recomendação/)).toBeInTheDocument();
    await user.click(within(headers.at(-1) as HTMLElement).getByRole("button", { name: "Ordenar por Seus critérios (aderência)" }));
    await waitFor(() => expect(getDb().requests.some((r) => r.path === "/api/v1/market/screen" && JSON.stringify(r.body).includes('"criteria"'))).toBe(true));
    expect(screen.getByRole("heading", { name: "8 ações negociadas nos últimos pregões" })).toBeInTheDocument();
    // A folha "De onde vem" pelo botão da célula.
    const alfa = screen.getByRole("row", { name: /ALFA4/ });
    await user.click(within(alfa).getByRole("button", { name: /ALFA4/ }));
    const sheet = await screen.findByRole("dialog", { name: /ALFA4: o que o dado público responde/ });
    expect(await within(sheet).findByText(OUTSIDE)).toBeInTheDocument();
    expect(within(sheet).getByRole("link", { name: "Abrir a página do ativo" })).toHaveAttribute("href", expect.stringMatching(/^#\/mercado\/ativo\/ALFA4/));
    expect(offending(pageTexts())).toEqual([]);
  });

  it("De onde vem abre na ordem do questionário e ordena pela resposta, sem juízo no sentido", async () => {
    const { user } = renderApp("mercado");
    await screen.findByRole("table", { name: /Rastreador de/ });
    await user.click(within(screen.getByRole("row", { name: /ALFA4/ })).getByRole("button", { name: /ALFA4/ }));
    const sheet = await screen.findByRole("dialog", { name: /ALFA4: o que o dado público responde/ });
    const list = await within(sheet).findByRole("list", { name: "As suas perguntas ligadas e o que o dado público responde" });
    const answers = () => [...list.querySelectorAll(".criteria-item__answer")].map((node) => node.textContent);
    // 6 sim, 1 não e 2 sem dado, na ordem do questionário.
    const sixYes = Array.from({ length: 6 }, () => "Pelo dado: Sim");
    expect(answers()).toEqual([...sixYes, "Pelo dado: Não", "Sem dado", "Sem dado"]);
    const pick = within(sheet).getByRole("combobox", { name: "Ordenar por" });
    expect(within(pick).getByRole("option", { name: "Padrão: na ordem do questionário" })).toBeInTheDocument();
    await user.selectOptions(pick, "Resposta pelo dado");
    expect(answers()).toEqual(["Pelo dado: Não", "Sem dado", "Sem dado", ...sixYes]);
    await user.click(within(sheet).getByRole("button", { name: "Sentido: Não primeiro" }));
    expect(answers()).toEqual([...sixYes, "Sem dado", "Sem dado", "Pelo dado: Não"]);
    expect(within(sheet).getByRole("button", { name: "Sentido: Sim primeiro" })).toBeInTheDocument();
    expect(localStorage.getItem("prumo.sort.v1.ativo.de-onde-vem")).toBe('{"by":"answer","dir":"desc"}');
    expect(offending(pageTexts())).toEqual([]);
  });

  it("filtra pela aderência e cobertura mínimas", async () => {
    const { user } = renderApp("mercado");
    await screen.findByRole("table", { name: /Rastreador de/ });
    await user.type(screen.getByRole("textbox", { name: "Aderência mínima (%)" }), "80");
    await waitFor(() => expect(getDb().requests.some((r) => r.path === "/api/v1/market/screen" && JSON.stringify(r.body).includes("adherence_min"))).toBe(true));
  });
});
