// Espelho do JSON de docs/api.md § Logos dos ativos.

/**
 * Como o logo se encaixa no círculo, decidido pelo servidor ao guardar:
 * - `bleed`: o logo traz fundo próprio até a borda (todo SVG da brapi) e
 *   cobre o círculo inteiro;
 * - `inset`: o logo é transparente (o de terceiro, dos EUA) e pousa numa placa,
 *   com folga em volta.
 */
export type IconFit = "bleed" | "inset";

/** A placa do logo `inset`, escolhida pelo logo (marca escura → clara), nunca pelo tema. */
export type IconPlate = "light" | "dark";

export type IconEntry = {
  symbol: string;
  /** A versão do logo; vai na URL como `?v=` e muda quando o logo muda. */
  version: string;
  /** Sem o campo (servidor de antes do encaixe), o logo cobre o círculo, como sempre. */
  fit?: IconFit;
  /** Só no `inset` (`null` no `bleed`); sem o campo, a placa clara. */
  plate?: IconPlate | null;
};

export type IconIndex = { icons: IconEntry[] };
