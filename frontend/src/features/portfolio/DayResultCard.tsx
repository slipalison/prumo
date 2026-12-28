import type { Asset } from "../../api/types";
import { InfoTip } from "../../components/InfoTip";
import { cx } from "../../lib/cx";
import { signDirection } from "../../lib/panel";
import { useMoney } from "../../lib/privacy";
import { isoDay } from "../../lib/dates";
import { formatSignedPercent } from "../../lib/format";
import { signedMoney } from "../../lib/money";
import { countingDates, isCounting } from "./dayMoment";
import { DeltaArrow } from "./DeltaArrow";
import { StatLabel, StatMissing, StatWaiting } from "./StatParts";
import { usePortfolioDay, type PortfolioDay } from "./usePortfolioDay";
import "./panel.css";

const INFO =
  "Quanto a carteira ganhou ou perdeu desde o fechamento do pregão anterior, no preço ao vivo. A compra feita depois do fechamento conta a partir do preço que você pagou, com as taxas, e a venda, até o preço de venda: dinheiro que entra ou sai não é ganho. O dia é o da cotação mais nova dos papéis da B3: fora do pregão, e até o primeiro preço do dia, é o do último pregão. Papel sem negócio nesse dia conta como parado. Ativo com preço manual e renda fixa por valor não entram, nem proventos. Cripto, papéis dos EUA e títulos do Tesouro entram com a última variação deles, que pode ser de outro dia.";

/** O percentual com duas casas, como a tela mostra: `+0,00%` não existe. */
const shownPercent = (percent: number) => Math.round(percent * 100) / 100;

type NoResultProps = {
  day: Pick<PortfolioDay, "expected" | "isPending" | "isError" | "retry">;
  /** Algum ativo tem cotação: sem nenhum, não há dia a medir. */
  quoted: boolean;
};

/** No lugar do número: a caminho, a rota que falhou, ou por que não há resultado. */
function NoResult({ day, quoted }: Readonly<NoResultProps>) {
  if (day.isPending) return <StatWaiting label="Carregando o resultado do dia" lines={isCounting(day.expected) ? 2 : 1} />;
  if (day.isError) return <StatMissing reason="Não consegui medir o dia agora." onRetry={day.retry} />;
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
  const day = usePortfolioDay(assets);
  const money = useMoney();
  const { total } = day;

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
        <NoResult day={day} quoted={assets.some((asset) => asset.price_source === "quote")} />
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
        <span className="day-result__since">
          desde o fechamento de {isoDay(total.since)}
          {countingDates(day.movers)}
        </span>
      </span>
    </section>
  );
}
