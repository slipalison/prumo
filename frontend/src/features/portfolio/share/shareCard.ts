import type { Performance } from "../../../api/performanceTypes";
import type { Asset, AssetClass, Portfolio } from "../../../api/types";
import { CLASS_META } from "../../../lib/assetClasses";
import { formatDay, formatPercent, formatSignedPercent } from "../../../lib/format";
import type { Money } from "../../../lib/money";
import { assetName } from "../../../lib/rating";
import { cdiReturn, returnSubtitle, returnTitle } from "../../performance/performanceStory";
import { classOrder, classShares, gapPhrase, goalTitle, hasTargets, shareTitle } from "../portfolioStory";

/*
 * O cartão da carteira para mandar a alguém (docs/painel.md, "Compartilhar a
 * carteira"). Aqui só o que ele diz: a regra que escolhe os números, monta os
 * títulos-conclusão e decide o que sai. O desenho (SVG) está em
 * `shareCardSvg.ts`. Percentuais por padrão; R$ só quando a pessoa liga e o
 * olho está aberto.
 */

/** O que a pessoa escolhe na folha, a cada abertura. */
export type ShareOptions = {
  /** Lista os ativos de cada classe (nome e parte na carteira, só em %). */
  showAssets: boolean;
  /** Patrimônio e valor de cada classe, em R$. Desligado a cada abertura. */
  showValues: boolean;
  /** Título próprio, opcional, no topo do cartão. */
  title: string;
};

export const DEFAULT_SHARE_OPTIONS: ShareOptions = { showAssets: false, showValues: false, title: "" };

/** O tamanho máximo do título próprio: cabe numa linha do cartão. */
export const MAX_TITLE_LENGTH = 40;

export type ShareAssetRow = { name: string; percent: number; text: string };

export type ShareClassRow = {
  assetClass: AssetClass;
  label: string;
  /** Fatia de hoje e meta, em % da carteira (0–100). */
  current: number;
  target: number;
  /** A meta existe e a classe se mede contra ela. */
  hasTarget: boolean;
  currentText: string;
  /** "Meta 35,0%", "Sem meta" ou vazio (sem meta em nenhuma classe). */
  targetText: string;
  /** "35,8 p.p. acima", "na meta" ou vazio. */
  gapText: string;
  /** R$ da classe; `null` quando os valores não saem. */
  valueText: string | null;
  assets: ShareAssetRow[];
};

export type ShareBar = { key: "portfolio" | "cdi"; label: string; value: number; text: string };

export type ShareReturns = { title: string; subtitle: string; bars: ShareBar[] };

export type ShareCard = {
  /** O título próprio, já aparado; vazio se não houver. */
  customTitle: string;
  /** "Posição em 30/11/2026". */
  reference: string;
  /** O patrimônio em R$; `null` quando os valores não saem. */
  patrimony: string | null;
  classes: { title: string; subtitle: string; rows: ShareClassRow[]; showTargets: boolean; showAssets: boolean };
  /** A rentabilidade de 12 meses contra o CDI; `null` sem série para medir. */
  returns: ShareReturns | null;
  footer: string;
  /** Os valores em R$ entraram no cartão. */
  showsValues: boolean;
  /** O cartão em texto, para quem não vê a imagem (`alt`). */
  description: string;
};

export type ShareInput = {
  portfolio: Portfolio;
  /** O desempenho de 12 meses (`GET /performance`); `null` enquanto não há. */
  performance: Performance | null;
  options: ShareOptions;
  /** Os formatadores da tela: com o olho fechado, R$ nunca entra no cartão, mesmo ligado. */
  money: Money;
  now: Date;
};

const GOAL_SUBTITLE = "Fatia de cada classe e a meta de cada uma; até 0,5 p.p. é na meta";
const GOAL_SUBTITLE_NO_TARGETS = "Fatia de cada classe na carteira";
const ASSETS_SUBTITLE_PART = "; ativos em % da carteira";

const FOOTER =
  "Rentabilidade passada não garante rentabilidade futura. O Prumo informa a carteira; não recomenda compra nem venda.";

/** Nome de ativo que passa de `MAX_ASSET_NAME` cabe cortado, com reticências. */
const MAX_ASSET_NAME = 22;

function trimName(name: string): string {
  return name.length > MAX_ASSET_NAME ? `${name.slice(0, MAX_ASSET_NAME - 1).trimEnd()}…` : name;
}

/** Os ativos que a pessoa tem na classe (valor acima de zero), do maior para o menor, em % da carteira. */
function assetRows(assets: readonly Asset[], assetClass: AssetClass, total: number): ShareAssetRow[] {
  return assets
    .filter((a) => a.asset_class === assetClass && a.current_value > 0)
    .sort((a, b) => b.current_value - a.current_value)
    .map((a) => {
      const percent = total > 0 ? (a.current_value / total) * 100 : 0;
      return { name: trimName(assetName(a)), percent, text: formatPercent(percent) };
    });
}

function classRows(input: ShareInput, showValues: boolean): { rows: ShareClassRow[]; showTargets: boolean } {
  const { portfolio, options, money } = input;
  const showTargets = hasTargets(classShares(portfolio.classes));
  const rows = classOrder(portfolio.classes).map((c): ShareClassRow => {
    const hasTarget = showTargets && c.target_percent > 0;
    let targetText = "";
    if (showTargets) targetText = hasTarget ? `Meta ${formatPercent(c.target_percent)}` : "Sem meta";
    return {
      assetClass: c.asset_class,
      label: CLASS_META[c.asset_class].label,
      current: c.current_percent,
      target: c.target_percent,
      hasTarget,
      currentText: formatPercent(c.current_percent),
      targetText,
      gapText: hasTarget ? gapPhrase(c.current_percent - c.target_percent) : "",
      valueText: showValues ? money.brl(c.current_value) : null,
      assets: options.showAssets ? assetRows(portfolio.assets, c.asset_class, portfolio.total_value) : [],
    };
  });
  return { rows, showTargets };
}

/** O título da composição: a distância da meta (a conclusão da tela), ou a maior classe sem meta. */
function classesTitle(input: ShareInput, rows: readonly ShareClassRow[]): string {
  const shares = classShares(input.portfolio.classes);
  const byGoal = goalTitle(shares);
  if (byGoal) return byGoal;
  const bySize = shareTitle(rows.map((r) => ({ assetClass: r.assetClass, share: r.current })));
  return bySize ?? "Composição da carteira por classe";
}

/** A rentabilidade de 12 meses contra o CDI, se a série dá para medir. */
function returnsOf(performance: Performance | null): ShareReturns | null {
  if (!performance || performance.rebuilding_since) return null;
  const value = performance.return_percent;
  const { window } = performance;
  if (value === null || !window || window.from === window.to) return null;
  const bars: ShareBar[] = [{ key: "portfolio", label: "Carteira", value, text: formatSignedPercent(value, 2) }];
  const cdi = cdiReturn(performance);
  if (cdi !== null) bars.push({ key: "cdi", label: "CDI", value: cdi, text: formatSignedPercent(cdi, 2) });
  return { title: returnTitle(performance, "12m"), subtitle: returnSubtitle(performance), bars };
}

function describe(card: Omit<ShareCard, "description">): string {
  const lines = [card.customTitle, card.reference, card.patrimony ? `Patrimônio ${card.patrimony}` : "", card.classes.title];
  for (const row of card.classes.rows) {
    const parts = [`${row.label}: ${row.currentText} da carteira`, row.targetText, row.gapText, row.valueText ?? ""];
    lines.push(parts.filter(Boolean).join(", "));
    const assets = row.assets.map((a) => `${a.name} ${a.text}`).join(", ");
    if (row.assets.length > 0) lines.push(`Ativos de ${row.label}: ${assets}`);
  }
  if (card.returns) {
    lines.push(card.returns.title, card.returns.bars.map((b) => `${b.label} ${b.text}`).join("; "));
  }
  lines.push(card.footer);
  return `${lines
    .filter(Boolean)
    .map((line) => line.replace(/\.$/, ""))
    .join(". ")}.`;
}

/**
 * Monta o cartão. R$ só entra com `showValues` ligado **e** o olho aberto: com
 * os valores ocultos nada em reais sai (nem a máscara, que num cartão para
 * fora diria que havia um valor).
 */
export function buildShareCard(input: ShareInput): ShareCard {
  const { portfolio, performance, options, money, now } = input;
  const showValues = options.showValues && !money.hidden;
  const { rows, showTargets } = classRows(input, showValues);
  const base = {
    customTitle: options.title.trim().slice(0, MAX_TITLE_LENGTH),
    reference: `Posição em ${formatDay(portfolio.quotes_updated_at ?? now.toISOString())}`,
    patrimony: showValues ? money.brl(portfolio.total_value) : null,
    classes: {
      title: classesTitle(input, rows),
      subtitle: `${showTargets ? GOAL_SUBTITLE : GOAL_SUBTITLE_NO_TARGETS}${options.showAssets ? ASSETS_SUBTITLE_PART : ""}`,
      rows,
      showTargets,
      showAssets: options.showAssets,
    },
    returns: returnsOf(performance),
    footer: FOOTER,
    showsValues: showValues,
  };
  return { ...base, description: describe(base) };
}
