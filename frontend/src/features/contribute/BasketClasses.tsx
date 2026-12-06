import { useBasketPages } from "../../api/basket";
import type { StrategyClassShare } from "../../api/strategyTypes";
import { joinNames } from "../../lib/format";
import { ClassShareChips, type ShareClass } from "../strategy/ClassShareChips";
import { BASKET_ANCHOR, basketTodayLine } from "../strategy/basketStory";
import { pathClassName } from "../strategy/strategyStory";

/*
 * As classes da cesta no Aportar (telas-f2-h § 2.1): os chips do Direcionado,
 * só com as classes que têm régua; as outras ficam escritas com o motivo. E a
 * linha "A cesta de hoje", com o caminho para a visão 7 de Estratégias.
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
  const today =
    pages.length === chosen.length && pages.length > 0
      ? basketTodayLine(
          pages.map((p) => {
            const members = p.rows.filter((r) => r.selected);
            return { asset_class: p.asset_class, members: members.length, outside: members.filter((r) => !r.in_portfolio).length };
          }),
        )
      : null;
  return (
    <div className="basket-classes">
      <ClassShareChips legend="Para quais classes?" classes={classes} shares={shares} context="aportar" problemId={problemId} onChange={onChange} />
      {unmeasured.length > 0 && (
        <p className="path-picker__reason">{joinNames(unmeasured.map((c) => pathClassName(c.asset_class)))}: sem régua (nenhuma pergunta com regra automática).</p>
      )}
      {today && (
        <p className="basket-classes__today">
          {today}{" "}
          <a className="link-btn" href={basketHref(objectiveId)}>
            Ver a cesta
          </a>
        </p>
      )}
    </div>
  );
}
