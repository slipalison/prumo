import { useState, type ReactNode } from "react";
import { useMovementNews } from "../../api/movement";
import type { AssetMovement, MovementDay, MovementDocument, MovementHeadline, MovementNews as News, NewsScope, NewsWindow } from "../../api/movementTypes";
import { ExternalLink } from "../../components/ExternalLink";
import { InfoTip } from "../../components/InfoTip";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { cx } from "../../lib/cx";
import { dayOfInstant } from "../../lib/dates";
import { MovementBlock, type HeadingTag } from "./MovementBlock";
import { baseRateText, CLARIFICATION, distanceText, documentsGap, documentsReach, headlinesGap, newsTitle } from "./movementStory";
import { clockText, DOCUMENT_LABEL, NEWS_BY_DATE, shortDay, TIP } from "./movementText";
import "./movement.css";

const WINDOWS: ReadonlyArray<SegmentedOption<NewsWindow>> = [
  { id: "near", label: "Perto do dia" },
  { id: "30d", label: "30 dias" },
];

/** Quantas linhas cada lista mostra antes do "Ver as 22 manchetes". */
const SHOWN = 5;

type Entry = { key: string; day: string; distance: number; body: ReactNode };

/** A etiqueta da linha: a distância do pregão, ou só a data na janela de 30 dias. */
const tagOf = (entry: Entry, window: NewsWindow, today: string) => (window === "near" ? distanceText(entry.distance) : shortDay(entry.day, today));

type EntriesProps = Readonly<{ entries: readonly Entry[]; window: NewsWindow; today: string; label: string; more: (count: number) => string }>;

/** A lista de manchetes ou de comunicados; a etiqueta aparece quando muda, e as linhas seguintes são do mesmo dia. */
function Entries({ entries, window, today, label, more }: EntriesProps) {
  const [open, setOpen] = useState(false);
  const shown = open ? entries : entries.slice(0, SHOWN);
  return (
    <>
      <ul className="movement-news__list" aria-label={label}>
        {shown.map((entry, index) => {
          const tag = tagOf(entry, window, today);
          const previous = shown[index - 1];
          const repeated = previous !== undefined && tagOf(previous, window, today) === tag;
          return (
            <li key={entry.key} className="movement-news__item">
              <span className={cx("movement-news__tag", repeated && "is-repeated")}>
                {tag}
                <span className="sr-only">: </span>
              </span>
              <div className="movement-news__body">{entry.body}</div>
            </li>
          );
        })}
      </ul>
      {entries.length > SHOWN && (
        <button type="button" className="link-btn movement-news__more" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? "Ver menos" : more(entries.length)}
        </button>
      )}
    </>
  );
}

/** O que a fonte não diz sai sem deixar o separador. */
const isWritten = (text: string | null) => text !== null && text !== "";

function headlineEntry(item: MovementHeadline, today: string, withSymbols: boolean): Entry {
  const day = dayOfInstant(item.published_at);
  const when = `${shortDay(day, today)} ${clockText(item.published_at)}`;
  const about = [withSymbols ? item.symbols.join(", ") : null, item.outlet, when].filter(isWritten).join(" · ");
  return {
    key: `${item.url}|${item.published_at}`,
    day,
    distance: item.sessions_from,
    body: (
      <>
        <ExternalLink href={item.url} className="movement-news__title">
          {item.title}
        </ExternalLink>
        <span className="movement-news__meta">{about}</span>
      </>
    ),
  };
}

function documentName({ type, title, subject }: MovementDocument): string {
  const label = DOCUMENT_LABEL[type];
  const detail = subject ?? (title === label ? null : title);
  return detail ? `${label}: ${detail}` : label;
}

function documentEntry(item: MovementDocument, index: number, today: string, withSymbols: boolean): Entry {
  const name = documentName(item);
  const who = withSymbols && item.symbol ? `${item.symbol} · ` : "";
  return {
    key: `${item.symbol ?? ""}|${item.date}|${item.url ?? index}`,
    day: item.date,
    distance: item.sessions_from,
    body: (
      <>
        {item.url ? (
          <ExternalLink href={item.url} className="movement-news__title">
            {name}
          </ExternalLink>
        ) : (
          <span className="movement-news__title">{name}</span>
        )}
        <span className="movement-news__meta">
          {who}
          {shortDay(item.date, today)}
        </span>
        {item.is_clarification && <span className="movement-news__note">{CLARIFICATION}</span>}
      </>
    ),
  };
}

type ListHeadProps = Readonly<{ name: string; tip: (typeof TIP)["headlines" | "documents"]; aside?: string }>;

function ListHead({ name, tip, aside }: ListHeadProps) {
  return (
    <p className="movement-news__head">
      <span className="movement-news__name">{name}</span>
      <InfoTip label={tip.label}>{tip.text}</InfoTip>
      {aside && <span className="movement-news__aside">{aside}</span>}
    </p>
  );
}

type ColumnProps = { movement: AssetMovement; day: MovementDay; scope: NewsScope; window: NewsWindow };

const peersText = (peers: readonly string[]) => (peers.length === 0 ? undefined : `dos ${peers.length} mais negociados: ${peers.join(", ")}`);

type ListsProps = Readonly<{ news: News; onRetry: () => void } & ColumnProps>;

/** As manchetes e os comunicados de um recorte, cada um com o motivo quando a lista está vazia. */
function Lists({ news, onRetry, movement, day, scope, window }: ListsProps) {
  const { today } = movement.session_state;
  const inSector = scope === "sector";
  const context = { symbol: movement.symbol, session: day.session, today, sector: inSector ? (movement.sector?.name ?? null) : null, window };
  const noHeadlines = headlinesGap(news, context);
  const noDocuments = documentsGap(news, context);
  const reach = documentsReach(news, today);
  const place = inSector ? "do setor" : `de ${movement.symbol}`;
  return (
    <>
      <div className="movement-news__group">
        <ListHead name="Manchetes" tip={TIP.headlines} aside={inSector ? peersText(news.headlines.peers) : undefined} />
        {news.headlines.items.length > 0 && (
          <Entries
            entries={news.headlines.items.map((item) => headlineEntry(item, today, inSector))}
            window={window}
            today={today}
            label={`Manchetes ${place}`}
            more={(count) => `Ver as ${count} manchetes`}
          />
        )}
        <output className="movement-news__gap">{noHeadlines}</output>
        {news.headlines.status === "failed" && (
          <button type="button" className="link-btn movement-news__more" onClick={onRetry}>
            Tentar de novo
          </button>
        )}
      </div>
      <div className="movement-news__group">
        <ListHead name="Comunicados" tip={TIP.documents} />
        {news.documents.items.length > 0 && (
          <Entries
            entries={news.documents.items.map((item, index) => documentEntry(item, index, today, inSector))}
            window={window}
            today={today}
            label={`Comunicados ${place}`}
            more={(count) => `Ver os ${count} comunicados`}
          />
        )}
        <output className="movement-news__gap">{noDocuments ?? reach}</output>
      </div>
    </>
  );
}

function ScopeColumn({ movement, day, scope, window }: Readonly<ColumnProps>) {
  const { symbol, sector } = movement;
  const enabled = scope === "asset" || sector !== null;
  const query = useMovementNews(symbol, { session: day.session, scope, window }, enabled);
  const sectorName = sector ? `Setor: ${sector.name}` : "Setor";
  const title = scope === "asset" ? symbol : sectorName;
  return (
    <section className="movement-news__column" aria-label={`Notícias e comunicados: ${title}`} aria-busy={query.isPlaceholderData || undefined}>
      <p className="eyebrow">{title}</p>
      {!enabled && <p className="movement-news__gap">O Prumo não tem o setor de {symbol}.</p>}
      {enabled && query.isPending && <Skeleton height={180} radius={12} />}
      {query.isError && !query.data && (
        <>
          <p className="movement-news__gap">Não consegui ler as notícias e os comunicados agora.</p>
          <button type="button" className="link-btn movement-news__more" onClick={() => void query.refetch()}>
            Tentar de novo
          </button>
        </>
      )}
      {query.data && <Lists news={query.data} onRetry={() => void query.refetch()} movement={movement} day={day} scope={scope} window={window} />}
    </section>
  );
}

type MovementNewsProps = { movement: AssetMovement; day: MovementDay; titleAs: HeadingTag };

/**
 * O que saiu perto do pregão, do papel e do setor, pela data. O Prumo não liga
 * notícia a preço: a frase diz isso, e a base histórica aparece também quando há
 * notícia, para não virar pista.
 */
export function MovementNews({ movement, day, titleAs }: Readonly<MovementNewsProps>) {
  const [window, setWindow] = useState<NewsWindow>("near");
  const { today } = movement.session_state;
  const base = baseRateText(day, movement.group);
  return (
    <MovementBlock
      title={newsTitle(day.session, window, today)}
      titleAs={titleAs}
      subtitle={NEWS_BY_DATE}
      className="movement-news"
      actions={<Segmented label="Que janela de notícias" options={WINDOWS} value={window} onChange={setWindow} />}
    >
      <div className="movement-news__columns">
        <ScopeColumn movement={movement} day={day} scope="asset" window={window} />
        <ScopeColumn movement={movement} day={day} scope="sector" window={window} />
      </div>
      {base && <p className="movement-news__base">{base}</p>}
    </MovementBlock>
  );
}
