import { CONTRIBUTION_ORIGINS, type ContributionFilters, type ContributionOrigin, type ContributionPeriodKey } from "../../api/contributionsTypes";
import { ASSET_CLASSES, type AssetClass } from "../../api/types";
import { hashQuery } from "../../lib/route";

/*
 * O recorte de Carteira › Aportes mora no endereço
 * (`#/carteira/aportes?periodo=2y&classe=br_reits&ativo=KNRI11`; o ativo sem
 * símbolo vai pelo id, `ativo_id=…`): voltar
 * funciona, o link copiado abre no mesmo recorte e as outras telas (o
 * Desempenho, a folha do ativo, o Aportar) abrem a página já filtrada. Nada
 * disso é lembrado no aparelho: sem endereço, a página abre em 12 meses, sem
 * filtro.
 */

export const CONTRIBUTIONS_PATH = "#/carteira/aportes";

export const PERIOD_KEYS: readonly ContributionPeriodKey[] = ["month", "ytd", "12m", "2y", "5y", "all", "custom"];
export const DEFAULT_PERIOD: ContributionPeriodKey = "12m";

const ISO_DAY = /^\d{4}-\d{2}-\d{2}$/;
/** Um id de ativo: letras, dígitos e hífen (o servidor recusa o que não conhece). */
const ASSET_ID = /^[\w-]{1,64}$/;

/** O que a página lê do endereço. `lancar` abre "Lançar compra" (a volta da escolha de carteira em "Todas"). */
export type ContributionsAddress = { filters: ContributionFilters; launch: boolean };

function readMoney(raw: string | null): number | undefined {
  if (raw === null || raw.trim() === "") return undefined;
  const value = Number(raw);
  return Number.isFinite(value) && value >= 0 ? value : undefined;
}

function readAssetId(raw: string | null): string | undefined {
  const id = raw?.trim() ?? "";
  return ASSET_ID.test(id) ? id : undefined;
}

function readOrigins(raw: string | null): ContributionOrigin[] | undefined {
  const origins = (raw ?? "").split(",").filter((o): o is ContributionOrigin => CONTRIBUTION_ORIGINS.includes(o as ContributionOrigin));
  return origins.length > 0 ? CONTRIBUTION_ORIGINS.filter((o) => origins.includes(o)) : undefined;
}

function readPeriod(query: URLSearchParams): Pick<ContributionFilters, "period" | "from" | "to"> {
  const period = query.get("periodo") as ContributionPeriodKey | null;
  if (period === null || !PERIOD_KEYS.includes(period)) return { period: DEFAULT_PERIOD };
  if (period !== "custom") return { period };
  const from = query.get("de") ?? "";
  const to = query.get("ate") ?? "";
  return { period, from: ISO_DAY.test(from) ? from : undefined, to: ISO_DAY.test(to) ? to : undefined };
}

/** O recorte do endereço; parâmetro estranho ou inválido é ignorado (a página abre no padrão dele). */
export function readAddress(hash: string): ContributionsAddress {
  const query = hashQuery(hash);
  const assetClass = query.get("classe");
  const filters: ContributionFilters = {
    ...readPeriod(query),
    asset_class: ASSET_CLASSES.includes(assetClass as AssetClass) ? (assetClass as AssetClass) : undefined,
    symbol: query.get("ativo")?.trim().toUpperCase() || undefined,
    asset_id: readAssetId(query.get("ativo_id")),
    origin: readOrigins(query.get("origem")),
    min: readMoney(query.get("min")),
    max: readMoney(query.get("max")),
  };
  return { filters: dropEmpty(filters), launch: query.get("lancar") === "1" };
}

function dropEmpty(filters: ContributionFilters): ContributionFilters {
  const entries: [string, unknown][] = Object.entries(filters);
  return Object.fromEntries(entries.filter(([, value]) => value !== undefined)) as ContributionFilters;
}

/** O endereço do recorte; o padrão (12 meses, sem filtro) não vai escrito. */
export function addressOf(filters: ContributionFilters, launch = false): string {
  const query = new URLSearchParams();
  if (filters.period !== DEFAULT_PERIOD) query.set("periodo", filters.period);
  if (filters.period === "custom") {
    if (filters.from) query.set("de", filters.from);
    if (filters.to) query.set("ate", filters.to);
  }
  if (filters.asset_class) query.set("classe", filters.asset_class);
  if (filters.symbol) query.set("ativo", filters.symbol);
  if (filters.asset_id) query.set("ativo_id", filters.asset_id);
  if (filters.origin && filters.origin.length > 0) query.set("origem", filters.origin.join(","));
  if (filters.min !== undefined) query.set("min", String(filters.min));
  if (filters.max !== undefined) query.set("max", String(filters.max));
  if (launch) query.set("lancar", "1");
  const text = query.toString();
  return text ? `${CONTRIBUTIONS_PATH}?${text}` : CONTRIBUTIONS_PATH;
}

/** Algum filtro além do período (classe, ativo, origem, valor). */
export function hasFilter(filters: ContributionFilters): boolean {
  return Boolean(
    filters.asset_class || filters.symbol || filters.asset_id || (filters.origin && filters.origin.length > 0) || filters.min !== undefined || filters.max !== undefined,
  );
}

/** O mesmo período, sem os filtros ("Limpar filtros"). */
export function withoutFilters(filters: ContributionFilters): ContributionFilters {
  return dropEmpty({ period: filters.period, from: filters.from, to: filters.to });
}

/** O erro das datas escolhidas em "Datas", antes de perguntar ao servidor (`null`: tudo certo). */
export function customDatesError(filters: ContributionFilters, today: string): { field: "from" | "to"; message: string } | null {
  if (filters.period !== "custom") return null;
  if (!filters.from) return { field: "from", message: "Escolha a data de início." };
  if (!filters.to) return { field: "to", message: "Escolha a data de fim." };
  if (filters.to > today) return { field: "to", message: "Escolha uma data até hoje." };
  if (filters.from > filters.to) return { field: "from", message: "A data de início vem antes da data de fim." };
  return null;
}

/** O valor mínimo depois do máximo: a frase no campo, sem perguntar ao servidor. */
export function valueRangeError(filters: ContributionFilters): string | null {
  return filters.min !== undefined && filters.max !== undefined && filters.min > filters.max ? "O valor inicial fica acima do valor final." : null;
}

/** Os links das outras telas: o período do Desempenho, o ativo da folha (pelo símbolo; sem símbolo, pelo id), a origem do Aportar. */
export const contributionsLink = {
  period: (period: ContributionPeriodKey) => addressOf({ period }),
  asset: (asset: { id: string; symbol: string | null }) =>
    addressOf(asset.symbol ? { period: "all", symbol: asset.symbol } : { period: "all", asset_id: asset.id }),
  aportar: () => addressOf({ period: DEFAULT_PERIOD, origin: ["aportar"] }),
};
