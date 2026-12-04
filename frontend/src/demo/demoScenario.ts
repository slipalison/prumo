/*
 * O cenário da demonstração, pelo endereço da página: `?cenario=meta-atingida`
 * (antes do `#`) troca a meta de renda pela de uma carteira grande que já paga
 * a meta pela média de até 5 anos, mas não pelos 12 meses nem pelo recebido
 * (test/strategyFake.ts, `reachedModel`). Sem o parâmetro, a demonstração de
 * sempre. Tudo FICTÍCIO.
 */

/** O nome do cenário "meta já atingida" no endereço. */
export const REACHED_SCENARIO = "meta-atingida";

/** A demonstração está no cenário "meta já atingida". */
export function reachedScenario(search: string = globalThis.location?.search ?? ""): boolean {
  return new URLSearchParams(search).get("cenario") === REACHED_SCENARIO;
}
