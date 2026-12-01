import type { TypicalAsset } from "../../api/typicalMonthsTypes";
import { cx } from "../../lib/cx";
import { MONTH_SHORT } from "../../lib/dates";
import { staggerIndex } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { monthDetail, ratioText, typicalLevel } from "../../lib/typicalMonths";
import "./typicalMonths.css";

/**
 * Os 12 meses de um ativo: em cada um, em quantos anos pagou ("4/5"), o valor típico
 * por cota (bruto) e o dia da data com. A cor (dourado, o mesmo do mapa de calor)
 * só reforça o número escrito; o ponto no canto marca o mês em que também pagou nos
 * últimos 12 meses. Recebe o histórico por props: serve à folha do ativo da carteira
 * e à página de qualquer ativo.
 */
export function TypicalMonthsStrip({ asset }: Readonly<{ asset: Pick<TypicalAsset, "symbol" | "months"> }>) {
  const money = useMoney();
  return (
    <ol className="typical-strip" aria-label={`Meses em que ${asset.symbol} costuma pagar`}>
      {asset.months.map((month) => {
        const detail = monthDetail(month, money);
        return (
          <li
            key={month.month}
            className={cx("typical-strip__cell", "chart-fade", `typical-${typicalLevel(month)}`, month.paid_last_12m && "is-recent")}
            style={staggerIndex(month.month - 1)}
            title={detail}
          >
            <span className="typical-strip__month" aria-hidden="true">
              {MONTH_SHORT[month.month - 1]}
            </span>
            <span className="typical-strip__ratio" aria-hidden="true">
              {ratioText(month)}
            </span>
            {month.typical !== null && (
              <span className="typical-strip__detail" aria-hidden="true">
                {money.brl(month.typical)}
              </span>
            )}
            {month.typical_day !== null && (
              <span className="typical-strip__detail" aria-hidden="true">
                dia {month.typical_day}
              </span>
            )}
            <span className="sr-only">{detail}</span>
          </li>
        );
      })}
    </ol>
  );
}
