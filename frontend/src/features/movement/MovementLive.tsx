import type { AssetMovement, MovementLive as Live } from "../../api/movementTypes";
import type { Money } from "../../lib/money";
import { ratioMax } from "./movementDrawing";
import {
  liveClosingText,
  liveGapText,
  liveHeading,
  liveIssuedText,
  liveNotes,
  livePriceText,
  liveVolumeText,
  type LiveMoment,
} from "./movementStory";
import { clockText, countText } from "./movementText";
import { RatioTrack } from "./RatioBars";
import "./movement.css";

type MovementLiveProps = { movement: AssetMovement; live: Live; moment: LiveMoment; money: Money };

/** De quando é o preço: a B3 gratuita chega 15 minutos atrasada. */
function AsOf({ live, moment }: Readonly<Pick<MovementLiveProps, "live" | "moment">>) {
  if (moment !== "open" || live.status !== "live" || live.as_of === null) return null;
  return (
    <span className="movement-live__clock">
      <span className="live-badge__dot" aria-hidden="true" />
      {clockText(live.as_of)}, com 15 min de atraso
    </span>
  );
}

/** Quanto já negociou contra um dia inteiro comum: o tracejado é o dia inteiro. */
function QuantityBar({ quantity, normal, open }: Readonly<{ quantity: number; normal: number; open: boolean }>) {
  const ratio = quantity / normal;
  const max = ratioMax([ratio]);
  return (
    <div className="movement-live__bar" aria-hidden="true">
      <span className="movement-live__bar-name">{open ? "Hoje até agora" : "No dia"}</span>
      <RatioTrack ratio={ratio} max={max} focus={ratio >= 1} />
      <span className="movement-live__bar-value">{countText(quantity)}</span>
      <span className="movement-live__normal">
        <span style={{ ["--at" as string]: `${(1 / max) * 100}%` }}>
          um dia inteiro comum: {countText(normal)}
        </span>
      </span>
    </div>
  );
}

/**
 * O pregão em andamento, ou fechado sem o arquivo da B3: só o que já é
 * definitivo (a variação de agora e quanto já negociou contra um dia inteiro).
 * Nenhum nome de leitura aparece aqui: ela sai à noite.
 */
export function MovementLive({ movement, live, moment, money }: Readonly<MovementLiveProps>) {
  const { symbol, session_state: state } = movement;
  const gap = liveGapText(symbol, state, live, money);
  const lines = [liveVolumeText(live, movement, moment), liveIssuedText(live, movement.group)].filter((line) => line !== "");
  const price = livePriceText(symbol, state, live, moment, money);
  const { quantity, normal_quantity: normal } = live;
  return (
    <section className="movement-live" aria-label={liveHeading(state, live, moment)}>
      <p className="movement-live__head">
        <span className="eyebrow">{liveHeading(state, live, moment)}</span>
        <AsOf live={live} moment={moment} />
      </p>
      {gap && <p className="movement-live__gap">{gap}</p>}
      {price && <p className="movement-live__price">{price}</p>}
      {liveNotes(live, moment, money).map((note) => (
        <p key={note} className="movement-live__line">
          {note}
        </p>
      ))}
      {quantity !== null && normal !== null && normal > 0 && <QuantityBar quantity={quantity} normal={normal} open={moment === "open"} />}
      {lines.map((line) => (
        <p key={line} className="movement-live__line">
          {line}
        </p>
      ))}
      <p className="movement-live__closing">{liveClosingText(state, live, moment)}</p>
    </section>
  );
}
