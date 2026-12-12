import type { ContributionDay, ContributionItem } from "../../api/contributionsTypes";
import type { Asset, Contribution } from "../../api/types";
import { AssetIcon } from "../../components/AssetIcon";
import { cx } from "../../lib/cx";
import { plural } from "../../lib/format";
import { signedMoney, type Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { contributionStrategyLine } from "../strategy/strategyStory";
import { dayLabel } from "./contributionsDates";
import { itemDetail, itemKindLabel, itemValue, originText, type ItemContext } from "./contributionsText";

/** O endereço da folha do ativo (Carteira › Posições), onde o lançamento se edita. */
function sheetHref(item: ContributionItem, asset: Asset | null): string | null {
  const key = asset?.symbol ?? asset?.id ?? item.symbol ?? item.asset_id;
  return key ? `#/carteira?ativo=${encodeURIComponent(key)}` : null;
}

/** `alone`: o único item do aporte; o valor dele é o da primeira linha, e não se repete. */
function ItemLine({ item, context, alone }: Readonly<{ item: ContributionItem; context: ItemContext; alone: boolean }>) {
  const money = useMoney();
  const asset = context.assetOf(item);
  const href = sheetHref(item, asset);
  const name = item.symbol ?? item.display_name;
  const withdrawal = item.kind === "sell" || item.kind === "redemption" || item.kind === "amortization";
  return (
    <li className={cx("contrib-item", withdrawal && "is-withdrawal")}>
      <AssetIcon size="sm" symbol={item.symbol} name={item.display_name} assetClass={item.asset_class} />
      <span className="contrib-item__name">
        {href ? (
          <a href={href} className="contrib-item__link" aria-label={`${name}: abrir a folha do ativo`}>
            {name}
          </a>
        ) : (
          <strong>{name}</strong>
        )}
        {item.symbol && item.display_name && <span className="contrib-item__long">{item.display_name}</span>}
      </span>
      <span className="contrib-item__kind">{itemKindLabel(item, context)}</span>
      <span className="contrib-item__detail">{itemDetail(item, money)}</span>
      <span className="contrib-item__value">{alone ? null : itemValue(item, money)}</span>
    </li>
  );
}

const DAY_KIND_TITLE: Record<ContributionDay["kind"], string | null> = { contribution: null, withdrawal: "Retirada", opening: "Saldo inicial", transfer: null };

/** O valor da primeira linha do bloco: as compras, a retirada com "−", nada no saldo inicial e na transferência. */
function dayValue(day: ContributionDay, money: Money): string | null {
  if (day.kind === "contribution") return money.brl(day.bought ?? 0);
  if (day.kind === "withdrawal") return signedMoney(money, -(day.withdrawn ?? 0));
  return null;
}

/** A carteira do bloco em "Todas" (a transferência fundida não tem uma: o item diz as duas). */
/** Em "Todas", de que carteira é o bloco; a transferência vem num bloco só, entre as duas. */
function portfolioOf(day: ContributionDay, context: ItemContext): string | null {
  if (!context.portfolioName) return null;
  return day.portfolio_id === null ? "Entre carteiras" : context.portfolioName(day.portfolio_id);
}

/** O nome do bloco para o leitor de tela: "04/12/2026, B3, R$ 1.850,40, 2 compras". */
function dayName(day: ContributionDay, context: ItemContext, money: Money): string {
  const buys = day.items.filter((i) => i.kind === "buy").length;
  const parts = [dayLabel(day.date), portfolioOf(day, context), DAY_KIND_TITLE[day.kind], originText(day.origins, day.items.some((i) => i.matched_b3))];
  const value = dayValue(day, money);
  if (value) parts.push(value);
  if (buys > 0) parts.push(`${buys} ${plural(buys, ["compra", "compras"])}`);
  if (day.sold_same_day) parts.push("com venda no dia");
  return parts.filter(Boolean).join(", ");
}

/** A linha do Aportar: o caminho e o objetivo registrados, e o que veio do caixa. */
function registrationLine(registration: ContributionDay["registrations"][number], context: ItemContext, money: Money): string {
  const strategy = { strategy: registration.strategy } satisfies Pick<Contribution, "strategy">;
  const path = contributionStrategyLine(strategy, context.objectiveOf(registration.strategy?.objective_id), money);
  const cash = registration.cash_used > 0 ? ` · ${money.brl(registration.cash_used)} do caixa` : "";
  return `Pelo Aportar: ${path.charAt(0).toLowerCase()}${path.slice(1)}${cash}`;
}

/**
 * Um aporte da lista (dia × carteira): a data com o dia da semana, a carteira
 * (em "Todas"), as origens e a marca "com venda no dia" na primeira linha, e o
 * valor à direita; embaixo, a troca do dia (vendas e líquido), a linha do
 * Aportar e os itens, um por linha. Sem caixa dentro de caixa: o bloco é
 * separado do próximo por uma linha fina.
 */
export function DayBlock({ day, context }: Readonly<{ day: ContributionDay; context: ItemContext }>) {
  const money = useMoney();
  const where = portfolioOf(day, context);
  const matched = day.items.some((i) => i.matched_b3);
  const value = dayValue(day, money);
  const title = DAY_KIND_TITLE[day.kind];
  return (
    <li className={cx("contrib-day", `contrib-day--${day.kind}`)} data-key={day.key} aria-label={dayName(day, context, money)}>
      <div className="contrib-day__head">
        <span className="contrib-day__date">{dayLabel(day.date)}</span>
        <span className="contrib-day__meta">
          {[where, title, originText(day.origins, matched)].filter(Boolean).join(" · ")}
          {day.sold_same_day && <span className="contrib-day__tag">com venda no dia</span>}
        </span>
        {value && <span className="contrib-day__value">{value}</span>}
      </div>
      {day.sold_same_day && (
        <p className="contrib-day__trade">
          Vendas {signedMoney(money, -(day.withdrawn ?? 0))} · Líquido {money.brl(day.net ?? 0)}
        </p>
      )}
      {day.registrations.map((r) => (
        <p key={r.id} className="contrib-day__plan">
          {registrationLine(r, context, money)}
        </p>
      ))}
      <ul className="contrib-day__items">
        {day.items.map((item) => (
          <ItemLine key={item.transaction_id} item={item} context={context} alone={day.items.length === 1 && value !== null} />
        ))}
      </ul>
    </li>
  );
}
