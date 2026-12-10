import { useAssetAnswers } from "../../api/answers";
import type { AnswersTarget, AssetAnswers } from "../../api/answersTypes";
import type { Asset } from "../../api/types";
import { originLabel } from "./answersStory";

/*
 * As respostas de um ativo da carteira pelo símbolo (o mesmo endpoint das de
 * estudo): a origem de cada uma, para a etiqueta "via MCP" da aba Nota, e o
 * lote mais novo do assistente, para o aviso com Desfazer.
 */

const NO_TARGET: AnswersTarget = { symbol: "", market: "b3" };

/** Por onde ler as respostas do ativo pelo símbolo: B3 (nativo ou cotado lá) ou EUA; `null` sem ticker. */
export function answersTargetOf(asset: Pick<Asset, "symbol" | "asset_class" | "listed_on_b3">): AnswersTarget | null {
  const symbol = asset.symbol;
  if (!symbol) return null;
  const us = (asset.asset_class === "intl_stocks" || asset.asset_class === "us_reits") && !asset.listed_on_b3;
  if (us) return { symbol, market: "us", usClass: asset.asset_class === "us_reits" ? "us_reits" : "intl_stocks" };
  if (asset.asset_class === "br_stocks" || asset.asset_class === "br_reits" || asset.listed_on_b3) return { symbol, market: "b3" };
  return null;
}

/** As respostas do ativo da carteira pelo símbolo (a origem de cada uma e o lote do assistente). */
export function usePortfolioAnswers(asset: Pick<Asset, "symbol" | "asset_class" | "listed_on_b3">, enabled: boolean) {
  const target = answersTargetOf(asset);
  const query = useAssetAnswers(target ?? NO_TARGET, enabled && target !== null);
  const data = query.data?.in_portfolio ? query.data : undefined;
  return { target: target ?? NO_TARGET, data };
}

/** A etiqueta "via MCP · Claude" de cada pergunta que o assistente respondeu (pela resposta salva). */
export function mcpOrigins(data: AssetAnswers | undefined): Record<string, { answer: boolean; label: string }> {
  const origins: Record<string, { answer: boolean; label: string }> = {};
  for (const question of data?.questions ?? []) {
    const mine = question.mine;
    if (mine?.origin === "mcp") origins[question.question_id] = { answer: mine.answer, label: originLabel("mcp", mine.client_name) };
  }
  return origins;
}
