import { screen, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/* O exterior (Lei 14.754/2023) na Declaração anual e no Imposto do mês, com a carteira FICTÍCIA de test/taxAbroadHandlers.ts. */

const field = (root: HTMLElement, label: string) => {
  const term = within(root).getByText(label, { selector: "dt" });
  return term.closest(".tax-field") as HTMLElement;
};

function useClipboard() {
  const writeText = vi.fn(() => Promise.resolve());
  Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
  return writeText;
}

async function openDeclaration(year?: number) {
  const rendered = renderApp("impostos/declaracao");
  await screen.findByRole("heading", { level: 1, name: "O que vai na declaração?" });
  if (year !== undefined) await rendered.user.click(await screen.findByRole("button", { name: String(year) }));
  return rendered;
}

afterEach(() => {
  vi.restoreAllMocks();
  window.localStorage.removeItem(HIDE_VALUES_KEY);
});

describe("Exterior: Lei 14.754", () => {
  it("a Declaração anual tem o bloco do exterior com a conclusão, a apuração e a regra com a fonte", async () => {
    await openDeclaration(2025);
    const title = await screen.findByRole("heading", {
      name: /^Exterior em 2025: R\$\s282,75 de imposto na declaração \(15% sobre R\$\s2\.535,00\)$/,
    });
    const panel = title.closest("section") as HTMLElement;
    expect(panel).toHaveTextContent("Exterior: Lei 14.754. Apuração anual, que entra na declaração de 2026; não há DARF por mês.");
    const summary = within(panel).getByRole("table", { name: "Apuração do exterior em 2025" });
    expect(within(summary).getByRole("row", { name: /Dedução do imposto pago no exterior/ })).toHaveTextContent(/R\$\s97,50/);
    expect(within(summary).getByRole("row", { name: /Imposto devido/ })).toHaveTextContent(/R\$\s282,75/);

    const sales = within(panel).getByRole("table", { name: /^Vendas no exterior em 2025/ });
    expect(sales).toHaveTextContent("Venda em 15/09/2025");
    expect(sales).toHaveTextContent(/US\$\s1\.200,00/);
    expect(sales).toHaveTextContent("venda 5,5000");
    expect(sales).toHaveTextContent(/\+R\$\s1\.600,00/);

    const incomes = within(panel).getByRole("table", { name: /^Proventos do exterior em 2025/ });
    expect(incomes).toHaveTextContent("Dividendo em 14/06/2025");
    expect(incomes).toHaveTextContent("PTAX de 13/06/2025, dia sem cotação");
    expect(incomes).toHaveTextContent("Distribuição de REIT em 14/11/2025");
    expect(incomes).toHaveTextContent("Juro de Treasury em 17/11/2025");

    expect(within(panel).getByRole("list", { name: "Avisos do exterior" })).toHaveTextContent("Os proventos estão em reais como você lançou");
    expect(within(panel).getByRole("list", { name: "Não calculado no exterior" })).toHaveTextContent(
      "Bond Corporativo: Renda fixa internacional lançada por valor",
    );
    const rules = within(panel).getByRole("list", { name: "A regra do exterior" });
    expect(rules).toHaveTextContent("Fonte: Lei 14.754/2023, art. 2º, § 1º; IN RFB 2.180/2024, art. 10");
    expect(rules).toHaveTextContent("Cripto em exchange ou custódia no exterior segue a mesma lei");
    expect(panel).toHaveTextContent("PTAX do Banco Central (SGS 1 e 10813) guardada até 01/12/2026.");
    // Cada dúvida de § 5 ao lado do número que ela mexe.
    expect(within(panel).getByRole("button", { name: "Ponto a confirmar com contador: dia sem PTAX" })).toBeInTheDocument();
    expect(within(panel).getByRole("button", { name: "Ponto a confirmar com contador: PTAX de venda no custo" })).toBeInTheDocument();
  });

  it("a perda que come o dividendo deixa a dedução e o imposto pendentes, sem conta", async () => {
    await openDeclaration();
    const title = await screen.findByRole("heading", {
      name: "Exterior em 2026: imposto pendente, falta confirmar a dedução do imposto pago lá",
    });
    const panel = title.closest("section") as HTMLElement;
    const summary = within(panel).getByRole("table", { name: "Apuração do exterior em 2026" });
    expect(within(summary).getByRole("row", { name: /Imposto devido/ })).toHaveTextContent("Pendente");
    expect(within(summary).getByRole("row", { name: /Dedução do imposto pago no exterior/ })).toHaveTextContent("Pendente");
    expect(within(panel).getByRole("button", { name: "Ponto a confirmar com contador: dedução com perda no ano" })).toBeInTheDocument();
    expect(within(panel).getByRole("table", { name: /^Vendas no exterior em 2026/ })).toHaveTextContent(/−R\$\s1\.030,00/);
  });

  it("ficha a ficha: Bens e Direitos no exterior com o país 249 e o quadro Aplicação Financeira, e o Copiar leva o valor", async () => {
    const { user } = await openDeclaration(2025);
    const writeText = useClipboard();
    const reit = await screen.findByRole("article", { name: "Bem no exterior: RLTY" });
    expect(field(reit, "Grupo")).toHaveTextContent("03 – Participações societárias");
    expect(field(reit, "Localização (país)")).toHaveTextContent("249 – Estados Unidos");
    expect(field(reit, "Discriminação")).toHaveTextContent(
      "4 cotas de REIT (Realty Exemplo Trust, código RLTY, Estados Unidos). Custo de aquisição em dólar: US$ 200,00; em reais: R$ 1.100,00, pela PTAX de venda do dia de cada compra (Lei 14.754/2023, art. 15).",
    );
    expect(reit).toHaveTextContent("novo no ano");
    const financial = within(reit).getByRole("region", { name: "Aplicação Financeira, RLTY" });
    expect(field(financial, "Rendimento ou Perda")).toHaveTextContent(/R\$\s110,00/);
    expect(field(financial, "Imposto pago no Exterior")).toHaveTextContent(/Deduz até R\$\s16,50/);
    await user.click(within(financial).getByRole("button", { name: "Copiar Imposto pago no Exterior, Aplicação Financeira, RLTY" }));
    expect(writeText).toHaveBeenCalledWith("33,00");

    const treasury = screen.getByRole("article", { name: "Bem no exterior: TNOTE30" });
    expect(field(treasury, "Código")).toHaveTextContent("02 – Títulos públicos e privados sujeitos à tributação");
    const sold = screen.getByRole("article", { name: "Bem no exterior: XMPL" });
    expect(sold).toHaveTextContent("vendido no ano");
    expect(field(sold, "Discriminação")).toHaveTextContent(/Sem posição em 31\/12\/2025\. Em 31\/12\/2024: 10 ações/);

    const sheet = screen.getByRole("region", { name: "Aplicações financeiras e lucros e dividendos no exterior" });
    expect(sheet).toHaveTextContent("O programa calcula (confira)");
    expect(within(sheet).getByRole("row", { name: /Imposto \(15%\)/ })).toHaveTextContent(/R\$\s380,25/);
    expect(screen.getByRole("region", { name: "Passo a passo" })).toHaveTextContent("país 249");
  });

  it("com o olho fechado, nada de R$ nem US$ no exterior, e o Copiar leva o valor de verdade", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { user } = await openDeclaration(2025);
    const writeText = useClipboard();
    const title = await screen.findByRole("heading", { name: /^Exterior em 2025: R\$ •••• de imposto/ });
    const panel = title.closest("section") as HTMLElement;
    expect(panel.textContent).not.toMatch(/R\$\s*\d/);
    expect(panel.textContent).not.toMatch(/US\$\s*\d/);
    // A PTAX é cotação de mercado, não patrimônio: fica.
    expect(panel).toHaveTextContent("venda 5,5000");
    const reit = screen.getByRole("article", { name: "Bem no exterior: RLTY" });
    expect(reit.textContent).not.toMatch(/(R|US)\$\s*\d/);
    await user.click(within(reit).getByRole("button", { name: "Copiar Situação em 31/12/2025 (R$), RLTY" }));
    expect(writeText).toHaveBeenCalledWith("1100,00");
  });

  it("o Imposto do mês lembra que o exterior é anual e leva à declaração", async () => {
    renderApp("impostos");
    const note = await screen.findByRole("region", { name: "Exterior: Lei 14.754" });
    expect(note).toHaveTextContent("Exterior em 2026: imposto pendente");
    expect(within(note).getByRole("link", { name: "Ver a apuração do exterior" })).toHaveAttribute("href", "#/impostos/declaracao");
  });

  it("ano sem nada nos EUA diz isso, e erro do servidor aparece com o motivo", async () => {
    server.use(
      http.get("/api/v1/tax/abroad/:year", () =>
        HttpResponse.json(
          { title: "Falhou", status: 500, code: "internal", detail: "Erro interno." },
          { status: 500, headers: { "Content-Type": "application/problem+json" } },
        ),
      ),
    );
    await openDeclaration();
    expect(await screen.findByText(/Não consegui apurar o exterior/)).toBeInTheDocument();
  });
});
