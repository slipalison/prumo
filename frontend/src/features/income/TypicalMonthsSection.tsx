import { useId } from "react";
import { errorMessage } from "../../api/client";
import { useTypicalMonths } from "../../api/typicalMonths";
import type { TypicalAsset, TypicalTarget } from "../../api/typicalMonthsTypes";
import { InfoTip } from "../../components/InfoTip";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { noteOf, paysDividends } from "../../lib/typicalMonths";
import { TypicalMonthsStrip } from "./TypicalMonthsStrip";
import { assetTitle } from "./typicalMonthsStory";
import "./typicalMonths.css";

const INFO = (
  <>
    Em cada mês, em quantos dos últimos 5 anos fechados o ativo teve data com (4/5: pagou em 4 dos 5 anos), o valor típico por cota (a mediana dos
    anos em que pagou, bruto: a fonte não separa JCP de dividendo) e o dia da data com. O ponto no canto marca o mês em que também pagou nos últimos
    12 meses. O mês é o da data com; o dinheiro costuma cair em seguida. Fonte: histórico de dividendos do Yahoo. É o que aconteceu, não promessa do
    que vai acontecer.
  </>
);

type TypicalMonthsSectionProps = TypicalTarget;

/**
 * "Meses em que costuma pagar", a seção da folha de um ativo: recebe o `symbol` e a
 * classe (nunca um ativo da carteira), então a página de qualquer ativo do mercado
 * monta a mesma seção. O histórico vem do servidor, que busca em segundo plano o do
 * ativo que ainda não tem. Classe que não paga provento não monta nada.
 */
export function TypicalMonthsSection(target: Readonly<TypicalMonthsSectionProps>) {
  if (!paysDividends(target)) return null;
  return <Loaded {...target} />;
}

const PENDING = "O histórico deste ativo ainda não chegou; o Prumo o busca em segundo plano e a seção aparece quando ele chegar.";
const NO_PAYMENTS = "Não pagou provento nos últimos 5 anos, pela fonte.";

function Loaded(target: Readonly<TypicalTarget>) {
  const headingId = useId();
  const query = useTypicalMonths(target);
  const asset: TypicalAsset | undefined = query.data?.assets[0];
  if (query.data && (!asset || asset.status === "unsupported")) return null;

  let body;
  if (query.isPending) {
    body = <Skeleton height={96} />;
  } else if (query.isError) {
    body = <p className="field__hint">Não consegui carregar o histórico de proventos: {errorMessage(query.error)}</p>;
  } else if (asset?.status === "ok") {
    body = <Body asset={asset} />;
  } else {
    body = <p className="field__hint">{asset?.status === "pending" ? PENDING : NO_PAYMENTS}</p>;
  }

  return (
    <section className="typical-section" aria-labelledby={headingId}>
      <div className="typical-section__head">
        <h3 id={headingId} className="section-title">
          Meses em que costuma pagar
        </h3>
        <InfoTip label="Como ler os meses em que costuma pagar" align="start">
          {INFO}
        </InfoTip>
      </div>
      {body}
    </section>
  );
}

function Body({ asset }: Readonly<{ asset: TypicalAsset }>) {
  return (
    <>
      <p className="typical-section__title">{assetTitle(asset)}</p>
      <TypicalMonthsStrip asset={asset} />
      {noteOf(asset).map((note) => (
        <p key={note} className="typical-section__notes">
          {note.charAt(0).toUpperCase() + note.slice(1)}
        </p>
      ))}
      <p className="typical-section__notes">
        Mês da <Term id="data-com" trailing=";">data com</Term> é o histórico, não promessa.
      </p>
    </>
  );
}
