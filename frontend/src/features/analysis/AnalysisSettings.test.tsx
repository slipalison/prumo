import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { analysisState } from "../../test/analysisHandlers";
import { defaultMarket } from "../../test/referencesFixtures";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

async function openSettings(path = "ajustes/analise") {
  const rendered = renderApp(path);
  await screen.findByRole("heading", { name: "Regras da análise", level: 1 });
  await screen.findByRole("heading", { name: "Diversificação" });
  return rendered;
}

const lastPut = () => analysisState().saved.at(-1);
const group = (name: string) => within(screen.getByRole("region", { name }));
const limitOf = (name: string | RegExp) => screen.getByRole("textbox", { name });

describe("Ajustes, Análise", () => {
  it("é uma página de Ajustes, com o nome do que ela muda", async () => {
    const { user } = renderApp();
    await screen.findByRole("heading", { name: "Quanto você vai aportar?" });
    const main = screen.getByRole("navigation", { name: "Principal" });
    await user.click(within(main).getByRole("link", { name: "Ajustes" }));
    const sections = await screen.findByRole("navigation", { name: "Páginas de Ajustes" });
    await user.click(within(sections).getByRole("link", { name: "Regras da análise" }));
    expect(await screen.findByRole("heading", { name: "Regras da análise", level: 1 })).toBeInTheDocument();
    expect(window.location.hash).toBe("#/ajustes/analise");
    expect(document.title).toBe("Regras da análise · Ajustes · Prumo");
    // A explicação da tela e o porquê de cada regra ficam no ⓘ.
    expect(screen.queryByText(/A pontuação de uma dimensão é só o percentual/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Sobre as regras da análise" }));
    expect(screen.getByText(/A pontuação de uma dimensão é só o percentual das regras ligadas/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Por que: Pelo menos … da carteira no exterior" }));
    expect(screen.getByText(/inclusive BDR e ETF de exterior/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a análise" })).toHaveAttribute("href", "#/analise");
  });

  it("#/ajustes/saude continua abrindo, agora na Análise, e troca o endereço sem nova entrada no histórico", async () => {
    const before = window.history.length;
    renderApp("ajustes/saude");
    expect(await screen.findByRole("heading", { name: "Regras da análise", level: 1 })).toBeInTheDocument();
    await waitFor(() => expect(window.location.hash).toBe("#/ajustes/analise"));
    const sections = screen.getByRole("navigation", { name: "Páginas de Ajustes" });
    expect(within(sections).getByRole("link", { name: "Regras da análise" })).toHaveAttribute("aria-current", "page");
    // `replaceState`: o histórico não ganha uma entrada para o endereço novo.
    expect(window.history.length).toBeLessThanOrEqual(before + 1);
  });

  it("lista as regras por dimensão, com a Qualidade e as referências à parte", async () => {
    await openSettings();
    expect(within(group("Diversificação").getByRole("list")).getAllByRole("listitem")).toHaveLength(10);
    expect(within(group("Dividendos").getByRole("list")).getAllByRole("listitem")).toHaveLength(6);
    expect(within(group("Rentabilidade").getByRole("list")).getAllByRole("listitem")).toHaveLength(9);
    expect(within(group("Qualidade dos ativos").getByRole("list")).getAllByRole("listitem")).toHaveLength(8);
    expect(screen.getAllByRole("switch")).toHaveLength(33);
    expect(group("Referências de preço").getByRole("textbox", { name: "Rendimento-alvo do Bazin" })).toHaveValue("6");
  });

  it("só as regras com limite editável têm campo; as de índice só ligam e desligam", async () => {
    await openSettings();
    expect(limitOf(/Limite: Pelo menos … da carteira no exterior/)).toHaveValue("10");
    expect(limitOf(/Limite: Volatilidade anualizada de até/)).toHaveValue("20");
    expect(limitOf(/Limite: Nenhum ativo com perda maior que/)).toHaveValue("30");
    expect(screen.queryByRole("textbox", { name: /Limite: A carteira rende ao menos o CDI/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: /Limite: Renda de 12 meses maior/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: /Limite: Toda classe com meta tem ativo/ })).not.toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "A carteira rende ao menos o CDI em 12 meses" })).toBeChecked();
  });

  it("as regras de Qualidade têm limite de percentual do valor, e a de recuperação judicial só liga e desliga", async () => {
    const { user } = await openSettings();
    const roe = limitOf(/Limite: Pelo menos … do valor em ações vem de empresas com ROE de 10% ou mais/);
    expect(roe).toHaveValue("70");
    expect(limitOf(/Limite: Pelo menos … do valor em FIIs vem de fundos com vacância de até 15%/)).toHaveValue("70");
    expect(screen.queryByRole("textbox", { name: /Limite: Nenhuma empresa da carteira está em recuperação judicial/ })).not.toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Nenhuma empresa da carteira está em recuperação judicial" })).toBeChecked();
    await user.clear(roe);
    await user.type(roe, "60");
    await user.click(screen.getByRole("switch", { name: "Nenhuma empresa da carteira está em recuperação judicial" }));
    await user.click(screen.getByRole("button", { name: "Salvar regras" }));
    await screen.findByText("Regras salvas.");
    expect(lastPut()).toEqual({ rules: { quality_roe: { threshold: 60 }, quality_recovery: { enabled: false } } });
    await user.clear(roe);
    await user.type(roe, "101");
    expect(await screen.findByText(/Use um percentual maior que 0 e até 100/)).toBeInTheDocument();
  });

  it("liga e desliga uma regra e só manda o que mudou", async () => {
    const { user } = await openSettings();
    const save = screen.getByRole("button", { name: "Salvar regras" });
    expect(save).toBeDisabled();
    const abroad = screen.getByRole("switch", { name: "Pelo menos … da carteira no exterior" });
    expect(abroad).toBeChecked();
    await user.click(abroad);
    expect(limitOf(/Limite: Pelo menos … da carteira no exterior/)).toBeDisabled();
    await user.click(save);
    await screen.findByText("Regras salvas.");
    expect(lastPut()).toEqual({ rules: { min_abroad: { enabled: false } } });
    expect(analysisState().rules.find((r) => r.rule === "min_abroad")?.enabled).toBe(false);
  });

  it("muda limites com vírgula e o rendimento-alvo do Bazin num pedido só", async () => {
    const { user } = await openSettings();
    const volatility = limitOf(/Limite: Volatilidade anualizada de até/);
    await user.clear(volatility);
    await user.type(volatility, "17,5");
    const sectors = limitOf(/Limite: Ações em pelo menos/);
    await user.clear(sectors);
    await user.type(sectors, "6");
    const bazin = screen.getByRole("textbox", { name: "Rendimento-alvo do Bazin" });
    await user.clear(bazin);
    await user.type(bazin, "7,5");
    await user.click(screen.getByRole("button", { name: "Salvar regras" }));
    await screen.findByText("Regras salvas.");
    expect(lastPut()).toEqual({
      rules: { max_volatility: { threshold: 17.5 }, min_sectors: { threshold: 6 } },
      bazin_yield: 7.5,
    });
    expect(analysisState().analysis.references.bazin_yield).toBe(7.5);
    await waitFor(() => expect(limitOf(/Limite: Volatilidade anualizada de até/)).toHaveValue("17,5"));
    expect(screen.getByRole("textbox", { name: "Rendimento-alvo do Bazin" })).toHaveValue("7,5");
  });

  it("recusa limite que não faz sentido antes de enviar", async () => {
    const { user } = await openSettings();
    const save = screen.getByRole("button", { name: "Salvar regras" });

    const classes = limitOf(/Limite: Dinheiro em pelo menos … classes de ativos/);
    await user.clear(classes);
    await user.type(classes, "8");
    expect(await screen.findByText("Use um número inteiro de 1 a 7.")).toBeInTheDocument();
    expect(classes).toHaveAttribute("aria-invalid", "true");
    expect(save).toBeDisabled();
    await user.clear(classes);
    await user.type(classes, "3");

    const loss = limitOf(/Limite: Nenhum ativo com perda maior que/);
    await user.clear(loss);
    await user.type(loss, "150");
    expect(await screen.findByText(/Use um percentual maior que 0 e até 100/)).toBeInTheDocument();
    await user.clear(loss);
    await user.type(loss, "abc");
    expect(await screen.findByText("Digite um número.")).toBeInTheDocument();

    // Desligar a regra tira a exigência.
    await user.click(screen.getByRole("switch", { name: "Nenhum ativo com perda maior que … desde a compra" }));
    expect(screen.queryByText("Digite um número.")).not.toBeInTheDocument();

    const bazin = screen.getByRole("textbox", { name: "Rendimento-alvo do Bazin" });
    await user.clear(bazin);
    await user.type(bazin, "0");
    expect(await screen.findByText(/Use um percentual maior que 0 e até 100/)).toBeInTheDocument();
    expect(save).toBeDisabled();
    await user.clear(bazin);
    await user.type(bazin, "6");
    expect(save).toBeEnabled();
  });

  it("os prêmios dos FIIs mostram as taxas de hoje com data e fonte, e vão no mesmo pedido", async () => {
    const { user } = await openSettings();
    const references = group("Referências de preço");
    const brick = references.getByRole("textbox", { name: "Prêmio do FII de tijolo" });
    const paper = references.getByRole("textbox", { name: "Prêmio do FII de papel" });
    expect(brick).toHaveValue("2,5");
    expect(paper).toHaveValue("1");
    // O juro real e o CDI de hoje, com a data e o título.
    expect(
      references.getByText(/juro real 7,12% em 19\/11\/2026 \(Tesouro IPCA\+ com Juros Semestrais 2037\)/),
    ).toBeInTheDocument();
    expect(references.getByText(/CDI de 12 meses 14,20% até 18\/11\/2026, 12,07% depois dos 15% de IR/)).toBeInTheDocument();
    // A conta do alvo, no ⓘ de cada prêmio.
    await user.click(references.getByRole("button", { name: "Sobre: Prêmio do FII de tijolo" }));
    expect(references.getByText(/Alvo de hoje: 7,12% \+ 2,5 p\.p\. = 9,62%/)).toBeInTheDocument();
    await user.click(references.getByRole("button", { name: "Sobre: Prêmio do FII de papel" }));
    expect(references.getByText(/Alvo de hoje: 14,20% × 0,85 = 12,07% \+ 1,0 p\.p\. = 13,07%/)).toBeInTheDocument();

    const save = screen.getByRole("button", { name: "Salvar regras" });
    await user.clear(brick);
    await user.type(brick, "25");
    expect(await references.findByText("Use de 0 a 20 pontos percentuais.")).toBeInTheDocument();
    expect(save).toBeDisabled();
    await user.clear(brick);
    await user.type(brick, "3,125");
    expect(await references.findByText("Use até duas casas decimais.")).toBeInTheDocument();
    await user.clear(brick);
    await user.type(brick, "3");
    await user.clear(paper);
    await user.type(paper, "0,5");
    await user.click(save);
    await screen.findByText("Regras salvas.");
    expect(lastPut()).toEqual({ brick_premium: 3, paper_premium: 0.5 });
    expect(analysisState().analysis.references.market.brick_premium).toBe(3);
    expect(analysisState().analysis.references.market.brick_target).toBe(10.12);
    // O padrão de fábrica a um toque.
    await waitFor(() => expect(references.getByRole("textbox", { name: "Prêmio do FII de tijolo" })).toHaveValue("3"));
    await user.click(references.getByRole("button", { name: "Voltar para 2,5 p.p." }));
    expect(references.getByRole("textbox", { name: "Prêmio do FII de tijolo" })).toHaveValue("2,5");
  });

  it("sem as taxas guardadas ainda, diz isso em vez de um alvo", async () => {
    const references = analysisState().analysis.references;
    analysisState().analysis = {
      ...analysisState().analysis,
      references: {
        ...references,
        market: { ...references.market, real_rate: null, cdi_12m: null, brick_target: null, paper_target: null },
      },
    };
    await openSettings();
    const panel = group("Referências de preço");
    expect(panel.getByText(/juro real do Tesouro ainda não lido/)).toBeInTheDocument();
    expect(panel.getByText(/CDI de 12 meses ainda não guardado/)).toBeInTheDocument();
  });

  it("os limites de contagem vão até o máximo de cada regra", async () => {
    const { user } = await openSettings();
    const assets = limitOf(/Limite: Pelo menos … ativos na carteira/);
    await user.clear(assets);
    await user.type(assets, "100");
    expect(screen.queryByText("Use um número inteiro de 1 a 100.")).not.toBeInTheDocument();
    await user.clear(assets);
    await user.type(assets, "101");
    expect(await screen.findByText("Use um número inteiro de 1 a 100.")).toBeInTheDocument();
    const months = limitOf(/Limite: Provento recebido em pelo menos/);
    await user.clear(months);
    await user.type(months, "13");
    expect(await screen.findByText("Use um número inteiro de 1 a 12.")).toBeInTheDocument();
  });

  it("volta ao limite de fábrica e descarta mudanças", async () => {
    const { user } = await openSettings();
    const input = limitOf(/Limite: Os 5 maiores/);
    expect(screen.queryByRole("button", { name: /Voltar para/ })).not.toBeInTheDocument();
    await user.clear(input);
    await user.type(input, "80");
    await user.click(screen.getByRole("button", { name: "Voltar para 60%" }));
    expect(input).toHaveValue("60");
    expect(screen.getByRole("button", { name: "Salvar regras" })).toBeDisabled();

    await user.type(input, "5");
    await user.click(screen.getByRole("button", { name: "Descartar mudanças" }));
    expect(input).toHaveValue("60");
    expect(screen.queryByRole("button", { name: "Descartar mudanças" })).not.toBeInTheDocument();
  });

  it("mostra o erro do servidor ao salvar e deixa a mudança na tela", async () => {
    server.use(
      http.put("/api/v1/analysis/rules", () =>
        HttpResponse.json(
          { type: "urn:prumo:error:validation_failed", title: "Dados inválidos", status: 422, code: "validation_failed", detail: "min_abroad: limite ruim." },
          { status: 422, headers: { "Content-Type": "application/problem+json" } },
        ),
      ),
    );
    const { user } = await openSettings();
    await user.click(screen.getByRole("switch", { name: "Pelo menos … da carteira no exterior" }));
    await user.click(screen.getByRole("button", { name: "Salvar regras" }));
    expect(await screen.findByText(/min_abroad: limite ruim\./)).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Pelo menos … da carteira no exterior" })).not.toBeChecked();
  });

  it("mostra o erro com tentar de novo", async () => {
    let fail = true;
    server.use(
      http.get("/api/v1/analysis/rules", () =>
        fail
          ? HttpResponse.json({ code: "internal", status: 500 }, { status: 500, headers: { "Content-Type": "application/problem+json" } })
          : HttpResponse.json({ rules: analysisState().rules, bazin_yield: 6, market: defaultMarket() }),
      ),
    );
    const { user } = renderApp("ajustes/analise");
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText(/Algo deu errado do nosso lado/)).toBeInTheDocument();
    fail = false;
    await user.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { name: "Diversificação" })).toBeInTheDocument();
  });

  describe("a barra de salvar", () => {
    const bar = () => screen.getByRole("group", { name: "Salvar alterações" });

    it("fica presa, diz o que mudou e o botão espera a primeira mudança", async () => {
      const { user } = await openSettings();
      const status = () => within(bar()).getByRole("status");
      expect(status()).toHaveTextContent("Nenhuma mudança por salvar.");
      expect(within(bar()).getByRole("button", { name: "Salvar regras" })).toBeDisabled();
      expect(within(bar()).queryByRole("button", { name: "Descartar mudanças" })).not.toBeInTheDocument();

      // Ligar e mexer no limite da mesma regra é uma mudança só; o Bazin e cada prêmio contam à parte.
      await user.click(screen.getByRole("switch", { name: "Pelo menos … da carteira no exterior" }));
      expect(status()).toHaveTextContent("1 mudança por salvar.");
      const volatility = limitOf(/Limite: Volatilidade anualizada de até/);
      await user.clear(volatility);
      await user.type(volatility, "17,5");
      const bazin = screen.getByRole("textbox", { name: "Rendimento-alvo do Bazin" });
      await user.clear(bazin);
      await user.type(bazin, "7,5");
      expect(status()).toHaveTextContent("3 mudanças por salvar.");
      expect(within(bar()).getByRole("button", { name: "Salvar regras" })).toBeEnabled();

      await user.click(within(bar()).getByRole("button", { name: "Descartar mudanças" }));
      expect(status()).toHaveTextContent("Nenhuma mudança por salvar.");
      expect(volatility).toHaveValue("20");
    });

    it("com campo errado diz quantos corrigir, em vez de ficar apagada sem motivo", async () => {
      const { user } = await openSettings();
      const classes = limitOf(/Limite: Dinheiro em pelo menos … classes de ativos/);
      await user.clear(classes);
      await user.type(classes, "8");
      expect(within(bar()).getByRole("status")).toHaveTextContent("Corrija 1 campo para salvar.");
      expect(within(bar()).getByRole("button", { name: "Salvar regras" })).toBeDisabled();
    });

    it("salva pela barra e volta a dizer que não há mudança", async () => {
      const { user } = await openSettings();
      await user.click(screen.getByRole("switch", { name: "Pelo menos … da carteira no exterior" }));
      await user.click(within(bar()).getByRole("button", { name: "Salvar regras" }));
      await screen.findByText("Regras salvas.");
      await waitFor(() => expect(within(bar()).getByRole("status")).toHaveTextContent("Nenhuma mudança por salvar."));
    });
  });

  it("marca as siglas das regras uma vez por painel, e só a sigla, não a frase", async () => {
    await openSettings();
    const quality = group("Qualidade dos ativos");
    for (const name of ["ROE", "EBITDA", "P/VP", "vacância"]) {
      expect(quality.getAllByRole("button", { name })).toHaveLength(1);
    }
    // O texto da regra continua inteiro para quem lê.
    expect(quality.getByRole("switch", { name: /ROE de 10% ou mais/ })).toBeInTheDocument();
    const references = group("Referências de preço");
    expect(references.getByRole("button", { name: "Bazin" })).toBeInTheDocument();
    expect(references.getAllByRole("button", { name: "p.p." })).toHaveLength(1);
    expect(references.getAllByRole("button", { name: "FII" })).toHaveLength(1);
  });
});
