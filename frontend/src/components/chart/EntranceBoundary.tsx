import { PresenceContext } from "motion/react";
import type { ReactNode } from "react";

/**
 * A fronteira que deixa a entrada de um gráfico independente de quem está em
 * volta (docs/design.md, "Efeitos de gráfico").
 *
 * O `Shell` troca de tela com `<AnimatePresence initial={false}>`. O `motion`
 * repassa esse `initial: false` à tela que já estava lá no primeiro desenho, e
 * todo componente `motion` criado dentro dela — mesmo minutos depois, por um
 * clique — nasce com a entrada bloqueada (`blockInitialAnimation`). Medido em
 * 2026-12-01: na primeira tela da sessão, o recorte da linha e a máscara da
 * rosca já nasciam no estado final; depois de qualquer troca de tela, animavam.
 *
 * Aqui o contexto de presença é zerado para as marcas de dentro: elas entram
 * sempre. O que se abre mão é participar da saída de um `AnimatePresence` de
 * fora, e as marcas de gráfico não têm animação de saída (quem sai é a tela,
 * acima desta fronteira).
 *
 * "Menos movimento" continua valendo: quem decide é `useEntrance`, não o
 * contexto de presença.
 */
export function EntranceBoundary({ children }: Readonly<{ children: ReactNode }>) {
  return <PresenceContext.Provider value={null}>{children}</PresenceContext.Provider>;
}
