import { screen, waitFor, within } from "@testing-library/react";
import type { UserEvent } from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { AssetFundamentals, CompanyFundamentals, FundFundamentals } from "../../api/fundamentalsTypes";
import { MASK_BRL } from "../../lib/money";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { analysisState } from "../../test/analysisHandlers";
import { sampleFundMarket, samplePeriod, setFundamentals } from "../../test/fundamentalsHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { GAP_TEXT, NOT_APPLICABLE_TEXT, UNSUPPORTED_TEXT } from "./fundamentalsText";

/** Companhia fictícia, números inventados. */
function company(overrides: Partial<CompanyFundamentals> = {}): AssetFundamentals {
  return {
    asset_id: "a-itsa",
    symbol: "ITSA4",
    kind: "company",
    fund: null,
    reason: null,
    company: {
      cvm_code: 99901,
      name: "CIA FICTICIA S.A.",
      template: "commercial",
      holding: false,
      judicial_recovery: false,
      issuer_status: "FASE OPERACIONAL",
      registration_status: "ATIVO",
      latest_filing: { kind: "quarterly", reference_date: "2026-09-30", version: 1, scope: "consolidated", column: "current" },
      synced_at: "2026-11-26T15:00:00Z",
      trailing: samplePeriod(),
      years: [2021, 2022, 2023, 2024, 2025].map((year) => ({ year, figures: samplePeriod({ period_end: `${year}-12-31` }) })),
      profitable_years: { positive: 4, known: 5, window: 5, gap: null },
      positive_operating_cash_years: { positive: 5, known: 5, window: 5, gap: null },
      revenue_cagr: { value: 0.1, gap: null },
      earnings_cagr: { value: -0.032, gap: null },
      shares: 1_000_000,
      earnings_per_share: { value: 1.8, gap: null },
      book_value_per_share: { value: 11, gap: null },
      ...overrides,
    },
  };
}

function fund(overrides: Partial<FundFundamentals> = {}): AssetFundamentals {
  return {
    asset_id: "a-knri",
    symbol: "KNRI11",
    kind: "fund",
    company: null,
    reason: null,
    fund: {
      cnpj: "00.000.000/0001-91",
      name: "FUNDO FICTICIO FII",
      reference_date: "2026-10-01",
      net_assets: { value: 1_000_000_000, gap: null },
      shares: { value: 10_000_000, gap: null },
      nav_per_share: { value: 100, gap: null },
      price: 90,
      price_to_book: { value: 0.9, gap: null },
      vacancy: { value: 0.15, gap: null },
      vacancy_reference_date: "2026-09-30",
      vacancy_skipped: null,
      total_assets: { value: 1_100_000_000, gap: null },
      cash_share: { value: 0.064, gap: null },
      market: sampleFundMarket(),
      synced_at: "2026-11-26T15:00:00Z",
      ...overrides,
    },
  };
}

async function openSection(symbol: RegExp, name: string) {
  const rendered = renderApp("carteira");
  await screen.findByRole("heading", { name: "A carteira está na meta?" });
  await rendered.user.click(screen.getByRole("button", { name: symbol }));
  const dialog = await screen.findByRole("dialog", { name });
  // A folha do ativo tem as partes em abas (Carteira, F1 da revisão de usabilidade).
  await rendered.user.click(within(dialog).getByRole("tab", { name: "Fundamentos" }));
  const section = within(dialog).getByRole("region", { name: "Fundamentos" });
  return { ...rendered, dialog, section };
}

/** Abre o ⓘ da fonte (a data e o documento moram nele, não na folha). */
const openSource = (user: UserEvent, section: HTMLElement) =>
  user.click(within(section).getByRole("button", { name: "De onde vêm os fundamentos" }));

/** O número de um rótulo (`<dt>`), achado pelo texto inteiro: o rótulo pode trazer a sigla marcada (`Term`). */
const value = (section: HTMLElement, label: string) => {
  const term = [...section.querySelectorAll("dt")].find((dt) => (dt.textContent ?? "").replace(/\s+/g, " ").trim() === label);
  if (!term) throw new Error(`sem o rótulo ${label}`);
  return term.nextElementSibling as HTMLElement;
};

describe("Fundamentos na folha do ativo", () => {
  it("com a regra de Qualidade ligada, o número leva o corte dela escrito, em texto neutro", async () => {
    setFundamentals([company()]);
    const { section } = await openSection(/ITSA4/, "ITSA4");
    await within(section).findByText("Últimos 12 meses, até 30/09/2026");
    await waitFor(() => expect(value(section, "ROE")).toHaveTextContent("15,0%acima da regra de 10%"));
    expect(value(section, "Dívida líquida/EBITDA")).toHaveTextContent("1,0×abaixo da regra de 3,0×");
    // Margem líquida não tem regra com corte por empresa: fica só o número.
    expect(value(section, "Margem líquida")).not.toHaveTextContent("da regra");
    expect(section.querySelector(".fundamentals__rule")).not.toHaveClass("is-up");
  });

  it("regra desligada: o número fica sem a referência", async () => {
    const state = analysisState();
    state.rules = state.rules.map((r) => (r.rule === "quality_roe" ? { ...r, enabled: false } : r));
    setFundamentals([company()]);
    const { section } = await openSection(/ITSA4/, "ITSA4");
    await waitFor(() => expect(value(section, "Dívida líquida/EBITDA")).toHaveTextContent("da regra de 3,0×"));
    expect(value(section, "ROE")).not.toHaveTextContent("da regra");
  });

  it("FII: P/VP e vacância contra os cortes das regras, inclusive no empate", async () => {
    setFundamentals([fund()]);
    const { section } = await openSection(/KNRI11/, "KNRI11");
    await waitFor(() => expect(value(section, "Vacância física")).toHaveTextContent("15,0%igual à regra de 15%"));
    expect(value(section, "P/VP")).toHaveTextContent("acima da regra de 1,10");
  });

  it("mostra os números da companhia com o período, a fonte e a data", async () => {
    setFundamentals([company()]);
    const { section, user } = await openSection(/ITSA4/, "ITSA4");
    expect(await within(section).findByText("Últimos 12 meses, até 30/09/2026")).toBeInTheDocument();
    expect(value(section, "Receita líquida")).toHaveTextContent(/R\$\s1,5\sbi/);
    expect(value(section, "Lucro líquido")).toHaveTextContent(/R\$\s180\smi/);
    expect(value(section, "ROE")).toHaveTextContent("15,0%");
    expect(value(section, "Margem líquida")).toHaveTextContent("12,0%");
    expect(value(section, "Dívida líquida/EBITDA")).toHaveTextContent("1,0×");
    expect(value(section, "Dívida líquida/patrimônio")).toHaveTextContent("0,3×");
    expect(value(section, "LPA")).toHaveTextContent(/R\$\s1,80/);
    expect(value(section, "VPA")).toHaveTextContent(/R\$\s11,00/);
    expect(value(section, "Anos com lucro")).toHaveTextContent("4 de 5");
    expect(value(section, "Anos com caixa operacional positivo")).toHaveTextContent("5 de 5");
    expect(value(section, "Receita, CAGR 5 anos")).toHaveTextContent("+10,0% a.a.");
    expect(value(section, "Lucro, CAGR 5 anos")).toHaveTextContent("−3,2% a.a.");
    // A fonte não ocupa a folha: abre no ⓘ.
    expect(section).not.toHaveTextContent("Fonte:");
    await openSource(user, section);
    expect(section).toHaveTextContent("Fonte: CVM, ITR de 30/09/2026 · conferido em 26/11/2026");
    expect(section).toHaveTextContent("EBITDA aproximado: EBIT + depreciação e amortização.");
    expect(within(section).queryByText(/recuperação judicial/)).toBeNull();
  });

  it("sem trimestre depois do exercício, diz que é o exercício", async () => {
    const annual = samplePeriod({
      period_end: "2025-12-31",
      sources: [{ kind: "annual", reference_date: "2025-12-31", version: 2, scope: "individual", column: "current" }],
    });
    setFundamentals([
      company({
        trailing: annual,
        latest_filing: { kind: "annual", reference_date: "2025-12-31", version: 2, scope: "individual", column: "current" },
        synced_at: null,
      }),
    ]);
    const { section, user } = await openSection(/ITSA4/, "ITSA4");
    expect(await within(section).findByText("Exercício encerrado em 31/12/2025")).toBeInTheDocument();
    await openSource(user, section);
    expect(section).toHaveTextContent("Fonte: CVM, DFP de 31/12/2025.");
  });

  it("com o olho fechado, R$ sai mascarado e o percentual fica", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    setFundamentals([company(), fund()]);
    const { section, user } = await openSection(/ITSA4/, "ITSA4");
    expect(await within(section).findByText("ROE")).toBeInTheDocument();
    expect(value(section, "Receita líquida")).toHaveTextContent(MASK_BRL);
    expect(value(section, "Lucro líquido")).toHaveTextContent(MASK_BRL);
    expect(value(section, "LPA")).toHaveTextContent(MASK_BRL);
    expect(value(section, "VPA")).toHaveTextContent(MASK_BRL);
    expect(value(section, "ROE")).toHaveTextContent("15,0%");
    expect(section.textContent).not.toMatch(/R\$\s*\d/);
    for (const element of section.querySelectorAll("[title], [aria-label]")) {
      expect(element.getAttribute("title") ?? "").not.toMatch(/R\$\s*\d/);
      expect(element.getAttribute("aria-label") ?? "").not.toMatch(/R\$\s*\d/);
    }

    await user.keyboard("{Escape}");
    await user.click(await screen.findByRole("button", { name: /KNRI11/ }));
    const dialog = await screen.findByRole("dialog", { name: "KNRI11" });
    await user.click(within(dialog).getByRole("tab", { name: "Fundamentos" }));
    const fundSection = within(dialog).getByRole("region", { name: "Fundamentos" });
    expect(await within(fundSection).findByText("P/VP")).toBeInTheDocument();
    expect(value(fundSection, "Valor patrimonial por cota")).toHaveTextContent(MASK_BRL);
    expect(value(fundSection, "Patrimônio líquido")).toHaveTextContent(MASK_BRL);
    expect(value(fundSection, "P/VP")).toHaveTextContent("1,42");
    expect(fundSection.textContent).not.toMatch(/R\$\s*\d/);
  });

  it("banco: só lucro, ROE e anos com lucro; o resto diz que não se aplica, e por quê", async () => {
    const missing = { value: null, gap: "financial_template" as const };
    setFundamentals([
      company({
        template: "bank",
        trailing: samplePeriod({
          template: "bank",
          revenue: missing,
          net_margin: missing,
          net_debt_to_ebitda: missing,
          net_debt_to_equity: missing,
          roe: { value: null, gap: "non_positive_base" },
        }),
        positive_operating_cash_years: { positive: 0, known: 0, window: 5, gap: "financial_template" },
        revenue_cagr: missing,
        earnings_cagr: { value: null, gap: "non_positive_endpoint" },
        earnings_per_share: { value: null, gap: "no_shares" },
      }),
    ]);
    const { section } = await openSection(/ITSA4/, "ITSA4");
    expect(await within(section).findByText("Lucro líquido")).toBeInTheDocument();
    // O indicador aparece com "não se aplica", nunca com um número ou um zero.
    for (const label of ["Receita líquida", "Margem líquida", "Dívida líquida/EBITDA", "Dívida líquida/patrimônio", "Receita, CAGR 5 anos", "Anos com caixa operacional positivo"]) {
      expect(value(section, label)).toHaveTextContent("não se aplica");
      expect(within(value(section, label)).getByText("não se aplica")).toHaveAttribute("title", GAP_TEXT.financial_template);
    }
    expect(section).toHaveTextContent(NOT_APPLICABLE_TEXT.bank);
    // O número que falta é um traço com o motivo, nunca um zero.
    expect(value(section, "ROE")).toHaveTextContent("—");
    expect(within(value(section, "ROE")).getByText(GAP_TEXT.non_positive_base)).toHaveClass("sr-only");
    expect(within(value(section, "Lucro, CAGR 5 anos")).getByText(GAP_TEXT.non_positive_endpoint)).toBeInTheDocument();
    expect(within(value(section, "LPA")).getByText(GAP_TEXT.no_shares)).toBeInTheDocument();
  });

  it("seguradora e companhia sem história suficiente", async () => {
    setFundamentals([
      company({
        template: "insurer",
        trailing: null,
        profitable_years: { positive: 0, known: 0, window: 5, gap: "no_filing" },
        earnings_cagr: { value: null, gap: "insufficient_history" },
      }),
    ]);
    const { section } = await openSection(/ITSA4/, "ITSA4");
    expect(await within(section).findByText(NOT_APPLICABLE_TEXT.insurer)).toBeInTheDocument();
    expect(within(section).queryByText("ROE")).toBeNull();
    expect(within(value(section, "Anos com lucro")).getByText(GAP_TEXT.no_filing)).toBeInTheDocument();
  });

  it("holding: margem e dívida sobre EBITDA não se aplicam, em vez de margem acima de 100%", async () => {
    const holding = { value: null, gap: "holding" as const };
    setFundamentals([
      company({
        holding: true,
        trailing: samplePeriod({ net_margin: holding, ebitda_margin: holding, net_debt_to_ebitda: holding }),
        revenue_cagr: holding,
      }),
    ]);
    const { section } = await openSection(/ITSA4/, "ITSA4");
    expect(await within(section).findByText("Margem líquida")).toBeInTheDocument();
    expect(value(section, "Margem líquida")).toHaveTextContent("não se aplica");
    expect(value(section, "Dívida líquida/EBITDA")).toHaveTextContent("não se aplica");
    expect(value(section, "Receita, CAGR 5 anos")).toHaveTextContent("não se aplica");
    expect(within(value(section, "Margem líquida")).getByText("não se aplica")).toHaveAttribute("title", GAP_TEXT.holding);
    // O que vale para holding continua com número.
    expect(value(section, "Receita líquida")).toHaveTextContent(/R\$\s1,5\sbi/);
    expect(value(section, "ROE")).toHaveTextContent("15,0%");
    expect(value(section, "Dívida líquida/patrimônio")).toHaveTextContent("0,3×");
    expect(section).toHaveTextContent(NOT_APPLICABLE_TEXT.holding);
  });

  it("avisa recuperação judicial e outra situação do emissor", async () => {
    setFundamentals([company({ judicial_recovery: true, issuer_status: "EM RECUPERAÇÃO JUDICIAL OU EQUIVALENTE" })]);
    const first = await openSection(/ITSA4/, "ITSA4");
    expect(await within(first.section).findByText(/Em recuperação judicial, segundo o cadastro da CVM/)).toBeInTheDocument();
  });

  it("mostra a situação do emissor quando não é a operacional", async () => {
    setFundamentals([company({ judicial_recovery: false, issuer_status: "FALIDA" })]);
    const { section } = await openSection(/ITSA4/, "ITSA4");
    expect(await within(section).findByText(/Situação na CVM: falida/)).toBeInTheDocument();
  });

  it("FII: valor patrimonial, P/VP com o preço ao vivo e vacância", async () => {
    setFundamentals([fund()]);
    const { section, user } = await openSection(/KNRI11/, "KNRI11");
    expect(await within(section).findByText("Valor patrimonial por cota")).toBeInTheDocument();
    expect(value(section, "Valor patrimonial por cota")).toHaveTextContent(/R\$\s100,00/);
    // 142 (o preço da carteira) ÷ 100, não o 0,9 da última leitura.
    expect(value(section, "P/VP")).toHaveTextContent("1,42");
    expect(value(section, "Vacância física")).toHaveTextContent("15,0%");
    expect(value(section, "Patrimônio líquido")).toHaveTextContent(/R\$\s1\sbi/);
    await openSource(user, section);
    expect(section).toHaveTextContent("Fonte: CVM, informe mensal de 10/2026; vacância do trimestre encerrado em 30/09/2026 · conferido em 26/11/2026.");
  });

  it("FII: a régua do P/VP marca o 1, e caixa, liquidez e CAGRs ficam ao lado do CDI e do juro real", async () => {
    setFundamentals([fund()]);
    const { section } = await openSection(/KNRI11/, "KNRI11");
    expect(await within(section).findByText("Caixa")).toBeInTheDocument();
    // A régua diz onde a cotação está em relação ao VP, sem juízo.
    expect(within(section).getByRole("img", { name: "P/VP 1,42: 42% acima do valor patrimonial" })).toBeInTheDocument();
    expect(value(section, "Caixa")).toHaveTextContent("6,4% do ativo");
    expect(value(section, "Liquidez média diária")).toHaveTextContent(/R\$\s8,4\smi/);
    expect(value(section, "Liquidez média diária")).toHaveTextContent(/R\$\s7,9\smi em 90/);
    expect(value(section, "Proventos por cota, CAGR")).toHaveTextContent("+5,2% a.a. 3 anos");
    expect(value(section, "Proventos por cota, CAGR")).toHaveTextContent("+4,1% a.a. em 5 anos");
    expect(value(section, "Cota, CAGR")).toHaveTextContent("−1,8% a.a. 3 anos");
    expect(value(section, "Cota, CAGR")).toHaveTextContent("+1,2% a.a. em 5 anos");
    const yieldValue = value(section, "Rendimento 12 meses");
    expect(yieldValue).toHaveTextContent("9,3%");
    expect(yieldValue).toHaveTextContent("CDI 12 meses líquido 12,1% · juro real 7,1%");
  });

  it("FII sem histórico de mercado lido: só os números do informe", async () => {
    setFundamentals([
      fund({
        market: null,
        price_to_book: { value: 0.9, gap: null },
      }),
    ]);
    const { section } = await openSection(/KNRI11/, "KNRI11");
    expect(await within(section).findByText("Vacância física")).toBeInTheDocument();
    expect(within(section).queryByText("Liquidez média diária")).toBeNull();
  });

  it("FII com o olho fechado: a liquidez sai mascarada", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    setFundamentals([fund({ market: sampleFundMarket({ dividend_cagr_5y: { value: null, gap: "insufficient_history" } }) })]);
    const { section } = await openSection(/KNRI11/, "KNRI11");
    expect(await within(section).findByText("Liquidez média diária")).toBeInTheDocument();
    expect(value(section, "Liquidez média diária")).toHaveTextContent(MASK_BRL);
    expect(section.textContent).not.toMatch(/R\$\s*\d/);
    expect(within(value(section, "Proventos por cota, CAGR")).getByText(GAP_TEXT.insufficient_history)).toBeInTheDocument();
  });

  it("FII de papel e sem cotas: o motivo no lugar do número", async () => {
    setFundamentals([
      fund({
        vacancy: { value: null, gap: "no_rental_property" },
        vacancy_reference_date: null,
        nav_per_share: { value: null, gap: "no_shares" },
        price_to_book: { value: null, gap: "no_shares" },
        net_assets: { value: null, gap: "not_reported" },
        synced_at: null,
      }),
    ]);
    const { section, user } = await openSection(/KNRI11/, "KNRI11");
    expect(await within(section).findByText("Vacância física")).toBeInTheDocument();
    expect(within(value(section, "Vacância física")).getByText(GAP_TEXT.no_rental_property)).toBeInTheDocument();
    expect(within(value(section, "P/VP")).getByText(GAP_TEXT.no_shares)).toBeInTheDocument();
    expect(within(value(section, "Valor patrimonial por cota")).getByText(GAP_TEXT.no_shares)).toBeInTheDocument();
    await openSource(user, section);
    expect(section).toHaveTextContent("Fonte: CVM, informe mensal de 10/2026.");
  });

  it("vacância com o informe mais novo deixado de fora: mostra a do trimestre anterior e diz qual ficou de fora", async () => {
    setFundamentals([fund({ vacancy: { value: 0.052, gap: null }, vacancy_reference_date: "2026-06-30", vacancy_skipped: "2026-09-30" })]);
    const { section, user } = await openSection(/KNRI11/, "KNRI11");
    await waitFor(() => expect(value(section, "Vacância física")).toHaveTextContent("5,2%"));
    expect(value(section, "Vacância física")).toHaveTextContent(
      "informe de 30/09/2026 fora: quase todos os imóveis declaram 100% vagos (trimestre de 30/06/2026)",
    );
    await openSource(user, section);
    expect(section).toHaveTextContent("vacância do trimestre encerrado em 30/06/2026");
  });

  it("vacância sem trimestre válido: o motivo, e o informe que ficou de fora", async () => {
    setFundamentals([fund({ vacancy: { value: null, gap: "implausible" }, vacancy_reference_date: "2026-09-30", vacancy_skipped: "2026-09-30" })]);
    const { section } = await openSection(/KNRI11/, "KNRI11");
    await waitFor(() => expect(within(value(section, "Vacância física")).getByText(GAP_TEXT.implausible)).toBeInTheDocument());
    expect(value(section, "Vacância física")).toHaveTextContent("informe de 30/09/2026 fora: quase todos os imóveis declaram 100% vagos");
    expect(value(section, "Vacância física")).not.toHaveTextContent("trimestre de");
  });

  it("sem fundamentos: diz por quê", async () => {
    setFundamentals([
      { asset_id: "a-itsa", symbol: "ITSA4", kind: "unsupported", company: null, fund: null, reason: "no_cvm_code" },
    ]);
    const { section, user } = await openSection(/ITSA4/, "ITSA4");
    expect(await within(section).findByText(UNSUPPORTED_TEXT.no_cvm_code)).toBeInTheDocument();
    await user.keyboard("{Escape}");
    // O FII sem entrada ainda está sendo buscado.
    await user.click(await screen.findByRole("button", { name: /KNRI11/ }));
    const dialog = await screen.findByRole("dialog", { name: "KNRI11" });
    await user.click(within(dialog).getByRole("tab", { name: "Fundamentos" }));
    expect(await within(dialog).findByText(UNSUPPORTED_TEXT.pending)).toBeInTheDocument();
  });

  it("cripto e renda fixa não têm a seção", async () => {
    const rendered = renderApp("carteira");
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    await rendered.user.click(screen.getByRole("button", { name: /BTC/ }));
    const dialog = await screen.findByRole("dialog", { name: "BTC" });
    expect(within(dialog).queryByRole("region", { name: "Fundamentos" })).toBeNull();
  });

  it("erro do servidor: avisa sem quebrar a folha", async () => {
    server.use(http.get("/api/v1/market/assets/:symbol/fundamentals", () => HttpResponse.json({ code: "internal" }, { status: 500 })));
    const { section } = await openSection(/ITSA4/, "ITSA4");
    expect(await within(section).findByText("Não consegui carregar os fundamentos agora.")).toBeInTheDocument();
  });
});
