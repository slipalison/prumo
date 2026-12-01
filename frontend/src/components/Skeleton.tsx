import type { CSSProperties } from "react";
import { staggerIndex } from "../lib/motion";

type SkeletonProps = { height?: number | string; width?: number | string; radius?: number };

/**
 * O bloco que guarda o lugar do conteúdo enquanto ele carrega: mesma altura e
 * mesmo raio do que vem, para a tela não pular quando o dado chega. O brilho
 * atravessa por `transform` (não repinta o bloco) e para para quem pediu menos
 * movimento.
 */
export function Skeleton({ height = 18, width = "100%", radius = 10 }: Readonly<SkeletonProps>) {
  const style: CSSProperties = { height, width, borderRadius: radius };
  return <span className="skeleton" style={style} aria-hidden="true" />;
}

/** O esqueleto de uma tela inteira, enquanto a carteira chega. */
export function ScreenSkeleton() {
  return (
    <output className="screen-skeleton" aria-label="Carregando">
      <Skeleton height={34} width="60%" />
      <Skeleton height={88} radius={22} />
      <span className="screen-skeleton__row">
        <Skeleton height={44} width={96} radius={999} />
        <Skeleton height={44} width={96} radius={999} />
        <Skeleton height={44} width={96} radius={999} />
      </span>
      <Skeleton height={180} radius={22} />
    </output>
  );
}

/** As alturas das barras do esqueleto de gráfico, em % (um perfil fixo: nada de sorteio que mude a cada desenho). */
const BARS = [38, 52, 44, 66, 58, 74, 62, 86, 70, 92, 80, 96];

type ChartSkeletonProps = {
  /** A altura do desenho que vem (px): a mesma do gráfico, para o painel não pular. */
  height?: number;
  /** O que está carregando, para o leitor de tela ("Carregando a rentabilidade"). */
  label?: string;
};

/**
 * O esqueleto de um gráfico: a linha de base e doze barras apagadas na altura
 * do desenho que vem. Diz "aqui vem um gráfico" em vez de um bloco cinza, e as
 * barras acendem em cascata enquanto o dado não chega.
 */
export function ChartSkeleton({ height = 220, label = "Carregando o gráfico" }: Readonly<ChartSkeletonProps>) {
  return (
    <output className="chart-skeleton" style={{ height }} aria-label={label}>
      {BARS.map((bar, index) => (
        <span key={bar} className="chart-skeleton__bar" style={{ height: `${bar}%`, ...staggerIndex(index) }} aria-hidden="true" />
      ))}
    </output>
  );
}

type RowsSkeletonProps = {
  /** Quantas linhas guardar (as que cabem na altura que a tabela costuma ter). */
  rows?: number;
  label?: string;
};

/** O esqueleto de uma tabela ou lista: linhas da altura da linha de tabela (`--row-height`). */
export function RowsSkeleton({ rows = 5, label = "Carregando a lista" }: Readonly<RowsSkeletonProps>) {
  return (
    <output className="rows-skeleton" aria-label={label}>
      {Array.from({ length: rows }, (_, index) => (
        <span key={index} className="rows-skeleton__row" aria-hidden="true">
          <Skeleton height={14} width={`${36 - (index % 3) * 6}%`} radius={6} />
          <Skeleton height={14} width="18%" radius={6} />
        </span>
      ))}
    </output>
  );
}
