import { afterEach, describe, expect, it, vi } from "vitest";
import {
  cardFileName,
  canShareFile,
  downloadFile,
  MAX_PIXELS,
  PRINT_CLASS,
  pngSize,
  printCard,
  rasterScale,
  shareFile,
  svgToPng,
  toPngFile,
  type RasterDeps,
} from "./shareRaster";

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.documentElement.classList.remove(PRINT_CLASS);
});

describe("tamanho do PNG", () => {
  it("sai em 2× a largura do desenho: 1.080 viram 2.160 px", () => {
    expect(rasterScale(1080, 1900)).toBe(2);
    expect(pngSize(1080, 1900)).toEqual({ width: 2160, height: 3800 });
  });

  it("cartão muito alto perde resolução em vez de passar do limite do canvas", () => {
    const tall = pngSize(1080, 6000);
    expect(tall.width * tall.height).toBeLessThanOrEqual(MAX_PIXELS);
    expect(tall.width).toBeLessThan(2160);
    expect(tall.width).toBeGreaterThanOrEqual(1080);
  });
});

describe("svgToPng", () => {
  function fakeDeps(blob: Blob | null) {
    const draw = vi.fn<(image: CanvasImageSource, x: number, y: number, w: number, h: number) => void>();
    const canvas = {
      width: 0,
      height: 0,
      getContext: vi.fn(() => ({ drawImage: draw })),
      toBlob: vi.fn((done: (b: Blob | null) => void) => done(blob)),
    };
    const deps: RasterDeps = {
      loadImage: vi.fn(() => Promise.resolve({} as CanvasImageSource)),
      makeCanvas: vi.fn((width: number, height: number) => {
        canvas.width = width;
        canvas.height = height;
        return canvas as unknown as HTMLCanvasElement;
      }),
    };
    return { deps, canvas, draw };
  }

  it("carrega a imagem, desenha no tamanho do PNG e devolve o blob", async () => {
    const png = new Blob(["png"], { type: "image/png" });
    const { deps, canvas, draw } = fakeDeps(png);
    await expect(svgToPng("data:image/svg+xml,x", 1080, 1900, deps)).resolves.toBe(png);
    expect(deps.loadImage).toHaveBeenCalledWith("data:image/svg+xml,x");
    expect(canvas.width).toBe(2160);
    expect(draw).toHaveBeenCalledWith(expect.anything(), 0, 0, 2160, 3800);
  });

  it("canvas que não gera o PNG ou não desenha é erro, não imagem vazia", async () => {
    await expect(svgToPng("x", 1080, 1900, fakeDeps(null).deps)).rejects.toThrow("PNG");
    const { deps, canvas } = fakeDeps(null);
    canvas.getContext.mockReturnValue(null as never);
    await expect(svgToPng("x", 1080, 1900, deps)).rejects.toThrow("canvas");
  });
});

describe("o arquivo", () => {
  it("tem nome fixo com a data, sem o título que a pessoa escreveu", () => {
    expect(cardFileName(new Date("2026-11-30T15:00:00Z"))).toBe("prumo-carteira-2026-11-30.png");
    const file = toPngFile(new Blob(["x"]), "a.png");
    expect(file).toMatchObject({ name: "a.png", type: "image/png" });
  });

  it("baixa pelo link com o nome do arquivo e solta o endereço depois", () => {
    const create = vi.fn(() => "blob:fake");
    const revoke = vi.fn();
    vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: create, revokeObjectURL: revoke }));
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => undefined);
    downloadFile(toPngFile(new Blob(["x"]), "cartao.png"));
    expect(create).toHaveBeenCalled();
    expect(click).toHaveBeenCalled();
    expect(revoke).toHaveBeenCalledWith("blob:fake");
    expect(document.querySelector("a[download]")).toBeNull();
  });
});

describe("Compartilhar do sistema", () => {
  const file = toPngFile(new Blob(["x"]), "a.png");

  it("só oferece quando o navegador aceita arquivo", () => {
    vi.stubGlobal("navigator", { ...navigator });
    expect(canShareFile(file)).toBe(false);
    vi.stubGlobal("navigator", { share: vi.fn(), canShare: () => true });
    expect(canShareFile(file)).toBe(true);
    vi.stubGlobal("navigator", { share: vi.fn(), canShare: () => false });
    expect(canShareFile(file)).toBe(false);
    vi.stubGlobal("navigator", {
      share: vi.fn(),
      canShare: () => {
        throw new TypeError("sem arquivo");
      },
    });
    expect(canShareFile(file)).toBe(false);
  });

  it("enviou: verdadeiro; a pessoa fechou a folha do sistema: falso, sem erro; outra falha: erro", async () => {
    const share = vi.fn().mockResolvedValueOnce(undefined);
    vi.stubGlobal("navigator", { share });
    await expect(shareFile(file)).resolves.toBe(true);
    expect(share).toHaveBeenCalledWith({ files: [file] });

    share.mockRejectedValueOnce(new DOMException("cancelado", "AbortError"));
    await expect(shareFile(file)).resolves.toBe(false);

    share.mockRejectedValueOnce(new DOMException("recusado", "NotAllowedError"));
    await expect(shareFile(file)).rejects.toThrow("recusado");
  });
});

describe("imprimir ou salvar em PDF", () => {
  it("marca a página só durante a impressão e solta a marca quando ela termina", () => {
    const print = vi.fn(() => {
      expect(document.documentElement.classList.contains(PRINT_CLASS)).toBe(true);
    });
    window.print = print;
    printCard();
    expect(print).toHaveBeenCalledOnce();
    expect(document.documentElement.classList.contains(PRINT_CLASS)).toBe(true);
    window.dispatchEvent(new Event("afterprint"));
    expect(document.documentElement.classList.contains(PRINT_CLASS)).toBe(false);
  });
});
