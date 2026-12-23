import { useEffect, useRef } from "react";
import { focusValidPill } from "./pickerFocus";
import "./seal.css";

type BackToCalculatedProps = {
  /** O texto diz para onde a nota volta: a calculada, a do setor ou nenhuma (`backText`). */
  text: string;
  /** As pílulas da mesma nota: o foco vai para elas quando este botão some. */
  pickerId: string;
  onBack: () => void;
  /** `button`: embaixo das pílulas; `link`: dentro da linha de texto, nas listas longas. */
  look?: "button" | "link";
};

/**
 * Tira a nota da pessoa, com o nome do que passa a valer. Tocar na pílula
 * preenchida faz o mesmo, mas gesto sem nome ninguém descobre. O botão some com
 * o próprio toque: o teclado continua na pílula que ficou valendo.
 */
export function BackToCalculated({ text, pickerId, onBack, look = "button" }: Readonly<BackToCalculatedProps>) {
  const pressed = useRef(false);
  useEffect(() => {
    pressed.current = false;
    return () => {
      if (pressed.current) focusValidPill(pickerId);
    };
  }, [pickerId]);
  return (
    <button
      type="button"
      className={look === "button" ? "grade-back" : "link-btn seal-line__action"}
      onClick={() => {
        pressed.current = true;
        onBack();
      }}
    >
      {text}
    </button>
  );
}
