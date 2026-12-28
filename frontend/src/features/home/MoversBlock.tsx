import { useRef, type CSSProperties, type ReactNode } from "react";
import { AssetIcon } from "../../components/AssetIcon";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { staggerIndex } from "../../lib/motion";
import { hasChange } from "../../lib/panel";
import { useLiveGlide } from "../../lib/useReorderGlide";
import { DayChange } from "../portfolio/DayChange";
import { NO_CHANGE_TEXT } from "../portfolio/dayMoment";
import { DAY_DIGITS } from "./homeStory";
import type { RankedRow, Ranking } from "./movers";
import { useSteadyRanking } from "./useSteadyRanking";

/** Uma ponta do dia: o ativo inteiro é o link, com o logo, o código e a variação. */
function MoverLine({ row }: Readonly<{ row: RankedRow }>) {
  return (
    <a className="mover" href={row.href}>
      <AssetIcon symbol={row.symbol} name={row.name} assetClass={row.assetClass} treasury={row.treasury} size="sm" />
      <span className="mover__text">
        <span className="mover__who">
          <span className="mover__symbol">{row.symbol}</span>
          {row.mark !== null && <span className="mover__mark">{row.mark}</span>}
        </span>
        <DayChange percent={row.changePercent} digits={DAY_DIGITS} />
      </span>
    </a>
  );
}

type MoverColumnProps = { title: string; none: string; rows: readonly RankedRow[] };

/** As altas ou as baixas. Quando a ordem muda, a linha desliza para o lugar novo; quem entra surge. */
function MoverColumn({ title, none, rows }: Readonly<MoverColumnProps>) {
  const list = useRef<HTMLOListElement>(null);
  useLiveGlide(list, rows.map((row) => row.key).join("\u0001"));
  return (
    <section className="movers-column" aria-label={title}>
      <h4 className="movers-column__title">{title}</h4>
      {rows.length === 0 ? (
        <p className="movers-column__none">{none}</p>
      ) : (
        <ol ref={list} className="movers-column__list">
          {rows.map((row, index) => (
            <li key={row.key} data-key={row.key} className="m-enter" style={staggerIndex(index)}>
              <MoverLine row={row} />
            </li>
          ))}
        </ol>
      )}
    </section>
  );
}

/**
 * As duas colunas; sem a variação de ninguém, uma frase no lugar delas. A ordem
 * espera enquanto o ponteiro ou o foco está nelas.
 */
export function MoverColumns({ ranking }: Readonly<{ ranking: Ranking }>) {
  const { shown, handlers } = useSteadyRanking(ranking);
  if (!hasChange(ranking.rows)) return <p className="home-block__text">{NO_CHANGE_TEXT}</p>;
  return (
    <div className="movers-columns" {...handlers}>
      <MoverColumn title="Maiores altas" none="Nenhum ativo em alta." rows={shown.up} />
      <MoverColumn title="Maiores baixas" none="Nenhum ativo em baixa." rows={shown.down} />
    </div>
  );
}

/** Uma coluna enquanto as linhas não chegam: o título já vale, as linhas guardam a altura. */
function WaitingColumn({ title, rows }: Readonly<{ title: string; rows: number }>) {
  return (
    <span className="movers-column">
      <span className="movers-column__title">{title}</span>
      {Array.from({ length: rows }, (_, index) => (
        <span key={index} className="mover" aria-hidden="true">
          <Skeleton height={24} width={24} radius={999} />
          <Skeleton height={14} width={`${46 - (index % 3) * 6}%`} radius={6} />
        </span>
      ))}
    </span>
  );
}

function MoversWaiting({ rows, label }: Readonly<{ rows: number; label: string }>) {
  return (
    <output className="movers-columns" aria-label={label}>
      <WaitingColumn title="Maiores altas" rows={rows} />
      <WaitingColumn title="Maiores baixas" rows={rows} />
    </output>
  );
}

/** O que o bloco diz embaixo das linhas; à espera, uma barra por linha que vem. */
function MoversNotes({ notes, waiting }: Readonly<{ notes: readonly string[]; waiting: number }>) {
  if (waiting === 0 && notes.length === 0) return null;
  return (
    <div className="home-block__notes" aria-hidden={waiting > 0 || undefined}>
      {waiting > 0
        ? Array.from({ length: waiting }, (_, index) => <Skeleton key={index} height="1.5em" width={`${88 - index * 12}%`} radius={6} />)
        : notes.map((note) => (
            <p key={note} className="home-block__note">
              {note}
            </p>
          ))}
    </div>
  );
}

type MoversBlockProps = {
  title: string;
  /** De quando são os números: a segunda linha, sempre escrita. `null` enquanto não se sabe, ou sem número nenhum. */
  moment: string | null;
  /** Quantas linhas guardar por coluna: o bloco tem a mesma altura antes e depois do dado. */
  rows: number;
  /** A posição na cascata de entrada. */
  index: number;
  className?: string;
  isPending: boolean;
  /** As linhas, a frase de quando não há o que mostrar, ou o erro. */
  children: ReactNode;
  /** O que o bloco diz depois das linhas, uma por parágrafo: a regra da bolsa, quem conta com preço de outro dia, os sem preço, os sem fechamento anterior. */
  notes: readonly string[];
  /** Quantas dessas linhas guardar enquanto o dado não chega. */
  waitingNotes?: number;
  footer: ReactNode;
};

/** Um dos três blocos de altas e baixas: de quem é, de quando é, as linhas e a saída. */
export function MoversBlock({ title, moment, rows, index, className, isPending, children, notes, waitingNotes = 0, footer }: Readonly<MoversBlockProps>) {
  const style: CSSProperties = { ...staggerIndex(index), ["--mover-rows" as string]: rows };
  const waitingMoment = isPending ? <Skeleton height="1em" width="14ch" radius={6} /> : undefined;
  return (
    <Panel
      title={title}
      titleAs="h3"
      subtitle={moment ?? waitingMoment}
      className={className ? `home-block m-enter ${className}` : "home-block m-enter"}
      style={style}
    >
      <div className="home-block__body">{isPending ? <MoversWaiting rows={rows} label={`Carregando: ${title}`} /> : children}</div>
      <MoversNotes notes={notes} waiting={isPending ? waitingNotes : 0} />
      <div className="home-block__foot">{footer}</div>
    </Panel>
  );
}
