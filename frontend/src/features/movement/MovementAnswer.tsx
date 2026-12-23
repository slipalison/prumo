import type { MovementDay } from "../../api/movementTypes";
import type { Money } from "../../lib/money";
import type { HeadingTag } from "./MovementBlock";
import { dayMeaning, dayTitle, noReadingText } from "./movementStory";
import { hasReading, NEVER_PREDICTS, READING_DEFINITION } from "./movementText";
import { ReadingLabel } from "./ReadingLabel";
import "./movement.css";

type MovementAnswerProps = { symbol: string; day: MovementDay; today: string; money: Money; titleAs: HeadingTag };

/**
 * A resposta da seção: o que houve no dia, o nome da leitura com a definição
 * dela e o que isso quer dizer. A última linha é fixa: a leitura não prevê.
 */
export function MovementAnswer({ symbol, day, today, money, titleAs: Title }: Readonly<MovementAnswerProps>) {
  if (!hasReading(day.reading)) {
    return (
      <div className="movement-answer">
        <Title className="movement-answer__reading">
          <ReadingLabel reading={day.reading} size="title" />
        </Title>
        <p className="movement-answer__text">{noReadingText(symbol, day, today, money)}</p>
      </div>
    );
  }
  return (
    <div className="movement-answer">
      <Title className="movement-answer__title">{dayTitle(symbol, day, today)}</Title>
      <p className="movement-answer__reading">
        <ReadingLabel reading={day.reading} size="title" term />
        <span className="movement-answer__definition">{READING_DEFINITION[day.reading]}</span>
      </p>
      <p className="movement-answer__text">
        {dayMeaning(day)} <span className="movement-answer__never">{NEVER_PREDICTS}</span>
      </p>
    </div>
  );
}
