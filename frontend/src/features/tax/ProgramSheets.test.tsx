import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { PRINT_CLASS } from "./programExport";

/* A declaração ficha a ficha, com a carteira FICTÍCIA do servidor falso (test/taxHandlers.ts). */

const MONEY = /R\$\s*\d/;

async function openSheets() {
  const rendered = renderApp("impostos/declaracao");
  await screen.findByRole("heading", { level: 1, name: "O que vai na declaração?" });
  await screen.findByRole("article", { name: "Bem: ITSA4" });
  return rendered;
}

function useClipboard() {
  const writeText = vi.fn(() => Promise.resolve());
  Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
  return writeText;
}

const field = (root: HTMLElement, label: string) => {
  const term = within(root).getByText(label, { selector: "dt" });
  return term.closest(".tax-field") as HTMLElement;
};

afterEach(() => vi.restoreAllMocks());

describe("Declaração ficha a ficha", () => {
  it("abre à vista, com o título do que há para preencher e o porquê de não haver arquivo", async () => {
    await openSheets();
    expect(
      screen.getByRole("heading", { name: "Declaração de 2026: 4 bens, 4 linhas de rendimento e 8 meses de renda variável" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ficha a ficha" })).toHaveAttribute("aria-pressed", "true");
    const why = screen.getByRole("note", { name: "Por que não há arquivo para importar" });
    expect(why).toHaveTextContent("Sem arquivo para importar.");
    expect(screen.getByRole("region", { name: "Passo a passo" })).toHaveTextContent("Passo a passo no IRPF 2027");
  });

  it("Bens e Direitos: cada campo na ordem da ficha, com as duas situações, e o Copiar leva o valor", async () => {
    const { user } = await openSheets();
    const writeText = useClipboard();
    const itsa = screen.getByRole("article", { name: "Bem: ITSA4" });
    expect(field(itsa, "Grupo")).toHaveTextContent("03 – Participações societárias");
    expect(field(itsa, "CNPJ")).toHaveTextContent("00.000.000/0001-91");
    expect(field(itsa, "Discriminação")).toHaveTextContent(
      "2.500 ações (EMPRESA EXEMPLO S.A., CNPJ 00.000.000/0001-91, código de negociação ITSA4). Custo de aquisição: R$ 25.000,00, preço médio de R$ 10,00 por ação.",
    );
    expect(field(itsa, "Situação em 31/12/2025 (R$)")).toHaveTextContent(/R\$\s19\.000,00/);
    await user.click(within(itsa).getByRole("button", { name: "Copiar Situação em 31/12/2026 (R$), ITSA4" }));
    expect(writeText).toHaveBeenCalledWith("25000,00");
    expect(await screen.findByText("Copiado: Situação em 31/12/2026 (R$), ITSA4.")).toBeInTheDocument();

    const sold = screen.getByRole("article", { name: "Bem: XMPL3" });
    expect(sold).toHaveTextContent("vendido no ano");
    expect(field(sold, "Discriminação")).toHaveTextContent(/^Discriminação\s*Sem posição em 31\/12\/2026\./);
    expect(field(sold, "CNPJ")).toHaveTextContent("Não encontrado no cadastro da CVM");
    expect(within(field(sold, "CNPJ")).queryByRole("button")).toBeNull();
    expect(screen.getByRole("article", { name: "Bem: KNRI11" })).toHaveTextContent("novo no ano");
    expect(within(screen.getByRole("article", { name: "Bem: BTC" })).queryByText("CNPJ", { selector: "dt" })).toBeNull();
  });

  it("Rendimentos: uma ficha por fonte pagadora, com o código", async () => {
    const { user } = await openSheets();
    const writeText = useClipboard();
    const jcp = screen.getByRole("article", { name: "Rendimento: código 10, EMPRESA EXEMPLO S.A." });
    expect(field(jcp, "Valor (R$)")).toHaveTextContent(/R\$\s165,00/);
    expect(jcp).toHaveTextContent(/Bruto R\$\s200,00, IR retido R\$\s35,00\./);
    await user.click(within(jcp).getByRole("button", { name: "Copiar CNPJ da fonte pagadora, código 10, EMPRESA EXEMPLO S.A." }));
    expect(writeText).toHaveBeenCalledWith("00.000.000/0001-91");
    const own = screen.getByRole("article", { name: "Rendimento: código 20, suas vendas" });
    expect(own).toHaveTextContent("lucro das suas vendas");
    expect(screen.queryByRole("article", { name: /código 05/ })).toBeNull();
  });

  it("Renda variável mês a mês: o que se digita, o que o programa calcula e o imposto pago", async () => {
    await openSheets();
    const may = screen.getByRole("article", { name: "Renda variável: maio" });
    const common = within(may).getByRole("region", { name: "Operações comuns e day trade, maio" });
    expect(field(common, "Mercado à vista – ações (operações comuns)")).toHaveTextContent(/R\$\s3\.000,00/);
    expect(field(common, "Imposto retido na fonte (Lei 11.033/2004) no mês")).toHaveTextContent(/R\$\s1,20.*Pela regra/);
    const computed = within(common).getByRole("table", { name: /O programa calcula \(confira\): Operações comuns e day trade, maio/ });
    expect(within(computed).getByRole("row", { name: /Imposto devido/ })).toHaveTextContent(/R\$\s450,00/);
    expect(field(may, "Imposto pago (DARF 6015)")).toHaveTextContent(/Não marcado como pago.*DARF de R\$\s448,80, vencimento 30\/06\/2026/);

    const april = screen.getByRole("article", { name: "Renda variável: abril" });
    expect(field(april, "Imposto pago (DARF 6015)")).toHaveTextContent(/R\$\s16,00.*Marcado como pago/);
    // O Fiagro de agosto fica no bloco próprio, com o prejuízo a compensar.
    const august = screen.getByRole("article", { name: "Renda variável: agosto" });
    const fiagro = within(august).getByRole("region", { name: "Fiagro, agosto" });
    expect(within(fiagro).getByRole("row", { name: /Prejuízo a compensar/ })).toHaveTextContent(/R\$\s100,00/);
    // A cripto vai no GCAP.
    expect(screen.getByRole("article", { name: "Renda variável: setembro" })).toHaveTextContent(/DARF 4600 de R\$\s750,00.*GCAP/);
    // Mês sem nada não ocupa lugar.
    expect(screen.queryByRole("article", { name: "Renda variável: janeiro" })).toBeNull();
  });

  it("os DARFs do ano, com a marca de pago e o ponto a confirmar", async () => {
    await openSheets();
    const table = screen.getByRole("table", { name: /^DARFs do ano/ });
    expect(within(table).getByRole("row", { name: /abril de 2026/ })).toHaveTextContent(/Sim, marcado em/);
    expect(within(table).getByRole("row", { name: /maio de 2026/ })).toHaveTextContent("Não marcado");
    expect(within(table).getByRole("row", { name: /setembro de 2026/ })).toHaveTextContent("4600");
    expect(screen.getByRole("button", { name: "Ponto a confirmar com contador: DARF pago em qual ficha" })).toBeInTheDocument();
  });

  it("baixa cada ficha em CSV para o Excel e imprime só as fichas", async () => {
    const { user } = await openSheets();
    const blobs: Blob[] = [];
    URL.createObjectURL = vi.fn((blob: Blob) => {
      blobs.push(blob);
      return "blob:prumo";
    });
    URL.revokeObjectURL = vi.fn();
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => undefined);
    await user.click(screen.getByRole("button", { name: "Baixar Bens e Direitos em CSV" }));
    expect(click).toHaveBeenCalledTimes(1);
    const link = click.mock.contexts[0] as HTMLAnchorElement;
    expect(link.download).toBe("prumo-irpf-2027-bens-e-direitos.csv");
    expect(blobs[0]?.type).toBe("text/csv;charset=utf-8");
    const text = new TextDecoder().decode(await new Response(blobs[0]).arrayBuffer());
    expect(text.startsWith("Ativo;Grupo;")).toBe(true); // o TextDecoder tira o BOM, que está lá.
    const bytes = new Uint8Array(await new Response(blobs[0]).arrayBuffer());
    expect([...bytes.slice(0, 3)]).toEqual([0xef, 0xbb, 0xbf]);
    expect(text).toContain("ITSA4;03;01;105;00.000.000/0001-91;Sim;ITSA4;");
    expect(text).toContain(";19000,00;25000,00\r\n");

    for (const name of ["Rendimentos", "Renda Variável", "DARFs"]) {
      await user.click(screen.getByRole("button", { name: `Baixar ${name} em CSV` }));
    }
    expect(blobs).toHaveLength(4);

    const print = vi.fn();
    window.print = print;
    await user.click(screen.getByRole("button", { name: "Imprimir ou salvar em PDF" }));
    expect(print).toHaveBeenCalled();
    expect(document.documentElement).toHaveClass(PRINT_CLASS);
    window.dispatchEvent(new Event("afterprint"));
    expect(document.documentElement).not.toHaveClass(PRINT_CLASS);
  });

  it("download que falha e copiar sem área de transferência avisam", async () => {
    const { user } = await openSheets();
    URL.createObjectURL = vi.fn(() => {
      throw new Error("sem blob");
    });
    await user.click(screen.getByRole("button", { name: "Baixar DARFs em CSV" }));
    expect(await screen.findByText("Não consegui baixar o arquivo.")).toBeInTheDocument();
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: () => Promise.reject(new Error("bloqueado")) },
      configurable: true,
    });
    await user.click(screen.getByRole("button", { name: "Copiar Código de negociação, ITSA4" }));
    expect(await screen.findByText("Não consegui copiar. Selecione o texto e copie à mão.")).toBeInTheDocument();
  });

  it("com o olho fechado, nada de R$ nem quantidade na tela, e o Copiar leva o valor de verdade", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { user } = await openSheets();
    const writeText = useClipboard();
    const panel = screen.getByRole("region", { name: /^Declaração de 2026/ });
    const heard: string[] = [];
    const walker = document.createTreeWalker(panel, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) heard.push(node.textContent ?? "");
    for (const element of panel.querySelectorAll("*")) {
      for (const attribute of ["aria-label", "title"]) {
        const value = element.getAttribute(attribute);
        if (value) heard.push(value);
      }
    }
    for (const text of heard) expect(text).not.toMatch(MONEY);
    expect(panel).not.toHaveTextContent("2.500");
    expect(panel).toHaveTextContent("Com os valores ocultos, a impressão sai mascarada.");
    const itsa = screen.getByRole("article", { name: "Bem: ITSA4" });
    expect(field(itsa, "Discriminação")).toHaveTextContent("•• ações");
    await user.click(within(itsa).getByRole("button", { name: "Copiar Discriminação, ITSA4" }));
    expect(writeText).toHaveBeenCalledWith(expect.stringContaining("2.500 ações"));
  });

  it("as fichas fora do ar não derrubam a declaração", async () => {
    server.use(
      http.get("/api/v1/tax/irpf/:year/program", () =>
        HttpResponse.json(
          { title: "Falha", status: 500, code: "internal", detail: "Erro interno." },
          { status: 500, headers: { "Content-Type": "application/problem+json" } },
        ),
      ),
    );
    const { user } = renderApp("impostos/declaracao");
    expect(await screen.findByText(/Não consegui montar as fichas/)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: /^Declaração de 2026: 2 bens e 4 linhas de rendimento$/ })).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: "Resumo" }));
    expect(await screen.findByRole("table", { name: /^Bens e Direitos/ })).toBeInTheDocument();
  });
});
