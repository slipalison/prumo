import type { AgendaEvent, AgendaIncome, UnusualMark } from "../../api/agendaTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { cx } from "../../lib/cx";
import { isoDay } from "../../lib/dates";
import { formatUSD } from "../../lib/format";
import { KIND_LABEL } from "../../lib/income";
import { useMoney } from "../../lib/privacy";
import {
  assetNames,
  badgeLabel,
  categoryLabel,
  CLOSURE_LABEL,
  resultsTitle,
  unitText,
  installmentsText,
  kindPhrase,
  referenceText,
  unusualTitle,
} from "./agendaText";

/** O selo de fora do padrão na data com e no pagamento. */
export function UnusualBadge({ mark, installments = 1 }: Readonly<{ mark: UnusualMark; installments?: number }>) {
  const money = useMoney();
  return (
    <span className={cx("agenda-unusual", `agenda-unusual--${mark.direction}`)}>
      {unusualTitle(mark.direction, mark.recent.change)}
      {installments > 1 && ` · ${installments} parcelas`}
      <span className="sr-only">: {referenceText(money, mark)}</span>
    </span>
  );
}

function incomeLine(income: AgendaIncome, type: AgendaEvent["type"]): string {
  if (type === "income_record") {
    const ex = income.ex_date ? `data ex ${isoDay(income.ex_date)}` : null;
    const pay = income.pay_date ? `paga em ${isoDay(income.pay_date)}` : "pagamento a definir";
    return [ex, pay].filter(Boolean).join(" · ");
  }
  const state = income.state === "received" ? "Recebido" : "A receber";
  return income.record_date ? `${state} · data com ${isoDay(income.record_date)}` : state;
}

function EventBody({ event }: Readonly<{ event: AgendaEvent }>) {
  const money = useMoney();
  const names = assetNames(event);
  const { income, unusual, document, maturity } = event;
  if (maturity) {
    const usd = (value: number) => (money.hidden ? "US$ ••••" : formatUSD(value));
    const detail =
      maturity.principal_usd !== null && maturity.face_usd !== null
        ? `O principal volta: ${usd(maturity.principal_usd)} de ${usd(maturity.face_usd)} de face`
        : "O título vence e o valor de resgate volta";
    return (
      <span className="agenda-item__text">
        <strong>{names}</strong>
        <span className="muted"> · Vencimento</span>
        <span className="agenda-item__detail">{detail}</span>
      </span>
    );
  }
  if (income) {
    return (
      <>
        <span className="agenda-item__text">
          <strong>{names}</strong>
          <span className="muted"> · {KIND_LABEL[income.kind]}</span>
          {income.unusual && (
            <>
              {" "}
              <UnusualBadge mark={income.unusual} />
            </>
          )}
          <span className="agenda-item__detail">{incomeLine(income, event.type)}</span>
        </span>
        <strong className="agenda-item__value">
          {income.state === "undated" ? `~${money.brl(income.net)}` : money.brl(income.net)}
        </strong>
      </>
    );
  }
  if (unusual) {
    const mark = { basis: unusual.basis, recent: unusual.recent, long: unusual.long, years: unusual.years };
    return (
      <span className="agenda-item__text">
        <strong>
          {unusualTitle(unusual.direction, unusual.recent.change)} {kindPhrase(unusual.kind)} de {names}
        </strong>
        <span className="agenda-item__detail">
          {unitText(money, unusual.per_unit)} por cota{installmentsText(unusual.installments)}; {referenceText(money, mark)} · data
          com{" "}
          {isoDay(unusual.record_date)}
        </span>
      </span>
    );
  }
  if (document) {
    const label = event.type === "results" ? resultsTitle(document) : categoryLabel(document);
    const fundsNet = document.source === "fundos_net";
    const where = fundsNet ? "Fundos.NET" : "CVM";
    const preposition = fundsNet ? "no" : "à";
    const detail = event.type === "results" ? `entregue ${preposition} ${where}` : (document.subject ?? document.title ?? where);
    return (
      <>
        <span className="agenda-item__text">
          <strong>{names}</strong>
          <span className="muted"> · {label}</span>
          <span className="agenda-item__detail">{detail}</span>
        </span>
        {document.url && (
          <a
            className="link-btn agenda-item__link"
            href={document.url}
            target="_blank"
            rel="noopener noreferrer"
            aria-label={`Abrir o documento: ${label} de ${names} (abre em nova aba)`}
          >
            Abrir
          </a>
        )}
      </>
    );
  }
  return (
    <span className="agenda-item__text">
      <strong>Sem pregão na B3</strong>
      <span className="agenda-item__detail">{event.closure ? CLOSURE_LABEL[event.closure] : ""}</span>
    </span>
  );
}

type AgendaEventItemProps = {
  event: AgendaEvent;
  past: boolean;
  /**
   * Hoje (`AAAA-MM-DD`) quando a linha leva a própria data no começo: na lista
   * sem os dias (ordem por Ativo, Tipo ou Valor). Hoje sai com o selo "hoje".
   */
  datedFrom?: string;
  /** A chave da linha no DOM (`data-key`), para o deslize quando a ordem muda. */
  rowKey?: string;
};

/**
 * Uma linha da Agenda: o tipo (o selo com o ponto da mesma cor do filtro e o
 * nome escrito), quem, o quê e (no provento) quanto.
 */
export function AgendaEventItem({ event, past, datedFrom, rowKey }: Readonly<AgendaEventItemProps>) {
  const first = event.assets[0];
  return (
    <li className={cx("agenda-item", `agenda-item--${event.type}`, past && "is-past")} data-key={rowKey}>
      {datedFrom !== undefined && (
        <span className="agenda-item__date">
          {event.date === datedFrom ? (
            <time dateTime={event.date} className="agenda-day__today">
              hoje
            </time>
          ) : (
            <time dateTime={event.date}>{isoDay(event.date)}</time>
          )}
        </span>
      )}
      <span className={cx("agenda-type", `agenda-type--${event.type}`)}>
        <span className="agenda-type__dot" aria-hidden="true" />
        {badgeLabel(event)}
      </span>
      {first ? (
        <AssetIcon symbol={first.symbol} name={first.display_name} assetClass={first.asset_class} size="sm" />
      ) : (
        <span className="agenda-item__icon" aria-hidden="true" />
      )}
      <EventBody event={event} />
    </li>
  );
}
