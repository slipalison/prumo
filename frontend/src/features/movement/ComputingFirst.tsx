import type { SessionState } from "../../api/movementTypes";
import { computingText } from "./movementStory";
import "./movement.css";

/** A primeira leitura a caminho: quantos pregões já foram lidos, sem nada para a pessoa fazer. */
export function ComputingFirst({ computing }: Readonly<{ computing: NonNullable<SessionState["computing"]> }>) {
  const { sessions_read: read, sessions_needed: needed } = computing;
  return (
    <div className="movement-computing">
      <p className="movement-computing__text">{computingText(computing)}</p>
      <progress className="movement-computing__bar" max={needed} value={read} aria-label={`Pregões lidos: ${read} de ${needed}`} />
    </div>
  );
}
