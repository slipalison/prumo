import type { ReactNode } from "react";
import type { SealLevelCode, SealState } from "../../api/sealTypes";
import { Svg } from "../../components/icons";

/*
 * Os ícones do selo. Cada nível e cada estado tem a sua forma: em tons de
 * cinza, sem a cor, continuam sendo seis e cinco desenhos diferentes. Todos na
 * grade de 24 do app; a cor vem de `data-level`/`data-state` (seal.css), só no
 * ícone.
 */

/** O selo: um círculo de borda recortada, oito gomos (menos some a 14 px; mais vira serrilha). */
const SEAL_PATH =
  "M8.75 4.15A3.55 3.55 0 0 1 15.25 4.15A3.55 3.55 0 0 1 19.85 8.75A3.55 3.55 0 0 1 19.85 15.25A3.55 3.55 0 0 1 15.25 19.85A3.55 3.55 0 0 1 8.75 19.85A3.55 3.55 0 0 1 4.15 15.25A3.55 3.55 0 0 1 4.15 8.75A3.55 3.55 0 0 1 8.75 4.15Z";

const CHECK = "M8.4 12.3l2.5 2.5 4.8-5.2";
const BANG = "M12 8.2v4.6M12 15.9v.01";
const CROSS = "M9.3 9.3l5.4 5.4M14.7 9.3l-5.4 5.4";

/** O desenho de cada nível; o "Sem selo" não tem ícone: não há selo a mostrar. */
const LEVEL_MARK: Record<Exclude<SealLevelCode, "none">, ReactNode> = {
  // Cheio só no "tudo": o traço vira recorte sobre o preenchimento.
  all_met: (
    <>
      <path d={SEAL_PATH} fill="currentColor" />
      <path d={CHECK} className="seal-mark__cut" />
    </>
  ),
  caveat: (
    <>
      <path d={SEAL_PATH} />
      <path d={CHECK} />
    </>
  ),
  attention: (
    <>
      <path d={SEAL_PATH} />
      <path d={BANG} />
    </>
  ),
  not_met: (
    <>
      <path d={SEAL_PATH} />
      <path d={CROSS} />
    </>
  ),
  // Um traço por gomo: o contorno está lá, falta fechar.
  incomplete: <path d={SEAL_PATH} strokeDasharray="4.4 3.827" strokeDashoffset="-1.91" />,
};

const STATE_MARK: Record<SealState, ReactNode> = {
  met: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d={CHECK} />
    </>
  ),
  caution: (
    <>
      <path d="M12 3.6 21.3 19.6a.9.9 0 0 1-.8 1.3H3.5a.9.9 0 0 1-.8-1.3Z" />
      <path d="M12 9.8v4.6M12 17.4v.01" />
    </>
  ),
  unmet: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d={CROSS} />
    </>
  ),
  missing: <circle cx="12" cy="12" r="9" strokeDasharray="3.6 3.469" />,
  not_applicable: <path d="M6 12h12" />,
};

type MarkProps = { size?: number };

export function LevelMark({ level, size = 16 }: Readonly<MarkProps & { level: SealLevelCode }>) {
  if (level === "none") return null;
  return (
    <Svg width={size} height={size} strokeWidth="2.1" className="seal-mark" data-level={level}>
      {LEVEL_MARK[level]}
    </Svg>
  );
}

export function StateMark({ state, size = 18 }: Readonly<MarkProps & { state: SealState }>) {
  return (
    <Svg width={size} height={size} strokeWidth="2" className="seal-mark" data-state={state}>
      {STATE_MARK[state]}
    </Svg>
  );
}
