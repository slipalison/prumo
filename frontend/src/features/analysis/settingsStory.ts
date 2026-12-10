import type { ConfigRequest } from "../../api/analysisTypes";

/**
 * Quantas coisas a pessoa mudou em Regras da análise, para a barra de salvar:
 * cada regra com ligar/desligar ou limite novo conta uma vez (mexer nos dois
 * é uma regra só), mais cada rendimento-alvo do Bazin (B3 e EUA) e cada prêmio de FII.
 */
export function countChanges(request: ConfigRequest): number {
  const rules = Object.keys(request.rules ?? {}).length;
  const references = [request.bazin_yield, request.bazin_yield_us, request.brick_premium, request.paper_premium].filter((value) => value !== undefined).length;
  return rules + references;
}
