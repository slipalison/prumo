import { usePortfolioMovement } from "../../api/movement";
import type { PortfolioMovement } from "../../api/movementTypes";
import { InfoTip } from "../../components/InfoTip";
import { Skeleton } from "../../components/Skeleton";
import { MOVEMENTS_HREF, movementHref, ownMovementsHref } from "./movementLinks";
import { changeText } from "./movementText";
import { OWNED_SHOWN, ownedEmpty, ownedLinkText, ownedMarketText, ownedTip, ownedTitle } from "./pageStory";
import { ReadingLabel } from "./ReadingLabel";
import "./movements.css";

/** Os que mais se afastaram do que costumam; o resto fica no link. */
function OwnList({ data }: Readonly<{ data: PortfolioMovement }>) {
  const empty = ownedEmpty(data);
  if (empty !== null) return <p className="own-movements__text">{empty}</p>;
  const shown = [...data.items].sort((a, b) => b.times_usual - a.times_usual).slice(0, OWNED_SHOWN);
  return (
    <ul className="own-movements__list">
      {shown.map((item) => (
        <li key={item.asset_id}>
          <a className="own-movements__row" href={movementHref(item.symbol, data.session)}>
            <span className="own-movements__symbol">{item.symbol}</span>
            <ReadingLabel reading={item.reading} />
            <span className="own-movements__change">{changeText(item.change_percent)}</span>
          </a>
        </li>
      ))}
    </ul>
  );
}

/**
 * Os ativos da pessoa que se mexeram fora do comum no último pregão lido:
 * sempre no mesmo lugar e com a mesma altura mínima, sem alarme. O título leva
 * o dia, porque o painel em volta é o preço de agora.
 */
export function OwnMovements() {
  const query = usePortfolioMovement();
  const data = query.data;
  const market = data && data.items.length > 0 ? ownedMarketText(data) : null;
  return (
    <section className="own-movements" aria-label={data ? ownedTitle(data) : "Fora do comum"}>
      <h3 className="movers__title own-movements__title">
        {data ? ownedTitle(data) : "Fora do comum"}
        {data && <InfoTip label="O que é fora do comum">{ownedTip(data)}</InfoTip>}
      </h3>
      {query.isPending && <Skeleton height={44} radius={8} />}
      {query.isError && !data && <p className="own-movements__text">Não consegui ler os movimentos agora.</p>}
      {market && <p className="own-movements__text">{market}</p>}
      {data && <OwnList data={data} />}
      <a className="link-btn own-movements__link" href={data && data.covered > 0 ? ownMovementsHref(data.session) : MOVEMENTS_HREF}>
        {ownedLinkText(data?.items.length ?? 0)}
      </a>
    </section>
  );
}
