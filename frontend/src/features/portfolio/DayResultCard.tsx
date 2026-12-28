import { useMemo } from "react";
import { useDayReferences } from "../../api/panel";
import type { Asset } from "../../api/types";
import { InfoTip } from "../../components/InfoTip";
import { cx } from "../../lib/cx";
import { dayMovers, dayTotal, signDirection } from "../../lib/panel";
import { useMoney } from "../../lib/privacy";
import { isoDay } from "../../lib/dates";
import { formatSignedPercent } from "../../lib/format";
import { signedMoney } from "../../lib/money";
import { DeltaArrow } from "./DeltaArrow";
import { StatLabel, StatMissing, StatWaiting } from "./StatParts";
import "./panel.css";

const INFO =
  "Quanto a carteira ganhou ou perdeu desde o fechamento do pregão anterior, no preço ao vivo. A compra feita depois do fechamento conta a partir do preço que você pagou, com as taxas, e a venda, até o preço de venda: dinheiro que entra ou sai não é ganho. Fora do pregão, vale a última cotação contra o fechamento antes dela. Ativo com preço manual e renda fixa por valor não entram, nem proventos.";

/** O percentual com duas casas, como a tela mostra: `+0,00%` não existe. */
const shownPercent = (percent: number) => Math.round(percent * 100) / 100;

type NoResultProps = {
  references: Pick<ReturnType<typeof useDayReferences>, "isPending" | "isError" | "refetch">;
  /** Algum ativo tem cotação: sem nenhum, não há dia a medir. */
  quoted: boolean;
};

/** No lugar do número: a caminho, a rota que falhou, ou por que não há resultado. */
function NoResult({ references, quoted }: Readonly<NoResultProps>) {
  if (references.isPending) return <StatWaiting label="Carregando o resultado do dia" />;
  if (references.isError) return <StatMissing reason="Não consegui medir o dia agora." onRetry={() => void references.refetch()} />;
  return <StatMissing reason={quoted ? "sem fechamento anterior ainda" : "sem ativo com cotação"} />;
}

/**
 * "Resultado do dia": o ganho ou a perda da carteira desde o fechamento
 * anterior, em reais e em %, ao lado do patrimônio. Anda com o preço ao vivo
 * (o stream atualiza os ativos); o fechamento e os negócios depois dele vêm de
 * `GET /portfolio/day-reference`. As maiores altas e baixas ficam abertas em
 * "Altas e baixas". Com os valores ocultos, os reais viram máscara e o
 * percentual fica. O lugar dele existe desde o primeiro quadro: carregando, o
 * esqueleto; sem o que medir ou com a rota fora, o travessão e o motivo.
 */
export function DayResultCard({ assets }: Readonly<{ assets: Asset[] }>) {
  const references = useDayReferences();
  const money = useMoney();
  const total = useMemo(() => dayTotal(dayMovers(assets, references.data?.assets ?? [])), [assets, references.data]);

  const label = (
    <StatLabel
      tip={
        <InfoTip label="Como se chega no resultado do dia" align="start">
          {INFO}
        </InfoTip>
      }
    >
      Resultado do dia
    </StatLabel>
  );

  if (total === null) {
    return (
      <section className="stat-card day-result" aria-label="Resultado do dia">
        {label}
        <NoResult references={references} quoted={assets.some((asset) => asset.price_source === "quote")} />
      </section>
    );
  }

  const direction = signDirection(total.delta);
  const percent = shownPercent(total.percent);
  return (
    <section className="stat-card day-result" aria-label="Resultado do dia">
      {label}
      <strong
        className={cx(
          "stat-card__value",
          !money.hidden && direction === "above" && "is-up",
          !money.hidden && direction === "below" && "is-down",
        )}
      >
        {!money.hidden && <DeltaArrow direction={direction} />}
        {signedMoney(money, total.delta)}
      </strong>
      <span className="stat-card__detail">
        <span className={cx("day-change", `day-change--${signDirection(percent, 0.005)}`)}>{formatSignedPercent(percent, 2)}</span>{" "}
        <span className="day-result__since">desde o fechamento de {isoDay(total.since)}</span>
      </span>
    </section>
  );
}
