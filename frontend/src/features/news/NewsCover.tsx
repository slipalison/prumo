import type { CSSProperties } from "react";
import type { NewsCoverImage } from "../../api/newsTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { classColor } from "../../lib/assetClasses";
import { initialsOf } from "../../lib/assetIcon";
import { cx } from "../../lib/cx";
import { useImageLoad } from "../../lib/useImageLoad";
import type { NewsSymbol } from "./newsSymbols";
import "./news.css";

/** O tamanho da capa: a da matéria em destaque ou a de 96 × 54 das compactas. */
export type NewsCoverSize = "feature" | "compact";

type NewsCoverProps = {
  cover: NewsCoverImage | null;
  /** Os papéis citados: os logos deles pendem do fio. Vazio, as iniciais do veículo. */
  symbols: readonly NewsSymbol[];
  outlet: string | null;
  size: NewsCoverSize;
};

/** Quantos logos cabem no fio: no destaque, três; na compacta, um. */
const WEIGHTS: Record<NewsCoverSize, number> = { feature: 3, compact: 1 };

/** As partículas do nome não viram inicial: "Gazeta de Mentira" é GM. */
const PARTICLES = new Set(["a", "as", "da", "das", "de", "do", "dos", "e", "o", "os"]);

/** As duas letras do veículo, para o monograma. */
function outletInitials(outlet: string): string {
  const words = outlet.split(/\s+/).filter((word) => !PARTICLES.has(word.toLowerCase()));
  return initialsOf(null, words.join(" ") || outlet);
}

/** A tinta da capa do Prumo: a cor da classe do primeiro papel; sem papel, o neutro do texto. */
function inkOf(symbols: readonly NewsSymbol[]): CSSProperties {
  const tone = symbols[0]?.assetClass;
  return { ["--cover-ink" as string]: tone ? classColor(tone) : "var(--text-subtle)" };
}

/** A foto da matéria: transparente até carregar, e some se falha (a capa do Prumo já está por baixo). */
function CoverPhoto({ cover, size }: Readonly<{ cover: NewsCoverImage; size: NewsCoverSize }>) {
  const src = size === "feature" ? cover.url : cover.thumb_url;
  const image = useImageLoad(src);
  if (image.failed) return null;
  return (
    <img
      ref={image.ref}
      className="news-cover__photo"
      data-loaded={image.loaded ? "" : undefined}
      data-instant={image.instant ? "" : undefined}
      src={src}
      alt=""
      width={cover.width}
      height={cover.height}
      loading="lazy"
      decoding="async"
      draggable={false}
      onLoad={image.onLoad}
      onError={image.onError}
    />
  );
}

/**
 * O que pende do fio: os logos dos papéis citados, ou o monograma do veículo.
 * Sem um nem outro, só o prumo.
 */
function CoverWeights({ symbols, outlet, size }: Readonly<Omit<NewsCoverProps, "cover">>) {
  const cited = symbols.slice(0, WEIGHTS[size]);
  if (cited.length === 0) {
    return outlet === null ? null : <span className="news-cover__monogram">{outletInitials(outlet)}</span>;
  }
  return (
    <span className="news-cover__logos">
      {cited.map(({ symbol, assetClass }) => (
        <AssetIcon key={symbol} symbol={symbol} assetClass={assetClass} size={size === "feature" ? "xl" : "sm"} />
      ))}
    </span>
  );
}

/**
 * A capa de uma matéria, sempre no retângulo 16:9. Por baixo está a capa do
 * Prumo: o fio de prumo com o logo de quem é citado (ou o monograma do
 * veículo), no fundo tingido pela classe. A foto, quando há, entra por cima com
 * um esmaecer; enquanto ela carrega, quando falha ou quando a matéria veio sem
 * foto, o que se vê é a capa do Prumo, nunca uma imagem quebrada.
 *
 * É enfeite: o título diz tudo o que se pode afirmar.
 */
export function NewsCover({ cover, symbols, outlet, size }: Readonly<NewsCoverProps>) {
  return (
    <span className={cx("news-cover", `news-cover--${size}`)} style={inkOf(symbols)} aria-hidden="true">
      <span className="news-cover__drawing">
        <svg className="news-cover__field" viewBox="0 0 320 180" preserveAspectRatio="xMidYMin slice" aria-hidden="true">
          {/* O caminho do pêndulo: arcos com centro no gancho, no alto. */}
          <circle cx="160" cy="0" r="78" />
          <circle cx="160" cy="0" r="122" />
          <circle cx="160" cy="0" r="166" />
          <g className="news-cover__plumb">
            <line x1="160" y1="0" x2="160" y2="146" />
            <path d="M154.5 144h11v3.4h-11zM155.4 149h9.2L160 164z" />
          </g>
        </svg>
        <CoverWeights symbols={symbols} outlet={outlet} size={size} />
      </span>
      {cover && <CoverPhoto cover={cover} size={size} />}
    </span>
  );
}
