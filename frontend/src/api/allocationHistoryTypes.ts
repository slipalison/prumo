// Espelho exato do JSON de docs/api.md § Distância da meta ao longo do tempo.
import type { AssetClass } from "./types";

/** Os períodos que a rota aceita (`month`, `ytd`, `5y` também existem; a tela usa estes). */
export type AllocationPeriod = "12m" | "2y" | "all";

/** A fatia de uma classe no fim do mês e a meta que valia nele, em % da carteira (0–100). */
export type AllocationClassShare = {
  asset_class: AssetClass;
  percent: number;
  /** 0 = a classe não tinha meta. */
  target_percent: number;
};

export type AllocationAssetShare = { asset_id: string; percent: number };

/** A carteira no fim de um mês: o último dia com foto. Mês sem foto não vem. */
export type AllocationPoint = {
  date: string;
  /** As classes com fatia ou com meta; a que não vem tinha as duas em zero. */
  classes: AllocationClassShare[];
  /** Os ativos com valor, do maior para o menor. */
  assets: AllocationAssetShare[];
};

/** Quem é cada ativo dos pontos, pelo cadastro de hoje (a foto não guarda a classe do dia). */
export type AllocationAsset = {
  asset_id: string;
  /** `null` na renda fixa por valor. */
  symbol: string | null;
  name: string;
  asset_class: AssetClass;
};

/** `GET /history/allocation?period=&step=month`. */
export type AllocationHistory = {
  period: string;
  step: "month";
  /**
   * Desde quando as metas estão registradas (`YYYY-MM-DD`); antes disso cada mês
   * compara com a meta de hoje. `null` sem nenhuma meta gravada.
   */
  targets_recorded_from: string | null;
  /**
   * `false` em "Todas" com mais de uma carteira: sem meta (cada carteira tem as
   * suas), `target_percent` zero. Ausente em servidor de antes das carteiras.
   */
  has_targets?: boolean;
  assets: AllocationAsset[];
  points: AllocationPoint[];
};
