import { useId, useState, type FormEvent } from "react";
import { errorMessage } from "../../api/client";
import type { Asset } from "../../api/types";
import { useOtherPortfolios } from "../../app/portfolioScope";
import { MagneticButton } from "../../components/MagneticButton";
import { useToast } from "../../components/toastContext";
import { nounOf, unitOf } from "../../lib/assetClasses";
import { parseDecimal, plural } from "../../lib/format";
import { MASK_BRL, MASK_QUANTITY, type Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { todayIso } from "../ledger/kinds";
import { MaskedInput } from "../ledger/TransactionForm";
import { useTransfer } from "./usePortfolios";
import { transferProblem } from "./portfoliosText";
import "./portfolios.css";

type TransferFormProps = { asset: Asset; onDone: () => void };

/** "10 cotas" / "R$ 1.000,00": o que vai, com os valores ocultos respeitados. */
function amountText(asset: Asset, quantity: number, money: Money): string {
  const unit = unitOf(asset.asset_class, asset.listed_on_b3, asset.treasury);
  if (unit === "value") return money.brl(quantity);
  const noun = unit === "fraction" && !asset.treasury ? (asset.symbol ?? "") : plural(quantity, nounOf(asset.asset_class, asset.listed_on_b3, asset.treasury));
  return `${money.quantity(quantity, unit === "fraction")} ${noun}`.trim();
}

/**
 * Transferir para outra carteira (resposta 1 do dono): a quantidade sai desta
 * carteira e entra na de destino com o mesmo custo médio. Não é venda para o
 * IR nem aporte ou resgate no desempenho de "Todas"; no livro, uma perna de
 * saída aqui e uma de entrada lá.
 */
export function TransferForm({ asset, onDone }: Readonly<TransferFormProps>) {
  const others = useOtherPortfolios();
  const money = useMoney();
  const toast = useToast();
  const transfer = useTransfer();
  const ids = { to: useId(), date: useId(), quantity: useId() };
  const unit = unitOf(asset.asset_class, asset.listed_on_b3, asset.treasury);
  const valueBased = unit === "value";
  const [to, setTo] = useState(others[0]?.id ?? "");
  const [date, setDate] = useState(todayIso());
  const [quantity, setQuantity] = useState("");
  const [problem, setProblem] = useState<string | null>(null);

  const parsed = parseDecimal(quantity);
  const average = valueBased ? null : asset.average_price;
  const carried = average !== null && parsed !== null && parsed > 0 ? average * parsed : null;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (transfer.isPending) return;
    const issue = transferProblem(parsed, asset.quantity, valueBased);
    setProblem(issue);
    if (issue || parsed === null) return;
    const destination = others.find((p) => p.id === to);
    transfer.mutate(
      { asset_id: asset.id, to_portfolio_id: to, quantity: parsed, trade_date: date },
      {
        onSuccess: (done) => {
          const born = done.created_asset ? " (o ativo nasceu lá)" : "";
          toast({ tone: "success", message: `${amountText(asset, parsed, money)} para ${destination?.name ?? "a outra carteira"}${born}.` });
          onDone();
        },
      },
    );
  };

  return (
    <form className="transfer-form" onSubmit={submit} noValidate aria-label="Transferir para outra carteira">
      <div className="transfer-form__fields">
        <div className="field">
          <label htmlFor={ids.to} className="field__label">
            Para a carteira
          </label>
          <select id={ids.to} className="text-input" value={to} onChange={(event) => setTo(event.target.value)}>
            {others.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </div>
        <div className="field">
          <label htmlFor={ids.quantity} className="field__label">
            {valueBased ? "Valor (R$)" : "Quantidade"}
          </label>
          <MaskedInput
            id={ids.quantity}
            mask={valueBased ? MASK_BRL : MASK_QUANTITY}
            value={quantity}
            onChange={setQuantity}
          />
        </div>
        <div className="field">
          <label htmlFor={ids.date} className="field__label">
            Data
          </label>
          <input
            id={ids.date}
            className="text-input"
            type="date"
            max={todayIso()}
            required
            value={date}
            onChange={(event) => setDate(event.target.value)}
          />
        </div>
      </div>
      <p className="transfer-form__cost">
        {average === null
          ? "Vai com o custo que tem aqui: não é venda para o IR nem aporte no desempenho."
          : `Vai pelo preço médio de ${money.brl(average)}${carried === null ? "" : ` (${money.brl(carried)} de custo)`}: não é venda para o IR nem aporte no desempenho.`}{" "}
        Disponível: {amountText(asset, asset.quantity, money)}.
      </p>
      {(problem || transfer.isError) && (
        <p className="form-error" role="alert">
          {problem ?? errorMessage(transfer.error)}
        </p>
      )}
      <div className="transfer-form__actions">
        {/* Soft: o botão principal da folha é o Salvar; esta é a ação do subformulário. */}
        <MagneticButton type="submit" variant="soft" magnetic={false} loading={transfer.isPending}>
          Transferir
        </MagneticButton>
        <MagneticButton variant="ghost" magnetic={false} onClick={onDone}>
          Cancelar
        </MagneticButton>
      </div>
    </form>
  );
}
