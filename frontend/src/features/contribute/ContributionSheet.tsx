import { useRef } from "react";
import { errorMessage } from "../../api/client";
import { useContribute } from "../../api/queries";
import type { StrategyChoice } from "../../api/strategyTypes";
import type { Contribution, Plan } from "../../api/types";
import { AssetIcon } from "../../components/AssetIcon";
import { MagneticButton } from "../../components/MagneticButton";
import { Sheet } from "../../components/Sheet";
import { celebrate, originFrom } from "../../lib/celebrate";
import { plural } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { assetName } from "../../lib/rating";
import { purchaseLine } from "../../lib/planText";
import { sortRows } from "../../lib/sort";
import { useSort } from "../../lib/useSort";
import { contributionBody, markValue, markedItems, type Marks } from "./marks";
import { PLAN_SORT } from "./planSort";

type ContributionSheetProps = {
  open: boolean;
  plan: Plan;
  /** O que a pessoa marcou como comprado; só isso é registrado. */
  marks: Marks;
  /** Quanto do valor digitado era caixa; o aporte baixa dele o que couber (`cashUsedFor`). */
  cashIncluded: number;
  /** O caminho e o objetivo do plano, gravados com o aporte (o servidor refaz as distâncias). */
  strategy?: StrategyChoice;
  /** "Caminho registrado: …", a linha da conferência. */
  strategyLine?: string;
  onClose: () => void;
  onRegistered: (contribution: Contribution) => void;
};

/**
 * "Registrar N comprados": a última conferência antes de gravar. Lista só os
 * ativos marcados, com o que foi comprado e o total; quem ficou de fora não
 * entra. A quantidade e o preço se corrigem nos cartões (Editar), não aqui.
 * Os marcados vêm na ordem dos cartões do plano, sem controle próprio.
 */
export function ContributionSheet({ open, plan, marks, cashIncluded, strategy, strategyLine, onClose, onRegistered }: Readonly<ContributionSheetProps>) {
  return (
    <Sheet
      open={open}
      onClose={onClose}
      title="Registrar aporte"
      description="Confira o que você comprou. As quantidades entram na carteira."
    >
      {open && (
        <ContributionForm plan={plan} marks={marks} cashIncluded={cashIncluded} strategy={strategy} strategyLine={strategyLine} onRegistered={onRegistered} />
      )}
    </Sheet>
  );
}

type FormProps = Pick<ContributionSheetProps, "plan" | "marks" | "cashIncluded" | "strategy" | "strategyLine" | "onRegistered">;

function ContributionForm({ plan, marks, cashIncluded, strategy, strategyLine, onRegistered }: Readonly<FormProps>) {
  const money = useMoney();
  const contribute = useContribute();
  const buttonRef = useRef<HTMLDivElement>(null);

  const body = { ...contributionBody(plan, marks, cashIncluded), ...(strategy ? { strategy } : {}) };
  // A mesma ordem dos cartões do plano (o mesmo `id` de ordem): a lista segue a de lá.
  const order = useSort(PLAN_SORT, { count: plan.items.length });
  const chosen = sortRows(markedItems(plan, marks), PLAN_SORT, order.state);
  const left = plan.items.length - chosen.length;

  const register = () => {
    contribute.mutate(body, {
      onSuccess: (contribution) => {
        celebrate(originFrom(buttonRef.current));
        onRegistered(contribution);
      },
    });
  };

  return (
    <div className="contribution-form">
      <ul className="contribution-form__list">
        {chosen.map((item) => {
          const mark = marks[item.asset_id];
          if (!mark) return null;
          return (
            <li key={item.asset_id} className="contribution-form__row">
              <AssetIcon symbol={item.symbol} name={item.display_name} assetClass={item.asset_class} treasury={item.treasury} />
              <span className="contribution-form__text">
                <strong>{assetName(item)}</strong>
                <span className="field__hint">{purchaseLine(item, mark, money)}</span>
              </span>
              <strong className="contribution-form__value">{money.brl(markValue(mark))}</strong>
            </li>
          );
        })}
      </ul>

      {/* O total em destaque, e logo embaixo dele, menor, quanto sai do caixa:
          os dois andam juntos, separados do aviso de quem ficou de fora. */}
      <div className="contribution-form__total">
        <span>Total</span>
        <strong>{money.brl(body.amount)}</strong>
        {(body.cash_used ?? 0) > 0 && (
          <span className="contribution-form__cash">{money.brl(body.cash_used ?? 0)} deste aporte saem do caixa.</span>
        )}
      </div>
      {strategyLine && <p className="contribution-form__path">{strategyLine}</p>}
      {left > 0 && (
        <p className="field__hint">
          {left} {plural(left, ["ativo ficou", "ativos ficaram"])} de fora deste registro.
        </p>
      )}

      {contribute.isError && (
        <p className="form-error" role="alert">
          {errorMessage(contribute.error)}
        </p>
      )}

      <div ref={buttonRef}>
        <MagneticButton onClick={register} loading={contribute.isPending} disabled={chosen.length === 0} className="wide">
          Registrar aporte
        </MagneticButton>
      </div>
    </div>
  );
}
