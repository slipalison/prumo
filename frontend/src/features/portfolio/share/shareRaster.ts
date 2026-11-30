/*
 * Do SVG do cartão ao que sai do navegador: o PNG (canvas), o arquivo para o
 * "Compartilhar" do celular, o download e a impressão (PDF). Efeito no
 * navegador, sem regra de negócio.
 */

/**
 * O PNG sai em 2× a largura do desenho (2.160 px): o cartão tem 1.080 de
 * largura, que no celular já enche a tela do chat, e o dobro deixa o texto
 * nítido quando a pessoa dá zoom, baixa ou imprime. Cartão muito alto (com
 * todos os ativos) cai para menos de 2× para não passar de `MAX_PIXELS`, o que
 * os navegadores de celular aguentam num canvas.
 */
export const WANTED_SCALE = 2;
export const MAX_PIXELS = 12_000_000;

export function rasterScale(width: number, height: number): number {
  return Math.min(WANTED_SCALE, Math.sqrt(MAX_PIXELS / (width * height)));
}

/** Largura e altura do PNG, em pixels. */
export function pngSize(width: number, height: number): { width: number; height: number } {
  const scale = rasterScale(width, height);
  return { width: Math.floor(width * scale), height: Math.floor(height * scale) };
}

/** O que o rasterizador pede ao navegador; os testes trocam por um falso. */
export type RasterDeps = {
  loadImage: (src: string) => Promise<CanvasImageSource>;
  makeCanvas: (width: number, height: number) => HTMLCanvasElement;
};

export const browserDeps: RasterDeps = {
  async loadImage(src) {
    const image = new Image();
    image.src = src;
    await image.decode();
    return image;
  },
  makeCanvas(width, height) {
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    return canvas;
  },
};

/** Desenha o SVG (um endereço `data:`) num canvas e devolve o PNG. */
export async function svgToPng(src: string, width: number, height: number, deps: RasterDeps = browserDeps): Promise<Blob> {
  const size = pngSize(width, height);
  const image = await deps.loadImage(src);
  const canvas = deps.makeCanvas(size.width, size.height);
  const context = canvas.getContext("2d");
  if (!context) throw new Error("canvas indisponível");
  context.drawImage(image, 0, 0, size.width, size.height);
  return new Promise<Blob>((resolve, reject) => {
    canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error("o canvas não gerou o PNG"))), "image/png");
  });
}

/** O nome do arquivo: fixo, sem o título que a pessoa escreveu (pode ter dado dela). */
export function cardFileName(now: Date): string {
  return `prumo-carteira-${now.toISOString().slice(0, 10)}.png`;
}

export function toPngFile(blob: Blob, name: string): File {
  return new File([blob], name, { type: "image/png" });
}

/** O navegador aceita mandar este arquivo pelo "Compartilhar" do sistema (celular, Safari, Edge)? */
export function canShareFile(file: File): boolean {
  try {
    return typeof navigator.share === "function" && typeof navigator.canShare === "function" && navigator.canShare({ files: [file] });
  } catch {
    return false;
  }
}

/** Abre o "Compartilhar" do sistema. `false`: a pessoa fechou sem enviar (não é erro). */
export async function shareFile(file: File): Promise<boolean> {
  try {
    await navigator.share({ files: [file] });
    return true;
  } catch (error) {
    if (error instanceof DOMException && error.name === "AbortError") return false;
    throw error;
  }
}

/** Baixa o arquivo. */
export function downloadFile(file: File): void {
  const url = URL.createObjectURL(file);
  const link = document.createElement("a");
  link.href = url;
  link.download = file.name;
  document.body.append(link);
  link.click();
  link.remove();
  URL.revokeObjectURL(url);
}

/** A classe que deixa só o cartão na impressão (share.css, `@media print`). */
export const PRINT_CLASS = "share-printing";

/** Imprime (ou salva em PDF) só o cartão: a classe sai quando a impressão termina. */
export function printCard(): void {
  const root = document.documentElement;
  const done = () => {
    root.classList.remove(PRINT_CLASS);
    window.removeEventListener("afterprint", done);
  };
  root.classList.add(PRINT_CLASS);
  window.addEventListener("afterprint", done);
  window.print();
}
