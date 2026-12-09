import { useBasketPages } from "../../api/basket";
import type { StrategyClassShare } from "../../api/strategyTypes";
import { joinNames } from "../../lib/format";
import { ClassShareChips, type ShareClass } from "../strategy/ClassShareChips";
import { BASKET_ANCHOR } from "../strategy/basketStory";
import { pathClassName } from "../strategy/strategyStory";
import { basketTodayClasses, basketTodayLine, basketTodayTotal } from "./aportarStory";

/*
 * As classes da cesta no Aportar (telas-f2-h § 2.1): os chips do Direcionado,
 * só com as classes que têm régua; as outras ficam escritas com o motivo. E "A
 * cesta de hoje": a soma numa frase, com o caminho para a cesta, e uma linha
 * por classe embaixo (frente C, 2026-12-09), em vez de uma frase corrida que
 * quebrava em quatro linhas na coluna estreita.
 */

type BasketClassesProps = {
  classes: readonly ShareClass[];
  unmeasured: readonly ShareClass[];
  shares: StrategyClassShare[];
  objectiveId: string | null;
  problemId: string;
  onChange: (shares: StrategyClassShare[]) => void;
};

/** O endereço da visão 7 com o objetivo do aporte (a visão vem para a tela). */
function basketHref(objectiveId: string | null): string {
  const query = new URLSearchParams({ secao: BASKET_ANCHOR });
  if (objectiveId) query.set("objetivo", objectiveId);
  return `#/planejar/estrategias?${query.toString()}`;
}

export function BasketClasses({ classes, unmeasured, shares, objectiveId, problemId, onChange }: Readonly<BasketClassesProps>) {
  const chosen = shares.map((s) => s.asset_class);
  const queries = useBasketPages(chosen, objectiveId);
  const pages = queries.flatMap((q) => (q.data ? [q.data] : []));
  const today = pages.length === chosen.length && pages.length > 0 ? basketTodayClasses(pages) : null;
  return (
    <div className="basket-classes">
      <ClassShareChips legend="Para quais classes?" classes={classes} shares={shares} context="aportar" problemId={problemId} onChange={onChange} />
      {unmeasured.length > 0 && (
        <p className="path-picker__reason">{joinNames(unmeasured.map((c) => pathClassName(c.asset_class)))}: sem régua (nenhuma pergunta com regra automática).</p>
      )}
      {today && (
        <div className="basket-today">
          <p className="basket-today__lead">
            A cesta de hoje: {basketTodayTotal(today)} ·{" "}
            <a className="link-btn" href={basketHref(objectiveId)}>
              Ver a cesta
            </a>
          </p>
          <ul className="basket-today__list" aria-label="A cesta de hoje, por classe">
            {today.map((item) => (
              <li key={item.asset_class}>{basketTodayLine(item)}</li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
