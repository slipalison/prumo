import { useCash, useCashMovements } from "../../api/cashQueries";
import type { Cash, CashMovement } from "../../api/cashTypes";
import { useId, useRef, useState } from "react";
import { IconChevronDown } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { cx } from "../../lib/cx";
import { plural } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { isoDay } from "../../lib/dates";
import { orderKey, orderParams } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useServerSort, useSort, withCount } from "../../lib/useSort";
import { CASH_SORT, movementsSubtitle } from "./cashOrder";

type CashSuggestionProps = {
  /** O valor do aporte digitado. */
  amount: number;
  /** Quanto do caixa já está incluído no valor (`0` = nada). */
  included: number;
  /** O novo valor do aporte e quanto dele é caixa. */
  onChange: (amount: number, included: number) => void;
};

const cents = (value: number) => Math.round(value * 100) / 100;

/**
 * "+ R$ 812 em caixa — incluir?". O caixa é o que os proventos e as vendas
 * deixaram e ainda não foi aportado. Só soma ao valor de entrada, se a pessoa
 * aceitar: o motor do aporte não muda. O detalhe diz de onde o saldo veio.
 */
export function CashSuggestion({ amount, included, onChange }: Readonly<CashSuggestionProps>) {
  const cash = useCash();
  const money = useMoney();
  const detailId = useId();
  // "De onde vem esse caixa" é recolher de uso raro (docs/design.md): fechado, mas na mesma linha do caixa.
  const [detailOpen, setDetailOpen] = useState(false);
  const balance = cash.data?.balance ?? 0;
  // Registrado o aporte, o campo zera e o caixa já baixou: a sugestão volta a oferecer.
  const active = included > 0 && amount >= included;
  if (!cash.data || (balance <= 0 && !active)) return null;

  return (
    <fieldset className="cash-suggestion" aria-label="Caixa disponível para aportar">
      <p className="cash-suggestion__line">
        {active ? (
          <>
            <span>{money.brl(included)} do caixa incluídos no aporte.</span>
            <button type="button" className="link-btn" onClick={() => onChange(cents(Math.max(0, amount - included)), 0)}>
              Tirar
            </button>
          </>
        ) : (
          <>
            <span>+ {money.brl(balance)} em caixa</span>
            <button type="button" className="link-btn" onClick={() => onChange(cents(amount + balance), balance)}>
              Incluir
            </button>
          </>
        )}
        <InfoTip label="Como o caixa entra no aporte">
          O caixa é o que os proventos e as vendas deixaram e ainda não foi aportado. Conta desde {isoDay(cash.data.since, true)}.
          Aportou dinheiro de fora? Digite o valor total: só o que você incluir daqui sai do caixa.
        </InfoTip>
        <button
          type="button"
          className="link-btn cash-suggestion__origin"
          aria-label="De onde vem esse caixa"
          aria-expanded={detailOpen}
          aria-controls={detailId}
          onClick={() => setDetailOpen((open) => !open)}
        >
          De onde vem
          <IconChevronDown width={14} height={14} className={detailOpen ? "is-open" : undefined} />
        </button>
      </p>
      <div id={detailId} className="cash-detail" hidden={!detailOpen}>
        <CashDetail cash={cash.data} open={detailOpen} />
      </div>
    </fieldset>
  );
}

const KIND_LABEL: Record<CashMovement["kind"], string> = {
  income: "Provento",
  sale: "Venda",
  contribution: "Aporte",
};

/**
 * Os movimentos com a chave do React: o conteúdo do movimento e, se dois saírem
 * iguais (mesmo dia, tipo, ativo e valor), a ordem entre os iguais.
 */
function keyedMovements(movements: CashMovement[]): { key: string; movement: CashMovement }[] {
  const seen = new Map<string, number>();
  return movements.map((movement) => {
    const signature = `${movement.date}-${movement.kind}-${movement.label}-${movement.amount}`;
    const repeat = seen.get(signature) ?? 0;
    seen.set(signature, repeat + 1);
    return { key: repeat === 0 ? signature : `${signature}#${repeat}`, movement };
  });
}

/** De onde o saldo veio: proventos, vendas e o que os aportes já usaram; embaixo, os movimentos. */
function CashDetail({ cash, open }: Readonly<{ cash: Cash; open: boolean }>) {
  const money = useMoney();
  return (
    <>
      <dl className="cash-detail__sources">
        <div>
          <dt>
            Proventos recebidos ({cash.income.count} {plural(cash.income.count, ["pagamento", "pagamentos"])})
          </dt>
          <dd>{money.brl(cash.income.amount)}</dd>
        </div>
        <div>
          <dt>
            Vendas, líquido de taxas ({cash.sales.count} {plural(cash.sales.count, ["venda", "vendas"])})
          </dt>
          <dd>{money.brl(cash.sales.amount)}</dd>
        </div>
        <div>
          <dt>Já usado em aportes</dt>
          <dd>− {money.brl(cash.used)}</dd>
        </div>
        {cash.adjustment > 0 && (
          <div>
            <dt>Aporte que passou do caixa depois de um provento ser apagado</dt>
            <dd>+ {money.brl(cash.adjustment)}</dd>
          </div>
        )}
      </dl>
      {cash.recent.length > 0 && <CashMovements base={cash.recent} open={open} />}
    </>
  );
}

/**
 * Os movimentos recentes, na ordem escolhida. O servidor ordena antes de cortar
 * nos 30 (`GET /cash?sort=…&direction=…`), pedido só com o detalhe aberto; o
 * saldo e as fontes continuam na consulta sem parâmetros. Trocar de ordem deixa
 * a lista de agora na tela, um tom abaixo, até a nova chegar. Na ordem padrão,
 * a lista do saldo (a mesma) aparece enquanto a pedida não chega.
 */
function CashMovements({ base, open }: Readonly<{ base: CashMovement[]; open: boolean }>) {
  const money = useMoney();
  const requested = useSort(CASH_SORT, { count: 0, server: true });
  const order = orderParams(CASH_SORT, requested.state) ?? { sort: "date", direction: "desc" as const };
  const query = useCashMovements(order, open);
  useServerSort(requested, query);
  const [lastData, setLastData] = useState(query.data);
  if (query.data && query.data !== lastData) setLastData(query.data);
  const arrived = query.data ?? (requested.pending ? lastData : undefined);
  // A ordem padrão é a do saldo: a lista dele serve até a pedida chegar.
  const movements = arrived?.recent ?? (requested.displayed === null ? base : undefined);
  const sort = withCount(requested, base.length);
  const refreshing = requested.pending;
  const list = useRef<HTMLUListElement>(null);
  const keyed = keyedMovements(movements ?? []);
  useReorderGlide(list, sort.enabled ? CASH_SORT.id : "", `${orderKey(sort.displayed)}#${keyed.map((one) => one.key).join(",")}`);

  if (!movements) {
    if (query.isError) {
      return (
        <p className="field__hint cash-detail__caption">
          Não consegui carregar os movimentos agora.{" "}
          <button type="button" className="link-btn" onClick={() => void query.refetch()}>
            Tentar de novo
          </button>
        </p>
      );
    }
    return <Skeleton height={64} radius={10} />;
  }
  return (
    <>
      <div className="cash-detail__tools">
        <p className="cash-detail__caption">{movementsSubtitle(movements.length, sort.displayed)}</p>
        <SortBar sort={sort} className="cash-detail__sort" />
      </div>
      <ul ref={list} className={cx("cash-detail__recent", refreshing && "is-refreshing")} aria-busy={refreshing || undefined}>
        {keyed.map(({ key, movement }) => (
          <li key={key} data-key={key}>
            <span>
              {isoDay(movement.date)} · {KIND_LABEL[movement.kind]} · {movement.label}
            </span>
            <strong>
              {movement.kind === "contribution" ? "− " : "+ "}
              {money.brl(movement.amount)}
            </strong>
          </li>
        ))}
      </ul>
    </>
  );
}
