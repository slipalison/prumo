import { motion } from "motion/react";
import { useRef, useState, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import { useDeleteIncome } from "../../api/incomeQueries";
import type { IncomeEvent } from "../../api/incomeTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { IconTrash } from "../../components/icons";
import { useToast } from "../../components/toastContext";
import { cx } from "../../lib/cx";
import { KIND_LABEL, STATUS_LABEL } from "../../lib/income";
import { listItem, staggerIndex } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { isoDay } from "../../lib/dates";
import { orderKey } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import type { SortControl } from "../../lib/useSort";
import { useIsAllScope, usePortfolioName, useShowsPortfolioOfItems } from "../../app/portfolioScope";

const payer = (event: IncomeEvent) => event.symbol ?? event.display_name;

/**
 * O tipo do provento na linha. Amortização devolve capital: fica no livro, fora
 * de toda soma de renda recebida, e a linha diz isso.
 */
const kindLabel = (event: IncomeEvent) =>
  event.kind === "amortization" ? `${KIND_LABEL.amortization} (devolução de capital)` : KIND_LABEL[event.kind];

/** Em "Todas" com várias carteiras, a carteira do provento depois do tipo. */
function usePortfolioSuffix(): (event: IncomeEvent) => string {
  const shows = useShowsPortfolioOfItems();
  const nameOf = usePortfolioName();
  return (event) => {
    const name = shows ? nameOf(event.portfolio_id) : null;
    return name ? ` · ${name}` : "";
  };
}

/**
 * A lista que o servidor ordena desliza para a ordem nova quando ela chega
 * (as linhas levam `data-key`), e fica um tom abaixo, com `aria-busy`,
 * enquanto a nova não chega.
 */
function useListGlide<E extends HTMLElement>(sort: SortControl<IncomeEvent> | undefined, events: readonly IncomeEvent[]) {
  const list = useRef<E>(null);
  const keys = events.map((event) => event.id).join(",");
  useReorderGlide(list, sort?.enabled ? sort.spec.id : "", `${orderKey(sort?.displayed ?? null)}#${keys}`);
  return list;
}

/** O selo do provento que o Prumo calculou do anúncio da B3. */
function AutoTag({ event }: Readonly<{ event: IncomeEvent }>) {
  if (event.source !== "b3_announcement") return null;
  return <span className="income-tag income-tag--auto">automático (B3)</span>;
}

/**
 * Os próximos pagamentos, na ordem em que o servidor os mandou (o padrão é do
 * mais perto para o mais longe). Com `filteredBy` (o filtro de "Quem pagou"),
 * a lista já vem só dele e o vazio diz de quem é. `tag` põe um selo de outra
 * área ao lado do provento (o "fora do padrão" da Agenda). `busy`: a lista
 * nova (outra ordem, outro pagador) está a caminho.
 */
export function UpcomingList({
  events,
  filteredBy,
  tag,
  sort,
  busy = false,
}: Readonly<{
  events: IncomeEvent[];
  filteredBy?: string;
  tag?: (event: IncomeEvent) => ReactNode;
  sort?: SortControl<IncomeEvent>;
  busy?: boolean;
}>) {
  const money = useMoney();
  const suffix = usePortfolioSuffix();
  const list = useListGlide<HTMLOListElement>(sort, events);
  if (events.length === 0) {
    return (
      <p className="field__hint">
        {filteredBy
          ? `Nenhum pagamento a receber de ${filteredBy} lançado.`
          : "Nenhum pagamento a receber lançado. Lance os proventos anunciados para vê-los aqui."}
      </p>
    );
  }
  return (
    <ol ref={list} className={cx("income-list", busy && "is-refreshing")} aria-busy={busy || undefined}>
      {events.map((event, index) => (
        <motion.li key={event.id} data-key={event.id} className="income-row" {...listItem(index)}>
          <span className="income-row__date">{isoDay(event.pay_date)}</span>
          <AssetIcon symbol={event.symbol} name={event.display_name} size="sm" />
          <span className="income-row__who">
            <strong>{payer(event)}</strong>
            <span className="muted">
              {" "}
              · {kindLabel(event)}
              {suffix(event)}
            </span>
            <AutoTag event={event} />
            {tag?.(event)}
          </span>
          <strong className="income-row__value">{money.brl(event.net)}</strong>
        </motion.li>
      ))}
    </ol>
  );
}

/**
 * Os proventos lançados, na ordem em que o servidor os mandou (o padrão é do
 * mais novo para o mais velho); o lançado à mão se apaga, e a confirmação não
 * move a linha.
 */
export function EventList({
  events,
  filteredBy,
  sort,
  busy = false,
}: Readonly<{ events: IncomeEvent[]; filteredBy?: string; sort?: SortControl<IncomeEvent>; busy?: boolean }>) {
  // Em "Todas" a lista é só de leitura: apagar vale numa carteira.
  const readOnly = useIsAllScope();
  const suffix = usePortfolioSuffix();
  const [confirming, setConfirming] = useState<string | null>(null);
  const remove = useDeleteIncome();
  const money = useMoney();
  const toast = useToast();
  const list = useListGlide<HTMLUListElement>(sort, events);

  if (events.length === 0) {
    if (filteredBy) return <p className="field__hint">{`Nenhum provento lançado de ${filteredBy}.`}</p>;
    // Em "Todas" não há o botão de lançar (lançar vale numa carteira): só o fato.
    if (readOnly) return <p className="field__hint">Nenhum provento lançado ainda.</p>;
    return (
      <p className="field__hint">
        Nenhum provento lançado ainda. Lance um pelo botão “Lançar provento”, no alto, ou traga os da B3 em{" "}
        <a className="link-btn" href="#/carteira/importar-b3">
          Carteira › Importar da B3
        </a>
        .
      </p>
    );
  }

  const confirmRemove = (event: IncomeEvent) =>
    remove.mutate(event.id, {
      onSuccess: () => {
        setConfirming(null);
        toast({ tone: "success", message: `Provento de ${payer(event)} apagado.` });
      },
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });

  return (
    <ul ref={list} className={cx("income-list", busy && "is-refreshing")} aria-busy={busy || undefined}>
      {events.map((event, index) => {
        const asking = confirming === event.id;
        return (
          // Entra em cascata (CSS, `.m-enter`): do nono em diante, juntos.
          <li key={event.id} data-key={event.id} className="income-row income-row--event m-enter" style={staggerIndex(index)}>
            <span className="income-row__date">{isoDay(event.pay_date, true)}</span>
            <AssetIcon symbol={event.symbol} name={event.display_name} size="sm" />
            <span className="income-row__who">
              <strong>{payer(event)}</strong>
              <span className="muted">
                {" "}
                · {kindLabel(event)}
                {suffix(event)}
                {event.withholding > 0 && ` · IR ${money.brl(event.withholding)}`}
              </span>
              <AutoTag event={event} />
            </span>
            <span className={cx("income-tag", event.status === "upcoming" && "income-tag--upcoming")}>
              {STATUS_LABEL[event.status]}
            </span>
            <strong className="income-row__value">{money.brl(event.net)}</strong>
            {readOnly && <span aria-hidden="true" />}
            {!readOnly && asking && (
              <fieldset
                className="income-row__confirm"
                aria-label={
                  event.source === "b3_announcement"
                    ? `Apagar o provento automático de ${payer(event)}? Ele não volta na próxima busca.`
                    : `Apagar provento de ${payer(event)}?`
                }
              >
                <button type="button" className="link-btn" onClick={() => confirmRemove(event)}>
                  Apagar
                </button>
                <button type="button" className="link-btn" onClick={() => setConfirming(null)}>
                  Manter
                </button>
              </fieldset>
            )}
            {!readOnly && !asking && (
              <button
                type="button"
                className="icon-btn icon-btn--sm icon-btn--danger"
                aria-label={`Apagar provento de ${payer(event)} de ${isoDay(event.pay_date, true)}`}
                onClick={() => setConfirming(event.id)}
              >
                <IconTrash />
              </button>
            )}
          </li>
        );
      })}
    </ul>
  );
}
