import type { SealFlow } from "./useSealFlow";

/** A região viva do selo: o resultado de cada gravação, uma vez, para o leitor de tela. */
export function SealLive({ live }: Readonly<{ live: SealFlow["live"] }>) {
  return (
    <p className="sr-only" aria-live="polite">
      <span key={live.turn}>{live.text}</span>
    </p>
  );
}
