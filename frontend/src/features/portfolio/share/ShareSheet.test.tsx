import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { HIDE_VALUES_KEY } from "../../../lib/privacy";
import { renderApp } from "../../../test/render";
import { samplePerformance } from "../../../test/performanceHandlers";
import { server } from "../../../test/server";
import * as raster from "./shareRaster";

// O happy-dom não desenha em canvas nem decodifica imagem: o PNG sai de um blob
// falso (o desenho em si está provado em `shareRaster.test.ts` e conferido no navegador).
vi.mock("./shareRaster", async (original) => ({
  ...(await original<typeof import("./shareRaster")>()),
  svgToPng: vi.fn(() => Promise.resolve(new Blob(["png"], { type: "image/png" }))),
  canShareFile: vi.fn(() => false),
  downloadFile: vi.fn(),
  shareFile: vi.fn(() => Promise.resolve(true)),
  printCard: vi.fn(),
}));

beforeEach(() => {
  vi.mocked(raster.canShareFile).mockReturnValue(false);
  server.use(http.get("/api/v1/performance", () => HttpResponse.json(samplePerformance())));
});

async function openSheet() {
  const rendered = renderApp("carteira");
  await screen.findByRole("heading", { name: "A carteira está na meta?" });
  await rendered.user.click(screen.getByRole("button", { name: "Compartilhar" }));
  const dialog = await screen.findByRole("dialog", { name: "Compartilhar a carteira" });
  // A prévia só aparece com as fontes e o desempenho prontos.
  await within(dialog).findByRole("img", { name: /Renda Fixa está/ });
  return { ...rendered, dialog };
}

/** O SVG que a prévia mostra, decodificado do endereço da imagem. */
function previewSvg(dialog: HTMLElement): string {
  const src = within(dialog).getByRole("img", { name: /Renda Fixa está/ }).getAttribute("src") ?? "";
  return decodeURIComponent(src.slice(src.indexOf(",") + 1));
}

describe("Compartilhar a carteira", () => {
  it("a folha abre com a prévia do cartão: títulos-conclusão, só percentuais e nenhum R$", async () => {
    const { dialog } = await openSheet();
    const preview = within(dialog).getByRole("img", { name: /Renda Fixa está 35,8 p\.p\. acima da meta/ });
    expect(preview).toHaveAccessibleName(/A carteira rendeu 1\.215% do CDI desde 23\/11\/2026/);
    expect(preview).toHaveAccessibleName(/Posição em 25\/11\/2026/);
    const svg = previewSvg(dialog);
    expect(svg).toContain("Renda Fixa está 35,8");
    expect(svg).not.toContain("R$");
    // As fontes do Prumo foram embutidas antes do desenho.
    expect(svg).toContain("@font-face");
    expect(within(dialog).getByRole("switch", { name: /Mostrar valores em R\$/ })).not.toBeChecked();
    expect(within(dialog).getByRole("switch", { name: /Mostrar os ativos/ })).not.toBeChecked();
  });

  it("a opção de R$ muda a prévia; ao fechar e abrir de novo volta desligada", async () => {
    const { dialog, user } = await openSheet();
    await user.click(within(dialog).getByRole("switch", { name: /Mostrar valores em R\$/ }));
    await waitFor(() => expect(previewSvg(dialog)).toContain("R$"));
    expect(within(dialog).getByRole("img", { name: /Patrimônio R\$/ })).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: "Compartilhar" }));
    const again = await screen.findByRole("dialog", { name: "Compartilhar a carteira" });
    expect(within(again).getByRole("switch", { name: /Mostrar valores em R\$/ })).not.toBeChecked();
    await within(again).findByRole("img", { name: /Renda Fixa está/ });
    expect(previewSvg(again)).not.toContain("R$");
  });

  it("com o olho fechado, R$ não dá para ligar e nunca sai no cartão", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { dialog, user } = await openSheet();
    const values = within(dialog).getByRole("switch", { name: /Mostrar valores em R\$/ });
    expect(values).toBeDisabled();
    expect(values).toHaveAccessibleDescription(/Os valores estão ocultos/);
    await user.click(values);
    await user.click(within(dialog).getByRole("switch", { name: /Mostrar os ativos/ }));
    await within(dialog).findByRole("img", { name: /KNRI11/ });
    const svg = previewSvg(dialog);
    expect(svg).not.toContain("R$");
    expect(svg).not.toContain("•");
    expect(within(dialog).getByRole("img", { name: /KNRI11/ }).getAttribute("alt")).not.toMatch(/R\$|•/);
  });

  it("os ativos e o título próprio entram no cartão, o título escapado", async () => {
    const { dialog, user } = await openSheet();
    await user.click(within(dialog).getByRole("switch", { name: /Mostrar os ativos/ }));
    await user.type(within(dialog).getByLabelText("Título do cartão (opcional)"), "Longo & curto");
    await waitFor(() => expect(previewSvg(dialog)).toContain("Longo &amp; curto"));
    expect(previewSvg(dialog)).toContain("KNRI11");
  });

  it("sem série de desempenho, o cartão sai só com a composição e a folha diz por quê", async () => {
    server.use(http.get("/api/v1/performance", () => HttpResponse.json(samplePerformance({ return_percent: null, window: null }))));
    const { dialog } = await openSheet();
    expect(within(dialog).getByText(/Sem a rentabilidade de 12 meses/)).toBeInTheDocument();
    expect(previewSvg(dialog)).not.toContain("RENTABILIDADE");
  });

  it("baixa o PNG já pronto, com o nome do arquivo e o aviso na tela", async () => {
    const { dialog, user } = await openSheet();
    const button = within(dialog).getByRole("button", { name: "Baixar imagem" });
    await waitFor(() => expect(button).toBeEnabled());
    await user.click(button);
    expect(raster.downloadFile).toHaveBeenCalledOnce();
    const file = vi.mocked(raster.downloadFile).mock.calls[0]?.[0];
    expect(file?.type).toBe("image/png");
    expect(file?.name).toMatch(/^prumo-carteira-\d{4}-\d{2}-\d{2}\.png$/);
    expect(await screen.findByText("Imagem baixada.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Compartilhar imagem" })).not.toBeInTheDocument();
  });

  it("onde o navegador aceita arquivo, 'Compartilhar imagem' é o botão principal e baixar fica ao lado", async () => {
    vi.mocked(raster.canShareFile).mockReturnValue(true);
    const { dialog, user } = await openSheet();
    const share = await within(dialog).findByRole("button", { name: "Compartilhar imagem" });
    expect(share).toHaveClass("btn--primary");
    expect(within(dialog).getByRole("button", { name: "Baixar imagem" })).toHaveClass("btn--ghost");
    await user.click(share);
    expect(raster.shareFile).toHaveBeenCalledOnce();
  });

  it("falha do compartilhamento do sistema vira aviso que manda baixar", async () => {
    vi.mocked(raster.canShareFile).mockReturnValue(true);
    vi.mocked(raster.shareFile).mockRejectedValueOnce(new Error("recusado"));
    const { dialog, user } = await openSheet();
    await user.click(await within(dialog).findByRole("button", { name: "Compartilhar imagem" }));
    expect(await screen.findByText(/Baixe a imagem e envie por onde preferir/)).toBeInTheDocument();
  });

  it("imprimir ou salvar em PDF usa a mesma imagem, numa cópia só da impressão", async () => {
    const { dialog, user } = await openSheet();
    const copy = document.querySelector(".share-print img");
    expect(copy).toHaveAttribute("src", within(dialog).getByRole("img", { name: /Renda Fixa está/ }).getAttribute("src"));
    expect(copy).toHaveAttribute("alt", "");
    await user.click(within(dialog).getByRole("button", { name: "Imprimir ou salvar PDF" }));
    expect(raster.printCard).toHaveBeenCalledOnce();
  });

  it("o PNG que não sai é dito, e o PDF segue disponível", async () => {
    vi.mocked(raster.svgToPng).mockRejectedValueOnce(new Error("sem canvas"));
    const { dialog } = await openSheet();
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Não deu para gerar a imagem neste navegador");
    expect(within(dialog).getByRole("button", { name: "Imprimir ou salvar PDF" })).toBeEnabled();
    expect(within(dialog).getByRole("button", { name: "Baixar imagem" })).toBeDisabled();
  });

  it("o foco entra na primeira opção, Esc fecha e a cópia da impressão some", async () => {
    const { dialog, user } = await openSheet();
    expect(within(dialog).getByRole("switch", { name: /Mostrar os ativos/ })).toHaveFocus();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(document.querySelector(".share-print")).toBeNull();
    expect(screen.getByRole("button", { name: "Compartilhar" })).toHaveFocus();
  });

  it("carteira sem nada (patrimônio zero) não tem o que compartilhar: o botão não aparece", async () => {
    server.use(
      http.get("/api/v1/portfolio", () =>
        HttpResponse.json({
          total_value: 0,
          quotes_updated_at: null,
          classes: [],
          assets: [],
          profit: { unrealized: 0, realized: 0, income_received: 0, total: 0, partial: false, partial_assets: [], removed_assets: false },
          checklists: { stocks: [], real_estate: [] },
        }),
      ),
    );
    renderApp("carteira");
    await screen.findByRole("button", { name: "Adicionar ativo" });
    expect(screen.queryByRole("button", { name: "Compartilhar" })).not.toBeInTheDocument();
  });
});
