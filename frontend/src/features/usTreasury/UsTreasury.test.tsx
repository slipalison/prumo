import { render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { AgendaEvent } from "../../api/agendaTypes";
import { AgendaEventItem } from "../agenda/AgendaEventItem";
import { eventsSentence } from "../agenda/agendaStory";
import { assetTabs } from "../portfolio/assetTabs";
import { Providers } from "../../app/Providers";
import { createMoney } from "../../lib/money";
import { renderApp, testClient } from "../../test/render";
import { getDb } from "../../test/server";
import { NOTE_CUSIP, sampleSecurity, treasuryAsset } from "../../test/usTreasuryHandlers";
import { isoDay } from "../../lib/dates";
import { RatioSource } from "./UsTreasurySection";

const lastRequest = (method: string, path: string) =>
  getDb().requests.filter((r) => r.method === method && r.path === path).at(-1);

async function openPortfolio() {
  const rendered = renderApp("carteira");
  await screen.findByRole("heading", { name: "A carteira está na meta?" });
  return rendered;
}

describe("Treasury americano", () => {
  it("cadastra pelo CUSIP: confere o dígito, mostra o título e manda face, data, preço e câmbio", async () => {
    const { user } = await openPortfolio();
    await user.click(screen.getByRole("button", { name: "Adicionar ativo" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo ativo" });
    await user.click(within(dialog).getByRole("radio", { name: /RF Intl\./ }));
    expect(within(dialog).getByRole("radio", { name: "Por valor" })).toHaveAttribute("aria-checked", "true");
    await user.click(within(dialog).getByRole("radio", { name: "Treasury americano (CUSIP)" }));

    const cusip = within(dialog).getByRole("textbox", { name: /do título/ });
    await user.type(cusip, "91282CZZ8");
    expect(within(dialog).getByText(/dígito verificador não confere/)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Adicionar à carteira" })).toBeDisabled();
    await user.clear(cusip);
    await user.type(cusip, NOTE_CUSIP.toLowerCase());
    expect(await within(dialog).findByText("Treasury Note 4,5% 15/06/2029")).toBeInTheDocument();
    expect(within(dialog).getByText(/vence em 15\/06\/2029/)).toBeInTheDocument();

    const face = within(dialog).getByLabelText("Valor de face (US$)");
    await user.type(face, "150");
    expect(within(dialog).getByText("O valor de face é em múltiplos de US$ 100.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Adicionar à carteira" })).toBeDisabled();
    await user.clear(face);
    await user.type(face, "5000");
    const date = within(dialog).getByLabelText(/Data da compra/);
    await user.clear(date);
    await user.type(date, "2026-03-10");
    await user.type(within(dialog).getByRole("textbox", { name: /pago, por US\$ 100 de face/ }), "99,5");
    await user.type(within(dialog).getByLabelText(/Câmbio do dia da compra/), "5,2");
    await user.click(within(dialog).getByRole("button", { name: "Adicionar à carteira" }));

    await waitFor(() =>
      expect(lastRequest("POST", "/api/v1/us-treasuries")?.body).toEqual({
        cusip: NOTE_CUSIP,
        face_value: 5000,
        purchase_date: "2026-03-10",
        purchase_price: 99.5,
        fx_rate: 5.2,
        score_override: 5,
      }),
    );
    expect(await screen.findByText("Treasury Note 4,5% 15/06/2029 entrou na carteira.")).toBeInTheDocument();
    const intl = screen.getByRole("region", { name: "Renda Fixa Internacional" });
    expect(within(intl).getByText(`Treasury americano · ${NOTE_CUSIP}`)).toBeInTheDocument();
    expect(within(intl).getByText(/50 lotes de US\$ 100/)).toBeInTheDocument();
  });

  it("a folha abre na aba Título: cupom, vencimento, preço limpo e sujo, YTM, duration e os cupons sem retenção", async () => {
    getDb().assets.push(treasuryAsset());
    const { user } = await openPortfolio();
    const intl = screen.getByRole("region", { name: "Renda Fixa Internacional" });
    await user.click(within(intl).getByRole("button", { name: /Treasury Note 4,5%/ }));
    const dialog = await screen.findByRole("dialog", { name: "Treasury Note 4,5% 15/06/2029" });
    const tabs = within(dialog).getByRole("tablist");
    expect(within(tabs).getAllByRole("tab").map((t) => t.textContent)).toEqual(["Posição", "Título", "Nota", "Lançamentos"]);
    expect(within(dialog).getByLabelText("Lotes de US$ 100 de face")).toBeInTheDocument();
    await user.click(within(tabs).getByRole("tab", { name: "Título" }));
    const panel = within(dialog).getByRole("tabpanel", { name: "Título" });
    expect(await within(panel).findByRole("heading", { name: "Rende 4,732% ao ano até 15/06/2029 pelo preço de hoje" })).toBeInTheDocument();
    expect(panel).toHaveTextContent("4,50% ao ano, a cada seis meses");
    expect(panel).toHaveTextContent(/Juros acumulados\s*2,054/);
    expect(panel).toHaveTextContent(/Preço sujo\s*101,464/);
    expect(panel).toHaveTextContent(/YTM\s*4,732% a\.a\./);
    expect(panel).toHaveTextContent(/Duration\s*2,33 anos/);
    expect(panel).toHaveTextContent(/Current yield\s*4,527%/);
    expect(within(panel).getByText("O que mede")).toBeInTheDocument();
    expect(panel).toHaveTextContent("Se a taxa subir 1 ponto percentual, o preço cai perto de 2,33%");
    expect(within(panel).getAllByRole("listitem")).toHaveLength(2);
    expect(panel).toHaveTextContent("Sem a retenção de 30% nos EUA");
    // As siglas têm a explicação no lugar.
    expect(within(panel).getAllByRole("button", { name: "CUSIP" }).length).toBeGreaterThan(0);
  });

  it("os cupons abrem do pagamento mais próximo e o sentido inverte, lembrado", async () => {
    getDb().assets.push(treasuryAsset());
    const { user } = await openPortfolio();
    const intl = screen.getByRole("region", { name: "Renda Fixa Internacional" });
    await user.click(within(intl).getByRole("button", { name: /Treasury Note 4,5%/ }));
    const dialog = await screen.findByRole("dialog", { name: "Treasury Note 4,5% 15/06/2029" });
    await user.click(within(within(dialog).getByRole("tablist")).getByRole("tab", { name: "Título" }));
    const panel = within(dialog).getByRole("tabpanel", { name: "Título" });
    await within(panel).findByRole("heading", { name: /^Rende/ });
    const days = () => within(panel).getAllByRole("listitem").map((item) => item.querySelector("span")?.textContent);
    // Os dois próximos cupons do título, do mais próximo.
    const [first, second] = sampleSecurity().next_coupon_dates.slice(0, 2).toSorted().map((day) => isoDay(day, true));
    expect(days()).toEqual([first, second]);
    const pick = within(panel).getByRole("combobox", { name: "Ordenar por" });
    expect(pick).toHaveValue("pay_date");
    await user.click(within(panel).getByRole("button", { name: "Sentido: Mais próximo primeiro" }));
    expect(days()).toEqual([second, first]);
    expect(within(panel).getByRole("button", { name: "Sentido: Mais distante primeiro" })).toBeInTheDocument();
    expect(localStorage.getItem("prumo.sort.v1.ativo.cupons")).toBe('{"by":"pay_date","dir":"desc"}');
    // Nenhuma opção do "Ordenar por" leva valor.
    expect(within(pick).getAllByRole("option").map((option) => option.textContent).join(" ")).not.toMatch(/\$/);
  });

  it("o index ratio calculado aparece discreto, com a sigla explicada; o oficial não ganha a linha", () => {
    const { container, rerender } = render(<RatioSource text={null} />);
    expect(container).toBeEmptyDOMElement();
    rerender(
      <Providers client={testClient()}>
        <RatioSource text="Index ratio de 01/12/2026 calculado pela regra do Tesouro americano com o CPI-U do BLS; troca pelo oficial quando o Tesouro publicar." />
      </Providers>,
    );
    expect(screen.getByText(/troca pelo oficial quando o Tesouro publicar/)).toHaveClass("field__hint");
    expect(screen.getByRole("button", { name: "CPI-U" })).toBeInTheDocument();
  });

  it("só o Treasury ganha a aba Título", () => {
    const stored = treasuryAsset();
    expect(assetTabs({ asset_class: "intl_fixed_income", symbol: stored.symbol, listed_on_b3: false, treasury: true })).toContain("titulo");
    expect(assetTabs({ asset_class: "fixed_income", symbol: "TD-IPCA-20350515", listed_on_b3: false, treasury: true })).not.toContain("titulo");
  });
});

describe("vencimento na Agenda", () => {
  const maturity: AgendaEvent = {
    date: "2027-01-21",
    type: "maturity",
    assets: [{ asset_id: "ust-1", symbol: NOTE_CUSIP, display_name: "Treasury Bill 21/01/2027", asset_class: "intl_fixed_income" }],
    income: null,
    unusual: null,
    document: null,
    closure: null,
    maturity: { quantity: 10, face_usd: 1000, principal_usd: 1000 },
  };

  it("a linha diz que o principal volta, em dólar, e a frase do topo conta o vencimento", () => {
    render(
      <Providers client={testClient()}>
        <ul>
          <AgendaEventItem event={maturity} past={false} />
        </ul>
      </Providers>,
    );
    const row = screen.getByRole("listitem");
    expect(row).toHaveTextContent("Vencimento");
    expect(row).toHaveTextContent(/O principal volta: US\$\s1\.000,00 de US\$\s1\.000,00 de face/);
    expect(eventsSentence([maturity], createMoney(false))).toBe("1 vencimento de título");
  });

  it("o Tesouro Direto, sem valor em dólar, diz só que vence", () => {
    render(
      <Providers client={testClient()}>
        <ul>
          <AgendaEventItem event={{ ...maturity, maturity: { quantity: 1, face_usd: null, principal_usd: null } }} past={false} />
        </ul>
      </Providers>,
    );
    expect(screen.getByRole("listitem")).toHaveTextContent("O título vence e o valor de resgate volta");
  });
});
