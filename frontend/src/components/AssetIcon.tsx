import { useCallback, useState, type ComponentType } from "react";
import { iconUrl } from "../api/icons";
import { useIconIndex } from "../api/iconsQueries";
import type { IconEntry, IconFit, IconPlate } from "../api/iconsTypes";
import type { AssetClass } from "../api/types";
import { classColor } from "../lib/assetClasses";
import { iconClass, iconKind, initialsOf, type IconKind } from "../lib/assetIcon";
import { cx } from "../lib/cx";
import { GlyphBitcoin, GlyphCrypto, GlyphTreasury } from "./assetGlyphs";

export type AssetIconSize = "sm" | "md" | "lg" | "xl";

export type AssetIconProps = {
  /** O ticker (ou a chave do título do Tesouro); `null` na renda fixa por valor. */
  symbol?: string | null;
  /** O nome do ativo: dá as iniciais quando não há ticker. */
  name?: string | null;
  /** A classe, onde a tela a sabe; sem ela, o palpite pelo ticker. */
  assetClass?: AssetClass | null;
  treasury?: boolean;
  /** 24 (linha de lista), 36, 44 ou 56 px (o cabeçalho da Página do ativo). */
  size?: AssetIconSize;
  /** Acima da dobra (o cabeçalho): pede a imagem já, com prioridade, em vez de esperar a rolagem. */
  priority?: boolean;
  className?: string;
};

/** O lado do círculo de cada tamanho, para o `width`/`height` da imagem (a caixa não pula quando ela chega). */
const PIXELS: Record<AssetIconSize, number> = { sm: 24, md: 36, lg: 44, xl: 56 };

const GLYPHS: Record<Exclude<IconKind, "initials">, ComponentType<{ className?: string }>> = {
  treasury: GlyphTreasury,
  bitcoin: GlyphBitcoin,
  crypto: GlyphCrypto,
};

/**
 * O logo guardado do ativo, com o encaixe e a placa já resolvidos (sem os
 * campos, o servidor de antes do encaixe: cobre o círculo, placa clara). O
 * título do Tesouro não tem ticker: nunca procura logo.
 */
function logoOf(kind: IconKind, symbol: string | null | undefined, logos: ReadonlyMap<string, IconEntry> | undefined) {
  const key = kind === "treasury" ? undefined : symbol?.trim().toUpperCase();
  const entry = key ? logos?.get(key) : undefined;
  if (!key || !entry) return null;
  return { src: iconUrl(key, entry.version), fit: entry.fit ?? "bleed", plate: entry.plate ?? "light" };
}

type LogoLayerProps = { src: string; fit: IconFit; plate: IconPlate; size: AssetIconSize; priority: boolean };

/**
 * O logo por cima das iniciais: transparente até o `load`, e some se a imagem
 * falha (as iniciais ficam). O estado é por URL: um logo novo (outra versão)
 * tem nova chance depois de um erro.
 */
function LogoLayer({ src, fit, plate, size, priority }: Readonly<LogoLayerProps>) {
  const [failed, setFailed] = useState<string | null>(null);
  const [loaded, setLoaded] = useState<string | null>(null);
  const [instant, setInstant] = useState<string | null>(null);

  // A imagem que já estava em cache vem completa no primeiro quadro: aparece
  // sem o fade (que faria as iniciais piscarem ao voltar para uma tela).
  const watch = useCallback(
    (node: HTMLImageElement | null) => {
      if (!node?.complete || node.naturalWidth === 0) return;
      setLoaded(src);
      setInstant(src);
    },
    [src],
  );

  if (failed === src) return null;
  return (
    <span
      className="asset-icon__logo"
      data-fit={fit}
      data-plate={fit === "inset" ? plate : undefined}
      data-loaded={loaded === src ? "" : undefined}
      data-instant={instant === src ? "" : undefined}
    >
      <img
        ref={watch}
        className="asset-icon__img"
        src={src}
        alt=""
        width={PIXELS[size]}
        height={PIXELS[size]}
        loading={priority ? "eager" : "lazy"}
        fetchPriority={priority ? "high" : undefined}
        decoding="async"
        draggable={false}
        onLoad={() => setLoaded(src)}
        onError={() => setFailed(src)}
      />
    </span>
  );
}

/**
 * O ícone de um ativo: o logo da empresa ou do fundo quando o servidor tem
 * (vem do domínio do Prumo, nunca de terceiro), e, sem ele, o ícone próprio do
 * Tesouro e da cripto ou as iniciais do ticker na cor da classe.
 *
 * O logo se encaixa como o servidor mandou: `bleed` (com fundo próprio) cobre o
 * círculo; `inset` (transparente) pousa na placa clara ou escura, com folga. Um
 * anel de 1 px por cima desenha o contorno de qualquer logo nos dois temas.
 *
 * É enfeite: o nome do ativo sempre está ao lado, então a imagem leva `alt`
 * vazio e o conjunto `aria-hidden`. Não pisca: o círculo de iniciais está
 * sempre por baixo, e o logo só aparece, por cima, depois de carregar (com um
 * fade quando vem da rede; já em cache, aparece no primeiro quadro, sem fade).
 * Se a imagem falha, ela sai e as iniciais ficam.
 */
export function AssetIcon({ symbol, name, assetClass, treasury, size = "md", priority = false, className }: Readonly<AssetIconProps>) {
  const logos = useIconIndex().data;
  const subject = { symbol, assetClass, treasury };
  const kind = iconKind(subject);
  const tone = iconClass(subject);
  const logo = logoOf(kind, symbol, logos);
  const Glyph = kind === "initials" ? null : GLYPHS[kind];
  return (
    <span
      className={cx("asset-icon", `asset-icon--${size}`, className)}
      style={{ ["--icon-bg" as string]: tone ? classColor(tone) : "var(--text-muted)" }}
      data-kind={kind}
      aria-hidden="true"
    >
      {Glyph ? (
        <Glyph className="asset-icon__glyph" />
      ) : (
        <span className="asset-icon__initials">{initialsOf(symbol, name)}</span>
      )}
      {logo && <LogoLayer {...logo} size={size} priority={priority} />}
    </span>
  );
}
