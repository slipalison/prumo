import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { quoteDay } from "../lib/panel";
import { request } from "./client";
import { scoped } from "./scope";
import type { DayReference, DayReferences, PanelMonth } from "./panelTypes";
import type { Asset } from "./types";

export const panelApi = {
  month: () => request<PanelMonth>("GET", scoped("/portfolio/month")),
  dayReference: () => request<DayReferences>("GET", scoped("/portfolio/day-reference")),
};

export const panelKeys = {
  month: ["panel", "month"] as const,
  dayReference: ["panel", "day-reference"] as const,
};

/** De quanto em quanto tempo o painel pergunta de novo (o mês anda com o preço). */
export const PANEL_REFRESH_MS = 60_000;

export function usePanelMonth() {
  return useQuery({ queryKey: panelKeys.month, queryFn: panelApi.month, refetchInterval: PANEL_REFRESH_MS });
}

/** O dia da cotação de cada ativo. */
type QuoteDays = Record<string, string | null>;

const NO_REFERENCES: readonly DayReference[] = [];

/**
 * O fechamento anterior de cada ativo. O servidor o mede contra o dia da cotação
 * que ele tem, então ele muda quando chega o primeiro preço de um dia novo: a
 * aba aberta desde sexta, na segunda, pede de novo (o dia das cotações está na
 * chave). Enquanto a resposta não chega, valem as referências de quem continua
 * no mesmo dia; as de quem mudou são de outro fechamento e ficam de fora.
 * `isSettled`: a resposta já é a destas cotações, então quem não veio nela não
 * tem fechamento a medir.
 */
export function useDayReferences(assets: readonly Asset[]) {
  const days = useMemo<QuoteDays>(() => Object.fromEntries(assets.map((asset) => [asset.id, quoteDay(asset)])), [assets]);
  const query = useQuery({
    queryKey: [...panelKeys.dayReference, days],
    queryFn: async () => ({ references: (await panelApi.dayReference()).assets, days }),
    placeholderData: keepPreviousData,
  });
  const { data } = query;
  const references = useMemo(
    () => data?.references.filter(({ asset_id }) => data.days[asset_id] === days[asset_id]) ?? NO_REFERENCES,
    [data, days],
  );
  return { query, references, isSettled: data !== undefined && !query.isPlaceholderData };
}
