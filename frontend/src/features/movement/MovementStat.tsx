import type { MarketAsset } from "../../api/marketTypes";
import type { Stat } from "../../components/Layout";
import { jumpToSection } from "../../lib/jumpTo";
import { MOVEMENT_SECTION_ID } from "./movementLinks";
import { movementStatText } from "./movementStory";
import { ReadingLabel } from "./ReadingLabel";
import "./movement.css";

/**
 * A caixa "Movimento" da faixa de números, logo depois do Preço: a leitura do
 * último pregão, ou que a de hoje sai à noite. Vem no próprio papel, sem
 * outro pedido.
 */
export function movementStat(asset: Pick<MarketAsset, "movement" | "session_state">): Stat {
  const { reading, text, day, link } = movementStatText(asset.movement ?? null, asset.session_state);
  return {
    id: "movement",
    label: "Movimento",
    value: reading === null ? <span className="movement-stat__text">{text}</span> : <ReadingLabel reading={reading} size="title" className="movement-stat" />,
    detail: (
      <>
        {day}
        {link !== null && (
          <button type="button" className="link-btn movement-stat__jump" onClick={() => jumpToSection(MOVEMENT_SECTION_ID)}>
            {link}
          </button>
        )}
      </>
    ),
  };
}
