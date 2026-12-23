import type { AssetMovement, MovementLive as Live } from "../../api/movementTypes";
import { cx } from "../../lib/cx";
import type { Money } from "../../lib/money";
import { ratioMax } from "./movementDrawing";
import {
  blankDigits,
  expectedLive,
  liveClosingText,
  liveGapText,
  liveHeading,
  liveIssuedText,
  liveNotes,
  livePriceStep,
  livePriceText,
  liveVolumeText,
  type LiveMoment,
} from "./movementStory";
import { clockText, countText } from "./movementText";
import { RatioTrack } from "./RatioBars";
import { useArrival } from "./useArrival";
import "./movement.css";

type NumbersProps = { movement: AssetMovement; live: Live; moment: LiveMoment; money: Money };
type MovementLiveProps = NumbersProps & {
  /** As perguntas rápidas acabaram e o preço de hoje não chegou. */
  overdue: boolean;
};

/**
 * De quando é o preço: a B3 gratuita chega 15 minutos atrasada. Enquanto ele
 * não chega, o lugar da hora fica guardado: no celular ela é uma linha a mais.
 */
function AsOf({ live, moment, waiting }: Readonly<Pick<NumbersProps, "live" | "moment"> & { waiting: boolean }>) {
  const at = live.status === "live" && live.as_of !== null ? clockText(live.as_of) : "";
  if (moment !== "open" || (at === "" && !waiting)) return null;
  return (
    <span className="movement-live__clock" data-waiting={waiting || undefined} aria-hidden={waiting || undefined}>
      <span className="live-badge__dot" aria-hidden="true" />
      {at || "00h00"}, com 15 min de atraso
    </span>
  );
}

type Write = (text: string) => string;
const asIs: Write = (text) => text;

/** Quanto já negociou contra um dia inteiro comum: o tracejado é o dia inteiro. */
function QuantityBar({ quantity, normal, open, write }: Readonly<{ quantity: number; normal: number; open: boolean; write: Write }>) {
  const ratio = quantity / normal;
  const max = ratioMax([ratio]);
  return (
    <div className="movement-live__bar" aria-hidden="true">
      <span className="movement-live__bar-name">{open ? "Hoje até agora" : "No dia"}</span>
      <RatioTrack ratio={ratio} max={max} focus={ratio >= 1} />
      <span className="movement-live__bar-value">{write(countText(quantity))}</span>
      <span className="movement-live__normal">
        <span style={{ ["--at" as string]: `${(1 / max) * 100}%` }}>
          um dia inteiro comum: {write(countText(normal))}
        </span>
      </span>
    </div>
  );
}

/** O preço de agora, o que entrou na abertura e quanto já negociou. */
function LiveNumbers({ movement, live, moment, money, write = asIs }: Readonly<NumbersProps & { write?: Write }>) {
  const { symbol, session_state: state } = movement;
  const price = livePriceText(symbol, state, live, moment, money);
  const lines = [liveVolumeText(live, movement, moment), liveIssuedText(live, movement.group)].filter((line) => line !== "");
  const { quantity, normal_quantity: normal } = live;
  return (
    <>
      {price && <p className="movement-live__price">{write(price)}</p>}
      {liveNotes(live, moment, money).map((note) => (
        <p key={note} className="movement-live__line">
          {note}
        </p>
      ))}
      {quantity !== null && normal !== null && normal > 0 && <QuantityBar quantity={quantity} normal={normal} open={moment === "open"} write={write} />}
      {lines.map((line) => (
        <p key={line} className="movement-live__line">
          {write(line)}
        </p>
      ))}
    </>
  );
}

/**
 * O preço de hoje a caminho. O bloco já tem a altura de quando ele chega: por
 * baixo da frase vai um molde com as mesmas frases e sem algarismo nenhum, que
 * quebra as linhas onde elas vão quebrar. À vista ficam só o trilho e o lugar
 * das linhas.
 */
function PriceOnItsWay({ text, ...numbers }: Readonly<NumbersProps & { text: string | null }>) {
  return (
    <div className="movement-live__wait">
      <div className="movement-live__body movement-live__mold" aria-hidden="true">
        <LiveNumbers {...numbers} live={expectedLive(numbers.live)} write={blankDigits} />
      </div>
      <p className="movement-live__gap">{text}</p>
    </div>
  );
}

/**
 * O pregão em andamento, ou fechado sem o arquivo da B3: só o que já é
 * definitivo (a variação de agora e quanto já negociou contra um dia inteiro).
 * Nenhum nome de leitura aparece aqui: ela sai à noite.
 */
export function MovementLive({ movement, live, moment, money, overdue }: Readonly<MovementLiveProps>) {
  const { symbol, session_state: state } = movement;
  const numbers = { movement, live, moment, money };
  const step = livePriceStep(live, overdue);
  const gap = liveGapText(symbol, state, live, money, overdue);
  const price = livePriceText(symbol, state, live, moment, money);
  const heard = useArrival(step, [gap ?? "", price].filter((text) => text !== "").join(" "));
  return (
    <section className="movement-live" aria-label={liveHeading(state, live, moment)}>
      <output className="sr-only">{heard}</output>
      <p className="movement-live__head">
        <span className="eyebrow">{liveHeading(state, live, moment)}</span>
        <AsOf live={live} moment={moment} waiting={step === "waiting"} />
      </p>
      {step === "waiting" ? (
        <PriceOnItsWay {...numbers} text={gap} />
      ) : (
        <div className={cx("movement-live__body", heard !== "" && "chart-fade")}>
          {gap && <p className="movement-live__gap">{gap}</p>}
          <LiveNumbers {...numbers} />
        </div>
      )}
      <p className="movement-live__closing">{liveClosingText(state, live, moment)}</p>
    </section>
  );
}
