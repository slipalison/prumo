import { useState } from "react";
import type { NewsItem } from "../../api/newsTypes";
import { pickFront, type FrontSource } from "./frontNews";

type Leads = readonly (NewsItem | null)[];

/**
 * As matérias de cada lista do Início (`pickFront`), com o destaque firme: a
 * tela busca de novo ao voltar para a janela, e um cartão grande que troca
 * embaixo do dedo abre a matéria errada. Ele só muda quando sai da lista; quem
 * sai do Início e volta encontra o destaque da hora.
 */
export function useSteadyFront(sources: readonly FrontSource[], filling: number) {
  const [leads, setLeads] = useState<Leads>([]);
  const picks = pickFront(sources, { filling, leads });
  const latest: Leads = picks.map((picked, position) => (picked === null ? (leads[position] ?? null) : (picked[0] ?? null)));
  if (latest.some((lead, position) => lead !== (leads[position] ?? null))) setLeads(latest);
  return picks;
}
