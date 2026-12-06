import type { BasketClassMembers } from "../api/strategyTypes";
import type { AssetClass } from "../api/types";
import { basketMembersOf, type CandidateSeed } from "../test/basketFake";
import { basketSeeds, basketSettings, emptyStudyList, onlyPortfolioSeeds, setBasketSeeds } from "../test/basketHandlers";

/*
 * A cesta pelos critérios na demonstração (telas-f2-h § 5): as sementes de
 * test/basketFake.ts e os estados de borda pelo endereço, como o cenário da
 * meta atingida (`?cenario=…`, antes do `#`):
 *
 * - `cesta-vazia`: nenhum ativo passa nas regras (as classes ficam sem membro);
 * - `cesta-carteira`: só ativos que já estão na carteira (nada para estudar);
 * - `sem-lista`: a lista de estudo dos EUA vazia (só os ETFs da B3 ficam);
 * - `sec-desligada`: a leitura da SEC desligada (os dos EUA ficam sem régua).
 *
 * Tudo FICTÍCIO.
 */

export const BASKET_SCENARIOS = ["cesta-vazia", "cesta-carteira", "sem-lista", "sec-desligada"] as const;
export type BasketScenario = (typeof BASKET_SCENARIOS)[number];

export function basketScenario(search: string = globalThis.location?.search ?? ""): BasketScenario | null {
  const asked = new URLSearchParams(search).get("cenario");
  return BASKET_SCENARIOS.find((s) => s === asked) ?? null;
}

const CLASSES: AssetClass[] = ["br_stocks", "br_reits", "intl_stocks", "us_reits"];

/** Ninguém passa: cada semente vira "sem parte calculável" (nenhuma pergunta respondida). */
function noneEligible(seed: CandidateSeed): CandidateSeed {
  return { ...seed, yes: 0, no: 0, noData: 0, out: (seed.out ?? 0) + seed.yes + seed.no + seed.noData, canYes: 0, canNo: 0 };
}

function secDisabled(seed: CandidateSeed): CandidateSeed {
  return seed.origin.startsWith("us_") ? { ...seed, reading: "sec_disabled", yes: 0, no: 0, noData: 0, canYes: 0, canNo: 0 } : seed;
}

let applied = false;

/** Aplica o cenário do endereço uma vez (os estados da cesta são do banco falso, que vive na página). */
export function applyBasketScenario(): void {
  if (applied) return;
  applied = true;
  const scenario = basketScenario();
  if (scenario === "cesta-carteira") onlyPortfolioSeeds();
  if (scenario === "sem-lista") emptyStudyList();
  for (const c of CLASSES) {
    if (scenario === "cesta-vazia") setBasketSeeds(c, basketSeeds(c).map(noneEligible));
    if (scenario === "sec-desligada") setBasketSeeds(c, basketSeeds(c).map(secDisabled));
  }
}

/** Os membros da cesta das classes de um objetivo (a célula do quadro em Estratégias). */
export function demoBasketMembers(classes: readonly AssetClass[]): BasketClassMembers[] {
  applyBasketScenario();
  return classes.map((c) => basketMembersOf(c, basketSeeds(c), basketSettings()));
}
