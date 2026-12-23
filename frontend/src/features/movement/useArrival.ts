import { useState } from "react";
import type { PriceStep } from "./movementStory";

/**
 * O que o leitor de tela ouve no bloco de hoje: uma vez, a frase que entrou no
 * lugar de "Buscando…" (o preço que chegou, ou que ele ainda não chegou). Quem
 * abre a página com o preço lá não ouve nada, e o preço que muda a cada minuto
 * também não é dito: a frase sai assim que envelhece.
 */
export function useArrival(step: PriceStep, said: string): string {
  const [heard, setHeard] = useState({ step, text: "" });
  if (heard.step !== step) setHeard({ step, text: heard.step === "settled" ? "" : said });
  else if (heard.text !== "" && heard.text !== said) setHeard({ step, text: "" });
  return heard.text;
}
