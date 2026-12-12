import { useId, useRef, useState } from "react";
import { errorMessage } from "../../api/client";
import { useYieldOnCost } from "../../api/incomeQueries";
import { useDeleteTransaction, useTransactions } from "../../api/ledger";
import type { Transaction } from "../../api/ledgerTypes";
import type { Asset } from "../../api/types";
import { IconArrowRight, IconEdit, IconPlus, IconTrash } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { useToast } from "../../components/toastContext";
import { nounOf, unitOf, type UnitKind } from "../../lib/assetClasses";
import { formatBRL, formatSignedPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { yieldText } from "../../lib/yieldOnCost";
import { signedMoney } from "../../lib/money";
import { orderKey, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort, useStableOrder } from "../../lib/useSort";
import { formatTradeDate, isTransfer, KIND_ORDER, kindLabel, quantityDelta } from "./kinds";
import { useOtherPortfolios } from "../../app/portfolioScope";
import { TransferForm } from "../portfolios/TransferForm";
import { TransactionForm } from "./TransactionForm";
import "./ledger.css";
import { contributionsLink } from "../contributions/contributionsAddress";

/** Valor na moeda do lançamento; com os valores ocultos, a máscara. */
function inCurrency(money: Money, value: number, currency: string): string {
  if (currency === "BRL" || money.hidden) return money.brl(value);
  return `${currency} ${value.toLocaleString("pt-BR", { maximumFractionDigits: 8 })}`;
}

/** Renda fixa por valor, o número que a linha escreve: o aplicado (saldo inicial, compra, resgate) ou o que entrou e saiu, com sinal. */
function valueAmount(t: Transaction): { amount: number; signed: boolean } {
  if (t.kind === "opening" || t.kind === "buy" || t.kind === "redemption") return { amount: t.quantity, signed: false };
  return { amount: quantityDelta(t), signed: true };
}

/** Renda fixa por valor: o valor de `valueAmount`, com sinal quando é o que entrou e saiu. */
function valueDetail(t: Transaction, money: Money): string {
  const { amount, signed } = valueAmount(t);
  const text = signed ? signedMoney(money, amount) : money.brl(amount);
  return t.kind === "opening" && t.unit_price === null ? `${text} · custo desconhecido` : text;
}

/** A quantidade com o nome da unidade: "10 cotas", "0,5 BTC". */
function unitsText(t: Transaction, asset: Asset, unit: UnitKind, money: Money): string {
  const fractional = unit === "fraction";
  const noun =
    fractional && !asset.treasury
      ? (asset.symbol ?? "")
      : plural(Math.abs(t.quantity), nounOf(asset.asset_class, asset.listed_on_b3, asset.treasury));
  return `${money.quantity(Math.abs(t.quantity), fractional)} ${noun}`.trim();
}

/** Ajuste, desdobramento e grupamento: a quantidade com o sentido; com o olho fechado, sem ele. */
function shiftText(units: string, delta: number, hidden: boolean): string {
  if (hidden) return units;
  const sign = delta > 0 ? "+" : "−";
  return `${sign}${units}`;
}

/**
 * O que a linha mostra depois do tipo: quantidade, preço, taxa. Quantidade e
 * dinheiro passam pelos formatadores da tela (`useMoney`): com o olho fechado,
 * a linha diz só o tipo e a data. O câmbio é cotação pública, não patrimônio.
 */
function detail(t: Transaction, asset: Asset, unit: UnitKind, money: Money): string {
  if (unit === "value") return valueDetail(t, money);
  const delta = quantityDelta(t);
  const units = unitsText(t, asset, unit, money);
  const parts: string[] = [];
  if (t.kind === "adjustment" || t.kind === "split" || t.kind === "reverse_split") {
    parts.push(shiftText(units, delta, money.hidden));
  } else if (t.unit_price === null) {
    parts.push(t.kind === "opening" ? `${units} · custo desconhecido` : units);
  } else {
    parts.push(`${units} × ${inCurrency(money, t.unit_price, t.currency)}`);
    if (t.fx_rate !== null) parts.push(`câmbio ${formatBRL(t.fx_rate)}`);
  }
  if (t.fees > 0) parts.push(`taxas ${inCurrency(money, t.fees, t.currency)}`);
  return parts.join(" · ");
}

const SOURCE_TAG: Partial<Record<Transaction["source"], string>> = {
  plan: "do aporte",
  b3_import: "da B3",
  migration: "de antes do livro",
};

/**
 * A ordem dos lançamentos (docs/design.md, "Ordenar tabelas e listas"): por
 * padrão, do mais recente para o mais antigo, como o livro chega. O livro do
 * ativo vem inteiro (o teto de 5.000 é por ativo), então ordena aqui. Só o que
 * a linha escreve: em renda fixa por valor, o valor no lugar da quantidade e
 * nenhum preço.
 */
function ledgerSortSpec(valueBased: boolean): SortSpec<Transaction> {
  return {
    id: "ativo.lancamentos",
    defaultIs: { by: "trade_date", dir: "desc" },
    fields: [
      { key: "trade_date", label: "Data", kind: "date", when: "past", value: (t) => t.trade_date },
      { key: "kind", label: "Tipo", kind: "ordinal", rank: KIND_ORDER, value: (t) => t.kind },
      // O tamanho do número que a linha escreve (a mesma conta da célula): na renda fixa por valor, a amortização escreve zero.
      { key: "quantity", label: valueBased ? "Valor" : "Quantidade", kind: "number", value: (t) => Math.abs(valueBased ? valueAmount(t).amount : t.quantity) },
      ...(valueBased
        ? []
        : [{ key: "unit_price", label: "Preço", kind: "number" as const, value: (t: Transaction) => t.unit_price, currency: (t: Transaction) => t.currency }]),
    ],
  };
}

type TransactionsSectionProps = { asset: Asset };

/** A parte "Lançamentos" da folha do ativo: a posição e o livro dela. */
export function TransactionsSection({ asset }: Readonly<TransactionsSectionProps>) {
  const headingId = useId();
  const list = useTransactions(asset.id);
  const yields = useYieldOnCost();
  // Só quem rendeu provento tem yield para mostrar; o resto ficaria em "0,0%".
  const assetYield = yields.data?.assets.find((y) => y.asset_id === asset.id);
  const showYield = assetYield !== undefined && assetYield.income_12m > 0;
  // `"new"`: o formulário de lançamento novo; `"transfer"`: transferir para
  // outra carteira; um id: a edição daquele.
  const [editing, setEditing] = useState<string | null>(null);
  // Transferir só com outra carteira ativa para receber, e algo para mandar.
  const canTransfer = useOtherPortfolios().length > 0 && asset.quantity > 0;
  const [focusPrice, setFocusPrice] = useState(false);
  const [confirming, setConfirming] = useState<string | null>(null);
  const remove = useDeleteTransaction();
  const toast = useToast();
  const money = useMoney();
  const unit = unitOf(asset.asset_class, asset.listed_on_b3, asset.treasury);
  const valueBased = unit === "value";
  const spec = ledgerSortSpec(valueBased);
  const transactions = list.data ?? [];
  const sort = useSort(spec, { count: transactions.length });
  // Editar um lançamento (a data, a quantidade) não o move: a ordem só muda quando a pessoa escolhe ou o livro ganha ou perde uma linha.
  const ordered = useStableOrder(transactions, (t) => t.id, spec, sort.state);
  const listRef = useRef<HTMLOListElement>(null);
  useReorderGlide(listRef, sort.enabled ? spec.id : "", `${orderKey(sort.state)}#${ordered.map((t) => t.id).join(",")}`);

  const unknownOpening = list.data?.find((t) => t.kind === "opening" && t.unit_price === null);
  const costMissing = asset.cost_basis === null && asset.quantity > 0;

  const close = () => {
    setEditing(null);
    setFocusPrice(false);
  };

  const confirmRemove = (id: string) => {
    remove.mutate(id, {
      onSuccess: () => {
        setConfirming(null);
        const leg = list.data?.find((t) => t.id === id);
        toast({ tone: "info", message: leg && isTransfer(leg.kind) ? "Transferência apagada nas duas carteiras." : "Lançamento apagado." });
      },
    });
  };

  return (
    <section className="ledger" aria-labelledby={headingId}>
      <div className="ledger__head">
        <h3 id={headingId} className="section-title">
          Lançamentos
        </h3>
        <InfoTip label="Sobre os lançamentos" align="start">
          Toda compra, venda ou evento entra aqui, com data: é daqui que saem a quantidade e o preço médio.
        </InfoTip>
        {editing !== "new" && (
          <button
            type="button"
            className="link-btn"
            onClick={() => {
              setEditing("new");
              setFocusPrice(false);
            }}
          >
            <IconPlus width={16} height={16} /> Adicionar
          </button>
        )}
        {canTransfer && editing !== "transfer" && (
          <button type="button" className="link-btn" onClick={() => setEditing("transfer")}>
            <IconArrowRight width={16} height={16} /> Transferir para outra carteira
          </button>
        )}
        {/* As compras deste ativo como aportes, desde o começo (Carteira › Aportes com o filtro do ativo). */}
        {asset.symbol && (
          <a className="link-btn" href={contributionsLink.asset(asset.symbol)}>
            Ver nos aportes
          </a>
        )}
      </div>

      <dl className="ledger__summary">
        {!valueBased && (
          <div>
            <dt>Preço médio</dt>
            <dd>{asset.average_price === null ? "—" : money.brl(asset.average_price)}</dd>
          </div>
        )}
        <div>
          <dt>{valueBased ? "Aplicado" : "Custo"}</dt>
          <dd>{asset.cost_basis === null ? "—" : money.brl(asset.cost_basis)}</dd>
        </div>
        <div>
          <dt>{valueBased ? "Rendimento" : "Resultado"}</dt>
          <dd>
            {asset.unrealized_gain === null ? "—" : signedMoney(money, asset.unrealized_gain)}
            {asset.return_percent !== null && <span className="muted"> ({formatSignedPercent(asset.return_percent)})</span>}
          </dd>
        </div>
        <div>
          <dt>Lucro realizado</dt>
          <dd>{asset.realized_gain === null ? "—" : signedMoney(money, asset.realized_gain)}</dd>
        </div>
        {showYield && (
          <div>
            <dt>Yield on cost (12 meses)</dt>
            <dd>{yieldText(assetYield)}</dd>
          </div>
        )}
      </dl>

      {costMissing && (
        <div className="inline-notice ledger__missing">
          <span>
            {valueBased
              ? "Parte do saldo não tem custo. Informe quanto você aplicou para ver o rendimento."
              : "Parte da posição não tem custo. Informe o preço médio para ver a rentabilidade."}
          </span>
          {unknownOpening && editing !== unknownOpening.id && (
            <button
              type="button"
              className="link-btn"
              onClick={() => {
                setEditing(unknownOpening.id);
                setFocusPrice(true);
              }}
            >
              {valueBased ? "Informar o aplicado" : "Informar o preço médio"}
            </button>
          )}
        </div>
      )}

      {editing === "new" && <TransactionForm asset={asset} onDone={close} />}
      {editing === "transfer" && <TransferForm asset={asset} onDone={close} />}

      {list.isPending && <Skeleton height={48} radius={14} />}
      {list.isError && <p className="field__hint">Não consegui carregar os lançamentos agora.</p>}
      {list.data?.length === 0 && (
        <p className="field__hint">Nenhum lançamento ainda.</p>
      )}
      {list.data && list.data.length > 0 && <SortBar sort={sort} className="ledger__sort" />}
      {list.data && list.data.length > 0 && (
        <ol ref={listRef} className="ledger__list">
          {ordered.map((t) => {
            const label = kindLabel(t.kind, unit);
            const date = formatTradeDate(t.trade_date);
            if (editing === t.id) {
              return (
                <li key={t.id} data-key={t.id}>
                  <TransactionForm asset={asset} initial={t} focusPrice={focusPrice} onDone={close} />
                </li>
              );
            }
            return (
              <li key={t.id} data-key={t.id} className="ledger-row">
                <div className="ledger-row__main">
                  <span className="ledger-row__kind">
                    {label}
                    {SOURCE_TAG[t.source] && <span className="ledger-row__tag">{SOURCE_TAG[t.source]}</span>}
                  </span>
                  <span className="ledger-row__detail">{detail(t, asset, unit, money)}</span>
                </div>
                <span className="ledger-row__date">{date}</span>
                {confirming === t.id && (
                  // Apagar uma perna de transferência apaga as duas (docs/api.md § Lançamentos).
                  <fieldset
                    className="ledger-row__confirm"
                    aria-label={isTransfer(t.kind) ? `Apagar a transferência de ${date} nas duas carteiras` : `Apagar ${label} de ${date}`}
                  >
                    <MagneticButton variant="danger" magnetic={false} loading={remove.isPending} onClick={() => confirmRemove(t.id)}>
                      Apagar
                    </MagneticButton>
                    <MagneticButton variant="ghost" magnetic={false} onClick={() => setConfirming(null)}>
                      Cancelar
                    </MagneticButton>
                  </fieldset>
                )}
                {confirming !== t.id && (
                  <div className="ledger-row__actions">
                    <button
                      type="button"
                      className="icon-btn"
                      aria-label={`Editar ${label} de ${date}`}
                      onClick={() => {
                        setEditing(t.id);
                        setFocusPrice(false);
                      }}
                    >
                      <IconEdit />
                    </button>
                    <button
                      type="button"
                      className="icon-btn icon-btn--danger"
                      aria-label={`Apagar ${label} de ${date}`}
                      onClick={() => {
                        remove.reset();
                        setConfirming(t.id);
                      }}
                    >
                      <IconTrash />
                    </button>
                  </div>
                )}
              </li>
            );
          })}
        </ol>
      )}
      {remove.isError && (
        <p className="form-error" role="alert">
          {errorMessage(remove.error)}
        </p>
      )}
    </section>
  );
}
