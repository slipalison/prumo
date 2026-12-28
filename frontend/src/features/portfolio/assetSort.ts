import type { Asset } from "../../api/types";
import { unitOf } from "../../lib/assetClasses";
import { readIdeal } from "../../lib/ideal";
import { quoteDay, type DayMover } from "../../lib/panel";
import { assetName } from "../../lib/rating";
import { isUnrated } from "../../lib/score";
import type { SortSpec } from "../../lib/sort";

/** A chave da ordem da lista de ativos da Carteira: uma ordem para todas as classes. */
export const ASSET_SORT_ID = "carteira.ativos";

/**
 * A variação do dia de cada ativo, a mesma de "Altas e baixas"
 * (`dayMovers`): o número, ou por que não há. `undefined` no mapa inteiro
 * enquanto as referências do dia carregam.
 */
export type DayReading = { percent: number } | { percent: null; reason: string };

/** Por que um ativo não tem variação do dia, para o leitor de tela (a tela mostra "—"). */
export const NO_QUOTE = "sem variação do dia: o preço não vem da bolsa";
export const NO_CLOSE = "sem variação do dia: sem fechamento anterior";
export const NO_TRADE = "sem variação do dia: a cotação é de um dia anterior";

/**
 * O dia de cada ativo da carteira, pela regra de `dayMovers`: entra na coluna
 * quem entra nas altas e baixas. Preço manual, renda fixa por valor e sem
 * cotação: "o preço não vem da bolsa". Cotado mas sem fechamento anterior
 * (ainda não tem, comprado hoje pela primeira vez): "sem fechamento anterior".
 * Sem negócio no dia que a tela mostra: "a cotação é de um dia anterior".
 */
export function dayReadings(assets: readonly Asset[], movers: readonly DayMover[]): Map<string, DayReading> {
  const byId = new Map(movers.map((mover) => [mover.id, mover]));
  return new Map(assets.map((asset) => [asset.id, readingOf(asset, byId.get(asset.id))]));
}

function readingOf(asset: Asset, mover: DayMover | undefined): DayReading {
  if (mover && mover.changePercent !== null) return { percent: mover.changePercent };
  if (mover?.timing === "stale") return { percent: null, reason: NO_TRADE };
  return { percent: null, reason: quoteDay(asset) === null ? NO_QUOTE : NO_CLOSE };
}

type AssetSortInput = {
  /** Todos os ativos da carteira (a fatia da classe se mede entre os da mesma classe). */
  assets: readonly Asset[];
  /** `false` em "Todas": sem meta, a fatia é a da classe e o campo Ideal não existe. */
  withIdeal: boolean;
  /** O dia de cada ativo; `undefined` enquanto as referências carregam (ou com erro). */
  days: ReadonlyMap<string, DayReading> | undefined;
};

/**
 * A ordem da lista de ativos da Carteira (`carteira.ativos`, caso B): o padrão é
 * a ordem em que foram cadastrados (a do servidor). Cada campo ordena pelo
 * número que a linha escreve: "Fatia da classe" pela fatia entre os que
 * recebem (com ideal) ou pela da classe; "Sem nota" não é nota 0.
 */
export function assetSortSpec({ assets, withIdeal, days }: AssetSortInput): SortSpec<Asset> {
  const byClass = new Map<string, Asset[]>();
  for (const asset of assets) byClass.set(asset.asset_class, [...(byClass.get(asset.asset_class) ?? []), asset]);
  const reading = (asset: Asset) => readIdeal(asset, byClass.get(asset.asset_class) ?? []);
  return {
    id: ASSET_SORT_ID,
    defaultLabel: "na ordem em que foram cadastrados",
    fields: [
      { key: "name", label: "Ativo", kind: "text", value: assetName },
      {
        key: "quantity",
        label: "Quantidade",
        kind: "number",
        value: (asset) => (unitOf(asset.asset_class, asset.listed_on_b3, asset.treasury) === "value" ? null : asset.quantity),
      },
      { key: "price", label: "Preço", kind: "number", value: (asset) => asset.unit_price },
      { key: "average", label: "Preço médio", kind: "number", value: (asset) => asset.average_price },
      { key: "value", label: "Valor", kind: "number", value: (asset) => asset.current_value },
      { key: "day", label: "No dia", kind: "number", value: (asset) => days?.get(asset.id)?.percent },
      { key: "return", label: "Rentabilidade", kind: "number", value: (asset) => asset.return_percent },
      {
        key: "share",
        label: "Fatia da classe",
        kind: "number",
        value: (asset) => {
          const ideal = reading(asset);
          return withIdeal && ideal.counts ? ideal.currentShare : asset.class_percent;
        },
      },
      ...(withIdeal
        ? [
            {
              key: "ideal",
              label: "Ideal",
              kind: "number" as const,
              value: (asset: Asset) => (reading(asset).counts ? asset.ideal_class_percent : null),
            },
          ]
        : []),
      { key: "score", label: "Nota", kind: "number", value: (asset) => (isUnrated(asset) ? null : asset.score) },
    ],
  };
}
