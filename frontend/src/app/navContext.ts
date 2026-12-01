import { createContext, useContext } from "react";
import type { NavArea } from "./navigation";

/**
 * As áreas do app para as telas que as listam (o mapa de "Tudo"). Vêm pelo
 * contexto, e não por `import`, porque `routes.tsx` importa as telas: a tela
 * que importasse a lista fecharia um ciclo.
 */
export const NavAreasContext = createContext<readonly NavArea[]>([]);

export function useNavAreas(): readonly NavArea[] {
  return useContext(NavAreasContext);
}
